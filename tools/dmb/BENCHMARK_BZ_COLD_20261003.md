# DeepQuarry BZ clean and body iteration — 2026-10-03

Same coherent BZ captureSHA256 `3a5526640aed1943a69d55e1a68ef83d621190665ea1ff56c526044db2198d34`, commit `6d99f88a53`. New absent cache `E:/dmb-bench-20261003-bz-cold-cache`; report `E:/dmb-bench-20261003-bz-cold/iteration.json`. Two workers/3072MiB; allphases success; no tests or DreamDaemon.

| Case | Coordinator seconds |
|---|---:|
| Clean cold |272.551724|
| Unchanged retained |0.007191|
| Body edit retained |27.853966|
| Revert body |4.148631|
| Fresh process cached |0.314977|
| Fresh process body edit |22.543719|

Receipt hashing is separate (~0.20s). Peak retained private2,550,837,248bytes (~2433MiB), freshbody974,127,104 (~929MiB). No archive/Cargo overlapped measurement. Source agents coded separately against the fixed capture. Successful native compilation is not runtime validation.

The preceding BZ structural run took76.963seconds. Whole-pipeline attribution: discovery/preprocess4.685; compiler62.714; validation/serialization3.556; CASwrite0.298; revalidation0.652. Compiler timeline defaults18.236→snapshotselection27.450→procedureheader/fact31.812→procedureoutput48.158→overrideorder56.483→referencevalidation58.762. These are cumulative stage boundaries, not independent intervals. Major remaining targets include procedure structural output16seconds (portableprojection6.596), postdefault snapshot/binding work9.2seconds and override-order finalization6.9seconds. Faster owner defaults alone cannot remove those stages.
