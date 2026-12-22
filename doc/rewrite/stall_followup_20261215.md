# Southern Cross stall follow-up Â· 15 December 2026

Worktree on framework, based on 8b66d491942. See the [original measurements](stall_audit_20261215.md). The local JSON captures are in `data/bench/reports/framework-optimized/`. All station runs used isolated worlds without players. The 40 Hz budget is 25 ms. Concurrent builds, boot work, scheduling, differences between runtimes and secondary events affect the samples. Percentiles are histogram estimates. Comparisons across runtimes do not measure a speedup.

## What the traces changed

* **Pipe publication.** A guard on active resolution alone left a gap between secondary events. That first experiment logged 28 RustyDream and 21 DreamDaemon errors. A material service could read an expired gas handle. Extending the guard over the transaction eliminated those errors in the next two runs. Consumers now retry pressure sampling until publication. The binding layer keeps the last snapshot per region and preserves every gas release. A multi-cut retains the largest connected component and the DM updater checks other ports only on machines that lost a port.
* **Valve isolation.** Deferring publication alone still produced a 470.1 ms final commit in RustyDream, and 292.8 ms in DreamDaemon. The first moved 2,961 ports into 15 regions. Multiple automatic valves then reopened, culminating in a 143.2 ms merge. A native pipeline represents a connected gas region. The leak search had treated that as proof of direct reachability through pipes alone, skipping intervening automatic shutoffs. Native searches now walk the physical links. A regression checks the distant valve first, while both valves are open.
* **Publication boundary.** Port removal still takes effect in the native graph at destruction. DM publishes live wrapper changes together. Arbitrarily yielding halfway through reassigning port owners would expose mixed generations to devices. Large real topology changes and boot binding can still cost more than a tick.
* **Logging.** In the DreamDaemon epoch run, the 907.6 ms aftermath tick included a 904.05 ms freezer step. The log line inside that step spent 868.2 ms in entry creation, 0.3 ms formatting and enqueueing, and 0.5 ms updating the ring. Another line during startup took 1,253.4 ms in formatting and enqueueing. These timings do not establish disk latency. The ring now stores seconds and fractions separately to reduce repeated timestamp prefixes, with the original string preserved on output. The writer batches up to 256 lines. Native queue and fallback timings supplement the per-entry timings.
* **Host pacing.** In the previous station trace, 15 of 17 slow DM native-frame samples had OS counters. All 15 spent at least three quarters of elapsed time off CPU, and 14 showed at least 95% machine utilization. This cannot identify the competing process. New host probes separate scheduler wake delay, log CPU and native frame CPU. Worker dispatch reports deferrals separately from completions. The explore executable used for the map trials predates these host changes. A paced session is still needed to measure their effect.
* **Measurement.** Work totals now use differences of cumulative kernel counters. The original rolling estimate remains available. The station test times every object callback and retains slow-item, lattice, adjacency and close timings. Per-object effects still execute individually. The direct transfer benchmark remains available without grids. With grids, the scheduled route uses normal launch, arrival and docking, and measures request and route time separately. Environmental fixture setup is outside the event window. The trigger reports maximum edit time and total edit cost. Use `--arg=burst=1` to run the original synchronous control. The sliced trigger is benchmark code and does not modify single-tile gameplay semantics.

## Other workloads

* **Stocking.** The existing fill job builds private nested kits, settles each container inside out, and discards unfinished stock if its destination disappears. The full run before adding meal rolls filled 443 closets and made 5,460 top-level items. The slowest step was a 51.7 ms random meal. Single meal rolls now use the declared loot table and join the same job. The focused tests check cancellation, the 54-step oxygen kit, item placement and private meal construction.
* **Inspection and UI.** Candidate filtering and bounded caches retain per-actor checks and per-key invalidation. Unchanged menu reads rebuilt 0 of 10 times for each target. In the 43-test DreamDaemon run with production checks, inspecting self took 46.11 ms cold and 0.95 ms again. Another human took 33.32 ms and 0.55 ms. An unchanged abilities push took 3.24 ms. Cold inspection still exceeds one tick. Crew monitor data and ability pushes avoid redundant work.
* **AI.** The same run measured 23.08 ms for 20 independent first passes, then 69.83 ms across five rounds. One group took 10.6 ms then 11.46 ms across five rounds. The runtime coalesces delayed requests under pressure and reuses classifications within compatible groups. Independent visibility checks stay independent.
* **Active play.** Guarding loss of an organ owner allowed all 350 metrics to complete. In the first RustyDream rerun, walking peaked at 21.88 ms, UI at 23.62 ms, and the batched menu, click and item workloads at 276.62, 181.09 and 118.64 ms. Those synthetic bursts issue multiple actions together.

## Final station samples

| Runtime and window | Tick p95 | Tick p99 | Max | Over budget |
|---|---:|---:|---:|---:|
| RustyDream scheduled Arrivals, two legs | 16.25 ms | 22.25 ms | 51.54 ms | 27 |
| RustyDream mass fire | 18.75 ms | 22.50 ms | 59.57 ms | 5 |
| RustyDream decompression | 19.75 ms | 21.00 ms | 57.85 ms | 3 |
| RustyDream station explosion | 19.50 ms | 40.50 ms | 100.35 ms | 21 |
| RustyDream 15 s aftermath | 15.25 ms | 15.75 ms | 44.63 ms | 2 |
| DreamDaemon station explosion | 19.25 ms | 40.25 ms | 100.13 ms | 20 |
| DreamDaemon 30 s aftermath | 19.25 ms | 31.00 ms | 250.05 ms | 23 |

The final RustyDream event settled in 13.77 s with nine submissions, 2,287 turfs and 3,615 objects. The pipe commit took 26.8 ms. Only 148 ports were materialized and 152 memberships changed on the retained region. DreamDaemon settled in 23.49 s with 13 submissions, 2,321 turfs and 3,806 objects. Its pipe commit took 22.2 ms. Neither run logged a runtime error. Relative to the original audit, the worst event ticks fell from 316.0 and 346.8 ms. The p95s barely changed. The timings support a reduction in isolated spikes, with no evidence for a comparable improvement in sustained throughput.

All 1,024 hotspot calls ran over 6.33 s with 1,475 ms of measured edit work, the most expensive call taking 38.65 ms. The 127 breaches ran over 1.36 s with 309 ms of edits, each at most 5.53 ms. This deliberately trades trigger latency for bounded batches. Both windows peaked in the scheduler. The two scheduled Arrivals legs reached their destinations in 19.72 and 17.54 seconds of runner time. The grid test included concurrent stock filling, which caused its longest tick. All 443 closets finished in 10,407 steps with 5,460 top-level items. The longest step now measured 46.65 ms in a fridge loose-item pass. Final placement and individual constructors remain atomic.

### Remaining limits

1. RustyDream attributed 89.98 ms of its worst event tick to the residual controller category. It cannot identify a specific operation from that counter. DreamDaemon attributed 99.1 ms to the native step. During the aftermath, appearance draining reached 39.39 ms on RustyDream and 242.99 ms on DreamDaemon.
2. Object costs remain concentrated in reinforced windows (426 ms over 416), border firedoors (238 ms over 189), scrubber pipes (183 ms over 327) and cables (182 ms over 332). These are cumulative RustyDream timings. One vending callback alone took 57.3 ms. The existing adjacency and lattice holds were retained. The lattice trace counted 73 requests coalesced out of 194.
3. The station image predates the timestamp storage change. Its DreamDaemon trace still includes a 790 ms APC log line. The new timestamp test verifies the JSON and readable text round trip, without establishing a speedup. Native timing counters and the writer changes cannot rule out further blocking on the host.
4. The bulk trigger is a sliced fixture. Real pipe publication still runs synchronously for consistency. A hard tick bound would require staging and versioning the whole reader-visible network or moving the remaining lookups behind stable port identities. There is no general guarantee that a callback will fit one tick.

