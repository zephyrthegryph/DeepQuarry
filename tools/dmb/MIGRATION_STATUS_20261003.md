# Incremental architecture migration

This records implemented production boundaries, not a performance or correctness
claim. The last coherent workspace check passed at `a7983fd9b3`. No Rust tests,
DM tests, DreamDaemon runs or new iteration benchmarks have run for these changes.

## Current migration boundary

Checked EU (`378ca6dbea`) adds exact width-tagged list row-version certificates
in physical validation, executed default list-read footprints, and actual
finalized source locator sharing. Checked EV (`a001523b23`) narrows named default
lookups to their recorded positive/negative probes, retains full list dependencies
for variable appends, and reuses immutable source-roster memory descriptions.
Cold owner descriptor loading pairs page metadata directly with read batches.
Both passed compilation checks; neither supplies new DeepQuarry timings.

Checked EW (`7f4d4de10a`) adds producer-maintained owner descriptor buckets,
source-certified declaration lookup caches, finalized current locator ownership
accounts, and per-shard disk-backed map composition receipts. Compilation passed
after a missing import repair. Checked EX (`0c4a275ad7`) adds captured
complete field-name producer directories, current proof-index byte bookkeeping,
exact equal source leaf skipping, and previous pinned summary-page ownership
reuse with recorded physical witnesses. Compilation passed after a sibling
visibility repair. Checked EY (`e5ac49e37f`) adds range-replayed named directories, generic
owned packed payload receipts, and selective dirty map-page publication. The
compile check passed after a MutexGuard coercion repair. Page shape affects
conservative physical cache admission, not ordered logical map contents.
Checked EZ (`9c927be6f3`) adds cold owner descriptor restoration, declaration-base
owned name directories, recorded procedure timeline/string observations, and
actual leaf key extents for selective publication. The first compilation check
passed. Checked FA (`500bf3be4f`) adds exact resolved semantic private scopes,
shared defining-list name components, direct complete map-root handoff, and
persisted native class/procedure/variable wire windows under actual
project/configuration output ownership. Its first compilation check passed.
Checked FB (`b1d79379da`) adds producer-owned reference validation certificates
with actual minimum table counts and exact list dependencies, narrow partial-header
ancestry validation, and ordered helper-window selection. Its first compilation
check passed. Checked FC (`c3b09fbaad`) migrates recorded timeline Salsa handles,
declaration kind facets, warm validation-proof carry, and persisted projected-code
rendering through the shared addressed-map ownership DAG. Its first compilation
check passed. Checked FD (`47cf21158e`) defers child graph preparation until
aggregate proof misses and shared-fact reader fanout until changes; it carries
member prefetch observations and exact string byte totals through producer
summaries. Its first compilation check passed. Checked FE (`46ef2f01d7`) adds bounded recorded range-read admission
across context changes and migrates native output directories to the shared
addressed map. Its first compilation check passed. Checked FF (`2dbddd01e6`)
adds current producer descriptor-span receipts, selective source witness extraction,
and shared immutable list backing accounting. Its first compilation check passed.
FG is migrating certificate sources to bounded owned columns, aggregating duplicate
declaration observations, and using existing range/address indexes for demanded
list segments and private scope membership. These changes remain unverified. Recorded read unions
remain optional at 2048 reads/128 KiB; unknown or oversized sources retain ordinary
child preparation. This is not a claim that every structural edit avoids it. Full cold declaration-name hydration,
changed dense shard collisions, mandatory physical placement and binary encoding,
and unknown/legacy conservative paths remain explicit work boundaries.

Checked EN (`f2f25a3e6c`) adds source-owned structural composition across
insertions, removals and reorderings, typed owner field facets, Field-only graph
reader selection, and actual declaration-default lookup recording. The coordinated
check passed after a borrow lifetime repair. Declaration admission still retains
its full incoming root until complete read/write source coverage is available.
Structural composition still scans compact placement metadata; this is not a
claim that structural compilation is fully incremental or faster.

Checked EO (`6fcddea5e5`) adds one bounded field-chain identity capability
shared by current and cold owner sources, with source-local charged memoization.
Private Field/FieldType witness admission includes exact local, hidden, native
and owner name overlays instead of demanding whole owner payloads for the chain.
Closed declaration default output recipes now consume recorded sites and named
probes; explicit same-ID literal writes remain named values, and unsupported
programs retain the full incoming gate. Source rosters share lazily charged
checkpoint child summaries. The compile check passed on the first attempt;
no runtime, determinism or performance claims follow from this check.

Checked EP (`b4ce7934ed`) changes private field scopes to exact resolved
fact values and removes whole-owner field hash caches. Complete recorded owner
footprints now support partial reference observation for output admission; a miss
reconstructs full input before derivation. Scalar/ancestry and protected physical
witnesses remain complete. Immutable source rosters share leased key/ordinal
indexes, avoiding generation-wide sequence index construction. Same-store map
composition adopts empty destination shards and skips identical shards, retaining
both source pins until the composed root owns its closure. Differing collision
shards still visit source entries. The coordinated compile check passed; no new
iteration timing or correctness evidence is available.

Checked EQ (`3051391be7`) adds source row licenses for protected list capture,
shared source key/proof publication lookups, pinned composed-map results keyed by
ordered producer receipts, and borrowed values in the common dependency replay
validator. Unchanged source pairs avoid the collision merge executor. The compile
check passed; changed collision shards, cold inventory reads and native/untracked
list digest fallback remain.

Checked ER (`e19965dd8e`) adds actual semantic-output facets in descriptor v6,
one bounded Merkle chain walker with charged shared suffix receipts, exact Member
read admission and runtime override digest row licenses. Region rosters now own
previous output data directly, replacing the duplicate flattened roster/proof set.
The compile check passed. Legacy semantic descriptors remain conservative; member
fact selection still visited the broad source inventory at this checkpoint.

Checked ES (`6f7ee43dab`) moves owner-qualified Member fact selection before
individual replay, reuses immutable source-roster capability summaries, and adds
one immediate list-source equality API for exact fresh-ID copy proofs. Unknown
sources retain the complete prior path. The coordinated compile check passed.

Checked ET (`a75241d20d`) reuses opaque typed row-window certificates for
class/procedure/variable validation, retaining exact list dependencies and bounds.
Output completion and contiguous physical regions now come from actual finalized
producer hooks; licensed declaration receipts reuse scalar and ancestry roots.
The coordinated compile check passed. Unknown producer windows and declarations
still take their original full paths.

The next slice is saved for coordinated checking: list dependency row-version
certificates, sharing exact original source locator allocations after finalization,
and actual default-operation read-site refinement. Narrow resident lists retain
encoder validation. No timing or runtime evidence exists for this pending slice.

Checked EI (`c10be82cf4`) separates semantic private invocation receipts from
physical static variable IDs and authored procedure ordinals. Exact changed
private and generated initializer reader keys now feed the source fact frontier,
which unions named producer partitions with their recorded private dependencies.
The coordinated Cargo check passed; its duration is not a compiler benchmark.

Checked EJ (`84343b176b`) adds charged shared inheritance guard/ancestry DAGs,
per-fact namespace partition receipts with versioned private-witness admission,
and mutation-revoked scalar metadata reference windows on the existing validation
cache. The coordinated Cargo check passed. Partition receipts can conservatively
miss reuse when physical IDs shift; ancestry validation still traverses current
proofs and class observations remain broad.

Checked EK (`9a4a1a2ec8`) migrates static-variable and dynamic-static-scope maps
onto the existing addressed producer with owned cold transport, adds exact
role-specific list grammar/reference proofs on the existing validator cache,
and carries unchanged pinned composition trees by complete compact-roster proof.
Current roster hashing and nonempty static map merging still traverse inventories.

Checked EL (`c61eda3e3a`) adds causal finalized-locator source receipts: complete
compatible regions carry their owned tree without whole-roster hashing, while
exact changed paths use the existing tree replacement operation. Scalar reference
windows now retain branch-specific row range licenses, so internal append preserves
unchanged prefixes. Request-local inheritance memo and batched unchanged map shard
ownership transfer are also checked. One Arc roster type repair preceded success.

Checked EM (`3cf423af8b`) shares exact validation across bounded immutable owner
admission, preserves addressed partitions when an identical value is inserted,
and compares cached producer shard proofs even when overlays are present. Named
frontier failures conservatively select the complete affected namespace rather
than pretending it has no changes. One lifetime annotation repair preceded success.

In progress: source-owned structural composition splices, precise declaration
read recording, and an owner-source frontier replacing whole owner-index changes.
These next prototypes are not yet jointly checked. Conservative legacy fallbacks and full traversals still
exist; complete migration and measured speed improvements are not claimed.

## Latest checked slice and next work

Checked EA (`700e369bf4`) completes generated initializer reader receipts and
source-window/manifest lease handoff. Versioned new source windows own their
bodies before eligibility; eager frozen values retain leases if publication
fails, and current/cold manifest readers pin the parent before fragment demand.
Cold Count v3 restores resolved facets and demands only touched Count partitions.
The next migration boundary is cold contribution admission: exact positive and
negative named read receipts must license reuse and restore dependency incidence.
Cold string hydration and compact snapshot composition remain under migration.

