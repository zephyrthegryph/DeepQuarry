# Obvious-fixes benchmark — 2026-10-05

## Result

Run **a failed during baseline compilation** after **2,016.3763633 seconds** (33 min 36.376 s), with exit code `0xc0000409`. No baseline measurement returned, no successful DMB was produced, and no unchanged or edit latency was measured.

The final trace reports `memory allocation of 445028 bytes failed`. Its last invocation progress mark is **56,320 of 65,002**, at 209.881 seconds within invocation preparation. The current diagnosis is excessive retained invocation state; its repair is pending. This is an allocation failure observed near the configured process memory quota, rather than a confirmed operating-system OOM classification.

| Process observation | Value |
|---|---:|
| Peak private bytes | 2,147,110,912 |
| Peak working set bytes | 2,124,505,088 |
| Logical read bytes | 77,272,794,298 |
| Logical write bytes | 86,187,314,505 |

## Measured partial improvement

| Nested stage | Previous failed run d | Obvious-fixes run a |
|---|---:|---:|
| Preprocessing preparation | 898.372 s | 427.533 s |
| Preprocessing persistence | 877.697 s | 407.019 s |

These are trace stage totals, not separate additions to process time. The reductions show a real improvement in preprocessing, but do **not** establish a completed cold build or faster edits.

Later compilation still performed many owner publications. A streaming snapshot counted 5,270 source-owner publications and 34,176 owner metadata publication fallbacks. Type defaults completed at compiler trace time 847.730 s. Declaration base capture started at 854.169 s and was stored at 1,272.781 s; persistence in that interval took about 418.6 s. Invocation preparation subsequently reached the allocation failure above.

## Code and environment

- Tested source commit: `c472dc0684`.
- Compiler SHA-256: `efa181630be6e320e2163a766878c44ad98363aa1a8158fb6b627d2e1070dede`.
- Real DeepQuarry project; native production coordinator; one worker; 2,048 MiB session/process setting; 1,024 MiB shared retained-memory setting.
- Fresh application cache, with an already warm operating-system cache. This is not a fully cold machine measurement.
- Optimized development dependency profile, not a release/LTO comparison. Generated icon inputs had previously been verified; no regeneration was required.

The subsequent direct-parent preprocessing publication patch `0a7d0621e2` and owner-cache eviction patch `19a560044b` were **not included in this benchmark**. They require a new run. The invocation-retention fix is still pending.

## Raw receipts

- [Coordinator receipt](E:/dmb-bench-obvious-fixes-20261005-a/iteration.json)
- [Full trace](E:/dmb-bench-obvious-fixes-20261005-a/retained.stderr.log)
- [Previous failed migration runs](BENCHMARK_FULL_MIGRATION_20261004.md)

No medians or completed-generation performance claims are available from this failed run.

## Run b — subsequent patches, still failed

Run b tested commit `80f5b1b9df`, including direct-parent preprocessing publication, optional owner-cache eviction, and release of cold invocation templates after publication. Compiler SHA-256: `c78f03c4e6370d76ae1714adff826d1ab70ff77db93f8ef85ff27569e6a98b3a`.

The process failed after **2,437.9223894 seconds** (40 min 37.922 s), with exit code `0xc0000409`. Its last invocation progress was **47,104 of 65,002**, at 401.392 seconds within that stage, followed by `memory allocation of 13762576 bytes failed`. No baseline measurement, successful DMB, runtime verification, or edit timing was produced.

| Run b observation | Value |
|---|---:|
| Peak private bytes | 2,144,116,736 |
| Peak working set bytes | 2,112,598,016 |
| Logical read bytes | 85,152,947,486 |
| Logical write bytes | 93,549,009,458 |
| Preprocessing preparation | 403.085 s |
| Discovery including preparation | 431.558 s |
| Preprocessing transactions | 49,928 |
| All traced transactions | 267,453 |
| Source-owner publications | 5,270 |
| Owner metadata publication fallbacks | 33,350 |

These are nested trace stages and counters, not additive timing partitions. Preprocessing transactions declined from run a's 54,061, but overall process time increased and compilation still failed. There is no measured overall improvement. Owner metadata fallback returned after initial successful admission; cache eviction alone did not resolve sustained source/memory pressure.