### Reproduction and checks

* DreamDaemon used `bash tools/build/build.sh bench --scenario=station_explosion -DCITESTING_FULL_MAP --arg=after=30 --label=framework-events`. The RustyDream runner used the same image and bake with `bench=shuttle_landing,major_events,station_explosion&shuttle-grids=1&merchant-grid=1&bench_events=mass_fire,decompression&bench_after=15&bench_legs=2`. The two runs had different prior workloads. Local captures are `dd-events.json` and `rd-events.json`.
* Focused tests passed 49/49, including the two-valve boundary, far leak, meal, abort and timestamp cases. Verdigris core passed 227 with three ignored. The host and FFI checks passed 14 targeted tests. The changed-only analyzer also ran whole-tree lints. Ten categories failed, with no diagnostics naming changed files. No lint baselines were edited. `git diff --check` passed.

## Second pass on runtime hitches

The budget is 25 ms for the entire tick. A per-operation time below that threshold only establishes the cost of that one operation. The captures include asynchronous map stocking. Jobs, lighting, appearance, network updates and the other systems compete for the same tick.

### Attribution and changes

* **Appearance.** The 242.99 ms aftermath drain included a clean headset whose appearance build alone cost 239.96 ms. DM evaluated `item_digest_image()` before passing the false `when` argument to the overlay. That touched the icon and built a mask on a cold path. The condition now guards the computation itself. Affected items share the mask across the original number of layers. The first repeat station run (`dd-mask.json`) had no such headset stall. Its slowest individually reported draw was a 42.7 ms alarm during map setup. Other outliers moved between cache key construction and building. A quick repeat uses a warm cache and cannot by itself prove that disk I/O caused a slow draw.
* **Logging.** The original slow records paid 1,253 ms in formatting and queueing on one line and 868 ms during entry creation on another. The retained timestamp is now split into shared seconds and a short fractional part, and JSON is encoded as a single ordered object. The two earlier timings do not isolate the cost of either change. On the intermediate run, entry 2,721 paid 0.5 ms in creation, 0.5 ms in formatting and queueing and 33.2 ms maintaining the ring. The writer had completed 5,760 of 5,760 writes, with zero failures. Runtime records now reuse private slots after wrap. Records returned by `access_logs()` are excluded from reuse. Each replacement resets optional metadata and receives its own serial. Slow JSON reports separate encoding from append time.
* **Profiler.** In the intermediate DreamDaemon run, the slowest event and aftermath ticks charged 98.53 and 101.31 ms to the native step. The slow-frame trace placed the recurring spikes in the opening phase at the Windows sampling interval. The memory-region walk used to run synchronously on the DLL path. Both Windows hosts now submit coalesced requests to a worker joined by world shutdown. Health data can lag the current frame.
* **Stocking.** Of a 46.65 ms fridge step, moving 18 floor items cost 41.56 ms. Sizing took under a millisecond. Each move now gets its own job step with fresh location and eligibility checks. Closed kits adopt children incrementally while private, before final grid settlement. Excavation kits now use the same path. The enqueue timer only measures filing the work.
* **Menus.** Consecutive decisions with identical lookup roots now prepare the roots once per synchronous read. Conditions still run with their own action context. The focused DreamDaemon inspect test with production checks changed from 50.57 to 24.31 ms on self and from 34.62 to 27.27 ms on another human. Repeated reads took 1.02 and 0.67 ms. These are samples with competing background work.
* **Event publication.** A split no longer asks the relation system to remove absent leak memberships. The final relation change filters an old roster once for a uniform transfer with no watches or unlink hooks, preserving survivor order, list identity and reverse links. Mixed transfers follow the normal detach path. The damage delivery loop previously checked its budget before paying for the accumulated teardown. It now reserves time by yielding after 30 percent of a tick or six queued destroys. One callback and the destruction of its contents can still exceed the remaining budget.

* **Power reporting.** A later outlier took 1,611.7 ms in frame 2,973. The APC charged 1,605.8 ms to its logging block, but the nested world writer measured only 29.0 ms, including 28.8 ms for console output. That leaves about 1,577 ms outside the inner timer. The report now joins fields once to avoid a repeated interpolation pattern. Separate timers cover formatting, writing and the slow-log diagnostic itself. This sample cannot distinguish a string stall from a diagnostic stall or descheduling.
* **Kit placement.** The private stocking cursor now settles at most four new placements per step. A partial kit remains private until its grid is ready.
* **Vending.** A cigarette vendor spent 51 ms in a single damage callback. A malfunction took every item from a counted shelf synchronously. A larger shelf now reserves all counted units immediately and materializes one per job step at the original turf. Real deposited items, small shelves of up to three counted items and non-turf drops still release synchronously. The detached spill survives destruction of the vendor. This change follows the measurements below.

### Full station results

DreamDaemon, 13 events with a 30 second aftermath. Reproduce with `bash tools/build/build.sh bench --scenario=station_explosion -DCITESTING_FULL_MAP --arg=after=30 --label=framework-quiet`. Times in milliseconds.

| Capture and window | p95 | p99 | Max | Overruns |
| --- | ---: | ---: | ---: | ---: |
| dd-events, event | 19.25 | 40.25 | 100.13 | 20 |
| dd-quiet, event | 18.25 | 36 | 112.10 | 14 |
| dd-events, aftermath | 19.25 | 31 | 250.05 | 23 |
| dd-quiet, aftermath | 17 | 19.5 | 29.09 | 1 |

The event sequence shortened from 23.49 to 19.76 seconds. The worst event tick got longer. Its largest unassigned time fell in the master controller residual. The trace does not identify a single cause for that maximum. Other samples include 25.2 ms resolving plating, separate 16.6 and 15.2 ms teardown callbacks, a 34.9 ms native step and a 27.3 ms final resolve including a 17.9 ms pipe commit (previously 22.2 ms). The initial 11,719-port bind at boot took 1,086.4 ms. The slowest reported stocking step was 21.01 ms.

No runtime errors or 25 ms slow draw, world log, runtime log or JSON markers appeared in dd-quiet. The 2,986 runtime records had increasing unique serials, consistent ordered keys and 23-character timestamps. One clean run cannot rule out rare pauses. The latest focused inspection samples were 28.3 ms for self and 25.0 ms for another human, with repeats at or below 1.4 ms.

RustyDream intermediate comparison (`rd-finalbench.json`, before the last batching, placement and APC changes) had zero runtime errors. Idle, input, event and aftermath p95 values were 18.5, 22, 21.5 and 19.5 ms. Maxima were 39.74, 50.94, 125.61 and 38.08 ms. Some windows overlapped other checks. Ten-actor batches reached 148.27 ms for items, 188.76 ms for clicks and 183.49 ms for menus. No whole-tick guarantee follows from a mean per actor.

### Verification

60 focused gameplay and performance checks passed, followed by four focused vending tests including duplicate hits, restocking and loss of the machine during a spill. The vending change has behavioral coverage only in this report. Eleven native frame tests passed and the 32-bit FFI check passed. The changed-only analyzer still reported ten existing categories of failures. No DreamChecker run or live restart was performed.

## Attributing the remaining spikes

