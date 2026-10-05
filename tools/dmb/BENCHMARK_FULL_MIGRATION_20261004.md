# Full migration benchmark — 2026-10-04

## Status and environment

All four real DeepQuarry runs failed during baseline. **No successful DMB was produced, and no unchanged, body-edit, structural-edit or resource-edit latency is available yet.** These failures are diagnostic measurements, not a performance improvement claim.

The production `iteration_bench` coordinator used the compiler-architecture worktree, one worker, a 2,048 MiB session budget and the shared 1,024 MiB admission budget. Each run began with an empty application cache; the operating system file cache was warm. This is not a clean machine cold-start measurement. No DreamDaemon or test world ran.

The executable was built in 12 min 22 s using the development profile: compiler/storage dependencies use optimization level 2, SHA-256 and LZ4 level 3. This is not a release/LTO build. Build time is outside all iteration timings.

Executable SHA-256 for runs a and b: `3e56c68441679a6d14cd414dc270269df619e0893be6ce0f0c92b1a4fc1467e2`.
Builtins SHA-256: `9221528efb715be5b8df23020989e0c2a53ea32bff9894747166dbe04d785540`.

## Failed runs

| Run | Baseline coordinator | Child process | Peak private | Peak working set | Failure |
|---|---:|---:|---:|---:|---|
| a | 37.210127 s | 37.686018 s | 332.51 MiB | 332.77 MiB | Generated `icons/mob/hud.dmi` missing |
| b | 120.619929 s | 121.195460 s | 408.66 MiB | 415.76 MiB | `shared read exceeds stage byte limit` |
| c | 109.576041 s | 110.037028 s | 408.77 MiB | 416.36 MiB | `immutable_payloads_v3` table already open |

Run a receipts: [iteration.json](E:/dmb-bench-full-migration-20261004-a/iteration.json), [trace](E:/dmb-bench-full-migration-20261004-a/retained.stderr.log).
Run b receipts: [iteration.json](E:/dmb-bench-full-migration-20261004-b/iteration.json), [trace](E:/dmb-bench-full-migration-20261004-b/retained.stderr.log).
Run c receipts: [iteration.json](E:/dmb-bench-full-migration-20261004-c/iteration.json), [trace](E:/dmb-bench-full-migration-20261004-c/retained.stderr.log).

After a, primary generated icons were copied into the worktree. Verification compared all **1,982 PNG/TOML source pairs** with current inputs: zero regenerated assets and zero failures. Run b therefore passed the missing-generated-icon boundary.

Run b stopped before procedure lowering. Its last compiler progress marker was `default plan prefetch start` at cumulative 32.228 s. The repeated pin-read bound omitted framing: an eight-byte payload also requires its 32-byte checksum. The correction is recorded in `a10c007d8f`; the measured executable above predates that repair. Run c used that repair and encountered a separate duplicate payload-table open; retry d also failed.

## Run b cost attribution

| Stage | Elapsed |
|---|---:|
| Project discovery/preprocessing | 35.948 s |
| Resource archive preparation/bytecode lookup | 42.712 s |
| Declaration snapshot | 29.919 s |
| Map/resource fingerprinting | 5.108 s |
| Resource request scan | 1.814 s |
| Resource path resolution | 0.839 s |

The resource archive streamed **217,623,152 bytes**, with all **3,857 entries newly prepared**, in 42.675 s. Resource byte hashing took 4.260 s inside fingerprinting. A later archive receipt lookup took 1.336 s including input fingerprinting.

Nested preprocessing traces report ordered preprocessing 15.942 s, discovery/expansion pieces 17.413 s, and prepared/preprocess persistence 16.962 s. These overlap their parent stages and must not be added. Declaration snapshot completion was followed by skeleton identity completion at cumulative 31.233 s; modified declarations took 1.040 s.

Run b process I/O counters were 1,874,317,172 bytes read and 2,105,429,467 bytes written. These are logical process counters, not unique physical disk traffic.