The subsequent checkpoint/member-accounting patch `3de171674b` and lazy persistent-map shard patch `e1fe425695` are **unbenchmarked**. A bound for retained `MetadataContext` state remains pending. No successful full-project or runtime result is established by these source fixes.

- [Run b coordinator receipt](E:/dmb-bench-obvious-fixes-20261005-b/iteration.json)
- [Run b full trace](E:/dmb-bench-obvious-fixes-20261005-b/retained.stderr.log)

## Run c — invocation preparation completed; source-bound failure

Run c tested source `d614` with compiler SHA-256 `403527cb2b0aa499cfbf746f29d07c67bb9dd54c24a0eeb7b3d9bc47c12215e6`. The baseline coordinator returned a typed **source failure**: `witness metadata exceeds bound`, after **2,134.2168904 s**. Total process time was **2,152.7237619 s**. This differs from runs a/b: the child returned a failed baseline measurement rather than terminating with an allocation-failure message.

| Run c observation | Value |
|---|---:|
| Peak private bytes | 2,058,366,976 |
| Peak working set bytes | 2,031,370,240 |
| Logical read bytes | 91,053,859,023 |
| Logical write bytes | 103,598,899,771 |
| Discovery/preprocessing | 359.049 s |
| Resource archive preparation/bytecode lookup | 37.001 s |

Invocation preparation reached completion: `invocation plans complete; wire metadata start` at compiler trace time **1,701.385 s**. The trace reports 61,924 derived invocation templates, 3,075 reused templates, and 42,609,912 resident template bytes. Initializer recipe planning started at 1,701.450 s; authored-result demand reported 65,002 rows, 61,687 requests and 8,150 page reads. The failure was traced to `initializer_pipeline.rs`: 512 body keys were requested under a 128 KiB witness metadata bound, while their framing and row overhead require about 190 KiB. A subsequent fix batches 128 keys; it has not been benchmarked. Owner-member page transport was not implicated.

There was still **no successful DMB, runtime verification, or edit timing**. Lower preprocessing time and completed invocation preparation are partial progress, not a completed migration benchmark.

- [Run c coordinator receipt](E:/dmb-bench-obvious-fixes-20261005-c/iteration.json)
- [Run c full trace](E:/dmb-bench-obvious-fixes-20261005-c/retained.stderr.log)

## Run d — cancelled duplicate cold preparation

Run d used source `32b6d5fb0a`, executable SHA-256 `e9642de457f5eec7d5ceb37870b87d2a901346c877bd21db6924b47ab9b2f4ba`, and run c's cache directory. Investigation found that the harness's new temporary manifest filename selects a different preprocessing cache family. This was therefore not a warm retry of c's preprocessing. The child was deliberately stopped during preparation; its failed receipt is not a compiler failure or a completed timing. No DMB or edit timings were produced.

The subsequent harness option `--fixture-prefix` allows explicitly recreating the same absent fixture paths and baseline bytes for a meaningful cache retry. It rejects existing files and keeps cleanup restricted to files it creates. Default unique fixture naming remains unchanged.

## Run e — deterministic cached restart, still source-failed

Run e tested source `d492` with compiler SHA-256 `0c7e7fc524ea5c29575b515937736605e912175e77f7265c93f6e2d1ffd2fa41`. It reused run c's fixture prefix `__dm_iteration_31324_1791213524811339800` and preprocessing cache family. This is a cached restart, **not a cold-run comparison** with c. Earlier attempts using new timestamped fixture names had selected different preprocessing families despite sharing the cache directory.

Compiler source edits also change `DM_EMISSION_FINGERPRINT`, which namespaces semantic and emission artifacts. Run e therefore reused compatible preprocessing/resource data but did not establish restart speed for an unchanged compiler binary. Retained unchanged/edit cases and the fresh-process phase of a completed run are needed for that measurement.

Baseline returned a typed source failure after **2,457.3536863 s**: `required immutable source read: packed receipt window or store exceeds bounds`. Total process time was **2,474.0354226 s**. Earlier in the same trace, optional declaration-base publication and string snapshot publication were rejected with `required immutable source read: typed source witness SHA`. These are separate observed errors; the trace alone does not establish a common cause.

