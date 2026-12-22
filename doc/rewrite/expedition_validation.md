# Expedition delivery checklist

## Native substrate filtering run (level-run1)

RustyDream, clinic seed 777 kept active, fuel seed 4242 twice on z7, 50 deciseconds of simulation each cycle. The cycle checker passed, including evacuation, inventory, registry, bystander and clean runtime checks. The whole run took 580.16 s, including 378.112 s in the focused test. Concurrent Rust builds and memory pressure make this a load test, not a controlled before/after.

| Phase in seconds | Fresh | Reuse |
| --- | ---: | ---: |
| Allocate level | 17.006 | 0 |
| Workplace placement within generation | 7.015 | 7.046 |
| Total generation and commissioning including allocation | 30.719 | 15.188 |
| Synchronous release call | 0.344 | 1.041 |
| Native retirement work | 2.897 | 1.273 |
| Active wipe slices | 10.486 | 17.137 |
| ChangeTurf within those slices | 8.571 | 14.163 |
| Wall time to pool including scheduling | 118.088 | 86.831 |

Both native scans skipped 63,157 clean cells and selected 2,379 dirty cells. The final independent census saw 65,536 empty vacuum turfs in the expected area on each pass. The clinic retained 57 doors, 356 furnishings and five crew. Retirement reported zero refusals, a maximum pause of 37.08 ms and a maximum reclaim step of 1,580.52 ms. These are distinct counters. The fixture invokes blocking generation, so this does not certify a live tick bound.

The level is a set of coordinates in the same world. Bulk retirement detaches region-owned objects, but cell identities and references from outside the region survive. Directly freeing the cell array would invalidate those references. Only after retirement completes do we select dirty cells natively, preserving block order. A missing cell or unsupported host takes the full scan. Replacement still runs destruction, relationship cleanup, area reassignment and neighborhood updates. Removing that remaining work safely needs native equivalents or a separate cell identity layer with explicit invalidation of external observers.

See [Fast edits under load](instant_compilation.md) for build timings and the proposed incremental pipeline.

A check means there is an implementation in the working tree. Validation is tracked separately.

- [x] Publish priced contracts and commercial destinations through Flight Operations.
- [x] Link the assignment to a registered vessel or a player-built hull.
- [x] Preserve registration across descriptor replacement, and begin timed work at deployment.
- [x] Accept specific tagged cargo and escorted targets at the field terminal. Do not count shuttle contents.
- [x] Pay the main award and settle each optional task at most once.
- [x] Protect the assignment when closure fails a berth or evacuation check.
- [x] Use existing rooms for derelict encounters and the station turbine for commissioning.
- [x] Extend crew shifts beyond stations with lounges and reuse medical supplies for proximity care.
- [x] Provide linked-deck helm commands and relink vector engines on adjustment.
- [ ] Verify the current game image, including the full contract catalog and the constructed vessel round trip.
- [ ] Establish repeatable timing limits under load for reservation, commissioning, evacuation and release.
- [x] Verify generation, evacuation, cross-region relationships, native retirement, level reuse and final clinic cleanup in the two-cycle regional fixture.
- [ ] Verify repeated live rollback.
- [ ] Validate every reactive content dependency.
- [ ] Implement durable player balances and property. Treat round accounts separately from persistent savings.

## Reproduction

Build the test image through the shared compiler. Run the expedition contract terms and receipts tests in RustyDream alongside flight operations tests. For release and reuse use the region evidence cycles fixture with two cycles and 50 ticks. Require the final test result file and the reclamation records. The runner can exit successfully after a timeout.

The cycles fixture loads ports in blocking mode. Its construction totals measure setup cost, not the longest production frame. Measure the interactive flight path separately before promising a tick budget.

## Station retirement checks

Run `python tools/ci/check_expedition_cycles.py data/<run>` on a fresh region evidence output directory. Use the test image and its matching declaration bake. Capture RustyDream stderr in `run.log` and supply `unit-tests-file=data/<run>/tests.json`. Enable the index, scope, groups and retirement on RustyDream and set the world parameters `rustydream-stations=1&rustydream-region-retire=1&region-evidence=cycles&region-evidence-cycles=2&region-evidence-ticks=50` with the output paths and focused test. The tick parameter here measures deciseconds. Each cycle runs for five simulated seconds before evacuation. Use `BWORLD_TIMEOUT=900` for the headless fixture on a busy machine. The harness must drain the clinic teardown after both cycle records have been written.

