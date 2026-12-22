# Compiler core replacement

The target is an empty compiler cache to a runnable RustyDream station in under
five seconds under contention. Report admission delay, compiler time and elapsed
time separately. A retained daemon, an undo, or a second view of a primed
worktree cannot establish this result.

## Independent RustyDream compiler

The new crate is `tools/dmb/crates/rd-compiler`. It shares DM preprocessing,
grammar, worker primitives and the runtime image definition. It has its own
revision model, declaration collector, lowering, relocation and image builder.
The compiler directly emits native instruction tables and the map. It reuses
the existing image format, loader, FILE_DIR resolver and DMM parser. The shared
daemon admits inputs and publishes the verified bundle. No compatibility
compiler is called on rejection. The production daemon still uses the prior pipeline by default.
Building dmbc with the rd-native-compiler feature routes native bundle requests
through this compiler, using the existing daemon and input admission checks.
Compatibility output is unchanged. The measurements under **Earlier compiler** below
describe that pipeline only.

- [x] Keep immutable revision inputs and journal provenance private to a workspace.
- [x] Intern exact syntax and symbolic methods concurrently across active worktrees.
  Drop the underlying entries after the last consumer releases them.
- [x] Repartition at verified syntax boundaries. Compare edited indexes with fresh
  expansions including origins, dependencies and skeletons.
- [x] Bind symbolic operands against the requesting build. Reuse machine-independent
  procedure code only for equal resolved operands.
- [x] Emit native ProgramImage directly for supported programs. Deserialize and
  execute focused programs in RustyDream's reference interpreter.
- [x] Test two worktrees with distinct procedure edits, undo and a macro switch.
- [x] Inherit direction and layer across late parent declarations. Preserve a
  child's explicit default, zero or null where the loader would otherwise
  overwrite it with the parent value.
- [ ] Complete DM semantics and compare builtin layouts and procedure chains
  with the running game.
- [ ] Move the remaining declaration collection and binding work off full scans.
  Body-only edits can reuse the schema. Structural changes still rebuild it.
- [x] Capture resource inputs and skin. Bind DMM instances, including placement
  overrides, into a native grid. Test multi-level ordering and sparse runs.
- [x] Publish body edits transactionally when schema and imports are identical.
  Retain the last good image when an edit fails in the workspace API.
- [x] Compile the production and test station manifests and round-trip the native
  images. Compare the production daemon output and archive to a fresh build.
- [x] Validate instruction shapes and execute global initialization in the reference VM.
- [x] Run a two-checkout loaded matrix with complete native images, edits,
  undo and CITESTING_FULL_MAP. Execute the edited procedure in each image.
- [x] Add an opt-in native bundle path to the shared daemon.
- [x] Verify retained daemon sessions across edits, variants and resource changes.
- [x] Rebuild a damaged or deleted procedure segment and reject a mismatched
  manifest. Use a packed segment only after checking each reused page digest.
- [ ] Pass full station compilation, startup and gameplay comparisons in both variants.
- [ ] Measure retained and peak daemon memory with many worktrees,
  and verify admission, eviction, publication and recovery.
- [ ] Demonstrate sub-five-second cold full station compilation under load.

### Cold input and publication investigation

#### Ubuntu WSL2 validation

The Ubuntu checkout is an independent snapshot. Build from the Linux filesystem.
Run `wsl.exe -d Ubuntu -- /home/ethan/fluff-build/bin/fluff check-compiler`,
then repeat with `compiler` and `matrix`. The local launcher also accepts
`runtime`. The checkout is under `~/projects/FluffStation`. The target trees,
isolated worlds and matrix reports are under `~/fluff-build`. Changes made
to the Windows checkout after copying are independent. Refresh the inputs
before comparing two runs. A matrix starts a new daemon with no compiler
receipts. Kernel page cache can be warm. Generation, checking the outputs
and configuring the worktrees are outside individual compile intervals.

- [x] Move the source snapshot, native compiler, analyzer, test binaries,
  daemon caches and runtime builds to Ubuntu's filesystem.
- [x] Measure Linux process memory for admission and diagnostics. Use
  anonymous resident pages plus swap as an estimate of private bytes.
