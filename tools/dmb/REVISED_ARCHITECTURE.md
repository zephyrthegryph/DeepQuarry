# Canonical incremental compiler: accepted architecture

This supersedes the output, persistence and rollout policies in ARCHITECTURE.md.
That document retains useful long-term syntax and semantic API designs; its
lineage allocator, in-place publication and custom pack/lease/GC design are deferred.

## Correctness gates come first

The reference is the same source snapshot, configuration and BYOND version.
Fewer failing game tests do not establish better compiler behavior. Gates record:

1. Test outcomes and per-test runtime identities, including failures in passing tests.
2. Procedure instruction differences with table references resolved to semantic names.
3. Actual commit replay: canonical incremental DMB **and** RSC bytes equal an
   independently compiled revision with isolated caches.
4. Accepted/rejected source and diagnostic differences against DreamMaker.
5. Identical bytes across repeat, restart and independent compiler processes.

An incomplete runtime capture cannot pass attribution parity. The frozen translated
run has millions of unlocated list errors; that does not establish the absence of
the native run's power_bridge error. Numeric-list operand parity has an offline
fixture. Source attribution and a matched runtime replay are separate requirements.

## Data and crate boundaries

| Crate | Responsibility |
| --- | --- |
| dm-syntax | Source spans, lexical and structural syntax, recovering diagnostics |
| dm-preprocess | Include and macro expansion, source origins, filesystem dependencies |
| dm-semantics | Canonical declaration paths, signatures, inheritance and resolution facts |
| dm-compiler | Salsa inputs/queries, structural front end and frozen lowering contexts |
| dm-codegen-byond | Symbolic instructions and the single binding-read recorder |
| dm-resources | Asset identity, payload loading and compact resource catalogs |
| dm-store | Bounded transactional records, checksums, conflict witnesses and batch access |
| dm-output | Pair validation, immutable generations and conventional-path installation |
| dm-analysis | Versioned JSON-lines facts with explicit coverage |
| dm-compiled | Persistent worktree sessions, discovery and build coordination |
| dm-compile | CLI, native/BYOND/shadow integration and analysis export |

Syntax and semantic structures remain usable without a running daemon. Salsa IDs,
absolute worktree paths and edit lineage are excluded from symbolic output identity.
Declaration occurrence and include order remain observable and must be preserved.

## Build flow

1. Validate configuration, target schema and source snapshot.
2. Update includes, preprocessing and content-addressed syntax chunks.
3. Derive the declaration skeleton before lowering bodies. Freeze the resolved
   context for each lowering job; workers cannot mutate tables.
4. Look up a symbolic memo by semantic body and invocation frame. Replay its
   recorded positive and negative binding facts against the current skeleton.
5. Reuse a matching memo, or lower while recording facts. The same fact witnesses
   become Salsa reads and portable cache dependencies. No second dependency walk
   approximates what lowering read.
6. Link in a fixed source order. A bounded worker window overlaps lowering without
   making table allocation depend on scheduling or worker count.
7. Materialize canonical DMB bytes. Assembly and encoding are measured separately;
   semantic cache hits do not hide the cost of building the complete binary.
8. Reuse the verified immutable archive when asset identity is unchanged. Compact
   catalogs carry resource IDs/names/content identities without asset payloads.
9. Validate freshness immediately before publishing a new generation. Install
   detached conventional DMB/RSC paths through a recovery journal.

Canonical assembly is the default. Explicit legacy patch experiments are excluded
from the integrated test path. Asset changes rebuild the canonical archive; append
layout depending on edit history cannot satisfy fresh-build byte equality.

## Persistence and concurrency

Git worktrees share the cache beneath the Git common directory; standalone
projects use `.dm-cache`. `DM_COMPILER_CACHE_ROOT` overrides **all** native cache
stages for isolated reference builds. Cache corruption or absence permits recompute.

Transactional metadata uses redb. Large DMB/RSC payloads remain immutable files,
addressed by SHA-256. Database access is batched at stage boundaries; a lowering
workers consume bounded requested-key cache views and keep bounded local overlays
and Salsa graphs. Bulk requested reads share one short database ownership window;
locks are released before decoding and compiler work. A missing or evicted record
is a cache miss, never evidence for a cache hit. Symbolic lowering no longer scans
its entire namespace. Source fallback can still make an addressed read after parsing;
procedure graph and output-fragment hits bypass it.

Separate compiler processes coordinate short database operations through an OS
lock. Pure artifact publication uses read witnesses and a conditional transaction;
conflicting bytes for the same dependency key are an error. Worktree source and
output publication stay independent. Six-worktree acceptance exercises requests,
edits, restart and fresh comparison under a sampled aggregate memory budget.

