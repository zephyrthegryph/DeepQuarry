# DeepQuarry BP measurements — 2026-10-03

Commit `fd99ffd39e`; executable SHA-256 `8eb67448b55b0fb9f55b47ec95e490a96299ab03e65786c8fe3e7772f3ad119f`. Cargo passed3m10. Existing BO cache, report `E:/dmb-bench-20261003-bp/iteration.json`; workers2/memory3072MiB. All phases succeeded; no tests or DreamDaemon.

| Case | Coordinator seconds |
|---|---:|
| Initial existing cache |274.075606|
| Unchanged |0.008939|
| Body edit |56.603629|
| Revert body |5.371821|
| Add variable |104.011188|
| Revert variable |7.495995|
| Fresh process cached |0.291816|
| Fresh process body edit |22.774507|

Durable declaration owner reload succeeds on structural edit:9716 reads/9715 hits. The added read-on-miss path also makes34200 missing probes with0hits during body defaults and materially regresses retained body time. A bounded known-missing/group-membership mechanism is needed; integrity errors must remain distinct from misses.

Initial run is not clean cold. Receipt hashing remains separate. E: space fell below1GB near completion, so future builds/benchmarks are paused pending preserving an explicitly inactive cache. No benchmark overlapped an archive and no cache was deleted. Report files remain intact.