The `framework-ranked` DreamDaemon run retains the slow trace in the tick record even when the debug sink rate-limits its output. At world time 399.75 the 130.73 ms tick contained 116.2 ms inside the phase R stat drain. The initial action drain took 24.0 ms, marked stats took 38.8 ms and the resulting action drain took 53.4 ms. An APC supply change alone cost 11.9 ms. The explosion step used 7.5 ms and appearance used 2.96 ms. These are measurements of this reproduction. The old 112.10 ms sample lacks the evidence to identify its cause retrospectively.

The benchmark compiler enables CIBUILDING and BENCHMARK together. CIBUILDING enables UNIT_TESTS. That selected the injected 10 microsecond evaluation cost, so the 4,000 microsecond budget admitted up to 400 evaluations regardless of elapsed time. Normal production builds already timed each callback. They excluded queue handling, validation and sorting between evaluations. The revised drains start the clock before taking a batch, charge elapsed time through each completed evaluation and retain the existing ordered spill path. Deterministic tests still use their injected cost. The server health breakdown attributes the enclosing drain once under Stats and reactions. An individual callback can still run over budget.

Inspection now checks instance binding once for merged menu candidates whose signature already checked side, origin and authority. Keyed actions, near misses and blocked actors retain the full gates. The parity test compares identities, ordering, providers and rejection gates with the full resolver for five targets with and without a held light. The cost fixture also measures a read after clearing both pass-one caches. The earlier production-check samples cleared only final results.

The final explosion slice reserves a fresh pass for publishing the topology when the preceding work consumes at least 10 percent of a tick, with the completed notice cursor retained across the yield. The ranked run still spent 27.7 ms in that step, of which pipes used 16.5 ms. The following build charges sorting and writing the top 25 profile rows before deciding whether to yield. Slow per-object and per-turf messages are formatted only after reaching the timing threshold.

### Timing the simulation budget

Two full-station DreamDaemon runs used the same 13-event scenario and a 25 ms tick. The second build used elapsed time for the simulation budget. The later queue, menu and instrumentation changes below were made after that build.

| Run and window | p95 ms | p99 ms | Max ms | Overruns |
|---|---:|---:|---:|---:|
| framework-ranked event | 19 | 35 | 130.73 | 17 |
| framework-paced event | 19.5 | 29.25 | 90.06 | 22 |
| framework-ranked aftermath | 17.75 | 21.5 | 27.58 | 2 |
| framework-paced aftermath | 19.5 | 28.5 | 43.16 | 16 |

Event settlement regressed from 22.53 to 34.71 seconds. There were zero runtime errors. The second run resolved 2,250 turfs and 3,613 atoms. Its worst tick used 83.9 ms for explosions, including 44.9 ms hitting a vent scrubber followed by 34.4 ms tearing down nine objects. The six-root check happens between deliveries. One delivery can add multiple roots and the batch also marks children before teardown. A collecting scope cannot safely remain open across ticks. Added separate slow spans for machine effects, debris and deconstruction, each batch member and batch publication to distinguish these costs next time. The final step took 19.9 ms including 18.7 ms for pipe topology. The worst aftermath tick included 38.04 ms of jobs.

At boot the same 2,565 stat evaluations stayed queued through successive callback spill reports. The kernel now gives hooks up to half the lane while stats wait, avoids re-sorting a queue after a callback exhausts the budget, and resumes with the remaining time once stats clear. Spilling callbacks removes completed handles recorded by the first traversal. Test spill events count completed holders in constant time. The rate-limited diagnostic still reports the remaining backlog.

### Final focused verification

All 50 tests passed in data/test-runs/20261215T172145_8b66d49194.json. A mixed backlog now settles a stat in the first four-evaluation budget and delivers all eight hooks exactly once across drains. Fifty ticks delivering three hooks each took 17.32 ms total over 200 waiting holders and 21.33 ms over 4,000 (previously 12.4 and 56.3 ms). An intermediate run measured 15.58 and 14.18 ms. These are totals for the fixture, not whole server ticks.

A cold admission read for self took 16.92 ms and another human took 12.76 ms (prior samples 35.35 and 28.64 ms). Unchanged reads took 0.40 and 0.46 ms. Synchronous menus skip speculative global watches from unrelated draws and windows. Dependencies requested during pure evaluation bind before publication. A test uses the newscaster's actual generated wanted-issue dependency because global inference excludes test-only code. Weld availability now carries a proc condition at both declaration sites. Shared appearance caching bypasses draws with generated external lookups after the grid fixture reproduced an empty appearance for a powered grid with an unchanged numeric ID.

The callback-slot lint passed after correction. The broader changed-file run also reported ten existing failed categories. No baselines were changed. The latest changes have focused coverage only. Re-run the station scenario before drawing conclusions about whole-tick latency or recovery.

## Full station follow-up on December 15

Southern Cross, DreamDaemon 516.1687, 25 ms per tick, Central Hallway, default power, 30 s aftermath, no connected clients. Run from this checkout with `bash tools/build/build.sh bench --scenario=station_explosion -DCITESTING_FULL_MAP --arg=after=30 --label=framework-sampler-station`. For the last run set `BUILD_PRIORITY=normal`. Each row is a single observation. Settlement is the measured elapsed time through the end of the epoch, including waits between ticks. The times in the two latency columns are p95 / p99 / maximum milliseconds.

| Build | Settled in s | Tiles / atoms | Event | Overruns | Aftermath | Overruns |
|---|---:|---:|---:|---:|---:|---:|
| framework-ranked | 22.53 | 2321 / 3742 | 19 / 35 / 130.73 | 17 | 17.75 / 21.5 / 27.58 | 2 |
| framework-paced | 34.71 | 2250 / 3613 | 19.5 / 29.25 / 90.06 | 22 | 19.5 / 28.5 / 43.16 | 16 |
| framework-fair | 224.30 | 2250 / 3752 | 75.5 / 250 / 6627.6 | 768 | 24.5 / 36.25 / 368.19 | 46 |
| framework-fittings | 34.82 | 2250 / 3740 | 22.75 / 29 / 52.03 | 28 | 19.75 / 27 / 239.35 | 18 |
| framework-sampler-station | 24.46 | 2250 / 3723 | 23 / 30.25 / 42.56 | 31 | 19.75 / 24.25 / 55.87 | 11 |

The historical regression has two measurable components. Event work charged to explosions grew from 4.87 to 6.57 s despite fewer targets. At the same time it averaged 5.48 then 4.76 ms per scheduler tick (889 then 1,379 ticks). Behaviour work rose from 6.78 to 7.72 ms per tick. The benchmark had switched from the unit-test fixed charge to the production 4 ms reactive budget. The historical numbers cannot isolate that change from host load and different event outcomes. The attribution tables include startup. Only the subsystem window deltas and slow records within the window should be used for event attribution.

The fair run had intense host contention. Windows process samples taken roughly every 100 ms gave 62.72 CPU seconds over 224.30 s, with as little as 1 CPU second over a 30 s interval. Priority changed from below normal to normal late in the event. The 6.63 s tick included 5.03 s inside the change drain. Those are elapsed spans and include waiting for CPU. Fittings ran at normal priority during the event with 24.64 CPU seconds over 34.82 s. Avoid interpreting the difference as a code speedup.

The paced scrubber hit constructed eight full machines to discover connection masks and destroyed them with the actual target. Fittings computes masks from type defaults and direction. The regression fixture compares 11 families in eight directions to their real init_dir. Pipe reconciliation distinguishes retained members and additions in one pass. A yielded commit can no longer retry in the same tick. Only unused time after normal lanes can fund additional carry work. No blast radius, damage, simulation interval or target caps changed.