Checked EB (`99da722994`, repair `133d9b93c2`) adds complete tracked
contribution readset receipts (including negative lookup routes), staged snapshot
fragment ownership, and a pinned string table with fallible leased demand and
streaming binary encoding. Required compiler binding consumers propagate storage
errors; borrowed compatibility rejects addressed prefixes explicitly. Resource
literal cache admission uses common bounded encoding/decoding and preserves
failed publication windows within its existing budget. New optional syntax
selector families retire only exact successful writer-owned closures; legacy
families stay protected. Historical distinct snapshot scope aliases remain
protected; this is not complete history retirement.

Checked EC (`366a33303b`) replaces cold literal-index reconstruction and map
interner inventories with the actual string producer's shared lookup view.
Membership candidates are indexed by byte SHA, collision-checked against leased
bytes and filtered against the caller's physical-ID policy on each demand.
Snapshot recipes capture exact physical extent and ordered byte identity, and
compiler/map consumers share that producer instead of rebuilding private indexes.
Required lookup/storage errors propagate. The workspace compile check passed;
this does not establish runtime correctness or faster iteration.

Checked ED (`b3d74ac1ee`) balances both lookup and physical string append
frontiers as immutable binary-carry trees. Counts, ordering and physical IDs stay
exact; lookup and row caches retain their fixed budgets. Snapshot ownership uses
one project/configuration scope, with collectible optional input selectors and
pinned immutable reader roots; legacy scope families remain protected.

Member finalization now persists exact input-to-ordinal recipes, uses consumed
procedure-path fields for hot guards, and skips publication for an unchanged
accepted result set. Authored paths are borrowed; only demanded builtin/helper
paths read physical rows. Its compact class/member inventory still traverses.
New declaration-base transport streams bounded compressed chunks and restores
addressed strings under one owned head, rather than rebuilding the string index
or buffering the full raw envelope. Metadata maps still decode eagerly.
Prepared layout pages compose accepted unchanged roots without serialization;
the shared scope publisher also avoids rewriting an already selected exact root.

The next slice migrates protected foreign prepared-input bridges to explicit
bounded ownership handoff across source and project stores. This cannot promise
atomic availability across stores: retired optional historical inputs must fall
back to fresh preparation. Compact metadata still re-encodes in some paths;
member hot guards conservatively cover the string prefix. No new iteration
timings or runtime correctness results are available.


Checked DZ (`0eef63027d`) adds explicit terminal-class proof, authenticated
argument-helper parent relations, and borrowed staged initializer publication.

Checked DY (`9ebad116f8`) uses the common partitioned persistent map for oracle
proofs/counts. Only changed partitions encode payload pages; unchanged descriptors
compose the bounded index. New pages stay staged until the pinned parent owns them.
Existing authenticated contribution closures remain immutable under semantic reuse;
historical broad source-root retention is conservative. Common bounded encoding
is used by oracle pages, owner envelopes and procedure projection metadata.

Field-reader selection has pinned owner/ancestor topology receipts. Unknown,
legacy or ambiguous terminal metadata forces full validation. Explicit terminal
proof comes from the actual class row. Argument and initializer helpers now have
authenticated producer relations; legacy/unknown relations remain conservative.

Checked DX (`dfc2cd64c6`) filters private readers through authenticated keyed
frame/static receipts and updates persistent oracle working state from recorded
candidate/removal frontiers. Checked DW (`3180fc7515`) added absent-ancestor consumer
edges and compact member finalization. Member-list scans, compact snapshot directory
encoding and cold string hydration remain. There are no new iteration timings or
runtime correctness results for these checkpoints.

## Implemented boundaries

* Preprocessing consumes tracked source leaves through the existing expansion
  dependency recorder. Durable ordered block results separate authenticated
  metadata admission from bounded text hydration. Macro environments share
  immutable structure; block observations include positive and negative names.
* Accepted source delta/removal and sparse alias frontiers update named binding
  inputs without an all-summary stamp scan on ordinary generations. Compact
  authenticated authored source receipts drive invocation and global procedure-ID
  planning; lazy structural resolution does not hydrate unused overlay inventories.
* Owner summaries and declaration roots are addressed through the common query
  store. Named owner bindings have demand-created Salsa cells and explicit
  absence. Persistent oracle maps and field-type handles avoid eager full-owner
  payload hydration and map copying.
* Procedure graph publication preserves live Salsa inputs and exact reverse
  edges. Payload eviction does not reset semantic validity. Disk certificates
  retain exact dependency restoration paths.
* Authored header and descriptor results have bounded addressed readers. Parsed
  chunks own their item inventories. Linking reads physical assignments through
  tracked named domains, conditional static/global fallback and only the owned
  allocation bases actually used by a recipe.
* Physical observations retain the semantic recipe identity independently of
  artifact lookup addresses. An unchanged tracked projection can reuse its
  authenticated output witness without reconstructing every operand vector.
* Immutable table prefix provenance licenses append-only reuse. Existing-row
  mutation revokes that authority. Runtime provenance tokens are excluded from
  semantic identity and serialized output.
* Per-row producer provenance and indexed owner input handles cover class and
  parent reads. Sparse helper inventories drive preparation and range boundaries;
  procedure headers are demanded after candidate validity and fragment presence.
* Output composition maintains address indexes at restore, append and publication
  boundaries. Duplicate address buckets preserve the original lookup order.
  Object descriptors, observed witnesses and index storage are memory-accounted.
* Durable preprocessing separates immutable semantic effect/text pages from the
  source and macro license envelope. Text page identity is independent of writer
  segment boundaries. Worktree-relative family and FILE_DIR identities rebase
  through the current project while external paths retain their own identity.
* Fresh and replayed in-memory include readsets compose immutable recorder nodes.
  Recursive tracked queries consume shared child handles and source leaves;
  ancestors do not copy each transitive source closure. Disposable parsed
  programs have a separate bounded database from authoritative dependencies.
* Persisted include readsets use the common query store as a composed tree.
  Topological publication and bounded breadth-first reads batch nodes and retain
  their ownership edges; descriptors are exposed only after publication succeeds.
* Owner directories publish changed buckets and reuse unchanged addressed pages.
  Current readers share the accepted producer directory rather than immediately
  reopening every page. Root identity uses the existing binding query database.
* Procedure and initializer dependency admission follows requested composition
  windows. Current positive and negative observations are established before
  probing reusable candidates; unrelated procedures are not restored eagerly.
* Immutable output witnesses share their operand vectors. Mutable code and typed
  page stores expose live allocation accounts, including mutation reservations.
  The generic retained registry supports incremental ownership registration.
* Output preparation registers and retires retained ownership at each producer
  mutation. Ordinary cache-hit budget checks read live accounts and registry
  totals without traversing prepared payloads. Append provenance uses compressed
  runs with a shared serial issuer that distinguishes independent clone branches.
* Warm include and ordered-block parents consume tracked child effect results.
  Green children avoid execution; dirty children run the existing executor under
  their recorded entry transitions. Equal effects refresh terminal source proofs
  without replaying the parent. Result slots cannot alias other occurrences.
* Cold unit/block envelopes now retain addressed child recipes, transitions and
  source receipts. Restored occurrence slots are recreated locally; their closure
  is checked against the authenticated stored input before current child demand.
* Declaration sealing consumes producer mutation journals and reverse incidence
  to invalidate affected owner receipts. Accepted owners use the sealed roster;
  native and pressure-excluded owners keep the exact fallback. Compact incidence
  storage and shared parent handles retain the existing frontier budget.
* Composition nodes record their named child edges and checkpoints own the roots.
  Lazy composition and binding readers hold transactional root pins. Scoped
  binding producer aliases keep distinct worktree/configuration ownership.
* A common producer stage atomically owns new and snapshot-admitted packed rows.
  Bounded ownership buckets protect up to 8,192 rows through publication. Complete
  output roots acquire pins before stages release their edges. Explicit eligible
  nodes retain immutable byte/child-edge receipts until actual safe deletion.

## Migration still in progress

* Selective macro licenses now compose direct parent observations and current
  child observations through recorded preceding writes. Unsupported/overbudget
  observations retain the conservative full-scope fallback.
* Durable ordered transition trees now probe green structural subtrees before
  descendant execution. Cold leaf hydration still needs streaming so disk-backed
  expanded text does not consume the metadata admission budget.
* Automatic bounded eligible-node inventory collection is wired into cache
  maintenance. Legacy roots without complete ownership remain protected;
  crash-leaked reader/stage roots are deliberately not reclaimed by timeouts.
* Actual real-project owner-frontier admission coverage remains unmeasured.

Dense canonical table allocation and complete DMB generation publication remain
observable ordered work. A claim of fully minimal recomputation requires later
measurement and independent fresh-build comparisons; compilation alone cannot
establish it.

## Current migration checkpoint

* The common query store supports publication under a transactional producer
  stage. Persisted preprocessing readset nodes use it across topological batches.
* Child recipe pages hand off readset ownership only after Applied publication;
  exact node witnesses then authorize retirement. Readset readers pin the root
  before bounded descendant hydration. Pending lease metadata is bounded.
* Ordered preprocessing and top-level syntax source partitions use content
  anchors. Current source positions remain sidecars; explicit __LINE__ observation
  guards shifted replay, and only owner-file provenance is relocated.
* Authored header selectors carry compact producer row facts. Restoring their
  owner/declaration roster does not load full header payloads; actual header
  demands validate the payload against those facts. Combined retained stage
  budget remains32MiB; metadata and payload share it.
