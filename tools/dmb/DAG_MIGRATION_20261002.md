# Disk-backed compiler migration checkpoint � 2026-10-02

Worktree branch: `codex/compiler-architecture`. Implementation is in progress.
No Rust tests, DM tests or DreamDaemon runs were performed in this iteration.
Cargo builds and real-project compiler benchmarks are the verification used.

## Implemented data flow

1. Source discovery retains immutable metadata and content-addressed authored files.
   Eviction drops decoded text while retaining disk handles, include context and proofs.
   Expansion pieces are individually addressed, shared and persisted; changed generations
   write only new source/expansion content. Disposable cache writes avoid per-file fsync;
   published output generations remain durable.
2. Segmented syntax produces immutable local AST fragments and source offsets. The
   native compiler consumes borrowed declaration fragments; structural skeleton misses
   materialize only their declaration projection. Procedure body text is fetched on misses.
3. Symbolic owners use persistent maps and per-owner recipe nodes. Defaults save exact
   positive and negative observations. The same observations feed shared typed Salsa
   inputs and persisted candidate validity, refreshed once per immutable model generation.
4. Procedure candidates use compact interned facts, values and reverse dependency edges.
   Requested headers/payloads load in source order. Decoded residency is independent of
   validity; output fragments replay ordered allocation recipes and typed relocations.
5. Resource inventories persist independently of source retention. Named asset entries
   are immutable files; new archives stream their active deterministic sequence through
   bounded buffers. Unchanged archives publish by verified identity and hardlink without
   payload loading. New physical entries accumulate; historical inactive entries are not
   included in generated RSC bytes.
6. Cache metadata uses redb with short cross-process ownership. Grouped requested reads
   amortize database opening while preserving per-group and aggregate memory bounds.
   No database handle is retained during semantic processing or output generation.
7. Analysis JSONL schema 2 uses shared syntax fragments and native owner/field/value
   queries. General expression-reference resolution and resolved parameter types remain
   explicitly unavailable; consumers must inspect coverage.

## Measurement evidence, before the latest fixes

All runs used the real DeepQuarry fixture, `CBT`, `CIBUILDING`, `CITESTING`, two
workers and a 3 GiB process limit. OS caches were not flushed.

- Run A was stopped after 961.9 seconds before completing a cold baseline.
- Run B failed at resource archive creation because a Windows strong-stamp check
  occurred while the source reader was open. Readers are now closed before that check.
- Run C timed out at the 600-second phase limit. It is a failed/incomplete benchmark,
  not a successful cold compilation timing. Its trace measured source preparation
  27.117 s, resource discovery 1.973 s, resource hashing 3.367 s, streamed archive
  creation 10.580 s, symbolic owner model 123.983 s, and declaration allocation
  226.970 s. It reached about 30,720 of 68,411 authored procedures before timeout.

The latest, not yet benchmarked fixes batch owner/default reads, directly consume
parallel owner plans, eliminate whole symbolic namespace scans and empty loose-file
probes, replace constant-cache linear eviction scans with an ordered recency index,
reuse lexical passes, and optimize the new persistent-map/query/storage dependencies
in development compiler executables. These changes require a new build and measurement;
no speedup or runtime correctness is claimed for them yet.

Raw failed-run receipts: `target/deepquarry-dag-iteration-20261002-{a,b,c}`.
The earlier successful timing report remains `ITERATION_TIMINGS_20261002.md`.

## Remaining acceptance work

Measure the rebuilt compiler on cold, unchanged, body, structural, resource and restart
cases; identify and remove remaining observed bottlenecks. Source fallback batching,
analysis reference coverage, and six-worktree performance acceptance are still open.
Runtime parity and deterministic replay gates remain deferred by the current instruction
not to run correctness suites. This checkpoint is not a declaration of 100% completion.

## Next checkpoint: measured run D and subsequent implementation

Run D completed cold compilation in 393.906 s, unchanged output in 0.208 s,
and one body edit in 443.275 s. Reverting the body took 26.987 s through a
cached output pair. The benchmark was stopped during the structural case;
these are individual successful measurements, not a completed benchmark.

The owner model stage fell from 123.983 s in C to 10.028 s in D. Detailed
traces exposed repeated database opens for already-derived owner frames,
flattened inherited-field inventories exceeding retention budgets, missing
initializer graph headers, and invocation syntax reads falling out of the
bounded decoded cache. Subsequent implementation removes those owner reads,
shares persistent parent maps, releases transient owner generations, restores
initializer headers before fact validation, and batches invocation reads in
source-order consumption windows. Expansion blobs are now lazy disk handles;
source journal coverage survives combination with independently checked assets.
Initial resource discovery repairs damaged expansion caches once and retries.

These subsequent changes still require a rebuilt benchmark. No Rust or DM
correctness tests were run. The overnight continuation remains active.

## Run E interim measurements

Rebuilt prototype: cold 250.837 s; unchanged 0.270 s; one procedure edit
86.147 s (68,410 authored procedures reused, one lowered; 13,921 generated
initializers reused with none lowered). The run is still in progress, so these
are interim successful cases. Cold compiler stage: 210.378 s. Edit compiler
stage: 72.347 s. Edit header restoration: 24.720 s for 82,438 headers, including
19.302 s requested disk reads. Metadata retention remains above the 512 MiB
pool budget and evicts the frontend; compact retention is the next target.
No runtime correctness tests were run.

Run E completed successfully as a compiler benchmark (not runtime tests):
new proc 179.523 s; new var 181.604 s; default edit 130.399 s;
asset edit 104.383 s; add resource 152.177 s; fresh cached process 0.235 s;
fresh process with body edit 87.479 s. All cases reported successful native
compilation. Compact certificates, compressed skeleton indexes, one-pass
unit hashing, and independent bytecode catalog caching were implemented after
this executable and remain unmeasured until the next build.

## Failed run F and following migration

Run F failed at cache publication with `invalid artifact key`; its 210.348 s
request is not a successful cold compilation measurement. The new independent
bytecode key incorrectly appended a plaintext world name to digest fields;
this now uses SHA-256. Its compiler stage completed in 172.902 s and showed
compact graph metadata at192.0MB versus278.4MB in E, still slightly over the
retention budget. Subsequent code replaces reverse-edge tree nodes with u32
pages, releases duplicate invocation caches, compresses source origins into
immutable affine runs, and uses MessagePack fragment metadata. Default plans
now run in bounded parallel owner windows, respecting configured worker limits.
The byte export API now materializes an archive when callers request bytes
instead of a generation, including after independent bytecode reuse.

No correctness tests were run. These following changes require run G.

## Run G and direct composition integration

G completed: cold212.006s, unchanged3.205s, body127.091s, newproc134.081s,
newvar121.855s, default108.396s, asset94.983s, newresource120.865s,
freshcachedprocess0.160s, freshbody72.882s. All compiler requests succeeded;
this does not establish runtime correctness. Warm regression was traced to
external encoding/shared lookup caches pushing the aggregate budget over its
limit at the next request. New request handling trims these cheap optional
indexes before evicting session dependency graphs.

The next prototype routes canonical published builds through one chunked
physical DMB encoder, immutable256KiB disk pages and ordered SHA manifests.
CAS storage and generation publication stream verified pages; the full byte
buffer remains an explicit legacy/export adapter. The semantic final Dmb
arrays are still assembled; this is not a claim that every output list remains
on disk throughout linking. Final outputs remain durable; disposable cache
pages use atomic rename without per-page sync.

Resource layout identity now tracks exact alias partitions/dense indices,
with compatibility-checked CRC-row remapping on asset edits. Content checksums
are part of resource IDs and cannot simply be omitted from output. Unchanged
RSCs whose clocks changed through hardlink creation are reverified and reused,
rather than recomposed. These changes await benchmark H.

## Completed H benchmark

H succeeded: cold224.108s; unchanged0.434s; body58.270s; newproc84.669s;
newvar101.074s; default93.668s; asset16.425s; newresource100.577s;
freshcachedprocess0.162s; freshbody60.257s. Runtime correctness remains
unverified. Asset remapping bypassed procedure compilation as intended.
Body facts refreshed without header reload. Its remaining costs included
source persistence7.573s, output requested reads4.465s, and modified initializer
preparation18.976s despite unchanged generated code. Subsequent implementation
batches these initializer groups, persists compact origin runs and compressed
schemaV5 metadata, uses first-class COW word lists, and increases bounded
fragment lookahead. Shared semantic cache charges and trims were corrected.
These following changes await rebuild and benchmark I.

## Run I in progress and next implementation

Commit d5e778316a built the benchmark/CLI and all workspace binaries. No tests
were run. I so far: cold188.332s; unchanged1.828s; body26.428s. All three
requests succeeded; structural/fresh-process cases remain pending. This is
compiler timing only. Following edits stream cold origins directly into run
builders, compact cached subtree origins, and schedule independent resource
resolution observations through the shared bounded work scheduler. These
following edits are not part of the running I executable.

I completed successfully: cold188.332s; unchanged1.828s; body26.428s;
newproc71.855s; newvar67.758s; default73.067s; asset16.462s;
newresource81.198s; freshcachedprocess0.163s; freshbody47.798s.
No runtime tests. Body compiler10.630s; requested outputreads1.820s;
modifiedinitializers0.108s. Addproc compiler50.771s, owner5.639s,
defaults7.915s, declarationpreparation gap about19.6s. Following changes
reuse frozen initializer recipes, target semantic hydration by changedowner,
and avoid repeated per-literal lazy CAS reads during declaration preparation.
The typed outputpage/linkdirectory APIs are foundations and are not yet an
integrated license to skip semantic linking.

## Run J ongoing

Commit26bec4e4be builds benchmark and CLI. J first results: cold180.809s,
unchanged0.429s, body21.207s. Cold prepared manifest publication succeeded;
body requested exactly one211-byte authored source, persistence0.492s.
Body compiler8.873s; archivechecks2.090s; finalproof3.010s. Structural and
freshprocess results pending. Following work separates declaration base from
procedureoverlay and batches/compactly stores exact restored certificates;
those changes are not included in J. No tests or runtime runs.

J completed: cold180.809s; unchanged0.429s; body21.207s; newproc60.879s;
newvar60.944s; default53.434s; asset14.821s; newresource64.191s;
freshcachedprocess0.163s; freshbody40.091s. Every compilerrequest succeeded;
no runtimecorrectness claim. Nextprototype implements compressed declarationbase
reuse, bounded packed dependencycertificate pages in productionrestoration,
and Windows denywrite archiveleases during hardlinkpublication. Their build
and timing are pending; perowner declarationmutation recorder stillunfinished.

K executable built successfully from9367a4e017; new benchmark K is running.
No tests/runtime. Windows ArchiveLease private-field compile issue fixed using
the protected file metadata length. Next implementation records declaration
mutations and splits immutable procedurecode from linkedtypedprojections.
Current ListWords is Owned/Shared; code hydration remains necessary for existing
semantic readers and is not claimed eliminated by directory metadata alone.

K completed: cold190.294s; unchanged0.441s; body20.928s; newproc64.278s;
newvar60.393s; default56.948s; asset15.032s; newresource68.321s;
freshcachedprocess0.180s; freshbody33.954s. Packed82438certificates
restored5.223s, nolegacyreads (previouslegacy16.571s). Coldregression
approximately9.5s; investigate packedpublication overhead. Declarationbase
missed addproc because ordinaryclass-qualified constants conservatively
observedallprocdeclarations; nextcode uses exactabsolute target dependencies.
Following literaldeclarationoperation replay and filename-precise journal
namespace watches awaitbuild. No tests or runtime validation.

