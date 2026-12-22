# Fast edits under load

See the [multi-worktree and RustyDream implementation plan](compiler_worktrees.md) for the proposed architecture, budgets and validation gates.

The goal is time from the last saved byte to a usable RustyDream revision. Measure editor feedback, patch readiness, VM application and production packaging separately. A full rebuild of the game, compiler and resources cannot be instant.

## What the traces say

These are individual Windows runs on a changing checkout. They identify bottlenecks but do not establish a speedup.

* In explo-dm31 a hard-memory eviction preceded a 196.53 s run. Validation consumed 68.398 s and lowering 1.177 s. In explo-dm15 even a patch took 27.03 s, including 12.016 s of early admission and 4.66 s of resources/maps.
* In level-dm1 the build took 114.27 s. Generation took 62.1 s over two passes. The resident session reused 137,830 procedures and recomputed 21. A non-scalar procedure static initializer declined the incremental output path. Native compilation still took 28.50 s with a roughly 19.4 GB peak. Frontend work took 6.22 s, resources/maps 5.15 s and lowering 1.2 s. A session hit alone says little about patch latency.
* In level-dm5 the machine-slot queue reported 42 s before Cargo separately waited on the build directory. Two clients were building the same dev-fast compiler. Increasing the slot count cannot run two writers to one Cargo target concurrently.
* That cold build took 508.79 s including 364.06 s building the compiler and 112.54 s inside the new compiler. All 137,858 procedures were cold. Lowering took 32.67 s. Outputs were 139.7 MB of DMB and 220.0 MB of RSC. The daemon also reported a 72.86 s background cache flush. Do not add background durations to foreground time.
* The next two requests hit the same session. Under contention, level-warm5 took 84.091 s including 72 s queued and 4.40 s in the compiler. Without that queue, level-repeat5 took 12.498 s including 2.81 s in the compiler. The latter spent 296 ms capturing directories, 1,215 ms validating inputs and 1,276 ms in the former outputs timer, which also included a second live-input check. It fell back on 1,146 directory checks. Measure missing directory proofs against checkout links and preserve immutable output receipts across builds. A no-op should validate the journal generation and output identities instead of walking paths.
* Three older development daemons and two analyzer children held about 47 GB of private memory between them. Two old daemons still advertised busy. One idle daemon drained on a retire request. A compiler test build failed a 2 MiB allocation despite free physical memory. The Windows admission signal now takes the smaller of available physical memory and remaining commit. That run used per-process accounting only.

## Implementation order

1. **Stop duplicate work before taking slots.** Give the existing build coordinator one in-flight result per compiler source digest, toolchain, features, profile and target. Join that result before acquiring Cargo capacity. Publish immutable binaries atomically. Keep the last compatible daemon serving edits while a replacement warms. Switch only after matching the compiler and schema versions. Report lock, queue, build and serve times separately.
2. **Pin one coherent edit.** Extend the retained frontend's file-change tracking to the generators, analyzer and resource manifest. One checkout revision includes source, generated files, defines and include order. Track generator inputs and emitted declarations by owner. Recompute the affected closure to a fixed point in memory and publish only changed files together. Merge edits arriving during work into the next revision. A lost event, branch change or unknown dependency forces revalidation. Never mark an old result current.
3. **Validate only consumers.** Use the existing memo dependency proofs and reverse edges for macros, declarations, inherited lookup, constants, globals, static layouts and resources. A body-only edit with an unchanged interface should touch its own lowering and dependent specializations. Keep stable IDs and per-variant immutable roots. Cache validated unchanged partitions. Record the exact cause and fanout of every full scan.
4. **Send a delta directly to RustyDream.** Relocate changed bytecode, strings and resource references against the running base. Extend patch eligibility for structured static initializers by separating an initializer change from a storage-layout change. Preserve initialized values and apply new defaults only to uninitialized slots. Require compatible active frames or defer until a safe point. Reject unknown layouts and mismatched base digests. Stage all changes before a single atomic switch. Retain the old revision on failure. Assemble complete DMB/RSC files in the background for distribution.
5. **Bound memory and contention.** Use the existing resident registry for machine-wide reservations across compiler versions, analyzer children and background writes. Distinguish a request heartbeat from actual forward progress. Drain superseded development sessions when idle and propagate cancellation to child processes. Charge shared pages once and private variant state separately. Reserve memory for the running world and interactive compilation before admitting background jobs. Spill cold variants first, retain dependency summaries and map reusable immutable sections on demand. Keep active compilation windows bounded. Use queue time, page faults and available memory to throttle speculative work. Preserve emergency eviction.
6. **Prove equivalence.** Replay no-op, body, static, declaration, asset, map, define switch and branch changes with two stations retiring and competing builds. Include a lost watcher event, memory pressure and aborted patch. Compare each resulting world against a clean build and exercise rollback. Never publish a revision with a failed comparison. Record p50/p95/max and cold misses separately over at least 100 warm edits per class.

Proposed warm p95 targets are 50 ms for no change, 250 ms for a small body edit and 1 s for a local declaration or asset edit. These are targets, not measured guarantees. Track time to diagnostics separately for edits that require a clean build.


## Implementation and evidence from the shared Windows checkout

