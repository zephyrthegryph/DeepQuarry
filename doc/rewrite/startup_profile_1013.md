# Test-world startup profile (2026-10-13)

Measured: `bash tools/dq_focused_test.sh --boot` (one trivial test, `dq_boot_gate`) from a fresh worktree of origin/master
(58d9773d2c), Windows, Ryzen 7 5800X (16 threads). Every number is wall clock.

**Machine load was never idle.** CPU read 99% during the runs: 4 cargo builds, 3 bun, 1-2 dm.exe, up to 5 test worlds from
other lanes. Treat absolute seconds as "loaded machine"; ratios are more trustworthy. Where I can, I give a range across runs.

Runs (logs were in `E:/projects/dq-wt/boot-profile-run*.log`, per-world logs `...-runX-logs`; removed with the worktree):

| Run | What | Notes |
|---|---|---|
| 1 | first run in a fresh worktree, cold tooling | 1083 s total, almost all queueing |
| A | recompile with `-DPROFILE_MAPLOAD_INIT_ATOM`, `boot_profile=1` (BYOND proc profiler over boot) | profile run: boot inflated about 1.35x |
| B | recompile, no profiling, instrumented logs | the clean "edit, then test" path |
| C | `--force` rerun, .dmb reused (no source change) | the clean "retest" path |
| D | as C plus `--profile-tests` | profile of the test itself |

## 1. Where the time goes, end to end

Edit-then-test (run B, clean): **546 s** total, of which only about 170 s is work and the rest is queueing.

| Phase | Run 1 (cold) | Run B (edit) | Run C (no edit) | Notes |
|---|---|---|---|---|
| Pre-compile tooling | 30 s | 12 s | 13 s | see 1a |
| Wait for dm_compile slot | 57 s | 201 s | 0 | machine cap 2 compiles |
| dm.exe | 184 s | 168 s | 0 (hash cache hit, "reusing .dmb") | 2:48-3:31 loaded; docs say 70-110 s idle |
| Copy .dmb/.rsc, claim port | about 3 s | about 3 s | about 3 s | 224 MB .rsc, copy 0.75 s warm |
| Wait for test_world slot | 693 s | 48 s | 0 | cap 5 worlds |
| World, spawn to harness result | 107 s | 114 s | 174 s | see 1b; 77-174 s across runs |
| Harness teardown after result | 2 s | 2 s | 4 s | |

### 1a. Pre-compile tooling (`build.sh dm-test` dependencies, parallel where noted)

| Step | Time | When it costs |
|---|---|---|
| bun/juke start, symlink test | 2-3 s | always |
| `map-bounds` | 18 s | only when `data/map_template_bounds.json` is missing or `maps/**` changed (fresh worktree); "up to date" otherwise |
| `verdigris-bindings-check` | 17.9 s | fresh worktree, and **again on run A** (see quirk below); 0.2 s when the record matches |
| `gen` (`analyze gen`) | 1.5 s (cache restore), 0.4 s warm, **53.8 s** in run A | the 54 s is the semantic-model reparse after I edited DM files under load (docs say about 17 s cold) |
| `validate-dme` | 3.8-5.7 s | **every run**, even with nothing changed (walks 6933 files) |
| `icon-repack` | 1.3 s run / 0.6-9 s dirty-check (26 s fresh) | dirty check is the cost |
| verdigris DLL | cache hit, 0 s | |

Quirk: the bindings-check key hashes the `code/**/*.dm` file list. On run 1 the key was computed before `gen` restored its 378 generated
files into `code/`, so the stored key never matched afterwards and run A paid another 18 s. Harmless after that.

### 1b. World, spawn to result (run B, representative, 114 s)

