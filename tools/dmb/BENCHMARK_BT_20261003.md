# DeepQuarry BT declaration phase attribution — 2026-10-03

Commit `c56bc27c33`; executableSHA256 `f48077e39acddba18a05e2d88cb7d79bf0224cf94369fdb30fdfd26eb792c190`. Cargo passed3m54. Focused existingBOcache baseline/addvar, workers2/3072MiB; report `E:/dmb-bench-20261003-bt/iteration.json`. Harness exit0, no tests or DreamDaemon.

Existinginitial285.848668s; variableedit87.461096s; revert10.523652s; freshcached0.356935s. Not clean cold. Single runs have substantial variability; instrumentation alone does not justify claiming a speedup.

Structural defaults22.303s aggregate nested timings: incomingproof5.378s/49232calls; ancestorlistproof3.808s/7801; replay1.886; projection1.653; preflight0.034; typedappend0.052; prefetch1.709; groupread1.651/12481; groupdecode0.839/12480. Encoded incomingproof238,299,695bytes versus ancestorlist8,582,008 and copiedlist7,917,392bytes. Nested totals overlap and must not be summed as independent wall time.

Dominant observed target is repeated incoming header/ancestor proof construction, not physical replay preflight. The intended next generic change should reuse immutable proof fragments with exact mutation/dependency invalidation, retaining all semantic and protected mutation gates. Repeated preparation is only34ms preflight here and cannot explain the remaining latency.
