# Publication fixes, 2026-10-05

This records full-output attempts, not preparation-only compiler timings.
No Rust tests, DM tests, or DreamDaemon were run.

## Prior bounded measurements

The prototype executable preceding commit 98d9cf3627 used opt-level=1 for
dm-compiler/dm-compiled, one worker, a 2048 MiB process limit and a 300 s
whole-run deadline (five seconds reserved for cleanup). Both attempts failed
to produce a DMB, so subsequent edit cases were not measured.

| Run | Full baseline | Peak private memory | Logical reads | Logical writes |
| --- | ---: | ---: | ---: | ---: |
| A | timed out at 295.232 s | 546 MiB | 13.31 GB | 8.12 GB |
| B | timed out at 295.088 s | 901 MiB | 18.96 GB | 4.53 GB |

Receipts: E:/dmb-bench-publication-fixes-20261005-a/iteration.json and
E:/dmb-bench-publication-fixes-20261005-b/iteration.json.

Run B spent about 133 s recovering an existing resolved-declarations database
before later work. The first recovery attempt reached its next callback after
118 s and was rejected by its 30 s recovery budget; retry took about 14 s.
The 14 s retry alone is not the total startup recovery cost.

Run B declaration snapshot was 6.072 s; symbolic declaration model preparation
was 60.255 s. These nested phases are diagnostic evidence and must not be
presented as full compilation latency.

## Implemented after these measurements

- Batched source owner plans, groups and source heads under bounded admission.
- Removed the secondary JSON owner-plan cache; the semantic source DAG owns it.
- Enabled redb quick-repair allocator snapshots for durable transactions.
  Existing dirty databases still require their initial full recovery.
- Batched initializer physical range sealing (32 ranges, bounded admitted bytes).
- Removed duplicate typed-facet eligibility publication.

The executable must be rebuilt before measuring these combined fixes.
Next run uses a fresh project cache on C: to isolate legacy recovery. It is not
an isolated speed comparison against the older E: cache configuration.

## Combined-fixes fresh-cache measurement

Commit fe6520ef3f executable built successfully with Cargo -j1 (no tests).
The initial rebuild took8m05s with other user builds also active; a final
rebuild incorporated the late facet cleanup before benchmarking.

Fresh project-cache full baseline timed out at295.020s without a DMB.
Peak private memory778747904bytes; logical reads20.89GB, writes17.92GB.
Source expansion17.635s, preprocessing persistence101.137s, combined prepared
plus preprocessing persistence114.902s; nested timings are not additive.
Declaration snapshot15.030s; skeleton identity20.327s elapsed; default-plan
prefetch began24.968s into the compiler stage and did not complete by cutoff.

Receipt: .cache/bench-publication-20261005-a/iteration.json in this worktree.
The run proves memory stayed bounded but does not establish acceptable full
compilation speed or successful output. A same-executable disk-cache retry is
being measured separately. An additional readset recipe batching fix was
committed after this measurement and is not included in this executable.

### Same-executable retry B

Baseline returned a typed source failure after111.889s:
`source roster decode exceeds bound`. No DMB/RSC was produced, and edit cases were skipped.
This is a failure latency, not a successful compilation timing.
Receipt: .cache/bench-publication-20261005-b/iteration.json.
Peak private memory723968000bytes; reads4.80GB; writes3.73GB.

A roster-specific decoder allocation fix is under implementation. Generic
MessagePack budgeting charged every byte of digest arrays as a separately
allocated scalar, rejecting valid compact source rosters.

## Roster-corrected executable

Commit7f4617a253 built successfully with Cargo -j1 in6m21s.
Run C (new compiler cache fingerprint) still timed out at295s, reaching type
defaults. Combined preprocess/prepared persistence improved to68.139s; default
prefetch took149.281s. This is not full output success.

Same-executable retry D timed out at295.087s during type defaults. Combined
persistence4.949s; default-prefetch35.470s. Peak private memory1181282304bytes
(~1127MiB), reads22.69GB, writes10.93GB. No DMB/RSC and no edit timings.
Receipts: .cache/bench-publication-20261005-{c,d}/iteration.json.

Type-default trace showed repeated immutable metadata conflicts. A payload-only
metadata name does not account for differing exact owned dependency-group roots.
Further metadata identity fix is under implementation. The store-level addressed
map shard handoff batching committed after D is also not in that executable.

RunE: full-output baseline failed at295.047s; no DMB/RSC, edit cases skipped. Workers=1. Peak private=994672640bytes. Receipt .cache/bench-publication-20261005-e/iteration.json.

RunF: full-output baseline failed at295.058s; no DMB/RSC, edit cases skipped. Workers=1. Peak private=932159488bytes. Receipt .cache/bench-publication-20261005-f/iteration.json.

RunG: full-output baseline failed at295.167s; no DMB/RSC, edit cases skipped. Workers=2. Peak private=1278115840bytes. Receipt .cache/bench-publication-20261005-g/iteration.json.

G used two workers, same executable as F, with warmed disk artifacts. Its first
1024-owner window took16.880s, streamed1165279proofbytes; E first window
took38.027s and encoded135039203bytes. Different reuse and workers prevent an
isolated attribution. At21windows G still had cumulative ownerplan demand44.374s,
semantic plans17.805s, output emission119.209s. Full output remains unverified.
A receipt-priority route fix plus cross-source owner-plan read batching is next.

## Receipt-first owner demand and deferred-output admission

Runs H and I used executable b6ea6f685f, two workers, a 1536 MiB retained
budget, and a hard 2048 MiB process limit. Both hit the overall 295-second
compiler deadline. Neither produced DMB/RSC output; edit cases were skipped.
H used the new compiler fingerprint; I reused H's disk artifacts.

At 20 owner windows, I measured cumulative owner-plan demand 2.255s, semantic
plans 16.943s, prefetch 4.014s, and output emission 148.761s. G measured owner
plan demand 44.374s at 21 windows. These are overlapping phase measurements,
not full compilation timings or a controlled isolated speedup.
I peak private memory was 1263714304 bytes, reads 12150306589 bytes, writes
9873543849 bytes. Receipt: .cache/bench-publication-20261005-i/iteration.json.

I reported 13409 owner metadata fallbacks due to the fixed 4 MiB member-source
workspace. Raising the global retained budget did not fix this local account.
Pending output retains owner source leases until its cohort is sealed. The
admission fix seals prior output before the next owner at 1.5 MiB live member
workspace, preserving 2.5 MiB for scratch within the existing 4 MiB limit.
It does not increase the quota and does not finalize the current live scope.
Full-output impact is pending a new bounded benchmark.

## Owner-admission executable and next combined fixes

Run J used executable6b263bc1b4 (the earlier admission seal), two workers,
1536MiB retained and2048MiB hard process memory. It timed out at295.012s in
cold semantic publication, before owner output. Peak private784154624bytes;
reads19662828524bytes, writes14906955405bytes. No DMB/RSC or edit timings.

Same-executable retry K timed out at296.272s (deadline monitoring/termination
latency included). It completed semantic model construction from17.174s to
93.324s and began type defaults at102.083s. At nine1024-owner windows,
cumulative ownerplan demand1.475s, semanticplans9.905s, prefetch0.961s,
wire139.743s; nested finalization51.890s/2216calls. Pending admission seals
frequently contained one owner because total member workspace also included
optional cache-only leases. Shared scratch fallback still recurred later in
the run; initial low count did not establish a complete fix. Peak private
1232867328bytes; reads12452802057bytes, writes8978448759bytes.
Receipts: .cache/bench-publication-20261005-{j,k}/iteration.json.

Committed next fixes, not included in J/K:
- bounded genuinely-demanded changed-owner plan reads, original order and
  exact current descriptors retained; optional pressure uses scalar fallback;
- schema sites collected from frozen capture rows before typed-page sealing,
  avoiding a subsequent typed-row readback; bounded leases cover sites/keys;
- evict only cache-owned member facades before checking seal pressure;
  pending/active/escaped sources preserve their actual leases.

A combined Cargo-j1 build and full-output benchmark are pending. No Rust
unit tests, DM tests, or DreamDaemon were run. These failed attempts establish
bottlenecks, not a successful compilation time or completion of the project.

## Combined executable and lifecycle root causes

