# DeepQuarry BM iteration measurements — 2026-10-03

Commit `9926302738`; captured iteration executable SHA-256 `2faec17397c6c87fdc10995b8a66219c6abee59f881803824c8d6a837ba68f05`. Coherent Cargo build passed in 3m41s. No tests or DreamDaemon ran.

Fresh cache `E:/dmb-bench-20261003-bm-cache`; reports `E:/dmb-bench-20261003-bm/iteration.json`. Two workers and 3072 MiB admission. All three phases succeeded.

| Case | Coordinator seconds |
|---|---:|
| Clean initial build | 538.198504 |
| Retained unchanged | 0.008951 |
| Retained body edit | 29.955308 |
| Revert body edit | 4.506613 |
| Add variable | 119.097313 |
| Revert variable | 9.681314 |
| Fresh process, existing cache | 0.310984 |
| Fresh process, body edit | 26.484997 |

Receipt hashing adds about 0.20 seconds separately. Body lowers one procedure; variable edit lowers none. Successful compile benchmark is not runtime validation.

## Coarse composition exercised

Body edit: 17 coarse probes found, 14 coarse groups replayed; one physical miss, two string misses, zero sidecar misses. Fine replay preflight visits fell from BL's 95 to 50. This establishes actual coarse replay, unlike BL's rejected sidecar. Structural variable edits still replay no coarse groups because their binding context changes.

## Regression requiring follow-up

Clean build regressed from BL's 303.848 seconds to 538.199 seconds. Body improved from 33.987 to 29.955; variable changed from 109.588 to 119.097; fresh-body changed from 25.356 to 26.485. These are single runs, not controlled repeated significance measurements.

Cold procedure windows show the clearest early regression: first 1024 procedures took 4.466 seconds versus BL's 0.501; at 4097 procedures elapsed was 17.715 versus 3.067. The bounded double-buffer prefetch path needs investigation; this trace does not establish causation. Prior phases also slowed: output allocation began at 93.155 seconds versus 70.252. Nested phase counters cannot be added as independent durations.

Peak retained private memory 2,587,643,904 bytes (~2468 MiB); fresh-body 995,491,840 bytes (~949 MiB). Retained process I/O counters read34,310,237,048/write19,371,563,058 bytes, not unique physical disk traffic. E: free space after completion about 8.19 GB. No archive or Cargo overlapped the benchmark.
