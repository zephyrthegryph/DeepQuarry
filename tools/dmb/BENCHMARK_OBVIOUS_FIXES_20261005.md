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