Combined source throughde58cfc91e built with Cargo-j1 in7m58s.
L(newcompilerfingerprint) timed out295.028s: semantic model complete234.538s,
42569owners composed47.279s,1339demanded batches47047routes,2scalar owners.
Type defaults started237.934s. Peakprivate991723520B,read21356877767B,
write16129537162B. Nooutput.
M(sameexe diskretry) timed out295.163s duringtypedefaults. After13windows,
ownerplan demand1.173s,semanticplans10.500s,prefetch5.574s,wire189.721s;
finalization45.647s/2148calls. Peakprivate1204670464B,reads30025722579B,
writes9871361539B. NoDMB/RSC; editcases skipped.
Receipts:.cache/bench-publication-20261005-{l,m}/iteration.json.

Important subsequent rootcause fixes, not included in L/M:
1.Mutable owner group selectors had been authored in a completed stage and
therefore marked immutable. Later selector updates correctly failed with
cannot-change-eligible-immutable-node. New explicit stage policy retains
Applied selector ownership but excludes it from immutable-result eligibility.
Newv4packed/v2publication namespaces isolate erroneouslyeligible oldselectors.
2.Generation selected-owner roster and every owner lease were retained until
complete generation, consuming the4MiB member workspace despite page flushes.
Now each Applied immutable page is retained by the generation, directly owns
immutable metadata roots, and releases the completed owner roster/leases.
Only compact page-key leases remain (~0.7MiB at2048pages). Headversion2 counts
accepted selection records rather than unique global roster entries.
3.Cold semantic publication logged~140MB logicalpayload across4312transactions;
~59s checkpoint time was nested within134s transaction time. This does not
prove an exact attribution of15GB OS-level physical writes. Derived checkpoint
windows now512commits/8MiBlogical/5sage; durability beforehandoff/close remains.
Freed-page bookkeeping/backingpages can grow betweencheckpoints: logicalwindow
is not a RAM limit. Benchmarks retain a2048MiB process cap.

Selector lookup roots remain protected; historical selector-closure reclamation
is not implemented by this lifecycle correction. Full-output success and new
checkpoint-policy memory/time effects remain pending measurement.

## Lifecycle measurements and mob lookup correction

Executable from source `1f352ff116` built in 8m35s with Cargo -j1.
Attempts N/O/P each used two workers, a 2048 MiB process limit, existing disk
caches, and one overall 300-second deadline. All failed to finish output:

| Attempt | Process seconds | Peak private bytes | Result |
| --- | ---: | ---: | --- |
| N, changed compiler fingerprint | 295.068 | 1031348224 | Type emission incomplete |
| O, same executable retry | 295.120 | 1229967360 | Type emission incomplete |
| P, same executable retry | 295.062 | 1155895296 | Type emission incomplete |

N completed semantic preparation at 197.899s and started type emission at
202.231s. O accumulated 150.392s in wire emission by its twelfth owner window;
P accumulated 120.932s by a window logged at 227.115s. These are nested stage
counters, not full compilation timings. In P, 1669 owner replays passed
preflight while 32 capture calls were recorded at that window. Those are
different counters and do not define a cache hit percentage. No DMB/RSC or
minimal-edit measurements were produced. Receipts are in
`.cache/bench-publication-20261005-{n,o,p}/iteration.json`.

Code inspection found an independent quadratic path: `mob_record_index`
linearly scanned the growing mob table for each ensure/parent refresh.
The physical output builder now owns an optional first-ID index. It consumes
the actual scalar mutation journal: appends extend the index, same-class
updates preserve it, and changed classes or invalid provenance rebuild it.
Snapshots start with an empty index. Admission pressure uses the exact old
scan; source errors still propagate. This removes repeated full table scans
in the normal admitted path. Its end-to-end effect is pending measurement.

The mob-index executable built in 6m49s. The next source change adds a lazy
ancestry projection to the same physical builder. Nine builtin classifications
share a membership mask. Actual class mutation journals and string-prefix
licenses authorize reuse; property-only writes preserve the mask, while changed
parent/path relationships invalidate their descendants through reverse links.
Sentinel IDs stop traversal explicitly. Unknown provenance resets the optional
index, and admission pressure retains the exact scalar path. Allocation is
bounded at 8 MiB and charged to the shared process budget. No runtime or Rust
tests have been run. Build and benchmark results for this change are pending.

Emission fingerprint coverage now includes `dm-output`, whose output producer
code had been omitted after migration. This deliberately invalidates affected
disk results on output producer changes rather than trusting stale receipts.

## Mob-only executable and next producer fixes

Q (changed executable) stopped at 295.042s without output. It completed default
plan prefetch at 202.470s and began type defaults at 207.122s. Peak private
memory was 1008541696 bytes; OS reads/writes were 23708398095/18015617239 bytes.
R (same executable) stopped at 295.454s without output. Snapshot completion was
5.474s, default prefetch completed at 44.964s, and type emission started at
49.767s. At the window logged at 184.195s, cumulative wire time was 110.006s,
incoming proof time 12.533s, finalization 39.184s across eight flush calls, and
capture 16.965s across 1650 calls. These counters overlap. Peak private memory
was 1202204672 bytes; OS reads/writes were 16607198590/13711865176 bytes. Neither
run produced DMB/RSC or edit timings. Receipts are in
`.cache/bench-publication-20261005-{q,r}/iteration.json`.

The source identity split extracts authored schemas and derivation helpers into
`declaration_source.rs`. Source plans/rosters use a conservatively scoped
semantic source fingerprint. Stable operation source addresses are separate
from emission-specific physical cache namespaces. Frontend structural caches
and resolved/builtin/physical recipes still use their existing emission
fingerprint. This preserves authored plans across output-only changes without
reusing old physical operation programs. Codegen changes remain conservative
source invalidations. The new namespace needs an initial population.

Inspection found repeated payload adoption around finalization: every sealed
owner separately acquired shared typed pages. A flush now carries one explicit
bounded output adopter. Exact source/target identities and page extents guard
receipt reuse; misses transfer in bounded batches and each owner still acquires
its own dependency closure. Typed and code receipt metadata share an 8 MiB
account. Build and full-output measurements for these changes are pending.

## Combined producer build and remaining work

The combined prototype executable built successfully in 4m21s after correcting
the extracted module's path attribute. S stopped at 295.052s without DMB/RSC.
Default-plan prefetch completed at 162.843s and type emission began at 166.257s.
At 249.662s, overlapping counters reported wire 81.166s, finalization 51.947s
and capture 38.525s. Peak private memory was 1045094400 bytes; OS reads/writes
were 28769523359/22377933131 bytes. The actual physical class count was 44055,
so the reserved parent-ID boundary was not the cause of this run's slowdown.

The same-executable T retry stopped at 295.380s without DMB/RSC. Default-plan
prefetch completed at 38.610s. At 258.087s, overlapping counters reported wire
148.441s, operation prefetch 54.436s, finalization 29.375s and capture 14.301s.
Peak private memory was 1210593280 bytes; OS reads/writes were
20219773276/16866928278 bytes. Edit cases did not run.
Inspection identifies two remaining repeated-work paths: inherited field
projections duplicate variable/name observations, and owner-group prefetch
retains source ownership through numerous small per-owner transactions.
Producer-validated field reuse and cohort ownership transfer are being
implemented. No full-output or edit-speed improvement is claimed yet.

Source publication now batches up to 64 roots, matching the existing atomic
pin limit. The 128-parent-row queue, 2 MiB pending payload, stage and admission
limits remain enforced; ownership is still acquired after Applied publication
and before stage release. This change has not yet been built or measured.

## Field observations and ownership cohort executable

The f23aa28490 prototype executable built successfully in 5m47s. U stopped at
295.412s without DMB/RSC. This executable's source-publication change invalidated
the conservatively scoped semantic namespace, so U populated semantic caches;
it retained preprocessing/resource caches and was not an all-empty cold run.
Default prefetch completed at 148.444s. The first type window completed at
174.804s (22.002s cumulative wire). At 254.024s, overlapping totals were wire
98.814s, operation prefetch 0.269s, finalization 59.164s, capture 43.998s.
The cold operation-prefetch result is not a cached-owner handoff measurement.
Peak private memory was 1050324992 bytes; OS reads/writes were
29210695327/22756694575 bytes. Same-executable V measures populated-cache reuse.

Committed follow-on work, not yet built: member readers prepare privately and
transfer at most 32 owners/64 page witnesses together before exposing facades;
typed-identity memo invalidation skips finite windows on exact nonintersection;
window traces expose nested group preparation, type emission and direct owner
publication time. No runtime or Rust tests have been run. Full-output speed
remains unverified and compilation is not yet working within the deadline.