1. Private Cargo builds claim the target before the machine slot. Concurrent callers can share a successful receipt only when the compiler sources, configuration, profile and executable identity match. A failed build or a replaced binary does not qualify. If a compiler is replaced during a private DM compile, discard its result and try once more. Derived test builds no longer hash the entire tree for an unused DreamMaker record or rewrite identical manifests. Native derived manifest writes now take the same lock as the compile. The test manifest stays in place after a world finishes. DM requests for a shared output manifest still serialize, including distinct define sets.
2. The Windows private compiler watches the real checkout. The captured and shared-root paths retain their existing contracts. At publication a session hit fences the watch journal and rechecks dirty, uncovered, weak and recent inputs. Lost coverage falls back to full admission. Generation and analysis still use their own keys. A racing generation must retry.
3. Unchanged static inventories can survive a procedure body patch with the same bindings and answers. Structural changes that cannot be proven local still fall back. The retained output test compares both unchanged and edited statics against fresh output.
4. RDDIFF02 supports separated equal-length edits with old and new image digests, bounded runs and a size cutover. RDDIFF01 and full-image fallback remain. The Windows host checks the live process marker and links immutable native resource archives when possible. External candidates are copied. The compiler still publishes a canonical pair and the VM decodes a reconstructed image.
5. Adaptive builds and analyzer requests account for concurrent growth with locked claims in the daemon state directory. Dead processes lose their locks. Older idle development daemons can retire. Normal session eviction can start a background save. Emergency pressure still forces synchronous release. Independent writers have no separate reservation. A cold project with no history still has a 12 GB growth estimate, except for standalone inputs up to 4 KiB without directives or resource literals. Those use the 2 GB small-build estimate. These estimates govern admission, not allocation limits.
6. Set DMB_VERIFY_BACKGROUND=1 for checkout-local development runs. After successful compilation, the build launches a comparison with --verify --verify-pair=<hex>. It captures and replays with separate request-local hosts in the daemon so a retained parse cannot omit an input from the journal. It uses separate directories, compares diagnostics and artifacts, checks the requested pair and never installs the comparison. Inspect .dmbc/verification for logs, skips and mismatches. One background comparison can run per checkout. This is an audit after publication. It cannot gate the original publication or certify intervening edits. Retained evidence uses disk space.

One test-world prewarm spent 86.87 s compiling cold (59.896 s compilation and 17.294 s frontend) and 189.523 s end to end including the compiler build. A hit took 0.70 s in the compiler and 25.616 s overall before removing the unused hash. Its publication recheck visited 14 of 12,342 files in 22 ms. These are individual samples under concurrent edits, not percentile guarantees.


After removing the DreamMaker hash walk the same prewarm command completed in 10.414 s with 7.328 s in the private compiler target and 1.307 s in prewarm. The daemon reported a 1.00 s output hit after a memory eviction. Concurrent workloads differed. Another cold compile took 184.86 s after the derived manifest changed during publication. Moving the write into the lock and preserving the native test manifest addresses this race for cooperating build commands. Other tools and simultaneous source edits can still invalidate builds.

A small verification project queued for 227.48 s and triggered eviction of the game's retained state under the old estimate. Storing the variant alone took 21.29 s. The later small-project run took 0.40 s with zero admission wait on a fresh daemon. This does not establish a bound under pressure.


### Windows reproduction

Run `bash tools/build/build.sh prewarm --prewarm-variant=test` twice on stable inputs. A developer who has already built the intended compiler can explicitly set `NATIVE_COMPILER` to that binary for the second invocation. That skips compiler source changes until the override is removed. Ordinary private builds still ask Cargo. If Cargo reports Windows unlink error 5 for exactly the private compiler under the build lock, move the running image aside, retry once and restore the original path if the replacement is absent.

A daemon test first compiled a one-procedure project, then verified its pair and tried an intentionally incorrect pair. The former passed, the latter failed, and neither changed the active DMB timestamp. This does not verify a station-sized capture. On the full checkout the cold generator wrote four files in 58.1 s. Per-pass invalidation between generators remains a high-priority cost.

The final cold test prewarm completed in 178.622 s (compiler 114.38 s). Two unchanged invocations naming the built compiler took 11.401 s and 1.839 s in the build harness, with 0.70 s and 0.30 s in the compiler. These exclude shell startup. The last session spent 143 ms capturing directory metadata, 10 ms validating inputs and 22 ms rechecking 14 files at publication. Cold and warm output IDs matched (39aeb673b9c4f6e15439e77b8ba6b154). All three builds reported zero compiler errors and five warnings.


## Revision, declaration and reload changes

- Generation, analyzer queries and compilation now sample the same checkout journal. The compiler fences the journal again on a retained hit and after speculative early admission. An uncovered path, a weak identity, a recent write or lost journal history still requires filesystem proof. The analyzer filters generated noise for its own queries only. Compilation checks its recorded dependencies even outside that filter. A checkout revision alone cannot authorize an output.
- The analyzer retains a successfully stored model through generation passes. The first writing pass resolves stage zero before starting dependent rendering. An identical rejected disk base no longer causes a second splice attempt. Parallel semantic jobs share a nonblocking worker budget and assemble chunks in order. A deep walk always has a dedicated stack, even under contention. The build picks half the available logical CPUs up to eight unless an explicit worker count overrides it.
- A single-file declaration edit can replace the file's independently declared fields in source order. Prior definitions hidden by overrides, ambiguous ordering, parent changes and unresolved initializer diagnostics require a fresh parse. The analyzer folds constants after the file batch and recomputes the structural digest. This path still visits the tree when field structure changes.
- The Cargo build fingerprints frontend, analysis and lowering policies separately. Compiler identity still selects the daemon and final session. Persisted grammar fragments pre-dating the annotated inline body fix must be discarded. A resolved tree and its alias depend on the frontend policy.
- RustyDream validates both delta endpoints before updating its private model. Equal-length changes confined to list payloads update only the affected word rows. A failed image build restores the original rows and bytes. A single resized row can use retained decoding when its length prefix explains every shifted byte. Other structural edits take the complete decoder. The running VM still uses its normal relocation and safe-point checks. The compiler still publishes a canonical pair and edits outside the supported procedure path still require walking the decoded model.
- The offline station comparison is in runtime/crates/image/tests/station_delta.rs. Set RD_TEST_DMB to an absolute station DMB path and run the ignored station_code_edit_matches_fresh_image test in rustydream-image. It changes an integer instruction operand and compares the complete resulting program with a fresh decode.