Fittings spent 7.37 s in 1,808 slices including 218 ms of teardown. Pipe commit took 4.4 ms. Its worst hit was a 41.8 ms rat hit containing a death and five decal creations. The reactive queue still had 25,258 holders in its last spill report. The 239 ms aftermath tick included 215 ms around the native call. Rust reported 29.7 ms of slow phases since the previous report. This counter is aggregated, so subtraction cannot assign the rest to one function. The BYOND build still made synchronous OS queries after closing the timer. Both Windows hosts now use the world-owned worker for machine and address-space samples. Busy samples are skipped and the worker is joined before unload. Device staging reads rows and write stamps together. The last build also avoids detaching an already exhausted reaction batch, removes redundant forensic initialization and profiles death, decal creation and setup.

Sampler-station used about 20.58 process CPU seconds during the event and settled all 13 submissions without runtime errors. There were 1,681 slices taking 6.71 s including 223 ms of teardown. The last spill message listed four holders. A 23.9 ms rat delivery was part of a 26.6 ms step. The worst event tick charged 30.9 ms to explosions and 8.5 ms to engine work. The pipe commit alone cost 23.4 ms. The worst aftermath tick had a 44 ms human bake completion and 9.64 ms of lighting. The event improved on the paced maximum, while its p95 and overrun count rose. The 25 ms target remains open.

## Final repeat with per-world sprite output

The async tests previously advanced the simulated clock without polling the external worker. The test now drives the I/O lane, and a new regression exercises all four monkey leg direction splits recorded in the previous run. The station can clear tmp/ while another world has outstanding bakes, so the masks and results now use SPRITESHEET_DIR. This removes a race. The earlier log doesn't establish which operation removed or failed to create those particular files. No human bake failure or IO_SLOW line appeared in the final repeat.

Run `20261215T190858_8b66d49194_framework-station-final.json` at normal priority settled 13 submissions, 2,274 tiles and 3,672 atoms in 36.15 s with zero runtime errors. Event p95 / p99 / max were 25.75 / 38.75 / 108.05 ms with 87 overruns. Aftermath values were 20.50 / 26.50 / 74.08 ms with 17 overruns. About 27.61 CPU seconds were sampled during the event. The station spent 10.27 s across 2,307 explosion slices. The slowest event tick spent 92.3 ms on one rat, including 67.1 ms disintegrating it. Constructing individual decals took up to 10.7 ms and the flash overlay teardown cost 4.5 ms. A separate pipe commit spent 38 ms reconciling 152 membership changes in DM and 0.2 ms committing the Rust graph. A single scan_room callback took 58.7 ms in the worst aftermath tick. During startup, one freezer box settlement took 161.83 ms.

The latest run did not reproduce the faster settlement of the previous build. Across both runs the burst work of a single death, relation updates in a large pipe transition and a room scan can exceed remaining tick time. A scheduler deadline between callbacks cannot interrupt one of these operations. A change to fragment publication or pipe membership must preserve the order of same-tick world observations, including hit targets, heat and gas conservation. Do not count a run as passing by changing the tick length, sampling fewer targets or ending the event before deferred work drains.

Checks passed for 55 focused DM cases, five sprite cases, 67 Rust library tests and the separate release device benchmark. The changed-file lint remains red in the same ten categories. No baseline changes were made.

## RustyDream-only follow-up on framework

Use RustyDream for all new world runs, including declaration generation and focused tests. The build entry point `bash tools/build/build.sh rustydream-bench-image -DCITESTING_FULL_MAP` only compiles the benchmark image. For tests use `bash tools/build/build.sh prewarm --prewarm-variant=test`. Neither target launches a world. Run the matching .dmb and .rsc with RustyDream explore in an isolated directory containing verdigris.dll, config, data/map_template_bounds.json and links to the checkout assets (including strings and maps). Set BWORLD_RSC to the absolute resource path. First run BWORLD_PARAMS=declare-bake=tables with an empty tables directory. Check the generated index, records, sigs and runner census. Then run with declare-tables=tables. Check for CUT and runtime errors even after a successful exit. Missing strings caused invalid vending and name tables on an excluded attempt.

Full run parameters were `bench=idle,input,station_explosion,active_play&shuttle-grids=1&merchant-grid=1&bench_events=mass_fire,decompression&bench_seconds=8&bench_after=15&bench_legs=2&bench_walkers=10&bench_steps=15&declare-tables=tables&config-directory=config/example`. This used the existing lane explore executable, offline, on a 256 × 256 × 6 Southern Cross world at 40 Hz. Local captures are under data/bench/reports/framework-optimized. The runner was held constant for the comparison. It predates the unbuilt Rust host edits in this checkout.

| RustyDream metric | rd-finalbench | rd-verified4 |
|---|---:|---:|
| Explosion submissions | 9 | 9 |
| Resolved turfs / atoms | 2287 / 3594 | 2287 / 3626 |
| Settlement including all yields | 37.79 s | 23.59 s |
| Explosion p95 | 21.50 ms | 25.00 ms |
| Explosion p99 | 37.50 ms | 33.75 ms |
| Explosion max | 125.61 ms | 41.65 ms |
| Pipenet phase | 44.1 ms | 28.5 ms |

This is a comparison of two whole builds. The older result precedes several other optimizations. Different PC load and event targets prevent attributing the difference to one change. In particular rd-event4 (isolated station explosion, 30 s aftermath, prior grid and port revision) took 47.37 s to settle. Its 25 slow-frame OS samples had a median machine load of 99.84%. Accumulated native slow-frame counters showed 1433.9 ms off CPU in 1543.3 ms. This does not measure DM processor time. The final combined run had only four slow-frame OS samples. No tick rates, hit counts, timer intervals or benchmark input cadences were relaxed.

* **Rat.** The historical 92.3 ms hit was from a different host. 67.1 ms was disintegration, including five constructors, heat, blood records and streak setup. A 4.5 ms flash teardown was also visible. Nested intervals overlap. Unowned simple NPCs skip the screen work, keeping status effects. Checked delivery finishes the five generic fragments in order before taking the next target, testing the existing slice limits between them. The pieces can appear across slices. The streak delay accounts for elapsed simulation time. Death stays synchronous. The final trace contains a rat hit, but the 40-line slow-item cap prevents inferring its exact duration.
* **Closets.** Empty standard boxes and portable freezers now construct directly in the closet. Grid fitting skips mathematically impossible heights and reuses the chosen footprint. No freezer appeared in the final slow-step log. All 443 closets and 5460 items completed. Worst startup step was a random medical pill bottle at 74.94 ms.
* **Alarms.** Use one hazard classification per sample, the area's existing lighting roster and one channel lookup per command. Separate spans cover measurement, area publication, mode changes, contracts and sound. The final aftermath maximum included a 40.6 ms APC timer. There is no exact new maximum across all air alarm calls.
* **Pipes.** Port resolution is shared between transitions in a commit. Fixed pipes skip sibling searches. Bulk transfers share the source reverse index while retaining the full path for shared rows and derived links. The final 28.1 ms topology commit included 15.1 ms creating regions and 12.5 ms updating existing regions, with 0.1 ms in the native graph. Membership remains synchronous.
* **Remaining limits.** Explosion and aftermath exceeded 25 ms on 62 and 6 ticks. Idle, input, walking and aftermath p95/max in ms were 19.25/35.52, 23.50/46.78, 22.25/22.46 and 18.50/47.54. Active-play items and clicks peaked at 129.69 and 183.28 ms. Both peaks were the benchmark's synchronous work before kernel dispatch. They are batched workloads, not single player input latency.
* **Bake.** Classify the /list type path before attempting collection iteration. This removed two uncaught encoder errors in schema records. The RustyDream declaration builder still reports 52 caught null-receiver attempts during table discovery for doors and floors. The measured full station run reported zero runtime errors.

