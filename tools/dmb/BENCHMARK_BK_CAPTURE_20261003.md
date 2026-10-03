# BK capture and interrupted storage probe — 2026-10-03

Coherent Cargo build completed successfully in 3m22s with `-j1`, sccache, and `E:/cargo-target/dmb-architecture`. No Rust tests, DM tests, or DreamDaemon ran.
Completed worker-prepared artifact changes were committed as `c02be11c26`.

Frozen executables: `tools/dmb/target/bench-executables-20261003-bk/`.
Iteration executable SHA-256: `77f85e3b3ff08c9f5de4de54e70e13a9e63c1ef76693cce02d6b27a30973e569`.

The attempted fresh-cache run used `D:/dmb-bench-20261003-bk-cache` because E: had approximately 1.3 GB free after compilation. It used two workers and a 3072 MiB admission limit.
This storage probe was stopped deliberately: 2 MiB preprocessing transactions took approximately 6.1 seconds and a 349 KiB resource query transaction took 3.1 seconds, substantially slower than earlier E: runs. Continuing would predominantly measure different storage performance and risk wasting the bounded benchmark window.

The agent stopped only the exact owned retained benchmark child after checking its executable and configuration command line. The harness then exited 1; `D:/dmb-bench-20261003-bk/iteration.json` records failure. **No complete BK compiler timing is available**, and this interruption is not classified as a compiler correctness failure.

Partial logs/cache were preserved. No caches were deleted. An E: benchmark requires space reclaimed by archiving explicitly inactive benchmark caches before another fresh-cache run.