- [x] Avoid duplicate source opens and serialize concurrent expansions of
  the same region, validating each consumer's macro reads.
- [x] Overlap declaration preparation with lowering and relocate resolved
  procedures in index order using the worker pool.
- [ ] Pass both game boot gates and validate player-facing behavior.
- [ ] Reach five seconds cold under pressure.

The first successful Ubuntu run (matrix 2) used six pressure processes
and two checkouts during a concurrent Rust build. Cold requests took
29.715 and 30.386 seconds. Their incremental edits took 1.771 and 1.876
seconds. The reported process peak was 5.25 GB. The first request spent
2.40 seconds planning including 2.32 acquiring sources, 6.54 expanding,
0.98 partitioning and 1.78 parsing. Publication completed at 28.37 seconds.
The first cold result passed independent image and archive comparison.
Booting exposed missing stream and icon instructions and duplicate global
initializer enumeration. Archive equality with another compilation alone
does not establish gameplay correctness.

#### Dec 21 follow-up

- [x] Use validated native revision identity and matching defines for admission.
  Release bound output and reclaim allocator pages before shedding the frontend.
- [x] Share concurrent physical asset reads and reusable expansion records.
  Retain weak references in the compiler and validate macros per consumer.
- [x] Reuse matching structural layouts after undo and partial image eviction.
  Novel layouts still collect all declarations.
- [x] Group metadata rows in native packed output. Compatible readers accept
  both widths. Rebuild the native reader before consuming the larger pages.
- [x] Exercise the declaration bake with the RustyDream interpreter. Fixture 28
  emitted 53,533 tables and 67,884 records, with zero runtime errors and no
  failed checks in the 18,398 comparable field samples. This terminates at tick
  zero. Starting without the required tables produced thousands of failures.
- [ ] Compare gameplay after loading the baked tables across station variants.
- [ ] Time a full native Linux compiler build with all input and output on ext4.

A matched serial probe read 640 fresh DM files (24,310,308 bytes) in 7.443 s
on NTFS and 0.045 s on Ubuntu WSL2 ext4. Second reads were 0.145 s and
0.034 s. Copying via /mnt/e cost 21.385 s separately. These were fresh
filenames on warm storage. They measure file handling, not a compiler run.
A separate Windows probe measured 7.594 CPU seconds in MsMpEng during 7.566 s
of first reads, 0.250 CPU seconds on repeat, and 2.141 CPU seconds during
an idle control of equal duration. Per-file attribution requires an ETW trace.

Matrix 24 under six load workers passed 20 publications and an independent
image and archive comparison. The two cold test clients took 31.139 s and
29.391 s. Four real body edits took 3.504 through 4.650 s. One full undo
spent 14.700 s in bundle publication and took 17.701 s end to end. Adding
a method took 8.847 s and 2.351 s. The next matrix uses batched metadata.

- [x] Separate the source read interval from ordered directive replay, expansion,
  partitioning and grammar parsing. Worker totals sum overlapping intervals.
- [x] Share a bounded manifest reader pool across worktrees. Replay directives
  in source order as files become available. The planner can acquire the next
  input itself. No worker waits on a consumer to make space.
- [x] Share an in-flight file read only on matching file identity, size and
  modification stamp. Keep per-worktree path and digest receipts and recheck
  them before publishing. A replacement path has to prove its own identity.
- [x] Intern the linked image by the ordered syntax, map texts, skins and
  resource alias sequence. Resolve content IDs from each verified capture.
  A changed resource must detach its image before changing the resource table.
- [x] Permit different-length body edits and update the corresponding literal
  spans. A declaration change can retain the archive if the ordered demands
  and search context match and all observed inputs have been validated.
- [x] Exercise the structural edit and undo path in focused tests. Enable
  `RD_STRUCTURE_MATRIX=1` to include both in the full station matrix.

In a paired cold test the old acquisition phase took 13.5 seconds. The
ordered planner added 3.68 seconds. Under another load sample, 17,024
fetches accumulated 141.23 worker seconds. Waiting for the shared ledger
took 0.059 and updating it took 0.708 worker seconds. The first pool
experiment took 8.22 seconds to acquire inputs and 11.74 to finish planning
including those reads. Total wall times were 39.91 and 39.24 seconds.
Peak reported process memory was 6.75 GB. In a separate run the new file
identity check coalesced 8,509 fetches. That run overlapped Rust test
compilation, so its elapsed time is unsuitable for a speedup claim.