V (same executable and cache) stopped at 295.048s without output. Default
prefetch completed at 33.801s. The first owner prefetch took 8.225s versus
11.704s in T, but the first wire window took 27.850s versus 20.110s. At
242.007s, cumulative wire was 167.263s and operation prefetch 35.601s, with
25.750s finalization and 18.215s capture. At the corresponding six-prefetch
window in T, wire was 100.201s and prefetch 52.237s. These are sequential
real-project attempts with evolving cache state, not isolated microbenchmarks.
The whole result remains a regression, despite the smaller prefetch cost.
Peak private memory was 1157165056 bytes; OS reads/writes were
12040835888/16967602856 bytes. Edit cases did not run.

The next frozen source includes the member cohort and typed memo fast gate,
plus a source-validated resident pair projection that skips optional persistent
facet publication for actual resident/staged lists. Owned disk handles keep
the existing authenticated facet path. The existing field trace now counts
actual variable-observation hits and misses. Build/measurements are pending.

## Bounded member-reader and resident-facet executable

The next prototype build succeeded in 5m22s. W stopped at 295.059s without
DMB/RSC. Semantic fingerprint inputs are unchanged from f23aa28490 to
29f1660d0f; physical emission namespaces changed. Default prefetch completed
at 77.193s. Its first two operation-prefetch windows were 0.044s/0.069s with
zero/one traced store transaction, consistent with cold physical misses rather
than a measurement of positive cached ownership transfer. The first wire
window took 18.939s. At 258.702s, 17408 owners had been emitted; nested totals
included emit_total 130.357s, owner_finish 63.172s, emit_receipts 40.348s,
window_flush 33.516s, setup 11.375s and members 9.136s. These overlap, including
receipt capture that flushes queued output under admission pressure.

A sampled later trace recorded 900527 variable-observation hits and 12837
misses (98.6% hits). Reuse is active. The sampled later window added 6.575s of
owner finalization and only 0.158s receipt capture, identifying synchronous
owner publication as the next bottleneck. Metadata/selectors already batch;
member-page capture still writes and retains fresh pages per owner. Child-page
publication batching is being implemented before parent metadata/selection.

W peak private memory was 1365659648 bytes; OS reads/writes were
25042608425/18788500911 bytes. No edit cases ran. X is the same-executable warm
comparison. No successful end-to-end or iteration-speed result is claimed.

X stopped at 295.054s without output. Peak private memory was 1122983936 bytes;
OS reads/writes were 11120339195/15038496139 bytes. First prefetch took 8.057s
across 2713 traced store transactions; second took 14.094s across 5390.
Singleton payload witness/pin operations dominate the counts. At 247.305s,
5120 owners had completed with emit_total 137.717s, setup 16.057s, receipt
capture 17.781s and owner_finish 0.077s. The unclassified pre-setup work is now
separately instrumented as owner admission and activation.

The pipeline formerly prefetched 1024 owners before consuming them despite a
4 MiB member workspace and 32 MiB group cache. The next prototype schedules
32-owner producer/consumer windows, keeping all byte-pressure guards. Physical
payload source binding has one shared scalar/cohort core: bounded exact keys,
SHA witnesses and grouped pins are authenticated before attaching authority.
Direct-publication batching also groups actual member-page writes before
facades and parent metadata; its final review/build are pending. These changes
are not yet measured, and no successful output is claimed.

## Y: bounded owner publication and payload binding

Compiler source 0b6d539bbe built successfully with Cargo -j1 in 5m27s after repairing a private-field accounting accessor. Y ran the resulting executable (SHA b0a901c47fe3208235ab2cc30dc96ba12f2baab69a3bd74da545678b07950b77) with two workers, 2048 MiB process limit and 1536 MiB retained budget. It stopped at 295.071 s without DMB/RSC output. Peak private memory was 1384251392 bytes; OS read/write counts were 27589556812/19947401218 bytes. No edit cases ran.

Declaration snapshot completed at 20.018 s; type defaults began at 82.411 s. At 262.201 s, 23520 owners had been emitted with cumulative wire time 147.986 s. Nested counters: window_flush 94.173 s/735, emit_total 52.345 s, owner_finish 7.892 s, owner_admission 7.627 s, owner_activation 2.082 s. These counters overlap and are not a partition. Storage publication remains dominant; this is not a successful end-to-end benchmark.

The next source change raises the scheduling window from 32 to 64 while retaining byte-pressure guards and internal 32-owner storage cohorts. A separate unsuccessful-trim watermark retries on cache mutations, owner cleanup and at least every sixteen unchanged calls. Neither change is included in Y. Z uses the exact same executable as Y to measure warmed-cache behavior before rebuilding again.

Z used the exact Y executable and populated disk cache. It also stopped at 295.071 s without output or edit measurements. Peak private memory was 1195266048 bytes; OS reads/writes were 12901271598/16349037170 bytes. At 265.878 s, 18656 owners had completed. Nested counters show owner_activation 79.890 s/11571, versus window_flush 14.800 s/583 and owner_finish 0.061 s. The warm path is dominated by activation, distinct from the cold physical publication cost in Y. Static review identifies singleton restore after prefetched owner eviction as the expensive branch; bounded authenticated prefetch-to-activation retention is being implemented with optional pressure release. Grouped payload leaf adoption and seal/storage boundary separation are also in progress. No successful full output or iteration-speed improvement is claimed.

AA: source 2d94aa29d6 built in 3m58s after fixing an atomic Ordering import. The full attempt stopped at 295.066s without output. Peak private memory was 1398042624 bytes; reads/writes 26360153433/18816141621. At 256.400s, 23616 owners had completed: nested window_flush57.234s/369, owner_finish17.414s, owner_admission9.839s, activation3.138s. Cold physical misses give zero prefetch handoff hits; the handoff's warm effect has not been measured.

At matched1664-owner markers, declaration-operation transactions fell only2.1% (13460 to13174) against Y. A fresh VerifiedCodeHandle has source=None; the initial grouped adopter routed its entire range through scalar fallback. Therefore normal fresh output bypassed most batching. Commit4b7a7e7792 removes that bypass: typed references always group, and fresh code windows group only with the exact same CodeObjectStore producer Arc. That correction is being rebuilt. Next cold run uses an isolated empty cache, preserving the existing cache and logs. No end-to-end success is claimed.

AB: corrected fresh-payload grouping build succeeded in5m09s. This run used an isolated empty cache. It stopped at296.251s (including deadline cleanup) with no output/editcases; peak private1231822848 bytes, OS reads/writes31115512838/25673321783. Discovery/preparation99.185s included preprocessing persistence66.366s for5610paths and9383parts transactions. Bootstrap snapshot9.893s; default-prefetch began at+18.442s. At bootstrap+173.851s,18816owners had completed; nested window_flush11.748s/294, owner_finish7.723s, emit33.641s, activation.572s. Fresh publication is substantially cheaper than AA's measured flush path, but this is still a failed whole-build attempt, not an end-to-end improvement claim.

Cold preprocessing raw input roots are being batched within the existing64object/1MiB workspace before dependent metadata publication. A crash-reclaimable protection registry is being added for newly registered stage/pin roots under actual OS lifetime locks. Existing unregistered roots cannot safely be reclaimed automatically and remain protected. AC reuses the exact AB executable and its populated cache; these new source changes are not included in AC.

AC/AD/AE: no full output completed. AC (warm64-owner prefetch) stopped295.051s, peak1118068736 bytes; atbootstrap253.669s only7424owners, activation85.273s. AD (newrecovery/preprocess batch, sourcecache invalidated byStorefingerprint, inner8 cadence) stopped295.671s, peak1194565632 bytes; preprocessing persistence31.512s, type-default start135.911s. AE exactsame executable warmed disk cache stopped295.080s, peak1327706112 bytes. AE discovery22.625s/persistence2.357s; defaultstart59.893s; final27584-owner marker showed operationprefetch123.058s, wire73.653s, setup18.669s, activation14.144s, flush6.559s. Handoff1386hits/19113misses. AE progresses substantially farther than AC but remains an unsuccessful full compile.

AE prefetch intervals sum97.405s; traced transactions24.953s, nested checkpoints~2.13s. Checkpoint tuning is not the main explanation. Another~25.6s lies before the current prefetch marker (queued publication drain), and~72s inside the interval remains packed-read/verification/framing/decode/binding work requiring subphase counters. Diagnostics are being added. Semantic source identity now separates publication transport and an explicit persisted Store contract; physical emission fingerprint stays comprehensive. Producer-issued initial append checkpoints remove two inherited-prefix payload walks when admitted, with exact fallback for unsupported sources. These latest changes are not yet benchmarked.