## Tooling and integration

`DQ_COMPILER=byond|native|shadow` selects the pipeline. Shadow keeps BYOND as the
producing compiler, records native differences and compares cached native bytes
against a separate fresh native process. A fallback names its reason and producing
compiler; it never counts as a passing native gate. Strict runs forbid fallback.
Only explicitly classified infrastructure failures permit automatic fallback.
Unclassified errors, unsupported semantics and source errors remain visible failures.

The JSON-lines export includes schema/input identity, declaration occurrences,
authored signatures, inheritance, source origins and diagnostics. Resolved references
require a verified producer and otherwise advertise unavailable coverage. Consumers
must inspect coverage instead of treating absent records as proof of no references.

Native target support starts with the verified 516.1687 schema. New BYOND builds
require schema/header/opcode fixtures and correctness gates before acceptance.

## Performance decisions

The structural-edit target is three seconds with the daemon on the real project.
It is an acceptance target, not a current measurement. Report new proc, new var,
changed default, body edit, unchanged run, restart and cold build independently,
alongside DreamMaker timings and memory. Full cached assembly measurement decides
whether incremental linking is justified. Macro history and lexical fanout are
measured before adding a complex propagation engine.


## Production migration checkpoint (2026-10-04)

The production path carries immutable source producers through the stages above.
Shared store primitives handle transactions, owned query-result dependencies,
publication stages, current-root handoff and reader pins. Schema-specific readers
remain responsible for validating their own semantic projections; a checksum,
matching count or edit-history hint does not independently license reuse.

Recent completed migration slices:

- Map inputs own their original text and mint ordered path/content identities once.
  Map output reuse appends only its saved range and installs map columns; it does
  not replace newly compiled procedures with an old DMB prefix.
- Procedure output projections demand the exact validated word extent from disk.
  A runtime producer attachment can retain the actual encoded code artifact under
  the same assignment key, avoiding a second artifact encoding on a valid warm hit.
- Recorded owner-qualified member facts compare actual inclusive owner-chain
  receipts. Separate global fallback and ambiguity facts retain their own checks.
  Private receiver admission checks the receiver's own alias mapping.
- Range capture selects intersecting list chunks; typed snapshot carry selects
  intersecting leaves. These indexes belong to the actual source producers.

The GJ checked batch replaces private field refresh's full source-roster walk
with the graph's existing complete recorded reader incidence, and carries exact
published preprocessor metadata using pinned source receipts. An expansion effect
hash alone does not cover every persisted metadata field and is not carry authority.

### Declaration payload composition

The GK checked batch splits owner envelopes into compact metadata and immutable
member pages. The input selector owns an immutable metadata head identified by its
actual payload SHA. That head owns the pages described by its member locators.
The reader retains the selector, metadata and page witnesses in a producer stage
before accepting their decoded contents. A locator by itself is not authority.

```text
current authored owner identity
  -> current scoped input selector
  -> immutable metadata head
       ordered member keys, header/output recipes, closed-prefetch observation
       -> immutable member pages
            -> demand and validate an individual operation recipe
```

Header and prefetch selection can inspect metadata without loading member bytes.
Replaying an operation demands its page, validates framing and recorded payload
bindings, and retains source ownership with any escaped bytes. Publishing an
owner carries unchanged pages by their exact saved witnesses and reconstructs
only affected bounded blocks. Duplicate authored keys retain their ordered
program representation while the page inventory stores each unique recipe once.

Required source-read failures use the common `dm-store::source_error` marker.
Optional publication and cache-capacity failures can derive current source;
corrupt or unavailable accepted source payloads must reach the output gate as
errors. The source workspace has a shared admission account for metadata,
transport, producer scratch and escaped payloads. Owner recipe caches and other
stages retain their local limits while bounded allocation accounts also acquire
the common process admission allowance.

Owner-operation transport uses the modern selector family only. A missing
selector derives the current source; it does not decode a legacy complete-owner
envelope. A session-owned context accumulates the complete current owner roster
and publishes a scoped generation head after all source windows succeed. Its
ownership pages retain exact immutable metadata roots and selector witnesses.
Metadata admission pressure keeps the preceding complete head instead of
publishing an incomplete generation.

### Session and emission ownership

The GO/GP/GQ checked batch removes worktree publication authority from the global
semantic artifact cache. `CanonicalSession` captures a `SemanticArtifactContext`
with its actual Store, fixed readers and scoped publisher. Restored and newly
composed declaration indexes retain that context; their source reads and current
root publication use it directly. Sharing a content cache does not let another
worker replace a session's publisher. Cross-store shard and frontier reuse is
rejected rather than rebound by a matching path or digest.

