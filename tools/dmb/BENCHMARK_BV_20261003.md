# DeepQuarry BV authenticated ancestor directories — 2026-10-03

Commit `41ecc2b112`; captureSHA256 `462e7be2c21f546f7b3fc1dc77e71bd60698680525e2159e72c7a556c95690ed`. Cargo passed4m17. Focused existingBOcache baseline/addvar, two workers/3072MiB, report `E:/dmb-bench-20261003-bv/iteration.json`. Harness exit0; no tests or DreamDaemon.

Existinginitial276.805082s; addvar88.504804s; revert9.811810s; freshcached0.394203s. Initial is not clean cold; versioned proof receipts warm on first build.

Structural defaults19.152s versusBU28.487; incomingproof3.494/list3.328seconds versus6.292/6.057. Encoded hash-input215,789,302bytes versus363,941,156; ancestor bytes materialized0 versus8,582,008. Stage-local ancestor directory actual2603hits/1915misses with803,684 chargedbytes. Current semantic row/path witnesses remain independently read; only authenticated immutable ID→ordinal structure is shared. Cache drops before declaration snapshots and uses genuine live-memory accounting.

Measured defaults phase improves, but total structural iteration remains88.5seconds, comparable to BT87.46 in a single run. Projection1.309/preflight0.030/append0.049seconds are minor; groupread1.562seconds/12481calls still deserves bounded batching. Nested stage totals overlap and cannot be summed. No runtime-correctness claim follows from compile benchmark.

Efree6.79GB after completion; approved inactiveBA preserved12155files before measurement, no archive overlap.