## AF / AG: measured ownership-selection bottleneck

Executable source: 3ab5920c88. Both whole-output attempts stopped at the 295-second child deadline (300-second overall limit), without a DMB/RSC generation. Neither reached edit cases.

AF rebuilt source-plan namespaces after the semantic fingerprint partition. Default-plan prefetch took 117.600 seconds (21.047 to 138.647 on the bootstrap clock). Source-store transactions totaled 84.787 seconds; their 37.147 seconds of checkpoints are nested, not additional. Its operation prefetch mostly found no existing output; publication-drain time reached 46.963 seconds. This is not a warm restoration result.

AG repeated the exact executable/cache. Process time was 295.067 seconds. The last completed owner window contained 24,512 owners, at bootstrap 264.329 seconds. Operation prefetch subphase totals: selector reads 5.874 seconds, metadata reads 3.270, selection/ownership handoff 77.446, decode/validation 9.665, member preparation 1.024, finish 7.842 (including payload binding 3.255 and member handoff 4.493), cache admission 0.080, and publication drain 18.818. These nested counters identify ownership selection as the largest restoration cost; they are not a partition of whole build time.

Changes committed after this executable: repeated owner activations retain the same bounded prefetch handoff; the decoded metadata lease attaches before sharing rather than forcing a deep clone; cache-only sources are evicted before handoffs; fragment encoding no longer reserves space for words excluded from its encoding, and adoption sizing avoids cloning handles. These changes have not yet been benchmarked. Bounded generation-owned receipt deduplication and large-source publication cohorts are in progress. There is still no successful whole DeepQuarry output or verified iteration timing.

## AH: cold producer relocation and cohort measurements

Executable source: 6b27cd8fee (successful interface check 37.04 seconds; executable build 6m08s). The whole-output attempt again reached the child cap without DMB/RSC or edit measurements. Last completed type window: 16,832 owners at bootstrap 251.250 seconds. Cold source-plan prefetch was 115.194 seconds versus AF 117.600; transactions 4,326 versus 4,483, transaction time 83.999 versus 84.787, with checkpoint time 34.476 versus 37.147 nested. The large-source cohort removes a real but relatively small part of cold publication; it does not solve the dominant cold cost.

The warm AG evidence instead identifies repeated empty-map binding: 5,974 singleton pin transactions, 5,973 of identical encoded size. Exact shared reader reuse (bfee6631e1) passed its compile check in 42.71 seconds and awaits executable measurement. No claim of complete output or successful migration performance is warranted yet.

## AI / AJ: reader reuse and hidden durability bypass

Executable source bfee6631e1: compile check 42.71 seconds; executable build 6m26s. AI and its exact-executable repeat AJ both stopped at the child cap without a DMB/RSC generation. AI source-plan prefetch took 95.995 seconds and reported 701 exact empty-reader reuses. AJ prefetch took 21.123 seconds (15.882 to 37.005), versus AG 40.627; it reported 5,776 reader reuses. Reuse count is not old-namespace cache acceptance: namespaces retain the semantic fingerprint and the shared map descriptor is authenticated independently.

AJ process time: 295.400 seconds. Last completed type window: 29,888 owners at bootstrap 262.645 seconds. Peak private memory: 1,121,218,560 bytes. Operation prefetch cumulative totals: selector 6.758 seconds, metadata 3.448, ownership selection 86.628, decode 9.794, finish 8.148 (binding 3.278 and handoff 4.787 nested), publication drain 24.575. Four-page lifecycle batching did not eliminate the main selection cost.

Review found the specific bypass: ProducerStage::retain_matching_named committed its own redb transaction with Immediate durability, outside Session checkpoint accounting. e50bdd6180 routes these exact receipt handoffs through the generic Session transaction callback. Changed writes participate in bounded checkpoint accounting; unchanged snapshots abort; exact HEAD validation and post-commit ownership-delta ordering remain. fc9829e231 also prevents every inner-eight-owner prefetch from draining unrelated pending publication rows. Both await executable measurement. No successful end-to-end or edit latency is claimed.

## AK / AL and Store working-set experiment

Executable source e50bdd6180 plus selective queue drains: check 38.47 seconds; build 6m48s. AK and its repeat AL reached the child cap without output. AK last completed window: 41,216 owners; AL: 43,456. Receipt ownership now uses Session checkpoints; at the AL 1,200-prefetch-window mark selection totaled 6.601 seconds. AL still spent 59.091 seconds in replay setup by its last owner window, motivating a producer-prefix proof rather than growing recipe retention/reconstruction.

The global Store cache pool holds64MiB. With16MiB defaults it cannot retain the observed five-database working set. cbf95886f0 changes default leases to8MiB and adds once-process DM_STORE_CACHE_MIB=1..16; explicit limits stay unchanged. Check39.59 seconds; build6m47s. AM at8MiB also stopped without output (39,936 owners at bootstrap262.274 seconds). At the equal9,856-owner boundary AK→AM opens393→72, pressure closes355→12, checkpoints224→61, but checkpoint time32.044→31.153 seconds. Thus churn reduction is real; elapsed speed improvement is not established by these counters.

f188059c38 replaces the initial-prefix recipe checkpoint with the existing branch-sensitive RowVersions producer facet. Resident and addressed lists obtain fixed-size proofs; all audited nonappend writes, prepends, replacement, relocation and mutable borrowing revoke them. Compiler suffix semantic validation remains. Two independent mutation/provenance reviews passed; compile check31.02 seconds. Executable measurement remains pending; no end-to-end or edit success is claimed.

## AN / AO: append-prefix proof and remaining costs

AN used f188059c38 with 8 MiB Store cache leases. Cargo check passed in 31.02 seconds; the executable build took 4m56s. Both AN and the identical executable/cache repeat AO reached the five-minute harness limit without DMB/RSC output; no edit latencies are available.

AN's last completed window contained 43,072 declaration occurrences. Nested emission totals were setup 11.207 seconds, owner finish 67.536 seconds, and window flush 22.694 seconds. The operation Store performed 35 durable checkpoints taking 51.803 seconds, nested within publication work. These are redb allocator snapshots and durable flushes, not unaccounted per-owner Immediate commits.

AO's last completed window contained 38,912 declaration occurrences at bootstrap 260.348 seconds. Nested totals were setup 46.091 seconds, owner activation 26.721 seconds, owner finish 0.140 seconds, and window flush 2.073 seconds. Cache reuse largely avoids publication, but decoding, source ownership, and replay validation remain substantial. Comparing these partial windows does not establish an end-to-end speed improvement.

Subsequent committed changes reuse immutable projection capacity charges (2f6c9504ee), avoid duplicate exact-cursor string validation (6b000dbc81), reuse same-transaction verified delete HEADs within a bounded optional cache (ba7c3a4e37), and use producer class-row licenses for ancestry reads while retaining parent recursion (4b35152395). Their executable measurements are pending. No tests or runtime were run.

## AP / AQ / AR: quiet runs and ownership frontier

Source198f95b7e5 passed Cargo check in41.80 seconds and built in6m17s.9efb38033f added DM_BENCH_TRACE=0; the helper-only rebuild took4.94 seconds and does not change compiler fingerprints. AP and AQ disabled detailed tracing. Both used two workers,8MiB Store caches and the same2048MiB hard /1536MiB retained memory settings. The common executable and populated cache were then used by AR with Store aggregate tracing.

| Run | Outcome/process seconds | Peak private bytes | OS read bytes | OS write bytes |
| --- | --- | ---: | ---: | ---: |
| AP | capped without output /296.326 |1156546560|41462956453|29746033612|
| AQ | capped without output /295.035 |1163296768|32083600486|20848940635|
| AR | capped without output /296.486 |1145376768|26668811881|18454521273|

AR reached41,536 declaration occurrences at bootstrap263.976 seconds, still in type-default emission. Nested setup totaled55.073 seconds, activation19.952, owner finish11.459 and window flush5.271. Prefetch reports selector19.810, metadata9.715, selection21.405, decode35.893, and finish25.933 seconds. These are not disjoint: decode includes admission-triggered cohort finishing; finish includes binding6.730 and handoff19.011. Header-only handoff is active (23,338 hits,7,567 misses; zero no-output declines), but full output remains unachieved. No edit measurements or full compilation improvement is claimed.

