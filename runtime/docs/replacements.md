# Replacement table: Rust in place of a DM proc body

The runtime can run a Rust function instead of interpreting one DM proc definition. The DM stays: DreamDaemon runs it, it is
the reference the Rust is checked against, and the runtime falls back to it whenever the Rust is not known to match.

Code: `crates/bvm/src/replace.rs` (table, hook, `Native`, lock, verify), `crates/game-fast` (the game's replacements, the lock,
the `replacements` tool), `crates/bworld/src/digest.rs` (the state digest), `tools/digest_pair.sh` (the paired on/off boot).
Fixture tests: `crates/bworld/tests/replace_fixtures.rs`.

## How a call reaches it

Every DM call (static, dynamic, `..()`, `call()()`, `.()`) ends in `Vm::enter`; every host callback (`new`'s `New` run by a
built-in, initializers, natives calling DM, the global init) in `Vm::call_sync`. Both look the proc up in `Table::by_proc` (one
bounds test while nothing is installed). An installed proc runs the Rust function with no frame and its value is the call's
result. Dispatch is untouched: only the registered definition is replaced; a subtype's override runs as DM and its `..()`
reaches the replacement.

Not routed (the DM runs, no difference in behaviour): a `New` entered by the `new` instruction (frames are pushed deepest first,
so a replacement run at `enter` would run before the initializers), and the top-level fibers the scheduler starts itself
(`Runner::call`, `Scheduler::call`).

## Writing one

```rust
static AREA: Replacement = Replacement {
    name: "area",                       // BWORLD_REPLACE selector, lock entry, profile row
    proc: "/datum/shape/proc/area",     // the exact definition (`path#k` when the image lists a path twice)
    covers: &[],                        // other bodies this function also stands in for (helpers it inlines)
    kind: Kind::Pure,                   // Pure: reads only; Effectful: writes the world
    fields: &[FieldDecl { ty: "/datum/shape", var: "w", write: false }, /* FieldKey(1) ... */],
    calls: &["name_part"],              // CallKey(0): procs called on objects, by name
    procs: &[],                         // ProcKey(0): exact definitions called statically (global procs, `..()` targets)
    globals: &[],                       // GlobalKey(0): image globals by name (`GLOB.x` compiles to one)
    run: run_area,                      // fn(&mut Native, src, usr, &Args) -> Result<Value, Trap>
};
```

- `Args`: the caller's values at parameter positions (named arguments placed by name) and `given(i)`. Missing parameters are
  null: default-argument expressions are part of the DM body, so the Rust applies them itself.
- `Native` is the only door: `get`/`set` (a declared field: its own field-cache entry, the same guard and slot the interpreter
  uses, the name path when the guard fails), `get_named` (built-ins the host computes: `loc`, `contents`, ...), `call` (dynamic
  dispatch, as a DM call), `call_proc`, `new_object`, `lists` and `list_changed`, `global_get`/`global_set`, `to_text`, `vm`.
  No built-in is re-implemented in `game-fast`.
- Static calls and globals: `call_def(ProcKey, src, args)` runs an exact definition (a global proc, a parent's body), `def_id`
  names it; `global`/`set_global` read and write a declared global (resolved at install; a missing name refuses the entry, and so does a name
  two globals share, such as two types' `var/static` of one name).
- DM operators without re-implementing them: `index`/`set_index` (`a[k]`, `a[k] = v`, the interpreter's own paths, alists and
  byond lists included), `augment(op, old, rhs)` (`+=`, `|=`, `&=` ... with the interpreter's operand rules), `builtin(opcode,
  args)` (a built-in instruction such as `get_step`, run by the host), `call_value(obj, handler, args)` (a proc value or a proc
  path string, as `call(obj, handler)(...)` would), `runtime_exception(msg)` (the exception object a DM `try` would catch, for a
  replacement that mirrors a `try`/`catch`), `world()`.
- A tracked var (one with a generated `set_<var>` setter, the `TRACKED` form) is written through its setter with `call`, unless the
  setter is in `covers` and the Rust reproduces it: declaring `write: true` on such a var without covering the setter is refused. A var
  a covered body itself writes raw (`SetVar`, an augmented assignment, `Inc`/`Dec` on `."var"`) may be written raw: the Rust makes
  the same write the DM does.
- Nothing may sleep: a covered body with `Sleep`, `Spawn` or a prompt is refused at install; a DM callee that sleeps is a runtime
  error naming the replacement.
- An error (`Err(Trap::Runtime(..))`) ends the replaced call as a DM error in its body would: counted at the proc (pc 0), logged,
  the caller goes on with null (unwound to a `try` when the fiber has one).
- Values held in Rust locals are temporaries, as a host built-in's are: nothing is reclaimed while a replacement runs (the reclaim
  step runs only at nesting 0, and a call back into DM runs nested).

## The lock

`crates/game-fast/replacements.lock` (committed): per replacement, each covered definition's body hash and its sealed set.

- **Body hash**: FNV-1a 64 over the canonical listing of the compiled body (`replace::listing`): parameters and their constant
  defaults, locals, then each instruction with every identity resolved to content (strings by bytes, procs and types by path,
  globals by name, constants by value). Source file and line markers are left out and the instructions (and branch targets) are
  numbered as if they were never there, so an edit elsewhere that renumbers ids or moves lines does not touch it, and the unit-test
  build (compiled with line markers) and the production build (without) list one body the same. The listings are kept beside the
  lock in `crates/game-fast/bodies/`.
- **One lock for every build**: `replace::build_variant` names an image `test` (it compiles the unit tests: the type
  `/datum/unit_test` exists) or `production`, and each covered body is checked against its hash in the build being loaded. A body
  that lists the same in both builds is one `body` line. A body that `#ifdef UNIT_TESTS` code changes has one line per build
  (`body@test`, `body@production`, each with its `sealed@` line), and a covered proc that only one build compiles is
  `body@production <path> -` (the other build must not have it). The Rust of such an entry does what the build being run does
  (`Native::unit_test_build`). The bodies that differ today:
  - `/datum/system/atoms/proc/InitAtomInert` (`init_atom_inert`): the test build's `start_tick` / `BAD_INIT_SLEPT` check. The
    Rust is the same for both: nothing in it may sleep, so `world.time` cannot move and the check never fires.
  - `/proc/look_cache_key` (`look_cache_key`): `CACHED_KEY` is `guarded()` in the test build (counts `guard_lookups`, checks the
    stored list against its snapshot) and the inline `_scs_..[k] || _sc_...miss(k, ..)` in production; the Rust counts and checks
    in the test build only. The test-only field `/datum/shared_cache.snapshots` (`code/tests/engine/test_only_defs.dm`) is read by
    name in the test build, not declared as a field (a declared field missing from the image refuses the entry). Its covers `/datum/shared_cache/proc/guarded`, `/datum/shared_cache/proc/verify` and
    `/proc/shared_cache_snapshot_matches` are test-only (`-` for production).