L completed from6dade9120d, cache/output movedtoE: dueC: headroom:
cold232.619s; unchanged0.470s; body26.950s; newproc57.582s;
newvar89.480s; default84.263s; asset16.063s; newresource95.744s;
freshcachedprocess0.161s; freshbody38.405s. All compilerrequests succeeded,
no correctness/runtime tests. This is a regression. Diagnosed recorder sparse
HashMap eviction scans, full-class operation hashing, and worstcase splitcode
job weights causing four hydration sessions pernormalwindow. Nextprototype
uses FIFO, typedfieldwrite projection, exactcodeword-count scheduling,
compressedcodeobjects and one sharedObjectWitness core. Archive snapshot
metadata reuse with freshstamp verification is implemented awaitingbuild.

M completed from 3a6de7dc83, with a fresh uncompressed C: cache:
cold 220.718s; unchanged 0.426s; body 22.662s; new proc 49.662s;
new var 109.126s; default 69.159s; asset 21.479s; new resource 80.935s;
fresh cached process 0.157s; fresh body 33.740s. All compiler requests
succeeded. No Rust tests, DM tests, or runtime validation were run.
New-var invocation preparation alone took 48.608s despite reusing all
68,411 authored bodies. The following prototype retains compact invocation
handles, rebases procedure-owned typed rows, and uses canonical source
emission recipes. Its first Cargo build passed; timings remain pending.
Packed certificates now use one publication representation, with legacy
reads and oversized-candidate fallback retained. That change awaits build.

N completed from 088ca8b935 (before packed-only publication): cold186.715s;
unchanged0.573s; body22.734s; newproc48.600s; newvar75.454s;
freshcachedprocess0.152s; freshbody34.933s. The focused benchmark omitted
asset/default/resource cases. All compiler requests succeeded; correctness
and runtime remain untested by instruction. Cold improved34s versus M;
body edits were effectively unchanged. Next build contains packed-only
certificates with dual-head invalidation, stable32MiB procedure projections
inside the existing64MiB payload cap, source-edit endpoint validation,
guarded archive composition, frame persistence independent of decoded cache
capacity, and staged pool pressure preserving reuse handles before restorable
PreparedProc payloads. Measurements for those changes are pending.

O completed from0bb6370be6: cold168.498s; unchanged0.486s; body23.000s;
newproc47.572s; newvar79.931s; asset14.867s; freshcachedprocess0.159s;
freshbody32.229s. All compiler requests succeeded; no tests/runtime.
Guarded unchanged-entry RSC composition3.146s versus earlier~7–8s.
Retained projection hits remained0: the aggregate pressure policy discarded
all67MiB of auxiliary payloads when only46MiB needed reclaiming.
Next checkpoint builds successfully and trims transient/retained recipes
partially to the actual excess, accounts a bounded2MiB weak shared artifact
index across sessions, composes relative closed literal/arithmetic/list
variable recipes, and stores preprocess blobs transactionally in bounded
2MiB batches with lazy32-key/4MiB raw hydration. Timings pending.

P completed from066ddd5a76: cold176.724s; unchanged0.481s; body24.844s;
newproc62.441s; newvar85.166s; default68.930s;
freshcachedprocess0.165s; freshbody40.290s. Asset/resource cases omitted.
All compiler requests succeeded; no tests or runtime validation. These are
regressions versus O, despite improved declaration-recipe reuse. Newvar reused
all68,411 authored bodies, but invocation preparation still cost14.857s;
body edits read/hydrated17.9MB of unchanged code and spent4.615s validating
inputs. Prepared cold persistence cost7.111s. The next implementation removes
unchanged-source content reads from identity traversal, uses direct immutable
invocation frames, and routes publication through a first-class wire image.
Wire-image serialization alone does not eliminate initial native hydration;
scoped physical composition must also migrate before that claim is valid.

Q completed from4aa4fc6325: cold230.110s; unchanged0.736s; body28.146s;
newproc66.786s; newvar89.180s; default64.187s;
freshcachedprocess0.167s; freshbody39.835s. Asset/resource cases omitted.
All compiler requests succeeded; no Rust/DM tests or runtime validation.
This does not meet the targets. Other unrelated builds and DreamDaemon worlds
were active on this shared machine; these measurements are not an isolated
performance comparison. No unrelated processes were stopped. Current native
compile output still hydrates code before converting to WireImage. The next
checkpoint implements actual physical assembly, persistent per-owner symbolic
binding roots, immutable bounded authored-source packs with transactional
range descriptors, and symbolic class-property writes across changed IDs.

## Addressed assembly checkpoint (implementation, pending build)

Canonical production now returns a physical WireImage directly. Procedure replay can append verified disk code handles, and indexed raw relocation checks digest, layout and old operands before rewriting changed references. Native Dmb consumers explicitly materialize at the compatibility boundary. Noncode list validation uses the same typed assembly interface.

Owner binding maps use persistent owner roots. Authored source persistence groups immutable blobs into bounded packs with range descriptors. Declaration replay stores compact symbolic variable and class-property recipes, binding current allocation IDs on replay. No Rust tests or DM/runtime tests were run; the next compiler benchmark must determine whether these migrations improve actual DeepQuarry timings. Q measurements remained far above the iteration target.
Addressed assembly checkpoint Cargo CLI/example build passed with -j1. Integration fixes covered assembly decoding errors, persistent delta signatures and compatibility early-return conversion. Namespace composition now preserves covered candidate proofs through file-only proof merges. No tests or runtime checks were run; R benchmark is next.

## R prototype benchmark interruption

895e48836c baseline request failed after 91.153102s with unresolved /world Genesis. This is not a successful cold-build timing. Owner-root derivation enumerated physical classes and missed the semantic /world owner; the followup now admits authored owners without class rows explicitly and advances owner cache schema to v2. Trace isolated defaults at 14.851s (ownerplans4.530, semantic2.077, operation-prefetch1.099, wire7.115) before later failure, and owner roots2.645s. These are diagnostic stage measurements only. R cache was compressed after the process exited, preserving contents.

Next implementation streams encoder pages directly to immutable disk objects, composes DMB CAS once under a guarded file receipt, and publishes a new generation by protected hardlink or verified copy. Owner eviction now subtracts stored admission charges; field-type derivation shares the main bounded owner-plan window, eliminating the earlier point-read prepass.
Followup streaming/source-bucket/semantic-world-owner checkpoint built successfully (-j1 CLI and iteration example, 3m20s). S benchmark uses fresh uncompressed cache and output directories on E to preserve C disk headroom; measurements should be interpreted with that storage location recorded. No Rust or DM tests were run.

## S prototype benchmark interruption and followup

S (e57c770193, fresh uncompressed E cache/output) passed the former Genesis failure but aborted at procedure output54272/68411 with allocation failure under the enforced3GiB process budget. It did not publish a baseline artifact; no valid cold/edit timings are available from this run. The trace reached118.458s within native compilation before aborting. Do not compare this failure as a completed compile.

Followup normal code persistence removes duplicate compressed word blobs when a verified wire leaf exists. Fresh main procedure/helper code now stages immediately into addressed output slots and reuses that same leaf in fragment metadata; resident words are a fallback only when optional disk staging is unavailable. Added Windows private/working/peak-commit phase observations to diagnose remaining memory growth. Name inheritance now uses a generation-local parent-chain memo and native-child adjacency. Source inventory buckets are computed once and Arc-identical origin maps reuse published origin SHA via weak provenance. No Rust tests or DM/runtime tests were run.
Memory-focused followup CLI/example build passed (-j1, 2m02s). T reruns the same3GiB cap with private/working/peak-commit procedure-phase traces; no tests/runtime validation.

## T memory diagnosis

T c6cfe4579f again exceeded the unchanged3GiB enforced budget before baseline publication. The first procedure-phase sample was already2195.1MiB private; at4096 procedures2317.3MiB, at31744 about2820MiB, and at54272 3062.6MiB. Native stage reached107.829s at54272, but this remains a failed build, not a cold-build result. There are still no successful new iteration timings to report.

The graph96MiB decoded budget evicts prepared envelopes, while Salsa inputs, tracked edges and witness/reverse metadata remain generation-wide. Next implementation bounds that validation frontier with persisted exact certificates and compact reverse edges, retiring Salsa epochs in bounded source-order windows. Dirty or untrusted records must retain invalid locators. Earlier stage memory samples will separately locate the pre-procedure2.2GiB live/transient peak.
Bounded validation frontier plus early phase/live graph memory traces built successfully (-j1 CLI/example, 2m05s), pending U compiler benchmark. No tests/runtime validation.

## U diagnosis and publication bug

U a3d394a8b2 finished the full native procedure phase within3GiB after bounded Salsa retirement, then failed publication on src/dmb.rs2411 (streaming string encryption indexed a buffer already flushed by raw()). Native compiler phase160.320s is a nested diagnostic, not a successful end-to-end compile. The followup encrypts strings before streaming via reused64KiB scratch and preserves the key across chunks.

U stage memory isolates the preparation regression: owner binding roots start863.2MiB and complete1983.5MiB (+1120.3MiB), although root accounting charged26.7MiB. im OrdMap/OrdSet nodes reserve64 slots even when empty; each owner had five maps and two sets (~22KiB×46693 owners). Compact Arc<BTreeMap/Set> owner-local payloads will replace those fixed-size inner containers; persistent outer indexes stay. No successful current cold/edit timings are available until a baseline artifact publishes.
CompactMap/CompactSet owner-local copy-on-write B-tree wrappers are implemented beneath persistent im outer indexes; owner root schema advancesv3. Pending build and V benchmark. Obsolete compiler package variants were cleaned from isolated E Cargo target (2.3GiB recovered), with m-u benchmark executables preserved; inactive executable archives/caches compressed without deleting contents.
Compact-owner collections and bounded encrypted-string streaming checkpoint built successfully (-j1 CLI/example, 3m08s). V captured executable is next; no tests/runtime validation.

## V measured memory improvement and Windows receipt followup

V b1efd9a0e8 again failed baseline publication, this time safely with composed DMB changed before guard acquisition. Native phase149.699s and serialization5.898s are nested diagnostics, not successful end-to-end timings. Windows finalizes a write/change stamp when the writable handle closes; comparing that earlier stamp against the reopened read guard rejected a legitimate file. The next receipt keeps the original private shareREAD|DELETE read/write handle alive (no API exposes writes). Stamp/copy observers shareWRITE to coexist with that handle, while its share mask still excludes all external writers; existing CAS guards remain read-only/write-denying.

Compact owner inventories reduced binding growth from+1120.3MiB (U) to+68.8MiB (V,863.6→932.4), removing~1051MiB. Invocation completion1078MiB; final reference validation peak1953.1MiB. Cold prepared/source persistence2.094s (authored CAS0.802, expansion0.803, source pages/manifest0.481, origin0.007). Optional owner-root retention cleared at existing32MiB cutoff under honest accounting; unchanged body uses skeleton, structural root retention needs future adjustment based on measured cases.
Original guarded DMB file lifetime followup built successfully (-j1 CLI/example,2m16s). W benchmark is next; no tests/runtime validation.