* Finite owner payload leaves receive eligibility only from actual successful
  serialization or authenticated canonical restoration, after their owner page
  owns them. Legacy unproved roots remain protected.

## Active next slices

* Typed canonical producer recipes replace descendant text hashing in parent
  identities and output effect receipts. Mixed addressed-piece publication now
  preserves whole same-store source pieces without reading them. Scoped block
  directories hand off ownership to the transition writer transactionally.
* Compact procedure artifact lifetime metadata and chunked oversized prepared
  payload publication are checked within fixed budgets. Compact portable
  descriptors let licensed link reuse avoid full portable/physical payload
  reads. Immutable physical range writer/reader ownership is checked; legacy
  physical aliases are read-only compatibility data. New portable descriptors
  own immutable source and physical locators directly; current scoped markers
  replace new semantic alias writes. Emitted-sidecar carry requires the exact
  retained row or the authenticated immutable read key. These changes are checked.
* Compact owner allocation facts, sparse initializer reference facts, and
  operation-key facets are checked. Authored procedure rosters use binary
  declaration identities and lazy descriptor expansion. Sparse typed row
  projections for variable/class constant discovery, procedure name discovery,
  and optional facet retirement are checked. Source typed pages remain under
  the explicitly conservative protected retention policy.
  Normalized skeleton and alias projections, semantic declaration atoms,
  sparse annotations and borrowed serialization are checked.
  Dense output IDs still require deterministic ordered allocation.
* Typed table identity caches invalidate only intersecting windows for a row
  edit and preserve unchanged append prefixes. Exact green physical windows
  reuse prior fingerprints. Legacy parser metadata is demand-created and shared
  across workers. All three boundaries are checked.
* Ordinary preprocessing cache publication uses scoped paged index ownership.
  Its accepted root owns per-file variant directories and their unit closures;
  worker stages hand off each file pin immediately, preventing per-file reader
  pin accumulation. Unchanged index pages transfer in one bounded witnessed
  batch. Source/macro inputs, recipes, output chunks, and selectors are staged
  before their accepted owner roots. Cold readers hold the accepted index pin.
  The old file index is a read-only fallback; new writers no longer publish it.
  Ordinary include producers and cache replay use the same mixed addressed
  output pieces as ordered blocks. Cold unit readers restore metadata and
  piece locators with the accepted index pin; text hydration is demand-only.
  Exact newly produced piece eligibility avoids retiring reused legacy nodes.
  Cross-store typed/code ownership remains separate lifecycle work, not
  completed retirement support.

Checked at `7d8dd9a128`:

* Exact source-producer receipts admit green cached includes before decoded
  source text is requested; unknown sources retain the existing input path.
* Source-produced operation member ordinals replace repeated eligible/header
  classification in declaration consumers. Unsupported families retain exact
  source derivation.
* Generic typed list facets describe declaration ID/ordinal and initial-value
  ID/word-offset structure under a full raw or projected artifact identity.
  Optional facets own real immutable base-object bridge roots in the same store;
  current owner paths and referenced variable/value rows remain consumer reads.
* Compact output-directory locators restore without full witness decoding.
  Demanded witnesses authenticate exact payload and cross-check compact facts.

Checked at `2afec12d59` (main slice `4e90496690`):

* Existing retained parsed-program source handles and certified transition
  subtree jumps remove repeated green decoded-source and leaf traversal work.
* All five supported incoming class-list semantic families consume producer
  roots guarded by current binding/list/class/resource reads; unchanged raw
  list words alone never license referenced semantics.
* DMB string payloads share immutable byte allocations across snapshots. Actual
  byte mutations copy on write; serialized payloads retain their representation.
  Whole metadata vector copies still exist; interner key sharing is the next slice.
* Current output publication carries authenticated witness locators and encodes
  only newly produced witness payloads; this work is under coordinated review.

Checked at `41388cb6e3`:

* Semantic incoming-list receipts use exact consumed variable/procedure row
  guards; unrelated row replacements stop invalidating the entire binding prefix.
* Persistent literal lookup keys and output strings retain the same shared bytes.
  Tree updates copy only the AVL search path, and byte serialization stays stable.
  Key reservations remain conservative and can count shared payloads twice.
* Composition publication uses nested payload-to-leaf producer handoffs so the
  retained stage contains the subtree frontier, rather than every world payload.
* Preprocessing index composition consumes the actual changed-path frontier to
  reuse unchanged ordered index-page receipts without re-encoding their rows.

Checked at `8e45ac20e9`:

* Exact consumed string-value licenses replace global string-prefix invalidation
  in incoming semantic receipts, including ancestor path bytes.
* The compatibility Patch request now publishes an immutable generation and
  installs detached conventional paths. Old/new full-pair buffering and in-place
  compiler writes are removed. Unchanged conventional archives stay in place;
  explicit output pairs must share one directory. Library patch utilities remain
  for historical format tooling, outside normal compiler output requests.
* Output producer finalization releases full completed witnesses into bounded
  immutable leaf storage; current-generation state retains compact locators.
  Full observed-witness demand remains where current authority is not proved.

The checked checkpoint includes authenticated per-piece layout handoff, generic
query/file source backing, lazy initializer payload demand, scoped semantic
frontier publication, and durable transition publication and probing,
batched source ownership admission, scoped owner snapshots, semantic member
ordinals, and the shared memory accounting foundation. It does not establish
real-project admission coverage, runtime parity, or measured iteration speed.

No tests, native executable rebuild or iteration benchmarks have run for this
checkpoint. These are compiled interfaces, not measured speedup or parity proof.

Checked at `889cc28afe`:

* Canonical builds targeting a new output directory prepare an addressed archive
  before accepting a bytecode cache hit, rather than loading the full historical
  RSC blob. Failed authenticated archive publication propagates its error instead
  of silently hydrating a historical full pair.
* Inherited list copies retain the exact immutable source descriptor and issue
  fresh row provenance; equivalent authenticated list identities avoid duplicate
  payload decoding. Different representations retain exact comparison fallback.

* Addressed projection descriptors now include the exact producer tracked-role
  license. Exact-placement carry compares current roles, including authored
  procedure ID mappings, before forwarding a compact witness locator. Legacy
  descriptors and relocated output retain full-witness demand.
* Prepared input manifests retain authenticated preprocessing query descriptors
  instead of copying their whole payloads into a second CAS. Cold readers pin
  and authenticate source-store ownership roots before lazy demand. These
  cross-store bridge roots remain conservatively protected; complete cross-store
  retirement is not implemented. Unknown providers use the existing CAS path.

Checked at `ec32722cb8`:

* New structural syntax shards use bounded binary query results and one
  transactional selector with exact child ownership. Readers pin the selector
  before authenticating and restoring pieces. Loose JSON shards are read-only
  compatibility inputs; their separate checksum/temporary-file writer is gone.
  Selectors remain conservative optional cache roots; no automatic retirement
  or measured cold-build speedup is claimed.
* Prepared manifest v8 positional compatibility is preserved by appending the
  new query segment field, rather than inserting it before existing fields.

The checked DU slice includes:

* Syntax publication has moved out of parse workers and Salsa queries into the
  existing ordered coordinator. Piece writes, selectors and eligibility handoffs
  use bounded windows, with no full AST cloning for serialization.
* Shared immutable string values mint a lazy content SHA, revoked before any COW
  mutation. Ordered snapshots reuse addressed string blocks through batched
  selector reads and nested ownership pages; unchanged bytes are not serialized.
  Compact literal lookup recipes retain physical IDs and rebuild shared keys.
  Cold table hydration remains eager; metadata inventories still walk all rows.
* Coarse subtree replay uses the same per-child tracked-role license at virtual
  entry cursors before mutation, with bounded current authored-procedure overlays.
  Unsupported evolving owner-list reads retain full-witness demand.
* Prepared input snapshots compose addressed local line/UTF8 layout results,
  reusing accepted producer descriptors. Same-store scoped metadata roots own
  bounded directory pages; cold restore pins the accepted root before demand.
  Large/unsupported layouts retain the old inline path. Compact page metadata
  still re-encodes per generation; full metadata delta composition is unfinished.

These changes passed the coordinated compile check. No executable, iteration
benchmark, Rust test, DM test or DreamDaemon run has been performed.

Checked DV slice (`ec32722cb8`):

* Named binding inputs consume the summary producer's changed-root/removal
  frontier plus sparse accepted alias changes. Full input admission remains for
  initial/reset state; failed updates preserve a correct retry frontier.
* Production lazy declaration readers skip the unused global invocation overlay
  inventory. Legacy eager transitions still request it when needed.
* Invocation plans and global procedure ID construction consume the same compact
  authored-source receipts, avoiding repeated full header hydration and parsing.
  Existing procedures use the produced name-column facet; source order, sentinel
  handling and physical ID assignments are preserved.

Remaining audited broad work includes compact owner roster/proof composition,
private-fact reader refresh, compact snapshot directory re-encoding, eager cold
string hydration, and member-list scans. The pending slice narrows some of these;
it does not eliminate all global work. No new iteration timings are available.

## EE checked / following migration in progress

EE (`6cb429127c`) compiles the shared, bounded, disk-backed addressed map
producer and lazy class-path consumers. Complete shard directories establish
negative lookup authority; readers pin the root before demand. Declaration and
skeleton transports own the map root, then switch their accepted resident maps
to that producer. Physical class assignment publication consumes the producer
directly rather than materializing a second complete class inventory.