Final checks ran in RustyDream with the standard test configuration. All 99 focused tests passed, with zero runtime errors and clean shutdown. The earlier example-config run passed its 76 assertions but flagged two whitelist warnings. Changed-file analysis still fails the same ten pre-existing lint categories, with no new DM diagnostics after normalizing line numbers. Git diff whitespace checks passed.

## RustyDream release build and full station runs, 15 December

Built the server, station and explore executables with Cargo release on E:. The station benchmarks used release/examples/explore.exe for both declaration baking and execution. The two stages are separate. The final bake had 52 caught exceptions during declaration discovery. The timed station had zero runtime errors, wrote the result markers and exited normally. The live server was left alone.

The 256 × 256 × 6 Southern Cross run kept 40 Hz, the same workloads, two walking legs, ten walkers, 15 steps, 8 s measurement and 15 s aftermath. Raw reports are in data/bench/reports/framework-optimized/rd-full{5,7,8}.json. The rounds have different event targets and host load. These timings compare whole builds and cannot isolate the effect of one change.

| Full run | Rust replacements | Settle (s) | Pipe commit (ms) | Explosion p95 / max (ms) | Overruns | Held item on mob mean (ms) |
|---|---:|---:|---:|---:|---:|---:|
| full5 | 81 | 29.69 | 44.0 | 27.75 / 170.81 | 120 | 24.71 |
| full7 | 81 | 22.73 | 24.8 | 26.75 / 60.31 | 82 | 13.28 |
| full8 | 85 | 19.47 | 22.6 | 23.75 / 65.40 | 46 | 10.24 |

### Changes and evidence

* Restored the standalone server build by supplying the plain ECS sprite defaults for layers and pixel hit testing. All three release executables use mimalloc on Windows. The explore wrapper still counts allocations.
* The small-map active play profile recorded 8,096 ensure calls during the 100 clicks. Preparation accounted for about 37% of sampled click work. The synchronous candidate walk now retains the last prepared holder only until the walk ends. Pending ops, scoped reads and menu dependency recording still prepare normally.
* Scalar list operations avoid temporary vectors. Union filters against the original list before inserting any RHS values. Bulk subtraction matches duplicate occurrences in order, releases references in RHS order and compacts keys and values together. Pipe splits use this for unambiguous reverse rows. Derived and shared rows retain their unlink path.
* A random pill bottle now uses the staged kit loader. A closed queued closet sizes its grid with its loose items before deciding final placements. Stock still enters its ledger. The final run filled all 443 closets with 5,460 items in 11,418 steps and 20.75 s aggregate work. One syringe step still took 64.21 ms.
* Benchmark builds include tests but use production CACHED_KEY reads. Check the production hash for the three affected reader bodies while checking their covered helpers against the test image. Restored the change queue's indexed prefix contract so Rust can consume that prefix without building a second DM list. The final station ran 3,542 queue carries, 19,029 slot lookups and 35,959 lifecycle lookups with no DM fallbacks in those paths. Of 498,825 appearance key calls, 11,967 used DM.
* Release tests passed 54 VM and 20 game-fast tests, with two ignored timing probes. All 108 focused RustyDream tests passed with zero runtime errors. Changed-file lint still fails ten pre-existing categories with no new DM diagnostics compared to rdverified4 after normalizing line numbers.

### Open 25 ms gate

Nine explosions touched 2,287 turfs and 3,641 atoms. One logged rat severity-3 hit took 17.3 ms. The worst explosion tick included 55.2 ms in explosion_step and 8.5 ms in deadlines. Three aftermath ticks exceeded budget. A timer took 29.7 ms. A breach tick spent 48.9 ms in appearance draining. Earlier runs were sensitive to scheduling, including 163.3 ms off CPU during full5's longest aftermath tick. Full8 had no native slow-frame samples. Host contention alone cannot account for the synchronous action costs.

| Window | p95 ms | Max ms |
|---|---:|---:|
| Idle | 18.50 | 40.67 |
| Input | 17.00 | 32.33 |
| Explosion | 23.75 | 65.40 |
| Aftermath | 16.50 | 31.81 |
| Walking | 22.00 | 22.00 |
| Items | 125.75 | 125.76 |
| UI | 21.75 | 24.54 |
| Melee | 102.00 | 102.23 |
| Clicks | 105.00 | 105.07 |
| Menu | 57.50 | 57.60 |
| Doors | 16.00 | 41.03 |
| Breach | 15.50 | 55.65 |

Items, melee, clicks and menus consumed 125.5, 102.1, 104.9 and 57.4 ms respectively before kernel dispatch on their worst ticks. The item burst performs ten pickups, twenty toggles and ten drops. The measured means of 1.63, 1.47 and 1.12 ms already total about 56.8 ms per burst before incidental work. Even an instantaneous scheduler would miss the target. Keep the synchronous bursts in the regression suite.

## Synchronous gameplay follow-up, RustyDream release runs 9–11

The four scenarios still run on Southern Cross at 40 Hz, with ten walkers, 15 steps and two legs. No change to tick length, action counts, kernel budgets or simulation cadence. Machine load varied, so the columns are repeat measurements, not isolated speedups. The separate instrumented run reached its 600 second limit after six profile windows and is excluded from elapsed time comparisons.

* Reuse prepared holder dependencies only after a complete invariant pass. Scope changes, pending ops and menu consumers retain their normal bindings. Avoid redundant provider ranking and reach calls. Construct shared condition keys only for shareable conditions.
* Dispatch a test and its following conditional branch together, retaining backward branch accounting. Iteration, length and membership can run directly against the existing VM primitives.
* Use the action pool's compiled reset hook on the exact op type. Keep independent subtype reset plans. Check the released values against the original reset plan. Skip empty dependency batches.
* A profile recorded 45,941 GetStep invocations over the click window, which included 41 view queries. The recipient loop scanned the global listener registry and resolved nested locations for every message. RustyDream now executes that loop on the current view using the same host GetStep primitive. No cross-message position cache. The global registry scan remains linear. Ghost policy and delivery stay in DM. Run 11 recorded 505 native calls and no fallback.

| Peak in ms | 8 | 9 | 10 | 11 | 11 p95 |
|---|---:|---:|---:|---:|---:|
| Idle | 40.67 | 53.33 | 32.69 | 25.46 | 16.50 |
| Input | 32.33 | 32.66 | 32.03 | 26.16 | 15.50 |
| Explosion | 65.40 | 75.02 | 44.28 | 37.86 | 21.00 |
| Aftermath | 31.81 | 27.75 | 28.46 | 26.59 | 15.25 |
| Walking | 22.00 | 30.84 | 31.36 | 34.62 | 34.50 |
| Items | 125.76 | 77.54 | 114.78 | 97.40 | 97.25 |
| UI | 24.54 | 41.59 | 28.61 | 37.29 | 24.50 |
| Melee | 102.23 | 53.89 | 95.83 | 66.56 | 66.50 |
| Clicks | 105.07 | 75.54 | 99.54 | 74.12 | 74.00 |
| Menu | 57.60 | 58.11 | 57.74 | 49.12 | 49.00 |
| Doors | 41.03 | 40.65 | 92.58 | 85.28 | 15.75 |
| Breach | 55.65 | 114.09 | 52.92 | 44.82 | 15.25 |

