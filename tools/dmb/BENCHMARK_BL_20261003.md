# DeepQuarry BL iteration measurements — 2026-10-03

Captured executable from commits `dea8ada2f3` and `34eb983536`; iteration executable SHA-256 `6a3b3daf42c9ed0cc42cca9edbea056eceb0795755bbd6798a6293dc23ce9016`.

Clean cache: `E:/dmb-bench-20261003-bl-cache`. Reports: `E:/dmb-bench-20261003-bl/iteration.json`. Two workers, 3072 MiB admission, CBT/CIBUILDING/CITESTING defines. Archive and Cargo completed before measurement. All three benchmark phases succeeded. No Rust or DM tests or DreamDaemon ran.

| Case | Coordinator seconds | Lowered / reused procedures |
|---|---:|---:|
| Clean initial build | 303.847956 | 68404 / 7 |
| Retained unchanged | 0.007342 | 0 / 68411 |
| Retained body edit | 33.986793 | 1 / 68410 |
| Revert body edit | 5.492893 | 0 / 68411 |
| Add variable | 109.587839 | 0 / 68411 |
| Revert variable | 7.922185 | 0 / 68411 |
| Fresh process, existing cache | 0.319997 | 0 / 68411 |
| Fresh process, body edit | 25.355634 | 1 / 68410 |

Receipt hashing adds approximately 0.20 seconds per case, measured separately. Successful benchmark compilation does not establish runtime correctness.

## Actual reuse

Body edit found one coarse selector probe, but its sidecar gate rejected it: `coarse_probe_hit=1`, `coarse_sidecar_miss=1`, `coarse_hit=0`. Therefore this measurement **does not demonstrate coarse discovery skipping**. The existing finer physical replay remained active: `prepared_hit=191`, `preflight.hits=95`, and no preflight integrity errors. The structural edit had no coarse probe hit and no prepared replay hit.

The next implementation should fix or clarify the producer/selector sidecar identity contract before claiming coarse-path improvement. Structural edits still take over a minute despite procedure lowering reuse.

## Resources

Retained phase peak private memory: 2,576,060,416 bytes (about 2457 MiB); peak working set: 2,538,655,744 bytes. Fresh-body phase peak private memory: 981,721,088 bytes (about 936 MiB). Retained process I/O counters: 33,183,673,635 bytes read and 18,919,721,789 bytes written; these are process counters, not unique physical disk traffic.

The clean initial build is faster than BH's 405.49 seconds and BI's 347.18 seconds. Body and variable edits are not near instant and this single run does not establish a stable improvement over BJ's existing-cache measurements. Nested traced stage times must not be summed as independent wall-time partitions.