Store review identified a retention defect: fingerprinted scoped alias families permanently retain old generations, and ordinary eligible-head/page/payload collectors ran only through explicit maintenance.4ca0bd0d36 adds a bounded process-admitted startup maintenance step with persisted cursors, exact ownership guards and Session-accounted commits.81f36e87ae adds exact current-scope historical alias retirement after a successful replacement, preserving live pins. Compiler consumers are migrating to stable project/config aliases; result namespaces remain fingerprinted. These changes are not yet built or benchmarked. Physical redb file size is capacity, not proof of live-data size; ordinary GC makes pages reusable and does not promise file shrinkage.

## AS: reader epochs and bounded cache collection

Executable source49cc1ca141 passed Cargo check in36.77 seconds and built in5m29s. AS used two workers and the existing cache, but compiler fingerprint changes required source/owner cache population. It stopped at295.057 seconds without DMB/RSC output. Peak private bytes1140707328; OS read39736619347 bytes and write28464340602 bytes. Source-plan prefetch ran from bootstrap24.796 to131.976 seconds. Last completed emission window:19584 declarations at258.987 seconds. Nested setup9.144 seconds, owner finish41.879 and window flush13.377. These overlap and are not an end-to-end speed improvement. AT repeats the exact executable/cache to separate population from reuse.

Subsequent committed changes reuse currently validated ancestry before flattening (4de9f1d785), certify an accepted immutable parent's actual child closure and avoid redundant child ownership writes while retaining page checks (a52cd2a281/a1aba1427b), and isolate receiver-independent inherited-list proof reuse (60b4c91730). Aggregate close-reason/cache-peak counters (138ac2e861) will distinguish pressure from idle/compatibility lease churn. Their executable measurements remain pending. No Rust tests, DM tests or runtime were run.

## AT: exact executable/cache repeat

AT repeated AS's executable/cache with the same limits and reached296.501 seconds without output. Source-plan prefetch improved from107.180 to28.627 seconds (bootstrap13.558 to42.185). The last complete window contained34304 declarations at257.909 seconds, with nested setup36.785, activation16.294, owner finish36.227 and window flush10.728 seconds. Peak private1178587136 bytes; OS read33012798305 and write21642088641 bytes. Cache reuse reduced preparation cost but did not yield a complete compiler result. No edit timings are available. The AS/AT namespace had only partially populated owner results after the capped AS run; this is not a fully warm successful-generation benchmark.

## AU: parent-closure batch and allocator-snapshot diagnostic

Source8373de51a8 passed Cargo check in38.50 seconds; executable build5m40s. AU ran with DM_STORE_QUICK_REPAIR=0 (Immediate durability and two-phase commit remain enabled), plus accepted-parent page/map ownership, validated ancestry reuse, and isolated inherited-list proofs. New compiler semantic namespaces required population. It stopped at295.050 seconds without output; peak private1162911744 bytes, OS read43486713463 and write31245712382 bytes. Source-plan prefetch102.199 seconds (24.656 to126.855). Last complete window23488 declarations; nested setup9.660, owner finish51.043, window flush12.900 seconds. This combined cold-population result does not isolate snapshot policy or establish full speed improvement. Normal default remains quick-repair snapshots enabled.

New aggregate counters found cachepeak64MiB and close reasons:53 idle,40 compatibility,11 pressure,69 access-error,2 last-owner. The normal error policy was discarding connections even after clean callback guard/admission/cancellation aborts. e0f6cca69c marks only those known clean transaction exits and returns original errors unchanged; backend/checkpoint/commit and required-source failures retain prior treatment. This operational change preserves emission/source identities. A bounded idle-retention experiment keeps the same cache cap, request handoff and compatibility limit. Measurements pending. Roster reuse and finer list counters are drafted outside live code until current same-namespace costs are measured.

## AV: healthy connection retention

Sourcef035940f3b passed Cargo check37.04 seconds and executable build5m29s. AV preserved AU's semantic/output namespaces and quick-repair0 diagnostic, changing clean transaction abort handling and idle retention. It stopped295.044 seconds without output. Peak private1185796096 bytes, OS read36090267483 and write23168220154 bytes. Source-plan prefetch21.829 seconds (11.193 to33.022). Last complete window38784 declarations; nested setup45.686, activation12.769, owner finish37.508 and flush10.066 seconds. Cache population differs from AU; these partial windows do not establish successful whole-build speed.

Measured close reasons:access-error0 (AU69),idle5,compatibility111,pressure12,last-owner2; cache peak64MiB. Review matched every AU69 error exactly to protected collector roots54 plus abandoned-protection blocked records15. Those were clean failed callbacks before commit, not backend failures. Existing trace's committed_here=true means Store owns the transaction, not that a failed transaction committed.10a8dd4586 adds a strictly bounded process cache-pool diagnostic64..256MiB, default64; next measurement will compare a128MiB pool with16MiB database caches. No runtime/tests run; still no DMB/RSC or edit latency.

## AW: larger bounded cache and replay defect

Source10a8dd4586 passed Cargo check39.49 seconds and built in5m52s. AW used16MiB database caches within a128MiB process pool, two workers, quick-repair0, and the existing partially populated cache. It stopped295.053 seconds without DMB/RSC output. Peak private1123115008 bytes; OS read31581818530 and write15452153272 bytes. Source-plan prefetch2.365 seconds. Last complete window39616 declarations; nested setup80.017, activation12.974, owner finish3.373 and flush1.160 seconds. Different cache population prevents attributing these partial-window changes solely to cache size. Normal defaults remain8MiB/64MiB and quick-repair1.

Review found three replay preflights calling list_mut only to check availability, discarding the mutable borrow. This materialized growing addressed lists and revoked their append-prefix proofs.481f192ad6 replaces those checks with fallible immutable list_len and preserves required-source failures. e7038fb1f3 batches32 owners within existing admission and metadata bounds. Their Cargo check passed20.64 seconds; executable measurement is pending. No whole-build speed improvement, output success or edit latency is claimed.

## AX: immutable replay preflight and 32-owner batches

The executable built in3m47s (SHA256778011ffd7d368533ff398bdd390aaf17dc7796bdca5c7b61aa6e2ab6ebb7284). AX kept AW diagnostic settings16MiB/128MiB/quick-repair0. It stopped295.028 seconds without DMB/RSC output. Peak private1300627456 bytes; OS read34714106713 and write25271281820 bytes. Last complete window41472 declaration occurrences at bootstrap256.648 seconds. Nested replay setup11.312 seconds, owner finish69.426, window flush18.868 and member emission25.839 seconds. The replay setup bottleneck dropped substantially from AW80.017 seconds across39616 declarations, but a changed emission namespace required owner-cache population. This does not establish end-to-end speed; AY repeats this exact executable/cache. Subsequent source-roster reuse, stage-policy contracts, producer-backed generic extension, required-source error propagation, accepted-group reuse and resident-width proofs are committed but not yet executable-measured. No tests/runtime were run.

## AY: same executable warm repeat exposes remaining global work

AY repeated AX exact executable/cache and diagnostic settings. It stopped295.037 seconds without output. Peak private1052631040 bytes; OS read33498431737 and write16644525084 bytes. Last complete window29696 declarations at bootstrap247.648 seconds; nested setup61.376, activation52.866, group composition12.654, finish0.216 and flush12.325 seconds. Thus warm publication largely disappears, but owner preparation remains expensive; immutable preflight fixes alone do not resolve the full regression. No whole-build or edit timing is available.

Review identifies full binding field projection rebuilds for each distinct appended physical list, including hundreds of cached variable observations and full name/witness copying/hashing per owner. The next producer API carries actual immutable/resident append-base proof and suffix into projection composition, preserving exact physical IDs and digest framing. AX Store aggregates also recorded248MB logical writes but25.27GB process writes, with77.7 seconds in148 nested checkpoints; small redb dirty-write cache pressure and compatibility handoffs can amplify COW traffic.4116580f97 suppresses exact unchanged packed-page inventory writes. These observations do not individually apportion all physical IO. No tests/runtime were run.

## AZ: first population after stage-policy migration