Run 11 filled 443 closets with 5,460 items, maximum step 17.04 ms. Nine explosions covered 2,287 turfs and 3,624 atoms. Settlement took 11.43 s with 11 overruns. Pipe closure took 16.4 ms. All 200 toggles took effect. Pickup, toggle and drop averaged 1.359, 0.941 and 0.917 ms. Even these means add up to 41.58 ms for ten full sequences. The 97.4 ms item peak included 97.25 ms before kernel dispatch. The 85.28 ms door peak had 85.11 ms before dispatch. Cold menus still cost 8.227 ms each, warm reads 0.461 ms. None of the twelve peaks met 25 ms.

Run 11 release validation passed 74 Rust tests with two ignored and 115 focused DM tests with one intentional caught use-after-release trap. Full benchmark had zero runtime errors. Changed-file lints still report ten categories already present, with no newly identified DM diagnostic. Raw results are under data/bench/reports/framework-optimized/rd-full{9,10,11}.json.

## Repeat measurements, runs 12 and 13

The attribution walk made around 6,400 calls to consider() per profile window. It now checks the current cutoff before ranking a candidate, retaining earlier rows on ties and still folding every draw. The 123 focused tests passed, including the walk tests and the intentional poison trap. The same release executable and unchanged benchmark workload completed twice with 86 replacements and zero runtime errors.

Run 12 overlapped disk cleanup. Four logged native slow frames had 91.7 ms off CPU in 123 ms. The item burst peaked at 139.59 ms. Explosion settlement took 19.26 seconds with 47 overruns. Run 13 started after cleanup finished. The two sampled slow native frames still spent 43.2 of 74.4 ms off CPU. Median sampled host utilization was 95.9% across those two frames only. These are not samples of every gameplay tick. No timing result isolates the attribution change.

| Run 13 | p95 ms | peak ms |
|---|---:|---:|
| Idle | 16.75 | 40.48 |
| Input | 17.75 | 31.34 |
| Explosion | 26.25 | 101.64 |
| Aftermath | 17.00 | 36.60 |
| Walking | 34.50 | 34.65 |
| Items | 112.75 | 112.86 |
| UI | 23.25 | 39.92 |
| Melee | 103.75 | 103.85 |
| Clicks | 130.25 | 130.47 |
| Menu | 76.50 | 76.68 |
| Doors | 18.75 | 75.50 |
| Breach | 16.50 | 43.02 |

All 200 toggles completed. The average item sequence took 5.33 ms, or 53.3 ms per ten even before other work. All 497 calls to the recipient routine ran natively. Explosion settlement took 20.87 seconds, 62 overruns. Its worst tick included 96.4 ms in explosion_step, including fire alarm debris and deconstruction (36.6 ms), teardown (32 ms) and destruction effects (10.9 ms). The 25 ms target remains open. Raw results are in data/bench/reports/framework-optimized/rd-full12.json and rd-full13.json.

## Run 14 — work between yields

A grant change now invalidates the checked active set before callbacks. Subsequent clicks reuse that set until the next change. A matching grant sequence still reuses its dispatch tables. The focused test image passed 124 tests. The same Southern Cross workload peaked at 115.45 ms for items and 99.59 ms for clicks.

The headless VM slice trace at a 2 ms threshold showed a 115.21 ms first item batch and approximately 43.4 ms of thread CPU per subsequent batch. The first melee slice lasted 91.4 ms, while the next five averaged about 6.25 ms CPU. A slice spans everything between yields, including setup. The 10 crew construction slices averaged 97.36 ms elapsed and 95.31 ms thread CPU. CPU samples advance in 15.625 ms increments here. The engine examined 242,187,027 retained references in 28,045,005 reclamation passes over the whole run, including startup. These counts measure opportunities to skip work, not time saved.

## Run 15 — lifetime checks

Each kept reference has a depth at which the owning frame can change it. While deeper frames run, the collector skips the retained list if all its entries are still held. Replacing a named root, materializing a call, or changing fibers invalidates this assumption. The zero table and destruction order are unchanged. The unit suites and VM and host reference comparisons passed. Full station runtime errors were zero.

Retained entries checked fell to 133,717,562 over 28,472,035 passes (4.70 per pass, down from 8.64). Peak item, melee and click ticks were 84.97, 56.63 and 55.88 ms. Crew creation and mind initialization averaged 73.73 ms. Explosion settlement took 14.12 s with 16 overruns. Host scheduling varied across runs, so the timing differences cannot be attributed solely to the reduction in scans.

## Runs 16, 18 and 19 — hot paths and variability

The runtime now walks saved registers in depth order once per descending root scan. A single-candidate search can stop once a named reference is found in the current frame. A test compares the walk with random access across holes in the register stack. Action tables reuse the shared type rows whenever no active grant contributes to that input shape. Rows containing an activation stay private. Run 16 included these changes. Runs 18 and 19 also use stable upper-bound insertion for dispatch ranking, compare binding specificity without a per-group lookup list, share read-only default intent lists and remove duplicate gesture and intent checks already made by op_shape_drops. Build 17 was superseded after a lint diagnostic on the local constants.

Release checks passed 75 Rust unit tests with two ignored, three VM and host reference tests and 124 focused gameplay tests. The latter includes an intentional caught use-after-release fault. The changed-file lint still reports existing failures. Comparing normalized DM diagnostics with the earlier reference log found no additions. All three station runs installed 86 replacements without refusals, completed 200 flashlight switches each and recorded zero runtime errors.

| 40 Hz Southern Cross | Run 16 peak ms | Run 18 peak ms | Run 19 peak ms |
|---|---:|---:|---:|
| Idle | 46.43 | 45.01 | 62.58 |
| Input | 29.75 | 76.13 | 34.58 |
| Explosion | 36.49 | 52.53 | 42.14 |
| Aftermath | 25.89 | 33.49 | 63.76 |
| Walk | 25.70 | 28.45 | 25.08 |
| Items | 70.34 | 146.29 | 199.50 |
| UI | 29.02 | 23.91 | 119.03 |
| Melee | 55.71 | 66.04 | 96.95 |
| Clicks | 68.45 | 105.71 | 56.53 |
| Menus | 43.00 | 54.72 | 59.84 |
| Doors | 34.10 | 123.78 | 58.37 |
| Breach | 34.65 | 56.68 | 72.35 |

The identical last two builds settled the explosion in 20.25 and 17.12 seconds with 38 and 34 overruns. No action counts, clock rates, scheduler budgets or simulation cadences changed. The kernel logged its existing load shedding during run 19. These results do not establish a net wall-time speedup. In run 19 the sixth item batch at tick 1893.75 used 46.875 ms thread CPU over 195.144 ms elapsed. The UI slice at 1933 lasted 118.553 ms without a reported thread CPU increment. Off-CPU time includes both waiting and descheduling. The clock alone cannot distinguish them. In run 18 the first item batch used 125 ms CPU in 145.984 ms elapsed. That excess is largely synchronous work.

The target remains open. Run 19 averaged 110.94 ms thread CPU per crew construction plus mind setup, 55.56 ms per subsequent ten-person item batch, 46.88 ms per subsequent five-pair click batch and 31.25 ms per subsequent menu batch. Each estimate aggregates coarse CPU samples. The JSON files in data/bench/reports/framework-optimized/rd-full{16,18,19}.json give whole ticks. The corresponding E:/workspace/rd-full*/run.err logs give VM slice boundaries. The active_play program counters in these images are 77 for crew, 727 for items, 1497 for melee, 1956 for clicks and 2152 for menus. A fresh build can change those offsets.

## Windows scheduling check and synchronous work (run 20)

Same full Southern Cross workload at 40 Hz. RustyDream now shares the open append handles between DM file output and text2file. Writes stay synchronous and visible to reads. The optional VM slice log contains the thread ID and Unix end time so runtime/tools/report_game_thread.py can join the Windows snapshots in threads.csv. No process priority, clock or workload changes.

