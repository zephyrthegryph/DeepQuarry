# Human construction and relation writes

The question was how much work remains in attaching parts and equipping a human after removing transient action-plan deletion. The public calls remain `rel_set` and `rel_try_set`.

- [x] Count high-frequency calls even when their individual time is small. In `join_dispatch_cost`, profile four fresh bodies after one warm-up and then four Site Manager outfits separately. Compare `STEP_COST ... by calls` in the raw `tests.log`. `join_phase_cost` covers three synchronous Intern joins outside the procedure profiler.
- [x] Read the current value once and resolve the relation declaration once. Dispatch passes both to the owned or view writer only for a matching kind. Direct calls without a resolved declaration keep the original lookup and diagnostics. The no-change return still precedes table access, including during global initialization. The guard, type check, partner refusal, mutation, activation and disposal order are unchanged.
- [x] For a child of an atom under construction, test the field name against the validated ownership declaration list first. Retain the old field test for other stamps such as private prototype copies. Always check the actual value against the exact child before deferring publication. A second record stamped with the same owner and DNA slot must fail this check.

No extra index or native replacement is needed. RustyDream already accelerates the shared ownership table lookup. Both hosts run the same DM write logic.

The earlier profile (`bb422314-ecd9-49f7-8c7e-f8553e3aedf6`) averaged 2,472.5 named field reads per body and 2,693.5 per outfit. With just the ordinary relation dispatch change (`7739f6e8-5eba-4c7d-8ba0-fb708ce06f66`), these dropped to 2,193 and 2,515. The body still performed 234 relation writes and the outfit 190. Ownership table reads per body dropped from 639 to 454. These are DreamDaemon test-map counts. Compared across sessions, elapsed time varies with host load.

The final combined run (`ee401f88-114e-4c1e-ba95-bc3dde75e3bd`) passed all 69 cases in one world, including stale stamps, relation refusal, equip parity and construction publication. It also included the DNA and item changes. Compared with the intermediate run, each body called `state_changed` 457 times instead of 679 and `construction_owner` 199 times instead of 419. The latter took 0.5 ms inclusive per body, down from 6.5 ms. Checking the validated list trades additional cached table reads (547 per body in total) for fewer whole-atom field searches. Named field reads fell to 1,972 per body and 2,503 per outfit. The relation write counts were unchanged.

The three unprofiled Intern bodies took 72.8, 73.2 and 74.7 ms. Intern equipment took 64.9, 43.8 and 43.8 ms. Five staged Site Manager slots took 24.36 ms together, peaking at 8.46 ms. These timings include all the combined changes. They cannot isolate the contribution of relation dispatch or establish live RustyDream tick performance.
