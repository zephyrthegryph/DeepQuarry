# DeepQuarry CA virtual allocation composition prototype — 2026-10-03

Commit `e0100a82af`; executableSHA256 `c1df561c029cad2162fdaaac8d557ee242b1d1c3f8dffe8c17f75600e9922dc3`. Cargo passed3m14. Focused existingBOcache baseline/addvar2workers/3072MiB; report `E:/dmb-bench-20261003-ca/iteration.json`, harness exit0. No tests/DreamDaemon.

Initialexisting257.490626s; variable87.801888s; revert9.440578s; freshcached0.294478s. Structural defaults18.723/wire11.563 versusBZ18.236/11.553: no observed defaults speed improvement. Single total comparisons vary.

Existing logical group count607/1473owners/1470replayed remains. It combines sequential and new joined paths, so **does not prove virtual joined output admission**. Exact separate trace confirms `declaration allocation compositions: attempts=250 hits=0 owners=0` in both baseline and structural. The new joined path therefore has zero actual admissions; bounded fallback reason attribution is required. New output APIs support same-store allocation-only virtual cursor ranges, ordered guarded class writes, one bounded preparation and actual backing-owner accounting. Owner-prefix/footer/InitialValues mutations conservatively fall back; no persisted group dependency license/discovery skip is claimed.

Source/caches preserved, no archive/Cargo overlapped measurement. Successful native compiler benchmark is not runtime validation.