| Run e observation | Value |
|---|---:|
| Peak private bytes | 2,100,498,432 |
| Peak working set bytes | 2,065,973,248 |
| Logical read bytes | 131,860,932,072 |
| Logical write bytes | 126,134,869,340 |
| Discovery/preprocessing | 363.950 s |
| Prepared and preprocessing persistence | 339.521 s |
| Ordered preprocessing | 21.479 s |
| Resource archive preparation/bytecode lookup | 0.281 s |
| Declaration base capture interval | 256.766 s |

The declaration-base interval is the difference between trace marks 897.284 s and 1,154.050 s; the stored mark does not negate the publication rejection above. Invocation plans completed at 1,683.519 s. The trace later reported one procedure in the procedure graph at 2,065.593 s, before the failed baseline response. Stage intervals are nested and do not sum to process time.

There was **no successful DMB, runtime verification, or edit timing**. Cached archive reuse and individual shorter stages do not establish overall speed improvement or full migration success.

- [Run e coordinator receipt](E:/dmb-bench-obvious-fixes-20261005-e/iteration.json)
- [Run e full trace](E:/dmb-bench-obvious-fixes-20261005-e/retained.stderr.log)


## Run f � cancelled during baseline lowering

Run f used source `5a304` and compiler SHA-256 `4478fe82957fc89f229131d4ec9841db9d43622ec358271e066293b9c0b3180a`. It reused c/e's exact fixture prefix and cache family. Root deliberately cancelled the process after confirming that a CodeStore physical-path mismatch caused false missing-source results and repeated arena publication at flush. The corresponding fix is pending verification; this run does not demonstrate its effect.

The retained process ran for **2,803.6856348 s** and produced **no completed measurements or DMB**. Its cancellation exit code is not a completed compiler baseline failure. A concurrent bounded Cargo build also contended with the run, so these observations are not a clean performance benchmark.

| Run f observation | Value |
|---|---:|
| Peak private bytes | 2,088,562,688 |
| Peak working set bytes | 2,064,240,640 |
| Logical read bytes | 159,092,674,875 |
| Logical write bytes | 123,446,980,981 |
| Completed preparation | 209.349 s |
| Declaration base capture interval | 167.321 s |
| Preprocessing publication paths | 5,610 |
| Preprocessing staged producer worker time | 341.998 s |
| Preprocessing persistence wall time | 204.178 s |

Preparation and declaration-base capture were shorter than e's observed 363.950 s and 256.766 s, respectively. These are observations, not causal evidence: compiler fingerprints changed, cache state differed, and the concurrent build added contention. In particular, the equivalent-read-tree change did not reduce the observed publication path count on this first new-fingerprint run; unchanged-binary repetition is still needed to measure that behavior.

Lowering passed e's first-procedure receipt-bound failure. The last aggregate progress mark was **3,074 of 65,002 procedures**, with lowering elapsed **74.761 s**, before a prolonged constant/publication path. It reported 3,074 built and zero reused procedures, 31.672 s in the broad fragment encoding timer, and 31.958 s in fragment handling. The encoding timer includes payload adoption and binding, so it is not a serializer-only CPU measurement. No runtime verification, retained edit cases, or fresh-process completed phase ran.

- [Run f coordinator receipt](E:/dmb-bench-obvious-fixes-20261005-f/iteration.json)
- [Run f full trace](E:/dmb-bench-obvious-fixes-20261005-f/retained.stderr.log)


## Run g: bounded lowering reached the memory limit

Run g used frozen source `191ad423f2`, executable SHA-256 `3814125435f3d72471406ce2913d978942a14cd83a77f94fbd4c62f2d826cf1c`, the same fixture prefix and cache directory as f, one worker, and a 2,048 MiB child private-memory limit. No Cargo build ran alongside this benchmark. Preprocessing identity was compatible; emission artifacts used a new compiler namespace. This was not a fully empty-cache cold run.

