# DeepQuarry build script

`tools/build/build.ts` (Juke Build, run by Bun) builds the game: the DM code, the generated DM (`analyze gen`), the manifest,
icons, tgui, and the verdigris library. Steps whose inputs have not changed since the last run are skipped.

Enter through the wrappers, never `bun build.ts` directly: they pin `DQ_BUILD_ROOT` to their own checkout and turn off Bun's shared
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
  driver, `dq_land.sh`, `dq_merge_master.sh`, `check_ratchets.sh`).
- git.

## Generated DM

`deepquarry.dme` and the test tree's include lists (`code/tests/_tests.dm`, `code/tests/unit_tests/_unit_tests.dm`) are generated
from the files on disk and committed; `deepquarry.mapping.dme` and `maps/~mapping/variant_stubs.dm` with them. The build runs the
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
answers (exit 10: work to do). Generated outputs are shared machine-wide in `E:/dq-cache/icons-cas`
(`DQ_ICON_CACHE`, which the build sets; the step alone uses no store; keyed by generator and input hash, checked against the output hash before use), so an icon is encoded once per
machine. A seed (`DQ_ICON_SEED`, or the main checkout's `icons/gen`) is copied only when its bytes match the seed's record. Python `tools/dq_icons/build_step.py` is the fallback for a compiler that predates the native repack. `DQ_STEPS_TRACE=1` prints the phase timings. `code/engine/_generated/`, `code/_generated/reads.dm` and
the tgui interface types are written by `analyze gen` and gitignored. With no analyze binary the gen step fails rather than compile
generated files that may come from another branch; `DQ_ALLOW_STALE_GEN=1` compiles the copy on disk anyway, `DQ_SKIP_GEN=1` skips the
step.

## Edit-loop cost (what `build.sh dm` does before the compiler)

Every step that compiles or lints DM is keyed on what it reads (`lib/tree_key.ts`: git's index and status of the paths, plus the stat
of ignored output) and skipped when the key matches its last passing record in `data/` (`dme-gen.json`, `analyze-gen.json`,
`validate-dme.json`, `verdigris-bindings-check.json`); `DQ_FULL_CHECKS=1` or `CI` runs them all. What was removed from the edit loop
on 2026-11-28 (2 workers, Idle priority, a game running; numbers are noisy):

- Juke globbed and stat-ed a target's inputs before noticing it declares no outputs (so it always runs): the native `dm` target's
  `code/**`, `icons/**`, `sound/**` walk was about 7 s of every build. Inputs are now resolved only for targets with outputs.
- In a lane with commits of its own the dmbc cache check asked `git merge-base --is-ancestor HEAD origin/master` twice; the "no" answer
  walks all of master's history (3 s per call). It is one `git merge-base` now (0.16 s).
- `analyze gen` waited for the whole manifest generation; it now starts once `gen_dme.py` has written `deepquarry.dme` and runs beside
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

`deepquarry.dme` does not define `DEBUG`. The production `dm` target (and `build`/`server`) compiles without it: runtimes lose their
file and line numbers, and the world loads about 56 MB smaller (doc/rewrite/init_and_turfs.md section 0.5). The custom runtime handler
in `code/content/error_handler/` stays on; without file and line it dedupes on the error text and proc name.

Test, bench and autowiki builds add `DEBUG` themselves (`TEST_DEFINES` in `build.ts`), so test runtimes keep their line numbers. For a
local debug build of the main .dmb, pass it explicitly: `tools/build/build.sh -DDEBUG`.