Committed producer-reuse batch passed Cargo check38.40 seconds and executable build5m38s (SHA256de66e783d7359a20b875b8ade7ec033b14cbe06804ccf03a0e4e6808d8e13984). AZ used the existing diagnostic settings and reached297.964 process seconds including forced-stop cleanup, without output. Peak private1172733952 bytes; OS read47288956255 and write28263117427 bytes. Stage-policy/source-producer changes reset semantic namespaces once; source-plan prefetch103.611 seconds (bootstrap23.848 to127.459). Last complete window21120 declarations at246.899 seconds; nested setup10.876, finish40.481, flush14.895 and activation1.681 seconds. This population run supplies neither warm nor full iteration timings.

Managed-lease diagnostic59aa164b2c is committed but absent from this executable. Quick-repair0 clean-close review found redb's destructor may create an extra durable allocator snapshot outside Store checkpoint counters; clean reopens do not inherently force full repair. No tests/runtime were run. A previously suggested missing identity adapter was an inspection error: the existing WireImageBuilder override was present all along; the duplicate was removed and no such fix is claimed.

## BA: append composition and managed-lease diagnostic

Source3b7e3fde26 plus indexed variable cache/managed leases passed Cargo check36.10 seconds and built in5m33s (SHA2561537ae9212adf3775e445a4f82884a1d778bd0ffc7dadfd489e0a748e04f849e). BA used16MiB/128MiB caches, managed leases1 and normal quick-repair1. It stopped295.038 seconds without output. Peak private1335062528 bytes; OS read40268419394 and write21366103610 bytes. Source-plan prefetch3.882 seconds (24.911 to28.793). Last complete window35136 declarations at207.999 seconds; nested setup11.936, finish67.983, flush23.713 and activation3.530 seconds. New emission namespace required owner population; no whole-build speed is established.

Compatibility closes were0, confirming managed mode active; idle/pressure closes remain. At one intermediate window the component cache recorded530147 hits,364772 absent lookups,0 invalid/denied and363748 evictions; these prove actual reuse, not full speed. BB repeats exact executable/cache.74050cacbd one-source pressure eviction is committed but absent from BA/BB executable. Persistent binding vectors/factory plumbing remain outside-tree prototypes. No tests/runtime were run.

## BB: same executable repeat still exceeds cap

BB repeated BA's exact executable/cache and managed1/quick-repair1 settings. It stopped295.056 seconds without output. Peak private1146081280 bytes; OS read29819486509 and write18697276341 bytes. Last complete window32192 declarations at bootstrap267.193 seconds; nested setup63.695, activation53.139, composition11.415, finish0.240, flush10.382 and member emission15.978 seconds. These overlapping timers identify remaining preparation/source activation costs; they are not additive. There is still no successful full build or edit timing.

The next frozen batch includes one-source pressure eviction rather than discarding the whole lookahead window, the remaining compiler override appends migrated to producer extension, startup-origin trace markers, and append reuse outcome counters. Persistent binding vectors remain outside live source because their allocation bound is not certified. No tests/runtime were run.

## BC: explicit managed factory population and append issuer coverage

Coherent source0757ce32d9 passed Cargo check50.04s and built6m43s; executableSHA256eaa9459795e7d398266ad6c01e9f74f2180ff4125f768747624749f3ab0262cc. BC used16MiB/128MiB caches, quick-repair1, diagnosticmanaged0, and explicit compiler managed factories. It stopped295.119s without output. Peak private1225510912 bytes; OS read36991102863/write26312374206 bytes. Physical compiler began66.273s after request start; source namespaces required population. Last complete window17024 declarations at bootstrap227.687s; nested setup10.985s (header capture10.381s), activation1.272s, finish33.990s, flush12.410s. No successful whole-build/edit timing is established.

Append counters revealed growing defining-variable lists repeatedly deriving complete projections with append_parts_offered=0. Actual producer checkpoints are minted only by append_copy, used for inherited Overrides; defining-variable lists extend the same ID in place and never get a checkpoint. An explicit successful-projection checkpoint and bounded shared segments are being drafted outside live source. The next exact executable/cache repeat is BD. No tests/runtime were run.

## BD: exact repeat isolates warm setup

BD repeated BC exact executable/cache/settings. It stopped295.073s without output; peak private1221697536 bytes, OS read31947214752/write21765847203 bytes. Physical compiler began35.717s after request start. Last complete window32128 declarations at bootstrap258.295s; nested setup41.868s splits into header capture20.351s and member replay20.126s (class lookup0.100s, refresh0.246s, inheritedreceipt0.965s); activation27.181s, finish39.093s, flush22.325s. Compared with older fully cached windows, this run has a partially populated result namespace; no successful whole-build speedup or edit time is claimed.

At final observed prefetch: handoff_hits6928, pressure_drops3633, window_drops6728, durable_demand_reads3970/hits3572. Scratch admission still evicts prefetched sources before completing pending decoder cohorts; the next reviewed patch releases pending decode/witness leases first. The next batch also introduces observed defining-list checkpoints, admitted flat shared binding segments, resident exact-identity memoization, and an owned transaction combining fresh member pages with parent metadata/selectors. No tests/runtime were run.

## BE/BF: observed append checkpoints and bounded shared projections

Sourcedbf827dedd/41ed96c717 passed Cargo check29.14s and built4m42s; executableSHA25696425e0cdec66ec004fdccdfa2e01b21ba76ba4ef43bf209eef894905ef28dda. BE kept16MiB/128MiB/quickrepair1/diagnosticmanaged0. It stopped295.916s without output; peak private1301028864 bytes, OS read31959145831/write22514883359 bytes. Physical compiler started31.290s; default prefetch26.482→79.610s (53.128s). Last complete window34112 declarations at bootstrap261.214s; nested setup11.880s, activation3.219s, finish74.693s, flush23.860s. A streaming projection counter snapshot recorded1911 offered append receipts,1418 reused,491 guard declines and2 pressure declines: the defining-list accelerator is now actually used. These counters are summed per-Build reports, not one last report.

BF exact executable/cache repeat stopped295.597s without output. Peak private1227296768 bytes; OS read30996666728/write21319134206 bytes. Last complete window47104 declaration occurrences at bootstrap264.571s (not47104 unique types); setup65.456s comprised headercapture23.031s/memberreplay39.732s, activation7.826s, finish40.668s, flush15.551s. Thus the new batch progresses further within cap, but there is still NO successful DMB/RSC or edit latency. Population differs from older namespace measurements; no complete speedup is claimed.

Next concrete fixes: shared header-only projection removes discarded default-expression/cache work from source owner/global planning; exact content keys let receiver-independent inherited-list proofs cross fresh numeric list IDs. Receiver-dependent Declarations/InitialValues retain scoped keys/guards. No Rust tests, DM tests or runtime were run.

## BG: shared declaration headers and receiver-independent list proofs

Source 7846386f1a/4a871fa83d/6b502aed00 passed Cargo check in 21.52 s and built in 3 m 22 s. Executable SHA256 d45e7262504110823c943c5136f4f6ed4737cbaad0f96115a40021d896316c00. BG used 16 MiB per database and a 256 MiB shared pool, with the same two workers, 2048 MiB process limit and 300 s overall deadline. It stopped at 295.042 s without output; peak private bytes 1235701760, OS read bytes 41030290462 and write bytes 31344346755. Physical compilation began 31.141 s after request start. Source namespace population took about 96 s. This is not an empty-cache cold measurement.

The new cumulative output counters reached reused=1, missed=4897, recorded=3533; all replay refusals were template_absent in this newly fingerprinted namespace. Recorded counts represent capture/publication attempts, not unique owners or guaranteed durable templates. A same-executable repeat (BH) is required to assess warm reuse. Static retention review found Applied mutable owner selectors protect their metadata/member/output closure even before complete generation publication; unfinished private queue suffixes are lost on termination, but completed prefix artifacts remain reusable.

## BH: same executable confirms reuse and isolates validation failures

BH stopped at 295.040 s without output. Peak private bytes 1263235072; OS read bytes 32574036337 and write bytes 21808162406. Physical compilation began 26.375 s after request start; default plan prefetch took 20.919 s (bootstrap 11.987 to 32.906). Last complete window reached 39104 declaration occurrences at bootstrap 267.497 s. Nested setup 59.658 s included header capture 24.127 s and member replay 33.648 s; activation 7.550 s, finish 38.653 s and flush 25.392 s. These are nested times, not additive stage totals.

