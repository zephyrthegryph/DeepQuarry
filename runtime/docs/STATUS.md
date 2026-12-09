# Runtime status

One line per landed step: what works, what is next, how to reproduce.

- bvm step 1 (semantics table): `runtime/crates/bvm/src/ops.rs` has a row for every opcode of `tools/dmb/src/opcodes.txt`; `runtime/docs/byond_ops.md` is generated from it. Next: the interpreter core. Reproduce: `cd runtime && cargo test -p rustydream-bvm ops` (`UPDATE_DOCS=1` regenerates the doc).
- bvm steps 2-4 (interpreter, snippet tests, coverage): `Vm::run` executes `ProgramImage` code against a `Host` (values, frames, Cache register, calls incl. `..()` and named args, iterators, try/catch, `sleep`/`spawn` returned as data to `Scheduler`). 157 snippets compiled with `dmbc` and run on an in-memory host pass; 6 are `#[ignore]`d where BYOND's behaviour is unconfirmed. Opcode coverage against `opcode_histogram.md` (8,012,279 instructions, 294 distinct opcodes): 99.84% of instructions run in the core (197 opcodes), 0.16% are routed to `Host::builtin` (97 opcodes), none missing. Reproduce: `cd runtime && cargo test -p rustydream-bvm` and `cargo run -p rustydream-bvm --example coverage -- docs/opcode_histogram.md` (snippet tests need `dmbc`: set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).


## 2026-12-06 ProgramImage and `.dmb` loader (feat/runtime-image)

Works: crate `runtime/crates/image` (`ProgramImage`, versioned bincode save/load), `from_dmb`
(`src/from_dmb.rs`), re-link round-trip check, CLI `rustydream image-from-dmb`. Design of the pre-link
producer: `runtime/docs/image.md`. Opcode histogram: `runtime/docs/opcode_histogram.md`.

Real game (`fluffstation.test.dmb`, 115 MB, release build, with sibling `.rsc` when present):

| | |
|---|---|
| decode errors | 0 |
| load time (read, decode, resolve, rsc names) | 11.8 s |
| types / procs / instructions | 53,280 / 132,312 / 8,012,279 |
| strings | 518,000 (514,252 in the `.dmb` plus 3,748 resource paths from the `.rsc`) |
| globals / instances / resources | 4,786 / 3,341 / 3,819 |
| map | 30,000 cells in 3,699 runs, 4,295 map objects |
| distinct opcodes used | 294 |
| re-link round trip | 132,312 procs, 0 mismatches (1.2 s) |
| saved image | 218 MB |

Counts equal the byond-dmb tables (classes, instances, resources, map objects; procs minus the reserved
null slot). 90 of the 92 `runtime/fixtures` `.dmb` files load and round-trip (test `tests/fixtures.rs`);
`area_pattern_aabb.dmb` and `area_pattern_abcd.dmb` are rejected by byond-dmb's own reader ("truncated DMB").

Reproduce:
`cargo build --release -p rustydream` then
`target/release/rustydream image-from-dmb <file.dmb> --stats --opcodes --verify [--out file.img]`;
`cargo test --release -p rustydream-image`.

Could not represent (kept as the `.dmb` has them, or dropped):
* Instance variable overrides are not data: an `Instance.init` is a proc of bytecode.
* There is no list-literal constant: no `.dmb` value tag carries one; lists are built by code.
* The interface skin (`.dmf`) is only a resource reference (`WorldSettings.skin`); its text is in the `.rsc`.
* Strings equal in content collapse to one `StrId`; the link-back uses the first `.dmb` index (no code used a later duplicate: 0 mismatches).
* Proc owner is derived from the class and world lists (first list wins); the `.dmb` has no owner field.

Next: the interpreter lane executes `ProgramImage` code from the histogram top down; the compiler lane
writes `from_units` from `image.md`; loading a saved image was not timed.

## 2026-12-06 Real verdigris binds in the runtime (feat/runtime-natives)