Prepared source transfer v2 retains source-store directory pins across local
publication and retires only its witnessed current-scope transfer directories
after acceptance. Legacy bridges remain protected. Cross-store publication is
not an atomic transaction; an unavailable optional historical receipt falls
back to actual source preparation. Physical pending rosters use the actual
invocation order and locally anchored pages, but still traverse compact rows.

The next unverified slice restricts physical observation refresh to changed
authenticated map shards; unsupported comparisons conservatively refresh all
existing demands. Globals, global types and proc-path membership are currently
being migrated to the same producer. These changes have no new runtime,
correctness or iteration-speed measurements. Broad metadata traversal and
remaining eager consumers are still migration work, not completed incrementalism.

EF (`d7934af4ca`, repair `7f8da11e39`) compiles the globals/global-types
and procedure-path membership migration. Shared lowering consumes fallible
producer-backed named observations, with generated semantic aliases merged
before attachment. Cold skeleton transport owns those exact producer roots
and restores the adapter before demand. Declaration deltas compare actual
observed values; initializer membership retains a producer handle rather than
copying its complete name inventory. Physical class/global observations refresh
only demanded names in changed authenticated shards when available.

EF still has explicit conservative whole traversals for the once-stage
initializer assignment proof, changed-range reverse-ID naming and legacy
complete binding/output symbol captures. Global procedure ID production is
not migrated in EF and still visits the procedure-name projection. The next
slice implements its producer index and structural deletion support in the
common addressed map. No new timing or runtime evidence is available.

EG (`fadf18d08a`) compiles the actual physical procedure-name producer,
combined planned ProcedureIds map and cold semantic procedure adapter. The
physical prefix owns its distinct current highest-ID index; planned authored
IDs never authenticate a physical prefix. Body-only journal changes preserve
name results. Unknown legacy producers derive bounded complete indexes; highest
name replacement still scans the affected name projection in EG.

Common map removals now authenticate prior values and publish retractions.
Per-shard producer proofs include exact current overlays and authenticated
base descriptors, avoiding the initializer stage's full assignment inventory
copy. Invocation ordinal lookups reuse the authenticated sorted producer
directory. These are compile-checked changes, with no new performance or
runtime evidence. Next work replaces replacement scans with occurrence indexes,
adds live decoded-cache leases and source-frontier fact selection.

EH (`3dc16052fa`) compiles exact procedure-name occurrence memberships,
removing the admitted producer's highest-name replacement scan. Both maps are
owned by the physical snapshot parent. Duplicate string IDs with equal bytes
can preserve memberships. Legacy highest-only snapshots derive memberships
once before mutation. Generic addressed-map decoded allocations have live
accounts and leases that survive eviction; the earlier fixed cache precharge
is removed. Fact selection can visit affected source partitions, but EH
conservatively widens on changed private/generated frame rosters. The next
slice removes physical static IDs from semantic receipts and unions actual
changed private-reader dependencies with namespace candidates. No runtime or
iteration benchmarks have been run.

## FH implemented and compile checked

Cold declaration source shards are being split into complete ordered owner rosters
and addressed owner-plan rows. Changed-owner composition and authored-plan windows
will demand only their source rows; legacy shards retain explicit fallback. This
removes the current cold path that hydrates every full shard and rebuilds the full
plan index before selecting changed owners. Source errors must propagate through
compilation and analysis rather than becoming missing declarations.

Output snapshots now retain their bounded producer identity memo with mutation-safe
copy-on-write invalidation and live shared accounting. Certificate selector loading
is being migrated through the actual QueryResults HEAD descriptor so range readers
can reach newly stored column chunks. These are implementation changes, not new
DeepQuarry speed measurements; no runtime, Rust tests, or benchmarks have run.

Additional FH work now saved: cold certificate restoration selects requested header,
fact and value columns instead of hydrating the entire v2 page. Successful v2
publication tallies the equivalent original page encoding directly from row chunks,
without allocating a full legacy page merely to enforce its existing 8 MiB cap.
The legacy codec remains the explicit compatibility fallback. Immutable sparse
code projections carry their exact canonical hash in a fixed producer receipt,
so repeated validation no longer walks every relocation site.

Required semantic reads are gathered outside the Salsa arena lock; failed reads
cannot install absence observations or validated default candidates. The analysis
trait and JSON-lines snapshot construction now return source errors explicitly.
These additions are pending the same bounded workspace compilation check.

FH coherent compilation check passed on 2026-10-04: dm-compile binary and iteration_bench example, Cargo check -j1 with the existing shared target and sccache. The first check rejected three staging API names; the exact begin_producer_stage repairs passed on retry in 18.42 seconds (18.573 seconds elapsed), exit 0. Log: tools/dmb/target/fh-check-retry.log. This checks compilation only; no tests, benchmark, or native executable rebuild ran. The FH source changes described above are now compiled; cold owner-plan demand remains bounded and required source errors propagate.

## FI implemented and compile checked

Changed-shard publication is being migrated to carry exact prior source-owned
plan descriptors without serializing their unchanged payloads. Certificate column
transport now reads four demanded chunks per snapshot through verified shared
records, avoiding the shared-to-owned payload copy; the temporary verification
conversion and live batch stay within the existing limits. Repeated default
validation uses exact model-generation and input-arena receipts, still invoking
Salsa validation and invalidating on any arena input change or reset. Snapshot
publication refreshes its retained-memory inventory once after all addressed
handoffs, rather than scanning eager invocation metadata three times.

These are source migrations pending compilation, not performance measurements.

FI coherent compilation passed on 2026-10-04: Cargo check -j1 for dm-compile binary and iteration_bench example using the existing shared target and sccache, 16.23 seconds (16.429 seconds elapsed), exit 0. Log: tools/dmb/target/fi-check.log. Grouped certificate column reads use shared verified Store payloads; the live batch and one maximum-column conversion scratch stay within existing admission budgets. Source owner-plan carry, candidate epoch receipts and final snapshot accounting consolidation compile together. No tests, benchmarks or native executable rebuild ran.

## FJ implemented and compile checked

ProducerStage membership is append-stable: only the last/new membership groups
are published, and already-owned retains still check current witnesses without
rewriting ownership groups. Eligibility uses the shared checksum/witness path
with its existing legacy per-row bound, without reading packed member payloads.
Packed owned reads obtain payloads and exact locator witnesses in one snapshot,
then perform transactional retention before minting ownership receipts.

Changed-shard publication reuses bounded old compact roster windows and builds
its source routing once. Adaptive reads stream bounded batches rather than
concatenating pressure splits. The 32 MiB account bounds leased plan/transport
working sets; complete immutable source-index metadata is reported separately.
Optional carry pressure serializes actual current plans. Single large changed
shards and legacy full-shard fallback remain explicit derivation boundaries.

Addressed list snapshots are being implemented: persistent source-owned chunks,
fallible lazy handle demand, exact count/width/word totals, and snapshot-parent
ownership handoff. Compiler parents retain the new list root. Native emission
accepts optional producer word totals for capacity estimates and checks each
actual row count/bytes while writing, avoiding source-wide sizing prepasses.
No new runtime timings, tests, or benchmarks are available for this batch.

FJ coherent compilation passed on 2026-10-04: Cargo check -j1 for dm-compile binary and iteration_bench example, existing shared target and sccache, 22.21 seconds (22.412 seconds elapsed), exit 0. Log: tools/dmb/target/fj-check-retry2.log. Earlier checks found one iterator lifetime bound and the missing actual list-root accessor; exact repairs are included. Common stages now publish append-stable ownership groups and validate eligibility with bounded current witnesses; packed owned receipts use one immutable read snapshot plus transactional retain. Lazy list transport and source-local owner-plan carry compile together. No tests, benchmarks or native executable rebuild ran.

## FK in progress (not yet checked)

Changed source publication derives and releases bounded owner-plan batches instead
of collecting a complete changed-file plan vector. Modern storage and admission
errors propagate; the no-store legacy path remains explicit. Unchanged list
directory pages carry their authenticated roots; partial pages retain chunk roots
in batches while source pins remain live. Common producer eligibility is being
narrowed to exact actual applied writer members, retaining current HEAD checks.

This batch is pending coordinated compilation. No new iteration timing or
runtime correctness evidence is available. Compact source roster and placement
walks, oversized or legacy conservative paths, and sequential new DMB emission
remain explicit boundaries.

FK coherent compilation passed on 2026-10-04: Cargo check -j1 for dm-compile binary and iteration_bench example, existing shared target and sccache, 17.55 seconds (18.607 seconds elapsed), exit 0. Log: tools/dmb/target/fk-check.log. Source list page carry, streamed AST owner derivation and exact actual-writer eligibility frontier compile together. Eligibility now visits only actual Applied member writes and checks their exact current HEAD digest; retained old members preserve their lifecycle policy. Fixed stage ownership and metadata bounds remain unchanged. No tests, benchmarks or native executable rebuild ran.

## FL in progress (not yet checked)

List restoration is being migrated to authenticated source page ranges: compact
head summaries establish ordered extents, and only a demanded or edited page
loads its chunk metadata. Warm owner-route composition is being changed to use
exact source-occurrence deltas, preserving duplicate include order and retaining
full traversal for cold, legacy and reordered inputs. Addressed-map publication
is adopting the common actual-writer frontier after its exact parent handoff,
removing a cloned stage membership inventory and repeated locator payload reads.

