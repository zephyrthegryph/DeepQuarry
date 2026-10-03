# DeepQuarry BO clean-cache measurements — 2026-10-03

Commit `ecdf1690f8`; capture SHA-256 `3cc32dc4ac51f4a79d054c53c5587e04754a97575b65c673aaf4dfdc6deda99e`. Cargo passed in 3m21s. No Rust/DM tests or DreamDaemon ran.

Fresh E: cache `E:/dmb-bench-20261003-bo-cache`, report `E:/dmb-bench-20261003-bo/iteration.json`; two workers/3072 MiB admission. All three phases successful, archives/build completed before measurement.

| Case | Coordinator seconds |
|---|---:|
| Clean initial | 328.156880 |
| Unchanged | 0.006753 |
| Body edit | 28.315239 |
| Revert body | 4.617437 |
| Add variable | 114.563242 |
| Revert variable | 9.748117 |
| Fresh process cached | 0.288846 |
| Fresh process body edit | 28.550210 |

Body lowers one procedure; structural edit lowers none. Receipt hashing adds approximately 0.20 seconds separately. This clean run confirms the quadratic descriptor-copy regression is substantially reduced versus BM's 538.199 seconds; it remains slower than BL's 303.848 seconds in a single comparison. Structural iteration remains over a minute.

Body coarse replay: 17 probe hits, 16 successful groups including bounded prefixes, one physical miss, two string allocation-bound stops, zero sidecar misses. Genuine preview cap unchanged. Fine preflight50, no integrity failures. Structural edit has no coarse group replay.

Actual structural declaration rejection reasons at24.548s: template_absent2305, incoming_semantic25, capture_plan_resources721, capture_protected_content1. Baseline: absent7589/resources722/protected73. These distinguish missing retained templates from semantic invalidation; broad proof weakening is not justified. Stable owner composition must address retained template coverage and resource capture bounds as well as the25 semantic mismatches.

Peak retained private memory 2,589,278,208 bytes (~2469 MiB), fresh-body977,494,016 (~932 MiB). Process counters retained read33,250,652,463/write18,928,291,671 bytes, not unique physical traffic. E: free4.65GB after completion; no tests establish runtime parity.