## December 20 station measurements

The station test variant produced the same output pair `eb288285eb4baa196085b2e5a9a5e77f` throughout the following successful runs. Both builds used the daemon and eight requested workers. Concurrent projects, memory use and available disk space varied. The table distinguishes actual cold lowering from reuse.

| Seconds | Full, no retained output | Analyzer rebuild with restored compiler base |
|---|---:|---:|
| Compiler build target including contention | 93.05 | 224.04 |
| Generation | 102.5 | 25.1 |
| Frontend | 26.875 | 14.960 |
| Resources and maps | 6.854 | 6.478 |
| ABI | 10.110 | 0 |
| Lowering | 26.421 | 0 |
| Initializers | 12.000 | 0 |
| Native compiler wall time | 110.59 | 35.06 |
| Build runner total | 308.375 | 285.474 |

The first run recomputed 137,895 procedures. The second reused the program text with no changed bodies, rechecked 2,239 resource searches and fenced 14 of 12,342 input files. It still found no saved frontend plan or resolved tree. The 336 MB partition writer took 1.4 seconds in the second run. The previous timer of 37.8 seconds included partition work but reported only header bytes. These observations do not isolate the impact of any single change.

Two sets of five no-change requests ran under six concurrent CPU workers. Each invocation used the same private executable and `bash tools/build/build.sh prewarm --prewarm-variant=test`. Compiler times were 0.91, 0.30, 0.44, 0.30, 0.30 seconds and 0.42, 0.30, 0.34, 0.31, 0.31 seconds. Process wall times were 4.611, 3.763, 5.464, 4.419, 3.967 seconds and 5.713, 3.532, 72.045, 5.311, 5.306 seconds. The second series removed several shell process starts. There is no demonstrated reduction in overall latency. The outlier spent 35.061 seconds inside the build runner, including 18.929 seconds in generation checks and 0.34 seconds compiling. The remaining 36.984 seconds are outside the runner timer. The underlying OS stall was not isolated.

The station delta test sent 139 bytes for one changed PushInt operand. It took 4.45 seconds to produce the same ProgramImage as a 139,827,795-byte fresh decode in 5.62 seconds. The measurement excludes VM installation. These samples do not meet the proposed warm latency targets or the 100-edit validation matrix.

## Follow-up on the 72.045 second request

The old request had no event trace before Juke started. The logger establishes a short compiler call, slow manifest checks even with zero reads, and about 37 seconds outside Juke. There was no Windows resource-exhaustion event at that timestamp. A specific OS cause cannot be recovered from those measurements alone.

During the subsequent concurrent rebuild Windows logged resource exhaustion at 11:37:13, 11:37:58 and 11:38:50 local time. Two obsolete development daemons were waiting on cold unused-annotation checks after 10 and 16 hours. Together with their children they held about 33 GB of private memory. Ending only those four processes brought system commitment down to 62%. The cache reported 4 KB available at one point and the rotated lifecycle log contained 21,723 reports of the same initializer staging failure. The recheck now has a three-minute deadline and retains its original diagnostics on timeout. The initializer writer reports a failed spool once per transport. BUILD_TRACE_LAUNCH set to a Unix timestamp in seconds records shell, Git, bootstrap and Bun startup separately.

A separate build using a different compiler version rewrote generated actions while a test compile queued behind a long-running compile. The queued build then reported 72 invalid assignment targets and nine missing procs. Generation now rechecks under the manifest slot and keeps the checkout generation lock until the compile returns. Changing a source during the generator itself retries the manifest and generation pass. This serializes competing writers in one checkout. A client that writes generated code outside the build runner does not participate in that lock.

### Retained procedure image experiment

Run the ignored station_delta integration test with RD_TEST_DMB set to the full station test image. It compares every field of ProgramImage after a constant change, procedure growth and shrinkage against a fresh decode. The growth is a synthetic bytecode fixture, never executed. On the first pass the retained live image required cloning instructions and operands, taking 2.27 s and 2.32 s on the first two edits. Sharing the unchanged procedure code reduced those samples to 231 ms and 235 ms with a 139,827,804-byte station. Shrinking with exclusive ownership took 58 ms. The full decode took 6.21 s. These exclude installation and VM relinking. The producer still builds the canonical DMB and metadata changes can require full decoding.

## Rebuild and six-worker load test

The revised admission check was exercised by a competing focused build. It detected the other generator's changes, restored 13 generated files in 0.7 seconds and corrected the malformed assignment to `N.amount = amount`. The first cold compilation succeeded, but its executable disappeared before the wrapper could check its identity. That run is excluded from successful build totals.

A dedicated DMBC_DEV_DIR on E: kept the binary stable. The final rebuild went through `bash tools/build/build.sh prewarm --prewarm-variant=test`. The tool target took 157.03 s. Generation with unchanged files took 1.5 s. The cold station compile took 101.637 s with 16.884 s frontend, 7.125 s resources and maps, 8.802 s ABI, 28.111 s lowering, 16.323 s initialization, 10.087 s linking and 6.049 s composition. Overall Juke time was 261.591 s. Scratch-file compression ran during lowering, so this is a contended sample. It cannot establish a cold speedup.