These are implementation targets pending compilation. No speed or correctness
claim follows from them. Cold owner-route reconstruction remains a separate
known migration boundary until its source-owned route facet is persisted.

FL coherent compilation passed on 2026-10-04: Cargo check -j1 for dm-compile binary and iteration_bench example, existing shared target and sccache, 21.78 seconds (21.957 seconds elapsed), exit 0. Log: tools/dmb/target/fl-check.log. Head-only lazy list page sources, warm exact owner-occurrence routing and common AddressedMap writer-frontier eligibility compile together. Unchanged complete list pages remain pinned through producer handoff; required demand still verifies current immutable metadata. No tests, benchmarks or native executable rebuild ran.

## FM in progress (not yet checked)

Cold owner routes are being persisted as source-owned facets of the accepted
frontier, with required route reads rebound to exact current source occurrences.
Typed physical table snapshots are being migrated to generic bounded source
directories instead of eager full page-slice inventories. Compiler snapshot
parents now consume one aggregate ownership-key API, including future typed
directory roots in the same source-stage handoff.

Scoped root publication reuses an existing live pin only after observing the
current alias and matching its complete source witness in the same Store.
Publication ordering and required alias reads remain unchanged. These changes
passed the coordinated Cargo check for the dm-compile binary and iteration_bench example (single job): 30.25 s Cargo time, 30.432 s elapsed, exit 0; log tools/dmb/target/fm-check.log. No tests, native executable rebuilds, or benchmarks were run; no runtime correctness or performance claim is made.

## Six-hour migration completion scope (2026-10-04)

Requested start 17:34:45 UTC; deadline 23:34:45 UTC (12:34–18:34 Chicago).
Completion means the normal modern production path uses source-owned lazy columns
and incremental producer indexes through all compiler consumers, not just saved
transport code or successful compilation. No runtime or speed claims without
subsequent measurements.

- FN: procedure-reference/instance columns, compiler count/row/append/set consumers,
  native logical-count validation and bounded emission; atomic owned receipt
  admission and shared actual-writer eligibility in map composition.
- Next: grid/mob/map-object/resource-reference columns and every compiler/native
  consumer, including resource digest generation. Asset archive bytes are separate.
- Next: source-occurrence global contribution index and cold fallible Field facade.
- Audit: normal full hydration/implicit compatibility getters and broad source
  rebuilds; retain only documented unsupported/legacy conservative fallback.

Cargo check -j1 remains the sole build gate. No Rust or DM tests, benchmarks,
DreamDaemon or native executable rebuilds are authorized in this implementation
phase. Existing bounded memory and shared source ownership caps remain in force.


FN compiled checkpoint: the coordinated single-job Cargo check for the dm-compile binary and iteration_bench example passed on the first run, exit 0: 42.37 s Cargo time, 42.608 s elapsed; log tools/dmb/target/fn-check.log. This is compilation time, not DM execution or benchmark timing. The checkpoint includes lazy procedure-reference/instance columns and required compiler/native consumers, transactional matching owned receipt admission, and map-composition actual-writer eligibility. No tests, native executable rebuilds, or benchmarks were run. Remaining resident scalar families and broad source routes remain on the completion checklist above.

## FO checked source integration

Compiler production scalar consumers now use logical counts and fallible bounded
row/mutation APIs for grid, mobs, map objects and resource references. Native
validation and emission use the same logical sources; original width-dependent
table prefixes and the fixed-u32 map-object prefix remain unchanged. Grid
coverage uses an exact source summary when available and otherwise reads bounded
rows. Each emitted grid/mob row still checks required local shape. Optional
resource guards demand a single source row instead of a resident resource vector.

Output column transport and the shared borrowed payload publication path are
being integrated. This batch is not checked yet. The source-occurrence globals
producer and cold Field facade remain the next explicit compiler boundary.


FO compilation gate: first attempt stopped on disk-full error 112; no cleanup was executed because automatic execution policy rejected both cache-removal forms. A retry with CARGO_INCREMENTAL=0 found one dm-compiled resource-wrapper type error, repaired by bounded archive resource-row consumption. The final coordinated single-job Cargo check for the dm-compile binary and iteration_bench example passed, exit 0: 28.12 s Cargo time, 28.297 s elapsed; log tools/dmb/target/fo-check-retry2.log. These are compilation timings. No tests, native executable rebuilds, DM runs, or benchmarks were performed.

## FP checked coordinated source integration

Selected and authored global Fields use the common source-owned addressed map
with complete compact identity metadata. Cold frontier heads own bounded map
capsules; required row reads validate canonical Field identities and propagate
errors. Analysis exports explicitly visit requested fields; optional value-cache
prefetch no longer hydrates every global expression.

Binding context proofs now prefer complete source-producer identities, including
all table/scalar families and actual changed overlays, rather than serializing
the native image solely to hash it. Exact list mutation provenance avoids the
previous list-pair demand pass. Unknown legacy authority keeps explicit native
proof fallback; source representation changes can conservatively miss reuse.

Remaining cold source-global payload transport and initial compact contribution
route admission are the next explicit producer boundary. No new timings/tests.


FP compilation gate: two output syntax repairs (ListChunkRows delimiter and scalar source-identity match comma) and the semantic frontier four-value return annotation were saved and refrozen before retries. Final single-job Cargo check for the dm-compile binary and iteration_bench example passed with CARGO_INCREMENTAL=0, exit 0: 22.09 s Cargo time, 22.257 s elapsed; log tools/dmb/target/fp-check-retry3.log. No tests, DM runs, native executable rebuilds, or benchmarks were performed. These timings cover compilation only.

## FQ checked coordinated check

Modern source shards store ordered compact global slots and owned lazy Fields;
selected contributions demand only their actual slot. Source heads own the field
map, and required prior-source reads validate complete slots before rebinding.
Legacy source payloads keep explicit resident compatibility.

Typed-prefix reuse authenticates the frozen producer's exact mutation-journal
checkpoint and accepts only changes beyond its prefix. Unknown, expired or
diverged histories use the existing exact comparison. This avoids a broad
unchanged overlay/segment/tail walk without trusting a naked prefix token.

Normal binding input proofs, scalar and typed snapshots, and selected/authored
global maps now use source-owned producer identities. Remaining bulk optional
resolved-value hydration and changed-source unchanged-owner plan derivation are
being audited as the next concrete cold/minimal-edit boundaries.


FQ compilation gate: repaired the source capsule Wire struct Serialize annotation placement after the first compile error. Final single-job Cargo check for dm-compile binary and iteration_bench example passed with CARGO_INCREMENTAL=0, exit 0: 21.60 s Cargo time, 21.774 s elapsed; log tools/dmb/target/fq-check-retry.log. No tests, DM runs, native executable rebuilds, or benchmarks were performed. These timings describe compilation only.

## FR checked coordinated source integration

Changed source publication selects exact prior owned owner-plan rows by current
authored owner key before deriving plans. Only unmatched owner inputs are
derived; current ordering and required locator witness retention stay intact.
The redundant recursive source-default prefetch is removed.

Resolved-value cache records now restore only demanded keys, outside the process
cache lock. Actual owner-default query windows can prefetch at most256 selected
keys in bounded64-row/2MiB transport batches; no model-wide field/expression
hydration runs. Optional malformed or oversized records miss acceleration, and
current Salsa/source observations still validate every consumed candidate.
Read vectors and retained allocations are explicitly bounded/accounted.

Complete string-source identities now include long-chunk framing as well as
bytes and ordered source roots. Mutations revoke the exact owning producer memo.
No tests, benchmarks, native rebuild or runtime claims accompany this batch.


FR compilation gate: the first coordinated single-job Cargo check for dm-compile binary and iteration_bench example passed with CARGO_INCREMENTAL=0, exit 0: 25.16 s Cargo time, 25.311 s elapsed; log tools/dmb/target/fr-check.log. No tests, DM runs, native executable rebuilds, or benchmarks were performed. These timings describe compilation only.


## FS migration in progress (2026-10-04)

Root changes replace the eager invocation-native namespace reconstruction with
an owned frozen WireImageBuilder snapshot and current producer-owned ClassPaths.
Parent observations demand only the named class and its parent. Native member
observations demand that owner's immutable member-name list, and only the
selected procedure's metadata; complete negative membership still checks the
whole selected list. The live namespace cache is bounded to 8 MiB. Frozen source
handles survive later physical allocation. Required backing errors are sticky,
fail closed in observation validation, and propagate through resolution, group
reuse, and the compilation success boundary.

The complete binding-context compatibility proof now consumes actual producer
identities for class/global/procedure assignment maps, rather than visiting and
copying every map entry into three BTreeMaps. The proof domain is versioned;
representation differences may conservatively miss reuse.

Prepared lazy-layout errors propagate through segmented frontend snapshot,
resource query, analysis export and final native output boundaries. Companion
agent changes implement source-layout providers, lazy invocation-plan publication,
and authenticated native resource-tail composition. These changes are pending a
coherent Cargo check and are not runtime, correctness or timing evidence.


## FS/FT coherent checked boundary

