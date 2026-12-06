# Runtime status

One line per landed step: what works, what is next, how to reproduce.

- bvm step 1 (semantics table): `runtime/crates/bvm/src/ops.rs` has a row for every opcode of `tools/dmb/src/opcodes.txt`; `runtime/docs/byond_ops.md` is generated from it. Next: the interpreter core. Reproduce: `cd runtime && cargo test -p rustydream-bvm ops` (`UPDATE_DOCS=1` regenerates the doc).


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

## from_units (second producer of ProgramImage), 2026-12-06

Built, not yet equal to `from_dmb`. The gate (zero differences) is NOT met.

What exists: `PreparedCold::to_image` (`tools/dmb/crates/dmbc/src/cold/prepared/image.rs`) builds a `ProgramImage`
from the frozen units, the class projection and the symbols, with no table assignment and no `.dmb` writer.
`dmbc compile --emit-image <file>` (one-shot, full compile; with an incremental result pass `--no-cache`) writes it
next to the normal outputs; "instead of the `.dmb`" is not done, and the daemon path only works when the daemon
serves a full compile. `rustydream image-diff a.img b.img [--limit N]` runs `rustydream_image::canon::diff`
(ignores ids, string and table order; compares everything else). The decoder is shared (`decode.rs`).

Game test build (`fluffstation.test.dme`, `-DCBT -DCIBUILDING -DCITESTING -DDEBUG`), units image vs `from_dmb` of the same compile
(53,224 types, 132,291 procs, 8,004,469 instructions in both): proc code and heads equal except the map-instance
init procs; counts per category (a=dmb, b=units; only-a / only-b / differing):
header 0/0/1 (flags), type_order 0/0/1, types 0/23/426,683, proc_set 1,337/1,337/0, proc_code 1,337/1,337/1,237,
globals 370/47/3, resources 3,819/2,417/0, instances 3,271/0/70, world 0/0/3, map 7,994/0/1.

Timing (this machine, dev-fast dmbc, two workers): image from units 14.9 s (+0.55 s write) vs link
(SymbolicLinking 5.2 s) + Composition (4.1 s, includes the `.dmb` write) = 9.3 s in the same run. The units image is
SLOWER today because it is a cold decode of 8 M instructions plus the template conversion; it also produces less.
`from_dmb` of the `.dmb` 11 s, diff 22 s.

Reproduce: build dmbc (`cargo build --profile dev-fast -p dmbc` in `tools/dmb`) and rustydream (`-p rustydream` in `runtime`), copy
`fluffstation.dme` to `fluffstation.test.dme`, `dmbc compile --no-daemon --no-cache -DCBT -DCIBUILDING -DCITESTING -DDEBUG
--artifact-directory D --emit-image D/units.img fluffstation.test.dme`, then `rustydream image-from-dmb D/fluffstation.test.dmb --out D/dmb.img`,
`rustydream image-diff D/dmb.img D/units.img`.

Next steps, in order of count:
1. Types (426k): header fields, var declarations, defaults, builtin overrides and mob rows of source types; reuse the
   projection's headers/members logic from a NEW module (class_projection*, cold.rs were off limits to this lane).
2. Type order: the writer's class order comes from the linker's `class_inventory`; mirror it or sort canonically.
3. Map-instance init procs (1,337 only-a/only-b: keyed differently, instance numbering) and instances/map/resources:
   resources need the `.rsc` file list (resources_maps stage), the map grid comes from the map stage.
4. Globals (370 only-a): globals the linker adds (builtins); header flags and compat line; world client script.
5. Print time-per-step in `to_image`; make the template conversion cached.