### W checkpoint: guarded publication succeeds
Captured HEAD 2136f9712d, two compiler workers, 3072 MiB process cap, DeepQuarry CITESTING fixture, E: cache. Successfully published baseline 204.217332 s, unchanged 0.239146 s, body edit 23.820318 s (one authored procedure lowered, 68410 reused), add-proc 73.186483 s (one lowered, 68411 reused), add-var 99.013720 s (zero lowered, 68411 reused). Remaining cases are still running. These are compiler/output benchmark results, not semantic or runtime validation; no Rust or DM tests were run.
Body-stage attribution: compiler 14.018 s, output 8.976 s; metadata read 2.171 s, decode 1.209 s, replay 1.014 s; serialization 4.915 s. 68169 metadata-only code reuses and zero code hydration. This proves that procedure lowering is incremental, while shared declaration preparation and final output traversal still impose significant work.
Follow-up implementation: immutable invocation templates with recorded declaration observations; bounded output read windows indexed by actual code leaves rather than all list rows; borrowed ordered include-unit comparison for unchanged manifest structure. No near-instant structural-edit claim is justified at this checkpoint.
W remaining completed measurements: change-default 65.109107 s, fresh-process unchanged receipt 0.309440 s. Fresh-process body-edit was intentionally terminated at 129.482 s after traces showed every procedure rebuilding (zero reuse through 5120 authored procedures); this is an aborted diagnostic run, not a completed cold-edit timing. Root cause: disk fact inputs begin unknown, resolving them marks all readers dirty even when persisted exact witnesses match. Validation-window compaction rejected those dirty candidates and forced lowering. Follow-up reconciles dirty flags only through the existing complete Salsa candidate query after fact resolution. W receipt hashes and full diagnostic logs remain preserved; its cache is being compressed without deleting contents to recover disk headroom.

### X checkpoint: declaration invocation query production migration
Combined CLI/example Cargo build passed (2m06s), no tests. Captured HEAD1a2583ff99 for benchmark X. InvocationPlan now separates immutable Arc<InvocationTemplate> from physical static-ID allocation. Exact-valid static-free template admission precedes syntax/signature restoration and ancestor traversal. Metadata queries record parent links, named declaration presence/absence, native fallback and resolved ancestor identity through one observed-dependency path validated by Salsa. Static-bearing templates allocate current slots separately. Optional invocation admissions are reclaimed before the frozen declaration prefix under pool pressure; owner inventories evict bounded entries instead of clearing the entire cache. Physical serializer lookahead and metadata-only fragment retention, exact cold-candidate reconciliation, and page-arena interning are included.
Benchmark X uses a fresh E: cache, two workers, 3072 MiB cap, baseline/unchanged/body-edit/add-proc plus fresh-process cached/body cases. Remaining work includes restoring persisted metadata-query records directly on cold admission, bounding obsolete weak/negative handles, and auditing current source diagnostics. This is a production-path migration checkpoint, not a declaration that the entire incremental compiler or semantic parity is complete.
X baseline aborted before output: invocation metadata fingerprint attempted JSON serialization of enum-keyed BTreeMap and lower_cache::shared_binding_fingerprint panicked (key must be a string). Native trace reached invocation preparation start at39.614 s; this is not a completed cold-build timing. Correction uses a deterministic ordered sequence of observation pairs in fingerprint inputs. Captured X executables and failure logs remain preserved. No tests/runtime were run.
Y completed outputs: cold(empty cache)221.753595 s; unchanged0.240376 s; body-edit20.171757 s (one lowered,68410 reused); revert-body5.798225 s. Add-proc was intentionally stopped to avoid exhausting E: (125 MiB free), so Y structural and fresh-process phases have no completed measurements. Cache/logs preserved; content-preserving compression reduced4,536,937,777 logicalbytes to1,747,006,333 storedbytes. Subsequent benchmark checkpoints will reuse this disk cache and explicitly distinguish existing-cache startup from empty-cache cold compilation.
Y body still discarded216 MB frozen prefix after optional trims, leaving~570 MB over512 MiB pool budget. Serializer code reads:69 windows,37,693,472 bytes,1.750 s of store-read time. Cold invocation migration derived100,639 metadata records and regressed invocation preparation; optional persistence batching and repeated encoding are being corrected. Follow-up: metadata records encoded once with8 MiB pending batches, addressed initializer source handles read only after graph misses, compact internal certificate digests, separate semantic metadata value identity/proof content identity, and a bounded background physical-code reader overlapped with serial encoding. None of these follow-ups has a completed benchmark yet; no tests/runtime validation.
Z (captured24cd84186e) was intentionally terminated with no completed output when E: reached zero free bytes. It used the NTFS-compressed Y cache; default-plan prefetch3.693 s and symbolic-owner restoration37.655 s versus Y fresh0.881/11.038 s are storage-confounded, not a valid compiler-regression comparison. Invocation persistence11 batches45.163 s confirms database I/O must be controlled. Source handles addressed3,745,322 bytes; skeleton heap201,887,805 bytes, saving only2.4 MB, so source migration alone cannot solve prefix eviction.
Inactive task-owned W/U/V caches have been relocated intact to D:/dmb-benchmark-archive/20261002-{w,u,v}-cache to recover SSD headroom; their generation receipts and logs remain at original E: output directories. T cache relocation is in progress. These are reversible content-preserving archives, not deletion. Before another benchmark, active Y .redb files will be uncompressed after checking actual allocated storage and free space. The archive paths must be used when locating old cached artifacts; original E: cache paths no longer exist for archived cases.
Storage control completed: W/U/V/T inactive caches are intact at D:/dmb-benchmark-archive/20261002-<case>-cache. Y active21 redb databases were uncompressed after checking logical5,118,029,824 bytes versus actual1,480,863,744 allocatedbytes and preserving1 GiB worst-case headroom. Sparse database storage remained sparse; final E: free4.49 GB. AA benchmark runs the exact same captured Z executable24cd84186e with uncompressed Y databases, full structural/body/fresh-process cases, two workers and3072 MiB cap. This distinguishes storage effects from subsequent compiler edits; AA initial baseline uses existing cache, not empty-cache cold.

### AA same executable, uncompressed recovery cache

Captured Z executable (24cd84186e), existing Y cache with redb compression removed: initial cached-process build 1089.506850 s; unchanged 0.257350 s; body edit 21.943694 s; body revert 5.921199 s; add proc 71.589184 s; proc revert 31.949594 s. Aggregate retained phase hit its 1800 s timeout during add-var. No add-var/default or fresh-process result. Receipts/logs preserved at E:/dmb-bench-20261002-aa. This is not a clean empty-cache cold measurement and not a correctness result.

Body validation/serialization wall 2.471 s, producer code I/O 1.931 s: bounded producer overlap reduces serialization wall compared with W's 4.915 s. Initial symbolic declaration preparation 404.941 s and add-var default-plan prefetch 43.882 s expose a storage problem. dm-store creates/drops redb for every access; redb recovery and allocator shutdown are being investigated and instrumented rather than attributed to compression alone.

The failed disk-full cache is being preserved intact at D:/dmb-benchmark-archive/20261002-y-cache before the next clean SSD benchmark. Source-cache paths move; existing published hardlinked generations and all benchmark receipts remain at their original output paths. No test or runtime execution.

### AB bounded sessions, shared census, metadata pages

Commit52d900ca6a plus initializer windows75e0a36f73; CLI and iteration example Cargo build succeeded, no tests/runtime. Captured executables tools/dmb/target/bench-executables-20261002-ab. Clean SSD cache E:/dmb-bench-20261002-ab-cache; receipts E:/dmb-bench-20261002-ab. Workers2, memory3072MiB.

Cold empty-cache build172.980094s; unchanged0.258507s; one body edit15.595985s (1 lowered/68410 reused); revert4.843415s. Fresh process unchanged0.258117s; fresh process with body edit25.085319s (1 lowered/68410 reused). Benchmark success means compiler publication, not semantic/runtime parity. Cold restart now preserves exact candidate reuse. Warm body reused frozen declaration skeleton in1.089s: shared allocation census prevented its prior eviction. Metadata read0.286s, decode1.537s, replay0.928s; body bytecode validation/serialization1.205s. Some output metadata recipes still rebuilt (242 built/68169 reused) despite semantic lowering reuse; targeted range composition remains required.

Old Y recovery cache archive completed at D:/dmb-benchmark-archive/20261002-y-cache; E old cache path removed by content-preserving Move-Item. SSD free space after move9.9GB, after fresh AB cache roughly4.8GB. Archive never used as active benchmark storage.

## Next integrated checkpoint (2026-10-02)

- Generic packed indexes now use binary locator views and bounded exact-witness validated-index reuse. Transactional current-bucket reads remain required; this does not pretend that raw bucket IO is eliminated.
- Invocation fragments and metadata/templates share the generic packed-record path, retaining optional legacy fallback.
- Physical procedure/variable snapshots can compose exact unchanged addressed slices without rewriting table rows; relocated row fingerprints remain mandatory after semantic and debug witnesses authorize replay. Snapshot capture visits physical order to keep decoded page caches bounded and avoid lexical-order page thrashing.
- Typed ranges and final serialization consume bounded 1024-row windows, with one hydration per overlapping page rather than one lock/read per row.
- Iteration benchmark reports compiler-child peak private/working memory and cumulative Windows IO counters. Timing-only native compilation; no Rust tests or DreamDaemon.
- AB cache preserved at D:/dmb-benchmark-archive/20261002-ab-cache; active timing caches remain on E SSD.
- Remaining explicit gaps: full procedure metadata traversal/decode and cold declaration preparation, durable physical-row directory restoration, structural-edit target, and correctness gates. No completion claim.

## AD timing checkpoint, bfd07ee6c6 (regression, not completion)

Cold empty SSD cache245.714s, unchanged0.328s, warmbody25.590s, revert7.298s, freshprocessunchanged0.346s, freshbody39.016s. Edits still1lowered/68410reused. All native publication completed; no tests/runtime validation.

Physical directory recorded0hits. Auxiliary frontend trimming cleared it before replay (baseline804.2MiB beforetrim /683.5MiB after against512MiB limit); optional in-memory directory alone was ineffective. Durable restoration is now coded but unmeasured. Warm directory capture1.120s; metadataread.296s/decode1.920s/replay1.648s; compiler16.050s andserialization2.173s. Cold declarationallocation75.785s, template/metadata persistence4.337s (11batches). No claimed speedup; next checkpoint must show real rowhits and improved walltimes.

## AE timing checkpoint, f6f66f7ff9 (still regressed)

Cold285.471s, unchanged.283s, warmbody27.555s, addproc73.883s, addvar189.608s, default93.919s, freshprocessunchanged.271s, freshbody89.277s after structural cases. All publication succeeded; body1lowered/68410reused; addvar/default0lowered/68411reused. No Rust/DM tests.

Durable physical reuse now OBSERVED: warm body68169hits,0published,capture.319s; addproc68169hits,2published,.391s. Structural dense list/variable IDs shift legitimately, so allrowfingerprints differ. Physical directory publisher then merged256full locator buckets on every1024-record publication: addvar68411published/37.955s capture, default68411published/16.883s. Root raised publication WINDOW (not immutablepage shape or retainedcache cap) to16384records/8MiB; generic pages remain1024. This reduces fullindex rewrites from67 toabout5 and must be measured next. Latest mutable perproc directory can displace earlier layout; multi-version/relocatable row recipes still needed.

Next production source migration removes full declaration AST clone via borrowed source shards and derives semantic plans only for changed shards/owners. Owner output recipes now reuse via existing ObjectWitness system, generic fallible AssemblyImage helpers. Complete graphbindingcontext proof covers deterministic shared/private resolver inputs and declaration image; durable compactgraph context should avoid restart-wide header/fact reconstruction only for exactmatching proof. New paths coded, unbuilt/unmeasured at this note.

## AF checkpoint: source-order migration failure

The captured AF binaries built successfully but the native DeepQuarry baseline failed after146.396s before publication: acceptable_fruit_types was unresolved in a generated GLOBAL_LIST_INIT body. This is a failed compilation, not a cold-build timing. Borrowed AST items preserve fragment-local spans; the authored pending list still sorted by item.span.start while current procedure descriptors used source order. The fix sorts by proc.span().start (source offset plus local span), restoring owner/body pairing. Annotation diagnostics also use absolute spans. No tests or runtime ran.

