# Southern Cross stall audit · 15 December 2026

Measured on framework at 8b66d491942. At 40 Hz the simulation has 25 ms per tick. These are single stress runs. They establish the order of magnitude and identify individual slow operations. They do not establish a speed ratio between runtimes.

## Full station

Both engines ran the same compiled Southern Cross benchmark, 256 × 256 × 6, without connected players. The test builds include diagnostics. The two worlds ran concurrently on the same Windows host. The RustyDream explore runner advances simulation time without live network pacing, so its reported TPS can exceed 40. Tick costs below use kernel usage × 0.25 ms. The p95 and p99 are histogram estimates with a 250 ms ceiling. Maximum is recorded separately.

| Engine and event | Settle | Turfs / movable objects | Submissions | Tick p50 | p95 | p99 | Max | Overruns |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| RustyDream smaller | 1.95 s | 505 / 808 | 1 | 15.25 ms | 21.25 ms | 32.25 ms | 48.7 ms | 4 |
| RustyDream large | 14.32 s | 2,287 / 3,620 | 9 | 15.25 ms | 19.50 ms | 48.25 ms | 316.0 ms | 25 |
| DreamDaemon large | 22.74 s | 2,321 / 3,789 | 13 | 15.25 ms | 19.25 ms | 60.75 ms | 346.8 ms | 19 |

The existing station_explosion scenario uses Central Hallway and power 8 by default. Secondary events vary. Settle time includes all yields until the queue sleeps. The game kept ticking during those seconds. All three settled. The smaller test used power 4, had no in-round pipe commit over 25 ms and took 1.93 s inside the explosion system. Doubling the scenario setting produced 4.5 times the turf work by count and 7.3 times the elapsed time in these runs. Cascades and which networks are cut make a general scaling law unreliable. The RustyDream 15 s aftermath had zero overruns and a 20.8 ms maximum. DreamDaemon had 52 overruns over 30 s with ongoing closet work. Its worst tick is discussed below.

### Why the worst two ticks stall

| Operation | RustyDream | DreamDaemon |
|---|---:|---:|
| First spike, whole tick | 316.0 ms | 346.8 ms |
| Pipe commit within that tick | 304.6 ms | 330.2 ms |
| Native portion of commit | 0.8 ms | 1.0 ms |
| DM materialization and updates | 303.4 ms | 329.0 ms |
| Second spike, whole tick | 228.0 ms | 258.6 ms |
| Second pipe commit | 221.9 ms | 247.5 ms |
| Of which retiring 13 regions | 90.6 ms | 115.1 ms |
| Of which updating one region | 131.0 ms | 132.2 ms |

The same pattern appeared on both engines. The first pass created 15 regions with 2,961 ports and updated one region with 2,965 port changes. Another pass 5.25 deciseconds later retired 13 and processed 2,697 changes. The two commits account for about 526 ms of the two RustyDream spikes. Final pipe and power work at explosion close rounded to zero and contracts took 0.2 ms. Looking only at those closing counters misses both stalls.

