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
branch destinations into blocks, and each block is its own `#[inline(never)]` function (`{name}_{pc}`) returning the next
pc or the `Flow` to hand back; the main function is
`loop { pc = match pc { 12 | 15 | 19 => name_12(.., pc)?, ... _ => aot::fallback(..) } }`. A block function can be entered
at any resume point inside it (at most 32, then it is split): it opens one labelled block per entry and `break`s to the one
asked for, so an instruction that stays in the frame (a call the host answered, a jump not taken) falls through to the next
one without going back to the dispatcher, and a jump to the function's own first instruction (a loop whose head starts the
block) is a `continue` inside it. Each instruction does what the interpreter loop does around `step`: the reclaim check
(`aot::due`), the frame's pc set past it, then the operation.

- Number fast paths (`GetLocal`, `GetArg`, `SetLocal`, `PushNum`, `Cmp`, `Arith`, `Test`, the jumps): inline code in
  `aot.rs` that handles numbers and nulls on the spot and calls the `Vm::op_*` method (out of line) for anything else, so the
  semantics stay the method's.
- Every other instruction: one out-of-line call, `aot::exec_at` (the reclaim check, `at` and the pc, the interpreter's own
  `step` on that instruction, then the flow as the instruction's kind reads it), so it costs the body a few bytes of code.
  A return runs `aot::step_one` and leaves.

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
design's number inference done by speculation: no value is proven a number, so nothing depends on a dataflow being right.
`AOT_GEN_NUMBERS=0` generates without number runs.

**Compile cost** decided this split. Inlining every op cost about 70 ms of rustc time per generated instruction (92 bodies,
1,499 instructions: +107 s). Heavy ops through `step_one`, one function per arm and the number fast paths bring it to about
8 ms per instruction (the full corpus, 1,388 bodies and 47,700 instructions: 410 s on the lane profile); `exec_at` (one call
for every non-inline instruction) halves that again (1,402 bodies, 49,097 instructions: 207 s, 41 MB against 60 MB).

**Boot: slower with bodies on** (2026-12-07, `STATUS.md`): the top 300 procs make the test boot's Atoms phase about 60 % slower
in interpreter CPU, while any quarter of them alone costs nothing measurable. The micro-benchmark is faster generated. Do not
build a server with the feature for speed until that is understood.

**Budget.** A loop back-edge charges the slice budget as the loop does (`aot::back_edge`), and an `exec` that stays in the
frame charges what the loop's frame turn would (`aot::stay`): a yield happens at the same instruction with a body as without.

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
- `BWORLD_AOT_TRACE=1`: print the install report from `Vm::install_aot` (bworld prints its summary line anyway: `[aot] ...`).
- `BVM_PROFILE=1`: every proc runs interpreted (the profile counts and times instructions in the interpreter loop).
- Generator, for measuring (environment of `aot-gen` / `aot_build.sh`): `AOT_GEN_NUMBERS=0` no number runs;
  `AOT_GEN_INLINE=0` no inline fast paths (jumps only: the compile-cost floor).

## Building

    bash runtime/tools/aot_build.sh <image>... [--procs all|list:<file>] [--examples "explore hostconf"] [--no-build]

runs `aot-gen` (lane profile) over the images into `crates/game-aot/src/gen/`, prints the may-sleep counts, then builds the
bworld examples with `--features aot` and prints cargo's time and the binary sizes (`--no-build`: generate only). A server
built without the feature, or with no `src/gen`, interprets every proc. `--procs list:<file>` takes proc paths, one a line
(the first word of each line; `#` lines are skipped); definitions sharing a path are all selected. The default is `all`.

The generator by itself: `aot-gen <image>... [--procs all|list:<file>] [--out <dir>] [--per-file N] [--sleep]` (`--out`
defaults to `crates/game-aot/src/gen`, `--per-file` to 100 bodies a source file, `--sleep` prints the may-sleep counts).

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
then `aot-gen`'s `kind_of` gets its kind. That is enough: a non-inline op runs through `aot::step_one`. To make it
inline, add it to `inline()` and give `emit_insn` an arm calling a fast path in `aot.rs` (number case inline, the `op_*`
method out of line; content operands as constants, id operands through `from_fast`). Its kind (`Straight` stays in the frame, `Jump` may move the pc, `Leave` may leave the frame).
The operation's behaviour lives in the one method. `AOT_GEN_INLINE=0` makes the generator emit jumps only (for
measuring what the fast paths buy).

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
