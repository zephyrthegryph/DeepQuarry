# RustyDream integration checks

These checks concern three workstreams. They use the RustyDream interpreter on FluffDev. The tests use the Rust compiler's release build and packed test images. Compilation, declaration bake and queue wait are separate from world time. A fresh game process is required for each run. The experimental native frontend is a separate compatibility check.

## Generated stations

- [x] Check the actual station footprint after release, including the berth. Keep the landmark alive until the save answers. Reject inspection restores if bulk retirement is unavailable.
- [x] Retire the inspection copy without invoking machinery destructors on ids left over from the original. Wait for every deck to be reusable before resetting its substrate through the existing cursor jobs. Quarantine refused decks.
- [x] Exercise a fuel port on seed 4242. The single-deck run saved 13,530 objects and 155,110 lists on z5 and restored onto z6. All 3,686 fingerprint entries matched. The body stayed off the deck with its kit. Both decks were reclaimed. The test ran for 111.78 seconds in a 156.75-second process.
- [ ] Prove a playable restore. The above comparison covers the map fingerprint, not gameplay. The released save reported 583 unresolved external references and 4,107 incoming obligations that could not be rebound. Do not write into those slots. The station remains unpublished. Native networks, scheduler state, registry membership and the destination need explicit reconstruction before admitting a ship.
- [x] Two stations ran on separate worker threads. Both published 26/26 batches with no stale replies or timeouts in 182.60 s including build and retirement. All 26 samples peaked at one active worker. This run demonstrated dispatch only. The two groups had four and five rows. Across 52 jobs the median worker duration was 4.57 µs. Across 26 dispatches the median preparation, join and publication intervals were 59, 127 and 1 µs respectively. A heavier real workload is needed to measure parallel throughput.
- [x] Repeat the save on two decks. The fingerprint matched 7,237 entries after moving from levels 5 and 6 to 7 and 8. Both levels returned to the pool. The 193.00 s process reported 673 unresolved external references and 6,398 incoming references left unbound.
- [ ] Validate simultaneous busy stations, transfer rollback and long-lived multiplayer equivalence.

- [x] Three build and retirement cycles preserved the carried fuel can and cleared the checked registries. Reclamation took 73.11, 34.26 and 29.28 seconds. Ten pinned tombstones remained. Rebuilds varied in poster and loot placement.
- [x] Independent checks passed for station architecture, the physical services catalog, four randomized builds, repeated materialization, geometry, noncontiguous decks and single-sale freight.
- [x] The clock regression test distinguishes small backward clock changes from a midnight wrap. The guard drains deferred callbacks before evaluating global state, with a finite limit.

- [x] Validate 256 layout seeds, including the 88 by 88 sample where narrow bays previously excluded the required foyer. The bounded repair considers several adjacent joins before rejecting a department.
- [x] Repeat the real multi-deck release and reuse test in isolation. It passed in a 141-second process. In the mixed run the same test reported a missing Exited callback and a null moving_status read. The interaction with preceding tests still needs investigation.

- [x] Check disconnected bodies inside a locker and nested in a carried item. The test asserts actual containment and resolves the turf. The original test expected a zero z coordinate even when the runtime reported the containing level.
- [x] Keep four rooms per expanded department after shape repairs. The budget allocates a fourth role before upgrades when credits allow. Expanded maps reserve four more modules of frontage and reject underfilled assignments after merging bays. All 44 Rust layout tests passed, including a 16-seed regression with four funded roles. Native replays of captured catalogs 4764921, 4766009, 4769977, 4773369 and 4777657 produced blueprints with at least four rooms in all 35 departments.

- [x] Materialize a 160×160 debug station, check its runtime architecture and retire it. Passed in 177.71 s (200.07 s process). Utility planning reserves blueprint machinery and keeps solid equipment out of door approaches even outside workplace plans. The three-tile regression passed in 0.25 s (37.08 s process). This run covers one fresh random layout after the final clearance fix.

## Local grids and continuous space

- [x] Check that control and projection agree for all signed integer headings with fractional translations. The world library tests cover these cases.
- [x] The full Southern Cross flight check passed in 62.79 s. All 15 flew out, 9 were one-way pods and 6 returned. The five pressurizing hangar ships now carry a finite air reserve in their mapped pumps.
- [x] The Merchant flew three round trips to Dock 1-E in 83.34 s and drew 25 W on each return home. The two tests together ran for 420.62 s including loading Southern Cross.
- [x] After excluding the derived visibility alias from saved atom state, a navigation landmark returned on its original cell. The freshly loaded salvage room had 104 mol of gas. Both checks passed together in 66.14 s including boot.
- [ ] Confirm the real client's camera, picking and HUD. The isolated Windows Dream Seeker attempt ended before the lobby. The listener rejected a 47-byte identity body.
- [x] Checked the hundred-cycle page retirement scenario with a crew member, passenger pickup, docking, construction, export and handle invalidation. The original failed on cycle 50 because renderer-owned wall layers accumulated after each transfer. With ownership preserved it completed 600 moves in a 218.28 s process with no runtime errors. The passenger transfer fixture uses forceMove for boarding and disembarking and does not prove free flight.

