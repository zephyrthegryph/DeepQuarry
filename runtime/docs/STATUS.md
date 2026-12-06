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