The combined source slice passed the sole bounded Cargo check for the dm-compile
binary and iteration_bench example with -j1 and CARGO_INCREMENTAL=0 on the existing
E:/cargo-target/dmb-architecture target. The first check completed in 49.77 s
(Cargo; coordinator stopwatch 49.969 s), exit 0; log: tools/dmb/target/fs-check.log.
No tests, native executable builds, DM runs or benchmarks were performed.

This compile boundary includes guarded modern native pair hits and authenticated
resource-tail streaming, demand-backed invocation metadata and executable template
groups, exact map-producer binding context proofs, and member-finalization source
licenses. Prepared segment layouts now restore complete compact descriptor coverage
without loading every line/UTF8 array; demanded pieces validate exact source digest,
length, line count and offsets under the accepted parent pin. Legacy count-less
layout rows keep explicit eager compatibility. A shared decoded-layout workspace
has a 6 MiB live cap; immutable leases retain actual array reservations after cache
eviction. Frozen source admission conservatively charges that complete cap once
per shared workspace, excluding the existing common Store transport account.
Interior unit endpoints and debug queries still demand their containing layouts;
explicit global line-start exports still materialize all requested offsets.
Compile success is not runtime correctness or performance evidence.


## FU migration checked (2026-10-04)

Procedure-constant list edits use AssemblyImage::relocate_list_words and the
existing immutable sparse native relocation producer. Addressed list rows retain
their verified base plus checked tagged operand patches; full resident-word
mutation is explicit compatibility. Relocation site normalization and shape/
width/overlap checks are shared with procedure relocation. Every old operand
witness remains checked during actual authenticated rendering. Site summaries
now retain the complete tagged procedure identity (including upper bits), with
cache schema v3 replacing the old low-word-only summaries.

Companion changes eliminate repeated bulk mob inventory/ancestry walks and
replace prepared-layout retained-member inventories with the actual successful
writer frontier after complete parent publication. Modern invocation groups are
being migrated to bounded shared acquisition/publication and per-worktree scoped
ownership, replacing new permanent history roots. Required modern source errors
must propagate rather than hydrating an old full-group fallback.

FU passed the sole Cargo check for the dm-compile binary and iteration_bench example with -j1, CARGO_INCREMENTAL=0 and sccache: exit 0, Cargo 52.55 s, wall 52.759 s. Log: tools/dmb/target/fu-check.log. The existing E: target was reused after disk space recovered externally; no cleanup or deletion occurred. No Rust/DM tests, DreamDaemon, native rebuild or benchmark ran. This establishes type compilation only, not runtime correctness or performance.


## FV demand and carry migration in progress

Procedure-constant builtin/alias resolution now uses the current physical
producer's named_procedure_ids map for every requested constant path. Its
complete ordered membership still chooses the highest physical ID, including
partially emitted answers. Only explicitly unsupported legacy producers use
the typed whole-prefix path scan; required I/O errors propagate. No new index
or cache identity is introduced.

Companion changes carry accepted unchanged lazy invocation-template children
into replacement groups under actual source ownership, without demanding or
encoding their executable payloads; shared helper-word linking uses the existing
resolved projection cache without cloning its word vector. Older authored
source-publisher initialization failures must retain their required error.
These changes are pending the coordinator's coherent compile check. No tests,
DM runs, native rebuilds, or iteration benchmarks have run.

FV checked: the sole Cargo check for dm-compile binary and iteration_bench example passed with -j1, CARGO_INCREMENTAL=0 and sccache on the existing E: target. First check passed (Cargo 51.82 s), then the exact legacy-template family carry fix was verified by a second pass: exit 0, Cargo 42.39 s / wall 42.964 s, tools/dmb/target/fv-check-retry.log. V1 accepted templates are explicitly demanded/reencoded into v2; direct immutable carry requires the actual target namespace. No tests, DM runs, native rebuilds or benchmarks ran; these times describe Cargo type checks only.


## FW bounded structural groups and compact replay in progress

Leaf fragment replay consumes authenticated InvocationSummary path/static IDs
instead of demanding full parameter/binding header pages. Actual preparation and
semantic misses continue to demand their required headers.

Invocation group boundaries are being moved from fixed 128-row blocks to bounded
content-defined cuts using current declaration identities and source-segment
transitions. One shared boundary routine drives both production and prefetch.
The target is 64 declarations, minimum 16 and maximum 128; source order and
duplicate-key identity remain authoritative. This reduces regrouping after a
structural insertion without introducing edit-history or lineage output identity.

Prepared layout publication uses borrowed arrays and a bounded serializer instead
of copying both offset vectors and allocating an unbounded encoded buffer. The
existing wire shape and explicit oversized inline compatibility remain.
These changes are pending coherent compilation. No runtime or timing claim is
established by source inspection or Cargo checks.

FW checked: sole dm-compile binary plus iteration_bench example Cargo check passed exit 0 with -j1, CARGO_INCREMENTAL=0 and sccache, existing E: target. Cargo 40.02 s / wall 40.647 s; log tools/dmb/target/fw-check.log. Prepared layout encoding now borrows source offsets into the same positional MessagePack shape and bounded 1 MiB writer; only actual encoding-limit overflow retains inline fallback. Content-defined invocation groups target 64 with minimum 16/maximum 128; existing generic target 256 is unchanged. Compact replay consumes authenticated invocation summaries. No tests, DM runs, native rebuilds or benchmarks ran; compilation timings are not runtime evidence.


## FX source candidate and owner-list composition migration in progress

A metadata-program group miss retains its bounded authenticated source rows as
candidates. Current base observations still resolve and record; only exact
current declaration/path/inherited matches reuse a static-free lazy plan.
Changed inheritance and static allocation demand their actual templates.
Legacy full-template prefetch excludes accepted source-authored rows.

Runtime owner-binding projections now retain existing producer row licenses
and a covered string-prefix license. Accepted unchanged rows/strings avoid
rehashing and payload reads; revoked or unsupported licenses retain exact
identity and byte-witness checks. Negative out-of-range string operands do not
receive an append-preserving prefix license. These ephemeral licenses never
become durable semantic identities.

Owner-list attachments are being migrated to the actual immutable code/list
producer as a flat verified base plus bounded additions, with complete count,
width, sparse operand witnesses, snapshot ownership and rendering. This replaces
full owner-prefix mutation and repeated capture hashing on the modern path.
Explicit width/legacy compatibility still demands source words. All FX changes
are pending coherent compilation; no tests, runtime runs or timings establish
correctness or speed for this batch.

The common list artifact identity now validates known raw/v2/v3 digest domains
with kind and shape checks during deserialization. The earlier SHA-only field
decoder rejected tagged recipe identities, including existing v2 receipts.
Certificate byte-SHA decoding remains unchanged; compiler adapters share the
artifact accessor and retain their original kind/shape guards.

FX checked: sole Cargo check for dm-compile binary and iteration_bench example passed exit 0, -j1 / CARGO_INCREMENTAL=0 / sccache, existing E: target. Cargo 59.59 s / wall 59.874 s; tools/dmb/target/fx-check.log. Flat source-owned list extension v3, exact captured before-source replay, typed raw/v2/v3 identity decoding, rejected group compact candidates and runtime owner row/string licenses compiled together. Required source authentication and legacy exact fallbacks remain. No Rust/DM tests, native rebuilds or benchmarks ran; Cargo timing is not runtime evidence.


## FY declaration routes and shared keyed demand in progress

The existing worktree-scoped invocation generation now publishes a complete
AddressedMap route view from declaration identity/path to its immutable group
locator and ordinal. The same generation owns that map and group closure; it is
an artifact directory, not a second semantic answer cache. Its previous pinned
head supplies bounded source candidates after group boundaries change. Current
base/inherited observations remain the reuse authority. Legacy generations have
no route capability; bounded candidate pressure uses explicit ordinary demand.

The common AddressedMap::get_many API shares the ordinary decoder and exact
root/shard/leaf coverage checks. It batches metadata and payload misses, preserves
request order and duplicates, limits requests to 1024/1 MiB and returned retained
values to 4 MiB, and keeps existing 4 MiB cache caps. Initial vector allocation is
checked before allocation. Negative answers require actual root/overlay coverage;
corruption and I/O errors do not become absence.

Resident owner-list append now uses direct COW mutation, avoiding a new complete
word vector on every cold-build append. Capture paths reserve aggregate recipe
metadata before cloning prefix capabilities; their existing Unsupported budget
miss remains optional. Some existing callers still catch arbitrary optional
capture errors; this is under classification before changing the error contract.
FY remains pending the sole coherent Cargo check. No tests, DM/runtime execution,
native builds, or performance benchmarks have run.

FY checked: sole dm-compile binary and iteration_bench example Cargo check passed exit 0 with -j1, CARGO_INCREMENTAL=0, sccache and existing E: target. Cargo reported 1m40s / measured wall 101.135 s; tools/dmb/target/fy-check.log. Complete owned invocation route source, bounded actual metadata/leaf get_many, resident COW extension and preallocation capture accounting compiled together. get_many preserves request order/duplicates, exact overlays/retractions and pinned negative coverage; request1024/1MiB and returned4MiB bounds apply before materialization. No tests, DM runs, native rebuilds or benchmarks ran. Cargo time is not runtime performance evidence.


## FZ complete route reconciliation and source-error contract in progress