- **Sealed set**: the definitions of the proc's name in its owner's subtree. A new override below makes the entry stale (the Rust
  may assume a call reaches a body that is now overridden).
- **At load** each entry is checked: a match installs, anything else leaves the DM running and prints one line per cause
  (`replace: stale <proc>: body changed`, `... override added at <path>`) in the boot report; the boot goes on, except on a production image (the gate, below).
- **The gate**: bworld refuses to boot a production image on which a selected replacement is stale or refused (`boot.rs`, after
  the install: the error names the lines and the fix). The production world is what the server runs; a stale entry there means a
  DM edit reached a replaced body and the Rust and the lock were not brought in line, and booting on would silently run the DM. A
  unit-test image only reports it, so a lane mid-edit still runs its tests. `BWORLD_REPLACE=0` (or a selection without the
  entry) boots anyway. Every production boot of bworld (`tools/server_pair.py`, a server) is the check.
- **Tool**: `replacements <test .dmb> <production .dmb> [--check | --update]` (`cargo run -p rustydream-game-fast --bin
  replacements`; any number of images, `.dmb` or image). No flag prints what installing would do on each image; `--check` exits 1
  on a stale or refused entry in any; `--update` needs one image of each build (an update from one alone would drop the other's
  hashes), rewrites the lock and the listings and prints the diff of every covered body it accepts. Run `--update` only after
  re-reading the DM of both builds and bringing the Rust in line. A lane that edits DM a replacement covers runs `--check` on both
  `.dmb`s (`tools/build/build.sh dm` builds the production one) before landing.

## Flags