All four sets of five unchanged builds used the same compiler and test DME, with six CPU workers repeatedly computing CRC32 over 128 KiB each. The harness recorded subprocess wall time and sampled Windows performance counters every half second. All builds reported zero errors, five warnings and pair d884b6d6103197e222a62e05c343a4a0.

| Run | Wall seconds in order | Median | Max |
| --- | --- | ---: | ---: |
| Concurrent station build | 98.948, 8.609, 5.001, 5.597, 4.833 | 5.597 | 98.948 |
| Warm repeat | 6.545, 4.174, 3.943, 3.989, 4.038 | 4.038 | 6.545 |
| Deferred compiler lookup | 3.972, 4.046, 3.815, 4.220, 4.702 | 4.046 | 4.702 |
| Pinned private compiler recognized directly | 2.416, 2.712, 2.232, 2.202, 2.220 | 2.232 | 2.712 |

The long request waited 77.9 s for generation, with 9.445 s of its 11.06 s compiler time spent validating the output pair. The final set averaged 92% CPU and each native compiler call took 0.30 s. The dedicated path saves a redundant compiler-source fingerprint only when the explicit executable matches the checkout's private target and profile. This does not measure a changed DM body or concurrent systems writing different generations. The build still serializes incompatible writers.

Validation passed 48 build tooling tests and 103 runtime unit tests with three ignored. The ignored station delta integration test was run separately with a real DMB. Remaining validation includes multi-file structural mutations and live installation across active frames.

## Actual edits under load, December 20

Use `python -B tools/build/bench_compiler_edits.py --apply-test-edits --workers 6 --logs E:/workspace/new-run --edit-first --first-value 3517` with an unused directory and new four-digit values. Run from the repository root. Pin the compiler as in the build guide. The harness saves the original fixture, changes a test procedure's return value, calls the ordinary prewarm target and restores the original bytes. It refuses to overwrite a concurrent edit. The final pass builds the restored revision. Time includes wrapper and publication. The workers compute CRCs. This is CPU contention, with other builds sharing this machine, rather than a controlled throughput comparison.

| Sample | End to end, seconds | Observations |
| --- | ---: | --- |
| Uncached generation and full compile | 205.21 | 56.3 s generation, Git timed out, 125.5 s native including 35.5 s lowering |
| Competing checkout generation and rtbench | 227.73 | 63.3 s generation wait, 162.1 s native including approximately 150 s before timed stages |
| Resident edits and restoration | 8.94, 10.92, 7.99 | 4.03, 3.82, 4.03 s native. Generator memo validation took about 0.5 s |
| Fresh daemon, previously seen return values | 9.96 first, 5.80 last | Exact disk output hits. No new lowering required |
| Fresh daemon, unseen return values starting at 3517 | 46.76, 9.10, 12.18, 10.41 | First patch lowered one body in 7 ms. Frontend 12.58 s, startup and ABI 11.97 s, base restore 4.32 s, publication 2.08 s |

The competing and first restart runs predate the per-destination compiler lock and parallel base restore. No speedup is inferred from different cache states. The saved patch base is still admitted against the current environment. Generator admission recognizes a narrow set of same-width positive integral operand changes. Headers, calls and signatures still invalidate generation. The compiler consumes the exact source and never uses the generator projection for code generation.

Read leases allow independent compiles to share a generated checkout. An incompatible generator drains readers before it writes. The native compiler takes a shared lease on the old checkout lock for compatibility with older binaries and an exclusive lease for each output stem. Two compilers emitting the same pair still serialize. The direct list-row patch producer hashes the retained prefix and suffix without constructing another full image. The ordinary build continues publishing a canonical pair. Live VM installation, deletion of the last mention of a type, ambiguous creation order and a five-second empty-cache build remain outside these measurements.

### Final executable, six workers and new edits

| State | First save | Next two saves | Restore |
| --- | ---: | ---: | ---: |
| Missing stored frontend tree, 4831–4833 | 64.96 s | 16.70 s, 9.22 s | 8.45 s |
| New daemon with saved frontend tree, 5981–5983 | 33.93 s | 7.86 s, 7.36 s | 7.17 s |

The second restart admitted one changed procedure. The first had a matching program text and source path roster, but 122,783 mismatched body digests, above the limit of 4,096. Digests include the expanded body, source line, encounter order, include provenance, declaration/member IDs, macro history and setting origins. The trace cannot distinguish which individual component changed. Lowering reused 137,894 of 137,895 records on disk. The earlier full compile, this fallback and the successful patch all restored pair `4cd1ab18c94e54ad1fd4d15b615aab0e` after the original source was reinstated.

The 33.93 s cold edit includes 9.23 s frontend, 10.07 s startup plus ABI with parallel restore, 1.54 s resources and maps, and 1.07 s publication. The 2.17 s patch included 31 ms admission and 9 ms lowering. Cold results include normal checkout and process overhead. Numeric edits are one workload and do not establish the same performance for arbitrary edits.

Validation included 44 TypeScript build tests, 46 disk cache tests, 65 DMB library tests and 23 targeted compiler tests covering lease and spill behavior. The lease test binary predates the parallel restore change. The station run exercised that change. A cross-file model test moved a type, removed the first file's mention and restored it, comparing against a fresh tree at every step.

## December 20 follow-up on cold edits and live delivery

The benchmark edits a test procedure on disk under six concurrent CPU workers. For a process-cold measurement, retire only the private benchmark daemon, keep its disk cache, and choose a previously unused four-digit value. The first build in a new executable may also have no compatible saved output. A missing output, an empty disk cache and an empty daemon are different measurements. Record the admission wait, generator time and compiler stages separately. An overlapping checkout build can consume the first edit before the timed compiler sees it. Reject a zero-body patch as evidence of a cold edit.