The child aborted after **2,332.0620611 s** with exit `0xc0000409` and `memory allocation of 1048576 bytes failed`. Peak private bytes were **2,147,340,288**; peak working set **2,130,362,368**. Logical reads were **158,437,727,570 bytes**, writes **115,406,421,682 bytes**. The receipt contains no completed measurements, successful DMB, edit timings, or runtime verification.

The last aggregate lowering report was **6,147 / 65,002 procedures**, 553.247 s into lowering. Fragment retention accounted for 449.510 s, reported encoding 0.995 s and flushes 124.763 s; these nested counters do not partition total time. Only 4,067 fragments had entered the optional cache. Lowering started near 1.9 GiB private memory and reached 2,044.2 MiB at the last aggregate report.

The corrected physical backing check was exercised: the trace now reported **7,298 durable staging skips** and batches of 64 raw objects, instead of treating the existing versioned database as absent. This does not establish overall speed improvement: the full build still failed.

Repeated `named producer dependency source/fanout invalid` messages were traced to range parents with more than 1,024 adopted payload children. Pending fixes route those children through bounded owning nodes and release declaration-only preparation caches before lowering. The shared packed-page cache also retains up to 64 MiB outside the existing allocation reservations; accounting that cache is pending. These repairs are not yet benchmark-verified.

- [Run g receipt](E:/dmb-bench-obvious-fixes-20261005-g/iteration.json)
- [Run g trace](E:/dmb-bench-obvious-fixes-20261005-g/retained.stderr.log)


## Run h: in progress

Run h uses frozen source `2d80e44bc1`, executable SHA-256 `c614d7f281a9d54bb75e4949bf83d2e65c672a6ffcab7411e86e3233a2c50f34`, one worker and a 2,048 MiB child limit. The executable built successfully in 9m 26s. No Cargo build runs alongside this benchmark. Later Rust source edits and commit `5b5a6f7bf1` are not included in this executable.

This is an existing-cache start with a new preprocessing/compiler fingerprint, not an empty-cache cold measurement. The new admission summary reports `current_disk=false`, 5,613 missing-index lookups, zero restored units and 5,610 published paths. Preprocessing persistence took 245.548 s; complete staged producer worker time was 406.275 s. Overall discovery/preprocessing took 270.084 s, including 16.728 s in discovery/expansion pieces. This first new-fingerprint publication does not measure same-binary cache reuse.

The compiler reached default-plan prefetch. Full compilation, output publication and edit timings are still pending. No successful DMB or performance improvement is claimed from these partial measurements.

- [Run h trace](E:/dmb-bench-obvious-fixes-20261005-h/retained.stderr.log)


### Run h lowering progress (not a completed measurement)

The compiler reached 8,195 / 65,002 procedures after 98.849 s of lowering, passing g's failed 6,147-procedure frontier. Private memory was 1,870.6 MiB at that progress mark, with peak commit 1,920.6 MiB. Body fragments reported 8,159 built and zero reused, encoding 4.853 s and flush 2.062 s. These counters are nested; the remaining procedure count and final output were not complete at the time of recording.

Preparation regressed in this run: symbolic declaration model preparation took 509.288 s; type defaults took 516.696 s (544.263 to 1,060.959 s). Compared with g's 361.931 s default interval, operations transactions rose only 4.5% (73,431 to 76,755), while average transaction duration rose from 3.745 to 5.270 ms. About 9,830 operations checkpoints reported 276.523 s, overlapping transaction time. The trace supports increased storage/checkpoint latency, not proof of its underlying host or filesystem cause.

Later unbenchmarked commits batch source/default/preprocessing ownership, coalesce bounded cache checkpoints across 32 commits, release derivation caches earlier, preserve required final-source errors and batch snapshot list adoption. These changes are excluded from run h.


### Run h final failure

The baseline child aborted after **2,665.5832345 s** with exit `0xc0000409` and `memory allocation of 1982512 bytes failed`. Peak private bytes were **2,147,434,496**, peak working set **2,132,045,824**; logical reads were **160,781,077,469 bytes**, writes **139,804,157,518 bytes**. There are no completed measurements, DMB, unchanged/edit timings or runtime results.