| Segment | Time | Evidence |
|---|---|---|
| DreamDaemon load to `world/New` (224 MB .rsc, global init, compiled-in map) | **about 19 s**, very stable (19 s in runs C and D too, independent of load) | harness "Test world" line vs first `World loaded` log line |
| `world/New` to kernel boot start (config, **SQL connect attempt fails after about 1.5 s**, DNA2, whitelist) | 2.6-4 s | `Starting up`, `Failed to connect to database` 1.5 s later, `Unit Tests Enabled` |
| `Kernel.boot_systems` | **53.8 s** (50.7 s run D, 56.5 s run 1) | `Initializations complete within ...` |
| Suite start to first test (round-start settle, `HandleTestRun`) | 1.4 + 2.3 s | `tests.log` |
| The trivial test itself | **12-27 s** (14.2 s in B) | see 2.2 |
| Shutdown (`Shutting down X system...`) | about 1.5 s | runtime.log |
| Harness notices the result file + 5 s self-close grace | 4-5 s | `watchdogCleanFile` grace is `min(graceMs, 5000)` in `tools/build/lib/byond.ts` |

Run C's world also showed a 23 s gap between `Shutdown complete` and the `finished_run.lk` stamp; run D and run 1 did not (1-5 s).
I could not attribute it (load or log flush); noting it as noise.

## 2. Boot breakdown (`kernel_boot_system` logs, run B unprofiled; run 1 in brackets)

| Item | Seconds |
|---|---|
| **System Atoms** (map atoms Initialize + validate) | **44.3** [37.4] = 82% of kernel boot |
| of which `InitializeAtoms` (new instrumented log) | 43.3 |
| of which `validate_property_registry` | 0.07 |
| of which `own_validate_boot` | 0.9 [about 2.3; 4.8 profiled] |
| Static entries (`static_entries_build`) | 2.9 [3.3] |
| Early Assets (`asset_cache_build_key`) | 1.9 [1.8] |
| Lighting | 1.6 [5.7] |
| Atmospherics (arena setup + first frames) | 1.7 [3.9] |
| Machines / Radio / HoloMiniMaps | 0.4 / 0.4 / 0.1 [0.9 / 1.9 / 0.8] |
| Shuttles, Research, Mapping, Flight ops, all the rest | each under 0.7; about 70 systems at 0.00-0.01 s |

Kernel boot has **no sleeps or fixed waits** other than `boot_systems(10, ...)`'s one-time `sleep(10)` (1 s) and a `sleep(1 TICKS)` at the end.

The Atoms figure is the cost. The map-load itself is small (virgo_minitest, 3 dmm, 693 atom types, about 45 s of summed
per-type init under profile). The per-type cost is the first Initialize of a type: `/turf/simulated/floor/beach/sand` 3.7 s,
`/obj/structure/window/reinforced` 3.3 s, `/turf/space` 1.5 s, simulated mineral 1.1 s (init_times.json, run A). Those are first
instances of a hierarchy, i.e. one-time table builds, not per-instance cost.

### 2.1 BYOND proc profile of boot (run A, 86.5 s of self time, 12.8k procs)

Profile inflates real time about 1.35x (Atoms 37-44 s unprofiled vs 57 s profiled). Inclusive (total) times:

| Proc | Total | Share of boot | Calls |
|---|---|---|---|
| `kernel_boot_system` (all systems) | 83.4 s | 100% | |
| `/datum/system/atoms/initialize` | 57.0 s | 68% | |
| `/datum/shared_cache/proc/miss` | **30.6 s** | **37%** | |
| `build_own_table` (ownership table, `own_table_of` miss path) | **27.8 s** | **33%** | 3715 |
| `table_of` / `table_build` (capability and entry table miss path) | 22.2 / 21.8 s | 26% (nested in the above) | 3721 |
| `entry_signature` + `datum_signature` (string signatures used to intern entries) | 11.0 + 8.3 s inclusive, **13.3 s self** | 15% of all self time | |
| `engine_holder_init` / `caps_init` | 9.5 / 10.7 s | 11-13% | |
| `rel_set` | 8.6 s | | |
| `op_validate_table` / `table_validate` | 5.2 / 5.3 s | | |
| `own_validate_boot` | 4.75 s | 5.7% | 1 |
| `create_all_lighting_objects` | 5.5 s | 6.6% | |
| `asset_cache_build_key` | 3.5 s self | | 1 |
| `static_entries_build` | 4.7 s | | |