### Changes and limits

- Ordered program skeleton, relative file paths, source line, expanded bytes, macro history, settings and the semantic include chain determine body reuse. Rebuilding a member arena or numbering a region differently no longer changes the digest. The text key version changed. A large decline reports both the changed-text count and the changed-line count. The original trace only retained digests and cannot identify the exact transient field.
- Directive, expansion and declaration fragment keys bind the front end and its disk codec separately from lowering and publication. The generator compares creation order inside an edited file when unrelated include expansion makes global positions non-monotonic. Changes of file ownership still require the full order proof. With active readers the build can verify generated files read-only before taking the write path.
- Compiler versions share memory admission. Legacy claims reserve their entire expected growth. A new Windows claim reports private usage and working set at admission. Aggregate live claims per process before deducting the smaller measured growth. The machine reserve stays in effect. A private compiler source error no longer triggers a workspace-wide Cargo clean for ordinary missing names.
- Existing immutable archives are pinned before authentication. Eviction needs an exclusive pin until unlink completes. The global store lock is unnecessary for this read. Only successful authentication returns a pin.
- The development host supplies the acknowledged image hash, RSC hash and size, and a fresh delivery nonce. After input admission the compiler can deliver a matching RDDIFF01 directly in .dmbc and advance the in-memory generation. This path creates no build receipt, session record or canonical output pair. Ordinary compilation, missing acknowledgments, archive changes and base mismatches still publish canonical outputs. The host checks for changes during handoff. RustyDream checks the base and target digests. The compiler still constructs an in-memory image for subsequent edits.
- The benchmark's --live mode requests two consecutive deltas then restores the test source with an ordinary compile. It reconstructs the image and checks the final byte sequence against the regular published DMB. This exercises compiler delivery without touching a running game.

### Contention observations

One mixed run took 317.35 s in build.sh. Generation took 91.2 s after a concurrent mapping change and the compiler took 224.73 s. During ABI preparation a below-normal daemon received about 0.09 CPU seconds in eight elapsed seconds. Its priority changed during this run. Later controlled runs set BUILD_PRIORITY=normal and DMB_PRIORITY=normal from launch. This is an explicit benchmark setting. Regular background builds retain their scheduling defaults.

A subsequent build spent 189.6 s in the generation step with only 31.9 s in the actual generator and zero output writes. Its first patch saw zero changed bodies, so this is a contention sample only. Two subsequent real edits each emitted 106-byte deltas. Another full build waited 46.92 s in memory admission and took 80.77 s in the compiler. The following edit spent 25.20 s authenticating an archive. The source changes above address lock scope and duplicated reservations. Neither observation proves how much of the stall was disk service time.

### Results with six competing CPU workers and actual source edits

The test changes the return value of the existing p2_hot_probe test method. The station has 137,896 procedures. Wall times include the build wrapper. The compiler column is the daemon's own wall measurement.

| First edit | End to end | Compiler | Live edits end to end | Canonical undo |
| --- | ---: | ---: | ---: | ---: |
| 8591, no compatible output | 87.652 s | 58.80 s | 12.050 / 11.566 s | 6.891 s |
| 9431, cold process with disk state | 33.762 s | 22.95 s | 6.826 / 5.356 s | 6.136 s |

Both chains reproduced the canonical undo byte for byte. The 9431 run parsed one of 12,753 declaration chunks, hit 137,767 ABI records, and patched one procedure. Even so the frontend cost 7.44 s, including 3.41 s for declaration handling, and startup plus ABI preparation took 6.26 s. Lowering the changed procedure took 3 ms. Without the output base, lowering took 12.77 s, initialization 8.33 s, linking 6.67 s and composition 4.98 s. Generation took 26.4 s on the first run and 0.3 s on the second.

Changing DMB_CACHE_DIR while copying only the output rejected the saved non-text input policy before body comparison. That full compile took 85.12 s. Low disk space stopped the series after the first live delta. The source digest matched the original after recovery. The harness now requires 7 GiB before beginning, checks for a concurrent probe edit and rejects zero-body patches on changed samples. Do not use that interrupted run as a comparison of body keys.

### Rebuilding the source tree while retaining the output

Using the same private cache path with its saved output and without the frontend segment proved that the source tree can be rebuilt while still patching exactly one procedure. The first trial queued for 109 s behind another compiler and then took 51.44 s in the daemon. A concurrent canonical publication changed the receipt during the following live edit. The harness rejected the handoff. The other compiler's patch and the 106-byte direct patch were identical, including the target digest matching the new canonical receipt.

The repeat used a new process, the same saved output and no stored tree or ABI records. The private Cargo and cache directories used NTFS compression. The probe went from 1000 to 9931, 9932, 9933 and back to 1000 under six workers.

| Operation | End to end | Compiler |
| --- | ---: | ---: |
| Rebuild tree and patch 9931 | 37.457 s | 34.65 s |
| Direct 9932 | 4.577 s | 1.91 s |
| Direct 9933 | 4.328 s | 1.81 s |
| Canonical undo | 4.827 s | 2.21 s |

The fresh tree required 12,750 parsed chunks and all 137,896 ABI records. Exactly one body changed and one row was patched. The frontend took 16.595 s, startup plus ABI preparation 5.455 s and lowering the edited body 0.002 s. The two direct deltas were 106 bytes each. Both the reconstructed image comparison and source SHA-256 comparison passed. The private daemon retired. No game server participated.

