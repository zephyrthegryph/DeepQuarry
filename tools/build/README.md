# FluffStation build script

`tools/build/build.ts` (Juke Build, run by Bun) builds the game: the DM code, the generated DM (`analyze gen`), the manifest,
icons, tgui, and the verdigris library. Steps whose inputs have not changed since the last run are skipped.

Enter through the wrappers, never `bun build.ts` directly: they pin `CHECKOUT_BUILD_ROOT` to their own checkout and turn off Bun's shared
transpiler cache (`build.ts` refuses to run when its root differs from the invoking worktree's).

- Windows: `bin\build.cmd` (and the other `bin\*.cmd` entry points), or `tools\build\build.bat <target>`.
- Git Bash / Linux: `tools/build/build.sh <target>`.
- VSCode: the tasks in `.vscode/tasks.json`.

`tools/build/build.sh --help` lists the targets. The usual ones and what they do are in `doc/testing.md` (quick reference) and
`AGENTS.md` section 4.

## Dependencies

The versions are pinned in `dependencies.sh`.

- BYOND 516.1682 or later (`dependencies.sh`: earlier versions crash at atmos init).
- Bun: `tools/bootstrap/javascript.sh` / `.bat` install the pinned version privately on first use.
- Rust (`cargo`): the analyzer (`tools/analyze`), the native DM compiler (`tools/dmb`) and verdigris (`verdigris/`, with the i686
  targets from `verdigris/rust-toolchain.toml`). Without cargo, a build that needs regenerated DM fails (see below), and
  verdigris is skipped with a warning (atmospherics and cave generation then fail at runtime).
- Python 3: the icon repack when a source icon changed, and the tools outside the build that still run the Python generators (the merge
  driver, `land.sh`, `merge_master.sh`, `check_ratchets.sh`).
- git.

## Generated DM

`fluffstation.dme` and the test tree's include lists (`code/tests/_tests.dm`, `code/tests/unit_tests/_unit_tests.dm`) are generated
from the files on disk and committed; `fluffstation.mapping.dme` and `maps/~mapping/variant_stubs.dm` with them. The build runs the
compiler's native generator (`tools/dmb/crates/dm-buildsteps`: `dmbc steps dme`, then `steps mapping` beside `analyze gen`; `steps
manifest` is both), which writes byte for byte what `gen_dme.py`,
`gen_test_includes.py` and `gen_mapping_dme.py` write (`python3 tools/build/native_steps_parity.py --bin <dmbc>` compares them on a
scratch copy of the tree: files added, removed, renamed with and without the move log, an aggregator include, a map, test files, spec
rules, a stale rule, variant rows, a stub declared for real, CRLF text, a cold store). It keeps what it learned from each file by size
and mtime in `data/dme-gen-cache/native-steps.json`, so after an edit it walks the directories and reads only the edited files.
validate-dme (`dmbc steps validate`) and the icon repack (`dmbc steps icons`, `dm-buildsteps/src/icons.rs`) run the same way. The
repack records each output's SHA-256 and size beside its input hash in `icons/gen/.icons-record.json`; an output that is missing,
differs from its record or fails the PNG check (every chunk CRC) is regenerated, with a pinned encoder (miniz_oxide from Cargo.lock,
one IDAT, fixed filter and level: the same bytes on every machine) and an atomic write (temporary file, fsync, rename). Stat
fingerprints keep the no-change run free of reads; `dmbc steps icons --verify` hashes and checks every output, `--check` only
answers (exit 10: work to do). Generated outputs are shared machine-wide in `E:/fluff-cache/icons-cas`
(`ICON_CACHE`, which the build sets; the step alone uses no store; keyed by generator and input hash, checked against the output hash before use), so an icon is encoded once per
machine. A seed (`ICON_SEED`, or the main checkout's `icons/gen`) is copied only when its bytes match the seed's record. Python `tools/icon_repack/build_step.py` is the fallback for a compiler that predates the native repack. `STEPS_TRACE=1` prints the phase timings. `code/engine/_generated/`, `code/_generated/reads.dm` and
the tgui interface types are written by `analyze gen` and gitignored. With no analyze binary the gen step fails rather than compile
generated files that may come from another branch; `ALLOW_STALE_GEN=1` compiles the copy on disk anyway, `SKIP_GEN=1` skips the
step.

## Edit-loop cost (what `build.sh dm` does before the compiler)

Every step that compiles or lints DM is keyed on what it reads (`lib/tree_key.ts`: git's index and status of the paths, plus the stat
of ignored output) and skipped when the key matches its last passing record in `data/` (`dme-gen.json`, `analyze-gen.json`,
`validate-dme.json`, `verdigris-bindings-check.json`); `FULL_CHECKS=1` or `CI` runs them all. What was removed from the edit loop
on 2026-11-28 (2 workers, Idle priority, a game running; numbers are noisy):

- Juke globbed and stat-ed a target's inputs before noticing it declares no outputs (so it always runs): the native `dm` target's
  `code/**`, `icons/**`, `sound/**` walk was about 7 s of every build. Inputs are now resolved only for targets with outputs.
- In a lane with commits of its own the dmbc cache check asked `git merge-base --is-ancestor HEAD origin/master` twice; the "no" answer
  walks all of master's history (3 s per call). It is one `git merge-base` now (0.16 s).
- `analyze gen` waited for the whole manifest generation; it now starts once `gen_dme.py` has written `fluffstation.dme` and runs beside
  `gen_mapping_dme.py` (`generateDme` in build.ts says what each reads of the other and when one runs again).
- The manifest generators' `.dm` walk computed a relative path per file (half the walk); now per directory.

## Named BYOND versions

To use a BYOND installation outside the standard locations, list it in `tools/build/dm_versions.json` (read by `lib/byond.ts`).
An entry with `"default": true` is used before the standard locations; otherwise pass `--dm-version=<name>`:

```json
[
  { "name": "516.1682", "path": "D:\\byond\\516.1682\\bin\\dm.exe", "default": true }
]
```

## DEBUG is off in production builds

`fluffstation.dme` does not define `DEBUG`. The production `dm` target (and `build`/`server`) compiles without it: runtimes lose their
file and line numbers, and the world loads about 56 MB smaller (doc/rewrite/init_and_turfs.md section 0.5). The custom runtime handler
in `code/content/error_handler/` stays on; without file and line it dedupes on the error text and proc name.

Test, bench and autowiki builds add `DEBUG` themselves (`TEST_DEFINES` in `build.ts`), so test runtimes keep their line numbers. For a
local debug build of the main .dmb, pass it explicitly: `tools/build/build.sh -DDEBUG`.

### Native RustyDream builds and timings

On Linux, run the following from the FluffStation root with the runtime submodule initialized.
Use persistent target directories and a fresh release directory for each build.

```sh
export CARGO_TARGET_DIR="$HOME/fluff-build/target"
export RUSTYDREAM_TARGET_DIR="$HOME/fluff-build/runtime"
python3 -B tools/build/native_ready.py "$HOME/fluff-build/release-01" --variant production
```

The last line reports wall seconds for Cargo's compiler check/build, the runtime including in-process Verdigris,
and the station. The station target runs TGUI, bindings, manifest, generation, icon and map checks and
publishes program.rdpack, its backing pages, program.rsc and program.target.json. It stops before boot.
For an already provisioned toolchain set NATIVE_COMPILER and RUSTYDREAM_BUNDLE and run
`bash tools/build/build.sh native-ready --prewarm-variant=test`. The other variants are production and full.

The daemon retains production, test and full-map revisions by project and effective defines. Any three configurations
can occupy those slots. Memory pressure can evict the least recently used inactive revisions early.
Each owns its input proofs and publication base. A switch to an unseen variant shares the source preparation
but still plans its own conditionals. Hosted analyzer reads can be used once when the compiler sees the same
path, file identity, size and timestamp. Exact verification bypasses the handoff.
With linked installation enabled, the daemon keeps at most one distinct fully linked layout for new sibling
checkouts. Compact revisions share interned symbolic methods and keep a manifest digest and archive digest.
A compatible body edit verifies the old binding by replaying its imports, then rewrites only affected procedure
pages. A missing or damaged base causes a fresh publication. Keep the last bundle for each variant to allow reuse.
A declaration or import change takes the layout and binding path again. When a linked baseline is available,
the compiler compares the final bound rows to identify dirty pages, including a truncated tail.
Compact revisions retain one proof per complete user-procedure page. Reuse requires identical interned
methods in the same order, identical headers and identical resolved operands. An overlay invalidates the proof
for its page. Partial pages and generated procedures rebuild on a layout change. The previous structural
revision stays available for undo until the next structural change or eviction. Its input snapshot and archive
must validate again before publication. This keeps declaration edits incremental through preprocessing,
parsing, symbolic lowering and archive publication.

Within a validated resource generation the daemon keeps physical procedure IDs separate from declaration
order. Independent absolute procedure additions extend the string and dispatch tables and append code
after existing rows, including generated initializers. A partial tail page is repacked. Existing complete
procedure pages stay intact. Static initializers, shadowing, unresolved imports, and new owners require
a schema link. That link matches surviving names by owner, kind and occurrence, remaps code and dispatch
references, and proves reusable pages in physical order. Missing resources or an invalid baseline require
a fresh publication. A fresh compiler can assign different IDs than an edited session, so compare behavior
and dispatch when comparing those images.
Treat published bundle directories as immutable. Unchanged archives and, on Unix, complete procedure segments
can share read-only files across releases. Each linked file is verified. Set DMB_INSTALL_LINK=0 to force private files.

Measure the full command with an isolated daemon and a real temporary test edit on a quiet checkout.
The harness keeps a source backup under the external log directory, restores the original and verifies image identities.

```sh
python3 -B tools/build/bench_native_ready.py --logs "$HOME/fluff-build/timing-01" --apply-test-edits
```

For compiler-only scaling after prerequisite generation, use the command below. It keeps the generated releases
and checks every page digest. Choose a new external directory with enough space for the trees and images.
The first request starts a daemon in a fresh namespace with an empty compiler cache. It includes connection
and publication time. The OS file cache can be warm. Six CPU load processes run throughout the matrix.
Set DMBC_MATRIX_WORKERS to change the worker request (default 4) and RAYON_NUM_THREADS for Rayon.
RD_COLD_ONLY=1 stops after the first build. Leave it unset to test real edits, variants and undo.
Set RD_VERIFY_STRUCTURE to the absolute RustyDream executable path to compare the added procedure
with a separate clean compile outside the timed request. This checks the resource archive and uses
RustyDream image-diff to compare the two layouts by meaning, including dispatch and executable code.

```sh
export NATIVE_COMPILER="$CARGO_TARGET_DIR/dev-fast/dmbc"
RD_WHOLE=1 RD_INDEX_MATRIX=0 DMBC_NATIVE_MATRIX=1 DMBC_STATION_MATRIX=1 \
DMBC_PRODUCTION_MATRIX=1 DMBC_WORKTREE_COUNT=6 RD_FULL_SWITCH=1 RD_STRUCTURE_MATRIX=1 \
DMBC_BENCH_DIR="$HOME/fluff-build/scaling-01" bash tools/build/build.sh compiler-variants
```

For a machine-local optimized benchmark, build the compiler once with the same flags used by
`native_ready.py --compiler-profile local-native`. Use a separate target directory if you also
produce portable release binaries. Run the matrix above with these settings in place of the
dev-fast compiler export. The resulting compiler is specific to this machine's CPU.

```sh
RUSTFLAGS="-Ctarget-cpu=native" CARGO_PROFILE_RELEASE_STRIP=debuginfo \
  bash tools/machine_slots.sh run cargo -- cargo build --message-format=short --locked \
  --manifest-path tools/dmb/Cargo.toml --release -p dmbc --bin dmbc --features rd-native-compiler
export NATIVE_COMPILER="$CARGO_TARGET_DIR/release/dmbc"
export DMBC_MATRIX_WORKERS=8 RAYON_NUM_THREADS=7
export RD_VERIFY_STRUCTURE="$RUSTYDREAM_TARGET_DIR/lane/rustydream"
```
