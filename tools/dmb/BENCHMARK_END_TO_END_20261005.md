# DeepQuarry end-to-end benchmark attempt, 2026-10-05

Source revision: 1672d8a84c, clean worktree before measurement. No Rust tests,
DM tests, or DreamDaemon were run.

## Executable builds

The normal optimized prototype build (`cargo build -j1 -p dm-compile --example
iteration_bench`) did not finish within its 300-second watchdog. It was stopped
while compiling dm-compiled. No current optimized end-to-end timing is available.

The diagnostic build completed in 15.11 seconds with dm-compiler and dm-compiled
at opt-level 0; other package profiles retain the workspace settings. This is
not the optimized compiler. Executable SHA256:
268400a5faf8fb80a48b64e6ca6d8062aa79e7839e3a179db3dc4b0d10b7d078.

## Full-output diagnostic attempt

Real deepquarry.dme, existing disk cache, one worker, 2048 MiB hard compiler
process limit, DM_RETAINED_MEMORY_MB=1024. All cases and fresh-process phases
share one 300-second deadline, reserving five seconds for cleanup and receipts.

The baseline was stopped at 294.959009 seconds. No DMB generation was produced.
This is a failed elapsed-time measurement, not a successful compilation time.
Peak private memory was 380825600 bytes (363.18 MiB); peak working set was
402866176 bytes (384.20 MiB). Process logical I/O counters recorded
13127126100 read bytes and 10559977793 written bytes; these are not physical
disk traffic counters.

| Requested scenario | Full DMB/RSC result |
| --- | --- |
| Existing-cache baseline | Timed out at 294.959 s |
| Retained unchanged | Not reached |
| One procedure body edit | Not reached |
| Add procedure | Not reached |
| Add variable | Not reached |
| Change default | Not reached |
| Edit asset | Not reached |
| Add resource | Not reached |
| Fresh process using disk caches | Not reached |
| Fresh process with body edit | Not reached |
| Empty-cache cold compilation | Not measured in this attempt |

Trace observations (nested timings, not additive): discovery/preprocessing
17.597 s; resource literal query 11.818 s; map/resource fingerprinting 3.637 s.
The existing resource archive receipt was reused (first lookup/preparation
0.415 s). Declaration snapshot took 46.403 s. Modified declaration transitions
had zero hits and 5615 misses, scanning 49625949 bytes; this stage's measured
work was 11.571 s. Skeleton identity completed at compiler-stage elapsed
60.281 s. Default plan prefetch started at 70.438 s; the trace then continued
resolved-declaration/source-owner publication until the overall deadline.
No procedure-lowering or linking completion was observed. Exact remaining
phase time cannot be derived by subtracting these nested counters.

Receipt: E:/dmb-bench-full-current-20261005-a/iteration.json

Trace: E:/dmb-bench-full-current-20261005-a/retained.stderr.log

The harness removed its owned manifest, source and asset fixtures. No benchmark
process remains. Existing cache data was preserved.

## Previously successful partial measurements

These are preparation only, not full DMB/RSC iteration latency. See
BENCHMARK_OBVIOUS_FIXES_20261005.md for profiles and measurement details.

| Preparation scenario | Seconds |
| --- | ---: |
| Same-process unchanged preparation (earlier diagnostic) | 0.108 |
| Fresh-process unchanged, including cache open | 1.266 |
| Fresh-process procedure edit, including cache open | 3.700 |
| Empty preprocessing-cache expansion and persistence | 114.124 |

The measured preprocessing improvements have not established a successful
end-to-end build. The current optimized full benchmark remains blocked by
executable build time; the diagnostic full-output attempt remains blocked in
declaration/default-plan preparation and publication within the five-minute
budget. There is no verified full migration speedup or runtime parity claim.