This proves the one-body case on a rebuilt tree. It does not prove every structural edit or establish a five-second cold build. Hitting disk ABI records still requires reconstruction and validation of the scheduling and answer tables. Empty-cache generation, expansion, declaration handling and whole-program emission remain expensive.

### December 20, ABI and declaration follow-up

The ABI scheduler now dispatches smaller indexed chunks and consumes them in encounter order. There is no per-wave ordinal map or result sort. Each request captures evidence in a write-once slot per ordinal. Consumers compare the complete unit identity before using a slot, and the selected artifact, ancestry, engine and receipt checks still apply. Ordinals do not enter the disk cache.

Declaration grouping borrows rows directly from the segmented roster. Enriching a parser fragment shares immutable macro trace tables. The legacy expansion wire test compares encoded bytes. Session schema 5 adds sorted path and content digests inside the immutable record. Once an earlier proof has found a changed file, the index can reject another candidate before decoding it. It cannot authorize a hit. In the 8311 trace the full proof ended at 0.855 s and two older candidates were skipped by 0.864 s.

All 42 selected Rust unit tests passed (2 preprocessing, 6 tree and 34 compiler). Measurements below used the private dev-fast binary, DMB_TIMINGS_DETAIL=1, normal process priority and six CRC workers. The numbers are individual observations, with OS caches uncontrolled. They are not percentiles.

| Test method return | State on first request | Compiler | End to end | Next two live edits | Canonical undo |
| --- | --- | ---: | ---: | ---: | ---: |
| 8211 | Output retained, source tree and ABI absent | 38.94 s | 42.048 s | 5.464 / 5.051 s | 5.321 s |
| 8311 | Process cold, disk populated | 18.39 s | 21.707 s | 5.172 / 5.672 s | 5.104 s |

Each run admitted one changed body, checked the reconstructed image byte for byte, then restored the original source (SHA-256 checked). The 8311 run parsed 1 of 12,753 chunks and reused 137,768 of 137,897 ABI records. Restoring the frontend still took 6.279 s. Startup capture took 1.607 s and ABI preparation 4.100 s including 3.215 s in dependency waves. The earlier cached run spent 7.437 s in the frontend and 6.256 s on startup and ABI together. The source tree and resource observations changed between runs. The full end-to-end difference cannot be attributed to these code changes.

Excluded contention trial 8111 ran alongside Rust test compilation and other source edits. Generation changed three files in 67 s. The first full compile took 114.79 s, 189.824 s end to end. Disk space was exhausted during background work. The subsequent queued edit was cancelled, the private daemon retired and source restoration checked. No live comparison is claimed for that trial.

### Empty compiler cache control

The 8411 run used another empty private DMB_CACHE_DIR after the Rust tests exited. Generation was warm (0.7 s, no writes). No source tree, output base or ABI records were supplied. Six CPU workers ran throughout. The first build took 98.463 s end to end, 95.34 s in the compiler. The next two real edits took 6.469 s and 5.267 s, followed by an 8.032 s canonical undo. The reconstructed image matched the canonical DMB byte for byte and the restored source digest matched. The private daemon exited.

| Observed stage | Seconds |
| --- | ---: |
| Input preparation | 2.220 |
| Frontend | 16.178 |
| Resources and maps | 4.572 |
| Startup and ABI combined | 8.088 |
| Lowering | 29.815 |
| Initialization | 13.287 |
| Linking | 6.297 |
| Composition | 4.524 |
| Publication | 0.944 |

These measurements are selected stage timers, not an additive partition of the request. In particular, the frontend includes 7.195 s of declaration parsing and 3.856 s of tree resolution. Even ignoring frontend and ABI costs completely would leave lowering alone at nearly six times the requested total. No sub-five-second cold result was achieved. The loaded 8311 ABI wave itself took 3.215 s versus 3.091 s in the earlier profile. The change removes locking and sorting but does not establish faster wave throughput. Disk hits still admit the full unit roster individually.

### Empty compiler cache with worker scheduling and resident accounting changes

Trial 8511 used the same eight compiler workers, six CPU load workers and a new private compiler cache. It also included four generated file writes. The game changed between trials (137,897 procedures in 8411 and 137,901 in 8511). Treat the results as individual observations.

| Stage | 8411 (s) | 8511 (s) |
| --- | ---: | ---: |
| Generator | 0.7 | 62.7 |
| Frontend | 16.178 | 18.863 |
| Startup and ABI | 8.088 | 7.119 |
| Lowering | 29.815 | 12.268 |
| Initialization | 13.287 | 8.989 |
| Compiler wall time | 95.34 | 75.20 |
| End to end | 98.463 | 139.844 |

Lowering now transfers one-shot producers directly to the build pool with bounded windows and restores source order before aggregation. The completion worker sum went from 63.701 to 44.260 seconds. The production worker sum stayed close to 45 seconds. Retention measures the allocation union without constructing a detailed report per object. Detailed reports remain available for diagnostics. Parsing places dense declaration ordinals directly.

The first compiler request consumed 251.953 CPU-seconds, including its cache work. Under an eight-worker budget even ideal division of that work would take over 31 seconds. Two subsequent edits took 14.828 and 4.745 seconds end to end. The canonical undo took 7.290 seconds. Both deltas applied in order reproduced the canonical image byte for byte. The original test source digest matched after restoration.

### Cold preparation follow-up