## Run c and retry d

Run c executable SHA-256: `df00147fb20dae32062ab843527fb0ff028ed5e6f78a4b99ae32f4b5abd147d5`. Its build took **620.2443808 s** (10 min 20.244 s), outside measured iteration time.

The baseline failed with `Table 'immutable_payloads_v3' already opened at: crates\dm-store\src\lib.rs:404:37`. The duplicate table-open correction is `b60fd24d0f`. Retry **d** completed unsuccessfully; no successful result is implied by the repair.

Run c peak private memory was **428,621,824 bytes**, and peak working set **436,580,352 bytes**. Process counters recorded 1,845,716,268 bytes read and 2,108,745,789 bytes written. Major completed stages were discovery/preprocessing **35.766 s**, archive preparation/lookup **36.918 s**, and map/resource fingerprinting **3.974 s** (including resource hashing **2.894 s**). These failed runs differ in source fixes and filesystem state, so their elapsed differences are not a speed comparison.

## Run d final failure

Run d child-process elapsed was **2,007.4029568 s** (33 min 27.403 s). The phase failed with `trace exceeds 32MiB report bound`; this report-attachment error masks the child's exact exit status. The child baseline did not return a measurement, so there is **no valid coordinator baseline latency**, output receipt or edit-case result for d.

Process peak private memory was **2,147,414,016 bytes** (2,047.934 MiB), and peak working set **2,136,829,952 bytes** (2,037.840 MiB). The observed private peak reached approximately the configured **2 GiB process quota**, followed by exit. The raw log ends with `memory allocation of 1048592 bytes failed`. The harness does not preserve an exact child exit reason here; **a confirmed operating-system OOM termination must not be inferred**.

Logical process I/O counters recorded **30,360,197,298 bytes read** and **52,713,665,655 bytes written**. These are not unique physical disk traffic. The final trace is **156,045,076 bytes**, substantially above the 32 MiB attachment bound. A bounded streaming inspection counted **156,170 preprocessing-store transaction lines**.

| Completed stage | Elapsed |
|---|---:|
| Project discovery/preprocessing | 898.372 s |
| Prepared/preprocess persistence (nested) | 877.697 s |
| Resource archive preparation/bytecode lookup | 37.170 s |
| Map/resource fingerprinting | 3.571 s |
| Declaration snapshot | 24.377 s |

Nested persistence dominates the completed preprocessing stage; it must not be added to its parent. Compiler progress reached skeleton identity completion at cumulative **25.468 s**, then `default plan prefetch start` at **26.315 s**. No default-plan completion or procedure-lowering completion marker appeared. At that last stage marker private memory was 456.2 MiB; subsequent demand/persistence continued until the final near-quota process peak.

Earlier b/c failures had aborted optional persistence before the corrected source pin/table path completed; their approximately 36 s preparation totals do not represent successful complete cold persistence. The completed d path exposes extensive small ownership/publication transactions and later memory growth. Its incomplete output prevents an end-to-end speed comparison.

Raw d artifacts: [iteration.json](E:/dmb-bench-full-migration-20261004-d/iteration.json), [stderr trace](E:/dmb-bench-full-migration-20261004-d/retained.stderr.log).

**The migrated compiler does not yet complete a cold build at real DeepQuarry project scale under these budgets.** No successful DMB, unchanged/edit latency, median or performance improvement is claimed.

## Timing interpretation and pending results

`coordinator_seconds` includes input proof/preparation, compilation or receipt reuse, and publication. Output receipt SHA hashing occurs afterward and is separately timed. `process_seconds` also includes process startup and cleanup. Nested stage elapsed values are not a partition of total time.

The rerun must establish a successful baseline before edit latency, fresh-process cached latency, output identity checks or migration speed claims can be reported. Preserve executable/profile, worker count, cache state and storage details when comparing later measurements.