The last aggregate lowering report was **17,412 / 65,002**, with lowering elapsed **286.550 s**, 17,372 cached fragments built, encoding 17.482 s and flush 6.844 s. This passes g's failed frontier and improves observed lowering progress, but the full baseline remains unsuccessful. Private memory reached 2,033.4 MiB; graph residency was only 2.5 MiB plus 25.9 MiB metadata. Graph payload eviction did not stop process memory growth.

The release hook reported 72,360,981 invocation bytes and 108,010,651 owner-builder bytes released before lowering; private memory still began lowering around 1,795 MiB. Those accounting totals do not imply equal OS memory returned. A sparse lowerer component census is now committed for the next executable; the remaining escaped output/image or allocator growth has not been fully attributed.

- [Run h receipt](E:/dmb-bench-obvious-fixes-20261005-h/iteration.json)


## Run i: cancelled; five-minute overall limit

Run i used source a51653d161, SHA256 aabb708158e9ffb82e81a6cde806ef6df285cc87a5aef6b1f6e0525528d428bf, one worker and 2048 MiB, with aggregate store tracing. No Cargo build ran alongside it. It was deliberately cancelled after 1008.059664 s; this is neither a compiler failure nor a successful build. Peak private bytes: 1367478272. Logical reads: 59534136840; writes: 46816478710. No DMB or completed edit measurements.

Discovery/preprocessing: 264.190 s (h:270.084 s). Publication:176 cohorts for5610 paths, persistence235.863 s. The final process-wide aggregate reported86420 transactions,4506 checkpoints (438.078 s summed elapsed),4107 database opens. Concurrent/nested counters are not additive wall-clock stages or per-database figures.

Inspection found forced active connection retirement every250 ms, checkpoint age100 ms, and redundant producer root directory rewrites on tail appends. Contention-aware handoff and root-on-directory-change publication are pending benchmark verification. Subsequent iteration runs have a shared overall budget at most300 s, reserving child termination, diagnostics and fixture cleanup. There are still no successful cold-build or edit timings.


### Short storage isolation (not DeepQuarry compile timings)

A new publication_bench executable publishes8192 records of2048 bytes, rotating stages every1024 records, flushes durably, and has a30-second hard watchdog. Every run used a new database; no compilation/runtime/tests occur. Baseline code aa7de48d5c was copied outside the checkout with matching Cargo.lock dependency versions and matching dev package optimization settings. Sequential same-host runs are directional measurements, not statistically repeated results.

| Store/workload | Time | Transactions | Checkpoints | Connection opens |
|---|---:|---:|---:|---:|
| Previous store, singleton |15.649456 s|8200|261|52|
| Updated store, singleton |14.469004 s|8200|257|8|
| Updated store, batches32 |0.757919 s|264|18|1|

Store-only singleton improvement is7.5%; batching same rows is19.1x faster than updated singleton. This demonstrates transaction granularity overhead in this workload; it does not establish whole compiler improvement. Updated singleton checkpoint elapsed10.378747 s overlaps transaction time14.079386 s. Default-owner metadata/selector caller batching is pending build verification.


## Run j: five-minute budget verified; preprocessing blocks lowering

Source2b9f7ee155; executable SHA25605f15bf56504de690ad964bb5c0d574724458ef0a9548ada8c7a8f80eb9cc53e. Compiler example build10m02. One worker,2048 MiB child budget,300-second shared overall run budget. Child stopped at295.0125006 s, preserving diagnostics/fixture cleanup, no DMB or completed measurements. Peak private503148544 bytes; logicalreads11162632696,writes7611356453. Other unrelated Rust builds were observed onhost; this is not an isolated host comparison. Root ran no Cargo alongside the benchmark.

Discovery/expansion32.191 s; preprocessing persistence253.663 s; prepared persistence6.151 s; broad preparation persistence259.870 s. Stage times overlap. Lowering and semantic/default-stage timing were not reached, so owner metadata batching is not performance-verified here.

Admission:current_disk=true,published_paths5610,missing_index2,read_failed0,missing_blob0,unsupported_blob0,transport_rejected0,shape_rejected0,restored5612,fresh_capture5616,rebind_dirty0,child_rebindings4. All index paths restored, but all5610 were republished through fresh capture. Added counters distinguish replay gate causes before persistence; no validity check was bypassed.