* The frontend passes changed expansion records in bounded groups of 128 to the memo. The shared executor encodes independent records. The resident and disk stores still receive records in key order. The ordinary single-record implementation is the default for other memo implementations.
* Initialization builds weights and receipts in windows of at most 2,048 missed owners, then inserts into the publication lease in source order. Only successfully inserted receipts enter the reader index. Both the compact pressure walk and the admission walk retain the pointer-based allocation union.
* The ABI pass has one publication slot per body for cache keys. Failed or uncacheable rows leave an empty slot. The request checks the exact engine template once and continues to check the current engine owner for each row. Unavailable engine records decline before building the per-row proof.
* The process that submits a single record prepares compression before acquiring the spool lock. An opaque object holds its original record and packing decision together. The spool still checks variant framing, collisions, available space and prior errors. Bulk writes and delayed flushes retain their existing bounds.

Trial 8811 waited 460.8 seconds for checkout generation. A second test build changed the canonical pair during the first live handoff. The benchmark rejected the sample and restored the source. The edit benchmark now sets `DMBC_BENCHMARK_OUTPUT=1` for its test prewarm requests, which use `fluffstation.test.bench.dme` with the ordinary test defines. Other test builds still target `fluffstation.test.dme`. The checkout generation lock and all live base checks remain in place.

Trial 8911 used this isolated output with an empty compiler cache, a new daemon, eight compiler workers and six competing CPU workers. The generator reported zero writes. The first request found no stored tree. Two subsequent live deltas of 106 bytes each and the canonical undo matched byte for byte. The test file's SHA-256 digest matched its backup after restoration.

| Trial 8911 | Seconds |
| --- | ---: |
| Cold request, end to end | 80.773 |
| Compiler wall | 77.25 |
| Compiler CPU | 247.969 |
| Frontend | 16.568 |
| Resources and maps | 6.078 |
| Startup and ABI | 6.461 |
| Initialization | 6.847 |
| Lowering | 16.139 |
| Linking | 6.078 |
| Composition | 4.320 |
| Publication | 5.189 |
| First live edit, end to end | 18.848 |
| Second live edit, end to end | 10.772 |
| Canonical undo, end to end | 9.997 |

The projection retention step measured 0.771 seconds versus 3.173 in 8511. Declaration memo publication measured 0.703 versus 1.688. ABI disk staging still consumed 12.889 worker-seconds versus 12.730, so these runs do not demonstrate a staging speedup. The total frontend time stayed close to the original control. The five-second cold target is open.

Trial 9011 started a fresh process with the 8911 disk cache. It was a different source revision with 137,903 procedures and three regenerated files (44.1 seconds). The compiler took 58.65 seconds, or 104.840 seconds including generation and wrapper costs. Startup plus ABI took 5.998 seconds even though only 131 ABI rows required recomputation. The frontend took 10.977 seconds, lowering 7.008, initialization 5.639, linking 7.265 and composition 5.299. The 7.185 and 6.264 second live edits and 6.623 second canonical undo passed the byte comparison. Source restoration was verified before retiring the private benchmark environment.

The final focused test runs passed 5 preprocessing, 6 tree, 72 compiler and 7 cache tests. No full-suite claim is made. Future measurements should separate the cost of rehydrating existing answers and rebuilding their indexes from the actual compiler computation, and measure assembly and publication independently. A fresh process using persisted state is a separate metric from empty-cache compilation.

## Reconstructing the test world after a source edit

The test changes an existing procedure before the first compile, makes two further edits and undoes the chain. Each pair starts with a new compiler cache directory, retires the private compiler after the first sequence and reuses only its disk data for the second. Six CPU load processes run alongside eight compiler workers. Cold here refers to the compiler, with no attempt to evict Windows file pages. The generation step reported zero file writes in the empty-cache runs. Times are seconds, with wrapper and generation costs included only in the end-to-end column.

| Edit | Cache at start | Compiler wall | CPU | Frontend | Startup capture | Dependency registration | End to end |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 9211 | empty | 75.545 | 245.688 | 18.744 | 1.879 | 3.306 | 78.766 |
| 9311 | disk | 19.422 | 55.484 | 6.885 | 2.354 | — | 25.040 |
| 9511 | empty, competing builds | 158.747 | 258.984 | 24.909 | 1.718 | 24.854 | 167.852 |
| 9711 | empty | 84.939 | 249.438 | 17.035 | 1.304 | 3.016 | 90.310 |
| 9811 | disk | 20.397 | 57.578 | 7.013 | 1.479 | — | 25.768 |

For the displayed rows the reconstructed image after both deltas matched the canonical undo byte for byte. The corresponding source hashes matched. A separate 9611 trial finished its initial request in 38.84 seconds, but the next request's log ended mid-line before handoff confirmation. The harness rejected that sequence. It is excluded above. Concurrent external workloads varied, so differences between individual rows are not controlled estimates.

Starting with 9211 the parser publishes into source ordinals and signals progress separately. Relocations and changed bodies have separate work limits. The ABI producer retains resident receipts but avoids writing a portable proof for a plain signature that can be rebuilt cheaply. The full build staged 68,130 of 137,921 signatures in 6.472 summed worker-seconds. Trial 9311 restored 68,080 in 4.229 summed lookup seconds and rebuilt 69,841 in 0.535 summed seconds. The costs cover different signature classes. Disk transport still checks policy and current reads for evaluated signatures.

Starting with 9511 workers take small contiguous startup batches and schedule long parser chunks early. A negative stored-declaration prefilter avoids parsing empty syntax. Only startup capture got consistently shorter in the less contended pair. A restored one-body patch still reconstructs a fresh semantic tree, signature bindings and dependency proofs before patch admission. The 9511 slowdown also included a 24.854 second registration pass after lowering. The multi-worker time inside that pass includes lock waits and descheduling and cannot be added to CPU time.

### Concurrent dependency registration

