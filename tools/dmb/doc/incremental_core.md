# Incremental core: one query database

Status: design, 2026-10-17 (lane `tools/dmb-decl-patch`). Replaces the special-case patchers with one mechanism.
Correctness oracle: `dmb-equiv` against a cold compile (2026-10-14 decision), never byte equality.

## Problem

A request today runs every whole-program stage and recovers reuse item by item (memos, receipts, domain versions). When the
declaration skeleton differs from the retained base, `body_patch::try_patch` gives up (`body_patch`, `append`, `default patch`,
the code-motion `LineMap` each cover one edit shape) and the full compile runs: 26-170 s on real worktree switches against a
5 s body patch. Cost left in a hot full compile is checking: lowering 6 s with every unit hitting, initializers 3 s, link 2 s,
composition 2 s. Reuse exists; dependency knowledge is not first class, so nothing can say "these N things are dirty".

## Model

A session is a database `Db` of memoized queries with a global revision counter. Inputs are file bytes (stamps and the watcher
already give this), the `.dme` order, defines and resource files. A query value stores `(value hash, deps, verified_at,
changed_at)`. Fetching in a new revision:

1. `verified_at == now`: green, return.
2. Walk `deps`; if none has `changed_at > verified_at`, mark verified (green) without running the query.
3. Else rerun. If the new value hashes equal to the old, keep `changed_at` (early cutoff): dependants stay green.

A full compile is "every input red"; a worktree switch, the test build (`-DCITESTING`, +11k bodies), a declaration edit and a
body edit are all different sets of changed inputs.

## Queries (after preprocessing)

| Query | Key | Depends on | Reuses |
|---|---|---|---|
| `expansion(region)` | region | its bytes, the macros it read | expansion memo, macro-read receipts |
| `file_decls(file)` | file content hash | its expansions | declaration chunk contributions |
| `type_rows(path)` | type path | `file_decls` of the files contributing rows, in `.dme` order | `KeyedDeclarations` |
| `type_resolved(path)` | type path | `type_rows(path)`, `type_resolved(parent)` | splice groups |
| `member_resolved(path, name, kind)` | the triple | that group's rows, `member_resolved` on the parent | `MetadataDependencies` |
| `proc_lowered(occurrence)` | header, body, owner (the existing key) | exactly the `member_resolved` / `type_resolved` / resource queries it read | lowering memo; its recorded `ResolveQuery` reads become edges |
| `initializer(type, var)`, `class_layout(type)` | the declaration | the same kind of resolved queries | initializer receipts, class projection |
| `link_entries(unit)` | the lowered unit | its symbolic references | `PreparedPatchRecord` relocations |

Domain versions (`ReadDomain`) are replaced by per-query `changed_at`: finer, since a read of `(owner, name)` no longer shares a
version with every other member of the tree. Reverse edges are kept so "who depends on X" is a lookup, not a scan of 98k bodies.

## Stable IDs

Type, proc, var and string IDs are slots in per-kind tables, assigned on first sight from the path hash through a persisted side
table (`path hash -> slot`). A slot is never reassigned while it lives; a removed entry is a tombstone, reclaimed only by
compaction (tombstones above 5 % of a table, or any cold compile, which restores fresh numbering). Orders the game can observe
(`typesof()`, class var and proc lists, map objects) stay in fresh order and are derived from the resolved queries, not from slot
order. A class inserted mid-table moves class IDs: those are fixed by a relocation-only pass over units that reference a shifted
class, no relowering. This reverses decision D10 in `DESIGN.md` (no history-dependent IDs); the 2026-10-14 decision already
accepts it, and a cold compile still gives canonical numbering.

## Incremental link and publication

Linking is per unit: a changed `link_entries` updates its slot entries and rewrites its words from relocations; unchanged units
keep their code rows. Class records, class lists and the Variables table are rewritten for changed classes only. Strings are
append-only with orphan counts. Encoding writes changed sections and recomputes the hash and string cipher over the tail; the
pair store write stays whole-file until a later step.

## Steps (each lands under the interim compiler rule, proven by dmb-equiv against cold)

Order revised 2026-10-17 after measuring a hot full compile: link plus composition cost 3-4 s; the rest is per-body and
per-initializer visiting (lowering 6 s with every unit cached, initializers 3 s, ABI and startup 2.5 s), the frontend (4-6 s) and
resources (2.4 s). So the first steps make the visiting stages dirty-set driven and keep link and composition whole-program, which
also gives fresh numbering and output equal to a cold compile.

1. `dm-query` core: revision, red/green, early cutoff, reverse edges, memory accounting. Tests. (landed)
2. Dirty-set driven lowering, initializers, ABI and startup: the dependency graph is the existing read index in `dm-session`
   (`incidence.rs`: domain to variant, certified sets) plus `dm-query` for the new declaration queries; a request visits only the
   units whose own key changed or whose recorded reads are dirty, and reuses retained link inputs for every other unit. Verify mode
   compares against the full walk. Link and composition stay whole-program.
3. Preprocessing, frontend and resources become queries: directive planning and expansion per file keyed by content hash plus the
   macros read (reverse index macro to reader regions), declaration parsing per file, resource demand per region and resource
   content per file (keyed by the references actually resolved, not folder listings), so an edit costs only its dependants end to
   end and the 9 s floor goes away. Subsumes `retained_frontend.md` stages 4-7 and the F1-F5 frontend revision steps.
4. Delete `body_patch`, the append patch, the default patch and the code-motion map once the query path passes the equivalence
   suite: add proc, remove proc, add var, remove var, change parent, rename type, add `#define`, the test-build switch
   (`fluffstation.test.dme`) and a worktree switch.
5. Only if the numbers justify them: stable-ID slot tables for procs, vars, strings and classes, and incremental link and
   section-wise publication (the sections above describe them).


## Declaration changes without a full compile (2026-10-18)

Measured on a hot session (pool-10, 8 workers, machine loaded): an unreferenced added var 11 s and an
unreferenced added proc 16 s already take the stable-numbering append patch (`body_patch_append.rs`);
an added type 37 s and a removal 82 s run the full path (frontend 3-5 s, ABI 2, initializers 3, lowering
9-11, required types 1-2, link 3, composition 3, publication 1-2). Lanes in the shared root hit the full
path on every declaration edit, and the append patch declined as soon as the new name was used anywhere.

Order of work, each slice proven by the six-session structural scenarios (retained output equivalent to a
fresh compile of every revision) and a production-tree A/B:

1. **Referenced additions.** A body that mentions an appended name is relowered with the edited bodies
   (word match over the expanded text; a mention outside every body, such as a var default, declines). An
   existing unit may change its link inventory and literals: new keys resolve through the append-extended
   tables, new literals are appended strings. Its procedure record (frame, ABI, features, instances,
   helpers) must stay equal, so the code-row splice remains sound.
2. **New types.** Append class records with stable numbering: the type row, its parent chain and
   proc/verb/var lists built by the existing class projection for that one owner, `typesof` order
   following the type table (an accepted order difference, as for appended procs).
3. **Removals and parent changes.** These move class layout and lists; until stable-ID slot tables
   (step 5) exist they take the full path, made cheaper by the dirty-set stages.
4. **Dirty-set full path for what remains**: lowering, initializers and ABI visit only units whose own
   inputs or recorded reads changed under the declaration delta; link and composition stay whole-program.

### General path for declaration edits (decided 2026-10-18)

Every declaration edit is a changed-input set on the one full path; no new special-case patcher. The
append patch stays only while it is faster and is retired when the general path matches it.

What stable IDs can and cannot buy, from the link code (`dm_link::LinkTables::build`): type, procedure
and string indexes follow the fresh inventory order (`inventory.orders`), and that order is observable
(`typesof`, proc tables, `vars`). Appending keeps every existing index for additions. A removal or a
parent change cannot leave a tombstone row in the class or procedure table without changing what the
game sees, so it renumbers; renumbering is a relocation of the words of every unit that references a
moved index, which is the link pass itself (about 3 s), not relowering. So the plan is:

1. **Dirty-set visiting (no ID changes).** Lowering, initializers, ABI and startup reuse every unit
   whose inputs and recorded reads are unchanged without visiting it: carry domain versions across
   revisions for domains the declaration delta does not touch (today 627k versions are re-issued per
   request, 1-2.5 s), and keep the previous request's completed inputs keyed by unit identity so a clean
   unit is not claimed and rebound (1.5 s). Link and composition stay whole-program. Expected: a hot
   declaration edit drops by the lowering, initializer and ABI visiting cost (about 6-10 s of 25 s).
2. **Per-class records as queries.** `class_projection` and `materialize_members` build every class
   record each request (whole-program). Key each class record by its owner's resolved rows and its
   parent's record; rebuild only changed owners and their descendants. This is what an added type needs.
3. **Stable IDs for additions, relocation for removals.** Link keeps the previous assignment for every
   surviving key and appends new keys (the append patch's numbering); a removal or reparent renumbers
   by relocating words, never relowering. Composition writes changed sections only.
4. **Model persistence.** The retained composed model is released under memory pressure, which turns
   the next declaration edit into a cold composition (seen 2026-10-18). Persist the model's row image
   and link answers on disk with the patch base so a released model is reloaded, not rebuilt.

Each step is proven by the six-session structural scenarios against fresh compiles and an interleaved
production-tree A/B.

## Coordination and risks

- The memory lane owns `SessionKey`, `BuildHost` keying and the budget. The session becomes the `Db`: eviction is by query kind,
  recomputable values first, inputs last. A defines change must not discard the `Db`, only redden the macro reads. Interface: it keeps
  `SessionKey` free of declarations; I add `Db` as a field and ask it for an eviction hook per query kind.
- Frontend (4-6 s) and resources (2.4 s) are whole-program per request until step 6 and bound the floor near 9 s; the floor is not
  permanent.
- Risk: the dependency wrapper must see every read. The existing `RecordingResolver` already gates lowering; the same gate must
  cover initializers and class layout. `DMB_QUERY_VERIFY=1` recomputes green queries and compares, as `DMB_DOMAIN_CACHE_VERIFY` does.

## Cross-request reuse of reuse checks (decided 2026-10-18)

A hot added-type compile (about 13.5 s, timing detail off) no longer recomputes much; it re-checks
everything. Per request: about 630k domain versions are issued (0.5 s wall), about 212k initializer
writes and 87k procedures each look up, certify and claim their stored result (lookup 1.4, certify
3.9, claim 2.9 CPU-s). The plan is to carry what did not change from the previous request instead of
re-proving it.

1. **Carried domain versions.** A tree certificate token is carried across a revision only while the
   domain's inputs are unchanged (demand-token carry, `inherit_demand_tokens`), and demanded tokens
   come from one process-wide issuer. So a (domain, token) pair seen with a positive tree answer
   still has that answer; the host issues its version from the token without resolving the query
   (`engine_host/carried_positive.rs`, `DMB_CARRY_VERSIONS`). Negative and Unsupported answers still
   take the full path: they depend on source-wide absence and runtime catalogs.
2. **Version diff instead of a full roster.** Keep the previous request's issued versions per domain.
   The certified roster becomes the previous roster minus artifacts whose read domains changed
   version (the incidence index already maps domain to artifact), so the 630k-domain certify pass is
   proportional to the changed domains.
3. **Bulk carry with one claim.** Artifacts of an unchanged roster are claimed into the new request's
   lease as one set (the previous lease's claims, minus the affected ones), instead of 920k claims.
   Initializer classification and the lowering roster share this path.

Each step is gated by the six-session equivalence scenarios and an interleaved A/B, behind a flag
until it is faster and equivalent.

Measured 2026-10-18 (hot added type, quiet machine): step 1 was implemented and reverted. A carried
(domain, token) memory hit 288k of 344k variable domains, yet roster versions stayed at 0.41-0.43 s.
Per issued variable domain the token lookup and carry check alone cost about 1.5 us of the ~5 us
elapsed, and the 55k misses only 0.1 CPU-s: version issuing is many small lock-and-map steps, not
query resolution. A reader lock on the demand-token map was also neutral. What remains per unit is
bookkeeping: lowering's claim-and-rebind is about 23 us per procedure (2.1 CPU-s for 87.6k:
claim, local re-match, rebind, admitted-read recording) and initializer visits about 25 us per
write. Steps 2-3 therefore have to remove the per-unit claim/observe work itself (one lease-level
transfer of the previous request's claims and recorded reads), not the version computation.


## Migration plan: one query path, no patches (decided 2026-10-18)

Goal (user, 2026-10-18): every build (cold, body edit, declaration edit, added or removed type, reparent,
define change, worktree switch, test and bench variants) runs one path, the `dm-query` database driving
each stage as queries with recorded dependencies, red/green revalidation and early cutoff. A cold build
is "every input changed". The patch system (body patch, append patch, alternate patch bases, default
patch, code-motion line map) is deleted, with its flags and tests, once the general path matches it.
Gate per step: six-session structural equivalence plus `dmb-equiv` against a cold compile on the
production tree for every edit kind; a byte-identical cold compile stays available for releases.
Performance may not regress on any edit kind against today (body edit about 6 s through the body patch,
added type 13-14 s, worktree switch); interleaved A/B.

### What becomes which query

| Query | Key | Reads | Replaces |
|---|---|---|---|
| `source(path)` (input) | canonical path | file bytes (watcher proofs) | prepared inputs, snapshot memo |
| `project` (input) | manifest | `.dme` order, defines, variant flags, engine template, compiler policy | request config hashing |
| `expansion(region)` | region | `source`, the macros it read | regions memo, frontend revision mode |
| `file_decls(file)` | file | its expansions | declaration chunk contributions |
| `tree_group(owner, name, kind)`, `type_node(path)` | the group / path | `file_decls` of contributing files, parent `type_node` | splice groups, `MetadataDependencies`, demand tokens |
| `answer(read)` | one `ResolveQuery` | the `tree_group`/`type_node` queries it consults, pinned catalogs | `ReadDomain` versions, certificates, rosters |
| `lowered(unit)` | unit identity | its body expansion, the `answer`s it read | lowering memo, candidate roster, local path |
| `abi(unit)`, `initializer(owner, var)`, `class_record(owner)` | declaration | `answer`s read | ABI receipts, initializer receipts, class projection store |
| `resources(region)` | region | resolved references, `source` of the files hit | resource demand/order memos |
| `link` | program | `lowered` keys, previous `link` value (stable numbering) | `RetainedBindings`, assignment recipe |
| `section(kind, slice)` | output section | `lowered`/`class_record` rows, `link` | composition rebuild, body/append patch splices |

The value of `answer(read)` is the meaning itself, so early cutoff stops at the first unchanged answer:
an added type re-runs the groups it touches and the answers that read them, and every unit whose answers
are unchanged stays green without a certificate check. Revalidation must be parallel and cheap (the
`Db` lock is one mutex today): step 2 shards it and verifies a whole level of dependants at once.

### Order (each step lands with equivalence green and deletes what it supersedes)

1. **Session database and inputs.** One `Db` per retained session; a request is a revision; inputs are
   `source`, `project`, resources and the engine template, set from the existing input proofs. The full
   path runs under a derived `program` query; a no-op request is green end to end. The on-disk
   session record and pair store stay: they are the database's persistence across daemon restarts
   until the database itself is persisted. (Landed: `query_db.rs`, about 0.1 s for 5.9k sources,
   unchanged captures recognised by identity.)
2. **`Db` scale.** Sharded node table, lock-free green check, batch revalidation of dependants, value
   eviction under the session budget. Benchmarked with 1M nodes.
3. **Frontend queries.** `expansion`, `file_decls`, `type_node`, `tree_group` as queries computed by the
   existing splice code (a group's value is its resolved rows). Deletes the frontend revision flag and
   its non-revision path, the demand-token carry and selection pruning.
4. **Answers and per-unit queries.** `answer`, `lowered`, `abi`, `initializer`, `class_record`; recorded
   `ResolveQuery` reads become edges. Deletes domain versions and issued certificates in
   `engine_host`, the unchanged-candidate rosters, lowering/initializer/ABI receipt admission and the
   lease claim bookkeeping (the bulk lease transfer is not needed).
   (Lowering roster landed: `answer(query)` inputs hashed from the current answer and one `unit`
   query per stored lowering record over the answers it read, owned by the session's `QueryDb` and
   held by `SessionSymbolicMemo`; it replaces the domain-version roster whenever a session database
   exists. Positive structural answers the tree's classified `ChangeSince` cannot reach are carried
   without resolving. Measured 2026-10-19, pool-10, hot body edit with `DMB_BODY_PATCH=0`: roster
   1.13-1.25 s -> 0.70-0.85 s steady state (first edit 2.7 s while read lists are built), wall
   unchanged within noise (13-15.6 s), peak +1 GB (705k answer inputs and read lists); dmb-equiv
   equivalent against a fresh compile for body and added-type edits.)
   (Answer table landed, 2026-10-19: `QueryDb` holds one answer per `ResolveQuery`, proven at most once
   per request (opened by `revise`, bound to the tree in `cold.rs`) and shared by every stage through
   `dm_session::AnswerOracle`: a `ReceiptAdmission` with an oracle certifies receipts by answers and
   issues no domain versions except for producer inputs. Lowering roster, initializer receipts and ABI
   semantic receipts use it. Hot body edit, pool-10: init.value.visit 3.5 -> 0.8 CPU-s, admission.certify
   3.2 CPU-s -> 0, domain versions issued 828k -> 575k, initializer stage 1.9 -> 1.3 s, lowering 2.3 ->
   1.9 s, peak about 9.9 GB (the dm-query unit nodes are gone); dmb-equiv equivalent for body and
   added-type edits.) The lowering request admission takes the same oracle, and the local claim no
   longer replays admitted leaves into a recorder it drops (one version per read): hot body edit
   12.2-12.7 s wall (was 13-15 s), local claim/rebind 3.7 -> 0.5 CPU-s, domain versions 828k -> 102k.
   Deleted: the lowering domain-version roster (`unchanged_candidate_roster`, its rejection diagnostic,
   `DMB_TIMINGS_DETAIL=2` roster dump) and the lowering store's incidence index; a memo without a
   query database offers no unchanged candidates. Hot body edit 11.3-12.4 s, peak 9.4 GB (was 9.8).
   Then deleted: the ABI incidence-qualified roster (`DMB_ABI_QUALIFIED_ROSTER`) and with it the whole
   generic incidence index of `dm_session::ObservedArtifactStore` (domain-version candidate rosters,
   local-input certificates, `visit_affected`, incidence accounting); ABI rows are validated per unit
   against the answer table on the worker pool. Session baseline 7.8 GB (was 8.0).
5. **Stable link by default.** `link` keeps every surviving index and appends; removals and reparents
   renumber by rewriting references in the affected units' words, never by relowering. Deletes
   `DMB_STABLE_LINK` and the fresh-order full path (a release build asks for fresh numbering).
   (2026-10-19: `DMB_STABLE_LINK` deleted; a retained link always stabilizes against its previous
   bindings and a build without them (one-shot, cold) numbers in source order. A revert is now
   equivalent to, not byte-identical with, the initial build; six-session asserts equivalence.
   Removal/reparent relocation without relinking is still open.)
   (2026-10-19, later: the class table follows DreamMaker's order (path-tree postorder, see
   `class_inventory/dreammaker_type_order.rs`) over engine and source types; composition renumbers
   the engine template's classes into it. Because `typesof()` observes that order, a table with a
   complete supplied order is never stabilized: an added, removed or reparented type renumbers
   the class table, which relinks (no relowering: lowered units are symbolic). Production reparent
   probe (a type alternating between two parents, then reverted): every revision dmb-equiv
   equivalent to a fresh compile and the revert to the initial build. Strings and procedures keep
   stable numbering.)
6. **Section-wise composition.** `section` queries over the retained model; only changed sections are
   rewritten, then encoded. Body edit must reach about 6 s here. Deletes `body_patch.rs`,
   `body_patch_append.rs`, `body_patch_lines.rs`, patch slots and alternates in
   `composition/generation.rs`, the default patch, `DMB_BODY_PATCH`, `DMB_PATCH_ALTERNATES` and the
   patch tests, replaced by equivalence tests over every edit kind.
   (2026-10-19, pool-10: landed as whole-stage early cutoff plus incremental link/composition.
   `stage_reuse`: the initializer stage keys on its configuration and the declaration inputs
   (expanded text outside bodies, every source position) and is valid while the answer table has
   the version it had when the products were published (`QueryDb::answers_version`: tree, answer
   world = the static resolver's Tree domain version, every resource search proven again when a
   request opens); answers proven under one tree and world are carried without resolving
   (442k resolves -> 3.9k per body edit, `DMB_QUERY_VERIFY=1` re-resolves every shared answer
   through each stage's resolver: 0 mismatches on the production tree). `retained_output`: after
   startup and ABI, when the answers, the program text outside bodies (blank lines aside), the
   body roster, the non-text inputs and the archive equal the retained output's, only bodies whose
   text or position changed are lowered and relinked against the retained tables, their rows
   spliced into the retained image; source lines are paired row by row between the two builds
   (`LineMap`) and retained initializer code and declaration warnings move with them. Deleted:
   `body_patch.rs` (skeleton/line-map admission), `body_patch_lines.rs`, `DMB_BODY_PATCH`,
   `DMB_STRING_PATCH`; the append and default patches live on in `declaration_patch.rs` until the
   general path absorbs them. Hot body edit 4.3-6.4 s (body patch was 5.6-7.4 s), body edit adding
   lines 4.0-4.7 s, added type 11.4-12.8 s (was 14.5-15.3 s); dmb-equiv equivalent against a
   fresh compile for all three.)
7. **Resources as queries.** Deletes the resource order and demand memos.
   (2026-10-27, compiler/resource-queries-1: tried memoizing resource literal discovery per expanded-text piece by its
   text digest; a hot body edit's `resources_maps` stage stayed 0.50-0.66 s against 0.53 s, so literal lexing is not
   where that stage goes, and the memo was taken out. Profiled (compiler/resource-queries-2, `DMB_TIMINGS_DETAIL=1`, now
   in the request log): of the 0.53 s, `InputValidation` is 0.35 s: every request re-proves the resource input snapshot,
   3858 files, 1705 folder listings and 13889 negative probes, through the directory proofs. Next: make those inputs
   `source(path)` queries of the watcher's directory proofs, so a directory whose cached proof is the one the snapshot was
   proven with is not walked again; demand admission (0.02 s) and archive authentication are already cheap.)
   (2026-10-27, compiler/resource-queries-3: **input snapshots are proven by watcher events.** The directory watcher
   (`fs_watch.rs`) keeps an ordered change log: every event appends the changed entry and its directory under one sequence
   number, a `WatchToken` (epoch, sequence) names a position in it, a loss (overflow, read error, sync timeout, a full log
   of 200k entries) starts a new epoch, and a newly armed root is logged as one changed subtree once its watcher is
   proven. A `SnapshotProvider` reports the position of its first observation (`watch_token`: the live file system at the
   call, `BulkFileSystemProofs` at its capture, a journal none), and an `InputSnapshot` remembers the position at which its
   facts were last proven entry for entry (`WatchMark`, private, absent from the wire and from equality). Validation then
   carries every file, folder listing and negative probe whose directory no event named since that position (and no
   subtree event above it, and that is watched by a healthy root and not behind a link), and asks the provider only about
   the rest; racy and identity-less entries and exact mode are proven as before. Marks travel with the facts: a capture is
   marked at its start (or its provider's proof position), a merge keeps the earlier mark of its parts (none if either has
   none), `select_files` keeps it, and a session record takes its stored snapshot's mark back after the decode (by
   record id). The first access of an entry in a while updates its last-access time, which the watcher reports as a
   change of the directory: such a directory is proven once more, never skipped. Measured, production tree (`rootA`
   copy), 4 workers, hot private daemons per arm, three unique edits per arm (an added proc, then body edits), arms
   interleaved pub/new/pub/new on a machine shared with a server benchmark: `native resource InputValidation` 0.33-0.95 s
   (published) against 0.058-0.109 s from the second edit on (the first edit after a cold build still proves everything,
   0.32-0.43 s); `resources_maps` stage 1.03-2.45 s against 0.50-0.66 s; 9758 of 9794 session-record files carried; edit
   wall median 8.4 s (6.97-17.4) against 7.7 s (6.74-8.99). `dmb-equiv --all --ignore-debug` of the daemon output after
   body edits and a new file in a resource search folder against a fresh `--no-daemon --no-cache` compile: EQUIVALENT.
   Cargo tests `input_snapshot::watch_tests` (carried directories, changed file, appeared negative, new listing entry,
   removed directory, exact mode, unwatched paths, capture and merge marks). The demand and order memos the step names
   were already gone; nothing else re-scans the snapshot on an unchanged request.)

Measured 2026-10-18 before step 1: the general path today on a hot body edit (`DMB_BODY_PATCH=0`)
is recorded below with the patch for comparison.

| Hot body edit (one body, pool-10, quiet machine) | wall | compilation stage |
|---|---|---|
| body patch | 6.8 s, 5.2 s | 1.4 s |
| general path (`DMB_BODY_PATCH=0`) | 15.5 s, 15.0 s | 9.7 s (ABI 1.6, lowering 2.0-2.5, initializers 1.8-2.0, link 1.7-1.9, composition 1.6-2.0) |

So the general path has to lose about 9 s of per-unit checking and whole-program link and composition
on a body edit before step 6 can delete the patch; steps 4-6 are where that comes from.


## Plan for the remaining patches (2026-10-23, lane `compiler/query-core-1`)

Open special cases: the numeric-default patch (`declaration_patch.rs`, `try_default_patch`) and the append patch
(`declaration_patch_append.rs`). Each is deleted when the general path (`retained_output`, whole-stage early cutoff) is
no slower on the same edit. Measured today, production tree, pool-5, 4 workers, hot daemon, one numeric default of an
unreferenced var changed (`var/initial_charges = 25` to `26`/`27`):

| Path | Compile wall | Why |
|---|---|---|
| default patch | 12.8 s (patch itself 1.8 s; the rest is frontend, resources, input proofs) | rewrites one Variables record |
| general path (patch removed) | 22.4 s (ABI 1.5, lowering 6.8, initializers 2.4, link 1.6, composition 2.0) | `retained_output` declines: "answers changed" |

So deleting the default patch now regresses that edit kind by about 10 s; it was tried and reverted, nothing deleted.
The cause is granularity: the retained-output admission compares one hash of all answers, so a changed var default (an
answer read by its initializer and by `initial()`) reddens the whole stage.

Steps, each landing alone, proven by `dmb-equiv` against a cold compile and the six-session scenarios:

1. Per-answer dirty set in `retained_output::admit`: replace the single answers hash with the set of changed answers and
   their readers (reverse edges in `QueryDb`), so the stage reuses every unit whose read answers are unchanged.
   - **1a (landed 2026-10-23, report only).** `QueryDb::answer_diff()` returns an `AnswerDiff` (ids of changed answers,
     count of fresh slots, slots held, whether the table was dropped). Each `AnswerSlot` carries `born` (first request)
     and `changed` (last request in which its hash differed from the slot it replaced, or from the hash a stored unit
     recorded when a proof asked it: `RequestAnswers::matches`). `admit` takes the `QueryDb` and appends the summary to
     the "answers changed" decline reason; the daemon logs `native answer diff:` once per request. Admit decisions are
     unchanged. Cargo tests in `query_db.rs`: one edited default changes exactly one answer; a body edit changes none;
     an added proc changes only the answers that named it; a fresh table finds the same one from recorded hashes.
     Findings that shape 1b: (1) the table is populated lazily by whichever stage asks, so the diff names only answers
     some stage asked, and a unit proof stops at its first differing read; (2) `admit` runs right after ABI
     preparation, before the initializer and lowering proofs, so a diff taken there is a lower bound: the end-of-request
     line is the complete one; (3) on a hot string-default edit and on the `initial(max_integrity)` edit the diff is 0
     changed answers, i.e. `answers_version()` reddens only because it folds in the tree identity, not because an
     answer any stored unit read moved (request 2 after a cold request 1: 1,036,017 answers resolved from the stored
     units' reads, 0 carried, 0 changed). Cost: the end-of-request scan of 1.04M slots took 13-16 ms per compile (0.07%
     of a 21 s hot compile); the per-slot bookkeeping is one extra map lookup and a 16-byte wider slot per resolved
     answer, below the noise of the compile wall (20.3-27.2 s hot, same machine, before and after). 1b should therefore gate on the diff (run the stage proofs first, or move
     `admit` after them) instead of on the hash.
   - **1b (landed 2026-10-24).** `retained_output::admit` no longer gates on `answers_version()` (tree identity folded in).
     It decides last, on the answers: equal version passes as before; otherwise the answer world and resource searches
     (`QueryDb::answers_context`) must be equal and `QueryDb::prove_against_base` asks again, under this request's tree,
     every slot marked at the retained output's publication (`mark_published`, a per-slot `base` hash plus the question,
     numbered per output in `OutputBase::marks`) and requires each to equal its marked value. The proof walks the marked
     table, not the answers some stage asked this request, so soundness does not depend on lazy filling or on a proof
     stopping at the first differing read; an answer first asked after the mark has no base and belongs to a new unit
     (admit relowers only changed bodies, the roster is unchanged). Declined: no marks (first request, declaration
     patches, a later marking for another output), table dropped since the mark, a changed answer. Cargo tests in
     `query_db.rs`: tree differs but every marked answer is the same (admitted); edited default, asked-about added proc
     (declined); the proof finds a change no stage asked this request; stale/zero/dropped marks (declined); a new answer
     is not compared. Measured finding: a var default, `initial()`-read default, added proc or added type edit now declines
     with "program text outside bodies changed", not "answers changed": those edits change the text outside bodies
     (`text_key`), and the answer world (the static resolver's `Tree` version) differs with the declarations too. They
     cannot be admitted by an answer gate alone; step 2 (re-evaluating initializers whose reads changed, and a `text_key`
     that tolerates the default's own row) is what admits them. Hot body edits keep the patch (13 s).
2. Re-evaluate only initializers whose recorded reads include a changed answer; splice their rows and the Variables
   records through the same `retained_output` splice used for bodies.
   - **2a (landed 2026-10-24).** `retained_output::admit` admits a pure numeric default edit (`tree.default_edits()`,
     relative to the retained output's own tree) without the `text_key` and answer-gate checks: `default_edit_records`
     proves that the rows outside bodies differ only in rows `var/<edited name> = <number>` (per-row hashes of both
     layouts; at most one changed row per edit, same head text), that no text reads `initial(<name>)`, and that each
     retained Variables record holds the old value. `splice` writes the new values through `patch_rows`, which patches
     the fixed-width Variables records after the row splice and drops the retained model (rebuilt from the image on
     demand); the model path (`patch_model`) sets the values too. Composes with changed bodies in the same request.
     Cargo test `numeric_default_edits_on_the_general_path_match_fresh`.
3. **Landed 2026-10-24 (compiler/admit-early).** The 3 s gap attributed to ABI preparation and startup validation running
   before `admit` was not there: the default patch ran the same startup capture and ABI preparation (`lower_selected`),
   and the general path's work after them is 0.41-0.45 s (admit 0.24-0.27 s, lowering none, splice the rest; logged as
   `native incremental output: ... (admit, lower)` with `before admit` for the preparation, 1.6-2.0 s hot). Same
   production tree, pool-c2, 4 workers, hot daemons (one per namespace, one with `DMB_DEFAULT_PATCH=0`), `initial_charges`
   edited 27 to 35 on a machine shared with other lanes: general path 10.7-11.4 s, default patch 12.4-13.8 s (8.0-8.7 s
   in the quiet measurement above, so the earlier gap was machine state). With the general path at or below the patch,
   `try_default_patch`, `DMB_DEFAULT_PATCH`, `disable_default_patch` and the patch-count test are deleted; `reads_initial`
   stays in `retained_output` (the admission proof uses it), as does `DefaultEdits` in `dm-tree` (the frontend's proof).
4. Same for appended callables (new link entries append), then delete `declaration_patch*.rs`.
   **Landed 2026-10-26 (compiler/one-path-decl).** `retained_output::admit` takes an edit that only appended procs, verbs
   or plain vars relative to the retained output's own tree (`tree.appended_callables()`): `retained_output_append.rs`
   (the former append patch, split into `admit_appended` and `splice_appended`) proves the alignment, the mentions and the
   line map; `cold::incremental_output` lowers the changed and appended bodies through the same selected-body lowering as a
   body edit, and `splice` appends the new procedures, records and list entries to the retained model. No answers are
   compared (every text naming an appended name is a relowered body or its own declaration) and no marking is made, as
   before. Deleted: `declaration_patch.rs`, `declaration_patch_append.rs` (moved), `cold/selected_lowering.rs`
   (`lower_selected`), the request runner's declaration-patch attempt, `RetainedGeneration::patch_variable_values` (dead
   since the default patch went) and `applied_with_declaration_patches`. Measured, production tree, 4 workers, hot daemon
   per arm, three edits per round (added proc, added proc, added `/datum/var` with a numeric default), arms interleaved six
   times on a machine shared with other lanes: published compiler (patch) 5.2-8.8 s wall, compilation stage 1.47-2.26 s;
   this branch 4.8-9.2 s, compilation 1.47-3.03 s (first edit of a session the slowest); the quietest pair: patch 5.24-5.56 s,
   general path 4.83-5.22 s. `dmb-equiv --all --ignore-debug --ignore-order` of the general path's output after the edits
   against a fresh `--no-daemon --no-cache` compile of the same tree: EQUIVALENT. Cargo tests `structural_change`,
   `six_session`, `revert_rebase`, `variant_spill`, `retained_output` pass.
5. Frontend queries (`file_decls`, `type_node`) and resources as queries lower the shared 9-11 s floor.
6. **Alternate bases and model recovery deleted (2026-10-26, compiler/one-path-state).** The retained model is now a
   function of the patch base's image: `RetainedGeneration::model_of` keeps the composed model when it encodes the base's
   image and otherwise decodes the image (accepted only when it re-encodes to the same bytes; 0.12 s decode + 0.12 s
   re-encode on the production image). That one rule replaces the model recovery after a release, the body-patch row
   ledger (`model_rows`/`model_anchor`/`rows_synced`) and the per-alternate models. Alternate patch bases
   (`DMB_PATCH_ALTERNATES`, `select_patch_base`) are replaced by the persisted state: when a full build replaces a base of
   other program text, the replaced base is written on a background thread to a spill file keyed by the variant and that
   text (`variant_spill::text_key`), and `admit` restores the stored base of the request's text (swapping out, and storing,
   a live base of other text) unless the edit is relative to the live base. Needs the compiler cache (`no_cache` off), as
   the daemon runs. Test `variant_spill_tests::lanes_with_different_declarations_build_on_their_own_stored_base` (each lane
   switch builds on that lane's base). Measured, production tree, interleaved hot daemons, per round body edit, string
   edit, appended proc, body edit, string edit: patch-path steps 4.2-9.1 s (step 1 compiler) against 4.6-8.4 s (this
   branch) apart from one loaded round; `dmb-equiv` of the chain's output against a fresh `--no-daemon --no-cache` compile:
   EQUIVALENT.
7. **Answers settled after lowering (2026-10-26, compiler/one-path-marks).** An admitted output's answer version, context,
   facts and mark are taken after the request lowered what it relowers (`Answered::settle`), not at admission: the
   answers and resource searches the relowered and appended units asked first are now part of the published mark, so the
   next request proves them too (before, a slot first asked after the mark was never compared). Appended-callable outputs
   are marked like any other (they were retained without marks). A decline on the answer world now says whether the
   world or the resource searches differ, and each request logs `native answer world: tree=... world=...`.
   A body edit after an append builds on it. (A measurement script that re-appended an edited proc at the end of its
   file moved that declaration after the appended one: the declaration order changed, the tree identity and answer
   world with it, and the edit correctly compiled whole.)


## Persisted dependency index, step 2 (2026-10-24, lane `compiler/dep-index`)

Measured first, because the 10-17 figure (345 s) was a loaded machine. A compile after the daemon was retired
(fresh `DMB_DAEMON_NAMESPACE`, one comment appended to a `.dm` file so the published pair is not current, shared disk
memos hot, 4 workers, production tree), compile stage times of `native stages` / `native compile`:

| | evicted session, warm OS file cache | evicted session, cold OS file cache | hot session (reference) |
|---|---|---|---|
| wall | 40-49 s | 94 s | 42 s (answers changed: full path) |
| input preparation | 1.3-2.4 s | 5.9 s | 1.3 s |
| frontend | 10-13 s | 33 s | 4.9 s |
| compilation | 21-26 s | 28 s | 11.4 s |
| ABI / lowering / initializers | 3.8 / 6.5 / 6.2 s | 7.3 / 7.7 / 7.5 s | 2.1 / 2.4 / 2.4 s |

The frontend is `DirectivePlanning` 2.2 s, `Expansion` 1.1, `DeclarationParsing` 2.3 and `TreeResolution` 4.7 (whole-program,
not persisted). Per-unit disk replay, CPU-seconds summed over workers (92.8k units): lowering `disk_reads_check` 9-12,
`disk_rebind` 4.7-5.8, `disk_decode` 1.2; ABI `disk_reads_replay` 3.0; initializers 10; domain versions issued 933k (12 s) and
1.3M tree resolves (22 s). The disk records already carry a `(Tree, version)` receipt, but it names the world the record was
*written* under, so a record admitted under any other world replays all its reads in every new process.

Landed: `dep_index.rs`. One record per (policy, world) in the shared compiler cache (stage 31; the cache's size and age caps
bound it, `DMB_DEP_INDEX=0` turns it off) holds the ids (hash of key and recorded reads) of lowering records whose reads were
proven current under that world; the world is the content-derived `Tree` domain version of the request's resolver
(declarations, scalar answers, procedure statics). A fresh session finds a record's id in the index and treats it as written
under the current world: its typed answers stand without resolving (domains the world fixes; engine catalogs and resource
searches are still checked) and its receipt names the world instead of one issued version per read domain. Measured, same
tree, evicted, index warm against `DMB_DEP_INDEX=0` on the same binary: lowering `disk_reads_check` 10.3 -> 2.5 CPU-s, lowering
disk lookup 18.3 -> 10.6 CPU-s, resolver memo hits 4.8M -> 1.9M, 89,974 of 92,836 records certified, none contradicted. The
output is byte-identical (same pair hash) to the index-off run and to a compile with an empty cache directory. Wall time did
not move (48.5 s against 48.8 s): the ABI replay (`abi.disk_reads_replay`) and the initializer receipts resolve the same 1.0M
queries and issue the same 933k domain versions, so the work only moved to whichever stage asks first.

Next slices, in order of what they remove: (1) ABI rows (`abi_disk.rs`) and initializer receipts take the same certificate;
the ABI wire needs a typed-answer sidecar like the compact lowering record, because its replay also records the reads into the
unit's receipt and a recorded read needs a `ResolvedMeaning`; (2) with all three stages certified the issued domain versions
and tree resolves vanish (about 34 CPU-s, 8 s of wall); (3) a persisted answer table keyed by the declaration delta against the
stored world, for the worktree switch where the world differs; (4) bulk persistence of directive planning, expansion and
declaration facts (about 5 s of the frontend); `TreeResolution` (4.7 s) needs the model persistence of the declaration plan.


## Persisted dependency index, step 3: ABI rows and initializer receipts (2026-10-24, lane `compiler/dep-index-abi`)

The ABI wire (`driver_facts/abi_disk.rs`, schema and cache version bumped) and the initializer wire
(`lowering_memo_wire_initializer.rs`, schema and key version bumped) now carry a typed-answer sidecar next to
their canonical reads: one `Option<PortableResolvedAnswer>` per read, aligned with `reads`. Their replays go through
`dep_index::replay_reads`. An id is hashed per scope (`Scope::{Lowering, Abi, Initializer}`, so the three stages share one
set per world without colliding); a record whose id the index holds for the provider's world takes the sidecar answer of
every world-fixed read (checked against the stored canonical bytes first) and resolves nothing for it. Every other read
resolves and compares exactly as before, and a record that replays clean is noted for the next session. `DMB_DEP_INDEX_VERIFY=1`
replays certified ABI and initializer records anyway and counts a differing read as `contradicted`.

Neither replay records its reads into a unit receipt any more. ABI: `BorrowedResolver` forwards `observes_reads()` and the
transparent receipt observer of the request's resolver, so the unit's `RecordingResolver` is transparent and the replay hands
it the admitted answers afterwards with `record_answer(.., None)` (no domain version is issued per read; the stored receipt
is judged by the answer oracle). Initializers: the replay resolves through the host unrecorded and the receipt is the replayed
answers plus whatever the modified-expression reissue read. One `DepIndex` is created per request in `runner_host.rs` and shared
by the lowering memo, the ABI transport and the initializer transport.

Measured (production tree, evicted session: own daemon namespace retired, one comment appended to a `.dm` file, shared disk
memos hot, 4 workers; the machine was loaded by other lanes, so wall times are noisy and the counters are the evidence):

| | step 2 (master 41dd15eb05) | step 3 |
|---|---|---|
| domain versions issued | 933k | 344k |
| tree resolves (tree_calls) | 1.325M | 726k |
| tree resolve CPU-s / version issue CPU-s | 29-34 / 12-17 | 17-20 / 4-9 |
| `abi.disk_reads_replay` CPU-s | 4.5 | 2.4 |
| compile wall, interleaved runs | 64 s, 91 s | 42 s, 61 s, 83 s |
| lowering stage | 12.8, 19.6 s | 4.6, 6.8, 8.1 s |
| index off (`DMB_DEP_INDEX=0`) | | 103 s, 933k -> 902k versions, 40 s lowering |

Not reached: the expected ~34 CPU-s. 185,378 of the 186,382 ABI reads (exactly two per unit, so presumably the mandatory `Ancestry` and `DeclarationChain` reads; not broken down by kind) and
25,937 of 71,204 initializer reads have no portable form (`PortableResolvedAnswer` covers scalars, values and symbols but not
`Symbols`, `Members`, `Member` or `Declaration`, whose payloads hold `ProcedureMetadata` and symbolic expressions with no
serde form), so they still resolve. The remaining 726k tree resolves are those reads plus the same reads of the lowering
records. The next step is a portable form of `DeclarationMeaning` (or a receipt that stores a canonical hash instead of the
typed answer for a certified read, which needs `Receipt`'s answer type to allow it); `Symbols` alone would not move the
number, since an owner's ancestry is shared by its units. Records are only noted when a replay passes, so a freshly computed row
certifies from the second compile after it was written; noting at stage time (its reads were just computed under the current
world) would shorten that to the first.

Proof: `cargo test -p dmbc` (1088 tests, new: `replay_reads_certifies_the_second_session_and_skips_the_world_fixed_resolves`,
`indexed_abi_rows_certify_in_a_later_session_and_prepare_identically`); `dmb-equiv --all --ignore-debug` of the indexed
evicted-session output against a cold `--no-daemon --no-cache` compile: EQUIVALENT; a `DMB_DEP_INDEX_VERIFY=1` run: 0 contradicted.


## Model persistence: a variant's patch base on disk (2026-10-24, lane `compiler/variant-spill`)

A variant (project, defines, compiler policy) keeps its last output as a patch base: the published image with its list rows
(`PatchImage`), the link answers (`PatchLink`: numbering, string contents, mob bindings, initializer code), the field records and the
source half (`OutputBase`: body roster, row lines, unit link footprints, inputs, archive, warnings, answer version). It is most of
what turns an edit into a body patch, and it is gone whenever a variant stash, an idle tier, a retire or a daemon exit drops it.
`variant_spill.rs` now writes it, one file per variant under `<cache root>/variant-spill/` (checksummed frames, the image raw and
verified against its digest, written aside and renamed), before each of those drops (`BuildHost::spill_patch_bases`, called by
`release_stashed_variants`, the compiler-artifacts tier, variant eviction, session release, retire, and a drop guard at daemon exit).
A base whose image is already stored is not written again. The directory is bounded by `DMB_SPILL_BUDGET_GB` (4) and
`DMB_SPILL_MAX_AGE_DAYS` (7) on every write and in the daemon's cache pass; `DMB_VARIANT_SPILL=0` turns it off.

The next request of the variant attaches the file (`attach_spill`, header only) and `admit` restores it lazily
(`restore_patch_base`) when the header's program text matches the request. Nothing is trusted: the admission compares the restored
source half with the request exactly as it compares a live one. What is not stored and how admission copes:
- unit symbolic records: a patch compares footprints only, so units are stored as footprint digests (`UnitBase::Digest`);
- the retained model: decoded from the image when an edit needs one (`RetainedGeneration::model_of`);
- the expanded program text: row source lines are stored (`RowLines`), numeric default edits are not admitted on a restored output;
- the answer marks: a restored output proves its answers from `AnswerFacts` (declarations identity, answer world, every resource
  search with its answer hash; `QueryDb::answer_facts`, `prove_facts`). Its version and facts are retaken after the proof, and
  no marking is made for an output restored or patched from a restored one (the table of this process is not a complete record).
  A declaration edit therefore compiles whole, as before.

Measured on the production tree (pool-c2, machine shared with other lanes, so only ratios mean something; a body constant edited
before each compile): with the stash dropped under pressure the master compiler recompiled the dropped variant whole (test 89-96 s,
game 79-175 s), while the same drop with the spill restored it (restore of a 104 MB image 1.6 s, whole compile 60 s of which startup
and ABI preparation were 23 s under heavier load); a stash still resident patches in 10-20 s either way. Files were 123 MB (game) and
164 MB (test), written in 2-3 s.

Proof: `cargo test -p dmbc` (new: `variant_spill_tests` through the real request pipeline, restore after release, moved lines and new
strings, declaration edit, damaged/truncated/foreign files, retire and idle pass; `facts_prove_a_stored_output_in_a_table_that_starts_empty`),
`dm-link` and `byond-dmb` unit tests for the restored tables and row image.

Daemon restart (own namespace, retire between steps, same output directory): after game 70 s and test 153 s whole compiles, a
retired daemon stored 123 MB and 164 MB; the restarted daemon restored them in 0.7 and 0.8 s and compiled the edited game in 28 s and
the edited test in 33 s (a whole compile after a restart was 70-190 s; 280-310 s on a cold file cache). `dmb-equiv --all --ignore-debug`
of each restored-and-patched output (game, test) against a cold `--no-daemon --no-cache` compile of the same tree: EQUIVALENT.
The stored `generated_outputs` input record names the output location, so a request that writes elsewhere (another
`--artifact-directory`) is declined by admission and compiles whole. Remaining cost of a restored patch is the frontend
and startup/ABI preparation (the next lanes: persisted frontend facts, dependency index). `cargo test -p dmbc` 1096 passed.
## Persisted dependency index, step 4: portable declaration answers and stage-time certification (2026-10-24, lane `compiler/dep-index-3`)

Broken down first (`DMB_DEP_INDEX_KINDS=1` adds the untyped reads by query and answer kind to the `native dependency index` line):
all 185,380 untyped ABI reads were `Ancestry -> Symbols` (92,690) and `DeclarationChain -> Members` (92,690), and all 25,937
untyped initializer reads were `Ancestry -> Symbols`. Nothing else.

Landed:

- `dm_ir::PortableMeaning` (`dm-ir/src/portable_meaning.rs`) is the serde form of a `DeclarationMeaning` that the declaration
  chunk facts already had privately in `dm-tree/src/chunkfacts.rs`; it moved to dm-ir (chunkfacts uses it, wire layout
  unchanged) and `PortableNames` says whether a decode checks spellings against a symbol table. `PortableResolvedAnswer` gained
  `Symbols`, `Members`, `Member` and `Declaration` (an opaque inherited base keeps its owner and type knowledge);
  `capture_declared()` produces them and `capture()` keeps producing the scalar forms. `restore()` is now fallible. A restored
  answer is only ever used after its canonical bytes equal the stored ones, so the form carries no authority of its own.
  Not portable (still resolved): procedure statics and retained procs.
- ABI rows, initializer records and compact lowering records store `capture_declared()` answers (schema numbers bumped, so one
  recompute). A record too large with them falls back to scalar answers. The compact lowering record restores a compound answer
  the first time a certified read uses it (`VerifiedAnswers`), not in `preflight`; scalar answers are still checked at decode.
- Certification at stage time: `dep_index::staged()` notes an ABI row and an initializer record the moment it is computed
  (its reads were just resolved through the request's provider, so they are current under its world), and the compact lowering
  record is noted in `DiskWriter::queue_compact` with the id `encode_with_id()` computed. A new row therefore certifies in the very
  next compile instead of the second one.
- `CurrentReads::for_host` compared `&dyn Resolver` with `ptr::eq`, which includes the vtable; one provider type has a vtable
  per codegen unit, so the certified handoff to `disk_admission` failed and every read was re-resolved and re-versioned there
  (29 of 65 sampled `domain_version` calls). It compares the object address now (`ptr::addr_eq`).

Measured (production tree, evicted session: fresh daemon namespace, one comment appended to a `.dm` file, 4 workers, a cache
directory warmed by one earlier compile of the same binary; the machine was loaded by other lanes, wall times are noise, the
counters are the evidence):

| | first compile (cold cache) | evicted session, index on | evicted session, `DMB_DEP_INDEX=0` |
|---|---|---|---|
| domain versions issued | 933,280 | 343,663 | 901,733 |
| tree version issue calls | 1,325,294 | 726,091 | 1,296,873 |
| ABI reads typed / untyped | 0 / 0 (92,690 rows staged) | 186,384 / 0 | n/a |
| initializer reads typed / untyped | 0 / 0 (10,091 staged) | 71,201 / 0 | n/a |
| records certified (lowering / ABI / init) | 0 | 89,976 / 92,690 / 10,091 | n/a |
| compile wall | 154 s | 109 s | 191 s |

Index-on against index-off on the same cache and binary: issued versions 901,733 -> 343,688 and tree issue calls 1.297M -> 726k
(the earlier slice's 344k / 726k figure is what the vtable fix restores). `DMB_DEP_INDEX_VERIFY=1` replays every certified ABI and
initializer record and compares each stored answer: 0 contradicted over 92,690 + 10,091 records, lowering 0. Output: the pair hash
is identical in every run (also against a cold `DMB_DEP_INDEX=0` compile with an empty cache), the DMB and RSC are byte-identical,
and `dmb-equiv --all --ignore-debug` reports EQUIVALENT. `cargo test -p dmbc -p dm-ir -p dm-tree`: 1087 + 83 + 327 pass (new:
`declaration_chains_round_trip_through_the_wire_with_identical_canonical_bytes`; `indexed_abi_rows_certify_in_a_later_session...`
now expects certification and zero untyped reads in the second session).

What still issues versions (traced by sampling `domain_version` callers on the indexed compile): class projection prefetch and
initializer classification record their reads through `RecordingResolver::resolve`, which issues one version per read domain
(about 340k of the remaining calls); neither replays a stored row. Directive planning and input scan (item 2) were not changed:
the directive and expansion records are already persisted by content (`DiskExpansionMemo`, stage 4/1), and what remains is the
sequential replay of 5,956 directive lookups on the planning thread (`native directive lookups: disk=` 1.6 s idle machine,
3.7-6.3 s loaded), not missing persistence; moving it needs a parallel pre-decode keyed by the previous plan's regions.

## Frontend queries, step 3 (2026-10-25, lane `compiler/frontend-queries`)

What a hot one-file edit used to cost in the frontend (production tree, resident daemon, quiet machine): directive planning 0.57 s
(full replay, or 0.11 s for a directive-free leaf file through the single-file edit path), expansion 0.3 s, declaration parsing
0.7-0.9 s (of which 0.5 s was the client pipe: a progress line per 8 chunk results stalled every parse worker), origins 0.15 s,
tree resolution 0.04 s for a body edit and 0.7-1.1 s for a declaration edit, body indexing 0.1 s.

**What landed**

- *Source changes are a database query.* `QueryDb::revise` keeps a log of what each revision changed or removed
  (`RevisionChange`, 64 requests) and implements `dm_preprocess::SourceChanges`: `revision()` is a token naming the database
  and its revision, `changes_since(token)` is the union of every later request's changed sources, or `None` when the log does
  not reach back, the token is another database's, or a restart renumbered it. The provider the frontend reads
  (`PreparedSourceProvider::with_changes`) serves both through `SourceProvider::{revision, changes_since}`, and a plan records the
  revision it was made at. The O(files) comparison of every source against the previous plan is gone.
- *The ordered directive pass is memoized by include subtree.* Every include subtree it visits leaves a `SubtreeRecord`
  (`regions/plan_trace.rs`): the occurrences, regions and ordered items it made (as counts; positions live in the plan's
  `PlanTrace`), the pass state it started in and ended in (macro environment with an incremental order-independent
  fingerprint, open conditionals, `FILE_DIR` stack, `#pragma multiple` set), every include-once decision, the files it read
  and the dependencies it added. Two ways to use the previous plan, one result (`plans_equal`, unit tests and
  `DMB_FRONTEND_VERIFY=1` check it against a full pass):
  - *Patch* (`regions/plan_patch.rs`): with the change log, only the outermost changed subtree of each changed file is planned
    again, from its recorded start state; it replaces the old subtree when it visits the same files, reads the same includes
    and ends in the same state (early cutoff: nothing after it can differ, so no later position moves). Otherwise `None`.
  - *Adoption* (`adopt_previous`): the ordered pass itself adopts every subtree whose files (same text), start state, include
    context and include-once decisions are unchanged, copying its occurrences, regions and items renumbered; the others run.
    A manifest edit or a `#define` that changes the state every later subtree starts from takes this path.
- *Expansion copies what the plan copied* (`regions/reuse.rs`): a region that is a verbatim copy (the plan says which, and a
  post-pass finds the manifest's own regions that equal the previous ones) keeps its text, receipt and origin rows, moved in
  runs; only the other regions go through the expansion memo. Admission keys travel with the regions.
- *Smaller passes that no longer visit everything*: the source index is reused for a patched plan; origin and body lookups
  follow a row hint and a file hint (`partition_point_near`); the symbol table updates by delta when a few leaves changed; a
  stored declaration is not published again; whole-owner callable certificates (read by nothing in a build) are computed when
  asked; the progress line per 8 chunks became a time-driven one (250 ms).
- *Deleted*: `DMB_FRONTEND_REVISION` (`RevisionMode`), `plan_regions_edit`, `expand_regions_edit`, `RowEdit`/`spliced`.
  `DMB_FRONTEND_VERIFY=1` replaces the verify mode.

**Measured** (pool-c2, interleaved A/B: the published compiler and this branch's, each with its own resident daemon started from
a real compile, every source state compiled by both in alternating order; stage times of the request log; the machine was shared
with other lanes, so a round with a loaded machine is dropped from the ranges):

| One-file edit, hot | frontend before | frontend after | request wall before | request wall after |
|---|---|---|---|---|
| body edit in a file with directives | 1.7-2.1 s | 0.31-0.36 s | 5.3-6.4 s | 3.9-4.4 s |
| body edit in a directive-free file | 1.06-1.18 s | 0.29-0.32 s | 4.4-4.9 s | 3.7-4.0 s |
| declaration edit (added var, then one default) | 1.85-1.98 s | 0.88-0.97 s | 5.6-6.6 s | 4.4-5.0 s |
| `#define` edit | 4.3-6.8 s | 4.1-4.9 s | 17-20 s | 17-21 s |

A `#define` edit changes the state every later include subtree starts from, so the ordered pass replays them (the same work as
before, minus the expansion rows it moves); its request is dominated by the full relowering the compile stage does ("program text
outside bodies changed"), not by the frontend.

Where a hot leaf body edit spends its 0.3 s now: plan 0.01 s, expansion 0.03-0.08 s, source index 0.0, declaration parsing
0.11 s (leaf claims 0.07 s, one chunk parsed), origins 0.07 s, tree 0.04 s, body indexing 0.07 s.

**Equivalence** (production tree; the same sequence in the production world and the `-DCIBUILDING -DCITESTING` world: cold, body
edit, body edit adding a reference, added var, changed default, added proc, added type, `#define` edit, then the reverts): the
incremental output of this branch has the same pair id, `.dmb` hash and size and `.rsc` hash as the incremental output of the
published compiler at all 22 steps; against a cold `--no-daemon --no-cache` compile of the same source the pair id is identical
for the body edits and every revert, and `dmb-equiv --all --ignore-debug --ignore-order` says EQUIVALENT at all 22 (the
declaration, proc, type and define steps differ from a cold compile in table order only, as the append numbering does in the
published compiler). `DMB_FRONTEND_VERIFY=1` on the production-world sequence logged "incremental plan equals the full plan" and "reusing
expansion equals the full expansion" on every request that had a previous plan, and no mismatch.

**Not done, and why**

- `file_decls`, `type_node` and `tree_group` as database queries. The tree is dense: member ids follow declaration order, so
  a spliced declaration renumbers every later member and the splice, the dependency graph capture and the demand-token carry
  each walk all 342k members (0.13-0.4 s each). A key-based `tree_group` needs the stable-id tables of step 5 first.
- Deleting the demand-token carry and selection pruning. `issue_domain_version` still issues 109k domain versions per request
  (`native domain memo: issued=...`) and their consumers compare tokens across requests; without the carry every token changes
  and everything those versions guard is redone. They go when the remaining domain-version consumers move to answer hashes
  (step 4's last deletion). The carry itself is 0.13-0.28 s of a declaration edit.
- Declaration chunk cells (parse 0.11 s, origins 0.07 s and body indexing 0.07 s still visit every chunk or declaration).


## Domain-version tokens are content digests (lane `compiler/shared-store-4`, 2026-10-25)

A domain version (`Resolver::domain_version`, a `(ReadDomain, u128)` receipt) certifies that every read recorded under that
domain still has its recorded answer. The owner-scoped tokens used to come from process-wide counters, one number per issued
input state, so two sessions (two worktree roots, the test variant) with identical declarations held unequal tokens and nothing
that stored a token (rebound lowering records' `versions`, the domain memo, name-demand receipts, `MetadataDependencies`) could be
shared by content.

**Contract.** `token = xxh3_128(tag, artifact key, canonical encoding of the exact input state the token certifies)`
(`dm-tree/src/token_digest.rs`: every variable part length-prefixed, every optional part with a presence byte). A token changes
**iff** the encoded state changes, up to the 128-bit digest width:

* *Equal state, equal token* in every session and after every restart (symbols are text hashes, so no session-local id enters).
* *Different state, different token.* The encoding covers every field the artifact's `PartialEq` compares, because the old
  issuer reused a counter value exactly when the store's exact-read replay found an equal state. Nothing was added to or removed
  from the answers; only the name of an equal state changed from "the number the first session drew" to "its digest".
* A state that returns to an earlier value (A, B, A) returns the earlier token. That is sound: a recorded read under the token
  was computed from state A and still holds in state A. The counter issued a fresh number there and caused a spurious miss.
* Chains stay chains: a name's token at a type includes its parent's token (`parent_certificate`), so an ancestor change moves
  every descendant's token, exactly as before.

| Token | Digest of | Where |
|---|---|---|
| callable (whole owner, demanded selection, override chain, presence) | key, local members (key, definition, content (override chains only), metadata fingerprint, predecessor), engine intrinsics, parent token, both completeness gates | `owner_metadata/callables.rs`, `demanded_selections.rs` |
| variable | key, ancestors, parent token, local members, intrinsics, gates | `owner_metadata/variables.rs` |
| hierarchy | key, ancestry path list (the domain version is that digest shifted left with the hierarchy-certified bit) | `owner_metadata/hierarchy.rs` |
| member-name / selector | key, presence flag / selector bits | `demanded_selections.rs` |
| uniqueness certificate | key, reduced slot, non-unique flag, completeness | `resolver/storage_uniqueness.rs` |
| procedure static layout | procedure identity and every declaration's canonical bytes | `procedure_static_layout.rs` |

Content-insensitive selections keep ignoring `content` (the selection kinds below 6 pass 0), because their recorded reads never
depend on it; that is part of what the token certifies and unchanged.

`ReadDomain::persistent_version` is unchanged: these domains still never authorize a disk record. A digest could, but the
classification also records that the *host* tied the answer to process-local facts (fallback receipts, catalog issuers), so
lifting it is a separate decision.

**Still counter-issued** (process-local, not per-session-state): scalar-artifact certificates
(`constant_resolution_artifacts`), callable-fallback receipts (`runner_facts_callable_fallback`), engine provider and catalog
issuers (one per captured engine snapshot, shared by every session of the engine), `query_db` ids. Each certifies an admission
event, not a content state; converting them needs the transitive reads of the artifact in the digest.

**Consumers that assumed a counter.** `EngineResolverHost` packed a tree token into the high half of a `u128` next to a 64-bit
provider half (`(base << 64) | provider`, and `u64::try_from(token)`), which silently declined every version once tokens were
128-bit digests (five `dmbc` tests caught it). `engine_host::compose_version(base, tail)` now digests the pair; the catalog,
variable-negative and callable sites use it. `variable_negative_tests` and `owner_domain_tests` assert against it.

**Measured effect** (shared-store probe, requested-live GB; roots A and B are copies of the tree, B with comment-only edits, so
their outputs are byte-identical): A 6.28 / test +3.74 / B +1.94 before, A 6.60 / test +3.38 / B +1.87 after (one probe differs
from another by about 0.15 GB). The lowering `versions` list (124 MB, the largest B owner) is gone from B's growth because a
rebound record's list now equals its predecessor's and is shared. The rest of the owners the tokens were meant to unlock
(`domain_memo` 57, `MetadataDependencies` 59, the per-tree demand token map in `RetainedMetadata`/`demanded_selections` about
50, all of them per-tree caches keyed by selection) are caches of a pure function of the tree, not stores of content, so equal
tokens do not let two trees share them: sharing needs a tree-state identity to key a whole-cache share on, or a cheaper
representation, and is not done here.

## Shared output images (same lane)

The encoded `.dmb` a session retains for splicing (`byond_dmb::dmb::codec`, about 70 MB) is interned by content in a weak
daemon-wide pool (`dmbc/src/output_pool.rs`, installed through `byond_dmb::dmb::set_image_interner` by
`shared_store::activate`; `DMB_SHARED_STORE_PRIVATE=images` keeps it private). The writer hands every finished image to the
pool before any holder (`Generation`, the list-row encoding, the patch base) clones it, the digest is the one the writer
already computed, and a hit is decided by the bytes. Two sessions that publish equal outputs (a second worktree at the same
commit) retain one image; unequal outputs (the test variant) share nothing.


## Test variant as an increment over the game build (design, 2026-10-26)

**Today.** The unit-test world is a define set (`-DCBT -DCIBUILDING -DCITESTING -DDEBUG`; `CIBUILDING` defines `UNIT_TESTS`) on the
same `fluffstation.dme`. `runner_host::switch_variant` stashes the define-dependent state and the test build retains its own copy of
nearly everything: about +3.5 GB over the game session (audit 2026-10-26: link relocations 100-300 MB, codec output buffers 75,
`OutputBase` 145, lowering leases 160-440, lowering rebinding 150, directive plan 137, initializer classification 119, ABI artifacts
81, `RequestAnswers` 67-80, preprocessor plan items 119, joined text 60). Two things make it a near-duplicate rather than an
increment: (1) every per-unit record is admitted under the answer world, which is keyed by the whole `Tree` domain version, and the
test tree differs from the game tree (about 11k extra test bodies, 109 files with `#ifdef UNIT_TESTS` guards), so no game record's
world certificate holds and every answer is asked again; (2) initializer, map and modified-instance lowering branch on `DEBUG`
(`modified_initializers.rs` `source.ops`, `map_artifacts.rs` `ops`), so their records differ even where the source is equal.
Procedure lowering is already `DEBUG`-independent: the memo key carries `facts_policy` without the `DEBUG` byte and debug ops are
selected at link.

**Target.** A test build after a game build of the same tree costs at most 1 GB more and compiles as an edit of the game build:
every unit whose reads are equal in both worlds is the game unit (one record, two leases), and only units that read something the
defines change (guarded bodies, the extra test types, answers that name them) are computed for the test variant.

**Steps** (each lands alone, proven by `dmb-equiv` against a fresh `--no-daemon` compile of both variants and the six-session
interleaving; memory by `bench/shared_store_probe.sh` game then test):

1. *Answers keyed by what they read.* An `answer(read)` already hashes its value; admission of a stored unit should compare the
   unit's recorded answers (per-answer, as `prove_against_base` does for the retained output) instead of requiring its world
   certificate to equal the request's `Tree` version. With content-digest domain tokens (shared store part 4) two sessions on
   different trees that give equal answers to a unit's reads hold equal tokens, so the record is admitted and claimed by both.
   The dep index's world key (`dep_index.rs`) becomes a hint: a record whose world differs is checked by its answers, not
   replayed from scratch.
2. *`DEBUG`-independent initializer, map and modified-instance lowering.* Lower them without `DbgFile`/`DbgLine` and add the
   debug ops at link from the positioned code (`PositionedCode` already carries origins), as procedure bodies do; the memo and
   classification keys then use `facts_policy`. The test variant reuses every game initializer whose reads are equal.
3. *Shared per-variant indexes by content.* The directive plan, preprocessor plan items and joined text are per-file
   functions of (file bytes, start state); key them by that pair in the shared store so the two variants share every file whose
   start state is equal (the files before the first `#ifdef UNIT_TESTS` that matters, and every file whose guards do not change
   its state). `OutputBase`, link relocations and output buffers are per output and stay per variant, but the test variant's can
   be stored as a delta over the game variant's (chunked image, roster delta; see retained_frontend.md "What is left").
4. *Measure*: test-variant extra (target <= 1 GB) and the warm test build after a game build (target: the time of a
   declaration edit of the size of the define's effect, not a full compile).

**Coordination.** A DM-side lane reduces `#ifdef UNIT_TESTS` guards in engine code so fewer game bodies differ; it records its
progress here. The compiler side does not depend on it: steps 1-3 share whatever is equal.


## Domain versions to answer hashes (step 4's last deletion; started 2026-10-26)

Where versions are still issued, measured with a sampled caller probe (production tree, 4 workers): a hot body edit in a
session issues about 250 (ABI admission); a fresh-session full compile issued 909k domain versions (`issue_s` 8-10 CPU-s)
plus 1.30M tree version calls (`tree_s` 17-19 CPU-s). By caller, the full compile's issues were: stored lowering records
from disk (`lowering_memo_wire::current_reads` computing the current version of every read domain, and `transparent_reads`
covering reads by those versions), about 60 percent; the ABI and initializer receipts' recording resolvers
(`dm_session::reads` recording a version with every read: initializer classification, the ABI evaluator, non-text capture),
most of the rest; dependency-index replays a little.

**Slice 1 (2026-10-26, compiler/answer-hashes-1): lowering records under the answer table.** In a session with a query
database every stored lowering record is proven by the answer table instead of domain versions: `lookup_record` asks the
`RequestAdmission` oracle only (`ReceiptAdmission::has_oracle`; no `matching_domains`), and a compact record from disk is
admitted by `answered_reads` (each recorded answer's hash must be the table's current one; the typed answer is then taken
from the record without resolving) with no `CurrentReads::versions`, no version in the observer's record and an empty
version list in the promoted resident record (`CurrentReads::answered`). Records keep their stored versions on disk for
processes without a table. Measured, fresh daemon per build, the published compiler against this branch, interleaved:
full compile 30.6 / 35.6 / 36.0 s (compilation stage 17.5 / 21.3 / 20.6 s) against 27.1 / 32.9 s (15.3 / 19.1 s; a third,
loaded, 58.7 s); versions issued 909k -> 345k, `issue_s` 8.2-9.9 -> 2.6-3.8 CPU-s, tree version calls 1.30M -> 0.74M; hot
body edits unchanged (250 issued, 3.9-4.7 s). `dmb-equiv --all --ignore-debug` of the daemon output after the edits against a
fresh `--no-daemon --no-cache` compile: EQUIVALENT (two rounds).

**Slice 2 (2026-10-26, compiler/answer-hashes-2): ABI and classification receipts record no versions under the table.**
`dm_session::RecordingResolver::with_versions(resolver, false)` records reads with no domain version; the ABI evaluator's
recorder (`abi_artifacts::prepare`) and the initializer classification recorder use it when the session has a query
database (their admission already takes the answer table as oracle). Measured as slice 1, slice 1 against this branch:
versions issued on a fresh-session full compile 345k -> 112k (`issue_s` 3.4-4.5 -> 0.9-1.2 CPU-s), on a hot body edit
250 -> 1; tree version calls 739k -> 458k, but their CPU time rose (14-16 -> 24-26 CPU-s: the answers are now resolved
through the tree's own certificates), so the compile is unchanged within noise (compilation stage 19.4 / 22.1 s against
18.6 / 23.8 s; body edits 1.6-1.9 s against 1.4-1.8 s). `dmb-equiv` against a fresh compile: EQUIVALENT, three rounds.

Remaining issuers on a fresh-session full compile after slice 2 (caller probe, 1/64 sampled): the engine host's own
issuance (`issued_domain_version` through the scalar snapshot) for the receipts that still record versions, and the class
projection's retained owners (`class_projection::retained`, a `RecordingResolver` over the `SemanticTree` whose receipts are
admitted by `visit_explained` against the tree with their versions: about 340k tree version calls). The class projection
reads the tree, not the engine host the answer table answers for, so it needs a tree-level answer table (or to read
through the request's table) before its versions can go.

**Slice 3 (2026-10-27, compiler/answer-world-1): class projection owners proven by the answer table.** `ClassProjections`
takes the session's query database (`with_answers`, set by the build host); when the request's answers are bound to the
projection's own tree (`QueryDb::answers_bound_to`, pointer equality with the tree `begin_answers` bound), each owner's
stored receipt is admitted through a `ReceiptAdmission` with the table as oracle and its reads are recorded with no
domain version (`RecordingResolver::with_versions(tree, false)`). The projection resolves through the tree, every other
stage through the static resolver, and the table holds one answer per query for all of them: `DMB_QUERY_VERIFY=1`
re-resolves every shared answer through the asking stage's resolver and found 0 mismatches over a fresh compile and two
added-type edits. Measured, production tree (`rootA`), 4 workers, fresh private daemon per arm with a warm disk cache,
then three added-type edits (each runs the projection: the program text outside bodies changed): fresh-session full
compile 63.9 s against 34.4 and 36.5 s, `initialization` 8.6 s against 3.4-3.5 s, tree version calls 474k against
111-122k (`tree_s` 38.9 against 0.8 CPU-s); added-type edits 16.6-26.4 s (initialization 2.2-4.3 s) against
14.2-18.1 s (1.9-2.2 s). `dmb-equiv --all --ignore-debug` of the daemon output after the edits against a fresh
`--no-daemon --no-cache` compile: EQUIVALENT. What still issues versions (caller probe, 1/64 sampled, fresh daemon): the
first request of a fresh daemon runs on the one-shot memo, which has no query database (about 112k issues: the lowering
records' resident promotion computing current versions, the ABI recorder of the initializer binding, the initializer
assembly and resource recorders); on an edit about 166 (`startup_allocation::authored_call_availability`, modified
instances). A trial with every recorder unversioned (all receipts proven by the table or by exact replay) issued 1 version
per request at equal speed, so the next slice removes the versioned path instead of converting recorders one by one.

**Slice 4 (2026-10-27, compiler/domain-version-out): domain versions deleted.** `Resolver::domain_version` is gone,
and with it every issuer and every consumer of a version:

- *Recording and admission.* `RecordingResolver` and `ObservationLedger` record answers only (no version argument, no
  `domain_receipts`, no versioned mode); `ObservationHost` has no `version`/`version_for_admission`;
  `ReceiptAdmission` keeps no version cache and proves a receipt by the request's answer table when it has one (`with_oracle`)
  and otherwise by exact replay; `certified_domains`, `matching_domains`, `CertificateDelta` and the version branch of every
  consumer (ABI admission and scheduler, lowering resident/disk/partial admission, compact and wire records,
  `CurrentReads`) are deleted. Store APIs still carry an always-empty version list (removed in the next lane).
- *One identity remains.* `Resolver::answer_world` is the old `Tree` domain version under its own name, computed exactly as
  before at each layer (tree: declarations identity; scalar snapshot: its issued tables; engine host: configuration, runtime
  policy, pinned source trees, callable exclusions; static resolver: the underlying world and the static inventory; memo,
  resource and recording resolvers forward it). It keys answer carrying (`QueryDb::begin_answers`) and the dependency index.
- *Every request has an answer table.* The one-shot memo of a fresh daemon's first request (and of `--no-daemon`) gets a
  request-local `QueryDb` (`ProcedureMemo::answers`), shared by its ABI and initializer stores.
- *Issuers deleted.* dm-tree: owner hierarchy/callable/variable selection certificates, demanded selections and the
  demand-token carry (the change set is still classified for `change_since`), storage-uniqueness certificates, scalar
  certificates, procedure-static layout tokens and `token_digest`. dmbc: the engine host's catalog, callable, scalar-owner,
  negative-variable and captured-declaration issuers, its domain memo, the callable-fallback receipt store
  (`runner_facts_callable_fallback.rs`) and the provider/catalog issuer counters.
- *One behavioural rewrite.* The engine host's pinned variable-absence proof compared the coverage source's demanded-name
  token with the current tree's; it now requires the two trees to give the same `Ancestry` and `HasMemberVar` answers. A
  tree without the old token issuer (a test-only construction) used to answer `Unsupported` for an uncaptured name on a
  covered owner and now answers `Missing`, as every production tree already did.

Measured, production tree at this lane's base (the lane's worktree as compile root), 4 workers, fresh private daemon per
arm, both binaries warmed once so their disk caches are hot; base = this lane's merge base, built the same way. Fresh
daemon first compile 38.9 s (base) against 32.7 s; added-type edits (full in-session path, 8 per arm over two rounds and a
warm-up) median 16.97 s against 16.91 s; body edits (12 per arm, three interleaved rounds) median 5.64 s against 5.87 s
(+4.1 %; the per-round medians alternate: 5.04 / 5.27, 6.10 / 5.95). Versions issued per request: about 112k on a fresh
daemon's first compile and 166 per edit before, none after (the counter is gone with the issuers). 6.9k lines deleted.
`dmb-equiv --all --ignore-debug` against a fresh `--no-daemon --no-cache` compile: EQUIVALENT after body edits plus a new
file in a resource search folder, and after two added-type edits and a default edit under `DMB_QUERY_VERIFY=1` (0 answer
mismatches). `cargo test` over the workspace passes; tests whose subject was a version or certificate are deleted or
rewritten to assert answers.

**Slice 5 (2026-10-27, compiler/version-plumbing): the empty version lists removed.** Every store API that still carried
an always-empty `(domain, version)` list loses it: dm-session variants, observed artifacts, storage views, `insert_*`,
`rebind_with_qualified_receipt`, validate/charge callbacks; dmbc publication/ABI/initializer/map/lowering stores, symbolic
records and admissions, `ResidentPromotion`, and every heap-census charge. Persisted wire records keep their `versions`
field and are written with an empty list at the encoder (`queue_disk`, `queue_selections`, `queue_compact`,
`remember_executable`, `remember_failure`), so the disk format is unchanged. 125 files, -351 lines net. Speed (production
tree, own daemon per arm, two interleaved rounds against compiler/memory-1, busy machine): body edits median 6.14 s against
6.43 s. `dmb-equiv --all --ignore-debug` against a fresh `--no-daemon --no-cache` compile: EQUIVALENT (body edits + a
resource-folder change). This lane also carries compiler/memory-1 (bounced by the train on a census test that expected the
old relocation HashMap's unknown bytes; the test now asserts the dense slice is fully known).

## Design option: the include spec as the project input (2026-10-27, lane `tools/generated-dme`)

Not built; recorded for the query-core work. `fluffstation.dme` is generated now (`tools/build/gen_dme.py` from the files on disk and the
ordering spec `tools/build/dme_spec.txt`: `scan` roots, `skip`s, `first`/`last` groups, `before` rules, each with its reason; the
order dependences were found by compiling the generated order against the old hand order and comparing with dmb-equiv,
`tools/ci/dme_order_equiv.sh`). The `.dme` stays on disk because DreamMaker, DreamChecker, the analyzer and CI read it.

dmbc could take the spec directly instead of parsing the generated manifest: the `project` input row would be the spec text plus the
directory listings of the scan roots (names only), and the manifest order a query over them (`manifest_order(spec, listing)`, the
same stable topological sort). What it would buy:

* A file added or removed changes one listing entry, not a 5,900-line manifest whose text the frontend diffs region by region today
  (`program text outside bodies changed` declines incremental output on any manifest edit, which is why a lane that only adds a file
  pays a structural change).
* The order rules become typed edges the frontend can check: a macro use before its `#define` (what `gen_dme.py --check` reports
  heuristically) is visible exactly in the preprocessor's expansion facts, so the spec could be verified by the compiler instead of a
  token scan.
* The include position of a file stops being an input of every file after it: today's `.dme` order is a total order, while the spec
  only orders what genuinely depends on order (macros, the definition precedence of a proc defined twice on one type, global
  initializer order); everything else could compile in any order, which the per-file queries already assume.

What it costs: dmbc must reproduce `gen_dme.py`'s sort byte for byte (or call it) so DreamMaker, which still reads the `.dme`, sees
the same order; a disagreement would be a native-vs-DreamMaker difference the CI cross-check (`tools/ci/dm_equiv.sh`) catches. Keep
the `.dme` either way.


## `#define` edits: re-plan only the include subtrees that read the changed macros (step 5, started 2026-10-26)

An include subtree's directive interpretation depends on the macros its directives read (`#if`, `#ifdef`, `defined()`,
directive-memo hits) and write (`#define`, `#undef`), not on the whole incoming environment. Each `SubtreeRecord` now keeps
those names (`tested`); the ordered pass tracks how its macro environment differs from the previous pass's at the same
point (`EnvDelta`, at most 64 bindings, by content and definition site) and adopts a subtree whose other incoming state is
equal and whose tested names are outside the delta, with the delta applied to the environment of every copied segment,
to its outgoing state and to its carried records (`DirectivePass::carried_delta`, `MacroEnvironment::apply` /
`delta_from`). A rebased region is not mapped to the previous one, so its expansion is proven again by the macros it
reads (the expansion memo). Tests: `manifest_changes_renumber_adopted_subtrees_or_decline_them` (a manifest `#define` edit
now adopts the three subtrees that do not read it) and `a_define_edit_reruns_only_the_subtrees_whose_directives_read_it`,
both comparing every plan and expansion with a full pass.

Measured, production tree, `BAD_INIT_SLEPT` (defined in `code/defines/base/_atoms.dm`, read only in two bodies) edited twice
per round, interleaved against the published compiler: subtrees adopted 10 -> 5872 (state declines 5944 -> 0); the
request was already a body-level patch on both (4.6-7.9 s against 5.3-6.3 s, frontend 0.9-1.5 s on both): 5917 regions
are still expanded again (memo-verified), which is where the frontend time of such an edit goes. `dmb-equiv` of the
output after the edits against a fresh compile: EQUIVALENT, two rounds.

**Rebased regions keep their expansion (compiler/test-increment-2).** `PlanReuse::rebased_regions` names, for every region
of a rebased subtree, the previous region and the macro names whose bindings differ; `expand_regions_reusing` copies the
previous expansion when its recorded macro reads (`ExpansionRecord::reads`, which include names read while absent) name
none of them. Same measurement: regions expanded again 5917 -> 30-32 (13174 reused); frontend of the edit 1.0-1.1 s in the
quieter round against 2.1-2.3 s for the previous slice (the other round was loaded on both sides). Test
`a_new_macro_used_in_adopted_text_expands_that_text_again`. `dmb-equiv` against a fresh compile: EQUIVALENT, two rounds.

**Tried and taken out: starting a new define variant from the active variant's frontend.** `switch_variant` seeded the
test world's semantic state with the game world's last frontend, and the ordered pass adopted 4660 of its include subtrees
(rebased) with 11572 regions' expansions reused. Measured (production tree, game then test world in one daemon, interleaved
against the published compiler, `dmb-equiv` EQUIVALENT against a fresh test-world compile): the test world's frontend took
7.4 s against 6.0 s (14.0 against 9.5 in a loaded round) and the memory probe showed +3.18 GB for the test world against
+3.04 GB: the rebased segment environments cost 226 MB (+182) where the shared regions saved about 150 MB, and the disk
expansion memo already answers a fresh test world's regions. Kept from it: `DirectivePlan::defines` (a plan of other
defines is never a base for the changed-files patch) and the per-pass cache of rebased environments (consecutive segments
share one), which `#define` edits use. Seeding needs environments rebased as an overlay (a binding delta over a shared
map) instead of materialized maps before it pays.

**Initializer, map and modified-instance code is `DEBUG`-independent (same lane).** Their lowering always emits
`DbgFile`/`DbgLine` (`initializer_lowering`, `map_artifacts`, `modified_initializers`: `ops: true`) and a build without
`DEBUG` strips them when the words are wired (`symbolic::debug_strip`, as for procedure bodies); the initializer disk
transport is keyed by the facts policy (`BuildHost::procedure_memo` takes it), so the game and test worlds share those
records. Checked against the compiler before the change: 416 fixture compiles (`fixtures/*.dme`, `lowering/`, `native/`,
`native_compiler/`, each with and without `-DDEBUG`, `--no-daemon --no-cache`) produced identical `.dmb` bytes.

Next: measure the test variant with both changes (memory probe, warm test build after a game build) and share the
per-variant owners the probe names by content.

## Memory toward the 1 GB targets (2026-10-27, lane `compiler/memory-1`)

Probe `bench/shared_store_probe.sh` (allocation-sites release build, requested live GB; root A = production tree, then the A test
variant `-DCBT -DCIBUILDING -DCITESTING -DDEBUG`, then root B = A with two comment lines). After domain versions were deleted
(compiler/domain-version-out): A 5.63, test +2.97, B +1.49 (the doc's last figures were 6.80 / +3.06 / +1.58; the deleted
certificate maps, demand tokens and domain memo account for most of root A's drop). This lane:

- *Dense relocation answers.* `LatestImage` kept each procedure's relocation answers as `Arc<HashMap<SymRef, u32>>` (329 MB
  over two variants). They are compared only for the same frozen code, so `BindingAnswers` is now `Arc<[u32]>` in
  first-occurrence order of the code's distinct references.
- *Exact-size images.* The encoded image was retained in the writer's doubled buffer (a 69 MB image in a 128 MB block; the
  allocator does not shrink a large block in place). `CanonicalHash::finish` copies it into an exact allocation when the slack
  exceeds 1/16.

Result: A 5.38 (-0.25), test +2.80 (-0.17), B +1.50 (unchanged); private bytes A 6.90 (was 7.19), after test 10.16 (was 10.68).
Speed (interleaved, own daemon per arm, lane base vs this lane): body edits per-round medians 4.92/4.93 and 4.14/4.04 s;
added-type edits median 17.05 vs 16.38 s. `dmb-equiv --all --ignore-debug` against a fresh `--no-daemon --no-cache` compile:
EQUIVALENT (body edits + resource-folder change; added types under `DMB_QUERY_VERIFY=1`).

Targets not met. Largest remaining growth: test variant `query_db::AnswerValues` 168, preprocessor (expansion 117, region memo
116, joined text 80, directives 72, environment 46) about 430, `RequestAnswers` 98, `LeafProofs` 79, receipt pool 72;
root B: startup capture 66, `RequestAnswers` 65, joined text 61, classification 57, frame contribution 56, preprocessor
about 230. The preprocessor family needs per-file sharing keyed by (bytes, start state), step 3 of the test-variant plan.

**compiler/memory-2 (2026-10-27).** The probe now runs on a fresh disk cache (`DMB_CACHE_DIR`; a warm cache made root B a
whole-output hit). Base: A 5.36, test +2.78, B +1.52. Two owners went: the required-type field-request store keyed every
field by its position, so the test variant (other positions) re-stored nearly every entry (107 MB) to save a few pushes per
field; requests are now computed. The answer-value pool keys on the low 64 bits of the query id and checks the pooled
query (pool 62 -> 35 MB). Result: A 5.27, test +2.66, B +1.49. Speed (three interleaved rounds, own daemon per arm): body
edits median 5.94 s against 6.03 s, added types 17.80 s against 18.44 s. `dmb-equiv --all --ignore-debug` against a fresh
`--no-daemon --no-cache` compile: EQUIVALENT.

## Shared per-file preprocessing, answer queries and output images (design, 2026-10-27)

Measured with `bench/shared_store_probe.sh` (cold disk cache through `DMB_CACHE_DIR`, compiler/memory-2): root A 5.27 GB,
test variant +2.66 GB, root B +1.49 GB. The 1 GB targets need about 1.7 GB off the test variant and 0.5 GB off root B. The
three largest families that are copies of something another session or variant already holds:

| family | test variant | root B |
|---|---|---|
| preprocessor (plan, environments, hydrated rows, traces, origin rows, joined text) | about 450 MB | about 240 MB |
| answer tables (`AnswerValues`, `RequestAnswers`, `LeafProofs`) | about 315 MB | about 95 MB |
| retained DMB image and row lists | about 140 MB | about 60 MB |

### 1. Preprocessing as per-file results keyed by what they read (step 3 of the test-variant plan)

**What is per session today.** Expansion records (`ExpansionRecord`, keyed by region source and control digest, validated
by the macro definitions they read) and expansion-input admissions are already daemon-wide. Everything derived from them
is rebuilt per session: the directive plan's regions and segment environments (`directives`, `environment`), the hydrated
output rows of every region (`region_memo::hydrate`), their macro traces (`trace_arena`), the flat origin arena (one 32-byte
row per output line), and the joined text. A start state that differs anywhere (the test variant defines `UNIT_TESTS`
before almost every file) makes a whole-environment key useless: no file after `_compile_options.dm` would be shared. So
the key is the file's bytes plus the answers to the macros it reads, exactly as expansion records already work, not the
start environment's fingerprint.

**The unit.** A region (the text between two include directives of one file) is the unit; a file's result is the list of
its regions' results. Each region result is an immutable shared object reached from its expansion record:

- *Region rows* (slice P1): the region's provenance rows relative to the region (output offsets from the region start,
  source span, source line, local trace index) and its trace table. Built once per record and per set of macro definition
  origins the traces name (a macro defined at the same place in both variants gives equal rows), held by the record
  (weakly pooled), so two sessions that hydrate the same record share one row table. The session's origin arena becomes a
  list of `(rows, first output line, output base, region, path)` chunks, one per region (about 14k instead of 1.5M rows),
  found by a galloping search from the last chunk asked.
- *Region plan* (slice P2): the region's segments and effects, with segment environments replaced by what expansion and
  validation actually use: the definitions the region reads (already in the record) and a shared persistent environment
  only where a later directive in the same region needs the whole state. A variant's plan adopts a region result whose
  read definitions are equal instead of re-interpreting and rebasing its environment (the earlier attempt to seed the
  test plan from the game plan rebased whole environments and cost +0.14 GB).
- *Joined text* stays one contiguous string per variant (the lexer and every span consumer need it); it is the only
  per-variant copy of the program text. Region record texts are not duplicated into it twice: a session keeps the joined
  text, records keep their own text, and nothing else holds a third copy.

**Slices.** P1 region rows (hydrate, traces, origin arena; expected test -110 MB, root B -100 MB). *P1 landed (compiler/preproc-rows):* test variant
+2.66 -> +2.57 GB, root A unchanged (5.29), root B unchanged (+1.49): a trace's definition origin carries the absolute path
of the defining file, so root B's rows never equal root A's (next slice: project-relative definition paths). Body edits
(three interleaved rounds, busy machine): stage times equal (frontend 0.37-0.44 s both arms, row assembly 0 vs 15 ms), wall
medians of the calm round 5.76 vs 5.55 s. `dmb-equiv`: EQUIVALENT for the game variant (body edits + resource-folder
change) and for the test variant built in the same daemon after the game variant plus a body edit (`eqtest.sh`). P2 region plans shared
across variants and roots (directives, environments, directive memo; expected test -150 MB, root B -100 MB). Each slice is
proven by `dmb-equiv --all --ignore-debug` against a fresh `--no-daemon --no-cache` compile of both variants, the six-session
contract tests, and a warm-speed A/B within 5 percent.

### 2. Smaller answer queries

`dm_ir::ResolveQuery` is 48 bytes with 16-byte alignment because `ResourceIn::search_context` is a `u128`. Every answer slot
value, receipt observation and query-keyed map pays for it. `search_context` becomes `SearchContext([u64; 2])` (same
`Serialize`/`Deserialize` as `u128`, so no persisted format changes), which makes the query 40 bytes with 8-byte alignment;
the answer value stores its hash as `[u64; 2]` for the same reason. A codemod updates the construction and match sites.
Expected: `AnswerValues` 96-byte allocations to 64, observations in receipts 16 bytes smaller each.

### 3. One DMB image for two variants

The retained encoded image (`RetainedGeneration`'s current `EncodedDmb`, about 105 MB) and its row lists are kept per
variant. The test variant's image differs from the game image in a minority of rows. The retained image becomes a chunked
image: fixed-size chunks (64 KiB) interned by content in a daemon-wide weak pool, the image a list of chunk handles plus
length. Writing the output file and hashing stream over the chunks; the exact-hit path returns the chunk list. Two
variants whose images agree on most chunks hold those chunks once. Expected: test -60..90 MB, root B -50..90 MB (root B's
image equals root A's except for line-number debug rows).

### Measured: packed queries (2) and project-relative traces (P1 follow-up) (2026-10-27, lanes `compiler/packed-queries`, `compiler/relative-traces`)

Probe `bench/shared_store_probe.sh` (allocation-sites release build, fresh `DMB_CACHE_DIR`, requested live GB; root A, the A
test variant, root B = a copy at another path with two comment lines), one run per lane. The reference figures are those of
compiler/memory-2 above (A 5.27, test +2.66, B +1.49); they were not re-measured on the lane base.

| lane | A | test variant | root B |
|---|---|---|---|
| memory-2 (reference) | 5.27 | +2.66 | +1.49 |
| packed-queries | 5.14 | +2.61 | +1.47 |
| relative-traces | 5.28 | +2.58 | +1.41 |

- *Packed queries.* `ResolveQuery` 48 -> 32 bytes and `ResolvedMeaning` 80 -> 64 (`dm_ir::PackedU128`, two `u64` words, the
  serde, hash, order and canonical bytes of the `u128` it replaces; a unit test pins the sizes). The output is byte-identical to
  the previous compiler's (`.dmb` and `.rsc`, game and test), and `shared_store_equiv.sh` (six interleaved builds in one daemon
  against cold references) is EQUIVALENT. Warm body edits on a quiet machine, four edits per arm, interleaved by pair:
  4.74 s before / 5.08 s after in the first pair, 5.53 s before / 4.97 s after with the arms swapped (the second arm of a pair
  is slower in both): equal within the noise.
- *Relative traces.* A trace's definition origin is relative to the project directory, so root B's region rows equal root A's:
  in the root B growth `region_memo` fell from 65 to 24 MB and `directives` from 38 to 22 MB.
- *What the sites say is left.* Test variant (MB): `AnswerValues` 137, `region_memo` 116, `expansion` 113, `writing` (the
  retained image) 112, `LeafProofs` 112, `RequestAnswers` 109, `directives` 88, `joined_text` 81, `leased` 69, `receipt_pool`
  65. Root B: `RequestAnswers` 65, `joined_text` 60, `MetadataDependencies` 54, `environment` 54,
  `assemble_procedure_rows` 49, `classification` 49, `frame_contribution` 46, `BoundRelocations` 40, `word_lists` 36.
- *Findings that change the plan.* (a) The expansion records are already one allocation per content in `SharedRecords`
  (`runner_host_memo.rs`); the preprocessor growth of the test variant is the per-session structures built from them (plan,
  hydrated rows, joined text), not the records. (b) The macro environment is already a persistent map (`im::OrdMap`, segments
  clone it), so "stop copying environments" is not a copy to remove: the cost is that the test plan builds its own maps from a
  different start state, and the earlier seeding experiment measured that rebasing them costs more than it saves. P2 as
  designed above (region results keyed by the definitions they read, adopted by a variant's plan without re-interpreting the
  region) is a rewrite of plan adoption, not a patch, and is not started. (c) A slot of the answer table
  (`RequestAnswers`: `HashMap<u128, AnswerSlot>`, 48 bytes per entry) is per session and about 65 MB per extra session; a
  `[u64; 2]` key does not shrink it (the slot is 32 bytes), only dropping `base` (8 bytes) from the slot would, and that
  needs the published-base set kept elsewhere.
- *Joined text, design.* Every consumer of `ExpandedRegions::text` takes `&str` with absolute offsets (`frontend_parse.rs`
  chunking, `frontend_grammar_roster.rs` span checks, `debug_sources.rs`, `argument_sources.rs`, `issued_arena`/`same_view`
  as the authority of every span). A chunked text is `ChunkedText { pieces: Arc<[Piece]>, starts: Arc<[usize]> }` with
  `slice(range) -> Cow<str>` (borrowed when the range lies in one piece, which holds for every declaration chunk that does
  not cross an include boundary, copied otherwise), `find`, `is_char_boundary` and `same_view` over piece identity, and
  a piece is the region output text the expansion record already holds, so the joined copy (60 to 80 MB per session) is not
  held at all. The lexer keeps running per declaration chunk, which is already how large cold frontends lex. It touches
  about 40 call sites and the issued-arena authority, so it lands as its own lane with the six-session contract tests; until
  then identical joined texts of two roots can be interned like output images (saves 60 MB only for a second worktree at the
  same commit, nothing for the test variant or for the probe's edited root B).

### Receipt ledgers: measured shape and the compaction/spill design (2026-10-27, lane `compiler/receipt-design`)

**Where the bytes are.** In the game session (root A, 5.28 GB requested) the read ledgers are the largest family:
`observations::receipt_pool` 380 MB (the interned leaves, `Arc<[Observation<Q, A, D>]>`), `observations::receipt` 75 MB, and the
receipt conversions inside `artifacts::leased` (`insert_with_owned`, `insert_qualified`: about 300 MB of the 459 attributed to
it; the rest of `leased` is the `Arc<T>` boxes of stored values and the per-hash bucket vectors, not rosters). An
`Observation<ResolveQuery, ResolvedMeaning, ReadDomain>` is now 88 bytes (32 query + 48 answer + domain, 8-aligned), so the
pool holds about 4 million observations.

**Facts that bound the design.**
1. Equality of receipts is by value (`entry.reads == reads`, `ReceiptGroupPool::intern`), and the replay oracle
   (`AnswerOracle::unchanged`) hashes the recorded answer (`answer_hash`) before comparing; the stored answer is otherwise
   read by about 160 sites (`.answer`) in dm-codegen-byond, dm-tree and dmbc (ABI admission, driver facts, dependency index, the
   portable disk form). So a hash-only observation is not a drop-in: those sites need the meaning.
2. Distinct answers are far fewer than observations (most are `Missing`, `Presence`, `DeclaredType`, `Symbol`, and the same
   `Member` rows asked by many units), but nothing shares them today: each observation owns its `ResolvedMeaning` inline.
3. `JoinedText` cannot be freed after the parse: its `SourceText` is the same allocation `ExpandedRegions::text` holds (the pool
   stores a clone of the view, not a copy), and the frontend keeps that text for warm re-parse, the diagnostic cursor and as the
   authority of every span (`issued_arena`). Dropping the pool entry frees nothing.

**Slice 1, compaction (answer by shared handle).** `Observation::answer` becomes a handle to an interned immutable answer:
`Arc<ResolvedMeaning>` taken from a daemon-wide weak pool keyed by `answer_hash` and verified by value (the pattern of
`output_pool.rs` and `AnswerValues`, which already interns the answer value per query id). An observation is then 32 + 8 + 1,
48 bytes with padding, 40 bytes smaller, and equal answers are one allocation across ledgers. `Arc<T: Eq>` compares by pointer
first, so receipt equality gets faster. Sites that read `.answer` keep working through `Deref` for method calls; pattern
matches take `&*answer`. Interning happens where observations are recorded (`reads.rs` ledger `record`), which already
computes the answer's hash for the answer table, so the cost is one pool lookup per recorded read. Expected: receipt_pool
380 -> about 220 MB (the pool holds 40 bytes less per observation) plus the sharing of repeated `Member` and `Declaration`
answers; measured before landing with a census of observations by answer variant and distinct count (diagnostic in
`heap_census`), because the gain is the distinct-to-total ratio and I have not measured it.

**Slice 2, spill (ledgers of idle units to disk).** A memoized unit's ledger is read only to validate that unit on a later
request. Ledgers of units untouched for N requests are written to the existing content-addressed disk cache as one record
(keyed by the ledger digest, payload = `portable_answer` encoding, which is already the on-disk form of these answers) and the
resident `Receipt` is replaced by a stub of (digest, length). Rehydrate path: a validation that finds a stub reads the record
back (the cache snapshot is memory-mapped, so a rehydrate is one lookup and decode, no I/O in the common case) and interns the
decoded leaves again. Cost bound for a warm edit: a body edit validates the few units whose reads it can reach plus the
carried ones by answer hash; only units whose recorded answers must be compared one by one rehydrate, so the bound is the
number of units the edit invalidates (hundreds) times one decode of a few KB, under 20 ms, against a 5 s edit. Not started:
it needs slice 1's census to size the stub threshold, and the equivalence run to prove a spilled unit validates exactly as a
resident one.

## Frontend memory proposals (2026-10-27, lane `perf/dmb-frontend-mem*`)

Measured with the allocation-sites build run from its own target directory (the `.pdb` must sit next to the executable, or every
site reads as unattributed). Owner shares move by about 40 MB between two probes of the same tree, so a change under that size is
not visible in the owner table; compare `requested-live`.

Landed: directive text runs, shared directive-record source, walk vector slack, expansion `Line` packing (game -234 MB, test extra
-71 MB), then `prepared_source` viewing the original text for lines comments do not touch and releasing expansion text slack
(game -61 MB, test extra -30 MB). Cold `.dmb` output byte-identical in both.

Proposals that need a design decision, not a local edit:

* **Adapter `canonical` bytes (about 60 MB, `adapter.rs` var initializers).** `MemberMetadata.canonical` is the serialized token
  stream of the member header or initializer, kept next to the `SymbolicExpression` tokens that carry the same text. It is part of
  the metadata's identity (`dm-ir` `declarations.rs` writes it into the canonical form, `adapter.rs` hashes it into `content`), so
  it cannot simply be dropped. Option: derive it on demand from the tokens and the symbol table, and keep only the 128-bit
  `content` hash; every reader of `.canonical` (dm-ir identity, `modified_instance`, `portable_meaning`) then needs the symbol
  table at hand. Needs the owners of the metadata identity to agree on a derive-not-store rule.
* **`MacroExpansion` repack (`trace_arena`, about 49 MB).** Each emitted line with expansions holds an `Arc<Vec<MacroExpansion>>`
  of name `Arc`, invocation span, chain `Arc` and an optional definition origin `Arc` (about 48 bytes per trace plus the vector).
  Replace by u32 name and chain ids into the region's `TraceArena` plus u32 spans, with the arena kept alive by the output rows.
  Changes the `MacroExpansion` type every origin reader uses.
* **Parse fragment payloads (about 247 MB, the largest unattributed site: `frontend_parse.rs` `Arc::from(bytes)` of the
  `parserwire` encoding).** One `Arc<[u8]>` per declaration chunk is shared by the `FragmentRecord` and the declaration state
  (`new_shared_source`), so compressing it in one holder saves nothing. Option: store it deflated in both with one decode in
  `decode_with_facts`; the serialized AST is highly repetitive. Needs a warm-edit measurement before adopting (a decode per
  reparse), and a `FRAGMENT_VERSION` bump.
* **`joined_text` (about 60 MB)** is the memoized ordered join of every expansion output, kept deliberately so an unchanged
  emission skips the join; it is not leaked. Dropping it trades the memory for a 60 MB copy per warm build.
### Content-addressed sharing across sessions: plan (2026-10-27, lane `compiler/key-pool`)

**Finding.** A second worktree with byte-identical files (other path only) still adds +1.39 GB (game session 4.81, test variant
+2.42). Only the memoized expansion records, answer values, artifact cores and output images are shared today, and they are
shared because each was given a pool by hand. Everything built around them is rebuilt per session from equal inputs: the answer
table slots (`RequestAnswers` 67 MB), `MetadataDependencies` 54, procedure rows 49, classification keys and rosters 49,
`frame_contribution` 46, macro environments 36, word lists 36, link tables 33, member arena 32.

**Rule.** A value a session builds from inputs that hash equal is one allocation, found through a process-wide weak pool keyed by
the content digest and decided by the bytes (the pattern of `output_pool.rs`, `RecordPool` below). Nothing path-bearing is part
of the identity: definition origins are project-relative (landed), and a value that still names an absolute path is relativized
when it is built, or kept per session.

**Layers, in order.**
1. *Keys and leaves* (tried, **taken out**): a weak content pool for the artifact key bytes (classification, lowering, symbolic
   shared keys). Same-session A/B on the identical-worktree probe (master with the other lanes' savings: game 4.82 GB, test
   +1.29, second worktree +1.24): the second worktree -40 MB, the test variant +14 MB, but the game session +75 MB, because the
   pool's own table (a digest and a weak handle per key, about a million keys) costs more than the shared bytes save. A pool
   per key is the wrong grain; share the table that holds the keys (layers 2 and 3) instead.
2. *Answer table*: split `AnswerSlot` into the immutable `(id -> Arc<AnswerValue>)` part, shared per tree digest (equal trees give
   equal answers; the tree identity is already a content digest) and a per-session overlay of the mutable request, stamp,
   born/changed and base fields. A session at the same tree digest as another starts from the shared map and copies on first
   write. Expected: `RequestAnswers` 67 -> about 15 MB per extra identical session.
3. *Derived tables* (`MetadataDependencies`, procedure rows, member arena, frame contribution, link tables): each is a pure
   function of the tree digest plus its inputs, so they are built once per digest and held by `Arc`, with the per-session
   difference (the dirty set) kept beside them. Each is its own slice, measured on the identical-worktree probe first.
4. *Test variant*: the same pools apply with the variant's own digest; only values whose inputs differ are new.

**Proof per slice.** Cold output byte-identical to the previous binary, `shared_store_equiv.sh` EQUIVALENT, identical-worktree
probe (A, test, B0) for the second-worktree extra, warm-edit speed on a quiet machine.

### Answer table across define variants: measured (2026-10-27, lane `compiler/answer-replace`)

`BuildHost` holds one `QueryDb` and `switch_variant` does not stash it. Counters printed at each request start
(`DMB_MEM_MARKS=1`: resolved, carried, replaced slots, slot count, answer-value pool outcomes) on game, test, game, test, game in
one daemon: a request replaces at most 145 slots, so the test request does not overwrite the game's answers; the answer-value pool
(one instance) finds almost nothing for the test variant when the table is shared (`same` ~70 of 1.26M interns).
Stashing the table per variant (tried): the pool then finds the game's values for the test request (`same` 110k) and the
second test visit is a `patch` (37 s) instead of `full` (38-61 s), but steady-state memory after the five requests is +0.5 GB
(7.06 against 6.53 GB requested), so it is not taken. Warm switches cost 25-60 s in every arrangement measured (patch
sessions of 25-37 s, not the 5 s of a body edit), so the variant switch has a cost that is not the answer table; it needs a
per-stage profile of a game -> test -> game sequence before anything else is changed.

### Game -> test switch patches again (2026-10-28, lane `compiler/switch-decline`)

Diagnosis: a switch of define set clears the answer table (project key changed), and `patch` then required either valid marks
(dropped by the clear) or `base.restored`. The retained test output held 3838 resource searches in its facts while the cleared
table held none ("world equal, 0 of 3838 resource searches as retained (retained output held 3838, this request 0)"), so the
patch was declined and the whole program rebuilt (initializers 1.8 s, lowering 2.2, symbolic linking 2.9, composition 2.6).
Test -> game did not decline because the game output's facts hold no searches. The facts path (`prove_facts`: same declarations,
same answer world, each stored search asked again) that proves an output restored from storage is exactly what an output whose
marks were dropped needs, so it now also runs when the base kept facts and its marks no longer stand (`QueryDb::marks_stand`).
Matched, back to back, same machine (game/test alternating, 7 requests; walls of the game -> test switches): before 14.7 s and
24.9 s (both declined), after 8.1 s and 9.7 s (patch, "3838 resource searches asked again, none differ"); test -> game
10.1/6.9/9.2 s before, 7.7/6.1/12.0 s after (unchanged within noise); private bytes equal (about 8.0 GB). Proof:
`shared_store_equiv.sh` EQUIVALENT for the standard run and for game/test alternating three times on one root; `cargo test -p dmbc
--lib` 1107 passed.

## Status 2026-12-06 (lane `tools/dmb-incremental-core`)

User order (2026-12-06, restating 2026-10-17): move fully to the architectural incremental core and delete the patcher.

### What is real today

- **Real queries** (memoized, dependency-tracked): `dm-query` core (revision, red/green, early cutoff, reverse edges); the answer table
  (`QueryDb`, one `answer` per `ResolveQuery`, per-answer `changed`/`born`, `prove_against_base`, `prove_facts`); per-unit lowering,
  ABI, initializer and class-projection memos keyed by recorded reads (receipts, persisted dependency index); frontend per-file plans
  (`change set: frontend plan: N replanned`), region expansion memo, declaration chunk reuse. Hot `frontend` is 0.5-1.6 s.
- **Whole-program stages that remain**: link (`dm_link::LinkTables::build`, 2.0-2.2 s), composition (1.5-2.0 s), publication, and
  the visiting of every unit by lowering (1.5-3.1 s) and initializers (1.1-1.4 s) even when all hit. A declined patch costs these.
- **The patcher is not `body_patch` any more.** `body_patch*`, the default patch and the code-motion map were deleted
  (one-path lanes, 2026-10-24..26). What is left is `retained_output.rs` (`admit` + `splice`, the general path) with three admitted
  shapes: changed bodies, a pure numeric default edit (`default_edit_records`), appended callables/vars (`retained_output_append.rs`).
  Everything else declines to the whole-program path through `cold.rs::incremental_output` (decline logged by
  `compile_stats::note_full`).

### Measured, hot test-variant daemon (own namespace, 4 workers, loaded desktop), one edit of `code/content/metrics/metrics_hooks.dm`

| Edit shape | Path | Wall s | Decline |
|---|---|---|---|
| body literal (string) | patch | 4.6 | |
| body adds a local var | **full** | 12.8 | `link footprint changed: frame` |
| new proc | patch | 7.3 | |
| new proc calling another new proc | patch | 6.9 | |
| new plain var | patch | 7.4 | |
| new proc with `var/static` local | **full** | 14.2 | `appended unit link: UnknownReference(ProcedureStatic)` |
| new type with a var | **full** | 15.4 | `program text outside bodies changed` |
| proc header (new default arg) | **full** | 14.2 | `answers changed: the declarations differ` |
| new string-default var | **full** | 15.1 | `program text outside bodies changed` |
| game to test switch (cold session) | full | 31.6 | `non-text input changed: resource folder listing` |

Field evidence (compile-stats, 26 h before): 32 of 56 declines were "no retained output" (owned by `fix/one-daemon-everywhere`);
the rest were the appended ProcedureStatic link (7), a unit footprint change (7), text outside bodies (2), header-affecting
features, shared slot, too many bodies (1 each). The stats file truncated reasons at 160 characters and printed raw symbol ids,
so the footprint part was unreadable; reasons are now spelled (`compile_stats::spell_symbols`) and kept to 400 characters.

### Order revised 2026-12-06 (coordinator, lane `tools/dmb-incremental-core-4`)

No new admitted shapes in `retained_output*.rs` (S1-S3 each added one; that grows the patcher). New order:

1. **S6 first**: dirty-set-driven lowering/initializer/ABI visiting (per-answer dirty set and reverse edges in `QueryDb`), then incremental link and
   section-wise composition on the general path, so any edit (new type, proc header change, removal, reparent, `.dme` file add/remove) costs seconds
   without an admission rule. S4 (removal/reparent relocation) is part of the incremental link. Each edit kind is measured on the general path.
2. Delete each admitted shape (`retained_output_append.rs`, `_defaults.rs`, `_statics.rs`, then `admit`/`splice`) once the general path is no slower on it
   (interleaved A/B) and dmb-equiv is EQUIVALENT against cold.
3. "New type" and "proc header change" are not implemented as shapes; they come from step 1.
4. Then the rest of S5, the two failing tests (below), and S7.

Two test failures the previous lane left: `captured_generator_defaults_preserve_markers_and_native_equality_partition` fails on clean origin/master, not only
in isolation: the FluffStation rename (`5d8abf4966a`) rewrote `E:\\dq-cache` to `E:\\fluff-cache` inside the fixture `receipt.json` (paths only), so its sha256
no longer matched `capture_receipt_sha256` pinned in `decode-receipt.json`; the pin is updated to the new hash (the receipt's inputs and outputs are unchanged).
`a_new_process_patches_another_declaration_sets_stored_base` passes alone (2026-12-06, with the fixture test: 2 passed); its failure in the full `dmbc` run is still open (needs the failure text of a full run; suspects: process-wide `fs_watch` stat cache, same-size edits).

### Ordered plan (each step lands alone: cargo test + cargo check + dmb-equiv vs cold; its patcher code is deleted when the general path covers the shape)

- [x] S0 Status section, readable decline reasons (this commit).
- [x] S1 (landed) Frame change of an existing unit (added or removed local name) goes through `splice`: the unit's frame, locals list and
      code list are appended (`composition::append::reframe_procedure`, `symbolic::freeze_existing`) and its procedure record is repointed;
      the old list and variable rows stay unreferenced (append-only numbering, as for new procs). A footprint difference limited to
      `frame`/`strings`/`value_strings` is admitted; any other part still declines and now names every differing part. Measured, test
      variant, hot own-namespace daemon, 4 workers: body edit adding a local 12.8 s (full) -> 3.8-7.6 s (patch); revert 10.9 s -> 5.0 s.
      `dmb-equiv --all --ignore-debug --ignore-order` of the patched output against a cold one-shot compile of the same tree:
      EQUIVALENT. Cargo test `changed_locals_splice_a_new_frame_and_match_fresh`. Patcher code deleted: none yet (a shape added).
- [x] S2 (landed) `var/static` locals. `retained_output_statics.rs`: for every lowered unit the plan reads the static declarations of its
      procedure from the startup capture, classifies each initializer exactly as the whole program does (`classify_with_token_mode`, the
      `StartupEvaluator` + `EngineCapturedEvaluator` chain) and admits plain null/number/text constants with no runtime phase or source
      features. A static the tables do not bind gets a link entry (key + canonical identity + wire flags), a Variables record and a
      footer pair, all appended first in the model edit (the tables number records from the model's count); a bound one is rewritten in
      place when its value differs; a bound static of a lowered procedure the capture no longer declares declines ("removed", S4).
      Both `splice` (edited bodies) and `splice_appended` (new procs) take it; the old "changed body declares a static or global var"
      decline and its use of `BodyShape::guarded` are gone. The answer world hashes the static inventory, so any static edit moved it and
      declined; `AnswerFacts::core` now names the world without the inventory (`QueryDb::set_answer_core`, set from the underlying
      resolver), the context hashes the core, and the version still hashes both, so such an edit is proved answer by answer
      (`prove_against_base`) instead of declined. Cargo test `procedure_statics_splice_and_match_fresh` (add, value edit, number to text,
      edit beside a static, removal declines, new proc with two statics; every revision equals a fresh compile) and 103 related tests pass.
      Measured on the test variant (hot own-namespace daemon, 4 workers, loaded desktop): new proc with a static 14.2 s whole ->
      31 s wall of which the patch is 4.0 s (publication of the 115 MB + 220 MB outputs dominates on a loaded disk); body edit adding a
      static plus a value edit: whole (about 15 s) -> 18 s wall, patch 2.1 s (admit 1.0 s). The patch and cold figures are
      `dmb-equiv --all --ignore-debug --ignore-order` of the patched output against a cold `--no-daemon --no-cache` compile of the same
      tree (cold one-shot 163 s): EQUIVALENT (ordering only: 3 `global_footer`, 3 `var_name_strings`, the footer pairs and name strings appended last). Also removed `BodyShape::guarded`/`declares_static` (dead now) and split `default_edit_records` out of `retained_output.rs` (1497 -> 1411 lines).
- [~] S3 Declaration edits outside bodies. Landed (lane `tools/dmb-incremental-core-3`): **non-numeric var defaults**. A formal var's default is
      one `DefaultLiteral` (`dm-tree`: none, a numeric literal, or a plain string literal: double quotes, no escape, no `[`, one line).
      `AppendedField.default` and `DefaultEdit.old/new` carry it, so a new var with a string default appends, and a default that moves between
      none, a number and a string rewrites its Variables record in place (`retained_output_defaults.rs`; a text or a kind change goes through the
      model path: `VariableValue::{Raw, Retyped, Text}`, the string is interned by `StringIndex`). The row-text proof accepts `var/x [= number|"text"]`
      rows that differ only in the default. Cargo tests `text_and_absent_defaults_splice_and_match_fresh` (six default edits and an append,
      each revision equals a fresh compile and takes the splice) and the extended `numeric_default_edit_is_reported_relative_to_the_previous_tree`.
      Measured (hot own-namespace daemon, 4 workers, loaded desktop; before: whole program 15.1 s with `program text outside bodies changed`):
      test variant append of a string-default var 15.6 s wall (patch 2.3 s, admit 0.1 s), text to text 15.7 s, number to text 13.3 s, text to none
      9.1 s; production variant append 11.4 s, number to text 11.0 s (patch 1.4-1.8 s of it; the rest is the startup/ABI preparation before admit,
      2-4 s, and publication of the 115 MB + 220 MB outputs). `dmb-equiv --all --ignore-debug --ignore-order` of the cumulative patched output
      against a cold `--no-daemon --no-cache` compile of the same tree: test variant EQUIVALENT (cold 98 s), production variant EQUIVALENT
      (ordering only: one `var_name_strings`).
      **Not landed, and why** (next agent): *new type* needs a class record appended to the model (`class_projection.rs` `materialize_types_with_roster`
      builds one per type from its parent's record: path, parent, display name and letter strings, empty lists), a `Key::Type`-family link entry
      (`LinkTables::extended` only accepts strings and procedure statics today, `retained_output.rs` "string append would add"), the type's own
      members and var overrides, and `dm-tree` must stop declining on type rows (`metadata_splice.rs` `type_rows_changed` -> `splice_types`;
      `AppendedCallables` requires member rows only). *Proc header change* needs the unit's ABI and every caller's answers re-proved (the
      per-answer dirty set of S6); today it declines with `answers changed: the declarations differ`.
- [ ] S4 Removals and reparents: relocation-only renumber pass (link), no relowering.
- [~] S5 Added/removed `.dme` file and the game/test switch resource listing. Landed: **the recorded folder listing is compared through the lookups
      made in it** (`InputSnapshot::looked_up_listing`, `input_snapshot.rs`): a resource candidate records its parent folder's whole listing
      (`RecordingInputs::read_candidate`), so `tgui/public` (a different set of gitignored build chunks in every worktree: 4 to 3098 entries, 404 of
      them in the manifest) made every worktree switch with a changed resource archive a whole compile ("non-text input changed: resource folder
      listing (tgui\\public)"). The comparison now reduces each folder's listing to the entries equal, ignoring ASCII case, to the leaf name of a
      file candidate (found or negative) this snapshot looked up in it; a folder no recorded candidate names keeps its whole listing. Unit test
      `folder_listings_differ_only_through_the_entries_a_lookup_named`. Not measured on a real worktree switch (the lane's own `tgui/public` holds
      4 files and no other worktree was switched to). Left for S5: an added or removed `.dme` file, and the same reduction for the watcher's
      listing revalidation (`input_snapshot.rs` `validate`, which still re-lists whole folders).
- [ ] S6 Dirty-set-driven lowering/initializer/ABI visiting and incremental link/composition on the whole-program fallback (so a decline costs
      seconds, not 12-16 s); then delete `retained_output*.rs` special admissions.
- [ ] S7 AGENTS.md section 4 and doc/testing.md describe the final path; decline reasons deleted except compiler-version change.

**Persisted base layout (S2 and this lane).** S2 changed what a stored retained base holds (`AnswerFacts::core`, the static link entries) without
bumping the stored version, so a base written before it could fail to decode. `variant_spill::VERSION` is now 6 (the version is part of the file key,
so a base of the old layout is not even found), and a base that is found but cannot be read is already a logged fallback to a whole compile
(`native variant spill: stored base unreadable: <reason>`, `generation_spill.rs`); the reason now names both layouts
(`file layout 5, this build reads 6`). Costs one whole compile per variant once.

### Working notes for the next agent

- Experiment loop that works: `cp fluffstation.dme fluffstation.test.dme` in the leased slot, `build.sh gen` (delete `code/engine/_generated/*.dm`
  and `code/_generated/reads.dm` first if the tree is stale: gen caches by content and printed "0 rewritten" over a day-old output), then
  `dmbc compile fluffstation.test.dme --workers 4 -DCBT -DCIBUILDING -DCITESTING -DDEBUG` with your own `DMB_DAEMON_NAMESPACE`. A private
  `build.sh dmbc` replaces the dev exe, which a running daemon locks: `DMB_DAEMON_NAMESPACE=<ns> DMB_DAEMON_AUTOSTART=0 dmbc --daemon-retire` first.
- The decline reason is in the client output (`native incremental output: declined, whole program: ...`) and, spelled, in compile-stats.jsonl.
- Next measured declines in order of payoff (test variant, hot): `var/static` local of a new or edited proc (ProcedureStatic is a Variables-table
  record plus a variable-footer entry with a compile-time value, `class_projection/members.rs` VariableRecord::ProcedureStatic), new type, non-numeric
  default, proc header change (all 14-16 s whole-program).

## Status 2026-12-06, lane `tools/dmb-incremental-core-5`: slice A (measurement) and the order it sets

Task: make the whole-program path itself incremental (dirty-set lowering, initializers and ABI; incremental link; section-wise
composition and publication), then delete `retained_output*.rs`. Slices B-G of the lane brief; this section is slice A and the working log.

### A. Where a declined edit spends its time (test variant, hot daemon)

Setup: `fluffstation.test.dme` (`-DCBT -DCIBUILDING -DCITESTING -DDEBUG`), own-namespace daemon, 4 workers, `DMB_TIMINGS_DETAIL=1`, one edit of
`code/content/metrics/metrics_hooks.dm` per request, text unique per run so no stored base matches. **The machine was shared with other
lanes' compiles, test worlds and cargo builds throughout (load 85% of 16 threads), so wall figures are the minimum of two rounds and CPU is
the figure to trust**: the daemon process's `TotalProcessorTime` delta per request (35-44 CPU-s whatever the load). Stages are consecutive
`detail rmark` differences (`data/meas/stages.py` in the lane's slot; the marks are the daemon's own request timeline).

| Edit (all decline to the whole program) | Wall s | CPU-s | frontend | startup | ABI | initializers | lowering | link | composition | publication |
|---|---|---|---|---|---|---|---|---|---|---|
| new type with two vars (`program text outside bodies changed`) | 24.4 | 40.5-43.6 | 3.3 | 0.7 | 1.0 | 4.1 | 2.7 | 3.8 | 4.6 | 1.5 |
| var removed from that type (`program text outside bodies changed`) | 28.0 | 35.6-40.7 | 3.8 | 0.7 | 1.0 | 3.8 | 4.2 | 4.8 | 3.1 | 1.8 |
| proc header change, new default arg (`answer world or resource searches changed`; 0-3 answers changed) | 24.4 | 35.6-37.3 | 2.7 | 0.9 | 1.5 | 3.0 | 3.2 | 5.6 | 3.6 | 0.8 |
| reparent (`parent_type = /obj`; `program text outside bodies changed`) | 37.2 | 41.1-43.7 | **12.1** | 0.8 | 1.4 | 4.1 | 3.6 | 3.7 | 3.6 | 1.0 |
| new var of that type (`v3 is referenced outside its declaration and bodies`) | 19.5 | 34.7-39.3 | 2.2 | 0.7 | 1.6 | 3.3 | 2.5 | 3.1 | 2.9 | 1.0 |

(The remaining wall is inputs/resources before startup, 0.8-2.6 s, and the required-types stage, 0.2-0.4 s.) Where the time goes inside the stages,
hot, loaded machine, the cheapest and the dearest of the five requests:

| Stage part | s (wall) | what it is |
|---|---|---|
| `lowering.candidate_roster` | 1.0-2.8 | `QueryDb::proven_unchanged`: every stored unit's every recorded read checked against the current answer |
| `lowering.admission_loop_and_aggregate` | 1.4-4.9 | per unit: match, claim, `rebind_record` (`local.rebind` 3.1-4.6 CPU-s over 120,542 units), then `prepare` |
| `init.local_warnings` | 0.35-0.8 | per-body warnings recomputed for every body every request |
| `init.classify.values`, `init.class_projection` | 0.4-0.9, 0.4-1.0 | initializer classification and class projection |
| `link.orders` | 0.86-1.2 | procedure and string order of the whole program |
| `link.table_assignment` | 1.4-2.6 | `LinkTables::build`: content and index maps of every key, rebuilt |
| `link.current_images`, `link.replay_contributions`, `link.setup` | 0.4-0.9, 0.2-0.8, ~0.5 | |
| `compose.members_headers` | 0.7-2.0 | member and header lists of every class |
| `compose.emit_procedures`, `compose.encode` | 0.6-0.85, 0.3-0.65 | |
| answers: `query.answer.resolve` | 2.9-6.3 CPU-s | **611,437 answers resolved on every one of these requests (1.40 M after a hierarchy change)**, 7 us each; 0 to 3 of them changed |

Answers resolved / carried per request by query kind (new counters, `native answer kinds` and `detail query kinds`; header request after a
new-type request, then the new-type request itself): `ProcedureStatic` 134,810/0 (both), `Proc` 247,910/76,020 (323,935/0), `HasMemberProc`
123,713/62,861, `DeclaredVarType` 47,544/162,755, `RuntimeType` 22,683/0, `Constant` 17,655/0, `GlobalProc` 7,703/0, `HasMemberVar` 5,695/45,048,
`VarStorage` 2,564/215,654, `Var`/`GlobalVar` 442, `UniqueStaticVar` 178, `HasNamespaceMembers` 22. Why: `QueryDb`'s carry rule (`answer_reachable`) carried only
*positive* answers of the structural kinds; an absence (the 248 k `Proc` and 124 k `HasMemberProc` answers are mostly "no such member on this
owner chain") and every `ProcedureStatic` (a function of the static inventory alone) were resolved again each request.

### Findings that set the order

1. The answers change almost never (0-3 of 1.5 M held), yet every request resolves 0.6-1.4 M: the first cost is the carry rule, not any stage.
2. Link (`orders`, `table_assignment`, images) plus composition are 7-9 s of 19-28 s and are pure whole-program rebuilds: slices D and E have the
   largest wall payoff, but they need the unit set carried as one set (B) to have a delta to apply.
3. Lowering plus initializers are 6-7 s: `candidate_roster` + `rebind` + `local_warnings` are all per-unit/per-body visits of clean units (slices B, C).
4. A **reparent pays 12 s in the frontend** (`tree full (type row of an existing type changed)`: tree rebuild 6.2 s, stored tree encode 4.2 s,
   and all 120,542 bodies re-parsed: `bodies: 0 of 120542 reused`, which is also why its lowering is the dearest). That is outside slices B-E.
   Candidate follow-up: a hierarchy-only tree update and body reuse across a parent change.
5. Type/header/var edits cost the same 19-28 s: nothing about the *kind* of edit matters, only that the whole program is visited. A fix that
   makes visiting proportional helps every kind.

Order chosen (payoff and dependency): **B1** the answer carry (cheapest, biggest CPU, prerequisite of everything), **B2** dirty-set
unit proof and unit carry (candidate roster, rebind, local warnings), **D** incremental link, **E** section-wise composition and publication,
**C** the same for initializers/ABI rows, then **F** deletions, **G**.

### Slice B1 (landed): the answer carry

`QueryDb` now carries (a) an absence or `Unsupported` answer of a structural kind when the change set cannot reach its owner and name (the
positive-only restriction is gone), (b) a root procedure (`GlobalProc`: the member `name` of the root type), and (c) every `ProcedureStatic`
answer when the static inventory digest (`StaticResolver::inventory_digest`, set by `begin_answers` through `set_answer_statics`) equals the one
the answer was given under. The reachability and inventory carries are now checked by `DMB_QUERY_VERIFY=1` (they were not before). New
diagnostics: `detail query kinds (resolved/carried)` and `native answer kinds (resolved/carried)`.

Measured (test variant, hot daemons, interleaved before/after arms, 4 workers, machine at about 85 % load, so CPU is the figure to trust; daemon CPU-s
per request, before -> after): rmvar 37.5 -> 31.7, header 38.2 -> 32.1, reparent 45.9 -> 38.2, addvar 37.5 -> 31.7; a new type in a fresh session
42.8 -> 42.5 (its table was cold). Answers resolved per request 611 k -> 41.5 k of 1.55 M held; `query.answer.resolve` 4.4 -> 0.2-0.5 CPU-s. The
remainder resolved is `Constant`, `RuntimeType`, `Var`/`GlobalVar`, `UniqueStaticVar`, `MemberCallable*`, `HasNamespaceMembers`: value-bearing
kinds whose fingerprint can depend on other declarations or the runtime catalog. `local.rebind` is unchanged at 3.3-4.3 CPU-s (slice B2).

Proof: `DMB_QUERY_VERIFY=1` through noop, new type, var removal, header change, reparent, new var, body edit and revert: 0 `answer mismatch` lines
(reparent: 1,508,893 carried, 41,527 resolved); cargo test `query_db::tests::carried_absences_equal_a_fresh_resolve_in_every_revision`;
`cargo check -p dmbc --bin dmbc`; `dmb-equiv <daemon> <cold> --all --ignore-debug --ignore-order` against a `--no-daemon --no-cache` compile after a
reparent plus header edit: EQUIVALENT on `fluffstation.test.dme` and on `fluffstation.dme`. No stored layout changed (no `variant_spill::VERSION`
bump). S6 stays open: B2, C, D, E remain.

### Resume notes (lane `tools/dmb-incremental-core-5`, after B1)

State: slice A and B1 are on master (`b828cdca0e08`). Slices B2, C, D, E, F, G are not started; no shape has been deleted; the S list is unchanged.

Next, B2 (dirty-set unit proof and carry). Where the time is, per declined request (CPU-s, test variant): `local.rebind` 3.3-4.3 over 120,542
units (`lowering/symbolic_local.rs` `lookup_unchanged_local` -> `symbolic_input.rs` `rebind_record` ->
`PreparedContribution::rebind_with_modified_current`), `candidate_roster` 1.0-2.8 wall, `QueryDb::proven_unchanged` (`query_db.rs`, called from
`lowering/symbolic_candidates.rs:74`), `init.local_warnings` 0.35-0.8. Plan: (1) keep per stored unit the request in which it was last proven; with
B1 only 0-3 answers change, so find the changed answer ids (slots whose `changed` is the current request) and the units reading them through a
reverse index (answer id -> units, built when a record is stored); (2) a unit whose own key is unchanged and which reads no changed answer keeps its
previous `PreparedContribution` unless its debug rebase moves (units of an edited file, `rebase_debug`) -- carry the previous request's completed
link inputs as one set and re-issue only the units of files whose text or line map changed; (3) prove `DMB_QUERY_VERIFY=1` equals the full walk. The
dependencies of a contribution to check before carrying: ABI row identity, helper origin, source binding (the `None` causes counted in
`self.declines.contribution_rebind`).

Measurement harness (gitignored, recreate if lost): `data/meas/{run,ab,shapes}.sh`, shapes noop/newtype/rmvar/header/reparent/addvar/body/revert on
`code/content/metrics/metrics_hooks.dm` (restore from HEAD afterwards), `DMB_TIMINGS_DETAIL=1`, own `DMB_DAEMON_NAMESPACE`, binaries copied out of
`E:/fluff-cache/dmb-dev/<hash>/release/dmbc.exe` (built by `build.sh dmbc`). Cargo tests: use `CARGO_TARGET_DIR` inside the worktree and delete it
before landing (`land.sh` refuses an untracked tree); `dmb-equiv` builds with `CARGO_TARGET_DIR=$(bash tools/cargo_target_dir.sh dmb-equiv)`.
Also open: the reparent frontend cost (12 s) and slice G's `a_new_process_patches_another_declaration_sets_stored_base` failure text.

## Status 2026-12-06, lane `tools/dmb-incremental-core-6`: slice B2 (debug-origin carry and leaf verdicts)

### What landed

- `lowering/symbolic_debug_carry.rs`: a per-unit carry of the debug origins a body was bound to last time. When a unit's recipes are
  unmodified, `rebind_record` binds the body through the carry instead of re-running `rebase_debug` over the frontend origin rows
  (anchors that look past the body end, `LexerCursorAfterBodyOffset`, are checked against the next significant token). The fallback is
  the old rebase. `DMB_DEBUG_CARRY_VERIFY=1` compares every carry hit with a fresh rebase and prints `native debug carry mismatch`.
- `rebase_debug` takes a hinted `SiteMapper` (`SiteMapper::debug_site`), so the remaining rebases walk origin rows from the last hit.
- `query_db.rs`: receipt leaves are shared across units (1.28M unit-leaves, 688k distinct). `LeafReads` caches a per-leaf verdict
  stamped with the request, so `proven_unchanged` checks each distinct leaf once.
- Link order sets are `HashSet`; `link.orders.*` and dm-link lap lines print through `dm_profile::detail_note` (detail only).

### Measured (CPU-s of the daemon per request, test variant, own namespace; base to this slice)

| edit | base | now |
|---|---|---|
| addvar | 35.6 | 33.7 |
| newtype | 35.0 | 27.7 |
| reparent | 33.9 | 28.5 |
| rmvar | 26.4 | 21.4 |
| body | 30.4 | 13.2 |

`local.rebind` fell from about 3.1 to about 0.8 CPU-s.

### Proof

`DMB_QUERY_VERIFY=1 DMB_DEBUG_CARRY_VERIFY=1` over body, newtype, header, addvar, rmvar, reparent, dmeadd, noop: 0 answer mismatches,
0 carry mismatches. `dmb-equiv` of the daemon output against a cold `--no-daemon --no-cache` compile reports EQUIVALENT on the test dme.
No stored layout changed (`variant_spill::VERSION` unchanged).

### Not done, and why (D, E, C, F, G)

On a newtype edit the steady-state general path still spends, in wall seconds: initializers 2.5, link 2.8, compose 2.6, frontend 1.7,
lowering 1.05. D (incremental link incl. relocation) and E (section-wise composition) need per-unit and per-section delta carry
through `LinkTables::build` (BTreeMaps, `stabilize`, `RetainedBindings`) and the `Dmb` model/`generation` recipes; that is a
redesign of those two stages, not a slice that fits beside B2. The patcher files (`retained_output*.rs`, admit/splice) cannot be deleted
until D, E and C make the general path as cheap on their shapes, so F and G (and S7 docs) remain open and unchanged.

## Incremental link and composition: the design (coordinator, 2026-12-06; lane `tools/dmb-incremental-core-8` implements it)

Status: design, written by the coordinator after reading `dm-link/src/lib.rs`, `bindings.rs`, `assignment_recipe.rs`,
`inventory_contribution.rs`, `dmbc/src/symbolic.rs`, `symbolic/{prepared_contribution,current_images,latest_image,
procedure_order,string_order}.rs`, `composition.rs`. The implementing lane copies this file into
`tools/dmb/doc/incremental_core.md` as a section in its first commit and keeps it true as it lands.

### 1. What is wrong with the stages today

Every stage after lowering is a function of the **whole roster**, and every cache in it admits only on **exact equality of
the whole input**:

- `link_prepared_execution` replays all ~132k `PreparedContribution`s into a fresh `LinkInventory` (~0.7M entries).
- `procedure_order::complete` and `string_order::complete` walk every entry and build `HashSet`s of all keys.
- `LinkTables::build_with_assignment_recipe` sorts every entry into a `BTreeMap<Key, EntryContent>`, then either admits the
  previous `BindingTables` when the recipe and key set are *identical* (`AssignmentRecipe::admits`) or renumbers
  (`stabilize`: pins survivors and appends, but **renumbers a whole table when it lost one key**; a body edit that drops the
  last use of a string literal does that).
- `current_images::issue` asks every unit's `LatestImage` for its image; the fast hit needs `bindings.same_owner`, so any
  table change sends all units through `bind_relocations_from`.
- `compose_records_core` decodes the engine image, walks **all** assignments (`bind_assignments`), pushes every string,
  materializes every class, emits every procedure row, every member and header list, then encodes the whole model.

The patcher (`retained_output*.rs`) avoids this by recognising *source edit shapes* and patching the output. That is the
wrong axis. The right one: **derive the output delta from the link-state delta, whatever the edit was.** When link (D) and
composition (E) apply deltas, a "shape" is just a small delta, and the patcher has nothing left to do (F).

### 2. Principle

One rule for both stages: *the stage's result is retained state; a request applies the delta of its inputs to that state;
the full rebuild is the same function evaluated on "everything is new", and is the fallback and the verifier.* No stage may
decline to the patcher. A stage that cannot prove its delta falls back to its own full rebuild and logs why
(`detail link delta declined: <reason>`).

Equality standard (unchanged, already accepted for `stabilize`): output is **equivalent to**, not byte-identical with, a
cold build: `dmb-equiv --all --ignore-debug --ignore-order` EQUIVALENT. Numbering may depend on edit history. Tables whose
order the game observes (the class table, `orders`) always take the full supplied order.

### 3. D: the link session

#### 3.1 State (`dm-link`, new module `session.rs`; replaces `RetainedBindings` + `AssignmentRecipe` when done)

```
pub struct LinkSession {            // one per retained variant session
    rows: HashMap<Key, Row>,        // Row { content: EntryContent, index: u32, refs: u32 }
    tables: [TableState; 8],        // per Table: order: Vec<Option<Key>> (index -> key, None = reserved hole/engine row),
                                    //            prefix: u32, fixed: HashSet<u32>
    spellings: HashMap<SymbolId, Arc<[u8]>>,
    slots: HashMap<SymbolId, (SymbolId, SymbolId)>,
    contributors: HashMap<ContributorId, Arc<ContributorRows>>,   // what each contributor added last time
    users: HashMap<Key, SmallVec<UnitId>>,                         // reverse index: units whose code relocates against Key
    generation: u64,
}
pub struct LinkDelta {              // the product handed to images and composition
    added: Vec<(Key, u32)>, removed: Vec<(Key, u32)>, moved: Vec<(Key, u32 /*old*/, u32 /*new*/)>,
    content_changed: Vec<Key>, rebind_units: Vec<UnitId>, tables_touched: [bool; 8],
}
```

`ContributorId` is `Unit(UnitIdentity) | Helper(..) | Initializer(InitializerIdentity) | Base(section)`. A contributor's
rows are the entries, spellings, slots and string payloads it replays today (`Contribution::replay`,
`initializer_contribution`, the base inventory the caller builds in `cold.rs` before `link_prepared_...`). `refs` counts
contributors per key (a string is contributed by many units); equal-content re-contribution is checked exactly as
`ordered_maps` does (`ContentCollision`, `SymbolCollision`, `SlotCollision`, `MissingSpelling`: same errors, raised for the
dirty rows only; on any error fall back to the full build so error order stays the cold order).

#### 3.2 Finding the delta

Per request the caller still hands over every `PreparedContribution`. A unit is **clean** when its contribution owner is
the same `Arc` the session saw last time (B2's carry gives pointer identity for unchanged units; verify this holds for
`procedure_artifact::Contribution` and add an `Arc` identity if it is by value), **dirty** otherwise; units absent now are
**removed**. That is 132k pointer compares. The base inventory (types, variables, instances, lists, resources, field-name
strings, `fixed`, `orders`, `reserved_prefixes`, `string_registration`) is one contributor per section: first version diffs
it against the previous by key and content (O(base), no sort, no tree); later its producers hand deltas directly (slice C).

#### 3.3 Applying it

For each removed/dirty contributor: decrement its old rows; a key reaching 0 refs is removed. For each dirty/new
contributor: add its rows; an unseen key is fresh. Then number, **per table, with one pure policy function used by both the
delta path and the full build** (`fn renumber(table, state, removed, fresh_in_order) -> assignments delta`):

1. Table with a supplied full `orders` (class table): index = position in the new order. Diff old vs new order; every key
   whose position changed is `moved`. O(types).
2. Other tables: survivors keep their index (as `stabilize` does). Each removed non-fixed, non-prefix index is a hole;
   holes are filled by **moving the highest-indexed non-fixed key down** (swap-remove), repeated until the range above the
   prefix is contiguous again, skipping `is_reserved_table_index` holes. Then fresh keys are appended in the table's current
   fresh order. This replaces "a table that lost a key renumbers": `stabilize` gets the same swap-remove so the full build
   with previous bindings produces identical numbering (this is what makes verify an exact comparison).
3. Fresh order is today's order restricted to fresh keys: Procedure = the declaration roster (`append_orders[Procedure]`)
   filtered to fresh, then fresh `ArgumentSource`/`Initializer` keys in contributor replay order (`procedure_order`); String
   = registration events filtered to fresh ids, then remaining fresh strings in replay order (`string_order::complete_with`,
   including the first-root-callable supplement); others = canonical key order. Extract these as functions over an
   iterator of fresh keys so the full path calls them with "all keys fresh".
4. `fixed` pins and `reserved_prefixes` are inputs of the base contributor; a change to either falls back to the full build.

`rebind_units` = dirty units ∪ `users[k]` for every moved key `k`. `users` is filled from each unit's frozen code
relocation references when its contribution is added (dedupe per unit) and cleared when removed.

#### 3.4 What the rest of the link stage does with it

- `LinkTables` keeps its API (`index`, `content`, `content_value`, `slots`, `string_contents`, `link_from`,
  `bind_relocations_from`) but is a view of the session state; `assignments()` (the `BTreeMap`) becomes a lazily built
  legacy view (`OnceLock`) so unconverted callers and tests keep working; converting each hot caller off it is part of D/E.
  Add `delta()` and `table_order(table) -> &[Option<Key>]`.
- `current_images::issue` links only `rebind_units` plus units with no image; every other unit's `CurrentImage` is carried
  from the previous batch (the session keeps the previous `FrozenUnit` image by `UnitId`). `LatestImage`'s own checks stay
  as the per-unit guard.
- `FrozenBatch` gains the `LinkDelta` for composition.

#### 3.5 Transactions and concurrency

A request checks the session state out exclusively (`Mutex<Option<Box<State>>>`). If it is checked out (a concurrent or
ephemeral request), that request runs the full build: always correct. The delta is applied with an undo journal
(`Vec<(Key, Option<Row>)>` plus table order edits); on any error, or when the request does not publish
(`publish_successful` false, the `ArtifactAttempt` protocol `RetainedBindings` uses today), the journal is rolled back.
No stored layout changes in D (the session is memory only; restored sessions start with a full build).

#### 3.6 Proof obligations (D)

- `DMB_LINK_VERIFY=1`: after the delta, run the full build with the previous bindings on the complete inventory and
  compare key set, every content, every index, slots; link every unit and compare with the carried images. Print
  `native link delta mismatch` lines; 0 over the eight edit shapes plus: body edit that drops a string, body edit that adds
  one, proc removal, var removal, type add in the middle of the class order, type removal, `.dme` file add/remove.
- cargo tests in `dm-link`: random add/remove/change sequences of contributors, delta result equals full build with
  previous bindings after every step; rollback restores the state exactly; reserved indexes and prefixes never assigned.
- `cargo check -p dmbc --bin dmbc`; `dmb-equiv` vs cold on both dmes with the general-path log line captured.
- Report `link.*` CPU-s before/after per shape. Target: link stage proportional to the delta (tens of ms for a body edit).

Land D in two commits if it helps: D1 session + numbering policy + verify, with `current_images` still relinking all;
D2 `users` index and carried images.

### 4. E: composition as a delta on a retained model

#### 4.1 State

`RetainedGeneration` already owns a validated model per session. Make the **`Dmb` model itself** the retained product,
plus `encoded: Vec<Section>` where `Section { bytes, rows: Vec<Range<u32>> /* per-row byte range when rows are
independently encoded */, position_dependent: bool }`.

#### 4.2 Applying `LinkDelta` and the class delta

- Strings: write `added`/`moved`/`removed` rows into `dmb.strings` by index (the table stays contiguous because the link
  numbering is). No full `bind_assignments` walk: composition reads `LinkDelta` and `table_order`.
- Procedures: re-emit only rows of `rebind_units`, added/removed/moved procedure keys and units whose frame or metadata
  recipe changed (`metadata_recipe` pointer identity); every other `dmb.procs` row stays. `frame_contribution::emit` interns
  strings: route it through the session's string numbering so a row's strings are part of its contributor rows (they must
  already be, or D's refcounts are wrong: check `FrameContribution`/`record_string` and fix there, not with a second table).
- Classes (types, mobs, members, headers, callback flags): `class_projection` keeps per-class materialized records keyed by
  class symbol; a class is dirty when its plan row changed (digest of the class's rows in `ClassProjection`) or when it
  references a moved key (`users` for classes: fill a second reverse index `Key -> classes` when a class's records are
  materialized). Clean classes keep their records; a class-table reorder (`moved` Type keys) rewrites the type indexes in
  the records that reference them, found through the same reverse index.
- Engine image decode (`Dmb::from_bytes(engine_bytes)`) happens once per session, not per request.
- `stage.apply` (non-text output stage: maps, instances): keep whole for the first version unless measurement shows it
  matters; it is behind the same rule (full rebuild of that part is its fallback).

#### 4.3 Encoding and publication

Each DMB section is encoded from the model by its existing encoder. A section whose rows did not change keeps its bytes.
For a changed section: if rows are independently encoded and position-independent, splice the changed rows; if the
encoding is position dependent (strings: position-XOR lengths, XOR-jump data; check `FORMAT.md` per section and record
the answer in a table in the doc), re-encode from the first changed row to the section end. The output is the
concatenation; publication writes from the first changed byte offset onward when the previous published file is the
session's own previous output (verify by length and a stored digest of the prefix), otherwise the whole file. Header
fields that depend on totals/flags are recomputed every request (cheap).

#### 4.4 Proof obligations (E)

- `DMB_COMPOSE_VERIFY=1`: compose the full model from scratch from the same batch and compare model equality (the existing
  "exact model equality is authoritative" check in `generation.rs`) and encoded bytes equality. 0 mismatches over the same
  shape list as D.
- `dmb-equiv` vs cold on both dmes; `cargo check`; tests for section splice and for prefix-preserving publication.
- Bump `variant_spill::VERSION` if the spilled generation layout changes.

### 5. C, F, G after D and E

- C (initializers, ABI rows, `init.local_warnings`, `classify.values`, `class_projection`): the same rule. Each is keyed by
  scope (class / global / body); a scope is dirty when its declarations changed or a recorded answer it read changed (the
  B1/B2 receipt machinery already answers "did any read of this record change"). Clean scopes carry their artifact; the
  base link contributors of 3.2 then come as deltas.
- F: for each admitted shape, A/B the general path against the patcher on that shape (CPU-s and wall). When the general
  path is within noise or better, delete the shape. `retained_output_append.rs`, `retained_output_defaults.rs`,
  `retained_output_statics.rs` go first, `admit`/`splice` last. No shape is ever added or widened meanwhile.
- G: `.dme` file add/remove is contributor add/remove (nothing special once D exists); diagnose
  `a_new_process_patches_another_declaration_sets_stored_base`; tick S6/S7.

### 6. Things the lane must verify before relying on them (I read the code, I did not run it)

1. Unchanged units reach `link_prepared_execution` with pointer-identical contribution owners (3.2).
2. Every string a unit or its frame/metadata causes in the output is in that unit's contributor rows (4.2).
3. Nothing but `stabilize`'s own comment requires "renumber on removal" (grep consumers of procedure/string index order;
   composition says it emits rows in table-index order and needs contiguity only).
4. Which callers iterate `tables.assignments()` and how hot each is.
5. Whether two requests of one session can link concurrently in the daemon (3.5 assumes rare; the fallback covers it).
6. `dmb-equiv --ignore-order` treats swap-removed numbering as equivalent (it already accepts appended numbering).
If one of these is false, do not work around it locally: say which and adjust the design section in the doc.

### 7. Lane 8: the section 6 checks and what changed in the design

Results of section 6 (lane `tools/dmb-incremental-core-8`):

1. Holds. `procedure_artifact::Contribution` carries `artifact: Arc<ReusableProcedureArtifact>`, and `rebind` clones the memo's
   `Arc`, so an unchanged unit reaches the link with the same artifact pointer. Its debug origins are bound per request, so a
   contributor is clean when the artifact pointer is equal **and** its `FrozenDebugOrigins` paths are equal
   (`UnitLinkSource::same_as`); a path compare is O(origins of that unit).
2. **False today.** Composition interns strings the link never numbers: `frame_contribution::emit` (`record_string`: local
   and argument names, proc path, display name, category text, and the `StringRequest`s of a frame), `helper_metadata::emit`
   (helper local names), `class_projection` (class path, display and letter strings) and `class_projection/headers.rs` (header
   leaves and values) all call `StringIndex::intern`, which reuses an equal link string or appends a row after the link's
   strings in emission order. So a unit's output strings are not all in its contributor rows, and a removed unit's
   composition strings stay until a full composition. E1 must move these into the contributors (the design's "fix there,
   not with a second table"): each frame's and class's strings become `Key::String` rows of the contributor that emits them.
3. Holds. Composition needs contiguity only: `plan.canonicalize()` sorts by index, and argument-source references take their own
   order. Nothing else reads "a table that lost a key renumbers".
4. Callers of `assignments()`: composition's assignment walk and `renumber_engine_classes` (hot: both now walk
   `iter_assignments()`, unordered; an error re-walks the sorted view so the first error stays the cold one), `engine_link.rs`
   (engine capture, once per session), `heap_census` (opt-in), `retained_output_resources.rs`/`retained_output_statics.rs`
   (the patcher, deleted in F), `variant_spill.rs` (spill store) and tests. `assignments()` is now a lazily built sorted view
   (`OnceLock`) over the hash-sharded index map.
5. Holds as written: a checked-out session sends a concurrent request to the full build with the previous bindings.
6. Checked by the D1 `dmb-equiv` runs (results below).

Changes to the design text, and why:

- **3.5 undo journal.** The session state is held in `ShardedMap`s (`dm-link/src/sharded.rs`: 256 `Arc`'d hash shards; a clone
  shares every shard and a write copies only the shard it touches). A checkout keeps the state as it was before the request
  (`Checkout::before`), which costs one shard copy per touched shard, and rollback is putting that state back. This is the
  journal, kept by the data structure instead of a `Vec` of edits; it restores the state exactly (tested).
- **3.3 point 4 (fixed pins change).** Falling back to the full build when `fixed` changes would decline every edit that
  changes `frame_records` (shared var/static record indexes are pins). Instead the numbering policy takes the pins as input per
  table: a table renumbers in canonical order when a pin lands on a previous row, a previous row sits below the prefix, or
  the previous numbering already had holes (`numbering::carry_table`); otherwise survivors keep their indexes and the policy of
  3.3 point 2 applies. `stabilize` calls the same function, so verify stays an exact comparison. A `reserved_prefixes`
  change is the same case (a row below the prefix).
- **The resource table keeps content-key order.** The resource rename patch (`retained_output_resources.rs`) permutes a table
  in that order and declines otherwise (`dmbc` test `a_changed_resource_that_a_retained_initializer_links_compiles_whole`
  showed it: after swap-remove the next resource edit compiled whole). Until F deletes that patch, `numbering::carry_table`
  renumbers the resource table in key order whenever it changes (a few thousand rows; the old `stabilize` did the same on
  removal). Not a new shape: the patch admits exactly what it admitted before.
- **3.2 base inventory.** The base contributor is diffed row by row each request (O(base)); slice C replaces this with deltas.
- **Rebuild instead of full build.** When the delta cannot be proven (a declaration roster or string lead order that a fresh
  key would not follow), the session rebuilds itself by applying every contributor numbered against the previous indexes
  (`LinkSession::rebuild`), which is the same function the full build evaluates; a link error goes to the full build, so the
  error is the cold one. Each decline prints its reason through `dm_profile::detail_note`.

### 8. D2: carried images (lane 8)

- **No `users` reverse index.** An image is carried by its own guard instead (`LatestImage::link_counted`): the request's
  `LinkDelta` names the bindings it is relative to (`LinkDelta::previous`); when those are the bindings the image was
  certified against, no slot alias changed, and none of the image's relocation answers is the old index of a moved or removed
  key (`LinkDelta::invalidates`, a hash set of those indexes built on first use), binding again would give the same answers
  (the same code, debug origins and slots resolve the same keys; a key that was added cannot be in a previous successful
  answer), so the image carries to the request's bindings. This is `rebind_units = dirty ∪ users[moved]` evaluated per unit
  from data the image already holds: no index to keep in step, no memory per key. The answers carry no table, so an equal index
  in another table rebinds needlessly (a superset, never a miss). The check is free when the delta moved and removed nothing
  (an appended string, a body edit), and one pass over the image's answers otherwise.
- A rebuild's delta is relative to the same previous bindings (its numbering starts from the previous indexes), so it carries
  too; its `slots_changed` compares the new slots with the previous bindings' slots.
- `DMB_LINK_VERIFY=1` binds every carried image again and prints `native link delta mismatch: a carried image binds
  differently now`, then `native link image verify: N carried, M mismatches`. `DMB_TIMINGS_DETAIL=1` prints
  `detail link.images same= carried= bound= moved= removed=`.
- `DMB_INCREMENTAL_OUTPUT=0` declines every retained-output patch (`cold::incremental_output`), so the general path runs on
  an edit the patcher would take: the verify runs below and slice F's A/B use it.

### 9. D measured (lane 8; test variant, own-namespace hot daemon, 4 workers, loaded desktop)

Harness: `data/lane8/{run_shapes.sh,shapes.py,stages.py}` in the lane's slot (not committed). One edit of
`code/content/metrics/metrics_hooks.dm` per request; every state of a run is distinct and salted per run, so no request
hits a stored output. CPU-s is the daemon process's `TotalProcessorTime` delta per request; link s is the wall between the
`cold.required_types` and `cold.linked` request marks. Base = the published compiler of origin/master 709d4dcbf76 (no
`tools/dmb` change since 98f11794661), patches on. D = this lane with `DMB_INCREMENTAL_OUTPUT=0` (every edit on the general
path). The order of shapes is the harness's: each is a step from the previous state.

| shape | base CPU-s / path / link s | D CPU-s / path / link s | D link delta |
|---|---|---|---|
| newtype | 46.1 / full / 6.27 | 46.6 / full / 1.57 | 2 added, 36,556 moved (Type 34,528, Variable 2,028); images 34,747 carried, 97,442 bound |
| addvar | 34.8 / full / 6.08 | 29.0 / full / 0.93 | 2,028 moved (Variable); 127,336 carried |
| rmvar | 30.0 / full / 2.68 | 28.1 / full / 0.90 | 2,028 moved (Variable); 127,336 carried |
| body | 7.1 / patch / - | 16.2 / full / 1.28 | 1 content changed, previous bindings kept; 130,943 same |
| addstr (body adds a string) | 7.9 / patch / - | 16.0 / full / 1.21 | 1 added; 130,943 carried |
| dropstr (body drops it) | 6.9 / patch / - | 17.8 / full / 1.11 | 1 removed, 0 moved; 130,943 carried |
| header | 30.3 / full / 3.23 | 28.5 / full / 0.97 | 4,700 moved (Variable); 117,302 carried |
| rmproc (proc removal) | 31.8 / full / 3.15 | 30.1 / full / 1.26 | 1 removed, 4,700 moved (Variable) |
| reparent | 36.6 / full / 3.31 | 35.0 / full / 1.14 | 33,901 moved (Type) |
| midtype (type added mid class order) | 33.2 / full / 3.21 | 31.0 / full / 1.17 | 1 added, 36,561 moved |
| dmeadd (`.dme` file added) | 34.9 / full / 2.97 | 33.7 / full / 1.61 | 4 added, 36,557 moved |
| rmtype (type removal) | 33.3 / full / 4.08 | 29.0 / full / 0.82 | 1 removed, 2,656 moved |
| dmerm (`.dme` file removed) | 34.4 / full / 2.73 | 31.9 / full / 1.47 | 4 removed, 36,556 moved |
| revert | 28.6 / full / 2.85 | 28.1 / full / 1.18 | 1 removed, 36,560 moved |

(noop is an output hit in both, 1.8 and 2.9 CPU-s.) The link stage went from 2.7-6.3 s to 0.8-1.6 s. Of what is left on a body
edit (1.28 s): `link.session.rows` 0.55 (the base contributor's row diff, O(base): slice C), `link.setup` 0.22, contribution
sources 0.12, initializers 0.09, `current_images` 0.04 (was 0.3-0.8). Every request has 1,246 dirty contributors whose row diff
is empty: the base inventory (rebuilt per request) and the 1,245 initializer contributors (`FrozenInitializerContribution` is
built per request); both are slice C. A class-order change moves every later type (Type takes its full order) and the
Variable table renumbers when a shared record pin moves (`numbering::carry_table`: a pin on a previous row), so those
edits rebind 5k-97k images; the request CPU-s is unchanged there because the rest of the pipeline is still whole-program.

Proof: `DMB_LINK_VERIFY=1 DMB_INCREMENTAL_OUTPUT=0` over all fifteen shapes: 0 mismatches of tables (383,793-383,799 keys
compared each request) and 0 mismatches of carried images (34,692-130,943 carried per request).
On the production dme (`-DCBT`, own daemon): newtype and midtype edits on the general path took the delta (28,174 dirty
contributors per request there: the base and 28,173 initializers), 0 table and 0 image mismatches.

`dmb-equiv --all --ignore-debug --ignore-order` of the daemon output against a cold `--no-daemon --no-cache` compile of the
same tree: **EQUIVALENT** on `fluffstation.test.dme` (state `dmerm`, after fourteen general-path edits; its log line `native
link: delta (contributors 130863 clean, 1246 dirty [base 1, Initializer 1245], 1 removed; keys 0 added, 4 removed, 36556
moved ...)`) and **EQUIVALENT** on `fluffstation.dme` (state `midtype`; `native link: delta (contributors 116071 clean, 28175
dirty ..., 0 removed; keys 2 added, 0 removed, 26505 moved [Type 24750, Variable 1755] ...)`).

Tests: `cargo test -p dm-link` 42 passed (the randomized contributor add/remove/change sequences against the full build with
previous bindings, rollback, the carried-image delta checks). `cargo test -p dmbc --lib`: 1142 passed, 1 failed, the
pre-existing `intrinsic_initializer_facts::tests::every_mutability_receipt_has_exact_native_src_assignment` (below).
`cargo check -p dmbc --bin dmbc` clean. No stored layout changed (`variant_spill::VERSION` unchanged: the session is memory
only, and a restored session starts with a rebuild numbered against its restored bindings).

Baseline of the two lib tests lane 6 saw fail, on clean origin/master 709d4dcbf76 (`cargo test -p dmbc --lib`, 1141 passed,
2 failed), both pre-existing and unrelated to link:
- `fs_watch::link_tests::rearming_a_distrusted_root_stops_the_old_watcher`: "exactly one reader thread per root", left 12
  (3 on another run, passing on a third): the watcher's reader-thread count is process-wide state that parallel tests share.
  Flaky under the parallel test runner.
- `intrinsic_initializer_facts::tests::every_mutability_receipt_has_exact_native_src_assignment`: `unwrap()` on `None` at
  `intrinsic_initializer_facts.rs:94`: the checked-in fixture `control.native.bin` has no proc path starting `mutable_`.
  Fails every run.

### 10. Where lane 8 stopped, and the next action

D (D1 88f1292a876, D2 19a61e48803) is landed with its proofs. E, C, F and G are not started. The next action is E1, and it
starts with section 7 item 2: composition interns strings the link does not number (`frame_contribution::record_string` and
its `StringRequest`s, `helper_metadata::emit`, `class_projection` class strings, `class_projection/headers.rs`). Make each of
those a `Key::String` row of the contributor that emits it (the unit's `UnitLinkSource` rows for frame and helper strings; a
class contributor, or the base until C, for class and header strings), so `StringIndex::intern` only finds strings and never
appends. Then the retained `Dmb` model can take the link delta by index (section 4.2): strings by `added`/`moved`/`removed`,
procedure rows for dirty units plus moved procedure keys, every other row kept. Measure with the harness of section 9 and
`DMB_INCREMENTAL_OUTPUT=0`; the per-request floor today is the rest of the whole-program pipeline (16 CPU-s on a body edit on
the general path against 7 for the body patch), which is what E and C remove.

### 11. Slice E revised after lane 8 (coordinator, 2026-12-06)

D is landed (D1 88f1292a876, D2 19a61e48803). This section replaces section 4.2's string bullet and fixes the order of
work; the implementing lane (`tools/dmb-incremental-core-9`) keeps it current as it lands.

Unchanged rules: never add or widen an admitted shape in `retained_output*.rs`; the full build is the same function on
"everything new" and is the fallback and the verifier; a decline prints its reason; `cargo check -p dmbc --bin dmbc`
before every landing; `dmb-equiv --all --ignore-debug --ignore-order` vs a cold `--no-daemon --no-cache` compile on both
dmes for every slice; no new crates.

#### E0 (first commit, small): commit the measurement harness
Lane 8's harness (`run_shapes.sh`, `shapes.py`, `stages.py`, `equiv.sh`, `prod.sh`) was never committed and is gone.
Rebuild it from doc section 9 under `tools/dmb/scripts/incremental_bench/` (own `DMB_DAEMON_NAMESPACE`, scratch under the
lane's worktree `data/`, never by-hand writes under E:/fluff-cache) and commit it. Every later number comes from it.

#### E1: every output string is a link row (closes section 6 item 2)
Problem: `StringIndex::intern` appends strings the link never numbered (frame/helper/class/header strings), so string
rows have no owner, a removed unit's strings linger, and the retained model cannot take the link delta by index.

Decision: **the listing of a producer's strings is separated from their emission, and the listing is link input.**
1. Each producer gets a pure `string_demands()` that returns the exact strings its `emit` will ask for, from the same
   inputs `emit` reads minus link indexes:
   - frame (`frame_contribution`: proc path, display name, category, local and argument names, its `StringRequest`s)
     and helper metadata (`helper_metadata`): per unit. Compute once per `ReusableProcedureArtifact` + metadata recipe and
     memoize on those `Arc`s (pointer identity), so a clean unit lists nothing again. These rows join that unit's
     `UnitLinkSource` contribution; a metadata-recipe change makes the contributor dirty (it already must, since its rows
     differ).
   - class strings (`class_projection`: path, display, letter strings): **one contributor per class**, keyed by the class
     symbol, content = the class's plan-row digest. This is deliberately not "the base until C": E2 needs per-class
     dirtiness and a `Key -> class` user relation anyway, and a per-class contributor is that relation (a class is dirty
     iff its contributor is dirty or `LinkDelta::invalidates` one of the indexes its records hold, the same guard D2 uses
     for images; no separate reverse index).
   - header leaves/values (`class_projection/headers.rs`): one `header` contributor.
   If a producer's demands genuinely depend on a link result (an index decides WHICH string), stop and report it; do not
   add a second pass.
2. `StringIndex::intern` becomes `find`: a miss is a bug. In `DMB_LINK_VERIFY=1` it prints the string and producer; in a
   normal request it declines to the full build with a reason line (full build uses the same listing, so it has the row).
   Add a debug assertion that the set of strings `emit` found equals the producer's listing (catches over-listing, which
   would leak rows).
3. Numbering consequence: these strings no longer sit after the link strings in emission order; they are numbered by the
   one policy. Reserved prefixes/lead order are untouched. `--ignore-order` equivalence must hold; if any consumer depends
   on the old tail order, report it.
4. Proof: section-9 shapes with `DMB_LINK_VERIFY=1 DMB_INCREMENTAL_OUTPUT=0`, 0 mismatches; after `rmproc`, `rmtype`,
   `dmerm` the string table has no row without a contributor (add a session invariant check: every string row's refcount
   > 0, run in verify mode); dmb-equiv both dmes. Land E1 alone.

#### E2: the retained `Dmb` model takes deltas (section 4.1/4.2 as written, with these fixes)
- Strings: apply `added`/`moved`/`removed` by index. No `bind_assignments` walk.
- Procedures: re-emit rows of dirty unit contributors and rows whose answers `LinkDelta::invalidates` (the D2 guard);
  keep the rest.
- Classes: re-materialize dirty class contributors and classes invalidated by the delta; a Type reorder rewrites type
  indexes in place for invalidated classes only. Engine decode once per session.
- `stage.apply` (maps/instances) stays whole in this slice; measure it and report its share.
- `DMB_COMPOSE_VERIFY=1` compares the delta-built model with a from-scratch composition of the same batch (model
  equality, then bytes). 0 mismatches over all shapes on both dmes. Rollback: same snapshot scheme as the link session
  (a failed request leaves the previous model). Bump `variant_spill::VERSION` only if a stored layout changes.
Land E2 alone, with the section-9 table re-measured (CPU-s and compose wall per shape).

#### E3: section-wise encode and prefix-preserving publication (section 4.3 as written)
Record the per-section position-dependence table in the doc from `FORMAT.md`. Land alone with tests for row splice and
for publication from the first changed byte (and the whole-file path when the on-disk file is not our previous output).

#### Then C (only after E1-E3 are landed and measured)
Per-request rebuilt inputs: the base inventory and the 1,245 (test) / 28,173 (production) initializer contributors are
rebuilt and re-diffed every request. Make both retained: a contributor is rebuilt only when its inputs changed
(pointer identity of what it is derived from), so a body edit presents O(changed) dirty contributors. Report what the
remaining whole-program stages are after C before starting F. Do not start F (deleting patcher shapes) in this lane
unless the general path is at or below the patcher's CPU-s on body/addstr/dropstr; report the numbers instead.

#### Reporting
Per landed slice: commit, the re-measured table (base vs now, patcher off), verify/equiv results, tests, and anything in
this design that was wrong against the code (say what you did instead and why). If you must stop early, say exactly
which step is next and what state the tree is in.

#### E0 landed: the harness (lane 9)

`tools/dmb/scripts/incremental_bench/`: `shapes.py` (the edit shapes as cumulative, per-run salted states of
`code/content/metrics/metrics_hooks.dm`, an extra file and its `#include`), `run_shapes.sh <label> <dmbc.exe> [test|prod]
[shape ...]` (own daemon namespace `ib-<label>-<pid>`, the compiler copied into `data/incremental_bench/<label>/` first, the
daemon's CPU-s per request from its `TotalProcessorTime`, `EQUIV_AFTER=<shape>` for a cold compile and `dmb-equiv` of that
state), `stages.py` (the table: CPU-s, wall, path, link s = rmark `cold.required_types` -> `cold.linked`, compose s = the
top-level `detail compose.*` timers, after s = `cold.linked` -> `daemon.build_returned`, the `native link:` delta line),
`equiv.sh` (`dmb-equiv --all --ignore-debug --ignore-order`) and `prod.sh` (the production dme). Shape order: warm, noop,
newtype, addvar, rmvar (removes a var the type had from the start, so the state is not newtype's again), body, addstr,
dropstr, header, rmproc, reparent, midtype, dmeadd, rmtype, dmerm, revert.

#### E1 as built (lane 9)

Measured before the change (test dme, warm request): composition appended 327,555 strings the link never numbered
(types 76,168, frames 197,322, members 54,065; headers, helpers, initializers and the builtin `vars` record 0).

- Listing: `frame_contribution::string_demands` (local and argument names, the path for the unit's declaration
  provenance, display, description, category) and the helper local names join each `UnitLinkSource`, which now carries
  the declaration provenance and the prepared ABI so `same_as` sees a metadata change. Initializer local names join each
  `InitializerLinkSource` (its content suffix already holds them). `class_projection::string_demands` lists the class
  skeletons (path, display, letter), members (declaration and assignment text defaults, native selector names of
  intrinsic non-header fields), headers, the world/client configuration and the statics: one `Keyed(Type(path))`
  contributor per class, `Base(1)` headers, `Base(2)` configuration, `Base(3)` statics. `bind_global_records` lists
  `vars` with the builtin record.
- Departure: the client configuration order is read from the supplied `orders[Type]` (index = position), the input the
  link numbers types from, not from the link result; the writers use the link's type indexes. Verify mode would show a
  disagreement as a miss.
- Departure: a miss does not decline. Composition is still whole in E1, so there is no cheaper path to decline to; the
  string is appended as before (output correct) and `native compose: N strings not numbered by the link [producer=n]
  samples ...` is printed on every request that has one. E2's delta path declines on a miss.
- Over-listing check: instead of a per-producer found-set assertion, the E1 output is compared with `dmb-equiv
  --ignore-order` against the pre-E1 compiler's output of the same state: a listed string composition never asks for
  would be an extra string-table row there.
- Session invariant: in `DMB_LINK_VERIFY=1` the link prints `native link verify: N orphan string rows` (numbered string
  keys no current contributor holds, pins excepted; `LinkSession::orphan_strings`).
- Cost found by the table: a shape that adds a name now adds a String key, and the session renumbered the whole
  string table (about 700k rows) for it (`link.session.numbering` 0.05 s -> 1.1-1.5 s on newtype/addvar). A table that
  only gained keys (no removal, pins, prefix and order unchanged) now takes `LinkSession::append_fresh`: the carry
  rule's checks on the previous rows (a bitmap, no key-map walk), then the fresh keys appended after the highest
  index, the same numbers `carry_table` + `allocate` give (`DMB_LINK_VERIFY=1` compares them with the full build).
- The class listing is memoized on the identity of its inputs (projection types, fields and statics, engine classes,
  type order, world name; one slot that holds them), so an unchanged class side lists nothing and its contributors are
  clean by pointer.

E1 measured (test dme, `DMB_INCREMENTAL_OUTPUT=0`, base = the published compiler of origin/master d1c4cf3d391's
`tools/dmb` tree; one run each on a loaded desktop, so a second either way is noise; `link`, `compose`, `after` as in
`stages.py`). Verify (`DMB_LINK_VERIFY=1`): 0 mismatches, 0 orphan string rows and 0 appended strings on all 15
requests; `dmb-equiv` EQUIVALENT after dmerm on both dmes and against the pre-E1 compiler's cold output.

| shape | CPU-s base | CPU-s E1 | wall base | wall E1 | link s base/E1 | compose s base/E1 | after s base/E1 |
|---|---|---|---|---|---|---|---|
| warm | 131.00 | 88.98 | 76.86 | 56.71 | 2.76/8.84 | 6.03/5.45 | 10.11/8.82 |
| noop | 6.13 | 1.21 | 9.44 | 2.24 | -/- | -/- | -/- |
| newtype | 43.82 | 35.61 | 32.23 | 21.68 | 1.00/1.70 | 2.27/2.79 | 4.02/4.10 |
| addvar | 28.53 | 29.08 | 16.97 | 17.74 | 1.06/1.85 | 3.34/2.92 | 4.81/4.60 |
| rmvar | 30.50 | 29.62 | 19.25 | 17.20 | 1.14/1.44 | 2.76/2.49 | 4.25/3.93 |
| body | 16.48 | 15.66 | 13.13 | 10.94 | 0.87/0.81 | 3.20/1.96 | 4.58/3.21 |
| addstr | 16.66 | 15.09 | 12.22 | 12.01 | 1.16/0.76 | 2.80/3.53 | 4.30/5.54 |
| dropstr | 17.33 | 16.71 | 12.30 | 12.58 | 1.18/1.57 | 2.94/3.44 | 4.49/4.87 |
| header | 28.03 | 29.88 | 15.75 | 19.28 | 1.05/1.49 | 2.76/3.77 | 4.77/5.30 |
| rmproc | 31.03 | 28.19 | 19.50 | 17.56 | 1.62/1.75 | 2.96/2.19 | 4.46/4.01 |
| reparent | 32.92 | 33.68 | 19.68 | 19.45 | 1.10/1.45 | 2.87/2.48 | 4.16/3.70 |
| midtype | 31.08 | 29.93 | 19.68 | 18.14 | 1.05/1.74 | 4.14/2.66 | 6.52/3.88 |
| dmeadd | 35.50 | 30.66 | 32.29 | 19.62 | 3.18/1.94 | 7.93/2.34 | 10.24/4.54 |
| rmtype | 33.03 | 28.76 | 35.94 | 16.97 | 1.57/1.68 | 4.27/2.54 | 12.10/5.17 |
| dmerm | 33.70 | 32.01 | 22.81 | 18.18 | 1.70/2.33 | 3.17/2.88 | 5.25/4.17 |
| revert | 30.54 | 25.68 | 23.65 | 15.64 | 2.05/1.99 | 3.38/2.49 | 5.05/3.52 |

The link pays for the class listing when the projection changes (`link.class_strings` about 0.45 s; reused by
the memo on body/addstr/dropstr). E1 is the ownership step E2 needs, not a speed step.

### 12. Lane 10: the whole request, stage by stage

Lane `tools/dmb-incremental-core-10`. Every request mark now carries the daemon process's CPU since the request arrived
(`detail rmark <label>: <wall>s cpu=<cpu>s`, `dm_profile::request_mark`), and `stages.py` cuts the request into the
intervals between consecutive marks and gives each to the stage of the mark that ends it (its `STAGES` table; a mark no
rule names shows as its own column `?<label>`, so a new mark cannot hide). Columns, each `wall s/CPU-s`:

- admission: the daemon's slot serial, memory and worker admission. In the harness this is the previous request's work
  after its reply (`spill_patch_base_after_whole_compile` holds the slot), not this request's: it shows only when requests
  follow each other at once (noop 4.07 s after warm, dropstr 3.10 s after addstr).
- inputs: session validation (file-watch sync, directory proofs, input validation), input scan, source context.
- frontend: the frontend build, source checks, the patch source shape, the frontend handoff and captured facts.
- resources: resources and maps, linking inputs. patch: the patch attempt before the general path (declined by
  `DMB_INCREMENTAL_OUTPUT=0`). startup, abi, init (initializers and source strings), lowering, required (modified
  initializers, required types), link (`cold.required_types` -> `cold.linked`), compose (prepared -> sealed -> composed),
  publish (pair store, patch base, install, resource manifest), final (finalization and the reply), unacc (the client's
  wall minus the last daemon mark: connect, transfer, client start and exit).

Every interval of the request lands in a column; the columns sum to the client's wall within the `unacc` column, which is
0.14-0.43 s on every edit shape (no unaccounted stage over 0.5 s). Parts are the `detail <timer>` lines (`stages.py
--parts`).

Test dme, `DMB_INCREMENTAL_OUTPUT=0` (every edit on the general path), own-namespace daemon, 4 workers, release build of
origin/master 98849056399 plus the mark change; one run on a loaded desktop (a second either way is noise: midtype's
compose 9.98 and revert's publish 9.38 are single stalls).

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 62.57 | 127.67 | 0.00/0.0 | 0.00/0.0 | 2.12/4.4 | 14.43/31.8 | 6.02/5.5 | 0.01/0.0 | 1.52/2.7 | 3.96/10.2 | 5.91/15.5 | 17.81/44.7 | 0.25/0.3 | 5.54/6.0 | 3.23/4.4 | 0.80/0.3 | 0.57/1.1 | 0.39 |
| noop | hit | 8.20 | 6.19 | 4.07/1.9 | 0.00/0.0 | 0.91/1.4 | - | - | - | - | - | - | - | - | - | - | - | 1.48/0.8 | 1.74 |
| newtype | full | 34.39 | 45.22 | 0.00/0.0 | 0.00/0.0 | 1.62/3.0 | 3.08/8.0 | 15.09/5.4 | 0.07/0.1 | 0.57/1.0 | 1.26/2.4 | 2.74/8.1 | 3.75/8.4 | 0.26/0.2 | 1.43/1.9 | 3.35/4.0 | 0.92/0.5 | 0.10/0.5 | 0.17 |
| addvar | full | 19.87 | 29.27 | 0.10/0.0 | 0.00/0.0 | 0.90/1.2 | 1.74/4.2 | 2.77/1.7 | 0.12/0.1 | 0.53/1.0 | 1.19/1.9 | 3.36/7.2 | 0.88/2.5 | 0.22/0.2 | 1.88/2.0 | 4.19/4.9 | 1.65/0.5 | 0.16/0.5 | 0.19 |
| rmvar | full | 22.80 | 29.22 | 0.42/0.0 | 0.00/0.0 | 1.15/1.3 | 2.70/5.2 | 0.88/1.6 | 0.09/0.1 | 0.55/1.0 | 4.49/1.6 | 3.25/7.3 | 1.08/2.9 | 0.38/0.3 | 1.29/1.4 | 3.69/4.4 | 2.25/0.5 | 0.41/0.4 | 0.17 |
| body | full | 13.16 | 16.88 | 0.08/0.0 | 0.00/0.0 | 1.37/1.5 | 0.51/0.8 | 0.51/0.8 | 0.10/0.1 | 0.51/0.9 | 1.49/1.8 | 0.57/0.6 | 1.04/3.0 | 0.21/0.2 | 1.05/1.1 | 3.39/4.1 | 1.81/0.4 | 0.09/0.2 | 0.43 |
| addstr | full | 12.66 | 16.60 | 1.43/0.1 | 0.00/0.0 | 1.47/1.5 | 0.52/0.9 | 0.48/0.8 | 0.09/0.1 | 0.43/1.0 | 0.71/0.9 | 0.46/0.6 | 0.94/3.0 | 0.24/0.2 | 1.16/1.2 | 3.36/4.2 | 1.01/0.5 | 0.12/0.3 | 0.22 |
| dropstr | full | 14.96 | 17.68 | 3.10/0.1 | 0.00/0.0 | 1.17/1.4 | 0.58/1.0 | 0.58/0.8 | 0.20/0.1 | 0.47/1.0 | 0.74/0.9 | 0.44/0.6 | 1.05/3.0 | 0.28/0.3 | 1.55/1.6 | 3.38/4.2 | 1.12/1.0 | 0.12/0.4 | 0.18 |
| header | full | 14.99 | 28.54 | 0.00/0.0 | 0.00/0.0 | 1.52/1.8 | 1.47/3.9 | 0.52/1.4 | 0.11/0.2 | 0.62/1.1 | 1.14/1.6 | 2.53/6.8 | 0.97/3.0 | 0.26/0.2 | 1.31/1.6 | 3.25/4.3 | 0.95/0.5 | 0.17/0.4 | 0.17 |
| rmproc | full | 17.14 | 29.43 | 0.00/0.0 | 0.00/0.0 | 1.43/1.5 | 2.56/5.5 | 1.07/1.7 | 0.09/0.1 | 0.80/1.3 | 1.37/1.8 | 2.50/6.6 | 1.04/2.5 | 0.19/0.2 | 1.77/2.1 | 3.10/4.1 | 0.83/0.4 | 0.16/0.5 | 0.23 |
| reparent | full | 18.34 | 31.37 | 0.00/0.0 | 0.00/0.0 | 0.97/1.2 | 5.11/8.2 | 0.80/1.5 | 0.09/0.1 | 0.56/1.0 | 1.06/1.5 | 2.43/6.6 | 0.96/2.8 | 0.33/0.2 | 1.38/2.0 | 2.77/3.8 | 1.61/0.5 | 0.14/0.5 | 0.14 |
| midtype | full | 27.98 | 31.80 | 0.22/0.0 | 0.00/0.0 | 1.27/1.4 | 3.39/5.7 | 1.00/1.8 | 0.11/0.1 | 0.60/1.2 | 1.10/1.6 | 3.06/7.5 | 1.53/2.5 | 0.38/0.3 | 4.02/2.4 | 9.98/4.9 | 1.01/0.5 | 0.13/0.4 | 0.19 |
| dmeadd | full | 18.85 | 32.95 | 0.02/0.0 | 0.00/0.0 | 0.89/1.0 | 3.30/6.6 | 1.02/1.6 | 0.11/0.1 | 0.73/1.3 | 1.68/2.0 | 3.04/7.2 | 0.96/2.9 | 0.30/0.2 | 2.26/2.7 | 3.36/4.3 | 0.87/0.8 | 0.14/0.7 | 0.17 |
| rmtype | full | 17.91 | 29.15 | 0.00/0.0 | 0.00/0.0 | 1.05/1.2 | 2.41/5.3 | 1.09/1.6 | 0.11/0.1 | 0.65/1.1 | 1.14/1.6 | 2.79/7.1 | 0.87/2.7 | 0.22/0.2 | 1.68/1.8 | 3.00/4.1 | 2.57/0.4 | 0.15/0.5 | 0.16 |
| dmerm | full | 19.94 | 32.93 | 0.51/0.0 | 0.00/0.0 | 0.85/1.0 | 3.65/6.7 | 1.18/1.7 | 0.09/0.1 | 0.73/1.3 | 1.37/2.0 | 2.95/7.2 | 1.20/3.0 | 0.30/0.3 | 2.27/3.0 | 3.27/4.2 | 1.26/0.5 | 0.12/0.5 | 0.16 |
| revert | full | 25.69 | 30.47 | 0.00/0.0 | 0.00/0.0 | 0.95/1.2 | 2.72/5.4 | 0.87/1.5 | 0.08/0.1 | 0.64/1.1 | 1.21/1.8 | 2.75/7.0 | 1.05/2.6 | 0.24/0.2 | 2.40/2.9 | 3.09/4.1 | 9.38/0.5 | 0.16/0.5 | 0.16 |

Median over the fourteen edit shapes (wall s): compose 3.35, init 2.75, frontend 2.63, link 1.61, abi 1.20, publish 1.19,
inputs 1.16, lowering 1.04, resources 0.94, startup 0.58. On body: compose 3.39, publish 1.81, abi 1.49, inputs 1.37, link
1.05, lowering 1.04. **Composition is the largest stage on every shape**, so by the rule of this lane E2 comes first.

The parts that cost over 0.3 s on a body edit:

| stage | parts on body (wall s) | on declaration shapes |
|---|---|---|
| compose 3.39 | members_headers 1.06 (headers 0.54, members 0.31, callbacks 0.21), emit_procedures 0.47, encode 0.47, bind_assignments 0.38, sealing 0.36, patch_link 0.25, types_and_mobs 0.23 | the same, 2.8-3.7 |
| publish 1.81 | pair stored 0.73 (0.0 CPU), installed 0.60 (0.1 CPU), patch base 0.35: writing the 115 MB `.dmb` twice is I/O wall | 0.8-2.6 |
| abi 1.49 | abi.scheduled 0.92, abi.batch_inputs 0.42 | 1.1-1.7 |
| inputs 1.37 | session validation 0.37 (proofs, input validation), input scan 0.36 (`inputs.prepare_sources` 0.32), source context 0.20 (`query_db.revise` 0.20) | 0.9-1.6 |
| link 1.05 | `link.session.rows` 0.44 (the base contributor's row diff and the 1,245 initializers that are dirty every request), replay 0.17, setup 0.11 | 1.3-2.4; `session.numbering` 0.3-0.9 when a table renumbers |
| lowering 1.04 | candidate_roster 0.58, admission loop 0.33 | the same (2.7 on newtype) |
| init 0.57 | the stage is reused; reuse itself 0.37, source strings 0.16 | 2.3-3.4: classify.values 0.3-0.5, class_projection 0.35-0.67, local_warnings 0.3, default_index 0.2-0.4, startup_allocation 0.2, modifier keys 0.2, locators 0.2 |
| frontend 0.51 | source checks 0.27 | 1.5-5.1: the frontend build 1.5-4.1 (reparent: `tree.full_resolution_total` 3.26), source checks 0.3-0.5 |

Outlier worth knowing: newtype's resources stage took 15.1 s, all of it `resources.order.disk` 6.29 s inside
`resources.order.collect` 6.76 s (a resource-order disk read on the first new type); no other shape reads it.

With the patchers ON (same compiler, shapes warm, rmvar, then body/addstr/dropstr from rmvar's state so the declarations
are equal and the patch admits):

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 33.53 | 72.17 | 0.00/0.0 | 0.00/0.0 | 2.62/3.3 | 7.20/17.2 | 1.04/1.6 | 0.06/0.1 | 1.36/2.0 | 1.60/4.5 | 3.71/9.6 | 7.36/22.6 | 0.21/0.2 | 4.23/5.1 | 2.72/4.0 | 0.72/0.3 | 0.26/0.6 | 0.42 |
| rmvar | full | 16.09 | 30.82 | 0.00/0.0 | 0.00/0.0 | 0.91/1.2 | 2.00/4.5 | 1.14/1.8 | 0.06/0.1 | 0.58/0.9 | 0.88/1.4 | 2.52/7.8 | 2.51/4.8 | 0.30/0.3 | 1.74/2.3 | 2.36/3.4 | 0.82/0.3 | 0.12/0.6 | 0.16 |
| body | patch | 3.81 | 5.21 | 0.00/0.0 | 0.00/0.0 | 0.88/1.1 | 0.41/0.7 | 0.38/0.7 | 0.17/0.3 | 0.35/0.8 | 0.54/0.7 | - | - | - | - | 0.11/0.1 | 0.73/0.2 | 0.04/0.2 | 0.20 |
| addstr | patch | 6.35 | 6.62 | 0.00/0.0 | 0.00/0.0 | 1.10/1.3 | 0.43/0.9 | 0.41/0.7 | 0.11/0.1 | 0.40/0.7 | 0.58/0.8 | - | - | - | - | 1.11/1.1 | 1.92/0.3 | 0.14/0.2 | 0.16 |
| dropstr | patch | 6.12 | 6.50 | 0.00/0.0 | 0.00/0.0 | 1.90/1.2 | 0.45/0.9 | 0.64/0.9 | 0.12/0.1 | 0.48/0.8 | 0.76/0.8 | - | - | - | - | 0.85/1.0 | 0.72/0.3 | 0.05/0.1 | 0.16 |

The target for body/addstr/dropstr on the general path is therefore about 4-6 s wall and 5-7 CPU-s (13-15 s and 17-18
CPU-s today). The patch path still pays inputs 0.9-1.9, frontend 0.4, resources 0.4, startup 0.4, abi 0.5-0.8 and publish
0.7-1.9: a floor of about 3.5 s that no work on link or composition removes, and that the general path pays too.

#### Slice (a): the link's every-request dirty set (lane 10)

The design ordered E2 (the retained `Dmb` model takes deltas) first, because compose is the largest stage. Against the code,
E2 is blocked by the order composition numbers things in: `compose_records_core` appends the procedure frames' lists and
variables to the shared `dmb.lists` / `dmb.variables` before the class side (members, headers), so a class's rows have no
stable place a retained model could replace without renumbering everything after them. E2 first needs either a class-first
emission order or per-owner numbering with one remap at encode. That is a larger change than the lane had left, so lane 10
took candidate (a) instead: the link step's dirty set, which section 12 named as paying `link.session.rows` 0.44 s on a body
edit.

What made rows dirty every request:

- 1,245 `Initializer/Map` contributors. A map unit's initializer encoding was `None` on the memo-hit path, so each request
  built a new `Arc` and `same_as` (pointer equality) failed. Now the map unit memo (`map_memo_outputs/units.rs`,
  `RetainedUnit::encoding`) keeps the frozen `InitializerEncoding` beside the unit's code when the unit has no recipes, and
  `map_artifacts.rs` returns it on a hit and creates it once on a fresh build. No new state: the encoding is the artifact's
  own `encoding` field, kept with the unit it encodes.
- The one `Base` contributor (the whole base inventory, 700k rows), diffed in full every request. The inventory now records
  its sections as it is built (`LinkInventory::close_section`: engine, nontext, source_strings, modified, classes, globals,
  then the rest), and `link_tables` gives each section its own contributor (`BaseLinkSource`, a range of the shared
  inventory, `Base(16 + i)`). A section is clean when it is the same slice or its rows are equal, so only the sections a
  shape changes are diffed.

`native link:` now names the dirty set by kind (`base/<section>`, `Initializer/<kind>`), and
`detail link.session.rows_split` times the base sections. Dirty sets after the slice: body/addstr/dropstr/header
`base/source_strings + Proc` (before: base + 1,245 initializers + Proc); addvar/rmvar/newtype add `base/nontext` and
`base/classes` when declarations change. `base/source_strings` is dirty on every request (cheap: 0.01-0.03 s).

Base row diff (`rows_split`): body 0.44 -> 0.012 s, addstr 0.021, dropstr 0.010, header 0.013, rmvar 0.027; 0.28-0.56 s on
shapes that dirty `base/nontext` or `base/classes` (newtype, addvar, rmproc, midtype, dmeadd, rmtype, dmerm, revert).

Proof:

- `DMB_LINK_VERIFY=1`, `DMB_INCREMENTAL_OUTPUT=0`, 16 shapes: test dme 0 mismatches, 0 orphan string rows, 0 image
  mismatches on every delta. Production dme likewise (15 deltas).
- `dmb-equiv --all --ignore-debug --ignore-order` after dmerm against a cold `--no-daemon --no-cache` compile: EQUIVALENT on
  both dmes.
- `cargo test -p dm-link` 43 passed (new `section_ranges_cover_every_row_in_order`). `cargo test -p dmbc --lib`: 1141
  passed, 2 failed (the two known ones). `cargo check -p dmbc --bin dmbc` clean.

Stage table after the slice (test dme, same harness as section 12, one run, loaded desktop):

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 53.00 | 89.88 | 0.00/0.0 | 0.00/0.0 | 4.62/8.4 | 9.48/19.6 | 1.79/1.7 | 0.09/0.1 | 1.55/2.3 | 3.22/7.0 | 5.17/11.2 | 17.41/27.4 | 0.26/0.3 | 4.76/5.7 | 2.94/4.1 | 0.92/0.4 | 0.37/1.0 | 0.41 |
| noop | hit | 2.40 | 0.95 | 1.23/0.0 | 0.00/0.0 | 0.56/0.5 | - | - | - | - | - | - | - | - | - | - | - | 0.45/0.4 | 0.16 |
| newtype | full | 20.12 | 33.55 | 0.00/0.0 | 0.00/0.0 | 3.05/2.0 | 2.36/5.1 | 1.09/2.0 | 0.10/0.1 | 0.53/1.0 | 0.96/1.5 | 2.71/8.2 | 2.71/5.1 | 0.24/0.2 | 2.63/2.3 | 2.67/3.8 | 0.84/0.4 | 0.07/0.4 | 0.17 |
| addvar | full | 15.67 | 27.25 | 0.39/0.0 | 0.00/0.0 | 0.98/1.3 | 1.52/4.2 | 1.70/1.9 | 0.10/0.1 | 0.54/1.0 | 1.01/1.5 | 2.76/6.8 | 1.01/2.8 | 0.23/0.2 | 1.47/1.6 | 2.83/4.0 | 0.85/0.4 | 0.12/0.4 | 0.16 |
| rmvar | full | 19.89 | 28.70 | 1.62/0.2 | 0.00/0.0 | 0.99/1.2 | 2.15/5.1 | 1.52/1.8 | 0.09/0.1 | 0.56/1.0 | 0.96/1.5 | 2.52/6.5 | 0.93/2.6 | 0.21/0.2 | 1.08/1.1 | 6.02/4.5 | 0.96/1.1 | 0.10/0.5 | 0.16 |
| body | full | 11.03 | 15.73 | 1.35/0.4 | 0.00/0.0 | 1.06/1.4 | 0.43/0.8 | 0.49/0.8 | 0.10/0.1 | 0.45/1.1 | 0.96/1.4 | 0.40/0.6 | 0.93/2.8 | 0.23/0.2 | 0.54/0.6 | 2.49/3.7 | 1.38/0.4 | 0.09/0.2 | 0.14 |
| addstr | full | 9.93 | 14.92 | 0.00/0.0 | 0.00/0.0 | 1.16/1.4 | 0.45/0.9 | 0.49/0.9 | 0.09/0.1 | 0.44/0.9 | 0.65/0.8 | 0.44/0.7 | 0.87/2.8 | 0.21/0.2 | 0.54/0.6 | 2.92/3.8 | 1.41/0.3 | 0.06/0.2 | 0.19 |
| dropstr | full | 10.59 | 16.25 | 0.00/0.0 | 0.00/0.0 | 1.21/1.4 | 0.61/1.2 | 0.58/0.9 | 0.09/0.1 | 0.41/0.8 | 0.63/0.8 | 0.38/0.6 | 0.90/2.8 | 0.26/0.2 | 1.17/1.2 | 3.07/4.4 | 0.97/0.4 | 0.15/0.3 | 0.14 |
| header | full | 14.09 | 25.84 | 0.02/0.0 | 0.00/0.0 | 1.07/1.3 | 1.40/3.9 | 0.55/1.4 | 0.10/0.2 | 0.49/1.2 | 1.11/1.6 | 2.24/6.5 | 0.90/2.5 | 0.26/0.2 | 0.85/1.1 | 2.82/3.7 | 1.82/0.5 | 0.08/0.4 | 0.38 |
| rmproc | full | 15.99 | 27.41 | 0.16/0.0 | 0.00/0.0 | 1.03/1.3 | 2.13/5.1 | 1.20/1.8 | 0.07/0.1 | 0.61/1.1 | 1.05/1.4 | 2.13/6.3 | 0.94/2.7 | 0.19/0.2 | 1.61/1.8 | 2.54/3.6 | 1.82/0.4 | 0.17/0.4 | 0.34 |
| reparent | full | 19.18 | 32.98 | 0.65/0.2 | 0.00/0.0 | 1.29/1.5 | 5.78/9.4 | 0.92/1.4 | 0.08/0.1 | 0.53/1.0 | 1.20/1.7 | 2.46/6.9 | 0.95/2.7 | 0.27/0.3 | 1.06/1.8 | 2.79/3.9 | 0.98/0.6 | 0.08/0.3 | 0.14 |
| midtype | full | 16.50 | 30.12 | 0.00/0.0 | 0.00/0.0 | 1.33/1.5 | 2.63/5.4 | 0.92/1.6 | 0.09/0.1 | 0.51/1.0 | 1.01/1.6 | 2.83/7.2 | 0.96/2.9 | 0.36/0.3 | 1.47/2.1 | 3.30/4.3 | 0.79/0.5 | 0.13/0.4 | 0.18 |
| dmeadd | full | 17.46 | 30.24 | 0.00/0.0 | 0.00/0.0 | 1.45/1.2 | 3.26/6.0 | 1.14/1.4 | 0.07/0.1 | 0.68/1.1 | 1.14/1.6 | 2.75/7.3 | 0.95/2.8 | 0.24/0.2 | 1.58/2.2 | 3.04/4.2 | 0.80/0.4 | 0.18/0.5 | 0.17 |
| rmtype | full | 16.94 | 29.61 | 0.45/0.0 | 0.00/0.0 | 1.03/1.2 | 2.58/5.4 | 1.00/1.5 | 0.09/0.1 | 0.56/1.0 | 0.95/1.5 | 2.73/7.4 | 1.13/2.9 | 0.25/0.2 | 1.64/1.8 | 3.27/4.3 | 0.92/0.4 | 0.12/0.4 | 0.21 |
| dmerm | full | 20.57 | 33.86 | 0.00/0.0 | 0.00/0.0 | 1.26/1.2 | 3.60/6.7 | 1.14/1.7 | 0.10/0.1 | 0.71/1.2 | 1.38/1.8 | 4.04/7.8 | 1.18/3.0 | 0.27/0.3 | 2.21/2.9 | 3.37/4.5 | 0.95/1.0 | 0.16/0.6 | 0.20 |
| revert | full | 20.43 | 28.72 | 2.65/0.1 | 0.00/0.0 | 0.98/1.2 | 2.43/2.8 | 0.59/0.9 | 0.08/0.1 | 0.85/1.4 | 1.30/1.8 | 2.93/7.6 | 1.03/3.0 | 0.28/0.3 | 2.63/3.5 | 3.32/4.6 | 0.87/0.5 | 0.08/0.4 | 0.39 |

Against section 12, link on body 1.05 -> 0.54 s and addstr 1.16 -> 0.54 s, with `link.table_assignment` 0.11 s on body.
dropstr's link stays 1.17 s: `link.session.numbering` 0.55 s, because a removed string renumbers the table. The other
columns move within run noise (body wall 13.16 -> 11.03 s, compose 3.39 -> 2.49 s on this run).

#### Where lane 10 stopped

Landed: the per-stage harness with CPU on every request mark (section 12), and slice (a) above. Compose is still the
largest stage on every edit shape (2.5-3.4 s wall, 3.6-4.6 CPU-s), then init (2.1-4.0 on declaration shapes), frontend,
publish (1-1.8 s, mostly I/O for the two `.dmb` writes) and inputs (about 1 s).

The design was wrong against the code in one place: E2 cannot start as written. `compose_records_core` numbers
`dmb.lists` and `dmb.variables` by appending, procedure frames first and the class side (members, headers) after, so no
class owns a stable range a retained model could replace.

Next step (E2, first commit): make composition's list and variable numbering per owner. Each procedure frame and each
class emits into its own numbered range, and one remap at encode gives the final indices. Prove it with
`DMB_COMPOSE_VERIFY=1` and dmb-equiv on both dmes before any retention: the change must leave the cold `.dmb` equivalent.
After that, E2 can keep each owner's range and replace only the dirty owners. A smaller independent item:
`link.session.numbering` costs 0.55 s when a string is removed (dropstr), because the table renumbers.

### 13. Lane 11: composition stops numbering lists and variables

Lane `tools/dmb-incremental-core-11`. Coordinator decision (replacing lane 10's per-owner ranges with a remap): the link
numbers every table and composition only writes rows at the indexes it is given, as E1 did for strings. Slices N1
(variables), N2 (lists), N3 (E2 proper: the retained model takes the `LinkDelta`), N4 (a removed string does not renumber).

#### What was established first (test dme, warm request, base compiler)

Counted with `detail compose.rows` (composition's row census, `RowCensus` in `composition.rs`: rows each producer
appends between consecutive notes, how many of them the link numbered, and for lists the distinct contents and the
owner fields referring to each row). Base = origin/master 5e48e025e55 plus the census only.

- Variables: composition appended **301,876** rows after the engine's; the link numbered **4,706** of them (shared fields
  and procedure statics as `fixed` pins computed by counting the frame records composition would append first, and the
  builtin `vars` record). The other **297,170** were numbered by composition alone: frames 269,451 (procedure locals and
  arguments), members about 27,680 (instance field records), helpers 37, initializers 0 (no initializer here has locals),
  builtin 1 (numbered). `Key::Variable` moved 2,028-4,700 rows on every var edit because the pins were derived from the
  frame record count: one more local anywhere moved every field record after it.
- Lists: **483,945** rows appended, **0** numbered by the link (`Key::List` exists for constant lists and has no row
  here). Producers: frames 362,047 (code, locals and arguments: three per procedure), members 65,627 (class variable
  lists), initializers 34,797, headers 21,234, helpers 240. **306,183** distinct contents; **1** row referred to by more
  than one owner field, **1,225** by none of the fields the census walks (class lists, procedure code/locals/arguments, map grid, world list,
  footer; the reserved NONE slot is one of them; the rest are not attributed yet, N2 must account for them). So list rows are **one row per
  use**, not interned: `append_list` always pushes and `Dmb::compact_lists` (the interner) is never called by composition.
  The key of a list row is therefore (owner, ordinal within owner): an owner whose content changes re-lists its rows and
  nothing else moves.
- Row images: a variable row holds a string index (its name) and, for a field, a value index (type, procedure, instance,
  resource); a list row holds variable, procedure, string and type indexes and bytecode words, never a list index
  (`Dmb::compact_lists` states and checks it). When N3 keeps a row, the indexes it holds are checked with the guard D2
  uses for carried unit images (`LinkDelta::invalidates` over the row's answers, relative to `LinkDelta::previous`): no new
  image type. In N1 and N2 composition is still whole, so rows are rewritten every request and need no guard.
- Order: `dmb-equiv` canonicalizes variables by name and lists by content and referrer (`canon.rs`), so variable and
  list row order is not observable under `--ignore-order`; each slice proves it against the previous compiler's cold
  output.

#### N1 (landed): every variable record is a link row

- Keys: a declared field's record is `Key::Variable { owner, name }` for every field (shared or not; an instance field's
  row is added by `class_inventory::bind_global_records`, content `dm-field-record-v1`); statics stay
  `Key::ProcedureStatic`; the builtin `vars` record is `Key::BuiltinGlobalVars`, now in `Table::Variable` with the rest
  (`Table::VariableRecord` keeps its prefix entry and holds no key); a frame's records are the new
  `Key::LocalVariable { procedure, slot }`, `procedure` a 128-bit digest of the owning procedure-table key (procedure,
  helper `ArgumentSource`, or `Initializer`), `slot` the record's position (locals, then arguments or helper formals),
  content `dm-local-variable-v1` + name (`symbolic::local_variable_key`). They are rows of the contributor that emits
  them: `UnitLinkSource` (the unit's frame and its helpers' frames), `InitializerLinkSource`, and the base `classes`/
  `globals` sections for fields and statics.
- Numbering: the frame-record count and the pins it produced are gone (`cold.rs` no longer counts
  `variable_record_count`; `bind_global_records` pins nothing; `contribute` no longer supplies the shared slot order as
  the variable append order: that order is the footer's, checked and kept for `members.rs`). The link numbers the one
  `Variable` table with the carry rule like any other table.
- Composition: `compose_records_core` sizes `dmb.variables` to the link's table and every producer writes its record at
  its link index (`composition::put_variable`: frames via `frame_contribution::emit_numbered`, helpers and initializers
  via `helper_metadata::emit_numbered`, fields and statics in `members.rs`, the builtin record). Locals and argument lists
  take explicit record ids (`ProcedureMetadataRecipe::local_list(&ids)`, `argument_list(&ids, ..)`); the retained frame
  admits a hit when its record ids equal the link's now. A record the link did not number is appended (and counted in
  `detail compose.rows` as appended past the link's table); a numbered record no producer wrote stays a placeholder; both
  print `native compose: N variable records not numbered by the link, M numbered by the link and not written`, and
  `DMB_LINK_VERIFY=1` fails the request. The retained-output patchers and fixtures call the emitters without tables and
  append as before (no patcher shape changed).
- `variant_spill::VERSION` 6 -> 7 (`Key` gained a variant and the builtin record changed table).

Proof (test dme, `DMB_LINK_VERIFY=1 DMB_INCREMENTAL_OUTPUT=0`, all 16 shapes): 0 table mismatches (1,009,599-1,009,613
keys compared), 0 image mismatches, 0 orphan string rows, 0 variable records appended past the link's table and 0
unwritten on every request (`detail compose.rows: variables 301,8xx after the engine (all numbered by the link)`). The
Variable moves of a declaration edit are gone: addvar 2,033 -> 0 moved, rmvar 1, header 0 (was 4,700), rmproc 1, rmtype 2,
dmerm 1 (the swap-remove of a removed record), and a body edit keeps the previous bindings. `dmb-equiv --all
--ignore-debug --ignore-order` after dmerm: daemon vs a cold compile of the same compiler EQUIVALENT; that cold output vs
the base compiler's cold output of the same state EQUIVALENT (variable order is not observable, and nothing was listed
that composition does not write). Production dme (`-DCBT`, own daemon, warm then newtype, addvar, body, midtype, same
flags): 0 table mismatches (884,170-884,177 keys), 0 image mismatches, 0 orphan string rows, every variable record
(208,252-208,255) numbered by the link; addvar 0 moved, body 1 Variable move (a dropped local's swap-remove);
`dmb-equiv` after midtype EQUIVALENT.

Stage table, base (test dme, `DMB_INCREMENTAL_OUTPUT=0`, one run, loaded desktop):

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 46.21 | 76.14 | 0.00/0.0 | 0.00/0.0 | 2.66/3.2 | 11.10/18.3 | 1.16/1.7 | 0.06/0.1 | 1.42/2.1 | 4.02/5.8 | 5.00/10.1 | 11.22/23.9 | 0.25/0.2 | 4.43/5.2 | 2.85/3.7 | 1.11/0.5 | 0.54/1.0 | 0.37 |
| noop | hit | 1.47 | 0.78 | 0.51/0.0 | 0.00/0.0 | 0.42/0.4 | - | - | - | - | - | - | - | - | - | - | - | 0.39/0.3 | 0.16 |
| newtype | full | 20.40 | 33.72 | 0.00/0.0 | 0.00/0.0 | 1.60/1.7 | 2.29/5.5 | 2.87/1.8 | 0.10/0.1 | 0.55/1.1 | 0.95/1.6 | 2.85/8.4 | 2.73/4.8 | 0.26/0.3 | 1.50/2.3 | 3.10/4.2 | 1.30/0.4 | 0.14/0.5 | 0.17 |
| addvar | full | 17.87 | 28.97 | 2.10/0.3 | 0.00/0.0 | 1.10/1.3 | 1.71/4.3 | 1.15/2.1 | 0.13/0.2 | 0.63/1.0 | 1.08/1.5 | 2.75/7.3 | 1.13/2.6 | 0.23/0.2 | 1.50/1.6 | 3.23/4.2 | 0.88/0.5 | 0.11/0.5 | 0.14 |
| rmvar | full | 14.78 | 28.85 | 0.00/0.0 | 0.00/0.0 | 1.09/1.4 | 2.18/4.8 | 0.97/1.9 | 0.13/0.2 | 0.50/0.9 | 0.96/1.4 | 2.71/7.4 | 0.99/2.9 | 0.23/0.2 | 0.86/1.0 | 2.96/4.0 | 0.96/0.5 | 0.09/0.3 | 0.15 |
| body | full | 10.14 | 16.37 | 0.00/0.0 | 0.00/0.0 | 1.18/1.5 | 0.45/1.0 | 0.55/0.9 | 0.10/0.1 | 0.45/0.9 | 0.99/1.5 | 0.42/0.6 | 0.91/2.7 | 0.22/0.2 | 0.57/0.6 | 3.17/4.2 | 0.86/0.5 | 0.13/0.2 | 0.15 |
| addstr | full | 10.01 | 15.28 | 0.00/0.0 | 0.00/0.0 | 1.15/1.4 | 0.51/0.7 | 0.56/1.0 | 0.11/0.1 | 0.40/0.8 | 0.62/0.8 | 0.41/0.5 | 1.10/2.8 | 0.23/0.2 | 0.54/0.6 | 3.20/4.2 | 0.87/0.5 | 0.15/0.3 | 0.15 |
| dropstr | full | 9.98 | 15.65 | 0.00/0.0 | 0.00/0.0 | 1.15/1.4 | 0.46/0.8 | 0.53/0.9 | 0.12/0.1 | 0.50/1.0 | 0.75/0.9 | 0.41/0.7 | 0.89/2.9 | 0.21/0.2 | 0.95/1.1 | 2.93/4.0 | 0.83/0.4 | 0.10/0.2 | 0.15 |
| header | full | 14.30 | 27.68 | 0.00/0.0 | 0.00/0.0 | 1.22/1.4 | 1.61/3.7 | 0.54/1.5 | 0.10/0.2 | 0.44/1.2 | 1.30/1.7 | 2.80/7.1 | 0.98/3.0 | 0.23/0.2 | 0.92/1.2 | 3.07/4.2 | 0.87/0.4 | 0.07/0.3 | 0.15 |
| rmproc | full | 18.88 | 30.76 | 0.00/0.0 | 0.00/0.0 | 1.26/1.5 | 2.58/5.2 | 1.29/1.9 | 0.10/0.1 | 0.73/1.2 | 1.13/1.6 | 2.25/6.9 | 0.97/2.7 | 0.24/0.2 | 2.36/2.3 | 4.61/4.7 | 1.06/0.6 | 0.15/0.4 | 0.14 |
| reparent | full | 22.73 | 35.97 | 1.60/0.1 | 0.00/0.0 | 1.30/1.5 | 7.07/10.5 | 1.24/1.8 | 0.11/0.1 | 0.74/1.2 | 1.03/1.6 | 2.57/7.0 | 0.95/2.8 | 0.24/0.2 | 1.28/1.9 | 3.40/4.4 | 0.97/0.9 | 0.06/0.3 | 0.18 |
| midtype | full | 16.89 | 29.59 | 0.00/0.0 | 0.00/0.0 | 1.64/1.5 | 2.93/5.4 | 0.94/1.5 | 0.08/0.1 | 0.54/0.9 | 1.26/1.8 | 2.61/7.1 | 1.00/2.9 | 0.29/0.2 | 1.33/2.1 | 3.13/4.1 | 0.82/0.4 | 0.14/0.5 | 0.17 |
| dmeadd | full | 17.04 | 30.49 | 0.10/0.0 | 0.00/0.0 | 0.85/1.0 | 3.16/6.3 | 1.17/1.5 | 0.09/0.1 | 0.67/1.1 | 1.17/1.7 | 2.36/7.2 | 0.84/2.6 | 0.20/0.2 | 1.70/2.2 | 3.25/4.2 | 1.03/0.5 | 0.11/0.4 | 0.33 |
| rmtype | full | 16.04 | 29.56 | 0.00/0.0 | 0.00/0.0 | 1.04/1.3 | 2.29/5.1 | 0.98/1.5 | 0.10/0.1 | 0.78/1.2 | 0.95/1.4 | 2.83/7.6 | 0.98/3.0 | 0.26/0.2 | 1.62/1.7 | 3.08/4.2 | 0.85/0.5 | 0.12/0.3 | 0.17 |
| dmerm | full | 20.23 | 32.52 | 0.57/0.0 | 0.00/0.0 | 1.06/0.9 | 3.33/6.3 | 0.92/1.6 | 0.10/0.1 | 0.62/1.1 | 1.60/1.8 | 2.94/7.4 | 1.08/3.0 | 0.25/0.2 | 2.16/2.8 | 3.28/4.5 | 1.62/0.5 | 0.13/0.4 | 0.59 |
| revert | full | 17.21 | 27.38 | 0.18/0.0 | 0.01/0.0 | 1.10/1.2 | 2.14/2.5 | 0.55/0.9 | 0.08/0.1 | 0.78/1.2 | 1.26/1.8 | 2.90/7.3 | 1.65/2.9 | 0.27/0.3 | 2.24/2.8 | 3.16/4.4 | 0.54/0.3 | 0.13/0.4 | 0.20 |

N1:

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 49.82 | 84.69 | 0.00/0.0 | 0.00/0.0 | 4.66/8.1 | 11.73/18.6 | 1.43/1.8 | 0.10/0.1 | 1.51/2.2 | 2.91/6.1 | 4.94/10.4 | 11.67/23.9 | 0.21/0.2 | 5.52/6.3 | 3.45/4.5 | 0.98/0.4 | 0.35/0.8 | 0.36 |
| noop | hit | 0.92 | 0.78 | 0.00/0.0 | 0.00/0.0 | 0.43/0.4 | - | - | - | - | - | - | - | - | - | - | - | 0.38/0.4 | 0.12 |
| newtype | full | 17.37 | 31.14 | 0.00/0.0 | 0.00/0.0 | 1.54/1.6 | 2.10/4.5 | 1.54/1.9 | 0.07/0.1 | 0.43/0.8 | 0.77/1.3 | 2.54/8.0 | 3.03/4.7 | 0.21/0.2 | 1.11/1.8 | 3.00/4.2 | 0.78/0.3 | 0.09/0.5 | 0.17 |
| addvar | full | 12.82 | 25.58 | 0.00/0.0 | 0.00/0.0 | 0.81/1.0 | 1.42/4.2 | 0.92/1.5 | 0.10/0.1 | 0.45/0.8 | 0.76/1.3 | 2.31/6.5 | 0.75/2.6 | 0.19/0.2 | 1.27/1.4 | 2.75/3.9 | 0.84/0.5 | 0.12/0.4 | 0.13 |
| rmvar | full | 13.64 | 26.86 | 0.10/0.0 | 0.00/0.0 | 0.93/1.1 | 1.83/4.4 | 0.85/1.5 | 0.07/0.1 | 0.49/1.0 | 0.81/1.3 | 2.40/6.8 | 0.80/2.6 | 0.19/0.2 | 0.93/1.0 | 3.21/4.1 | 0.84/0.8 | 0.05/0.3 | 0.16 |
| body | full | 10.65 | 15.89 | 0.00/0.0 | 0.00/0.0 | 1.37/1.6 | 0.57/0.8 | 0.55/1.0 | 0.09/0.1 | 0.51/1.1 | 1.21/1.5 | 0.48/0.6 | 1.06/2.6 | 0.25/0.2 | 0.52/0.5 | 2.97/4.0 | 0.85/0.4 | 0.08/0.2 | 0.15 |
| addstr | full | 8.92 | 15.11 | 0.00/0.0 | 0.00/0.0 | 0.99/1.1 | 0.39/1.2 | 0.39/0.8 | 0.07/0.1 | 0.40/0.9 | 0.56/0.8 | 0.38/0.6 | 0.95/2.8 | 0.20/0.2 | 0.49/1.0 | 3.06/4.1 | 0.75/0.3 | 0.13/0.2 | 0.14 |
| dropstr | full | 9.79 | 14.68 | 0.00/0.0 | 0.00/0.0 | 0.88/1.1 | 0.53/0.6 | 0.48/0.8 | 0.08/0.1 | 0.43/0.9 | 0.61/0.8 | 0.36/0.6 | 0.88/2.8 | 0.20/0.2 | 0.84/0.9 | 3.10/4.2 | 1.15/0.4 | 0.10/0.2 | 0.14 |
| header | full | 13.38 | 25.58 | 0.45/0.0 | 0.00/0.0 | 0.90/1.2 | 1.40/4.1 | 0.50/1.2 | 0.09/0.2 | 0.45/1.2 | 0.87/1.4 | 2.09/6.4 | 0.90/2.7 | 0.21/0.2 | 0.69/0.8 | 3.17/4.2 | 1.43/0.4 | 0.06/0.2 | 0.16 |
| rmproc | full | 15.58 | 27.69 | 0.55/0.0 | 0.00/0.0 | 1.01/1.2 | 2.04/4.8 | 0.94/1.6 | 0.09/0.1 | 0.61/1.1 | 0.96/1.5 | 2.12/6.5 | 0.97/2.8 | 0.26/0.2 | 1.86/1.9 | 2.95/4.0 | 0.76/0.3 | 0.12/0.4 | 0.35 |
| reparent | full | 17.67 | 32.11 | 1.05/0.6 | 0.00/0.0 | 0.94/1.2 | 5.14/9.3 | 0.84/1.5 | 0.07/0.1 | 0.50/0.9 | 0.89/1.5 | 2.02/6.2 | 0.81/2.6 | 0.20/0.2 | 0.98/1.7 | 3.16/4.3 | 0.82/0.3 | 0.11/0.3 | 0.14 |
| midtype | full | 18.34 | 28.50 | 0.00/0.0 | 0.00/0.0 | 0.88/1.1 | 2.18/5.3 | 0.75/1.2 | 0.07/0.1 | 0.50/1.0 | 0.88/1.4 | 2.31/6.6 | 0.87/2.8 | 0.22/0.2 | 1.27/1.9 | 6.85/4.6 | 1.24/0.5 | 0.15/0.5 | 0.17 |
| dmeadd | full | 22.08 | 30.05 | 0.30/0.0 | 0.00/0.0 | 0.95/1.0 | 8.58/6.2 | 0.83/1.4 | 0.10/0.1 | 0.68/1.2 | 1.13/1.6 | 2.51/7.0 | 0.84/2.7 | 0.20/0.2 | 1.72/2.4 | 3.02/4.1 | 0.91/0.4 | 0.12/0.4 | 0.19 |
| rmtype | full | 15.50 | 28.50 | 0.00/0.0 | 0.00/0.0 | 0.91/1.1 | 2.39/5.1 | 0.74/1.2 | 0.07/0.1 | 0.53/1.0 | 0.95/1.5 | 2.61/7.3 | 0.88/2.6 | 0.28/0.2 | 1.98/2.0 | 3.06/4.1 | 0.84/0.4 | 0.07/0.4 | 0.22 |
| dmerm | full | 24.19 | 33.32 | 0.00/0.0 | 0.00/0.0 | 4.32/1.1 | 3.08/6.1 | 0.86/1.3 | 0.07/0.1 | 0.81/1.2 | 1.22/1.7 | 3.54/7.6 | 2.13/3.2 | 0.28/0.3 | 2.66/3.2 | 3.79/4.6 | 0.96/0.9 | 0.15/0.6 | 0.30 |
| revert | full | 19.25 | 28.67 | 0.26/0.0 | 0.00/0.0 | 0.82/1.1 | 2.06/2.7 | 0.42/0.8 | 0.08/0.1 | 0.66/1.1 | 1.28/1.8 | 3.17/7.6 | 0.93/2.7 | 0.24/0.2 | 2.38/3.1 | 5.39/5.2 | 1.01/0.6 | 0.08/0.3 | 0.47 |

The link pays about 1 s more on the warm request (one more contributor row per variable record, 300k keys) and nothing
measurable on the edit shapes (body 0.57 -> 0.52 s, addvar 1.50 -> 1.27 s, newtype 1.50 -> 1.11 s; noise is about
0.3 s). Composition is unchanged in cost (it is still whole); N1 is the ownership step N3 needs, not a speed step.

#### N2, first part (landed): the procedure-table rows' lists are link rows

N2 is split in two because its two halves have different listings. This part covers the 397k list rows of
procedure-table rows (82% of composition's lists); the class side's 87k (members 65.6k, headers 21.2k, plus the footer
and the world procedure list) is the second part.

- Keys: `Key::ListRow { owner, slot }` in `Table::List`, `owner` the same procedure digest as the frame's variable
  records (`symbolic::procedure_list_key`), `slot` `CODE_LIST` 0, `LOCALS_LIST` 1, `ARGUMENTS_LIST` 2. Every procedure,
  helper and initializer has exactly three (composition pushes all three even when empty), listed by `UnitLinkSource`
  (the unit and each helper) and `InitializerLinkSource`; content `dm-procedure-list-v1` + slot.
- Composition sizes `dmb.lists` to the link's `ListRow` extent with a shared placeholder (identity-compared; the reserved
  0xFFFF row stays an empty row) and writes each row at its index (`composition::put_list`, from
  `frame_contribution::emit_numbered`, the hit path included, and `helper_metadata::emit_numbered`). The class side
  still appends after the link's rows (`append_list`). `WordLists` gained `set_shared` and `resize_shared`.
- A procedure producer that appended a list, or a numbered row no producer wrote, prints `native compose: N procedure
  list rows not numbered by the link, M numbered by the link and not written`, and `DMB_LINK_VERIFY=1` fails the request.
  The row census now always counts (two lengths per note), since that line reads it.

Not done in this part, and why: the class side's rows. Their listing must mirror the writers' branches exactly, as E1's
class string listing does (`class_projection/string_demands.rs`): per class, the declaration list (`lists_and_procs[4]`,
extended in place when the engine class already has one), the initial values list (`[3]`), the overrides list (written by
members for native selectors and luminosity, then **replaced** by a new row in `headers.rs` `inherit_builtin_defaults`
for a child class: the members row becomes unreferenced, which is most of the 1,225 unreferenced rows of the census), the
procedure and verb lists (`[1]`/`[0]`, always a new row that copies the engine row's entries first, so the engine row
becomes unreferenced too), the world procedure list and the variable footer. Keys: `ListRow { owner: digest of
Key::Type(path) (or the world / footer), slot: the class field }`. The header writer should write its overrides row at
the overrides key instead of appending a second row, so the unreferenced rows disappear (equivalent output, fewer rows).

Proof (test dme, 16 shapes, `DMB_LINK_VERIFY=1`): 0 table, image and orphan mismatches; 397,194 lists numbered by the
link, 0 appended by frames, helpers and initializers, no unwritten row (members 65,630 and headers 21,234 still append).
`dmb-equiv --all --ignore-debug --ignore-order`: EQUIVALENT after dmerm against a cold compile, and against the base
compiler's cold output. Production (newtype, addvar, body, midtype): 0 mismatches over 1,317,766-1,317,773 keys, 433,368
lists numbered, EQUIVALENT after midtype. Tests: dm-link 43 passed; dmbc lib 1141 passed plus the two known failures
(fs_watch rearming, flaky; intrinsic_initializer_facts mutability).

Stage table after N2a (test dme; seconds wall/CPU). Link and compose are unchanged against N1 within noise: this part
moves numbering, it does not yet make composition take deltas (N3).

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 42.88 | 74.63 | 0.00/0.0 | 0.00/0.0 | 2.51/3.2 | 9.45/17.1 | 1.04/1.7 | 0.07/0.1 | 1.30/2.1 | 2.83/6.0 | 4.59/9.8 | 10.41/21.5 | 0.21/0.2 | 5.81/6.6 | 3.21/4.5 | 0.74/0.4 | 0.28/0.6 | 0.45 |
| noop | hit | 1.20 | 0.79 | 0.00/0.0 | 0.00/0.0 | 0.42/0.4 | - | - | - | - | - | - | - | - | - | - | - | 0.38/0.3 | 0.40 |
| newtype | full | 16.32 | 30.62 | 0.00/0.0 | 0.00/0.0 | 1.23/1.5 | 2.09/5.0 | 1.40/2.2 | 0.07/0.1 | 0.42/0.8 | 0.78/1.4 | 2.30/7.7 | 2.17/4.2 | 0.19/0.2 | 1.02/1.5 | 2.80/4.0 | 1.60/0.3 | 0.11/0.5 | 0.14 |
| addvar | full | 15.09 | 25.62 | 1.07/0.1 | 0.00/0.0 | 0.83/1.1 | 1.21/3.8 | 2.13/1.9 | 0.07/0.1 | 0.42/0.8 | 0.91/1.4 | 2.09/6.3 | 0.77/2.7 | 0.19/0.2 | 1.17/1.3 | 2.97/4.0 | 1.02/0.4 | 0.07/0.3 | 0.16 |
| rmvar | full | 14.14 | 24.95 | 0.77/0.0 | 0.00/0.0 | 0.79/1.0 | 1.77/4.5 | 1.11/1.6 | 0.12/0.1 | 0.46/0.8 | 0.77/1.3 | 2.14/6.4 | 0.76/2.5 | 0.17/0.2 | 0.86/1.0 | 2.98/4.1 | 1.16/0.3 | 0.08/0.4 | 0.22 |
| body | full | 10.92 | 15.86 | 0.00/0.0 | 0.00/0.0 | 0.99/1.3 | 0.37/0.8 | 0.39/0.6 | 0.09/0.1 | 0.42/0.9 | 0.99/1.5 | 0.41/0.7 | 0.91/3.0 | 0.21/0.2 | 0.52/0.6 | 3.94/4.2 | 0.84/0.4 | 0.12/0.2 | 0.72 |
| addstr | full | 10.03 | 15.18 | 0.00/0.0 | 0.00/0.0 | 1.18/1.5 | 0.44/0.7 | 0.47/0.8 | 0.08/0.1 | 0.35/0.8 | 0.59/0.8 | 0.34/0.5 | 1.00/2.8 | 0.19/0.2 | 0.47/0.5 | 3.24/4.5 | 1.40/0.4 | 0.10/0.2 | 0.18 |
| dropstr | full | 9.69 | 14.98 | 0.30/0.0 | 0.00/0.0 | 1.09/1.4 | 0.46/1.1 | 0.40/0.7 | 0.09/0.1 | 0.47/0.9 | 0.68/0.9 | 0.34/0.5 | 0.88/2.6 | 0.20/0.2 | 0.83/1.0 | 2.93/4.1 | 0.71/0.3 | 0.14/0.3 | 0.15 |
| header | full | 11.65 | 24.05 | 0.08/0.0 | 0.00/0.0 | 1.02/1.2 | 1.25/3.4 | 0.59/1.4 | 0.08/0.2 | 0.38/0.8 | 0.76/1.3 | 1.92/6.1 | 0.76/2.6 | 0.18/0.2 | 0.67/0.7 | 2.94/3.9 | 0.78/0.3 | 0.11/0.4 | 0.13 |
| rmproc | full | 15.64 | 27.69 | 0.42/0.1 | 0.00/0.0 | 1.03/1.4 | 1.94/4.8 | 1.06/1.5 | 0.07/0.1 | 0.57/1.0 | 0.85/1.3 | 2.04/6.4 | 0.82/2.6 | 0.18/0.2 | 2.01/2.1 | 3.51/4.3 | 0.83/0.4 | 0.14/0.5 | 0.17 |
| reparent | full | 21.50 | 31.07 | 4.49/0.2 | 0.00/0.0 | 1.07/1.3 | 5.04/8.9 | 0.96/1.3 | 0.08/0.1 | 0.43/0.8 | 0.79/1.3 | 1.96/6.2 | 0.81/2.6 | 0.21/0.2 | 0.97/1.6 | 3.13/4.3 | 1.31/0.7 | 0.10/0.4 | 0.16 |
| midtype | full | 15.12 | 27.34 | 0.91/0.1 | 0.00/0.0 | 1.04/1.3 | 2.01/4.9 | 1.10/1.2 | 0.07/0.1 | 0.48/0.9 | 0.76/1.2 | 2.33/6.6 | 0.81/2.7 | 0.23/0.2 | 1.16/1.8 | 3.05/4.2 | 0.82/0.4 | 0.18/0.5 | 0.16 |
| dmeadd | full | 15.41 | 28.39 | 0.69/0.1 | 0.00/0.0 | 0.77/1.0 | 2.76/5.7 | 0.73/1.2 | 0.07/0.1 | 0.56/1.0 | 0.91/1.4 | 2.47/6.7 | 0.86/2.9 | 0.21/0.2 | 1.25/1.9 | 3.06/4.2 | 0.78/0.5 | 0.10/0.3 | 0.18 |
| rmtype | full | 14.78 | 27.64 | 0.00/0.0 | 0.00/0.0 | 0.90/1.2 | 2.09/5.1 | 1.12/1.3 | 0.07/0.1 | 0.46/0.9 | 0.84/1.3 | 2.44/6.9 | 0.84/2.8 | 0.22/0.2 | 1.59/1.7 | 3.18/4.3 | 0.78/0.4 | 0.11/0.4 | 0.13 |
| dmerm | full | 17.82 | 30.20 | 1.01/0.0 | 0.00/0.0 | 0.75/1.0 | 2.89/6.4 | 0.88/1.2 | 0.08/0.1 | 0.67/1.2 | 1.02/1.6 | 2.44/6.8 | 0.81/2.6 | 0.21/0.2 | 2.39/3.1 | 3.18/4.2 | 1.27/0.4 | 0.09/0.4 | 0.16 |
| revert | full | 16.31 | 25.76 | 0.83/0.0 | 0.00/0.0 | 0.82/1.0 | 2.02/2.5 | 0.80/1.1 | 0.07/0.1 | 0.58/1.0 | 0.94/1.5 | 2.33/6.8 | 0.79/2.7 | 0.21/0.2 | 2.28/2.9 | 3.12/4.2 | 1.24/0.4 | 0.14/0.4 | 0.14 |

### Where lane 11 stopped

N1 (variables) and the first part of N2 (the procedure-table rows' lists) are landed: the link numbers every variable
record and 397k of composition's 484k lists, and verify proves the carried rows on all 16 shapes. Nothing in
composition takes deltas yet, so link and compose times are unchanged; N3 is where the stage table moves.

Next, in order:

1. N2 second part: list the class side's rows (`ListRow { owner: digest of Key::Type(path), slot: class field }`, plus
   the world procedure list and the footer), mirroring the writers' branches the way `class_projection/string_demands.rs`
   mirrors E1's string writers; make `headers.rs` `inherit_builtin_defaults` and the procedure/verb list writers write at
   their key instead of appending a replacement row. Proof: `report_list_numbering` extended to members and headers
   (0 appended), verify 0 mismatches on 16 shapes, dmb-equiv EQUIVALENT (the unreferenced rows go away; `--ignore-order`
   already canonicalizes lists by content and referrer).
2. N3 (E2 proper): the retained output takes `LinkDelta`: rewrite only the rows whose key `LinkDelta::invalidates`
   names, keep every other row of the retained dmb.
3. N4: a removed string stops renumbering (swap-remove carry already does it for variables and lists).

### 14. Lane 12: the class side's lists, then E2

Lane `tools/dmb-incremental-core-12`. Coordinator design: `_briefs/incremental_compose_e2_design.md` (slices A: the class
side's lists, B: E2, C: N4).

#### Slice A (landed): every class-side list is a link row

What was established first:

- `dmb-equiv` never compares an unreferenced list row: `canon.rs` and `permute.rs` reach lists only through their
  referrers (class verb/procedure/initial/declaration/override fields, procedure code/locals/arguments, map cells, the
  world's procedure list, the footer), and nothing compares the list count. The base compiler's cold output holds the
  same unreferenced rows as its daemon output (the writers are the same code on both paths). So equivalence holds
  without them, and this slice stops producing them (the first case of the brief): each list's final words are computed
  before it is written, once. No row is kept as a superseded generation.
- Where they came from: the member writer started a class's overrides list, and the header writer then wrote the
  child's inherited overrides as a second row (`inherit_overrides_retained`), leaving the first unreferenced; the
  procedure and verb list writers, the world's procedure list and the variable footer always copied an engine row into a
  new row, leaving the engine row unreferenced; and the declarations, initial values and overrides of an engine class
  were extended in place inside the engine's own row.

What changed:

- Keys: `Key::ListRow { owner, slot }` with `symbolic::class_list_key(ClassListOwner, slot)`: a class by path
  (`ClassListOwner::Class`), the world (`World`, slot `PROC_LIST`) and the footer (`Footer`, slot `FOOTER_LIST`), digests
  in their own domain (procedure-table owners use tags 1-7, these 16-18). Slots are the class record's field numbers
  (`VERB_LIST` 0, `PROC_LIST` 1, `INITIAL_VALUES_LIST` 3, `DECLARATIONS_LIST` 4) plus `OVERRIDES_LIST` 6 and `FOOTER_LIST` 7.
  Content `dm-class-list-v1` + slot.
- One writer per row: `class_projection/class_lists.rs` `ClassLists`. The member writer and the header writer stage
  words in it (`extend` starts from the list's current words: staged, else the engine row its field names; `set`
  replaces), the header writer reads a parent's and a child's overrides through it, and `flush` writes each staged list
  once at its link index and points the field at it. Engine rows are never written, so a composed model's engine rows
  stay the engine image's (E2 needs that: a class is re-materialized from the engine row, not from last request's
  extension of it). The standalone writer entry points (tests) create and flush their own `ClassLists`.
- Listing, mirroring the writers once: `string_demands.rs` `list_demands` (beside the E1 string listing, same inputs,
  same memo; the memo key now includes `procedure_membership`): declarations for every field record of a class, the
  footer when a shared field or a procedure static exists, an initial value or a builtin selector default per assignment
  by the member writer's own branches (the engine's declared variables are in `EngineClasses` now), procedure and verb
  lists from the membership order, and inherited overrides for a finalized class whose parent ends with overrides (its
  engine row, its member defaults or its own inherited list). Each class's slots join that class's contributor
  (`ClassLinkSource`: its E1 strings and its list rows, `Keyed(Type(path))`); the world's list and the footer are the
  `SideListSource` contributor `Base(4)`.
- Checks: a staged list the link did not number appends and is named (`native compose: class list ... was not numbered
  by the link`); a numbered row no writer wrote stays the placeholder and is named (`native compose: list row ... was
  numbered by the link and not written`); `report_list_numbering` now counts appends of every producer, and
  `DMB_LINK_VERIFY=1` fails the request on either.

Proof (test dme, `DMB_LINK_VERIFY=1 DMB_INCREMENTAL_OUTPUT=0`, all 16 shapes): 0 table mismatches (1,492,893-1,492,929
keys), 0 image mismatches, 0 orphan string rows, and on every request `detail compose.rows` reports lists 482,838-482,851
after the engine, all numbered by the link but the reserved NONE slot, **0 appended by any producer, 0 unwritten, 0
unreferenced** (was 1,225), 85,637-85,644 class-side lists written at their link index. Base had 483,945 list rows after the
engine on the warm request; now 482,846 (net 1,099 fewer: the unreferenced rows are gone, and an engine class whose lists
were extended inside the engine row before now has rows of its own; the engine rows it no longer names sit in the
engine's range, which the census does not count and `dmb-equiv` does not read). `dmb-equiv --all --ignore-debug --ignore-order`: after dmerm, daemon vs a cold compile EQUIVALENT; a cold
compile of this compiler vs the base compiler's cold compile of the same tree EQUIVALENT (the `.dmb` is 24 KB smaller).
Production (`-DCBT`, warm, newtype, addvar, body, midtype): 0 mismatches over 1,391,089-1,391,097 keys, every list
(506,675-506,677) numbered by the link, 0 appended, 0 unreferenced, 73,298-73,301 class-side lists; EQUIVALENT after
midtype.

Stage table, base (origin/master 9368dea4360, built from an exported copy of its sources; test dme,
`DMB_INCREMENTAL_OUTPUT=0`, own-namespace daemon, 4 workers, one run, loaded desktop):

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 58.12 | 123.88 | 0.00/0.0 | 0.00/0.0 | 0.78/2.0 | 13.07/31.0 | 3.82/5.2 | 0.01/0.0 | 1.32/2.5 | 3.66/10.1 | 5.39/15.0 | 17.48/44.3 | 0.23/0.2 | 6.23/7.0 | 3.49/4.5 | 1.78/0.4 | 0.44/0.7 | 0.42 |
| noop | hit | 8.06 | 4.42 | 6.86/2.1 | 0.00/0.0 | 0.52/1.0 | - | - | - | - | - | - | - | - | - | - | - | 0.49/0.8 | 0.18 |
| newtype | full | 28.66 | 42.62 | 0.00/0.0 | 0.00/0.0 | 1.21/1.9 | 2.67/6.6 | 9.33/7.5 | 0.09/0.1 | 0.57/1.1 | 1.09/2.1 | 2.76/8.2 | 5.22/7.4 | 0.23/0.2 | 1.07/1.7 | 2.92/3.9 | 1.28/0.4 | 0.07/0.5 | 0.15 |
| addvar | full | 15.03 | 25.61 | 1.17/0.1 | 0.00/0.0 | 0.88/1.1 | 1.46/4.3 | 1.92/1.5 | 0.07/0.1 | 0.46/0.9 | 0.96/1.3 | 2.05/6.4 | 0.73/2.6 | 0.17/0.2 | 1.09/1.2 | 3.03/4.1 | 0.71/0.3 | 0.15/0.4 | 0.18 |
| rmvar | full | 12.65 | 26.02 | 0.00/0.0 | 0.00/0.0 | 0.82/1.1 | 1.78/4.6 | 0.73/1.3 | 0.07/0.1 | 0.43/0.9 | 0.77/1.3 | 2.11/6.8 | 0.87/2.8 | 0.20/0.2 | 1.03/1.1 | 2.89/4.0 | 0.75/0.3 | 0.04/0.3 | 0.14 |
| body | full | 7.87 | 13.85 | 0.00/0.0 | 0.00/0.0 | 0.92/1.2 | 0.42/1.0 | 0.41/0.7 | 0.07/0.1 | 0.37/0.8 | 0.74/1.3 | 0.33/0.6 | 0.72/2.4 | 0.17/0.2 | 0.38/0.4 | 2.43/3.5 | 0.70/0.3 | 0.08/0.2 | 0.13 |
| addstr | full | 8.15 | 13.39 | 0.00/0.0 | 0.00/0.0 | 0.88/1.1 | 0.42/1.0 | 0.40/0.7 | 0.06/0.1 | 0.36/0.8 | 0.52/0.7 | 0.30/0.5 | 0.74/2.5 | 0.16/0.2 | 0.43/0.5 | 2.95/3.9 | 0.71/0.3 | 0.08/0.2 | 0.12 |
| dropstr | full | 9.28 | 14.98 | 0.00/0.0 | 0.00/0.0 | 0.90/1.1 | 0.36/0.6 | 0.37/0.7 | 0.06/0.1 | 0.36/0.8 | 0.52/0.7 | 0.32/0.7 | 0.79/2.6 | 0.18/0.2 | 0.80/0.9 | 3.26/4.3 | 1.07/0.9 | 0.14/0.4 | 0.13 |
| header | full | 12.86 | 25.36 | 0.00/0.0 | 0.00/0.0 | 1.21/1.5 | 1.30/3.8 | 0.50/1.4 | 0.08/0.1 | 0.45/0.9 | 1.17/1.7 | 2.06/6.4 | 0.77/2.4 | 0.19/0.2 | 0.70/0.8 | 3.33/4.2 | 0.81/0.4 | 0.13/0.4 | 0.15 |
| rmproc | full | 15.67 | 27.64 | 0.16/0.0 | 0.00/0.0 | 0.90/1.2 | 1.87/4.6 | 0.72/1.2 | 0.07/0.1 | 0.59/1.0 | 0.94/1.5 | 2.09/6.5 | 0.76/2.5 | 0.18/0.2 | 2.45/2.1 | 3.62/4.6 | 0.80/0.4 | 0.26/0.5 | 0.27 |
| reparent | full | 15.61 | 29.47 | 0.00/0.0 | 0.00/0.0 | 0.91/1.2 | 4.40/7.6 | 0.83/1.2 | 0.09/0.1 | 0.50/0.9 | 0.89/1.5 | 2.00/6.0 | 0.79/2.7 | 0.19/0.2 | 0.92/1.6 | 3.12/4.2 | 0.76/0.4 | 0.06/0.3 | 0.15 |
| midtype | full | 15.95 | 28.44 | 0.00/0.0 | 0.00/0.0 | 0.91/1.1 | 2.08/5.0 | 0.81/1.4 | 0.10/0.1 | 0.51/1.0 | 0.99/1.5 | 2.43/7.1 | 0.87/2.7 | 0.24/0.2 | 1.32/1.9 | 3.35/4.5 | 1.99/0.5 | 0.18/0.5 | 0.16 |
| dmeadd | full | 18.27 | 29.97 | 0.00/0.0 | 0.00/0.0 | 1.09/1.1 | 2.99/5.9 | 0.84/1.5 | 0.10/0.1 | 0.77/1.2 | 1.11/1.7 | 2.52/7.0 | 0.79/2.5 | 0.23/0.2 | 1.46/2.1 | 3.36/4.4 | 2.73/0.9 | 0.14/0.5 | 0.15 |
| rmtype | full | 16.52 | 28.88 | 0.93/0.0 | 0.00/0.0 | 1.12/1.4 | 2.05/4.8 | 0.83/1.4 | 0.10/0.1 | 0.48/1.0 | 0.88/1.4 | 2.34/7.0 | 0.80/2.7 | 0.25/0.2 | 1.80/2.0 | 3.58/4.7 | 0.81/0.4 | 0.43/0.4 | 0.13 |
| dmerm | full | 16.06 | 29.10 | 0.00/0.0 | 0.00/0.0 | 0.85/1.1 | 2.98/5.6 | 0.97/1.5 | 0.08/0.1 | 0.62/1.1 | 1.00/1.5 | 2.27/6.6 | 0.74/2.6 | 0.20/0.2 | 2.13/2.8 | 3.14/4.0 | 0.74/0.3 | 0.17/0.6 | 0.16 |
| revert | full | 16.46 | 27.53 | 0.00/0.0 | 0.00/0.0 | 0.84/1.2 | 2.05/2.5 | 0.50/0.8 | 0.08/0.1 | 0.61/1.1 | 0.98/1.5 | 2.52/7.0 | 0.87/2.7 | 0.24/0.3 | 3.07/3.8 | 3.49/4.5 | 0.94/0.4 | 0.12/0.5 | 0.15 |

Slice A (same harness, run straight after):

| shape | path | wall s | CPU-s | admission | setup | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final | unacc |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| warm | full | 37.59 | 77.47 | 0.00/0.0 | 0.00/0.0 | 2.42/3.1 | 7.21/17.4 | 1.31/1.8 | 0.11/0.1 | 1.55/2.4 | 2.27/6.7 | 3.83/10.1 | 6.97/21.2 | 0.24/0.2 | 6.64/7.4 | 3.57/4.8 | 0.79/0.4 | 0.31/0.8 | 0.36 |
| noop | hit | 2.15 | 0.83 | 1.01/0.0 | 0.00/0.0 | 0.44/0.5 | - | - | - | - | - | - | - | - | - | - | - | 0.57/0.3 | 0.14 |
| newtype | full | 15.44 | 31.16 | 0.00/0.0 | 0.00/0.0 | 1.63/1.9 | 1.85/4.9 | 0.93/1.6 | 0.06/0.1 | 0.46/0.9 | 0.75/1.3 | 2.27/7.7 | 2.14/4.4 | 0.18/0.2 | 1.14/1.8 | 3.08/4.2 | 0.73/0.4 | 0.10/0.5 | 0.13 |
| addvar | full | 16.79 | 28.97 | 0.16/0.0 | 0.00/0.0 | 0.88/1.2 | 2.42/4.4 | 1.66/2.0 | 0.08/0.1 | 0.47/0.9 | 0.94/1.4 | 2.81/7.3 | 0.87/2.8 | 0.23/0.2 | 1.64/1.7 | 3.62/4.9 | 0.78/0.4 | 0.09/0.3 | 0.15 |
| rmvar | full | 13.56 | 26.72 | 0.00/0.0 | 0.00/0.0 | 0.82/1.2 | 1.83/4.8 | 1.29/1.6 | 0.07/0.1 | 0.45/0.9 | 0.87/1.4 | 2.07/6.4 | 0.78/2.5 | 0.17/0.2 | 0.95/1.0 | 3.28/4.3 | 0.79/0.4 | 0.04/0.2 | 0.16 |
| body | full | 8.55 | 14.25 | 0.00/0.0 | 0.00/0.0 | 0.84/1.1 | 0.36/0.6 | 0.38/0.7 | 0.08/0.1 | 0.37/0.9 | 0.72/1.2 | 0.42/0.5 | 0.88/2.7 | 0.22/0.2 | 0.56/0.6 | 2.84/4.0 | 0.70/0.3 | 0.07/0.2 | 0.13 |
| addstr | full | 9.49 | 14.66 | 0.00/0.0 | 0.00/0.0 | 1.17/1.5 | 0.46/0.8 | 0.44/0.8 | 0.06/0.1 | 0.36/0.8 | 0.50/0.7 | 0.29/0.6 | 0.74/2.4 | 0.16/0.2 | 0.50/0.6 | 3.71/4.8 | 0.84/0.3 | 0.11/0.2 | 0.13 |
| dropstr | full | 9.27 | 14.94 | 0.00/0.0 | 0.00/0.0 | 0.92/1.2 | 0.34/0.7 | 0.38/0.8 | 0.07/0.1 | 0.39/0.8 | 0.49/0.6 | 0.32/0.5 | 0.80/2.5 | 0.23/0.2 | 0.78/0.9 | 3.61/5.1 | 0.75/0.4 | 0.06/0.2 | 0.13 |
| header | full | 15.38 | 25.58 | 1.25/0.0 | 0.00/0.0 | 1.02/1.3 | 1.20/3.6 | 0.51/1.4 | 0.09/0.1 | 0.39/0.9 | 1.26/1.3 | 1.85/6.1 | 0.92/2.7 | 0.23/0.2 | 1.14/1.1 | 4.40/5.0 | 0.85/0.4 | 0.10/0.2 | 0.16 |
| rmproc | full | 19.10 | 29.67 | 2.01/0.3 | 0.00/0.0 | 0.99/1.2 | 2.32/5.0 | 1.55/1.7 | 0.07/0.1 | 0.57/1.0 | 0.87/1.3 | 2.35/6.7 | 0.91/2.8 | 0.29/0.2 | 2.51/2.7 | 3.51/4.6 | 0.92/0.4 | 0.08/0.4 | 0.15 |
| reparent | full | 17.94 | 31.69 | 0.93/0.0 | 0.00/0.0 | 0.87/1.2 | 4.73/8.3 | 0.68/1.2 | 0.07/0.1 | 0.48/0.9 | 0.92/1.4 | 1.93/6.5 | 0.91/2.8 | 0.23/0.2 | 1.12/1.9 | 3.62/4.8 | 0.91/0.8 | 0.11/0.5 | 0.42 |
| midtype | full | 15.65 | 29.26 | 0.00/0.0 | 0.00/0.0 | 1.37/1.5 | 2.07/5.1 | 1.00/1.3 | 0.09/0.1 | 0.52/1.0 | 0.86/1.4 | 2.90/7.3 | 0.96/2.7 | 0.19/0.2 | 1.22/2.0 | 3.42/4.5 | 0.82/0.5 | 0.09/0.4 | 0.14 |
| dmeadd | full | 20.90 | 30.05 | 0.00/0.0 | 0.00/0.0 | 0.75/1.0 | 2.76/5.7 | 1.61/1.4 | 0.10/0.1 | 2.37/1.1 | 1.25/1.7 | 2.62/7.1 | 0.85/2.6 | 0.23/0.2 | 1.94/2.5 | 3.79/4.9 | 2.33/0.3 | 0.14/0.5 | 0.14 |
| rmtype | full | 16.39 | 28.46 | 0.18/0.0 | 0.00/0.0 | 1.51/1.5 | 2.28/5.2 | 0.95/1.6 | 0.09/0.1 | 0.59/1.1 | 0.97/1.6 | 2.29/6.6 | 0.73/2.5 | 0.19/0.2 | 2.17/2.2 | 3.13/4.2 | 1.05/0.4 | 0.06/0.3 | 0.19 |
| dmerm | full | 18.87 | 31.76 | 0.24/0.0 | 0.00/0.0 | 0.78/1.0 | 2.59/5.5 | 0.70/1.2 | 0.07/0.1 | 0.62/1.0 | 0.86/1.4 | 2.54/6.9 | 0.81/2.5 | 0.20/0.2 | 3.24/3.6 | 5.13/5.5 | 0.77/0.3 | 0.15/0.5 | 0.15 |
| revert | full | 21.12 | 28.03 | 0.08/0.0 | 0.00/0.0 | 0.95/1.2 | 5.32/2.5 | 0.43/0.8 | 0.06/0.1 | 0.58/1.0 | 1.03/1.6 | 3.06/7.1 | 0.97/3.0 | 0.27/0.2 | 2.84/3.5 | 4.07/5.1 | 1.20/0.5 | 0.12/0.5 | 0.15 |

Single runs on this desktop carry 0.3-0.5 s of noise per stage. Link moves within it: body 0.38 -> 0.56 s, addstr
0.43 -> 0.50 s (one more contributor per class with lists, 85k more keys). Compose reads 0.2-1.0 s higher on this run (body 2.43 -> 2.84 s, header 3.33 -> 4.40 s), the parts that moved being headers 0.31 -> 0.34-0.45 s (now staging
through `ClassLists`; its flush is under the 0.1 s detail threshold), members 0.23 -> 0.28-0.38 s and encode 0.25 ->
0.32-0.39 s. An earlier run of the same change before borrowing the staged words had headers at 0.43-0.50 s. This slice
moves ownership, not cost; the stage table moves in E2.

#### Slice B (E2): what was established first

Read from the slice A runs (`native link: delta` lines and `detail compose.*` timers, test dme, patchers off):

- **The class set per shape.** Dirty link contributors: body, addstr, dropstr, header: `base/source_strings` and one
  `Proc`; body keeps the previous bindings, addstr/header add one string, dropstr removes one (no class contributor is
  dirty, no class row holds the moved or removed key): **0 classes**. addvar: one `Type` contributor (the edited class)
  plus `base/globals`, 2 keys added, nothing moved: **1 class** plus its descendants if the edit is inheritable. rmvar:
  1 class, 1 `Variable` moved (the swap-remove fills the hole): the class plus the referrers of the moved record. rmproc:
  6 moved (String 1, Procedure 1, Variable 1, List 3): the referrers of those rows. rmtype: 628 `Type` keys moved.
  **newtype, reparent, midtype, dmeadd, dmerm, revert: 33,997-34,641 `Type` keys moved**, about every class.
- **Where the design is wrong against the code: the class table is not stable under the link session.** The `Type` table
  follows the supplied source order (`inventory.orders[Table::Type]`), and that order is observable: `typesof()` lists
  types in class-table order (`dmb-equiv` `ORDER_POLICY` `type_table = true`, a DreamDaemon probe). A type added or
  removed in the middle of the tree moves every class after it. Every row holding a type index after that point is then
  invalidated: class records (parent index), member values of type kind, mob rows and every procedure whose code has a
  type operand. On the six type-adding or -removing shapes E2's set is therefore close to the whole model, and
  `compose(delta)` must decline to the full composition there (or the link must stop moving types, which `typesof()`
  order forbids without a remap at encode, the mechanism the numbering design ruled out). E2 pays off on the other ten
  shapes, where the delta is a handful of rows.
- **"Inheritable part changed".** No receipt records it. Class projection receipts are per owner (`OwnerProjection`, hit
  or recomputed), and the header recipes (`HeaderRecipes`) re-derive a child's symbolic decisions from its parent's
  recipe, but neither says whether the values a child copies (the parent's finalized header fields and overrides list)
  changed. The nearest correct source is the composition itself: when a class is re-materialized, compare its finalized
  header record and overrides words with the retained ones; its children join the set only when they differ. That is
  exact, local to composition and needs no projection bit; it replaces "descendants of a class whose inheritable fact
  changed" in the design.
- **Compose on body after slice A (wall s): emit_procedures 0.56, headers 0.50 (flush included), encode 0.35,
  bind_assignments 0.29, members 0.28, output_stage 0.27, patch_link 0.16, types_and_mobs 0.15**, plus decode_engine,
  strings and sealing below the detail threshold. Composition is still a function of the whole model in every part; the
  0.5 s target needs all of them to become functions of the delta, encode included (encode is the whole model's
  serialisation; the sealing step compares the whole model with the previous generation).
- **Publish on body: pair stored 0.26, patch base 0.08, installed 0.32, resource manifest 0.09** (wall; CPU 0.1-0.2).
  The writer does not serialise in publish (the bytes come from compose.encode); publish is two writes of the 115 MB
  `.dmb` plus hashing, I/O-bound.

#### Slice C (N4): one fact read, nothing run

`dmb-equiv`'s `ORDER_POLICY` marks `var_name_strings` observable (`vars` and `global.vars` iterate declarations sorted by
the name's StringID, a DreamDaemon probe), and `--ignore-order` drops even the observable orders. A removed string
leaving a hole that the next fresh string fills gives that string a lower StringID than strings listed after the hole:
if it is a variable name, `vars` iteration order differs from a cold compile's. So "keep holes within a session" passes
the equivalence bar the lanes use (`--ignore-order`) and can still change `vars` order; the check to run first is
`dmb-equiv --all --ignore-debug` without `--ignore-order` on a dropstr then addvar session against cold, before and
after.

### Where lane 12 stopped

Landed: slice A (every class-side list is a link row, written once; 0 appended, 0 unwritten, 0 unreferenced on 16 shapes
and production). Slice B is not started in code; its findings are above, and they change the design in two places: a
type added or removed mid-tree moves about every `Type` key (observable class order), so `compose(delta)` declines to the
full composition on such deltas; and the class set's descent rule is decided inside composition (a re-materialized
class whose finalized header or overrides differ from the retained ones brings its children in), not by a projection
bit.

Next step (E2, first commit): keep the composed model in `RetainedGeneration` (it already holds it as
`Generation.inputs.model`; hand it to the next request instead of decoding the engine image) and add `compose(delta)`
for a delta without `Type` moves: resize each table to the link's lengths; re-emit the procedure-table rows of dirty
`UnitLinkSource`/`InitializerLinkSource` contributors and of rows whose answers `LinkDelta::invalidates`; re-materialize
the classes of dirty class contributors (strings, members, headers through `ClassLists`) plus referrers of moved or
removed rows; record (table, index, old row) for every write and undo on failure; `DMB_COMPOSE_VERIFY=1` composes the
full model too and compares row for row. Measure on body first (0 classes, one procedure): the parts left are
`final_instructions::validate` and encode, both whole-model today, and they need per-row certificates kept with the
model before compose can reach 0.5 s.

### 15. Lane 13: E2, composition as a delta on the retained model

Harness: `tools/dmb/scripts/incremental_bench/` (`run_shapes.sh`, one own-namespace daemon per run, test variant, patchers
off with `DMB_INCREMENTAL_OUTPUT=0`); repeated shapes `body#k`, `addstr#k`, `dropstr#k`, `header#k`, `edit#k`
(`shapes.py`; `edit#k` is a pure body edit that never toggles the header flag, so `edit#1..#n` in a row is n body
requests); `medians.py <run dirs> --markdown --parts` prints the medians per shape kind, the `compose.*` parts and how
many requests composed by delta.

#### Decision 4 (ClassLists regression): none

5 runs each, same harness, on 9368dea4360 (before slice A) and master: median compose wall base to master was body 2.98
to 2.74 s, addstr 3.57 to 3.27, dropstr 3.38 to 3.16, header 3.40 to 3.31; `compose.members_headers` 0.66-0.76 s on
base, 0.68-0.77 on master. Lane 12's +0.2-1.0 s was single-run noise; ClassLists is unchanged. (These `body#k` samples
alternate the header flag on even k; the clean body numbers are the `edit#k` ones below.)

#### Step 1 (landed): `compose(delta)` for procedure rows

`composition/delta.rs`. The full composition keeps a `ComposeState` with the model it publishes (bindings, engine
hash, the class projection's output parts, the identities of the type/resource answers and of the non-text output
stage, the rosters, procedure and helper slots, argument-source references, mob bindings, field records, the
final-instruction certificates and the header before the final flags). The next request takes the retained model
(`CertifiedGenerationInputs::take_for_delta`, which detaches the published memo when it holds the same `Arc`) and
`delta::admit` decides:

- delta: no link delta, a full delta, a delta not relative to the retained bindings, keys added/removed/moved
  (`keys changed (a added, r removed, m moved)`), removed contributors, content changes outside
  Proc/Verb/ArgumentSource/LocalVariable/String rows, a different engine image, different rosters;
- outputs: a different class projection output (named part), type/resource answers or non-text stage identity
  (`PartsIdentity` names the first differing part; modified-instance descriptors compare without source spans, which
  shift on every edit);
- dirty contributors: only `Proc`/`Verb` unit contributors (and their helpers) are rewritten; a dirty class contributor
  declines.

Anything declined composes fully and logs `native compose: full (<reason>)`. An admitted delta clears each dirty
procedure row (the row, its three procedure lists, its local variables), re-emits it at the same index, updates the
certificate and records every write in an undo log; any error restores the log, the header and the list certificate
and falls back to the full composition. `DMB_COMPOSE_VERIFY=1` also composes fully and compares every table row for
row (`native compose verify: N mismatches`, the first ones named by table, index and key); a mismatch undoes and
publishes the full model. Success logs `native compose: delta (U procedure rows, H helper rows rewritten; W writes
undoable)` and encodes reusing the previous list-row image.

Proof: `edit#1..#10` in one session with `DMB_COMPOSE_VERIFY=1`: 10 of 10 composed by delta (1 procedure row, 0
helper rows, 5 writes each), every one `0 mismatches (132470 procedure rows, 482963 lists, 302259 variables)`;
`dmb-equiv` of the request after `edit#10` against a cold compile: EQUIVALENT. Delta parts on a verified edit:
admit 0.013 s, rewrite 0.000 s, final validation 0.020 s, encode 0.227 s.

Body, 5 requests in a row (`edit#1..#5`, median wall s / CPU-s; master then this step):

| run | wall | inputs | frontend | lowering | link | compose | publish |
|---|---|---|---|---|---|---|---|
| master | 9.77 / 15.60 | 1.22 | 0.48 | 0.90 | 0.53 | 3.00 / 4.0 | 0.84 |
| step 1 | 7.51 / 12.95 | 1.17 | 0.44 | 0.90 | 0.52 | 0.56 / 1.6 | 0.85 |

Rows rewritten: 1 procedure row, 3 procedure lists, its local variables; 0 classes, 0 helpers. Master rewrites every
table. What the 0.56 s still is (stage marks `compilation.prepared` to `compilation`): `PreparedResourceValues::capture`
and `seal` about 0.2 s wall (1.2 CPU-s), then `compose_with_generation` 0.34 s: encode 0.27 s (the whole image; list
rows reused by certificate, every other table written), final validation 0.02-0.03 s, admission 0.01-0.02 s, rewrite
0.001 s.

addstr, dropstr and header add or remove a key (a string, a type) and compose fully by design, as does an `edit` that
follows a header toggle (the toggle removes a type key).

#### Step 2 (landed): encode by rows

Of bind_assignments, encode and output_stage, only encode still ran on the delta path: step 1's admission already
skips bind_assignments and output_stage when the answers and the stage identity are unchanged. `Dmb::encode_changed_rows`
(`tools/dmb/src/dmb.rs`, `dmb_write.rs::overwrite_rows`) encodes on the previous image's list certificate: the changed
list rows are spliced (`ListEncoding::splice_with`), the changed procedure and variable rows overwritten in place, the
image hashed once. The undo log names the rows (`UndoLog::changed_rows`); the header must be the previous one. A
procedure row whose extended-flags presence flips (its size changes), a count or the variable footer that disagrees with
the model, or an object ID beyond the width is refused and the image is encoded in full (`native compose: encoded in
full (rows: <reason>)`). Unit test: `changed_rows_encode_equals_canonical_encoding`. In verify mode the delta's bytes are
compared with a fresh encode of the full composition's model (`native compose verify: image equal (N bytes)`).

Proof: `edit#1..#10`, `DMB_COMPOSE_VERIFY=1`: 10 of 10 by delta and encoded by rows (3 lists, 1 procedure, 0
variables), 0 row mismatches, image equal (115507830 bytes) every time; `dmb-equiv` after `edit#10` against cold:
EQUIVALENT.

Body, 5 requests in a row (median):

| run | wall / CPU-s | compose / CPU-s | delta encode |
|---|---|---|---|
| master | 9.77 / 15.60 | 3.00 / 4.0 | (encode 0.35) |
| step 1 | 7.51 / 12.95 | 0.56 / 1.6 | 0.27 |
| step 2 | 6.97 / 12.50 | 0.33 / 1.3 | 0.05 (of which `compose.encode_rows` 0.046: one 115 MB copy and hash) |

Rows rewritten: 1 procedure row, 3 lists, its local variables (0 on this shape); bytes rewritten: those rows, the rest
copied. What the 0.33 s is now: about 0.2 s between `compilation.prepared` and `compilation.sealed`
(`PreparedResourceValues::capture`, dropping the request's resolver memo, `validate_projected`), then admission 0.02,
final validation 0.03, encode 0.05.

#### Step 2b (landed): string and local-variable keys at the tables' end

addstr and dropstr are procedure-only deltas whose one key change is a string key added or removed, header one whose key
change is a `LocalVariable` (the new parameter, slot 1) added or removed; none moves a key, and all three declined on
"keys changed". `delta::resize_tails` now brings the string table to the link's rows when only its tail
changed (a removed key must be the last row, added keys follow the kept rows, reserved indexes padded as the full
composition pads them; every string is link-numbered, `0 strings not numbered`), recorded in the undo log
(`Undo::Strings`); the string index is built again for that request (the full composition builds it every request).
Local-variable keys likewise at the variable table's end: removed ones must be the last rows, added ones follow the kept
rows, are left unwritten and must belong to a procedure being rewritten (its re-emission writes them; `Undo::Variables`).
Encode by rows declines while either table changed length (strings precede the list table and carry the offset cipher
and CRC; the variable count is checked against the image), so these requests encode in full with list rows reused. Any
other key change still declines, and the reason names the first other key.

Proof (`DMB_COMPOSE_VERIFY=1`, cycles `body#k addstr#k dropstr#k header#k`, k = 1..3, one session): body, addstr and
dropstr 9 of 9 by delta (`strings: 0 cut, 1 added` / `1 cut, 0 added`), 0 row mismatches and image equal every time;
`dmb-equiv` after `header#3` against cold: EQUIVALENT. With local variables admitted too, the same run: 12 of 12
(body, addstr, dropstr, header, k = 1..3) by delta, 0 row mismatches and image equal every time, dmb-equiv after
`header#3` EQUIVALENT.

Five cycles `body#k addstr#k dropstr#k header#k` in one session (median wall s / CPU-s; master is decision 4's run,
same harness and shapes; every one of the 20 requests by delta):

| shape | master wall | master compose | lane 13 wall | lane 13 compose | delta admit | delta encode |
|---|---|---|---|---|---|---|
| body | 9.19 / 14.69 | 2.74 / 3.8 | 7.68 / 12.90 | 0.33 / 1.3 | 0.02 | 0.04 (by rows) |
| addstr | 9.06 / 14.12 | 3.27 / 4.2 | 8.14 / 13.15 | 0.74 / 1.8 | 0.15 | 0.28 (full, strings changed) |
| dropstr | 9.74 / 14.42 | 3.16 / 4.2 | 8.75 / 13.40 | 0.66 / 1.8 | 0.13 | 0.26 (full) |
| header | 11.92 / 21.78 | 3.31 / 4.4 | 11.40 / 21.33 | 0.59 / 1.7 | 0.02 | 0.28 (full, variables changed) |

Rows rewritten: 1 procedure row, its 3 lists and its local variables, plus 1 string (addstr, dropstr) or 1 variable
(header) added or cut; master rewrites every table. On addstr and dropstr the admission includes the string index
build (about 0.12 s). Publish is disk-bound and noisy on this machine (0.25-2.25 s for `publication.installed` plus
`pair_stored` across shapes in one run at about 0.1 CPU-s), so compare it by CPU-s.

#### Decision 6 (dmb-equiv without `--ignore-order`): one ordering difference, recorded

`warm`, `dropstr`, `addvar` in one session (step 2 compiler, patchers off), then a cold compile of the same tree:
`dmb-equiv --all --ignore-debug --ignore-order` EQUIVALENT; without `--ignore-order` NOT EQUIVALENT with exactly one
difference, `order.var_name_strings`: `v3: relative order differs (position 22541 in A, 15331 in B)`. The link appends
a new string key at the end of the string table (`added` keys never move others), a cold compile numbers it in source
order. Nothing else is ordered differently. Nothing was built for it.

#### Decision 5 (publish)

`publish_install.rs` already hard-links the outputs inside compile roots (marker `.dmb-link-outputs`,
`DMB_INSTALL_LINK`); user worktrees get copies on purpose (a hard link there would let a running world see a later
build's bytes). Nothing to build.

### Where lane 13 stopped

Landed: step 1 (`compose(delta)` for procedure rows, undo log, `DMB_COMPOSE_VERIFY=1`), step 2 (encode by rows), step
2b (string and local-variable keys at the tables' end). Every repeated shape of the harness (body, addstr, dropstr,
header) now composes by delta: compose 0.33-0.74 s against 2.74-3.31 s on master. Decision 4: no regression. Decision 5:
already hard links in compile roots. Decision 6: one ordering difference (`v3` in `order.var_name_strings`), recorded.

Not done: step 3 (classes). What declines today: newtype (6 keys added, 34624 `Type` keys moved: full by design),
addvar (2 keys added; `Type` and `base/globals` and `base/nontext` contributors dirty), rmvar (1 key removed, 1
`Variable` moved), and every delta whose class projection output, type answers or non-text identity differ.

Next step, in this order:

1. Encode by rows when only the string table's tail changed (addstr, dropstr): the string table precedes the lists and
   is offset-ciphered, but rows before the changed tail keep their bytes and cipher; splice the tail, rewrite the
   total-bytes and count fields and the CRC (a serial fold over every string: keep the fold state at the old tail
   start in the certificate), shift the list ranges. Then the variable table's tail (header) the same way, after the
   procedure rows. That takes addstr/dropstr/header from about 0.7 s to about 0.35 s. Keep the string index across
   requests (`StringSeed` over a prefix plus the new tail) instead of building it (0.12 s).
2. Step 3, classes, as designed (decision 2, children by comparison): give `materialize_members_with_roster`,
   `finalize_headers_retained`, `ClassLists::flush` and `materialize_callback_flags` an entry over a class set (today
   each walks every class), writing through the undo log; the admission computes the set from dirty `Type`
   contributors plus classes whose projection output parts differ (`ProjectionOutput::difference` names the part; it
   needs to name the classes), then adds a child when its re-materialized header or overrides differ from the
   retained ones. Keys: extend `resize_tails` to `Variable` and `List` keys added at the end (addvar) and to a moved
   non-`Type` key by rewriting its referrers (`LinkDelta::invalidates`); keep `Type` moves full. `base/globals` and
   `base/nontext` dirty: compare their outputs (globals table rows, non-text identity) instead of declining. Prove with
   `DMB_COMPOSE_VERIFY=1` on all 16 `ORDER` shapes and production's four, as for steps 1-2.

## 16. Where lane 14 stopped (lane `tools/dmb-incremental-core-14`, 2026-12-07)

### Landed

1. **Tails encoded by rows** (part 1a). When only the string table's or the variable table's tail changed, the image
   is spliced: `ChangedRows { strings: Some((keep, tail)), variable_tail: Some((keep, old_len)) }`
   (`byond_dmb::dmb`), `string_tail_head` (`dmb_write.rs`) writes the new total-bytes field, count, ciphered tail and
   CRC, and `splice_rows` shifts every list range by the head's change in length; `overwrite_rows` splices the variable
   tail and count. The string index is kept across requests (`StringSeed::extend`: the base buckets below `keep`, the
   new tail indexed). Verify: 12 requests (body, addstr, dropstr, header, three each) by delta, encoded by rows, image
   equal to the full composition, string index equal to the built one; dmb-equiv against cold after header#3:
   equivalent (the known `var_name_strings` ordering only). Compose medians of 5 (wall s, lane 13 in brackets): addstr
   0.55 (0.74), dropstr 0.49 (0.66), header 0.44 (0.59), body 0.42.
2. **Unit proofs carried by answer generation.** `UnitReads.held` stores `xxh3(id, Answers::generation)` once a unit
   is proven; while the generation holds, `proven_unchanged` carries the unit instead of visiting its leaves (120,722
   units, 1.28M leaf visits). `DMB_UNITS_VERIFY=1` re-checks carried units and clears every held key on a mismatch.
   The unit census (answer diff, distinct-leaf set) is skipped when every unit was carried. Verify: 13 requests
   carried all units, 0 mismatches.
3. **Link inventory class rows retained by input identity** (`class_inventory::ClassRows`, held by
   `RequiredTypeArtifacts.class_rows`): reused while the input Arcs and the order/touch/fixed copies are the same.
   `DMB_CLASS_INVENTORY_VERIFY=1`: 14 retained, 14 equal. Required stage 0.24 s to 0.05 s.
4. **Initializer plan only when that stage runs.** A reused initializer stage reads only the capture's symbol table;
   the deferred `StartupFacts` plan (finish_draft, 0.16 s) is no longer completed per request.
   `DMB_STARTUP_PLAN_VERIFY=1` checks that the plan's table is the capture's when the stage runs.

Verify run (one session: warm, newtype, addvar, rmvar, edit#1-10, body, addstr, dropstr, header, body#2, all verify
flags on, patchers off): 0 unit mismatches, class rows equal 14/14, 0 compose mismatches; dmb-equiv against a cold
compile after body#2: equivalent.

### Body edit, medians of 5 (wall s / CPU s, `medians.py --parts`)

| run | wall | CPU | admission | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| after 1a (architectural) | 9.27 | 14.28 | 0.90 | 1.15 | 0.52 | 0.81 | 0.10 | 0.46 | 0.84 | 0.50 | 0.98 | 0.24 | 0.54 | 0.39 | 1.77 | 0.13 |
| lane end (architectural) | 8.67 | 12.72 | 0.99 | 1.16 | 0.54 | 0.91 | 0.11 | 0.52 | 0.90 | 0.32 | 0.88 | 0.05 | 0.61 | 0.37 | 1.11 | 0.12 |
| patch path (patchers on) | 5.78 | 7.58 | - | 1.28 | 0.58 | 0.86 | 0.20 | 0.44 | 0.82 | - | - | - | - | 0.17 | 0.79 | 0.14 |

The target (architectural faster than the patch path) is **not met**: 8.67 s against 5.78 s. No patcher shape is yet
slower than or equal to the architectural path. The machine was shared during these runs; single stages move by
0.1-0.3 s between runs (publish especially).

### Where the design was wrong against the code

- inputs, frontend, resources, startup and ABI are shared by both paths; they are not the architectural path's
  excess. The excess is init + lowering + required + link + compose + the larger publish + "admission".
- "admission" on the architectural path (0.6-1.0 s) is `spill_patch_base_after_whole_compile`: patcher-only state
  written after every whole compile. While the patchers stay it costs the architectural path every request; when
  they go it goes with them (it is not a stage to make incremental).
- publish: the bench worktree has no `.dmb-link-outputs` marker, so install is a 115 MB copy. An in-place delta
  write of the store is unsafe (store files are sealed and hard-linked into compile roots and running worlds), so one
  115 MB store write per edit remains on either path.
- inputs (0.31 s of preparation at 8453/8454 hits) already trust the watcher; the cost is per-file overhead
  (`merge_snapshot` shared lock and the loop), shared with the patch path.
- source_strings in the init interval (0.18 s) is not simply memoizable: its positions shift with any edit above.

### What still recomputes on a body edit

- lowering (0.88 s): `candidate_roster` about 0.43, the admission loop 0.32, `retain_current` 0.13: every unit is
  walked even though all but one are carried.
- link (0.61 s): setup 0.13 (BTreeSets over all types and units), `replay_contributions` 0.17, initializers 0.07,
  classify 0.10, `table_assignment` 0.13.
- compose seal (capture + seal) about 0.25 of compose's 0.37.

### Not done

Part 1b (classes by delta: class set with undo, children by comparison, 16 shapes plus production's 4) was not
started; the body target took the lane. newtype, addvar and rmvar still compose in full (section 15, "Where lane 13
stopped", step 2 stands as written).

### Next step

Carry the previous request's `PreparedContribution` / `CompletedInput` for units the answer generation carried,
so lowering's candidate roster and admission loop visit only the dirty set (about 0.7 s); then give link setup,
`replay_contributions` and `table_assignment` the dirty set (about 0.4 s). With the spill gone when the patchers go,
that brings the architectural edit to about the patch path's wall; only then list the patcher shapes it beats.

## 17. Where lane 15 stopped (lane `tools/dmb-incremental-core-15`, 2026-12-07)

### The whole wall, accounted

The rows of `medians.py` already sum to the client's wall: lane 14's architectural row sums to 8.59 s of 8.67 s (the
`unacc` column, client start/connect/exit, is 0.14-0.25 s and `medians.py` leaves it out). The "2.3 s in no row" of the
brief came from leaving `admission`, `resources` and `publish` out of the sum. The rows that are not the compiler's own
work on this request: `admission` (the previous request's patch-base spill after its reply, which holds the slot) and
part of `publish` (the 115 MB copy into the bench worktree, which has no link marker, and disk wall under load: the same
`pair_stored` write took 0.25 s to 3.4 s within one run). On this shared desktop (load 85-97 %) wall moves by seconds
between runs; CPU-s is the steadier figure and is given beside every wall.

The bench sequence for a pure body edit is `warm newtype addvar rmvar edit#1 ... edit#5` (`edit#k` never toggles the
header). `body#1 ... body#5` run back to back toggle p2's header on every other step, so the initializer stage runs
(2.0 s): that is not a body edit.

### Landed

1. **No patch-base spill with the patchers off** (`variant_spill::enabled()` is false when
   `retained_output::patchers_enabled()` is): the 0.3-1.4 s `admission` row is gone.
2. **Older session records ruled out by the edited file's content** (`session.rs`): the first record's proof keeps the
   disk content of each changed file; a later record that recorded any other content is skipped without its stamp pass
   (0.1 s each, three of them on a hot edit). `DMB_SESSION_SKIP_VERIFY=1`.
3. **The ABI returned by pointer** (`driver_facts/abi_retained.rs`): the last successful preparation's units are kept with
   what they were prepared from (callable ABI roster by pointer, which is retained only while the semantic tree is the same
   `Arc`; unit index; answer generation; engine; boundaries; both resource contexts; lexical flag; pure-call policy) and
   returned when all hold. ABI 0.76-1.25 s to 0.15-0.18 s on both paths. `DMB_ABI_RETAIN=0` turns it off,
   `DMB_ABI_RETAIN_VERIFY=1` prepares in full as well and names the first differing unit.
4. **No patch source shape with the patchers off** (`request_runner.rs`, `cold.rs`): the source shape, the unit digests of
   the patch records and the patch base built from them at publication are patch-admission inputs only. The whole-program
   path keeps the deferred initializer plan (`PlanMode::Deferred` when the patchers are off). This is the answer to step 6:
   most of compose's "capture and seal" (0.25 s wall, 1.2 CPU-s) was `OutputBase::unit_digests` over 120k patch records,
   taken between `compilation.prepared` and `compilation.sealed`; `compilation.sealed` now follows in 0.07 s.
5. **Resource demand re-lexes only changed pieces** (`dm-resources` `discover_literals_in_pieces`): each piece's literal
   requests are remembered by the piece's text from the last call. resources 0.57 s to 0.22-0.26 s on both paths.
   `DMB_RESOURCE_DEMAND_VERIFY=1` (existing) compares with a whole discovery.

Verify run (one session, 19 requests: warm, newtype, addvar, rmvar, edit#1-10, body#1, addstr#1, dropstr#1, header#1,
body#2; patchers off; `DMB_LINK_VERIFY DMB_COMPOSE_VERIFY DMB_UNITS_VERIFY DMB_STARTUP_PLAN_VERIFY
DMB_CLASS_INVENTORY_VERIFY DMB_DEBUG_CARRY_VERIFY DMB_SESSION_SKIP_VERIFY DMB_ABI_RETAIN_VERIFY
DMB_RESOURCE_DEMAND_VERIFY` all 1): link 0 mismatches and 0 orphan string rows on 19/19, compose image equal on 15/15,
ABI retained equal to the full preparation 12/12 (not reused: 3 by answer generation, 3 by a new roster, 1 cold),
48 session skips proven and none would have been served, no resource demand divergence; dmb-equiv against a cold compile
after body#2: EQUIVALENT (the known `var_name_strings` ordering only).

### Body edit (`edit#1-5`), medians of 5 (wall s / CPU s)

| run | wall | CPU | admission | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| master, architectural | 9.98 | 11.50 | 0.69/0.0 | 1.28/1.5 | 0.49/1.0 | 0.57/0.9 | 0.11/0.1 | 0.44/0.9 | 0.76/0.9 | 0.24/0.4 | 0.77/1.5 | 0.05/0.0 | 0.57/0.7 | 0.38/1.3 | 3.36/0.4 | 0.10/0.4 |
| lane end, architectural | 7.38 | 6.89 | 0.00/0.0 | 0.79/1.1 | 0.37/0.7 | 0.26/0.2 | 0.10/0.1 | 0.43/0.9 | 0.18/0.2 | 0.23/0.4 | 0.74/1.4 | 0.05/0.0 | 0.58/0.7 | 0.19/0.2 | 2.53/0.4 | 0.08/0.2 |
| lane end, patch path | 3.96 | 4.19 | 0.00/0.0 | 0.79/0.8 | 0.39/0.8 | 0.19/0.2 | 0.15/0.2 | 0.38/0.8 | 0.13/0.1 | - | - | - | - | 0.07/0.1 | 1.56/0.3 | 0.09/0.2 |

Without publish (disk wall, 0.4 CPU-s on either path) the architectural edit is 4.0 s against the patch path's 2.2 s, and
its CPU is 6.9 against 4.2 s (master 11.5). The target (architectural under the patch path) is **not met**; no patcher
shape is beaten yet. What the architectural path still does that the patch path does not: lowering 0.74, link 0.58, init
0.23 (the reused stage itself and source strings), compose 0.12 more, required 0.05: 1.7 s.

### Publish (step 7, proposal only)

- The `.dmb-link-outputs` marker is written by `tools/build/lib/compile_root.ts` into compile roots
  (`E:/fluff-cache/dmb-roots/<key>-l1`); every build and focused test compiles there, so its install is a hard link
  (no bytes). The bench compiles the worktree in place, which has no marker, so its install is a 115 MB copy
  (0.3-0.65 s). A lane worktree should not get the marker: its outputs must stay independent writable files (tools write
  them in place, and the DreamDaemon probe failed on read-only hard links); the build tool copies the root's outputs into
  the worktree afterwards. So the bench's install row is the price of a writable worktree copy, which the real path pays in
  the build tool instead; to measure the compiler alone, run the bench in a linked root.
- The store write is not synchronous: `publish_io::write_owned` is `write_all` and `File::flush` (a no-op), no
  `sync_all`; only the resource stream (`publish_resource_stream.rs`) and prepared outputs sync, and a body edit writes no
  resource. The 0.25-3.4 s of `pair_stored` is the OS taking 115 MB of dirty pages on a loaded disk. Nothing to build here
  short of not writing a whole image per edit, which sealed store files rule out.

### Where the design was wrong against the code

- Step 1: no wall was missing; see above.
- Step 5 (ABI): the comparison could not be made on a declaration receipt, because the ABI reads each body's settings
  (`set` statements live in the body). The callable ABI roster is the receipt that covers them, and it is already retained
  by pointer while the tree is; with the answer generation it is the whole key.
- Step 6: capture-and-seal was not composition's own work but the patch base's unit digests; it went with step 2's rule.
- Inputs (step 5): after the record skip, what remains (0.8 s) is per-file overhead over 8-12k files in four places:
  the first record's proofs and stamp pass (0.31 s), input preparation (0.27 s at 8453/8454 hits plus 0.06 manifest),
  `query_db.revise` (0.18 s, a BTreeMap rebuild over every path). Each needs the same retained answer: the previous
  request's validated inputs, prepared sources and revision, carried while the watcher names only the edited file.

### Next step

1. Lowering by dirty set (0.74 s): the carry needs a store operation that does not exist. `claim_current` moves one
   published record into the request's pending lease per unit; carrying the clean units' `CompletedInput`s means the
   pending lease must take every published claim except the dirty units' in one step (`dm-session`
   `artifacts/leased.rs`, `publication.rs`), with the previous request's completed inputs kept on the session memo beside
   the generation they were proven at (`UnitReads.held`). Then `candidate_roster`, the admission loop and `retain_current`
   take the dirty units only. Verify: `DMB_LOWERING_VERIFY=1` (to add) runs the full walk and compares.
2. Link by dirty set (0.58 s): `link.setup` 0.09, `replay_contributions` 0.15, `classify` 0.10, `table_assignment` 0.12
   all walk 185k contributors to find 2 dirty ones.
3. Inputs by the watcher's dirty set (0.8 s on both paths), as above.

## 18. Where lane 16 stopped (lane `tools/dmb-incremental-core-16`, 2026-12-07)

### Landed

1. **Lowering carried by answer generation** (`lowering/symbolic_carry.rs`, `dm-session` `artifacts/leased.rs`). After a
   successful publication the session memo keeps the request's admitted records by roster position, with the answer
   generation they were read under (`query_db.generation_key()`). The next request, when the generation and the roster
   length hold, claims every published record into its pending set in one pass (`claim_all_held_by`, one bitset
   operation per variant), passes each unit by position (same identity, `local.holds()` pointer certificate,
   `rebind_record` for its current origins) and afterwards releases only the replaced variants' claims
   (`release_claim`). `candidate_roster` and `retain_current` are skipped while carrying. `DMB_LOWERING_VERIFY=1` also
   runs the unchanged-local lookup for every carried unit and compares the record and the claims. With the patchers off,
   cold no longer builds the patch records and their per-unit warnings. Lowering 0.74 s to 0.22-0.28 s.
2. **Link by position** (`dm-link` `session.rs`, `symbolic/link_sources.rs`, `prepared_contribution.rs`). The link
   session keeps the last request's contributors in replay order; a contributor with the same id and the same source
   allocation at the same position is clean without a lookup (`link.session.by_position`), and the walk is redone in full
   when a held contributor sits elsewhere (no id can then be named twice unseen). Replay hands back the previous unit,
   initializer and class sources whose rows are unchanged (`Contribution::adds_rows_of`, `PreviousOrder`), so a body edit
   classifies 2 of 185,643 contributors. Link setup builds its source licenses as one sorted list
   (`freezing::SortedLicenses`) and checks duplicate units by sorting, instead of two tree sets. Link 0.56 s to 0.35-0.39 s
   (classify 0.11 to 0.02, `table_assignment` 0.13 to 0.05, setup 0.09 to 0.05). `DMB_LINK_VERIFY=1` is the check.
3. **Field initializer string scans reused** (`class_inventory/string_registration.rs`). Source string registration lexed
   every field initializer (187k texts) on every request; a scan is a function of the text and the candidate names, so the
   last scans are kept by text hash under the names' hash. `DMB_SOURCE_STRINGS_VERIFY=1` scans every text as well. The
   init row 0.25 s to 0.18 s (source strings 0.14 to 0.08).
4. **Query db sources revised in place** (`query_db.rs`). `revise` rebuilt its path map (a path copy and an ordered insert
   per source) on every request; it now updates the held map, passes a source whose prepared owner is the held one, and
   looks for removals only when the walk did not account for every held path. `DMB_INPUTS_VERIFY=1` rehashes every held
   source and compares. `query_db.revise` 0.18 s to 0.05 s (the rest is the ordered path lookup per source).

Verify sessions (19 requests each: warm, newtype, addvar, rmvar, edit#1-10, body#1, addstr#1, dropstr#1, header#1,
body#2; patchers off; every lane-15 verify flag plus `DMB_LOWERING_VERIFY`, and for steps 3-4 `DMB_SOURCE_STRINGS_VERIFY`
and `DMB_INPUTS_VERIFY`), after each step's binary: link 0 mismatches and 0 orphan string rows 19/19; compose equal 15/15
(or 13/13); lowering carried on 12-13 requests with 0 contribution mismatches and every expected claim held; unit proofs,
class rows and the retained ABI equal throughout; source string scans 0 differences (17 requests reused every scan); query
db 0 differences on 18 requests; dmb-equiv against a cold compile after body#2: EQUIVALENT (the known `var_name_strings`
ordering only) after every step.

### Body edit (`edit#1-5`), medians of 5 (wall s / CPU s)

| run | wall | CPU | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| master, architectural | 5.48 | 7.43 | 0.89/1.1 | 0.43/0.7 | 0.26/0.2 | 0.10/0.1 | 0.45/0.9 | 0.17/0.2 | 0.24/0.4 | 0.74/1.4 | 0.05/0.0 | 0.56/0.7 | 0.21/0.2 | 0.85/0.4 | 0.10/0.2 |
| master, patch path | 3.57 | 4.79 | 0.87/1.1 | 0.48/0.7 | 0.23/0.2 | 0.19/0.3 | 0.41/0.9 | 0.17/0.2 | - | - | - | - | 0.09/0.1 | 0.76/0.3 | 0.06/0.1 |
| 1 lowering, architectural | 4.47 | 6.41 | 0.83/1.1 | 0.37/0.7 | 0.26/0.3 | 0.10/0.1 | 0.44/1.0 | 0.20/0.2 | 0.25/0.4 | 0.24/0.6 | 0.05/0.0 | 0.55/0.6 | 0.19/0.2 | 0.72/0.3 | 0.09/0.2 |
| 1 lowering, patch path | 3.85 | 4.78 | 0.79/1.0 | 0.47/0.9 | 0.25/0.2 | 0.19/0.2 | 0.42/0.9 | 0.20/0.2 | - | - | - | - | 0.10/0.1 | 1.07/0.4 | 0.10/0.1 |
| 2 link, architectural | 5.22 | 6.59 | 0.85/1.1 | 0.45/0.7 | 0.28/0.3 | 0.11/0.1 | 0.53/1.0 | 0.19/0.2 | 0.25/0.4 | 0.28/0.5 | 0.05/0.0 | 0.39/0.5 | 0.23/0.2 | 0.84/0.4 | 0.07/0.2 |
| 2 link, patch path | 4.00 | 4.77 | 0.82/1.0 | 0.49/0.9 | 0.25/0.2 | 0.18/0.2 | 0.39/0.9 | 0.16/0.2 | - | - | - | - | 0.09/0.1 | 1.13/0.4 | 0.08/0.1 |
| 3 init, architectural | 4.05 | 6.25 | 0.80/1.0 | 0.40/0.7 | 0.24/0.2 | 0.08/0.1 | 0.44/0.9 | 0.15/0.2 | 0.18/0.3 | 0.22/0.6 | 0.05/0.0 | 0.35/0.4 | 0.20/0.2 | 0.71/0.3 | 0.12/0.3 |
| 3 init, patch path | 5.27 | 4.74 | 1.01/1.2 | 0.53/0.8 | 0.29/0.3 | 0.23/0.2 | 0.69/1.0 | 0.19/0.2 | - | - | - | - | 0.12/0.1 | 1.37/0.3 | 0.15/0.1 |
| 4 inputs, architectural | 4.84 | 6.25 | 0.77/1.0 | 0.43/0.7 | 0.27/0.3 | 0.10/0.1 | 0.48/1.0 | 0.27/0.2 | 0.22/0.3 | 0.28/0.6 | 0.06/0.1 | 0.42/0.5 | 0.21/0.2 | 0.78/0.3 | 0.12/0.2 |
| 4 inputs, patch path | 3.54 | 4.17 | 0.64/0.9 | 0.43/0.7 | 0.24/0.2 | 0.16/0.2 | 0.41/0.9 | 0.16/0.2 | - | - | - | - | 0.09/0.1 | 1.30/0.3 | 0.07/0.1 |

The admission and setup rows are 0 on every run and are left out. The desktop was loaded throughout (other lanes
building): wall moves by up to a second between runs of the same binary (the "3 init, patch path" run has startup 0.69 and
publish 1.37), so read CPU-s beside wall. Architectural CPU went 7.43 to 6.25 s; the four stages this lane worked on went
from 1.59 s wall (lowering 0.74, link 0.56, init 0.24, revise inside inputs) to 0.85-0.9 s. The architectural path is still
not under the patch path: 6.25 CPU-s against 4.2-4.8, and its excess is now init 0.2, lowering 0.25, required 0.05, link
0.4 and compose 0.1 (about 1 s).

### Publish in the compile-root layout (step 6, measurement only)

The publish row split by its marks (medians over `edit#1-5`, wall/CPU s, step 2 binary): inputs admitted 0.01, store write
(`pair_stored`) 0.28/0.06 architectural and 0.59/0.09 patch path, install 0.34/0.13 and 0.40/0.12, resource manifest
0.13/0.12 and 0.11/0.11, the rest 0.03. In a compile root (`.dmb-link-outputs` present, which every build and focused test
uses) the install is a hard link, so publish there is the store write plus the resource manifest: about 0.45 s on either
path, against 0.7-1.3 s in the bench worktree. The resource manifest (`ResourceManifest::capture` over the catalog's 3.8k
asset files, `record_outputs`) is rebuilt on every request although a body edit changes no resource; it is retainable by
the resource catalog's and archive's identity. Measured from the bench's own marks, not by running the bench in a root:
the marker must not be put into a lane worktree (section 17), and compile roots live under `E:/fluff-cache`.

### Startup and frontend on a body edit (step 5, described, not changed)

- Frontend row (0.40-0.45 s): the frontend proper is 0.15 s (directive planning 0.012, expansion 0.023, declaration
  parsing 0.025 with 12,144 of 12,145 chunks carried, origins 0.023, tree 0.009, body indexing 0.031); it parses one file.
  The rest of the row is `source_checks` (0.30 s: bodies 0.05, text 0.19, braces 0.07), which scans the whole expanded
  text on every request. It is a per-file check and can be narrowed by a per-file receipt (the file's text identity), as
  the parse already is.
- Startup row (0.44-0.53 s): the request snapshot merge of the resource proofs (`snapshot_captured.merge` 0.11), startup
  keys (0.19: one hash of every body's source, 120k bodies, plus `retain_keys`), procedure collection 0.06, the static
  inventory rebuilt from every plan (0.13) and the captured spellings interned into an overlay table (0.15).
- Three stages hash every body's text on every request: startup keys, `local_warnings::capture` (0.03) and
  `stage_reuse::declaration_inputs` (0.06, the whole expanded text outside bodies and every origin row). A body's digest
  keyed by its prepared body row (the roster's `PreparedBody`, which a carried file keeps by pointer) would serve all three.

### Inputs (step 4): what is left

After `revise`, the inputs row is the first record's proofs (`proofs.exact_built` 0.12, `inputs.validate` 0.09, already
watcher-assisted: 12,272 carried, 2 hashed) and input preparation (0.29-0.32 s at 8,453 hits). Preparation is bound by
`prepared.merge`: every hit merges its one-file proof into the request snapshot under one mutex (0.52 CPU-s summed over the
workers, about 0.23 s of it inside `InputSnapshot::merge`, mostly `merge.files`, an ordered `PathBuf` map insert, the rest
waiting for the lock). Batching the merges does not shorten the critical section; the merge must get cheaper (a merge-walk
of sorted one-file proofs into the map, or carrying the previous request's merged snapshot for the files the watcher did not
name and merging only the named ones). Deferring merges is not safe as is: `scanned_ns`, which the next validation reads, is
lowered by each merge.

### Where the design was wrong against the code

- Step 1: "move the previous pending set as a whole" does not fit the store: claims are per-variant holder bits per lease
  slot, and a published record is held by the publication lease, not by a pending set. `claim_all_held_by` copies the
  publication's bits to the request's slot in one pass over the variants (no per-unit lookup). The roster walk itself stays:
  the batch, `FrozenUnits` and composition need every unit with its current origins (`expanded_span`, declaration), so each
  carried unit is still passed once by position with a pointer certificate and `rebind_record` (about 0.15 s for 120k).
  The receipt-group prune of `retain_current` is deferred while carrying (it runs on the next full admission).
- Step 1: the answer generation changes after a declaration change and after `addvar`, so the first body edit after one
  does not carry; it carries from the second edit on (13 of 19 requests carried in the verify session).
- Step 2: the session's maps are not folds that can be updated by difference; they already were (`LinkDelta`). What walked
  all contributors was classification (a map lookup and `same_as` per contributor) and replay (a fresh source per unit). Both
  now pass held allocations by position; the walk is O(n) pointer compares. `table_assignment` and replay still visit every
  unit (`into_frozen` moves each unit into the batch).
- Step 3: the init row was not the reused initializer stage (0.03) but source strings (0.14), `declaration_inputs` (0.06)
  and local warnings (0.03).

### Next step

1. Inputs: make `prepared.merge` cheap (above), then carry the first record's proofs for files the watcher did not name.
   `DMB_INPUTS_VERIFY=1` is in place for `revise`; extend it to the other two.
2. One per-body digest for startup keys, local warnings and declaration inputs (about 0.3 s).
3. `source_checks` by per-file receipt (0.3 s on both paths).
4. Retain the resource manifest by catalog identity (0.13 s on both paths).
5. Classes by delta (step 7 of this brief) was not started.

`every_mutability_receipt_has_exact_native_src_assignment` fails on master (base 0c66bddefb6; this lane does not touch
`intrinsic_initializer_facts.rs`): the fixture `control.native.bin` has no `mutable_<name>` proc for the first pair, so
the lookup at line 94 panics on `unwrap()`.

## 19. Where lane 17 stopped (lane `tools/dmb-incremental-core-17`, 2026-12-07)

### Landed

0. **The pinned mutability fixture** (825efb88023). `every_mutability_receipt_has_exact_native_src_assignment` failed because
   the project rename (5d8abf4966a) rewrote `control.dm` and the test's proc path from `dq_mutable_<name>` to
   `mutable_<name>`, while `control.native.bin` is a pinned BYOND image compiled from the old source (`receipt.json`
   `source_sha256` matches the pre-rename `control.dm`). The fixture was right; the source text and the test went back to
   the image's names, and `tools/rename/fluffstation.py` excludes both.
1. **Prepared-input proofs merged in one sorted pass** (127de715acf, `input_snapshot.rs`). Each of 8.4k reused prepared
   inputs merged its one-file proof under the capture's snapshot lock (`prepared.merge` 0.52 CPU-s). A reused proof is
   validated at the capture's own `scanned_ns`, so it never lowers it: deferral is safe without a carried snapshot. Proofs
   are queued (`defer_merge`) and merged by `InputSnapshot::merge_files` (sort, one walk against the negatives and the held
   files, one bulk build) the next time anything takes the snapshot lock (`RecordingInputs::locked`). `DMB_INPUTS_VERIFY=1`
   also merges each proof the old way and compares facts, `scanned_ns` and the watch mark; the request report prints
   `native prepared merge: flushes proofs lowered` (lowered is 0 on every request). `prepared.merge` 0.52 CPU-s to 0.005
   plus one flush of 0.05-0.12 s; `input_scan` 0.33/0.62 to 0.26/0.38 (wall/CPU).
2. **One held digest per body** (ab8a1ef0341, `body_digest.rs`, dm-tree `BodyCodeIdentity::source_digest`). The code
   identity is minted with the parsed text it names and carried only with it, so it holds the text's xxh3-128, computed on
   first use. Startup keys (now identity, length and digest instead of the text, prefix v2), source-check bodies and local
   warnings read it. `DMB_BODY_DIGEST_VERIFY=1` hashes every text too; a body edit holds 248,133 digests and computes 23.
   Startup keys 0.15/0.31 to about 0.10/0.24 (new marks `startup.members_issued` 0.04, `startup.keys_computed` 0.02, and
   `retain_keys` 0.04 left); source-check bodies 0.12 to 0.05 CPU-s.
3. **Per-file text receipts for source checks** (dd63b659a5b, `source_checks.rs` `FileReceipts`). The unterminated-text and
   unclosed-brace checks keep their findings by path with the `SourceText` view they came from (`same_view`); 8,451 of
   8,452 files are kept on a body edit. The text screen reads its cached piece screens in place instead of cloning 120k
   pieces' token strings. `DMB_SOURCE_CHECKS_VERIFY=1` computes every file and compares. `source_checks.text` 0.15 to 0.07
   s; braces stays 0.06 s (the receipts hold, the remaining cost is the occurrence walk and two path maps).

Steps 1-3 were measured in one verify session and landed in one push (0add05071cd): `land.sh` lands HEAD from a clean tree,
so separate landings would have needed the later steps out of the tree while the earlier one landed.

Verify session (19 requests: warm, newtype, addvar, rmvar, edit#1-10, body#1, addstr#1, dropstr#1, header#1, body#2;
patchers off; every lane-16 flag plus `DMB_BODY_DIGEST_VERIFY` and `DMB_SOURCE_CHECKS_VERIFY`): prepared merge differed 0
on 19/19, body digests differed 0 on 19/19, file receipts equal 38/38, query db 0 differences, link 0 mismatches and 0
orphan string rows 19/19, compose equal 15/15, lowering carried on 13 requests with 0 contribution mismatches and every
expected claim held, class rows equal; dmb-equiv against a cold compile after body#2: EQUIVALENT (`var_name_strings`
ordering only).

### Body edit (`edit#1-5`), medians of 5 (wall s / CPU s)

| run | wall | CPU | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| master, architectural | 4.10 | 5.75 | 0.69/1.0 | 0.38/0.7 | 0.25/0.3 | 0.11/0.1 | 0.42/0.9 | 0.18/0.2 | 0.18/0.3 | 0.23/0.5 | 0.05/0.0 | 0.37/0.5 | 0.19/0.2 | 0.80/0.3 | 0.11/0.2 |
| master, patch path | 3.77 | 4.48 | 0.66/0.9 | 0.45/0.9 | 0.25/0.2 | 0.19/0.2 | 0.39/0.8 | 0.15/0.2 | - | - | - | - | 0.09/0.1 | 1.36/0.3 | 0.07/0.1 |
| 1, architectural | 6.31 | 5.61 | 0.63/0.8 | 0.45/0.6 | 0.27/0.3 | 0.10/0.1 | 0.53/0.9 | 0.21/0.2 | 0.21/0.4 | 0.26/0.6 | 0.05/0.0 | 0.37/0.4 | 0.21/0.2 | 2.60/0.4 | 0.11/0.1 |
| 1, patch path | 3.43 | 4.12 | 0.66/0.8 | 0.41/0.8 | 0.26/0.3 | 0.18/0.2 | 0.38/0.9 | 0.14/0.1 | - | - | - | - | 0.10/0.1 | 1.10/0.3 | 0.08/0.1 |
| 1-3, architectural | 3.64 | 4.87 | 0.65/0.8 | 0.27/0.5 | 0.22/0.2 | 0.09/0.1 | 0.36/0.8 | 0.13/0.1 | 0.16/0.3 | 0.21/0.5 | 0.03/0.0 | 0.30/0.4 | 0.16/0.2 | 0.83/0.3 | 0.06/0.2 |
| 1-3, patch path | 2.43 | 2.87 | 0.40/0.5 | 0.29/0.5 | 0.18/0.2 | 0.13/0.1 | 0.30/0.6 | 0.11/0.1 | - | - | - | - | 0.06/0.1 | 0.66/0.2 | 0.08/0.1 |

The step-1 run shared the machine with a release build (its publish wall is the install copy waiting on the disk); the
1-3 runs had a quieter machine, which shows on both paths (the patch path gained as much as the architectural one in rows
neither lane step touched, such as inputs 0.66 to 0.40). Read the stage rows the steps changed, not the totals.

**Compile-root layout** (step 6, from the publish marks; the install is a hard link there): publish split 1-3 architectural
pair_stored 0.26/0.06, installed 0.33/0.11, resource manifest 0.10/0.11, rest 0.03; patch path 0.27/0.03, 0.28/0.08,
0.08/0.08. Without the install copy a body edit is 3.31 s / 4.76 CPU-s architectural and 2.15 s / 2.79 CPU-s on the patch
path. The architectural path is not at or under the patch path; its excess is init 0.3, lowering 0.5, link 0.4, compose
0.1 CPU-s (1.3 of the 2.0; the rest is load spread over shared rows).

### Where the design was wrong against the code

- Step 1: no carried snapshot is needed. Prepared proofs are validated at `now = capture.scanned_ns()`, so a merge never
  lowers `scanned_ns`; lane 16's "each merge lowers it" holds for the other merges (session proofs), which still merge at
  once. The cost was the lock and the per-proof ordered insert, not the set of files merged, so a batch with one sorted walk
  removes it. A carried map would only replace the sort of 8.4k paths (a few ms) with an equality pass of the same size.
  The first record's proofs (`proofs.exact_built` and `inputs.validate`, about 0.2 s) were not given a carry: `validate`
  already carries 12,272 of 12,293 entries by watch mark, and what remains is copying them (and 1,687 folders, 13,832
  negatives) into a new snapshot. That copy goes away only if the snapshot's maps are shared copy-on-write (`Arc` maps,
  which needs serde's `rc` feature or a hand-written serializer); that is also what step 5 needs (below).
- Step 2: `stage_reuse::declaration_inputs` does not hash bodies; it hashes the text outside bodies and every origin row, so
  the body digest does not serve it. The static inventory (0.10-0.13 s) and the spelling overlay (0.10 s) are not retained
  by the generation: the inventory is already a retained receipt (`InventoryReceipt::admit`), and what costs is admitting
  every plan's layout (a sort and a store lookup per procedure), and `Empty` captures are rebuilt each request so their
  pointers cannot certify it; spellings must include a body edit's new local names, which the answer generation does not
  cover. Both need per-procedure receipts (the capture keyed by its body digest, kept by position) before the inventory and
  the overlay can be updated by difference.
- Step 3: the text row was mostly the text screen's clones, not the per-file passes; the per-file receipts are in, and what
  is left of the screen (0.06 s) is hashing the expanded text outside bodies, which is not per file.
- Step 4 (generation): the answer generation is one counter bumped on every (declaration identity, world) rebind and every
  changed answer. After `addvar` the identity changes, so the bump is unconditional; leaving it standing would mean
  re-resolving every held answer at bind (1.5M answers) to prove none changed. The per-unit alternative already exists (the
  leaf walk of `proven_unchanged`, 0.18 s). Splitting it is more than a small change; left.
- Step 5: a retained manifest cannot simply be the previous one: `select_files` stamps the request's `scanned_ns` and watch
  mark into the manifest's inputs, so reusing the old `Arc` stores an older scan time in the session record. Equal facts
  with a new scan time need the copy-on-write maps above. Not done.

### Next step

1. Lowering (0.5 CPU-s) and link (0.4): the batch and composition keep last request's per-unit vector and take replacements
   for the dirty units; link setup's sort kept sorted and updated (brief step 4, not started).
2. `InputSnapshot` maps shared copy-on-write, then the first record's proof copy and the resource manifest (0.1 s) go.
3. Per-procedure startup receipts so the static inventory and spelling overlay update by difference (0.2 s).
4. Classes by delta (addvar, rmvar) was not started.

## 20. Where lane 18 stopped (lane `tools/dmb-incremental-core-18`, 2026-12-07)

### Landed

1. **Lowering by dirty unit** (`lowering/completion.rs`, `lowering/symbolic_carry.rs`, `cold.rs`). The batch keeps the last
   request's completed unit vector in the lowering owner (`HeldUnits`: the vector, a certificate per position and the basis it
   was built on: carry generation, facts policy, the prepared ABI units, graph and tree by pointer). A request whose basis is
   the same takes the vector back (`take_held_units`), completes only the positions whose certificate does not hold (`UnitCert`:
   unit identity, the body's code identity by pointer, declaration, member, expanded span, AST path, source, setting origins)
   and swaps the new units in place. Link takes the vector by reference and returns it (`return_units`) for the next request.
   `DMB_LOWERING_VERIFY=1` completes every position and compares the kept vector with the walked one by position
   (`native lowering kept units verify`).
   **Link setup without the per-request sort** (`symbolic/prepared_contribution.rs`, `symbolic/freezing.rs`): the units arrive
   in identity order, so one walk proves order and uniqueness; the licenses are two ascending runs (types in key order, units
   in identity order) merged in one pass (`SortedLicenses::from_runs`). An unordered list falls back to the sort;
   `DMB_LINK_VERIFY=1` sorts too and compares.
2. **Input snapshot maps shared copy-on-write** (`cow_map.rs`, `input_snapshot.rs`). `CowMap`/`CowSet`: a sorted map in
   `Arc` chunks of 128 entries (split at 256), no new crate; a clone shares every chunk, an insert or removal copies one. The
   wire form is the `BTreeMap`'s byte for byte (serde_json and `dm_wire` checked in the unit tests), so session records decode
   as before. `validate` starts the new snapshot as this one's maps and replaces or removes only the entries the provider
   shows differently; `merge` into an empty capture takes the other's chunks; `select_files` shares folders and negatives.
   `DMB_INPUTS_VERIFY=1` runs the old validation beside it (`validate_reference`) and compares every entry, `scanned_ns` and
   the report (`native inputs verify: shared snapshot ...`), and compares the shared merge with an entry-by-entry one.
3. **Per-procedure startup receipts** (`startup_receipts.rs`, `startup_artifacts.rs`, `startup.rs`, dm-ir `symbols.rs`).
   The static inventory keeps, per position, the procedure, its roster `Arc` and its admitted layout; a procedure whose roster
   is the same `Arc` (or both are empty plans) takes the held layout without the sort and store lookup. The captured symbols
   overlay is reused when it holds the same local texts over the same parent (`same_overlay`). The spelling overlay is updated
   by difference: the common prefix and suffix of the spelling list are kept, the rest removed then added with per-name
   reference counts (a full rebuild past 4096 changed spellings). `DMB_STARTUP_RECEIPTS_VERIFY=1` admits every layout and
   rebuilds the overlay and compares.
4. **Classes by delta: the measurement** (`query_db.rs`, `DMB_CLASS_DELTA_CENSUS=1`). On every rebind to other declarations
   the census counts the held answers the classified change reaches (`answer_reachable`, the same test the per-answer carry
   already uses) and what an explicit per-answer class set would cost. Not built further (see below).

All four parts landed in one push: `land.sh` lands HEAD from a clean tree, and each verify session needs a release build
(13-25 min on a loaded machine), so the parts were verified together.

### Verify

Every verify flag on (lane 17's set plus `DMB_STARTUP_RECEIPTS_VERIFY`, `DMB_CLASS_DELTA_CENSUS`), patchers off. The
19 requests ran as three sessions, each from its own warm compile, because verify mode makes each request 30-80 s on the
loaded machine and one session does not fit a 10-minute run: (warm newtype addvar rmvar edit#1-2), (warm edit#3-10),
(warm body#1 addstr#1 dropstr#1 header#1 body#2). Results: kept units 0 differences on every request that kept them
(edit#2-9: 120,715 of 120,723 compared, 8 dirty; edit#1, edit#10, addstr#1, dropstr#1: 52,327 compared, 68,396 dirty);
startup receipts 120,723 of 120,723 layouts carried with 0 mismatches and the spelling overlay by difference equal to the
rebuild; inputs verify (shared validation and merge) no mismatch; prepared merge differed 0; query db 0 differences; link
0 mismatches and 0 orphan string rows on 21 of 21; compose image equal on 13 of 13; no MISMATCH line anywhere.
dmb-equiv against a cold compile after body#2: EQUIVALENT (`var_name_strings` ordering only).

### Body edit (`edit#1-5`), medians of 5 (wall s / CPU s)

| run | wall | CPU | inputs | frontend | resources | patch | startup | abi | init | lowering | required | link | compose | publish | final |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| master, architectural | 3.83 | 4.55 | 0.55/0.7 | 0.25/0.4 | 0.20/0.2 | 0.09/0.1 | 0.38/0.8 | 0.15/0.2 | 0.16/0.2 | 0.21/0.5 | 0.04/0.0 | 0.29/0.4 | 0.15/0.2 | 0.74/0.2 | 0.10/0.2 |
| master, patch path | 4.53 | 4.32 | 0.85/0.9 | 0.44/0.6 | 0.24/0.2 | 0.19/0.2 | 0.45/0.9 | 0.15/0.1 | - | - | - | - | 0.09/0.1 | 0.98/0.3 | 0.08/0.2 |
| lane 18, architectural | 5.86 | 4.84 | 0.76/0.8 | 0.42/0.6 | 0.28/0.2 | 0.04/0.0 | 0.31/0.5 | 0.30/0.4 | 0.35/0.3 | 0.20/0.1 | 0.08/0.0 | 0.61/0.5 | 0.28/0.3 | 1.18/0.3 | 0.15/0.2 |
| lane 18, patch path | 4.95 | 4.49 | 0.99/0.7 | 0.86/0.9 | 0.34/0.2 | 0.31/0.2 | 0.44/0.5 | 0.31/0.3 | - | - | - | - | 0.19/0.2 | 0.99/0.3 | 0.13/0.1 |

Compile-root layout (publish minus the install copy): master architectural 3.52 s / 4.49 CPU-s, patch path 4.09 / 4.23;
lane 18 architectural 5.52 / 4.71, patch path 4.52 / 4.37. The master rows are from earlier in the day; the lane 18 rows
ran back to back with the processor at 100% (other lanes' cargo builds), which inflates every wall column and the rows
neither path changed (abi, link, init, the patch path's frontend). Read the CPU of the rows the parts touched: lowering
0.5 to 0.1 CPU-s (120,715 of 120,723 units kept on edit#2-5; edit#1 completes 68,396, see below),
startup 0.8 to 0.5 on both paths (receipts), the patch row 0.1 to 0.0. Inputs and the resource manifest did not move
(below). The architectural path is not at or under the patch path: 4.71 against 4.37 CPU-s, a gap of 0.34 (0.26 on master
under a quieter machine), so the shared gains are real but the architectural-only rows (init 0.3, link 0.5, compose 0.1
more than the patch path) remain.

### Patcher shapes the architectural path equals or beats

None of the body-edit patcher's shapes (`changed_bodies`, `patched_rows`) yet: 0.34 CPU-s behind. On newtype, addvar and
rmvar the patch path declines ("program text outside bodies changed", "v3 is referenced outside its declaration and
bodies") and both run the whole program; there the architectural path is ahead (31.8 / 27.0 / 28.7 CPU-s against
33.7 / 29.6 / 31.9), which says nothing about a patcher. addstr, dropstr and header were measured only under verify.

### Classes by delta: the measurement

| request | answers held | reached by the change | owner-keyed | owner-keyed reached | explicit class sets |
|---|---|---|---|---|---|
| addvar | 1,556,970 | 180,236 | 1,368,947 | 0 | 9.0 M rows, 34 MiB |
| rmvar | 1,556,975 | 180,238 | 1,368,952 | 2 | 9.0 M rows, 34 MiB |

An explicit per-answer class set (each owner's ancestor chain) would cost 34 MiB against a daemon of 8.3-8.9 GB private
bytes (0.4%), under the 5% bound. It is not needed at all for the owner-keyed answers: their dependency is the query's own
(owner, name), which `answer_reachable` already tests against the classified change; of 1.37 M such answers the addvar
change reaches none and the rmvar change reaches two. What a per-class epoch would not cover are the 180 k answers that
are not owner-keyed (constants, defaults, global variables: `answer_reachable` resolves them always, since a default can
fold other declarations). They, not the class sets, are the cost of an answer-level split: the global generation would
become "no owner-keyed answer reached and every value-bearing answer resolved equal", which is 180 k resolutions on
addvar instead of a global bump. Not built: the measurement is the deliverable before building, and only one addvar
shape exists (a var on one class); the many-descendants case needs a shape on a base class (`/obj`) first.

### Where the design was wrong against the code

- Part 1: the kept vector cannot be certified by the `Arc`s of the request's tree and prepared ABI units: a body edit
  rebuilds the tree's `Arc` and re-issues the ABI units (the first build kept nothing: "basis changed" on every edit). The
  basis is the answer generation, the facts policy and the declaration identity; the ABI and graph are only reported.
  The certificate's `expanded_span` makes every unit after a length-changing edit dirty (edit#1 and edit#10: 68,396 of
  120,723 completed), so the gain is full only for an edit that keeps the text length. A position-independent certificate
  (span relative to the body) is the next step there.
- Part 1, link: the units are not in identity order (they are in roster order), so "keep the list sorted" is not a walk:
  link setup still sorts 120 k identities and 173 k licenses (the merge of two sorted runs falls back because the unit run
  is not sorted). Keeping it sorted needs the permutation held with the kept vector; not done (link.setup is 0.05 s).
- Part 2: the first record's copy and the resource manifest's 0.1 s were not the map copies. The shared maps are in and
  verified (96 of 97 file chunks shared after a body edit), but `inputs` and the resource manifest did not move:
  the manifest's 0.09 CPU-s is `ResourceManifest::capture` itself (catalog and archive order), not `select_files`.
- Part 3: as designed. All 120,723 layouts are carried on every request after warm; the spelling overlay is kept outright
  on body edits (no spelling changes) and updated by difference otherwise.

### Next step

1. A position-independent unit certificate (body-relative spans) so a length-changing edit keeps every other unit.
2. Hold the identity order (and the license list) with the kept unit vector so link setup does no sort.
3. Init (0.3 CPU-s) and link replay (0.5) are now the architectural path's whole excess over the patch path.
4. Classes by delta: add a base-class addvar shape, then decide whether resolving the 180 k value-bearing answers on a
   member delta is cheaper than the global bump it replaces.

## Stable type slots (lane tools/dmb-type-slots-1)

User decision 2026-12-07: the class table's observable order (DreamMaker's path-tree postorder,
`class_inventory/dreammaker_type_order.rs`, observed by `typesof()`) is no longer the numbering the compiler works in.
Inside the compiler a type keeps a permanent **slot**; only the write of the `.dmb` places each slot at its class index.
This reverses "the class table is not stable under the link session ... a remap at encode, the mechanism the numbering
design ruled out" (lane 12, slice B). The output stays equivalent to a cold compile with the class order included
(`dmb-equiv --all --ignore-debug`, no `--ignore-order`).

### Where a type index lives (read against the code)

- **Link.** `Key::Type` rows; `number_table` numbers the table by the supplied order (`orders[Type]`, `number_by_order`)
  on every request, so a type added mid-tree moves every later key (newtype: 34,624 `Type` keys moved) and `users`
  rebinds every unit whose code relocates against one of them.
- **Unit words.** `SymRef::Type` relocations: `PackedValue24 { tag }` carries the class id split over two words (bits
  16-23 in the tag word's bits 8-15, bits 0-15 in the data word); tags 8 and 59 are rewired to the **mob** index
  (`type_path_binding.rs`), which is not a class id. Builds without `DEBUG` strip debug instructions after binding, so
  relocation offsets are not composed offsets.
- **Composition.** `dmb.classes` order and each record's parent (`initial_ids[1]`); class value lists (initialized and
  overriding variables); variable records with a class-tagged value; instances (`class`, kind != 8); mob rows (`class`;
  the mob table is ordered by class index, `mob_writer::materialize_projection`, and the mob index is what tag-8 words
  hold); `world.ids[1..2]`, `client`, `image`; the engine template's classes, moved to their link index by
  `renumber_engine_classes` (`Dmb::renumber_classes`).
- **Encode.** The class table precedes the string table, whose cipher is the byte offset: a class added or removed
  re-ciphers every string, so a type add is a full encode in any design. Code lists and class value lists are the only
  list rows that hold class ids.
- **Retained.** `ComposeState.bindings`, the list-row certificate (`ListEncoding`), the patch base (`PatchLink.tables`,
  `PatchImage`, spilled by `variant_spill`).

### Measured: the remap (test dme model, 53,320 classes, 132,471 procedures, 482,965 lists; loaded desktop)

| remap | CPU s |
|---|---|
| `Dmb::renumber_classes` (decode every code list to typed instructions and re-encode) | 7.1-7.8 |
| walk every code list (`visit_instructions`, 18.8 M words, 8.0 M instructions) | 0.71-0.73 |
| typed decode, counting class-valued sites | 3.2 (194,658 sites in 46,779 code lists) |
| model clone (rows are shared) | 0.08 |

What it replaces on newtype (base compiler, same run): link 2.5 CPU-s, compose 5.1 CPU-s (full: projection, roster and
type answers changed). The existing remap costs as much as it saves and is not used. The remap that is built finds the
class sites of a row once (the walk, 0.7 CPU-s for the whole model, paid by the first encode whose order is not the
identity, never by a cold compile) and keeps them in the list-row certificate with the row; a later order change
rewrites the known sites only (O(sites), about 0.2 M words), and a request whose order did not change reuses the row's
bytes.

### Design

1. **Link** (`dm-link`). The `Type` table is numbered like every other table (`numbering::carry_table`: survivors keep
   their slot, a removed slot is filled by the highest survivor, fresh keys are appended) with fresh keys taken in the
   supplied order. The supplied order still goes through `number_by_order` (completeness, pins) and yields each slot's
   **position**; `LinkTables::class_order()` is the slot-to-position map, absent when it is the identity (always for a
   cold build: slots are allocated in the order). `LinkDelta::class_order_changed` says the positions moved. A type
   added mid-tree is one added key; no unit rebinds for it.
2. **Model** (`byond-dmb`). `Dmb::class_order: ClassOrder` (identity by default, and for every decoded image). The
   composed model is in slot space: every class id composition writes is the link's slot.
3. **Encode** (`dmb_write.rs`). With a non-identity order the writer writes classes in position order with translated
   parents, and translates mob, instance, variable-value and world class ids and the class sites of code and class value
   rows. The list-row certificate records the order its bytes were written under and each class row's sites; a row is
   reused when it is unchanged and either the order is the same or it has no sites; an unchanged row whose sites are known
   is rewritten from them; any other class row is walked. `encode_changed_rows` requires the base's order to be the
   model's (else it encodes in full) and translates the rows it splices.
4. **Composition** (`dmbc`). The model takes `tables.class_order()` (`composition::class_order_of`), the full and the
   delta composition alike: the retained model and `compose(delta)` work in slot space always, and a delta whose order
   changed only swaps the model's order (undone with the rest). The mob table is ordered by position. The patch base
   stays installed under any order: `patch_rows` writes the relinked code rows' class sites at their positions before
   the splice (`ClassOrder::translate_code`), `patch_model` edits the slot-space model, an image decoded for a patch is
   moved into slots (`model_of`, `renumber_classes`, logged; only when no retained model is left), and the spilled base
   stores the order (`variant_spill` version 8).
5. **Then**: `compose(delta)` for an added, removed or reparented class (coordinator, 2026-12-07: this lane's, with the
   class-set entry points lane 19 adds for member deltas on existing classes, or its own when those have not landed),
   which slots make a handful of rows.

### Class set composition from the delta (piece C)

With slots a type edit is a handful of keys (base compiler, test dme: newtype 6 added and 34,624 `Type` moved; with slots
6 added, 0 moved). What still sent it to the full composition was admission: the projection's `types` and `fields`, the
type answers and the added keys. `composition/delta.rs` now composes over a **class set**:

- **Admission** (`admit`). `ProjectionOutput::class_set` is every class whose `TypeProjection` (added, removed, parent
  changed; a reparented class's descendants join) or `FieldProjection`s differ. Composes in full when: the source
  features or procedure declarations differ (a declaration mode is part of a procedure row's frame, written only for
  rows the link marks dirty; the refusal names the first key and whether its owner is in the set); procedure chains outside the set differ (the first differing owner is
  named); an owner's procedure membership list outside the set differs (membership is written per owner, so the
  encounter order across owners does not count); procedure statics
  or runtime writes differ other than in their source ordinals (a type added before them shifts the ordinals, which no
  writer reads); the set holds `/`, `/world`, `/savefile`, a client
  configuration owner or a class with a shared field (`class_projection::scope_refusal`), a class with an initializer, an
  engine class (checked when the engine is decoded) or a mob (`PreparedTypeValues::difference_outside`: a mob answer for
  a set path on either side); the type and resource answers differ outside the set; a key other than a set's declaration record or class list moved;
  a key other than a
  string, a local variable or the set's own (`Type`, `Variable { owner }`, its five class-list `ListRow`s) was added or
  removed; the non-text identity differs outside the set (a modified map instance of a set class reads its answers,
  `composition::ClassesRead`), or the engine or the procedure roster differ.
- **Tails** (`resize_tails`, `tail_shape`). A removed key's hole is filled by the table's highest row (the link's
  swap-remove, `carry_table`); a moved key is admitted when it is a set class's own declaration record or class list
  (rmvar: the last record of the class moves into the removed one's row), and its writer writes it at its new row.
  Per table, the rows vacated (removed and moved keys' old rows) and filled (added and moved keys' new rows) that are not
  both must sit at the table's end (reserved indexes
  padded as the full composition pads them); the string, variable, class and list tables are cut and grown, recorded
  for undo. Added class slots hold the placeholder record, added lists and records the unwritten row.
- **Writers over the set** (`rewrite_classes`). Each set class gets its skeleton (`class_projection::class_skeleton`:
  the nearest engine ancestor's record from the engine image, the only class reference in it being the parent, which
  the reset writes; the image family found on the engine's own parent chain); the set's old class lists and declaration
  records are reset to unwritten; `materialize_members_scoped` (world, client and savefile writers skipped; declarations
  start from the retained `FieldRecords` minus the set), `finalize_headers_scoped` (the set's classes in parent order,
  every other class's effective recipe from `ComposeState.recipes`; the recipe store keeps everything) and
  `ClassLists::flush` write the set's rows at their link indexes. The variable footer is the one list outside the set
  the writers may lay out again: adding a class moves where the ledger places the shared records among themselves
  (newtype on the test dme: a shared variable and a procedure static swap at 3041 of 4706), so the scoped member writer
  rebuilds the footer's shared tail in the current slot order from the retained records (the engine's words before it
  stay; the tail must hold the same pairs) and writes it only when it differs, undoably. The callback flags are derived again over the whole
  model from the retained header before callbacks; a flag change outside the set or a header after callbacks that differs
  from the retained one composes in full (flags restored). Every list row, record and class slot the set owns must be
  written, and no string may be interned that the link did not number.
- **State.** `ComposeState` keeps the per-class recipes and the headers before and after the callbacks; a delta over a
  set replaces the declaration records and recipes (undoable) and, once it succeeds, the retained projection, type
  answers and non-text identity (the next set is relative to them; the modified-instance stage carries the type
  answers too, compared outside the set like the policy's, and refuses when a modified map instance is of a set class).
- **Encode.** A class record or list-table change drops the changed-rows splice: the full encode with row reuse, never
  the full composition.

What this takes from lane 19's area: the class-set entry points on the member and header writers
(`materialize_members_scoped`, `finalize_headers_scoped` with `ClassScope`) and the per-class recipe and declaration
state in `ComposeState`. Member deltas on existing classes (an `addvar`/`rmvar` on a class that keeps its record) go
through the same set path when their keys sit at the tables' ends; a removed key elsewhere moves the highest row of its
table into the hole (`carry_table`'s swap-remove: rmvar 1 `Variable` moved, rmtype `String`, `Type`, `Variable` and
`List` moves), which this lane does not compose.

### Measured: piece C against master (test dme, medians of 3 sessions, wall s / CPU s)

Each session runs warm newtype addvar rmvar body addstr dropstr header rmproc reparent midtype dmeadd rmtype in order
(`run_shapes.sh`, `WORKERS=2`, release builds: master `8895cb2e3a3` against this lane at `51fc353e741`); four lanes shared
the machine, so read CPU. Link and compose are the stage columns of `stages.py`; encode is `compose.encode` (full) or
`compose.delta.encode` (wall only); "delta other" is `compose.delta.admit` + `compose.delta.classes`.

| shape | path (master / lane) | request | link | compose | encode | delta other |
|---|---|---|---|---|---|---|
| newtype | full / delta | 30.9/32.6 -> 17.0/26.7 | 2.14/2.3 -> 1.54/1.4 | 5.86/5.8 -> 2.05/3.1 | 0.52 -> 0.89 | 0.61 |
| addvar | full / delta | 18.5/27.0 -> 14.6/21.6 | 1.90/1.9 -> 1.62/1.7 | 5.14/5.7 -> 1.28/2.2 | 0.44 -> 0.38 | 0.45 |
| rmvar | full / delta | 28.7/33.0 -> 21.9/29.0 | 1.39/1.4 -> 1.06/1.2 | 5.52/5.7 -> 1.28/2.2 | 0.63 -> 0.41 | 0.52 |
| reparent | full / delta | 34.5/37.5 -> 31.4/33.5 | 1.37/2.0 -> 1.75/1.3 | 6.40/5.9 -> 1.96/2.6 | 1.27 -> 0.68 | 0.51 |
| midtype | full / delta | 34.6/28.9 -> 20.4/25.0 | 3.63/2.6 -> 1.83/1.5 | 6.54/5.8 -> 1.64/2.6 | 0.66 -> 0.57 | 0.58 |
| rmtype | full / full | 24.2/33.0 -> 27.5/32.3 | 3.80/3.5 -> 3.07/3.0 | 4.34/5.2 -> 4.13/5.0 | 0.47 -> 0.49 | - |

Compose CPU falls by 2.7-3.5 s on every shape that composes from the delta; the link by about 0.9 CPU-s on newtype (no
`Type` key moves). The delta encode (no row splice when a class record or list table changed, the full encode with row
reuse) is not cheaper than the full composition's on newtype (0.89 against 0.52 s): the splice is the next gain there.

Equivalence: `DMB_COMPOSE_VERIFY=1` sessions over newtype, addvar, rmvar, reparent and midtype (test and production dme),
0 mismatches and the image equal each time; `dmb-equiv --all --ignore-debug` (no `--ignore-order`) of the session's output
after midtype and after rmvar against a cold compile of the same tree, test and production dme: one difference,
`order.var_name_strings` (`v3`), the one recorded in decision 6. Unit tests: `cargo test -p dmbc -p dm-link -p byond-dmb
--lib`, all pass but `consuming_current_image_transfers_unique_words_and_invalidates_feature_receipt`, the flaky
`fs_watch` rearm test and, in one run each, the two `resource_patch` tests and
`rows_proved_at_the_same_answer_generation_are_not_asked_again` (ABI answer generations; none touch composition).

### Where the type-slots lane stopped

Landed: A (class order at the write), B (classes numbered by stable slot), C (class sets from the delta: newtype,
addvar, reparent, midtype), rmvar (a set's record moved into the removed one's row). Lane 19's four class-side pieces
(class-set entries through the undo log, a projection difference that names classes, `resize_tails` for `Variable` and
`List` keys, `base/globals` and `base/nontext` dirty contributors) are part of C.

Still full, and why:

- **rmtype, dmerm, revert** (a type or file removed): the link's swap-remove moves `String`, `Type`, `Variable` and
  `List` rows of other owners into the holes (rmtype: 3, 1, 2, 2). A moved string or class is referenced from procedure
  images (re-bound by `LatestImage` when the delta `invalidates` their answers, but composition rewrites only the dirty
  units' rows) and from class records, lists and variable records outside the set, which nothing indexes. Decided next
  design: no `Type` moves at all (a removed class's slot stays empty and `ClassOrder` skips it at the write, positions
  compacted, so the output is the cold one), and for strings the procedure rows whose image words changed (retain each
  slot's image words, compare by pointer) join the rewritten rows, with the non-procedure users of a moved string found
  by a scan of the class, list and variable rows for its old index (or the string table's own end order kept, as for
  types). Not built.
- **dmeadd, rmproc** (procedures added or removed): the procedure roster and declarations change; the delta rewrites
  only existing procedure rows. Not built.
- **header** after a patched body: "no retained model with its composition state" (the patch path keeps no compose
  state); unchanged from master.
- Lane 19's 27.8 s answer-rebind outlier (header#1) did not recur: header resolve 0.03-0.05 s, rebind 0.36-0.41 s in
  every session of this lane (8 sessions). The about 1 CPU-s of the architectural path over the patch path on body
  edits (abi, init, link) was not worked on.

### Where the design was wrong against the code (piece C)

- A class added anywhere moves the shared records' order: the ledger places a new class's declarations among the shared
  ones and a shared variable and a procedure static swap (newtype, 3041 of 4706). The footer, assumed untouched by a set
  without shared fields, is laid out again.
- Procedure statics and runtime writes carry program-wide source ordinals that shift with any earlier type; no writer
  reads them, so they compare without.
- Membership is an encounter order across all owners, but only each owner's own list is written: compared per owner.
- The modified-instance stage carries the type answers a second time; it needed its own comparison outside the set and
  its retained identity refreshed after a set delta (a stale one refused the next set).
- The shapes run cumulatively: a shape run right after another skips the steps between (reparent straight after newtype
  also carries rmvar and rmproc), so a shape's decline must be read in the full order.

## Lane 20 (`tools/dmb-incremental-20`): the encode, removals, procedures

### The encode, measured by part

The encode is now a stage of its own: request marks `compilation.encode_begin` and `compilation.encoded` around the full
and the delta encode give `stages.py` an `encode` column (wall and CPU), and the writer has detail timers per part
(`dmb.write.validate_references`, `.class_sites`, `.head`, `.lists`, `.tail`, `.certificate`; `compose.encode_reusing_rows`,
`compose.validate_encoded`). One test-dme session (dev-fast build, loaded machine, wall s):

| request | class sites | head (classes, mobs, strings) | lists | tail | certificate | total |
|---|---|---|---|---|---|---|
| warm (identity order) | 0 | 0.14 | 0.17 | 0.06 | 0.05 | 0.45 |
| newtype (order changes) | 0.72 | 0.42 | 0.28 | 0.06 | 0.09 | 1.63 |
| addvar (same order) | 0.04 | 0.22 | 0.13 | 0.07 | 0.11 | 0.61 |
| rmvar (same order) | 0.04 | 0.15 | 0.09 | 0.05 | 0.10 | 0.46 |

Where the newtype gap is: not the list rows (0.1-0.3 s, already copied from the previous image's bytes row by row) but
the class sites. Under the identity order (every cold compile) no site is recorded; the first request that moves a
class position walks every procedure's code for class-tagged operands (`class_order::sites_for`, 132k rows), and every
later encode in the session carries the certified sites. A splice of the list table (the original plan) saves at most
the lists and certificate parts (about 0.2 s); the walk is the part to remove: sites taken from the link's relocations
(a code row's class operands are `Type` key references the image binds) or kept with the lowered unit, instead of found
by decoding the words. Decided order: sites first, then the splice.

### The class sites walk made cheap (landed)

Decided instead of sites from the link's relocations: the walk itself was slow for what it does, not the rows it reads.
`value_sites` (and every borrowed instruction walk, `visit_instructions`) looked each opcode up in a `HashMap`, built every
variable operand as an owned `Variable` (boxes for chained ones) and re-encoded every value and variable into a new
`Vec` to compare it with its words. Now the opcode table is dense (indexed by opcode), a walk measures a variable with
`Variable::span` (`decode`'s grammar and errors, nothing built; a test holds the two equal on every form, truncation and
nesting limit included), and the value re-encoding check is a debug assertion: `Value::decode` keeps its words verbatim,
so it could not fail. Owned inspection (`Instruction::typed_operands`) keeps the variable roundtrip check.

| newtype, test dme (one session each, loaded machine) | walk | class sites | encode total |
|---|---|---|---|
| before | 0.54 s | 0.72 s | 1.63 s |
| after | 0.14 s | 0.17 s | 0.60 s |

Verified: compose verify 0 mismatches on newtype, addvar and rmvar (test and production dme), dmb-equiv without
`--ignore-order` against a cold compile: only `order.var_name_strings` (decision 6). The list splice for a class change
under an unchanged order (addvar, rmvar: lists 0.09-0.13 s, certificate 0.1 s) is not built: at most 0.2 s.

### `rows_proved_at_the_same_answer_generation_are_not_asked_again` (item 5)

Not flaky: it fails every run on master since `bfcd584ae10` (12-07, "drop differing answers at rebind"), which made a
declaration edit keep the answer generation when the rebind proves every answer asked under the previous pair equal. Two of
the test's three "moves the generation" edits change no answer an ABI row reads (a var nothing resolves; a procedure
static, read by lowering only), so the generation correctly stands; the result still equals a fresh preparation. The
test now states that (both stand, the rows proved before stay admitted) and keeps the changed default as the edit that
moves the generation. 3 of 3 runs pass.

### Procedures added by delta (dmeadd; landed)

A procedure added to a class of the set composes from the delta. Read against the code: the link appends an added
`Proc`/`Verb` key at the procedure table's end and its three lists at the list table's end (no key moves), so the pieces
that already exist carry it:

- admission (`composition/delta.rs`): the added units are the batch units whose keys the delta added; each one's class
  must be of the set (its procedure list is written again), its key and its lists join the keys that may come, and the
  roster check compares the retained roster with the current one less the added units. The retained slots keep their
  table indexes with their artifacts mapped to the current roster; each added unit gets a slot past them and is a
  dirty row, written by `rewrite` like any dirty unit (`emit_at`, certificate, metadata).
- `resize_tails` grows the procedure table (rows to be written hold the sentinel record, reserved rows keep it;
  `Undo::Procs`); the state's slots and roster are replaced and undone with the rest (`Undo::Procedures`).
- the projection (`class_projection.rs`): a declaration absent before whose owner is in the set no longer refuses (the
  added row writes its frame); a changed or removed declaration still does.
- grown list rows are checked after both writers (an added procedure's lists are its own, not the set's).
- the non-text stage's skin sources no longer carry the include occurrence: `skin::attach` reads the sources' count and
  the selected source's text, and an include added before the skin (every dmeadd) moved that number and nothing written.

Verified (`warm midtype dmeadd`, the session warmed at midtype, then dmeadd one step from it; the full order did not fit
the 30-minute shell on the loaded machine): test dme `native compose: delta (1 procedure rows, ..., procedures: 0 cut,
1 added, ...)`, compose verify 0 mismatches, image equal; production dme the same (144,540 procedure rows). dmb-equiv
without `--ignore-order` against a cold compile: only appended-key orders, the class of decision 6: `order.proc_table`
(the added `pe` at the table's end, a cold compile numbers it in source order; the full composition of the same request
shows it too) and `order.var_name_strings`. Still full: an added procedure with argument-source helpers (the helper
roster must be equal) and a set class with an initializer; an added verb takes the same path but no shape exercises it.

### Where lane 20 stopped

Landed: the encode as a stage with per-part timers (`ab71dd73c2c`), cheap instruction walks and the item 5 test
(`385031fff31`), procedures added by delta (`09a8a206906`). Medians of 3 against master were not taken: four lanes'
test worlds held the machine (a reparent request took 177 s wall, a daemon start passed its 20 s deadline, and the
daemon evicted sessions at its memory reserve), so the numbers above are single sessions; the verify proofs hold
regardless.

Decline reasons on master now (full shape order, test dme): rmproc `procedure chains ... outside the set` (a removed
procedure's chain), dmeadd with the skin fix and this lane's piece: delta; rmtype `keys changed (0 added, 8 removed,
8 moved; first other: String)`; dmerm and revert `procedure declarations` (a removed declaration).

- **Removals (rmtype, dmerm, revert, rmproc)** all come down to the link's swap-remove: the highest row of each table
  moves into a removed key's hole (rmtype: strings, a type, variables, lists; rmproc: a procedure), and a moved key's
  users outside the rewritten rows hold its old index. Decided design, not built: (1) no move of a slotted key: a
  removed class leaves its slot empty and `ClassOrder` gains holes (a position per live slot, the write compacts), so
  class ids in rows never change for a removal; (2) for every other table the moved key's users are found by a scan
  only on a request that moves one: procedure rows whose linked image words changed (compared by pointer per slot) join
  the dirty rows, and class records, variable records and class value lists are scanned for the old index (typed
  fields: a string id in a record, a tag-6 value). The walk is now cheap enough for that (all code rows in 0.14 s).
  Stable slots for strings, variables and lists instead (no hole-filling at all) were rejected on cost: after the first
  removal of a session every row that holds a string id would be written translated on every encode (a site walk of
  all code rows plus every variable and list row, and no byte reuse for those rows until a cold compile), where the
  scan costs only the requests that remove something.
- **The CPU gap on body edits** was not worked. Seen on the way: the `init` stage costs 10-12 CPU-s on every request
  that leaves the patch path (newtype 12.1 of 33.8 CPU-s, rmtype 10.1 of 39.5), the largest stage of those requests.

## 21. Where lane 19 stopped (lane `tools/dmb-incremental-core-19`, 2026-12-07)

### Landed

1. **Position-independent unit certificate** (`lowering/symbolic_carry.rs`, `lowering/completion.rs`, `cold.rs`,
   `symbolic/procedure_artifact.rs`, `symbolic/prepared_contribution.rs`). `UnitCert::check` returns `Holds`, `Moved` or
   `Dirty(first field)`. Dirty: unit identity, code (pointer, or equal `held_digest` over the same text), body length,
   source file, setting origins. Moved: everything else that only places the body (span start, declaration occurrence,
   member id, AST path, a re-minted code identity over the same text). A moved unit is kept and its whole origin rebased
   to the row (`rebase_origin`: `binding.origin = row.body()`); the completion's owner declines the rebase when the
   contribution has modified seeds, recipes or selected facts, and the unit is completed again ("moved, not rebased").
   `native lowering kept units: M moved and rebased; D dirty by first reason: ...` names what was completed.
2. **Unit order held with the kept vector** (`symbolic/freezing.rs` `UnitOrder`, `SortedLicenses`). The identity order
   and the license list are kept with the units (`HeldUnits.order`, returned by link through `return_units`); a request
   that keeps every position takes them back and link setup sorts nothing. Under `DMB_LOWERING_VERIFY=1` the order is
   still used when the walked units equal the kept ones position by position (the verify path used to take the kept
   vector away, so verification never exercised the held order). `DMB_LINK_VERIFY=1` sorts and compares.
3. **Init and link replay** (`symbolic/prepared_contribution.rs`, `cold.rs`):
   link replay finds each position's held source and frozen copy in parallel and builds only the sources not held in roster
   order (they share the spelling table). Detail timers `init.static_resolver`, `init.stage_key`, `init.stage_lookup`,
   `init.reused_carry`, `init.source_strings` split the init interval.
4. **The answer generation split** (`query_db.rs`). A declaration change no longer bumps the global generation:
   `carry_rebind` (from `begin_answers`, when the bound (declarations, world) pair changes and a previous stamp exists)
   restamps every answer under the previous stamp that `answer_reachable` says the classified change cannot reach
   (owner-keyed answers), resolves the rest again in parallel and compares hashes (value-bearing answers: constants,
   defaults, globals). Equal answers are restamped; a differing one is dropped and the generation moves (the stage
   resolves it again with no prior; a prior left in place moved the generation a second time, after the request's carry
   had read it, so the request after a moving one carried nothing). `native answer rebind: carried N unreached, resolved M (E equal, D differ), ...; generation
   stands|moves`. Fresh-lowered units read their answers outside the table, so `install_carry` enters every admitted
   record's receipt reads into the table under the current pair (`note_reads`); without it a carry recorded after the
   warm request rested on answers no later rebind could prove. Answer mismatches found by `DMB_QUERY_VERIFY` are buffered
   and printed from `proven_unchanged` (worker-thread `daemon_eprintln` output had no request sink and was lost).
   Bench shapes `objaddvar#k` / `objrmvar#k` (a var on `/obj`, many descendants).

Parts 1, 2 and 4 landed as 41199b43d81a; part 3 and the drop of differing answers in the following push.

### Verify

Every verify flag on (lane 18's set), patchers off, test dme, one own-namespace daemon per session. Sessions:
(warm newtype addvar rmvar edit#1 objaddvar#1 objrmvar#1 edit#2), (warm newtype addvar objaddvar#1 edit#1-3, dmb-equiv
after edit#3), (warm newtype addvar edit#1-2, dmb-equiv after edit#2), (warm body#1 addstr#1 dropstr#1 header#1 body#2,
dmb-equiv after body#2), and on the production dme (warm addvar header#1 body#2, dmb-equiv after body#2; the drop of differing answers was in this build: body#2 after the moving header#1 carried 106,045 units by generation and kept all but the edited one, where the build before it carried none). On every request: no MISMATCH line, 0 answer mismatches (query db), lowering carry
verify 0 contribution mismatches, kept units verify 0 differ, link verify 0 mismatches and "held unit order: licenses
equal the sort, identities unique" on every request that kept units, compose verify 0 mismatches and image equal on
every delta composition, source strings 0 differ. dmb-equiv against a cold compile: EQUIVALENT after edit#3, edit#2 and body#2 on the test dme and after body#2 on the production dme (`var_name_strings` ordering only). 192 dmbc unit tests pass (query_db, freezing, symbolic_carry, kept, lowering,
string_registration, class_inventory, prepared_contribution).

Answer rebind on the shapes (verify sessions; seconds are resolve time on a loaded machine):

| request | carried unreached | resolved | differ | generation |
|---|---|---|---|---|
| newtype | 890,252 | 176,376 | 0 | stands |
| addvar | 1,376,734 | 176,402 | 0 | stands (0.03-0.6 s) |
| rmvar / edit#1 after addvar | 1,376,737 | 176,404 | 2 (`VarStorage`, `DeclaredVarType` of the removed var) | moves |
| objaddvar#1 (var on `/obj`) | 782,561 | 770,580 | 0-3 | stands, or moves when an earlier request asked the new name |
| edit#1 after objaddvar | 782,563 | 770,578 | 0 | stands (0.7-2.5 s) |

One outlier: header#1's resolve took 27.8 s in one test verify session (0.1 s for the same shape on the production dme);
not investigated, the machine was saturated.

Kept units after the certificate change: newtype 68,393 moved and rebased, 3 dirty (moved, not rebased); addvar the same;
a pure body edit 22 moved, 1 dirty (the edited body). Lane 18 completed 68,396 units on every length-changing edit.

### Body edit (`edit#2-5`), medians of 4 (wall s / CPU s), test dme

The processor was at 100% through every run (other lanes' cargo builds and test worlds); walls are not comparable, read CPU.

| run | wall | CPU | inputs | frontend | startup | abi | init | lowering | link | compose | publish |
|---|---|---|---|---|---|---|---|---|---|---|---|
| lane 18, architectural (section 20) | 5.86 | 4.84 | 0.76/0.8 | 0.42/0.6 | 0.31/0.5 | 0.30/0.4 | 0.35/0.3 | 0.20/0.1 | 0.61/0.5 | 0.28/0.3 | 1.18/0.3 |
| lane 19 parts 1-2-4, architectural | 30.7 | 5.36 | 5.5/0.8 | 8.6/0.6 | 0.8/0.5 | 0.4/0.3 | 1.6/0.6 | 0.2/0.1 | 0.8/0.6 | 0.7/0.3 | 1.4/0.4 |
| lane 19 with part 3, architectural | 12.9 | 5.37 | 1.5/0.8 | 2.1/0.6 | 0.5/0.6 | 0.4/0.4 | 0.5/0.5 | 0.1/0.1 | 0.6/0.6 | 0.4/0.3 | 1.1/0.3 |
| lane 19, patch path | 36.7 | 4.40 | 3.2/0.9 | 9.2/0.8 | 1.0/0.5 | 0.4/0.2 | - | - | - | 0.2/0.2 | 6.5/0.7 |

Part 3 by its own timers (edit#2-5): `link.replay_contributions` 0.16-0.26 s to 0.09-0.13 s wall (the held-source checks
and frozen copies run in parallel; CPU is unchanged, 0.5-0.6 CPU-s for the link stage on both). `init.source_strings` is
0.15-0.3 s: hashing the 187 k initializer texts in parallel was tried and measured no change (the walk's map work and
event pushes are the cost, not the hash), so it was not kept. The architectural path is still about 1 CPU-s behind the
patch path on this machine (lane 18: 0.34): abi 0.2, init 0.5, link 0.6 and compose 0.1 more.

Declaration shapes (architectural, CPU s): addvar 24.2-25.3, objaddvar#1 36.7-37.0. They still compose in full (below)
and run class projection again (`init` 7.8 CPU-s, frontend 3.7-8.6).

### Not done: the class side of compose by delta

Section 15 "Next step" item 2 is not built. `delta::admit` declines every declaration shape before the class side is
reached: addvar "keys changed (2 added ...; first other: Variable)", rmvar/edit after it "keys changed (4 added, 1 removed,
1 moved ...)", newtype "keys changed (6 added, 34,624 moved; first other: Type)". Past the keys, the class projection
output and the type answers differ (`projection.difference`, `values.output_identity`), and the dirty contributors are
`Type` keys, which `admit` refuses. Building it needs, in order: class-set entries for `materialize_members_with_roster`,
`finalize_headers_retained`, `ClassLists::flush` and `materialize_callback_flags` through the undo log; a
`ProjectionOutput::difference` that names classes; `resize_tails` for `Variable` and `List` keys at the end; and the
`base/globals` / `base/nontext` comparison. Type renumbering (newtype) stays with lane `tools/dmb-type-slots-1`.

### Where the design was wrong against the code

- Part 1: "body-relative spans" was not enough. An edit that changes length moves, for every later unit, the declaration
  occurrence id, the member id and the AST path as well as the span start, and a re-parse mints a new code identity
  `Arc` over the same text. The certificate needed those as placement fields (rebased with the origin), and code compared
  by digest when the pointer differs. Rebasing is per contribution (`rebase_origin`), declined where the contribution
  holds seeds, recipes or selected facts bound to the old place (3 units).
- Part 2: the held order existed after lane 18 but was never used under `DMB_LOWERING_VERIFY=1` (the verify path took the
  kept vector away), so verification proved nothing about it; it is now used when the walked units equal the kept ones.
- Part 4: the answer table did not hold what a fresh-lowered unit read (fresh lowering resolves outside the table), so
  "keep the generation when no answer differs" was unsound until those reads were entered (`note_reads`): the first build
  carried units at newtype with their answers absent from the table. Owner-keyed answers need no dependency records
  (`answer_reachable` already decides them); value-bearing ones are cheaper to resolve and compare (0.03 s on addvar,
  0.7-2.5 s on `/obj` addvar) than to record dependencies for, as section 20 predicted.
- Part 3: the init source-string pass cannot be reused by pointer: the allocation ledger is a fresh `Arc` every request
  (`frontend_pipeline.rs`), so the registration is rebuilt; only its scans are held (lane 17).

### Next step

1. Compose by delta for addvar/rmvar: the class side above (section 15 item 2).
2. The architectural path's remaining CPU over the patch path: abi 0.2, init 0.5 (class projection default index and
   local warnings rerun on body edits), link 0.6 (the session's rows split and class strings).

## 22. Lane 21 (`tools/dmb-incremental-21`, 2026-12-08): the init stage

**Launcher guard (landed first).** `dmbd` refuses when `DMB_LAUNCHER_PARENT` is set (a launcher started by
a launcher) and when its sibling `dmbc` holds its own bytes; it sets the marker on the child. Test:
`crates/dmbc/tests/dmbd_launcher_guard.rs` (private copies in test scratch, one process, one error).

**Profile of init on newtype (e21-1).** Classify keys 0.49 s, facts 0.35, locators 0.52, values 1.49,
finish 0.12; projection default_index 0.91, members 0.28; local warnings 2.12; startup allocation 0.32.
The answer rebind proved every asked answer equal (176,428 equal, generation stands), yet receipt
admission iterated 904,345 leaves for 12.8 CPU-s (accumulator `admission.iterate`). A structural edit
invalidates almost nothing the init stage reads; it paid for proving that again.

**Decision 1: local warnings depend on declarations through two reads.** A body's findings read the
declarations only through `shared_field(owner, field)` and `known_type(path)`. Each body's capture
records those reads; under a new declaration identity each distinct previous read is asked once
(14,781 reads, about 0.01 s) and only bodies whose reads changed are scanned again. Proof:
`DMB_SOURCE_CHECKS_VERIFY=1` rescans every reused body (e21-2: 120,740 bodies reused, 0 differ).

**Decision 2: a leaf proven at the current answer generation holds.** Admission records a leaf that
passed through the answer oracle under the generation it passed at (`ProvenLeaves` in `query_db.rs`,
keyed by the leaf's address and keeping the leaf alive, cleared per shard when the generation moves).
While the generation stands no answer it read can have changed, so the leaf is delivered without
iterating its reads: the reasoning of the ABI `changed_after_proof`. Proof: `DMB_QUERY_VERIFY=1`
iterates every proven leaf and reports any that would differ.

**Measured** (test dme, one session each without verify modes, e21-4; the machine was shared, so single sessions):

| shape | init CPU-s (e21-1 before) | init CPU-s after | admission proven / iterated leaves | iterate CPU-s | local warnings |
|---|---|---|---|---|---|
| newtype | 12.1 | 7.4 | 661,874 / 6 | 0.00 | 0.08 s (was 2.12) |
| addvar | - | 4.4 | 160,608 / 743,737 | 5.70 | 0.08 s |
| rmvar | - | 6.3 | 160,609 / 743,743 | 4.40 | 0.08 s |

On addvar and rmvar the rebind finds the edited variable's answers changed (`VarStorage`, `DeclaredVarType`), so the
generation moves and most leaves are iterated again: a per-request re-proof, which section 23 replaces with
dependency-driven invalidation. Verified (e21-3): compose verify 0 mismatches, no proven leaf differs, local warnings
0 differ, dmb-equiv against a cold compile only `order.var_name_strings` (decision 6).

## 23. One invalidation model: dependency-driven, no per-request re-proof (design, lane 21, 2026-12-08)

The user's order (via the coordinator): remove every recheck. A stage that proves, on every request, that the values it
holds are still right (walk every leaf, re-admit every receipt, re-resolve every value answer, rebuild a table and compare)
costs in proportion to the program, not to the edit. Target: cost proportional to what changed, in every stage, for
every edit shape, with one mechanism.

### The model

- **Keys.** Everything a derived value can read has a key: a source file (path), a declaration row (the tree's stable
  slot: a type, a member of an owner), an order (the class order; a table's numbering), and an answer (the answer table's
  query id). Keys are the vocabulary of the reverse index; nothing reads around them.
- **Values.** Every derived value records the keys it read when it was computed: an answer (the declaration rows its
  resolve walked, including the value answers: constants, procedure statics, runtime types), a frontend body, an
  initializer classification entry, a unit (lowering), a body's local-warning findings, a layout, a link contribution, a
  class row, a source-string scan. Recording is the compute itself through an observing reader (as receipts are now),
  never a second pass.
- **Reverse index.** For each key, the values that read it (per stage table, updated when a value is recomputed: its old
  reads removed, its new ones added). This replaces every forward walk: no stage iterates its table to ask "did you
  change".
- **A request.** Its input change set (changed files; the tree's classified declaration change, already exact) is the
  first dirty set. Dirtiness moves forward through the reverse index: a reached value is recomputed; if its new value
  equals the old (hash), propagation stops there (early cutoff); otherwise its key joins the dirty set and its readers
  are reached. A value not reached is never visited.
- **Order and numbering.** A position read is a key too (`order(class)`); a removal or an insertion that moves positions
  dirties exactly the readers of the moved positions (the stable-slot work already makes most rows position-free).
- **Proof is test tooling.** The verify modes recompute everything and compare (they stay as they are), and dmb-equiv
  against a cold compile. No production path proves anything again.

### What the existing mechanisms become

| now | becomes |
|---|---|
| answer rebind (`carry_rebind`): walks all 1.5M answer slots, re-resolves 176k value answers every request | answers are values: reached through the index from changed declaration rows (owner/name/hierarchy keys, what `answer_reachable` tests per slot today); value answers record the rows they read |
| answer generation and the `carried by answer generation` stamps (lowering, unit proofs) | deleted: a unit is dirty when an answer it read changed, found through the index |
| `ProvenLeaves` (lane 21, landed) | deleted: classification entries are index readers of their answers |
| receipt admission (`first_changed_receipted`, 743k leaves per request) | gone from the request path: an entry is reached or untouched; receipts stay as the recorded reads (and the verify mode's input) |
| local warnings declaration reads (lane 21, landed) | the same reads, entered in the index (`shared_field`, `known_type` keys are declaration rows) |
| ABI schedule (dirty roots, propagation) | already this shape; its roots come from the index instead of a scan of 120,740 entries |
| startup layouts and spellings, class inventory, source strings, link replay and class strings | per-row values keyed by their declaration or unit, recomputed when reached |
| the patch path (retained-output patch) | removed once the general path is not slower on body edits (about 1 CPU-s behind now) |
| stored tree encode (110 MB every request) | written as the changed rows, not re-encoded |

### Census (visited / changed per request)

Test dme, one session (c21-1, the landed build, no verify modes), visited / changed per request. Body and addstr take
the patch path, so the stages after the ABI do not run for them. Each row with visited much larger than changed is a
recheck to remove.

| stage (what is visited) | newtype | addvar | rmvar | body | addstr |
|---|---|---|---|---|---|
| input preparation (files validated / misses) | 8,454 / 2 | 8,454 / 2 | 8,454 / 2 | 8,454 / 2 | 8,454 / 2 |
| source checks (file receipts / redone) | 8,452 / 1 | 8,452 / 1 | 8,452 / 1 | 8,452 / 1 | 8,452 / 1 |
| frontend parse (chunks / parsed) | 12,148 / 1 | 12,148 / 1 | 12,148 / 1 | 12,148 / 1 | 12,148 / 1 |
| frontend bodies (bodies / split again) | 120,740 / 120,740 | 120,740 / 120,740 | 120,740 / 120,740 | 120,740 / 751 | 120,740 / 751 |
| body digests (held / computed) | 248,169 / 23 | 248,169 / 23 | 248,169 / 23 | 248,169 / 23 | 248,169 / 23 |
| startup layouts (units / redone) | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 |
| startup spellings (interned afresh) | 350,491 | 350,492 | 350,492 | kept | kept |
| answer rebind (slots walked / differ) | 1,066,793 / 0 | 1,553,318 / 0 | 1,553,323 / 2 | - | - |
| ABI (entries scheduled / dirty) | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 |
| init classification (entries / recomputed) | 200,838 / 2 | 200,840 / 1 | 200,840 / 0 | - | - |
| receipt admission (leaves iterated / clean) | 743,737 / 160,608 | 6 / 661,874 | 743,743 / 160,609 | - | - |
| local warnings (reads asked / differ) | 14,781 / 0 | 14,781 / 0 | 14,781 / 0 | - | - |
| source strings (initializer scans / scanned) | 187,057 / 0 | 187,058 / 87,170 | 187,057 / 0 | - | - |
| lowering (units carried / dirty; rebased) | 120,740 / 0; 68,397 | 120,740 / 0; 68,397 | lowered by admission | - | - |
| class inventory (rows computed) | 58,012 | 58,012 | 58,012 | - | - |
| link (unit sources replayed / changed) | 120,740 / 0 | 120,740 / 0 | 120,740 / 0 | - | - |
| link images (rows / bound or moved) | 132,419 / 999 | 132,419 / 1,000 | 132,419 / 1,005 | - | - |
| stored tree (bytes encoded) | 161.6 MB, 3.1 s | 161.6 MB, 3.7 s | 161.6 MB, 4.4 s | - | - |
| early admission (files) | 12,293 | 12,293 | 12,293 | 12,293 | 12,293 |

Order of work (largest first, by CPU on the structural shapes): receipt admission and the classification entries
(addvar/rmvar 4-6 CPU-s), the stored tree encode (3-4 s), rmvar's lowering by admission (6.5 s), the frontend bodies
split again on a declaration edit, the answer rebind walk, startup spellings, class inventory and the link replay
(each 0.3-2 s), then the per-file walks every request pays (input preparation, source checks, early admission, body
digests: 0.5-1.3 s together).

### Piece 1: the answer reader index (replaces `ProvenLeaves`)

`AnswerReaders` in `query_db.rs`: a leaf an admission proves against the answer table alone is entered under each
answer it read. Every tracked change of a held answer (`Answers::changed`: a slot answered with another value by a
stage, a resource search, `note_reads`, a slot the rebind drops as differing) reaches the leaves that read it and makes
them dirty; a clean leaf is delivered without its reads being asked. A change no id names (`Answers::changed_untracked`:
the table dropped, a world with no version, a pair bound with no classified change) empties the index. `ProvenLeaves` and
its generation test are deleted. The answer generation itself stays, for now, for the ABI and lowering carries; they move
to the index in a later piece. Known limit: a change made while a leaf is being proven (a stage answering a slot anew in
the same request) can be missed by that leaf, as the generation test could; `DMB_QUERY_VERIFY=1` proves every clean leaf
again.

### Piece 2: lowered units as readers (replaces the carry's answer generation)

rmvar's two changed answers (`VarStorage`, `DeclaredVarType` of the removed var) moved the answer generation, so the
lowering carry was dropped and all 120,740 units were admitted again one by one (`lowering carry: none (answer generation
changed)`, 6.5 s on a quiet machine). Now each record the lowering publishes is entered in the reader index with its
leaves (`QueryDb::note_unit_reads`, at the carry's install, after `note_reads`): a leaf entry names the units whose record
holds it. A change reaches the leaves that read it and, through them, their units (`ReaderMark`, `units_dirty_since`).
The carry keeps the index mark of the request that built it instead of a generation; the next request carries every row
except the units reached since that mark (`RequestCarry::dirty`), and those take the ordinary path. An emptied index (an
untracked change) carries nothing. The kept units' basis holds the index epoch for the same reason. The answer
generation is now read only by the ABI retention and schedule.

### Pieces 1 and 2, measured and verified

Verified (e21-6, test dme, every verify mode of `scratchpad/verify_env.sh`, warm newtype addvar rmvar): no clean leaf
differs (`DMB_QUERY_VERIFY`), lowering carry verify 0 contribution mismatches and claims exact, kept units verify 0
differ, compose verify 0 mismatches, image after rmvar equivalent; dmb-equiv against a cold compile only
`order.var_name_strings` (decision 6). Unit test `a_change_reaches_exactly_the_leaves_that_read_it`.

One session each without verify modes, test dme; the machine was heavily loaded (wall far above CPU), so CPU-s are the
comparable figure and single sessions:

| shape | CPU-s before (c21-1 / e21-4) | CPU-s after (e21-7) | lowering CPU-s before / after | lowering units admitted again before / after | leaves iterated before / after |
|---|---|---|---|---|---|
| newtype | 31.1 / 28.4 | 37.1 | 0.2 / 0.2 | 0 / 0 | 743,737 / 743,737 (first structural request: the index starts empty) |
| addvar | 27.2 / 21.8 | 28.5 | 0.2 / 0.2 | 0 / 0 | 6 / 6 |
| rmvar | 42.4 / 37.7 | 27.8 | 9.2 / 0.2 | 120,740 / 0 | 743,743 / 242,475 |

The 242,475 leaves rmvar still iterates are the ABI scheduler's receipts: the callable roster is rebuilt, so the ABI
retention misses and every row is validated, and those leaves read per-unit `Inputs` the answer table does not hold
(next piece). The index holds 1.14M leaves; peak memory rose 0.1-0.35 GB over e21-4.

### Piece 3: the warm compile fills the index; the answer generation is deleted

newtype went from 28.4 to 37.1 CPU-s in e21-7 because the first structural request filled the index: every leaf an
admission proved was entered under each of its reads, one shard lock per read, from every worker (206 thread-s of
contention on 743,737 leaves). Two changes:

- Entries are queued per thread (`AnswerReaders::note` into one of 64 queues, `NotedLeaf`) and entered in batches of
  4096, grouped by leaf shard and reader shard so each shard is locked once per batch. The queue is drained when full, at
  `QueryDb::next_request`, and first thing in `sync()`, so a change never reaches an index that is missing a leaf.
- The warm compile enters what it records. Every store that records a receipt (classification values, modifier facts,
  the class projection's finish, ABI units) calls `ReceiptAdmission::note_recorded` with the receipt it stored, which
  enters each leaf whose reads the answer table holds. No request pays the fill: g1's warm compile spends 3.4 thread-s
  entering 453k leaves, and newtype (the first structural request) iterated 242,472 leaves instead of 743,737, all of
  them ABI leaves, with 661,873 delivered clean.

The answer generation (`Answers::generation`, `answers_generation()`) is deleted. Every place that moved it also made a
tracked change (`Answers::changed`) or an untracked one (`changed_untracked`, which empties the index), so its readers
move to the reader mark: `ReaderMark { db, epoch, sequence }` (`reader_mark()`), and `versioned_mark()`, which is None
unless the binding is versioned. Its users:

- The ABI. `SemanticAnswers` hands each semantic leaf to the request's answer view: a clean leaf is delivered without
  its reads (counted as `clean_leaves`), a leaf proven by its reads is entered. `ProvenRows`, `changed_after_proof`,
  `deliver_proven`, `has_oracle` and `forget_recomputed` are deleted; the scheduler looks every unit up in its store and
  the leaves decide. The retained ABI key holds the reader mark: it stands exactly while no answer it read can differ.
- The versioned gate. A leaf is clean, a unit carried and `units_dirty_since` answered only under a versioned binding
  (`QueryDb::answers_versioned()`): without one nobody asks the answers again in `begin_answers`, so a change would not
  be found, and an index entry cannot stand for it. (Found by the lowering test
  `query_database_proves_stored_units_by_their_recorded_answers`.)

Known limit: `units_dirty_since` prunes the entries at or below the asking mark, which is right while the lowering carry
is its one reader. A second reader with an older mark needs the reached units kept as a log; the commit that adds one
adds the log.

Verified (e21-8, dmbc-21h, every verify mode, warm newtype addvar rmvar): no clean leaf differs, unit proof verify 0
mismatches (120,740 units carried by the reader index), lowering carry verify 0 contribution mismatches, kept units 0
differ, compose verify 0 mismatches, link image 0 mismatches, retained ABI units equal the full preparation, image after
rmvar equivalent; dmb-equiv against a cold compile only `order.var_name_strings` (decision 6). Unit tests
`a_change_reaches_exactly_the_leaves_that_read_it` (queued leaves reached; a flush before a clean test),
`the_reader_mark_stands_exactly_while_no_answer_can_differ`, `row_leaves_no_answer_change_reached_are_not_asked_again`.

### Piece 4: the answer rebind visits only what a change can reach

The rebind (`carry_rebind`, after a declaration change binds a new stamp) walked all 1.55M held slots to decide which
to keep (0.85 s per structural request). Now:

- Each shard keeps a `Reach` index of its slots by what a change can reach: by owner (a member answer), by name, and
  the value answers (`valued`), entered when a slot is created (`Answers::reach_new`) and compacted when it holds more
  than twice the live slots.
- `carry_rebind` asks each shard for the slots the change set can reach (`Reach::reached`: the valued slots, the slots
  of owners whose names or members are dirty under the hierarchy change, the slots under changed names), resolves those
  as before, and carries every other slot forward by aliasing the stamp: `AnswerRequest::carry_stamp(from, to)` makes
  the old stamp hold under the new one, and `current()` takes a slot whose stamp `holds_under` the current stamp
  without visiting it. Binding a stamp un-aliases it, so a slot is carried only across the rebind that proved it.
- The rebind log says what it visited: `native answer rebind: visited V of H held, resolved N (E equal, D differ, ...)`.

`DMB_QUERY_VERIFY=1` resolves a carried slot again (`carried by the rebind`). Unit test
`rebinds_carry_unreached_slots_forward_by_stamp`.

### Piece 5: source checks keep the clean bodies a declaration change does not reach

`source_checks` remembered the bodies it found clean under one declaration identity, so every declaration change checked
all 120,740 bodies again (1.9-3.0 CPU-s on each structural request). A body's checks read only its own text and a few
facts of the tree, now recorded per body (`BodyReads`): the member names it asked through an owner's ancestry
(`constant_member`) or by name alone (the `X:name` var-name test), the owners it asked them through, the type paths it
looked up (local types, `typesof`), and the types whose own members it listed (`typesof(/T/verb)`). The clean memo
(`CleanBodies`) enters each clean body under those reads. On a classified change from the memo's tree
(`SemanticTree::change_since`) it drops the bodies under a changed name, a changed or removed type path, an owner whose
ancestry changed (`ChangeSince::owner_dirty`) or a type whose members changed, and keeps every other body clean without
visiting it; without a classified change from its tree it starts empty. Bodies seeded from a stored record (a one-shot
compile) carry no reads and are dropped by any change. The var-name set is gathered only when a body is checked. Log:
`native source checks: D of H clean bodies reached by the declaration change ...`. Unit test
`a_declaration_change_reaches_only_the_clean_bodies_that_read_it`. The pass still walks the request's body list to find
each body's memo key (a hash lookup per body); the list itself is rebuilt by the frontend (see "What is left").

### Piece 6: the lowering carry and the kept units follow a removed body

A removed or added body changes the roster's length, and the carry (positional) was dropped: rmproc, dmerm and revert
lowered every unit again (3-4.5 CPU-s). Now `begin_carry` moves each carried row to its unit's position in the new roster
(by `UnitIdentity`), and the rows of units no longer in the roster go to `replaced`, so their claims are released at the
end of the stage unless the unit comes back. The kept units move the same way (`align_units`) when every position's unit
is held (a removal); a position with no held unit (a body added) completes every unit as before, while the carry rows still
hold. The consumer's unit order is not handed back after a move (link replays it). The moves are vector re-indexing
(one hash map of the held rows), no unit is proved or rebound again; `DMB_LOWERING_VERIFY=1` checks the carried units and
the kept units against the walk as before.

### Pieces 3-6, measured and verified

Verified with every verify mode (`scratchpad/verify_env.sh`): e21-8 (piece 3; warm newtype addvar rmvar), e21-9
(piece 4; newtype addvar rmvar reparent midtype), e21-10 and e21-11 (pieces 3-6; newtype addvar rmvar rmproc, dmeadd
dmerm revert): no clean leaf differs, unit proof verify 0 mismatches, lowering carry verify 0 contribution mismatches with
claims exact (rmproc, dmerm, revert after the move included), kept units 0 differ, compose verify 0 mismatches, link image
0 mismatches, retained ABI units equal the full preparation, the image after the last shape equivalent; dmb-equiv against
a cold compile only `order.var_name_strings` (decision 6).

CPU-s and wall s, test dme, medians of 3 sessions each, interleaved on the same (loaded) machine; before is the landed
master of lane 21's pieces 1-2 (`f-a1..3`), after is pieces 3-6 (`l-a1..3`), one session per round in the full order:

| shape | CPU-s before | CPU-s after | wall before | wall after |
|---|---|---|---|---|
| warm | 211.7 | 88.7 | 281.9 | 46.8 |
| noop | 3.2 | 0.8 | 4.0 | 0.9 |
| newtype | 45.1 | 16.2 | 55.8 | 9.9 |
| addvar | 21.5 | 14.0 | 19.9 | 9.2 |
| rmvar | 22.1 | 15.1 | 18.3 | 9.8 |
| body (patch) | 4.1 | 3.7 | 3.8 | 3.5 |
| addstr (patch) | 8.2 | 6.0 | 11.7 | 5.1 |
| dropstr (patch) | 5.7 | 3.9 | 6.9 | 3.8 |
| header | 23.5 | 15.8 | 22.0 | 10.4 |
| rmproc | 34.2 | 19.5 | 31.6 | 13.6 |
| reparent | 26.5 | 16.9 | 28.7 | 11.6 |
| midtype | 23.2 | 15.7 | 29.5 | 10.2 |
| dmeadd | 33.9 | 18.6 | 35.6 | 12.1 |
| rmtype | 29.9 | 19.5 | 29.9 | 15.0 |
| dmerm | 37.1 | 21.0 | 54.9 | 16.6 |
| revert | 33.5 | 20.3 | 29.9 | 15.5 |

The warm compile's before figure is inflated (the before sessions ran beside cargo builds); the warm fill itself costs
3.4 thread-s (piece 3). The /obj var shapes (medians of 3, `f-b1..3` / `l-b1..3`, CPU-s before → after, wall s before → after): newtype 26.6 → 16.7
(14.5 → 10.7), addvar 21.6 → 14.0 (19.2 → 9.8), rmvar 20.0 → 15.8 (13.0 → 10.1), objaddvar#1 35.2 → 29.3 (23.3 → 17.4),
objrmvar#1 27.0 → 18.4 (19.2 → 13.6), objaddvar#2 (ABI retained) 10.5 → 6.5 (9.0 → 6.3), objrmvar#2 25.2 → 19.2
(19.7 → 12.9).

Visited / changed per request (load-independent; before → after, the same on every structural shape unless named):

| stage | before | after |
|---|---|---|
| answer rebind | 1,553,318 visited / 0-10 differ | 176,454-176,482 visited / 0-10 differ (objaddvar#1: 770,630) |
| ABI leaves asked again | 242,475 (rmvar, rmproc, reparent: callable roster rebuilt) | 0 (242,470 clean, none asked) |
| init admission, leaves asked again | 743,737 newtype, 242,475 rmvar | 0-3 |
| source checks, bodies checked | 120,740 | 0-71 (the bodies the change reaches) |
| lowering units admitted again, rmproc / dmerm / revert | 120,739 (no carry: roster length) | 1 / 1 / 1 (rows moved by identity) |
| lowering units completed again, rmproc / revert | 120,739 | 3 / 3 (dmerm 68,391: see below) |

### What is left

Ranked by the CPU-s they still cost on a structural request (`rmarks.py` over l-a2, rmvar 15 CPU-s; /obj shapes larger):

- Init (about 2.3 CPU-s on rmvar after 7a, 7b and 7d): classification takes kept owners whole and the projection
  recomputes only changed owners, but every request still walks every write in the plan producer's draft, the token
  finish (a shift re-issues every token: 7c, needs late-bound tokens) and the startup allocation (execution order and
  capture; by delta needs its positions re-keyed, the same late binding).
- Frontend tree update: by declaration delta for member edits, removals and type rows of existing types (piece 9: rmvar
  0.84 -> 0.14 CPU-s, objaddvar#1 3.3 -> 0.13). Still whole: types added or removed (0.7-1.0 CPU-s, needs stable type
  slots), reparent (full constructor, 3.8), the callable roster after a removed callable (0.2), `capture_view` in
  adopt_authored (0.1), and the inventory selectors and callable names over all members (0.04-0.13).
- Compose: removed and moved keys and changes to procedures, chains and membership compose over a class set (piece
  10: rmproc, rmtype, dmerm, revert, objaddvar#1, objrmvar#1 3.4-3.8 -> 0.7-1.1 CPU-s). Still in full: a request after
  one whose output was reused (no retained model: objrmvar#2, header), helper or initializer roster changes, `/` and
  `/world` in the set, and the declines piece 10 lists.
- Link (1-2.5 CPU-s): class strings (275k) and table assignment walk everything; replay after any unit move.
- ABI batch inputs (0.4-5.2 CPU-s, objaddvar#1 the most): the batch inputs are rebuilt and hashed per unit when the
  callable roster changes.
- Kept units after a file is added or removed (dmeadd, dmerm): piece 8.
- Per-request walks that remain cheap but are walks: the source checks' pass over the body list (a hash lookup per
  body), the lowering carry's move by identity (one hash map of the rows when the roster changes length), the rebind's
  value answers (176k, all proven equal; a `ProcedureStatic` and value answer index would cut them).
- `units_dirty_since` prunes at the asking mark: correct for its one reader (the lowering carry); a second reader needs a
  log.

### Piece 7: init by delta (design, lane 21, 2026-12-08)

Today every structural request walks the 200,838 initializer writes four times (modifier keys, modifier facts, locators,
values) plus the finish, the allocation, the class projection's member loop and the fragment/assembly key maps. Each
step is a memo hit, but the hit itself is per-write work (`classify_one_keyed_grouped_in` enters the recording
evaluator, re-visits the receipt's reads and binds), and every retained structure is positional: `Preparation` and the
token roster match only when every position's owner and identity are the same, so one inserted or removed write rebuilds
them all.

The model applied to init:

- **Rows by key.** A write's key is its declaration row (`DeclarationKey`: owner, family, occurrence) and its index
  within that row's writes; a procedure static's key is its `ProcedureStaticIdentity`. The plan producer keeps, per key,
  the row's writes and origins (`Arc`), and builds the next plan from `KeyedDeclarations::delta_since`: an unchanged key
  takes its previous rows, a changed key is captured again, and the emission order is spliced (an `order_changed` delta,
  or none, captures everything, as today).
- **Classified rows by key.** The classification keeps, per key, the classified write before token issuance (its
  modifier fact, semantic classification and pending write) with the receipt's leaves in the reader index
  (`note_recorded`, piece 3). A key whose row is the previous `Arc` and whose leaves are clean is taken as it is: no
  evaluator, no admission, no bind. Only changed keys and keys a changed answer reached take today's path.
- **Positional outputs are renumbered only where they changed.** Token ids, source ordinals, group indices and
  `runtime_writes` are dense in source order and are output bytes (dmb-equiv against a cold compile holds them to the cold
  numbering). A delta with no write added or removed changes no position: the previous numbering stands and only the
  changed rows are re-issued in place. A delta that adds or removes writes shifts every later position; those positions
  are changed values and are renumbered (pointer moves, no semantic work). The assembly receipt key uses the default's
  canonical bytes instead of its token id, so a shift does not miss every assembly.
- **Consumers by key.** The fragment key map and the group bindings are patched for the changed keys; the class
  projection visits the owners whose member rows or ancestry changed (`ChangeSince::owner_name_dirty`, as the rebind's
  `Reach`) and keeps the other owners' projections; the startup allocation's `AllocationInput`/`FinalInput` compare
  only the changed global keys.

Order of work: (a) classified rows by key with the in-place delta (no add/remove: addvar-in-place shapes, body edits of
initializers, objaddvar#2); (b) rows by key in the plan producer; (c) the add/remove renumbering; (d) the projection and
allocation by owner. Each lands with its verify (`DMB_INIT_VERIFY`-style: the full walk is run and compared, as the
lowering carry's verify does) and medians.

### Piece 7a: classification rows by key (landed)

`initializer_policy/classification/keyed_rows.rs`. A published request leaves, per initializer write, its row: the
write, its modifier fact, the classified write before token issuance, the two store variants and the receipts that
admitted them. The row key is the write's existing modifier key (context digest, `fragment_locator`, and the count of
earlier writes of the same lexical owner with that locator: the key includes the owner, so counting per owner gives the
bytes the global count gave), so a write keeps its key while writes are added or removed around it. Rows are grouped by
lexical owner; an owner whose rows are all kept is kept as one shared pointer. The next request looks each write up (its
own position in its owner first, a per-owner index only when that misses) and takes the row as it is when the write is
equal, the class key is the row's and both receipts hold (`first_changed_receipted`: a leaf the reader index holds clean
costs one lookup): no store visit, no recording evaluator, no bind, no modifier evaluation. The pending lease takes the
published claims in one pass and releases those of rows not kept; when the published claims do not match the rows the
request falls back to today's `retain_current_keys`. Token ids, groups and source ordinals are issued by
`finish_pending_shared` from the rows (dense, source order: the renumbering); with no position shifted the roster's
positional check still reuses the previous tokens. `Preparation` keeps only the buckets; its positional `Locations`
and `ModifierLocations` are deleted.

`DMB_INIT_VERIFY=1` runs the store path for every write as well and compares facts, classified writes, tokens and
groups (`native init verify: N writes compared, M differ`). Verified (v21m1, v21n2: warm newtype addvar rmvar rmproc
dmeadd dmerm revert, every verify mode): 0 differ on every shape, images equivalent, dmb-equiv only
`order.var_name_strings`. Writes through the store path / kept by key: newtype 2 / 200,847, addvar 1 / 200,849, rmvar 0 /
200,849, dmeadd 4 / 200,847, rmproc, dmerm, revert 0 / all (before: every write visited the stores, 200,840 hits).
Classification wall 0.68-0.80 s to 0.25-0.30 s on the structural shapes. Unit test
`added_and_removed_writes_keep_every_other_row_and_renumber_tokens`.

Medians of 3 interleaved sessions (l-a4/a6/a7 the landed pieces 3-6, n-a4/a6/a7 with 7a; CPU-s whole request, the
machine under other lanes' load, so differences under about 1 CPU-s are noise):

| shape | before | after | | shape | before | after |
|---|---|---|---|---|---|---|
| warm | 151.4 | 151.1 | | header | 21.7 | 20.2 |
| noop | 1.6 | 1.4 | | rmproc | 26.4 | 26.3 |
| newtype | 30.9 | 30.8 | | reparent | 24.4 | 25.1 |
| addvar | 19.4 | 18.9 | | midtype | 20.5 | 18.7 |
| rmvar | 20.5 | 19.9 | | dmeadd | 23.4 | 23.4 |
| body | 4.3 | 4.5 | | rmtype | 25.7 | 24.8 |
| addstr | 7.8 | 7.5 | | dmerm | 28.1 | 28.7 |
| dropstr | 5.5 | 4.9 | | revert | 24.4 | 24.4 |

The classification's 0.4-0.5 s of wall is the measurable part; the rest of init (locators, values, the token finish, the
projection and the allocation) still walks every write and is 7b-7d.

### Piece 7b: the remaining classification passes from the keyed rows (landed)

`initializer_policy/classification/parallel.rs` (`take_owner_whole`), `dm-tree/src/initializers.rs`
(`finish_declaration_draft`). 7a still computed, for every write, its modifier key bytes (context, `fragment_locator`,
the per-owner dup count) and class key before it could look its row up. 7b takes an owner bucket whole by position when
its writes are its rows: the bucket has as many writes as the owner's kept rows, each row's input is the same `Arc` as
the write at its position, the row's modifier and class contexts are the bucket's, and every modifier receipt holds. Then
the rows are the bucket's `Keyed` entries as they are: no locator, no key bytes, no dup map. An owner that fails any test
(a write added, removed or moved inside it, a changed answer) takes 7a's keyed path. The plan producer passes its symbol
table to `finish_declaration_draft`, so the draft's rows are not interned a second time, and its captures index is a
dense vector by occurrence id instead of a hash map.

Not done: the plan producer's rows by declaration key. The draft is positional and cheap per write (0.12 s), and its
writes are compared by `Arc` downstream; keying it would add a key map at the producer to save less than it costs.

Verify: `DMB_INIT_VERIFY=1` recomputes every bucket's modifier key bytes and class keys with the dup maps and compares
them with the taken rows (`modifier or class key` differences in the `native init verify` line). Census line:
`native init rows: ...; owners taken by position N (W writes, no key computed)`; `census.py` row `init.owners_whole`.
Unit test `an_owner_whose_writes_are_its_rows_is_taken_whole_by_position` (interleaved owners; unchanged, removed,
moved and added writes; a changed answer).

### Piece 7c: add/remove renumbering (recorded, not done)

Token ids are first-encounter dense ids (`Tokens::issue_shared`) and are embedded in values: the
`DefaultValue::InitializerExpression { token, .. }` of the class projection's payloads, the assembly's
`GroupWrite.default` (its reuse key) and the emitted fragments. Renumbering by pointer moves means the token is bound
late (a slot the payload names, filled at emission), which is a change to every codegen reader of the token; within this
model it is a new value shape, not a patch, and it is larger than this lane. Today a shift re-issues all tokens
(`finish_pending_shared`, 0.07-0.12 s) and the assembly key misses after the shift point. Source ordinals, groups and
`runtime_writes` follow the token issue and stay with it.

### Piece 7d: consumers by key (landed in part)

- **Class projection** (`class_projection.rs`, `class_projection/retained.rs`): the default index is a dense vector by
  occurrence id (was a hash map of 386k), the seen set a bit vector, the retained owners a vector by type index. The
  projection keeps every owner whose member rows are unchanged from the store; only changed owners are recomputed.
  Census line `native init projection: K owners kept from the store, R recomputed, D declined; ...`, row
  `init.projection`.
- **Method roster by delta** (`class_projection/method_roster.rs`, `MethodRoster::after`): the previous roster's inputs are
  compared by common prefix and suffix; the window between (at most 128 inputs, else the roster is produced whole and the
  line says why) names the affected procedure keys; their declarations and chains are rebuilt from a scan, the other
  chains are kept with their first index shifted, and membership is recomputed. Line
  `native init methods: delta (N of M inputs in the window, G of C chains rebuilt, K kept)`; under `DMB_INIT_VERIFY`
  the roster is also produced whole and compared (`native init methods verify: C chains compared, D differ`). Unit test
  `a_roster_after_added_removed_and_moved_inputs_equals_one_produced_whole`.
- **Admission coverage** (`class_initialization.rs`): dense vectors by occurrence id in place of hash sets.
- **Startup allocation**: not by delta. Its inputs hold positions (encounter ordinals, body declaration positions) and
  its per-write facts read `source_text` and `expression_facts`, so comparing only changed keys needs the positions
  re-keyed first (the same late binding as 7c). It now has detail timers (`init.allocation.capture`, `lookup`, `issue`,
  `final_input`, `final_lookup`, `finalize`, `execution_order`) to show where its 0.55 s goes.

Verified (21q; e21-16 newtype addvar rmvar rmproc, e21-17 dmeadd dmerm revert; every verify mode): no MISMATCH, `native
init verify` 0 differ (200,846-200,849 writes and tokens), `native init methods verify` 0 differ (132,984-132,986 chains),
images and compose verify 0, equivalent after revert, dmb-equiv against cold only `order.var_name_strings`.

| shape | writes through stores | owners taken by position (of) | projection kept / recomputed | method chains rebuilt / kept |
|---|---|---|---|---|
| newtype | 2 | 40,229 (40,230) | 51,570 / 1 | roster unchanged |
| addvar | 1 | 40,229 (40,230) | 51,570 / 1 | roster unchanged |
| rmvar | 0 | 40,229 (40,230) | 51,570 / 1 | roster unchanged |
| rmproc | 0 | 40,230 (40,230) | 51,570 / 1 | 1 / 132,984 |
| dmeadd | 4 | 40,229 (40,232) | 51,569 / 4 | 2 / 132,984 |
| dmerm | 0 | 40,230 (40,230) | 51,571 / 0 | 1 / 132,984 |
| revert | 0 | 40,228 (40,228) | 51,569 / 0 | 1 / 132,983 |

Medians of 3 interleaved sessions (p-d1/d2/d3 = 21p, the 7a landing; q-d1/d2/d3 = 21q with 7b and 7d; CPU-s whole
request). The machine was under heavy and changing load from other lanes during these runs (a first p-d2 hit the
1700 s session cap at `header` and was rerun; noop ranged 1.4-66 CPU-s), so whole-request differences here are noise.
The stage timers are what the pieces move:

| shape | before | after | | shape | before | after |
|---|---|---|---|---|---|---|
| warm | 48.7 | 122.9 | | header | 19.9 | 19.3 |
| noop | 3.3 | 5.8 | | rmproc | 24.3 | 22.9 |
| newtype | 27.7 | 25.5 | | reparent | 5.9 | 23.2 |
| addvar | 49.8 | 16.8 | | midtype | 18.2 | 18.3 |
| rmvar | 29.4 | 21.2 | | dmeadd | 11.9 | 21.4 |
| body | 18.0 | 4.5 | | rmtype | 23.3 | 23.9 |
| addstr | 7.1 | 7.4 | | dmerm | 26.4 | 27.6 |
| dropstr | 10.2 | 5.1 | | revert | 26.4 | 24.3 |

Stage timers on rmvar (same sessions): `init.class_projection` 0.36-0.65 s before, 0.10-0.18 s after;
`startup.finish_draft` 0.16-0.22 s before, 0.07-0.12 s after; the init span (`cold.abi_prepared` to
`cold.initializers_done`, `rmarks.py`) 2.4-2.9 CPU-s before, median 2.3 (1.8-3.0) after. The new allocation timers
show its cost is the execution order (`init.allocation.execution_order` 0.18-0.61 s, inside `finalize`) and the capture
(0.11-0.21 s), not the lookups.

### Piece 7e: late-bound token ids (design, lane 21, 2026-12-09)

7c and the startup allocation by delta both stop at the same fact: a value carries a position. A token id is the dense
first-encounter number of an accepted shared expression (`finish_pending_shared`), and it is written into
`DefaultValue::InitializerExpression { token, .. }`, so every classified write, the class projection's payloads, the
assembly's `GroupWrite.default` (its reuse key), the disk recipe (`initializer_disk_recipe.rs`) and the emitted field
record (`members.rs`: tag 62 and the token) hold a number that one added or removed write shifts for every later write.
The startup allocation's inputs hold encounter ordinals and body declaration positions the same way.

The model's answer is to keep identity and numbering apart:

- **Values carry a key, not a number.** `InitializerExpression` holds a `TokenKey`: the identity of the accepted shared
  expression (the row key 7a already has: lexical owner, `fragment_locator`, per-owner duplicate ordinal; for a
  procedure static its `ProcedureStaticIdentity`). Classified rows, projections, assemblies and disk recipes then do not
  change when a write is added elsewhere: they are kept by key, and the assembly reuse key is the key plus the canonical
  bytes.
- **One numbering value maps keys to dense ids.** `TokenNumbering` is a derived value of the ordered key list (source
  order, first encounter), with its own reader set: the emitters (`members.rs` field records, the initializer procedure
  table, the disk recipe's write) read `numbering.id(key)` at emission and record that read. A request with no key
  added or removed keeps the previous numbering `Arc` (early cutoff: no reader is visited). A request that adds or
  removes keys rebuilds the numbering (a pass over keys, no semantic work) and its readers are the emitted records whose
  id changed: those are changed output bytes, so emitting them again is the change itself, not a recheck.
- **The startup allocation takes the same shape.** Its inputs name writes by `TokenKey` and declarations by their
  `DeclarationKey`; encounter ordinals and declaration positions come from the numbering (and the existing occurrence
  order) at the allocation's final step. `AllocationInput`/`FinalInput` are then compared per key, and only changed keys
  are allocated again; the execution order is the numbering's order, recomputed only when the numbering changes.
- **Output is unchanged.** Dense ids are still first-encounter in source order, so a cold compile and a delta compile
  number identically (dmb-equiv holds); the verify (`DMB_INIT_VERIFY`) recomputes the numbering from scratch and
  compares, and compares every emitted record's id.

Order of work: (1) `TokenKey` in `DefaultValue` and the classification rows, numbering applied where tokens are issued
today (no behaviour change; equivalence proof); (2) emitters read the numbering (projection payloads and assemblies
become key-stable; 7c falls out); (3) the startup allocation by key. Each step lands with its verify and per-stage
timers.

### Piece 9: frontend tree update by declaration delta (lane 21, 2026-12-09)

Every structural request walked all 380,333 declaration rows several times in the tree update (`TreeResolution`, 1.0-1.5
CPU-s on newtype, rmvar, rmproc, midtype, dmeadd, rmtype, dmerm, revert; 3.5-7 s on objaddvar#1, which took the full
constructor) and the callable roster was issued again (0.2-0.3 s). The causes, read against the code and the detail timers:

- **Removals renumbered every slot.** The stable-slot splice (retained_frontend.md, "Stable member slots", increment 3)
  took only added or changed member rows. A removed member (rmvar, rmproc, rmtype, dmerm, revert, objrmvar) took the
  renumbering path: the arena rebuilt in declaration order (0.5-0.9 s), the dependency graph captured afresh (0.25-0.35 s),
  and every slot a downstream reader held changed meaning, so the callable roster was issued again.
- **A type row of an existing type declined.** objaddvar#1 adds a second `/obj` block: a `Type` row of a type that exists,
  with no parent clause. `splice_types` declined any type row of an existing type ("type row of an existing type changed"),
  so the full constructor ran (3.2-7 s), and the change set reported `/obj` as a hierarchy change, so every reader through
  `/obj`'s ancestry was dirty downstream.
- **Per-request walks around the splice.** `take_authored_index` compared every row of the admitted index with the
  request's rows (0.05-0.3 s), `unchanged_declarations` compared every row again, and the identity hashed every row's
  bytes through a per-row owner lookup (`projected_identity_indexed`, 0.09-0.29 s, plus `seed_hierarchy_rows` over every
  row in declaration order).

What changed (one path; the renumbering path stays the fallback with its reason logged):

- **Freed slots.** `stable_rows` (`metadata_splice.rs`) walks both rosters in step and now also takes removed member rows:
  a removed member's slot is freed, never reissued. It leaves the order array (`MemberOrder::remove`, one chunk copied),
  its owner's roster and `direct`; its group is renormalized by the shared `rebind` core like a changed row's, and the
  arena keeps its last node (nothing reaches it: no order position, no roster, no declaration target, no `previous`).
  The rule that kept the type roster unchanged is kept: every added or removed row must come after a retained row of
  its own owner, so no type's first encounter moves. Freed slots are bounded: past one in 16 slots the splice renumbers
  (the compaction), logged as `freed slots over budget`.
- **Type rows of existing types.** A `Type` row added to or removed from a type that both trees hold is placed by shape in
  the same walk (type rows name no slot; an occurrence shift of the owner's later type rows is not a change), provided the
  type stays declared (or undeclared) and its set of parent clauses is the same; `splice_types` no longer declines such a
  row on the renumbering path either (its hierarchy comparison decides). `StructuralChangeSet::between` reports a type row
  as a hierarchy change only when the type's parent, explicit flag or synthetic flag differs between the trees.
- **The dependency graph follows.** `after_stable_splice` (`metadata_stable_graph.rs`) drops the removed rows and nodes
  and inserts added member and type rows; the predecessors of freed slots get their dependant lists again, like those of
  relinked and added ones. `MetadataDependencies::capture` (the fresh capture and the verify) handles freed slots.
- **Readers of slot storage.** Every reader that iterated the arena rather than the declared members now walks the order
  array: callable names, the inventory facts without an executor, the storage inventory's keys by slot, the source
  checks' var-name set and verb test. The stored tree codec accepts an order array shorter than the arena (each slot
  at most once). The callable roster counts a freed slot as touched: a removed var keeps the roster, a removed callable
  issues it again.
- **Identity by owner digest (v4).** The declaration identity is now the xxh3 of the owner of every row in declaration
  order (8 bytes a row, read from the roster handles), the row count, and per owner (symbol order) the digest of that
  owner's rows (`tree_identity::owner_digest`), then the field catalog. `TypeContribution` computes its digest once, when
  its rows change; an owner with engine prefix rows (a handful of engine types) is hashed on the spot. Flat, retained and
  projected identities are the same function of the row sequence (tests rewritten against an independent statement of
  v4). `seed_hierarchy_rows` reads the contributions' rows instead of the roster.
- **Leaves instead of rows.** `take_authored_index` takes the admitted index when the request's roster is exactly the
  admitted leaves (`SkeletonView::is_leaves`, pointer equality per chunk) and compares rows only otherwise;
  `unchanged_declarations` compares the entry's leaves (`SkeletonRoster::same_rows`, shared chunks by pointer).

Verify: `DMB_FRONTEND_VERIFY=1` (added to `verify_env.sh`) now also builds the tree with the full constructor beside every
splice and compares it by declaration position (`splice::first_difference`: types, members, rosters, `direct`, targets,
selections, callable names, identity), keeping the spliced tree: one line per request, `frontend verify: stable tree splice
equals the built tree (M members, S slots)` or `... TREE SPLICE MISMATCH: <first difference>`; the stable graph update is
compared with a fresh capture as before. Census line per request: `frontend tree census: path=<stable|renumbered|update>
slots kept=K of S; freed=F; declaration rows compared=C of R` (`census.py` rows `frontend.tree.slots`,
`frontend.tree.rows`, `frontend.tree.full`). Unit tests: `removed_members_free_their_slots_and_keep_retained_ones`
(removed var, inherited var with its override, proc, override, formal under an override; then an addition and the revert
from the tree with a freed slot), `removals_past_the_freed_budget_renumber_the_arena`, `type_rows_of_existing_types_keep_slots`
(a block appended, a block shifting a later type row's occurrence, a block of a subtype with an override; each reverted),
`a_moved_member_renumbers_and_matches_fresh`, `a_tree_with_a_freed_slot_round_trips_exactly` (codec), and
`stable_splice_updates_the_dependency_graph_like_a_fresh_capture` extended with removals and a type row.
- **One selection order.** The full constructor listed a host selection's members in metadata resolution order (an
  ancestor's member that a descendant override declared earlier resolves first), the splices in owner roster order. On
  `/obj` the two differ, and the verify reported `TREE SPLICE MISMATCH: host selections` on objaddvar#1 (proof e21-20,
  binary 21r). Every path now selects from the owner roster (`host_declaration_selection::collect`, the owner pass in
  `owner_metadata.rs`; the full constructor publishes the rosters before it selects). Test
  `a_selection_lists_its_owner_roster_however_resolution_orders_it`.

What stays on the renumbering path, and why (recorded, not done):

- **Types added or removed** (newtype, midtype, dmeadd, rmtype, dmerm, revert): `TypeId`s are dense first-encounter
  positions, so a new or removed type moves every later type's id and every member's owner id with it; the arena is
  rebuilt in declaration order (0.4-0.6 s) and the dependency graph captured afresh (0.2-0.3 s). Proportional needs stable
  type slots (the "Stable type slots" section above), then the same freed-slot rule for types.
- **Reparent** (an existing type's parent changes): the full constructor, now declined after 0.15-0.22 s on the hierarchy
  comparison instead of the type-row rule. The resolution of every member below the moved type changes; a splice would
  have to recompute that subtree's `previous` links and metadata, which is the cone the rebind already computes for a
  group, but across owners. Not attempted.
- **A removed callable** (rmproc) issues the callable roster again (0.2 s): the roster's slots are the callable list's
  identity downstream; a freed callable slot is a removal the roster consumers do not yet take by delta.
- **adopt_authored** stays about 0.13-0.2 s: `KeyedDeclarations::capture_view` still walks every roster chunk to regroup
  rows by owner (0.09-0.11 s) and the request's rows are compared with the index (0.04 s). By chunk delta needs the parse
  stage to hand over which leaves changed (it knows: `carried` chunks) and per-chunk owner lists.
- `rebuild_inventory_selectors`, `refresh_member_callable_names` and `change_since`'s type loop walk all types or members
  (together 0.04-0.13 s per stable splice): an index from name to slots and a type loop over the delta's owners would
  make them proportional.

Measured (DMB_TIMINGS_DETAIL, `data/c21/fronttimers.py`). Before: 21q (master before this piece); after: 21s. Single
interleaved sessions (q-a4, s-a1, q-b1, s-b1), not medians: other lanes held both cargo slots throughout, so unchanged
code (`callable_names`, the header shape's metadata update) varied up to 3x between sessions; read differences under 0.1 s
as noise. CPU-s of the frontend tree stage (`frontend tree detail` total) and the callable roster:

| shape | path before -> after | tree before | tree after | identity_rows | capture_dependencies | callable roster |
|---|---|---|---|---|---|---|
| rmvar | renumbered -> stable (1 freed) | 0.835 | 0.144 | 0.077 -> 0.007 | 0.208 -> 0.033 | 0.188 -> 0.003 |
| rmproc | renumbered -> stable | 0.831 | 0.178 | 0.075 -> 0.011 | 0.175 -> 0.017 | 0.240 -> 0.216 |
| objaddvar#1 | full -> stable (1 type row) | 3.286 | 0.131 | - -> 0.006 | - -> 0.020 | 0.181 -> 0.002 |
| objrmvar#1 | renumbered -> stable | 0.878 | 0.112 | 0.078 -> 0.005 | 0.193 -> 0.018 | 0.181 -> 0.002 |
| objaddvar#2 | stable -> stable | 0.290 | 0.163 | 0.085 -> 0.009 | 0.022 -> 0.021 | 0.003 -> 0.002 |
| objrmvar#2 | renumbered -> stable | 0.995 | 0.165 | 0.111 -> 0.011 | 0.254 -> 0.027 | 0.195 -> 0.008 |
| addvar | stable -> stable | 0.276 | 0.275 | 0.087 -> 0.008 | 0.023 -> 0.023 | 0.003 -> 0.004 |
| newtype | renumbered | 1.028 | 0.800 | 0.099 -> 0.007 | 0.241 -> 0.210 | 0.213 -> 0.187 |
| midtype | renumbered | 1.254 | 0.958 | 0.104 -> 0.007 | 0.317 -> 0.281 | 0.197 -> 0.195 |
| dmeadd | renumbered | 1.213 | 0.673 | 0.104 -> 0.007 | 0.250 -> 0.197 | 0.203 -> 0.169 |
| rmtype | renumbered | 1.363 | 0.847 | 0.127 -> 0.007 | 0.281 -> 0.226 | 0.203 -> 0.204 |
| dmerm | renumbered | 0.863 | 0.847 | 0.072 -> 0.007 | 0.207 -> 0.215 | 0.192 -> 0.225 |
| revert | renumbered | 1.371 | 0.728 | 0.109 -> 0.007 | 0.309 -> 0.183 | 0.265 -> 0.192 |
| reparent | full | 5.064 | 3.780 | - | - | 0.308 -> 0.224 |

The index lap (`take_authored_index`) went from 0.04-0.06 s to 0.001-0.006 s and `update_attempt` from 0.02 s to 0 on every
splice shape. Whole-request CPU-s (same pairs): objaddvar#1 30.6 -> 17.3, rmvar 15.5 -> 15.4 (a) / 15.9 -> 15.2 (b),
objrmvar#1 18.6 -> 16.5, reparent 20.8 -> 17.9; the rest within the sessions' noise. Census (s-a1, s-b1): rmvar, rmproc
keep 333073 of 333074 slots and compare 4 of 386069 rows; objaddvar#1 keeps 333074 of 333076 and compares 238 rows (the
`/obj` contribution); newtype, midtype, dmeadd renumber (0 kept, every row compared); reparent runs the full constructor.

Proofs (`DMB_FRONTEND_VERIFY` and every verify in `verify_env.sh`): e21-18 (21r: newtype addvar rmvar rmproc), e21-19 (21r:
dmeadd dmerm revert), e21-21 (21s: newtype addvar rmvar objaddvar#1 objrmvar#1 objaddvar#2 reparent), e21-22 (21s: newtype
addvar rmvar rmproc dmeadd dmerm revert): no MISMATCH, every tree splice equal to the built tree, every verify 0 differ,
`EQUIVALENT` after the last shape, dmb-equiv against cold only `order.var_name_strings`. e21-20 (21r, the obj shapes) found
the selection order mismatch fixed above. In e21-22 dmeadd (after rmproc) took the full constructor ("existing type
hierarchy changed", decided after 0.11 s), as it did on 21q in that order; the added file redeclares a type's parent there.
Detail laps added for this piece: the splice's `tree splice: stable slots (...)` / `renumbered (reason; ...)` lines (laps
arena, rebind, publish on the renumbering path) and `frontend authored (leaves changed)` (roster, capture, adopt, compare,
publish).

### Piece 10: compose on removals (lane 21, 2026-12-09)

Before this piece the composition delta (`composition/delta.rs`) composed in full (3.3-3.8 CPU-s) whenever the link
removed or moved a key, a procedure declaration was added, removed or changed mode outside the class set, or procedure
chains or membership differed outside it (rmproc, rmtype, dmerm, revert, objrmvar; objaddvar for "engine class /obj is in
the class set"). It now composes those over a set. Nothing is patched: every row that changes is written again by the
writer the full composition uses, and the rows to write come from what the request changed.

- **Procedure changes join the set** (`ProjectionOutput::class_set`, now a `ClassSet`). Chains, declared procedures
  and membership are compared per owner. An owner whose chains, declarations or membership differ joins the set, so its
  procedure lists are written again (counts `chains`, `declarations`, `membership`). A declaration whose mode alone
  differs joins no class: its procedure row is written again (`modes`). Source features, procedure statics and runtime
  writes still decline.
- **Removed and moved keys** (`admit`). The link removes by swap: a removed key's hole is filled by the table's last
  row, so that key moves. The owner of a removed or moved type or declaration record joins the set. A removed or moved
  string, local, list row, procedure or verb is handled by the rows that hold its old index. A moved initializer
  (global, class, map, modified) has its row written again at the new index and attached the way the full composition
  attaches it: `world.ids[4]`, the class's `lists_and_procs[2]`, or the instances holding its old index
  (`attach_instances`, one pass over an old-to-new map).
- **The readers of an old index** (`Invalid`, `users`). These are found by a typed scan of the retained model, run only
  when the delta removed or moved a key (`compose.delta.users`, 0.05-0.16 s). The scan covers class records (strings,
  parent, lists), class lists, initial values, declaration records, builtin overrides, and procedure records (strings,
  lists, locals, arguments). A class found joins the set; a procedure row found is written again. A procedure static
  whose record holds such an index is written again by its own writer (`ClassScope::statics`; the footer is laid out
  from the link's rows either way). A variable record that holds one and that no found row writes declines; so do the
  world, a mob, an instance outside an initializer attachment, the grid, a procedure reference and the footer. The
  decline names the record's fields, its link key and the lists holding it.
- **Tables** (`resize_tails`, `table_shape`). A removed row at the end is cut. A hole filled by a moved key is reset and
  written in place by that key's writer (`filled in place`). Added rows grow the tail. Moved and added string content
  is written from `tables.content(key)`. The string index keeps the seed's rows below the cut, drops the in-place rows
  and indexes them again (first row of equal bytes wins; `StringSeed::extend`). Final instruction certificates of cut
  procedure rows are dropped.
- **Procedure slots and images** (`RetainedImages`). Unit slots are rebuilt when units were added, removed or moved:
  removed slots dropped, moved slots at their new row, added slots appended. A unit, helper or initializer whose
  current image is not the retained one (pointer compare; images are interned) has its row written again. The retained
  images and initializer slots are composition state, swapped in with undo.
- **Engine classes in the set.** An engine class starts from its engine record, as `materialize_types_with_roster` keeps
  it: engine lists and header, with the parent edge at the parent's class slot. Then the scoped member and header
  writers write it like any set class (objaddvar and objrmvar on `/obj`).
- **Callback flags.** A class outside the set whose inherited callback flags changed (a callback procedure added to or
  removed from an ancestor in the set) is recorded for undo, not refused. A changed callback header still declines.

Census. `native compose census:` gives, per request, the set size by source (projection: chains, declarations,
membership; key owners; index users), the rows written by source (link, images, modes, moved, holding, added, set
initializers), the statics, the invalid indexes and the scan time, then the rows written over the retained model by
table. A full compose prints `native compose census: full (<reason>)`. `data/c21/census.py` has rows for both, and
`data/c21/composetimers.py` prints the composition total, the path and the `compose.*` timers per shape. Under
`DMB_COMPOSE_VERIFY` every new path is checked: string index equal to the built one, 0 mismatches over procedure rows,
lists and variables, and every grown or filled row written. A mismatch logs `native compose verify: MISMATCH (N
differences; the delta was undone)`.

Unit tests: `class_set_tests` (a removed procedure brings its class in, an added chain outside the set does, membership
alone does, a mode change writes the row and joins no class, runtime writes still refuse). In `delta::tests`: a removed
key filled by a moved one is written in place, rows holding a removed or moved index are found (and an uncovered record
declines unless its writer covers it), instances follow a moved initializer (an exchange of two rows included), and the
string index follows a string moved into a hole.

Proofs (every verify in `verify_env.sh`). e21-24 (21u: newtype addvar rmvar rmproc dmeadd dmerm revert) and e21-26 (21w:
newtype addvar rmvar rmproc rmtype objaddvar#1 objrmvar#1 dmeadd dmerm revert). In both: no MISMATCH, every compose
verify 0 mismatches and image equal, every other verify 0 differ, `equiv-after-revert EQUIVALENT`, and dmb-equiv against
cold only `order.var_name_strings`. In e21-26 every shape composed from the delta. On the way, e21-23 (21t) and e21-24
declined rmproc and revert on a moved modified initializer, then (21u) revert on a procedure static record. e21-25 (21v)
named that record ("taken_types", a `ProcedureStatic`) and declined objaddvar#1, objrmvar#1 and dmeadd after them on
"engine class /obj is in the class set". 21w composes all of these.

Timing. These are single sessions (other machine slot holders ran, so no medians), test dme, before s-a1/s-b1 (21s) and
after s-a2/s-b2 (21w). Composition is the total of `native compile:`, in CPU-s; set and rows are this piece's census:

| shape | before path | before | after | set / rows | rows written p/l/v/c/s |
|---|---|---|---|---|---|
| rmproc | full (procedure chains) | 3.35 | 0.91 | 2 / 2 | 4/14/7/2/2 |
| rmtype | full (keys removed and moved) | 3.67 | 1.00 | 3 / 1 | 1/10/4/4/6 |
| dmerm | full (procedure declarations) | 3.72 | 0.94 | 2 / 0 | 1/7/2/3/6 |
| revert | full (procedure declarations) | 3.77 | 1.05 | 3 / 5 | 7/29/27/4/9 |
| objaddvar#1 | full (engine class /obj) | 3.48 | 0.67 | 1 / 0 | 0/3/11/1/0 |
| objrmvar#1 | full (keys removed and moved) | 3.66 | 1.10 | 1 / 0 | 0/3/13/1/2 |
| dmeadd | delta | 0.81 | 0.93 | 1 / 1 | 1/4/0/1/0 |
| newtype, addvar, rmvar, reparent, midtype | delta | 0.65-1.16 | 0.73-1.26 | 1 / 0 | |

The full stages that are gone on those shapes: bind_assignments 0.37-0.55, strings 0.14-0.17, types_and_mobs 0.16-0.24,
patch_link_and_references 0.45-0.61, emit_procedures 0.65-0.74, members_headers 0.68-0.92, output_stage 0.22-0.29 and
encode 0.31-0.54. The delta in their place: admit 0.13-0.32 (users scan 0.05-0.08 of it), classes 0.23-0.33, encode
0.25-0.47, final validation 0.02-0.03. Whole requests (CPU-s, same sessions): rmproc 19.9 -> 17.0, rmtype 20.5 -> 17.1,
dmerm 22.1 -> 19.3, revert 20.3 -> 15.8, objaddvar#1 17.3 -> 14.6, objrmvar#1 16.5 -> 15.8.

Still composed in full:
- A request after one that did not compose (objrmvar#2 after objaddvar#2, header after dropstr): "no retained model
  with its composition state". A request whose output is reused leaves no model to compose from. This piece does not
  change that.
- Changed helper (`ArgumentSource`) rows or a changed helper or initializer roster; a removed map initializer; source
  features, procedure statics and runtime writes changing in the projection; a changed callback header; `/`, `/world`,
  `/savefile`, client configuration owners and shared fields in the set (`scope_refusal`); a removed or moved key of
  another kind (resources, instances, map keys). None of these came up in the shapes above. Each names itself in the
  census line.
- A variable record holding a moved or removed index that no found row writes, outside procedure statics (none came
  up).

### Piece 11: the link in proportion to its changed contributors (lane 21, 2026-12-09)

Before this piece a structural request cost the link 2-3.9 CPU-s (s-a2, 21w). The numbering of a table carried its
previous rows in full whenever a key was removed (1.69-1.72 s on rmtype, dmerm, revert); the base sections' rows were
diffed whole (0.25-0.3 s); classification walked every contributor by position and fell to a lookup per contributor
once a unit moved (`by_position 0`); and after a unit move the replay asked every unit source again because the previous
source was found only at the same position (`link.replay_contributions reused: 58090 of 133387`).

- **Classification by an aligned cursor** (`LinkSession`, step 1). The cursor follows the previous contributor order and
  searches at most 256 places ahead by id. A contributor met at the cursor whose source is the previous `Arc` is clean;
  another source is compared with the previous one. The ids the cursor passes over are the removed contributors, unless
  one of them is found later (then the full classification runs, as it does for an id named twice). Added and moved
  contributors cost a lookup each; nothing else is visited. `PreviousOrder` (link_sources.rs) finds a previous source
  by id among the session's held sources when the position does not match, so the replay reuses every unit source a
  file added or removed only moved (dmerm and revert: 133,386 of 133,386 and 133,385 of 133,385 reused).
- **Rows by their equal ends** (`RowSet::diff_slices`). A dirty contributor whose previous and new sources both give
  their rows as slices (`ContributorSource::row_slices`: the base sections) is diffed after trimming the rows equal at
  both ends, so a base section with one row changed costs that row, not the section (`rows_split: ... N equal at the
  ends`).
- **Removal by delta** (`carry_removed`). The link numbers by swap-remove: a removed key's hole is filled by the table's
  highest survivor, lowest hole first. A table with removed keys and unchanged pins, prefix and supplied order now
  applies exactly that to its previous assignment: holes at their old index, the survivors from the top (pinned and
  removed rows skipped), the fresh keys allocated after, in the order the full numbering gives them (`fresh_in_order`:
  the lead order when there is one, else added order). Only the rows that move are written. A lead order (the
  procedure roster, the string registrations) orders only the fresh keys; its change no longer forces the carry in full
  (`take_params` returns which tables' carry inputs changed separately from their lead orders). `carry_fit` checks in
  O(pins + log n) that the previous rows fit below the reserved ranges (`numbering::reserved_between`).
- Each table logs `detail link.session.number <table>: <path>, rows, pins, added, removed, moved, secs`, where the path
  is `removed by delta`, `appended`, `ordered` (the Type table, slot ordered) or `carried in full`.

Verify. `DMB_LINK_VERIFY=1` builds every request's link in full as well and compares every key's index (`native link
verify: 0 mismatches (N keys)`); the image verify compares the carried images. Unit tests (`session_tests`): the
random session test now asserts that removals took the delta path (`REMOVED_BY_DELTA`); sliced and unsliced
contributors are mixed; a contributor named twice by the cursor rebuilds; a contributor removed from the middle is the
one removed contributor with nothing dirty; one inserted in the middle is the one dirty contributor; each compared with
the full build. `reserved_between_counts_every_reserved_index_in_range` covers the fit check.

Proof e21-27 (21x: newtype addvar rmvar rmproc rmtype dmeadd dmerm revert, every verify in `verify_env.sh`): no
MISMATCH, link verify 0 mismatches on every request (1,575,219-1,575,255 keys), image verify 0 mismatches,
`equiv-after-revert EQUIVALENT`, dmb-equiv against cold only `order.var_name_strings` (4). In 21x the String and
Procedure tables still carried in full on removals (their lead orders changed: 0.6-1.15 s and 0.18-0.36 s); the
`take_params` split above (21y) takes them by delta.

Timing: single sessions s-a2 (21w, before) and s-a3 (21y, after: pieces 11-14), test dme, no verify, no other machine
slot holder during s-a3 (so no medians). The link is `cold.required_types -> cold.linked` in CPU-s, numbering and rows
are `link.session.numbering` and `link.session.rows` in seconds:

| shape | link | numbering | rows | classify |
|---|---|---|---|---|
| rmproc | 2.67 -> 0.97 | 1.547 -> 0.057 | 0.196 -> 0.018 | 0.095 -> 0.005 |
| rmtype | 2.84 -> 0.91 | 1.692 -> 0.083 | 0.249 -> 0.024 | 0.104 -> 0.002 |
| dmerm | 2.97 -> 1.27 | 1.720 -> 0.149 | 0.273 -> 0.093 | 0.102 -> 0.001 |
| revert | 2.67 -> 1.11 | 1.512 -> 0.142 | 0.226 -> 0.071 | 0.091 -> 0.001 |
| dmeadd | 1.84 -> 1.27 | 0.445 -> 0.189 | 0.280 -> 0.100 | 0.093 -> 0.003 |
| midtype | 1.56 -> 0.95 | 0.210 -> 0.090 | 0.424 -> 0.032 | 0.147 -> 0.002 |
| newtype | 1.47 -> 0.86 | 0.156 -> 0.081 | 0.305 -> 0.025 | 0.064 -> 0.002 |
| addvar | 1.55 -> 0.84 | 0.536 -> 0.018 | 0.240 -> 0.029 | 0.005 -> 0.007 |
| rmvar | 1.11 -> 0.91 | 0.307 -> 0.005 | 0.021 -> 0.018 | 0.015 -> 0.022 |

Every table on these shapes now takes `removed by delta` or `appended` (the Type table `ordered`); census rows
`link.contributors`, `link.rows.trimmed` and `link.number.*` in data/c21/census.py. On rmtype (0.91 CPU-s, 0.62 s wall) what is
left is class strings (0.315 s, below), the table assignment (0.115 s, of it the Type table's slot order 0.065 s), the
current images (0.053 s) and the replay.

Class strings by delta were not done. `ClassStringInputs::lists` is one pass over the projection whose rows read each
class's parents, its declared set and the client order (0.35-0.52 s, `link.class_strings.lists`); a delta needs those
reads recorded per class and a reverse index from them, which this piece does not add. It is the next link item.

### Piece 12: ABI rows retained by unit identity (lane 21, 2026-12-09)

Before this piece a request whose callable roster differed from the last one (any added, removed or moved procedure, and
every declaration change that reissues the roster) prepared the ABI from scratch: `native ABI retained: not reused
(callable roster)`. The scheduler then built a locator key per unit, collected each unit's candidate from the store
(`abi.sched.collect`, 0.26-0.28 s sequential) and validated every one in parallel (`abi.sched.validate`), over all
133,387 units, for a change that touches a few.

The last successful preparation now keeps its rows by roster order (`retained::Rows` in abi_retained.rs): the batch
inputs it was prepared from (graph, boundaries, engine, policies), the reader mark taken before its admission ran, and
per ordinal the unit's locator key, its admitted artifact and its reads. A row is kept only when every semantic leaf of
its reads is held clean by the answer reader index (so a later change to an answer it read reaches it), and nothing is
kept when the index moved while the preparation ran.

The next request aligns its roster with the rows by identity (an aligned cursor, 256 places ahead). A row is admitted as
it is, without a store lookup or a validation, when all of these hold:
- the same engine and policies (resource, evaluation resource, lexical, pure policy);
- the same graph meaning (`CallableAbiMeaning`: identity, metadata, definition, predecessors, all by identity);
- the owner's ancestry unchanged (a merge over both sorted ancestry lists names the owners that changed);
- the unit's boundary unchanged (a merge over both ordered boundary maps);
- none of its semantic leaves reached by a change since the rows' mark (`QueryDb::leaves_reached_since`, below);
- no transparent receipt observer, and an admission that allows certificate reuse (`rows_allowed`).

Every other row takes the old path. A row taken this way joins the dirty propagation like any accepted row: when a
predecessor is dirty it is provisional and the wave loop accepts it once the parent's final layout equals the one it was
admitted against. The rows the request admitted (taken, validated, or computed afresh and proven) are kept for the next
one; rows taken are carried as they are.

The reader index gained a log of the leaves each change reached (`AnswerReaders::reached_log`, by change sequence,
bounded with a floor). `units_dirty_since` prunes at the asking mark and serves one reader; the log serves several, each
with its own mark, and a mark older than the floor (or from before an untracked change) is answered `None`, which
takes no row.

Census: `native ABI rows: N of M retained unasked (previous rows P; unmatched, meaning, ancestry, boundary, reached, not
held; L leaves reached, O owners and B boundaries changed)` and `native ABI rows kept: R rows (C carried from the
previous rows, E entered, H not held)`; rows `abi.rows` and `abi.rows.kept` in data/c21/census.py. Verify: under
`DMB_ABI_RETAIN_VERIFY=1` every row taken unasked is validated as well and must select the same artifact (`; verify: N
retained rows validated, D differ`, `MISMATCH` on any).

Unit tests: `rows_retained_by_identity_follow_added_removed_and_moved_units` (an added unit in front, the same unit
removed, a unit removed from the middle, a unit moved to the end, a signature change, a changed default; every request
equal to a fresh preparation); `row_leaves_no_answer_change_reached_are_not_asked_again` counts rows taken unasked with
the leaves admitted clean; `the_leaves_a_change_reached_are_listed_for_every_mark_after_them` (two readers with their own
marks, asking prunes nothing, an untracked change answers `None`).

**Boundaries by unit identity** (the batch inputs). Before the scheduler runs, every request selected every unit's
engine boundary (`NamedEngineCoverage::boundaries_with_units`: an ancestry walk per root unit, each ancestor filtering the
engine's procedure layouts) and parsed the native name catalog (`pinned`). The catalog is now parsed once (a static of
the compiled-in fixture). The selections are kept by graph ordinal (`SelectionRows`, on the ABI store): a unit's
selection is a function of its graph meaning (identity, definition, immediate predecessor), its owner's ancestry and the
engine (`select_unit`), so an entry aligned to a row with the same meaning and an owner whose ancestry did not change
keeps the row's selection; only the others are selected. Both the scheduler and the boundaries use the same two graph
helpers (`CallableAbiGraph::aligned_with`, `owners_changed_since`). Census `native ABI boundaries: K of N selections
kept by identity, S selected (O owners changed)`; under `DMB_ABI_RETAIN_VERIFY=1` every unit is selected afresh as well
(`; verify: N units selected afresh, D differ`, `MISMATCH` on any). Test:
`boundaries_kept_by_identity_follow_added_removed_and_reparented_units`. Detail timers `abi.inputs.validate`,
`abi.inputs.resolver`, `abi.inputs.coverage` and `abi.inputs.boundaries` attribute what is left before the scheduler.

Proofs (21y, rows retained; the boundaries came after): e21-28 (newtype addvar rmvar rmproc rmtype dmeadd dmerm revert) and
e21-29 (objaddvar#1 objrmvar#1 reparent rmtype revert), every verify in `verify_env.sh`: no MISMATCH; ABI rows verify 0
differ on every request; `equiv-after-revert EQUIVALENT`; dmb-equiv against cold only `order.var_name_strings` (4).
Every structural shape took every row but the changed one unasked: newtype, addvar, rmvar, objaddvar#1, objrmvar#1,
dmeadd 133,387 of 133,387; rmproc, dmerm, reparent 133,386 of 133,386; revert 133,385 of 133,385; rmtype 133,386 of
133,387 (the added procedure unmatched, validated).

Timing (s-a2 21w -> s-a3 21y, single sessions; `native cold AbiPreparation`, wall seconds): newtype 0.75 -> 0.46, rmvar
0.84 -> 0.53, header 0.76 -> 0.42, rmproc 1.13 -> 0.66, reparent 0.97 -> 0.60, midtype 0.75 -> 0.37, dmeadd 0.91 ->
0.66, rmtype 0.85 -> 0.41, dmerm 1.04 -> 0.58, revert 0.93 -> 0.53. The scheduler (`abi.batch_replay_declined ->
abi.scheduled`) went from 0.74-0.95 CPU-s to 0.17-0.23 (0.00 where its marks fall in one interval).

Boundaries, proof e21-30 (21z: newtype addvar rmproc rmtype reparent dmeadd dmerm revert, every verify): no MISMATCH,
boundaries verify 0 differ on every request (every unit selected afresh and compared), ABI rows verify 0 differ,
`equiv-after-revert EQUIVALENT`, dmb-equiv against cold only `order.var_name_strings` (4). Every structural shape kept
every selection but the changed unit's: newtype, addvar 133,387 of 133,387; rmproc, reparent, dmerm 133,386 of 133,386;
revert 133,385 of 133,385; rmtype and dmeadd 133,386 of 133,387 (1 selected). Timing: the full selection is
`abi.inputs.boundaries` 0.17 s on the warm request (0.53 s under verify); kept by identity it is 0.03-0.04 s on every
structural shape of s-a4 (21z). s-a4 ran while another lane's compile held a machine slot (CPU at 100%): its other
timings are not comparable with s-a3 and are not used.

### Piece 13: file-number rebase for dmeadd and dmerm (lane 21, 2026-12-09)

A file added to or removed from the include order renumbers every later file. The values that still held a position or
a file number:
- **Link replay sources**: found by position only; done in piece 11 (`PreviousOrder` finds the previous source by id).
- **Startup layout receipts** (`startup_receipts.rs`): held by position in the procedure list, so a procedure removed
  before others lost every later receipt (58,090 of 133,386-133,387 carried on rmproc, rmtype, dmerm, revert). The
  receipt is now found by an aligned cursor on the procedure identity (`Layouts::carried`, 256 places ahead); the
  certificate (the canonical declaration roster by pointer) is unchanged. `DMB_STARTUP_RECEIPTS_VERIFY=1` still admits
  every procedure the full way and compares. Test: `layout_receipts_follow_procedures_added_removed_and_moved`.
- **Kept lowering units**: rebased by place in piece 8.
- **Debug origins**: the dmeadd, dmerm and revert logs show no further reuse lost to the renumbering. The frontend's
  origins are reused from the previous revision (`frontend origins: 386070 of 386081 reused`) and the link images carry
  their rows (`link.images ... carried=144066`). No full audit of every retained value for file numbers was made.
- **Frontend bodies** (`frontend bodies: 0 of 133387 reused` on dmeadd and dmerm): the body arena is rebuilt when the
  include numbering moves. Its consumers are keyed by code identity and digest (body digests held, source checks, lowering
  carry), so nothing downstream is recomputed for it; the arena rebuild itself is part of the frontend stage and is not
  changed here.

Measured (s-a2 21w -> s-a3 21y, single sessions): layouts carried on rmproc, dmerm and revert 58,090 of 133,386 ->
133,386 of 133,386 (revert 58,089 -> 133,385 of 133,385; dmeadd 133,386 of 133,387, the added procedure admitted);
`startup.plan_done -> startup.inventory_done` 0.42 -> 0.22 CPU-s on rmproc. Proofs e21-28 and e21-29 (21y): startup
receipts verify 0 mismatches on every request.

### Piece 14: the two remaining full walks (lane 21, 2026-12-09)

- **The lowering carry's move by identity** (`symbolic_carry.rs`: `begin_carry`, `align_units`). A roster of another
  length built a map of every held unit by identity (133,387 rows, `lowering.carry.align` and `lowering.kept_units.align`
  0.16 s each). Both now use `align_positions`: an aligned cursor over the held positions (256 places ahead), and a map
  of only the gone positions for a unit moved farther than that. It logs `detail lowering.align: positions, held,
  matched, gone`; `DMB_LOWERING_VERIFY=1` compares the carried units with the walk as before. Test:
  `positions_follow_units_added_removed_and_moved` (added in front and in the middle, removed, moved past others, moved
  farther than the window).
- **The source checks' pass over the body list** (`source_checks.rs` `check_all`). Since piece 5 a body is checked only
  when its (owner, digest) is not held clean or a declaration change reached its reads; the rest are not checked. What
  remains per request is one lookup per body (the digest is held on the code identity, so nothing is hashed) and a sort
  of the body list: 0.1-0.3 CPU-s in s-a2 (`frontend.revision -> source_checks.bodies`). Driving it from the change set
  needs a body change set from the frontend, which it does not give when the include numbering moves (piece 13); it is
  left as it is.

Measured (s-a2 -> s-a3): `lowering.kept_units.align` 0.108-0.159 s -> 0.028-0.061 s and `lowering.carry.align`
0.039-0.062 s -> 0.006-0.009 s on rmproc, dmeadd, dmerm and revert; `lowering.align` reports every unit matched by the
cursor (1 gone on removals, 0 on dmeadd). Proofs e21-28 and e21-29: lowering carry verify 0 contribution mismatches,
kept units equal the walk.

### Pieces 11-14: what is left

- Class strings by delta (link, 0.3-0.4 s per structural request; piece 11).
- The answer rebind (`query.rebind`, 0.09-0.15 s): visits 182k of 1.6M held answers per declaration change.
- The table assignment's Type slot order (0.065 s) and the current images (0.05 s) in the link.
- Frontend bodies after an include-order change (`frontend bodies: 0 of 133387 reused`, piece 13).
- The source checks' per-body lookup and sort (0.1-0.3 CPU-s, piece 14).
- Timing with medians: every session of this lane ran with other lanes' builds or compiles on the machine, so the
  numbers above are single sessions (s-a2 against s-a3, the last one quiet enough to compare).

### Piece 8: kept units across a file added to or removed from the include order

A file added to or removed from the include order shifts the include numbering (encounter ordinal, include occurrence and
chain) of every later file, and `UnitCert::check` called those units dirty ("source": 68,391 units completed again on
dmeadd and dmerm). A unit whose source location names the same place (`same_place`: path, semantic path, line, span,
macro expansions; the span's offsets, not its file id, which is include numbering too) and whose setting origins do too
only moved: it is rebased like a unit whose expanded span moved (`rebase_origin` replaces the origin, which holds the
location). A place that differs reports which part (`source path`, `source line`, `source span`, `source macro
expansions`). `DMB_LOWERING_VERIFY=1` compares the rebased kept units with the walk.

Verified (e21-13, warm dmeadd dmerm revert, every verify mode): dmeadd 75,300 moved and rebased, 5 dirty (the added
body, 1 changed code, 3 "moved, not rebased"); dmerm and revert 75,300-75,301 moved and rebased, 3 dirty; kept units
verify 127,638-127,639 positions compared, 0 differ; images equivalent after revert (dmb-equiv only
`order.var_name_strings`). Before (e21-12): 75,296-75,298 dirty by "source", 52,345 positions compared. The first
attempt compared the whole span and kept nothing (the span holds the file id); the reason split above found it.

Medians of 3 interleaved sessions (n-c1..3 piece 7a, p-c1..3 with piece 8; CPU-s): dmeadd 27.5 to 25.7, dmerm 27.1 to
25.1, warm 109.5 / 108.7. (revert 11.1 / 1.6 depends on whether the warm session record is still on disk, not on the
piece.) What dmeadd and dmerm still cost is the full compose (an added or removed procedure chain declines the class set:
about 4 CPU-s, the compose-on-removals item, done in piece 10) and the link (3.3-3.9 CPU-s).


### Piece 15: init products placed by line delta, local warnings by delta (lane 21, 2026-12-10)

A body edit kept the declaration text but moved lines, and two stages ran in full anyway:

- Init (`stage_reuse.rs`): the products are keyed by `declaration_text(frontend)` and carry their `Positions` (revision,
  digest, files, path index). On reuse, `place()` compares the positions with the frontend's. `Placed::Same` reuses them
  as they are; `Placed::Moved` moves each unit, warning and default seed by the line map (head, tail, shift) of the files
  the delta names. Log line: `native init positions: delta a -> b names n files; moved u units, w warnings, s default
  seeds`. `DMB_INIT_VERIFY=1` runs the stage in full and compares (`native init positions verify: ... equal` or
  `MISMATCH`).
- Local warnings (`local_warnings.rs`): the last capture keeps the revision, the roster, the warnings by file and their
  rank. `by_delta` visits only the bodies of the files the delta names and keeps the rest. `DMB_SOURCE_CHECKS_VERIFY=1`
  compares it with the full capture (`native local warnings verify: by delta N warnings, in full M, equal`).
- New bench shape `grow#k`: p1 holds k `var/gj` lines and returns 10k+4, so every request moves the lines after it.

Verified (e22-1, warm newtype addvar rmvar grow#1 grow#2 edit#1 edit#2, every verify mode, general path): init 4
requests moved and equal to the stage run in full (10,288 units); local warnings by delta equal on every request; 0
MISMATCH lines; dmb-equiv against cold EQUIVALENT (`--ignore-order`; with the order kept only `order.var_name_strings`,
as in piece 8).

Patch path against general path (p22-p / p22-g, one session each, test dme, no verify, other lanes' builds on the machine:
single sessions, not medians; wall s / CPU-s):

| shape | patch | general |
|---|---|---|
| warm (cold fill) | 77.1 / 120.8 | 73.0 / 118.1 |
| newtype | 12.4 / 17.9 | 13.7 / 15.3 |
| addvar | 10.3 / 15.4 | 11.6 / 13.2 |
| rmvar | 13.4 / 17.5 | 11.1 / 14.0 |
| body | 4.7 / 4.0 | 6.5 / 4.8 |
| edit#1-5 (range) | 3.4-4.3 / 3.9-4.9 | 4.6-7.5 / 5.0-5.8 |
| grow#1-3 | 4.3-8.5 / 4.6-8.2 | 4.4-4.7 / 5.0-5.5 |

On grow the gap was 5.6 against 7.9 CPU-s at 21z and is now 4.6-5.0 against 5.0-5.5. On a plain body edit the general path still
costs about 1 CPU-s more (5.0-5.8 against 3.9-4.9), so the patch path stays. Its removal condition is unchanged: the general path is not slower on body
edits. Where the general path's extra CPU goes on edit#1-5 (stages.py, CPU-s): link 0.5-0.7, init 0.2, compose
0.2-0.3, lowering and encode 0.2; startup is 0.5-0.8 on both paths and the frontend and inputs are equal. The link is the
next target: a body edit changes one procedure image, and the link still pays its per-request floor (class strings,
table slot order, current images: "Pieces 11-14: what is left").

### Piece 16: the link's per-request floor on a body edit (lane 21, 2026-12-10)

What a body edit still paid in the link and around it, and what was cut:

- Initializer link sources (`symbolic.rs`, `link_sources.rs`): the session's held `InitializerLinkSource` is taken
  again when it was built from the same frozen contribution (`Arc::ptr_eq`), key, owner, coverage
  (`CoverageContent`), local names and debug paths; no content bytes are built for it. Detail timer
  `link.initializers.freeze`.
- Class strings (`string_demands.rs`): the class string contributors hang off the shared lists
  (`ClassStringLists::link_contributors`), so a request that reuses the lists reuses all 53k contributors without
  visiting a class. Detail line `link.class_strings: ... (kept with the lists)`.
- Encodings: every lowered initializer owns an `InitializerEncoding` (`initializer_lowering.rs`; the assembly store's
  when it keeps the unit, else its own), and every map unit too (`map_artifacts.rs`). A map unit with modified
  instances is reissued per request through its recipes; it keeps its last issue (`RetainedUnit::reissued`) and takes
  that code and encoding again while the reissued captures are the same (`same_captures`). An unchanged initializer's
  frozen contribution is therefore the same object, and its link contributor stays clean.
- Current images (`current_images.rs`): issued in chunks of 512 per worker claim; the detail line counts bound images
  per kind: `link.images same= carried= bound= (units, helpers, initializers: global, class, map, modified)`.
- Source strings (`string_registration.rs`): the initializer scan map is carried whole while it holds at most twice the
  texts the last request read (+4096); past that it is rebuilt from the texts read.
- Compose admit (`composition/delta.rs`): the static rows map is built only when the delta has invalid keys.

Still bound on every body edit: 996 map initializers of the test dme (`map 996`) although their contributors are clean;
about 0.01 s, left open.

Verified (e23b-t, test dme, every verify mode, general path, warm newtype addvar rmvar body addstr dropstr header edit#1
edit#2 grow#1 grow#2 objaddvar#1 objrmvar#1 rmproc reparent): 0 MISMATCH lines; dmb-equiv against a cold compile
after reparent EQUIVALENT with `--ignore-order`; with the order kept one difference, `order.var_name_strings` (`v3`,
decision 6). Production dme (e23b-p, warm newtype addvar rmvar edit#1 grow#1 addstr, every verify mode): 0 MISMATCH lines,
EQUIVALENT after addstr with `--ignore-order`, with the order kept only `order.var_name_strings`. `cargo test -p dmbc
--lib`: 1172 passed, 0 failed. Two tests changed: the map memo test now expects an equal
reissue to take the last issue's code (`map_memo_output_tests.rs`), and the watcher re-arm test counts its own root's reader
threads (`live_watchers_of`; the process-wide count raced with the daemon tests arming roots of their own and failed two
full runs of three).

Patch path against general path (p23b-p / p23b-g, one session each, test dme, no verify, 4 workers, affinity 0xF, below
normal, other lanes' cargo builds on the machine; wall s / CPU-s):

| shape | patch | general |
|---|---|---|
| warm (cold fill) | 102.1 / 176.4 | 76.1 / 115.7 |
| newtype | 42.3 / 29.3 | 11.8 / 15.4 |
| addvar | 10.2 / 15.2 | 11.7 / 13.7 |
| rmvar | 11.1 / 15.6 | 10.4 / 13.8 |
| body | 4.7 / 4.2 | 3.7 / 4.5 |
| addstr | 9.3 / 8.8 | 4.8 / 4.4 |
| dropstr | 6.6 / 5.0 | 4.3 / 4.8 |
| edit#1-5 median (range) | 4.6 (4.1-5.5) / 3.8 (3.7-3.9) | 3.8 (3.1-3.9) / 4.2 (4.1-5.3) |
| grow#1-3 median (range) | 7.9 (5.7-8.1) / 5.6 (5.3-7.2) | 4.0 (3.7-4.2) / 4.3 (4.2-5.0) |

General-path stages on edit#1-5 (median wall / CPU-s): link 0.25 / 0.5 (0.53 CPU-s at p22), init 0.12 / 0.2, compose
0.19 / 0.2, encode 0.10 / 0.1, publish 0.81 / 0.3. The general path is now faster in wall time on every body shape
(edit by 0.8 s, grow by 3.9 s, addstr by 4.5 s) and on a cold fill (the patch path pays the patch base and its spill);
it spends about 0.4 CPU-s more on a plain body edit, in parallel stages. Decision: in a live session the general path
is not slower. Before the patch path goes (piece 17), the two cases it also serves are measured: a new daemon whose
first request is a body edit (the patch path restores the variant's stored base, `variant_spill`) and a one-shot compile.

### Piece 17 (held): the restart and one-shot cases, and the fresh-session plan (lane 21, 2026-12-10)

Measured before deleting the patch path (r23p / r23g, test dme, same 23b compiler, 4 workers, affinity 0xF, below normal;
a session fills the disk stores, is retired, and a new daemon's first request is a body edit; then two one-shot body
edits, `--no-daemon`, disk stores on):

| case | patch path | general path |
|---|---|---|
| new daemon, first body edit (daemon wall) | 22.9 s | 71.5 s |
| one-shot body edit (process wall) | 36.1 s, 28.6 s | 56.7 s, 61.0 s |

The general path rebuilds the session from the disk memos: init 9.1 s, lowering 10.1 s (27.5 CPU-s, every unit admitted
from its disk record), link 11.1 s (every contributor added: `link.session.refs` 5.9 s, numbering 2.7 s, serial),
compose and encode 6.9 s, and publishing the lowering carry 11.9 s. The patch path restores the stored base and skips all
of those. So the patch path stays until a fresh session is fast on the general path (coordinator ruling, 2026-12-10): a
fresh session is a live session whose state came from disk, through the one path. The deletion is written and parked
(branch `tools/dmb-patch-deletion`).

Var-name order (decision 6) on the patch path: the patch path's session over the same shapes (o23p: warm newtype addvar
rmvar body addstr dropstr header edit#1 grow#1 objaddvar#1 objrmvar#1 rmproc reparent) is equivalent with order ignored;
var-name order differs, `order.var_name_strings` `v3`, as on the general path. Both paths differ, so deleting the patch
path makes nothing worse there.

Fresh-session steps, in the order they depend on each other: (5) the carry's publication, (3+2) lowering and the link
restored together (a restored link session takes a clean contributor's image from the stored image's procedure code, so
its unit is not decoded), (1) compose from the stored image (its delta finds unchanged rows by image identity, so it needs
(2) first), (4) init stage products, (6) one-shot compiles through the same restore. Each restored piece is keyed by
content digests in a versioned format, and a mismatch rebuilds that piece.

#### Step 5: publishing the carry of a fresh session

Publishing a request's lowering carry enters every admitted record's reads in the answer table and the reader index
(`install_carry`). A fresh session admits all 133,805 units from disk, so it notes all of them: 11.9 s on one thread.
The records are now noted on the build's workers in chunks (`publish_successful_on`), and the leaf proofs they create
(`LeafProofs`, daemon-wide) are sharded by address with each read list hashed outside the lock (one lock held while
hashing made 4 workers no faster: 9.5 s). Worker time is now 5.1 s in the answer table and 8.3 s in the reader index
(`detail lowering.carry.note_split`).

New daemon, first body edit (test dme, 4 workers, affinity 0xF, below normal; daemon wall / CPU-s; stage wall/CPU):

| | before (r23g) | step 5 (q24b) |
|---|---|---|
| total | 71.5 / 103.9 | 52.8 / 98.3 |
| carry publication | 11.9 | 3.4 |
| init | 9.1 / 16.8 | 6.8 / 14.3 |
| lowering | 10.1 / 27.5 | 10.2 / 27.3 |
| link | 11.1 / 11.1 | 9.3 / 10.4 |
| compose + encode | 7.5 / 5.7 | 5.3 / 5.5 |

Peak private memory 9.30 GB (9.19 GB before). A live session's body edit (edit#3 after it) is unchanged within noise
(6.3 s; 4.8 and 10.1 s on earlier runs; it notes one record).

#### Steps 3 and 2, first part: certified records and a parallel first link

Two costs of a fresh session went first, without new stored state.

The dependency index (`dep_index.rs`) lets a new session take a stored lowering record without replaying the reads its
answer world fixes. It certified none of 133,805 records on a restart: a live session carries its units without a replay,
so only the session's first request and its relowered units were noted, and the first edit after it moved the answer world
(`native answer world`). Each lowering record now holds its stored form's id (`Record::disk_id`: from
`encode_with_id` when written, from the payload when admitted from disk, kept by a rebind with the same reads), and
publication notes the whole carry under the request's world once per world (`note_carry_in_index`; no hashing, about 30 ms).
A restart then certified 129,685 of 129,685 offered records: `lowering.disk_reads_check` 9.6 to 4.9 CPU-s,
`query.answer.resolve` 3.7 to 0.8 CPU-s. The rest of the disk lookup remains (rebind 9.6, decode 4.0 CPU-s).

A session holding no rows (a rebuild, or a session's first request) added every contributor's rows on one thread
(`link.session.refs`, 5.1 s for 2.8 million rows). `LinkSession::add_rows_bulk` splits every map's shards between the
request's workers (`SessionInput::workers`); each worker walks all rows and takes the keys in its shards, and what the
serial walk appends in row order (first-added keys, spellings, slots) is merged by row position, with the first error in
row order returned. The tables equal the serial walk's (`rows_added_on_several_threads_number_like_rows_added_in_turn`).
`link.session.refs` 5.1 to 2.5 s.

Measured on a loaded machine (the AOT lane's builds running): new daemon, first body edit 53.5 s daemon wall. These two
changes are worth about 5-8 s on a quiet machine; the general path would then be near 45 s against the patch path's
22.9 s. What remains is building the session from the disk memos.

#### The restore that closes the gap (design, not built yet)

A live session's body edit costs about 1.5 s across init, lowering, link and compose because each of them keeps its
previous output and takes only the changed contributor. A fresh session has none of those outputs, so each stage
rebuilds all of them from the disk memos: every unit decoded and rebound (13.6 CPU-s), every link row added, every
procedure-table row composed. Making a fresh session cheap means giving it those outputs from disk. It keeps one path:
the stages run their live-session code on restored inputs. The stored form is the variant's stored base
(`variant_spill`), extended and versioned, and keyed by the declaration identity and program text it was written for.

1. The link session (`dm_link::LinkSession`). Stored: `indexes`, `refs`, `content`, `spellings`, `symbol_uses`, `slots`,
   `slot_targets`, the tables, `params` and `class_order` (about 1.6 million keys), plus each contributor's id, row digest
   and stored rows. A restored contributor is a `StoredSource` whose `same_as` compares row digests. A current unit's
   source states its digest only when it can say so without its artifact: the digest of its stored record (`disk_id`)
   together with the ABI layout and debug paths `UnitLinkSource::same_as` compares. Equal digests make the contributor
   clean, with no row walk. A differing digest diffs against the stored rows (`RowSet` from the stored source), as a live
   session does.
2. Lowering. A unit whose stored record the dependency index certifies, and whose contributor the restored link session
   holds clean, is admitted by its record, without `rebind_with_backing`. Its artifact stays undecoded. The link and
   compose take its image from the stored image's procedure code (`PatchImage::proc_code`), so the image is a carried
   image. A stage that needs the artifact (a dirty unit, a verify mode) decodes it then.
3. Compose (`delta::ComposeState`). Stored: the bindings, the helper and initializer slots, the field records, recipes,
   headers and the final-instruction certificates. `RetainedImages` is rebuilt from the restored carried images, so
   `same_image` holds for every clean row, and the delta edits only the changed rows of the stored image.
4. Init stage products, which carry `Positions`, placed by line delta as a live session places them (piece 15).
5. One-shot compiles restore the same way at their start.
Each stored part is checked against what it describes before use: the declaration identity, the program text key and the
format version, plus per-part digests (the link session's binding digest against the stored image's tables). A mismatch
rebuilds that part. Every verify mode runs unchanged on a restored session: it compares the restored stage outputs with
a rebuild. The size on disk (the patch base is 0.35 GB on the test dme; the link session adds an estimated 0.1-0.2 GB)
and the restore's peak memory are to be reported with each step.

Additions from the coordinator, 2026-12-10:
- Before coding the stored link session, estimate its size on disk and its read and deserialise time for about 1.6
  million keys, and report both with the first measurement. A restore that takes 5 s or more to read defeats the
  purpose, so prefer a flat, position-indexed layout read in bulk (or memory-mapped) over decoding key by key.
- The write at publication runs off the request path. Measure a hot body edit before and after.
- The inventory of stages that walk every unit's artifact comes first and goes here.

Inventory, first pass (code reading; to be completed). These read every `FrozenBatch::units` entry's lowered artifact:
- `cold/prepared/image.rs` (376, 421): the current images of every unit, helper and initializer.
- `cold.rs` (517-524 contributions, 1052 `verify_kept_units`).
- `composition/delta.rs`: `ComposeState` identities (86); `RetainedImages::of` (122); the unchanged-row walk (830, 914,
  987); emitting a row (1900).
- `composition/helper_metadata.rs` (28, 113); `composition/metadata_roster.rs` (44, 97); `composition/owned.rs` (117);
  `composition/procedure_plan.rs` (175, 482); `composition.rs` (389, 874, 949).
Most of these need only the identity, the frame names or the image words. A unit admitted from its record needs those
three without its code: the identity and frame from the record's stored executable header, the image from the stored
image.

Inventory, completed (lane 21 successor, 2026-12-10; code reading plus the stage detail of q24d-2 `edit#2`, a new
daemon's first body edit, test dme, 4 workers, affinity 0xF, below normal, loaded machine: 54.2 s wall). What the first
edit spends after the front end, and what each part reads of every unit:

| part | wall s | what it walks | needs of a clean unit |
|---|---|---|---|
| startup (`startup.*` marks) | 1.9 | members, keys, procedures of the startup plan (`startup.procs_collected` 1.0 s) | class model only, no unit artifact |
| ABI (`abi.waves`) | 3.1 (9.3 CPU) | every owner's ABI rows; the dependency index certifies the stored ones (`abi[certified=..]`) | stored ABI rows (piece 12 keeps them by unit identity in a live session only) |
| init | 9.0 | `init.class_projection` 4.2 (`projection.retention_finish` 3.6), `init.classify.*` 2.5, `init.local_warnings` 0.7, allocation 0.7 | class model and initializer recipes; no procedure artifact |
| lowering | 9.8 | `lowering.admission_loop_and_aggregate`: every unit's disk record rebound and decoded (`rebind_with_backing`); `require_production_abi` and `identity_index` read every unit's ABI and identity | identity, ABI layout, frame header: all in the record's header |
| carry publication | 3.6 | `lowering.carry.note_reads` over every admitted record (step 5 made it parallel) | the record's reads, already on disk |
| link | 7.4 | `link.session.refs` 2.5 (every contributor's rows added), `numbering` 2.4, `rows` 0.8 (`UnitLinkSource::rows` reads every artifact's inventory, frame names and helper names), `link.current_images` 0.4 (`cold/prepared/image.rs` 376, 421), `class_strings` 0.5 | the stored link session's rows and counts; no artifact when the contributor is clean |
| compose + encode | 5.6 | `compose.members_headers` 1.5, `emit_procedures` 1.3, `bind_assignments` 0.7, `patch_link_and_references` 0.6, encode 0.5; `delta.rs` 86/122/830/914 (identities and image words of every unit), `procedure_plan.rs` 175 | identity and image words: the stored image's procedure code |
| final | 3.9 | publication of the memo batch (`memo.publish.symbolic` 3.6 s, every admitted record re-staged) | nothing: a record that came from disk need not be published again |

Also every-unit walks that do not read an artifact's code: `lowering.rs` 703 and `lowering/completion.rs` 40
(`identity_index`, identities only), `query_db.rs` 1202 (unit ids), `map_artifacts.rs` 135 (planned units, maps only),
`stage_reuse.rs` 275 (placed against full, a verify path), `retained_output_wire.rs` 161 (the patch base's own units,
deleted with the patch path). `heap_census*` is diagnostics. No other stage decodes every unit: the "required" stage
(0.3 s) reads the class inventory only, startup statics read the class model, and initializer recipes are the init
stage's own store (`init.projection.*`), which is the init products step (4).

The front end (6.1 s from `frontend.plan_done` to `frontend`, `tree.restore` 1.0 s) and the inputs (2.5 s) are paid by
the patch path as well, so they are not in the gap. The patch path's 22.9 s is admission, inputs, front end (about 9.3 s
together), the base restore (1.8-2.8 s for 124-128 MB on the test dme, measured in its own logs) and the patch. The
general path must bring startup through final (now about 44 s) to about 13 s.

Stored link session, estimated before coding (the coordinator's condition). The patch base already stores the link
assignment (`LinkParts::indexes`, every key with its index): its link frame is 63-64 MB, and the whole 246-253 MB base
reads in 1.8-2.8 s through `dm_wire` frames. A link session needs, per key, also its reference count and a content digest,
plus spellings with counts, symbol uses, slots with counts, slot targets, params, the class order and one record per
contributor. Flat, position-indexed layout (one key column, then parallel fixed-width columns):
- keys: 1.6 M x 18 B (tag plus the widest fixed variant, `Key::MapInstance`'s u128 and u32) = 29 MB; index, refs: 1.6 M x
  4 B each = 13 MB; content digest (xxh3-64 of the content's canonical bytes): 1.6 M x 8 B = 13 MB.
- spellings: the symbol id, count and byte range into one string blob (the blob is the strings the base already stores,
  shared, not stored twice): about 0.3 M x 12 B = 4 MB; symbol uses 0.3 M x 8 B = 2.4 MB; slots and slot targets under
  1 MB.
- contributors: about 134 k units, their initializers and the base sections, each with its id (18 B), source digest
  (16 B) and the stored record id it was built from (16 B): about 0.2 M x 50 B = 10 MB.
- content itself is not stored: a clean key's content is the stored image's (procedure code) or the base's (strings), and
  a dirty contributor compares the content it adds by digest.
Total about 75 MB on the test dme (on top of the 0.25-0.35 GB patch base, which the restore replaces when the patch path
goes). Read: one sequential read of 75 MB (0.05-0.1 s warm, under 0.4 s from disk) and the maps built per shard on the
request's workers (1.6 M inserts into each of three maps: about 0.3 s on 4 workers). Estimated restore about 0.5 s, well
under the 5 s that would defeat it. The per-contributor rows are not stored: a dirty contributor's old rows are its
stored lowering record's (by `disk_id`, decoded on demand); a record no longer on disk declines that restore to a rebuild.

Stored link session, first part (dm-link, f63c9548e88, built with the next cargo batch): `LinkSession::to_parts` and
`from_parts` (`session_store.rs`), the flat parts above with content as canonical bytes (stored whole after all: content
equality is canonical, so a restored key compares with a current contributor's content exactly as a live key does, and
every consumer that reads content gets bytes), contributors as row positions plus `ContributorSource::stored_digest`.
A restored contributor is a `StoredSource` (`row_slices`, so a dirty one is diffed past its equal ends); `apply` compares
a current source with a stored one by digest (`same_source`). `from_parts` checks every position, blob length, spelling
and that the rows' counts equal the stored counts. Tests: `a_session_read_back_from_its_parts_numbers_like_the_session_
never_stored` (random worlds, the session stored and read back every fifth request, tables equal to the never-stored
session's; with digests some contributors are clean, without them none) and `parts_that_disagree_with_their_rows_are_
refused`.

The dmbc wiring, in order (not written yet):
1. `UnitLinkSource::stored_digest`: xxh3-128 of the record's `disk_id` (threaded from the lowering record to the
   contribution: a record's id names its key and every read with its answer, so the artifact is determined by it), the
   owner and name symbols, `declared`, the ABI's canonical bytes (`procedure_canonical::encode`), and the debug paths of
   the unit and of each helper. `None` when the unit has no `disk_id` (lowered and not written): that contributor is diffed.
   The base sections state no digest at first (their rows are diffed against the stored rows, the cost a live session's
   base diff has); measure, then give them digests of the inputs they are built from if they show in the table.
2. A store file beside the variant spill (`variant_spill::directory`), keyed by the variant key: a header (format
   version, variant, compiler identity, written time), the parts through one `dm_wire` frame, then the two byte blobs raw
   (a `Vec<u8>` through serde costs a varint per byte). Written where the patch base is written today
   (`spill_patch_base_after_whole_compile`, `spill_patch_bases` at exit and idle tiers), on the spill thread, from a
   `LinkSession` clone (shard handles only): off the request path. Bounded by the spill directory's budget and age.
3. Read when a host creates its `RetainedBindings` (`runner_host.rs` 633-640) and the disk tier is on:
   `RetainedBindings::restored(session)` puts the session in the slot and its bindings in `current`, so the first
   request applies a delta (`LinkPath::Delta`) and a full build (verify mode, decline) numbers against the restored
   bindings. Any parts are a sound previous state for any request (the delta accounts for every contributor), so no
   identity check gates the session itself; the identity only says whether it is worth reading.
4. Measure: new daemon's first body edit, stage table before and after (cap stated), the file's size, read time and the
   peak; a hot body edit before and after (the write is off the request path). `DMB_LINK_VERIFY=1` on the restored session
   (it compares with the full build against the restored bindings) and the proofs, test and production.

#### Handover (lane 21, 2026-12-10, context limit)

Branches:
- `tools/dmb-incremental-21` (worktree `E:/projects/dq-wt/pool-c1`, pushed). Landed through bcb665f18e3e (step 5).
  Held, not landed:
  - dbf91a4e704: dependency-index ids on lowering records, carry noted per world, parallel first link rows.
  - 0ab3eb6fcad: this design.
  - The handover commit itself.
- `tools/dmb-patch-deletion` (pushed): 92d3bd2c955, the patch path deletion, written, not compiled, parked until the
  fresh-session targets are met.

Flaky test that blocks landing dbf91a4e704 (ruling b):
`daemon::service::tests::six_session_contract::declaration_switch::a_new_process_patches_another_declaration_sets_stored_base`
failed 2 times in about 20 runs under machine load (its "compiled whole" assertion, line 171). Loop it with logs:
`for i in $(seq 1 30); do cargo test -p dmbc --lib -- declaration_switch --nocapture > run.txt 2>&1 || break; done`
(through `tools/machine_slots.sh run cargo`, `CARGO_TARGET_DIR` from `tools/cargo_target_dir.sh dmb`). Run the same loop on
master without the batch to tell whose it is; if it is pre-existing, fix it as its own commit anyway (the coordinator
suspects an mtime tie or a stored base not found in the restore path).

Rulings in force:
- The patch path is deleted only once a new daemon's first body edit is at or under 23.9 s, and a one-shot body edit at
  or under 29-36 s, on the general path (test dme; report production too). Then land the parked deletion with both
  numbers.
- Every report says "equivalent with order ignored; var-name order differs" until piece 7e fixes `var_name_strings`
  numbering. No order exemption, and no change to dmb-equiv.
- Each restore step lands on its own, with the first-edit-on-a-new-daemon stage table before and after (cap stated), on
  production at least after the link and lowering steps. Restored parts are validated by digest and versioned, and a
  mismatch rebuilds. The verify modes run on restored sessions. Later edits on a restored session show 0 MISMATCH over
  the usual shapes. Report the stored size and the restore's peak memory.
- Cargo: lean use, one batched build at a time; the coordinator may hold cargo for the AOT lane.

Next steps, in order:
1. Loop the flaky test (above), find and fix the cause, then land dbf91a4e704 with its proofs: test and prod proofs are
   done, `e24d` and `e24d-p`, 0 MISMATCH. Also run the full lib tests.
2. Complete the inventory, then estimate the stored link session's size and its read time.
3. Stored link session (flat layout, written off the request path), then lazy unit admission, then compose state, init
   products and one-shot.
4. The parked deletion, then piece 7e (late-bound token ids, `var_name_strings` order).
Tools, all in `data/`:
- `c23build.sh LABEL check|lib|rel|crate:X|test:F`
- `rquick.sh LABEL EXE` (new daemon's first body edit)
- `c23restart.sh` (with one-shot)
- `proof22.sh LABEL EXE test|prod SHAPES`
- `tools/dmb/scripts/incremental_bench/stages.py DIR`

#### Handover (lane 21 successor, 2026-12-10)

State of `tools/dmb-incremental-21` (pool-c1), on top of the handover above (nothing landed by this agent yet):
- b721a01aee4: the flaky `declaration_switch` test, explained (pre-existing: noted open on 2026-12-06 at line 1323). The
  test runs "two processes" in one: the first daemon's request publishes its cache batch on a background flush after
  the reply, flights are per process (`cache_flush`), and the stored predecessor tree is read without waiting for a
  flight (`LazyDisk::snapshot_without_waiting`, `frontend_tree_disk::load_by_identity`). Under machine load the second
  "daemon" started while the first flush ran, found no predecessor tree and compiled whole (the one-shot half already
  joins its flushes, `build_keeping_patch_base`). A real new process never sees another's flight, and a daemon's exit
  joins its flushes (`SpillOnExit`). Fix: the test joins the flushes where the previous process ends
  (`previous_process_ended`, both tests of the file). Not yet run: loop it 30 times with the batch, and once with a
  deliberately held flush to see the failure reproduce.
- 4052a8fc59c, f2243fc50be: the inventory, the size and read estimate, the wiring plan (sections above).
- f63c9548e88, f2243fc50be: dm-link stored parts (`session_store.rs`), `RetainedBindings::restored`, `session_snapshot`.
- c4664fb804a: dmbc `link_session_store.rs` (file format, test), `BuildHost::restore_link_session` (called before
  `procedure_memo`), the write in `spill_patch_bases` (exit and idle tiers), `.link` files under the spill eviction.
  When it is written (coordinator ruling, 2026-12-10, replacing "on drop only": a daemon killed, rebooted or replaced by
  a compiler publish never drops its session cleanly): (a) on drop (exit, retire, idle session release), synchronously;
  (b) after 30 s idle (the housekeeping pass's first idle tier, `EXECUTOR_IDLE`), on a `THREAD_PRIORITY_LOWEST` thread
  from a snapshot (`BuildHost::store_link_session_in_background`). (b) gives up as soon as a request starts
  (`restore_link_session` moves `LinkWriter::requests`; `to_parts_until` checks every 4096 keys and 1024 contributors, and
  the writer checks again before the rename), leaving the previous file: the temp file is renamed over it only when whole,
  and the header's version, counts and blob digests reject anything torn. Neither writes a state this host already
  stored or restored (`LinkWriter::stored`: variant key and session generation). Not after every request: `to_parts`
  canonical-encodes every key's content. To measure with the first build: the write's cost (wall, CPU, MB), and a hot
  edit arriving mid-write (it must not be slower than one with no write). If the write is cheap enough once only the
  changed contributors' rows are rewritten in place, prefer that and record it here.
- 3d1c4be86a4: the idle-time background write (coordinator ruling, above).
- None of these commits is compiled yet (cargo hold). The next cargo batch: `cargo check -p dmbc`, `cargo test -p
  dm-link`, `cargo test -p dmbc --lib -- link_session_store declaration_switch` (the loop), then the full lib tests.

Next, in order:
1. Build the batch above; fix what it finds; loop `declaration_switch` (30 runs) and run the full `cargo test -p dmbc
   --lib`; land b721a01aee4 with dbf91a4e704 (their proofs: e24d, e24d-p). Re-measure dbf91a4e704's `edit#3`: in q24d-2 it
   was a cold rebuild (51.8 s; its log shows `memory admission: admitting ... cold build with 6.3 GB available`, the
   session dropped under the loaded machine's memory pressure, not by the change). q25a (same 24d build, 4 workers,
   affinity 0xF, below normal, heavily loaded machine: the first edit took 202.7 s wall for 112.9 CPU-s) confirms it:
   `edit#3` 11.3 s wall / 5.8 CPU-s, every stage incremental (lowering 0.3, link 2.7 wall / 0.5 CPU).
2. `UnitLinkSource::stored_digest` (plan item 1): thread the record's `disk_id` (`dep_index::record_id`: the full key and
   every read with its answer, so it determines the lowered artifact under one compiler) from the record that produced
   the contribution (`lowering/symbolic_input.rs`, `RecordValue::Executable` at 312, 366, 410, 683) into the contribution
   and its link source. Without it every restored unit is diffed, which is correct but not faster.
3. Measure (plan item 4) and land the stored link session on its own with the stage tables. Then lazy unit admission,
   compose state, init products, one-shot, as in "The restore that closes the gap".

#### Stored link session: digests of current sources (lane 21, third agent, 2026-12-10)

- `UnitLinkSource::stored_digest` (plan item 1): xxh3-128 of the unit's stored record id (`PreparedContribution::record_id`,
  set in `CompletedInput::prepare` from the record just written or the one the unit was admitted from), `declared`, the
  whole ABI (`PreparedAbi::canonical_bytes`, stricter than the layout the rows read: a difference there only diffs), and
  the debug paths of the unit and each helper. A unit lowered and not stored states none and is diffed.
- The other contributors state `dm_link::session::rows_digest` (xxh3-128 of their rows in replay order, content as
  canonical bytes): string lists, classes (about 53 k), the side lists, base sections and initializers. Their rows are
  cheap to read, and a digest avoids the multiset diff a restored session would otherwise run on every one of them. It is
  computed only when compared with a stored source (`same_source`) or when the session is stored.
- Both digests are compared only between processes of one compiler: the stored file is keyed by `variant_spill::key`,
  which carries the compiler policy, so `Hash` of a key is a stable encoding there.
- Review notes on the uncompiled commits (f63c9548e88..3d1c4be86a4): `cargo check -p dmbc` passes on the whole stack
  (c25a). A restored key's content is `EntryContent::Bytes` where the live session held `Symbolic`: equality is canonical,
  and no consumer of the session's content matches on `Symbolic` (only `procedure_artifact/disk.rs`, which encodes
  artifacts, not session content). Clean contributors keep their `StoredSource` in `contributors` while `order` takes the
  current sources, so the next request passes them by position and a later dirty one diffs against its stored rows.

#### Stored link session: first measurements (lane 21, third agent, 2026-12-10)

Test dme, 4 workers, affinity 0xF, below-normal priority, machine shared with other lanes (wall times are noisy;
compare stages). `DMB_INCREMENTAL_OUTPUT=0`. Part 1 (warm, edit#1) then retire; part 2 is a new daemon's first body
edit (edit#2) and a hot one (edit#3).

| stage (s, wall) | before (dbf91a4) | stored session (synchronous restore) |
|---|---|---|
| inputs | 4.28 | 11.06 (includes the 8.00 s restore) |
| frontend | 10.33 | 11.61 |
| abi | 8.06 | 5.52 |
| init | 12.16 | 11.72 |
| lowering | 19.83 | 11.28 |
| link | 11.69 | 2.29 |
| compose | 6.85 | 6.77 |
| total edit#2 | 87.15 | 72.85 |
| edit#3 (hot) | 5.78 | 5.05 |
| peak | 9.28 GB | 9.66 GB |

- Stored at retire: 1,590,721 keys, 198,519 contributors, 377.9 MB, written in 8.20 s (synchronous, at drop). Content is
  stored whole (canonical bytes), which is why the file is five times the 75 MB estimate.
- The restored link is a delta: 194,389 contributors clean, 4,130 dirty (4,127 procs whose units were lowered, not
  admitted, so they state no record id), 1 key content changed, previous bindings kept.
- The 8.00 s restore sat on the request path, in the inputs stage. It now runs on a thread of its own
  (`RetainedBindings::restoring`), joined by the link's first use of the session; the front end, ABI, init and lowering
  run meanwhile. Measured (d83ee89fb77): restore 6.16 s off the path, `link.session.restore_wait` 0.000 s, inputs 2.96-4.66
  s, link 1.74-1.82 s (delta, the same 194,389 clean / 4,130 dirty). New daemon's first body edit: 44.17 s wall (frontend
  7.18, abi 3.89, init 7.66, lowering 7.56, link 1.74, compose 4.17, publish 1.44, final 3.41), peak 9.99 GB. A second
  sample, 62.63 s, lost 8.4 s in `publication.pair_stored` at 0.1 CPU-s (disk contention from other lanes; not seen in any
  other run).
- Idle write: after the first idle tier (30 s), 377.8 MB in 6.70 s on a below-normal thread. A hot body edit arriving 3 s
  into it: the write gave up ("not stored after idle: given up: a request arrived") and the edit took 5.11 s against 6.25
  s for the hot edit before it and 3.86 s after; not delayed. The next idle pass stored the session.
- The `.link` file counts against the variant-spill directory's budget: its first write evicted 0.49 GB of older spill
  files (least recently used first, the directory's existing policy).
- Proof on restored sessions (dmbc at d83ee89fb77, test dme, every verify mode on, 2 workers): a session warmed and
  edited, retired (stores); a new daemon restores and runs `body noop newtype addvar rmvar addstr dropstr header`, retires
  (stores); another new daemon restores and runs `rmproc reparent midtype dmeadd rmtype dmerm revert`. 0 MISMATCH lines,
  link verify 0 mismatches over 1,590,715 keys on the restored delta; after `header` and after `revert` equivalent with
  order ignored; var-name order differs (and, after `header`, the appended `order.proc_table` of decision 6: the two
  procs of the type `newtype` added, numbered at the table's end).
- The production dme stored nothing, twice (retired at once, and after 45 s idle). Its session is always above the
  daemon's soft private limit (5.3 GB), so the idle pass degrades it under pressure: the compiler-artifacts tier
  (`release_idle_compiler_artifacts`) drops `link_bindings` unstored, the background write started just before it was a
  plain thread that the process exit killed mid-write (a below-normal thread on a loaded machine), and the exit's own
  store found no session. A retire right after a request also skips the store when the housekeeping pass holds the host
  (`SpillOnExit` and `release_for_retire` use `try_lock`). Fix: the idle write is a deferred flush
  (`cache_flush::defer`, keyed by the variant-spill directory): the exit and the budget pass wait for it (`wait_all`), no
  request does, and it still gives up when a request arrives. One write at a time (`cache_flush::in_flight`).

#### Handover (lane 21, third agent, 2026-12-10, held by the coordinator)

State: branch `tools/dmb-incremental-21`, head after this section. Not landed yet: the stored link session
(f63c9548e88..3d1c4be86a4, the digests 9c5440a8f06's parents, d83ee89fb77 off-path restore, 32ab3e99947 deferred idle
write). Held at the coordinator's order (native-code work first): no cargo builds, proof runs or dmbc sessions until
released.

Proven so far: `cargo check -p dmbc` on 32ab3e99947; `cargo test -p dm-link` 48/0 and `cargo test -p dmbc --lib`
1173/0 on d83ee89fb77 (not yet rerun on 32ab3e99947); test-dme restored-session proof (all shapes, every verify mode) 0
MISMATCH on d83ee89fb77. Missing before landing: the lib run on 32ab3e99947, a release (or dev-fast) binary of it, and the
production-dme proof (two attempts stored nothing; that is the defect 32ab3e99947 fixes). Two release builds were killed
by the 30-minute shell limit on the loaded machine (17m44s when quiet); the dev-fast build was stopped by the hold. Data
scripts: `data/proof25.sh` (`PART=1|2`, `P1EXTRA=sleep:45`), `data/rq2.sh LABEL EXE 1|2|3`, `data/c25s.sh
check|rel|fast|lib|dml`.

Before/after, new daemon's first body edit, test dme (loaded machine; stages are the comparison):

| | before (dbf91a4) | stored, restore on request path | stored, restore off path (d83ee89fb77) |
|---|---|---|---|
| total wall | 87.15 s | 72.85 s | 44.17 s |
| inputs | 4.28 | 11.06 | 2.96 |
| link | 11.69 | 2.29 | 1.74 |
| lowering | 19.83 | 11.28 | 7.56 |
| restore | - | 8.00 (blocking) | 6.16 (overlapped; wait 0.000) |
| peak | 9.28 GB | 9.66 GB | 9.99 GB |

Target ≤23.9 s is not met: the remaining stages after the front end are init 7.7, lowering 7.6, compose 4.2, abi 3.9,
final 3.4 (plan items d: lazy unit admission, compose state, init products).

#### The stored file is 377.9 MB, not 75 MB: a smaller stored form (design, held)

Finding: 1,590,721 keys and 198,519 contributors store as 377.9 MB (written in 4.8-8.2 s, read in 6.2-8.0 s), five times
the estimate. The estimate counted keys, numbering and contributor digests; the writer also stores every key's content
whole (`SessionParts::content`, the canonical bytes of each `EntryContent`), and procedure bodies are most of it. The
first write also evicted 0.49 GB of other spill files from the shared variant-spill budget. No per-column size is logged;
the first build after the hold should add one line (bytes per column) to the store's message before anything is changed.

What the content is for after a restore: (1) deciding whether a key of a dirty contributor changed (the delta's
`content_changed`); (2) `LinkTables::content`, which the composition reads (all of it while compose state is not restored).
Neither needs the stored bytes:

- A clean contributor is clean because its stored digest equals its current source's (`same_source`): the unit digest
  covers the record id (which determines the lowered artifact), the ABI and debug paths; `rows_digest` covers the other
  sources' rows, content included. Its content is therefore exactly its current source's rows' content, which the request
  holds anyway (for units, `EntryContent::Symbolic` shared with the admitted artifact: an Arc, not a copy). The restored
  session takes each key's content from the clean contributor that owns it, instead of from the file. This also removes the
  restored copy of every body from memory (today `Bytes` beside the request's own `Symbolic`).
- A dirty contributor diffs its old rows against its new ones. Keys and numbering are stored as now; for content the file
  keeps a 64-bit xxh3 of each key's canonical bytes (12.7 MB for 1.59 M keys) so the diff stays exact: a key whose digest
  equals the new content's is unchanged. Exactness is required by the ruling (a restored part is checked against
  digests), and a conservative "every key of a dirty contributor changed" would widen the composition's work on later
  requests.
- Under `DMB_LINK_VERIFY` the adopted content is hashed and checked against the stored per-key digest; a mismatch marks
  that contributor dirty (rebuild of that part), as for any other stored part.

What stays in the file: sorted keys, indexes, refs, the spelling table, slots, tables, orders, fixed keys, class order,
generation, and per contributor its kind, key rows (as positions into the sorted keys) and its 128-bit digest. Estimate
before the per-column line exists: keys about 30 MB, indexes and refs 13 MB, per-key digests 13 MB, tables and orders
about 15 MB, contributors' rows 7 MB, spellings a few MB: 75-85 MB, read in about 1.5 s by the current reader's rate.

Order of work when released: the per-column size line; the content adoption on restore (one place:
`LinkSession::from_parts` takes the request's clean sources' rows; `StoredSource` keeps only digests); the header version
goes to 2 so version-1 files are refused and rebuilt; then the production proof and the landing of the whole stored link
session as one piece, with the deferred-write fix.