Separate diagnostic stage executable source746b08b24d built in55.07 s, SHA25652214fbe10197c99b0d5f746e04cfd715d181983bbcb13b5a452a5f6ea9e8b52. It runs original deepquarry.dme preprocessing plus persistence and disk reload under one300-second hard watchdog and2048 MiB process guard. It uses FileSystem provider (no verified journal), DM_VERSION516/DM_BUILD1687, and a fresh isolated cache; its timings are NOT complete native compiler timings. Cargo check -j1 -pdm-compiler passed54.50 s for the source-plan batching and owner-inventory guard; no tests were run.


## Bounded diagnostic follow-up

The production benchmark now has one shared 300-second budget, with the child stopped at 295.013 seconds to reserve receipt and fixture cleanup. It did not complete a DMB.

The isolated real-project preprocessing probe completed initial expansion/persistence in 224.290 seconds and disk reload in 32.128 seconds (256.417 seconds combined). Initial persistence alone cost 206.708 seconds. This is a stage measurement, not a full compiler timing.

A subsequent verified-source snapshot replay completed in 34.255 seconds with zero fresh captures and zero dirty paths, versus its filesystem replay at 46.730 seconds. Both used the existing cache; host variation and snapshot setup are included. This shows the generic verified-source path can reuse the cache, but does not establish why production republished all paths.

Increasing checkpoint count from 32 to 128 reduced singleton publication checkpoints from 257 to 67, but the 8192-row run took 15.912 seconds versus 14.469 seconds previously. No total-time speedup is claimed from this single noisy measurement. True 32-row publication batching previously took 0.758 seconds; reducing transaction count remains the demonstrated lever.

Production-style root-only verification was then replayed without weakening any SHA, macro, or dependency gate. Filesystem replay took 23.828 seconds; root-only verified replay took 25.389 seconds, with two dirty paths, two fresh captures, zero source/hash/child/dependency mismatches, and 0.212 seconds persistence. Combined run was 49.217 seconds under a 150-second hard watchdog. The partial frontier hypothesis does not reproduce the production all-file republishing failure. Production root cause remains unresolved; no full successful DMB or edit timing is claimed.


## Cross-file child batching: 8207632b08

Cargo -j1 built the preprocessing benchmark successfully in 52.07 seconds. The real DeepQuarry manifest used a new cache, a 2 GiB process guard, 1024 MiB retained-account budget, and one shared 300-second watchdog. No Rust/DM tests or DreamDaemon ran. At this revision the unit writer still used its existing two internal workers.

Initial: expansion 12.564488 s, persistence 106.537836 s, total 119.510632 s; zero diagnostics, 5613 source dependencies. Disk reload: expansion 17.725299 s, persistence 5.130626 s, total 23.873051 s; two dirty paths and eight fresh captures. Combined 143.383711 s.

Compared with the earlier fresh-cache stage probe (224.289720 s total, 206.708231 s persistence), total fell 46.72% and persistence 48.46%. These are sequential single-host stage measurements with changed compiler source, not isolated repeated full-compiler benchmarks.

Trace confirms 8377 piece rows in 334 child batches and 5611 metadata rows in 176 batches during initial persistence. Combined initial/reload store transactions fell from 29096 in profile A to 18274 in profile D. Nested transaction/checkpoint sums overlap and are not wall time. Logs: obvious-fixes-preprocess-profile-d.log.

Revision 8d21852065 additionally makes the publisher honor the shared one-worker limit. Its performance is measured separately; no benefit is assumed. Production all-file recapture and full DMB/lowering performance remain unverified.

## One configured publication worker: 8d21852065

Cargo -j1 build succeeded in 33.18 s. Fresh-cache initial preprocessing: expansion 12.480408 s, persistence 101.160264 s, total 114.123830 s. Disk reload: expansion 19.808571 s, persistence 6.800157 s, total 27.240510 s. Combined 141.364368 s under the shared 300-second cap. Both had zero diagnostics and 5613 dependencies. Reload republished two paths.