The former exclusive batch lock serialized writes to 64 independently locked shards. Batch insertions now take a shared guard across the two index directions. Applying changes, pruning obsolete entries and flushing outstanding queues still take an exclusive guard. A regression test fills four batches sharing the same leaves and verifies that a single change invalidates every dependent unit and only the affected leaf.

| Edit | Starting state | Compiler wall | Frontend | Startup capture | End to end |
| --- | --- | ---: | ---: | ---: | ---: |
| 9911 | empty | 76.626 | 19.692 | 1.384 | 80.813 |
| 9921 | persisted | 18.08 | 6.448 | 1.223 | 21.557 |

Both sequences passed the chained reload comparison and restored the original source. Registration took 2.443 seconds in 9911. This does not establish that the 24.854 second outlier is eliminated. Full compilation consumed 247.969 CPU-seconds. Its remaining stages include 15.703 seconds lowering, 7.524 initialization, 7.479 linking and 5.071 composition. The five-second target on 16 logical processors permits at most 80 CPU-seconds even without load. The measured workload would have to lose at least 68 percent of its CPU work.

In 9921 startup plus ABI preparation took 4.868 seconds before admission. One body was admitted in 0.024 seconds and lowered in 0.004 seconds. A useful next boundary for the persisted case is a validated on-disk index of body ranges, dependency reads and resolved startup bindings that the compiler can query before whole-program reconstruction. It must fail closed on changes to macro expansion, static declarations, type membership, signature expressions or resource lookup results. This would still require an initial producer and would not solve the empty-cache case.

Focused validation passed 5 preprocessing tests, 25 tree tests, 98 compiler tests and 12 additional startup tests. The measurements use the private optimized compiler build.

## Incremental builds across many worktrees

The current compile root pool multiplexes checkout paths through a few writable roots. Root affinity helps consecutive requests, but the machine slot and root lock cover time that compiler admission metrics miss. A private compiler benchmark bypasses this routing. Measure both paths independently.

1. Keep the build graph resident. Extend the existing daemon with a per-checkout file journal and a snapshot generation. Include manifest generation, analyzer outputs, icon packing, binding validation, maps and resources. A body edit should visit only dependent nodes and launch no additional process per check. Reconcile on watcher overflow, branch switches or ambiguous changes. Record request, lock, process launch, first response, native CPU, artifact ready and delivery times separately.
2. Share immutable semantic results across checkouts. Keep checkout-local bindings for paths, diagnostics, dirty edits and output destinations. Key reuse on compiler format, options, variant, ordered include identities, consulted macros, generated inputs and file content. Record failed path probes and directory memberships too. A newly created include can invalidate an earlier negative result. Publish results only to the generation that requested them.
3. Persist a searchable dependency index alongside the artifacts. Query changed body ranges and their read sets before reconstructing all declarations, initializer bindings and ABI data. Invalidate downstream users on public signature or layout changes. Keep a canonical full rebuild for unknown dependencies. Validate resource identity with a manifest delta so an unrelated edit need not recheck the entire archive.
4. Coalesce identical in-flight requests. Share immutable pages under one memory budget and evict idle checkout overlays first. Reserve capacity for small edits, age queued cold builds and cancel superseded interactive requests before publication. Keep output writes isolated and atomic.
5. Test the default routing with 1, 4, 8 and 16 worktrees. Alternate and concurrently submit body, signature, macro, asset, add/delete and branch-switch edits. Include conflicting edits to identical paths. Report median and p95 save-to-ready, CPU, memory, queue time, cache hits and bytes reconstructed. Compare each resulting artifact against a clean compile from the same snapshot. A stale or cross-checkout result fails the run regardless of speed.

### Loaded single-checkout measurements, trials 41 and 42

Six CPU load processes, eight compiler workers, a concurrent Rust test build, private optimized compiler, real numeric edits to the same procedure in p2_food_behaviour.dm. Trial 41 used a fresh compiler cache. Trial 42 retained disk data and restarted the private daemon. Both chains reproduced the canonical undo DMB byte for byte. Source SHA-256 matched after restoration. These are individual samples, with uncontrolled background work and OS file cache.

| Request | Compiler seconds | Command seconds |
| --- | ---: | ---: |
| 6311 empty | 90.81 | 103.422 |
| 6312 resident | 4.58 | 13.665 |
| 6313 resident | 2.77 | 9.336 |
| undo with canonical publication | 10.25 | 15.882 |
| 6411 disk reuse | 19.40 | 24.157 |
| 6412 resident | 2.92 | 9.280 |
| 6413 resident | 3.04 | 6.839 |
| undo with canonical publication | 2.87 | 7.021 |

The empty run consumed 233.109 CPU seconds. Frontend took 22.419 seconds, lowering 23.774, initialization 7.954, ABI 6.249, linking 6.347 and composition 5.658. Flush timing totaled 94.488 worker-seconds across 7373 calls during lowering, including synchronization. This overlaps work on other threads. The bounded writer did not establish a wall-time improvement over trial 39 (79.8 seconds). Compare under controlled load before attributing the difference to the writer.

For 6411 the compiler expanded all 17108 regions, carried zero of 12754 parse chunks and spent 6.900 seconds in frontend and 5.770 seconds in startup and ABI preparation. Lowering the one changed body cost 0.002 seconds. For 6413 the same lowering cost 0.002 seconds and the full row patch took 0.135 seconds. Earlier sample 37/1 spent 12.275 seconds on resource admission alone. Sample 39/1 spent 11.647 seconds in the validation task despite a native validation time of 68 ms. Instrument scheduling, process startup, I/O and lock waits before assigning the unexplained time to any one of them.
