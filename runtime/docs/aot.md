# Generated native code for DM procs (AOT)

The server can run a DM proc as generated Rust built into it instead of interpreting it. The DM stays the reference
(DreamDaemon runs it) and the interpreter stays the fallback: a proc without a body, or whose body no longer matches its
code, is interpreted. Design: `_briefs/runtime_aot_design.md` (coordinator, 2026-12-07); this file says what is built.

Code: `crates/bvm/src/aot.rs` (the table, the install, the shape hash, what bodies call), the run-loop hook in
`crates/bvm/src/vm.rs` (`run_loop`), the per-instruction methods in `crates/bvm/src/fastcode.rs` (`Vm::op_*`, which `step`
dispatches to), `crates/aot-gen` (the generator and the may-sleep analysis), `crates/game-aot` (the generated bodies, build
output in `src/gen/`, not committed), `crates/bworld/src/aot.rs` (the install at `Runner::new`, feature `aot`).
Tools: `tools/aot_build.sh`, `tools/aot_corpus_proof.sh`, `tools/aot_select.py`, `tools/aot_bisect.py`.

## How it works

**A generated body is a frame, not a replacement.** A call pushes the usual frame (`enter`, `push_frame`: arguments,
defaults, `src`, `usr`, the registers, the recursion limit, the call trace). The run loop, when it switches to a frame whose
proc has a body installed (`Host::aot_body`, one indexed load per frame switch), calls the body instead of stepping the
decoded code. The body runs until the frame calls, returns, traps, sleeps or spends the slice budget; then the loop goes on
exactly as after an interpreted instruction (`settle` for a trap, the callee's frame for a call). On the way back the loop
calls the body again and it resumes at the frame's `pc`. All live state is where the interpreter keeps it (the frame, the
fiber's value stack, the Cache/flag registers), so sleep, `spawn`, runtime errors and their stacks, the stall dump, the
reclaim pass and `refcount()` see nothing different.

**The body** (`aot-gen`, `emit_body`) is a loop over the proc's resume points: the entry, every branch destination, and
the instruction after anything that may leave the frame or move the pc (a call, an `exec`, a jump). The code is cut at
branch destinations into blocks, and each block is its own `#[inline(never)]` function (`{name}_{pc}`) taking the body's
context (`aot::Cx`: the run loop's arguments, the frame count at entry, the flow to leave with) and returning the next pc,
`aot::FALL` (go on) or `aot::LEAVE` (the flow is in `cx.out`); the main function is
`loop { pc = match pc { 12 | 15 | 19 => name_12(cx, pc), ... _ => aot::fallback(cx, pc) }; if pc == aot::LEAVE { return cx.take_out(); } }`.
A block function can be entered at any resume point inside it (at most 32, then it is split): it opens one labelled block
per entry and `break`s to the one asked for, so an instruction that stays in the frame (a call the host answered, a jump not
taken) falls through to the next one without going back to the dispatcher, and a jump to the function's own first
instruction (a loop whose head starts the block) is a `continue` inside it.

**What a body does per instruction** (aot-3): only what the instruction needs. The interpreter loop does three things
around every `step`: the reclaim check, the frame's pc set past the instruction, the indirect jump into `step`. A body keeps
the first two only where they can matter:

- **The reclaim check** (`aot::due`) runs where the loop's would find something to do. The reclaim flag is set only when a
  count reaches zero or a held value is let go (`list.rs` `dec_obj`/`dec_list`, `lifetime.rs`), and the cheap helpers'
  number cases (a number over a number or null, pushes, compares, tests) never do either. So the check sits after every op
  that can (`Cx::post`: an `xk` op, a slow path, `Line`, `fallback`) and once at the body's entry (`Cx::entry`). A reclaim
  runs before the same instruction as in the loop, so `\ref` numbering and `refcount()` see nothing different.
- **The frame's pc** is written only before an op that goes to the interpreter (`xk`, a slow path, `JmpOr`/`JmpAnd`), since
  those ops read or move it (try/catch, for-range, `next_pops_arglist`, the line lookup of an error), and at the exits that
  resume at it (a spent budget at a back-edge: `aot::spent`; a reclaim that changed the frame on top). Number runs and the
  jumps do not write it. Between those points the frame's pc is stale; nothing reads it there but the stall dump's debug
  print (`back_edge`), which may name an earlier pc.
- **Jumps** are written in place: `Jmp`, `JmpBack` (budget charged by `aot::back_edge`, as the loop's `Flow::Back`), and
  `Jz`/`Jnz` on the flag register (`aot::flag`; a backward one is a back-edge, as `op_jz` returns `Flow::Back`). No call.
- **Number runs** take `IncLocal` (`++`/`--` in each push form) and `AugLocal` (`+=`/`-=`) of a number local as well, so a
  counted loop's increment, compare and branch run with no call at all.

Everything else is one call into a small shared helper in `aot.rs`, `helper(cx, pc[, operand])`, followed by one compare of
its answer:

- `aot::xk::<H, K, T>`: every instruction with no helper of its own. `K` is the decoded variant (`aot::fast_tag`), so each
  instantiation inlines only that arm of the interpreter's `step`; `T` is how the body goes on (0 straight, 1 may leave,
  2 may jump, 3 return). One function per (variant, kind) is shared by every body.
- Number fast paths (`get_local`, `get_arg`, `set_local`, `push_num`, `push_null`, `not`, `cmp`, `arith`, `test`, `line`):
  numbers and nulls on the spot, anything else through one cold `aot::slow` that writes the pc and calls the `Vm::op_*`
  method, so the semantics stay the method's.
- **Direct calls** (`aot::call_direct`): when an instruction pushed one frame (a call) and the callee has a body, the helper
  runs that body there, on the native stack, instead of leaving to the run loop and re-entering the caller at its pc when the
  callee returns. It does what the run loop does at a frame switch (a unit of the slice budget at the entry and at the return,
  the stall dump). Any other outcome of the callee (it called an interpreted proc, slept, trapped, spent the budget) leaves to
  the run loop with the frames as they are: no live state is held in Rust across a call, so the run loop goes on from the
  frames (`vm.rs` settles a trap against the frame on top). Past 256 KB of native stack a chain of direct calls goes back to
  the run loop (the main thread has 1 MB, and `call_sync` needs the rest).

Operands that are content (local and argument indices, number constants, jump targets, opcodes) are written into the code;
operands that are image ids (field names, strings, globals, procs, the field-cache and call-cache sites) are read from the
decoded form at run time. An instruction with no decoded form runs `op_generic` (`exec`): every proc is eligible. A pc the
body has no arm for runs through `aot::fallback`, which steps the instruction as the loop would.

**Numbers** (`aot-gen`, `Virt`; `aot.rs` "Number runs"). Inside one entry's straight code, a run of number instructions
keeps its values in Rust `f32` locals instead of on the fiber's stack: `PushNum`, a `GetLocal`/`GetArg` the generator
guesses holds a number, `Arith`/`Cmp` of two such values, and the `SetLocal` or `Test` that consumes one. The guess
(`number_locals`: targets of `++`, `+=`, `for (i in a to b)`, of a store right after a number result; `number_args`:
unassigned arguments used as an operand of arithmetic or a comparison) only picks where to speculate. Every speculation is
checked where it is made: the local or argument holds a number (`aot::num_local`, `aot::num_arg`), the division is not by
zero (`Vm::arith_num`, the interpreter's own), the slot a store overwrites holds a number or null (`aot::store_num_local`).
A failed check pushes the run's values on the stack, sets the pc to that instruction and interprets it (`aot::deopt`), so a
wrong guess costs speed, never behaviour. The run's values are pushed before the first instruction that is not part of it,
and a run never crosses a resume point, so nothing is held in a Rust local across a call or a suspension. This is the
design's number inference done by speculation; since aot-7 the type table's proven number locations join the guessed ones, and
every read is still checked, so nothing depends on a dataflow being right. (The `AOT_GEN_NUMBERS` and `AOT_GEN_INLINE` measuring
switches are gone: aot-7.)

**Compile cost** decided this split. Inlining every op cost about 70 ms of rustc time per generated instruction (92 bodies,
1,499 instructions: +107 s). Heavy ops through `step_one`, one function per arm and the number fast paths bring it to about
8 ms per instruction (the full corpus, 1,388 bodies and 47,700 instructions: 410 s on the lane profile); `exec_at` (one call
for every non-inline instruction) halves that again (1,402 bodies, 49,097 instructions: 207 s, 41 MB against 60 MB). One
call per instruction with shared helpers (aot-2): the top 300 (324 bodies, 59,674 instructions) builds in about 50 s
incremental and `explore.exe` is 32.6 MB (44.3 MB with `exec_at` and inline fast paths; 29.6 MB with the top 40).

**Boot: still slower with bodies on** (aot-2, "Why the boot is slower" below): the top 300 make the Atoms phase about 15 %
slower in interpreter CPU (it was about 37 % on the same merged master with the first emission, 60 % before). Do not build a
server with the feature for speed.

**Budget.** A loop back-edge charges the slice budget as the loop does (`aot::back_edge`), and an `exec` that stays in the
frame charges what the loop's frame turn would (`Cx::then`): a yield happens at the same instruction with a body as without.

**No operation is written twice.** `step`'s arms are the `Vm::op_*` methods; the generator only calls them. Control flow
(jumps, the budget) is the generator's own.

**Matching bodies to procs: the shape.** `aot::shape_hash` hashes what a body depends on: the instruction count, every
opcode, and every operand with the image ids masked (targets, words, local and argument indices and number constants are
kept). Two procs of one shape run one body correctly, whatever they are called and whatever ids the image gave their
strings. At install every proc's shape is looked up; a body whose label (the path it was generated from) names a proc that
no longer has its shape is reported stale (`aot: stale <path>: body changed`) and that proc is interpreted.

## Flags

- `BWORLD_AOT=0`: install nothing. Unset, `1` or `all`: install every matching body. `BWORLD_AOT=a|b` (proc paths) or
  `BWORLD_AOT=@file` (one path a line): only those procs.
- `BWORLD_AOT_TRACE=1`: print the install report from `Vm::install_aot` (bworld prints its summary line anyway: `[aot] ...`);
  `hostconf run` then also prints the frames entered and the frame switches.
- Counters (always on when a body is installed, `AotState`): the boot prints `[boot-image] aot transitions <cause>: ...` lines
  after the handback report: every frame switch of the run loop by cause (`start` a fiber's first frame, `call`, `return`,
  `same` the same frame again after an exec or a yield) and by mode (`interp->gen` and so on), and `direct: N calls, N returns;
  declined a interpreted callee, b deep stack, c budget` (`aot::call_direct`).
- `BVM_PROFILE=1`: every proc runs interpreted (the profile counts and times instructions in the interpreter loop).

## Building

    bash runtime/tools/aot_build.sh <image>... [--procs all|list:<file>] [--examples "explore hostconf"] [--no-build]

runs `aot-gen` (lane profile) over the images into `crates/game-aot/src/gen/`, prints the may-sleep counts, then builds the
bworld examples with `--features aot` and prints cargo's time and the binary sizes (`--no-build`: generate only). A server
built without the feature, or with no `src/gen`, interprets every proc. `--procs list:<file>` takes proc paths, one a line
(the first word of each line; `#` lines are skipped); definitions sharing a path are all selected. The default is `all`.

The generator by itself: `aot-gen <image>... [--procs all|list:<file>] [--out <dir>] [--sleep] [--infer <table>]` (`--out`
defaults to `crates/game-aot/src/gen`, `--sleep` prints the may-sleep counts).

**Shards** (aot-6; 64 since aot-7). The bodies are written as 64 files, `src/gen/s0.rs` .. `s63.rs` (`aot-gen` `SHARDS`), a body
to the shard a stable hash of its label picks (FNV-1a of the path of the first proc of its shape, `shard_of`): a changed proc
changes its shape but keeps its label, so it stays in its shard. Each file is built by its own crate, `crates/game-aot-s<k>` (all
build `game-aot/shard.rs` with `game-aot/shard_build.rs`; a missing file is an empty shard). A file is written only when its text
changed, so a change to one proc rebuilds one shard, and only an emitter change rebuilds them all. At the full width (7,186
bodies, 160 MB of Rust) eight shards were 20 MB and up to 14 GB of rustc each, so two at a time fit in memory and the build ran
past its 80-minute cap; 64 are 1.1 to 7.2 MB (median 2.3 MB) and well under 1 GB of rustc each. The bodies stay generic
over the host (the corpus test runs them on its own); each shard instantiates them for `World` (`world_entries`), so their code
generation runs in the shards, which cargo builds after `bworld` and side by side, and not inside `bworld`. `bworld` does not
depend on `game-aot`: the examples, built with `--features aot`, call `bworld::aot::register(game_aot::world_entries)` before
`Runner::new` installs what is registered (`game-aot` is a dev-dependency of `bworld`, since it depends on `bworld`).

The list from a profiled boot (`tools/boot_profile_run.sh <tag> <examples-dir> profile` writes the stacks):

    python3 runtime/tools/aot_select.py <stacks dir> [--top N] [--share 0.95] [--out procs.txt]

ranks procs by self time to "Initializations complete" and writes the top N, or as many as reach the cumulative share, one
path a line. There is no `--procs profile:` form: the selection is this script's output passed as `list:`.

## Proofs

1. `bash runtime/tools/aot_corpus_proof.sh`: bodies for every proc of the interpreter corpus, the host and sight corpora and
   the micro-benchmark; the host and sight corpora run with `BWORLD_AOT=0` and `1` and must print identical transcripts; the
   interpreter corpus runs both ways in `game-aot/tests/corpus.rs` (MemHost) and must too.
2. Game boot, off and on: `PAIR_VAR=BWORLD_AOT bash runtime/tools/digest_pair.sh <explore.exe> <image> <out-dir> [ticks]`
   (the replacement lane's paired boot, `BWORLD_STATE_DIGEST`): the digests after every system's init and at the listed
   ticks must be equal. `SIDE=off`, `SIDE=on`, `SIDE=compare` run one part a call (each boot is capped at 580 s). Give both
   sides the same `BWORLD_MAX_TICK`, and do not commit between them (the game's boot key holds the git revision). Each side
   starts from the persistence files the out dir's first side found (`data/persistent`, copied to `<out>/persistent.start`):
   every boot rewrites them at shutdown, so without that a dirt decal's `age` differs by one between the sides.
3. Bisect (`tools/aot_bisect.py`): halves the installed set through `BWORLD_AOT=@file` until one proc is left.

## Adding an emitter

A new decoded shape is added in `fastcode.rs` as a `Fast` variant, a `decode_fast` arm and an `op_*` method that `step` calls;
then `aot-gen`'s `kind_of` gets its kind and `aot::fast_tag` its number (the match is exhaustive: a new variant does not
compile without one). That is enough: a non-inline op runs through `aot::xk` with its tag. To give it a helper of its own,
add it to `inline()`, write the helper in `aot.rs` (`fn h<H: Host>(cx: &mut Cx<'_, H>, pc: usize, ..) -> usize`: `cx.begin`,
the number case, the `op_*` method through `aot::slow` otherwise, then `cx.straight`/`cx.then`) and give `emit_one` an arm
calling it (content operands as constants, image-id operands read from `cx.fast[pc]`). Its kind (`Straight` stays in the
frame, `Jump` may move the pc, `Leave` may leave the frame) picks `straight`/`moves`/`jumps` in the generator.
The operation's behaviour lives in the one method.

## Bisecting a difference

    python runtime/tools/aot_bisect.py --procs <file> --check "<command that exits 0 when the run matches>"

`--procs` lists the suspect proc paths, one a line (`crates/game-aot/src/gen/index.txt` works as it is: its rows are
`<shape> <file> <paths>...`). The check runs with `BWORLD_AOT=@<subset>`; each step keeps the half that still fails, until
one proc is left (or the failure needs two procs together, which it reports). A check is a paired digest comparison, or a
`hostconf` run compared with `cmp` against the `BWORLD_AOT=0` transcript. `BWORLD_AOT_TRACE=1` on the last run shows the
body installed.

## Build cost and the next step for it

Measured 2026-12-07 (lane profile, a shared machine): 20 game procs (6,226 instructions) 147 s of cargo, `explore.exe` +3.1 MB
(28.5 to 31.6 MB); 300 procs (49,306 instructions) 296 s, +23.5 MB (51.9 MB); the corpora (1,402 bodies, 49,097 instructions)
398 s. The 95 % profile share is 632 procs and 89,623 instructions: about 12 minutes in the one `game-aot` crate, past the
10-minute cap on a build, so it was not built. `game-aot` is one crate: rustc's front end runs serially over all of it. The way
past that is to write the generated files as several crates (one per ~100 bodies, each its own rustc process, built in
parallel by cargo) with `game-aot` listing their `entries()`; the original RustyDream generator (`crates/aot-rust`,
`plan_code_units`) shards its output the same way. Not done yet.

## Why the boot is slower (aot-2, 2026-12-07)

Brief `opus_aot2`: find why the top-300 boot is slower with bodies on, and fix it. Paired boots (`pair_boot.sh`,
`PAIR_ENV_A=BWORLD_AOT=0`, one binary, focus11, interpreter CPU seconds; master after inert init, a3b20dc768f), pc samples
(`BWORLD_PCSAMPLE`, 1 ms, symbolised with the build's pdb), the transition counters above.

**Hypothesis 1, caller/callee pairs.** Frame switches in one boot, top 300, first emission:

| cause | interp->interp | interp->gen | gen->interp | gen->gen |
|---|---:|---:|---:|---:|
| start | 0.57 M | 0 | 0 | 3.04 M |
| call | 4.75 M | 2.47 M | 2.78 M | 8.30 M |
| return | 4.76 M | 2.78 M | 2.48 M | 8.30 M |
| same | 28.5 M | 0 | 0 | 0 |

The micro-benchmark with the caller, the callee or both generated (ns per iteration, one round each, `data/aot2/micro_pairs.sh`):

| statement | off | harness only | + caller | + callee | both | (aot-2) none | + caller | + callee | both |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `call_0_args` | 277 | 298 | 273 | 357 | 344 | 301 | 308 | 314 | 323 |
| `call_3_args` | 331 | 339 | 336 | 474 | 576 | 352 | 360 | 396 | 444 |
| `D.m0()` | 286 | 289 | 288 | 451 | 350 | 307 | 337 | 320 | 342 |
| `x=y+i` | 120 | 29 | 29 | 32 | 37 | 35 | 37 | 32 | 51 |
| `x=D.a` | 111 | 77 | 76 | 80 | 74 | 83 | 84 | 75 | 85 |

(left: first emission; right: this lane's emission with direct calls; `off` is the same binary with `BWORLD_AOT=0`.) A
generated callee cost 70-160 ns a call in the first emission: entering a body from the run loop and the dispatch on the pc.

**Hypothesis 2, re-entry after every call: rejected as the cause.** Direct calls (above) took 8.29 M calls and 7.43 M returns
of the boot off the run loop (2.77 M declined: the callee is interpreted), and the boot did not move: Atoms CPU 25.8 off /
36.8 on (one pair) against 26.4 / 36.3 without them. The micro cost of a generated callee fell (`D.m0()` 451 to 320 ns), but a
call is still not faster than interpreted.

**Hypothesis 3, pc samples, frame sizes.** Off/on pair with the first emission: the generated bodies +8.9 k samples, the
helpers +6.8 k (`exec_at` 5.0 k), the run loop -6.4 k; `exec_at`'s frame 0x1b8 bytes (8 pushes and xmm6), no `__chkstk`
anywhere on the path. Not a stack-probe cost: the time is in the generated code itself and its helpers.

**What moved it: code size.** The first emission wrote every instruction's bookkeeping (the reclaim check, the pc store,
the flow match) into the body: 44 MB of `explore.exe` for the top 300. One call per instruction into shared helpers (`Cx`,
`xk`) brought the generated code to about a third and the gap to half:

| build (top 300 unless said) | exe | Atoms CPU off / on | init CPU off / on | pairs |
|---|---:|---:|---:|---:|
| first emission (`exec_at`, inline paths) | 44.3 MB | 26.4 / 36.3 (+37 %) | 46.1 / 60.3 | 1 |
| no inline number paths (`AOT_GEN_INLINE=0`) | 41.1 MB | 24.4 / 32.1 (+32 %) | | 1 |
| + direct calls | 44.3 MB | 25.8 / 36.8 (+43 %) | | 1 |
| shared helpers (`Cx`) + direct calls | 32.7 MB | 29.0 / 34.7 (+20 %) | 48.4 / 55.7 | 1 |
| + one helper per decoded variant (`xk`) | 32.6 MB | 30.10 / 34.24 (+14 %) | 57.89 / 64.55 | 3 |
| + cheap helpers (landed) | 32.6 MB | 30.32 / 34.98 (+15 %) | 59.64 / 66.58 (+12 %) | 3 |
| landed, top 40 only (64 bodies) | 29.6 MB | 28.19 / 29.11 (+3 %) | 54.14 / 56.48 (+4 %) | 3 |

Spread (Atoms CPU, A = off, B = on): landed top 300 A 25.67 / 30.63 / 30.32, B 29.71 / 35.37 / 34.98 (on slower in every
pair, by 4.0-4.7 s); `xk` A 30.91 / 30.10 / 27.09, B 35.11 / 34.24 / 30.61; top 40 on slower in every pair. Grouping a
straight run's instructions into one helper call was tried and was slower (25.8 / 33.6, one pair); not kept.

**The cause that is left: a generated body does the interpreter's work plus a call per instruction.** The interpreter loop
(`run_loop`) does per instruction: the reclaim check, the frame's pc load and store, an indexed load of the decoded op, one
indirect jump into `step`'s match. A generated instruction does the same check, the same pc store and the same `op_*` method
(that is what keeps it correct), and saves only the indirect jump; it pays a call, the context's loads, and a compare of the
helper's answer. pc samples of the landed build, off/on pair (50.7 k / 53.6 k samples): the generated bodies +2.0 k, the
helpers +8.2 k, the run loop -7.3 k; the helpers' own bookkeeping (innermost frame) is `due` 333, `Cx::then` 307, `xk`'s
dispatch 266, `line` 218, `begin` 132, `goto` 99, `set_pc` 72, the frame lookup (`Vm::frame`, `expect`, `Vec::as_mut_ptr`)
about 390, the body table's downcast (`TypeId::of`) 97. The ops themselves (field reads, calls, lists) are the same code on
both sides and are most of the time. The micro-benchmark is faster generated only where the number paths remove work
(`x=y+i` 120 to 35 ns: no value on the stack, no type dispatch); the boot's code is calls, field reads and list operations,
where nothing is removed. Even the top 40 alone (70 % of the profiled self time, 64 bodies) is 3 % slower: it is not
footprint any more.

**What would beat the interpreter** (not built): removing work per instruction, not moving it. The pc in a Rust local, stored
only before an instruction that can observe it (a call, a trap, `exec`); the reclaim check once per block and back-edge
instead of per instruction (it moves when a reclaim runs, so `\ref` numbering could change; the state digest would show it);
the field read and call ops specialised in the body (the field cache's site and the callee resolved at the call site, the
argument copy without the value stack). Each is a change to what the interpreter's state means between instructions, and
each needs the corpora, the digest and the census again.

**Proofs on the landed emission** (top 300 for the digest and the census, the build of the boot table):
- Corpora (`aot_corpus_proof.sh`, 1,402 bodies): host 586 and sight 326 snippets identical off and on, the interpreter
  corpus 2,491 lines identical with 1,127 procs generated.
- State digest at the end of init (`digest_pair.sh`, `DUMP=1`, `BWORLD_MAX_TICK=40`): 1,235,114 lines equal except the clock
  readings and the timing tables. No `\ref` text differs: direct calls run inside the outermost interpreter level's
  reclaim, as the run loop does.
- Census, the first 600 normal-tier tests (`test_census.py bw`, off then on, never at once): 584 pass / 16 fail on both
  sides, no status changed.
  - Three messages differ only in form: the on world was cut at its cap after 505 tests (it is slower), so its rows came
    from the log, which has no state-leak lines or runtime-error lists.
  - `dx_work_enrol_ancestor_walk` fails on both sides with a different count (27 types off, 30 on). That count is the
    types the boot asked about since the last cache clear, which moves with how much time-sliced work ran between tests.
    Not verified further.

**Decisions** (overnight, no one to ask):
- Landed the shared-helper emission and direct calls although the boot is still slower on. They halve the gap, take a
  quarter off the binary and most of the build time, and the proofs hold.
- Not widening the set toward the 95 % share: the boot is not faster on.
- Footprint is not what the pc samples point at any more (the top 40 is slower too), so no further code-size work.
- **Type-inference table** (`docs/type_inference.md`, `table.rs`): not consumed yet, decided after landing. Two reasons:
  - A body is keyed by shape and installed on every proc of that shape, on whatever image the server runs. The table proves
    kinds per proc of one image, so dropping a check needs the proof to travel with the body's key: a shape plus the proven
    slots, matched at install against a table of the running image.
  - Keeping the checks and using the table only to pick more number runs is worth, by that doc's estimate, under 0.1 % of a
    boot. That is far below the 4-5 s spread of a paired boot, so it could not be landed as a verified gain.
- **Removing per-instruction work** (the pc in a local, the reclaim check per block) is the lever the samples point at. The
  helpers' own bookkeeping is about 1.8 s of the 2.9 s gap in the sampled pair, so even all of it would not flip the boot;
  the rest is the call per instruction. Flipping it needs field reads and calls specialised in the body. That is a design
  step (what the interpreter's state means between instructions), not a tuning pass, and it was not started.

## Compiling the body, step 1 (aot-3, 2026-12-08)

Brief: the coordinator's six-point design. A body that calls one helper per instruction and repeats the loop's bookkeeping is
threaded code, so the body must compile:
1. frame state in native locals;
2. reclaim and budget checks per block;
3. inline fast paths;
4. direct field slots;
5. bodies keyed per proc;
6. native calls.

What landed is step 1 of that design (points 1-3 in the form below). Where the design met the code:

- **Native locals hold numbers only.** The reclaim pass and `refcount()` find references by scanning the frames and the value
  stack, so an object or list held in a Rust local would be invisible to them. Number runs keep `f32` values in locals and
  push them back before any op that reads the stack; references stay in the frame. Point 1 for references would need the
  reclaim pass to see the body's locals: a stack map per call site. Not built.
- **The pc is written only before ops that read it.** A static descriptor per exit is not needed: the ops that go to the
  interpreter read or move the pc themselves (try/catch, for-range, `next_pops_arglist`, the error line lookup), so the pc is
  written before them and nowhere else ("What a body does per instruction" above).
- **No per-block reclaim check.** Moving it to block entries would move reclaims across stores that drop references, and a
  reclaim at a different instruction frees ids in a different order (`\ref` text). Instead the check is skipped exactly where
  it can find nothing: before an instruction that follows one that cannot set the flag. Budget accounting already happens
  only at back-edges and frame switches, so it needed no change.
- **The per-proc counters** (failed checks, fallback instructions) were hash-map entries bumped per fallback instruction; they
  are vectors indexed by proc now.
- **Number locals are a stricter guess:** every store must look like a number store. `look_cache_key` alone had 320,000 failed
  checks a boot, each followed by the rest of its block through `fallback`; the top-40 boot went from 493,036 failed checks and
  2,054,071 fallback instructions to none.
- **A direct call borrows the callee's code** instead of cloning two `Arc`s (`call_direct`, the SAFETY note there).
- **Field slots (point 4):** the host already lays variables out prefix-compatibly (a child keeps its parent's slots, types
  numbered in preorder: `fieldic.rs`), and the field cache guards a site with that preorder range. So `src.x` on the proc's own
  type could skip the guard, but slot numbers are assigned by the host at run time. Done since in aot-5: the layout is
  computed from the image by both sides ("Fixed field positions" below).

**Micro-benchmark** (ns per iteration, every bench proc generated, medians of 3 alternated rounds, min-max in brackets;
`off` is the same binary with `BWORLD_AOT=0`):

| statement | off | before (aot-2) | after |
|---|---:|---:|---:|
| `empty_loop` | 62.2 | 24.0 (23-50) | 9.5 (7-10) |
| `x=5` | 69.7 | 31.3 (23-48) | 9.9 (8-11) |
| `x=y` | 82.1 | 28.9 (23-39) | 10.6 (10-12) |
| `x=y+i` | 114.2 | 29.8 (28-44) | 10.4 (9-11) |
| `x=D.a` | 115.3 | 95.7 (78-119) | 57.9 (54-64) |
| `D.b=i` | 116.4 | 91.6 (61-102) | 62.7 (57-68) |
| `call_0_args` | 288.3 | 274.5 (270-354) | 318.8 (307-332) |
| `call_3_args` | 273.4 | 266.7 (248-363) | 349.3 (252-396) |
| `D.m0()` | 256.5 | 267.8 (256-345) | 317.4 (271-409) |
| `x=L.3` | 131.9 | 79.6 (68-80) | 62.9 (62-64) |
| `istype` | 158.9 | 107.4 (95-118) | 85.5 (83-87) |

(The `off` column is from the before run; the after run's `off` was 58.7, 90.5, 90.6, 122.9, 107.5, 119.1, 289.4, 354.9, 292.3,
117.8, 258.7: the machine was shared.) Straight-line code is now 9-12 ns a statement against 60-120 interpreted. Calls are not
faster: the frame push and pop are the interpreter's own, and they are the call's cost.

**Paired boots** (focus11, interpreter CPU seconds, 3 pairs, off / on):

| set | Atoms CPU | Init CPU | per-pair Atoms gap |
|---|---:|---:|---|
| top 40, before (aot-2) | 28.19 / 29.11 (+3 %) | 54.14 / 56.48 | |
| top 40, inline jumps and no per-op checks | 26.68 / 28.30 (+6 %) | 51.30 / 54.59 | +1.9, +1.6, +2.0 |
| top 40, + stricter number guess, counters, call borrow | 25.25 / 26.91 (+7 %) | 50.44 / 52.62 | |
| top 300, before (aot-2) | 30.32 / 34.98 (+15 %) | 59.64 / 66.58 (+12 %) | +4.0 to +4.7 |
| top 300, after | 25.25 / 27.86 (+10 %) | 49.75 / 53.89 (+8 %) | +3.56, +2.61, +2.98 |

The top 40 runs with no failed check and no fallback instruction, and is still 7 % slower. The run loop's hook is not the
cost: one proc installed against none, 27.44 / 26.87. pc samples of the top-40 pair (71.7 k off, 76.4 k on): the run loop and
`step` lose 1.6 k samples; the gain is spread over the interpreter's own functions (`Value::clone`, `Arc::clone`, the reclaim
pass's `live`/`find_holder`/`decide_batch`, `Vec::push`) at 0.1-0.3 % each. That reads as more work or worse locality in the
shared code, not a hot spot in the bodies. Not found yet.

Where the boot's time goes on (top 300, the boot log's `aot transitions`): 17.3 M frames entered a body. 8.7 M calls ran
direct (`call_direct`); 2.49 M calls from a body went to an interpreted callee (declined: the body leaves, and is entered
again at its pc when the callee returns), 2.28 M interpreted calls went into a body, and the returns mirror them. So about
9.5 M frame switches cross between a body and the interpreter, each paying the body's entry (the reclaim check, the dispatch
on the pc) on top of the run loop's switch. Straight-line code gains 50-100 ns a statement; a crossing loses part of it. The
call micro-benchmark puts a direct call at or slightly above the interpreted one (318 against 288-289 ns, the rounds spread
±10 % on a shared machine), so calls are not where the body gains, and the boot's code is call-dense: the top 300's bodies
run a few statements between calls. That is the open cost; point 6 (native calls without the frame's value-stack copy) is
the lever, not more per-instruction work.

**The state digest needs the same bake cache on both sides.** The first digest of this lane differed by 443,536 lines,
from `/datum/shared_cache` counters (builds 10 off, 8 on) onward, and a proc bisect (`aot_bisect.py`, one digest per step)
narrowed to the first proc in the list whatever was in it. With no proc installed the on side still differed, and so did
off against off: the off side had started with no `tmp/human_bakes` and built them, the on side found them. Both sides
then ran with the cache warm: equal. `digest_pair.sh` now gives each side the same `tmp/human_bakes` the first side
started with, as it already did for `data/persistent`.

**Proofs on this emission** (top 300 for the digest and the census):
- Corpora (`aot_corpus_proof.sh`, 1,402 bodies): host 586 and sight 326 snippets identical off and on, the interpreter
  corpus 2,491 lines identical with 1,127 procs generated.
- State digest at the end of init (`DUMP=1`, `BWORLD_MAX_TICK=40`, both sides with the same bake cache): equal except the
  clock readings and the timing tables.
- Census, the first 600 normal-tier tests (off, then on): the off world was cut at its cap after 562 rows, the on world
  after 589; on the 562 both have, 546 pass and 16 fail on both sides, no status changed. `dx_work_enrol_ancestor_walk`
  fails on both with a different count (29 types off, 30 on), as in aot-2 (it moves with how much time-sliced work ran).

**Decision** (overnight): landed. The boot is still slower on (+10 % on the top 300, against +15 % before), so the set is
not widened; the micro-benchmarks gain 2-3x on straight-line code and the proofs hold.

## Step 1b (aot-3, after the landing)

**The stricter number guess dropped every `for` loop counter.** `for(var/i = 1; ...)` compiles to `PushNull; SetLocal(i);
PushNum 1; SetLocal(i)`, and the null store failed the every-store rule, so the counter went back to the frame: after the
master merge the micro-benchmark read `x=y+i` 58 ns (was 10.4 before the rule). A null store that a number store overwrites
at the next two instructions (neither a jump target) is dead and no longer counts. `x=y+i` is 13.7 ns again (off 132.7,
a loaded machine), `x=y` 11.7.

**Crossings, counted.** The boot report prints the interpreted procs at a body's boundary (`aot crossing`, every row under
`BWORLD_AOT_TRACE`): an interpreted callee of a body, or an interpreted caller of one (`AotState::crossings`). The top 300
cross 4.77 M times, spread thin (the top 25 procs are 1.4 M). Adding those 25 to the set (325 procs) took the crossings
to 3.62 M and the direct calls from 8.7 M to 10.2 M; its three pairs ran on a loaded machine (Atoms CPU 29.16 / 30.42,
per-pair gaps +1.8, +2.0, +0.5 s) and show no clear gain. The call micro-benchmark with the callee interpreted against
generated (`nof0` against `all`, 3 rounds each: 298-333 against 267-353 ns) puts a crossing within the noise, a few tens
of ns: 4.77 M crossings are a few tenths of a second, not the gap.

**Where the micro-benchmark is slower on:** `new_datum_drop` 1.15, `new_datum_del` 1.40, `L+=i` 1.25 (3 rounds, wide
spread on a loaded machine). Each drops a reference in the loop body (a reclaim comes due) or calls into a host op that
may push a frame (`NewNoArgs` is a may-call op). Not explained yet.

**Not the reclaim pass either.** The boot report counts reclaim work now (`reclaim:` line, `Counters::rc_work`). One top-300
pair: 8,334,879 passes off and 8,333,163 on (1.887 M batched on both), 12.05 M values decided on both, 88.9 M and 88.8 M
kept entries looked at. The pc samples' rise in `live`/`find_holder`/`decide_batch` is not more passes or more values;
together with the counts above (failed checks 49.5 k, crossings a few tenths of a second, reclaim equal), the on side's
extra 2-3 s CPU on the top 300 is not work it does in addition. Still open; the next things to measure are cache and branch
behaviour (hardware counters are not available to this lane on Windows without a profiler driver).

Top 300 with the dead-null fix, 3 pairs: Atoms CPU 27.11 / 30.39 (per-pair gaps +2.9, +3.3, +5.9 s on a loaded machine;
failed checks 49,500, as before the fix). The fix is a loop gain, not a boot gain.

**Proofs on step 1b** (top 300): corpora identical (host 586, sight 326, interpreter 2,491 lines with 1,127 procs). The
census, first 600: off 600 rows, on cut at its cap after 467; on those 467 no status changed, 452 pass on both, and the
message differences are form only (the on rows came from the log) plus the known `dx_work_enrol_ancestor_walk` count (28 off,
30 on). The digest first differed by one object id from `/datum/system/research` on; off against off was equal, and a proc
bisect's first check (all 300 on, in the off side's out dir) was equal too: the two sides of the first pair had started
from different `tmp/` contents (the bake reset covered only `tmp/human_bakes`). `digest_pair.sh` now gives each side the same
`tmp/`.

## Is it capacity? (aot-4, 2026-12-08)

Hypothesis from the brief: the bodies and the helpers' monomorphised copies fill the instruction cache, iTLB or branch-target
buffer, and the interpreter, which still runs everything else, slows down. Experiments, with no hardware counters (no admin
rights, so no xperf PMC; `typeperf` has no cache or branch counters):

**Sizes** (the top-300 build's pdb, `llvm-pdbutil dump -symbols`): bodies 2,346,413 bytes in 4,374 functions for 300 procs
(49,355 instructions, about 48 bytes an instruction); the top 20 alone are 282 KB, the top 160 1.49 MB, a random 160 of the
300 1.26 MB. The aot helpers are 57 instances and 137 KB (`xk` 34 copies, 56 KB; `fallback` 33 KB; `step_other` 31 KB). The
run loop is 48 KB, `step` 136 KB. An emitted op is about 22 bytes of machine code (two moves, a call, a compare, a branch);
bodies are large because of their instruction count, the number runs and the duplicated block heads, not inlined helpers.

**Threshold curve** (one top-300 build; on side `BWORLD_AOT=@<set>`, off side `BWORLD_AOT=0`, 3 concurrent pairs each,
focus11; init CPU = interpreter thread CPU to "Initializations complete"; the off-against-off control gives the harness's
bias, +0.4 s mean):

| set | body bytes | frames entered | crossings | init CPU gap, mean less control | per-pair init gaps |
|---|---:|---:|---:|---:|---|
| top 20 | 0.28 MB | 2.26 M | 1.90 M | +1.3 s | +1.8 +1.9 +1.7 |
| top 40 | 0.54 MB | 3.42 M | 2.88 M | +0.4 s | +2.8 +3.0 -3.3 |
| top 80 | 0.93 MB | 6.82 M | 4.63 M | +1.6 s | +1.2 +2.1 +2.6 |
| top 160 | 1.49 MB | 9.72 M | 5.61 M | +2.7 s | +4.5 +3.5 +1.4 |
| random 160 | 1.26 MB | 9.03 M | 6.03 M | +3.2 s | +3.6 +3.8 +3.5 |
| top 300 | 2.35 MB | 12.66 M | 4.71 M | +3.8 s | +4.2 +4.4 +4.1 |
| none (control) | 0 | 0 | 0 | 0 | +1.2 +0.1 0.0 |

No knee: a rising line with an intercept, as well explained by the work the bodies do as by their bytes. The second
yardstick, interpreter CPU from init complete to exit (the 11 focus tests and the ticks to the cap, the same work on both
sides), is slower on too: +6.5 % for the top 300 (22.95 / 24.45 s), +4.6 % for the random 160, +1.3 % for the control.

**The test that decides it: pc samples by containing function** (one top-300 pair, `BWORLD_PCSAMPLE=1`, each sample assigned
to the function whose pdb range holds it). The out-of-line functions both sides share (the list store, field reads, hashing,
`Value` drops, everything outside the run loop and the aot code) do identical work off and on, so interference would show as
more samples there:

| group | off | on | change |
|---|---:|---:|---:|
| run loop, `step`, `exec` | 19,325 | 9,952 | -9,373 |
| bodies | 0 | 3,452 | +3,452 |
| aot helpers | 307 | 11,037 | +10,730 |
| everything else (shared work) | 56,202 | 56,943 | +741 (+1.3 %) |

The shared work does not get slower: **not capacity**, as far as sampling can tell. The gap is the replaced work itself:
what the run loop did in about 9.4 k samples, the bodies and helpers do in about 14.5 k. The helpers are the cost: `slow`
1,975, `xk` Generic (K=0) 1,628, `xk` GetLocalField 580, GetGlobal 562, GetArgField 538, `call_direct` 509, `line` 508,
`test` 430, ... The cheap helpers' fast paths take numbers only, and boot code is objects, lists and texts, so its locals,
arguments, tests and negations went helper -> `slow` (out of line, `#[cold]`, a dispatch on the op) -> the `op_*` method,
where the run loop has one inlined dispatch. Experiments 3 and 4 (cold-block splitting, layout) address capacity and are not
run.

**What was tried against the helper cost** (pc-sampled top-300 pair each, then 3 timed pairs on the same quiet machine):

- `slow` inlined into each cheap helper, `op` a constant (`#[inline(always)]`, was `#[cold] #[inline(never)]`): the helpers'
  samples fell by about 800 (`slow`'s 1,975 became about 540 more in `get_local`, `set_local`, `get_arg`, `test`, `not`).
  Alone it was no measured boot gain (init gaps +4.8, +3.9, +5.0 s); kept, since it is the cheaper path for the boot's values.
- **Forward jumps call the block function** (`aot-gen`: `forward()`). The bodies spent 1,249 of their 3,182 samples in the
  dispatcher: every forward jump and every fall-through into the next block function returned its pc to the body's `loop {
  match pc }` and was dispatched again. Now a forward jump or a fall-through to an entry of another block function is a call
  of that function (`return b_<shape>_<g0>(cx, t)`); a back jump still returns to the dispatcher (a call there could recurse
  without bound in a loop), a jump inside its own block function is `continue 'top`. The call chain is bounded by the block
  functions of one body. Body samples 3,452 to 2,593; total samples on/off +3.1 % (was +7.2 %). Three timed pairs (top 300):
  init CPU 48.17 / 51.59, 47.00 / 49.92, 46.92 / 48.92 (gaps +3.4, +2.9, +2.0 s; median +6.2 %, was +8.5-9.1 %); post-init
  CPU 22.52 / 23.07 median (+2.4 %, was +5.8-6.5 %). Still slower on than off.

Where the remaining helper time goes (hot addresses in `xk<0,1>`, the Generic op, 1,506 samples): the loads of `fast[pc]`'s
tag and `code[pc]`'s opcode and the moves of `exec`'s result after the call. The run loop walks `code` and `fast` in order and
keeps them in cache; a body touches them only at its out-of-line ops, so each such op pays a data-cache miss on its
instruction. `xk<13,0>` (GetLocalField, 2,848 bytes) saves eight registers and a 0x148-byte frame, and computes
`Vm::frame(fib)` (the frame vector's last, a multiply by 0x1b0, a null test) again for each access.

**The three micro rows of step 1b** (`new_datum_drop`, `new_datum_del`, `L+=i` slower on) do not reproduce. The landed emission
(aot-3 step 1b), 3 alternating rounds on a quiet machine: `L+=i` 289.0 off / 209.0 on ns, `new_datum_drop` 672.9 / 426.3,
`new_datum_del` 843.2 / 725.8; with forward calls 323.7 / 203.6, 576.3 / 459.8, 783.1 / 701.4. The step-1b rows were three
rounds on a loaded machine with a wide spread; all three are faster on.

**Decisions (aot-4, overnight):**
- Cold-block splitting and layout (points 3 and 4 of the brief) are not run: they reduce code bytes and their placement, and
  the samples show the shared code does not slow down when the bodies are in (+1.3 %, within the control's +0.4 s). The cost
  is per op, not per byte.
- The micro rows of step 1b need no fix (they do not reproduce; above).
- Landed: `slow` inlined and forward block calls, with the corpora, the digest and the census on this emission (below).
- Not landed, not started: per-proc keys, direct field slots and widening to 632. The brief gates them on ON being at least
  equal on boot, and it is not: the top 300 are still +2.0 to +3.4 s init CPU (+6 %) and +2.4 % after init.
- The gap that is left, plainly: the boot's code is object, list and text work, so most of a body's instructions are
  out-of-line ops (an `xk` or a cheap helper's object path). Each costs a call with a large prologue (up to eight saved
  registers and a 0x148-byte frame for the field ops), the frame looked up again per access, and a data-cache miss on its
  `code[pc]` and `fast[pc]` entries, which the run loop has in cache from walking them in order. Per replaced instruction the
  bodies and helpers take about 1.2x the run loop's samples (12.2 k added against 10.0 k removed in the forward-call pair). The number runs
  that make the micro-benchmark 2-10x faster are a small share of the boot. Removing the `fast[pc]` tag test from the
  Generic `xk` would save one of the two loads; it is about 2 % of the helper samples and was left (small gain).

**Proofs on this emission** (forward block calls and inlined `slow`; top 300 for the digest and the census):
- Corpora (`aot_corpus_proof.sh`, 1,403 bodies): host 588 and sight 326 snippets identical off and on, the interpreter
  corpus 2,491 lines identical with 1,127 procs generated.
- State digest at the end of init (`DUMP=1`, `BWORLD_MAX_TICK=40`): equal except the clock readings and the timing tables.
- Census, the first 600 normal-tier tests (off, then on, each in a test-world slot): the off world was cut at its cap after
  549 rows, the on world after 466; on the 466 both have, 451 pass and 15 fail on both sides, no status and no failure
  message changed. A first on world stopped after 377 rows with "memory allocation of 1048576 bytes failed": the machine's
  commit charge was at its limit (98.1 of 98.2 GB, held by other processes); the rerun's world peaked at 3.4 GB private.

## Fixed field positions (aot-5, 2026-12-08): design

**Goal.** A generated body reads and writes `x.name` at a slot written into its code as a constant, where the receiver's class
is statically proven, instead of going through the field cache (a site entry, a type-range guard, a refill on miss) at
run time. The user's ruling: a type is used only where static analysis proves it; no asserts and no run-time type checks
are added to get one.

**One layout, fixed per type by the image.** The slots are already a pure function of the program: `TypeTable::build`
(bworld `types.rs`, with the builtin defaults of `names.rs`) gives each type its parent's slots and then its own new variables
in name-id order, so a variable keeps one slot in the whole subtree of the type that first has it, and nothing at run time
moves it. What is missing is a way for the generator to compute it without the host. The layout code moves, unchanged, into
`rustydream-image` (`layout::types`, `layout::names`); bworld uses it from there (its object storage is still the only copy of
the state, indexed by these slots), and `aot-gen` builds the same table from the image it generates for. The host's rule
for which `(type, name)` pairs are plain stored variables (not a computed built-in, not `visibility` on an atom, not an
area's `x`/`y`/`z`, the writes with side effects) moves with it as one function, `stored_field(types, ty, name)`, called by
the host's `field_slot` and by the generator; the interpreter's own exclusions (`vars`, `parent_type`, names declared
`var/global`, `/regex` objects): the name rule is one function, `fieldic::uncached_name`, that the field cache and
`aot::Layout::direct` both call, and the generator leaves out any class whose subtree meets `/regex`. No second table exists
at run time.

**Where the receiver is proven.** The type inference table (`runtime/docs/type_inference.md`, `R` rows) lists each field
read, write or call whose receiver is, on every run, an object of one class (or a subtype) or null. The generator reads the
table written for the same image (`aot-gen --infer <table>`). A field site of a body becomes direct when its row exists and
`stored_field(class, name)` gives a slot: every type under the class stores the name at that slot, by the prefix rule. The
direct helper does what the interpreter's op does (the Cache register, `live()`) and reads `slot` of a live object; a null
receiver, a deleted object or a slot past the object's storage takes the op's own path, which raises the same error or
answers the same value. Those are the op's semantics and memory safety, not a type check. Sites with no row keep the
guarded field cache path unchanged.

**What invalidates it, and the key.** Two things:
- The proof is about the whole program, not the proc: a change anywhere (a new caller, a new write) can widen a receiver.
  A body with a direct site carries the **program fingerprint** it was proven on (`aot::program_fingerprint`: every proc's
  shape hash in proc order and `ProgramImage::data_fingerprint`, a hash of the image's types, globals, map instances and
  strings), and installs only on a program with the same fingerprint (`[aot] ... N with direct fields (N left off)`). Bodies without a direct site keep the per-proc shape key (they survive unrelated edits).
- The layout code itself (a rule change between generating and running): each body lists its direct sites as
  `(class path, name, slot, write)`, and the install recomputes each with `Layout::direct` (the host's table, built by the
  same code); any difference and the body is left off (`BWORLD_AOT_TRACE=1` names it).

**Counts reported:** field sites in the top-300 bodies (static), how many have an `R` row and become direct, and how many
would with typed receivers (a local, argument or field whose declared type resolves the slot, the receiver kinds the
`typed_contracts.md` change would make proven).

## Fixed field positions: results (aot-5, 2026-12-08)

Top 300 procs by boot self time (`aot_select.py --share 0.95`, first 300 lines; profiled boot of the plain build), the
type-infer table of the same `fluffstation.test.dmb` (`type-infer --run today --table`: 47,672 `R` rows).

- **Field sites** (static `GetLocalField`/`GetArgField`/`GetSrcField`/`GetCacheField`/`Set*Field` forms in the 300 bodies):
  1,449. **Receiver proven** for every proc sharing the body's shape: 401. **Direct**: 385 (`Layout::direct` refuses the 16 others:
  an excluded name, a write with side effects or a computed built-in); 41 bodies carry direct sites and are pinned to the program. **Would be direct once fields are
  typed**: 277 more `src` sites, where the proc's owner type gives a slot (an upper bound for `src`, proven today only where a
  row exists: `call(obj, proc)` enters a proc with any `src`). The image keeps no declared types for locals and arguments, so
  their typed count is not known from the image.
- **Install**: 300 bodies, 328 procs installed, 41 with direct fields, 0 left off (the generator's dmb and mkimg's
  `game.img` give the same fingerprint).
- **Paired digest** (`PAIR_VAR=BWORLD_AOT digest_pair.sh`, `BWORLD_MAX_TICK=12`, `DUMP=1`, init and tick 10): 1,164,049
  lines compared, equal except clock readings and timing tables (`static_compile_us`, the init-phase cost lists, log header
  timestamps); the hashes differ only by those.
- **Boot, top 300**: 3 serial pairs (`PAIR_SERIAL=1`, one build, `PAIR_ENV_A=BWORLD_AOT=0`), under the desktop throttle
  (cargo on 4 cores, below-normal priority; not comparable with earlier sections). Medians off/on: Atoms 27.99/27.86 s,
  init complete 39.23/39.24 s, init CPU 42.53/43.56 s (+2.4 % on), wall 81/80 s; 11/11 tests passed on every boot. The spread inside a
  side (init 33.9-44.6 s on) is larger than the off/on difference: direct fields alone do not close the gap; the remaining
  per-instruction cost is the generic helpers around them.
- The WIP commit carried over from the paused aot-5 lane (per-proc op counts, `PAIR_SERIAL`) lands with this one: the serial
  pairs above use it.

## Widening, attribution and build time (aot-6, 2026-12-09)

**Widening is flat.** One profiled boot (plain interpreter, `aot_select.py`) gave the lists; each width was generated with
the type inference table stripped of its `P` rows (so only coverage changes; direct fields from the `R` rows stay on), built
(cargo pinned to 4 cores, below normal, one cargo build on the machine, `CARGO_BUILD_JOBS=2`), and booted in 3 serial pairs
of one binary, `BWORLD_AOT=0` against on (`pair_boot.sh`, `PAIR_SERIAL=1`). Init CPU is the interpreter thread's CPU to
"Initializations complete"; the off medians drift between widths with machine load, so only on/off within a width compares.

| width | bodies (procs installed) | boot self time | init CPU off / on (medians, ranges) | on/off | declined (gen->interp) | interp->gen calls | direct calls | gen / cargo | generated / explore |
|---|---|---:|---|---:|---:|---:|---:|---|---|
| 300 | 301 (301) | 93.1 % | 52.09 (50.48-52.34) / 55.14 (54.83-62.67) | 1.059 | 2.88 M | 2.74 M | 9.75 M | 10 s / 123 s | 7.3 MB / 32.5 MB |
| 632 | 634 (645) | 97.3 % | 54.31 (53.50-55.78) / 57.28 (56.77-58.77) | 1.055 | 1.22 M | 1.67 M | 14.3 M | 10 s / 212 s | 12.7 MB / 34.8 MB |
| 1,500 | 1,505 (1,571) | 99.5 % | 56.83 (56.45-57.11) / 60.22 (59.64-61.30) | 1.060 | 0.68 M | 1.52 M | 16.9 M | 12 s / 411 s | 37.4 MB / 43.3 MB |

The plain build is 29.4 MB. Widths 3,000 (99.9 %) and 7,190 (every proc the boot runs) were not run: the curve is flat while
crossings fall by three quarters, so they are not the cost. A call from a body to a body is direct (`call_direct` runs the
callee's body on the native stack; the run loop's call counter shows gen->gen 0); a call to an interpreted proc is declined
to the run loop. No wider set is landed.

**Where the bodies lose time** (width 300, three sampled pairs, `BWORLD_PCSAMPLE=1`, samples grouped by containing function;
the first pair's on boot was disturbed, wall 140 s against 113 s, and is not used). The quietest pair (init CPU 57.98 / 60.50 s):

| group | off | on |
|---|---:|---:|
| run loop (`run_loop`, `exec`, `step`) | 17,507 | 8,120 |
| bodies and aot helpers | 291 | 11,880 |
| shared code | 44,296 | 43,140 |

Shared code is not slower with the bodies in (equal or lower in both clean pairs): no code-size or cache effect. The replaced
work costs 1.27x the run loop's. Of the 11,880: the generic per-instruction helper `xk` 4,837 (41 %; its `Fast::Generic`
instance alone 1,662, the interpreter's whole `exec` behind a call), the cheap helpers' object paths (`get_local`, `get_arg`,
`set_local`, `test`, `not`) 2,631 (22 %), the bodies' own code 2,615 (22 %), entry and exit (`call_direct`, `back_edge`) 520
(4 %), statement markers (`line`) 418 (3.5 %), direct field helpers 344 (3 %), the install's shape hashing 313 (2.6 %), the
`Cx` drop glue at every exit 151 (1.3 %), deopt checks 1. Each op is a call whose callee re-reads the frame through `cx` and
loads its decoded form and tag; the run loop does the same op inline with those in registers.

**Fixed costs removed:** the shape and program hash mixes a word per step (was FNV, a byte per step; `Mix` in `aot.rs`), and
`Cx::out` is `ManuallyDrop` (every exit takes it). Width 300, 3 serial pairs: init CPU 54.95 (51.92-56.89) / 58.02
(55.58-58.25), on/off 1.056 against 1.059: the removed samples (about 460) are inside the boot's spread.

**These boots ran without resources** (found 2026-12-10): every aot-6 boot above (the profiled boot the lists were selected
from, the width curve, the attribution pairs, the hash-fix pairs) logged 2,700-2,970 `resource ... has no bytes` runtime
errors: the shell exported `MSYS_NO_PATHCONV=1`, so `BWORLD_RSC` reached `explore.exe` as `/e/...`, which does not exist, and
bworld ignored the missing `.rsc`. Both sides of each pair ran the same reduced workload (icon work fails early), so the
on/off ratios compare like with like, but they are not the real boot's; the numbers from the split on (below) are re-measured
with the `.rsc` loaded (no such error in the logs).

**Build time** (`cargo --timings`, width 300, same cap): `game-aot` front end 27.9 s (type-checking 7.3 MB of generic
source, one thread), then `bworld` codegen 78.3 s (the bodies are generic over the host, so `bworld`, which instantiates
`entries::<World>()`, runs LLVM over all of them mixed into its own 256 codegen units), then the `explore` link 4.3 s. The
three run one after another. The levers: bodies concrete over the world and split into several crates (front ends in
parallel, an unchanged crate not rebuilt), and less emitted source per instruction (about 150 bytes now: a comment line and a
call-compare-return per op).

**Split build (aot-6, landed).** Eight shard crates and one helper table per host (`Building`, "Shards"). Same cap (cargo on
4 cores, below normal, `CARGO_BUILD_JOBS=2`, one cargo build on the machine):

| case | one crate | 8 shards + helper table |
|---|---:|---:|
| width 300, one proc added | ~110 s | 38.6 s (its shard 21 s, `game-aot` 2.6 s, `explore` link 11.4 s) |
| width 300, every body regenerated | ~110 s | ~92 s |
| width 1,500, full build (cargo wall) | 411 s | 363 s |

**64 shards, every proc (aot-7).** At the full width (7,230 procs selected, 7,186 bodies) the eight shards could not be built:
two rustc at a time fit in memory (3 to 14 GB each) and the build passed its 80-minute cap with one shard of eight done. With
64 shards and the 16-value cap on values in hand (`MAX_IN_HAND`; before it one body of 472 text constants took over 27 GB of
rustc), 53 rewritten shards, `game-aot` and the examples built in 13 min 27 s (cargo on all cores, normal priority,
`CARGO_BUILD_JOBS=6`); `explore.exe` is 240 MB. The r300 list's build, the same layout, took 71 s.

What got worse: the `explore` link (4.3 s to about 12 s: nine more rlibs of generated code), and `bworld` compiles the helper
table once (about 137 s of its codegen, paid only when `bvm` or `bworld` change, not when bodies do).

**Bodies through the table are no slower** (width 300, 3 serial pairs each, the `.rsc` loaded, no `no bytes` error on any
boot; init CPU medians off / on): split 46.48 / 52.48 (1.129), the one-crate build of the same list 43.59 / 50.44 (1.157). The
on-minus-off gap is 6.0 s against 6.9 s. With resources the gap is larger than the resource-less boots showed (1.06): the bodies
lose about 6 s of interpreter-thread CPU at width 300.

## Values in Rust locals, proven numbers, every proc (aot-7, 2026-12-10)

**Inline ops.** The cheap ops' common cases are written into the bodies (`#[inline(always)]` dispatchers in `aot.rs`, "The cheap
ops, in place"): a read of a local, argument, `src` or global that is a number, null, a live object, a list or a text; a text
constant; a number or null stored over a number or null; `Test`, `Not`, `IsNull`, `Pop`, `JmpOr`/`JmpAnd` of a value with no
drop glue; `Cmp`/`Arith` of two numbers; `Line` when no pass can become due. Anything else calls the op's helper through the
table, which runs the op's method and the reclaim check. Nothing an inline case does can mark a pass due.

**Values in Rust locals** (`aot-gen` `Virt`, `Ent`). Inside an arm the operand stack is Rust locals: `f32` expressions for
numbers, `Value` locals for the rest. Reads (`read_local`, `read_arg`, `read_src`, `read_global`, `text`, a direct field read
`field_in_hand`) make the value the op would push; `SetLocal` (`store_local`), `Test`, `Not`, `IsNull`, `Pop` (`discard`) and
the number ops take it from there. The frame is written as each op writes it (locals, the flag register, the Cache register),
never later; only the operand stack is held. The values are pushed, bottom first, before any op that runs through a helper
(which reads the fiber's stack), before a failed check interprets its instruction (`deopt`), and before a reclaim pass: after
an op that can mark one due (a store, a `Pop` of an object or list, `Line`, a field read that moved the Cache register) the body
checks, and with values in hand it pushes them, sets the pc to the next instruction, runs the pass (`settle`) and goes on from
the dispatcher there, so the pass sees the stack the interpreter would have. A `Jz`/`Jnz` right after a `Test` in hand branches
on the Rust local (the register is written too).

**Proven numbers** (the type table's `P` rows, `type-infer --table`; `today.table`). An argument or local whose kind is
number-or-null for every proc of the body's shape joins the guessed number locations: its reads are `f32` in the run. Every
read is still checked (a null fails the check and the instruction is interpreted): a check is one compare on a value the
read loads anyway, and it keeps a wrong table from becoming wrong behaviour. Locals are never "number" alone in the table
(every local starts null).

## Proven fields and globals, writes from the hand, ranking what runs out of line (aot-8, 2026-12-10)

**The seeded table.** `analyze sem typed-locations --with-tests --out FILE` writes the declared and annotated kinds of fields,
globals, locals and returns; `type-infer --typed FILE` starts the solve from them. On the test image it proves 6,145 number fields
(5,805 unseeded) and 24,244 number arguments and locals (24,058).

**Number fields and globals as `f32`.** The table's `F` rows (field by root type and name) and `G` rows (global by
`ProgramImage::global_keys`, which moved into the image crate so the generator and `type-infer` share one key list) mark a location
number-or-null. A direct field read whose name is number for every class of every proc of the shape (`Receivers::number_field`
walks the parent chain) is `aot::field_num`; a `GetGlobal` of a number global is `aot::global_num`. Both give an `f32` in hand, and
both are checked: a null or anything else fails and the instruction is interpreted.

**Writes from the hand.** A direct `Set{Src,Local,Cache}Field` with its value in hand stores it with `aot::field_put` (the slot,
the Cache register, the type-inference note) instead of pushing it for the helper; a receiver that is not a live object with that
storage pushes the value back and interprets the op.

**The helper table is one load.** `World::aot_ops()` is `#[inline]`: a body's call through the table reads the static's address
instead of calling into `bworld` first (0.29 s of the full-width boot).

**`GetFlag` decoded.** Opcode 0x36 has its own decoded form (`Fast::GetFlag`, tag 50) and is read in place as a number from the
frame's flag register (every `Test` in hand writes the register too).

**Ranking what runs out of line.** `aot-gen --ops-out FILE` lists each instruction a body runs through the helper table (`shape
pc tag opcode`). Sharing each body's interpreted self time over its out-of-line ops ranks them (an upper bound per op): CallGlob,
End, ListGet, Ret, the unproven field reads, the `Generic` GetVar, CallMethod, Format, NewList, the iterator ops, SetVar, GetFlag.
Calls, returns and host built-ins cannot be written in place (they push or pop frames, may sleep, or the work is the host's):
the most they can lose is the dispatch in front of them. The rest are not written yet.

**Results (full width, one serial pair; all 16 cores, NORMAL priority, `CARGO_BUILD_JOBS=6`).** Init CPU 50.25 s interpreted, 55.66 s
compiled: 1.108 (aot-7 full width: 1.278, but its interpreted side was 43.55 s; the compiled side is the same 55.66 s, and single
interpreted boots ranged 43.5-53.9 s this session). 7,186 bodies, 7,888 procs installed, 17.3 M direct calls. The full-width build
(every shard, the emitter changed) took 1,216 s. Bucketed by how often their procs ran, every body's own code costs far less than
its procs' interpreted self time (bodies run once: 0.13 s against 10.46 s; run 1000+ times: 3.48 s against 40.2 s), so the loss
is the out-of-line ops and the calls, not cold bodies. The `Generic` opcodes run most (interpreted boot): IterNext 8.9 M, PushVal
of a non-scalar constant 6.6 M, GetVar 5.6 M, GetFlag 4.5 M (decoded now), SetCacheJmpIfNull 3.6 M, Length 2.0 M, IterLoad 1.9 M.

**Which bodies never sleep (aot-8, toward native bodies).** `aot-gen --sleep --sleep-out FILE` lists each selected proc as
`straight` or `may-sleep`. The analysis narrows by what it can see (`sleep.rs`: `..()` and `src.f()` by the owner's type,
constants under `new` and `call()()`, the invoked operator names), and still clears only 610 of the 7,230 full-width procs (603
bodies, 10.5 % of the calls into them). The roots are real: 81 procs with a sleeping opcode (`stoplag`, the kernel loop,
prompts) and 264 `call(obj, name)` with a run-time name, and the framework's callbacks (`call(target, PROC_REF(x))` with the
reference in a variable) reach every definition of every referenced name, so `/datum/New`, `/atom/Entered` and the operator
procs all may sleep. A sound static "never sleeps" does not cover the hot code of this game.

**More ops in place (aot-9).** Five more opcodes have decoded forms, the interpreter's `exec` arms calling the same `Vm` methods:
`PushVal` of a type path or other non-scalar constant (`Fast::PushConst`, a value in hand from `aot::const_value`),
`SetCacheJmpIfNull` (`Fast::SetCacheJz`: with the value in hand the body sets the Cache register, puts the frame's pc where the op
goes, runs the pass check and jumps in place), `PushCache`/`PopCache` (the Cache register's save stack, values stay in hand) and
`IsText` (in hand). Full width, one serial pair (16 cores, NORMAL, `CARGO_BUILD_JOBS=6`): init CPU 47.83 s interpreted, 52.53 s
compiled (1.098; the compiled side was 55.66 s in aot-8); build 1,078 s.

## Native bodies: the stack, the scheduler and what a call costs (aot-10, 2026-12-10)

The design being prototyped: every body is one plain Rust function (values in, `Result<Value>` out), and a sleep anywhere in a
native call chain puts the whole native stack aside. Step 1 (landed here) runs every scheduler slice on a stack of its own; the
emitter is unchanged.

**The stack (`bvm/src/stack.rs`, Windows).** A `Coroutine` runs a body on a pooled OS fiber (`ConvertThreadToFiber` once per
thread, `CreateFiberEx` with 64 KB committed and 8 MB reserved, `SwitchToFiber`); `Suspend::suspend` yields; dropping an unfinished
one resumes it with `Wake::Cancel` so it unwinds, and a panic on the stack is raised again on the resumer's. A pooled stack's
start routine loops over jobs, so a finished coroutine gives its stack back without a `DeleteFiber`. No crate is vendored for
this. Costs (`stack::tests::stack_costs`, lane profile): resume and suspend 78 ns the round trip, a pooled start to end 94 ns, a
new stack 7.8 us (once per pool growth).

**Step 1: every slice on its own stack.** `Vm::run` runs its slice inside a coroutine (`run_here` is the old body); the slice runs
to its end before `run` returns, so nothing suspends yet. The direct-call stack guard (`AotState::enter_stack`) measures from the
new stack. Full width, three serial pairs, both sides on the new scheduler (16 cores, NORMAL, `CARGO_BUILD_JOBS=6`, another lane
building): init CPU interpreted 50.03 / 45.31 / 49.06 s (median 49.06; aot-9's one interpreted pair was 47.83), compiled 51.20 /
54.09 / 48.89 s (median 51.20; aot-9 52.53): 1.044 on the medians. At 94 ns a slice the scheduler change is below the noise.

**How many fibers are suspended at once.** The boot line now reports the most fibers suspended in the middle of their code at
once (a sleep, a yield, a nested call that slept; not a spawn that has not started) and the deepest: an interpreted boot to tick
59,998 peaks at 3, the deepest 34 frames. So a pool of a few stacks covers a boot; deciding per fiber whether it needs a stack
of its own is not worth a rule.

**What a native-to-native call costs** (`aot::call_cost::native_call_parts`, `AOT_BENCH_DMB` = the micro-benchmark build, lane
profile, 4 M calls each):

| part | ns |
|---|---:|
| the interpreter's frame push and pop (`push_frame`/`do_return`), no arguments | 141.6 |
| the same with 3 number arguments | 160.7 (19.1 for the copies) |
| the pc write | 1.1 |
| a native call, plain return | 3.0 |
| the same through `Result<Value, Trap>` and `?` | 10.2 (7.2 for the check) |
| a light frame (proc, pc, src, usr, a slot base; slots from a per-fiber bump region), 3 arguments | 24.6 |

The frame is the call's cost: a call micro-benchmark row is about 300 ns interpreted or direct. The error check's 7 ns is the size
of `Result<Value, Trap>` (a `String` inside `Trap`); a boxed trap makes it a register return.

**Reclaim points stay where they are.** The pass runs at every statement boundary when the zero table has entries
(`Vm::statement_boundary`), because `Del()` of a value let go must run before the next statement (`lifetime.rs` module doc;
DreamDaemon frees at once, and the corpora print the order). Moving the check to back-edges and calls would change what the
proofs observe, so a native body keeps the check at each statement (one test of `zero.is_empty()`), and object values stay in
their frame slots: a Rust local holding one is a borrowed copy that dies at the point; nothing is stored back.

**Control flow for the native emitter.** `aot-gen` checks each body's flow graph for reducibility (`reducible` in `aot-gen/src/lib.rs`:
dominators over the instruction graph, every retreating edge must go to a dominator; fall-through is assumed after anything but
an unconditional jump or a return, which only adds edges) and prints the count: 0 of the 7,186 full-width bodies are
irreducible. Every body can be emitted as nested `loop`/`if`/labelled `break`, with no state variable.

**One frame shape (aot-10, step 1b).** The light frame is the frame, for interpreted calls too: a frame's locals and arguments
live in the fiber's slot region (`Fiber::slots`; the frame keeps where its slots start and how many locals and arguments it has,
and the running frame's slots end the region, so growing a local or argument is an insert there), and what few frames use (the
`args` list, the Cache and key save stacks, the loop state and its saves, `try` frames) is a `Cold` part made on first use from a
pool (`Frame::cold`, `Vm::recycle_cold`). `src`, `usr`, `.`, the Cache and key registers, the eval register, the stack base, the
return mode and the frame clock stay inline. A positional call (`CallGlob`, a decoded method call) moves its arguments from the
value stack into the slots (`Vm::enter_stack`, `push_frame_stack`) with no vector. The frame readers (backtrace, `caller`/`callee`,
the reclaim scan, `refcount()`, the error dump, spawn's copy, a detached sleeper's split) read slots through `Fiber::locals_of` /
`args_of`. The frame is 224 B (was 432). Call parts after the change (best of five rounds, lane profile, a loaded machine): the
frame push and pop with no arguments 81-93 ns (was 109-142), with 3 arguments from the stack 98-127 ns (was 138-161); of a push,
the `Frame` struct itself is 26-37 ns and the locals copied from the proc's defaults 13-20 ns.

**A native call end to end against `call_direct`.** Same `.dmb` (the micro-benchmark build), same iteration counts, one loaded
machine: a native body for `bench_f3(a, b, c)` called from Rust (`aot::call_cost`: the arguments into its slots, the frame push
and pop through the interpreter's own `push_frame_stack`/`do_return`, the result back through `Result<Value, Box<Trap>>`) 167 ns;
today's generated caller with `call_direct` into the generated callee (`game-aot` test `call_cost`: the `bench_call3` loop less
the empty loop) 192 ns a call; interpreted 249 ns. The model frame (proc, pc, slot base, `src`, `usr`) is 26 ns with the same
three arguments: what is left of a native call is the general push and pop (the trace, census and profile checks, the defaults
copy, the reclaim walk over every place, the deleted-`src` check), which a native callee can do from what its body knows.
Full width, one machine shared with a game and other lanes' builds, the old build (step 1) and this one interleaved: interpreted
init CPU 49.21 s old against 49.28 s new (medians of two), compiled 69.29 against 71.49 (the compiled pairs ran under heavy load,
single boots 62.8-75.8 s, no conclusion either way). The proofs pass.

**Where the 3-argument push and pop goes, and the first cuts (aot-10, step 2).** Parts from `aot::call_cost` (best of five rounds,
lane profile, the machine 80 % busy with a game, so ±15 ns between runs): the push with 3 arguments is about 55 ns and the
return (`end_frame`) about 30 ns. Of the push, the `Frame` struct written and dropped in place is 20-23 ns where the model's
five-field frame is 11-12 ns (the 224 B: seven 24-byte values, `src`, `usr`, `.`, the Cache and key registers, the eval register and
the return mode, each written on push and checked by the drop glue on pop); of the return, the release walk over every place
(the slots, `src`, `usr`, `.` and the three registers) is 10-12 ns. Cuts: the arguments move from the value stack to the slots
bitwise instead of through a `drain` (the three copies 33.5 → 7.5 ns), the returning frame is released and dropped where it is
instead of being moved out of the frame stack (popping a frame by value cost 44-47 ns against 20-23 in place), and the call
trace, census mark and profile count are one test on the common path with their work out of line. Push and pop with 3 arguments:
120 → 83-100 ns; the native call end to end 140 → 113-118 ns (same loaded runs). The floor the readers impose: the backtrace
needs `proc` and `pc`, the deleted-`src` stop needs `src`, `usr` is inherited by callees, and the reclaim scan, `refcount()` and the
error dump read the slots, `src`, `usr` and `.`; the Cache, key and eval registers and the flag are the interpreter's own scratch,
which a native frame never uses. Taking them out of the frame (a per-fiber register file only the interpreter loop touches)
is what is left between this frame and the model's.