The streaming run recorded 221.65 aggregate worker seconds opening 8,516
files, 2.90 reading the contents, 0.61 checking handle metadata and 0.25
closing files. Acquisition took 10.39 elapsed seconds and ordered planning
finished at 10.69. A separate sample of 1,024 files with 32 readers took
0.75 seconds on fresh copies, 0.22 on the original checkout and 0.18 on
rereading the copies. These measurements identify open latency. They do
not identify a particular filesystem filter.

The first overlapping linker experiment stalled when a once-only layout
included parallel lowering. Lowering now runs before the layout lock.
The 20-build matrix then completed. The two cold clients took 30.111 and
39.322 seconds, including 27.45 seconds of admission wait on the second.
One-method additions took 12.84 seconds on the edited worktree, undo 6.75.
The separate fresh comparison used a newer compiler and failed. Do not
use this run as an image equivalence result. The matrix can now retain
its exact post-undo inputs for checking with the same compiler revision.

With the ordered startup walk and a competing build, two empty-cache
clients took 58.750 and 174.694 seconds in the six-load-worker matrix.
The compiler reported 33.12 and 25.39 seconds respectively, admission
0 and 123.65 seconds, and process peaks of 5.54 and 5.81 GB. Requests ran
serially. The difference between client and compiler plus admission time
includes launch and routing. These are not simultaneous memory figures.

On the first client the combined acquisition and planning interval was
9.413 seconds. Acquisition completed at 9.175 seconds. Across 8,514 opens,
workers spent 217.947 seconds opening handles, 1.572 reading payloads,
0.514 checking stamps and 0.291 closing handles. Those sums overlap.
Expansion, partitioning and parsing took another 4.389, 0.974 and 1.225
seconds. The sibling acquired sources in 3.067 seconds. The same ordinary
edit took 33.354 seconds after session loss and 5.405 with session reuse.

The 20 timed requests completed with a maximum reported peak of 7.49 GB.
The incremental station test image and resource archive after undo matched a
fresh native compile of the frozen snapshot by decoded image equality
and byte-for-byte archive comparison. This checks compiler consistency only. The earlier
declaration bake reported 517,801 runtime errors despite returning from
world/New. A reversed-order registry regression reproduced one cause.
The test now covers both declaration orders.

After the matrix, the native and compatible order adapters were changed to
use the same declared list dependency rule. Testing the registry before
and after the global initializer now checks both source orders. A bake
then timed out with 1,670,246 runtime errors, predominantly duplicate
bindings. Giving explicit parameters precedence over implicit args reduced
that to 1,002 in a completed bake. Null propagation through chained reads
removed 860 acceptance and 17 uplink errors. The next bake completed with
125 errors in 12 groups. No gameplay ticks were tested by this check.
The 41 active native tests passed, and 18,433 sampled layout comparisons
matched. The performance figures above precede these semantic fixes.

A subsequent run under competing builds took 192.523 and 405.813 seconds,
including 135.73 and 369.10 seconds of admission wait respectively. The
first idle session was evicted for the second. This run was stopped after
cold measurements. The native cold forecast is 8 GB per request based on
a measured single-image peak near 5.5 GB. The machine reserve still applies.

### Runtime checks

The loader dispatches world methods from the global procedure list with
qualified world paths. It reads gender from packed type flags. Named
arguments need an explicit arglist consumer opcode immediately after the
package, allowing the VM's cache restore. A returned world/New and a zero
exit status alone do not establish that startup succeeded. Inspect the
runtime error census in the declaration bake and the subsequent boot.
The native compiler shares the allocation walker in dm-ir with dmbc.
Its adapter records type, field, parent, method and static declarations,
then relocates startup fragments and branch destinations in execution order.

### Measurement boundaries

Run the rd-compiler native test target for focused execution. The ignored
`station_index` test reports the first full-image failure and a diagnostic census.
It can pass when compilation fails. The census records the first local failure
per declaration or method and omits cross-declaration binding and linking.

