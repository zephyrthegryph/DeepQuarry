# Fast FluffStation builds across many worktrees

Implementation in progress · December 2026 · Native bundle compilation is opt-in. Explicit build roots with a native descriptor select the native loader automatically.

The unit of reuse should be a verified input or a semantic result. A checkout owns a small set of differences and a destination for output. RustyDream consumes the changed program records directly. The compiler can still produce an exact DMB and RSC from the same semantic results on request.

## Implementation checklist

- [x] Add a shared native image page store, integrity checks and round-trip tests.
- [x] Connect native compiler output and RustyDream loading.
- [x] Exercise macro variants in isolated fixture worktrees under CPU pressure.
- [x] Separate image requests in queue identities and scope prepared-input counters to each request.
- [x] Charge idle time from request completion and bound the wait for memory admission.
- [x] Verify full station edits and undo across the minitest and full-map test variants.
- [x] Validate all 12 full station native builds with distinct edits, exact reversions and distinct test maps.
- [x] Check standalone native fixture revisions across three configurations and 16 worktrees.
- [x] Decode both real native test-map variants with the offline RustyDream loader.
- [x] Install worker admission ordering with a bounded preference for small jobs.
- [x] Exclude overlapping builds, failed runs and cache hits from growth training.
- [x] Exercise compiler-produced body replacement and undo in the native decoder.
- [x] Exercise active-frame deferral, state preservation and rejection of a damaged candidate in RustyDream runner tests.
- [x] Check the local production handoff and rejection of a test build in an isolated control directory.
- [x] Bound page reuse across exports and check stale cache entries and eviction.
- [x] Separate memory training by entry point, macro set, engine, cache policy and image mode. Wake the memory sampler at request completion.
- [x] Skip procedure decoding and serialization when the linked words and resolver inputs match a verified page.
- [x] Publish a pinned archive by verified hard link and reuse its digest on an unchanged identity.
- [x] Validate prepared-source proofs through hard-linked worktree aliases with a fresh path-local admission check.
- [x] Measure active nested include batches and the bounded procedure fallback on full test builds.
- [x] Share a resolved graph between sibling hosts through the existing engine lease. Check equal declarations, symbols and engine, different origins, declaration changes and last-holder release.
- [x] Test recovery from missing and occupied page slots after the staging directory is renamed.
- [x] Distinguish bounded small include trees and matching retained native frontends during memory admission.
- [x] Run the edited probe on the RustyDream VM and reverse it on both station map variants.
- [ ] Validate connected, fully initialized world installation, resource reuse and rollback for the native path.
- [ ] Validate service-level reuse, memory accounting and native delivery against all exit gates below.

## What matters to a developer

Measure from the last saved byte to diagnostics and, separately, to RustyDream acknowledging installation. Include queueing, filesystem checks, generation, linking and delivery. Report a deferred or restart-required change separately. Completing a compiler request is insufficient evidence of a live reload.

Initial targets on the current 16-logical-processor, roughly 64 GiB machine, with six busy CPU workers and 16 registered checkouts, up to four simultaneously editing, are below. These are acceptance targets to test, not forecasts. Separate full cold compilation from interactive service levels.

| Workload | Median | p95 | Endpoint |
|---|---:|---:|---|
| Confirm unchanged checkout | 30 ms | 100 ms | verified current generation |
| Single ordinary procedure body | 200 ms | 750 ms | live acknowledgment |
| Alternate body edits among 16 warm checkouts | 350 ms | 1 s | native patch ready |
| First edit in another checkout sharing a verified baseline | 700 ms | 2 s | native patch ready |
| Local declaration or initializer change with limited fan-out | 750 ms | 2 s | candidate and reload decision |
| Daemon restart with valid disk data | 1.5 s | 3 s | first body patch ready |
| Empty compiler data, full game | — | <5 s stretch goal | complete runnable bundle |

Time creating or verifying an unknown checkout separately, including new files. Never infer clean content from Git HEAD or an unverified index. Also report a burst from 16 clients at once, without applying four-client latency promises to that case.

