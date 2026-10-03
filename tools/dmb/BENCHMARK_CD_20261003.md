# DeepQuarry CD interrupted by repeated store recovery — 2026-10-03

Commit `e020891c5d`; executableSHA256 `cc8069364136ef869f41d3ea48791e5c69345f2dbb513cbf2c30290fff1a08e6`; Cargo passed3m29. Focused existingBOcache baseline/addvar2workers/3072MiB, report `E:/dmb-bench-20261003-cd/iteration.json`. Retained phase **timed out at1200seconds**, harness exit1; no valid iteration timings. No tests/DreamDaemon.

Trace repeatedly attempts recovery of `output-fragments.redb` (~4.30GB), each reaching0.6 at~3.8s and0.9 at~7s before another attempt. No successful open trace appears for these recovery attempts. Exact underlying error was not logged, so cause is not established. Cache is preserved, not deleted. Process counters read1,189,860,756,045bytes (~1.19TB), wrote8,491,683,650bytes; peakprivate2,224,267,264 (~2121MiB). These counters are not unique physical traffic.

This failure cannot be attributed to root-locator snapshot composition without resolving storage opens. Added gated actual open error diagnostics (`3e48b98fba`) for next capture. Efree~1.47GB requires preserving inactive outputs/cache before another heavycycle. New lazy binding accessor migration continues in separate source; current CD snapshot still eagerly hydrated owners and cannot claim full laziness.
