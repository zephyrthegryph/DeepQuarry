# DeepQuarry BR structural capture attribution — 2026-10-03

Commit `edc5683556`; executableSHA256 `4a5a6972b89901ceba82b895a41da31dc678b0415e45e885d0dd5c6696715547`. Cargo passed2m04. Existing BO cache, two workers/3072MiB. Focused iteration benchmark baseline/add-var only plus harness revert/fresh-cached. No Rust/DM tests or DreamDaemon. Reports `E:/dmb-bench-20261003-br/iteration.json`.

Existing-cache initial278.183536s; addvar103.638662s; revert10.309944s; freshcached0.334363s. Harness exit0. Initial is not clean cold and no body case was repeated in this diagnostic cycle.

Structural rejection counts at27.483s: absent templates796, incoming semantic44, capture_plan_resources721, protected content1. **All721 capture_plan_resources failures are capture_member_unsupported**; member-missing/resource-missing zero. Baseline unsupported722. Therefore the next precise target is unsupported symbolic closed member-plan variants, rather than resource identity lookup or broad incoming-proof weakening.

Inactive BI cache was preserved10330files to new D archive before benchmark. No storage archive overlapped measurement; contents retained. Correctness remains unvalidated by these benchmarks.