Reading: roughly **one third of boot is rebuilding, at every boot, per-type declaration tables** (ownership table, capability table,
entry signatures) for about 3,700 types, in DM, with string-signature interning. All of it is deterministic for a given compiled tree.

### 2.2 The "trivial" test costs 12-27 s (run D, `--profile-tests`)

`dq_boot_gate` asserts one global. Its profile: `staleness_test_end` 15.5 s of 15.5 s total.
`staleness_sweep("end of test", settle = TRUE)` runs `staleness_settle` (6.6 s: `refresh_flush`, 20k `refresh_one`) then
`staleness_check_ref` on **15,742 entities** (8.9 s). The first test in a world pays for the entire boot backlog
(`GLOB.stale_new` = everything that appeared since boot); later tests check only what they created plus a rotating
`STALENESS_TEST_END_OLD` slice. (Inferred from `staleness_sweep` in `code/engine/change/staleness.dm`; I did not run a two-test
selection to measure the second test.)

## 3. Ranked costs and fixes

Seconds are for a single focused test; the machine-wide queue times are separate (section 4).

| # | Cost | Seconds | Evidence | Fix | Est. saving | Effort |
|---|---|---|---|---|---|---|
| 1 | **dm.exe compile** | 168-211 loaded (70-110 idle per docs) | runs 1/A/B; skipped by hash cache on reruns (run C: 0 s) | Only on source change. Options: native compiler (`tools/dmb`, `native-compiler-design.md`); keep the compile out of the slot queue when only a test file changes (not possible with one .dmb). The existing reuse cache already covers retests. | up to the whole compile, but only with the native compiler | **Big project** |
| 2 | **Per-type table builds at boot** (ownership, capability, entry signatures) | about 15-20 (30.6 s inclusive profiled = 37% of boot; 44 s Atoms unprofiled) | 2.1 | (a) Precompute and ship the tables as generated DM/data (the `analyze gen` step already knows the declarations) so boot loads rather than builds; (b) cheap interim: replace string signatures with a cheaper key (build the signature once per distinct entry, or an integer hash through `rustg`/Verdigris); `entry_signature`+`datum_signature` are 15% of self time | (a) 12-18 s; (b) 5-8 s | (a) **Big**, (b) medium |
| 3 | **End-of-test staleness sweep, paid by the first test** | 12-27 loaded (15.5 s measured; about 5-8 idle, extrapolated) | 2.2 | In focused runs, sweep with a small budget or defer the backlog sweep to a flag (`DQ_STALENESS=full`, default on in CI/full suite). It is a correctness check, so this is a policy call; the full suite keeps it. | 8-15 s per focused world | **Cheap** (one condition around `staleness_test_end`/the backlog) |
| 4 | **DreamDaemon load to `world/New`** | 19 (stable) | harness vs first log line, 3 runs | Not broken down (global init, compiled map and 224 MB .rsc are indistinguishable without `-profile`). Next step: boot once with `DreamDaemon -profile` (the bench harness does this for `bench_profile`) to split rsc load from global init. A leaner .rsc for the test world (it needs no HUD/lobby art) is a candidate. | unknown, 5-10 s plausible | Medium (needs one more measurement) |
| 5 | Pre-compile tooling, warm | 12-13 | 1a | `validate-dme` (4-6 s) does not need to run when `deepquarry.dme` and the `git ls-files code/**/*.dm` list are unchanged (cache on that list); `icon-repack` dirty-check 0.6-9 s (keep its stat cache); bun/juke start 2-3 s is fixed | 5-7 s | **Cheap** |
| 6 | `gen` reparse after DM edits | 54 loaded (about 17 documented) | run A | Not the focused script's fault; body-only edits are said to be under 1 s. Only declaration edits pay. Worth checking why my edit (profile hook and logs in 3 files) triggered a full reparse. | up to 17-50 s on edits | Investigate |
| 7 | Harness self-close grace | 4-5 | run D | After `finished_run.lk`, `watchdogCleanFile` waits `min(graceMs, 5000)`; use 1 s | 3-4 s | **Cheap** (`tools/build/lib/byond.ts`) |
| 8 | Boot systems a test run does not need | about 7-10 total | 2 | Skip in a focused world unless the test or the `--full-map` run asks: `own_validate_boot` (0.9-2.3 s), Static entries (2.9-3.3 s; needed by loot/resolver tests only), Early Assets (1.9 s; the existing "SSassets lazy" logic could cover it), Lighting (1.6-5.7 s), Radio (0.4-1.9 s), HoloMiniMaps. Use a `needs()`/lazy flag per test, as the asset row in `doc/testing.md` already does. | 5-10 s | Medium (each needs an audit of which tests rely on it) |
| 9 | SQL connect attempt in a world with no DB | 1.5 | `debug.log`: "Database connection failed", 1.5 s | Skip `SSdbcore` connect when `UNIT_TESTS`/no `address` configured | 1.5 s | **Cheap** |
| 10 | Round-start settle | 2.3 (+1.4 suite start) | tests.log | Already cut from 10 s to 2 s for focused runs; could go to 0 for `--boot` | 2 s | Cheap, small |
| 11 | `map-bounds` and bindings-check on a fresh worktree | 18 + 18 (parallel) | run 1 | Seed `data/map_template_bounds.json` and the bindings record from the main checkout like `icons/gen` is seeded; fix the key to ignore generated files | 18 s, once per worktree | Cheap |