A pass requires native retirement and reuse of the same physical level, an empty space substrate, the evacuated mind and key-only character, the carried product, the surviving clinic, clean handle and relation audits, and a completed test without runtime errors. A queued request, a fallback wipe, or a process exit code alone cannot establish success.

The index revisits conflicted adopted data after root transfers settle. The normal promotion rules still govern sharing. Located objects and surviving player references retain retirement protection. Native retirement reserves the slots it has nulled until DM receives the sorted retired IDs and removes per-slot state. This prevents a scheduler read from freeing an ID before reverse references have been removed.

References to an attached image in ordinary shared mutable lists are cleared during retirement. The regression test includes duplicates and an unrelated image. Owned references from another station must still veto retirement.

The handoff requests `retired_targets` with the numeric ownership field before consuming `retired_slots`. This includes surviving children whose only link to the former owner is a slot number. DM checks each stamp against the accepted slot set. The teardown job takes ownership of remaining data and generated areas until the turf reset finishes. Surviving movable atoms stay in place. Without that handoff an otherwise clean cycle record can still fail the final ownership audit after slot reuse.

## Reading the timings

Compare the two fuel ports with the same seed. The clinic has a different layout. The fixture uses blocking generation to measure total work. Its longest slice is not a measurement of the live scheduler. Separate backing level allocation from station construction, then inspect the materialization phase array (one-based phase 10 places workplace tiles and phase 14 furnishes them).

Measure the synchronous release call, the native retirement counters and the time until the level returns to the pool separately. Native retirement still leaves a substrate reset. The DM job walks the level, resets changed turfs and releases the plan's remaining owned intents across budget yields. A reusable native result alone does not mean the pool can hand the level out.

The two-cycle RustyDream fixture (clinic seed 777 on z6, fuel seed 4242 on z7) measured the following wall times in seconds. The columns overlap and should not be summed.

| Fuel cycle | Build | Allocation | Workplace placement | Release call | Native work | Until pooled |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fresh | 31.50 | 13.53 | 12.70 | 0.347 | 2.43 | 89.43 |
| Reuse | 12.85 | 0 | 8.34 | 0.572 | 0.97 | 96.15 |

Both cycles left all 65,536 cells as empty space. The clinic retained five crew, 57 doors and 356 furnishings. Native counters recorded zero refusals, a 38.1 ms peak pause, a 1.48 s maximum retirement step and 19 cumulative tombstones. The resets yielded 1,631 and 2,649 times. The test establishes neither a frame-time guarantee nor a long-run memory plateau.

## Build diagnosis

Use the daemon's session reason, the generator trace and the machine slot wait together. These observations are from different builds on a shared machine, not a controlled speed comparison.

* The test fixture edit changed its frame and linked strings. The daemon declined the patch. The 89.04 s compile found 137,526 cached bodies out of 137,531, but still visited the whole set to validate reuse. A disk hit does not bypass ABI preparation, admission or initialization.
* The final test build reported a session eviction at the hard memory limit. It took 196.53 s to compile. Of 69.61 s visiting 137,588 procedures, 68.40 s went to admission and 1.18 s to lowering. Generation took 12.1 s without writing files. The headless run took 543.66 s including startup, with zero errors in the whole-run census.
* The null-safe stat reader edit patched one body in a retained session. Of 27.03 s in the compiler, early admission checked 12,335 files in 12.02 s. Resource input validation took 4.66 s. Lowering the changed body took 0.40 s. These trace spans can nest.
* That build also spent 62.24 s in generation with zero output writes. Five changed inputs required a semantic model patch. Tracking and generated reads still ran, with overlapping waits for shared computations. On an unchanged tree the generator checked 414 outputs in 2.44 s. Waiting for a Cargo output directory or a machine slot is separate from the generator's work.