[Measurements and method](instant_compilation.md#loaded-single-checkout-measurements-trials-41-and-42) show why the order matters. A disk-backed edit spent 6.9 s in frontend and 5.77 s preparing startup and ABI, then 2 ms lowering one body. An empty build used 233 CPU-seconds. A five-second budget at ten available logical processors allows at most 50 CPU-seconds at perfect utilization, requiring roughly 79% less CPU and a much shorter serial path. Removing compatibility output alone cannot do that.

## Reuse the systems already in the tree

| Current boundary | Change |
|---|---|
| [Build entry](../../tools/build/build.ts) and [root pool](../../tools/build/lib/compile_root.ts) | Keep the prescribed build entry and checkout pinning. Send one graph request for the native path. Retain mapped roots for legacy tools during migration. |
| [Daemon](../../tools/dmb/crates/dmbc/src/daemon/service.rs) and [watcher design](../../tools/dmb/doc/retained_frontend.md) | Extend WatchedSources, existing query dependencies, admission and cache storage. Avoid one daemon or analyzer per worktree. |
| [Pressure policy](../../tools/dmb/crates/dmbc/src/daemon/soft_memory.rs) | Replace whole-session eviction as the primary response with byte accounting, sharing, spilling and eviction by result. Preserve machine-wide reservations. |
| [Image producer](../../tools/dmb/crates/dmbc/src/cold/prepared/image.rs) and [request runner](../../tools/dmb/crates/dmbc/src/request_runner.rs) | The current --emit-image mode requires a full program. It composes a DMB-shaped table model and locally numbers and decodes symbolic code. Add an incremental consumer upstream of this work. |
| [Image contract](../../runtime/docs/image.md), [boot](../../runtime/crates/bworld/src/boot.rs), [reload](../../runtime/crates/bworld/src/reload.rs) | Extend ProgramImage, its loader, canonical comparison, reload checks and scheduler. Preserve existing RDIMAGE and DMB readers. Boot can read a saved program but resource bytes still need a provider. |

## One request, from save through acknowledgment

1. The existing build entry sends checkout identity, target, defines, compiler and generator versions, requested outputs, request generation and optional runtime endpoint. Restrict the service to the local user. Bind each endpoint to its checkout, world and session nonce. Identical programs must never cause delivery to another checkout.
2. Drain watcher events into the checkout snapshot. Track creates, deletes, renames, case, directory membership, failed lookups, config, external inputs, junctions, unsaved generator output on disk and ignored assets that affect the build. Verify changed bytes. On overflow, checkout switch, unreliable timestamps or an interrupted scan reconcile affected roots before reuse. Recheck file identity around reads and retry unstable inputs. Never use a watcher as the sole correctness proof.
3. Run manifest, binding, generated reads, icons, TGUI, map and resource nodes only where their actual inputs changed. Keep existing diagnostics and ordering rules. A manifest depends on membership and ordering inputs, a semantic generator may depend on body reads. Record those dependencies before skipping anything. Unknown scripts keep their conservative full path. Stage generated outputs and resnapshot them before consumers run. Suppress self-events only for the confirmed output digest.
4. Resolve from an immutable baseline plus a persistent sparse map of changed logical paths and deleted entries. Multiple checkouts can point to the same baseline. Form new shared baselines from frequently reused snapshots. Flatten long overlay chains by compacting indexes, without copying program bytes. Never mutate a junction under a running request. Pass explicit logical roots to native readers and remap diagnostics on return.
5. Revalidate dependency fingerprints, compute missing results once across concurrent requests, then produce diagnostics and a candidate against the runtime's last acknowledged generation. A cancelled subscriber detaches without cancelling work others need. A failed build preserves the last good running image.
6. Before publishing, check checkout generation, input snapshot, output destination and current runtime parent again. Publish immutable chunks first and atomically replace the small manifest last. A stale result may populate shared content storage but cannot overwrite checkout outputs. Keep a separate pointer for successfully applied live code. On lost acknowledgment, query the runtime before retrying.

## Dependencies that avoid reconstruction

Use existing compiler observations and symbolic units. A lookup key includes query kind and schema, toolchain semantics, target options and input identities. Validate the stored dependency list including absence. Stop propagation when the exported value is unchanged. Separate semantic data, source locations and diagnostics so a line shift does not force recompilation of unrelated code. Include source paths and lines wherever they are observable in DM.

| Change | Minimum safe evaluation |
|---|---|
| Body edit | Re-evaluate the surrounding expansion and parse boundary, inferred facts, referenced resources, statics, captures and generated reads. If structure and dependencies agree, replace one body and its debug ranges. |
| Macro or include order | Resume from preceding valid expansion checkpoint. Compare consulted macro bindings, emitted tokens, outgoing state, includes and diagnostics until convergence. Include conditional branches and missing files. |
| Signature, type parent, field or override | Traverse reverse edges for inheritance, overload resolution, dispatch, typed reads, negative lookups, reflection and layout-dependent code. Recompute cycles together. |
| Initializer | Maintain ordered dependency edges and source-order tie breaks. Recompute affected components and order-sensitive successors. Changing a definition never implicitly reruns world initialization. |
| Resource or map | Recheck path resolution, new shadowing files, content, kind and consumers. Rebuild touched asset blobs or map chunks. Keep unrelated code and resources. |
| Untracked dependency, schema mismatch or corruption | Discard affected cache records and broaden evaluation until a trusted boundary is reached. Report the reason and scope. |

Persist small keyed directories of expansion checkpoints, range ownership, interface fingerprints, reverse dependencies, initializer order, symbolic relocations and image chunk locations. Look up one changed range **before** rebuilding global type or ABI tables. Load dependent pages on demand. Batch reads into contiguous blocks. Keep separate dependencies for production, tests and analyzer options while sharing proven identical subresults. Never persist raw pointers or process-local IDs as semantic identities.

### Production, tests and local macro differences

[The test target](../../tools/build/build.ts) supplies CBT, CIBUILDING, CITESTING and DEBUG. [Focused tests](../../tools/focused_test.sh) can also supply CITESTING_FULL_MAP. [Map selection](../../maps/~map_system/_map_selection.dm) changes the map and [DEBUG_VERB](../../code/defines/host/admin_verb.dm) can declare different types from the same invocation. A variant is a complete program view, even when most underlying results are shared.

- Keep the ordered effective defines, entry manifest, include search order, generated inputs and target settings in each request identity. Separate its roots for diagnostics, image, linked IDs, test results and live acknowledgment. Bind runtime patch delivery to the variant as well as checkout and parent. A test image can never update a production world. A runtime-only test filter changes run identity without changing compilation identity.
- Extend [the existing shared query database and variant stash](../../tools/dmb/crates/dmbc/src/runner_host.rs). Store small variant roots pointing to shared immutable results. Keep the full environment out of unrelated leaf keys. Evict decoded pages under the same aggregate budget, including old variants. Share a computed result only after validating its dependencies against the requesting view.
- For each ordered include occurrence and expansion region record the conditional stack, consulted names including undefined lookups, nested expansions, macro arguments and relevant source context. Replay the validated directive effects onto the incoming environment. Never restore a saved outgoing environment wholesale over another variant. A local define followed by undef can stop affecting downstream regions once their consulted inputs agree. Preserve incoming differences that later code can read.
- Equal expanded tokens permit parsing reuse with matching grammar and source context. Revalidate binding independently. A test-only subtype can change an unmodified typesof expression, a missing member lookup, an override or initializer ordering. Broaden invalidation when a dependency cannot be bounded.
- Gate on alternating and concurrent production, minitest and full-map test builds across divergent worktrees. Add fixtures for absent versus empty macros, define/use/undef, conditional includes, repeated inclusion under different bindings, nested expansion, test-only descendants and map switches. Compare each variant to its own clean compile, including diagnostics, map, debug verbs and test roster. Verify reuse after the local difference ends, repeat after eviction and restart, and reject cross-variant patch attempts. Report unique retained bytes and actual fan-out by stage.

## RustyDream-native output

Extend the versioned ProgramImage model with a chunked representation and a semantic patch protocol. Keep the same DM instruction semantics initially. Avoid introducing a second language implementation or a new JIT as a prerequisite.

### Producer and storage

- Emit typed operands from the existing symbolic lowering boundary before global DMB numbering. Share opcode definitions and validation. Replace local number-then-decode conversion incrementally, comparing against the existing producer. Feed type, world, instance, proc and variable records from shared semantic builders without constructing empty DMB rows. Preserve declaration order, duplicate definitions, inherited calls, implicit procedures, verb metadata, list aliasing, world flags, resource semantics and initial values.
- Use stable logical identity for symbols and separate content digests for revisions. Owner, kind, name and definition lineage distinguish overrides. Preserve ordinal semantics where observable. Ambiguous reordering forces a wider comparison. Each runtime binds symbols to its own dense handles, with generation checks on reused slots. Whole-program table positions never travel as portable references.
- A root manifest carries schema and feature versions, target ABI, semantic root, section directory, dependencies and integrity digests. Split hot type, dispatch, global and startup tables from procedure bodies, debug ranges, maps, assets and optional analysis data. Group small records into indexed immutable pages, starting with 64–256 KiB and measuring read amplification. Large payloads use separate blobs. Update changed index paths and pages only. Avoid one file per procedure and chains of patches required for boot.
- Use fixed-width little-endian offsets, bounded lengths, verified references and explicit limits before allocating. Map immutable, uncompressed hot indexes read-only. Decode cold pages lazily under a byte budget. Measure compression per section and disable it where CPU cost outweighs I/O. A mapped copy plus a fully deserialized Vec of every record defeats the memory goal. Adapt consumers to borrowed views before claiming savings.
- The resource manifest maps logical names, kinds and client-visible resource identities to content digests. Serve bytes through the existing asset interface. Keep RSC as a provider during migration. Verify icon, sound, skin and browser transfers on cold and warm clients. Preserve old handles for in-flight clients and objects. A code-only edit sends zero unchanged asset bytes. A standalone release exports all reachable blobs with the manifest and boots with the daemon and checkout absent.

### Live application

A patch contains protocol version, world and session binding, expected parent, proposed root, sequence number, changed records, tombstones, symbol imports, dependency guards, asset references and debug updates. Reuse the local reload transport and negotiate capabilities. Validate in staging, resolve only changed symbols and reverse dependents, and compute the migration plan before requesting a scheduler safe point.

| Change | Live policy |
|---|---|
| Body only | Replace affected dispatch entries and invalidate dependent JIT/AOT assumptions, including inlined callers. Defer until affected frames retire under current rules. Version active code only after suspended-frame ownership is proven. |
| Added field or procedure | Apply existing relocation, default initialization and declaration callbacks where supported. Preserve live values and invalidate cached misses. Budget object migration separately. |
| Changed global, static or initializer | Preserve live state unless an explicit validated migration is available. Report future-instance versus live behavior. |
| Removed live field, incompatible layout, map replacement or unsupported header | Refuse unsafe installation with precise affected symbols and restart requirement. A complete candidate can still be built. |
| Parent mismatch or missing page | Reconcile against the actual installed root or supply a complete validated manifest. A full manifest does not waive live compatibility checks. |

Publish dispatch, metadata and assets together. If callbacks can fail after mutation, require transactional undo or reject live application. A pointer swap alone cannot undo changes to game state. Retain old pages until frames, handles and snapshots release them. Bound pinned generations and report blockers. Pin snapshots to the program root, schema and layout fingerprints. Reject incompatible restore. Track runtime memory independently from compiler memory.

Keep DMB/RSC and RDDIFF compatibility paths explicit for distribution, parity checks and older runtimes. During rollout generate both outputs in CI from the same frozen inputs, compare through canon::diff and execute behavioral fixtures. For native development do not run a compatibility build in the background by default. Once parity holds, evaluate direct cached RustyDream MIR for hot procedures only, keyed by semantic dependencies and runtime ABI. Never share executable code across incompatible CPU features or layouts.

## Memory and scheduling policy

These are proposed initial limits for this machine. Measure simultaneous high-water marks before making them defaults. Current retained budget defaults to 16 decimal GB and is reduced under pressure. A recent cold session reached 11.39 GB. Imposing a smaller hard limit on today's compiler would cause churn or failed builds.

| Component | Proposed steady-state budget |
|---|---:|
| Shared decoded semantic pages and lookup indexes | 3 GiB |
| All private checkout overlays together | 1 GiB |
| Watchers, graph metadata, analysis and diagnostics | 1 GiB |
| Pending writes, transport, allocator slack | 1 GiB |
| Total idle private memory across build services | 6 GiB |
| Peak including admitted transient work | 12 GiB initially, reduce after profiling |

Aim for at most 8 MiB marginal private memory per idle checkout and 64 MiB per lightly edited active checkout. These sit inside the aggregate limits. A large divergence spills cold pages under the same budget. Count child processes, allocator retention and Windows commit, measure unique file-backed resident pages separately, and never sum shared mappings once per process. Keep at least 12 GiB available physical and commit headroom using the stricter signal. Scale down on smaller hosts. If a build cannot fit, reduce concurrency, stream batches, then return a bounded diagnostic with the required memory estimate. Never wait indefinitely for a reservation that cannot fit.

- Share the existing machine admission ledger across daemon versions and tools. Reserve incremental memory before admitting work, learn from measured peaks by stage and release promptly. Avoid nested worker pools. Initially allow eight compute workers total for this load profile, reserve two for short requests when queued and let cold jobs borrow them when idle. Adjust based on latency, paging and CPU. Use fair scheduling by checkout with aging for long jobs.
- Drop superseded requests, then decoded cold pages, then idle overlays. Retain a small verified disk root. Release idle watchers after a timeout and reconcile on reactivation. Detect retained allocator arenas separately from live allocations. Do not eagerly warm every worktree.
- Extend the existing cache writer with bounded per-worker batches and short metadata commits. Never hold the shared spool lock during compression or blocking writes. Persist required pages before commit. Optional memo writes can be discarded under pressure. Measure producer wait, queue depth, lock hold, actual disk time and bytes separately. Prior summed flush timings overlap other work.
- Start with a 20 GiB shared disk target and a 10 GiB free-space floor on E:, whichever leaves more free space. Include temporary copies and compaction in reservations. Trace reachability from current outputs, active readers and protected snapshots. Collect unreferenced pages first, compact under low load and avoid deleting mapped files on Windows. If pins exceed budget, report them and suspend optional caching. Never collect player data, active artifacts or protected snapshots.

## Delivery sequence and exit gates

Each stage lands behind a target or negotiated feature. Until a gate passes, route unsupported requests through the existing checked path and count them explicitly. Preserve the ability to turn off each change independently. Never silently switch a failed compiler to a different compiler.

- [ ] **0. Establish comparable baselines.** Extend the actual-edit benchmark through the normal shared root route. Capture build entry, locks, process creation, native checks, queueing, invalidation causes, page hits, compiler stages, publication, transfer and VM acknowledgment on a common request ID. Profile allocations by retained owner. Compare private and shared routes. Gate on accounted wall time and reproducible control results.
- [ ] **1. Remove fixed edit overhead.** Integrate watcher snapshots and generator dependencies. Compare predicted work against full validation on every test case. Gate on zero extra tool launches and no whole-resource scan for a proven body-only change. Unchanged requests should meet their latency target.
- [ ] **2. Share and restore the semantic graph.** Start with body-only and exact baseline reuse, then macros, declarations, generated reads and startup dependencies. Replace whole-session retention progressively. Gate on restart and checkout switching without full parsing for validated unchanged regions, matching clean outputs and measured per-worktree limits.
- [ ] **3. Deliver a native body patch first.** Seed from the existing full image, validate identity mapping, then patch one procedure from retained units. Keep the RSC provider. Gate on zero full image serialization, DMB link, archive rewrite or full runtime remap on ordinary edits. Verify active-frame deferral, asset compatibility and end-to-end latency.
- [ ] **4. Make complete native output independent.** Add paged native records, shared resources, structural deltas and direct typed emission. Release bundles must boot offline, serve clients, reload safely and restore compatible snapshots. Gate on production and unit-test world parity. Switch local RustyDream targets only after that gate.
- [ ] **5. Reduce true cold work.** Profile the native-only build after removing redundant outputs. Measure tokens expanded, owned strings, bytes copied, procedure IR and allocation counts, duplicate walks and serialized bytes. Intern repeated identifiers once, parse independent regions from verified macro checkpoints, compute dependency components once, stream initializer records and lower directly into final symbolic pages. Fan out snapshots and rendering of outputs only where needed. Benchmark each change against an identical control. Keep diagnostics complete. A lazy first call, prebuilt game baseline or a restored snapshot cannot count as a full empty-cache build.
- [ ] **6. Validate sustained load and promote.** Enable fair scheduling and eviction progressively, stress exceptional paths, then switch defaults. Retain compatibility export and an explicit rollback toggle. No phase passes on a fast single-checkout sample alone.

### Test matrix

Run 1, 4, 8 and 16 real E: checkouts, including production and test variants. Use repeated, alternating, then simultaneous submissions. Test no changes, real distinct body edits, edits returning to the baseline, shared macro changes, added fields, renamed types, conflicting asset bytes at the same path, new files satisfying previous misses, new worktrees, branch changes and eviction. Repeat with no synthetic load and with six load workers. Record unrelated processes. Use fixed inputs, alternating control and candidate order and at least 100 interactive samples per reported p95 cell. Publish individual cold samples and OS cache state separately. Report full rebuilds, rejected edits, queue time and retries alongside successes.

Compare frozen results to independent clean builds using the same source snapshot, canonical semantic differences for native output, exact fingerprints where compatibility requires them and matching diagnostics including paths. Exercise world startup order, reflection, inheritance, globals, statics, suspended procs, JIT invalidation, map loading, resource delivery, save and restore. Kill the test writer between commit steps, corrupt an index page, exhaust a test quota, disconnect a client, race two generations, overflow the watcher and hold an old snapshot through compaction. Require zero stale output, cross-checkout delivery, inconsistent installations or silent loss of diagnostics.

Run a two-hour churn test with idle intervals. Plot private commit and unique resident memory against checkout count and edit count, including helper processes. Confirm reclamation after worktree removal and daemon restart. Report bytes retained by pins, maximum runtime pause, disk growth and the slowest requests with causes. If a threshold fails, keep the previous default and record the precise failed gate.

## Implementation measurements

Run through the build wrapper from the checkout being measured. Set
`NATIVE_COMPILER` to the current dmbc executable and `DMBC_BENCH_DIR` to a fresh absolute
directory outside the checkout. Run `bash tools/build/build.sh compiler-variants`.
The fixture suite uses 1, 4, 8 and 16 temporary Git worktrees, up to four simultaneous
clients and six background CPU workers. Set `DMBC_STATION_MATRIX=1` to run the two-worktree
station suite instead. Both suites isolate the daemon namespace and store logs and
`results.json` in the benchmark directory. Cold here means a fresh compiler cache,
with no OS cache flush.

The initial fixture run took 25.048 seconds for 261 requests. Each row pools all
worktree counts and three variants. The clients compare the compatibility output
hashes on edits, variant switches and undo. The image step also checks the page
manifest magic. The compiler integration tests separately compare decoded images.

| Request | Count | Median seconds | p95 seconds |
| --- | ---: | ---: | ---: |
| Compatibility plus paged image | 87 | 0.323 | 0.767 |
| Compatibility body patch | 87 | 0.173 | 0.310 |
| Compatibility undo patch | 87 | 0.205 | 0.549 |

One cold native-only station test build under six load workers took 78.751 seconds
end to end, including 76.17 seconds of compiler wall time. The run used 222.406 CPU
seconds and peaked at 10.26 GB private memory. The page store held 1,690 pages
(270,031,272 bytes) plus a separate 220,040,622-byte RSC. The RustyDream loader
decoded 53,509 types, 149,710 procedures, 10,228,766 instructions and 3,816
resources in 4.39 seconds. This measurement ends at decode, before VM startup.
It misses the five-second cold compilation target.

### Full-station compatibility run

The two isolated worktrees used the same FluffStation source snapshot, six CPU
pressure processes and four compiler workers per client. A separate Rust world
check ran concurrently. The edit changed the return value of the test probe
from 1000 to 6111 and 6222 respectively. Every undo restored the baseline
SHA-256, each edit gave a distinct hash and changing the map changed the hash.
The 60-second idle timeout survived the long builds. Each time below is the
client wall time in seconds including admission. One pair per row, no p95 claim.

| Map and request | Tree 0 | Tree 1 | Admission waits |
| --- | ---: | ---: | --- |
| Minitest cold | 194.38 | 143.27 | 123.95, 0.01 |
| Minitest edit | 17.10 | 15.45 | 0, 0 |
| Minitest undo | 5.91 | 4.18 | 0, 0 |
| Full map variant switch | 53.42 | 55.76 | 0, 0 |
| Full map edit | 32.76 | 14.92 | 23.81, 5.90 |
| Full map undo | 6.42 | 25.26 | 0, 23.75 |

Peak private memory was 20.44 GB for the shared process. All four edits patched.
Three undos patched and one recovered the exact output after memory eviction.
The first minitest edit in tree 1 spent 4.21 seconds validating resources and
6.95 seconds publishing, with 0.93 seconds in compilation. This run exposed
a confounding factor in memory prediction. An overlapping whole build was
teaching the scheduler the cost of an ordinary edit. The subsequent admission
change learns only from non-overlapping successful samples of the intended kind.

Set `DMBC_NATIVE_MATRIX=1` for standalone native output in either suite.
The parent checks the manifest and every referenced page and includes the RSC
digest in the correctness comparison. File verification is outside client wall
timing and runs before the next batch.

### Native fixture matrix

The first native-only run completed 261 requests in 105.65 seconds under six
pressure workers with concurrent Rust builds. It verified every page hash and
the resources and restored every baseline. Initial, edit and undo medians were
0.886, 0.879 and 0.989 seconds. Their nearest-rank p95s were 4.808, 3.089 and
3.323 seconds. All 87 edits took the whole native export path. These timings
precede the native memo publication fix. Different simultaneous Rust compilation
loads mean the two fixture runs cannot establish an isolated format speedup.


The repeat run after native memo publication passed 261 requests in 73.62 s
including setup and teardown. Each group has 87 observations. Client latency
includes queueing. The fixture contains a real edited procedure and generated
neighbors. It cannot measure the full station's cold build.

| Native fixture | Median (s) | p95 (s) |
|---|---:|---:|
| Initial | 0.696 | 2.485 |
| Edit | 0.586 | 1.957 |
| Restore | 0.565 | 2.783 |

### Native station validation

Two detached worktrees used one isolated daemon, four compiler workers per
request and six busy CPU workers. Other Rust compilation and memory reservations
were present. The harness froze the compiler before the cross-bundle page
slots and the per-variant prediction changes. The first minitest build began
with an empty cache. The second root and the full map inherited the shared
cache. Each edit changed the return value of p2_hot_probe.is_hot, then restored
the file. Separate offline loads checked both resulting baselines.

| Map | Types | Procedures | Instructions | Resources |
|---|---:|---:|---:|---:|
| Minitest | 53,510 | 149,715 | 10,229,811 | 3,816 |
| Full test | 53,640 | 176,758 | 10,462,981 | 3,818 |

The first cold build used 19.99 s to prepare sources and another 22.92 s
for directive planning. The frontend ended at 61.08 s, preparation for
output at 117.36 s, and conversion at 124.17 s. The client finished at
132.70 s. The first edit in that worktree hit 137,936 procedure memo entries
and recomputed one. Memory pressure had evicted its frontend. The emitter
still wrote 1,690 pages (270,055,740 bytes) and an independent 220,040,622-byte
archive. An undo on the resident second worktree took 12.32 s inside the
compiler, including roughly 5.24 s of image conversion. Admission added
119.21 s. Procedure memo hits alone do not satisfy the body patch gate.

The compiler integration test now transfers an edited native procedure into
the runtime decoder, asserts that at most one page of 128 procedures is
decoded, and restores the original while retaining both earlier images.
The runner test covers active frames and rejects a broken candidate. These
isolated checks leave deployment, full game rollback and the sustained load
gate open.


All 12 native station requests passed digest checks across worktrees,
including restoration of the original image and resource archive. The
matrix took 816.275 s, including worktree management and verification.
The build entry took 909.353 s overall, with a generation retry. Wall times
below are client seconds. Queue is included in wall. The two columns
represent concurrent clients. Samples are too few for percentile claims.

| Test | Client 0 wall | Client 0 queue | Client 1 wall | Client 1 queue |
|---|---:|---:|---:|---:|
| Minitest initial | 132.70 | 0.00 | 241.48 | 137.17 |
| Minitest edit | 38.53 | 0.20 | 62.45 | 48.30 |
| Minitest restore | 116.69 | 71.15 | 131.58 | 119.21 |
| Full map initial | 114.32 | 56.15 | 47.89 | 0.00 |
| Full map edit | 15.26 | 0.00 | 81.15 | 21.17 |
| Full map restore | 113.80 | 62.32 | 56.53 | 0.00 |

Peak sampled compiler process private memory reached 14.77 GB.
This excludes peer daemons and Rust builds. All twelve requests emitted
complete native images. No compiler-side body patch was taken.

### Bounded page reuse under load

The latest build passed the same 261 fixture requests in 39.456 s overall.
Peak sampled private bytes were 1.07 GB for this fixture daemon. Six CPU
workers ran throughout the timed cases. The process and cache were private
to the benchmark and shared by its worktrees. The surrounding machine load
differed between runs. Do not attribute the timing difference to a single
change.

| Fixture operation | n | Median (s) | p95 (s) | Pages written | Pages reused | Payload bytes written |
|---|---:|---:|---:|---:|---:|---:|
| Initial | 87 | 0.357 | 1.215 | 62 | 1,417 | 719,605 |
| Edit | 87 | 0.214 | 0.848 | 32 | 1,447 | 303,392 |
| Restore | 87 | 0.193 | 0.788 | 0 | 1,479 | 0 |

The first production edit created one page and reused 16. Later repeats can
reuse even the edited page. Counts exclude indexes, descriptors, archives,
validation reads and serialization work. The standalone publisher still
builds and compares the whole image. This is a storage result and a test of
variant isolation. It does not establish real station latency on the latest
scheduler or the five-second cold target.

### Native station edits and VM rollback

December 20, 2026. Two detached checkouts shared a fresh compiler cache,
with four compiler workers per request, six background CPU workers and
concurrent Rust builds. The first tree copied game sources and assets.
The second hard-linked them and replaced the edited file privately.
The table reports seconds of wall time including queueing, paired by tree.

| Map | Initial | Body edit | Undo |
|---|---:|---:|---:|
| Minitest | 133.01 / 199.35 | 51.66 / 34.27 | 12.23 / 77.12 |
| Full test | 164.60 / 84.34 | 58.13 / 117.82 | 66.52 / 40.92 |

The first compiler request took 132.58 s (224.6 process CPU seconds).
Input preparation took 22.1 s. The plan finished at 42.2 s, the frontend
at 62.7 s, and resource and map capture at 78.9 s. Every bundle linked
its archive and three reused its digest. One procedure page differed on
the first edit, but only 824 of 1,170 procedure pages avoided decoding.
This run preceded the additional page fallback and nested input batching.

With RD_STATION_MATRIX set to the benchmark output directory, the ignored
rustydream-bworld test native_station_edit_and_rollback loaded both maps
in a VM with a World, applied the compiled revision and then its undo.
The probe returned 1000, 6111, 1000 on both maps. Each update decoded 128
procedures. Debug runner timings from starting decode to the probe check
were 1.31 / 1.39 s on minitest and 1.41 / 1.48 s on full test. These
exclude initial load and game initialization. There were no connections.

### Follow-up pressure runs

The nested input run completed all 12 station requests. The first empty-cache
compile took 97.79 s and 211.38 process CPU seconds, including overlapping
work. Preparation finished at 17.97 s, directive planning at 23.50 s and
the frontend at 40.04 s. The largest nested batch covered 1,558 inputs.
The second pressure run overlapped two cold worktrees, another developer
build and a fixture benchmark. The two initial requests took 130.65 and
130.75 s wall time. Three of 12 requests found a shared graph candidate.
All 12 output checks passed. Maximum admission delay was 230.61 s.
The concurrent fixture attempt timed out on its second request at 120 s.
This exposed two scheduling issues. Small projects with includes paid the
12 GB default, and a native image could never qualify as a retained build.

The updated compiler checks up to eight sibling files totaling at most
64 KiB to estimate a small project. A native request with matching retained
source configuration starts with a 6 GB estimate. Both rules are scheduling
hints. Neither rule authorizes semantic reuse. The 16-worktree rerun kept
the original 120 s per-request limit. There were 87 requests per operation
across production, minitest and full-map macros. These are small fixtures.
All 261 checks passed.

| Operation | Median wall | p95 wall | p95 admission | p95 compiler | Maximum wall |
|---|---:|---:|---:|---:|---:|
| Initial | 1.478 s | 25.948 s | 24.73 s | 2.60 s | 45.498 s |
| Edit | 0.636 s | 13.304 s | 12.94 s | 1.05 s | 23.522 s |
| Undo | 0.536 s | 3.061 s | 2.72 s | 0.39 s | 39.972 s |

Percentiles are independent. Edit requests encoded at most one procedure
page. All undo requests skipped procedure encoding. Archive linking succeeded
261 times, digest reuse 136 times. A shared graph candidate was available
93 times. The graph covers declarations. Each host still constructs its
own source occurrences, and lowering and linker work remain on the hot path.


### Matched compiler rerun, December 21

The compiler executable had SHA-256
`B2CD03E025F0E6255012AFB2E52B2000C733D3D4E654CE33BC8C172B958DA894`.
The station run used two linked Git worktrees, four workers per request
and six CPU load workers. Each checkout changed the actual is_hot return
value in code/tests/unit_tests/p2_food_behaviour.dm from 1000 to either
6111 or 6222, then reversed it. Both test macros were exercised, first
minitest and then the full map. Only the first admitted build started
with an empty daemon and empty persistent store.

That request took 101.23 s wall, including 100.79 s compiling and less
than 0.01 s in admission. The daemon used 211.59 process CPU seconds.
The first input scan lasted 18.93 s for 6,887 candidates, including 66.86
aggregate worker seconds reading and recording verified inputs. Directive
planning finished at 24.56 s, the frontend at 41.06 s and resources and
maps at 53.00 s. Lowering alone took 15.75 s. The five-second target
requires reducing work across all of these phases. Four fully available
workers would have only 20 CPU seconds in that time.

The fastest retained build linked at 4.18 s, reached the compilation
marker at 8.01 s and returned at 9.74 s. Its client finished at 9.81 s.
It reused all 137,943 ABI units. Even one changed procedure still incurs
image assembly, page fingerprinting, publication and input proof work.

Small fixture run matrixnative6, including overlapping station compilation
on the machine, 87 requests per operation across 1, 4, 8 and 16 checkouts
and three macro configurations. All 261 passed.

| Operation | Median wall | p95 wall | p95 admission | p95 compiler |
|---|---:|---:|---:|---:|
| Initial | 0.273 s | 2.957 s | 2.02 s | 1.76 s |
| Edit | 0.367 s | 77.311 s | 76.78 s | 4.34 s |
| Undo | 0.180 s | 58.692 s | 58.31 s | 0.84 s |

The large tail is dominated by memory admission. Timings are independent
percentiles. Archive linking succeeded for all 261 requests, 178 reused
digests and 46 reported a shared graph candidate.

Station run matrixnatstation8, wall seconds including admission, all 12
output checks passed. The two checkouts requested each pair concurrently.

| Map | Checkout | Initial | Edited | Reverted |
|---|---:|---:|---:|---:|
| Minitest | 0 | 178.69 | 9.81 | 61.37 |
| Minitest | 1 | 101.23 | 62.68 | 31.95 |
| Full | 0 | 154.92 | 10.11 | 59.80 |
| Full | 1 | 116.84 | 69.10 | 10.19 |

- [ ] Shared graph across worktrees. Matching resolved declarations can
  share a lease, but only one station request reported a graph candidate.
  Host source occurrences and downstream state still have separate costs.
- [x] Emit changed native procedure pages for body edits. Each edit changed
  just entry 1462 on minitest or 1463 on full, both procedure pages. The
  compiler encoded one page on each edit and zero on each undo. All four
  undos restored the entire original manifest. The compiler still constructs
  whole-image metadata and traverses unchanged linked bodies.
- [x] Reuse immutable archives during native publication. All 12 linked
  the archive. Only four could reuse its digest. Unstable identities and
  cross-volume publication still require fallback work.
- [ ] Cold compilation under five seconds. Empty-cache compile 100.79 s,
  median edited wall time 36.40 s, maximum admission wait 119.91 s.
- [ ] Connected live-world validation and default switch. The offline
  loader decoded original and edited bundles for both test maps. VM test
  coverage above excludes connected clients. Native output stays opt-in.


## Cross-checkout pressure and nested edits (matrixnatstation13)

Two concurrent linked Git worktrees used four compiler workers and six
background CPU workers. The first compile had an empty compiler cache.
The compiler and its daemon were isolated from the development server.
Wall seconds include admission. Other builds were active during this run.

| Map | Tree | Initial | Edit | Undo |
|---|---:|---:|---:|---:|
| Minitest | 0 | 175.15 | 52.61 | 103.23 |
| Minitest | 1 | 113.73 | 79.88 | 50.78 |
| Full | 0 | 109.79 | 291.78 | 56.41 |
| Full | 1 | 240.14 | 67.69 | 129.36 |

- [x] Pin the engine and resolved declaration graph across host eviction.
  Four requests found candidates. The second minitest checkout restored
  its tree in 0.140 s. Source occurrences and downstream artifacts still
  have per-host costs.
- [x] Cover the previous plan's transitive source files during revision.
  In run 12, 6,887 prepared sources missed the nested probe. After pressure
  the compiler silently returned an unchanged image. Run 13 detected both
  edits on both maps. Each changed exactly one procedure page (1462 or
  1463), and each undo restored the full baseline. All four offline
  station loads passed. All 12 builds linked the archive, six reused its digest.
- [x] After run 13, add an explicit program dependency on the ordered source
  roster. The query previously reported green despite 1,621 additions.
  All 21 query tests passed, including adding a dependency and then editing it.
- [ ] Five-second cold target. First request took 113.18 s inside the daemon
  with zero admission wait and 223 CPU-seconds. Input capture took 21.09 s,
  the frontend another 25.09 s, resources and maps 14.14 s, ABI 6.66 s,
  initialization 7.93 s and lowering 18.07 s. Linking, publication and
  remaining steps took 20.20 s. Median edit took 73.79 s including queue.
  The maximum admission wait was 232.36 s on an evicted full-map checkout.

## Production run and snapshot recovery (matrixnatprod14)

With the same worker counts and a fresh cache, a second benchmark varied the
voice preference default in two isolated copies of the real station source.
Set DMBC_STATION_MATRIX, DMBC_NATIVE_MATRIX and DMBC_PRODUCTION_MATRIX to 1
when running the compiler-variants target. Set DMBC_BENCH_DIR to a new
external directory on E: and NATIVE_COMPILER to the compiler under test.

| Tree | Initial | Edit | Undo | Edit compiler | Edit admission |
|---|---:|---:|---:|---:|---:|
| 0 | 96.96 | 118.99 | 45.83 | 45.22 | 73.69 |
| 1 | 163.44 | 57.92 | 167.31 | 10.40 | 47.45 |

- [x] Six production outputs verified. The two edits changed only procedure
  page 1204, and reverting restored the baseline. Three builds found a shared
  graph candidate. The first compile took 96.53 seconds excluding launch,
  186.58 CPU-seconds and 8.09 GB peak. Input scan took 19.13 seconds.
- [x] Boot a private RustyDream production host and exercise body replacement
  and undo with one loopback synthetic client. This uses guest mode with
  native gameplay replacements disabled. No public server participated.
- [x] Save a lobby containing 971,417 objects and two suspended fibers.
  Restore at tick 1625.25 in 4.03 seconds with 56,297,639 bytes of native
  state. The connected client received more data after each change. Server
  pauses were 2.58 and 1.79 milliseconds. This is procedure rollback, with
  snapshot restore tested separately at boot.
- [ ] Unconditional global default. Native selection is scoped to explicit
  built bundle directories. Direct typed emission, unconditional parity for
  unit-test worlds, and the cold-time target remain open.

Run the loopback check under the test_world slot with
`pwsh -NoProfile -File runtime/tools/test_native_station.ps1 -BundleDir <matrix directory>`.
It uses a new private root and leaves its diagnostic logs beside the bundles.

## Final two-map rerun (matrixnatstation15)

Same compiler executable as production run 14, SHA-256
`805F30E65D523EC99042E5217A6D9E0D8D85078C9B5F4D38F0652AFD6EF0A471`.
All 12 checks passed. Two different edits per map each changed one page.
All four reversions restored the original manifests. All four offline
decodes passed. Six requests identified shared graph candidates. The run
overlapped a private world validation and used six CPU load workers.

| Map | Tree | Initial | Edit | Undo | Edit compiler | Edit admission |
|---|---:|---:|---:|---:|---:|---:|
| Minitest | 0 | 123.94 | 88.81 | 49.86 | 57.41 | 31.20 |
| Minitest | 1 | 271.90 | 10.71 | 110.17 | 10.53 | 0 |
| Full | 0 | 114.04 | 10.71 | 72.50 | 10.64 | 0 |
| Full | 1 | 47.15 | 77.79 | 10.43 | 50.94 | 26.78 |

The first minitest compile was empty-cache, 123.06 s in the compiler,
227.73 CPU-seconds, 8.94 GB peak and zero admission wait. Full-map
requests shared this cache. Median edit wall time was 44.25 s. The
maximum admission wait was 212.48 s. Persistent host state still
determines whether an edit has to rebuild downstream tables.

The automatic bundle selection retest restored 973,218 objects and two
fibers at tick 1843.25 in 3.92 s. With the same client connected, the
edit paused scheduling for 2.27 ms and rollback paused it for 1.44 ms.
The test waits for exact restored counters before joining because a
listening socket may precede restoration.