- [x] All five headless destination and docking-code cases passed. The three helm coordinate tests also passed with the disconnected-body test in a 39.50 s process. The tests provide transport for the opening event and retain the disconnected-user check when submitting a destination. No live access check was relaxed.
- [ ] Repeat the complete cycle with forced damage, recovery during active transfer, denied dock locks and live crew before enabling continuous space by default.

## Normal-tier suite benchmark

The two measured intervals were 35m 32s for five shards and 51m 41s for the remaining eleven. Combined they occupied 87m 13s. This is a resumed benchmark across two builds with competing integration tests, retries and queue waits. It excludes the interruption, builds and declaration preparation. A clean uninterrupted run on a single revision is still needed. The exhaustive tier was outside this run.

Across 16 worlds there were 8,703 result records with 8,405 passes, 289 failures and 9 skips. There were 8,681 distinct result keys and 282 failed at least once. Sweeps intentionally report across shards. Five older shards had 2,553 temporary icon leaks at boot. The remaining eleven had clean startup. Focused reruns do not change these counts.

The worlds took 9,049.99 process-seconds in total, 744.18 loading, 8,227.47 in the suite and 78.34 shutting down. This is aggregate wall time across concurrent processes, not CPU consumption. Queue waits added 2,358 worker-seconds outside those worlds. The median world took 572.83 s. All times below are seconds.

| Shard | Boot | Suite | Shutdown | Process | Queue | Pass | Fail | Skip |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 0 | 57.29 | 703.29 | 2.31 | 762.89 | 0 | 512 | 18 | 1 |
| 1 | 55.83 | 590.62 | 2.04 | 648.49 | 0 | 574 | 22 | 1 |
| 2 | 41.26 | 385.97 | 3.7 | 430.93 | 354 | 548 | 16 | 2 |
| 3 | 38.2 | 432.03 | 2.36 | 472.59 | 306 | 528 | 13 | 1 |
| 4 | 43.12 | 331.94 | 2.06 | 377.12 | 3 | 472 | 17 | 1 |
| 5 | 40.31 | 322.5 | 2.35 | 365.16 | 93 | 513 | 11 | 0 |
| 6 | 45.55 | 686.99 | 2.67 | 735.21 | 120 | 579 | 14 | 0 |
| 7 | 44.09 | 428.44 | 1.96 | 474.49 | 6 | 484 | 15 | 0 |
| 8 | 46.64 | 540.97 | 10.99 | 598.6 | 99 | 537 | 8 | 0 |
| 9 | 55.43 | 810.19 | 13.29 | 878.91 | 165 | 530 | 23 | 0 |
| 10 | 45.48 | 314.09 | 2.44 | 362.01 | 132 | 554 | 23 | 0 |
| 11 | 43.31 | 542.91 | 2.64 | 588.86 | 330 | 512 | 18 | 0 |
| 12 | 43.09 | 801.41 | 11.61 | 856.11 | 3 | 488 | 22 | 1 |
| 13 | 43.92 | 509.95 | 2.92 | 556.79 | 288 | 516 | 33 | 1 |
| 14 | 52.75 | 538.38 | 13.1 | 604.23 | 255 | 564 | 20 | 1 |
| 15 | 47.91 | 287.79 | 1.9 | 337.6 | 204 | 494 | 16 | 0 |

## Speed priorities

1. Share the wiki traversal. The body, link and export tests individually walk the 9,036 articles. Their process intervals were 259.03, 290.95 and 263.43 seconds. Run one article producer and keep separate assertions for content, links and round trips. Measure article generation, encoding and file writes separately before estimating savings.
2. Run the independent architecture seeds across workers and merge signatures before asserting diversity. Architecture occupied 225.36 seconds, repeated construction 165.67 and the hundred-cycle route 195.84. Preserve sequential lifecycle and leak checks within a world.
3. Feed RustyDream process timestamps into the existing duration-based packer. This benchmark used hash assignment. Suite time ranged from 287.79 to 810.19 seconds across shards (2.82×). Two wall-clock durations were off by a day. The report uses monotonic Running-to-result intervals wherever available. Keep a stable worker count and avoid competing with integration worlds when measuring throughput.
4. Test guards cost roughly 428 seconds inside the suite according to guard instrumentation. Profile snapshot creation and use tracked changes to narrow comparisons, with periodic full checks for missed writes. Use the runtime heap-owner lookup to avoid recursive global searches. One earlier flight run remained in a reference search from 309 s through 900 s.
5. Test snapshot reuse against a fresh pre-suite world for RNG, global registry, player and native state isolation before relying on it. Even eliminating all boot work could save at most 8.2% of aggregate time here.

Use tools/ci/rd_suite_time.py --expected-shards 16 with one numbered directory per shard containing run.out, run.log and results.json. Supply --separate-runs when mixing sessions. An incomplete run or test failure returns nonzero and still emits JSON.