Works: one native code base, two hosts. `verdigris/host` (`vg-host`) defines `HostValue` and a 14-operation `Host` trait;
feature `byond` makes `HostValue` the `ByondValue` itself (the i686 DLL, unchanged ABI hash), feature `inproc` makes it a
`Copy` handle served by an installed `Host`. `#[auxmacros::bind]` emits a `NativeBind` row per bind under `inproc`.
`runtime/crates/natives-verdigris` builds `vg-ffi` and `verdigris` (material_power) for x86_64, implements `Host` over
`DmValue` (`load_field`/`store_field`, per-call list tables, persistent string/entity ids) and `install()` registers all
259 binds as external natives (`verdigris`, `byond:<fn>_ffi`). 29 hand-written duplicates were deleted from
`ecs/src/auxmos.rs`. x86_64 needed no source changes beyond the host layer (no 32-bit pointer assumptions were found in
`vg-ffi`; i686-only pieces are the byondapi dependency and the DLL's global allocator, both outside the `inproc` build).

(Superseded by round 2 below: turf references, global variables and DM proc calls go through `WorldAccess`; the 15 hand-written natives are deleted; rust_g is covered by `natives-rustg`.)

## 2026-12-06 Natives, round 2 (feat/runtime-natives-2)

Reproduce: `cd runtime && cargo test -p rustydream-natives-verdigris` (6 tests, no BYOND), `cargo test -p rustydream-ecs --lib auxmos`;
DLL side: `cd verdigris && cargo check --target i686-pc-windows-msvc -p vg-ffi`, `cargo check -p vg-ffi --no-default-features --features inproc`.

## 2026-12-06 World from the image (feat/runtime-world-from-image)

New crate `runtime/crates/bworld`: a world over `ProgramImage` that implements the bvm `Host` trait, plus the
`boot-image` command. Decision: it is its own small object store rather than input-neutral `ecs`, because `ecs`
(18.8k lines) is welded to OpenDream types; nothing in it names an OpenDream opcode.

Reproduce (real game .dmb, from `runtime/`):

    cargo build --release -p rustydream-bworld --examples
    ./target/release/examples/explore.exe <game.dmb>
    rustydream boot-image <file.dmb|file.img> [--bind ..] [--exit-after-ready] [--stage-timeout-seconds N] [--world-params "a=b&c=d"]

Stages on the real game (`fluffstation.test.dmb`: 53223 types, 132291 procs, 8.0M instructions):

| stage | result | time |
|---|---|---|
| load image | ok | 9.6 s |
| 1 types (parents, var tables, proc tables) | 5.5M var entries; 20000 sampled (type,var) pairs vs chain walk: 0 failures | 0.13 s |
| 2 globals | 4767 globals, 3385 constant, init order listed | <0.01 s |
| 3 map | 35,081 objects, 3 z-levels, counts match the image; `Instance.init` run through bvm | ~1 s |
| 4 Host | vars incl. builtins and live `vars`/`global.vars`, new/del, world vars and params, proc lookup with `..()`, Time2Text(TZ), GetConfig(env), image, locate/get_step/range/block, file ops | |
| 5 boot | all 2025 global initializers run (4.3 s), `world/New` runs to its first fatal error (see list); verdigris binds load in process (ABI check passes, 1 gas mixture) | 4.3 s + 0.8 s |

First failure now (2026-12-06, end of this landing): `/world/New` pc 216 `Cannot create objects of type type.`
(`new` of a type held in a var: `world_size_templates_need`). `explore` prints `runtime error sites`: every distinct
failure of one boot with proc, pc, caller and message (the work list for both lanes). Top rows:

| sites | where | what | lane |
|---|---|---|---|
| 463 | `build_type_list` <- `shared_cache/miss` | `generated_reads()` undefined on an object (a generated proc called on a datum: dmbc output not in the image?) | bworld/image |
| 162 | `/world/Error` | `Text2File` (0x99): done (appends to the file path) | bworld |
| 26 | `per_type_bind` | `build_ship_names()` undefined on an object (same family as generated_reads) | bworld/image |
| 21 | `datum/lore/organization/New` | `Cannot execute null.Add()` (a list var that should default to a list) | bworld |
| 16 | `signature_vars_of` | `this variable operand cannot be read as a value` | bvm lane |
| 9 | global initializers | `RegexNew` (0x13a) | conformance-2 lane (regex module) |
| 8 | `/icon/New`, `IconStates` | `IconNew` 0xde, `IconStatesMode` 0x114 | bworld (no DMI reader in bworld yet) |
| 8 | `buildmode_hud`, `ingame_hud*` | `Cannot create objects of type text` (`new /image(...)`-like with a text type) | bworld |
| 3 | spacecash, master_filter_info | `MatrixNew` 0x12a, `FilterNewArgList` 0x13b | bworld |
| 1 | `vg_hook_init` | `couldn't read global SSair`: verdigris reads globals through `Host` methods, which have no interpreter | bworld+bvm (needs a Vm accessor in `Host`) |
| 3 | `declare_report` | `hover names "hover_input"...`: the declare checker cannot see generated procs of the types | bworld/image |

Missing host built-ins by call sites (game-wide): CallLib 409, LoadExt 260, CallExt 259 (these three now route to rust-g and the
verdigris binds in process), NewArgList 209 (interpreter),
Viewers 121, RegexNew 120, MatrixNew 111, View 89, Step 78, WinOutput 64, WinSet 57, Index 55, RefCount 49, StepTowards 39.
Undefined methods (no proc defines them): list Cut 603, Join 119, Swap 45, then OpenPort, SetConfig, RemoveAll, Flush.

### For the bvm lane (interpreter core gaps found)
Added by this lane in bvm: `DmList.vars_of` (live `vars` view), `GlobalVars` indexing, world procs get `src = world`,
`..()` walks same-type duplicate proc entries before the parent, `NewImageArgList` pops 1, `null + list`, list `|`/`&`,
`DmList.alist` (NewAList keys are never positional). Still open: `NewArgList` (0xcf) needs interpreter expansion,
list `Cut`/`Join`/`Swap` methods, alist lookup is a linear scan (the game builds ~213k-row alists: needs a hash index).

### Next steps
1. RegexNew + regex methods (Find/Replace) in `bworld` host; MatrixNew; View/Viewers/Step.
2. Keep running `explore` and fixing the top failure until `/world/New` runs; then `SetupLogging`, `RunUnitTests`
   (world params `test-focus`, `unit-tests-file`; needs the Verdigris natives from the natives lane).
3. Hash-index alists; scheduler already drives sleep/spawn from ticks (`run.rs`).


## 2026-12-06 Differential conformance harness (feat/runtime-conformance)

Works: `runtime/conformance/snippets/*.dm` is the one corpus (667 snippets; the 157 old bvm snippets plus new probes of `inferred` rows, in 16 files).
`runtime/conformance/golden.txt` is the DreamDaemon transcript (header `# byond 516.1687`). `cargo test -p rustydream-bvm` builds the corpus
into one `.dme` (`runtime/crates/bvm/src/conformance.rs`, driver runs each entry under try/catch, `del(world)` at the end), runs it on bvm and
requires every snippet to equal golden or be a `## <name>` entry of `runtime/conformance/known_differences.md` (exact golden/ours lines); an
entry that now matches also fails. No silent skips.

First run: 7 of 164 snippets differed; on the 667 corpus 140 differed. Now 38 differ, all listed (regex 0x13a unimplemented in the mem host, 8 RNG
sequence snippets, `\icon`/`\ref`/`\th`, dynamic `vars`, `new()` Del at scope end, two error texts).

Commands:
- Regenerate golden (real DD, headless, test_world slot, 5 min cap, killed by PID): `bash runtime/tools/conformance_golden.sh`
- Diff now (rewrites golden with `--write-golden`): `bash runtime/tools/conformance_run.sh`
- Needs `cargo build -p rustydream-bvm --example conformance` first.

Not done: `byond_ops.md` rows were not flipped to `verified` in bulk (the snippets prove them but the table in `ops.rs` was not edited); the 38 known
differences above; regex and the `vars` list in the mem host.

### `rustydream test-diff`

`rustydream test-diff <dreamdaemon.json> <runtime.json> [--ignore-duration]` compares two unit-test result files (object keyed by test name, array of
rows with `name`, or a `data/test-runs/<id>.json` record with `.tests`). Prints counts (both pass, both fail same message, status differs, only in
one side) and each differing test; exit 1 on any difference. Statuses 0/1/2 are passed/failed/skipped; messages, runtimes and runtime_errors are
compared; `ticks` never.
DreamDaemon side: `bash tools/focused_test.sh /datum/unit_test/<name> [...]`; it prints `FOCUSED RESULT ... (json: <path>)`, normally
`data/test-runs/<id>.json` (rows under `.tests`); the raw per-world file is `data/unit_tests.json` (world param `unit-tests-file`).

Number format, verified on DreamDaemon 516.1687 (`num_format.dm`, `numfmt_pin_*`): an integer-valued number up to 2^24 prints in full in text embedding, `world.log` and json_encode (`[1000*1000]` is `1000000`, `[1234567]` is `1234567`); a non-integer or larger value prints with 6 significant digits (`1000000.5` is `1e+06`, `1234567.89` is `1.23457e+06`, `[100000*100000]` is `1e+10`); `num2text(1234567)` is always `%.6g` (`1.23457e+06`). `null == 0` is false (`eq_null_zero` prints 0).

Works:
* Verification: `cargo test -p rustydream-ecs --lib`, `-p rustydream-natives-verdigris` (3 unit + 6 bind + 3 world-access tests)
  and `-p rustydream-natives-rustg` (13 tests) pass; `cargo check -p rustydream` passes. The `full_boot` example ran on
  `runtime/tests/fixtures/boot_empty_world.json` (the game's own OpenDream JSON needs the OpenDream compiler, which is not in this
  tree, so the real game was not booted). The generated DM bindings (`_bindings.dm`, `_bindings_types.dm`, `abi.rs`) generated at the commit
  before f04b608a280 (a throwaway worktree, removed) and at master are byte-identical (`bun tools/build/lib/verdigris_bindings.ts`).
* The 15 hand-written `byond:*_ffi` natives are gone, with the `AuxmosState` emulation behind them (`ecs/src/auxmos.rs` deleted):
  the current DM calls none of them, they were pass-through stubs (`process_turf_hook`, `finish_process_turfs`, `thread_running_hook`,
  `finalize_gas_refs`, `process_heat_notify`: returned 0/null) or a parallel simulation of a text ABI the DM no longer speaks
  (`pipenet_*`, dirty-mixture watches, `hook_infos*`, `hook_register_gas`, `set_world_dims`); the real equivalents are
  `configure_world`, the `air_watch_*` binds and the pipe/atmos binds. The server binary (`src/main.rs`) did not register the verdigris
  natives at all; it now registers rust-g and then verdigris.
* World access for natives (`runtime/crates/natives-verdigris/src/world.rs`): one trait, `WorldAccess`, is everything the binds need of a
  world: `grid()`, `turf_entity(x,y,z)`, `turf_position(entity)` (turf references both ways: a turf's reference id is its grid cell
  `x-1 + (y-1)*maxx + (z-1)*maxx*maxy`, the number verdigris uses), `global_var`/`set_global_var` (reads on the global reference, `SSair`),
  and `call_proc(receiver, name, args)` (run a DM proc to completion from inside a native; the host puts its id tables into the world
  for the duration so nested natives agree on ids). Var read/write on references and stable object ids were already there.
  `EcsWorldAccess` implements it over the map loader's turf table (`map_loader::turf_at/turf_coordinates/turf_extent`). The ecs VM cannot
  be re-entered from a native, so for it `call_proc` is `None`: a global call (the error report `byondapi_stack_trace`, the only one a bind
  makes) is queued as a `PendingProcCall` (`take_pending_calls(world)` for the scheduler), a receiver call (`react`, `air_template`,
  `handle_owner_label`) fails the bind by name. `install_with(runtime, Arc<dyn WorldAccess>)` is the seam for the bvm world: implement the
  trait over its objects and scheduler, run `process_atmos_callbacks` as a native from DM as under BYOND. Tested with an in-memory world
  (`tests/world_access.rs`: sight_view turfs both ways, a stale mixture handle that calls `handle_owner_label` through the world).
* rust-g: `runtime/third_party/rust-g` is tgstation/rust-g 6.1.0 (the `RUST_G_VERSION` of `dependencies.sh`), `src/` unmodified, with
  `crate-type = ["rlib"]` (a cdylib cannot be a dependency; see its README). `runtime/crates/natives-rustg` links it in process and registers
  all 70 symbols the game calls under `rust_g64` and `rust_g` (`install`; `call(symbol, args)` for a world that dispatches itself); the
  `byond_fn!` functions are called with the argc/argv convention, numbers are passed as DM prints them. 70 of 70 covered, by rust-g's own
  code: hash, file, json, toml, noise, time, url, sanitize, dmi (qr), git, http, sql, iconforge, pathfinder, sound_len. SQL and HTTP behave as rust-g
  does without a service (`{"status":"offline"}`, `Connection Failed`). The old hand-written `rust_g64` natives (`auxmos.rs`, `iconforge.rs`)
  are deleted; `external-natives` stays as the host fallback for symbols nothing registers.

Not done / next:
* No path sandbox on rust-g's file functions (rust-g has none either; `external-natives` had one). Add one at `natives_rustg::call` if the server must not
  touch files outside the project.
* `Host::runtime_error` is recorded in `HostRuntimeErrors` instead of raising a DM runtime.
* `WorldAccess` is implemented for the ecs world only; the bvm world implements it when `feat/runtime-world-from-image` lands (it had landed nothing
  on master when this was written). `global_var` has no ecs implementation (globals live in the VM, not the `World`), so `load_reactions` fails by name there.
* rust-g's pinned `Cargo.lock` is not honoured except `tracy_full` (1.12.0, 1.14 needs nightly); the rest resolved to current versions.
* Not checked against the DLL: rust-g ran with the features the game calls; `uuid`, `dice`, `unzip`, `redis_*` are off.

Reproduce: `cd runtime && cargo test -p rustydream-natives-rustg -p rustydream-natives-verdigris`, `cargo test -p rustydream-ecs --lib`,
`cargo run -p rustydream-natives-verdigris --example full_boot -- tests/fixtures/boot_empty_world.json`.

## 2026-12-06 Regex, RNG and conformance round 2 (feat/runtime-conformance-2)

Reproduce: `cd runtime && cargo test -p rustydream-bvm` (26 unit tests, the corpus test: 796 snippets, 3 known differences), golden: `bash runtime/tools/conformance_golden.sh`.

Regex (the boot blocker of the game's global initializers) is host-independent and lives in the `bvm` crate:
`runtime/crates/bvm/src/regex.rs` (BYOND's pattern dialect over `fancy-regex`: translation, flags `g`/`i`/`m`, `Find` windows, replacement templates) and
`runtime/crates/bvm/src/regexvm.rs` (the `/regex` object state, keyed by the object id the host allocates with `Host::new_object` of the image's `/regex` type;
`RegexNew` 0x13a is now a core opcode; `Find`, `Replace` (text or proc callback through `Vm::call_sync`), the vars `name flags text index next match group`,
`findtext`/`findtextEx`/`replacetext`/`replacetextEx` with a regex needle, `new /regex(...)`). A host needs nothing beyond `new_object` for `/regex`.
The dialect was measured on DreamDaemon 516.1687 with 130 `rx_*` snippets (`conformance/snippets/regex2.dm`): flags other than g/i/m are ignored, `(?i)`, `(?>`, named groups,
possessive quantifiers and POSIX classes are errors or literal as BYOND has them, positions are 1-based bytes, `.` and case folding are UTF-8 aware, `\d\w\s` ASCII.
Error texts match for the malformed patterns probed (`unmatched ()`, `unterminated ()`, `unmatched []`, `invalid [] range`, `invalid repeat {n,m}`, `illegal backreference`, `trailing \`).
Not matched: engine-internal messages for patterns not probed, `findlasttext` with a regex.

Also in this round (all shared code in bvm, hosts only add thin hooks): BYOND's RNG (MT19937, `rand_seed` = `init_genrand`, single-precision `rand()`, `pick()` thresholds, `PickProb` errors;
`runtime/crates/bvm/src/rng.rs`); `\th` (number plus suffix), `\icon`, `\ref` list tag; `obj.vars` (a list bound to the object: read, write, `in`, iteration; unknown names raise
`undefined variable /type/var/x`); a named argument that is no parameter raises `bad arg name 'x'`; `call("lib", "fn")(...)` raises BYOND's library message. `Host::new_prim` lets a host
provide `new /savefile` and `new /file`. Conformance went from 38 differences to 3 (`text_macro_ref`, `types_new_args_order`, `types_new_named_args`: see `conformance/known_differences.md`).
Parked in `runtime/conformance/parked/` (not in the corpus; they ran once on DreamDaemon and their results informed the code above, they need a golden run and bvm hooks for savefile/image): snippets for savefile Index/Read, PickProb, image(), RNG variants, `vars`, `\ref`/`\icon`.
`byond_ops.md` rows were not flipped to `verified` in this round.
## from_units (second producer of ProgramImage), 2026-12-06 (parity reached, lane feat/runtime-prelink-image-2)

The gate is met: `rustydream image-diff` reports zero differences between the image built from the pre-link units and the
image `from_dmb` reads from the `.dmb` of the same compile, on every dmbc fixture that compiles (889 of 1,172 `.dme`; the other 283 are
diagnostic or invalid-input fixtures the compiler refuses) and on the game test build.

How (details in `image.md` section 5): `composition::compose_model` runs the composer's record writers with no procedure code (no word linked,
nothing encoded), `from_dmb::from_dmb_model_open` converts that model with the `.dmb` reader's table walk, and the code comes from the units
(three passes: symbols each body mentions, number and resolve them once, link and decode on the build's workers). Types, headers, members, mob rows,
type order, variables and the 370 linker-added globals, instances, resources (names from the stage's roster), the map, the world, header flags and
the compat line are equal by construction; nothing in `image-diff` was loosened (canonical form: `image.md` section 5).

Game test build (`fluffstation.test.dme`, `-DCBT -DCIBUILDING -DCITESTING -DDEBUG`), before / after (only-in-dmb / only-in-units / differing):

| category | before | after |
|---|---|---|
| header | 0/0/1 | 0/0/0 |
| type_order | 0/0/1 | 0/0/0 |
| types | 0/23/426,683 | 0/0/0 (1,224,129 compared) |
| proc_set | 1,337/1,337/0 | 0/0/0 |
| proc_code | 1,337/1,337/1,237 | 0/0/0 (132,291 procs, 8,004,469 instructions) |
| globals | 370/47/3 | 0/0/0 (4,767) |
| resources | 3,819/2,417/0 | 0/0/0 (3,819) |
| instances | 3,271/0/70 | 0/0/0 (3,341) |
| world | 0/0/3 | 0/0/0 |
| map | 7,994/0/1 | 0/0/0 (7,995) |

Timing (same compile run, quiet machine, dev-fast dmbc, 2 workers; `DMB_TIMINGS_DETAIL=1` prints the composer's own phases):
the image from units 5.77 s (record model 2.12, model to tables 0.61, pass 1 0.26, pass 2 0.39, pass 3 decode 2.28, +0.53 s to write it)
against the compile's SymbolicLinking 4.81 s + Composition (links the words, writes the `.dmb`) 4.85 s + `from_dmb` load of that `.dmb` 6.41 s = 16.07 s.
Loading the saved image takes 2.14 s (`rustydream image-info`). Before this lane the units image took 14.9 s. Under heavy machine load the same
steps scale together (one run: units image 21.5 s against link 29.0 + composition 16.2 + `from_dmb` 10.5). `decode_code` no longer allocates a
context string or a hash entry per instruction (it also speeds `from_dmb`).

`--emit-image` works in every mode: a stored session hit and a patch of the retained output are skipped for a request that carries it (the
request compiles the whole program), so the daemon, a cached one-shot compile and a compile after an incremental one all write the image
(`dmbc/tests/image_emit_modes.rs`; the daemon in it is private: `DMB_DAEMON_NAMESPACE`, `DMB_CACHE_DIR`, idle exit 20 s).
`rustydream_image::open::open` loads an image or a `.dmb` (`rustydream image-info FILE`; `image-diff` takes either), so a boot needs no `.dmb`.

Reproduce: in `tools/dmb`: `cargo build --profile dev-fast -p dmbc`; every fixture: `cargo test --profile dev-fast -p dmbc --test image_parity`
(about 9 min); modes: `cargo test --profile dev-fast -p dmbc --test image_emit_modes`. The game: copy `fluffstation.dme` to `fluffstation.test.dme`, then
`dmbc compile --no-daemon --no-cache -DCBT -DCIBUILDING -DCITESTING -DDEBUG --artifact-directory D --emit-image D/units.img fluffstation.test.dme`
(prints the time of each step as `program image: timing ...`), `rustydream image-diff D/fluffstation.test.dmb D/units.img` (build rustydream with
`cargo build -p rustydream` in `runtime`; add `--config 'profile.dev.package.rustydream-image.opt-level=3'` and the same for `byond-dmb` for a quick diff).

Next: the bvm world loads the image through `open::open` (lane feat/runtime-world-from-image); the units image still needs the compile's table
assignment (`SymbolicLinking`) and the composer's record model, so removing the whole-program link step in the compiler itself is a separate step
(the record model is 2.1 s of the 5.8 s); `Insn.operands` is a `Vec` per instruction (a flat operand pool would cut decode time and image size).

### 2026-12-06 bvm boot items (feat/runtime-conformance-2)
- `NewArgList` (0xcf) expansion and list `Cut`/`Join`/`Swap` already exist in bvm on master (`calls.rs`, `simple.rs`); `RemoveAll` is not a BYOND list proc and is not implemented.
- `DmList::position` (`crates/bvm/src/list.rs`) now answers from a lazy hash index for lists of 24 or more items (first occurrence of number, text, object and list keys); any edit drops the index. Alist/assoc lookups use it. `Cut` drains in one pass.
- Regex (RegexNew 0x13a) is in `crates/bvm/src/regex.rs` and `regexvm.rs`; the `bworld` first-failure line above predates it.
- `typesof(/a/proc)` and `/verb` (a text path; the game's `InitGlobal` scan uses it) are answered in bvm (`simple.rs` `typesof_procs`): global initializers now run (1874 `InitGlobal` procs found). `BVM_ERR_TRACE=1` prints every runtime error with the proc path and pc to stderr.
- Boot with `explore` on the game dmb now reaches `world/New`; next errors by count: `call(holder, "build_ship_names")` undefined (18), `null.Add()` in `/datum/lore/organization/New` (13, follows), IconNew/IconStatesMode (8 each, host), `signature_vars_of` variable operand (4), REF of a list, MatrixNew, FilterNewArgList, CallLib (host).
- bvm fixes (conformance-2 lane, boot work): `call(obj, "snake_name")` and `hascall` map `_` to the image's display name (`build ship names`), which cleared `generated_reads`/`build_ship_names` (about 465 error sites) and the `null.Add()` follow-ons; `issaved(D.vars[name])` reads (16); `ref(list)`; `new /image(file, icon_state = ..)` no longer binds to `/datum/New`; list `RemoveAll` (unverified against DreamDaemon); lists of 24+ items use a hash index. `NewArgList`, `Cut`, `Join`, `Swap` already worked in bvm (the census counts names no image proc defines, not failures).
- Boot now: all global initializers and `world/New` return; error sites left are host-side only: `IconNew` 0xde / `IconStatesMode` 0x114 (icon reader), `new /icon('x.dmi')` as `Cannot create objects of type text` (6, the icon type as a text value: host `new_prim`), `MatrixNew`, `FilterNewArgList`, `CallLib`, and the declare checker's `hover_input` reports (generated procs). No interpreter-side boot blocker is known; run `BVM_ERR_TRACE=1 explore <dmb>` for the proc and pc of each site.


## 2026-12-06 Fast boot loop and host items (feat/runtime-boot-2)

Build loop: `[profile.lane]` in `runtime/Cargo.toml` (opt-level 2, no LTO, incremental, codegen-units 256, dependencies opt-level 3).
Measured, one comment-line edit in `bvm/src/vm.rs` then `cargo build --profile lane -p rustydream-bworld --example explore`: **8 s** (before, `release`: 57 s with warm dependencies, 6 min 39 s cold; the lane cold build is 8 min once per target dir).
Boot run on the game: loading a saved image 1.2 s (the `.dmb` 3.8 s); explore total 22 s (about 13 s of it the 314k `log_holder` errors below).
Reproduce: `CARGO_TARGET_DIR=$PWD/target-lane cargo build --profile lane -p rustydream-bworld --example explore --example mkimg`, then `BWORLD_RSC=<game>.rsc mkimg <game>.dmb data/runtime-boot/game.img` and `explore data/runtime-boot/game.img` (`BWORLD_RSC` names the `.rsc` when the image is not beside it).

Fixed here: proc lookup by name failed for every proc with an underscore: the `.dmb` writes proc names with spaces, so `call(x, "generated_reads")` (a name made at run time) found no proc (463 sites, `build_ship_names`, `hover_input` followed from it). `Vm::find_proc` now looks for both spellings (`Vm::alt_spelling`).
Also: `new "/icon"(...)` (type by text), `new /image(icon, icon_state = ..)` named arguments, `file()`/`new /savefile` (`bworld/src/files.rs`: interned file objects, in-memory savefile that refuses to read an existing one), `IconNew`/`IconStatesMode`/`IconSize` over the `.dmi` metadata (bytes from the sibling `.rsc`; pixel operations Blend/Insert/... still fail by name), `FilterNewArgList`, `MatrixNew` constructor form (operation forms fail by name), `ref(list)`, `text2path("/T/proc/x")`, `world.Error` default, `OpenPort` (returns 0: no listener), `SetConfig("env")`, `Flush`, `WinOutput`/`WinSet` (dropped: no client, as DreamDaemon does), `Host::builtin_vm` (natives get the interpreter: verdigris binds read globals and call DM procs through it), `boot-image` loads images through `open::open`.

## 2026-12-06 Boot to the first test: hang, clock, costs, host gaps (feat/runtime-boot-2, brief runtime_boot_3)

Reproduce (from the worktree root; the image was made from pool-2's test `.dmb`, so it reads pool-2's `.rsc`):
`cd runtime && CARGO_TARGET_DIR=$PWD/target-lane cargo build --profile lane -p rustydream-bworld --example explore`, then
`BVM_PROFILE=1 BWORLD_MAX_TICK=6000 BWORLD_STALL_SECONDS=20 BWORLD_RSC=E:/projects/dq-wt/pool-2/fluffstation.test.rsc BWORLD_TIMEOUT=560 BWORLD_PARAMS="test-focus=data/runtime-boot/focus.txt&unit-tests-file=data/runtime-boot/unit_tests.json&staleness=bounded" runtime/target-lane/lane/examples/explore.exe data/runtime-boot/game.img > run.out 2> run.log`
(`focus.txt` holds `/datum/unit_test/rights2text`; stdout has the `world.log:` lines, stderr the profile, the gap census and the traces).

**Run limits.** Every boot run is capped: `boot::DEFAULT_CAP_SECONDS` (600 s) is the most a run may ask for and the default when it asks for nothing
(it prints that it was cut); a guard thread exits the process 20 s past the cap even if one slice never returns. `BWORLD_MAX_TICK=<t>` stops at
world tick `t` and dumps every queued fiber; `BVM_FIBER_DUMP=<t1,t2>` dumps them at those ticks and runs on; `BWORLD_STALL_SECONDS` (default 30)
prints a `[bvm-stall]` backtrace (and the proc profile so far) when one slice runs that long.

**Clock model.** `world.time` jumps to the next wake-up (no idle waiting); `world.realtime`/`timeofday` stay real; `world.tick_usage` is the real
time spent in the current tick over `tick_lag` (percent), reset when the clock moves; `world.cpu` is the last tick's usage. A tick that overruns
therefore reads as overrun, so the kernel's budget checks and its "shedding" lines behave as on a loaded server, not as on an idle one.

**"33 of 87 systems".** Not a gap: every run logs all 87 "System X initialized" lines, the same as DreamDaemon. The 33 was a log cut short by the hang below.

**The hang (step 1).** `rights2text` never started: the boot gate's `slot_leak_report()` calls `refcount()` once per slot, and each call walked the whole
heap (12.7 GB, one slice that never returned). `refcount()` now keeps the heap part (globals and every object's values and the lists they reach) in a
cache keyed by the object generation and the globals generation, invalidated through the list store's dirty set, and keeps the outer frames of the
running fiber too (only the innermost 3 frames are walked per call): 22154 answers from the cache, 6 heap walks, the boot gate 1.6 s.

**Host and interpreter fixes, each found by a run (cause, then fix):**
- A deleted object read through a variable or a list was still an object (`gc_destroyed` read on it). DreamDaemon nulls every reference at `del()`;
  here a deleted object reads as null (`Vm::live`).
- `world.maxz++` only stored the number: no level was made, so `load_new_z()` failed. The host now makes the level (`World::grow_z`: `world.turf` in
  `world.area`), and the interpreter runs the new turfs' initializers and `New()` (`Host::take_host_created`).
- `isfile(file("x"))` was false (only a compiled resource counted), so the map reader never read a template's text: all 188 boot parses and every
  `load_new_z()` placed nothing. `isfile()` asks the host (`Host::is_file`).
- `for(var/area/A in world)` yielded every atom: IterLoad's category mask (mob 1, obj 2, turf 32, area 256) was ignored. The iterator skips other
  categories (`setupTeleportLocs`/`setupGhostTeleportLocs` picked from an empty `get_area_turfs()` of a non-area).
- No atom had its builtin defaults (`name`, `icon_state`, `density`, `opacity`, ...): the "atom-like" test took the root-most ancestor, which is
  `/datum` for `/atom` itself. It now looks for `/atom` or `/image` anywhere in the ancestry (`teleportlocs[AR.name]` with a null name).
- `atom.overlays`/`underlays`/`vis_contents`/`filters` read null; they are lists made on first read (`underlays -= x` on a turf).
- `world.view` read null (flash_powder's `range = world.view` failed its `isnum()` check, the DECLARE error): read from the compiled view word; a
  square odd view (`"15x15"` and `7` are the same word) reads as the radius.
- `savefile.dir`/`cd` were not modelled (`LoadBans`: `null.Find()`): directories, `cd` (relative, absolute, `..`), `dir` (children of `cd`; entries
  added to or removed from the returned list take effect at the next use) and keys resolved against `cd` (`files.rs`, in memory as before).
- `L[null]` raised "Bad index: null"; it reads as a missing key (null). DreamDaemon runs `observe()` on every new hook shape through exactly that read;
  the error aborted the first shuttle's `New()`, so `initialize_shuttles()` kept its queue and every later map load built the shuttles again
  ("A shuttle with the name 'Overmap-Demo' is already defined").
- `new /obj/x(loc)` left the object nowhere when its `New()` did not call `..()` up to the built-in: the game's `/atom/New` never does,
  so no atom made after boot was ever placed (the unit-test block's landmarks were made and found in no turf: "loaded no content").
  BYOND places a new movable before `New()` runs; the interpreter now asks the host to (`Host::place_created`).
- `new /turf/x(T)` made a second, unplaced turf: BYOND replaces the turf at that cell in place (the same reference, the new type with its
  defaults, its contents and area kept); `Host::replace_turf` / `World::replace_turf` (ChangeTurf and every template load; the boot census
  prints the count).
- `BVM_ERR_TRACE` now also prints the failing frame's src, arguments and locals (objects with their type), `BVM_REGEX_TRACE=<text>` every `Find()`
  of a matching pattern (start, armed state, result).

**Costs (step 2).** Interpreter and host, no game code changed:
- `GLOB.x` reads scanned `/datum/controller/global_vars`' thousands of declarations per read (`static_slot`); answered once per (type, name).
- `D.vars` built a new list of every name on each read, and `D.vars[name]` scanned it: `for(name in D.vars) D.vars[name]` was quadratic per object
  (`lifecycle_leak_lines` 15.3 s, `def_freeze_digest` 10.3 s). One list per object, names built once per type, lookups through the list index.
- The list hash index skipped type, proc, primitive and resource keys (`typecache[/obj/x]`, tables keyed by path were linear scans).
- `text2file()` reopened the file per line (13,560 error lines took 56 s); append handles stay open.
- `typesof()` walks per-root subtrees (cached per root set); the Fx hasher for the interpreter's hot maps; the list index is built only after 4
  linear searches since the last edit; `push_frame` no longer copies the default lists per call.

| Run | Static entries | Atoms | Initializations complete | Suite starting |
|---|---:|---:|---:|---:|
| run10 (before) | 15.26 s | 67.8 s | 126.7 s | 142.9 s |
| run11 (text2file) | 14.14 s | 53.96 s | 100.6 s | 115.2 s |
| run19 (GLOB, vars, index) | 7.77 s | 44.21 s | 83.5 s | 94.9 s |
| run21 (all, `BVM_ERR_TRACE` on) | 6.85 s | 39.4 s | 78.7 s | 91.3 s |
| run25 (placement, turf replacement; no trace) | 9.04 s | 34.52 s | 63.6 s | 77.1 s |
| DreamDaemon (pool-2 run1) | 2.84 s | 19.78 s | 33.1 s | |

A 10-minute run now gets through the whole boot, the focused suite and the reboot in about 100 s (the clock stops at the requested tick).

Opcode time, run17 before and run19 after the GLOB/vars/index fixes (sampled, estimated ms): GetVar 64759 -> 22372 (127M runs), ListGet 24714 -> 7252,
ListSet 7435 -> 5257, CallGlob 5729 -> 9707 (the same 8.4M calls; the sample moved), SetVar 5292 -> 5147. Proc self time after (top): `entry_signature`
2562, `lifecycle_leak_lines` 2357 (was 15292), `shared_cache/put` 2235, `state_changed` 2214, `slot_known` 2181, `def_freeze_digest` 1085 (was 10266).
Instructions: 474M at 4.7 M/s (was 3.0 M/s).

Per system, run21 against DreamDaemon (`initialized in` lines; systems under 0.05 s on both sides left out): Atoms 39.4 / 19.78, Static entries
6.85 / 2.84, Mapping 2.14 / 0.28, Research 1.86 / 0.76, Atmospherics 0.59 / 1.41, Early Assets 0.02 / 0.86, Planets 0 / 0.23, Lighting 0.01 / 0.2,
Robot Sprites 0.19 / 0.06, Radio 0.04 / 0.17, Machines 0.14 / 0.04, Contracts 0.12 / 0.04, Supply 0.09 / 0.03, Shuttles 0.07 / 0.03; 87 systems on
both sides, sum 51.75 s against 26.86 s. (Several of ours are fast because a host built-in they need fails: FList, IconBlend, icon `turn()`.)

Conformance: the language-level causes above have snippets in `runtime/conformance/parked/host_values.dm` (isfile of a file value, world.view,
maxz growth, placement before `New()`, turf replacement in place, savefile cd/dir, `L[null]`, typed-loop category). They are parked (not in the corpus) until a DreamDaemon golden run measures them.

`rights2text` now gets its block (run25) and fails in the harness's floor guard: 20 hand-run world steps move the airless floors of z1's
Space area from about 282 K toward their 2.7 K vacuum by 42 K (DreamDaemon's run: 3.47 K at most). The floors had already drifted from their
293.15 K seed during boot, so the heat field couples a floor to vacuum air (or to space) that DreamDaemon's does not; next is what the
Verdigris heat core is handed for those cells (`vg_heat_set_turf`, the gas cell of an `AIRLESS_ATMOS` turf).


## 2026-12-07 Runtime census and host gaps (feat/runtime-boot-4, brief runtime_boot_4)

Reproduce (worktree root; the image is made from this worktree's test `.dmb`, built at 8d36d2b3ef, the commit of the DreamDaemon runs):
`cd runtime && CARGO_TARGET_DIR=$PWD/target-lane cargo build --profile lane -p rustydream-bworld --example explore --example mkimg`, then
`BWORLD_RSC=$PWD/fluffstation.test.rsc runtime/target-lane/lane/examples/mkimg.exe fluffstation.test.dmb data/runtime-boot/game.img` and
`BVM_ERR_TRACE=1 BVM_PROFILE=1 BWORLD_MAX_TICK=6000 BWORLD_RSC=$PWD/fluffstation.test.rsc BWORLD_TIMEOUT=540 BWORLD_PARAMS="test-focus=data/runtime-boot/focus.txt&unit-tests-file=data/lane4/r.json&staleness=bounded" runtime/target-lane/lane/examples/explore.exe data/runtime-boot/game.img > r.out 2> r.log`
(`focus.txt` holds `/datum/unit_test/rights2text`).

**Runtime census (step 1).** Every boot prints `[census]` tables at its end (`bworld/src/census.rs`): runtime errors grouped by (opcode at the
failing pc, message with paths, quoted text and numbers folded), with count, how many a `try` caught, sites and the largest sample with its
frame. Two tables: "before the first test" (the errors when `BVM_CENSUS_AT`, default `/proc/unit_test_boot_gate`, is first called) and "whole
run".

| Run | Pre-test errors | Whole run | Groups (whole) |
|---|---:|---:|---:|
| run25 (lane 3, before) | not cut | about 23,400 (REF of a resource 8310, IconBlend 8030, IconInsert 2205, `object.density()` 3297, MatrixNew 960, ...) | 40+ |
| r1 (resource refs, vars builtins, matrix, initial(), text+null) | not cut | 8,012 | 33 |
| r2 (icon pixels, `/icon` datum receivers) | 935 (929 caught by a `try`) | 940 | 31 |
| r11 (sized lists, `initial(parent_type)`, list + object, built-in iterators, atom event procs, walk stop) | 56 (51 caught) | 60 | 19 |

**Fixes, each with a host-corpus snippet and its DreamDaemon golden (`runtime/conformance/host/host_census.dm`, `host_golden.txt`):**
- `ref()` of a compiled resource is `[0x...]` (was an error: 8310); `ref(null)` is `[0x0]`.
- `D.vars` of an atom lists the builtins after the declared vars, `tag`, `type`, `parent_type`, `vars` (DreamDaemon's order): `cond in E.vars`
  missed `density` and every builtin (the `object.density()` group, the `limits()`/`volume()` groups).
- BYOND's builtin defaults the type record does not hold (`alpha` 255, `step_size` 32, `bound_width`/`height` 32, `maptext_width`/`height`
  32, ...; `names::BUILTIN_DEFAULTS`); the class record's maptext geometry is `[width, height, x, y]` with 0 meaning inherited (it was read
  as `[x, y, width, height]`). `transform` reads as the identity matrix, `verbs` as an empty list, `locs` as the turf.
- `matrix()` operation forms and `*`/`+`/`-` on matrices (`bworld/src/matrix.rs`: Scale, Translate, Turn, Multiply, Invert, Add, Subtract,
  with MODIFY; Interpolate still raises).
- `initial(D.vars[name])` reads the declared default of the var the bound list names (it read the current value: every `datum_signature`
  saw no change); `initial(D.vars["type"])` is the type; `initial()` of a text path is null.
- `"text" + null` is the text.
- Icon pixels (`bworld/src/icons.rs`): frames decoded from the DMI sheet on the first pixel operation (one decode per PNG); `Blend` with an
  icon (state, dir and frame matched; x, y offset) or a colour (add, subtract, multiply, overlay, underlay; AND/OR raise), `Insert` (a whole
  state, or one dir/frame of it), `GetPixel` (`#rrggbb`, `#rrggbbaa` when not opaque), `icon_states()` of a file. The `/icon` procs pass
  `src.icon`: `IconInsert` and `IconGetPixel` pop operand0 values (the icon first) and push one; the ops table was off by one.
- `global.vars["missing"]` raises "Global var x does not exist."; `pick(x)` of one non-list value returns it.
- `var/L[n]` (opcode `EmptyList`) pops its size and makes n nulls (the walls' `var/global/damage_overlays[16]` read `[1]` out of
  bounds: 580 errors).
- `initial(typed.parent_type)` of a path is its parent type (it was null, so `type_has_proc()` never left the first type: the
  178 + 35 DECLARE "hover/drag_onto names ..., which is neither a proc of the type" reports).
- `list + object` appends (only an object on the left asks for an operator): floor decals.
- `for(x in block(x1, y1, z1, x2, y2, z2))`, `in block(A, B)`, `in range()`/`orange()`/`view()`/`oview()`/`viewers()`/
  `oviewers()`/`hearers()`/`ohearers()` compile to `IterLoad` kinds 19, 6, 13, 14, 7, 8, 15, 16, 17, 18 that pop their arguments
  (six or two) and iterate the built-in's list; they popped one value (the iteration ran over a number or the center's contents, and
  left values on the stack). `orange()` is implemented; `view()` and the hearers family still raise by name.
- An atom's built-in `Crossed`/`Uncrossed`/`Cross`/`Uncross`/`Enter`/`Exit`/`Entered`/`Exited`/`Bump` with no DM override run BYOND's
  default; `walk(A, 0)` stops nothing (no walk runs); a walk in a direction raises.

Host corpus: the parked snippets (`host_values`, `vars3`, `ops3`, `rng2`) moved to `runtime/conformance/host` with a map and a DMI;
`bash runtime/tools/conformance_golden.sh --host` writes `host_golden.txt` (DreamDaemon 516.1687, headless); `cargo test -p
rustydream-bworld --test host_conformance` runs the corpus on bworld: 119 snippets, 108 equal, 11 listed in `host_known_differences.md`.

Boot (r3, no trace): Static entries 5.36 s (run25 9.04), Atoms 28.11 s (34.52), initializations complete 44.3 s (63.6), suite starting 50.9 s
(77.1); DreamDaemon 2.84 / 19.78 / 33.1 s.

**Floor heat (step 4), solved.** `BWORLD_HEAT_TRACE=x,y,z` prints every change of one turf's solid temperature with the bind and its DM
caller, and once a report of the turf and its neighbours as the heat core reads them (`BWORLD_HEAT_TRACE_ROW=n` adds n cells each way);
`BWORLD_EXT_TRACE=<a|b>` prints every call of matching Verdigris binds with their arguments and DM caller. Both stay.

- Symptom: `unit_test_settle_floors()` saw z1's airless floors (x 40-57, y 13-19, /area/space) lose about 2.1 K per hand-run step, 42.66 K
  in 20 steps (DreamDaemon: largest move 3.47 K). No DM code wrote them; the drop happened inside world steps only.
- Cause: a type path could not cross the bind boundary (`VgHost::to_host` raised "a type cannot be passed"). Verdigris' `air_template()`
  caches a turf's air template by `(type, initial_gas_mix, initial_temperature)` and reads `type` with `unwrap_or(0)`, so every turf type
  keyed as 0. `/turf/space` and `/turf/simulated/floor/airless` both have `initial_gas_mix = ""` and `initial_temperature = 293.15`; space
  registers first in each row, so every airless floor took space's immutable mixture as its template and its gas cell became a 2.7 K reservoir.
  `SolidGasExchange` then drained each floor into it at `GAS_COUPLING * conductivity` (0.016/s): about 2.3 K per 0.5 s step at 288 K,
  the same for every cell, which is why the drop looked uniform.
- Fix: a type value goes to Verdigris as BYOND passes it, its `.dmb` path tag and the type index (`HostValue::from_raw(tag, ty)`), and
  comes back as the same type (`TYPE_TAGS` in `bworld/src/ext.rs`).
- Evidence: r13 (rights2text) logs "the largest floor moved 3.47 K", DreamDaemon's run of 8d36d2b3ef logs 3.47 K; rights2text passes.
  Not covered by a host-corpus snippet: the corpus world does not load Verdigris, and the boundary is not visible from DM.

**Tests against DreamDaemon (r14, `data/runtime-boot/focus11.txt`: the 11 tests DreamDaemon passed at 8d36d2b3ef).** 7 pass on both:
rights2text, cow_list_shared_until_written, pref_composite_roundtrip, loot_roll_yields_table_item, after_owner_correct_forms_fire,
map_resolver_inherited, body_factor_book_text. 4 fail here only: alist_semantics ("islist() is FALSE for an alist": `islist()` of an
alist), amputation_needs_open_limb, body_injure_marks_dirty, draw_chair_follows_buckling (each "value stack underflow" in `Run()`: the
census's `Pop` group). Pre-test runtimes 56 (51 caught), whole run 62.

**Second batch (r22).** Each with a host-corpus snippet whose DreamDaemon golden it now matches (`host_census.dm`; corpus 128 snippets,
117 equal, the 11 known differences unchanged):
- `animate()` is an expression: `Animate`/`NullAnimate` push null (the compiler pops it after a statement call: the `update_transform`
  stack underflows), and set the target's animated vars to the end state at once (`census_animate_value`).
- `istype(alist, /list)` is false and `istype(alist, /alist)` true (`islist()` is a macro over istype in the game; `census_islist_alist`);
  `Copy()` of an alist is an alist that keeps null-valued keys (`census_alist_copy`).
- `text2ascii(T)` with no position reads the first character (it read position 0: `ReadRGB("#ffffff")` was null, and the DNA UI indexed it;
  `census_read_rgb`, the game's proc verbatim).
- A `list()` literal mixing pairs and plain items holds the plain items as elements (`list("a" = 1, "b")`; they were number keys: circuit
  pins made `new 2(...)`, closet decals blended a number; `census_mixed_list_*`). A named-argument package (the next instruction pops it
  as an arglist) keeps number keys, which is how a positional argument differs from a named one whose value is null.
- `fcopy_rsc()` of a compiled resource is the resource (`sound()`), of a path the compiled resource of that name; `fcopy()` writes a
  resource's or file's bytes (`census_fcopy_rsc`); `flist()` (`census_flist`); `text2file()` makes the directories of its path and
  `fdel("dir/")` removes a directory.
- `filters = null` (and `overlays`, `underlays`, `vis_contents`) leaves an empty list, so `filters += filter(...)` adds to it
  (`census_filters_cleared`).

Tests (r22, focus11): 10 of DreamDaemon's 11 pass; draw_chair_follows_buckling fails here on `oview()` (not implemented). Pre-test runtimes
56 -> 20 (18 caught), whole run 22. The pre-test groups left: `new` of an instance prototype 6, `view()` 4, then single sites
(`null.Copy()`, `null.set dir()`, `pipe_upsert_list`, two DECLARE variants rows, `fcopy_rsc` of a file outside the .rsc, `SwapColor`,
`Bad index: null`, regex `\l`, the banlist savefile).

**Third step (r23).** `new /type{var = value}` (an instance prototype: `get_tgui_plane_masters`) makes the type and runs the instance's
override proc after the type's initializers and before `New()` (`census_new_instance`; corpus 129 snippets, 118 equal, 11 known).
Pre-test runtimes 14 (12 caught), whole run 17; focus11 10 of 11.

| census (pre-test) | before lane 4 step 2 (r11) | r14 (heat fix) | r22 | r23 |
|---|---:|---:|---:|---:|
| errors (caught) | 56 (51) | 56 (51) | 20 (18) | 14 (12) |
| whole run | 60 | 62 | 22 | 17 |

Boot r23 (`BVM_ERR_TRACE=1 BVM_PROFILE=1`): Static entries 5.46 s, Atoms 31.13 s, initializations complete 50.76 s, suite starting 57.9 s;
DreamDaemon 2.84 / 19.78 / 33.1 s. Atoms is slower than r11 (26.57 s) because init no longer stops at the errors fixed above; not profiled.

**Where lane 4 stopped.** Landed: the census tool, the host corpus, the floor heat cause (types across the bind boundary), and the
fixes above. Not done: `view()`/`oview()` (pre-test 5, and draw_chair_follows_buckling's `Check_Dense_Object`): BYOND's line of sight
and its darkness rule (`luminosity`, `see_in_dark`) need their own snippets before an implementation; `SwapColor`; regex `\l`; reading a
BYOND savefile (the banlist); `fcopy_rsc()` of a file outside the .rsc; the single `null.set dir()`, `Bad index: null`, `pipe_upsert_list`
and DECLARE variants sites (each needs a trace to its cause). Next step: snippets for `view(d, center)` and `oview()` around opaque turfs
and dark areas against DreamDaemon, then the implementation; then a run of more cheap tests against DreamDaemon's list.


## 2026-12-07 Sight, boot errors, test match, speed (feat/runtime-boot-5, brief runtime_boot_5)

Same reproduction as lane 4 (the image from this worktree's test `.dmb`); runs here use `data/runtime-boot/focus11.txt` (the 11 tests of
lane 4's DreamDaemon list).

**Step 1, sight.** `view`, `oview`, `viewers`, `oviewers`, `hearers` and `ohearers` come from one kernel, `World::visible_turfs`
(`bworld/src/sight.rs`; the rule, the light model and the list order are in `runtime/docs/sight.md`). The rule was fitted to a new
DreamDaemon corpus, `runtime/conformance/sight` (163 snippets, `sight_golden.txt` from `conformance_golden.sh --sight`;
`cargo test -p rustydream-bworld --test sight_conformance`): 154 equal, 9 in `sight_known_differences.md` (the implicit `world.view` of a
world that never sets one, as the host corpus's `world_view_reads_radius`; six random dark scenes with lights of luminosity above 1 next to
walls, which the game's 0/1 lighting never makes). The kernel allocates nothing per tile (grids kept between calls) and reads opacity and
luminosity from a per-cell cache kept current where they change (`relocate`, a write of `opacity`/`luminosity`, turf replacement);
`BWORLD_SIGHT_CHECK=1` recounts and reports a stale cell. Also: a mob's default `see_in_dark` is 2 and `see_invisible` 0 (`BUILTIN_DEFAULTS`),
and a non-mob entering a turf goes before the turf's first mob (a turf lists its objs before its mobs). The host corpus is unchanged (129, 118
equal). An earlier golden had `oviewers()` listing a mob behind a wall; rerun on the same snippet (and six variants of it) DreamDaemon does
not, so `oviewers` is `viewers` without the centre.

Run s1 (focus11, `BVM_ERR_TRACE=1 BVM_PROFILE=1`): pre-test errors 14 -> 8 (6 caught): the `view()` group and the `null.set dir()` site are
gone. draw_chair_follows_buckling passes; 10 of 11 pass. after_owner_correct_forms_fire now fails on `IconMapColors` (a human's mask, made
in that test now that init gets further), then staleness reports of the organs' filter that follow from it.

**Step 2, boot errors.** Each site was traced to a cause, given a host-corpus snippet (`runtime/conformance/host/host_boot5.dm`,
`vars_atom.dm`; goldens regenerated with `conformance_golden.sh --host`), then fixed in the host:

- The two DECLARE variants rows and `pipe_upsert_list`: an atom's `vars` lacked the built-in vars (`desc`, `icon_state`, ...). `vars` now
  lists DreamDaemon's per-kind blocks (atom, movable, mob, turf, area, image) and the declared vars sorted by string id (`vars_atom_*`).
- `Bad index: null`: `L[null] = x` adds a null key, `L += null` appends one and `L -= null` removes one (`null_key_set`, `list_add_null`).
- Regex `\l`/`\L` are `[A-Za-z]`/`[^A-Za-z]`; a bare `\u`/`\U` is DreamDaemon's "bad escape" error, `\uXXXX` a code point.
- `SwapColor`, `MapColors`, `Crop`, `Scale`, `Turn` (multiples of 90) of an icon; `ICON_ADD`/`ICON_SUBTRACT` keep the destination alpha
  (`icon_*` snippets). `isicon()` is true for a resource, an icon or an `/icon`; `icon(file, state)` renames the state to "".
- `fcopy_rsc()` of a file outside the `.rsc` or of an icon object makes a cache entry (an icon's bytes are a DMI written from its pixels).
- `world.Profile(..., format = "json")` is `"[]"`; `text2file` appends a newline per call.
- `savefile.ExportText()` in DreamDaemon's text form (nodes in creation order; an icon is an `object(".0")` node with base64 `filedata`),
  which `icon2base64` cuts apart (`savefile_export_text`; the DMI length and crc are masked, our encoder's bytes differ).
- The banlist savefile: a **reader** of DreamDaemon's binary savefile format (`bworld/src/savefile_byond.rs`: the block chain, the XOR
  streams, null/text/path/number/object/list values). Our own savefiles stay in memory and are never written to disk, so it is not our
  writer and reader agreeing. A directory lists by (length, bytes); a second handle's first `>>` returning null is a DreamDaemon quirk
  (`host_known_differences.md`).

Pre-test runtime errors per run (focus11): s1 8 (6 caught), s2 2 (2), s3 4 (2; ExportText, an icon's fcopy and turn, which s2's isicon fix
reached), s4 **0** (whole run 0). s4: Static entries 5.63 s, Atoms 30.32 s, init complete 49.95 s, suite start 57.22 s (a test-match compile
ran beside it). 10 of 11 pass; after_owner_correct_forms_fire fails on a STALE draw of an organ's filter (the cached draw and a fresh one
differ), a host difference left for step 3.

**Step 3, test match.** `runtime/tools/test_match.sh <list> [--golden X.json] [--out dir]` runs a list of unit tests once under
DreamDaemon (`tools/focused_test.sh --force`, or an existing record) and once under bworld (one capped world from an image of the same
test `.dmb`) and reports each test as matched, differing or not run. Three rounds of 40 (`data/lane5/round_{a,b,c}.txt`; round c's two
abstract parents were replaced by concrete children). All 40 passed on DreamDaemon in each round.

| Round | First run (matched / differing / not run) | After the fixes |
|---|---|---|
| a: procs, lists, text, json, regex, savefiles | 35 / 5 / 0 | 40 / 0 / 0 |
| b: clock, timers, requests, ops, tracked, stats | 38 / 2 / 0 | 40 / 0 / 0 |
| c: movement, atmos, body, looks, loot, construction | 33 / 5 / 2 | 40 / 0 / 0 |

Causes fixed, each pinned by a host-corpus snippet (`host_boot5.dm`):
- `step()`, `step_to()`, `step_towards()`, `step_away()` call the mover's `Move()` (gibs streaks; `step_to` takes the direct step only).
- `~=` compares associated values; `&`, `|`, `^` and their `=` forms keep each item's association (sortAssoc, the transcore records);
  `L.Copy(0, n)` starts at 1.
- `ref()` of a text; `S["key"]` read as a value (RemoveBan); `generator()` makes a /generator (its `Rand()` is not built).
- `x.appearance` is an interned snapshot and `x.appearance = y` copies the look: `iconstate2appearance()` gave null, so every text-state
  overlay (a cabinet's door, a beehive's frames) was dropped; it also fixed the photo copy and the organs' STALE draw (`after_owner_*`).
- `image(template)` copies an image's or atom's look; a text first argument is an icon_state; argument lists carry positions by number;
  `/image/New(...)` through `..()` applies its arguments (motion echoes); `icon_states(image)` is "bad icon".
- A filter's icon and `fcopy_rsc(icon)` are one unnamed cache resource per distinct image; `matrix(M)` copies.
- Raising `world.maxx`/`maxy` grows the grid: `world_size_grow_for_templates()` makes the test world 256x256 at `world/New`, as on
  DreamDaemon. Boot now makes 196,608 turfs instead of 30,000 (step 4 measures it).

**Step 4, first speed pass.** One profiled boot (`BVM_PROFILE=1`, `data/lane5/p1.log`, the test image of the 256x256 world, focus11).
`BVM_PROFILE` now also prints, for each system window named in `BVM_PROFILE_SYSTEMS` (default `Atoms,Static entries`): DM procs by self
time with their call counts, opcodes, GetVar/SetVar by variable kind, field writes by name, and host built-ins. A window ends at the
game's "System X initialized" line. Sampling times 1 instruction in 64 and costs about 60-70 ns a sample, so the sampled totals run
about 20 % over the real ones (Atoms 48.9 s sampled against 40.5 s real).

Static entries (before): procs by self time, sampled.

| Proc | Self ms | Calls | Why |
|---|---|---|---|
| static_entries_build | 1029 | 0 (entered before the window) | the loop over every type's compiled entries |
| entry_signature | 847 | 26,730 | text keys built per entry |
| type_trait_table_build | 828 | 25 | walks every type per trait |
| static_find | 451 | 31,043 | list scans per lookup |
| static_table_groups | 338 | 1 | groups the table once |

Opcodes: ListSet 1664 ms (353 k), GetVar 1195 ms (12.5 M). Host built-ins: `New` 355 ms over 44,718 calls.

Atoms (before): procs by self time, sampled.

| Proc | Self ms | Calls | Why |
|---|---|---|---|
| InitAtom | 5931 | 203,532 | one per atom; about 29 us of its own instructions each |
| /turf/space/space_appearance | 2926 | 184,361 | one per space turf; its `appearance =` write costs 6.6 us in the host |
| caps_init | 1284 | 203,158 | one per atom |
| table_initialize | 1207 | 184,712 | one per atom |
| boot_created_hold | 1050 | 201,359 | one per atom |

These are per-atom costs times 196,608 turfs (the world grows to 256x256 at `world/New`): nothing is called more often than once an
atom. Opcodes: GetVar 13.2 s over 110.8 M runs (an `x.field` read 239 ns against 76 ns for a local), SetVar 4.2 s, ListGet 2.8 s.
Host built-ins: `New` 1295 ms over 132,716 calls (9.7 us each), `isturf` 264 ms.

Fixed: `new` wrote every type default twice. The host's `new_object` copies the type's flattened default table; the interpreter's
`apply_defaults` then wrote each declared default of every type in the chain again, one `set_var` each, allocating a name copy per var.
A host now says it already gives a new object its defaults (`Host::new_object_has_defaults`, bworld: yes, registering a default `tag`;
a turf replaced in place still takes them through `set_var`). `New` drops from 1295 to 218 ms (Atoms) and 355 to 84 ms (Static entries),
sampled. Not fixed, under 3 % each: `appearance =` on space turfs (about 1 s sampled), the regex map lookup on every field read.

Before and after, unprofiled, tracing off, the same flags (`BWORLD_MAX_TICK`, focus11, `staleness=bounded`); the "before" binary is
the same tree with `new_object_has_defaults` false. The machine ran other lanes and the user's programs throughout: run to run noise is
about 5 %, larger than the change.

| Run | Static entries | Atoms | Init complete | Suite start |
|---|---|---|---|---|
| before, full | 4.93 s | 36.63 s | 72.13 s | 80.40 s |
| after, full | 6.55 s | 38.82 s | 64.18 s | 75.48 s |
| before, to Atoms (2 runs) | 5.66, 5.39 s | 39.59, 38.39 s | | |
| after, to Atoms (2 runs) | 5.04, 4.88 s | 38.69, 38.04 s | | |
| profiled before / after (p2 / p3) | 5.54 / 5.59 s | 41.05 / 33.47 s | | |

The paired quick runs show about 1-2 % off Atoms and 10 % off Static entries; the profiled pair shows 18 % off Atoms but that pair is
not paired in time. Honest reading: `New` lost about 1 s of host time per boot, and the rest is noise. Both suites passed 11/11 with 0
runtime errors.

### Where lane 5 stopped

- Landed: the sight kernel (step 1), zero pre-test runtime errors on focus11 (step 2), three test-match rounds of 40 at 40/0/0 (step 3),
  the profile windows and the double-defaults fix (step 4).
- Next costs, in order: InitAtom and the per-atom capability procs (game DM, run once per atom on 196,608 turfs: a faster VM dispatch
  is the lever, not a host fix); `x.field` reads at about 140 ns over a local (an `Arc` clone, a regex map lookup, a binary search of
  the type's var table, a deleted check); `appearance =` copies (20 interns and 20 get/set pairs each).
- Known differences left: `generator().Rand()` is not built; `image(/icon)` keeps the /icon object (DreamDaemon stores a resource);
  `step_to` takes the direct step only (no path search); the savefile second-handle quirk; the sight differences listed in
  `host_known_differences.md`.
- Timing on this machine needs paired, repeated runs: a single before/after pair is within the noise.


## 2026-12-07 Whole-tier test census (feat/runtime-match-6, brief runtime_match_6)

**Tool.** `runtime/tools/test_census.py` runs the whole normal tier on both sides in consecutive capped worlds and keeps one results
file. State lives in `data/test-census/<name>/` (`inventory.txt`, `dd.json`, `bw.json`, `census.tsv`):

    python3 runtime/tools/test_census.py inventory data/rm6/inv_bworld.json --out data/test-census/normal
    python3 runtime/tools/test_census.py dd --out data/test-census/normal --chunk 450          # one focused_test.sh world
    python3 runtime/tools/test_census.py bw --out data/test-census/normal --image game.img --exe <copy of explore.exe> --chunk 500
    python3 runtime/tools/test_census.py forget --out data/test-census/normal --label why    # rerun differing tests on a new binary
    python3 runtime/tools/test_census.py report --out data/test-census/normal

The inventory is the harness's own listing: the world param `test-inventory-file` makes unit_test.dm write its eligible list after
the tier filter and the priority sort (one bworld boot, `test-tier=normal`): **8356** normal-tier tests (8625 test types compiled, 229
abstract or focus_only, 29 exhaustive, 11 E0). No per-test DreamDaemon record of the whole tier was on disk (the post-push runs are
boot_gate only, the last full-suite JSON is from September), so the DreamDaemon side runs `tools/focused_test.sh --force` in chunks of
450 (about 9-12 minutes each; a chunk of 600 met the 10-minute cap at 587 tests). A world that is stopped before it writes its results file is read from its
runtime.log (`PASS`/`FAIL` lines, the `::error` message, `UNIT TEST RUNTIME` lines); a test running past `--test-limit` (90 s) is
recorded as `timeout` and not run again; a test in progress at two world caps likewise. The cause group of a differing test is the first
runtime bworld reports that DreamDaemon does not (built-in name, a read of a type or proc path, ...), else the first failing line.

### Where lane 6 stopped

**Census table (normal tier).** `test_census.py` over the 8356-test inventory, in two halves (`data/test-census/normal-t1`,
`normal-t2`), with explore at 17b34a9f63c for the differing rows:

| inventory | run | matched | differing | timed out | not run |
|---|---|---|---|---|---|
| 8356 | 8355 | 8311 | 32 | 12 | 1 |

Differing by group: drawing and previews 13, DreamDaemon fails where bworld passes 8 (`tmp/human_bakes` DMI metadata, the
preview iconforge "Failed to open", `hop_cache_hits` state leak, `light_declared_glow_casts`), `Database` (sqlite) 2, single causes 9.
The 12 timeouts are reference-count-heavy tests (`gc_sweep`, `ref_holders`, `table_ref_hold`, `verdigris_returned_list_refs`,
`refs_teardown_property`, ...), the wiki tests, `preview_frames` and `algae_farm_converts`.

**Causes fixed** (each with a host-corpus snippet in `runtime/conformance/host/host_match6.dm` and a DreamDaemon 516.1687 golden; the
snippet name follows each item):

- Batches 1-3 (2d79364cfca, 7baa75d656e, a4122ed6818, 0167d17db18, ab2bfb042fb, 11e14229800, 4c7ab05c063, 78bab2c088d, 2573d73978c):
  the first census groups (ispath, SetIntensity, walk stop, DMI zTXt, icon arithmetic, null-conditional named args, file line ends,
  contents list procs, area contents, procpath, call() by a run-time name, an area's coordinates).
- 0869d69f75e: `global.vars` iteration and `in`; `x in` a number or text is false; colour text normalised on write and in compiled
  defaults (`color_text_normalised`, `color_names`); a named argument spelled positionally (`named_arg_spelled_positionally`);
  `~=` on matrices (`appearance_vars_equivalent`); `initial()` of an instance prototype.
- 745d59f6019: `vis_contents` holds each object once (`vis_contents_unique`).
- 642d2855305: typed loops admit plain movables (`for_typed_plain_movable`).
- d65f2dc1f99: articles of proper names (`article_proper_names`), view()/range() of a carried centre (`view_includes_carried`),
  the type verbs in `verbs` (`verbs_hold_type_verbs`), a subtype's constant over an initializer-built default (`list_default_overridden_null`),
  `Logout()` default (`logout_default`).
- 39ccd947ab4: `initial()` of a built default and through a null typed var.
- 4c9144088d4: an image's loc is an attachment, not a container (`image_loc_not_contents`; 490 cascading Uncrossed() failures).
- c74b1714caf: `visibility` is a boolean view of `invisibility` (`visibility_boolean`).
- 7529dd029ec: the walk family (`walk`, `walk_to`, `walk_towards`, `walk_away`, `walk_rand`) steps movers on the world clock, a step
  before the fibers of its tick (`walk_family`).
- 7b76def9989: the map's atoms get New() before world/New() (an area's and a turf's with no argument, `map_atoms_new`): /area/New
  registers GLOB.areas_by_type, which gravity discovery walks; an area's x, y, z bypass the field cache (`area_coords_cached`);
  `x in initial(list default)` is false (`in_initial_built_default`).
- 269f0a5cba5: turn() of an icon file (`turn_icon_file`).
- 1a05cbcac44: typesof() lists a parent before its children, siblings in declaration order (`typesof_label_order`; the image numbers
  a parent after its children).
- d6f4ad19d89 (c636e169b07): turn() of a direction goes anticlockwise (turn(NORTH, 90) is WEST; it went clockwise), and turn() of
  anything but the eight directions by a non-zero angle is a random one of the eight (`step_no_direction`; a table flip recursed on
  turn(0, 90) == 0). The error trace prints the stack at a recursion limit.
- 53ed0272d81: a loc inside the object itself is refused (`loc_cycle`).
- b51dfe33576: a verb called as a proc runs a subtype's override, and the override's `..()` reaches the verb (`verb_override_set_name`;
  cancel_camera() under `set name = "Cancel Camera View"`).
- 17b34a9f63c: `initial()` of an undeclared `visibility` is 1, so a saved vore belly no longer writes it (`initial_visibility`).

**Still different.** Drawing and previews: the look and limb preview regeneration, `human_draw_damage_overlay_follows_injury`,
`worn_redraw_glasses_toggle`, `profile_human_look_copies`, `body_render_real_character`/`_portrait`, `hair_gradient_draws`,
`preview_frames_follow_wings`, `human_bake_animated_tail_draws_without_icon_operations`, `portrait_animated_matches`,
`circuit_hologram_animated`, `preview_async_matches_getflaticon` (the icon pipeline's pixels and bakes). The built-in `Database` has no
engine (2 sqlite tests; it fails loudly). `savefile.Flush` is undefined (`interim_player_notes_delete_actor`). Single causes not found
yet: `loadout_swap_evicts` (the second `set_body_slot` is refused), `vending_product_forge_matches`, `p2_storage/picking_up_a_storage_closes_it`,
`interim_particle_parent_cleanup/attached`, `round2_tele_beacon_native_warning`, `ai_port_sakimm` (a `hop_cache_hits` leak).
`rust_heap_peak_bounded` needs the tracking allocator, and `alist_object_key_refs` and the timeouts are reference counting (the
storage lane, feat/runtime-speed-1).

**Not verified.** Walk timing past the snippet (lag rounding, walks across a sleep). DreamDaemon's exact random draw for turn() of a
non-direction (the snippet only checks that the result is one of the eight). The argument a map movable's New() gets (its turf is
assumed; the golden covers areas and turfs). The census halves ran in a split order and part of the first half ran with an earlier binary
(before the turn() and verb fixes); only differing rows were rerun with the later binaries, so matched rows were not re-verified. The
DreamDaemon rows come from chunks of 450 tests, so a test that depends on what ran before it in its world can differ by chunking.

## 2026-12-07 Variable access, object storage, dispatch (feat/runtime-speed-1, brief runtime_speed_1)

Same reproduction as lane 5 (image of this worktree's test `.dmb`, built at add0a6ab93; `data/runtime-boot/focus11.txt`). Timing
runs: `BWORLD_MAX_TICK=60000 BWORLD_TIMEOUT=540`, the focus11 params, tracing off. The machine ran other lanes throughout, and one
binary run alone moved 32 s to 46 s in Atoms between runs, so every before/after pair below ran the two binaries **at the same
time** (same load), alternating which started first.

**What the per-read "regex lookup" was.** `read_field` asked `regex_get(obj, name)` first on every `x.field` read: a hash lookup of
the object id in the interpreter's map of `/regex` objects (their `name`, `text`, `match`, `index`, `next`, `group` live in the VM,
not in the host). It now runs only when a regex exists, and the field cache never caches a `/regex` subtype.

**1. Slots and guards (bworld `types.rs`).** Each type's storage is a slot vector laid out prefix-compatibly: a child keeps every slot
of its parent and appends its own new variables, so a variable has one slot in the whole subtree of the type that first has it
(`TypeInfo::slots`/`layout`; `layout_holes` in the type report stays 0). Types are numbered in depth-first preorder (`pre`, `last`),
so "descends from T" is `T.pre <= pre <= T.last` (`is_a` uses it). `TypeTable::field_guard(t, name)` gives (lo, hi, slot).

**2. Field cache (bvm `fieldic.rs`, `fastcode.rs`).** A field access resolves once per site to a slot and a preorder range guard
(`Host::field_slot`, `slot_read`, `slot_write`, `type_key`): one entry serves every subtype; a guard miss refills it. Built-ins the
host computes resolve to an id (`loc`, `x`, `y`, `z`, `type` on atoms, guarded by the largest ancestor whose subtree stores no
variable of that name; `world.time`, `maxx`, `maxy`, `maxz`), dispatched on the id. Not cached: `vars`, `parent_type`, names some
type declares `var/global`, `/regex` objects, and writes with side effects (`tag`, `opacity`, `luminosity`, `appearance`: they keep
the name path, `set_var`). Sites in pre-decoded code have their own entry (dense, never evicted); other `VarRef::Field` nodes use a
direct-mapped table keyed by node address. Counts: `field_ic` (read/write hit, miss, by name), evictions, per-site hits and misses
and slow reads by name under `BVM_PROFILE` (`[profile] ... field cache`, `[boot-image] field cache (whole run)`).

**3. Storage (bworld `world.rs`).** An object's slots are its type's shared default vector plus up to 16 overrides; a write equal to
the default drops the override (no reader can tell); the 17th distinct override copies the vector and the object writes in place
from then on (`World::set_slot`, `Obj::slot`). `initial()` reads the type table, unchanged. List-literal defaults are built by the
type's initializer per instance as before (new host snippet `speed1_list_default_per_instance`). `[profile] ... object storage`
prints objects, sharing, override counts, bytes per object, turf writes by name.

**4. Values.** `Value` is 24 bytes (text is `Arc<[u8]>`, a fat pointer); numbers and null carry no count; a slot read clones one
value (a count bump only for text). Not changed in this lane.

**5. Pre-decoded instructions (bvm `fastcode.rs`).** The profile showed the cost is per instruction, not per proc or per field: a
local read and a jump each cost 30-40 ns in a tight loop. On its first run a proc's common instructions are resolved into `Fast`
forms (GetVar/SetVar of a local, an argument, `l.f`, `a.f`, `src.f`, the Cache register's field; PushInt/PushVal constants;
Jmp/Jz/Jnz/JmpAnd/JmpOr; Test, Not, IsNull, Ret, End); everything else runs through `exec` unchanged. Simple built-ins pop up to four
arguments into an array instead of allocating a vector, and `ops::lookup` is a direct index (it was 1.5 % of a boot as a binary
search). `BWORLD_PCSAMPLE=<ms>` (bworld `pcsample.rs`) samples the interpreter thread's instruction pointer for `llvm-symbolizer`.

Counts (Atoms window, `BVM_PROFILE=1`):

| | before (add0a6ab93) | after |
|---|---:|---:|
| field cache read hit rate | none | 93.8 % (by name: `vars`, `contents`, a few undeclared names) |
| field cache write hit rate | none | 91.2 % (the rest: `appearance`, `luminosity`, `tag`) |
| bytes per object (record + own vectors + overrides/extras/contents) | 2290 | 402 |
| objects sharing their type's defaults | 10,315 of 623,679 | 616,147 |
| turf vectors copied | 196,608 (3.8 KB each) | 580 |
| turf slot writes per turf / slots that differ from the default | 22.65 / 5.22 | same |
| GetVar `x.field` / local, sampled (includes the timer, about 40 ns) | 242 / 77 ns | 181-213 / 64-70 ns |

Micro-benchmark (`data/speed1/bench`, 5 M iterations of one statement, medians of 3 alternating runs, ns per iteration):

| statement | before | after |
|---|---:|---:|
| empty loop | 70.6 | 67.5 |
| `x = 5` | 146 | 115 |
| `x = y` | 161 | 118 |
| `x = D.a` | 228 | 146 |
| `x = a` (src field) | 239 | 138 |
| `D.b = i` | 303 | 152 |
| `x = D.type` | 264 | 163 |

Over the `x = 5` line, a local read costs about 3 ns plus a PushInt and a field read about 31 ns plus a PushInt (before: 15 and 82).

Boot, both binaries at once (seconds; DreamDaemon 2.84 / 19.78 / 33.1):

| pair | Static entries before / after | Atoms before / after | Init complete before / after | Suite start* before / after |
|---|---|---|---|---|
| 1 | 5.99 / 4.66 | 44.17 / 32.80 | 69.76 / 53.39 | 76.93 / 57.97 |
| 2 | 6.10 / 4.66 | 46.29 / 35.09 | 72.82 / 57.06 | 78.56 / 61.51 |
| 3 | 6.25 / 4.90 | 44.37 / 34.10 | 71.33 / 55.43 | 77.30 / 60.07 |
| median | 6.10 / 4.66 (-24 %) | 44.37 / 34.10 (-23 %) | 71.33 / 55.43 (-22 %) | 77.30 / 60.07 (-22 %) |

(*from "World loaded" to "Unit-test suite starting".) A three-way run split the steps: base 45.70, steps 1-3 alone (slots, cache,
storage) 44.73, all steps 35.59 s Atoms: slots, cache and storage give about 2 % (kept: the pre-decoded field forms are built on
them, and the storage is 5.7x smaller); the pre-decoded instructions give the rest. Every run passed focus11 11/11 (DreamDaemon
11/11, `data/test-runs/20261207T091008_add0a6ab93.json`). Host corpus 136 snippets (7 new, `host_speed1.dm`: one site over many
types and sibling branches, writes per object, list defaults, a regex beside a datum, a turf replaced under a cached site,
built-ins through a site; golden from DreamDaemon 516.1687), the 11 known differences unchanged; sight corpus unchanged.

### Where speed lane 1 stopped

- Atoms is 34-35 s against DreamDaemon's 19.8 s. A sampled boot (`BWORLD_PCSAMPLE=1`) is flat: no function over 8 %. The cost is the
  generic interpreter for the instructions that are not pre-decoded (calls: CallGlob, Call, CallStatement and `push_frame`; ListGet;
  IterNext; Format), `Result`/`Place` plumbing in `exec`, Value clone/drop, list searches (`dm_eq`, `DmList::position`: game `in`
  and `Find`), and `refcount()` heap walks (`visit_object_values`, about 5 % of samples).
- Next: pre-decode calls (callee resolved per site, argument vectors without allocation, frames from an arena: `push_frame` and
  `Frame` are large), ListGet/ListSet, IterNext, and the host built-ins' dispatch by name string (`World::builtin` matches the
  opcode's name text; a table by opcode is the fix; that file is lane runtime-match-6's).
- Not verified: lane 5's three rounds of 40 (their lists were not kept in any slot); focus11 and the conformance corpora are the check.
  The sampled per-op ns include about 40 ns of timer; the micro-benchmark is the better ns figure.

## 2026-12-07 Interpreter loop, frames, calls (feat/runtime-speed-2, brief runtime_speed_2)

**Micro-benchmark (step 0).** `runtime/bench/micro/bench.dm` times one statement per row in a calibrated loop (about 2 s each, n capped
at 16 M: past 2^24 an f32 counter stops counting), and DreamDaemon and bworld run the same `.dmb`:
`python3 runtime/tools/bench_micro.py build`, `dd --runs 5`, `ours --runs 5 --label L [--exe hostconf.exe]`, `table --labels a,b`
(rows in `data/bench-micro/`, each run holds a test-world slot and is capped). Medians of 5, ns per iteration (loop included); "net"
is less the empty loop. DreamDaemon is 516.1687 headless. Same machine, other lanes running.

| statement | DD | before | after | before/DD | after/DD |
|---|---:|---:|---:|---:|---:|
| empty loop `i <= n; i++` | 119.5 | 200.4 | 49.8 | 1.68 | 0.42 |
| empty loop `in 1 to n` | 39.5 | 63.5 | 11.3 | 1.61 | 0.29 |
| `x = 5` | 175.6 | 240.4 | 76.6 | 1.37 | 0.44 |
| `x = y` | 185.3 | 255.7 | 82.6 | 1.38 | 0.45 |
| `x = y + i` | 220.1 | 332.9 | 105.3 | 1.51 | 0.48 |
| `x = D.a` | 282.9 | 290.1 | 109.8 | 1.03 | 0.39 |
| `D.b = i` | 235.7 | 284.4 | 109.0 | 1.21 | 0.46 |
| call, 0 args | 362.1 | 492.9 | 243.8 | 1.36 | 0.67 |
| call, 3 args | 433.0 | 604.9 | 307.0 | 1.40 | 0.71 |
| `D.m0()` | 432.3 | 510.3 | 260.2 | 1.18 | 0.60 |
| `for(x in L)` per item | 110.7 | 141.6 | 88.3 | 1.28 | 0.80 |
| `x = L[3]` | 246.1 | 335.6 | 108.6 | 1.36 | 0.44 |
| `L[3] = i` | 262.6 | 330.6 | 122.9 | 1.26 | 0.47 |
| `L += i` | 354.6 | 567.7 | 224.7 | 1.60 | 0.63 |
| `s = a + b` (text) | 448.0 | 596.7 | 341.0 | 1.33 | 0.76 |
| `s = "[a] [b]"` | 859.6 | 812.6 | 306.9 | 0.95 | 0.36 |
| `istype` | 297.4 | 384.3 | 124.4 | 1.29 | 0.42 |
| `new /datum` dropped | 389.3 | 972.5 | 454.6 | 2.50 | 1.17 |
| `new /datum`, `del` | 503.7 | 1351.7 | 715.1 | 2.68 | 1.42 |

**What one instruction paid for (step 1).** The empty loop is seven instructions; removing one cost at a time from the old loop
(medians of 3, cumulative, ns per iteration: 199.6 baseline): the per-opcode counter and the profile test 13 ns (7 %), the
`CURRENT_OP`/`DUMP_REQUEST` atomic store and load per instruction 16 ns (8 %), the budget check and the debug-marker test within noise.
The rest (about 170 ns) was the generic path (`exec` and its `Result`/`Place` plumbing) for two of the seven instructions, the
frame lookup per instruction and Value moves.

**What changed (step 2).**
- One decoded loop (`fastcode.rs`): every proc has a decoded form (`Fast`), and `step()` runs it; an operand form not covered falls to
  `exec` through one cold helper, so the form is total. The loop is two monomorphised copies, one for `BVM_PROFILE` (counts, timing,
  allocation attribution) and one without any of it. The budget and the stall watch are checked on back-edges and at frame entry, not
  per instruction; `CURRENT_OP` is stored only on the generic path. Every trace flag still works.
- Decoded forms for: locals/args/`.`/src/global reads and writes, `x++`/`x += n` on a local, compare and arithmetic, bit ops, `for`
  ranges on a local, list index read/write, `istype`, global calls (`CallGlob`) and method calls (`CallMethod`) with a per-site inline
  cache (receiver type to proc), pop.
- Frames: per-proc defaults precomputed (`proc_defaults`), locals/args vectors from a pool (`vec_pool`) and given back on return;
  `bind_args` compares names in the image; proc names by id cached.
- Types: `is_subtype` is O(1) (preorder numbering). `new` reads a per-type plan (`NewPlan`: New proc, initializers).
- Text: `format` writes into one reused buffer; `L += x` of one non-list value pushes in place; list search matches on the needle's
  kind once.
- Allocation accounting: `BVM_PROFILE=1` prints heap allocations by opcode per window (the explorer's counting allocator).
- Recursion limit: 200 frames with DreamDaemon's message (was 1000).

**Paired boots** (focus11, the two binaries started together, 3 pairs, medians, seconds; before = master at the lane's start,
after = the lane's head after its last master merge). DreamDaemon's Atoms is 19.8 s.

| | Static entries | Atoms | Init complete | Suite start |
|---|---:|---:|---:|---:|
| before | 4.84 | 34.15 | 56.33 | 64.30 |
| after | 3.56 | 26.03 | 42.75 | 49.47 |

Tests: before 10 of 11 (`after_owner_correct_forms_fire`, a DMI read), after 11 of 11 (it passes after the master merge; the cause was not traced).
Repro: `data/speed2/pair.sh <tag> <exeA> <exeB>` (a scratch script, not committed: two `explore.exe` runs with the focus11 params above).

### Where speed lane 2 stopped

- Every benchmarked statement is now faster than DreamDaemon except `new` (1.17x dropped, 1.42x with `del`): bvm has no refcount or
  collection, so a dropped datum stays (a known difference), and `del` walks for references.
- The empty `i <= n; i++` loop is 50 ns, not the 20 ns target: seven decoded instructions with a back-edge check. A fused
  compare-and-branch on a local (`GetLocal; GetArg; Tle; Jz`) is the next step; the `in 1 to n` form (one instruction) is 11 ns.
- Atoms is 26 s in a paired boot (two worlds at once), 24 s alone, against 19.8 s. A sampled boot (`BWORLD_PCSAMPLE=1`) is flat:
  about 19 % in system DLLs (the allocator: remaining allocations per window are `x.vars`/`contents` reads building lists, JoinText,
  IterLoad snapshots, Call argument vectors), the hottest in-module addresses are object-slot loads (cache misses over 627 k objects),
  then Value clone/drop and `Arc` text refcounts. Turf `appearance = x` writes 16 slots (3.9 us each, 1.3 s of Atoms under profile):
  an appearance id per object would cut it (host side).
- Host built-ins are still dispatched by name text (`World::builtin`, lane runtime-match-6's file).
- Not verified: the whole-tier census (`test_census.py`) was not run; the corpora, the bvm/bworld cargo tests and focus11 were.
  `host_known_differences.md` lists the recursion limit off by one frame against DreamDaemon (196 vs 197).

## 2026-12-07 Object lifetime, tick benchmark (feat/runtime-speed-3, brief runtime_speed_3)

**Lifetime rules (part 1).** bvm counts references and frees an object or list when its count reaches zero, as DreamDaemon does.
- A count is one stored place: an object slot, a list item or associated value, a global, a frame's local, argument, `src`, `usr` or
  `.`, an iteration snapshot, a parked fiber's value stack, and the host's holders (an atom's container, `world` variables, the tag
  registry, an appearance's lists). Every store goes through a counted path (`Vm::store_counted`, `store_var`, `ListMut`, the host's
  slot writes); `Counts::underflows` (`[live] underflows=`) is zero over boot and 120 s idle.
- Expression temporaries (the running fiber's value stack, the `cache`/`cache_key` registers and their saved copies, a pending return
  value) are not counted. The reclaim step (`Vm::reclaim`, `lifetime.rs`) runs at an instruction boundary of the outermost
  interpreter loop (`nest == 0`) when something reached zero; it keeps what a temporary still holds and looks again after the next
  local store, discarded value or statement marker at or above that frame (`kept_depth`). A value just made (`new`, `list()`) waits
  in `Counts::fresh` until the next statement, store, pop or stop, where it has nearly always reached a variable.
- Freeing an object runs its `Del()` (if the type has one) as a nested call; if `Del()` stored `src` somewhere the object stays
  (`resurrected=`). Then its slots, extras, tag and cached lists are released last first, from a work list (no recursion, so a long
  chain frees in one pass), and its id goes on a free list for the next object made (lists likewise, `ListStore` with `in_free`).
- `del x` runs `Del()`, releases what `x` held and leaves a tombstone while references remain; the record is freed when the last
  stale reference goes.
- No cycle collection: a cycle stays until something `del`s a member, as on DreamDaemon.
- Atoms on the map are held by their container's `contents`; an atom in null with no other reference is freed.
- Tracing: `BVM_RC_KEEP_TRACE=1` (each reclaim pass and what it kept, with the holding frame and pc), `BVM_RC_TRACE=1` (first
  underflows), `BVM_RC_CHECK=1` (`refcount()` against a heap walk), `BWORLD_LIVE_EVERY=<s>` (`[live]` counts).
- Host corpus `host_lifetime.dm` (`lt_*`, DreamDaemon goldens); `host_known_differences.md` lists `lt_assoc_counts`, `lt_overlays` and
  `lt_refcount_places`: the number `refcount()` reports for an associated key and in two transient positions, and an overlay object
  that goes with its holder rather than when `vis_contents` is cut; no object goes earlier than on DreamDaemon.

**Live objects** (`runtime/tools/bench_tick.py run --live 10`, the `-DBENCHMARK` world plus the probe `runtime/tools/bench/live_objects.dm`,
`for(var/datum/D)` and `for(var/atom/A)` counts; boot, then 120 s idle; both hosts flat after init):

| | after init | +60 s idle | +120 s idle |
|---|---:|---:|---:|
| DreamDaemon datums / atoms | 151 622 / 203 203 | 165 552 / 203 915 | 165 639 / 203 915 |
| ours datums / atoms | 175 117 / 204 098 | 177 436 / 204 249 | 178 016 / 204 249 |
| ours before this lane | | 567 936 / 203 979 (and growing) | |

The remaining 12 k datums (a type census at 100 s, `--census`): 5 073 `/image`, 4 499 `/matrix`, 1 750 `/mutable_appearance`, 532
`/datum/gas_mixture/turf`; every other type is within 200 of DreamDaemon. Whether DreamDaemon's `for(var/datum/D)` lists images,
matrices and mutable appearances at all was not checked. Ours grows about 600 datums over 120 s idle against 90 on DreamDaemon,
over ten times as many ticks (below).

**Idle tick benchmark (part 2).** `runtime/tools/bench_tick.py` (`build`, `run --host dd|ours`, `table`) runs the game's `idle` scenario
(the kernel's tick meter, `code/tests/benchmarks/_benchmark.dm`), 120 s with no clients. Our clock is not paced, so compare per tick.

| run | init s | ticks | mean ms/tick | p50 | p99 | max |
|---|---:|---:|---:|---:|---:|---:|
| DreamDaemon | 52.7 | 4 720 | 2.315 | 1.500 | 6.250 | 100.6 |
| ours | 52.4 | 48 887 | 2.281 | 1.500 | 9.500 | 126.1 |

Top systems, ms per tick (fires): DreamDaemon Behaviours 1.155 (4 724), Lighting 0.043, Radiation 0.013, Stat Panels 0.011; ours
Behaviours 1.854 (54 948), Lighting 0.040, Atmospherics 0.026, Radiation 0.017. Our Behaviours costs 1.6x per tick.

**Micro-benchmark** (`runtime/tools/bench_micro.py`, medians of 5, ns per iteration; before = master at the lane's start, after = the
lane's head; other lanes were running):

| statement | DD | before | after | after/DD |
|---|---:|---:|---:|---:|
| empty loop | 124.6 | 61.3 | 55.1 | 0.44 |
| `x = D.a` | 267.8 | 111.5 | 119.1 | 0.44 |
| call, 0 args | 343.2 | 271.9 | 286.2 | 0.83 |
| `L += i` | 331.0 | 240.0 | 255.2 | 0.77 |
| `s = a + b` | 411.3 | 381.9 | 361.1 | 0.88 |
| `new /datum` dropped | 363.5 | 536.6 | 615.5 | 1.69 |
| `new /datum`, `del` | 468.5 | 986.6 | 875.2 | 1.87 |

Before this lane a dropped datum was never freed; now each one is (`Del` lookup, slot release, id reuse), which is the extra cost of
the dropped row. Stores of locals cost 5-15 ns more (the counted store).

**Paired boots** (`runtime/tools/pair_boot.sh`, focus11, two builds started together, 3 pairs, medians, seconds):

| | Static entries | Atoms | Init complete | Wall to exit | Tests |
|---|---:|---:|---:|---:|---:|
| before (lane start) | 3.56 | 24.91 | 41.50 | 75 | 11/11 |
| after counting (50942d5) | 3.79 | 28.15 | 45.90 | 79 | 11/11 |

A second set, counting against the head (deferred reclaim of made values), under heavier machine load: 36.61 against 37.67 Atoms,
62.42 against 62.69 init: no measurable change.

**Tests.** bvm and bworld cargo tests (unit, conformance, fixtures, host and sight corpora) pass; focus11 11/11 on DreamDaemon and on
ours. `test_census.py` on a subset (the first 600 normal-tier tests, base and head on the same image): 595 of 600 match DreamDaemon
both ways; one test newly matches (`engine/interim_pai_hud_actor`), one differed once (`shapeshift_panel_lists_granted_commands`, a
10 s real-time wait for an off-tick portrait; it passed twice alone on the head, 9.3 s and 5.9 s, so it is load-sensitive).

**Object header (part 3, item 6).** `bworld::world::Obj`, by field arithmetic about 136 bytes: kind, type (8), shared defaults
`Arc<[Value]>` (16), sparse overrides `Vec<(u32, Value)>` (24), preorder (4), extras `Vec` (24), loc (8), contents `Vec<ObjId>` (24),
cached contents and vars list ids (16), position (6), three flags. Counts live outside it (`Counts::obj`, one `u32` per id).

### Where speed lane 3 stopped

- Atoms is 28 s in a paired boot against 25 s at the lane's start and 19.8 s on DreamDaemon: counting costs about 3 s of boot. A
  sampled boot is flat; the lifetime work visible in it (reclaim, `temporary_depth`, counted stores, `Counts::inc/dec`) is about 5 %.
- `new` is still slower than DreamDaemon (1.7x dropped, 1.9x with `del`): the creation path (`exec_call` builds an argument vector,
  `new_plan`, `create_object`, the `New` host call by name) was not reworked.
- Part 3 items 1-5 (appearance ids, `vars`/`contents` as views, copy-on-write lists for iteration, arguments in the callee frame,
  fused instructions) were not started; the time went to correctness of the counts (every store site) and the free path.
- Not verified: the whole-tier census (600 of 8 356 tests run); whether the 11 k image/matrix/mutable-appearance excess is a leak or
  an enumeration difference; DreamDaemon's own `new`/`del` cost split.

## 2026-12-07 Boot profile (feat/runtime-boot-profile-1, brief runtime_boot_profile_1)

`runtime/docs/boot_profile.md`: per-system times against DreamDaemon (paired boots, medians of 3: Atoms 33.96 s against 26.10 s,
init complete 49.4 s against 40.0 s), DM procs by self and total time, built-ins and host operations, the Atoms split, and the
ranked native candidates (classes A, B, C) with their fit to the replacement-table design. About 72 % of the sampled VM time is
the decoded simple instructions; procs each under 0.1 % of the boot hold 23 % of own time. New profile output (profile-only
paths, no interpreter behaviour change): `BVM_PROFILE=1 BVM_PROFILE_STACKS=<dir>` writes per-window call stacks with the atom
type being set up, exact host-class opcode times and calls, Verdigris/rust-g crossing and work times (bvm `stackprof.rs`,
bworld `stackdump.rs`); tables with `python3 runtime/tools/boot_profile.py`. Runs: `runtime/tools/boot_profile_run.sh <tag>
<examples dir> [profile]`, `runtime/tools/boot_pair_dd.sh <tag> <examples dir>` (ours and DreamDaemon booting together).
Profile overhead about 2x (Atoms 63-76 s profiled against 34 s plain).
## 2026-12-07 Deferred counting, `new`, allocation, tick (feat/runtime-speed-4, brief runtime_speed_4)

**Deferred reference counting (step 1).** Heap places stay counted (object slots, list items, globals, host holders, parked
fibers); the running fiber's frame places (locals, arguments, `src`, `usr`, `.`, the `args` list) and its registers are not.
- Invariant: an object or list with count 0 is in the zero table (`Counts::zero`) or on the kept list (`Vm::rc_kept_list`, with a
  `Mark` per id: the frame that holds it, whether a named place does, whether the entry is current). A value made (`born`), a heap
  count reaching zero and a frame place letting go (`let_go`: a local overwritten, a pop, a frame returning, the cache register
  replaced) make a pass due; it runs at the next instruction boundary of the outermost loop (`nest == 0`), and before `refcount()`,
  `locate()` and tag lookups.
- A pass (`Vm::reclaim`) scans the running fiber from the top frame down and stops at the first frame pushed before every candidate
  was made (`Frame::pushed_at`, `Counts::obj_born`/`list_born`). What a frame holds is kept: by a named place (a local, the Cache or
  key register) until a write to it lets go, by a temporary until a statement of that frame or one under it (`kept_depth`). The rest
  is freed depth first, last held first (`lt_chain`), with `Del()` as before. A pass with one value skips the batch machinery
  (`decide_one`).
- A fiber that sleeps, yields or waits to start counts every frame value (`park`) and drops those counts when it runs again
  (`unpark`); the kept list is looked at again when another fiber runs (`requeue_kept`).
- New counters on `[live]`: `cheap=` (passes that found nothing to scan), `scanned=`, `stops=` (scans that stopped early),
  `on_store=` (made values a local took straight from the table), `table=`, `kept_list=`.
- Host corpus: `lt_order_arg`, `lt_order_loop`, `lt_order_field`, `lt_order_outer`, `lt_order_return`, `lt_order_list` (when `Del()`
  runs relative to the next statement for a value held by an argument, a loop, a field, an outer frame, a return value and a list);
  the golden was regenerated with DreamDaemon (`tools/conformance_golden.sh --host`), only these 49 lines changed.
- The built-in `New` is no longer called by name for a `new` with no arguments (it only acts on `loc`, an image's icon or an
  exception's text).
- Tools: `pair_boot.sh` prints the interpreter thread's CPU seconds in Atoms and to init complete (echoed `world.log` lines now carry
  `cpu=`); `runtime/tools/pcsym.py` aggregates a `BWORLD_PCSAMPLE` profile with llvm-symbolizer; `BVM_PROFILE=1` adds "lists made by
  opcode".

Paired boots (focus11, base = origin/master 366413f2d2, 3 pairs at once, medians, seconds; B's CPU = thread CPU):

| | Static entries | Atoms | Init complete | Wall to exit | Atoms CPU | Tests |
|---|---:|---:|---:|---:|---:|---:|
| master | 3.86 | 30.82 | 47.29 | 80 | | 11/11 |
| deferred counting | 4.41 | 30.12 | 47.88 | 86 | 27.64 | 11/11 |

Atoms is level with master (-2 %), not the 24.9 s the brief asked for: lane 3's counting of frame places was cheap (an array
increment per store), and its replacement, a pass per let-go value with a short scan, costs about the same. Where the passes come
from (Atoms window, profiled): 2.18 M lists made, 834 k by `list()`, 687 k by variable reads (`vars`, `contents`), 365 k by writes;
13.6 M passes over the whole boot, 76 % of whose candidates are found held. Fixed-work CPU runs (`hostconf`, min of 3, s): a dropped
`new` 1.06 -> 1.30-1.38 (one scan per let-go object), a temporary list 0.84 -> 1.0-1.1, calls and field access level, `L += i` level.

Live counts (boot then idle to 210 s, `BWORLD_LIVE_EVERY=30`): master 519 376 objects / 1 530 787 lists, this lane 519 336 /
1 530 676, both flat after 60 s; underflows 0. Census: the first 500 tests of the normal-tier inventory on master and on this lane,
same image: 480 pass, 20 fail on both, no row differs. bvm and bworld cargo tests (unit, conformance, fixtures, host and sight
corpora) pass; focus11 11/11 after the master merge.

**`new` and `del` (step 2).** `new T` with no arguments is a decoded instruction (`Fast::NewNoArgs`: no `exec` dispatch, no argument
vector; the per-type `NewPlan` already held the `New` proc and initializers), the type's default `tag` check is cached per type
(`World::default_tag`, was a slot lookup per object), the built-in `New` is skipped without arguments, and freeing an object no
longer probes empty maps (regexes, appearance keys, area contents, `vars` lists). The reclaim pass for one value scans with one
integer compare per place (`find_holder`) and records only a kept mark.

Fixed-work CPU (`hostconf`, 6 M iterations, process CPU s, min of 5, the loop's own 0.25-0.34 s included): `D = new /datum/x`
master 2.17, this lane 1.66 (about 230 ns per `new` and free, loop excluded); `new` then `del` master 3.58, lane 2.4-2.8. The
wall-clock micro-benchmark (medians; DreamDaemon 3 runs, ours 5, interleaved, under heavy machine load: the empty loop read 71-76 ns
against 55 at lane 3):

| statement | DD | master | lane | lane/DD |
|---|---:|---:|---:|---:|
| empty loop | 125.9 | 75.8 | 71.1 | 0.56 |
| call, 0 args | 458.9 | 365.6 | 372.1 | 0.81 |
| `L += i` | 400.7 | 287.9 | 271.0 | 0.68 |
| `s = a + b` | 425.5 | 472.7 | 427.5 | 1.00 |
| `new /datum` dropped | 323.7 | 787.7 | 541.4 | 1.67 |
| `new /datum`, `del` | 593.2 | 1090.3 | 913.1 | 1.54 |

Where a dropped `new` goes (PC samples of the fixed-work loop): the interpreter loop 24 %, the pass that frees the previous object
(reclaim, decide, let-go) 28 %, the free itself (slots, record, id) 9 %, making the object 19 %. DreamDaemon frees a dropped object at
the store; ours frees it at the next instruction boundary after a scan of the running frame, which is the remaining gap.

**Image count (Part 3).** Host corpus `s4_enumerated_kinds` (DreamDaemon golden regenerated): DreamDaemon's `for(var/datum/D)` lists
matrices but not images or mutable appearances, and `for(var/image/I)` over the world finds none; bworld lists all three. So lane 3's
5 073 `/image` and 1 750 `/mutable_appearance` excess compared things DreamDaemon does not enumerate; only the 4 499 extra `/matrix`
are comparable. Listed in `host_known_differences.md` (world-loop enumeration is the match lane's).

**Idle tick (step 4, measured only).** `bench_tick.py` (120 s idle, no clients), the two hosts run one after the other under heavy
machine load (DreamDaemon's Behaviours read 2.70 ms per tick against 1.155 at lane 3, so neither row compares with lane 3's table):

| run | init s | ticks | mean ms/tick | p50 | p99 | max | Behaviours ms/tick |
|---|---:|---:|---:|---:|---:|---:|---:|
| DreamDaemon | 61.0 | 4 681 | 3.877 | 2.500 | 10.000 | 1109.0 | 2.701 |
| ours (lane head) | 67.3 | 36 321 | 3.133 | 2.000 | 13.750 | 199.6 | 2.523 |

Running both at once is not possible with this tool: each world writes `data/bench/scenarios.json` and the tool copies it after
exit, so two runs at once report the same file (the first attempt here did). A profiled idle run (`BVM_PROFILE=1
BVM_PROFILE_STACKS=...`) writes windows up to `_init_complete` but none for the idle part: the bench world is stopped at its cap
before the exit window is written.

### Where speed lane 4 stopped

- Step 1 landed (deferred counting): Atoms is level with master, not at 24.9 s. Counting frame places cost little; the pass per
  let-go value costs about what it saved. The remaining lifetime cost is the pass itself, one per freed temporary (13.6 M over a boot).
- Step 2 landed in part: a dropped `new` costs about 230 ns of CPU (loop excluded) against about 360 on master; under load the
  wall-clock micro-benchmark still reads 1.67x DreamDaemon for a dropped `new` and 1.54x for `new`+`del`. What is left is freeing at
  the next boundary after a frame scan, where DreamDaemon frees at the store.
- Part 3: only the image-count question was answered (`s4_enumerated_kinds`). `vars`/`contents` as views (687 k lists made by
  variable reads in the Atoms window), copy-on-write lists for iteration, arguments in the callee frame and fused instructions were
  not started.
- Step 4: measured, not profiled or fixed (above). The idle-window profile needs an exit window from `stackdump.rs` when the bench
  world stops at its cap.
- Not verified: the census beyond the first 500 tests (the match lane's results directory was not on disk); timings on a quiet
  machine; DreamDaemon's CPU time for the fixed-work `new` loop (its runner gives wall time only).

## 2026-12-07 Native calls: counters, resolve once, cheap conversion (feat/runtime-natives-direct-1, brief runtime_natives_direct_1)

**Counters (part 0).** `BVM_PROFILE=1`, or `BWORLD_EXT_PROFILE=1` alone (leaves the interpreter unprofiled, so fractions are of an
ordinary run), counts every `call_ext` / `call()` by function in `bworld/src/ext.rs` (`ExtStat`): calls, wall ns, dispatch (handle,
library and function, bind search, trace flags, gap note), argument and result conversion, `Host` callbacks (ns and count), DM code a
bind ran. `[ext-profile]` tables print at `Initializations complete` (`boot`), with each `BWORLD_LIVE_EVERY` line (since boot) and at
the end. Times include the counters' own clock reads (two per part, about 20-30 ns each).

Reproduce: `python runtime/tools/bench_tick.py build`, then
`BWORLD_EXT_PROFILE=1 python runtime/tools/bench_tick.py run --host ours --label p --seconds 60 --live 15`; tables in `data/runtime-bench/p.log`.

Master at the lane's start (boot 48.2 s to `Initializations complete`, then 60.7 s idle):

| | natives (excl. DM they ran) | dispatch | conversion | callbacks | own work |
|---|---:|---:|---:|---:|---:|
| boot | 1814 ms, 3.77 % | 61.8 ms, 0.13 % | 19.5 ms, 0.04 % | 690 ms in 3.79 M, 1.43 % | 1043 ms, 2.17 % |
| idle | 4873 ms, 8.03 % | 354.7 ms, 0.58 % | 53.4 ms, 0.09 % | 204 ms in 421 k, 0.34 % | 4260 ms, 7.02 % |

Dispatch plus conversion is under 1 % of boot and of idle, so part 3 (bulk `Host` reads) was not done (the brief's stop rule).
Where the time is: boot, `hook_register_world_turfs_ffi` 1161 ms in one call (3.72 M callbacks, 659 ms of them: the one bulk-read
candidate), rust-g `rg_git_revparse` 117 ms, `hash_file` 105 ms, `file_write` 98 ms, `adjacency_place_ffi` 93 ms and
`adjacency_seen_ffi` 57 ms (13 496 calls each, a third of it dispatch); idle, `frame_ffi` 3703 ms (24 481 calls, 151 us each, its own
work: the Rust frame), then `glow_corner_stats_ffi` 141 ms, `read_mixtures_ffi` 89 ms, `return_pressure_hook_ffi` 79 ms,
`get_gases_hook_ffi` 71 ms, each 2-9 us per call of which 1.2-2.5 us was dispatch. Per call, dispatch was 1.7 us (linear search of 259
binds by name, two `String` clones, `BWORLD_EXT_TRACE` read from the environment) and conversion 0.26 us.

**Resolve once (part 1).** `load_ext` resolves to `ExtTarget` (`RustG(Symbol)`, `Verdigris(&NativeBind, traced)`, `NoBind`,
`Unknown`) in the handle table; `call_ext` indexes it; `call(lib, func)` caches the target by the two texts
(`ExtState::by_text`). `BWORLD_EXT_TRACE` is read once and decided per target; the rust-g gap note is formatted once per function and
counted. `rustydream_natives_rustg::{resolve, call_symbol, Symbol}` (`call` is `resolve` + `call_symbol`).

**Cheap conversion (part 2).** Arguments in an 8-slot inline buffer (no allocation up to 8); rust-g arguments copied once into their C
strings (was `String` then `CString`); a DM text that crossed before is found by its address, checked against the stored text, before
hashing its bytes (Fx maps). Not done: a raw-pointer `VgHost` in place of the two `RefCell`s. Building a `RefCell` is storing a flag
word and a borrow is one compare; callbacks are 0.34 % of idle including their timing, and the re-entrancy guard a raw pointer needs is
the same flag, so it would add `unsafe` for nothing measurable. `HostValue` and the `byond` feature are untouched (no verdigris file
changed).

After (same run, counters on): boot dispatch 5.9 ms (0.013 %), conversion 7.3 ms (0.016 %); idle (63.5 s) dispatch 36.9 ms
(0.058 %), conversion 45.4 ms (0.071 %). Per call: dispatch 1.71 us -> 0.11 us, conversion 0.26 us -> 0.14 us (clock reads included).

**Boot and tick, before/after** (counters off; other lanes loaded the machine throughout). Paired boots (`pair_boot.sh`, focus11, 3
pairs, medians, s): before Static 3.94, Atoms 29.98, init 49.50, wall 84; after 3.85, 32.33, 50.06, 93 (one pair 149 s wall);
11/11 both. Idle tick (`bench_tick.py`, 60 s, one run each): before init 57.7 s, 22 316 ticks, 2.554 ms/tick; after init 39.2 s,
29 990 ticks, 1.896 ms/tick. Both differences are inside the load noise (the before run's init is 18 s slower); the counters put the
saving at about 13 us per idle tick (8 calls a tick), about 0.6 % of it.

**Results unchanged.** `cargo test --profile lane -p rustydream-natives-rustg -p rustydream-natives-verdigris -p rustydream-bworld`
(host and sight corpora, fixtures, 13 rust-g families, 6 bind + 3 world-access tests, two new `ext::tests`) pass; `cargo check -p
rustydream` passes. Census sample (`test_census.py bw`, the first 600 normal-tier tests of the inventory, two 300-test worlds per side,
base = the lane's start with counters off, head = this lane, same image): 580 pass / 20 fail on both, 0 status and 0 message
differences; 0 runtime errors before the first test on all four worlds. focus11 11/11 on both in the paired boots. Not compared
against DreamDaemon (no DreamDaemon census rows on disk; base and head were compared with each other).
## 2026-12-07 Replacement table (feat/runtime-replace-1, design `_briefs/runtime_replace_table_design.md`)

**Step 1: the table.** `bvm/src/replace.rs`: `Replacement` (one exact definition by path, `covers`, `Kind`, declared fields, call
names, types), `Native` (fields through their own field-cache entries, `call`, `call_proc`, `fall_through`, lists, globals, text),
the hook in `Vm::enter` and `Vm::call_sync` (one bounds test while nothing is installed), the hash lock (canonical body listings,
sealed override sets), install refusals (sleeping bodies, tracked vars written past their setter), `BWORLD_REPLACE`,
`BWORLD_REPLACE_TRACE`, `BWORLD_REPLACE_VERIFY` (pure verify), profile rows in the boot report. Crate `game-fast` holds the game's
table, `replacements.lock` and the `replacements <image> [--check|--update]` tool. How to write one: `runtime/docs/replacements.md`.
Fixture test `bworld/tests/replace_fixtures.rs` (pure + verify, a wrong pure caught by verify, field write, call back into DM with
override dispatch, child `..()` into a replacement, named args, an error, fall-through, both refusals, an edited body and an added
override going stale): passes. Reproduce: `CARGO_TARGET_DIR=$PWD/target-lane cargo test --profile lane -p rustydream-bworld --test replace_fixtures`.

Hook cost, `bench_micro.py` (hostconf, same source with the hook compiled out = before; 4 and 5 runs, medians, ns/iteration, a
loaded machine): `call_0_args` 389.8 -> 298.1, `call_3_args` 365.1 -> 364.8, `D.m0()` 324.0 -> 353.3, `empty_loop` 74.0 -> 76.6.
The run-to-run spread (10-25 %) is larger than the hook; no cost is measurable.

**Step 2: the state digest and the paired boot.** `bworld/src/digest.rs` (`BWORLD_STATE_DIGEST=<dir>`): every image global, the
world's variables, every live object by creation serial (type, container, place, every stored variable) and every list it reaches
by content, hashed at the end of each slice in which systems wrote `System X initialized in` and at the ticks listed; the text of a
point is written only on request (`BWORLD_STATE_DIGEST_DUMP`, 0.9-1.3 GB per point on the test world). A digest run is
deterministic: `world.tick_usage` reads 0, `realtime`/`timeofday`/`time2text` follow world time, and a fiber runs until it sleeps or
ends. `runtime/tools/digest_pair.sh` boots off then on (each side with its own fresh `log-directory`; booted side by side, or after
one another in the same log directory, the log writer's counters differ) and compares. Result on the test world (focus11 list,
`BWORLD_MAX_TICK=50`; `data/replace/pair2`, `pair3`): the end-of-init digest (1 225 017 lines) and the tick-45 digest (1 969 617
lines) are equal with `entry_signature` on and off except the readings of the native wall clocks, which the deterministic clock does
not cover (`rustg_time_milliseconds`, `rustg_unix_timestamp`, the rustg log timestamp): `/datum/log_entry` `timestamp` (752) and the
19 `System X initialized in Ns.` messages, `init_time_ms` of 23-33 systems, `/datum/log_holder` `logging_start_timestamp` and its 7
log header lists, and two timing tables (the Atoms boot split and SSair's step milliseconds). The compare counts those apart. Ticks 15
and 30 were hashed but not dumped (their hashes differ by the same clock readings, not checked line by line).

**Step 3: `entry_signature` (B5).** `game-fast/src/entry_signature.rs` replaces `/proc/entry_signature` (covering
`/proc/entry_value_signature`) and `/proc/entry_value_signature`, Pure. Values signed in Rust: null, numbers, text, type paths,
entries (their `sig`), lists and alists (by value, `L[k]` first match), capabilities. An atom or plain datum argument (which reaches
`SHARED_CACHE_UID` and `signature_vars_of`'s per-type cache, both writes), an alist given as the args, numeric keys in the args and
non-list args **fall through to the DM body** (`n.fall_through`), so the Rust never writes and the Pure kind holds. Boot counts:
89 566 `entry_signature` calls, 997 fell through; 3 766 direct `entry_value_signature` calls, 2 705 fell through. Verify boot
(`BWORLD_REPLACE_VERIFY=1`): every call compared equal, 11/11 tests pass. Seconds, 4 paired boots run side by side (`pair_boot.sh`
with `PAIR_ENV_A=BWORLD_REPLACE=0`, same build), medians off / on and the median of the paired differences:

| | off | on | paired diff |
|---|---:|---:|---:|
| Static entries (DM-reported) | 5.30 | 4.44 | -0.85 |
| Static entries, interpreter CPU | 4.39 | 3.82 | -0.64 |
| Atoms (DM-reported) | 40.15 | 39.66 | -0.81 |
| Atoms, interpreter CPU | 34.42 | 34.31 | -0.21 |
| Initializations complete | 62.47 | 65.11 | -2.86 |
| Init, interpreter CPU | 61.47 | 61.00 | -0.51 |

The Static entries CPU drop (0.64 s, every pair) is the clear part; the whole-init CPU drop (0.51 s) is within the noise of a
loaded machine (pairs of 115-386 s wall). The boot profile's estimate for B5 was 1.4 s (with `datum_signature`, not replaced here).

**Census, replacements off and on.** `test_census.py bw` on the first 600 normal-tier tests of the inventory, two 300-test worlds
per side, same image and binary, `BWORLD_REPLACE=0` against the default (`2 installed, 0 stale` in the on side's boot report): 585
pass / 15 fail on both sides, 0 status differences and 0 message differences (byte for byte). `replace_fixtures` passes and
`replacements <image> --check` reports 2 installed, 0 stale on the master of 14:09. Not verified: the census beyond the first 600
tests, a census against DreamDaemon, the tick-15 and tick-30 digests line by line, and timings on a quiet machine.


## 2026-12-07 Boot class A items A2, A3, A5 (feat/runtime-natives-direct-1)

From `runtime/docs/boot_profile.md` class A, as reassigned to this lane (A1 and A4 stay with `feat/runtime-speed-4`).

- **A2 (`list -= x` in the generated `remove_materials`): not reproduced on current master, no change.** In a profiled research window
  `remove_materials` is not in the top 25 by self time (the cutoff is 24.6 ms; the doc measured 1.56 s). A per-instruction timer found no
  instruction of 300 us or more inside it, and an isolated probe of the same `list -= x` costs 2.6 us per call. The likeliest cause is
  speed-4's deferred reference counting, which landed after the doc's measurement; not traced further.
- **A3 (`for(turf in area)` in `get_area_turfs`).** Cause: the slow-op log puts the cost in the `IterLoad` of the outer `for(x in world)`
  (245 ms), its first `IterNext` (130 ms) and `Ret` (35 ms): the loop built world contents for every object and filtered afterwards; the
  inner area loop was cheap. Change: `Host::contents_for_loop(container, mask)` (default: `contents`); bworld builds only the categories the
  loop's type mask names, from the world's object table, and an area loop that asks only for turfs takes the area's own contents. Snippet
  `snip_area_loop_categories` in `runtime/conformance/host/host_natives1.dm`, DreamDaemon golden in `host_golden.txt`.
- **A5 (`x.vars[name]` builds the whole vars list).** Change: the names list and its lookup index are built once per type; each `vars`
  list starts with the shared index (`DmList::with_index`, `SharedIndex`, the index's first-position map is an `Arc` copied on its first
  edit), so a read by name no longer scans or rebuilds the index. Snippet `snip_vars_index_shared` (a datum with 30 vars), golden beside it.

Paired boots (focus11, 3 pairs, base = master at 12c83bb vs A3+A5; machine heavily loaded, walls 143-180 s): Atoms init medians 36.63 s vs
36.94 s, "Initializations complete" medians 58.71 s vs 59.31 s, 11/11 tests on every boot. The difference is inside the noise; the gain the
items target (about 0.4 s for A3, less for A5) cannot be seen at this load. Not verified: a census against DreamDaemon for A3/A5.

## 2026-12-07 Network: inventory, `OpenPort`, topic queries (feat/runtime-net-1, brief runtime_net_threads_design)

Inventory: `runtime/docs/net-inventory.md` (every packet family against what bworld can supply, the `/client` procs and vars the
game uses at login, and where the design did not fit the code). Its main findings: bworld has no `/client` object, no appearance
interning (so no appearance ids), a virtual clock, and the server crate's bootstrap is sent from a fixed layout before the world
knows the client, while DreamDaemon runs `client/New` and `Login` in the middle of it.

Step 1 works: `world.OpenPort(port)` (and `BWORLD_PORT=<port>` at boot, as DreamDaemon's port argument) starts the server crate's
listener on its own tokio threads (`crates/bworld/src/net.rs`). Only the world thread touches DM state: the I/O side pushes
`RuntimeServerEvent`s on one queue, the scheduler drains it at each tick (`Runner::poll_net`). A stateless `0x83` query is answered
by `world/Topic` on the world thread (`Runner::call_now`); text and number results are replied, a null result closes the query
without a reply (no DreamDaemon capture of the null reply form exists). While a port is open the clock follows the wall clock
(`Runner::pace`, `Runner::serve`) instead of jumping to the next wake-up. `world.port` reads the bound port. Port 1337 is refused.
Flags: `BWORLD_NET_BIND` (default `127.0.0.1`), `BWORLD_NET_TRACE=1` (world-thread events), `RUSTYDREAM_PACKET_TRACE=all|<ids>`
(every decrypted frame of the selected connections, both directions).

Reproduce: `cd runtime && cargo test --profile lane -p rustydream-bworld --test net_topic` (the probe world over loopback with the
protocol crate's own encoder) and `cargo test --profile lane -p rustydream-server`.

Next: step 2 (a `/client` object in bworld, `client/New` and `Login` from a connect event, the login barrier inside the bootstrap).
Interactive connections complete the protocol handshake today but are counted as `note: network event not handled yet`.

## 2026-12-07 Network step 2: a client logs in to a booted world (feat/runtime-net-1)

A connection is logged in during its bootstrap, where DreamDaemon does it (`runtime/docs/net-inventory.md`, "login order"). After
the client's phase-two acknowledgement the I/O task publishes `ClientLogin` and waits; the world thread makes the `/client`
(`crates/bworld/src/client.rs`), runs `/client/New` (the game's, whose `..()` reaches BYOND's default through a new
`Host::call_parent_vm` hook in bvm, or the default itself: find or make the `world.mob`, name it after the key, give it the key,
run `Login()`; the default `Login()` places a mob with no location on the first free turf) and answers on the connection's
queue: the login's own output (`<<` to the client or its mob is incoming text `0x0027`, `world <<` reaches every client), the
client's verbs (`0x0011`, the verb index is the proc's index in the program), then `LoginComplete` with the world layout (world
name, status, tick, icon size, view, every cell's turf and area with interned appearance ids), the view-center appearance and
the mob with its verb section. The I/O task sends it in DreamDaemon's order and repeats the mob association before `0x0018`.
Phase two (`0x003b`) comes from the program (client `Click`/input overrides, icon presence, resource count) on the
default-client template. A closed connection runs `/client/Del` and the mob's `Logout()`.

Identity policy: `BWORLD_CLIENT_KEY` (every login), else `Guest-<connection>`; `BWORLD_CLIENT_AUTHENTICATE=0` for a program that
sets `client.authenticate = 0` (the image does not expose it: protocol_probe's `/client` has no var defaults; where the `.dmb`
keeps it is not decoded).

Proof: `cargo test --profile lane -p rustydream-bworld --test net_login -- --nocapture` replays the client side of
`captures/official-516.1687-login.json` against the probe world on loopback (pinned handshake, key `BigBadE`) and compares our
stream with DreamDaemon's packet by packet: handshake identical; of 28 packets, 23 byte-equal (`003b 00ef 000e 006a 00cd 0037
00c8 003e 008d 00af 0071 0027 0011 0009 0026x3 0038 003e 0061 0020 0009 0018`), `0072` equal but for the instance word (per
server instance), the mob `0x0026` differs only in raw flag bit 0x40 (unexplained; both captured login mobs have it, no other
appearance does; hypothesis: the key's gender), and three are the map step's (`0x0008`, `0x0007`, the `0x006a` viewport; ours
sends the typed initial index). Appearance ids are compared through the one-to-one map of the `0x0026` records (DreamDaemon's mob
is 5, ours 3).

Findings: byte 0 of the appearance core is the atom's `text` var (DM's default is the name's first letter): all nine distinct
appearances in the corpus fit (`RuntimeAppearance::text`). The view-center appearance is the `/client` type's own ("client",
text "c", no atom flags, layer 0). The two `0x003e` records are the same layout with overscan 1 and 2. The world layout is
computed at each login (an O(map) walk); the map step replaces it with the published snapshot.

Not verified: a real Dream Seeker (the user's check, step 5); a game login (CHOMP's `client/New` sleeps on SQL and prefs: a New
that sleeps counts as accepted and its login answer describes the world at that moment); verbs with arguments (skipped, step 3).

Next: step 3 (input to DM: verbs, Topic, movement, prompts; `browse`/`winset`/sounds to the client queue).

## 2026-12-07 Network step 3: direct messages and input (feat/runtime-net-1)

Direct messages: `output()`, `browse()` (with options; `null` closes, operation 1), `winset()` and `<<` text reach the client's
queue from the bworld host (`host.rs`); `output()` puts the line's newline on the wire. Input (`client.rs`): a verb (`0x0002`)
runs with `usr` the mob, `src` the mob or the client (a `/client` verb), only if the client has it, number and text arguments; a
movement key runs `client/North()` (...) or `client/Move(turf, dir)` when the game has them, else the mob's step; a link
(`0x0081`) runs `/client/Topic(href, params2list(href), null)`. Two fixes on the way: what a login `spawn`s (`client/New`,
`Login` run synchronously) now joins the world's queue (`Runner::poll_net`; before, it waited until some other fiber ran); and a
client that sends input without the `0x000c` readiness packet (no capture has one) goes active at its first input packet.

Proof (`cargo test --profile lane -p rustydream-bworld --test net_login`): `ui_output_matches_headless_capture` logs the login
capture's client into `ui_output_probe.dmb` and finds the `0x00a7` and `0x00a8` payloads byte-equal to the headless capture's
(the only payloads it keeps); `verb_and_movement_after_login` sends `Protocol Ping` and North through the protocol crate's
encoders after the login replay and gets `0x0027 "PROBE ping\n"` and the mob on (2,3,1). No capture has a verb, movement or Topic
after login, so these are behaviour checks, not byte comparisons. Also fixed: the root `rustydream` binary did not build after
step 2 (`RuntimeAppearance::text`).

Not done: sounds (dropped, gap note), stat panels, `browse_rsc`, prompts (need a fiber parked on a network reply), mouse and key
input, BYOND's default `hsrc` Topic dispatch.

## 2026-12-07 Network step 4: synthetic clients measured, the map not built (feat/runtime-net-1)

Measured (`NET_CLIENTS=1,10,50 cargo test --profile lane -p rustydream-bworld --test net_login synthetic_clients -- --ignored
--nocapture`; probe world, loopback, each client logs in with the login capture's bytes and then sends 200 verbs, each waited
for, and 200 movement keys; `Runner::serve_busy` is world-thread time in network events and fibers, not the sleep between
ticks). No map work is in these numbers.

| clients | world thread per login | world thread per tick while playing | per client per tick | per input | verb round trip p50 / p95 / max |
| --- | --- | --- | --- | --- | --- |
| 1 | 2.5 ms | 1.25 ms | 1.25 ms | 15.6 us | 2.5 / 2.6 / 4.3 ms |
| 10 | 0.40 ms | 4.5 ms | 0.45 ms | 6.8 us | 2.5 / 4.6 / 15.7 ms |
| 50 | 0.15 ms | 13.0 ms | 0.26 ms | 3.3 us | 2.6 / 3.2 / 5.5 ms |

Each synthetic client sends about 40 inputs per 100 ms tick, far above a player; the round trip is bounded below by the serve
loop's 2 ms poll. The first login also pays one-time costs (the layout walk, interning), hence 2.5 ms for one client.

The map (snapshot, per-client view state, worker pool, diffs) is not built. Reasons: (1) the only retained DreamDaemon map
packets are the login's `0x0008` and `0x0007` (one sample each, plus the older `resource_probe_v5` pair) and the interactive
matrix's movement updates; no capture is of a scripted scene with several movables entering and leaving view, which is what
diff correctness needs. (2) The in-tree notes that name the fields of `0x0007`/`0x0008` (`map-world-update-static-516.1687.md`,
`world-stream-state-516.1687.md`) say they come from an instruction-level audit of `byondcore.dll`; the lane's rule is that
nothing derived from decompiled BYOND code goes into the protocol notebook, so encoding from those field meanings is out, and
two captured samples do not determine the fields by difference. Needed: a capture of DreamDaemon serving a scripted scene
(a mob walking several tiles in a world larger than the view; an obj created, moved and deleted in view; a second client's mob
entering and leaving view), and a clean-room ruling on the existing `0x0007`/`0x0008` notes.

Login stream: `0x006a`'s viewport differs from DreamDaemon's in one byte (`...0001 04 00...` against ours `...0001 00 00...`),
still a listed map-step difference.

## Network step 5: the user's check (a real Dream Seeker)

The lane never starts a client. To check by hand (port 1400, not 1337; loopback only unless `BWORLD_NET_BIND` is set):

```
cd E:/projects/CHOMPStation2/runtime
BWORLD_PORT=1400 BWORLD_CLIENT_AUTHENTICATE=0 BWORLD_NET_TRACE=1 RUSTYDREAM_PACKET_TRACE=all \
  cargo run --release -p rustydream-bworld --example explore -- fixtures/byond-516/protocol_probe.dmb
```

Then open `byond://127.0.0.1:1400` in Dream Seeker. Look for: the console prints `[net] serving on 127.0.0.1:1400`, then
`[net] c1 login: key "Guest-1" ...`; Dream Seeker connects without an error, shows `PROBE login` in its output, and has a
`Protocol Ping` verb in its Commands panel; running it prints `PROBE ping`; the arrow keys move the mob (the console's
`[net] c1 movement North`). The map is not sent (step 4), so expect no map or a blank one. The run stops at its 600 s cap.


## 2026-12-07 Network lane 2, step 1: input wakes the world thread; bounded queues (feat/runtime-net-2)

`docs/net-threads.md`: what each client feature reuses from the original protocol/world/engine/server crates (and the three
inventory rows that were wrong), what runs off the world thread, and the input path with numbers. The world thread no longer
polls: idle, it blocks on the event channel (`Net::wait`, `recv_timeout` to the next tick) and an input wakes it at once; the
process runs at a 1 ms timer period while a port is open. Inputs are answered round-robin per connection with a per-tick budget
(32; a client past it goes after everyone within budget), queued movement keys coalesce to the newest direction, and each
connection's I/O task drops input past a token bucket (`InputRate`, 240/s, burst 480, `RuntimeListenerOptions::input_rate`).
Every connection's command queue is counted (`ClientOutbound`); past 8192 unsent commands the client is dropped.

Verb round trip, one client: p50 0.1 ms (lane 1: 2.5 ms); 100 clients each sending 30x a player's rate: p50 3.4 ms, world side
4 us p50, 3.2 us world-thread time per input. A flooding client does not delay another (p95 0.26 ms).

Captures for the map step (`captures/headless-net-scene-516.1687/`): DreamDaemon serving two scripted scene probes
(`fixtures/byond-516/net_scene_probe.dm`, `net_scene2_probe.dm`) to the GUI-free synthetic client. They settle two lane-1
questions: the one-byte `0x006a` difference is the mob's turf index (that packet is the stat panel's, flag 0x08 carries the
mob's `loc`; ours sends 0), and the 0x40 appearance flag bit is set on mobs that have a client (the scene's npc mob has 0x06,
the client mobs 0x46).

Reproduce: `cargo test --profile lane -p rustydream-bworld --test net_login -- --nocapture` (`flooding_client_does_not_delay_another`
runs by default) and `NET_CLIENTS=1,10,50,100 ... synthetic_clients -- --ignored --nocapture`.

## 2026-12-07 Network lane 2, step 2: the map stream (feat/runtime-net-2)

A logged-in client gets the map: turf runs and turf changes (`0x00f1`), the eye block and atoms in view (`0x0007`/`0x0008`:
creation, move, turn, appearance change, deletion, slot reuse), appearance descriptions (`0x0026`, interned in one world table)
and the mob's cell (`0x006a`). The world thread marks what changed and, when idle, publishes a snapshot (16x16 chunks rebuilt
only where something moved) into each client's one-frame slot; the per-client diff and encoding run on the connection tasks.
`net-threads.md` section 4 has the design, the grammar sources and the numbers (100 clients each sending 30x a player's rate:
map world-thread time 7.7 ms per tick, verb round trip p50 7.5 ms). The protocol crate's `0x0007` common block (22 bytes) and
`0x0008` section 4 (one byte) were wrong and are corrected with their tests. Movement now sets the mob's `dir` (`move_default`).

Proof: `net_login` `login_replay_matches_dreamdaemon` (all 28 login packets), `scene_map_matches_dreamdaemon`,
`scene2_map_matches_dreamdaemon` (against `captures/headless-net-scene-516.1687/`). Not built: overlays, screen objects, client
images, sounds, prompts, mouse routing.

Flags: `BWORLD_MAP_TRACE=1` (each publish: rows, chunks, frames).

## 2026-12-08 Network lane 2, step 3: mouse and links reach the game (feat/runtime-net-2)

Mouse commands are routed: the connection task resolves the client's references (kind 1 obj slot, 2 mob slot, 3 turf
`x | y << 16`, 4 area; probed on DreamDaemon) and the world runs the game's `/client` mouse procs or BYOND's default (the
atom's proc, as the client's mob). Links run `/client/Topic` with `hsrc` resolved, and BYOND's default `hsrc.Topic`. Phase
two now tells the client which mouse procs the world defines (the mouse word and the 45-byte form, mapped one DreamDaemon
probe world per proc). `net-threads.md` section 5. Proof: `net_login` `mouse_commands_reach_the_game`,
`protocol` `phase_two_mouse`.

Step 3b: hover. Operation 8 is the pointer over an atom, with server-side state (DreamDaemon, probed with several commands
on one connection): MouseEntered, MouseMove over the same atom, MouseExited (with the Entered arguments) on leaving. The
earlier table's "8 MouseDrag, 9 MouseEntered" was wrong; drag, drop and wheel stay unproven (no DreamDaemon form found).
`net-threads.md` section 5; proof: the same test, now with a hover sequence.

## 2026-12-08 Network lane 2, step 4: prompts park the asking proc (feat/runtime-net-2)

`alert()` and `input()` to a client send the prompt and park the fiber until the client's reply (a small interpreter hook:
`Host::take_park`/`park_answer`, `Fiber::waiting`); the answer is the button, the text, the number or null. `input() in list`
and reference answers are not done (null, noted). `net-threads.md` section 6; proof: `net_login` `prompts_park_until_the_reply`.

Step 5: sounds. `client << sound(...)` becomes the `0x006d` command (base, pan/frequency form, spatial form; the file named by
its registration for the client, registered late when needed). The play and the stop match DreamDaemon's captured bytes.
`net-threads.md` section 7; proof: `net_login` `sounds_reach_the_client`.

Step 6: screen objects. `client.screen` is a list from login; its objects reach the client as DreamDaemon sends them
(`0x0026` with `screen_loc`, `0x0076` add by slot and generation, `0x0008` at 0xffff; removal both ways). The screen appearance
equals scene 2's byte for byte. Client images and overlays are not built. `net-threads.md` section 8; proof: `net_login`
`screen_objects_reach_the_client`, `scene2_map_matches_dreamdaemon`.

Step 7: logout, reconnect, bans. `world/IsBanned` refuses a login before the client exists; `del(client)` closes the
connection and runs the mob's `Logout()`; a reconnect gets the same mob back, in DreamDaemon's order on the same probe.
`net-threads.md` section 9; proof: `net_login` `kick_logout_and_reconnect`.

Step 8: winget. `winget()` and `winexists()` send DreamDaemon's `0x00a9` query and park the proc until the client's answer,
which a real Dream Seeker sent as `text NUL u32 0`, in order (captured through `rd-proxy`). `net-threads.md` section 10;
proof: `net_login` `winget_parks_until_the_answer`.

Step 9: the game logs in. FluffStation on bworld with a real Dream Seeker: `client/New` completes with no runtime error on the
client path, chat reaches the client, the round starts, wingets are answered. Fixed on the way (each against DreamDaemon):
`istype(C)` on a `/client` var, a client's text, `world/IsBanned()`'s default, verbs by name in `call()`, a client's own var
initializers and `view`, sound files output with `<<`. Not reached: the browser windows never call back (no Topic), so the
lobby, chat panel and stat panel do not initialize; that is the next blocker. `net-threads.md` section 11; tool
`runtime/tools/game_login_attempt.sh` (`CLIENT=seeker` for the real client).

## 2026-12-07 Generated native bodies (AOT) (feat/runtime-aot-1, design `_briefs/runtime_aot_design.md`)

How it works, the flags and the tools: `runtime/docs/aot.md`. Crates `aot-gen` (the generator, the may-sleep analysis) and
`game-aot` (the generated bodies, build output); the run-loop hook in `bvm/src/vm.rs`; `bvm/src/aot.rs`; bworld feature `aot`
(off by default: a server built without it, or with an empty `game-aot/src/gen`, interprets every proc).

**Built.** Steps 1-3 of the design and the step-4/5 measurements: every proc is eligible (an instruction with no inline code
runs the interpreter's own `step` through one out-of-line call, `aot::exec_at`); inline number paths, jumps, `Test`/`Jz`,
locals, arguments, `Line`; number runs in `f32` locals by speculation with a checked fall-back (`aot::deopt`); in-block
fall-through and loop heads; selection from a profiled boot (`tools/aot_select.py`); the may-sleep analysis; the bisect
tool; the boot report's `aot:` lines (frames entered, failed number checks and fallback instructions by proc).

**May-sleep** (`aot-gen --sleep`) on the test image: 132 468 procs, 30 308 cannot sleep, 102 160 may (81 a sleeping opcode,
519 `call()()` or a proc by a run-time name, 101 560 through a callee).

**Proofs.**
1. Corpora (`tools/aot_corpus_proof.sh`, every proc of each corpus generated, 1 402 bodies): host corpus 586 snippets and
   sight corpus 326 identical off and on, the interpreter corpus 2 491 lines identical with 1 127 procs generated. Passed on
   both emissions (before and after `exec_at`).
2. State digest, game boot, top 300 procs of the boot profile (310 procs installed), off and on, persistence files pinned
   (`digest_pair.sh` now restores `data/persistent` before each side): the end-of-init digest (1 225 071 lines) is equal except
   the clock readings, on both emissions. Without the pin, one dirt decal's `age` differed (the persistence file every boot
   rewrites); with a commit between the sides, the boot key (git revision) and the shared caches it guards differed. Ticks
   15/30/45 were hashed, not dumped (they differ by the same clock readings; not checked line by line).
3. Census, the first 600 normal-tier tests, top-300 build, off and on: 584 pass / 16 fail on both sides. Two tests swapped
   status (`preview_async_matches_getflaticon`, `shapeshift_panel_lists_granted_commands`), both failing on a missing
   `tmp/human_bakes/*.dmi` because the off and on worlds ran at the same time in one checkout and share that folder; the other
   message differences are the results-file form against the log form (a world cut at its cap).

**Micro-benchmark** (`bench_micro.py`, ns per iteration, medians of 3; interpreted and generated are the same corpus
`hostconf` with `BWORLD_AOT=0`/`1`, alternated; DreamDaemon 516 from its 3 runs; a loaded machine):

| statement | DreamDaemon | interpreted | generated | generated / interpreted |
|---|---:|---:|---:|---:|
| `empty_loop` | 125.9 | 74.2 | 34.4 | 0.46 |
| `empty_loop_in_to` | 34.0 | 18.0 | 26.2 | 1.46 |
| `x=5` | 188.5 | 109.0 | 37.9 | 0.35 |
| `x=y` | 217.1 | 101.6 | 39.5 | 0.39 |
| `x=y+i` | 376.8 | 133.8 | 37.5 | 0.28 |
| `x=D.a` | 355.1 | 144.2 | 94.5 | 0.66 |
| `D.b=i` | 285.3 | 155.8 | 111.3 | 0.71 |
| `call_0_args` | 458.9 | 380.8 | 462.4 | 1.21 |
| `call_3_args` | 600.4 | 403.2 | 487.4 | 1.21 |
| `D.m0()` | 465.7 | 370.6 | 475.2 | 1.28 |
| `for_in_list_per_item` | 121.4 | 123.0 | 102.7 | 0.83 |
| `x=L.3` | 282.0 | 139.7 | 114.1 | 0.82 |
| `L.3=i` | 268.7 | 178.5 | 147.2 | 0.82 |
| `L+=i` | 400.7 | 285.4 | 315.1 | 1.10 |
| `s=a+b` | 425.5 | 418.2 | 464.1 | 1.11 |
| `s=format` | 914.3 | 386.9 | 400.3 | 1.03 |
| `istype` | 252.0 | 150.9 | 141.8 | 0.94 |
| `new_datum_drop` | 323.7 | 771.1 | 477.3 | 0.62 |
| `new_datum_del` | 593.2 | 1001.8 | 854.0 | 0.85 |

Numbers, locals, loops and field reads move most (`x=y+i` 134 to 38 ns). **Calls are slower generated** (`call_0_args` 381 to
462, `D.m0()` 371 to 475): the frame switch back into a body after each call costs more than the interpreter's own; this is
the first lead for the boot result below.

**Boot: generated bodies make the game boot slower.** Paired boots (`pair_boot.sh`, `PAIR_ENV_A=BWORLD_AOT=0`, the same binary,
focus11, interpreter CPU seconds): top 300, first emission, 3 pairs: Atoms 33.3 off / 58.0 on, init complete 60.3 / 93.0;
top 300 with `exec_at` (generated code 23.5 to 13.7 MB), 2 pairs: Atoms 34.4 / 55.5, init 61.1 / 89.8. Each quarter of procs
21-300 on its own costs nothing measurable (Atoms 35-38 s against 34-38 s off), and halves cost +4 to +8 s: the cost appears
only with most bodies on together, so it is not one proc's miscompile or deopt storm (the counters: 34.3 M frames entered,
1.33 M failed number checks, 5.05 M fallback instructions in a whole boot). Not found yet; the leads are the generated code's
cache footprint (it grows with the set; the micro-benchmark's bodies are small and hot), the per-entry cost of re-entering a
body after every call, and stack-frame size of the out-of-line helpers. Until that is found, no server should be built with
the feature for speed.

**Build.** Lane profile, one `game-aot` crate: 20 procs (6 226 instructions) 147 s, `explore.exe` 28.5 to 31.6 MB; 300 procs
(49 306 instructions) 296 s, 51.9 MB (first emission), 42.1 MB with `exec_at`; corpora 398 s / 60.6 MB, 207 s / 41.1 MB with
`exec_at`. The 95 % share (632 procs, 89 623 instructions) was not built (past the 10-minute cap in one crate; aot.md says
how to shard).

**Where the design did not fit the code.** Bodies are installed by their own shape-hash table (`Vm::install_aot`), not as a
`Kind::Frame` of the replacement table: a replacement there is a frameless call, while a body runs on the interpreter's frame,
and one shape serves every proc with the same code. Operands that are image ids are read from the decoded form at run time
(one body per shape), so field reads use the interpreter's field cache, not a static cell per site. Number inference is
speculation checked at each use, not a proven dataflow. There is no `--procs profile:` form: `aot_select.py` writes a list.
Step 6 (direct calls) was not started: the boot result above has to be understood first.

**Original RustyDream crates** (`E:/projects/RustyDream/crates/aot-rust`, `aot-runtime`, `aot-bevy-ecs`): read, nothing
taken. They generate whole programs from OpenDream MIR (`rustydream_ir`) onto a Bevy ECS world with their own `DmValue`/
`DmList` and natives: a second implementation of every operation's semantics, over a different IR, needing `bevy_ecs` (a new
dependency). The one idea that fits is their sharding of generated code into many crates (`plan_code_units`), the way past
the build cap above.

## 2026-12-07 AOT: why the boot is slower, shared helpers, direct calls (feat/runtime-aot-2, brief opus_aot2)

Details and every table: `runtime/docs/aot.md`, "Why the boot is slower".
- **Counters:** every frame switch of the run loop by cause and mode, and direct calls (`[boot-image] aot transitions` lines).
- **Emission:** one call per instruction into shared helpers (`aot::Cx`, `aot::xk::<H, variant, kind>`, the number helpers),
  replacing the inline bookkeeping and `exec_at`. Top 300: `explore.exe` 44.3 to 32.6 MB, build about 50 s incremental.
- **Direct calls:** a generated caller runs a generated callee on the native stack (`aot::call_direct`). The 256 KB stack
  guard and the budget are charged as at a run-loop frame switch.
- **Result:** the top-300 boot is still slower with bodies on.
  - Atoms CPU 30.32 off / 34.98 on (+15 %, 3 pairs, on slower in each by 4.0-4.7 s); init CPU 59.64 / 66.58.
  - Before: +37 % on the same master (one pair).
  - Top 40 alone: +3 %.
- **Rejected causes:**
  - Re-entry after calls: direct calls removed 8.3 M round trips and the boot did not move.
  - Stack probes: none on the path.
- **What did move it:** code size.
- **The cause left:** a body does the interpreter's per-instruction work (reclaim check, pc store, the same `op_*` method) plus a
  call. It saves only `step`'s indirect jump. Beating the interpreter needs bodies that remove work (the pc in a local, the
  reclaim check per block, specialised field and call ops); not built.
- **Proofs (top 300):**
  - Corpora identical (586 host, 326 sight, 2,491 interpreter lines).
  - End-of-init digest: 1,235,114 lines equal except clock readings, no `\ref` differences.
  - Census of the first 600 tests: 584/16 on both sides, no status change.
  - One count differs inside an already failing test (see aot.md).

## 2026-12-07 Inert init in Rust (feat/runtime-inert-native-1, brief opus_inert_native)

**What landed.** Nine Effectful replacements, in `crates/game-fast/src/inert_init.rs`, for `InitAtomInert` and the procs it
calls. Design, measurements and verify results are in `docs/inert_init.md`.
- They take 184,719 of 184,719 inert atoms (184,362 `/turf/space`).
- Fallbacks, each counted by reason: `turf_instance_setup` 2,205 (turf has contents), `open_air_start` 4 (not a map load).
- The replacement API gained static calls and globals (`procs`, `globals`, `call_def`, `global`), plus `index`/`set_index`,
  `augment`, `builtin`, `call_value`, `runtime_exception` and `world`.
- The install check now lets a replacement write a var raw when the covered DM body writes that var raw itself.
- `replacements --listing=<proc>` prints the listing of any proc.

**Debug flag.** `BWORLD_NATIVE_AB=1` alternates DM and Rust per call in one boot and times both sides.

**Measured.**
- Exact A/B: a `/turf/space` init takes 67.3 us as DM and 44.0 us as Rust.
- Paired boots, 3 pairs: Atoms 30.26 to 27.59 s, init complete 47.89 to 45.19 s (medians).

**Verify.**
- Digest off/on: equal except clock readings and `\ref` numbers embedded in text (154 lines). The ref numbers differ
  because garbage is reclaimed only at nest 0, so slots are freed in a different order.
- `init_inert_parity` passes on both sides.

**Next.** B4, the per-type table builders: 6.15 s sampled.

**Reproduce.**
- `BWORLD_NATIVE_AB=1 bash runtime/tools/boot_profile_run.sh <tag> <examples> plain`
- `PAIR_ENV_A="BWORLD_REPLACE=entry_signature|entry_value_signature" bash runtime/tools/pair_boot.sh <tag> <ex> <ex> 3`

## 2026-12-07 B4 first step: `sortTim()` in Rust (feat/runtime-small-gains-1)

**Where the per-type builders' time goes** (sampled profile): `docs/inert_init.md`, "B4".

**The `sortTim()` replacement** (`crates/game-fast/src/sort_tim.rs`). It covers `cmp_numeric_asc` and `cmp_text_asc`,
about 98 % of the boot's 46k sorts.
- Exact: the digest that isolates it shows no difference beyond clock readings.
- Per call (A/B): 31.3 us as DM, 6.0 us as Rust.

**Paired boots after the master merge** (2 pairs): Atoms 27.05 to 26.37 s, init complete 44.87 to 43.95 s, init CPU
49.07 to 48.25 s. An earlier 3-pair run was mixed.

**Install check.** A global name that two globals share now refuses the replacement that names it.

## 2026-12-08 Getters in Rust; the digest names refs by object (feat/runtime-small-gains-2)

**Eight Pure getters** (`crates/game-fast/src/getters.rs`, `docs/inert_init.md` "Getters"): lighting/system/skybox
ready, starlight, dust and map edge appearance, atoms booting, materialization host; about 1.9 M calls a boot.
- Digest isolating them: equal except clock readings, the checkout revision and 312 ref-numbering values, all of which
  resolve to the same object on both sides.
- Paired boots (3, loaded machine): init CPU -2.69, -2.97, -3.20 s; Atoms CPU median 28.92 to 27.20 s.

**Digest tooling.** Each dumped point writes `NNN_refs.txt` (object id to creation index); `digest_pair.sh` names a ref
text by its object and counts "ref numbering (same object both sides)" apart, and counts a checkout-revision difference
(`/datum/getrev`) apart. Making reclaim independent of nesting was looked at and left (`docs/replacements.md`).


## 2026-12-08 Network: browser windows call back (feat/runtime-net-3)

The browser windows never called back because bworld sent the built-in interface instead of the world's `.dmf`, named every
resource at login, and left selections unanswered. Fixed against DreamDaemon captures (`docs/net-threads.md` section 12): the
world's skin and hub, `client.script`, names only on `browse_rsc()`, and selections served as gzipped `.rsc` bundles. A real
Dream Seeker now loads a page's `browse_rsc()` files from bworld and sends its Topic. The 214 MB `.rsc` is not sent at login,
by DreamDaemon or bworld.

Reproduce: `cd runtime && cargo test --profile lane -p rustydream-bworld --test net_login` (`world_interface_reaches_the_client`,
`selected_resources_arrive_as_a_bundle`); live: `BACKEND=bworld OUT=<dir> bash runtime/fixtures/byond-516/interface_capture.sh`.

## 2026-12-08 Network: the game login on bworld reaches the windows (feat/runtime-net-3)

A real Dream Seeker logged in to FluffStation on bworld now sends the game's Topics: the tgui lifecycle logs of
`lobby_browser`, `browseroutput` and `rpane.mediapanel`, `asset_cache_confirm_arrival`, the ping replies and `visible`, and the
server answers with the tgui updates, asset mappings and chat. Three causes, each with a DreamDaemon capture and a test
(`docs/net-threads.md` sections 4 and 12):
- `output(file, control)` is a plain resource offer (`output_file` action), not text; a cached-file answer is accepted.
- Appearance icons need no `0x00fe` name: the `0x000e` advertisements number them (the connection died on the first icon).
- The client holds a region of the map, not the map: bworld sent the whole map at login (the game: 178 KB of turfs, 89 KB of
  areas) with an appearance id in the region's origin, and the client stopped. Now `0x0061`/`0x0014`/`0x0020` follow
  DreamDaemon (`net_bigmap_probe.dm`; nothing while the lobby mob is in nullspace).
With Dream Seeker's cache warm, DreamDaemon and bworld give the same windows: the cached `tgui` bundles run before the page's
`#react-root` exists (React error 299, `bundle-not-started`), a race in `tgui/packages/tgui-setup/helpers.js` (held assets
released on a 1.5 s timeout while the document is still loading), not a network difference; with a cold cache DreamDaemon's
windows report `ready`.

Reproduce: `cd runtime && cargo test --profile lane -p rustydream-bworld --test net_login` (`big_map_regions_match_dreamdaemon`,
`output_file_reaches_the_client`, `world_interface_reaches_the_client`); live: `BACKEND=bworld|dd bash
runtime/tools/game_seeker_capture.sh <out>` through the test_world slot.

## 2026-12-08 `look_cache_key()` in Rust (C2, feat/runtime-small-gains-2)

`crates/game-fast/src/look_key.rs` (`docs/inert_init.md`, "`look_cache_key()`"): the appearance cache key, including
the test build's `guarded()` lookup count and snapshot check. 332,677 of 334,108 boot calls in Rust.
- Digest isolating it: equal except clock readings.
- Paired boots (3): init complete median 43.14 to 39.48 s, init CPU 46.94 to 41.97 s; every pair gains.
- `declares()` knows the built-in atom vars `color`, `alpha`, `plane`, `invisibility`, `pixel_x`, `pixel_y`.

Digest boots ran to their 560 s timeout: after the test run shuts the world down, the clock jumps to about 2^28
deciseconds (`[fiber-dump] requested tick 268435460`), where adding a tick to a float no longer moves it, and the kernel
loop spins there. `digest_pair.sh` now passes `BWORLD_MAX_TICK=60000` by default, as `pair_boot.sh` does: a side takes
about 105 s again. The digest is taken at init, so earlier results stand.

## 2026-12-08 The DM the inert Rust still ran (feat/runtime-small-gains-2)

`frame_running` (Pure getter) and `turf_table_initialize` (the `/turf/table_initialize()` frame between two Rust calls):
`docs/inert_init.md`, "What the inert Rust still ran as DM". `engine_holder_init()` is not entered for inert types; its
cost elsewhere is capability hooks and the chemistry build, not a port.
- Digest isolating them: equal except clock readings and the checkout revision.
- Paired boots (3, loaded machine): init CPU -1.81, -0.97, -1.09 s; wall within the noise.

## 2026-12-08 `sortTim()` sorts by `cmp_type_text_asc` and `cmp_xform_asc` (feat/runtime-small-gains-2)

`docs/inert_init.md`, "`sortTim()`: two more comparators": 475 of the 874 DM sorts (`xform_build()`). 399 remain as DM,
none of them visible in the profile. Cross-build digest equal except clock readings (`digest_pair.sh` now takes
`OFF_EX`/`OFF_IMG`/`OFF_REPLACE`). Paired boots: Static entries -0.97, -0.28, -1.18 s; init CPU -0.99, +0.19, -0.81 s.


## 2026-12-08 B4 builders: no clean port (feat/runtime-small-gains-2)

`docs/inert_init.md`, "The four builders: no clean port". `table_build`, `build_own_table` and `static_entries_build` spend
their time in DM trees that create datums per type. `stat_type_build`'s no-stats fast path was written and counted at boot:
0 of 3,809 calls qualify, because stats are declared on `/datum` and `/atom`. Not landed; the code was dropped.

## 2026-12-08 DreamDaemon against RustyDream as a server, production world (bench/dd-vs-rustydream)

`runtime/tools/server_pair.py` (`pair`, `one`, `table`; marks and counters in its header). Production `fluffstation.dmb` of
3b61407a95 (native compiler; Southern Cross), DreamDaemon 516 `dd.exe <dmb> <port> -trusted -invisible -logself` against
release `explore.exe <dmb>` (default build: `aot` feature off, so no generated bodies; replacements selected but **0 installed,
40 stale**, because the lock holds the test build's bodies). Loopback port 47811, DD and RD in turn, 3 each, medians (range).
Machine at 99-100 % busy throughout (other lanes compiling): read CPU, not wall.

| | DreamDaemon | RustyDream | RD/DD |
|---|---:|---:|---:|
| boot (`World loaded at`) wall / CPU s | 53.5 (50.3-86.9) / 39.5 (39.0-40.2) | 24.2 (18.1-38.0) / 12.3 (11.4-13.0) | 0.45 / 0.31 |
| init (`Initializations complete within`) wall / CPU s | 384.6 (324.2-421.1) / 266.7 (260.9-270.6) | 424.6 (360.5-450.9) / 279.3 (277.6-279.3) | 1.10 / 1.05 |
| serve (first text reply to a `0x83` topic) wall / CPU s | 57.5 (54.0-92.4) / 42.8 (42.1-43.5) | 43.8 (29.7-60.2) / 21.6 (21.6-25.8) | 0.76 / 0.51 |
| idle 120 s: process CPU % of a core | 6.4 (6.0-6.8) | 82.4 (48.1-87.0) | 12.8 |
| idle: ticks / world time advanced s | 12 / 0.3 | 3 119 / 78.0 | |
| idle: working set start-end MB | 1 570 - 1 618 | 3 229 - 3 469 | 2.06 - 2.14 |
| idle: private start-end MB | 1 576 - 1 625 | 3 556 - 3 940 | 2.26 - 2.43 |
| peak working set in boot MB | 1 587 | 3 235 | 2.04 |

Per system (game-reported wall s): Atoms 257.6 / 319.3 (1.24), Atmospherics 11.4 / 11.8, Lighting 8.4 / 5.3, Early Assets
5.8 / 0.3, HoloMiniMaps 3.6 / 2.5, Assets 3.4 / 3.1.

- Idle is not like for like: DreamDaemon sleeps with no client (`sleep_offline`, set after init), 0.3 s of world time in 120 s.
  bworld stores `world.sleep_offline` (`host.rs`) but its scheduler never acts on it, so it keeps ticking: mean tick 34.8 ms against a
  25 ms lag, 884 of 3 119 ticks over budget, world time at 65 % of real time, private bytes +385 MB in 120 s.
- `?ping` (world/Topic returns a number) got no reply from bworld (connection closed, the null-answer path), so the serve
  probe asks `kmticks`, which both answer with text.
- bworld logs 16 `multiz/turf.dm:66: Assertion failed: HasBelow(z)` runtimes and two shuttle errors during the production
  boot; DreamDaemon's runtime.log has none.
- The port: DreamDaemon accepts TCP at 0.65 s, bworld at 11.0 s (opened after the .dmb load and type tables).

## 2026-12-08 Production server investigation (perf/rd-prod-investigation)

[`prod_server_investigation.md`](prod_server_investigation.md):

- **Idle.** Awake, DreamDaemon does the same post-init work: the closet fill and the draw/hook drains, at about 100 % of a core
  on both servers. Its 6 % was `sleep_offline` with no client. RustyDream ignores `sleep_offline`, and it sets world time from
  the wall clock, so it runs 58 % more ticks.
- **Init.** Init CPU is 0.9-1.2x DreamDaemon's. RustyDream-only costs: `alist` key lookups after an insert are O(n)
  (`draw_file`), `json_encode` is about 10x DreamDaemon's, and after-init arming takes 2.8x. The stale replacements cover at
  most 11 % of Atoms.
- **Memory.** About 2x DreamDaemon. The objects are 648 MB measured, and a value is 24 B against 8 B. About 2 GB is not
  attributed.
- **The 18 production runtimes are fixed.** World iteration now follows DreamDaemon's kind order, and `locate(/area/x)` makes
  the area. Host corpus `world_iter_kind_order` and `locate_area_type_makes_one` cover both. The production boot now logs 0
  runtimes on both servers. `world.Profile()` drives the stack profiler. `server_pair.py profile` gives side-by-side tables.

## 2026-12-08 Replacements on the production build (feat/runtime-replacements-prod)

One lock for both builds (`runtime/docs/replacements.md`, "One lock for every build"). Body hashes renumber pcs and branch targets
as if the line markers were absent, so a body without `#ifdef UNIT_TESTS` code hashes the same in both builds. A body that differs
has one line per build (`body@test` / `body@production`), and a covered proc that only one build compiles is `-` for the other.
`replacements <test .dmb> <production .dmb> --check` checks both. `--update` needs one image of each. bworld refuses to boot a
production image with a stale or refused replacement (`boot.rs`); a unit-test image only reports it.

- Installed: test 23 installed, 0 stale, 0 refused; production 23 installed, 0 stale, 0 refused (was 0 installed, 40 stale).
- Bodies that differ between the builds:
  - `/datum/system/atoms/proc/InitAtomInert`: the test build's `BAD_INIT_SLEPT` check.
  - `/proc/look_cache_key`: `CACHED_KEY` is `guarded()` in the test build.
  - Its covers `/datum/shared_cache/proc/guarded`, `/datum/shared_cache/proc/verify` and `/proc/shared_cache_snapshot_matches` are
    test-only.
  - The test-only field `/datum/shared_cache.snapshots` is read by name in the test build.
- Pure verify (`BWORLD_REPLACE_VERIFY=1`, production, lane build, 560 s): every call of the Pure entries was compared and none
  failed.
  - The getters: `lighting_is_initialized` 395 308, `system_ready` 358 711, `skybox_ready` 326 853, `starlight_value`
    315 034, `dust_appearance_index` 308 970, `atoms_booting` 393 468, `materialization_host` 1 297 807, `frame_running`
    710 011.
  - The rest: `entry_signature` 131 418, `entry_value_signature` 155 077, `mapedge_appearance` 6 064.
  - Inert init and `sortTim` are not Pure, so the verify does not cover them. On production: 324 413 inert atoms initialized in
    Rust (85 types); `sort_tim` 69 734 calls, 2 137 fell through to the DM.
- `digest_pair.sh`, production, off against on: point 001 (every system before Atoms, 3 075 411 lines) is equal. The only
  differences are clock readings, ref numbering of the same objects and timing tables (`DUMP=1`).
  - Atoms does not end within the tool's 580 s cap on Southern Cross. In digest mode the clock is deterministic and there are no
    budget yields; release and lane builds both stopped inside Atoms at 565 s.
  - So no digest after Atoms on production. The Atoms-path Rust is the same on both builds, and its off/on digests are equal on
    the test world (above).

`server_pair.py`, production `fluffstation.dmb` (Southern Cross), release `explore.exe`, DD, RD and RD0 (`BWORLD_REPLACE=0`) in
turn, 3 each, `--idle 30`. Medians (range). Machine load varied from 33 to 100 %, so read CPU, not wall.

| | DreamDaemon | RD (replacements on) | RD0 (off) | RD/RD0 | RD/DD |
|---|---:|---:|---:|---:|---:|
| boot CPU s | 34.1 (28.6-39.7) | 6.2 (5.2-6.9) | 8.0 (7.4-8.3) | 0.77 | 0.18 |
| init CPU s | 230.6 (217.5-267.6) | 229.8 (200.7-234.3) | 251.3 (220.1-268.0) | 0.91 | 1.00 |
| init wall s | 251.5 (244.5-372.5) | 251.0 (218.0-260.5) | 325.8 (229.9-342.6) | 0.77 | 1.00 |
| Atoms wall s (game-reported) | 179.3 (176.8-266.4) | 192.4 (168.5-200.1) | 247.3 (182.9-263.0) | 0.78 | 1.07 |
| serve CPU s | 36.9 (31.4-42.6) | 14.6 (11.6-15.6) | 16.5 (14.7-17.9) | 0.88 | 0.39 |
| private bytes start of idle MB | 1 567 | 3 465 | 3 097 | 1.12 | 2.21 |

- HoloMiniMaps took 0.01 s on RD0 against 2.3 s on RD and 2.7 s on DD. It is the holomap disk cache
  (`holomap_cache_key()`), not the replacements: RD0 always booted right after RD and loaded RD's cache, while RD booted after DD
  and missed it. So the key DD writes differs from the one RD computes.
- The RD0 memory is probably lower for the same reason (no minimaps built), but that is not measured.