AE attribution correction:82.164s was a cumulative trace timestamp, not invocation-preparation duration. Index completion55.952s to plan completion82.499s gives about26.55s; metadata/template persistence7.921s. The broad restore remains expensive, but cumulative timestamps must not be reported as stage durations.

Next source changes select the physical row directory by exact complete binding context. Structural layouts retain separate named directories, so reverting a declaration can recover its previous physical rows instead of replacing a single latest location per procedure. This is candidate selection only: every replay still checks the current row fingerprint and semantic/debug witnesses. Historical directories remain on disk; bounded retention/GC policy remains outstanding. Publication uses bounded16384-record/8MiB transactions with1024-row immutable pages. Unbuilt and unmeasured at this note.

The follow-up migrates DeclarationBase and FrozenSkeleton from NativeDmb to WireImageBuilder physical snapshots. Owner/default/static emission and metadata queries consume AssemblyImage typed proc/variable/list readers with propagated I/O errors. Immutable typed table segments are shared on snapshot composition; resident list words freeze to shared allocations. Portable physical manifests restore typed page references through existing stores instead of materializing every procedure/variable row. Class and string metadata remain resident arrays, and whole-project invocation preparation/range replay are still pending. This source checkpoint has not yet built or produced timing results.

Combined physical-prefix checkpoint Cargo CLI/example build succeeded (3m17s), no tests. Captured executables:tools/dmb/target/bench-executables-20261002-ag. Corrected remaining generic world/grid/header accessors and propagated static-variable append failure. AG native timing benchmark will use a fresh SSD cache,two workers,3072MiB process cap; no results yet.

## AG checkpoint,b471811379: publication succeeds, mixed timing results

Fresh SSD cache,2workers,3072MiB cap; CLI/example build passed; no Rust/DM tests or runtime. All native output generations published. Cold252.984486s; unchanged.748110s; warmbody41.853607s (1lowered/68410reused); revert7.242764s; addproc85.230145s; revertproc33.619627s; addvar132.629078s; revertvar38.303645s; default81.563219s; revertdefault7.488262s; freshprocessunchanged.683280s; freshbody45.427349s (1lowered/68410reused). This remains slower than AB on cold/body; structural variables/defaults improve over AE but are far above the3s target. Native publication is not correctness validation.

Warm body exactcontext restoration reused=true in.029s; proof preparation1.753s; frozen skeleton selected5.874s (cumulative compiler time); outputDAG68169reused/242built,94,479,840metadata bytes read3.341s/decode1.830s/replay2.708s; validation/serialization2.647s. Context certificates still retained the full fact inventory: graphmetadata123MiB contributed to eviction of the214MiB frozen skeleton under512MiB frontend retention. Physicalrows68169hits,0published,capture.395s. Next source commits compact fully sealed graphs to context-only certificates and durable exact readsets, compose unchanged procedure ranges without recipe hydration, memoize complete immutable binding proof via verified snapshot manifests, and group owner operation programs. These changes are unbuilt/unmeasured at this note.

Next combined CLI/example Cargo build succeeded3m53s; captured AH executable. Production range admission now composes ≤1024 unchanged authored procedures from addressed tables/list handles/string deltas without full fragment metadata read/decode/replay. Proof includes validated descriptors/candidates, exact binding/resource/header context, allocation/string prefix and authored-line mapping. Helpers/deferred sources/audits use ordinary path. Serialization capped16MiB before allocation. Complete sealed graph discards resident dependency inventory/Salsa after durable ordinary witnesses and context publication, retaining compact context-only candidates; context changes revoke and restore exact disk readsets. Immutable declaration manifest certificate replaces repeated whole binding serialization, with exact live prefix/suffix guards. Grouped owner operations reuse generic packed storage and remove repeated growing-list copies. These are implemented/buildable, with AH performance still pending; conservative downstream range invalidation and whole-project structural invocation preparation remain.

## AH checkpoint, 1ba1d54915: regression identified; benchmark in progress

The isolated captured native executable published baseline in349.854346s, unchanged.843589s, body53.357781s (1lowered/68410reused), revert6.808558s, addproc106.897650s, revertproc25.273374s, addvar351.192174s, revertvar47.690368s. Remaining phases are still running at this note. These are regressions; publication does not establish semantic correctness. An unrelated release Rust build in D:/dq-wt/audit2/tools/analyze was observed concurrently during later structural phases, so these are not controlled idle-PC comparisons.

Measured attribution: exact binding proof preparation improved to.008s and context restoration.031s. Sealed graph metadata fell to35,672,979bytes. Procedure range reuse was only3ranges/2303procedures; after the first helper, cold four-procedure lowering batches and warm single-procedure replay batches produced different cache boundaries. The next source checkpoint fixes boundaries independently of scheduler behavior. Physical row digest misses65866 require bounded field diagnostics; no claim of resolved allocation drift yet.

Add-var type-default operation_prefetch alone consumed101.243s. Grouped owner requests use source order while immutable pack pages are sorted by hashed owner keys; read_prefix retained one page and repeatedly reloaded multi-MiB pages. Next code switches to bounded grouped read_many. Other pending source changes replace wholebucket locator rewrites with transactional checksum-protected direct redb locator rows, remove durable recipes for implicit metadata forwarding nodes, share metadata allocations, and hash compressed debug-origin runs. The addressed invocation directory module is scaffolding until bootstrap consumers use it: full plan hydration/global inventories still remain. No tests or runtime runs were performed.

Next source checkpoint: owner grouped prefetch reads immutable pages once per bounded window (adaptive source-order splits at4MiB). Procedure range boundaries are precomputed in authored order independently of hit/miss scheduling; aux-map mutations revoke range capture. Range diagnostics report bounded miss reasons/allocation endpoints and aggregate proof/debug/capture time. Pending wire-list objects deduplicate identical payloads within the bounded transaction and compare duplicate bytes exactly. These are not yet benchmarked. The added invocation-directory API has fallible128-row authenticated page access; production integration is ongoing.

AH completed all native publication phases successfully: change-default225.531101s, revertdefault6.034152s, freshprocesscached.286645s, freshprocessbody59.533190s (1lowered/68410reused). Receipts/logs remain E:/dmb-bench-20261002-ah. The pending optimizations were committed as967d4f42ff and their Cargo build started after the benchmark process exited. These times describe AH, not the newly committed fixes.

## AI captured checkpoint, eccb375dde: build succeeds; range omission diagnosed

Cargo CLI/example build passed3m04s after fixing child/sibling visibility; no tests. Captured AI fresh-cache baseline293.960446s, unchanged2.775407s, warmbody58.934146s, revert7.335232s; structural/fresh phases still running. Range-cached body generations omit class/world proc membership mutations and therefore are not valid equivalent-program iteration results. Native publication alone did not expose that omission. Exact diagnostics show list allocation drift by+1 at /client/proc/__avd_debug_controller: old code/locals/args67722/67723/67724 versus current67723/67724/67725, with unchanged string IDs. Output agent is implementing typed membership mutation replay with exact incoming list and pointer checks before admission.

Cold range capture28.877s, proof.179s, debug.104s; warm capture6.765s,3ranges/2303procs,98diskmisses. New generic storage and grouped owner reads materially reduce the measured new-var prefetch stage to3.078s from AH101.243s; declaration selection33.973s versus AH214.912s. These are nested stage observations, not final structural timing. Metadata durable restore count62 instead of100639; implicit forwarding100577 outputs still get exact query observations without individual durable records.

Unbuilt next source: production frozen snapshots reference a checksum-addressed invocation directory and retain compact source-order summaries instead of a decoded full-plan Vec. Exact context body/restart routes omit whole overlay hydration; fallback/lowering restores bounded128-row header pages. Structural invocation/header enumeration and serialization of unchanged directory groups remain. A typed range membership mutation ledger and lazy graph witness installation are being integrated; do not claim full architecture completion or semantic validation.

AI finished: new-var145.471841s (0lowered/68411reused), revert27.506544s, freshprocesscached.300127s, freshbody41.958543s (1lowered/68410reused). Owner prefetch reduction was observed; global structural work remains far above3s. Body outputs from AI retain the diagnosed incomplete membership replay caveat.

Next coherent production checkpoint includes typed Class/World attachment deltas and exact prefix list witnesses; old incomplete range schema/namespace/codec is invalidated. Cold owner recording reads only list lengths and bounded slices instead of cloning growing lists. Closed owner program replay retains shared operation rows once. Code-object read windows observe each immutable digest once but validate every caller's shape. Invocation directory is now used by frozen restore/compiler consumers; whole structural invocation enumeration and durable reverse dependency indexing remain limitations.

## AJ checkpoint, 27621df98b: mutation-aware ranges are now observed

CLI/example Cargo build succeeded3m17s; no tests/runtime. Fresh SSD native benchmark published all phases: cold285.110493s; unchanged2.507366s; body33.455903s (1lowered/68410reused); revert5.402852s; newvar119.267073s (0lowered/68411reused); revertvar25.888714s; freshprocesscached.325812s; freshbody33.708999s (1lowered/68410reused). This remains slower than best AB on cold/body and far above structural3s; no completion or semantic-validation claim.

Warm range composition now observed101ranges/67941procedures; one semantic miss; zero disk/shape/membership misses; proof.100s/debug.068s/capture.061s. Physical rows331hits,3published,0digestmisses. OutputDAG7.199s cumulative versus prior33.341s,15,334,804 metadata bytes versus92,109,945; replay.052s/read.663s/decode.117s. Entire compiler24.304s: primary/modified initializers through8.412s; semantic publication10.285s; member ordering11.257s; procedure constants12.429s; reference validation15.023s; caller map/finish work needs extra timings to attribute remaining9s; serialization3.940s. Fresh-body timing now matches retained body without whole invocation payload hydration. Receipts/logs E:/dmb-bench-20261002-aj.

Next unbuilt production source migrates classes into bounded typed pages, stable declaration-shard semantic output groups with ordered query/publication witnesses, static allocation overlays in directory manifests, and durable fact/value reverse readers derived from existing authoritative readsets. Context mismatch compares recorded facts and restores only changed readers/new roots; optional oversize/corrupt indexes use ordinary full restoration. Same-context body reseals reuse an exact historical baseline rather than rereading all certificate pages. Global descriptor/summary scans, structural private fact comparison, symbolic class relocation and class validation certificates remain limitations.

## AK checkpoint, 85dfb6fe4a: regressions and concrete cache admission failures

Cargo CLI/example build passed3m06s. Native fixture benchmark published cold308.712275s; unchanged2.879512s; body67.844857s; revert6.994313s; newvar203.788117s; revertvar28.105638s; freshprocesscached.320485s; freshbody44.553408s. Receipts E:/dmb-bench-20261002-ak. No tests/runtime validation. These regressions are not accepted as completion.

Body recorded101 physical range disk misses, zero range hits; metadata replay94,473,368bytes,5.373s replay/5.179s read/1.646s decode. Complete context restore was false; graph reverse index exceeded its64MiB whole-arena cap on actual project and fell back. Output validation itself was .640s; wrapper maps1.168s and finish.610s. Structural snapshot persistence30.627s versus cold3.102s. Invocation directory publication was silently falling back because its single68k-summary manifest exceeded an8MiB record bound.

Next source fixes: preserve immutable typed-table base/overlay provenance during shared snapshots (folding Class overlays changed the complete binding proof mode across cold/retained/restored builds); trace binding certificate mode/manifest; split directory summaries into authenticated bounded parts; bounded native class access and shared AST descriptor memoization; stream private reverse edges instead of retaining the entire project edge arena; capture fact-kind-specific exact private binding roots; finalized symbolic Class header recipes and exact list-identity validation reuse. Changes remain unbuilt until a coherent checkpoint. Global inventories, remaining initializer replay, storage GC, full analysis coverage and multi-worktree acceptance remain open.