The ignored production_image and station_image tests are strict gates.
Set RD_CHECK_GLOBAL_INIT=1 to run global initialization in the in-memory
RustyDream reference host. Set RD_COMPARE_BUNDLE to a matching bundle directory
to load it using the runtime loader and compare the entire decoded image
and resource archive with a separate fresh compile. A reference host cannot
prove gameplay, networking, rendering, persistence or a live station boot.

The compiler-variants target with RD_INDEX_MATRIX=1 and RD_INDEX_TEST pointing
at the station integration-test executable runs the separate index benchmark.
Set RD_WHOLE=1 as well to build the full native image in each worktree.
Each test uses six load workers. The test edits a real method through independent
source overlays, undoes the edits and repeats after changing macros. Each
image is serialized, decoded, compared and used to execute the probe in
RustyDream. The timings stop at serialization and exclude that verification,
filesystem publication and the daemon.

| Full image under contention | Worktree 0 | Worktree 1 |
| --- | ---: | ---: |
| Empty compiler cache through serialization, initial implementation | 54.90 s | 54.90 s |
| Same with parallel resource discovery and reads | 36.74 s | 36.74 s |
| Index within that time | 21.56 s | 21.56 s |
| Test station body edit, in memory | 83.3 ms | 83.2 ms |
| Same edit through full serialization | 1.32 s | 1.32 s |
| Full map variant switch through serialization | 15.72 s | 14.39 s |
| Full map body edit, in memory | 80.8 ms | 83.2 ms |

The test station has 8,515 input files and 138,019 authored procedures.
Both worktrees changed one procedure in each edit and undo. The loaded cold
build spent 15.33 s acquiring sources and planning directives, 4.89 s expanding,
1.34 s partitioning and parsing, 4.56 s on assets, 1.73 s on declarations and
layout, 3.96 s lowering and 3.67 s linking. Sub-five-second cold performance
remains open.

### Native daemon runs

Build dmbc with the rd-native-compiler feature. Point NATIVE_COMPILER at the
result. Use DMBC_STATION_MATRIX=1, DMBC_NATIVE_MATRIX=1 and RD_ASSET_MATRIX=1
with the compiler-variants build target and a new DMBC_BENCH_DIR. Leave
RD_INDEX_MATRIX unset. The harness supplies a private daemon and empty cache,
two temporary Git worktrees, six CPU load workers and four requested compile
workers per checkout. The second tree hard-links assets. Source edits and sound
changes replace the individual files atomically. Every publication has a unique
destination. The harness checks all page and archive digests outside the timed
requests. Elapsed time includes queueing, validation and output writes.

The first 12-request daemon run took 50.28 and 50.23 seconds cold. A follow-up
16-request run with stage measurements took 54.43 and 54.39 seconds. Updating
one method in the first tree used 2.04 seconds for validation, 76 milliseconds
for indexing and publication in memory, 4.55 seconds writing the bundle, and
7.59 seconds in total. The resource change cost 28.07 seconds.

The next revision removed duplicate prepared source storage, ran symbolic
lowering alongside resource capture, and preserved the source index for
changes to existing resolved resources. It took 44.82 and 44.63 seconds cold.
Replacing the preamble sound in one checkout took 12.55 seconds, including
57 milliseconds of indexing. Undo restored the baseline. These runs used a
changing host load and do not isolate the effect of each change.

### Latest measured daemon run

The packed writer, directory proofs, per-request source read pool and inherited
default fixes were enabled. All 16 requests passed the bundle checks. This is
a single pair per case, with no percentile claim. Times are client elapsed
seconds. The peak reported for the shared daemon was 9.14 GB.

| Operation | Checkout 0 | Checkout 1 |
| --- | ---: | ---: |
| Empty cache, test map | 43.953 | 44.117 |
| Edit independent procedure bodies | 4.329 | 4.879 |
| Undo | 5.519 | 5.635 |
| Define CITESTING_FULL_MAP | 18.367 | 18.905 |
| Edit independent procedure bodies | 4.707 | 4.698 |
| Undo | 9.661 | 9.208 |
| Replace one sound in checkout 0 only | 8.521 | 3.467 |
| Restore original sound in checkout 0 | 8.520 | 2.235 |