Output replay reused 2068 templates and missed 4339: template_absent=3333, physical_preflight=991, incoming_semantic=4 and class_projection=11. Thus completed partial-run cache entries are reusable; the 991 physical preflight failures are a concrete unresolved accelerator bottleneck. Commit fd75aa1450 propagates marked required read errors and adds bounded exact-error diagnostics for these failures. Commit 0e717667b0 preserves accepted compact source frontiers on unchanged restoration instead of rereading all full source rosters. Changed composition still uses required descriptor hydration; this narrow fix does not establish complete incremental structural edits. No successful DMB/RSC or edit latency is claimed, and no tests or runtime were run.

## BI/BJ: exact prefix refusal identified

Source 57aac2352f/0e717667b0 passed Cargo check in 20.75 s and built in 3 m 25 s. BI stopped at 295.620 s without output, peak private 1191600128 bytes, read 36614044702/write 27841034829 bytes. Its changed source namespace populated default plans in 102.755 s (bootstrap26.725→129.480); last complete window19392 declarations at258.926 s. This is namespace population, not a clean-cache benchmark.

BJ exact executable repeat stopped at295.003 s without output, peak private1199341568 bytes, read30476616778/write20695856104 bytes. Physical compile began33.278 s; default prefetch33.199→54.339 s. Last window33216 declarations; nested setup49.299 s (header23.729/memberreplay24.168), activation7.170 s, finish37.867 s and flush23.303 s. The first16 bounded failure messages all report `owner source prefix changed`, including reopened class26. The earlier resident-only fallback is NOT adopted because the rejection precedes that check. An authenticated, bounded comparison of actual saved/current payload content is being reviewed; genuine differences remain rejection and produce exact mismatch details.

Meanwhile committed068d61416f removes blanket full-roster hydration from changed source composition: compact owner slots retain route ordering, affected owner recipe hashes alone demand descriptors. Committed5f098fe5eb retains exact Applied payload-adoption receipts across adjacent owner drains, bounded by descriptor admission and64 distinct leaf stages/1MiB stage metadata, with actual context generation reset and retained memory census. These changes are not present in BI/BJ executable and have no measured speed claim yet. No tests/runtime were run.

## BK/BL/BM: authenticated prefix replay works; complete output still pending

Source068d61416f/5f098fe5eb/de83cf2057 passed Cargo check37.19 s and built5m29 s. Executable SHA256755fe67579ffdd32e307dc77063d2c5d806c43a53bd87b3b4ba1eb0d88f493de. The prefix fallback authenticates actual saved/current source payloads, compares exact decoded words under admission, then retains the actual current identity for append-time recheck. Unequal content still rejects. Required-source errors retain their original provenance.

BK namespace population stopped295.100 s, peak private1214382080 bytes, read37935332382/write28624475664 bytes, last19776 declarations atbootstrap259.436 s. BL exact executable repeat stopped295.026 s, peak1236373504 bytes, read32228378679/write22107737884 bytes, last35008 declarations at267.532 s. It reused2561 outputs/missed3097: template_absent3094, incoming_semantic2, class_projection1; physical_preflight=0 versus991 in BJ. This resolves the observed prefix-identity accelerator rejection without weakening content validation.

BM same executable/cache stopped295.033 s, peak1144246272 bytes, read28037011822/write19208726286 bytes. Last44288 declaration occurrences atbootstrap267.323 s; reused5088, missed1967 (template_absent1922, incoming_semantic3, class_projection42), physical_preflight=0. Nested setup63.933 s, header19.156 s, replay12.482 s, memberreplay30.509 s, finish28.436 s, flush6.130 s. Default prefetch was11.835→11.960 s (0.125 s), compared with BL10.967→33.482 s (22.515 s). This is partial-stage progress and cache population, not a complete-build or edit timing. No DMB/RSC completion yet; no tests/runtime run.

Static review found a cache downgrade: optional owner restoration pressure can produce an unknown envelope with outputNone, followed by metadata-only publication overwriting a prior output template. A provenance fix is in review. Complete whole-prefix reuse already exists via DeclarationBase; these capped runs have not reached its publication checkpoint. BN continues on the same executable/cache.

## BN/BO/BP: bounded runs and explicit longer-run request

BN repeated executable 755fe67579ffdd32e307dc77063d2c5d806c43a53bd87b3b4ba1eb0d88f493de. It stopped at 295.034 s without output, peak private 1162100736 bytes, process read 24723618430/write 15862174236 bytes. Last complete declaration window reached 45312 occurrences at bootstrap 268.545 s. Output reused6585/missed535, physical_preflight=0; nested setup89.172 s, member replay46.581 s, finish5.680 s and flush1.939 s. This remains a partial measurement, not a complete build.

BO compiled restoration provenance (a2183d7333) and inline-empty source codec (b8d6b852ac): Cargo check21.47 s/build2m57 s. Executable SHA2569e07e3f5d4c2eeae6133ca15d0404ac93dfabceeeb04d37d464bde58840dcf6d. New source namespace population stopped296.864 s without output; peak private1170309120 bytes, process read35030338919/write26548674748 bytes. No complete latency or inline-empty benefit is established.

The human requested a 20-minute full build. The runner itself still rejected timeout1200, so its allowed deadline was increased to1200 while retaining the default300. BP then ran the same compiler with the two-worker/2048MiB settings. After the human explicitly requested removal of memory caps, BP was manually stopped at292.135 s; its failure receipt is an intentional interruption, not a compiler crash or deadline expiry. Peak private1182248960 bytes, process read30804518345/write21240689062 bytes. No output was produced before interruption.

The runner now accepts --memory-mib0 to disable the host process limit. BQ starts a new1200-second baseline-only run with DM_RETAINED_MEMORY_MB=0 as well, the same existing disk cache, two workers and no runtime/tests. Coding changes made while BQ runs cannot affect its fixed executable. BQ outcome remains pending here. This is not a pristine-cache cold build. Process I/O counters are logical OS totals, not measured physical disk traffic; nested stage times must not be added together.
## Changes coded while the uncapped BQ executable runs

These commits are not in BQ and have no measured speedup yet:

- db64f7cd93: declaration-base referenced procedure keys use the existing declaration-only invocation projection instead of executable statements. Settings, statics, global/const declarations and enclosing reachability remain inputs. Precise miss reasons replace silent restore rejection; required source errors and accepted corruption propagate.
- d2306b38e1: fixed-size incoming header decline counters distinguish byte/row/list/scope/variable/path gates. No limits or validation guards changed.
- 867c751005: variable proof CLOCK expands from1024 to8192 slots and from1 to4MiB receipts inside the unchanged7MiB frontier/global admission. Directly reuse an evicted vacancy instead of walking a full cache again to insert. BQ's absent-minus-eviction count was exactly1024 at an observed snapshot, supporting slot saturation. This is a locality hypothesis, not a runtime speed claim.
- 20a7cd48d1: exact live leaf capabilities plus every current child HEAD atomically publish the receiving ownership group and actual authored-child eligibility. Group bytes remain identical; group eligibility stays deferred until receiver completion. This corrects5f12e55dad's generic receiver-owned-child guard mismatch. Source state updates only follow Applied, and simultaneous source/receiver locking is avoided. The original handoff's three write transactions become one plus a bounded source snapshot read.
- e2c34ba67f: managed checkpoint age adapts to the measured successful checkpoint duration times16, clamped5..20s. Initial/compatible age remains5s;512-commit/8MiB triggers and explicit flush, idle, pressure and ownership-handoff durable fences remain. Age/count/byte triggers are not physical-memory bounds. BQ aggregate snapshots showed roughly237s of checkpoint time inside470s transaction time; these counters overlap and must not be added.

Peer and parse-only checks were performed on these slices. No Rust/DM tests or runtime were run. A coherent Cargo check remains pending until the benchmark exits; running source edits cannot change the fixed executable.
## BQ outcome: 20-minute uncapped full native build did not finish

Executable SHA256 `d61caa0be8522acdeb0db2fd80e5bf972d9190766da11e3b2c937da95de0c706`, same compiler implementation as BO plus runner limit options. Baseline only, existing disk cache, two workers; both host process memory and retained allocation limits disabled. The driver stopped the compiler at its requested overall deadline, recording1197.324 s (19m57.3s, including process-stop accounting) and no completed measurement or published DMB/RSC generation. This was a deadline stop, not an observed compiler crash. No runtime or tests ran.

Peak private2611871744 bytes (2.43GiB), peak working set2594119680 bytes. Process logical OS read139911281856 bytes/write105217972268 bytes; these are not physical disk traffic or cache-file size. Physical compilation began25.849 s after request start. Nested bootstrap milestones: type defaults complete357.368 s; declaration base captured/stored409.739 s; procedure collection started409.775 s; initializer recipe planning640.637→650.195 s; frozen composition completed650.494 s; lowering census ordinal0 at725.067 s. Body compilation passed45000 of65002 procedures at1114.062 s; the exact final ordinal was not recorded before termination. No body-edit or pristine-cache cold latency was measured.

