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

Not available to natives yet (named `BYOND-only:` errors, never fake success):
* calling a DM proc from a bind (`Host::call`, `call_global`): `gas::react`/`load_reactions`, `air_template`,
  `handle_owner_label`, the `auxcallback` error report, `process_atmos_callbacks` handlers that call into DM;
* turf references (`HostType::Turf` ids from corners/sight/turf binds): needs the runtime's turf id to entity table;
* `Host::runtime_error` is recorded in the `HostRuntimeErrors` resource instead of raising a DM runtime.
Kept in `auxmos.rs` because no real bind has the name: process_turf_hook, finish_process_turfs, thread_running_hook,
finalize_gas_refs, process_heat_notify, set_world_dims, hook_register_gas, pipenet_topology_batch,
pipenet_publish_regions, watch_dirty_gas_mixture, unwatch_dirty_gas_mixture, drain_dirty_gas_mixtures,
drain_dirty_gas_observations, hook_infos, hook_infos_bulk (current DM calls none of them; delete when the boot path
moves to the real binds), plus the `rust_g64` natives below.

rust_g gap: the DM code calls 70 distinct `rustg_*` symbols (`RUSTG_CALL(RUST_G, "...")`); `external-natives`
implements 20 and `ecs/src/auxmos.rs` 11 (`rust_g64`: file_exists, file_read, file_write, dmi_read_metadata,
dmi_strip_metadata, iconforge_generate(_async), iconforge_check, iconforge_cleanup, iconforge_cache_valid(_async)).
42 symbols are called by the game and implemented nowhere: acreplace, acreplace_with_replacements, add_node_astar,
cnoise_generate, create_qr_code_png, create_qr_code_svg, dbp_generate, decode_base64, dmi_create_png, dmi_icon_states,
dmi_inject_metadata, dmi_resize_png, file_get_line_count, file_seek_line, generate_path_astar, generate_totp,
generate_totp_tolerance, http_check_request, http_request_async, http_request_blocking, http_request_fire_and_forget,
iconforge_gags, iconforge_gags_async, iconforge_generate_headless, iconforge_load_gags_config(_async),
noise_get_at_coordinates, noise_poisson_map, register_nodes_astar, remove_node_astar, sanitize_html, setup_acreplace,
sound_len, sound_len_list, sql_check_query, sql_connect_pool, sql_connected, sql_disconnect_pool, sql_query_async,
sql_query_blocking, url_decode, url_encode. (Implemented but never called: `git_version`, `json_compact`.)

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
| 5 boot | global initializers run until the first failure below; `world/New` not reached | 0.5 s |

First failure now: `<generated proc 120689>` (global init) calls `RegexNew` (0x13a), not implemented.

Missing host built-ins by call sites (game-wide): CallLib 409, LoadExt 260, CallExt 259, NewArgList 209 (interpreter),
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