For the first cold request the compiler acquired sources in 14.23 seconds,
planned directives in a further 4.86 seconds, expanded in 3.76 seconds,
partitioned and parsed in 1.65 seconds, and spent 15.88 seconds on assets,
compilation and linking together. In the first test edit, validation took
220 ms. Indexing and applying the edit took another 55 ms. Writing the bundle
took 3.29 seconds. Each body edit and undo encoded one page and verified
the remaining 1,215 or 1,426 procedure pages. The empty-cache target is unmet.
The timings do not include game startup.

### Ownership and failure boundaries

Each host keeps one source revision and one output. Identical syntax and
symbolic procedures use weak references in the shared pool. Resolved IDs,
the current map, compiled image, resources and filesystem observations stay
with that host. Switching definitions can reuse equal expanded chunks but
can still rebuild the entire schema and map. A layout-compatible method edit
uses the previous bindings only when every import has the same meaning.
A change to a previously resolved resource invalidates the capture. A new
file, a disappeared input or a changed search directory invalidates the
source plan as well.

The native writer groups 32 procedure pages per file. The retained daemon
stores the prior manifest path and digest. A strictly body-only update
invalidates every touched page. Unchanged pages are read from the preceding
bundle and verified against that manifest. Missing or corrupt data is
serialized from the current image. No prior file is modified. Non-procedure
sections and the archive are still written in full. A failed daemon request
can discard its in-memory revision. Its previous published directory stays
intact. The in-process publication API keeps its prior image on failed edits.

## Earlier compiler

## Tracking

- [x] Replace the per-host source query tree with content-shared immutable
  pages. Keep each checkout's root, configuration, change token and journal
  private. Release page storage after the last reader drops it.
- [x] Restore a previously observed source roster through the mapped record
  store. The current provider must authenticate every capture. A missing or
  invalid page discards the hint. The ordered expander decides which files count.
- [x] Separate cache admission, bounded reads on misses and lexical execution.
  Preserve manifest order and let required-read failures reach the ordered pass.
- [x] Scope the native linker operand namespace and resolver proof to a
  procedure page. Include every referenced image ID and the strip policy.
- [x] Keep one proof alive while recording procedure answers and their
  readers. Bound the reusable canonical answer buffer on each worker.
- [x] Account separately for retained state, in-flight pressure and requested
  growth. Keep samples from partially evicted hosts separate.
- [x] Share a cold declaration computation across overlapping requests for
  the same engine. Rebind the exact expanded bytes at each request's offset.
  Keep uncommitted results out of the durable publication ledger.
- [x] Select native or compatibility output before linking, independently of
  memo retention. Native builds omit compatibility procedure images.
- [x] Replace eager linking of native bodies with an on-demand page compiler.
  Resolve current imports in row order. Hash symbolic contents, source answers,
  strip policy, resolved IDs and row heads before requesting machine words.
  Verify the actual page bytes before accepting a reuse candidate.
- [ ] Replace whole-roster comparisons on watched edits with proved deltas.
- [ ] Share immutable declaration, macro expansion and typed semantic pages
  across variants. Preserve negative lookups, macro state and source locations.
- [ ] Schedule only invalidated lowering, initializers and ABI projections.
- [x] Assign native string IDs independently of reusable DMB slot order.
  Visit first-use procedure imports, then metadata strings in byte order.
  Check line movement, a string edit and an exact undo across three pages.
- [ ] Construct native image tables directly. The current encoder still builds
  the compatibility record model and resolves the global symbol set.
- [x] Publish native page recipes after the output directory is committed.
- [x] Read immutable, published segments independently from the ordered
  writer. Check that a blocked writer cannot block a committed read.
- [x] Compile concurrent cold, edited and reverted station builds across two
  worktrees. Check page changes, resource integrity and standalone image loads.
- [x] Pack procedure payloads into sequential groups, verify individual hashes,
  reject corrupt content and load historical loose pages.
- [x] Separate concurrent request clocks and probe the retained host before
  taking a reservation for workers or memory.