AL coherent source additionally integrates authenticated4MiB directory parts with batched selectors and separate semantic/directory hit counters, exact private binding scopes in current resolver/lowering hooks (initializer Global branch always resolves), streamed per-procedure private reverse pages with bounded shared arena and decoded/write windows, and finalized symbolic Class header projections over the existing owner cache. Closed member replay still performs its actual var/list/static/dynamic effects; unsupported/builtin/audit paths derive conservatively. Generic cache GC and global declaration inventories are not eliminated. First accidental default-target Cargo invocation was cancelled before large compilation; all sustained builds use E:/cargo-target/dmb-architecture, Cargo-j1.

## AL checkpoint, 928bae6191

Cargo CLI/example build passed5m54s. Native fixture published cold345.589094s; unchanged.669718s; body43.403950s; revert6.840721s; newvar201.628443s; revert29.168557s; freshcached.284656s; freshbody46.997813s. Receipts E:/dmb-bench-20261002-al. No tests/runtime. Cold/structural regressions remain unacceptable; full architecture/performance completion is not claimed.

Prefix provenance repair verified101range hits/67941procedures, zero disk/shape/membership misses. Initializer prepared replay12643groups total1.521s (link.175s); class validation.340s. Cold range export102groups: attachment.013s, typed1.426s, list staging.167s, synchronous leaf flush26.128s, total28.065s. Exact directory publication succeeded (1896pages,23.55MBencoded,11.28MBmanifest,.942s); newvar reused all1896semantic groups and all1896directory groups, none derived/reencoded, yet structural body/header preparation and ordinary context fallback remained costly. Reverse index publication still exceeded a budget, so structural admission never ran successfully; body reseal8.161s and cold7.464s included failed optional index work. Body complete-context reuse=true, compiler25.163s, caller maps3.231s/finish2.960s; unlike earlier faster receipts these numbers include extra failed index/publication and disk activity.

Next source uses explicit source-store code barriers before range locator commits (batching costly leaf flush), exact class-window certificates, immutable paged summaries with actual fallible consumer migration, and initializer physical allocation composition over the same generic range core. Initializer class/world pointer effects are current typed attachments applied after allocation composition; complete binding context, current groups/recipes/global IDs and incoming allocation/string proof license cache hits. Optional capture/oversize falls back to the ordinary generator. Index budget root cause is being diagnosed; the total disk inventory must not imply a resident whole-graph arena. Changes unbuilt pending coherent next checkpoint.

## AM checkpoint, fd45acb276

Cargo CLI/example build passed5m13s. Native fixture published cold384.744330s; unchanged.683917s; body87.878858s/revert11.025008s; newvar248.377951s/revert32.397910s; freshcached.344036s; freshbody57.266124s. Receipts E:/dmb-bench-20261002-am. No tests or runtime validation. These regressions remain unresolved; neither performance nor architecture completion is claimed.

The durable reverse index first published successfully:82438readers,952487edges,59,251,205bytes. Body historical reuse.044s, restore.024s and reseal.510s. Structural admission32.091s with zero changed readers, showing comparison overhead rather than necessary lowering. Initializer physical composition12643groups .173-.187s; modified1278groups .065-.069s. Eliminated102 synchronous export flushes, preserving explicit source-leaf publication barriers. Body procedure phase38.496s, core validation7.427s, caller maps6.828s, finish11.523s require further attribution.

AN source preserves caller locality when packing immutable records, uses authenticated verified-record handles to avoid duplicate page SHA work, bounds fresh summary windows and shared fact admission memo, shares inherited native namespace roots, carries exact unchanged reverse-index private pages, stores SHA digests in binary form with legacy decode compatibility, and reuses encoded typed metadata windows. Detailed physical/logical read amplification and validation/summary/index/trim timers are included. Changes require the ongoing single-worker Cargo build and subsequent native-only benchmark before performance claims. Global metadata reconstruction, owner physical composition, cache GC, analysis coverage and six-worktree acceptance remain open.

Next measured-work boundaries: procedure/variable validation certificates must include exact typed window identities, referenced locals/argument list identities and monotone referenced table bounds; a class certificate alone does not eliminate these scans. Owner binding inputs need shared immutable variable/proc list projections with exact referenced row witnesses, plus symbolic static aliases. General cache collection requires explicit durable roots/child edges; immediate packed-page reclamation is unsafe across the existing separate locator/page read transactions. Payload refcount maintenance can begin conservatively, with bounded transactional migration and deletion disabled until counts are complete. Garbage collection must not assume opaque page payloads reveal all live references, and online reuse is distinct from file compaction.

## AN checkpoint, 0666954889

Cargo CLI/example build passed6m36s. Native-only benchmark (still running at this note) cold488.877340s; unchanged.854672s; body58.619869s/revert8.401586s; newvar265.069650s. Body improved against AM87.879s, cold/structural regressed. Cold directory packed reads visited32,931,050,735bytes for140,899,525requested; body8,594,660,711bytes for47,267,920requested. Source-order packing alone was insufficient: directory writer interleaved compact summary records with large executable headers in each pack batch. Subsequent unbuilt source separates header/summary streams in version6 and adds a generic aggregate64MiB cache of immutable verified page handles. Every reuse still rereads the authenticated current Store head; payload SHA handles never authorize stale named heads. Statistics distinguish cached handles from physical payload misses.

Further unbuilt source extends existing validation certificates to exact Proc/Variable windows and referenced list identities/table bounds, shares exact owner binding projections (typed rows plus string witnesses), and adds explicit bounded raw-payload GC with resumable transactional refcounts/schema4. GC never deletes named packed/DAG pages and is not automatically invoked in query hot paths. These changes require a coherent build and subsequent measurement. Native benchmark publication success is not semantic validation.
AN benchmark completed all native publication phases successfully: revertvar35.628066s; freshprocesscached.552772s; freshbody59.314800s. No tests/runtime. Receipts E:/dmb-bench-20261002-an/iteration.json and retained/cold-process logs. AO coherent single-worker build now active; includes the pending changes above. Performance improvement remains unverified.

Additional AN attribution: reverse-index structural admission36.921s was dominated by private resolver32.091s, not shared lookup1.116s or private IO1.012s/decode.144s. Private scope hashing1.318s means most remaining resolver cost builds/hydrates per-procedure binding frames. Next exact proof should compose local-kind binding identities and owner frame result identities directly from small immutable query outputs, including helper transformations and negative membership; unsupported initializer Global remains exact fallback. Encoded metadata windows recorded zero reuse, so their mere implementation is not evidence of performance benefit. Range list staging charges bounded synchronous payload commits (flush was relocated rather than eliminated); reusing staged list handles and bounded ordered writer handoff are candidates for measured follow-up.

## AO checkpoint, 3f07d99b84

Cargo CLI/example build passed5m47s. Native fixture published cold353.140941s; unchanged.850921s; body39.412585s/revert7.954240s; newvar195.443142s/revert42.644712s; freshcached.364983s; freshbody41.692525s. Receipts E:/dmb-bench-20261002-ao. No tests/runtime. Improved against AN, still slower than older AB and structural target far unmet.

Verified-page/layout change reduced cold invocation payload misses from32.93GB to35.44MB (7791cached/7800pagevisits); body8.59GB to5.43MB (2034cached/2036visits). Summaryread cold1.093s/body.970s vs26.682/13.682. Structural context admission6.330s vs36.921s, private resolver2.700s vs32.091s,0changedreaders. Existing mutable latest certificate locators can conflict with historical selected candidates during reseal; next source carries only exact authenticated previous candidate witness roots and emits precise diagnostic labels.

Remaining structural bottleneck is physical relocation:102range disk misses,0rangesreused,68272objectsrelocated,94.47MB symbolic replay18.329s and range recapture21.823s. Adding a variable changes canonical absolute variable/string/list IDs; narrowing the global binding proof alone cannot authorize old bytes. A generic sparse range relocation recipe (external symbols, range-owned ordinals, typed sites, literal-string membership, exact old-value checks and owner attachment remapping) is required to compose old immutable pages without whole symbolic hydration. Current PhysicalRange lacks these sites. Metadata encoded windows still record0hits; output cache pressure/provenance needs measurement rather than a claimed benefit.

AP source also retains staged list handles, reuses canonical validation during map emission instead of creating a fresh empty cache, pins bounded procedure summary windows, labels validation versus projection publication costs, adds retention pressure attribution and exposes explicit bounded cache-maintain CLI. Build/benchmark pending.

## AP checkpoint, a33e6a4c29: benchmark failed, not a timing success

Cargo CLI/example build passed4m27s. Native cold fixture benchmark stopped after192.382361s with missing wire list object; no published baseline, no subsequent timing cases. Receipts E:/dmb-bench-20261002-ap. Staged resident-to-addressed list replacement exposed that CodeObjectStore::read_owned only read durable Store records and ignored its pending staging buffer. Next source snapshots requested pending immutable bytes under the same staging/commit mutex, releases it before reading only remaining durable keys, then validates every handle/digest/shape under the original bounded read budget. No flush-per-read shortcut; shared restore/prefetch/pipeline path fixed. This source still requires build/benchmark.

Three coding agents are implementing the generic sparse physical-range relocation core, compiler authoritative recipe capture/admission, and owner output fragment composition over that same core. Recipes include exact external symbol sites, relative range-owned references, ordered string membership, debug mapping and owner attachment effects. No integer scanning or proof weakening can license historical absolute bytes. Root added skeleton stage attribution; full structural support and measured benefit remain pending.

AQ coherent source adds one dm-output sparse typed relocation module and compiler range recipe production admission before per-proc symbolic hydration. Recipes capture real OutputRelocation/ObjectWitness/debug operands plus typed schema sites, current scoped external/static bindings, and shared ordered StringIndex simulation. Exact physical variants stay first; projected variants republish under current exact assignment proof. Fullprefix preflight precedes logical mutation. Unsupported helper/list/mob/reference domains, ambiguous owner slots, shifted reserved-hole windows and changed authored-debug mappings retain ordinary replay. Coverage counters distinguish actual projected procedures from implementation presence. Owner envelope now has a narrow identity-layout physical composition path through the same range core, bounded witnesses/class recipes/dynamic side effects and batched source barriers; nonstatic closed programs with empty incoming mutable member lists and exact cursors only, cold deferred capture/relocated owner coverage still open. Combined Cargo build active; no success/performance claim yet.
AQ Cargo CLI/example build passed3m56s; committed42d821b906. Native fixture cold publication succeeded353.918295s, unchanged.780090s; subsequent cases still running. The staged-list visibility failure from AP no longer stops cold publication. Cold timing is qualified: an old-cache archival attempt overlapped part of this run and was stopped to avoid I/O interference; therefore do not treat its cold time as a clean speed comparison. Partial old AH cache archival retains both E:/dmb-bench-20261002-ah-cache and D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-ah-cache; neither is an active benchmark cache or a completed archival claim. Receipts/logs remain on E. Next clean cold benchmark must wait until all archive I/O has stopped (archiver exit -1).
AQ native benchmark finished all publication cases: body30.559210s/revert7.392158s; newvar155.845558s/revert29.416318s; freshcached.320895s; freshbody38.782519s. Native publication success only, no semantic validation. Portable ranges actually reused99ranges/65,893procedures for newvar, one reserved-slot projection miss; projection34.356s remains too slow. New source batches sparse source-code reads in≤256-object/8MiB windows (rather than per-list sessions), validates unchanged operands without output copies, batches consecutive typed-row sites and adds component counters. Cold owner capture now uses immutable tokens plus bounded1024-owner/8MiB typed window publication. Root fixed segmented transition cache wholesale clears at8192 entries despite9734files: byte cap remains32MiB, count bound65536, overflow transitions are ephemeral rather than deleting reusable proofs, weak-key replacement charge corrected. Coordinator now preserves bounded encoding caches when reclaiming duplicate shared lookup ownership and lets the existing pool compact/evict other retained state within the same memory budget. These changes require the next build/benchmark.

