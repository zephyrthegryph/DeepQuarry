# DeepQuarry BX declaration group prototype — 2026-10-03

Commit `9f81ce817a`; executableSHA256 `dceb858d7c247d25e4e82115b2f2f4e745acdcb7bf71302c797172764615ff5a`; Cargo passed4m00. Focused existingBOcache baseline/addvar2workers/3072MiB, report `E:/dmb-bench-20261003-bx/iteration.json`. Harness exit0; no tests or DreamDaemon.

Existinginitial379.839000s; variable99.969483s; revert8.428621s; freshcached0.382095s. Not clean cold.

Actual group planner finds4groups/256owners but **replayed0**, both initial and structural. Therefore this run does not establish group discovery skipping. Existing per-owner replay still works; new planner's candidate/admission contract needs diagnosis.

Structural defaults23.041s versusBV19.152. Prefetch819calls versus49 and protectedlist100351calls versus6041 show added repeated work; nested timing prefetch2.984s/protectedlist0.082s. Incoming3.961/list3.839, encodedproof216,956,676bytes. Prototype is not a measured speed improvement and its zero accepted groups must be fixed before expanding coverage. Candidate limits exclude allocating inherited Overrides and preserve authored source order and exact owner proofs.