Current route rows reconcile against the pinned complete prior map. The common
reconciler streams canonical current row pages into SHA against authenticated
old count/boundary/page descriptors. Equal partitions retain their source roots
without old-value decoding or publication. Changed partitions demand their old
values and apply only current changes and explicit removals to an unpublished
clone. The complete current resident domain remains the authority for absence.
A compact fixed-digest route representation stays within the existing map cap;
legacy representation markers force one normalization publication before SHA
reconciliation, avoiding repeated comparison against old byte encodings.

Actual output source-read failures now carry a typed provenance tag preserving
the original error kind/chain. Three optional capture callers propagate tagged
failures while unsupported captures, bounds and optional new-cache publication
failures retain their existing fallback. Read and writer boundaries remain
separate; staging/flush wrappers are not blanket-classified as source errors.

FZ is pending coherent Cargo compilation. No runtime tests, Rust tests, native
rebuilds or iteration benchmarks establish correctness or measured speed.

FZ checked: sole dm-compile binary plus iteration_bench example Cargo check passed exit 0, -j1 / CARGO_INCREMENTAL=0 / sccache on existing E: target. Cargo45.21 s / wall45.405 s; tools/dmb/target/fz-check.log. Complete current route reconciliation streams exact canonical page hashes, carries matching pinned shards without old value hydration/publication, and applies changed/removal rows only on an unpublished clone. Compact route encoding normalizes legacy heads once. Tagged required source errors cross optional capture boundaries while unsupported capacity remains explicit fallback. No tests, DM/native runs or benchmarks occurred; type-check timing is not runtime evidence.


## GA exact projection demand and source facet composition in progress

The existing linked-projections namespace now has an exact-key disk demand path,
rather than a write-only persistent accelerator. Section/assignment/debug keys
still select derived output only after current binding witness checks. Required
semantic data is unaffected by a missing or invalid optional projection. Cold
reads reserve transport, decoded words and Arc conversion overlap against the
shared 32 MiB frontier before I/O; the cache mutex is released during the read.
Concurrent admission and clear preserve active reservations. Restored entries
are not dirty and are not republished. This does not add another cache namespace
or change the existing protected retention policy.

Owned base-facet composition and narrow lazy initializer-header demands are
being implemented by separate owners. GA remains pending coherent compilation.
No tests, runtime execution, executable rebuilds or benchmarks have run.

GA streaming materializers now share one immutable linked-word Arc between the
caller and projection cache instead of allocating a second cache word payload.
The legacy Vec-returning boundary keeps its explicit caller-owned copy. Lazy
initializer headers demand bounded authenticated source header pages, not full
executable templates; changed grouping batches the same helper. Initializer
owner frames consume the existing authenticated owner-field provider, retaining
fallible native fallback. GA is frozen pending the sole coherent check.

GA checked: sole dm-compile binary and iteration_bench example Cargo check passed exit 0 with -j1, CARGO_INCREMENTAL=0, sccache and existing E: target. Cargo41.25 s / wall41.457 s; tools/dmb/target/ga-check.log. Exact cold linked projection demand, shared output Arc retention, compact directory-header demand, existing initializer field-provider reuse and pinned parent facet composition compiled together. Cold projection reads remain per requested key; no universal timing claim. No tests, DM/native builds or benchmarks ran; check timing is compilation only.


## GB segment relocation and compact emission consumers in progress

V3 extension relocation partitions whole sites into prefix/base/suffix segments.
Resident additions use the common normalizer and exact old operand checks; base
sites shift into existing v2 deferred witness composition. Original base SHA,
count and width remain intact. Crossing sites retain complete authenticated
render fallback; incompatible base composition can render the base only. Raw
CodeStore protected retention remains unchanged: foreign metadata roots cannot
own a code-store closure through a digest alone.

Prepared procedure hits now probe from the compact invocation summary first.
Current producer-owned emission metadata plus authenticated helper absence can
license an explicit no-parameter-header path; actual misses, helper procedures
and legacy summaries still demand the full header. Source summary capability
versions and selector domains prevent old summaries advertising the new shape.
Decoded metadata is included in summary-window memory charging.

GB is frozen pending coherent Cargo compilation. No tests, native/runtime runs
or performance measurements have established correctness or current timings.

GB checked: sole Cargo check for dm-compile binary and iteration_bench example passed after one exact Option helper-count repair (first exit101 / E0609). Final exit0, Cargo37.34 s / wall37.551 s, tools/dmb/target/gb-check-retry.log; -j1, CARGO_INCREMENTAL=0, sccache, existing E: target. Segment-aware v3 list relocation and compact prepared-hit emission summary compiled coherently; crossing sites and legacy metadata retain exact demand fallback. No tests, DM/native runs or benchmarks occurred; compilation time is not runtime evidence.


## GC map producer composition in progress

Map cells now carry compact producer-owned template IDs. A single immutable
template arena owns each resolved turf/area/object list, so expansion no longer
clones an object Vec or increments a shared-word reference count per coordinate.
Template IDs are checked on allocation and demand; coordinate overlap, map order,
z offsets and object order retain their existing checks.

After the grid is cleared, the map producer accumulates one pending ordered run
and appends it on a turf/area change, the 255-copy limit, or end of input. It no
longer reads and replaces the current typed grid row once for every map cell.
This is actual output producer work reduction, not a new memoization cache.

An addressed current class-path producer consumer is under implementation by a
separate owner. GC remains pending coherent compilation; current runtime speed
and correctness are not established by the prior Cargo checks.

GC modern map wrappers now consume the installed current skeleton ClassPaths
producer rather than unconditionally deriving another complete class inventory.
Demanded positive bindings check actual current class/path spelling and the
complete-producer shape; misses, aliases or stale candidates use the exact legacy
last-ID scan in bounded row windows. Addressed source failures remain errors.
The template arena can retain unused definitions longer than the old per-file
key map; this batch removes per-cell payload copies, not every map-stage cost.

GC checked: sole dm-compile binary and iteration_bench example Cargo check passed exit0, -j1/CARGO_INCREMENTAL=0/sccache/existing E: target, Cargo22.48 s / wall22.677 s; tools/dmb/target/gc-check.log. Producer template-ID map cells, ordered streamed grid runs and exact current class-path source adapter compiled together. Run boundaries, copies255 split and object offset ordering preserved by static review. Unused template arena entries may remain longer than old per-file keys. No tests, DM/native runs or benchmarks occurred; type-check time is not runtime evidence.


## GD map template lifetime and complete inventory consumers in progress

Only templates actually referenced by grid text move into the compact global
arena; unused object arrays are released with each local map dictionary. This
closes GC's unused-definition retention caveat while retaining the existing
instance/initializer emission for every authored definition. Map extents are
maintained by the coordinate producer, avoiding repeated complete coordinate
scans between files and at final dimension calculation.

Default turf/area instances consume the map producer's already complete current
instance inventory. The stage is append-only and records every new descriptor,
so absent defaults append once without another complete prefix scan for each
template. The legacy standalone helper keeps its fallible complete scan.

A generic source-owned map-output carry and existing projection artifact receipt
attachment are under design review by separate owners. GD remains uncompiled;
no tests, executable rebuilds, runtime runs or benchmarks have been performed.


## GE same-result owned artifact attachments in progress

The common runtime ProducerAttachment contract lets an exact output projection
entry own a producer-scoped artifact alongside its existing immutable words.
Codegen uses its existing section/assignment/debug key and the same cache entry;
no helper answer map is added. Optional factory misses preserve current words,
and attachment metadata/source leases are admitted under the existing 32 MiB
frontier. Factories run outside cache locks. Durable words remain unchanged;
attachments are runtime capabilities and are not claimed to restore from disk.

The output CodeArtifactReceipt is minted only by actual staging and authenticated
raw source demand. It retains the raw payload and strong CodeStore, binds the
source scope/width, and supplies a handle only for that same strong producer.
Compiler helper linking downcasts and checks the capability before reuse; a
different producer wrapper is conservatively a miss. New artifact failures
retain the existing current-word list fallback. Foreign raw-store retention
continues using its prior protected policy; this does not complete cross-store GC.

GD/GE are pending the sole coherent check. Current performance and runtime
correctness remain unmeasured; no tests or executable/runtime runs have occurred.

GD now has a partial output carry rather than replacing the complete cached
image. The input proof covers actual allocator cursor/header/world/dimensions,
class/string/resource/instance/mob producers, ordered map text and resource
bindings; ordinary procedure code/list contents are excluded. Capture verifies
unchanged class/resource/mob/world state, actual string-prefix and scalar-prefix
journals, and no pre-existing owner effects. Replay prepares appended range
effects against the current prefix and installs only grid/map-object columns
and final dimensions, then promotes output width. Unknown authority or bounded
transport misses retain normal map production. Persistent transport uses common
QueryResults, owned scalar roots, a scoped named head and a pin acquired before
source opens. Source proof remains conservative and is not guaranteed to hit
all structural changes. GD/GE are frozen pending coherent compilation.

GD+GE checked: sole dm-compile binary and iteration_bench example Cargo check passed exit0 with -j1/CARGO_INCREMENTAL=0/sccache/existing E: target. Cargo42.70 s / wall43.225 s; tools/dmb/target/gd-ge-check.log. Partial current-prefix map replay and same linked-result runtime ProducerAttachment compiled together. Map head owns same-Store grid/object QueryResults DAG; PhysicalRange external typed-output-page roots and raw CodeObjectStore retain their existing protected foreign-store policy. No foreign roots retired; attachments are strong runtime source receipts, not persistent ownership certificates. Bounded borrowed map encoding and predecode admission preserved. No tests, DM/native runs or benchmarks occurred; check timing is not runtime evidence.