Of 311 samples within the 69 active_play slices over 25 ms, 307 were running, one ready, two in an Executive wait, one unknown. Crew plus mind averaged 79.63 ms elapsed and 79.69 ms CPU. This run does not reproduce the large off-CPU gap in run 19's item loop. There were true waits elsewhere. At world time 116.25 the kernel took 120.54 ms elapsed, 31.25 ms CPU, with five Executive waits and three running samples. An Executive wait does not identify a resource. GetThreadTimes advances in coarse steps, and the sampler can miss short stalls. Neither the scheduler nor logging alone explains these results.

The worst idle tick spent 37.8 ms on timers. Vent and scrubber reports accounted for 1,131 ms across 889 callbacks on the two busiest paths. An area received the same status directly and via listening alarms, each time creating a new owned reading. The follow-up changes reuse each tag's current reading, still replacing the fields and timestamp on every report. A separate VM change keeps ordinary associative and keyed-list access in the fast path, preserving live vars, overloads and bounds errors.

## Release experiments and wait attribution (runs 22–25)

* Run 22 used a release AOT build selected by sampled self time. 659 generated bodies installed on 679 procedures with no stale entries. There were 65.7 million generated frame entries and 12.37 million interpreter-to-generated call transitions. Total elapsed time was 492.17 s, with an uncaught relation error. The temporary diagnostic object now returns a detached list instead of adding a relation after its parent consumes it. The non-AOT release remains the default. These were separate machine-load windows, so the result does not isolate the cost of the transitions.
* Run 23 showed a 192.1 ms UI tick. The 16.4 ms VM slice at 1577.75 was followed by a 176.0 ms gap with seven Executive wait samples. The new --gaps report includes scheduler work and unrecorded short slices. The benchmark now sends slice diagnostics through the same bounded writer as the interactive host. Run 24 had no gap above 50 ms. This timing is consistent with pipe backpressure but cannot identify the resource by itself.
* Run 24 had seven LOG_WORLD_SLOW warnings. One closet step spent 41 ms echoing to world.log and 0.2 ms writing to the runtime log. The stdout mirror now runs on the same worker, separate from stderr, preserving line order within each stream. The world log applies backpressure on a full channel. Trace-only lines retain the existing drop notification. Run 25 recorded 3,766 stdout world-log lines, zero LOG_WORLD_SLOW warnings, zero trace skip notices, and zero runtime errors. It finished in 376.42 s. The 68 slow active_play slices had 275 Running and two Ready samples. Only aggregate CPU times are meaningful.

| Peak whole tick, ms | Run 23 | Run 24 | Run 25 |
|---|---:|---:|---:|
|Idle|88.50|77.29|77.82|
|Input|40.97|45.24|48.53|
|Explosion|37.89|42.14|54.20|
|Aftermath|31.86|26.81|28.24|
|Walk|53.03|27.77|17.97|
|Items|144.56|100.09|90.30|
|UI|192.10|59.28|36.42|
|Melee|94.71|70.79|74.44|
|Clicks|104.65|65.04|40.22|
|Menus|68.16|51.42|49.40|
|Doors|54.66|54.51|40.55|
|Breach|37.08|64.93|44.21|

Run 25 settled the explosion in 19.23 s with 39 explosion overruns. Idle's worst tick included 63.7 ms in benchmark_mark_second. The thread recorded 15.625 ms CPU in that kernel slice. The exact wait cause is unresolved. Crew and mind creation averaged 91.57 ms wall and 87.5 ms CPU. The ten-person item, click and cold menu batches averaged 43.35, 34.00 and 43.76 ms elapsed. Crew teardown averaged 128.02 ms. These are distinct from the whole-tick maxima above. The 25 ms goal is open. No action counts or clock settings were reduced.

Release tests passed for the runtime and conformance suites. 125 of 126 focused gameplay tests passed, including air_alarm_receives_matching_status and the detached_result case. The pre-existing interim_projectile_fire_cleanup assertion at line 15 expects a refused item to survive, but the parent calls spent on refusal. This test failed before reaching the new test code, so the latter now runs independently.

## Framework pass 26–27

Run 26 isolated crew creation and cleanup with two additional optional Profile windows. These stack shares come from the small map and overlap down the call tree. Of sampled creation time, 71% included build_organ_tree and 51% included setup_run_hooks. Of the setup samples, 45.3% included place_in_body. Of teardown samples, 69% included lifecycle_resolve_slot_entry. Nested releases can have multiple ancestors of the same name. The counter counts each named ancestor at most once per stack.

| Area | Change | Remaining work on the calling thread |
|---|---|---|
| Logging | Independent bounded console and diagnostic drains. Diagnostic overflow is counted. | World capture, digest and lossless console backpressure. No ordering guarantee between streams. |
| VM | Index decoded procedures by ID and reuse the active stack for shallow interpreted callbacks with enough headroom. | Decode on first use, deeper fibers, native and suspended continuations. |
| Construction and release | Walk a stable limb snapshot, retry unresolved children only, reuse the type plan and current ownership field reads. | Live child setup, placement, adoption, and recursive release hooks. |
| Inventory | Publish state together for transfers between open ledgers. Recheck location after exit hooks, clear pending flags after aborted moves. | Admission and slot callbacks still run synchronously. This is publication batching, with no rollback of arbitrary hook effects. |
| Actions | Record the shareable condition prefix in the compiled plan, skip absent groups and avoid rewalking simple procedure leaves. | Evaluate contextual conditions and collect dependencies at runtime. |
| Simulation | Advance a FIFO cursor through pending blast fragments and clear consumed references. | Preserve every fragment, callback and existing time budget. |

RustyDream release checks passed (264 tests, 24 ignored, plus three conformance tests). The focused run passed 149 of 150 tests. The outstanding assertion is the same interim_projectile_fire_cleanup case as run 25. Both caught exceptions are deliberate fixtures (pool lifetime and ledger abort). The changed-file analyzer still reports the existing ten failing categories. The diagnostic comparison found no additional file diagnostics before the final compile correction.

### Full station comparison

Same RustyDream release image and 40 Hz configuration for both runs, ten walkers, 15 steps, both grids, mass fire and decompression. Zero runtime errors in each, 86 replacements installed with none stale. Values in ms unless noted.

| Measurement | Previous 25 | 27 | Repeat 28 |
|---|---:|---:|---:|
| Idle max |77.82|65.90|34.43|
| Input max |48.53|37.38|42.87|
| Explosion max |54.20|59.58|56.21|
| Aftermath max |28.24|26.18|42.86|
| Walk max |17.97|61.49|130.01|
| Items max |90.30|143.71|120.96|
| UI max |36.42|338.27|71.40|
| Melee max |74.44|102.55|174.41|
| Clicks max |40.22|102.73|824.11|
| Menus max |49.40|91.25|341.04|
| Doors max |40.55|245.40|91.92|
| Breach max |44.21|82.00|318.12|
| Explosion settlement (s) |19.23|15.06|24.87|
| Explosion overruns |39|17|83|
| Crew + mind average |91.57|92.75|121.20|
| Crew teardown average |128.02|245.34|299.03|
| Ten-person items average |43.35|77.56|58.74|
| Ten-person clicks average |34.00|80.69|371.35|
| Cold menu batch average |43.76|70.13|222.43|