If only the cheap ones land (3, 5, 7, 9, 10): about **15-25 s per focused run** of about 100-120 s of work, no behaviour change in the full suite.
Fix 2(a) is the one large lever on the boot itself (about 15 s of 54).

## 4. What is not the tool's cost: machine queues

On this loaded machine the biggest line items were waits, not work:

- dm_compile slot: 57 s (run 1), 201 s (run B). Cap 2 compiles; two other lanes held both slots.
- test_world slot: 693 s (run 1), 48 s (run B). Cap 5 worlds; `reactive-hops`, `change-final` and `auto-track` held them with "focused 5 worlds".
- A single `--boot` run took 1083 s (run 1) down to 192 s (run C, no queue, no compile) on the same tree.
- World runtime itself moved from 77 s (run D) to 174 s (run C) for the same .dmb, purely on load (16 threads shared by about 5 worlds, 4 cargo, 2 dm).

Slots are the right guard, but a one-test world occupies a full "test world" slot for 100+ s while 95% of that is boot; a cheaper boot (fix 2, 3, 8) multiplies throughput.

## 5. Not measured / caveats

- Idle-machine numbers: never available. Ranges are loaded.
- Split of the 19 s before `world/New` (rsc vs global init vs compiled map): not done; needs a `-profile` boot.
- Staleness sweep for the second and later tests: inferred from code, not measured.
- Run A (profile) inflates all boot numbers about 1.35x; I use it for proportions only. Section 2 first table is from unprofiled runs.
- The 23 s `finished_run.lk` gap in run C is unexplained.

## 6. Instrumentation added (kept, committed on local branch `boot-profile-timing`, commit a6d4b03111, not pushed)

- `code/controllers/subsystems/atoms.dm`: `log_world("Atoms boot: ... took Ns.")` for `InitializeAtoms`, `validate_property_registry`, `own_validate_boot`.
- `code/controllers/subsystems/profiler.dm` + `code/modules/unit_tests/unit_test.dm`: `-params boot_profile=1` (via `DQ_WORLD_PARAMS=boot_profile=1`) starts the
  BYOND profiler at Profiler init and writes `data/logs/runN/boot_profile.json` when the suite starts. Combine with
  `--define=PROFILE_MAPLOAD_INIT_ATOM` for per-type `init_times.json`. Both are UNIT_TESTS-only code.
- Existing logs worth knowing: `System X initialized in Ns` (kernel boot) in `runtime.log`, `Initializations complete within N seconds`, `--profile-tests` per-test profile.

Reproduce: `DQ_WORLD_PARAMS=boot_profile=1 bash tools/dq_focused_test.sh --boot --define=PROFILE_MAPLOAD_INIT_ATOM`
