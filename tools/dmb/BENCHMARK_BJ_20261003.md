# DeepQuarry BJ iteration measurements — 2026-10-03

Frozen executable: `tools/dmb/target/bench-executables-20261003-bj/iteration_bench.exe`
SHA-256: `e7b5d0a81969ee3786784a19e76846429ad77788f8f96c2ea8ae4995d1d2f7b3`.
Raw reports: `E:/dmb-bench-20261003-bj/iteration.json` and phase measurement/log files beside it.

Native compiler prototype benchmark only: no Rust tests, DM tests, or DreamDaemon.
Two workers, 3072 MiB process admission limit, existing `E:/dmb-bench-20261003-bi-cache`.
The initial build is **not a clean cold build**: it used an existing cache but invalidated lowering identities and lowered 68,402 procedures.
All three phase reports and the final report recorded success; no runtime correctness conclusion follows.

| Case | Coordinator seconds | Lowered procedures | Reused procedures |
|---|---:|---:|---:|
| Initial build with existing disk cache | 294.605 | 68,402 | 9 |
| Unchanged retained process | 0.0082 | 0 | 68,411 |
| One procedure body edit, retained process | 31.880 | 1 | 68,410 |
| Revert body edit | 4.514 | 0 | 68,411 |
| Add variable, retained process | 91.210 | 0 | 68,411 |
| Revert added variable | 10.615 | 0 | 68,411 |
| Fresh process, existing unchanged output | 0.290 | 0 | 68,411 |
| Fresh process, one body edit | 28.691 | 1 | 68,410 |

Coordinator timings include preparation, compilation/receipt lookup, and publication.
Separate receipt hashing costs approximately 0.20–0.23 seconds in retained cases.
Nested stage timings are not additive independent work measurements.

## Exercised reuse and limits

The body edit reported 95 successful prepared physical-range replays with zero replay errors or prefix/store/content misses. Selection counters reported 190 preparation lookups; those are lookups, not 190 applied ranges. The structural edit reported zero prepared replay hits and 97 not-live preparation lookups, while reusing all lowered procedures. This separates procedure lowering reuse from physical composition reuse.

The log contains aggregate context promotion of 16 entries but no successful aggregate/subtree replay counter. This run does not demonstrate that the aggregate/subtree path ran; later source changes require another captured benchmark.

Retained-process peak private bytes: 2,597,146,624 (2477 MiB); peak working set: 2,559,422,464.
Fresh body-edit peak private bytes: 978,915,328 (934 MiB).
Retained phase process I/O counters: 33,227,664,070 bytes read and 12,187,887,953 bytes written. These are process counters, not unique physical disk bytes.
E: free space after completion was approximately 1.33 GB. No caches were deleted by the measurement agent.

## Connection-close attribution

Logged close elapsed sums can overlap other work and must not be subtracted directly from wall time.

| Case | Idle closes / elapsed sum | Ownership closes / elapsed sum | Pressure closes / elapsed sum |
|---|---:|---:|---:|
| Initial build | 692 / 7.628 s | 633 / 9.725 s | 191 / 1.642 s |
| Body edit | 73 / 1.575 s | 73 / 6.397 s | 140 / 1.491 s |
| Add variable | 374 / 6.213 s | 273 / 4.578 s | 234 / 3.280 s |
| Fresh body edit | 48 / 0.556 s | 91 / 0.787 s | 173 / 1.426 s |

100 ms idle reuse and the retained preprocessing Store handle are active, with the unchanged 250 ms ownership limit and 64 MiB aggregate redb cache cap. Last-owner closes are now a small minority. Remaining ownership expiry and cache-pressure churn are measured; removing fairness or increasing memory without a six-worktree contention result would be premature.