* [Batch teardown](../../code/library/lifecycle/batch.dm#L157) leaves pipe topology dirty during bulk resolution. [The half-second air pass](../../code/domains/atmos/ssair.dm#L271) checks for dirty pipes before its budgeted loop. [The commit guard](../../code/domains/atmos/rust_pipenets.dm#L258) only defers for an active destroy batch. That batch can finish long before the explosion finishes.
* [DM updates](../../code/domains/atmos/rust_pipenets.dm#L546) visit whole port rosters, rebind machines and create or retire gas and network wrappers synchronously. Even a single commit can exceed a tick. At boot this path took 1.22 s on RustyDream for 11,729 ports.
* First change to try — coalesce intermediate changes during bulk destruction, then apply membership differences in bounded jobs with one consistent publication point. Keep destroyed ports inactive immediately. Validate that devices, leaks and valve callbacks never use stale gas references and that aborts close the batch. Simply deferring all work to the final tick could move the spike there.
* Verify using the same location, repeatable seeds, counters for every intermediate commit, maximum uninterrupted work, gas conservation, and total settle time. Check both the time a player waits and worst tick.

### Where the rest of the time goes

RustyDream recorded 81 ms of preparation, 1,795 ms of turf resolution, 2,678 ms delivering to objects and 1,355 ms draining appearance work. Object collection took 54 ms inside turf processing. Phases and background work overlap. These are accumulated timings, not one frame or a complete accounting of elapsed time. The kernel’s estimated air total of 18.6 ms contradicts individually timed commits because the benchmark multiplies a rolling cost by the fire count. Use the per-tick breakdown and PIPE_COMMIT timings instead.

Sampling one in 16 object callbacks estimated reinforced windows at 408 ms, hidden scrubber pipes at 204 ms, cables at 191 ms and border firedoors at 184 ms. Individual callbacks also crossed the budget, including a vent scrubber at 25.5 ms and a rat at 35.9 ms. Coalesce repeated adjacency, redraw and network invalidations on shared structures. Keep per-object effects and test the final world state. Measure exact totals before prioritizing one object type over another.

### Other event stress tests

A fresh RustyDream world ran the smaller scenario followed by two [64 × 64 synthetic fixtures](../../code/tests/benchmarks/scenarios.dm#L225), each measured over 60 air cycles. They expose a different issue. The benchmark calls every trigger in a single loop before the scheduler can budget work.

| Event | One-shot peak | Tick p95 | Tick p99 | Next largest tick | Overruns |
|---|---:|---:|---:|---:|---:|
| Mass fire | 813.8 ms | 17.75 ms | 18.75 ms | 53.8 ms scheduler | 3 |
| Decompression | 170.1 ms | 18.75 ms | 19.25 ms | 50.7 ms scheduler | 2 |

The kernel recorded 813.6 and 170.0 ms before its own work on those ticks. The fixture issues 1,024 hotspot calls or 127 turf changes synchronously. This measures a bulk event trigger, not the typical cost of a spreading fire or a single breach. Time the trigger separately, submit bulk environmental edits together and bound the ensuing notifications. The second world used `bench=idle,input,station_explosion,major_events&bench_seconds=16&bench_after=15&bench_power=4&bench_events=mass_fire,decompression`.

## Other stalls and opportunities

| Workload | Measurement | Interpretation and action |
|---|---|---|
| DreamDaemon aftermath | 784.4 ms tick attributed to Jobs, including a 752.7 ms runtime log call | The line reported a 20.63 ms closet step. The logging path was much slower than the work being reported. The timer wraps logger.Log and cannot distinguish formatting, locking, allocation or disk. Time enqueue and fallback separately and aggregate routine timings without losing debug traces. |
| Arrivals transfer | Two successful moves took 558 and 576 ms in RustyDream | [The benchmark](../../code/tests/benchmarks/shuttle_landing.dm) uses unscheduled attempt_move with no resident grid flag. [That route](../../code/content/shuttles/shuttle.dm#L486) translates turfs. The live station enabled resident grids. This test does not establish the cost of piloted Merchant docking. Benchmark the actual scheduled grid route before optimizing legacy transfers. |
| Closet jobs | 443 closets, 5,460 items, 5,903 steps, 11.68 s accumulated and 58.6 ms peak on the station | Jobs continued through the initial idle and input windows. A separate small-map run hit 97.22 ms for one stocked oxygen kit, 97.11 ms in creation. Yield between nested contents, preserve ownership and publish complete kits. |
| Inspection | With production checks selected, a new self target took 58.53 ms and another human 28.78 ms. Repeats took 1.11 and 0.66 ms | Profile cold action resolution and dependency collection. Share immutable candidate metadata and retain per-viewer eligibility checks. A dropped unchanged abilities push still cost 3.90 ms. |
| AI | 20 separate engaged agents took 30.23 ms on first perception, then 71.19 ms across five passes. One shared group took 9.72 ms then 9.31 ms across five passes | Budget group perception and share candidate queries where visibility rules agree. Grouping agents changes semantics, so retain individual perception checks where required. |
| Movement and inventory | Five 300-step runs averaged 1.24–1.50 ms per client-like step. Ten simulated walkers on station averaged 1.27 ms over 133 moves. One pickup, two toggles and a drop averaged 4.54 ms per actor | Synchronized item use across ten actors exceeded budget in all ten rounds, peaking at 111.3 ms. Keep input effects ordered and coalesce duplicate refreshes. |
| Small UI reads | PDA 0.55 ms, vendor 0.22 ms, APC 0.25 ms, crew monitor 1.72 ms, status data 0.058 ms | Lower priority than action resolution. The crew monitor rebuilt identical data during the test. |
| Boot and join | RustyDream map object initialization 127.39 s, measured join assets 1.25 MB | Startup is separate from in-round stalls. [Prior repeated join tests](construction_execution.md) measured 48.4 ms median private human construction and 65.4 ms staged Site Manager equipment. |

The 16 isolated RustyDream tests passed. They ran alongside the native build, so use the small-map numbers for triage. The full-station active_play scenario completed walking and item measurements, then failed with `Cannot read null.sdisabilities` before recording the UI window. Its remaining phases are unverified. The test reported one life-sequence slot leak at shutdown. The separate UI tests passed. The first isolated RustyDream world logged a missing optional jukebox configuration. No player connected to either test world.

## Previous live station

The 20261214-130800-981 trace contains 511,564 host intervals and 408 stalls of at least 100 ms, including boot. The median of the reporting windows' median intervals was 25.06 ms. One session event took 555 ms inside a 571 ms interval. Earlier launches also recorded 1.37–1.72 s stalls during phase changes before players joined. These traces predate the tested build.

After phase 3 began, 367 intervals crossed 100 ms. Of those, 32 crossed 200 ms and the worst reached 372.5 ms. In 366 of 367 the main thread used less than half the elapsed time in CPU. Windows thread CPU accounting is coarse. There were 34 native frame calls of at least 100 ms during that period, and 59 stalls where idle time was the largest recorded category. These categories can overlap. Instrument worker barriers, blocking I/O and scheduling delays alongside per-thread CPU before attributing these stalls to simulation. None of this establishes that an explosion occurred during the live session.

## Reproduction

* Run `bash tools/build/build.sh bench --scenario=station_explosion -DCITESTING_FULL_MAP --arg=after=30` through the shared compiler. DreamDaemon run ID `20261215T055451_8b66d49194_framework-stalls`.
* The isolated RustyDream explore run used that benchmark image and its declaration bake with `bench=idle,input,station_explosion,shuttle_landing,active_play&bench_seconds=8&bench_after=15&bench_legs=2&bench_walkers=10&bench_steps=15`. These scenarios share a world. The first two include post-boot jobs and the later two inherit station damage.
* Read `data/bench/scenarios.json` for each run, then correlate the worst tick and outliers with `PIPE_COMMIT`, `EXPLOSION_PROFILE`, `EXPLOSION_COMMIT`, `EXPLOSION_SLOW` and `LOG_WORLD_SLOW` in the runtime log. The outlier list is capped and may omit the actual maximum.
