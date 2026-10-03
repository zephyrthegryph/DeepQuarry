# DeepQuarry BQ measurements — 2026-10-03

Commit `a70af4bdd8`; executableSHA256 `3be97117698d180c38fe4b9fb620568d114c5bf100dbb6a25c7bd289b6d54075`. Cargo passed2m16. Existing BO cache; report `E:/dmb-bench-20261003-bq/iteration.json`, workers2/admission3072MiB. All phases successful; no tests or DreamDaemon.

| Case | Coordinator seconds |
|---|---:|
| Initial existing cache |242.017706|
| Unchanged |0.007184|
| Body edit |30.300660|
| Revert body |5.429339|
| Add variable |90.996959|
| Revert variable |8.195515|
| Fresh process cached |0.322770|
| Fresh process body edit |27.740367|

Bounded missing-owner hints eliminated baseline repeated missing probes:0reads versus BP34200. Structural demand reads9715 all9715hits, preserving durable restoration after eviction. Retained body returned from BP56.604 to30.301seconds; variable improved104.011→90.997 in one run. This initial measurement uses existing cache, not clean cold. Structural declaration composition remains expensive (~28.893s defaults trace) and iteration is not near instant.

Peak retained private2,641,719,296bytes (~2519MiB); fresh-body990,097,408 (~944MiB). Process I/O counters read34,013,943,869/write12,171,874,866bytes are not physical disk traffic. Separate receipt hashing ~0.20seconds. Efree4.50GB after completion. Inactive BL cache was preserved7552files to D before build/benchmark, and did not overlap measurement. No cache contents deleted.
