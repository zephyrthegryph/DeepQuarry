# Runtime status

One line per landed step: what works, what is next, how to reproduce.

- bvm step 1 (semantics table): `runtime/crates/bvm/src/ops.rs` has a row for every opcode of `tools/dmb/src/opcodes.txt`; `runtime/docs/byond_ops.md` is generated from it. Next: the interpreter core. Reproduce: `cd runtime && cargo test -p rustydream-bvm ops` (`UPDATE_DOCS=1` regenerates the doc).
- bvm steps 2-4 (interpreter, snippet tests, coverage): `Vm::run` executes `ProgramImage` code against a `Host` (values, frames, Cache register, calls incl. `..()` and named args, iterators, try/catch, `sleep`/`spawn` returned as data to `Scheduler`). 163 snippets compiled with `dmbc` and run on an in-memory host pass; 6 are `#[ignore]`d where BYOND's behaviour is unconfirmed. Opcode coverage against `opcode_histogram.md` (8,012,279 instructions, 294 distinct opcodes): 99.84% of instructions run in the core (197 opcodes), 0.16% are routed to `Host::builtin` (97 opcodes), none missing. Reproduce: `cd runtime && cargo test -p rustydream-bvm` and `cargo run -p rustydream-bvm --example coverage -- docs/opcode_histogram.md` (snippet tests need `dmbc`: set `DMBC_BIN` or have one under `E:/fluff-cache/dmb-bin/v/`).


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