The last observed store aggregate had128564 transactions,1.630GB logical encoded publication bytes,797.558 s transaction time and367.775 s checkpoint time across502 checkpoints. Checkpoint time is included in transaction timing; these are cumulative observations before abrupt deadline, not additive final phase totals. This identifies persistence as a substantial measured cost alongside declaration/procedure preparation; larger runtime allocation allowance alone did not complete the build in20 minutes.

Additional committed10198354f4 defers optional certificate-range capture when freshly queued selectors have not yet been published. All present locators are still validated before any visitor callback; required source failures and corrupt observed locators stay errors. Ordinary post-flush refresh retries the incomplete capture. The old executable repeatedly logged missing selectors as invalid reverse-index sources; this fix is not in BQ.

After BQ exited, the coherent new source including all background fixes passed `cargo check -j1 -p dm-compile --example iteration_bench` in34.43 s. Existing warnings remain. No Rust tests, DM tests, DreamDaemon, or benchmark of the new commits ran. The implementation has NOT demonstrated complete full-project output or an end-to-end speedup yet. Raw receipt: `.cache/bench-publication-20261006-bq/iteration.json`; raw trace: corresponding `retained.stderr.log`.
## BR: snapshot handoff improves preparation, disk-backed demand regresses procedure work

Executable SHA256 `7adeb190d0db0ee00922c7f537a6473b1c6933b589ef783c83ad1489536e7b52`. Includes fe2d809713 and preceding fixes. Two workers; host and retained memory limits disabled; existing cache, not pristine-cache cold. The 1200-second driver stopped at1195.104s with no completed measurement or published generation. Peak private2457305088 bytes (2.29GiB); logical OS read146475929936/write93290931650 bytes, not physical disk traffic. Raw receipt `.cache/bench-publication-20261006-br/iteration.json` and corresponding stderr.

Observed milestones (nested, not additive): type defaults complete252.330s versusBQ357.368; declaration base capture254.057→272.895s versusBQ359.167→409.771. Base export components total15.916s: lists14.150, strings0.450, names0.143, typed0.563;35627 payloads adopted/24026 reused across925 bounded batches. Successful published-prefix handoff was retained by the live image. Owner binding roots then regressed:44056 derived in48.444s (inputs17.672) versusBQ14.402s (inputs1.128). Invocation planning353.459→577.889s; parent memo347941 hits/13893 demands. Reuse diagnostics showed5621 groups absent and61924 standalone templates absent, zero observed group observation/timeline/invalid-program declines: cold missing rows, not demonstrated incorrect dependency invalidation.

Frozen composition583.097s; snapshot selected599.537s. Frozen list publication rejected a valid projected singleton with `list snapshot chunk decode bytes`, causing optional publication fallback. Procedure output46100/65002 at1152.113s; body elapsed550.317s, built46056/reused0. Nested parent link82.215s, records57.261s, fragments114.501s; range capture110.410s, proof0.209s. Thus earlier preparation improved but no end-to-end speedup was established; disk-backed scalar demand is a measured regression. Last observed store aggregate92863 transactions/1.585GB logical publication bytes,661.686s transaction time INCLUDING272.987s checkpoints/418 checkpoints. Routine GC protection refusals are not compiler failures.

Additional source fixes made after this executable was built (unmeasured): reuse one admitted encoding workspace per bounded owner cohort and add reserve/encode/commit counters; evict individual least-recently-used map-cache entries within the unchanged4MiB limit instead of clearing every entry; read fallback class inputs in64-row windows with a bounded request-local successful parent-name memo; authenticate and materialize an oversized projected list into a compact raw child before ordinary snapshot retry. Decoder limits, required source failures, ownership and Applied fences remain. These fixes require a coherent Cargo check/build and a subsequent benchmark. No Rust tests, DM tests or runtime ran.

The subsequent coherent `cargo check -j1 -p dm-compile --example iteration_bench` passed in23.37s after correcting the adapter to use the existing `AssemblyImage::class_range` API. Commit3ba77a309b contains the five source files; no duplicate bulk-read API was added. Build and subsequent benchmark remain pending at this point.

## BS: successful frozen publication; full build still exceeds20 minutes

Executable06d3918a01e795ead036060b04d8e151d90f1ef2e08f12d69147d407940eda05 contains3ba77a309b. Coherent build passed in5m05s. Existing-cache/two-worker/no-process-memory-cap run stopped at1197.199s, no completed measurement/generation. Peak private2419716096 bytes (2.25GiB). Logical OS reads143893295111/writes88852300516 bytes, not physical I/O. Receipt `.cache/bench-publication-20261006-bs/iteration.json`.

Type defaults completed266.356s; base capture268.454→285.927. Owner bindings same44056derived/23380producer/20675fallback: input7.973s,total25.091 versusBR17.672/48.444. Cache warmth differs. Invocation templates finalized551.859s. Frozen composition557.233; physical snapshot export succeeded in2.602s with lists0.197s/typed2.297s,147730strings/59826lists/44055classes/67procs/28427variables. No projected-list rejection was observed. Snapshot selected580.605s. This verifies successful bounded representation fallback/publication, not runtime correctness or full-build speed.

Procedure output44052/65002 at1145.366s (elapsed562.942s), lowering45000 at1153.312; last exact final ordinal unknown. Link86.606s,records58.833s,fragments114.710s at44052. Last store86917transactions/1.564GB logical bytes/651.402s transactions INCLUDING260.060s checkpoints across406 fences. Earlier owner bindings improved but complete procedure cost remains unresolved.

Source review ruled out ledger-first bypass: prepared references are already unique and most relevant IDs are not prebound; source validation remains necessary. Commita1f489dc78 batches authenticated current-assignment demands through existing `AddressedMap::get_many`, with bounded64-key windows and scalar fallback. Static overrides, instance errors and reference order remain. Cargo check passed19.41s; this new commit is NOT in BS or its subsequent same-executable repeat BT. No tests/runtime ran. BT uses the preserved BS executable and identical cache/fixture to distinguish true reuse from compiler-version cache resets.

## BT same-executable repeat: preparation reuse works; initializer panic prevents output

Same BS executable06d3918a01e795ead036060b04d8e151d90f1ef2e08f12d69147d407940eda05, same cache/fixture/two workers/no process cap. Declaration snapshot10fragments restored0.822s; selected atbootstrap10.412s and procedure work began12.163s, comparedBS580.605s snapshot selection. Procedure DAG reused40849/built24153, lowering finished892.740s. Whole-range reuse0:99attempts/28semanticmisses/71diskmisses/0shape or membershipmisses;217.361s nested range capture. First six disk-miss boundaries exactly matchedBS cursors and string-prefix hashes. Completed composition forest is published only after full lowering; BS timeout had left no discoverable forest despite immutable range objects, causing per-procedure replay. BT published the complete body forest after lowering.

Actual failure (not timeout): dynamic initializer capture called `AssemblyImage::string`, which invoked `StringObjectTable::resident_rows` on an addressed prefix and panicked atstring_table.rs41. No DMB/RSC generation, unchanged/edit cases not reached. Driver process1018.653s including unwind/worker/cache cleanup; peak private2152054784 bytes (2.00GiB). Logical OS reads97774939221/writes65250971240, not physical traffic. Raw receipt `.cache/bench-publication-20261006-bt/iteration.json`, panic inretained.stderr.log4546. Compiler/backend failure, no DreamDaemon/runtime involved.

Commit34efdd2872 fixes initializer capture via fallible owned `string_value` demand and propagates source errors; nearby inherited procedure metadata now uses the same adapter. No wholesale hydration or borrowing compatibility restoration. It also adds a distinct version2 completed-prefix forest selector every32 finalized objects, with exact live owned closures/Applied publication and pins; complete forest remains separate and searched first. Pressure/conflicts are optional declines, accepted corruption/source failure fatal. Cadence is about32kprocedures for1024-sized ranges, metadata≤4096objects; cumulative forest serialization is bounded but adds unmeasured cost. Peer reviews clear, coherent Cargo check passed20.06s; build pending. Neither new fix is inBT. No Rust tests, DM tests or DreamDaemon ran. Successful full-project output and edit timings remain unverified.