Cold total is 49.12% below original stage profile A; the five-second change versus two-writer profile D is not an isolated proof of a contention improvement. The global worker limit is now actually respected. Per-file publisher calls took 26.912 s summed/nested while total persistence was 101.160 s. The difference is not a phase attribution: that counter excludes cohort flushes, ownership handoffs, eligibility, cleanup, final index publication, and earlier block/transition publication. Separate phase measurements are needed. No complete DMB timing is available.


## Production preparation and reproduced restart defect

Discovery diagnostic build succeeded in 4m38s under a 300-second build watchdog. It retains normal preprocessing/store profiles but compiles the unused dm-compiler backend with opt-level0; these are preparation diagnostics, never full DMB timings. Executable SHA256: 8FC26B367BA4AE79FC382E901F598A9EA1BC0CD618FC70B6B6EB74B8DE982FE0.

Same owned fixture prefix and cache as failed production J: initial preparation 176.6470848 s (new preprocessor fingerprint, zero restored unit entries), including 117.241 s preprocessing persistence and 45.935 s prepared snapshot persistence. Second unchanged preparation 0.1077954 s, retained_hit=true, preprocessed=false, source_files_read=0. Both zero diagnostics and equal project/expanded digests. Two passes completed in 176.9135264 s under one shared300s watchdog; all owned fixture files cleaned.

Fresh-process replay reproduced the production defect: restored5453, fresh_capture5457, dirty_paths5451, input_mismatch10948, and zero source SHA/length/child/dependency mismatches. Root stopped that redundant rewrite after collecting evidence, so no completed restart time is reported. The queued body-edit case did not run.

Definite source cause: authored FILE_DIR pushes were relative; cached receipt replay resolved the same paths against the absolute project root. directory_identity distinguishes the two representations, changing every following unit license despite equivalent search roots. Revision25679d8fbb resolves FILE_DIR roots consistently before recording effects or hashes, preserving macro definitions, search order, and strict input validation. Corrected restart/body-edit validation is pending; no full DMB/runtime parity claim.


## FILE_DIR fix verified on production discovery: 25679d8fbb

Corrected diagnostic built with Cargo -j1 in 1m56s under the shared300s build watchdog. dm-compiler and dm-compiled use diagnostic opt-level0; preprocessing/store/hash/compression keep normal prototype optimization. SHA256 EFA25B8E07C73DA2DC7E34C5E429A5090D9D90DD7D5A8F722A278FD71F9DC7D8. Do not compare full-build performance with optimized compiler binaries.

Three fresh processes used the same owned production-J fixture/cache, one worker, 2 GiB process limit, and one shared295s child deadline reserving5s for cleanup. New-fingerprint preparation: 84.3518675 s prepare, 105.8546803 s including cache open; this is not an empty whole-cache cold build. Body edit (return1 to return2): 3.6081515 s prepare, 3.7001358 s including cache open; disk_restored=true, one source read (211bytes), 5613 reused, preprocessed=false (existing incremental source splice). Fresh unchanged restart: 1.167618 s prepare, 1.2657594 s including cache open; disk_restored=true, no source reads/preprocessing. All zero diagnostics. Edited and unchanged preparations had equal emitted-source/project digests; the emitted digest changed from baseline as expected. The three cases finished below300s and cleaned every owned fixture.

Then recreated the same owned manifest/overlay bytes and clocks, the scenario that triggered the old mass rejection. Corrected production replay finished 28.9180404 s prepare / 29.0188307 s including cache open under150s. input_mismatch=0 (previously10948), dirty_paths=1 (previously5451), restored2646, fresh_capture1, source_sha_mismatch3, all length/child/dependency mismatches0. The one source recapture repairs the intentionally changed overlay, whose previous body splice did not republish its old preprocess entry. Output digests equal the previously edited preparation; diagnostics0. This verifies the input-license fix without weakening checks.

Logs: obvious-fixes-production-discovery-fixed-cold.log, -fixed-body-edit.log, -fixed-restart-unchanged.log, -fixed-recreated.log. These results cover production preparation, not procedure lowering, DMB/RSC linking, or runtime correctness. No Rust tests, DM tests, or DreamDaemon ran. Full optimized compiler and end-to-end timings remain outstanding.