No general performance win established. On run 27 the 338.03 ms UI slice registered 0 ms CPU at coarse Windows accounting resolution and sampled Ready 17 times vs Running once. Run 28's 823.82 ms click slice registered 109.38 ms CPU and 23 Ready vs 3 Running. Ready means runnable but unscheduled. Sampling does not identify the competing process or exact duration. In contrast teardown averaged 228.12 and 239.06 ms CPU, so scheduler delay alone cannot explain it. The full runs took 330.72 and 565.99 seconds. Recheck under matched CPU load, isolating VM changes from DM changes before attributing regressions. Neither run met the 25 ms target. Raw metrics are in data/bench/reports/framework-optimized/rd-full27.json and rd-full28.json.

## Runtime and gameplay isolation, runs 29–31

Three sequential cross-checks used the cached compiled worlds (142404558 bytes for the earlier build and 142410290 bytes for the later one) and their matching declaration tables. No compiler or test process from this task ran alongside them. The earlier runtime is the saved rd-interp21 executable. The later runtime is a copy of the release explore executable used for 27 and 28. All runs used RustyDream with the same station benchmark configuration, 40 Hz and ten walkers. All three finished without runtime errors.

| Run | Runtime | Gameplay | Body + mind ms | Teardown ms | Teardown CPU ms | Ready / running samples |
|---|---|---|---:|---:|---:|---:|
| 27 | Later | Later |92.75|245.34|228.12|136 / 348|
| 28 | Later | Later |121.20|299.03|239.06|195 / 256|
| 29 | Earlier | Later |85.34|136.52|137.50|2 / 258|
| 30 | Later | Earlier |93.95|174.58|170.31|2 / 266|
| 31 | Later | Later |67.47|120.59|120.31|0 / 208|

Times are averages of ten VM slices each. Windows thread CPU accounting is quantized. Samples cover active play slices of at least 25 ms. The unchanged combination in 31 recovered without a code rollback. The sampling shows substantial scheduling pressure during the earlier regressions, but cannot attribute the additional on-CPU time to a specific process, frequency, or VM behavior. Comparing 29 and 31 and comparing 30 and 31 gives no evidence that either newer component independently causes a repeatable doubling. A single run per pairing cannot establish a precise speedup.

Teardown still performed 1975 destroy transactions in the previously profiled ten-person run. Each traversed 15 steps and constructed the same list on every step. That implies 29625 temporary phase lists. The revised path reuses one static table, advances the phase even on skipped steps, and accumulates the original per-phase timing in the caller. The VM now shares its existing guarded field cache with validated computed field reads. It processes statement boundaries ahead of ordinary dispatch while preserving reclamation and compiled-block entry checks. New body, mind and cleanup measurements stop before CHECK_TICK.

### Verification of the changed paths

Run 32, RustyDream full map, zero runtime errors. Direct measurements were 89.18 ms for body creation, 0.68 ms for mind setup and 130.00 ms peak combined. Ten cleanups averaged 161.23 ms with a peak of 183.80 ms. Worst ticks were idle 35.37, input 27.81, explosion 35.47, aftermath 26.53, walk 20.81, items 97.45, UI 27.19, melee 57.69, clicks 47.45, menu 49.71, doors 49.58 and breach 60.52 ms. The changes remove specific work but have not demonstrated a consistent overall improvement. The 25 ms goal remains open. Raw scenarios for vm29, dm30, both31 and full32 are in data/bench/reports/framework-optimized.

The 243-test pass had 240 successes, 1 skip and 2 failures. The original cleanup assertion remains. The expanded references teardown sweep hit two lifecycle errors reproduced with the previous test world and runtime in control 33. After restricting the lifetime guard to shared instances and checking the emergency cell's area, the sweep reached a robot container lacking a parent. After null-safe parent access it reached additional errors including holders created without a mob and a cutting without seed data. Run 35 reached its 600-second limit without a test results file. No pass claimed.

During the separate playable session, /client resolved to the generic /datum declaration table. Canonicalizing the primitive client path to the image type in the VM and world changed the production bake's /client type and block to 62498 (previously type 1, no block), and the test bake's to 65612. Both retained /datum at 1, included tooltips and had empty problem lists. Rust unit and conformance suites passed again. This correction and the sweep fixes are not in the running round. The running host also logged a null runechat offset call.


## Merchant pilot session, 16 December 2026

RustyDream round 20261216-000401-570. Times below are local. Matched SHUTTLE_GRID contact messages in runtime.log with the scheduler's completion timestamps and longest VM fiber in server.log.

| Contact time | Contact pair | Tick wall ms | Longest flight_impact ms | Map ms |
| --- | --- | ---: | ---: | ---: |
| 00:23:19.079 | Plating and wall | 159.49 | 136.03 | 6.98 |
| 00:23:24.411 | Plating and grille | 111.95 | 102.73 | 5.56 |
| 00:23:53.381 | Wall and plating | 154.43 | 130.14 | 6.11 |

The middle event follows another contact at 00:23:24.279. The first and last stalls each used about 141 ms of thread CPU. Eight other stalls over 100 ms after world time 4000 through 19548 used at most 31.25 ms of thread CPU each. One included 108.42 ms in network handling and another 129.29 ms in map processing. The Windows thread samples cannot distinguish descheduling, paging or blocking. Those stalls remain unattributed.

The previous damage walk ran up to 1 + 4 + 8 + 12 structural cells per side in the physics callback. The revised handler takes a snapshot of both surfaces, applies both direct hits, and hands the remaining ordered rings to the kernel cursor job. Each slice closes the existing terrain edit batch before returning, coalescing repeated starlight and edge refreshes. This changes when secondary breaches become visible. A deleted or moved fixture or a turf whose type changed no longer receives its planned hit. The energy, per-cell cap and three-ring limit are unchanged. A single expensive cell or contact pair can still exceed budget.

Run 38 passed ten focused tests. A synthetic 25-wall surface at the first contact's energy took 7.95 ms to return, 10.63 ms maximum per damage slice and 107.19 ms summed slice time. This isolates the work split and does not establish a speedup in total work against the mixed live surfaces. The 4000-holder callback test took 0.97 ms for 200 spent drains and 25.82 ms for 50 ticks of three drain points each. Loop entry copies all keys in the VM, so carrying an exhausted batch now avoids two extra snapshots and removes the completed prefix together.

At world time 11562 the listed glass phase callbacks alone had already accounted for 175698 invocations and 41640 ms cumulative time. This includes timer dispatch and rescheduling. It is not a measure of the cost of the predicate alone.

The expanded fixture uses two disjoint surfaces of 25 shuttle walls each at speed 16.0715 and energy 46905.4. Both contacts had to be plating on return, and the test counted all 50 breaches after advancing the kernel. The final image produced the following measurements.

| Run | Test conditions | Handler as measured by caller, ms | Peak batch ms | Summed batches ms |
| --- | --- | ---: | ---: | ---: |
| 40 | Below-normal priority alongside changed-file lint | 32.18 | 28.23 | 335.10 |
| 41 | Normal priority after lint | 6.30 | 7.75 | 162.78 |

Run 40 logged 30.27 ms inside the handler including planning. Priority and concurrent load both changed, so this comparison cannot isolate either one. The peak batch includes neighbourhood flush and excludes job dispatch. The measurements don't establish whole-station tick times.

Run 40 passed all twelve focused collision and ice tests. Run 41 repeated the two collision tests successfully. Run 39 had two test issues. Run 40 armed the test driver before scheduling the glass timer and verified that pouring leaves the remaining duration unchanged. The plate window replaced its map label in 91bba2cc6ab, so the test checks the current temperature and setpoint through ui_data and the inner temperature through examine. The glass timer is now armed on contents changes or heat-body creation and only rearms while eligible. The live callback savings remain unmeasured. The global changed-file check still has unrelated failures.