An owner retains its leased closed-prefetch facet with the accepted member source.
Optional cache eviction therefore does not discard that producer capability.
The facet proves the inherited program's supported families; it cannot override
newly derived operation plans. Header admission and facet reminting give current
derivation priority and use the exact plan fallback when that proof is unavailable.

Owner publication is explicit and fallible. Successful emission calls
`OwnerScope::finish`; a dropped unsuccessful or speculative scope only restores
the previous active owner. Deferred output completion also propagates publication
results. Required immutable source failures leave through the active request's
fatal result before initializer diagnostic collection. No process-wide sticky
declaration error can poison an unrelated worktree or a later daemon request.

Demanded member bytes are views of an immutable, leased page, rather than copies
of every row in that page. Escaped views retain both the page and its source stage.
The common allocation account atomically admits complete temporary frontiers;
reservations can transfer ownership to child allocations without charging them
twice. Independent reads do not hold a global admission lock across Store I/O.

### Limits and verification

Current migration batches receive bounded Cargo checks only. Runtime tests,
correctness comparisons and native iteration benchmarks have not been rerun;
Cargo check durations are not compiler iteration timings. Historical measurements
from earlier executables do not measure this implementation.

All native project builds use physical canonical assembly, payload-free
resource catalogs and bounded archive preparation. The daemon no longer has
an eager noncanonical project-build route; `legacy-history` is unsupported.
Explicit file-format inspection and materialization exports remain available.
They consume the current physical producer; obsolete bootstrap and global-proc
patch commands have been removed.

Persisted modern output parents adopt their typed and code payloads into the
parent's actual transactional Store before publication. Parent dependency edges
own the complete local payload closure. Exact unchanged local witnesses carry
without decoding the payload. Previous cache formats are no longer read or
upgraded. The current Store generation selects separate versioned databases;
existing old cache files are left untouched. Final output publication writes a
new deterministic generation.

Allocation accounts share process admission through `AdmissionBudget`. Bounded
reservations atomically acquire both aggregate and local allowance; release,
shrink and lease transfers update the same live account. The daemon observes
aggregate pressure at its cache-trimming boundary. `DM_RETAINED_MEMORY_MB`
configures the tracked admission allowance (1 GiB by default; zero disables it).
Mandatory accounting still tracks allocations without making previously infallible
allocation APIs fail; untracked heaps are not covered by this allowance.

Both the CLI and daemon also install a Windows Job Object process memory ceiling
before compiler work: 2 GiB by default, configured with `DM_MEMORY_LIMIT_MB`
(zero disables it). This is an operating-system hard limit. The non-Windows guard
currently has no operating-system enforcement; separate processes have separate
limits rather than one combined machine budget.

Relocation identity hashes logical ordered payloads and effects, excluding Store
paths and ownership locators. Adopting the same payload into a different parent
Store therefore preserves initializer, owner and named-field relocation proofs.
Escaped source handles retain the actual source lifetime capability; a path or
matching checksum alone never replaces the producer lease.

Session binding includes the actual canonical cache root as well as project and
configuration. Changing cache roots for the same project therefore resets the
session's producer authorities rather than retaining the previous Store.

This final ownership migration passed the coherent bounded Cargo check for the dm-compile CLI, dm-compiled production daemon, and iteration_bench example (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target). The final check exited 0 in 37.50 seconds; this is compilation evidence only.
Correctness gates and current performance measurements remain unrun.

### Removal of previous compiler and cache implementations

The linked-checkpoint compiler and its incremental session are deleted. Current
source-outline data lives in its own module. CLI bootstrap/global-procedure patch
commands, loose syntax/lowering cache files, old expansion JSON indexes, old
invocation template groups, historical owner schemas, and resident output
snapshot transport have been removed. Missing current artifacts derive from
current source through the canonical pipeline.

The transactional Store uses one current immutable-record representation and
explicit dependency ownership. Previous record-table readers, locator inventories,
and compatibility namespace protection are removed. Cache paths select a new
schema generation instead of upgrading existing databases. Current packed
locators retain their real implicit dependency edges under the new representation.

Current node kinds, bounded source derivation, BYOND binary version fields, and
file-format inspection are part of the active implementation. They are not
previous cache compatibility. This removal batch passed the bounded CLI, daemon, iteration_bench and
materialization_bench Cargo check (-j1, incremental disabled). Runtime
correctness, GC behavior and timings have not been measured.