- [ ] Verify live boot, reload and rollback again with the rewritten core.
- [ ] Meet the five-second cold-build target with real contention.

See [the benchmark history](compiler_worktrees.md) for the earlier implementation.
Use the compatibility path as a differential oracle only. Fail a native request
on an error, and keep runtime records independent of the producer's in-memory
page numbering.

## Pressure measurements

Each station run uses two worktrees, six CPU load workers and four build
workers per request. Each worktree compiles minitest and full-map variants,
changes a real procedure return value and restores it. Elapsed time includes
admission. The first minitest request starts with an empty compiler cache.
Full-map requests reuse the same cache.

| Run | Cold compiler | First input scan | Median edit elapsed | Max edit elapsed | Max admission |
| --- | ---: | ---: | ---: | ---: | ---: |
| matrixnatstation15 | 123.06 s | 24.63 s | 44.25 s | 88.81 s | 212.48 s |
| matrixnatstation16 | 103.32 s | 8.27 s | 46.03 s | 110.63 s | 130.53 s |
| matrixnatstation17 | 104.00 s | 8.39 s | 14.15 s | 37.67 s | 104.17 s |
| matrixnatstation18 | 109.66 s | 8.82 s | 86.66 s | 158.87 s | 101.98 s |
| matrixnatstation19 | 109.41 s | 10.59 s | 33.31 s | 58.72 s | 51.77 s |

Run 16 used the shared source history, bounded direct source reads and
page-local binding proofs. Each edit encoded one page and each undo encoded
zero. Four station images loaded independently, with 149,792 procedures in
minitest and 176,835 in full-map. The Rust test build ran concurrently for
part of this run. Treat these as contention observations, not controlled
single-variable comparisons.

Run 17 included cross-checkout roster lookup, admission changes and shared
receipt hashing. The two minitest edits both started without admission delay.
The 119-page re-encode on one edit and the 152-page re-encode on an undo
were redundant. The manifest comparison still found exactly one changed
procedure page per edit and byte-identical reversions. Two concurrent
publications could race on the destination hint before the rename. The
writer now publishes hints together after successful admission and rename.
This change and the shared executor for nested reads and asset waves follow
run 17.

Runs 18 and 19 started both cold compiles simultaneously. The table uses the
first checkout for cold compiler and scan measurements. Comparisons with
earlier serialized starts include the extra contention. In run 18, two
procedure lookups accumulated 98.444 worker-seconds on the first minitest
edit. The mandatory lookup path waited behind a prior flush when opening
the writer. The same pair took 0.001 worker-seconds in run 19 after separating
immutable reads from writes. The blocked-writer test isolates the mechanism.
Runs 16–18 also overlapped with Rust builds or filesystem compression. Run
19 had no concurrent assistant-initiated maintenance or Cargo build.

Run 19 took 397.2 seconds for the matrix. All four edits encoded one page
each, all four undos encoded zero and restored exact output, and all twelve
images loaded separately. Both cold requests took about 110 seconds wall.
Observed peak daemon private memory was 14.24 GB for the concurrent cold
builds. CPU counters sampled at process scope include sibling work.

The first cold checkout spent 27.25 seconds in frontend processing, 5.52
in ABI preparation, 10.49 in initialization, 21.11 in procedure lowering
and 7.38 in symbolic linking. Each phase alone exceeds the five-second
end-to-end budget.
A native bundle still walks the model, resolves the global references and
links all bodies before validating the page recipes. One newly encoded
page therefore does not imply one page of work. There is no evidence of
a five-second empty-cache build.

## Native backend and concurrent frontend

The executable backend is an explicit input to preparation, even with no
memo. For a native request the frozen inventory carries symbolic bodies up
to publication. The compatibility producer still constructs procedure
images. NativeProgram assigns bodies to runtime rows, including empty
engine rows, and scans each page independently. The digest includes the
canonical symbolic code, current source-file and line answers, and the
resolved IDs of its ordered imports. The page writer adds row headers,
schema version and page position. An accepted page never invokes the
relocator. A missing or damaged file goes through materialization and the
ordinary instruction decoder. The recipe only becomes visible when the
whole generation is published.