| Flag | Effect |
|---|---|
| `BWORLD_REPLACE=0` | install nothing |
| `BWORLD_REPLACE=a\|b` | install only those names (unset: every entry that is not stale) |
| `BWORLD_REPLACE_TRACE=<part>` | log each call (`[replace-call]`, `[replace-ret]`) of a replacement whose name or proc contains it |
| `BWORLD_REPLACE_VERIFY=1` | pure verify (below) |
| `BWORLD_NATIVE_AB=1` | A/B of the game-fast replacements that use its `guard()` (`crates/game-fast/src/inert_init.rs`, `table_build.rs`; `docs/inert_init.md`): each outermost call alternates DM and Rust, timed; the boot report prints, per replacement (and per type for `InitAtomInert`), the us per call of each side |
| `BVM_PROFILE=1` | time each replacement; the boot report prints `replacement <name>: N calls, X ms` |
| `BWORLD_STATE_DIGEST=<dir>` | state digests (below) |
| `BWORLD_STATE_DIGEST_TICKS=50,100` | also digest when world time first passes each value |
| `BWORLD_STATE_DIGEST_DUMP=7,9` | write the text of these digest points (`all` for every one); the rest only index their hash |

## Verify

- **Pure** (`BWORLD_REPLACE_VERIFY=1`): each call runs the Rust, then interprets the DM body with the same arguments, and compares
  the results deeply (lists by content and order, objects by identity). The DM run must write nothing: the host's heap generation
  (every object made or written), the globals' write counter and the contents of every list the arguments reach are compared
  around it. Any difference is a runtime error (`replace verify: <name>: ...`) and a `[replace-verify]` line.
- **Effectful**: two worlds. `tools/digest_pair.sh <image>` boots the same image twice, replacements off and on, with
  `BWORLD_STATE_DIGEST`, and compares the digests taken at the end of each system's init (the game's `System X initialized in`
  line) and at the listed ticks. A digest is every image global, the world's variables, every live object in creation order (type,
  container, every stored variable by name) and every list they reach by content; objects are named by creation index, lists by the
  order they are first named. A digest run is deterministic: `world.tick_usage` reads 0, `realtime`/`timeofday` follow world time,
  and a fiber runs until it sleeps or ends (no instruction-budget yields, which would move with the instruction count). Each
  side's `index.txt` holds one `NNN <hash> <label>` line per point; the text (about 900 MB per point on the test world) is written
  only for the points in `DUMP=`. The tool prints both hashes per point and, at the first difference, the object line and variable
  that differ with both values, or the `DUMP=` to rerun with. The two boots run one after the other (`SIDE=off`, `SIDE=on`,
  `SIDE=compare` split them across calls): side by side they write the same `data/logs` files and their log counters differ.
  `OFF_REPLACE=<selection>` gives the off side a selection instead of none: every replacement but the new ones isolates
  them. `OFF_EX`/`OFF_IMG` boot the off side with another build: a replacement changed in place (old build off, new on).
  Two kinds of difference are counted apart, not as differences:
  - **Ref numbering.** A text that embeds a `\ref` number (`[0x2000123]`: an APC's `pushed_cell_ref`, a screen's
    `assigned_map`) names an object slot. Garbage is reclaimed only at nest 0 (`bvm/src/lifetime.rs`), so a replacement that
    removes or adds a DM frame moves the moment some garbage is freed, freed ids are reused last freed first (DreamDaemon's
    order, host corpus `lt_ref_reuse`), and a later `new` can get another slot. Each dumped point also writes `NNN_refs.txt`
    (live object id to creation index); the compare names each object ref by the object it resolves to on its own side, and a
    value that is then equal is listed as "ref numbering (same object both sides)" by type and var. A ref to a freed slot reads
    `stale` and stays a difference; list refs are compared as text.
  - **Checkout revision.** `/datum/getrev` reads origin/master and HEAD from the checkout at boot and logs them: a landing by
    another lane between the two boots moves origin/master. A value that differs only in 40-digit hashes, or in the
    `HEAD: <hash>` line the log writes only while HEAD differs from origin/master, is counted apart.
  Making reclaim order independent of nesting was looked at and left: a pass inside a nested run is unsafe (a host built-in
  that called into DM may hold popped values no stack shows, `Vm::reclaim`), and allocating the lowest free id instead would
  still differ whenever a slot is freed later, and would break `lt_ref_reuse`.
