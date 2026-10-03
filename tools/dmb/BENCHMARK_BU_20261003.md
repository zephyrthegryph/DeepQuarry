# DeepQuarry BU Merkle proof prototype — 2026-10-03

Commit `a32b4659bf`; executableSHA256 `1b4f7564fb6717c523a4cacd039d2baadad6d2973e7098d550f2450482e3228a`; Cargo passed2m49. Focused existingBOcache baseline/addvar with two workers/3072MiB; report `E:/dmb-bench-20261003-bu/iteration.json`. Harness exit0; no tests or DreamDaemon.

Initialexisting336.730780s; variableedit116.158923s; revert8.040083s; freshcached0.691521s. Initial includes versioned proof warming, not clean cold.

Merkle fragment prototype is **not a measured performance improvement**. Structural defaults28.487s versusBT22.303; incoming6.292/list6.057 versus5.378/3.808. Encoded proof hash-input accounting363,941,156bytes versus238,299,695; these are processed hash bytes, not retained memory. Projection1.651/preflight0.038/append0.057seconds remain small. Full consumed proof fields preserved, but tiny fragment roots add hashing and encoding overhead. Next work must eliminate repeated immutable ancestor acquisition/rehashing, rather than merely replacing nested encoding with digest leaves.

No correctness claim follows from successful compile benchmark. Source and all caches preserved; E fell near1.87GB during run, requiring inactive preservation before another heavy cycle.