AR checkpoint 8960223d0e: Cargo CLI/example build passed4m50s. Clean native benchmark launched with fresh E:/dmb-bench-20261002-ar-cache, two workers,3072MiB private cap; no archival or concurrent Cargo job. Captured executable isolates subsequent coding-agent edits. Three agents now extend authoritative procedure-prefix membership, shared typed prefix relocation, and relocated owner output using the existing recipe architecture. Root found pressure trimming still cleared the transition cache in AR; subsequent source partitions a64MiB shared retention budget across bounded transitions, modified declaration memos and duplicate semantic lookup ownership. That follow-up is not measured by AR. Full semantic correctness and six-worktree acceptance remain unverified.

AR partial native results: cold390.641761s, unchanged3.744733s, body42.177340s/revert8.127063s; structural cases ongoing. This regresses AQ body30.559s and AO clean cold353.141s. Encoding cache now actually reuses845windows/448misses, but body code-source read5.020s/256windows41.65MB, core proc validation4.586s and modified-declaration scan4.082s remain. Transition hits0/misses759 confirms pressure trimming erased reusable transitions; pending64MiB partition addresses this, unmeasured. Body peak private about2252.6MiB below3072 cap. No correctness/runtime claim. Next coherent frozen source has exact occurrence-aware owner prefix authentication and relocated owner replay; statics still conservative fallback.

AR attribution correction: physical range capture totals are process-cumulative; body adds one310-proc capture and about.001s list stage, not12.908s. Output audit identifies serialization frontier counting repeated addressed immutable empty rows before deduplication: proposed unique-digest1024/8MiB frontier plus4096 logical row cap allows shared locals/args to avoid fragmenting code windows. This is a pending measured optimization, not implemented yet.

AR completed native publication successfully: addvar174.491452s/revert29.841034s; freshcached.420520s; freshbody42.864853s. All slower than desired, no semantic tests. Next source includes occurrence-aware prefix recipes, shifted-cursor owner projection, transition budget retention and unique-object serialization frontiers. These require Cargo and measurement before speed claims.

AS coherent Cargo build passed4m47s after fixing owner external-string witness/relocation-read variable shadowing caught by compilation. Source checkpoint includes prefix membership, shifted owner recipe, bounded retention partition and unique-object serialization frontier. Native benchmark pending; no semantic validation.

AS native partial: cold359.883377s, unchanged3.481631s, body38.863589s/revert8.131711s. Body modified declaration transitions756hits/3misses,20,266scanned bytes vs AR51,333,684bytes; collection.008s vs4.082s. Structural scan.007s. Actual shifted owner fragments307reused/7283missed; coverage still limited. Serialization windows160 vs AR256 but source reads5.229s still high; metadata845hits448misses. Full structural/fresh-process cases ongoing. No semantic tests.

AS native run completed: newvar151.462162s/revert28.278427s; freshcached.338656s; freshbody42.372337s. Retained body38.863589s and cold359.883377s remain slower than earlier best AB. Native publication only; tests/runtime excluded. Next source supports append-only typed VariableFooter ledger without growing-prefix hashing/copies, static metadata restoration and authenticated compact invocation order/frame/helper projections. Final coherent integration required before Cargo.

AT Cargo CLI/example build passed4m42s after compile fixes for WireListSource import and borrowed Option candidate access. Shared append-only static footer mutation ledger and actual metadata sideoutputs integrated; compact v7 directory/order/frame/helper proofs and bounded persisted graph range roots wired. Inherited owner prefixes/nonclosed expressions remain fallback; roots require exact accepted binding/current candidate identity. No tests or runtime. Native measurement pending.

AT native partial: cold370.382541s, unchanged3.572594s, body39.024797s/revert7.736684s; newvar162.573013s. Directory shortcut reduced body summary calls from273,664(AR) to467(AT), yet overall timing remains39s. Cold declaration model22.536s contains13.299s declaration-fragment commits plus4.757s resolved-declaration commits; type defaults31.112s includes24.868s wire stage/18.842s operation commits. Next source adds global64MiB authenticated payload arena, class slot4 append reuse and context-page/order root shortcuts. Root moved retention maintenance after authenticated receipt miss; avoids retained unchanged-response cleanup cost without skipping input/output proof or allowing new state allocation before budget maintenance. All changes unmeasured pending Cargo.

AT completed native publication cases: revertvar31.372198s; freshcached.328071s; freshbody40.864177s. No tests/runtime. Next AU source frozen with bounded authenticated payload arena, inherited defining-variable append ledger, graph candidate-page shortcuts and receipt-miss-only retention maintenance. Cargo is the next gate; correctness and full architectural completion are not claimed.

AU Cargo CLI/example build passed5m06s. Production includes global64MiB authenticated payload arena with pressure accounting, shared defining-variable append ledger, exact candidate-page/order roots, deferred retention on receipt misses. Cold audit identifies codegen fresh worker CPU~11.6s, procedure-graph publication335MiB/32.99s, wire-list writes74.65MiB/24.61s plus8.27s connection overhead. Remaining cold time dominated by durable metadata/object publication, not lowering CPU. No tests/runtime.

AU partial native: cold337.096377s, retained unchanged.007821s, body48.446820s/revert7.156241s. Graph101pagehits/0rowfallbacks/1context-orderhit, but core reference validation15.227s regressed vs~4-5s. Serializer code-source reads2.078s vs~5s; global arena64MiB full,71,401hits account only2,045,422bytes while39,599,080bytes still read. Tiny object index population may evict large payloads; bounded admission policy under audit. Source next migrates declaration/default direct records to compressed generic PackedRecords, graph metadata compression/borrowed witness projections, and durable arena staging skip. No semantic tests.

AU completed native publication: newvar150.485066s/revert21.884509s; freshcached.288090s; freshbody51.628531s. Current output audit identifies proc validation14.176s individual locals/argument list reads; next source batches≤256procs/512lists/8MiB through existing shared validator without instruction hydration. Arena admits≥128B or exact empty-list only, still64MiB cap; committed payload admission skips exact durable restaging. Generic packed query pages and prepared graph metadata use bounded versioned LZ4 envelopes. Declaration/default direct records moved to existing packed index with fallback, reverse witness projection avoids repeated deep clones/hash. Old AM cache fully archived from E to D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-am-cache between heavy jobs; receipts stay E, archival exited0 before next build/benchmark.

AV coherent Cargo CLI/example build passed4m31s. Includes packed declaration/default publication, versioned bounded LZ4 generic query pages and graph prepared metadata, borrowed reverse witness projection/window, durable staging reuse, byte-prioritized payload arena and bounded proc metadata preparation. No tests/runtime; benchmark pending. Generic packed storage domain migration is explicit and producer old direct rows remain fallback where present.

AV native partial: cold317.020461s, unchanged.006671s, body40.047830s/revert7.331011s. Bounded proc metadata preparation reduced proc validation from AU14.176s to2.172s; total reference finalization3.236s. Arena now37.46MiB authenticated byte hits,4.19MiB actual reads vs AU39.6MiB,54.43MiB resident/no evictions. Raw graph prepared190,286,693B stored93,710,393B on observed body stats. Remaining global publication/composition and warm input preparation keep body40s. Next generic output patch object aims to persist sparse relocation recipe over authenticated base code instead of dense physical variants; not yet implemented/measured.

AV native run finished: newvar164.279697s/revert23.214777s; freshcached.276508s; freshbody39.912954s. Structural20.072s discovery/preprocessing and134.081s compiler remain expensive. Next source has changed-page graph seal, remaining packed owner/source publication, safe speculative default skip, typed page identity normalization, and pending authenticated sparse code projections. Root added decoded page/offset reuse inside the existing generic64MiB verified packed arena (same single key/budget, authenticated current head still read), LRU eviction, decoded-hit/byte counters and Coordinator external accounting. This addresses potential repeated decompression after page compression; effect unmeasured. No tests/runtime.

AW coherent Cargo CLI/example build passed5m30s. Production sparse code handles retain authenticated immutable base plus bounded recipe; common serializer/materializer verifies original operands/final digest, nested plans flatten or fallback. No dense code variant publication on supported relinks. Source barriers protect base durability. Includes graph changed-page seal, remaining owner packed publication/speculative preparation skip, exact typed slice identity normalization and decoded generic page cache within same64MiB cap. No tests/runtime; native benchmark pending.


### Host native-build admission

Coordinator build requests now acquire a per-user OS file-lock slot after both
retained and authenticated disk receipts miss. Unchanged builds bypass this
queue. The slot covers discovery, compilation and generation publication, and
is released on ordinary returns, unwind or process death. All worktrees share
`LOCALAPPDATA/deepquarry-compiler/native-admission-v1` (HOME/USERPROFILE fallback).
Default admission is one heavy native build; `DM_NATIVE_BUILD_SLOTS=1..4` permits
explicit concurrency. Use the same setting across compiler processes. Waiting
polls every 100 ms and fails after 30 minutes; the admission API accepts a
cancellation flag, but current Coordinator request transport has no cancellation
signal and therefore passes none. Process termination releases a waiting or
held request without a stale-lock cleanup protocol.

This bounds concurrent heavy builds, not total host memory: retained daemons,
other tools and each admitted build still consume memory. Higher slot counts
must be chosen for available memory. Six-worktree acceptance has not been run.

AW benchmark interrupted before a final report: observed stdout cold338.600877s, unchanged.011486s, body52.696840s/revert5.595800s; structural case not completed/receipt phases empty. No active benchmark process remained at the next heartbeat. Do not label this a completed native validation run or attribute interruption to a compiler fault without evidence. Body constants phase8.944s and primary dynamic initializers5.844s remain concrete bottlenecks. Pending next source adds bounded constant-placeholder closure reuse, v5 transactional dependency edges/orphan packed-page maintenance with consistent read snapshots, default single-heavy-build host admission, typed identity memo and projected-window bound corrections. No tests/runtime. GC preserves historical named roots until explicit retirement and legacy locator namespaces conservatively retain their pages; full semantic DAG history collection is not complete.

AX source checkpoint: old AO cache archival completed with exit 0 before Cargo. Receipts remain on E; cache moved to D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-ao-cache. Static reviews tightened projected metadata window accounting and reject explicit packed-page deletion while dependency inventory migration is incomplete or legacy locators protect it. Cargo -j1 CLI/example build started; no tests or runtime runs. Initializer range integration is being prepared separately and is excluded from this build until frozen.
AX build paused deliberately: initializer agent reported partial source saved while Cargo was active. Cargo stopped with exit 1; no executable captured and no successful build claim. Waiting for source freeze, then rebuilding the coherent snapshot including initializer integration.
AX coherent Cargo CLI/example build passed in 3m56s after all agents froze. Captured executables in tools/dmb/target/bench-executables-20261002-ax. Includes portable initializer projection through existing generic recipe/StringPlan; actual initializer inventory changes still invalidate the whole initializer range. No tests or runtime validation. Next native benchmark uses two workers and 3072 MiB cap, with fresh AX cache and no concurrent build or archival.