Overlapping requests for an engine share a short-lived set of declaration
computations. A live result is weakly held. Each consumer must match the
exact expanded bytes and rebind the syntax and spans at its own offset.
Errors remain local. When the last reader leaves, the computation slots
disappear. This does not share a mutable semantic tree or dependency claims.

Run 20 used two simultaneous empty-cache station builds. They took 114.795
and 115.386 seconds, with 13.75 GB peak private memory. The tally across
the two frontends was 12,631 joins on 12,759 chunks per checkout. The first
checkout took 5.119 seconds in ABI, 11.044 in initializers, 20.147 in
lowering, 7.252 in symbolic linking and 4.784 building the record model.
All twelve standalone loads passed. Median edit time was 40.776 seconds,
with one procedure page compiled per edit and zero per undo. The first
edited checkout spent 14.935 seconds in member composition alone. That
run recorded a further 39 seconds after cache flush without isolating
the individual publication steps.

After run 20, the differential test with a string edit and a source-line
shift exposed compatibility slot reuse changing the native IDs on undo.
The restored image was semantically equivalent but the manifest differed.
Ordering strings by native first use and then bytes fixed the test. Phase
markers now separate warning output, page generation, archive handling,
descriptor creation, live admission, commit, release and memo publication.

## Publication and admission

Run 21 took 95.081 and 95.090 seconds cold. The entire exercise took
363.991 seconds. The two full-map edits took 13.700 and 14.277 seconds.
The ordinary test edits took 74.209 and 33.099 seconds.

Run 22 packed 32 logical pages per procedure file. The manifest still
describes each page separately. The standalone reader verifies each slice.
The station launcher unpacks new groups for the live generation inbox.
The old loose page layout remains readable. This reduces file operations
but rewrites reused payloads when publishing an independent bundle.

Both cold builds took about 93 seconds (93.409 and 93.143). All twelve
bundles opened independently. The suite took 412.335 seconds. Median edit
and undo times were 46.728 and 16.357 seconds. Packing alone did not
improve overall turnaround. On the first cold build ABI reconstruction
took 4.947 seconds, initialization 8.642, lowering 17.375, symbolic linking
5.956 and model construction 3.660.

The full-map edits took 56.359 and 41.001 seconds, including 40.97 and
11.41 seconds in the queue. A busy host lock could classify a retained
session as cold. Admission now waits for the host probe before acquiring
capacity, then releases the probe guard before waiting for memory. The
adaptive idle policy gives a transient excess of at most one edit's growth
a grace period while builds are active or the oldest candidate is recent.
Explicit budgets and actual memory pressure take precedence. Request
timings are thread-local, while CPU totals still include sibling requests.

## Run 23 with separate clocks and admission probes

Two worktrees, six load workers, four compiler workers per request, two
test configurations. The ordinary test builds started empty. Full-map
builds changed the macros in the same daemon. Each edit changed the
return value in p2_food_behaviour.dm, then restored the original source.

| Pair | Checkout 0 seconds | Checkout 1 seconds |
| --- | ---: | ---: |
| Cold | 109.268 | 109.640 |
| Edit | 44.627 | 44.423 |
| Undo | 56.341 | 58.600 |
| Switch to full map | 79.032 | 48.685 |
| Full-map edit | 11.213 | 10.764 |
| Full-map undo | 9.781 | 10.673 |

All 12 standalone opens passed. Every edit encoded one procedure page.
Every undo encoded zero and restored the original manifest. Suite time
was 391.048 seconds. A concurrent runtime build and cleanup of older
benchmark cache segments during the ordinary edit and undo make this a
contention measurement. It cannot isolate a speedup from any one change.

No edit or undo queued. The first full-map switch waited 48.68 seconds.
With 32.2 GB available, two 12 GB cold forecasts plus the machine's
12 GB reserve did not fit. Both requests had a new macro configuration.
The first cold request reported a 13.74 GB process peak. Its input scan,
frontend planning, frontend completion and lowering intervals were 9.3,
6.1, 24.7 and 21.6 seconds. These are wall intervals between marks.
The first ordinary edit also spent 13.2 seconds after host pruning with
only 0.3 seconds of additional process CPU. Attribution is still open.