GF checked: immutable MapSources now owns the moved source strings and mints per-file SHA plus the framed ordered aggregate once. Production map keys consume this private source proof; parsing requires the producer-issued file identity. Extra digest metadata is reported, with no copied source payload or alternate answer cache. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo22.48 s / wall22.643 s, tools/dmb/target/gf-check.log. No tests, DM/native runs or benchmarks occurred; check timing is not runtime evidence.
GG checked: legacy syntax prefetch excludes actual modern rejected/routed authored candidates, preserving current base/inherited admission and required fallback demand. Resident list staging selects intersecting producer extents by cumulative-end binary search instead of traversing the accumulated prefix. Frame audit found no whole-owner roster hash in normal invocation descriptors: the frame hashes procedure-local authored overlays after shared/owner providers are cleared; no descriptor weakening was applied. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo31.47 s / wall31.648 s, tools/dmb/target/gg-check.log. No tests, DM/native runs or benchmarks occurred; elapsed check time is not runtime evidence.
GH checked: linked projection cold reads reserve exact validated word extent (including normalized debug additions) and enforce that extent on resident and disk results. Typed directory carry/range enumeration selects intersecting leaves only. Recorded owner-qualified Member facts use their actual alias and inclusive authenticated semantic chain; independently recorded global fallback and ambiguity facts retain existing gates. Unknown/mixed/error sources conservatively refresh; bounded chain scratch remains within existing limits. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo59.07 s / wall60.824 s, tools/dmb/target/gh-check.log. No tests, DM/native runs or benchmarks occurred; check time is not runtime evidence.
GI checked: private Field/FieldType selection compares the actual receiver and its exact alias mapping, avoiding unrelated alias-map invalidation. Equal resolver identity and parent policy retain the strong shortcut; changed or unknown sources still require the existing exact field-chain proof, and sticky source errors precede cached acceptance. Existing bounded memo and metadata limits are unchanged. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo35.75 s / wall38.262 s, tools/dmb/target/gi-check.log. No tests, DM/native runs or benchmarks occurred; check timing is not runtime evidence.
GJ checked: private field candidates use the bounded graph-owned recorded reader universe, with complete current frame/generated rosters required for absence exclusion; pressure/unknown sources retain broad selection. Ordered preprocessing blocks carry exact pinned metadata page receipts after current HEAD comparison and Applied stage retention, avoiding unchanged piece publication and full StoredBlock serialization; every actual metadata mutation clears the capability. Cold canonical RSC audit confirmed existing streamed archive production, so no redundant resource facade was added. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo1m28s / wall95.627s, tools/dmb/target/gj-check.log. No tests, DM/native runs or benchmarks occurred; elapsed check time is not runtime evidence.
GK checked: modern owner-operation selectors now own immutable compact metadata heads and leased member pages. Metadata prefetch excludes member payloads; exact unchanged page witnesses are retained by the new parent stage, while required demand validates bounded page framing and every recorded row digest. Producer/decode temporaries are pre-admitted under the shared4MiB source workspace; source read/retention errors use the common Store required-source marker, distinct from optional publication/pressure. Legacy complete-owner transport remains compatible. First check failed only on the budget-helper module path (wall20.062s); exact module registration repaired. Retry sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo46.95s / wall49.125s, tools/dmb/target/gk-check-retry.log. No tests, DM/native runs or benchmarks occurred; check timing is not runtime evidence.
GL checked: authenticated owner-member locators now carry exact page row/byte extents, allowing proportional pre-read and escaped-payload admission; absent old summaries retain conservative bounds. Owner header capture consumes the existing authenticated ordered ClosedPrefetch family/resource proof, preserving actual operation guards and exact plan fallback. Optional metadata cache eviction releases only cache references; escaped source leases remain charged. Compact scaffolding and future source admission use actual authenticated counts under unchanged4MiB workspace. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo36.35s / wall36.589s, tools/dmb/target/gl-check.log. No tests, DM/native runs or benchmarks occurred; elapsed check time is not runtime evidence. Remaining static-bearing invocation processing still evaluates current constant dependencies and allocates current static IDs; no unproven semantic skip was added.
GM/GN checked: six owner-qualified Member fact buckets now consult the same accepted alias/semantic-chain proof once per active owner before walking remaining fact IDs; global and ambiguity roles keep independent gates and unknown sources retain conservative selection. Member payload demand now retains one verified immutable page and exposes only the selected leased range, eliminating per-page copies/Arcs for every member. Full conversion peaks use bounded atomic AllocationAccount admission; child reservations transfer existing charge, and raw buffers drop before shrink. Existing Store transport limits remain separate from the4MiB member workspace. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo1m53s / wall118.069s, tools/dmb/target/gm-gn-check.log. No tests, DM/native runs or benchmarks occurred; check time is not runtime evidence.

GO/GP/GQ checked: semantic artifact publication now uses immutable session-owned Store/publisher context throughout warm and cold source indices, preventing cross-worktree scoped-root handoff. Closed owner-family admission retains the accepted member source and charged proof after optional cache eviction; current derived plans outrank historical facets. Owner publication is explicit success-only fallible finish, with cleanup-only Drop and deferred required errors propagated; the process-global sticky source-error latch is removed. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo39.11s / wall42.651s, tools/dmb/target/go-gp-gq-check.log. No tests, DM/native runs or benchmarks occurred; compilation timing is not runtime evidence.

Memory audit: CLI and daemon retain the dm-host Windows Job Object guard before compiler work (default2GiB; DM_MEMORY_LIMIT_MB configurable, zero disables). Internal cache/hydration accounts are separate, not a shared eviction/admission budget; non-Windows enforcement is currently a no-op and multiple processes do not share a machine-wide ceiling. Documentation corrected; no runtime or benchmark validation performed.
Final source checkpoint checked: exact complete-current owner recipe hits now precede unused plan payload demand; misses preserve required source reads. Modern member finalization records actual procedure row licenses without payload rereads and conservatively misses revoked licenses; legacy path comparison remains. Removed duplicate seed cache accounting. Memory documentation now distinguishes the existing configurable Windows default2GiB Job Object ceiling from independent internal allocation accounts. Sole dm-compile binary and iteration_bench example Cargo check passed exit0 (-j1, CARGO_INCREMENTAL=0, sccache, existing E: target); Cargo35.80s / wall36.032s, tools/dmb/target/final-source-check.log. No tests, DM/native runs or benchmarks occurred; this is compilation verification, not runtime correctness or speed evidence.

Final ownership migration checked: modern typed/code payloads are adopted into the actual parent Store and owned by its publication DAG. Fresh raw staging roots retain runtime producer ownership and become eligible; historical protected roots remain explicit compatibility data. Escaped handles retain actual parent pins/stages. Physical rows, body fragments, initializer ranges, owner metadata, and projection copies preserve payload child edges; current scoped inventories support up to 262144 metadata roots with bounded admission, and PhysicalRows publishes streaming 256-row batches. Transport-neutral relocation identity excludes ownership locators only. Required source IO propagates through candidate, body, map and initializer boundaries; optional publication pressure remains a cache miss. Normal CLI/daemon project builds use the native stored streaming pipeline, with legacy-history rejected. Default allocation accounts now share the configurable 1 GiB optional admission budget; the separate Windows default 2 GiB Job Object guard remains, and untracked or mandatory bookkeeping is not an aggregate RSS guarantee.

Coherent final Cargo check passed exit 0 for dm-compile CLI, dm-compiled production daemon, and iteration_bench example (-j1, CARGO_INCREMENTAL=0, sccache, existing E:/cargo-target/dmb-architecture). Cargo elapsed 37.50 s. Absolute log: C:/Users/bmene/.codex/worktrees/compiler-architecture/CHOMPStation2/migration-owned-final-check3.log. Two preceding checks exposed module/type adapter errors, repaired before this final pass. New scoped_artifact_inventory.rs and owner_artifact_context.rs were formatted; git diff --check passed. No tests, DM/native executable runs, benchmarks, or runtime GC/correctness/performance gates were run. Source migration completion and compilation are verified; runtime behavior and speed remain unverified.
Current-only implementation removal checked: deleted linked checkpoint/IncrementalSession code, old CLI/daemon artifact and receipt adapters, historical compiler/output schemas, raw graph certificate/locator fallbacks, and Store record-table/GC migration readers. SourceOutline is the current source description module. Store v8 selects a separate .v8.redb database generation; prior databases remain untouched and are not upgraded or read. Current packed locators publish immutable HEAD/payload records with their real dependency edges; AddressedMap requires captured current descriptors.

Sole coherent Cargo check passed exit 0 for dm-compile CLI, dm-compiled daemon, iteration_bench and materialization_bench examples (-j1, CARGO_INCREMENTAL=0, sccache, E:/cargo-target/dmb-architecture). Cargo elapsed 33.90 s. Absolute log: C:/Users/bmene/.codex/worktrees/compiler-architecture/CHOMPStation2/migration-current-only-check7.log. Earlier checks exposed stale syntax/type adapters repaired before this pass. git diff --check passed. No tests, native/DM runs or benchmarks occurred; compilation does not verify runtime correctness, GC behavior or performance.