AX partial native results: cold 419.432432s, unchanged 0.010245s, body edit 46.375571s, body revert 4.473574s. Structural and fresh-process cases remain pending. Cold regresses AV317s and AW partial339s. Constant closure summaries hit all55,539 lists and reduced this body phase to0.480s, but reference finalization regressed to12.475s and initializer relinking still4.885s. Full initializer portable admission was impossible: graph range identities allow at most1024keys; primary has12643, modified1278; primary physical capture also exceeded1024-token budget. Pending bounded owner chunks fix those admission limits and share one binding-map digest. No correctness claim. Cold store transaction attribution: declaration fragments42.520s, procedure graph25.585s, wire objects22.501s. Pending generic bounded bulk code staging amortizes remaining lock/filesystem overhead; it does not eliminate leaf database transactions. Pending producer-owned invocation manifest/selector and graph context-head edges use transactional dependency APIs; automatic historic root retirement remains disabled until lazy readers have pins.
AX completed native publication: add-var140.905392s/revert29.394630s; fresh cached0.284641s; fresh body46.558667s. All native publication cases succeeded; no semantic/runtime tests. Actual validation regression is class metadata lists10.432s, proc metadata1.998s; pending class caller uses existing bounded reference preparation. Next source adds bounded bulk object staging and aggregates incoming dependency counts once per distinct transaction target instead of per locator; exact old-edge/deletion checks retained. Old executable captures except AX moved from workspace to D:/dmb-bench-executable-archive/20261002 after benchmark completion; old AV cache archival in progress to recover E disk space before next Cargo. Old cache receipts remain on E.
Old AV cache archival completed with exit0 before AY Cargo. Cache preserved at D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-av-cache; receipts remain on E. All AY code is frozen: bounded initializer chunks/shared binding digest, generic bulk code staging, class metadata preparation, transactional manifest/context ownership edges, and aggregated incoming counts. Cargo -j1 CLI/example build started. No tests/runtime.
AY coherent Cargo CLI/example build passed4m01s. Captured tools/dmb/target/bench-executables-20261002-ay. Next real fixture benchmark uses fresh E cache, two workers/private3072MiB, no overlapping build or archive. Source includes authenticated owned selector/manifest/context dependencies with bounded fanout, but no automatic history root retirement/live-reader pins; output semantics still unverified by request.

AY native benchmark completed all publication cases: cold360.670799s, unchanged0.008135s, body32.980187s/revert4.582618s, add-var121.520950s/revert25.093912s, fresh cached0.281901s, fresh body30.400961s. This improves AX419.43/46.38/140.91s but cold still regresses AV317.02s and older AB172.98s; one edit is not near-instant. All1774 initializer chunks were exact hits for measured body, summed0.235s; projected-hit count0, so do not claim measured shifted initializer projection yet. Constants55,539summary hits/0.429s; class validation1.592s versus AX10.432s, total reference validation3.799s. No semantic/runtime verification or tests. AY immutable objects remain named leaves; next source prototypes schema6 rooted raw payload publication/direct verified reads plus CodeObjectStore adoption, conservatively retaining batch roots indefinitely. Root lexical resource query now schedules only misses, preserves bounded resident proofs on overflow, and hydrates/flushed optional cache data in bounded windows. Next source also admits closed owners with unchanged inherited member families under exact typed input witnesses; mutations still fall back. These next-source changes are unbuilt/unmeasured. AX cache archival began after AY completion to recover disk space; no benchmark/build overlaps archival.
AX cache archival completed exit0 before AZ Cargo; full cache preserved under D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-ax-cache, receipts remain on E. AZ coherent build started with all coding agents frozen. Schema6 rooted content objects publish raw payloads plus owning root atomically inside existing Store, no per-leaf HEAD. Legacy named reads remain fallback on absence only; corrupt data errors propagate. Same-store content-derived batch roots remain indefinitely retained; full history collection/live reader pins still unfinished. Trace now counts actual object payload bytes/leaves as well as named root bytes, so the metadata reduction cannot hide leaf write costs.
AZ initial coherent Cargo passed3m12s. Static follow-up closed root mutation bypass: reserved content roots reject ordinary Put; deletion requires present exact witness; existing root descriptors authenticate and conflict on different ownership before raw publication. Rebuild passed2m07s, final executables captured tools/dmb/target/bench-executables-20261002-az. No tests/runtime. Next native benchmark still pending; raw leaf savings are not measured yet.

AZ native publication completed: cold313.851005s, unchanged0.011232s, body29.458057s/revert4.017614s, add-var139.153978s/revert24.544595s, fresh cached0.284678s, fresh body25.119969s. Cold/body improve AY360.67/32.98s; structural regresses AY121.52s. These are single native publication runs, not semantic validation. Body compiler17.492s, serialization2.362s, discovery3.178s, reference validation2.200s. Pending schema7 implicit locator edges, lazy projected-plan identities, and bounded semantic owner frontier are unbuilt/unmeasured. No tests or DreamDaemon run.
AY cache archive completed exit0; full cache preserved at D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-ay-cache, receipts remain on E. Static lazy projection review fixed hydration recipe memory accounting; store review rejects nonempty untagged stores rather than enabling implicit GC.
AZ cache archive completed exit0 before BA Cargo; full cache preserved on D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-az-cache, receipts remain on E. All BA coding agents frozen. Source adds schema7 implicit physical locator dependencies, lazy projected-plan artifacts, and bounded disk semantic owner frontier with transactional logical ownership edges. Frontier restores identities after frontend eviction; source shards remain authoritative and structural builds still hydrate them. Cargo -j1 CLI/example build started. No tests/runtime.
BA coherent Cargo CLI/example build passed4m08s after fixing frontier available-key collection to BTreeSet (Key implements Ord, not Hash). Captured tools/dmb/target/bench-executables-20261002-ba. Native benchmark next with fresh cache, two workers/private3072MiB. No tests/runtime. Schema7 migration execution and lazy projection/frontier speed improvements remain unverified.
BA partial native timings: cold323.788719s, unchanged0.008268s, body32.904569s/revert4.739848s. These regress AZ313.85/29.46s; new mechanisms are not yet a measured improvement. Structural/fresh-process cases pending. Next-source prototype corrects projected owner external-string admission, shares private authenticated store preparation, and adds persistent generic ordered output directory; these source changes are not part of frozen BA executable and are unbuilt/unmeasured.
BA completed native publication all cases: add-var162.424476s/revert44.459083s; fresh cached0.736209s; fresh body41.267359s. Combined with cold323.788719/body32.904569, this regresses AZ across edited cases. No semantic/runtime validation. Trace confirms semantic frontier publication succeeds but restoration rejects before model construction, so structural reuse improvement is not active; bounded rejection diagnostics and producer/consumer investigation underway. Generic persistent composition directory remains in development and has no compiler integration yet. No completion claim.
BB coherent Cargo passed7m32s after correcting composition directory match-arm punctuation. Snapshot tools/dmb/target/bench-executables-20261003-bb. Includes bounded restore rejection diagnostics, shared prepared Store payloads, projected owner external string admission, and persistent directory foundation (not yet a compiler consumer). Other external dq_analyze Cargo activity observed during build; no processes from other tasks interrupted. Next benchmark reuses BA cache for restore diagnosis, not a cold-build measurement. No tests/runtime.
Next-source prototype frozen: production ListObjectTable shares bounded immutable chunks for snapshots/range append and bounded generic splice; typed metadata/serialization remains flat and composition directory not yet a compiler consumer. Checked ProcedureFragments flush propagates source/code/metadata failures and conflicts; pressure-drop state is sticky and clears newly queued optional cache bytes without acknowledging durability. Composition retained-child authentication budget explicitly bounded64MiB, default Store API8MiB preserved. These changes unbuilt/unmeasured. BB first baseline is still regenerating fingerprint namespaces against BA cache; only initial frontier head-absent diagnostic observed, no generated-head restore rejection yet. Other-task Cargo activity makes timing comparison noisy; one heavy job from this task remains active.
BB native publication completed: baseline490.835225s, body46.709357s/revert8.826336s, add-var132.567293s/revert41.067260s, fresh cached0.417410s. Baseline regenerated emission-fingerprint namespaces against existing BA cache, so not a clean-cache cold measurement; external Cargo contention observed. Generated frontier rejected page unavailable. Root cause confirmed: compiler ordinary Store dependency commit converted packed inline locator headers into CAS envelopes, violating PackedRecords 68-byte inline locator encoding. Fix requires generic atomic inline-preserving packed writer with external logical dependencies, plus rewriting malformed derived locators. No authentication relaxation, no tests/runtime. Inactive AW cache archival underway before next Cargo; BA/BB cache preserved for diagnosis.
AW archive completed exit0 before BC Cargo; full cache retained on D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-aw-cache, receipts remain on E. BC coherent Cargo passed4m26s; captured tools/dmb/target/bench-executables-20261003-bc. Includes atomic external-dependency packed publication and authenticated direct frontier restoration, production list chunk sharing, checked fragment publication. Frontier benefit not yet measured; composition directory compiler consumer still absent. No tests/runtime. Next bounded real-fixture benchmark uses preserved BA cache and will regenerate compiler fingerprint namespaces; baseline is not a clean-cache cold measurement.
BC native publication completed: fingerprint-regeneration baseline278.679326s, unchanged0.010845s, body37.562488s/revert5.894457s, add-var127.632217s/revert29.610681s, fresh cached0.295913s, fresh body35.741566s. Existing BA cache reused, so baseline is not clean-cache cold. Frontier restored44,960 owner identities in0.151s with17,077,466 resident bytes. Structural edit rebuilt one owner instead of44,960; semantic owner stage1.954s. Full structural127.63s remains far above3s target and body slower than AZ29.46s. No semantic/runtime tests. Next source: Store exact payload+edge admission frozen; compiler prepared physical range effects and composition forest integration under review, unbuilt/unmeasured.
AU cache archive completed exit0 before BD Cargo; cache preserved under D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-au-cache. BD coherent Cargo passed6m53s, captured tools/dmb/target/bench-executables-20261003-bd. Real warm range-hit path now installs certified shared typed/list effects under exact graph/StringPlan/current owner-prefix/store/allocation proofs, with authenticated committed forest membership and checked publication. Integrity failures propagate. Same-layout directory leaves replace incrementally; unsupported gaps/changed prefix use existing composition. Each block still undergoes current semantic/debug/string proof and cold starts reconstruct effects, so this is not full subtree skip. Full retained backing accounting conservative; shared mutable store growth accounting still needs generic ledger. Next benchmark uses fresh BD cache for genuine clean-cache cold and edit measurements. No tests/runtime.
BD clean-cache native publication completed: cold457.016388s, unchanged2.375775s, body41.689759s/revert8.051565s, add-var160.747318s/revert34.014587s, fresh cached0.329637s, fresh body44.350699s. All cases published; no semantic/runtime tests. Regression versus BC existing-cache278.68/37.56/127.63s (baseline cache conditions differ) and AZ313.85/29.46/139.15s. Ordered composition retained_reused=0 in every phase: native CanonicalSession bind_project never bound the directory, so committed-live membership remained absent; adapter fix in progress. Prepared cache accounting also had repeated shared-store charges, now generic ledger source frozen/unbuilt. Incoming declaration witness prototype frozen, canonical reverse-resource index/caller being adapted. No completion claim.
BE coherent Cargo passed6m48s, captured tools/dmb/target/bench-executables-20261003-be. Fixed production bind_project composition initialization and added bounded selection/mismatch/publication diagnostics. Generic live retained-memory ledger deduplicates shared typed/list/code allocations; local preparation cap excludes only exact weaklyregistered parent arena, stillchargedglobally, foreignstores remaincharged. Typed incoming declaration witnesses separate semantic identity from protected physical mutation checks and use generation-frozen O(1) resource reverse lookup. All new speed effects unmeasured. Next run a bounded 1,100-procedure compile microbenchmark to inspect actual reuse before realDeepQuarry benchmark; no tests or runtime launches.
BE compile microbenchmark1100fixtureprocs completed: baseline2.902392s, unchanged0.004386s, body0.641745s/revert0.116500s, addvar1.273440s/revert0.100691s, freshcached0.003794s. Actual retained physical replay hits1/1 on body, no prefix/store/content mismatches; two committed blocks, ~1MiB retained. Structural allocation change used existing projection fallback. These micro timings are not DeepQuarry timings or semantic correctness evidence. Real DeepQuarry BE benchmark now running with preserved BD cache, so baseline will regenerate fingerprint namespace rather than clean-cache cold. No tests/runtime.
BE real native publication completed: fingerprint-regeneration baseline343.385943s, unchanged0.010778s, body49.438823s/revert6.401515s, add-var157.123324s/revert34.044098s, freshcached0.427145s, freshbody41.425397s. Existing BD cache reused; baseline is not clean-cache cold. No semantic/runtime tests. Native orderedcomposition still0hits: bodycommittedlive102 butpreparedabsent101. Production bind_project lacked exactparentcodearena registration, so local64MiB guard counted externalarena growth and discarded preparations; common artifact setup factoring/fix underway. Cold frontend pool also exceeded512MiB (idle1.075GB/skeleton733MB) and trims remain relevant. Typedwitness raisedowner outputhits5372 vsBC3892 butwire28.792s vs13.421s; nextsource narrowsrequested variable scope IDs. Persistent stringlookup/ordered sidecars/subtree effects underimplementation, generic packed snapshot admission optimization assigned.

