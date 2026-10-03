# DeepQuarry BN measurements — 2026-10-03

Commit `03d5f48450`; executable SHA-256 `0aaf5f692d902b02aefa02f441eace560f533cdd9b3ffd109a1c33b7e208f94e`. Cargo passed in 4m00s. No Rust/DM tests or DreamDaemon.

Used existing BM cache `E:/dmb-bench-20261003-bm-cache`; report `E:/dmb-bench-20261003-bn/iteration.json`. This initial build is **not a clean cold build**. Two workers, 3072 MiB admission; all three phases passed.

| Case | Coordinator seconds |
|---|---:|
| Initial existing-cache build | 250.374749 |
| Unchanged | 0.008503 |
| Body edit | 33.775133 |
| Revert body | 5.620046 |
| Add variable | 99.387526 |
| Revert variable | 9.553532 |
| Fresh process cached | 0.299939 |
| Fresh process body edit | 25.076345 |

The quadratic lookahead bug is removed: cloning an owned remaining procedure iterator copied the entire tail every four jobs. The cursor now borrows immutable inventory, making lookahead cursor copies constant-time. BM's 538-second clean initial run is not directly comparable with this existing-cache run; a new clean measurement remains necessary.

Actual string-preview failures are the genuine allocation budget: coarse group42687 failed at child49855..50879 with 2777 appended strings and 6,521,749 newly retained bytes; group50879 failed at child54975..55999 with 7738 strings and 4,309,107 bytes before the rejected allocation. Budget remains 7,340,032 bytes. Limits were preserved and fine fallback completed.

Peak retained private memory 2,613,424,128 bytes (~2492 MiB); fresh-body 993,738,752 bytes (~948 MiB). Retained process I/O counters read31,669,982,972/write11,946,969,787 bytes (not physical disk traffic). Receipt hashing is measured separately at about 0.20 seconds per case. E: remaining space4.42GB means another fresh-cache measurement requires preserving an explicitly inactive cache to D: first.