### BF follow-up preparation (2026-10-03)
Integrated shared literal lookup snapshots with allocation accounting, chunked procedure sidecars, common output artifact binding for both entry points, requested-variable-only owner scope proofs, and snapshot-local packed page reuse. Exact packed-record batches can now finish at an authenticated read snapshot without taking a write transaction. Prepared physical subtree composition helpers exist, but the authoritative subtree query selector remains unfinished.
The first coherent Cargo build found a missing OrderedRows iterator adaptation; fixed the call to use iter(). The replacement Cargo -j1 build is in progress. No new timings or semantic validation are claimed. AT cache archival finished successfully, preserving the cache on D: and freeing space for the next bounded benchmark.
BF Cargo build completed successfully in 3m55s, captured as bench-executables-20261003-bf. Native 1,100-proc fixture: baseline 2.284498s, unchanged 0.003634s, body edit 0.399376s, body revert 0.087274s, add-var 0.850877s, add-var revert 0.078269s, fresh cached process 0.003347s. These are synthetic fixture publication timings, not DeepQuarry or semantic validation. Real BF benchmark started using the existing BD cache because available E: space was approximately 7 GB; its baseline must be labeled cache namespace regeneration rather than clean-cache cold. Workers=2, private limit=3072 MiB. No tests or DreamDaemon were run.
Follow-up prototype: invocation-order proofs now support up to 64 existing windows, composing authenticated current manifest leaf digests with exact boundary pieces. Complete aligned leaf digests are cached only inside the authenticated manifest instance, bounded by its two-million-row limit. Existing single-window identity is unchanged. Store publication also avoids allocating/sorting target vectors for schema7 physical-only locator edges and deduplicates bounded target-existence probes inside the same transaction. These later changes are not in the captured BF executable and have not been built or benchmarked yet. Source/debug query indexing and authoritative full subtree selection remain unfinished.

### BF real DeepQuarry results
BF native benchmark completed successfully using existing BD cache (namespace regeneration baseline, not clean-cache cold): baseline 328.016869s; unchanged 0.008183s; body edit 38.693215s; body revert 6.340781s; add-var 115.236395s; add-var revert 26.303582s; fresh cached process 0.293798s; fresh-process body edit 36.216567s. Native output publication succeeded; semantic correctness was not tested. Compared with BE, body improved from49.438823s and add-var from157.123324s, but remains far above the intended iteration targets. Actual ordered composition still reports retained_reused=0 (body:91 admitted,11 rejected,14,146,772 retained bytes), so parent-store binding alone did not resolve the real replay miss. Further diagnosis is required. One-owner structural recomputation is active (46,692 reused/1 derived). The next coherent build includes lazy encoded declaration members and production subtree batching; those are unmeasured, and per-child current query discovery remains.
BG coherent Cargo build succeeded in5m23s; captured executable and started bounded real benchmark using existingBDcache. Follow-up context restoration fix preserves every authenticated roster position when a current candidate already exists, then explicitly revokes that candidate's page. Previously skipped candidates could make the restored page inventory incomplete, forcing the full context seal. This prototype is not in BG and is not built/measured yet. Exact candidate and roster validation in seal_changed_context_pages remains mandatory.

### BG real results and next prototype
BG publications succeeded, but iteration regressed: baseline395.955202s (existingcache namespace regeneration), unchanged0.011287s, body60.001106s/revert8.364422s, add-var176.440420s/revert42.063250s, fresh cached0.404615s, freshbody40.960126s. Retained composition remains zero-hit, so integrated subtree batching has not yet yielded real reuse. Freshbody context seal5.405s remains a measured bottleneck. No semantic tests were run. Pending follow-up includes context roster/page revocation fix (committed), generation-protected physical preparations with optional snapshot eviction, batched override rows, and100ms idle store reuse with unchanged250ms ownership/64MiB cache cap. These later changes are not in BG. AS inactive cache archival has started to preserve disk space; completion is not yet claimed.
Follow-up read-only diagnosis found two generic ownership problems: PreprocessCache::load_unit drops its only Store handle after each read, defeating idle reuse; it should retain a handle scoped to the cache binding. The reverse context index selects only global latest, so another structural generation/worktree can displace an otherwise compatible proof. Addressing its head by exact context/order/primary identity is needed alongside page roster restoration. Agents are implementing these through the existing store/query paths. No subsequent measurements yet.
AS inactive cache archival completed successfully with all files preserved under D:/dmb-bench-cache-archive/20261002/dmb-bench-20261002-as-cache; E: free space is now approximately11GB. Retained preprocessing Store handles and stable addressed context reverse-index heads are implemented, with latest as compatible fallback and transactional dependency ownership preserved. These changes and the earlier protected retention/override/session fixes are entering the BH coherent Cargo build; no timings or semantic correctness claims yet.
BH coherent Cargo -j1 build succeeded in6m02s. Captured bench-executables-20261003-bh; real DeepQuarry benchmark started with a NEW empty BHcache (this baseline is clean-cache cold), workers2/privatecap3072MiB, all native publication cases plus freshprocess body edit. Results pending. Next separate coding slices: exact ephemeral tagged owner entry identities for prepared replay, bounded checked typed-page publication batching, and helper roster page reconciliation. Permanent historical object roots remain conservatively retained because safe retirement requires transitive same-store ownership plus live reader pins; do not infer complete GC architecture.

### BH clean-cache real DeepQuarry measurements
Clean-cache baseline405.489114s; unchanged0.011111s; body53.741433s/revert7.496475s; add-var157.945398s/revert13.729657s; fresh cached0.376367s; freshbody38.674794s. Native publication succeeded, no correctness tests. Context page composition is now ACTIVE for warm body (1 rebuilt/80 reused,190218bytes), reducing its seal to0.142s; original body record finalization in BF took4.872s seal. Overall body remains slow and retained composition still0:101preparedentries exist by end but lookup reports absent at selection. Optional snapshot eviction improved retention count, not real reuse. Batched override still27237 rowwindows and2.66–3.68s; it is not nearconstant yet. Pending next build: exact tagged owner entries, authenticated no-op typed publication windows, helper roster page reconciliation. AR inactive archival started before next build due available space~4GB; completion pending.
AR archival completed successfully, preserved D: snapshot and recovered space(~9GBfree). Confirmed remaining BH retained-replay loss: frontend_pool evicts the entire semantic frontend after cold publication under its effective external-memory-adjusted budget, taking99prepared ranges with it; next body starts with0. This is now a lifecycle separation fix, bounded detached output residency with exact same configuration/CodeStore and unchanged poolbudget, rather than raising memorylimits. BH preprocessing handle retention eliminated previous846reopens. Further coding: generation-local8window/4MiB override gather, close-cause diagnostics, existing graph memo aggregate records, detached output lifecycle. No measurements for these changes yet.
Detached output residency is implemented: semantic frontend eviction moves the existing checked procedure/composition state and original CodeStore into a separate bounded pool-owned residency. Exact project/configuration/cache/namespace gates restore it; current graph/source/debug proofs remain mandatory. The same effective poolbudget charges full residency and can evict it if necessary. Aggregate graph memo API is also implemented in the existing map and16MiB budget, version2≤64leafchildren/192pages/512KiBwire; selector wiring and leaf-query bypass remain unimplemented. These changes enter the BI coherent build; no benchmark claims yet.
BI coherent Cargo -j1 build succeeded in4m36s. Capturedbench-executables-20261003-bi from6954f0f035 plus prior4c807 fixes. Clean-cache real DeepQuarry benchmark started (new BIcache) workers2/privatecap3072MiB. Await actual detached-residency restore/preflight hits and publication results; no speed claim yet. No Rust/DM tests or DreamDaemon. Sourceunlocked for subsequent aggregate selector integration and bounded store algorithm work; captured executable is fixed.
Follow-up implementation: bounded unlicensed aggregate intents share the existing memo map/budget; they cannot be returned or persisted until successful context seal licenses current leaf page roots and checked child ownership publication. Revocation/failure clears intents. Cold store publication now borrows already-validated keys and uses their already-encoded source names, eliminating repeated JSON decoding/encoding per packed locator in the transaction. These are not in BI and not yet built/measured. Aggregate selector wiring is still active separately.
BI partial real results (benchmark still running): CLEAN baseline347.177170s, unchanged0.009508s, body33.563269s, bodyrevert5.992526s. Crucially REAL outputresidency detached101125715bytes and restoredtrue; bodybegin retained96/protected96, preflighthits95 with0cursor/store/pointer/kind/content mismatches; ordered composition retained_reused=95,admitted0,rejected7. Thus detachedlifecycle fixes measured previouszerohit problem. Warm contextseal0.304s. Overridewindow optimization has read amplification:1342windows/1,374,208decodedpaths for~63kqueried paths,3.979s, so fewerreadcalls alone did not improve thispass; agent migrating it to existing emitted sidecar paths. Structural/freshprocess results pending. No semantic tests.
BI full real native run completed: cleanbaseline347.177170s, unchanged0.009508s, body33.563269s/revert5.992526s, add-var118.268964s/revert8.855697s, freshcached0.260461s, freshbody28.217117s. Publication successful; semantic tests not run. Subsequent integrated aggregate selector/cold intent producer and bounded ordinary string replay previews are implemented, still currentquery discovery perchild. Sidecar paths now replace authored-path typedwindow decoding. These changes are not measured yet. Store review found graphflush ignored Commit::Conflict before durable-witness marking; fix in progress. APinactivecache archive started before nextbuild (complete not yetclaimed).
Store follow-up: LowerCache no longer clones pending payload bodies into Change batches; it moves them temporarily and restores on Err/Conflict. ProjectGraph flush now requires Applied before publishing committed_witnesses and restores pending bodies/accounting on failure. Graph admission no longer clears a failed bounded pending batch; it declines new admission until retry can flush. No new storage schema/API; changes unbuilt/unmeasured. Next coherent build waits for ongoing APpreservingarchive to finish.
BJ coherent build succeeded in3m10s after correcting accounting helper placement and private proof memory access. Captured20261003-bj; real benchmark started using existingBIcache, so baseline is namespace regeneration rather than clean-cachecold. Workers2/privatecap3072MiB. Bounded orchestration agent now owns active benchmark45161 and subsequent coordinated singleheavyjob cycles to prevent scheduledwake-up gaps; coding agents have workerprepared-payload and fullsubtree-currentquery slices. No tests or DreamDaemon, no completearchitecture claim. AP archival finished successfully preserving D:snapshot.
