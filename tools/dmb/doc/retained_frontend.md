# Retained frontend revision

Status: design plus staged implementation, lane `tools/dmb-redesign`, started 2026-10-16.
Follows `structural_change_set.md` (change set, stable numbering) and the 2026-10-16 addendum of
`doc/rewrite/native_compiler_issues.md` ("What the 2.5 s target still needs").

## Goal and targets

With a resident daemon on the production tree (`fluffstation.dme`):

| Edit | Target |
|---|---|
| body edit (including string literals), new var or proc on an existing type | at most 2.5 s |
| new type, removed var or proc, `#define` used outside a body | at most 5 s, no full compile |

Also: a persistent filesystem watcher instead of per-request directory sweeps, incremental
publication (write only changed sections), and no memory regression (about 8.3 GB private after
edits today; under 8 GB if possible).

Incremental output only has to be semantically equivalent to a fresh native build (`dmb-equiv
--ignore-debug`), never byte identical (2026-10-14 decision, `structural_change_set.md` addendum).

## Where a request spends its time today

Measured on the production tree, resident daemon, private namespace (`DMB_DAEMON_NAMESPACE`),
machine shared with other lanes (single runs vary by 1.3x). Body edit, seconds from request start:

| Stage (`request_mark` names) | Cost | What it does |
|---|---|---|
| session validation | 0.5-1.1 | latest session record, bulk directory proofs (1,359 listed and 651 fallback directories), input validate |
| input scan | 0.25 | canonicalize about 5,900 source paths, prepared-input hits |
| frontend | 2.1-2.3 | directive planning 0.61, expansion 0.30, source indexing 0.11, declaration parsing 0.71 (ordered merge 0.17), origins 0.19, tree resolution 0.08, body indexing 0.14 |
| source checks, shape | 0.35 | bodies, text, braces, skeleton hash, per-body digests |
| resources and maps | 1.0 | resource demand (lex of the expanded text) 0.31, input validation 0.35, retained order 0.07 |
| patch admission, startup facts | 0.65 | early admission, roster, startup keys, plan, inventory, spellings |
| ABI preparation | 0.9 | scheduler over 87,014 units: collect, qualify, validate, waves, certify |
| lowering, link, splice | 0.1 + 0.1 | one body |
| publication | 0.55-0.85 | pair store write (77 MB), install, resource manifest |
| finalization | 0.2 | declarations, generation, memo publication |

Every stage except the one body being lowered is a whole-program pass whose answer is almost
always "unchanged". Item-level reuse (memo keys, receipts) is already high; the cost left is
visiting every item to find that out. Trimming those passes cannot reach 2.5 s; the passes must
stop being visited.

## Model

One retained revision per daemon slot, edited in place by a **change set** instead of rebuilt and
re-validated:

```
Revision {
  files:       per source file: bytes digest, directive digest, interval table
  plan:        directive plan (intervals, per-interval recorded actions and macro reads)
  regions:     expansion regions with output ranges (prefix-summed, so a length change is O(log n))
  chunks:      declaration chunks keyed by content, with contributions
  tree:        semantic tree, occurrence index, member arena (existing retained semantic state)
  bodies:      body table (expanded span, source position, digest)
  demand:      resource demand per region (literals found in that region's output)
  facts:       startup facts, ABI units, admitted per unit
  watch:       filesystem epoch the revision was validated at
}
ChangeSet { files: set<path>, kinds: Body | Declaration | Directive | Include | Resource | Map | Unknown }
```

A request is: (1) ask the watcher which paths changed since `watch.epoch`; (2) classify them into
a `ChangeSet`; (3) hand each stage the change set. A stage that cannot prove it can edit in place
reports `Unclassified(reason)`, logs `change set: <stage> full (<reason>)` and runs its present
whole-program path, so correctness reduces to "the full path is correct" plus "an in-place edit
equals what the full path would produce".

### The invalidation unit for one changed file

From the frontend map (passes in `dm-tree/src/frontend_pipeline.rs`):

* **Directive planning** is one serial state machine (macro environment, conditional stack,
  include-once set, `FILE_DIR`). An interval's recorded actions depend on its bytes, its incoming
  conditionals and the macros it read. If the changed file's directive lines (the `#...` tokens
  and their order) are the same, every interval of every other file replays to the same actions,
  so the plan is the old plan with that file's intervals re-lexed. If a `#define`, `#undef`,
  `#if`, `#include` or `#pragma` line changed, the invalidation unit is the file plus every later
  interval whose recorded `reads` name a macro whose definition changed (a reverse index
  macro -> reader intervals, kept with the plan).
* **Expansion** is per region: its bytes, the macros it reads, `__FILE__`/`__LINE__` inputs. The
  unit is the file's regions plus the readers of changed macros. Joined-text offsets after the
  edit shift by the length delta; they are kept as (region, offset) pairs bound by prefix sums, so
  nothing downstream stores an absolute offset it cannot rebind.
* **Declaration parsing** chunks are content-addressed and independent of other files; the unit is
  the chunks overlapping the changed regions plus boundary resynchronisation (the grammar scan
  already reuses descriptors).
* **Tree resolution**: for body-only change sets the skeleton is identical, so the retained tree
  is reused as is. Declaration change sets feed the existing splice (`metadata_splice.rs`), whose
  work is bounded by `affected_types()`.
* **Bodies**: a body's key is (owner, name, occurrence); positions are a side table rebound by the
  piecewise line map of `body_patch_lines.rs`.

### Consumers keyed by the change set

| Consumer | Today | With the change set |
|---|---|---|
| resource demand | lex of the whole expanded text (0.31 s) | per-region literal sets; changed regions re-lexed, union maintained |
| resource/map validation | proofs over every recorded folder (0.35 s) | watcher says no resource or map path changed |
| startup facts | rebuilt from all bodies and declarations (0.65 s) | reused when no changed body is `guarded` (static/global declaring) and no declaration changed; changed bodies only re-keyed |
| ABI units | scheduler over 87,014 units (0.9 s) | units of unchanged owners with clean read domains keep their admission; only changed units re-run |
| publication | 77 MB pair write plus install plus 218 MB RSC reuse checks | write the changed byte ranges and the string/list tail (see below) |

### Filesystem watcher

A per-slot watcher (Windows: `ReadDirectoryChangesW` on the project root and every recorded input
directory outside it, through raw FFI like the existing bulk proofs; elsewhere the present sweep)
maintains an epoch counter and a dirty set.

* **Sync cookie.** A request first creates a unique file in the watched root and waits for its
  event; events on one directory handle are ordered, so everything written before the request has
  been delivered when the cookie arrives. This closes the save-then-build race.
* **Overflow and errors** (zero-length completion, `ERROR_NOTIFY_ENUM_DIR`, handle loss, rename of
  a watched directory) mark the root unknown; the next request runs the full sweep and re-arms.
* **What it replaces.** `BulkFileSystemProofs::capture_snapshot` and `InputSnapshot::validate_*`
  re-stat and re-list on every request. With a healthy watcher, validation is: drain events, restat
  only the dirty paths, keep the retained proofs for the rest.
* **Safety net.** Publication admission (`runner_freshness::admit_live`, early admission on a
  worker thread) still restats every captured input live. A watcher that lost an event can at
  worst make that admission refuse and rebuild; it cannot publish a stale build.

### Incremental publication

The pair store is immutable and content addressed, so a patched build cannot edit a stored pair
in place. Two writes of 77 MB per request are the DMB (pair store, then the conventional copy);
the 218 MB RSC is reused when its identity is unchanged. Plan: (1) hard link the store entry to the
conventional path instead of a second copy where the volume allows it; (2) assemble the new DMB
from the retained image by copying unchanged sections (class table, procedure table, variables,
untouched list rows are one contiguous run each) and writing only changed list rows and the string
table tail, using the section offsets the encoder already tracks for `patch_rows`.

### Resource listing changes (coordinator request, 2026-10-16)

The daemon-ns lane saw body patches declined with `non-text input changed: resource folder
listing` because the icon repack rewrites `icons/gen` between compiles. That would disable
patching on nearly every real build, so the resource input of the patch base must stop being a
folder listing:

* **Key by what the compile consumed.** A patch base records, instead of `FolderListing`s, the
  resolved resource references of the build (referenced file -> content digest, from the resource
  catalog / generated icon manifest) plus, per search folder, only the answers lookups received
  (found at path P with digest D, or proven absent). Decline only when a consumed answer changed.
  A listing change that adds, removes or rewrites an unreferenced file (the common repack case)
  leaves every answer intact and does not decline.
* **Repack churn.** `icons/gen` files are rewritten with identical bytes when sources are
  unchanged; the watcher (stage 2) reports the event, the stage 3 check compares digests of the
  referenced files only, so an identical rewrite is a no-op.
* **Changed references** (a referenced file's bytes differ, or a new literal resolves to a new
  file) patch incrementally: the resource tables are append-extended like strings (stage 1), the
  archive identity changes and the RSC is re-published, the DMB code of units that embed the
  resource index is relowered through the existing body patch path.
* Stage 3 is therefore reordered ahead of stage 2: "resource input keyed by consumed answers"
  first (it removes a full-compile cause on every real build), then the watcher.

### Structural edits

Added procs and vars append (landed). Remaining: new types (append the class when fresh
first-encounter order puts it last, else relink class order), removed members (tombstones, dropped
from class lists; compaction when tombstones exceed 5 % of a table), `#define` used outside a
body (re-expand only the reader regions, then the declaration path above).

## Stages and status

Each stage lands as its own commit with: `dmb-equiv --ignore-debug` patched vs fresh native
(strict order where it holds), boot gate under `DM_COMPILER=native DM_COMPILER_STRICT=1`, and no
new dmbc / dm-tree test failures.

| Stage | Content | Status |
|---|---|---|
| 0 | baseline timeline and measurement scripts | done |
| 1 | body edits that change string literals patch (append table strings, units' string footprint split from entry footprint) | done (see results) |
| 2 | resource input of the patch base keyed by consumed answers and referenced-file digests (no decline on icon repack listing churn) | next |
| 3 | watcher and cached directory proofs (landed); per-region resource demand (tried: parallel split lex, correct but no measurable gain, not landed) | partly done |
| 4 | startup facts and ABI units reused for body-only change sets | |
| 5 | frontend revision edited in place for body and declaration change sets | |
| 6 | incremental publication | |
| 7 | new types, removed members, defines used outside bodies | |

Results and timings per stage are appended below as each stage lands.

## Results

Production tree, resident daemon (private namespace), machine shared with other lanes. Seconds,
wall time of the client call.

| Edit | Before this lane | After stage 1 and 2 | Path |
|---|---|---|---|
| unchanged rebuild | 1.6-2.0 | 1.6-2.0 | session hit (not touched) |
| body edit, no string change | 8.2-9.1 | 8.2-9.1 | patch (not touched: stages 3-6 do that) |
| body edit changing a string literal | 22.8-25.1 (full compile) | 6.5-8.4 | patch, string append |
| body edit with line shift and a changed literal | full compile | 6.5-7.2 | patch, string append |
| body edit after a resource listing changed (icon repack) | full compile (reported by daemon-ns lane) | 8.2-10.6 | patch |
| new proc / new var | 9.7-10.8 | unchanged | append patch |
| removed member, new type, `#define` outside a body | 20-30 | unchanged | full compile |

Equivalence: `dmb-equiv --ignore-debug --strict-order` (and with debug lines) of the patched output
against a fresh native one-shot compile (`DMB_BODY_PATCH=0 --no-cache --no-daemon`) is EQUIVALENT
for: a string edit, a string plus body edit with and without a line shift, and a body edit after
an unreferenced file was added to and removed from `icons/gen`. `six_session_contract_tests`
gained `string_literal_edits_patch_and_match_fresh_bytes`; all 17 six-session tests pass, and
`cargo test -p dmbc --lib` has the same 24 failures as master (994 passed).

### Stage 1: string literals

`PatchRecord::footprint` split the old `inventory` part into `inventory` (entry key, slot aliases)
and `strings` (the unit's own literals). A unit whose footprint differs only in `strings` or
`value_strings` no longer declines: its string entries extend the retained `LinkTables` append-only
(`LinkTables::extended`), the changed code rows and the new strings go through `patch_model`
(model edit, list-row reuse encode), the base's unit record is replaced, and old strings stay
unreferenced (counted for compaction by a later stage). `DMB_STRING_PATCH=0` restores the decline.

### Stage 2: resource listing churn

`InputSnapshot::non_text_difference_with(other, listings)`: the folder listings and negative
lookups are compared only when the resource archive identity changed. A listing records every name
in a folder, so an icon repack that adds, removes or rewrites an unreferenced file changed it on
nearly every real build. A listing matters only through what it resolved; resolution results are in
the archive identity, the search context is the search paths alone, and consumed files are still
compared by content.

### Not done

Stages 3-7 of the table above (watcher, per-region resource demand, startup/ABI reuse, in-place
frontend revision, incremental publication, new types and removed members). The body-edit
timeline above (frontend 2.1-2.3 s, resources 1.0 s, startup+ABI 1.5 s, validation 0.5-1.1 s,
publication 0.8 s) is unchanged, so the 2.5 s and 5 s targets are not met. Memory was not
re-measured (no change to retained state beyond one extended link table per string patch).

### Stage 3: watcher (lane `tools/dmb-redesign-2`)

`fs_watch.rs`: the daemon (never a one-shot) watches the project root with `ReadDirectoryChangesW`
(raw FFI, recursive, 4 MB buffer, changes buffer per handle between calls). Each request runs a sync
cookie (`.dmbc/watch-cookie-*`) before session validation; the cache of directory proofs, and of
directory absences (a failed open is cached too), is invalidated by events (the containing
directory, the path, and its subtree for anything but a plain modification) and cleared on overflow,
read failure or a cookie timeout. A proof is cached only if no event arrived while it was captured.
Publication still restats every captured input live. `DMB_WATCH=0` disables it,
`DMB_WATCH_VERIFY=1` recaptures every cached directory and logs mismatches (none seen on the
production tree over six requests, 5,182 verified directories). The sweep also assembles its proof
maps once per distinct parent instead of once per file.

Session validation, idle between edits (marks `session.*`): proof capture 0.6 s to 0.19 s, whole
validation 0.5-1.1 s to 0.28 s. Directory capture itself is 0.02 s; the remaining 0.2 s is building
the 13.7k-file stamp map (`proofs.exact_built`).

Also landed: a body patch no longer declines when no body changed (a comment or spacing inside a
body); the base just advances. Test `comment_inside_a_body_patches_without_relowering...`.

Next-largest costs (body edit, quiet run): frontend 2.1 s, resources and maps 0.9 s, early admission
snapshot merge 0.44 s, publication 0.7 s, ABI scheduler 0.5 s, startup facts 0.4 s.

## Frontend revision: concrete design (lane `tools/dmb-redesign-3`)

Inventory (from reading `dm-preprocess` and `dm-tree`; see also the pass table above). The frontend
already retains content-addressed chunk facts, region expansion records and the semantic state, and
a request still visits everything: planning 0.6 s, expansion 0.3 s, source indexing 0.1 s,
declaration parsing 0.7 s, origins 0.19 s, tree 0.08 s, bodies 0.14 s. State holding absolute
offsets into the joined expanded text: `receipts[].output`, the origin rows (`output_start/end`; the
row index is the `output_line`), `BodyOccurrence.expanded_span`, `issued_body_codes.termination`,
the grammar descriptors. Position independent: chunk contributions (rebound by offset), the tree and
occurrence table when the skeleton is unchanged, `plan` regions (source spans are per file),
`files`. Tokens are not retained (`expand_regions_text`). Identity binding: `ColdFrontend` is a
fresh `Arc` per request and startup facts, body inputs, the callable roster and the source export
mapping are bound to it by pointer (`issuance`, `ptr_eq`), so reuse across requests means
re-issuing against the new instance, not mutating one in place.

Decision: every request still builds a new `ColdFrontend` value; what changes is how its parts are
made. The flag is `DMB_FRONTEND_REVISION`: `0` (today), `verify` (build both, compare, use the full
result), `1` (use the incremental result; fall back to the full build on any unmet precondition).
The default flips to `1` only after `verify` shows no difference over the whole production tree and
the full edit matrix.

Change set: the files whose prepared source differs from the previous frontend's `plan.source_texts`
(`Arc` pointer compare, 5.9k entries). The previous frontend is held by the host (the same `Arc`
the query state already retains).

Steps, each landing alone with `verify` proof:

* **F1, plan and expansion for a directive-free leaf file.** Precondition for every changed file:
  one non-suppressed occurrence, a `.dm` leaf (no child occurrences), one region with one segment and
  no effects, no line starting with `#` (after whitespace) in the old or the new text, no planner or
  expansion diagnostics. Then the new plan is the previous plan with that file's text, line starts,
  region lines and span, and `eof_cursor_line` replaced. The new lines come from the real planner run on
  a one-file synthetic project (so the line splitting is the planner's own); the macro environment
  is the previous segment's. The new expansion is the previous one with the file's region
  re-expanded through the region memo, the joined text spliced, the origin rows after it shifted by
  the byte and line delta (compact records, one copy), receipts rebased. Every provider read the
  full planner would make is still issued so the input capture records the same files.
  Verify compares plan and expansion structurally and by hash with the full pass.
* **F2, declaration parsing.** Reuse of the grammar scan and ordered merge for chunks outside the
  changed range: chunk contributions are position independent, so the merge splices the changed
  chunks into the retained ordered list and rebinds offsets by a prefix sum.
* **F3, origins, body indexing, tree.** Same splice for provenance, `collect_bodies` and tree
  resolution (skeleton unchanged: reuse the tree; changed: the metadata splice).
* **F4, issuance.** Startup facts, ABI units and the callable roster re-issued against the new
  instance for unchanged units instead of recomputed (the structural change set decides which units
  are dirty).
* **F5, directive-bearing files and include structure** (a `#define` edit, an added include).

### F1 results (plan and expansion edited in place)

*Superseded 2026-10-25 (`incremental_core.md`, "Frontend queries, step 3"): the single-file edit path and `DMB_FRONTEND_REVISION` are deleted; the plan is patched from the query database's change log (any changed subtree, directives included) and adopted subtree by subtree, expansion copies the regions the plan copied. What follows is the history.*

Landed behind `DMB_FRONTEND_REVISION` (`0`/unset: off, the default for now; `verify`; `1`).
`dm_preprocess::regions::{plan_regions_edit, expand_regions_edit}` (`regions/edit.rs`), the origin
arena splice (`ExpandedOriginArena::spliced`), the previous revision kept in `RetainedSemanticTree`
(`remember_frontend`), and the hook in `frontend_pipeline.rs`.

Proof: `edit_tests.rs` (edited plan and expansion equal the full ones through a chain of leaf edits
including an emptied file; directive, conditional, manifest and previously-directive edits decline);
`verify` on the production tree for a same-length and a line-shifting edit logged "plan edit equals
the full plan" and "expansion edit equals the full expansion" (the comparison covers every region
header, line, span, every origin row field, receipts and the joined text; the macro environment is
compared deeply for the edited regions only, since comparing every region's bindings took longer
than the build); `DMB_FRONTEND_REVISION=1` output of a patched edit is `dmb-equiv --ignore-debug
--strict-order` EQUIVALENT to a fresh native build. dm-preprocess 148, dm-tree 324 tests pass; the
dmbc lib failures are the same 24 as master.

Timing, body edit in a directive-free leaf file (same machine state, seconds from request start):
`frontend` stage mark 3.0 to 2.4-2.5 (the plan is ready at 1.4-1.5, the clone of the previous plan
and the 5.9k provider touches are about 0.4 of that); client wall 7.2 to 6.1-6.3.

Default flipped to on (2026-10-18, lane `tools/dmb-decl-patch`): `verify` on the production tree over a
body edit, a line-shifting comment, a two-file edit, a new var and a new proc in a leaf file, a revert and
three lane-alternating body edits logged 8 "plan edit equals the full plan" and 8 "expansion edit equals
the full expansion" and no mismatch; edits outside F1's preconditions logged "plan full". The patched
outputs were byte-identical to the full path. `DMB_FRONTEND_REVISION=0` turns it off.

Earlier note: the default stayed off until the other passes (declaration parsing, origins, bodies) take
the same edit and the whole edit matrix has been verified. The previous plan is cloned
(about 200 MB of region lines) because `DirectivePlan` is a plain value; sharing the regions behind
an `Arc` would remove the clone and the touches' only other cost.

## Retained session memory (lane `tools/dmb-session-memory`, 2026-10-17)

Goal: at most 2 GB retained per project session and a much lower compile peak, so three sessions fit in
8 GB. This section is the measurement; the cuts and their effect are appended below as each lands.

### How to measure

* **Live bytes by allocation call site (new).** Build with `--features allocation-sites` (a separate
  `CARGO_TARGET_DIR`), run the daemon with `DMB_ALLOC_SITES_PATH=<file>`. After every request the
  daemon writes `retained.after_request` (process private bytes, mimalloc commit, requested-live bytes) and the top
  400 allocation sites by sampled live bytes (one sample per 2 MiB requested, size-weighted). The counting build
  is slower (a cold production compile took 287 s instead of 130 s) but the retained set is the same.
* **Per-stage owner census (existing).** `DMB_HEAP_CENSUS_PATH` writes one JSON report per pipeline stage
  (`frontend.ready` ... `publication.ready`), `DMB_IDLE_CENSUS_PATH` one per idle-release boundary. Each report
  counts only the owners that stage visits, so it covers 1 to 1.8 GiB where the process holds about 9 GB:
  it does not see the observation/receipt store (below), which is the largest owner.
* `dmbc --daemon-stats`, `E:/fluff-cache/dmb-daemon/lifecycle.log` (shared by all namespaces) for peaks and release tiers.

### Baseline (production `fluffstation.dme`, one native cold compile, 4 workers)

| Quantity | Bytes |
|---|---|
| compile peak (`peak=` in the lifecycle log) | 12.2 GB (13.0 to 13.2 GB for `fluffstation.test.dme`) |
| private after the request and `mi_collect` | 8.97 GB (11.95 GB before the reclaim) |
| requested-live (counting build) | 7.43 GB |
| mimalloc commit | 9.17 GB, so 1.74 GB (19%) is allocator slack (freed pages, thread heaps of finished workers) |
| private right after a `tier=session` release | 3.0 to 3.15 GB, but the daemon's next allocator reclaim (within 30 s) takes it to 1.13 GB with 0.18 GB live (counting build, DMB_ALLOC_SITES_RELEASE) |

Allocator findings (2026-10-17): after a build the daemon already joins idle workers and runs `mi_collect(true)`;
`private` then equals mimalloc's commit (9.07 GB) against 7.40 GB requested-live. The 1.7 GB difference is
size-class rounding and partly used pages pinned by long-lived small allocations, not freed pages, so purging more often
or with a zero purge delay returns nothing (a second forced collect from a fresh thread was also tried: 1.18 GB residual,
no change, reverted). Likewise the "3.1 GB with no session" is the transient between a session release and the next
reclaim; the steady no-session residual is 1.13 GB (0.18 GB live: shared engine, filesystem proofs, source checks). Vec and
hash-table slack in the census owners is 3 to 6 %. Remaining retained memory is data, not waste.

### What the retained set holds (sampled live bytes at idle, 7.28 GB sampled total, top 400 sites = 6.30 GB)

| Area | MB | Main owners (innermost frame) |
|---|---|---|
| observation and artifact store (`dm_session`) | 1,852 | `artifacts::incidence` 569 (scheduling index), `observations::receipt_pool` 389, `artifacts::leased` 387, `ObservedArtifactStore` 362, `observations::receipt` 139 |
| declaration parse, tree, owner metadata (`dm_tree`) | 1,355 | `declaration_parse` 232, `owner_metadata::RetainedMetadata` 181, `adapter::walk` 152, `owner_normalization::receipts` 79, `KeyedDeclarations` 63 |
| preprocessor | 1,093 | `region_memo` 286, `directives` 244, `directive_memo` 154, `expansion` 80, `prepared_source` 59 |
| lowering memo and symbolic code | 602 | `lowering::memo` 119, `symbolic_input` 79, `SymbolicCode` 70 |
| class projection, ABI, startup, other `dmbc` | 494 | `class_projection` 118, `driver_facts::abi_artifacts` 48 |
| initializer policy and classification | 284 | `classification` 184, `modifier_facts` 90 |
| DMB image and composition | 274 | `dmb::writing` 152 |
| unattributed (only std/hashbrown frames in the 5 shown) | 344 | |

The census structures the design names (expanded text 52 MiB, origin arena 40 MiB, source text 65 MiB, directive plan
135 MiB, declaration AST 91 MiB, body arena 99 MiB) are small. The retained cost is dominated by per-unit
observation receipts and per-region memos keyed by 87,000 procedures and 5,900 files, not by one big text.

### Cost of releasing retained state (2026-10-17)

Measured with the counting build (about 2.6x slower patches than the plain build: 14.3 s hot here against 5.4 s plain),
one daemon per row, full uncached compile, idle ladder applied to the idle session
(`DMB_ALLOC_SITES_RELEASE=<tier>`, diagnostic, feature `allocation-sites`), then a body edit:

| Released up to | Private after | Next edit | The edit after that |
|---|---|---|---|
| nothing (hot) | 9.05 GB | patch 14.5 s | patch 14.2 s |
| tier 2 (rich buffers) | 8.52 GB | patch 28.1 s | patch 11.7 s |
| tier 3 (compiler artifacts) | 7.27 GB | full compile 108 s | patch 15.1 s |
| tier 4 (optional images) | 6.91 GB | full compile 80 s | patch 14.4 s |
| tier 5 (compact symbolic) | 5.85 GB | full compile 99 s | patch 13.0 s |
| tier 6 (remaining optional) | 5.50 GB | full compile 74 s | patch 13.5 s |
| tier 7 (whole session, plain build) | about 1.1 GB | full compile 169 s counting | patch 12.8 s |

Findings: the disk memos make a released edit a 74 to 108 s compile (against 120 to 130 s cold), not a few seconds,
because a released session leaves no patch base ("patch declined: no patch base retained"). Every tier from 3 up costs the
next edit a full compile, so shortening the idle release (or the 30-minute MRU shield) would trade a full compile per
returning edit for the memory. The 1.85 GB observation store is part of what tier 3 drops: evicting it means relowering
(45 s in the released run), so it is not a cheap lazy rebuild. Revisit when record hits leave a patch base (lane
`tools/dmb-real-world`): a released edit could then patch from persisted records.

## Daemon lifecycle and the adaptive memory budget (lane `tools/dmb-retain`, 2026-10-17)

Measured on the real stats file (`E:/fluff-cache/dmb-daemon/compile-stats.jsonl`, 352 compiles over one working day, 5 lanes plus a
play server): 40% of compiles took the hit or patch path, session hit rate 9.1%. Causes of the other 60%:

| Cause | Evidence | Fix |
|---|---|---|
| Session key held the engine template **path**, and every worktree has its own `native_template.bin` | `variant-mismatch` (24); two resident sessions of one variant pushed the daemon past the fixed 8 GB hard limit (`evicted:hard-memory-limit`, 44) | key by the template's content hash (`EngineIdentity`) |
| Daemons replaced each other: a client of another image retired the discovery holder, a starting daemon retired the least recently used idle peer (the one with the hot sessions), namespaced test daemons and an unregistered busy daemon (`dmb-build-rw`) used up the cap of 2 | 112 daemon starts for 352 compiles; 133 compiles ran on a daemon with under 300 MB private, i.e. freshly started (`no-session`, 184) | no newcomer-retires-incumbent at all (below) |
| Fixed 8 GB budget against a 10 GB session | after every full compile private was 10 to 11 GB, so every other session was shed while 14 GB of RAM was free | budget follows available physical memory (below) |
| No patch base after a hit-only session | `no-patch-base` (63): cheap (3 to 6 s record hits), not a full compile | unchanged |

### Who owns which daemon

* The endpoint is keyed by the compiler image identity, so a client only ever talks to the daemon of its own version, and starts
  one when none exists. Nobody retires another version's daemon: `retire_discovered`, `enforce_cap` and `DMBC_MAX_DAEMONS`
  on the daemon side are gone.
* A **development build** (any `dmbc` not under `<bin>/v/<id>/` with `<id>` named by `<bin>/current`, so a worktree `target/`, an
  explicit `DMBC_BIN`, a test fixture) sets `DMB_DAEMON_NAMESPACE=dev-<image id prefix>` itself at startup
  (`resident::isolate_development_build`): its daemon, discovery endpoint and sessions are private and it never touches the
  published daemon. An explicit `DMB_DAEMON_NAMESPACE` still wins.
* A daemon leaves for idleness (`DMB_DAEMON_IDLE_EXIT_SECS`, default 1 hour), for memory (below), on `--daemon-retire`, or, as a
  **superseded published version** (`<bin>/current` names another id), once it has had no connection or build for 30 minutes. Which version a checkout runs is chosen by its own compiler sources
  (`<bin>/by-key/<cache key>`, or `<bin>/by-tree/<hash>` for a dirty compiler tree), never by whoever built last; `<bin>/current` is only
  the default for a checkout that has not built, and a publish moves it only forward along history (`<bin>/current.commit`).
* The caller-namespace registry in `tools/build/lib/dmbc_daemons.ts` keeps its count cap for explicit namespaces (bench,
  experiments) but never retires a namespace used in the last 10 minutes.

### Adaptive memory budget

Unless `DMB_DAEMON_SOFT_PRIVATE_BYTES`, `DMB_DAEMON_HARD_PRIVATE_BYTES`, `DMB_DAEMON_MEMORY_BUDGET_GB` or
`DMB_DAEMON_ADAPTIVE=0` is set, pressure follows the machine (`soft_memory.rs`): hard when available physical memory is under the
reserve (`DMB_DAEMON_FREE_RESERVE_GB`, default 8), soft under reserve + 4 GB, emergency (the newest session loses its 30 minute
shield) under half the reserve. A compile is admitted only while available memory covers the growth the last build of that
project and kind (hot or cold) caused (default 2 GB hot, 12 GB cold) on top of the reserve: `Shared::await_memory` releases idle
sessions of other projects least recently used first, then waits for running builds, and with nothing left to release or after 5
minutes admits the build and logs the shortfall (a machine that is too small slows down instead of refusing every build).

## Daemon-wide retained budget and superseded-daemon reaper (lane `tools/dmb-session-memory`, 2026-10-17)

Measured on the live daemon's logs (`E:/fluff-cache/dmb-daemon/compile-stats.jsonl`, `lifecycle.log`, pid 9292, 8 lanes): the shared
compile roots work, two sessions (`fluffstation.dme`, `fluffstation.test.dme`) serve every worktree. 330 compiles went through
them; 137 were hit or patch (4% of compile time) and 193 full (96%). Full-compile causes: new daemon version after a publish 86
(`no-session`), old fixed cap 52, old path keying 22, other eviction 16, cross-tree declaration change in a hot session 17 (mean
88 s, peak 22 GB with two sessions because the old state lives through the rebuild).

* **Budget.** `DMB_DAEMON_MEMORY_BUDGET_GB` (default 16: two sessions, e.g. a root's compile and analysis sessions; measured
  2026-11-30 at 7.8 GB median / 9.8 GB p90 private with one session and 12.7 GB p90 with two; `soft_memory::DEFAULT_RETAINED_BUDGET`)
  is the daemon-wide retained budget on top of the machine-pressure policy, lowered while the adaptive budget is on to what keeps
  the free-memory reserve (12 GB) free (`soft_memory::effective_retained_budget`):
  over it, `Shared::enforce_retained_budget` releases the least recently used idle session whole, after every build and before a
  build is admitted (against its expected growth). The newest session and any building session are never released, so a lone
  session larger than the budget stays resident. Policy: `soft_memory::budget_victim` (tests in `soft_memory.rs`).
* **Superseded daemons.** The 12:40 daemon (version `ebfc6fb0e7c801a8`) was last active 16:43, heartbeating, not busy: its binary
  predates the superseded-version exit and only had the 1 hour idle exit, and a newer daemon never retired older ones. A daemon
  of the current published version now asks every registered, live, not busy peer of another published version in the same `<bin>`
  that has been idle for 2 minutes to retire, through the `<pid>.retire` flag every registry-aware build honors in its heartbeat
  (`resident::retire_superseded_peers`, checked every 30 s; test `current_daemon_asks_only_idle_live_superseded_peers...`).
* Baseline (plain release build, 4 workers, machine busy): cold production compile 159.5 s, peak 9.33 GB, private after 9.03 GB.

### Admission respects the budget (2026-10-17)

With the 20 GB budget landed the daemon still released an idle session at admission ("available 10.0 GB, build needs 10.3 GB above
a 8.0 GB reserve"): the estimate is a full compile's growth, charged even for a build that will patch. Admission now releases an
idle session only for a real shortage (available memory under the reserve, default lowered 8 to 4 GB) or when the daemon would pass
its budget with the build (`soft_memory::admission_may_shed`); the retained budget itself is enforced separately and releases the
least recently used idle session.

### One session per project, one state per variant (2026-10-17)

`SessionKey` is the project directory plus compiler (engine bytes, bootstrap), not a manifest file and not a define set. The
compile root is one per project (`rootKey`: `fluffstation`, `fluffstation.test`, `fluffstation.bench` share it). `BuildHost::engine`
no longer discards everything when only the project path or defines change: `switch_variant` stashes the define-dependent state of
the variant it leaves (procedure memo, semantic tree, ABI, startup, initializers, class projections, link bindings, the retained
generation that is the patch base, resources, maps, symbolic memo) under its configuration and restores it when that variant is
built again; the engine payload, executors, shared procedure code and the directive/expansion/fragment memo are shared. At most 3
variants are stashed, they go first when the session degrades (tier 3), and a query for a variant that is not the active one says so.
This is the interim shape of "the session is the query database and the defines are inputs" (`incremental_core.md`): when the `Db`
lands the stash becomes per-query reddening and the patch base a persisted dependency index.

### Stashed variants go first under pressure; the compiler is published again (2026-10-17)

Measured after the variant stash landed: one session holding production and test is 16 GB private (production 9 GB, the stashed
test variant about 7 GB). Under pressure housekeeping now drops the stashed variants (`tier=stashed-variants` in the lifecycle log)
before it degrades or releases the variant the session serves. A worktree switch is not a variant: every checkout syncs into the
one compile root per project, so the switch is a changed input set of the same session (patch, or a stored-record hit when it
returns to a tree already built), and nothing is discarded for it. Separately, `build.sh dmbc` had stopped publishing: its Juke
target compared source mtimes against `dmb-bin/current`, which every checkout's publish rewrites, so after a cache miss the target
was "up to date" and `current` stayed on an old compiler (23d9d283) while newer dmbc changes landed; the target now decides by the
source content key alone.

## Shared store: one in-memory copy of every immutable value (lane `compiler/shared-store`, 2026-10-25)

Sharing used to exist only on disk (the content-addressed dm-cache, shared by every worktree). In memory each retained session (one per
compile root, and the test variant inside a session) decoded and owned a private copy of everything. The machine already ran one daemon
(`tools/build/lib/dmbc_daemons.ts` has had no per-worktree namespace since `96f987daf0`; only a development build or an explicit
`DMB_DAEMON_NAMESPACE` gets its own), so the duplication was between sessions inside one daemon, not between daemons.

### Measurement

`DMB_MEM_MARKS=1` (stage marks, see "Memory diet" below) also logs, in a daemon, what the shared store holds after every request, next
to the allocation-sites report. Tools: `bench/shared_store_probe.sh` (one private daemon, roots compiled in order, retention policies that never
shed a session, one `retained.after_request` block per request), `bench/alloc_sites_by_owner.py` (owner summary, `--diff A B` for growth),
`bench/shared_store_equiv.sh` (equivalence), `bench/shared_store_bisect.sh` (which owner changed an output). Counting build, production
`fluffstation.dme`, 4 workers, root A and root B two copies of the tree differing by a few comment lines (so what B adds is, to within those
lines, byte-identical to what A already holds), then the test world (`-DCBT -DCIBUILDING -DCITESTING -DDEBUG`) of root A:

| One daemon, requested-live (private), peak, wall | Before (`999733b646`) | After |
|---|---|---|
| root A, production | 7.17 GB (8.97), peak 10.9 GB, 179 s | 7.19 GB (8.93), peak 10.9 GB, 143 s |
| + test variant of root A | +5.02 GB (15.09), peak 17.2 GB, 187 s | +4.82 GB (14.78), peak 16.7 GB, 129 s |
| + root B, production | +4.63 GB (20.59), peak 22.6 GB, 103 s | +2.89 GB (18.11), peak 20.0 GB, 67 s |

The target of at most 1 GB per extra session is not met: a second root now costs 2.9 GB instead of 4.6 GB and the test variant is nearly
unchanged. What B added before, by owner (MB): preprocessor memo records 750 (`region_memo` 471, `directive_memo` 279), artifact stores
(`leased`, `ObservedArtifactStore`, receipts) 580, initializer classification 221, lowering records and artifacts 220, PublicationStore 126,
portable meanings 134, directives 124, link relocations 103. After: the memo records are gone, classification and the lowering records are
claimed, not copied; what B still adds is per-session machinery (below).

### Design as built (`dmbc/src/shared_store.rs`)

One `SharedStore` lives in the daemon (`Shared`); `activate()` makes it the process store at daemon start, and unit tests and one-shot
compiles never activate it, so their owners stay private. It holds:

* **Memo records** (`SharedRecords`, was the per-session `ResidentMemo` store): decoded expansion, directive and fragment records, keyed by
  content, one byte budget for the daemon (the old 8 GB cap). A session's `ResidentMemo` keeps only its own expansion admissions; releasing a
  session clears the records only when it is the last holder.
* **Artifact cores**: the `ObservedArtifactStore` behind each `PublicationStore::shared_current_revision(name)` (class projection owners and
  types, header recipes, initializer classification, modifier facts, fragments, assemblies, startup artifacts, required types, type
  creation order) and the class-projection and lowering-record stores. Each session keeps its own `ObservedArtifactLease` on the core (its
  claim roster); a variant lives while any session's lease claims it, so the last session to release frees it. A shared variant is found
  by exact key and validated against the asking session's own reads and local inputs exactly as a candidate read from disk is, so sharing
  changes memory, never output. `with_limit(bytes)` owners (explicit aggregate budget) stay private.
* **Receipt pools** (`receipt_pool(name)`): classification and ABI intern equal read groups daemon-wide (lowering already did).
* **Per-leaf proof lists** (`query_db::LeafProofs`): the derived (query id, query, answer hash) list of a unit proof is computed once per
  interned read leaf instead of once per unit and session (about 190 MB per session before).
* `DMB_SHARED_STORE=0` keeps everything private, `DMB_SHARED_STORE_PRIVATE=name,name` keeps named owners private (`records`, `pools`,
  `proofs`, core name prefixes), `DMB_MEM_MARKS=1` logs the store.
* **Facts policy**: `ProcedureMemo::facts_policy` is the memo policy without the `DEBUG` byte, used by initializer classification and
  modifier facts (which hold facts, not generated code) so the game and test variants claim the same artifacts. Code-holding caches keep the
  full policy.
* The default pair store moves from the drive root (`E:\.dmbd\pairs`) to `E:\fluff-cache\dmbd\pairs`; the first compile moves an existing one
  (`publish::migrate_store`), and the age sweep still covers the old location.

Rule for sharing an owner: its key must name everything the value depends on (policy, build flags), because a shared core is read by sessions
and variants whose per-variant stores used to keep unequal keys apart. Two owners broke that rule and were caught by the equivalence run, not
by dmb-equiv: the lowered modified-instance initializer code carries DbgFile/DbgLine ops only when `DEBUG` is defined and its binding key did
not say so (the test variant claimed the game variant's op-free code; 93 initializer procs lost their debug ops, bytes differed by 1,488 and
`dmb-equiv` called it EQUIVALENT because it does not compare those ops). `Binding::modified` now carries the flag; fragment and assembly
bindings carry the policy in their key.

### Equivalence

`bench/shared_store_equiv.sh` compiles every (root, flavour) cold in its own daemon with sharing off, then the same list through ONE daemon
with sharing on, interleaved (A game, B game, A test, B test, B game, A game), each phase with its own pair store so no stored record answers
the shared run. Required per output: the reference pair id, byte identity of `.dmb` and `.rsc`, `dmb-equiv --all --ignore-debug`
EQUIVALENT, and the other root's marker proc absent (each root carries `MARKER-A`/`MARKER-B`, read back with `dmb-equiv dump-proc`). Result,
final tree: all six outputs byte-identical to their cold references for both worlds (production and `-DCBT -DCIBUILDING -DCITESTING
-DDEBUG`), no marker leak. In-tree test: `shared_store_tests.rs` (child process with the store active, fresh oracles with sharing off,
alternating edits of two roots); `leases_of_two_sessions_share_one_variant` pins the lease semantics. `cargo test` of dmbc, dm-session,
dm-query and dm-preprocess pass.

### What is left, by size

Per-session owners that still duplicate content-identical data (B's growth after this change, MB): answer table `RequestAnswers` 338 (one
144-byte slot per answered query, about 1.6 million per session), lowering record shells `symbolic_input` 146 plus their stores 178 (each
session rebinds a claimed record with its own local certificate and key), directive plans 127, classification receipts 113, domain version
memo 85, retained image `codec` 75, link relocations 100 (production) to 300 (test), joined text and prepared sources 120. The test variant
cannot share its lowered code with the game variant while `DEBUG` selects whether debug ops are emitted during lowering: the lowering policy
carries the flag, so all 93,000 bodies are recomputed and stored twice. Emitting the ops always and stripping them at link time for builds
without `DEBUG` would make lowering records variant-independent (the strip is a removal of opcode 0x84/0x85 instructions; emission of other
instructions does not depend on them), and is the largest remaining owner for the test variant. Sharing the answer table needs the
bookkeeping (`request`, `born`, `changed`, `base`) split from the content-defined value (`hash`, `positive`, `query`) of a slot.

### Shared store, part 2 (lane `compiler/shared-store-2`, 2026-10-25)

Target of the user: each extra session (a second root, the test variant) at most about 1 GB. Measured with `bench/shared_store_probe.sh`
(requested-live of one private daemon; root A production, then A's test world, then root B production), release build with
`allocation-sites`, fresh output store per request, no spill files of an earlier run (`DMB_VARIANT_SPILL=0` or a new compiler build). One
probe differs from another by about 0.15 GB without any change of code, so only larger moves are real.

| Step | root A | + test variant | + root B |
|---|---|---|---|
| part 1 (above) | 7.19 | +4.82 | +2.89 |
| 1. variant-independent lowering | 7.21 | +4.69 | +3.20 |
| 2. answer values shared, slots compacted (32 B) | 7.13 | +4.07 | +2.75 |
| 2b. rebound records keep predecessor debug anchors and domain receipts | 7.33 | +4.07 | +2.73 |

* **Lowering is variant-independent.** `FrontendDebugProvider` always emits `DbgFile`/`DbgLine`; the lowering record keys use
  `ProcedureMemo::facts_policy` (the policy without the `DEBUG` byte). A source without `DEBUG` drops the two instructions from its final
  words in `LatestImage::wire_image` (`symbolic/debug_strip.rs`: the removed words are compacted out and every branch destination,
  switch case and pick target is shifted; a destination naming a removed instruction names the next kept one). The words are stripped
  after type-path wiring and never cached stripped, and the certificate's `debug` feature is cleared (`BytecodeFeatures::composed_under`),
  so the header flag matches. `LinkTables::strips_debug_ops` (set from `LinkInventory::strip_debug_ops`, restored with the spilled patch
  base, `variant_spill` version 2) carries the choice to every relink, including body patches. Initializer, map and modified-instance
  lowering still decide on `DEBUG` themselves and still key on the full policy.
* **Answer table.** A slot is `{value: Arc<AnswerValue>, base: Option<Arc<AnswerValue>>, request, born, changed, stamp}` (32 B, was 144 B);
  the value (query, answer hash, positive) is interned daemon-wide by query id (`shared_store::answer_values`), the (tree, world) pair is
  an index into the request's stamp list, request numbers are the low 32 bits.
* **Not shared (tried).** Interning each body's origin roster by content (`FrozenDebugOrigins`) removed nothing from the probe and was
  dropped.

What is left per extra session, by owner (MB, root B after part 2): `leased` roster/bookkeeping 160 to 440, the symbolic record rebinding
in `SessionSymbolicMemo::lookup_record` 150 (allocated inline; the profile cannot split it further, inlining hides the callees), preprocessor
directive plan 137 (`DirectivePass::visit`, per source line), initializer classification 119, `ObservedArtifactStore` 82 to 110, ABI
artifacts 81 plus `CapturedProcedurePolicy` 58, `RequestAnswers` 67 to 80, `OutputBase` 145, `dmb::codec` 75, input snapshot reads 69,
prepared source and joined text 120, domain-version memo 56, `RetainedMetadata` 59. None of these is one allocation that can be removed:
each is a per-session index over shared content, so reaching 1 GB needs those indexes themselves to become shared (a design change of the
retained directive plan, the artifact leases and the ABI/initializer receipts), not another interning pass.

Tools: `bench/alloc_sites_diff.py` (growth by call path between two probe blocks; run the probe with the exe in `target/release` so the
frames are symbolised). `bench/shared_store_equiv.sh` now fails on a byte difference (it only noted one before) and takes `BASE_DIR`, the
outputs of an earlier compiler build of root A, as a second oracle.

### Shared store, part 3 (lane `compiler/shared-store-3`, 2026-10-25)

Target of the user unchanged: at most about 1 GB per extra session (second worktree root, test variant). The method of part 2
(per-session indexes over shared content must themselves be shared, a session keeping only what differs) was applied to every owner whose
content is a pure function of shared content; measured with `bench/shared_store_probe.sh` on the allocation-sites release build (requested
live, GB; root A production, then the A test world `-DCBT -DCIBUILDING -DCITESTING -DDEBUG`, then root B production; root B is a copy of
A with a comment line in two files), the oracle of every step being `bench/shared_store_equiv.sh` with `BASE_DIR` set to the outputs of
the build before this lane (byte identical `.dmb` and `.rsc`, pair ids, both worlds, interleaved roots, no marker leak). One probe differs
from another by about 0.05 GB on its own.

| Step | root A | + test variant | + root B | sum |
|---|---|---|---|---|
| part 2 tip (`e14bb82ba4`) | 7.10 | +3.96 | +2.69 | 13.75 |
| 1. lease rosters are one bit per claim | 6.85 | +3.77 | +2.50 | 13.13 |
| 2. prepared sources and modifier locators shared by content | 6.87 | +3.68 | +2.25 | 12.80 |
| 3. segment lines are runs over the prepared source | 6.78 | +3.56 | +2.16 | 12.50 |
| 4. leaf proofs 32 B; procedure word pools | 6.78 | +3.52 | +2.10 | 12.40 |
| 5. (master merged, new tree) owner storage facts and expansion inputs shared | 6.81 | +3.48 | +1.99 | 12.28 |

The target is not met: a second root now costs about 2.0 GB and the test variant about 3.5 GB. Step 5 was measured on a tree that
master had changed (354 files), so its row is not comparable with step 4's; its own effect on root B is about -0.1 GB.

* **Lease rosters (`dm-session/src/artifacts/leased.rs`).** The per-lease `BTreeMap<key, pointer>`, the global claim index
  `BTreeMap<pointer, (hash, count)>` and the deferred claim list are gone. Each `Variant` carries `Holders`, the set of lease slots
  (128 per core, two atomic words) claiming it; a lease's roster is the variants naming its slot, at most one per exact key. A claim of a
  stored variant is `fetch_or` of one bit under the read lock (no deferral, nothing pending); a claim that replaces another variant of
  the same key takes the write lock and frees the replaced variant when no other lease holds it. A lease drop or `retain_*` walks the
  buckets once. Cost per variant: 16 bytes whatever the number of sessions, so a session whose claims equal the base costs one bit per
  claim. The pressure model no longer charges a roster entry per claim (a claim adds no index bytes); three pressure tests that asserted
  claim growth changing the charge now assert it does not.
* **Prepared sources (`prepared_source::shared_prepared`).** Lexical preparation is a pure function of the decoded text, so every
  producer (capture workers, the directive pass fallback, the native input scan, the prepared input store) goes through a weak
  process-wide pool keyed by the text digest and verified by the text: the text, its comment-stripped view and the line tables exist once
  per distinct file. Modifier locators (`shared_locator`) are pooled the same way by their key bytes: each write keeps one key and one
  input allocation across sessions.
* **Segment lines (`dm-preprocess/src/regions/segment_lines.rs`).** An `ExpansionSegment` held a copy of every active logical line (56
  bytes each, 1.7 million lines per plan, held again by every session and variant). It now holds the shared `PreparedSource` and the runs
  of line indexes it took (conditional directives break a run); iteration yields `PreparedLineView`s. `expansion.rs`, `region_memo.rs`
  and the directive plan comparison read views instead of `&RegionLine`.
* **Procedure words (`symbolic/image_pool.rs`, `debug_strip.rs`).** Linked and wired words are interned by content in a daemon-only
  weak pool (`shared_store::active()` gates it; one-shot compiles and unit tests keep private words), which also makes the wire cache of
  a shared artifact, keyed on the identity of its base words, hit across sessions. A shared image stripped of its debug ops for a build
  without `DEBUG` is stripped once (by image address) instead of once per session.
* **Leaf proofs.** A derived entry no longer carries the query it already holds in its leaf: 64 to 32 bytes per read.
* **Owner storage facts and expansion inputs.** `RetainedStorage` keeps the per-owner facts in a lease on a core of
  `SharedNormalizedDeclarations` (the engine-scoped owner dm-tree already shares its normalized rows through); the uniqueness
  certificates stay private because their tokens are issued by the process for one tree. `ExpansionInputs` leases a core that
  `shared_store::activate` creates through `dm_preprocess::regions::share_expansion_inputs()` (`DMB_SHARED_STORE_PRIVATE=expansion`
  keeps it private); every hit is still replayed against the asking plan.

What was looked at and not done, with the growth of root B it would address (MB, step 4 probe):

* **Domain version tokens.** The `versions` list of every rebound lowering record (124, the largest remaining site, in
  `SessionSymbolicMemo::lookup_record`: 64 bytes per read domain), the domain memo (55), `RetainedMetadata` name demand (62) and
  `MetadataDependencies` (59) hold tokens issued by process-wide counters (`NEXT.fetch_update` in `owner_metadata`, `storage_uniqueness`,
  `procedure_static_layout`, `constant_resolution_artifacts`), so two sessions with identical declarations get different tokens and a rebound
  record cannot reuse its predecessor's list. Issuing tokens as a digest of what they certify (as `query_db` answers already are) would
  make them equal across sessions and let all four owners share; it changes the meaning of every certificate and needs its own design.
  A `(domain, token)` list stored as a shared domain list plus a token array would save about 75 percent of the 124 but touches 470 sites.
* **Whole-project vectors of the preprocessor** (plan items and regions 119, joined text 60, origin arena 44, macro environments 39, region
  outputs 54): single allocations per plan, so two plans of nearly equal trees share nothing unless they are chunked per file. The
  joined text is one `Emission` equality away from reuse only for identical trees.
* **Output buffers** (`dmb::codec` 75, word lists 36): the retained encoded output of each session.
* **ABI units hydrated from disk** (109): built from the session's own metadata.

Tools: `bench/shared_store_probe.sh` and `bench/alloc_sites_diff.py` as before. Reading an allocation site: the report names the
innermost frame with a line number; an inlined callee shows as its caller (`lookup_record` held the `versions` conversion), so the line
number, not the function, names the site.

### Shared store, part 4 (lane `compiler/shared-store-5`, 2026-10-26)

Target of the user unchanged: about 1 GB per extra session. Master gained content-digest domain-version tokens (`b584bac20a`) and
content-shared retained output images (`05fbeae28e`); this lane measured their effect and tried to cut the largest remaining owner.
Method of part 3: `bench/shared_store_probe.sh` on the `allocation-sites` release build (requested live, GB; root A production, the A
test world `-DCBT -DCIBUILDING -DCITESTING -DDEBUG`, root B a copy of A with a comment line in two files), 4 workers, fresh output store.
The machine was shared with another lane's test world and cargo build, so wall times are inflated and one probe differs from another
by about 0.05 GB.

| Step | root A | + test variant | + root B | sum |
|---|---|---|---|---|
| master `8e5a8be879` (digest tokens, shared images) | 6.81 | +3.47 | +1.93 | 12.22 |
| content-digest provider issuers (not landed) | 6.83 | +3.45 | +1.90 | 12.18 |

**The two earlier changes took almost nothing off the totals.** Part 3 ended at about 2.0 GB for a second root and 3.5 GB for the test
variant; they are now 1.9 and 3.45. The shared output image only helps two sessions that publish equal outputs (a second worktree at
the same commit); the test variant publishes a different image, and `dmb::codec` is still the largest test-variant owner.

**Tried and not landed: provider issuers as content digests.** The callable and variable engine providers
(`engine_host/engine_providers.rs`) draw their `issuer` from a process-wide counter at every capture, and every catalog,
variable-negative and callable version token is `compose_version(base, issuer)`. Two sessions capturing equal engines therefore hold
unequal tokens even though the tree tokens under them are digests, so a rebound lowering record cannot keep its predecessor's
`versions` list. The lane made the issuer `xxh3(tag, engine identity, payload)` masked to 56 bits (`variable_negative::qualified`
multiplies it by 4 with checked arithmetic; 64 bits made it decline every token and failed two tests). Effect on root B: the rebinding
site `SessionSymbolicMemo::lookup_record` fell from 144 to about 110 MB; the sum did not move. **It made the warm patch rebuild slower:**
three interleaved rounds of three one-line edits to `code/game/world.dm` in root A (`--workers 4`, own daemon per build, allocation-sites
release builds) gave master 8.83 to 10.32 s (mean 9.47) and the digest-issuer build 10.93 to 12.83 s (mean 11.71), 24 percent slower,
far over the 5 percent limit. The outputs were correct (`shared_store_equiv.sh` with `BASE_DIR`: game and test `.dmb`/`.rsc` byte-identical
to the pre-change build, all six interleaved shared-daemon builds byte-identical and `dmb-equiv` EQUIVALENT), so the cost is work, not
a wrong answer: the likely cause is that equal issuers across captures let rebound records and version checks take a slower validating
path where unequal tokens used to fail fast, which was not profiled. The code is not landed; its diff is kept at
`E:/fluff-cache/shared-store-5/issuer-digest.patch` (with the `lowering_policies` refactor and its two tests). Sharing anything built on
those tokens (domain memo, name-demand receipts, `MetadataDependencies`) still needs stable issuers, and first a profile of that patch
rebuild.

**Tried and removed: a daemon-wide pool of `versions` lists.** Interning each rebound record's `(domain, token)` list by content did not
measurably move root B (6.83 / +3.51 / +1.94 with it), and the warm patch rebuild of the pooled build was 10.1 to 12.1 s against
9.3 to 10.4 s, so it did not land.

### What is left, in order, with a design for each

The target is **not met**: a second root costs about 1.9 GB and the test variant about 3.45 GB. Next owners (growth, MB):

| Rank | Owner | Second root | Test variant |
|---|---|---|---|
| 1 | `driver_facts::abi_artifacts` | 97 | |
| 2 | `query_db::RequestAnswers` | 77 | |
| 3 | `initializer_policy::classification` | 75 | |
| 1 (test) | `dmb::codec` output buffers | | 196 |
| 2 (test) | `dm_session::artifacts::leased` | | 174 |
| 3 (test) | `query_db::AnswerValues` | | 133 |

* **`abi_artifacts` (97).** The ABI units are hydrated from the disk cache (`UnitWire::hydrate_current`) into a per-session store keyed
  by the session's own metadata. Design: make a hydrated unit a function of its wire bytes, which are already content addressed in
  `dm-cache`, and intern the decoded unit in a weak daemon pool keyed by the record digest; the session store keeps `Arc`s plus its own
  receipt and certificate. It is per-session today because the unit embeds the session's metadata tokens and local certificate inline
  instead of beside the shared payload; splitting those two out is the change.
* **`RequestAnswers` (77).** Part 2 already moved the content-defined value out; what remains is the 32-byte slot (request, born,
  changed, stamp, two `Arc`s) per answered query, about 1.6 million per session. Design: store runs. Answers of one request that share
  `born` and `changed` are contiguous in query-id order, so a session keeps a sorted `(first id, bookkeeping)` run list and a bit per
  query for presence, about 1 to 2 bytes per answer. It is per-session because the bookkeeping names this session's requests, so it can
  be compacted but not shared.
* **`classification` (75).** Initializer classification receipts are claimed from a shared core but each session rebuilds the per-unit
  receipt group around its own tree tokens. Design: with digest tokens and digest issuers a unit's receipt group is a pure function of
  the unit's reads, so intern it in the existing `receipt_pool("classification")` by content and let the session hold only the unit
  index. It is per-session today because tokens differed between sessions until these changes; the groups are now equal and need to be
  looked up by content instead of rebuilt.
* **`dmb::codec` output buffers (196, test variant).** The test world publishes its own image, so whole-image interning
  (`output_pool`) cannot help. Design: chunk the retained encoded image at stable section boundaries (string table, procedure bodies,
  type tables) and intern each chunk by digest, so the game and test images share the procedure bodies that are equal after debug-op
  stripping. It is per-session because the writer produces one contiguous `Vec<u8>` per output, which only matches another output when
  every byte matches.
* **`leased` (174, test variant).** One bit per claim (part 3) is paid for every variant a lease claims; the test variant claims about as
  many as the game variant over mostly the same variants. Design: let a variant session lease the game session's roster as a base and
  keep only a delta (claims added, claims dropped), so a session whose claims equal the base costs nothing. It is per-session because a
  lease is the claim roster of one session; the delta form is the missing piece.
* **`AnswerValues` (133, test variant).** The interned answer values are keyed by query id; the test variant adds values because its
  answers differ in the debug-dependent domains. Design: intern by `(query, answer hash)` and keep one allocation per distinct answer
  independent of query id, since many ids carry the same positive answer. It is per-session only in that the intern key includes the id.

**What reaching 1 GB would take.** Root B needs about 0.9 GB removed. The three designs above are about 250 MB together; the rest is
the long tail of per-tree indexes (`joined_text` 61, `RetainedMetadata` 64, `MetadataDependencies` 59, `frame_contribution` 54,
`domain_memo`, `region_memo`, the preprocessor's whole-project vectors), each a cache of a pure function of the tree. Those need a
tree-state identity to key a whole-cache share on (two trees equal up to a comment would share a cache, not copy it) or per-file chunking
of the preprocessor plan; that is a design change of its own, not another interning pass, and is the realistic route to 1 GB. The test
variant needs the chunked image and the roster delta first (about 370 MB), and its remaining 3 GB is mostly code that differs by `DEBUG`
(initializers, maps, modified instances), which only a debug-independent lowering of those three kinds would share. These estimates are
sketches, not measurements.

## Memory diet (lane `compiler/memory-diet`, 2026-10-24)

Question from the user: why does the compiler keep the whole source in memory? Measured answer: it does not. One production
compile has about 65 MB of source text; the retained set is derived data keyed by 87,000 procedures (observation receipts, memos,
decoded records). The measurements below are for the plain release build, 4 workers, an isolated warm disk cache
(`DMB_CACHE_DIR`), `fluffstation.dme`, byte-identical output (pair `663ace59970f1694972a1dfcd6eb9fe6`; the `-DCIBUILDING -DCITESTING`
world `ec9bf1cd6a29d642cf6eedc8f2a53c63`, both unchanged).

### How to measure one compile by stage (new)

`DMB_MEM_MARKS=1` prints `mem mark <stage>: live=<MB> peak=<MB> commit=<MB> private=<MB>` at every `request_mark` stage of a
one-shot or daemon build (`live` and `peak` need a build with `--features allocation-counting`). With `--features allocation-sites`,
`DMB_ALLOC_SITES_PATH=<file>` and `DMB_ALLOC_SITES_MARKS=<stage,stage|*>` also append the live-bytes-by-call-site report at those
stages, so a one-shot (`--no-daemon`) compile can be broken down without a daemon. Compare two stages by diffing the per-site lists.

### What the stage curve looks like (counting build, shared 36 GB disk cache)

| Stage | Live MB |
|---|---|
| frontend ready (plan, expansion, declarations, tree) | 2,505 |
| ABI waves | 2,905 (+500) |
| initializers done | 3,813 (+900) |
| lowered | 4,666 (+850) |
| sealed (peak) | 5,423 |
| frontend dropped | 4,389 |
| end of the one-shot compile | 3,940 |

### Cuts landed

| Holder | Before | After | Change |
|---|---|---|---|
| Disk-cache index per `Segment` (`BTreeMap<RecordKey, Entry>`, ~90 B per record) and per snapshot (`BTreeMap<RecordKey, Vec<usize>>`) | 575 MB at frontend (shared cache: 49 segments, 36 GB) | about 80 MB | `Segment` keeps a `Vec<u32>` of descriptor slots sorted by key and reads the descriptor (key, offset, length, checksum) from the mapping; the snapshot keeps two flat arrays (key hash, segment ordinal), 12 B per record, and confirms every hit against the segment. Index memory now scales at 16 B per cached record instead of ~160 B. |
| Decoded memo records (`ExpansionRecord`, `DirectiveRecord`) | every macro read, trace name, replacement chain and definition a fresh allocation per record | shared through `regions/intern_wire.rs` pools | Retained region and directive memo records fell from 1,044 MB to 554 MB in the sampled daemon session. Wire form and every comparison are unchanged (a freshly expanded record already shared the plan's `Arc`s). |
| `DomainMemo` entries | 40-byte domain enum key, ~80 B per entry | 128-bit digest key, 48 B per entry | estimated 100 MB of the 200 MB at peak (not measured separately) |

Result (same inputs, isolated warm cache, external private-bytes sampling for one-shot, `native compile:` log for the daemon):

| | before | after |
|---|---|---|
| one-shot compile peak private (warm 2.6 GB cache, 1 segment) | 4,717 / 4,699 MB | 4,480 / 4,460 MB |
| one-shot compile live peak, shared 36 GB cache (counting build, cache index change only) | 5,423 MB | 4,897 MB |
| daemon session after a full compile (private) | 8,330 MB (peak 8.34 GB) | 8,020 MB (peak 8.03 GB) |

### Where the rest is (retained daemon session, 7.0 GB live)

Observation store `leased` bookkeeping 830 MB (four `BTreeMap`s and a `Vec` per entry for about 2.5 million artifacts), receipt
groups 400 MB, receipts 320 MB, `RetainedMetadata` 300 MB, directive plan 285 MB (`RegionLine` is 56 bytes per source line),
resident memo records 550 MB, declaration parse payloads 226 MB, lowering memo 270 MB. The `control` byte string of every region and
directive interval holds a second copy of the comment-stripped line text (about 100 MB each): shrinking it changes the record
key, so it needs a record version bump. The resident record store (`runner_host_memo.rs`, 8 GB budget) keeps a decoded copy of every
record accepted from the mmapped disk cache; a smaller budget trades the decode on the next request for memory, so it needs a
measured edit-latency decision. A one-shot compile builds receipts for the name-demand store that nothing reads again.

### Memory diet 2 (lane `compiler/memory-diet-2`, 2026-10-25)

Plain release build, 4 workers, a fresh isolated `DMB_CACHE_DIR` per run (cold, forced full compile), `DMB_MEM_MARKS=1`. Output is
byte-identical (sha256 of `.dmb` and `.rsc`), the pair ids are unchanged, and `dmb-equiv --all --ignore-debug` reports EQUIVALENT
for both worlds.

| Measure | before | after |
|---|---|---|
| one-shot peak private, `fluffstation.dme` (pair `187541544b62ca3e0347da5da9c40350`) | 5,523 MB | 4,758 MB |
| one-shot peak private, `-DCIBUILDING -DCITESTING` (pair `4baef5b1e135e47d209d2b4b4637638b`) | 5,983 MB | 5,031 MB |
| daemon session private after a cold full compile | 7,712 MB | 7,453 MB |

- **One-shot compiles store no name-demand receipts.** `RetainedSemanticTree::one_shot()` (the request-local owner in
  `request_runner.rs`) builds a `RetainedMetadata` with `retain_receipts = false`: `demanded_name` and the member-name selector
  still issue and cache the token per tree, but skip the store lookup and insert. Daemon sessions keep the receipts.
- **Region and directive memo records keep a control digest, not the bytes.** `control` is the xxh3-128 of the comment-stripped line
  stream (`region_memo/control.rs::digest`, `directive_memo::context`); the record key frames that digest. `EXPANSION_VERSION` is 5
  and `DIRECTIVE_VERSION` is 7, so older records are ignored (one cold compile).
- **Not done:** the observation store `leased` bookkeeping (`dm-session/src/artifacts*`). It is the shared-roster store of daemon
  sessions only (a one-shot compile never leases), keyed by variant pointer, with deferred claims and a generation check through
  the held key owner, and about a dozen tests read `buckets` directly. A flat slab with hash index would save an estimated 300-400
  MB per daemon session; it needs its own lane.

## Shared ABI unit artifacts (lane `compiler/share-abi-artifacts`, 2026-10-26)

The largest owner a second root added was `driver_facts::abi_artifacts` (97 MB, shared store part 4). An ABI unit artifact is a pure
function of what its receipt reads (`Inputs`: the shared engine payload, procedure metadata by content, the predecessor layout, the
semantic answers), so the ABI store is now one daemon-wide core with a lease per session (`driver_facts/abi_store.rs`, purpose
`abi.units`; `DMB_SHARED_STORE_PRIVATE=abi` keeps it private, and a store that builds whole-batch recipes, `DMB_ABI_BATCH_REPLAY` /
`DMB_ABI_BATCH_RECIPES`, stays private because recipes bind to one session's frontend). The rules are the other shared cores': a
variant is found by exact key, validated against the asking session's own answers, claimed by the lease, and freed when the last lease
releases it. The scheduler (`abi_scheduler.rs`) visits the key's candidates through `visit_candidates`, prefers the variant this
session already claims over a sibling's, and claims the accepted variant when the row is finished (`ObservedArtifactLease::claim`,
new in `dm-session` with `visit_key_storage` reporting whether the lease holds a variant).

**Memory** (`bench/shared_store_probe.sh`, allocation-sites release build, same binary, `DMB_SHARED_STORE_PRIVATE=abi` against
sharing on; requested live after each request, GB):

| | root A | + second request of A (test variant) | + root B | sum |
|---|---|---|---|---|
| ABI store private | 6.80 | +3.53 | +2.24 | 12.57 |
| ABI store shared | 6.80 | +3.06 | +1.58 | 11.44 |

Sampled owner growth of root B fell from 2176 to 1475 MB: `abi_artifacts` (97), and with it the `lowering::symbolic_input` (151)
and `portable_meaning::meta` (82) payloads the private units held, left the list. Peak private memory of the three-build probe
15.55 -> 14.05 GB.

**Proof.** `bench/shared_store_equiv.sh`: all six interleaved shared-daemon builds (A game, B game, A test, B test, B game, A game)
byte-identical to their cold private-daemon references (pairs `d422acf6...` A game, `2fcde9cc...` A test, `2f841f3a...` B game,
`1ed11dbb...` B test), `dmb-equiv --all --ignore-debug` EQUIVALENT, no marker leak. Tests: `abi_store_tests` (a second session
claims the first session's variant, and it dies with the last lease), `leased` key-storage/claim test in `dm-session`.

**Timing** (warm patch rebuild, root A, one daemon per arm, three one-line edits to `code/game/world.dm` per round, arms
interleaved; the machine was loaded by other work and a game, so single runs vary by a factor of two). Two sessions: first
private 17.4-21.5 s (mean 18.8) against shared 12.6-18.6 s (mean 15.9); second, three rounds, private 11.4-18.8 s (median 16.1,
one 43 s outlier) against shared 10.4-19.4 s (median 15.3). No sign of the shared core being slower; within the 5 percent limit.

## Disk writes per compile (lane `dmbc/disk-writes`, 2026-11-06)

A warm production compile wrote about 800 MB, 607 MB of it from dmbc. Where it went, and what changed (one-shot `build.sh dm`,
`NATIVE_NO_DAEMON=1`, a fresh cache and pair store per column, per-process write counters of the dmbc process plus the build's copy-back):

| Write | Before | After |
|---|---|---|
| cache segment (cold, one segment) | 2.28 GB, plus the same bytes again in the batch spool | 1.63 GB, spool packed the same way (LZ4, stage 2 verbatim) |
| program-changing edit: cache segment | 27 MB | 1.7 MB (that edit's records; measured on a second edit) |
| conventional DMB in the compile root (70 MB) | rewritten from the encoded image on every publication, even unchanged | linked to the store file; nothing written; an unchanged ordinary output is not rewritten either |
| conventional RSC in the compile root (217 MB) | staged during the probe (a second write of the archive), then renamed in | linked to the store archive; the probe stages nothing |
| copy back to the worktree | DMB, RSC and receipt whenever the receipt differed | DMB and receipt; the RSC only when its size and hash in the receipt changed |
| `dmbd cache budget (after N bytes written)` log | N counted every request since the previous pass | labelled: bytes since the previous pass, all requests, and bytes written by the latest request |

| Compile (production dme) | Before, bytes written | After, bytes written |
|---|---|---|
| cold, empty cache and pair store | 5.14 GB (dmbc) | 3.56 GB (dmbc), -31 % |
| warm, nothing changed (session hit) | 0 | 0 |
| warm, one-line body edit that changes the program | 0.43 GB (dmbc) + 0.29 GB copy back = 0.72 GB | 0.093 GB (dmbc) + 0.070 GB copy back = 0.163 GB, -77 % |
| warm, edit that returns to a program already in the store | not measured | 63 bytes (dmbc) + 0.070 GB copy back |
| warm, edit that leaves the program identical (comment, equal constant) | 83 MB (root DMB rewritten, stats, segment) | 12.7 MB (stats and a 98 KB segment) |

What is left on an edit: the new pair in the store (70 MB, needed), the independent writable DMB in the worktree (70 MB: DreamDaemon
failed on read-only hardlinks, `PUBLISH.md`), the 12.5 MB `.dmbc/*.stats.json`, and the segment of the edit's own records. Cold, the batch
spool still writes every payload once before the segment copies it (format 3 with the metadata after the body would let the spool be the
segment).

Design points that were not obvious:

* **Compression is for one-shot processes.** A compressed record is decoded once into a private 16-byte aligned buffer that the open
  segment keeps (views borrow it), so a daemon that read compressed segments would turn reclaimable mapped pages into private heap against
  `DMB_DAEMON_MEMORY_BUDGET_GB`. A resident daemon therefore writes plain segments, and stage 2 (lowered procedure records, which sessions
  retain as `MappedPayload`) is always plain: with it compressed `lowering_memo_compact` could no longer report mapped retention, which is
  how this was found. `MappedWords::storage` reports a decoded owner as heap, not mapped.
* **Linking lives in its own root.** `compile_root.ts` now compiles in `dmb-roots/<key>-l1` (marker `.dmb-link-outputs`). A compiler from
  before linking cannot replace a read-only link in a root ("Access is denied"; it happened to the plain root during this lane's own
  measurements, and the build with `DMB_INSTALL_LINK=0` repaired it: `atomic_replace` now replaces a read-only destination by name, never by
  clearing the attribute the store file shares). `DMB_INSTALL_LINK=0` selects the plain root and copies.
* **Nothing in the repository writes a root output in place**: the tooling only reads root outputs and copies them (`copyBackOutputs`), a
  test world runs from an `acquire`d independent slot, and the DreamMaker fallback compiles in the worktree, not the root.
* Equivalence: every pair id is identical before and after (`182229f7...` cold, `4dc6c1cd...` for the edit), so DMB and RSC are byte
  identical; segments are a cache format, covered by the byte-identity test of the streaming writer against the in-memory encoder (compressed,
  framed and verbatim records) and the format 1 read test.

## Front end edit floor (lane `compiler/frontend-edit-floor`, 2026-11-27)

Goal (lean_unified.md, workstream 4): the front end's cost proportional to the edit, for compiles and for the analysis model
(`service::hosted_frontend`). Targets: one-line body edit at most 200 ms, new var or proc at most 500 ms, no-op at most 20 ms,
cold at most 6 s in the daemon.

### Durable trace

Every build records each step's wall time in `FrontendTimings::phases` and one `frontend phases:` outcome line (plan, expansion,
source_index, preprocess_diagnostics, declaration_parsing, region_hashes, origins, tree, body_starts, collect_bodies,
callable_roster, emission_order, body_codes, export_mapping, body_by_declaration), beside the existing plan, expansion, parse and
tree detail lines and two new ones (`frontend authored (same leaves)`, `frontend delta`). A compile prints them under `--progress`
(`native change set: ...`); an analysis request prints them, and its source revalidation, with `FRONTEND_TRACE=1` in its
environment (`dmbd analyze: ...`). The hosted path now drains the outcomes it records (they used to pile up into the next compile's
report).

### What an analysis edit paid, and why

The hosted analysis front end read every source through `dm_preprocess::FileSystem`: 8.5k files and 65 MB per request, and that
provider has neither a revision nor `prepared_source`, so the planner could not patch (no change log) and its adoption path
declined every file (it adopts only a file whose prepared source it is handed). A one-line body edit therefore re-ran the whole
ordered directive pass, rebuilt the source index and compared the whole tree: 6.5 s on the shared machine (plan 4.7 s,
`declined files=8498`), 2.1-2.9 s on a quieter one. The compile path did not pay this: its sources come from the input capture and
the query database's change log, so its plan patches (0.01 s).

### What landed

- `dmbc::watched_sources` (session side): per analysis session (`BuildHost::watched_sources`, shared by its variants), every
  source it served, kept as the prepared source with its stamp. At the start of a request `refresh` syncs the directory watcher
  (`fs_watch`) and re-checks only the files in a directory an event named (or any file the watcher does not cover); a candidate is
  read again only when its size or modification time moved, and its text compared. Without a healthy watcher every kept file is
  stat'ed (a sweep). Changed paths go into a 64-revision change log, so the provider implements `revision`/`changes_since` (the
  planner patches the edited subtree, `plan_patch`) and `prepared_source` (an unchanged file is the same allocation, so a
  `#define` edit adopts the unchanged subtrees again). A first request reads the manifest's direct includes in parallel
  (`prefetch_manifest`) before the serial planner asks for them.
- No-op: when the remembered front end was built at the provider's current token, it is returned as is (the front end is a
  function of the source texts, the defines and the engine).
- Origins, body indexing (`collect_bodies`) and body terminations run in order-preserving parallel chunks
  (`frontend_parallel.rs`, each chunk with its own lookup hints; an error is the first in item order).
- Tree reuse compares the authored skeleton leaves pointer by pointer (`SkeletonRoster::same_rows`; the declaration state hands
  an unchanged chunk's leaf back) instead of 346k hashed row lookups.
- The delta (below).

### The delta: what changed since revision N

`ColdFrontend::revision` numbers each revision a session builds; `ColdFrontend::delta` is the change against the revision it was
built from, and `RetainedSemanticTree::changes_since(n)` chains the last 64 deltas (`None` when the chain does not reach back to
`n`: recompute). Identities that hold across edits: a file is its semantic path; a declaration is (file, owner type path, member
name and kind, ordinal among the same owner, name and kind in that file); a body is its declaration's key. Each entry is `Added`,
`Removed`, `Changed` (other content: the member's content digest, the body's expanded text) or `Moved` (same content, other
position). Only the files holding a region the plan did not copy verbatim are compared, so the work is the edited files'; an edit
that reaches more than 256 files (a widely read `#define`) has no delta. Cost 0.007-0.02 s per edit. Test:
`frontend_delta_tests.rs` (body edit, line shift, new var, new proc, chaining).

### Measured (hosted analysis front end, `dreamchecker --json`, `ANALYZE_MODEL_MEMO=0`, `fluffstation.dme` with `SPACEMAN_DMM`)

The machine was at 100 % CPU from other lanes during every run (below-normal priority); single runs, so read them as upper bounds.

| Edit | Before (FileSystem provider) | After: sources | After: front end | Largest steps left |
|---|---|---|---|---|
| no-op | a full rebuild | 0.007-0.37 s | 0 (remembered revision returned) | the watcher sync |
| one-line body edit | 6.5 s (2.1-2.9 s quiet) | 0.01-0.02 s | 0.45 s | declaration parsing 0.16 (authored adoption 0.08), origins 0.05-0.07, collect_bodies 0.03-0.05, body_starts 0.02 |
| line-shifting edit | as above | 0.01 s | 0.45 s | as above |
| new var | as above | 0.015 s | 2.6 s | tree splice 0.7 + dependency capture 0.38, declaration parsing 0.62, callable roster 0.23 |
| new proc | as above | 0.01 s | 1.9 s | tree splice 0.5 + dependency capture 0.3, declaration parsing 0.45, callable roster 0.18 |
| `#define SECONDS` edit | every file declined | 0.013 s | 14.7 s (6862 subtrees adopted now) | declaration parsing 4.5, expansion 1.5, the delta compare (now skipped) |
| cold (new daemon) | plan 22-192 s under load (8.5k serial reads) | prefetch 0.74 s | 24 s | declaration parsing 13 s, tree 4.9 s, expansion 2.5 s, plan 2.3 s |

Equivalence: hosted (incremental) against a cold front end built in the same daemon (`ANALYZE_HOSTED_FRONTEND=0`) at every
step of base, body edit, line shift, new var, new proc, revert: `analyze dreamchecker --json` and `analyze check --raw --no-cache`
byte-identical (lean_unified.md, workstream 4). dm-tree 312, dm-preprocess 165 and dmbc 1135 unit tests pass. Compile: a one-shot `--no-daemon --no-cache` production compile with this branch's compiler is byte-identical (same `.dmb` sha256, `dmb-equiv` EQUIVALENT) to one with a compiler built from the master it is based on (9645e6f2c7).

### Not done, and why

- **Body edit at 200 ms.** What is left is O(declarations) work, cheap per item but over all 346k: the authored adoption
  replays every owner's claim against the declaration lease (`DeclarationClaims::adopt_authored` -> `authored.adopt`, 0.08 s),
  origins and body indexing (parallel now), the body-start map. Each needs a per-chunk result reused by offset: the provenance
  and body rows of a chunk the plan copied are the previous revision's with the chunk's region rebased, which needs the
  declaration -> region table per chunk (`declaration_regions` is kept now, for the delta) and a lease that accepts a whole
  previous claim set at once.
- **New var or proc at 500 ms.** The tree splice and the dependency graph capture renumber dense member ids (the "Not done" of
  incremental_core.md, frontend queries step 3): 0.5-0.7 s plus 0.3-0.4 s. It needs the stable-id tables of step 5.
- **Cold at 6 s.** With the serial reads gone the plan is 2.3 s; the rest is declaration parsing with the resident memo and the
  retained declaration state (13 s under load against 5-6 s standalone with 16 workers; a daemon request is capped at
  `DMB_DAEMON_MAX_WORKERS` = 8) and the tree rebuild (4.9 s, one thread). Not re-measured on a quiet machine.

### Round 2 (lane `compiler/frontend-edit-floor-2`, 2026-11-27)

What landed:

- **Origins by region copy** (`frontend_origin_reuse.rs`). A region the plan copied verbatim has the previous region's text, span,
  file and macro environment, so its declarations are the previous region's, in the same order at the same offsets inside the
  region's output. Declarations are assigned to regions by walking their starts beside the region receipts (both in output
  order: no origin row lookup), and each declaration of a copied region whose count and offsets line up takes the previous
  revision's `Provenance` with this plan's include occurrence. A copied region also keeps its previous hash. Works after a patch
  and after an adoption, whenever the source index numbers the same files the same way.
- **Body locations by reuse.** A body of a declaration whose origin was reused takes its `SourceLocation` from the previous
  revision's body (same tree, same member, same length; encounter ordinal and occurrence from this plan). Bodies find their
  declaration by binary search over the declaration starts instead of a map built over every declaration.
- **Inherited authored claims** (dm-session `ObservedArtifactLease::claim_all_held_by`). Each request forks a new authored lease;
  it now takes over the previous request's claims in one pass under the read lock. When the skeleton leaves are unchanged the
  replay of every owner (25k observation checks) is skipped; after a declaration edit only the owners whose rows changed are
  replayed (`AuthoredLease::adopt_changed`), the rest keep the value the previous request admitted.
- **Cold on every core.** A cold hosted analysis front end (nothing remembered for the define set) runs on an executor of its own
  with every core when 16 GB are free; the daemon's shared pool (8 workers for every request together) serves edits.

Proof: `DMB_FRONTEND_VERIFY=1` compares the reused origins and bodies with the full lookup (`frontend verify: N reused origins
equal the full lookup`, `... reused bodies equal the full indexing`); dm-tree tests `reused_origins_equal_a_cold_build_through_edits`
(patch path) and `..._after_adoption` compare origins, region hashes and body rows with a cold build at every step. Compile path:
daemon compiles with `DMB_FRONTEND_VERIFY=1` (0 mismatches; 346,497 origins and 105,144 bodies verified) against one-shot cold
compiles of the same source: body edit and line shift byte-identical, new var `dmb-equiv` EQUIVALENT (table order, as before),
revert byte-identical. Analysis: hosted against cold in the same daemon, `dreamchecker --json` identical at base, body, line
shift, new var, new proc and revert; `check --raw --no-cache` identical at base and new var, and on master `analysis-parity --tree` 1168027 of 1168027 and `analysis-parity` 105882 of 105882 with this compiler; `check_ratchets.sh --changed-only` passes.

Measured (hosted analysis front end; the machine stayed busy with other lanes, so single runs vary by 2-3x):

| Edit | Round 1 | Round 2, quietest runs | Round 2, machine at 80-100 % |
|---|---|---|---|
| no-op | 0.007-0.37 s (front end skipped) | 0.008-0.08 s | |
| one-line body edit | 0.45 s | 0.21-0.25 s (declaration parsing 0.06-0.07, body indexing 0.02-0.04, origins 0.016-0.02) | 0.46-3.6 s |
| line-shifting edit | 0.45 s | 0.21-0.29 s | 0.85 s |
| new var | 2.6 s | 2.0 s (tree splice 0.56, dependency capture 0.34, callable roster 0.29, declaration parsing 0.42) | 4.7 s |
| new proc | 1.9 s | 2.2 s | 4.0 s |
|  edit | 14.7 s | 10.1 s (expansion 2.8, declaration parsing 3.5, plan 2.2) | 9.2 s |
| cold | 24 s | 15.4 s (8 workers) | 23.8-36 s (16 workers) |

Targets: no-op met; body edit within 5-25 % of 200 ms on the quietest runs and far above it under load (every phase scales with
the load); new var/proc and cold not met (below).

Published compiler finding: `E:/fluff-cache/dmb-bin/dmbc.exe` (the root of the bin dir) is a stale 2026-10-17 binary left from the
layout before versioned publication; builds resolve `dmb-bin/v/<current>/dmbc.exe`, whose output is byte-identical to a
compiler built from master (`73b28f1b...` both). The difference reported in round 1 came from invoking that stale root binary
directly; no wrong output.

What is left, and why:

- **Body edit.** What remains per request is the declaration grammar check (`CurrentPieces::capture` compares the joined text with
  every region receipt, 0.03 s), the per-chunk shared lookups and keys (0.05 s summed), body terminations (0.01-0.02 s) and the
  O(regions) plan and expansion copies.
- **New var or proc (needs a decision).** The tree splice (0.56-0.58 s), the dependency graph capture (0.34-0.49 s), identity rows
  (0.12-0.19 s), the callable roster (0.28 s) and body indexing all renumber or re-key dense `MemberId`/`TypeId`s: members are
  numbered in declaration order, so one new member moves every later id. Stable ids (slots that never move, a separate declaration
  order array) are the fix, but members' id order is read as declaration order by the override chains, the tree iteration the
  analysis conversion and DreamChecker see, and the compile's table order. Switching needs a decision on which of those take the
  order array and whether a warm daemon may emit a different (equivalent) table order than a cold compile for the analysis side
  too.
- **Cold.** The tree rebuild (`build_with_intrinsic_members_structural`, 3.4-4.1 s) is one serial pass of hash-map building over
  every skeleton; parallelizing it means splitting member installation by owner with a deterministic merge, a rewrite of that
  function. Declaration parsing and expansion now use every core when cold.
- **`#define` edit.** A widely read macro (`SECONDS`) re-expands every region that reads it and re-parses their chunks: expansion
  2.8 s, declaration parsing 3.5 s (grammar scan 1.0 s), plan 2.2 s (6,862 unchanged subtrees adopted, the rest replayed). That is
  work the edit causes; the cheap cuts were the delta compare (skipped above 256 files) and the origin reuse after adoption.

### Round 3 (lane `compiler/body-edit-floor`, 2026-11-27)

Goal: the hosted analysis front end of a one-line body edit (and a line-shifting edit) well under 200 ms, work proportional to the
edit. The trace (`FRONTEND_TRACE=1`) confirmed the round 2 breakdown on master: declaration parsing 0.13-0.17 s of a 0.3-0.4 s
front end on the loaded machine (grammar scan 0.044 s, chunk keys 0.049 s, per-chunk lookups 0.084 s summed over workers, symbol
catalog 0.011 s), the joined text copy 0.028 s, the plan patch 0.017-0.036 s.

What landed:

- **The expansion says what it copied** (`ExpandedRegions::carried`, `dm_preprocess::regions::CarriedText`). A reusing expansion
  records each run of the joined text it copied from the previous text (where, from where, which receipts), tied to the two exact
  storages (`WeakSourceText`): a consumer that kept per-offset results of the previous revision takes them for those bytes instead of
  reading the bytes again. A text replaced after the fact, or a claim about another previous text, is no claim (`describes`).
- **Grammar check of changed regions only.** `CurrentPieces::capture` compares a receipt's bytes only when it is not carried from a
  joined text the roster already proved (`Proven`, the last few proved texts by weak identity); the convergence's common prefix and
  suffix are found by piece identity (`SourceText::same_view`), so only the pieces around the edit are compared, and `SourceText`
  equality is O(1) for the same view.
- **Chunk keys and lookups by offset.** Each request records its chunk table (offsets, keys, the contribution each chunk was bound to,
  and the spelling state it left). A chunk inside a carried run, at the mapped offset with the same length as a previous chunk, takes
  that chunk's key (no hash) and is looked up with the previous contribution's source as the known equal bytes (no byte compare in
  the observation replay or the binding). The symbol catalog applies only the contributions that left and joined (`CatalogDelta`,
  `ActiveSymbols::update_known`); the spelling counts are shared between requests and copied only when spellings change.
- **Body terminations by reuse.** A body in a chunk that, with the next chunk, is the previous revision's pair (same contributions,
  one copied run) keeps the previous body's termination (98 % of bodies on a body edit).
- **Share instead of copy.** The plan's terminal macros (20k) and dependencies are `Arc`s a patched plan shares; the patched plan's
  own source map is the capture (no copy of 8.5k paths); the joined text is copied in parallel 1 MB blocks into memory that is not
  zeroed first; occurrences are collected straight into their shared slice; origin and body rows are filled as columns
  (`parallel::chunked_columns`, no vector of tuples split again); a body reuses the previous body's AST path; the body index is a
  dense table (`BodyIndex`) instead of 120k hashed inserts; bodies find their declaration from a cursor instead of a binary search
  over 374k starts per body; declaration spans are collected leaf by leaf in parallel; the delta reads only the edited file's
  bodies through the index.
- **No-op.** The watcher refresh checks the few files an event named on the calling thread (waking the pool was most of a no-op
  on the loaded machine) and judges each directory once, not once per kept file.
- **Proof hooks.** `DMB_FRONTEND_VERIFY=1` now carries the reusing expansion on when it equals the full one (so the carried paths
  run under verification) and checks every carried chunk's key and contribution against its bytes and every reused termination
  against the lexed one. New tests: the carried claim in every `reuse_tests` step, the incremental pipeline against a cold build
  through edits (declarations, symbols, starts, AST paths, terminations; carried chunks and reused terminations must occur), the
  known catalog delta against the full update.

Measured (hosted analysis front end, `analyze dreamchecker --json --parse-only` with `ANALYZE_PARSE=dmbc`,
`ANALYZE_MODEL_MEMO=0`; `tools/dmb/scripts/frontend_edit_pair.sh` asks a master daemon (e5a2c2b85f) and a daemon of this branch in turn after every
edit, so both see the same edits under the same load; the machine stayed at 60-100 % CPU from other lanes, 12 requests each):

| Edit | master: quietest / median | this round: quietest / median | phases alone (no watcher, no delta), this round |
|---|---|---|---|
| one-line body edit and its revert | 0.335 / 0.474 s | 0.146 / 0.255 s | 0.122 / 0.165 s |
| line-shifting edit and its revert | 0.317 / 0.706 s | 0.133 / 0.283 s | 0.109 / 0.206 s |
| no-op (the remembered front end; the watcher sync is all) | 0.012-0.22 s | 0.007-0.032 s, median 0.013 s (a few named files checked on the calling thread, each directory judged once) | |

The quietest body edit (0.146 s): watcher 0.015, plan 0.014, expansion 0.016 (joined text 0.009 for 89 MB), declaration parsing
0.022 (was 0.13-0.17: grammar 0.002, keys 0.003, lookups 0.008, catalog 0.001), declaration spans 0.004, origins 0.016, tree
0.008, body indexing 0.022, terminations 0.008 (98 % reused), the rest 0.012, delta 0.003. Under load every phase stretches two to
five times, and a request now and then waits seconds outside the phases (the daemon's pages after other lanes' memory use).

What is left, and why: every remaining phase is a pass over a flat per-declaration or per-body array of the whole program (374k
origins, 374k occurrences, 120k bodies, 17k regions, 12k chunks), each 2-20 ms. They are cheap per item now (no hashing, no byte
compares, no binary searches, no copies of shared tables), but their size is the program's, not the edit's. Removing them needs
those arrays chunked by grammar chunk or region and shared between revisions (an `Arc` per chunk of origins, bodies and occurrences,
with a revision's arrays a list of chunk handles): an edit would then rebuild only the edited chunks. That changes the shape every
consumer of `ColdFrontend`, `TreeSnapshot` and `BodyOccurrence` reads (the compile, the analysis conversion, DreamChecker, the
body arena), so it is its own lane. The joined text copy (89 MB, parallel) goes with it: the text would be a rope of region outputs.

Proof: dm-tree (315), dm-preprocess (165) and dmbc (1135) unit tests pass (`input_snapshot::watch_tests::watched_validation_...`, a file
watcher timing test this lane does not touch, failed once in four isolated runs on the loaded machine and passes in the full run).
`DMB_FRONTEND_VERIFY=1` on every incremental request, analysis and compile: the plan equals the full plan, the reusing expansion the
full expansion, every carried chunk's key and contribution its bytes (12,156 analysis, 10,498 compile), every reused origin the full
lookup (374,618 / 346,510), every reused body the full indexing (118,027 / 105,149), every reused termination the lexed one
(117,963 / 105,077); no mismatch. Hosted against cold in the same daemon (`ANALYZE_HOSTED_FRONTEND=0`), `analyze dreamchecker
--json` and `analyze check --raw --no-cache` byte-identical at base, body edit, line shift, new var, new proc and revert. Memory
pressure from other lanes interfered three times and each step was repeated: the base cold run was refused by the daemon (3.4 GB
free) and ran in the client, the first body-edit request found its session released under pressure (a cold build), so the body edit
was asked again right after a warm base (incremental, verified, identical), and the first new-proc cold `check` died with no output
(asked again: identical, 473,002 bytes). `analysis-parity --tree` 1,168,032 of 1,168,032 and `analysis-parity` 105,883 of 105,883.
Compile: a daemon full compile equals the one-shot cold compile byte for byte; a daemon patch compile (body edit, line shift,
revert) is `dmb-equiv` EQUIVALENT to the one-shot cold compile but 42-43 bytes longer: the string an edit replaced stays in the
string table after the patch. The compiler of master (e5a2c2b85f) gives the same bytes as this branch for the same daemon sequence
(body full `e5bbe71d`, line shift patch `631be3d3`, revert patch `631be3d3`), so the leftover string is older than this lane (the
compile workstream's to look at); this lane's compile output equals master's.

## Stable member slots (lane `compiler/stable-member-slots`, 2026-11-27)

Decided design (round 2's open decision): a `MemberId` is a storage slot that never moves; declaration order is a separate array,
`SemanticTree::member_order()` (`dm-tree/src/member_order.rs`, `MemberOrder`: chunks of 256 slots with a chunk start table, so an
insert or removal copies one chunk; `position_of` answers a slot's declaration position from a table built on first use). Readers
that need declaration order walk `members_in_order()`; `members()` is slot storage and its iteration order means nothing. Analysis
output must be byte-identical warm and cold; the compile keeps today's guarantee (byte-identical, or `dmb-equiv` EQUIVALENT where
table order already differed).

### Increments 1 and 2: the order array, the guard, the readers (landed together)

- `MemberOrder` beside the arena; a tree built whole numbers slots in declaration order (order = identity), the splice too (for now).
- The guard: `DMB_MEMBER_SLOT_SHUFFLE=<seed>` (or `member_order::shuffle::with_shuffled_slots` on one thread, or
  `shuffle::set_process_seed`) makes every whole tree build move its members to a seeded permutation of the slots
  (`SemanticTree::shuffle_member_slots`: arena, `previous` links, owner rosters, selectors, declaration targets, order array),
  before anything derived from slots is built, and says so on stderr (`dm-tree: member slots shuffled (seed N, M members)`).
  `dmbc slot-shuffle-check [dme] [seed]` builds the analysis front end cold both ways in one process and compares, line by line,
  the object tree analyze-core's model is built from (every type serialized, plus the conversion diagnostics) and DreamChecker's
  native input (types, vars, proc values, body indexes, body statements); a compile with the variable set must give the same
  `.dmb`. The dm-tree test `shuffled_slots_keep_every_declaration_order_view` checks the tree's own views (members, owner rosters,
  selectors, targets, inventory answers) by declaration position.
- Readers switched to the order array: the dm-analysis tree export (member keys, member rows, member queries), the paged member
  roster (`ordinal` is the declaration position; `previous_ordinal` too), the `"member"` fields of `dmbc analyze` body rows and the
  source body model query (declaration position, not slot); retained storage facts (`storage_inventory.rs` zipped declaration-order
  keys with slot order: under shuffled slots it silently fell back to a full fact pass, now keys are mapped by slot); the dependency
  graph's dependant edges (`MetadataDependencies::capture` and `adjacency::bind`, declaration order); `DMB_SPLICE_VERIFY`'s
  `first_difference` and the tests that compared trees slot by slot now compare by declaration position.
- Readers checked and left alone: the inventory reduce, callable names, `source_checks`, the census, counts (order-free); the
  callable roster (body order); `analysis_tree::matched` and DreamChecker input (they walk `declarations()`); `retained_output`'s
  body cache key keeps the slot (a stable key is what a cache key wants).
- dm-tree tests that still fail under `DMB_MEMBER_SLOT_SHUFFLE` assert chunk sharing of the arena (copy-on-write tests), which a
  shuffled arena does not have by construction.

Proof: `slot-shuffle-check` equal (53,281 object tree lines, 173,754 DreamChecker input lines); production compile with slots
shuffled (seed 7, 301,960 members) byte-identical to an ordinary one and to the published master compiler's (`afb48125...`), same
warnings; `analyze check --raw --no-cache` and `analyze dreamchecker --json` (in process) identical shuffled and plain (one shuffled
`check` run once reported three `ALLOW(decl)` annotations as unused; a second shuffled run and two plain runs did not, and the object
tree is identical, so it is a flake of that lint's unused-annotation accounting, not slot order); `analysis-parity --tree` 1168027 of
1168027, `analysis-parity` 105882 of 105882; dm-tree 318, dm-analysis 18 and dmbc 1135 unit tests pass.

### Increment 3: the splice keeps slots (stable-slot path)

`MetadataDependencies::splice` (`metadata_splice.rs`) now has two paths sharing one core (`rebind`: effective kinds of the fresh
rows, the changed groups' chains, the descendant groups, inherited predecessors, the dirty cone) and one tail (`finish`: owner
selections, callable names, the changed names' inventory, ancestry):

- **Stable-slot path** (rows only added or changed in place, nothing removed, no type row changed, retained rows in the same
  order, and every owner of an added row has a row of its own before the added one, so no type's first encounter moves and the
  type roster cannot change): `stable_rows` walks the previous and current rosters in step (owners whose contribution is the same
  allocation are compared by handle, the rest by key) and yields the current declaration targets with each added row's member
  position, owner-local index and row index. Every retained slot keeps its node (the arena is shared chunk by chunk; a changed row
  replaces its node in place); an added member is pushed into a new slot (`MemberArena::push`: a shared last chunk stays shared,
  the node starts a new chunk); the order array gets one insert per added member; owner rosters change only for the owners of
  added members; `direct` is the previous map plus the cone's edits. The type replay (`splice_types`, 0.15-0.18 s) is skipped.
- **Renumbering path** (removals, type rows, a moved first encounter): unchanged from before (the arena rebuilt in authored order).

After a stable splice the dependency graph is updated, not captured (`metadata_stable_graph.rs`,
`MetadataDependencies::after_stable_splice`): rows and shapes inserted, nodes inserted at their member positions, the projection
renumbered and the new keys inserted, `by_slot` (slot -> node, new) rebuilt, and only the predecessors whose dependants can differ
(the old and new `previous` of every relinked or added slot) get their lists again, in declaration order. The graph's whole-tree
resolution order is gone: `changed()` orders the dirty cone itself (Kahn over the cone's own edges, declaration order among
ready nodes), so neither a capture nor a body edit walks 374k keys for it. `DMB_FRONTEND_VERIFY=1` captures afresh beside the
update and logs `frontend verify: stable-slot dependency graph equals a fresh capture` (or the first difference).

The callable roster survives a stable splice that touched only vars (`CallableRoster::rebind_after_stable_splice`: same types and
ancestry, every indexed callable the same node): the outcome line says `callable roster after stable splice (N touched): kept`.

### Increment 4 (started): cold tree passes on every core

`build_with_intrinsic_members_structural` takes the request's executor (`adapter::finish_execution` passes it). The per-owner
passes that read only their own rows run in order-preserving parallel chunks (`frontend::parallel::chunked_map_above`, results
joined in owner order): callable anchors (`RetainedCallables::collect`) and local shapes (`RetainedLocal::prepare`), above 1,024
owners. Metadata inheritance (`RetainedMetadata::resolve`) runs depth by depth: a member's predecessor is in its own owner or an
ancestor, so the owners of one depth are independent once the shallower depths are applied; each owner resolves over the shared
members through its own overlay (`OwnerOverlay`), and the overlays are applied in owner order before the next depth (above 256
owners in a depth). Test: `parallel_owner_passes_build_the_serial_tree` (1,500 owners per depth, 8 workers against 1).

## First edit after a record hit (lane `compiler/edit-loop-speed`, 2026-11-28): measured

2 workers, Idle priority, the user gaming; a fresh private daemon per run (`DMB_DAEMON_NAMESPACE`), the shared disk cache. After the
daemon starts, unchanged builds are answered from the stored record (`hit session=miss(no-session)` 5-10 s, then
`hit session=miss(no-patch-base)` 4.7-6.0 s, private under 0.6 GB). What the first new tree costs depends on the edit:
- **A body edit** patches from the stored patch base (`native variant spill: stored patch base found ... restored patch base
  ... 74.1 MB in 0.69s`): `patch session=miss(no-patch-base) wall=29.85s`, private 1.67 -> 5.44 GB. Most of it is rebuilding what
  the spill does not hold: `native ABI waves: recomputed_or_receipted=105882 ... changed_layouts=105882` (startup capture plus
  ABI preparation from 28.1 s to 53.6 s of the build log). The next edits patch hot in 8.2-9.2 s.
- **An added file** (a declaration change) is a whole compile: `full session=miss(no-patch-base) wall=121.49s ...
  reason="incremental output declined: no retained output"`, private 1.76 -> 7.78 GB; the edit after it patches (20.5 s, then 10.6 s).

Considered and not built: re-running a hit's request in the daemon after the reply to leave a session behind. It is unsound with
the shared compile roots: `tools/build/lib/compile_root.ts` links the root's inputs to one worktree only while a client holds the
root and unlinks them when the client's compile returns, so a build started after the reply reads a root being unlinked or
re-pointed. The open work is the rest of the session on disk (the retained front end and the ABI/startup artifacts beside the
spilled patch base), validated against the current inputs like the in-memory session.

## One-shot compiles patch from disk; every new program text leaves its base (lane `compiler/edit-loop-speed`, 2026-11-28)

What is on disk after a build, and what a later process could reuse from it, before this lane: (a) the whole-build record
(session records, `Session::validate_filesystem_shared`), (b) per-unit compiled records (lowering, ABI, initializers, the
dependency index, directive and chunk facts), and half of (c): the patch base, but only when a daemon dropped a session
(`variant_spill`, 2026-10-24). A one-shot compile (`--no-daemon`) ran on `BuildHost::one_shot()`: no memo, no generation, so it
never looked at a spilled base and every edit was a whole compile (105,883 bodies).

Landed (`request_runner::run_build`, `RetainedGeneration::spill_patch_base_of_new_text`):
- A one-shot compile with the disk cache builds through a session host of its own for its one request (`BuildHost::default()`).
  The stored base of the request's program text is restored and admitted exactly as in a daemon (`restore_patch_base`, then the
  ordinary admission: the restored source half is compared with the request; anything that differs falls back to the whole
  path). Off with `--no-cache`, `--record-inputs`/`--replay-inputs`, `DMB_ONE_SHOT_PATCH_BASE=0` or `DMB_VARIANT_SPILL=0`.
- Before it exits it waits for the deferred cache batch (`cache_flush::wait_all`; without it the session host's records never
  reached disk, and a later declaration edit relowered every body: 66 s against 28 s) and stores its base if no base of that
  program text is stored yet.
- Each new program text is stored once, to the file of its text (`variant_spill::text_key`), which `restore_patch_base` looks
  up: a body-only build writes nothing, a declaration change writes one file (124-136 MB, 1.2-3.2 s), and a revert to an earlier
  declaration set finds its base again. The daemon does the same right after each reply, so a crashed or killed daemon still
  leaves a base (before, only a session drop wrote one).

Proof: `variant_spill::a_one_shot_edit_patches_the_base_an_earlier_one_shot_stored` (two one-shot body edits patch, a
declaration edit compiles whole, a revert to the first declaration set patches; each byte-identical, `.dmb` and `.rsc`, to a
fresh `--no-cache` compile). Production tree, one-shot from the lane checkout, this lane's compiler (N) against the published
one (P) on the same trees: body edit, body edit, added proc (declaration), body edit after it, revert: `.dmb` and `.rsc` hashes
identical at all five (dev-fast N), and at both body edits with the release N. That compared N with P on the same patch
history, not with a fresh compile: those body edits changed a string literal, and a patch appends a new literal to the retained
string table and leaves the old one unreferenced, so after a string edit the patched output differs in bytes from a fresh
compile (it is equivalent: same code and tables, one extra string, a different string order). Byte identity with a fresh
compile holds for edits that add no string literal (measured 2026-11-29, lane `compiler/patch-pass-proportional`, below).

Measured (release build, 8 workers, Below Normal; batch 16:07, CPU load 13% before it, one rv-cli build running; N without
the cache-flush fix): body edit, one-shot: N 23.3 s and 18.9 s (patch: `restored the stored patch base`, `changed_bodies=1`)
against P 38.2 s and 25.2 s (whole); peak private N 3.8-3.9 GB, P 4.2-4.7 GB. The 17:50 batch ran at 96% load (rv-cli builds)
and is not reported. Where the patch spends it (N, 8 workers): stored-record checks 1.2 s, input preparation 0.9 s, front end
about 8 s (plan 0.8, expansion 1.6, declaration parsing 2.7, tree 2.4), startup 0.8 s, ABI 2.2 s, admit and patch 1.2 s.

Not done: the front end and prepared inputs are still rebuilt in every new process (the next slice: per-file results on disk,
keyed by the file's content and the macro environment it read, not by variant); a declaration edit in a new process still
compiles whole.

### Default off, and what a whole compile through the patch-capable host costs (2026-11-28, lanes `compiler/one-shot-default-off`)

**Since 2026-11-29 the one-shot patch base is on by default** (user decision: "Enable disk reuse"; `DMB_ONE_SHOT_PATCH_BASE`
unset means on, `=0` takes the plain host; test `a_one_shot_compile_stores_and_patches_a_base_unless_opted_out`). What
follows is the record of why it was off.

The one-shot patch base was off by default (`DMB_ONE_SHOT_PATCH_BASE=1` turns it on): every build of a user who runs without a
daemon is a one-shot compile, and a whole compile through the patch-capable host costs more than the plain one-shot host.
Measured (release builds, 8 workers, one binary with the switch unset against `=1`, interleaved per sample; CPU load 39-100%
from another session's builds, so CPU time and peak private are the numbers to read, wall is noise):

| | plain host | patch-capable host |
|---|---|---|
| declaration edit (whole compile), CPU | 69.1-73.1 s | 80.5-84.9 s |
| declaration edit, peak private | 5.52-5.64 GB | 7.21-7.47 GB |
| body edit, CPU | 67.7-70.5 s (whole) | 44.5-46.6 s (patch) |
| body edit, peak private | 5.29-5.37 GB | 4.98 GB |

What the extra is, by elimination: not the prepared inputs or the retained semantic tree (dropped in
`BuildHost::one_shot_with_patch_base`: no change), not the resident lowering units (kept on disk only, `request_local_memo`:
no change); it is the symbolic units the patch is made from (`memo.symbolic`; without it `variant_spill::a_one_shot_edit_...`
fails: the base has no patch records) plus writing the base (135.5 MB, 1.1-1.3 s). So storing a base costs a symbolic whole
compile, and on this design a one-shot whole compile cannot both store a base and stay within noise of the plain host. Ways
on: decide the host from a cheap key before the front end (no such key today: `SourceShape::text_key` needs the expanded text,
and it leaves procedure names out, see below), or make the symbolic records cheap enough to build on every whole compile.

Also fixed here: a base is now stored after every whole compile (to the file of its text key) and never after a hit or a patch.
The text key leaves a procedure's name out (its header is inside the body's span), so two declaration sets can share it; the
old "a base of this text is stored" skip kept a base admission then declined ("answers changed"), and every later body edit
compiled whole. The key is only a hint everywhere (base selection, spill file names); admission re-checks the answers and, for a
restored base, the declaration identity (`retained_output.rs` admit, `QueryDb::prove_facts`). Test:
`a_renamed_uncalled_procedure_never_reuses_the_old_name`.

## Wall-time breakdown of a one-shot edit (2026-11-29, lane `compiler/one-shot-default-off`)

Release build 38bc0bfe94, `dmbc compile fluffstation.dme --no-daemon --progress --workers 8 --trace <one fixed path>`, 8 rayon
threads, Below Normal, `.measure-lock` held, CPU load 31-79% before each sample (another session's builds), 3 samples each,
interleaved. "Patched body edit" is `DMB_ONE_SHOT_PATCH_BASE=1` with a stored base of the same program text; "whole compile" is
the default plain host on a declaration edit (new program text, warm disk cache). Seconds of main-thread wall from the trace
(`build` and its children), plus the process wall around it. The trace itself costs time (an untraced patched run was 18.9 s,
traced 23.1-23.9 s), so shares, not totals, are the reading. The trace path must not change between runs: it is one of the
request's generated outputs, and a base recorded with another path is declined ("non-text input changed: generated outputs").

| Stage (main thread) | patched body edit | whole compile | sized by |
|---|---|---|---|
| process start, CLI, profiler setup and flush, exit (outside `build`) | 1.0-1.7 | 0.8 | program (teardown frees the whole-program state) |
| `session_validation`: stored-record decode and input proof | 2.0-2.35 | 2.2 | program (every input of every stored record) |
| `input_scan`: read and lex the sources | 1.0-1.1 | 1.0 | program (6,922 files) |
| `frontend` (plan 0.7-0.8, expansion 0.6-0.8, declaration parsing 1.1, tree resolution 2.6-2.9, body indexing 0.2) | 5.7-5.9 | 5.6 | program: a new process has no retained front end |
| `request.frontend_handoff` (source shape 0.06, the rest untraced) | 0.7-0.8 | 0.7 | program |
| `resources_maps` (map projection 0.9-1.1, reuse validation 0.3, resource order 0.3, map initializers 0.25) | 2.4-2.5 | 2.2 | program |
| `request.compilation`: startup capture | 0.87 | 0.93 | program |
| `request.compilation`: ABI preparation | 6.0 | 6.1 | program (105,882 units looked up) |
| `request.compilation`: restore base, admit, patch (untraced inside) | 1.3 | 0.7 | base restore program-sized (74 MB), patch edit-sized |
| `request.compilation`: lowering, initializers, linking, composition | - | 6.4 + 3.2 + 2.5 + 2.3 | program |
| `publication` (install image 0.15-0.18; `.dmb` 74.1 MB, `.rsc` 217 MB) | 0.43-0.52 | 0.48 | program (the whole pair is published) |
| untraced inside `build` | 0.5 | 1.9 | - |
| total, process wall | 23.1-23.9 | 36.0-37.6 | |

CPU per run (process): patched 57.2-59.8 s, whole 95.9-97.7 s; peak private 5.06-5.13 GB against 5.77-5.79 GB.

Every stage of the patched edit except the admission and the one changed body is proportional to the whole program. Ranked
by size: ABI preparation 6.0, front end 5.7-5.9, resources and maps 2.4, stored-record checks 2.0-2.35, process start and exit
1.0-1.7, read and lex 1.0, startup capture 0.9, handoff 0.7, base restore and patch 1.3. ABI preparation, the record checks,
startup capture and admission are another lane's (`compiler/patch-pass-proportional`); the front end in a new process (per-file
results on disk, keyed by content and the macro environment read), read and lex, resources and maps, and process teardown
are this lane's next work.

## Patch passes proportional to the edit, step 1: ABI rows and the startup store (lane `compiler/patch-pass-proportional`, 2026-11-29)

Measured before (release, master b9e0e92a11, hot daemon body edit, 8 workers, load 27-65%): stored-record checks 0.4-0.55 s,
startup capture about 1.0 s (`startup reuse: hits=0 recomputed=6202` on every edit), ABI preparation 0.73-0.75 s, admit and
patch 0.42-0.46 s.

- **ABI rows proven earlier.** Every hot edit asked every retained ABI row's semantic receipt again (`admission.iterate`,
  212k receipts). `QueryDb::answers_generation` is a counter that moves whenever an answer the table gives may differ from the
  one it gave before: another (declaration identity, answer world) pair is bound, a held slot is answered with another value
  (a resource search, or anything resolved again), or the table is dropped. The scheduler remembers the rows it proved and the
  generation it proved them at (`AbiArtifacts::proven`, `ProvenRows`); while the generation stands, the same stored unit with
  the same receipt (`Receipt::same_storage`) has its semantic leaves delivered as admitted (`ReceiptAdmission::deliver_proven`)
  and only its producer inputs (definition, ancestry, metadata, predecessor, boundary, engine, policies) compared again
  (`abi_admission::changed_after_proof`). Rows are remembered only when the generation was the same before and after
  validation. Tests: `the_answer_generation_stands_exactly_while_no_answer_can_differ` (a body edit keeps it; a declaration
  edit, an added var, another answer world, a resource search that answers otherwise and a dropped table each move it),
  `rows_proved_at_the_same_answer_generation_are_not_asked_again` (a body edit admits every proven row; a default edit, an
  added var and a new proc static each prove every row again; each result equals a fresh preparation).
- **The startup store is published after a patch.** A patched request never published the procedure memo (publishing it
  would evict every resident record it did not relower), and the startup store is part of it, so a session that began from a
  restored patch base never had a startup hit. `ProcedureMemo::publish_after_patch` publishes the startup store alone: its
  request view covers every current body, as a whole compile's does. Test:
  `a_session_on_a_restored_base_reuses_its_startup_capture_after_the_first_patch` (fails without it).
- The ABI schedule line (with collect and validate times) now reaches a daemon client: it was printed on a pool worker.

Proof, production tree, this lane's dev-fast build. Byte identity with a fresh `--no-daemon --no-cache` compile, `.dmb` and
`.rsc`, on edits that add no string literal: daemon (from a whole compile) and one-shot (`DMB_ONE_SHOT_PATCH_BASE=1`): body
edit, body edit, revert: identical in both. Added proc and the body edit after it: one-shot identical (the added proc compiles
whole, the edit after it patches); the daemon admits the added proc as an appended callable, whose stable numbering (next
free table index) differs from a fresh compile's by design, so it is covered by the second proof. Second proof, for string
edits and the appended proc: with private caches (`DMB_CACHE_DIR`), the same patch history (one-shot whole compile, then
daemon: string edit, string edit, numeric edit, added proc, body edit after it) built by master and by this lane gives the
same bytes at every step. Against a fresh compile (`dmb-equiv --all --ignore-debug`): the string edits and the numeric edit
after them are EQUIVALENT; the appended proc and the edit after it differ only in `order.proc_table` (the appended proc sits
at the end of the proc table, position 105949 against 44151 in the fresh compile), EQUIVALENT with `--ignore-order`. This is
master's behaviour too (same bytes).

### Step 2: stored records of another image than the patch base (same lane, 2026-11-29)

A session with a patch base serves only a stored record of the image that base describes (a record of another image would leave
the base behind; `request_runner` skipped it after proving it). Each of the up to four recent records was still proven in full
first (10,767 files, 1,689 folders, 13,824 negative probes; about 0.13 s each). The record observer now reads the pair manifest's
image hash (`PairStore::recorded_dmb_hash`: a hint that only rules a pair out; a served pair is still verified) and leaves a record
of another image unvalidated. Test: `records_of_another_image_than_the_patch_base_are_not_proven`.

Measured (release, hot daemon numeric body edits, interleaved per state, master be08b5b3fa (A) against steps 1+2 (B), private
caches, 8 workers, Below Normal, CPU load 77-100% from other sessions, five samples each): daemon CPU per edit A 9.53-10.08 s,
B 8.73-9.30 s. Per pass (wall, A / B): stored-record checks 0.58-0.82 / 0.29-0.49 s; startup 0.58-0.88 / 0.61-0.85 s (this
session began with a whole compile, so it had startup hits before step 1 too); ABI preparation 0.89-2.06 / 0.92-1.25 s (rows
proven earlier: all 105,882; validation 0.12-0.22 s, the rest is the store visit 0.27-0.48 s, the callable roster 0.16 s, the
store prune 0.12 s); admit and patch 0.30-0.66 / 0.33-0.40 s. Proof: numeric sequence byte-identical to fresh (release B), and
the string and appended-proc history with private caches byte-identical to master's at all six steps.

### Step 3: an appended proc takes its fresh procedure-table index (same lane, 2026-11-29)

The procedure table order is runtime-observable: `typesof(/T/proc)` lists a type's procs in table order, and `callHook`
(`code/world/controllers/hooks.dm`) runs every `/hook/<name>/proc` in that order, so an appended startup hook ran last instead of
at its source position. The appended-callable patch gave a new proc the next free index. It now renumbers the table to the order
a fresh build assigns (`fresh_procedure_map`: declared callables in emission order, then overrides, as `class_inventory` and
`MethodRoster` order them; each appended proc goes right after the nearest earlier retained proc in that order, and the retained
procs' own order is checked against it). `Dmb::remap_procedures` rewrites every procedure reference in place (code rows, class
proc/verb/init lists, typed values, instances, the world's procs) and refuses a list row shared between a procedure role and
another; `LinkTables::renumbered` renumbers the retained link tables with it. Both were written for the 2026-10-14 append path
and were lost when it moved to `retained_output_append`. Test: `appended_procs_take_their_fresh_procedure_table_index` (added type
proc, `/hook` proc, global proc, verb, override, tail proc; each patched, a body edit after it and a revert; dmb-equiv against a
fresh compile with no procedure-table order difference; fails without the remap). The remap rewrites code rows on up to 8
threads: 0.36-0.70 s per append on the production tree (1.0-1.3 s on one thread).

Proof, production tree, dev-fast: daemon from a whole compile, then for an added type proc (`/datum/proc`), an added `/hook/startup`
proc, an added global proc and an added `/mob` verb: the append is patched ("1 procedures ... appended"), the patched output and the
numeric body edit after it are `dmb-equiv --all --ignore-debug` EQUIVALENT to a fresh compile without `--ignore-order`, and the
revert equals the fresh bytes. One-shot (`DMB_ONE_SHOT_PATCH_BASE=1`), the same eight states: byte-identical to fresh. String
history with private caches (one-shot whole compile, string edit, string edit, numeric edit, added proc, body edit after it):
the string and numeric states byte-identical to master's; the added proc and the edit after it now EQUIVALENT to fresh without
`--ignore-order` (master's were not).

### Step 4: the ABI store visit and prune proportional to the edit (same lane, 2026-11-29)

After step 1 every hot row was proven earlier, and the rest of ABI preparation was the scheduler's sequential visit of the store
for all 105,882 unit keys (0.27-0.48 s) and the store prune to the current key set (0.12 s). A proven row is now also the
request's candidate for its unit (`ProvenRow` keeps the key, unit, receipt and the claimed variant), so only units without a
proven row are looked up in the store; the waves forget the rows of the units they recompute (`forget_recomputed`), so a
recomputed unit's new variant is the next candidate. The prune keeps a fingerprint of the key set it last retained and skips an
equal set (only keys of the current roster are inserted between two prunes). Test: `rows_proved_at_the_same_answer_generation_are_not_asked_again`
also edits a unit's own ABI (`set invisibility`) and checks the next requests against a fresh preparation.

Measured (release, hot daemon numeric body edits, interleaved per state, steps 1+2 (A) against steps 1-4 (B), private caches,
8 workers, Below Normal, CPU load 13-80%, four hot samples each): ABI preparation A 0.60-2.32 s, B 0.42-0.49 s (the schedule
itself 0.13-0.17 s: store visit 0.05-0.08, validation 0.07-0.08; prune 0.02 s, was 0.11); the four passes A 1.53-3.48 s, B 1.29-1.53 s;
daemon CPU per edit A 7.16-8.91 s, B 6.27-6.64 s; wall A 3.31-5.81 s, B 2.81-3.02 s. Bytes equal at every step (A = B, and the
numeric states equal a fresh compile).

### Step 5: the patch path defers the startup initializer plan (same lane, 2026-11-29)

Design. Startup capture produced, for every request, the static captures of every body, the static inventory, the symbol overlay
(tree symbols, the captures' local spellings, the compilation spellings) and the ordered declaration ledger (`InitializerPlan`:
`capture_declaration_draft` + `finish_declaration_draft`, 0.21-0.27 s hot). The ledger's writes and origins carry expanded spans and
positions, so no key over unchanged inputs survives an ordinary body edit (one edit that changes a body's length shifts every later
span); it cannot be reused, only not built. It is read only by the initializer stage of a whole compile (`class_initialization`,
`field_placements`, `initializer_lowering`, the modified-initializer seeds) and by heap census. A patched request reads the
inventory, the captures, the unit members and the symbols; `StartupFacts::resolver`'s identity check reads the snapshot.

So `StartupFacts` keeps the snapshot and the symbol table itself (`source()`, `symbols()`; the plan shares the same table) and holds
the plan in a `OnceLock`. The patch-capable path (`cold::prepare_captured_classified_with_pinned_abi_memo_revision` with a retained
output) captures with `PlanMode::Deferred`; when the patch declines, the whole-program path calls `CapturedStartup::complete_plan`
first (a failure is the capture error it would have been), and every other reader builds it on first use from the capture's
frontend (`CapturedStartup::plan`, `StartupFacts::plan_for`, which checks the frontend's tree identity). Every other capture is
`PlanMode::Eager`, as before. Target: startup 0.39-0.51 s -> about 0.2 s on a hot patched edit. No dm-tree change (the symbol
overlay is computed in dmbc exactly as `assemble_procedure_rows` builds it, and the plan's own table is replaced by that one).

Measured (release, hot daemon, paired and interleaved with step 4, numeric body edits n1-n5, load 25-74%): startup 0.43-0.49 s ->
0.28-0.36 s; the four passes 1.38-1.83 s -> 1.22-1.75 s (records, the next item, dominated the high sample); daemon CPU per edit
6.2-7.6 s -> 5.8-8.0 s. Bytes: identical to step 4 at every state, and the string and append history (one-shot base, three string
edits, added proc, body edit after it) is byte-identical to step 4's at all six images.

### What a patch's bytes are, against a fresh compile (the invariant as of 2026-11-29)

A patched output is always equivalent to a fresh compile of the same tree (same code, tables and resources; `dmb-equiv --all
--ignore-debug` EQUIVALENT). Its bytes equal the fresh compile's exactly when no patch since the last whole compile did one of
the two things that keep stable numbering:
- **Fresh-identical:** body edits that add no string literal (numeric and other non-string changes), and a one-shot patch
  from a base whose history has neither of the two below. A revert to the declarations of an earlier stored base (after an
  added proc) restores that base, so it is fresh-identical when that base was (measured: whole compile, added proc, body
  edit after it, revert). A revert of a string edit within the same declarations patches the live base and keeps its
  strings (not measured byte-for-byte; equivalent).
- **Equivalent up to order, different bytes:** a body edit that introduces a new string literal (it is appended to the retained string
  table and the literal it replaced stays as an unreferenced entry), and the daemon's appended proc, verb or var
  (`retained_output_append.rs`). Since step 3 below an appended proc or verb takes its fresh procedure-table index, so
  dmb-equiv finds the patched output EQUIVALENT including table order; its list rows, strings and var records are still
  placed at the end of their tables, so the bytes differ. Each later patch builds on
  that image, so the difference carries forward through every patch, the stored patch base and the whole-build records made
  from it.
- **Reset:** the next whole compile (a declaration change the patch does not admit, `--no-cache`, or a new session without
  a stored base) produces fresh bytes again, and the base stored after it starts a fresh-identical history.

## One-shot teardown left to the process exit (2026-11-29, lane `compiler/one-shot-frontend-disk`)

A CLI build in its own process (`--no-daemon`, `--trace`: `request_runner::run_build_in_exiting_process`) no longer frees its
host after a successful build: once the cache batch is flushed and the base stored, the host is forgotten and the exit releases
the address space. Freeing it walked the whole program's state: 1.5-1.8 s of a patched body edit, 2.5 s of a whole compile
through the patch-capable host (dev-fast, measured inside the process). The one effect of a freed handle that must outlive the
process is kept: the cache segments the build's snapshots read are touched first (`runner_disk::touch_open_snapshots`, test
`a_handle_left_to_the_process_exit_still_touches_what_it_read`), so the size budget still evicts by last use. A failed build
and every in-process caller (`run_build`, the tests) still free it.

Measured (release, one binary with a temporary switch that freed the host as before, interleaved per sample, 8 workers, Below
Normal, CPU load 9-74%, no rv-cli builds running): patched one-shot body edit, freed / left: wall 17.2 / 14.5, 17.5 / 15.6,
18.4 / 16.7 s; CPU 37.3 / 34.0, 36.5 / 34.5, 38.5 / 36.6 s; peak private 4.94-5.00 GB both. Declaration edit (plain one-shot
host, whole compile): wall 27.7 / 26.1, 37.1 (load 9%, an outlier) / 27.1, 27.7 / 26.6 s; CPU 59.9-63.5 s both (the plain
host holds little); peak 5.60-5.62 GB both. What is left outside `run_build_one_shot` is about 0.5 s (the cache budget pass at
exit, `cache_maintenance::finish_process`, 0.3-0.4 s when the build wrote records, and the exit itself).

## Stage breakdown of a hot daemon body edit (2026-11-29, lane `compiler/one-shot-frontend-disk`)

Release build of master be08b5b3fa plus the teardown change above (`target/meas-77bc608586-0051`, the after-reply hang fixed),
a private daemon (`DMB_DAEMON_NAMESPACE`), `dmbc compile fluffstation.dme --progress --workers 8`, 8 rayon threads, Below Normal,
`.measure-lock` held, CPU load 10-80% before each sample, rv-cli builds running (5-11 processes). The daemon starts from the stored
base (a patch, 18-31 s), one warm-up body edit, then five body edits of one line (`return N` in `code/content/admin/topic.dm`),
each a `patch session=hit`. Stages come from the request's `DMB_TIMINGS_DETAIL=1` marks (each stage runs from the previous mark
to its own; seconds, median and range of the five edits); the last row is the client's wall minus the daemon's reply mark, so
the rows sum to the client wall of each edit.

| Stage (one hot body edit) | seconds | sized by |
|---|---|---|
| daemon admission and request setup | 0.00 (0.00-0.00) | edit |
| stored-record checks (4 records: load, directory proofs, input validation) | 0.44 (0.43-0.49) | program |
| engine capture, frontend context | 0.00 (0.00-0.00) | edit |
| input scan (prepared-source owner: validate 6,922 entries) | 0.21 (0.19-0.29) | program |
| source context (query db revise) | 0.09 (0.08-0.12) | program |
| front end (retained: plan adoption, tree reuse) | 0.08 (0.07-0.10) | edit |
| query capture | 0.10 (0.09-0.13) | program |
| source checks (bodies, text, braces) | 0.32 (0.30-0.39) | program |
| source shape / text key | 0.06 (0.05-0.08) | program |
| captured facts | 0.00 (0.00-0.00) | edit |
| resources and maps | 0.36 (0.32-0.40) | program |
| linking inputs | 0.05 (0.04-0.06) | program |
| early admission | 0.07 (0.06-0.45) | program |
| startup capture | 0.92 (0.82-1.04) | program |
| ABI preparation | 0.66 (0.60-0.72) | program |
| admit, lower, splice | 0.23 (0.20-0.27) | edit |
| compilation tail | 0.07 (0.06-0.07) | edit |
| cache flush hand-off | 0.00 (0.00-0.00) | edit |
| publication (pair store, install, manifest) | 0.43 (0.40-0.81) | program |
| finalization (telemetry, host prune) | 0.01 (0.01-0.01) | edit |
| reply | 0.09 (0.08-0.11) | edit |
| client start, connect, reply read, exit (client wall minus daemon) | 0.19 (0.09-0.29) | edit |
| total (client wall) | 4.60 (4.10-5.20) | |

The detail marks cost nothing measurable: five edits with `DMB_TIMINGS_DETAIL=0` in a second daemon took 4.23-5.39 s of daemon
time (median 4.51) against 3.79-5.01 s (median 4.23) with them; client wall 4.5-5.7 s (one 9.4 s sample whose daemon time was
4.23 s: the client side stalled) against 4.1-5.2 s. Daemon CPU per edit 9.0-11.0 s (8 workers), private 3.97-4.05 GB.

Edit-sized work (admission, the front end's retained reuse, the one body's lowering and splice, the reply) is under 0.5 s; the
rest is proportional to the program although nothing but one body changed. Largest first: startup capture 0.9, ABI preparation
0.65 (105,882 units looked up), stored-record checks 0.45 (four stored session records, each proving all 10,767 files, 1,689
folders and 13,824 negative probes before the session hit is taken), publication 0.4 (the whole 74 MB `.dmb` and the manifest),
resources and maps 0.35, source checks 0.3, input scan 0.2 (validating every prepared-source entry). The stored-record checks,
startup capture and ABI preparation are lane `compiler/patch-pass-proportional`'s. Of those, the stored-record checks are the
clearest waste: a hot session proves four stored whole-build records against every input (0.45 s) before it answers the edit
from its own retained session (`session=hit`) anyway.

## Prepared inputs on disk (2026-11-29, lane `compiler/one-shot-frontend-disk`)

Every request now has a prepared-input owner (the session's retained one, else one for the request alone), and an owner miss
looks in the disk cache before it reads the file: `input_snapshot::PreparedSourceDisk`, cache stage 13. An entry is a file's
decoded text plus the one-file input snapshot that proved it, keyed by the canonical path and the file's stamp (size,
modification time, file identity; no entry without an identity). A miss looks up the key of the file's current stamp (from
the session validation's directory proofs where they exist) and admits the stored entry only after its snapshot validates
exactly as an owner entry does (`validate_for_reuse`: a racy or identity-less entry is re-hashed, `--exact-inputs` re-hashes
all), then prepares the text again (a pure function of it; `shared_prepared`). An edited file has another stamp, hence another
key: it is read and its entry staged with the request's cache batch (published only when the build publishes). Off for
verification captures (`--record-inputs`/`--replay-inputs`), which must observe every read. The daemon takes the same path: a
new session's first request reads nothing that an earlier process stored.

Test: `input_snapshot::prepared::tests::a_new_owner_admits_the_stored_prepared_input_and_an_edit_reads_the_file_again`
(unchanged: no read; same stamp with other bytes under exact reuse: declined and read; a size change: a new key, read once,
then admitted). Production tree, one-shot patched (`DMB_ONE_SHOT_PATCH_BASE=1`, dev-fast) against a fresh `--no-daemon
--no-cache` compile of the same binary, `.dmb` and `.rsc` hashes: identical at all six steps (prime, body edit, body edit, added
proc, body edit after it, revert); every step after the prime took 6,921 entries from disk and read 2 files
(`prepared inputs: disk_hits=6921 misses=2`). The edits there are numeric (`return N`), so byte identity is the proof.
With string literals in the edited body (`return "p3 proof N"`: prime, body edit, body edit, revert), the patch path differs from
a fresh compile in bytes by the known string-table order (new literals appended, not numbered in source order; lane
`compiler/patch-pass-proportional` owns the fix), so the proof there is: `dmb-equiv --all --ignore-debug` EQUIVALENT against the
fresh compile at all four steps, and the `.dmb`/`.rsc` byte-identical at all four to master's compiler (release `be08b5b3fa` plus
the teardown change, which has no prepared-input tier) building the same patch history.

Measured (release, master's compiler A = `meas-77bc608586` against this change B = `meas-24f50be842`, patched one-shot body
edits interleaved, 8 workers, Below Normal, CPU load 37-88%, 5 rv-cli processes running): input preparation A 1.16, 0.82,
1.04 s against B 0.71, 0.76, 0.82 s (6,921 entries from disk, 2 files read); process CPU A 39.0, 40.5, 39.0 s against B 36.1,
35.8, 35.0 s; wall A 19.6, 32.6 (a 16.9 s resources stall), 17.7 s against B 16.2, 16.6, 16.5 s; peak private 4.98-5.00 against
5.00-5.08 GB. What is left of the stage on a hit is validation (0.4 CPU-s) and preparing the text again (1.7 CPU-s over 8
threads); storing the prepared line tables would remove the second.

**Version 3 (2026-11-29): a record's text must be decoded the way this compiler decodes.** A record holds the decoded text,
and its snapshot proves only the file's bytes. Compilers before canonical line endings (`dm_preprocess::canonical_line_endings`,
d4a68310db) stored CRLF text for a CRLF checkout; a later compiler admitted it unchanged and built the frontend over CRLF, where a
string initializer continued with a backslash (`"... \` CR LF) spelled one byte shorter than its span, and initializer
classification failed ("captured scalar expression failed parsing") on the first whole compile after a declaration edit (one-shot,
and a daemon session's first request alike; LF checkouts never had such records). Now the version is 3, a record whose text holds
CRLF is not admitted, a text read through the planner's fallback (`provider.read`) gets canonical line endings too, and a token's
spelling is exactly its bytes (no carriage return is dropped from it, so `SymbolicExpression::source_text` always reads it back).
A skin is encoded from its decoded text, and the record says so (`ConsumedSource::DecodedText`): capture binds it to the file by
decoding the captured bytes the same way (a CRLF `skin.dmf` failed every compile: "encoded resource did not consume the current
source payload"). Tests: `a_stored_text_with_crlf_line_breaks_is_not_admitted`,
`a_backslash_continued_string_initializer_spells_its_span_with_either_line_ending`,
`a_decoded_text_record_is_bound_to_the_crlf_bytes_it_was_decoded_from`,
`a_crlf_checkout_with_a_continued_string_initializer_compiles_to_its_lf_twin`.

Proof (release `838dbfed21` plus the summary line below, production tree, one-shot default host against a fresh `--no-daemon
--no-cache` compile, numeric edits: prime, body, body, added proc, body after it, revert): `.dmb` and `.rsc` byte-identical at
all six; the body edits and the revert restored the stored patch base (11.0, 11.6, 12.8, 18.0 s), the prime and the added proc
compiled whole and stored a base. A repeat of the reverted state is a session hit (1.4 s). dm-preprocess 167, dm-resources 32,
dm-tree 328 and dmbc 1161 unit tests pass.

A session hit now writes the client's build summary line as a whole compile does (`native compile: total=... session=hit
rehashed=... DMB=... RSC=... pair=...`): a one-shot client has no daemon record line, so a hit printed no `native compile:`
line at all. `tools/dmb/bench/shared_store_probe.sh` reads the daemon record lines only and skips it, as `shared_store_equiv.sh`
already did.

## Stored map geometry: admission was quadratic (2026-11-29, lane `compiler/one-shot-frontend-disk`)

A one-shot patched body edit spent 0.9-1.1 s in `MapProjection` although the geometry came from disk: the detail timers
(`maps.geometry.disk_key`, `disk_admission`, `decode`, `replay`) put 0.99 s of 1.0 s in `replay_geometry`, which looked up each
instance's `Type` and `Ancestry` reads with a linear `find` over all reads, for every instance. The first read of each query is
now indexed once (the same reads admitted, the same projection). `MapProjection` 1.04 s -> 0.11 s (dev-fast, patched one-shot);
`.dmb`/`.rsc` byte-identical to a fresh `--no-daemon --no-cache` compile at prime, two body edits and the revert (numeric edits).
What remains of a one-shot's resources and maps (about 1.3 s): resource input validation 0.38 s (proving the resource snapshot),
retained resource order 0.30 s (`resources.order.collect` 0.26), map initializers 0.26 s, resource demand 0.15 s, non-text
parsing 0.15 s.

## Plan: the front end of a new process from disk (items 4 and 5 of lane `compiler/one-shot-frontend-disk`; steps 1 and 2 landed, see "The resolved tree from disk" below)

A patched one-shot body edit spends 5.4-5.7 s (release, 8 workers) in the front end: tree resolution 2.8 (member build 2.0, of
it `previous` resolution 0.87 and member install 0.49; index 0.3), declaration parsing 1.05, expansion 0.77, planning 0.69,
callable roster 0.17, source index 0.09. A hot daemon spends 0.08 s on the same edit because `RetainedSemanticTree::resolve`
takes its reuse branch: the retained `Entry` has the same skeleton rows (`leaves.same_rows`), the same ordered symbols and
the same engine seed, so the tree `Arc` is reused and only the occurrence table is rebuilt from `occurrence_index`. A new
process has no `Entry`. The one keyed path is therefore: restore an `Entry` from disk and let `resolve` admit it by exactly
that comparison.

1. **Tree encoding (dm-tree, versioned, no serde in dm-ir today).** `SemanticTree` needs an encoder/decoder for every field
   (SymbolTable in id order; `TypeNode[]`; `MemberArena` in slot order with `MemberOrder`; `host_selections`,
   `member_callable_names`, `owner_ancestry`, `by_path`, `direct`, `declaration_targets`, `ResolverInventory`,
   `intrinsic_fields`, `identity`), and the member metadata is `dm_ir::DeclarationMeaning`, whose parts
   (`SymbolicExpression`, `SemanticValue`, `ProcedureMetadata`, `ArrayDeclaration`, `OpaqueFieldBase`) have a canonical
   byte form (`canonical_bytes`) but no decoder: write `decode` beside each `canonical_bytes` and test the round trip
   (`decode(encode(x)) == x` and equal canonical bytes) on the production tree's 342k members. Shared `Arc` metadata must
   stay shared after decode (an interning table in the encoding), or the restored tree costs more memory than a built one.
   The `TargetOccurrenceIndex` and the `SkeletonRoster` leaves go in the same record.
2. **The stored entry.** After a successful build whose tree was rebuilt (not reused), store `{leaves, ordered symbols,
   engine seed identity, tree, occurrence index}` under a cache key of the skeleton roster's digest plus the engine seed
   (stage 14). `resolve`, on a missing `Entry`, looks the key up; a hit becomes the `Entry` and the ordinary comparison
   (`same_rows`, symbols, `same_engine`) decides. The stored tree's `declaration_identity` is also compared with the
   identity computed from the current rows (as `QueryDb::prove_facts` does for a stored base). `DMB_FRONTEND_VERIFY=1`
   builds the tree as well and asserts equality of every field and of the published identities and orders.
3. **Per-file front-end inputs (item 4).** The skeletons still come from declaration parsing (1.05 s), and that from planning
   and expansion (1.5 s). Expansion records, directive records and fragments are already on disk (`DiskExpansionMemo`);
   what is rebuilt per process is the plan's regions and environments and the parsed declaration chunks. Store per chunk the
   parse result keyed by the chunk's expanded-text digest plus the macro definitions it read (the expansion record's read
   set), not by variant, and let `declarations` adopt a stored chunk where it adopts a retained one today
   (`frontend parse detail: carried=`).
4. **Order.** Encoding and its round-trip test land first with no reader; then the stored entry with
   `DMB_FRONTEND_VERIFY=1` on the production tree at the five proof steps; then per-chunk parse results. The target for a
   one-shot body edit is a front end under 1 s (decode of the stored tree about 0.3-0.5 s by the size of the arena).

Two follow-ups (same lane):
- **The disk tier never waits for a flush.** A daemon's first edit after a whole compile spent 9.7 s in input preparation: an
  owner miss opened the cache, and `LazyDisk::writer` waits for the previous request's background batch. The tier now uses
  `LazyDisk::snapshot_without_waiting` (no open while a flush of its root is in flight) and reads the file instead: that edit's
  input preparation 9.7 -> 0.2 s (dev-fast). The request still waits for the flush later (its own cache publication: 4.9 s
  of publication in that edit), as every request after a whole compile did before this tier existed; that wait is the cost of
  the whole compile's batch, not of this tier.
- **Source checks remember clean bodies** per tree declaration identity, owner and body text (`source_checks::check`): a hot
  body edit re-checks only what changed. Hot daemon `source_checks.bodies` 0.17-0.30 s -> 0.024-0.041 s (release, two private
  daemons interleaved, 5 edits each); daemon CPU per hot edit 11.2-12.2 -> 7.9-9.0 s across the same two binaries (which also
  differ by the map-geometry index above).

## The resolved tree from disk (2026-11-29, lane `compiler/one-shot-frontend-disk`; steps 1 and 2 of the plan above)

A request whose semantic state has no retained entry (every one-shot compile, a daemon session's first request) restores the
stored entry of its skeleton rows instead of resolving the tree (`RetainedSemanticTree::restore`, `dm_tree::tree_codec`,
`dmbc::frontend_tree_disk`, cache stage 14):
- **Encoding.** `dm_ir::exact_codec` writes every field of `DeclarationMeaning` and its parts (`SymbolicExpression` with
  relative spans, `ProcedureMetadata`, `ArrayDeclaration`, `SemanticValue`, `OpaqueFieldBase`): `canonical_bytes` is a
  fingerprint (it drops spans), so this is a separate exact form, round-trip tested. `tree_codec` writes the tree (types,
  member arena by slot, member order, host selections, callable names, owner ancestry, `by_path`, `direct`, declaration
  targets, identity, resolver inventory, intrinsic fields; maps sorted, so equal trees encode to equal bytes), the leaves, the
  entry's symbols and the engine seed. Symbols are written by their position in the tree's sorted table; each shared
  `Arc<DeclarationMeaning>` once (442k meanings for 346k leaves). `change_since`, `default_edits` and `appended_callables` are
  not stored: only a tree built without a predecessor is stored, and such a tree has none. A `SemanticValue::ModifiedInstance`
  has no stored form (encoding fails, nothing is stored; the production tree has none).
- **Key and admission.** Key: the skeleton rows (identity fields and content hashes) plus the engine seed identity, a hint
  only. Admission compares the stored leaves with the request's row by row (the `same_rows` equality); a stored meaning is
  compared by bytes with the exact encoding of the request's leaf meaning (the encoding is injective), in parallel, and is then
  replaced by the request's own `Arc`, so a restored tree shares its metadata with the current skeletons as a built one does.
  The meanings no leaf holds (the tree's normalized ones, 140k) are decoded. Then `resolve` applies its ordinary reuse check
  (the same ordered symbols, `same_engine`); a restored entry that fails it is dropped and the tree is built. A restored entry
  carries no keyed declarations or dependency graph; the next request that needs them (a declaration edit in the same
  session) builds them once (`Entry::materialize`) and takes the update or splice path.
- **Storing.** After a rebuild with no predecessor, the entry is encoded on a helper thread (0.6-0.85 s CPU) and staged with
  the request's cache batch (published only when the build publishes). 130.8 MB (meanings 91.5 MB, symbols 13.8 MB, tree 16.9
  MB, leaves 8.6 MB), LZ4 in the segment.
- `DMB_FRONTEND_VERIFY=1` also builds the tree in a fresh state and compares every field (`tree_codec::first_difference`,
  slots included); on a difference the built tree is used. Built with no retained normalization the owner ancestry differs,
  which is why the comparison builds in a fresh `RetainedSemanticTree`, exactly as a new process does.

Tests: `tree_codec::tests` (round trip and deterministic bytes, shared metadata, truncations, other leaves declined; a new
state restores and a body edit restores; six declaration changes each decline (another key), build and store; another tree's
bytes under the key and a corrupt record are declined; other symbols with the same rows decline; another engine is another
key; a restored entry takes the update path on the next declaration edit), `exact_codec::tests`.

Proof (a), production tree, dev-fast, one-shot patched (`DMB_ONE_SHOT_PATCH_BASE=1`, `DMB_FRONTEND_VERIFY=1`) against a fresh
`--no-daemon --no-cache` compile: prime, body edit, body edit, added proc, body edit after it, revert: `.dmb` and `.rsc`
identical at all six; the restored tree equals the built tree at the five steps that restored (the added proc had no stored
tree: built and stored; the edit after it restored that one).

Measured (dev-fast, patched one-shot body edits, not interleaved): tree resolution 2.6-3.0 s (rebuild) -> 0.50-0.56 s
(restore 0.46-0.53 s: record lookup and unpack 0.1, symbols and meanings 0.12-0.18, leaves 0.08, tree 0.14).

Proof (b), string-literal body edits (`return "p3 proof N"`: prime, body edit, body edit, revert), release builds of this change
(B, `98b27e0b48`) and of master `33e79020de` (A) building the same patch history: B's `.dmb`/`.rsc` byte-identical to A's at all
four steps and `dmb-equiv --all --ignore-debug` EQUIVALENT against a fresh `--no-daemon --no-cache` compile at all four.

Measured (release, A = master `33e79020de`, B = this change, interleaved per sample, 8 workers, Below Normal, `.measure-lock`
held, CPU load 17-59% before each sample, no rv-cli builds running):

| | A wall / CPU / peak private | B wall / CPU / peak private |
|---|---|---|
| patched one-shot body edit | 13.8 / 32.6 s / 5.05 GB; 16.5 / 35.5 / 5.04; 15.0 / 34.3 / 5.07 | 12.0 / 29.8 s / 4.79 GB; 14.4 / 30.9 / 4.74; 12.2 / 29.1 / 4.80 |
| declaration edit (plain host, whole compile) | 25.6 / 61.1 s / 5.71 GB; 27.0 / 61.8 / 5.79; 23.9 / 56.8 / 5.74 | 26.3 / 63.7 s / 5.83 GB; 27.9 / 62.6 / 5.87; 28.2 / 59.4 / 5.84 |

Tree resolution on the body edits: A 2.42-2.73 s, B 0.43-0.50 s. A whole compile pays the encode (0.53-0.63 s CPU on a helper
thread) and the staged record (+0.08-0.12 GB peak); the third B declaration sample's 5.5 s tree rebuild is the rebuild itself
(the same code as A), not the store. Where a B body edit's front end goes now (release): plan 0.57, expansion 0.65, source index
0.08, declaration parsing 0.92 (chunk scan 0.33, fragment decode 0.34, symbol catalog 0.24), origins 0.05, tree 0.43 (record
lookup and unpack 0.07, meanings 0.11, leaves 0.07, tree 0.13), body indexing 0.12: 2.8 s of the 12.2 s.

## One-shot handoff, resources and prepared inputs from disk; the stored tree's whole-compile cost (2026-11-29, lane `compiler/one-shot-frontend-disk`)

- **The stored tree no longer costs a whole compile peak memory.** Five more interleaved whole-compile pairs against master
  showed CPU within noise (A mean 66.1 s, B 65.0 s) but peak private +0.14 GB every time (5.73-5.77 against 5.88-5.91 GB): the
  130.8 MB record was held from the tree resolution to the request's cache flush, which also packed it (LZ4) on the request
  path (cache flush stage 0.29 s against 0.03 s). The encode thread (lowest thread priority) now stages the record into the
  request's spool itself and frees it (`FrontendTreeDisk::store`), and canonical declaration headers in the adapter's token form
  are written as tokens whose spellings the record's dictionary holds (`exact_codec::write_canonical`; the same bytes are
  rebuilt): the record is 102.0 MB.
- **Source checks seed from disk.** A process that holds no source-check memo for its tree reads the record of that tree
  (stage 16, keyed by the declaration identity: the clean bodies of that tree plus the text memos, which are pure functions of
  text) and stores the memos back when the request added to them (`source_checks::check_with_store`, `stored_records`).
- **Resource phase order on disk.** The order of a `collect_key` is stored (stage 15, through the map memo's staging) and read by
  a later process before collecting (`resource_order::archive_order`).
- **Prepared inputs keep their layout.** A stored prepared input (stage 13, version 2) holds the text's logical-line layout and
  its comment-stripped and joined arenas (`PreparedSource::encode_layout`); a disk hit restores them (`from_layout`, equal to
  `from_text` of the text; a layout that does not describe the text is ignored) instead of stripping and planning lines again.
- **Folder listings from the adopted proofs** (`ProofStampedInputs::list`), as stamps already were.
- **Daemon batches do not wait for the previous flush.** While the previous request's batch of the root is still publishing,
  a request holds its records in memory (up to 256 MB) instead of opening the cache, which waits for that flush; the deferred
  flush publishes them after the one in flight (`lazy_disk_batch::PendingBatch`). A one-shot caller that finishes in place
  spools them after the flush.
- **The capture time is read without the snapshot lock** (`RecordingInputs::scanned_ns`, an atomic that only `merge_snapshot`
  lowers, under the lock).

Tests: `a_stored_resource_order_is_read_back_under_its_key_only`, `a_stored_source_check_memo_round_trips_and_another_tree_is_not_seeded`,
`a_prepared_layout_restores_the_same_preparation`, `adopted_proofs_answer_listings_of_captured_directories`,
`a_batch_staged_during_the_previous_flush_does_not_wait_and_is_published_after_it`,
`a_held_batch_finished_in_place_is_published_after_the_flush`, the exact codec's token-form canonical cases; the focused suites
(132 and 53 tests) pass.

Measured (release, A = master `33e79020de` built in its own target, B = `1b0df1e943` (everything above except the atomic
capture time), interleaved, 8 workers, Below Normal, CPU load 12-100%, rv-cli builds running in most samples; the first
declaration pair of the round, a cold memo for both, is left out):

| | A wall / CPU / peak private | B wall / CPU / peak private |
|---|---|---|
| declaration edit (plain host, whole compile) | 56.9 / 71.0 / 5.71; 27.5 / 59.3 / 5.71; 24.4 / 58.6 / 5.76; 34.6 / 67.1 / 5.76 | 36.4 / 70.5 / 5.74; 23.6 / 58.2 / 5.79; 26.1 / 62.6 / 5.77; 25.2 / 60.4 / 5.80 |
| patched one-shot body edit | 29.3 / 34.8 / 5.08; 16.5 / 34.4 / 5.10; 16.1 / 34.6 / 5.09 | 13.0 / 26.6 / 4.70; 13.7 / 28.9 / 4.73; 12.5 / 27.4 / 4.73 |

Body edit stages, A -> B (third sample): input scan 0.67 -> 0.44 s (lexical preparation 1.15 -> 0.23 CPU-s), front end 5.28 ->
2.96, front-end handoff 0.80 -> 0.43 (source checks: bodies 0.26 -> 0.13, text 0.29 -> 0.11, braces 0.19 -> 0.04), resources and
maps 1.51 -> 1.05 (resource order 0.33 -> 0.05; input validation 0.40 -> 0.28, the 13,824 negative probes and 1,689 folder
comparisons themselves). Whole compile: cache flush stage 0.03-0.04 s in both; the encode is 0.73-0.87 s on its low-priority thread.

Proof (a), release B, one-shot patched against a fresh `--no-daemon --no-cache` compile, numeric edits (prime, body, body, added
proc, body, revert): `.dmb` and `.rsc` identical at all six.
Proof (b), string-literal body edits (prime, body, body, revert): B byte-identical to master's build of the same history at all
four steps, and `dmb-equiv --all --ignore-debug` EQUIVALENT against a fresh compile at all four.

## Heap census: the patch-capable host's whole compile (2026-11-29, lane `compiler/one-shot-frontend-disk`; item 5, findings only)

Allocation-counting dev-fast build (`--features allocation-counting`, own target), one whole compile each (a declaration edit,
the same tree), `DMB_HEAP_CENSUS_PATH`: P = `DMB_ONE_SHOT_PATCH_BASE=1`, N = the plain host. Live requested Rust bytes per census
boundary (MB):

| boundary | P | N | P - N |
|---|---|---|---|
| frontend.ready | 2054 | 2808 | -753 |
| startup.ready | 2712 | 3673 | -960 |
| lowering.ready | 3959 | 4902 | -944 |
| request_resolver_memo.before_drop | 4094 | 5018 | -924 |
| composition.model | 4195 | 3910 | +285 |
| composition.encoded | 4299 | 3838 | +462 |
| publication.ready | 4270 | 3749 | +521 |
| cache_batch.staged | 4249 | 3741 | +508 |

So the two hosts trade places at the request resolver memo: N carries about 0.9 GB more through lowering and linking (the
request's resolver memo and the frontend owners it keeps: macro expansions +73 MB, body arena +124 MB, grammar output text
+49 MB) and drops 1.1 GB there; P never held that memo but keeps, to the end of the build, the output it installs as the patch
base (owners only P has at publication: procedure code and debug words 56 MB, retained inherited-field headers 41 MB, DMB
strings 32 MB, composition plan 17 MB, list words 12 MB, procedures 12 MB, classes 9 MB, cache batch descriptors 25 MB) plus about
0.3 GB the census does not name. After `publication.ready` P then encodes and writes the 135.5 MB base
(`variant spill: stored the base of this whole compile`) while all of that is alive: P's process peak (release 6.54 GB against
5.71 GB) is at that point. The way to remove it: store the base from what the base needs alone (release the request's other
owners, the frontend, the procedure memo's units, before `spill_patch_base_of_new_text` encodes), or encode the base
incrementally into the file instead of one 135 MB buffer. Both are in the base-store path (`request_runner::run_build_one_shot`,
`RetainedGeneration::spill_patch_base_of_new_text`), which the patch-pass lane is also changing; not done here.

## A changed resource file patches (lane `compiler/patch-pass-proportional`, 2026-11-29; item 1a of the worktree-switch work)

Before: `retained_output::admit` declined the whole incremental output on any non-text difference
(`input_snapshot::non_text_difference_with`), so a changed icon or sound was a whole compile (105,883 bodies relowered).
A resource is linked by its content key (`dm_link::Key::Resource`) and the resource table is numbered in key order (no
explicit order: the sorted-key fallback), so a changed file takes another key and another index, and every resource between
its old and its new index moves by one. Code holds indexes, so no body needs relowering; the patch is a rename and a
permutation (`retained_output_resources.rs`):
- **Classification.** `InputSnapshot::non_text_content_changes` lists the non-text files whose content changed when nothing
  else differs (same files, generated outputs and, when the archive changed, folder listings and negative lookups). Each
  must be an archived resource (its file is in the request's alias roster, `assets::ResourceProjection::roster`: alias, file
  and content key per archived alias in archive order, stored with the base and in its spill file, spill version 4); a
  `.dmm` declines as "map changed", a `.dmf` as "included skin changed", any other file as "included file changed". The
  roster must be the base's (same aliases, files, order), and the contents must pair one to one: two aliases that shared a
  content and no longer do, or the reverse, change the number of resource rows and decline.
- **Answers.** `QueryDb::prove_facts_except`: the declarations and the answer world are the base's (so every answer they
  determine is equal), and each stored resource search answers as it did or with the renamed content of the same file (the
  recorded hash is checked against the paired old content). The admitted changes come back as a changed-answer set
  (`ChangedAnswers`: query, recorded hash, current hash), the shape the per-world answer roster will hand over.
- **Link.** `LinkTables::with_resources` binds the new keys, takes this request's resource contents and moves every resource
  index to the fresh order of the new key set (the base's table must have been in the fresh order of the old set). A
  retained initializer whose symbolic code links a renamed resource declines (`PositionedCode::reads_resource`): it names the
  old key.
- **Image.** On the model path, `Dmb::remap_resources` renumbers every resource reference (typed values in code rows, class
  value lists, Variables records, the class icon, the world's client script files and skin, and a list row nothing references
  that reads as a value list naming a resource: a fresh build writes such dead rows too, with current indexes, e.g. a builtin
  override list `mouse_drag_pointer = 'x.dmi'` no class points at on the production tree) and the resource rows are
  replaced by this request's; every relinked row is written, since a row equal to the old one may hold an old index. The
  `.rsc` is the request's own archive.

Fixed on the way (a master bug): the whole initializer stage was reused by its key (policy, engine, search context,
declaration inputs, answer version), but initializers resolve resources through the static resolver, not the answer table,
so a changed resource that a class initializer links (`var/list/icons = list('c.dmi')`) left the key unchanged, the stale
initializer code linked the old key and the compile failed (`Linking(Link(UnknownReference(Resource(..))))`). The key now
also hashes the archived resource contents (`NonTextOutputStage::resource_contents`).

Tests: `resource_patch::a_changed_icon_or_sound_patches_and_equals_a_fresh_compile` (icon, body edit, sound, second icon,
both reverts; hot daemon; each byte-identical to a fresh `--no-cache` compile), `a_changed_icon_patches_a_restored_base_and_a_one_shot_base`,
`resource_changes_that_are_not_a_rename_compile_whole_and_correctly` (split and merged shared content),
`a_changed_resource_that_a_retained_initializer_links_compiles_whole` (fails without the stage key fix),
`dm_link::tests::renamed_resources_take_the_fresh_order_of_the_new_key_set`. The restored-base release test now declines
on a split shared resource (a plain resource change patches).

## Feasibility: several worktrees compiling at once on the shared root (plan, 2026-11-29, lane `compiler/patch-pass-proportional`; slices 1-3 built 2026-11-30, next section)

**What serialises today.** Not only the junctions. `tools/build/lib/compile_root.ts` holds the root's machine slot because its
links name one worktree, and behind the root the daemon keeps one `Slot` per session key (the root directory, engine,
bootstrap: `daemon/service.rs`), whose `request_serial` and `host` mutexes admit one request at a time. Per-root state a second
concurrent request for another worktree would corrupt or contend on, all inside that one `BuildHost` (`runner_host.rs`):
- the answer table (`QueryDb`): one open request, one bound (tree, world) stamp, one published marking and drop counter;
  `prove_against_base`, `marks_stand` and `answers_generation` all assume a single writer;
- the composition generation (`RetainedGeneration`): one pending attempt, one patch slot (base, link tables, image), one
  publication, one spill target and restored-base marker; the live base is swapped by text key (`restore_patch_base`);
- the retained front end (the `RetainedSemanticTree` entry, the plan and expansion memo, the prepared-source owner and its
  stamps), and the startup, ABI (`AbiArtifacts::proven` rows), initializer, map, class-projection, required-type,
  link-binding and stage-reuse artifacts, each held for one current digest; the variant stash (up to 3 variants);
- the resident procedure memo and its request lease (publishing a lease evicts what the request did not claim);
- the filesystem watcher marks and `watched_sources`, the deferred cache batch (`LazyDisk`: one flush per cache root), the
  root's published pair store and output files (`<root>/<variant>.dmb`, copied back to the worktree), the session records;
- outside the daemon: the root's links and copied root-level files, and `SLOTS_DM_COMPILE=1` machine-wide.
The analyzer model is per worktree (`tools/analyze` runs in the checkout), not per root.

**Candidates.**
- **(c) One session per worktree, sharing what is content-keyed (cheapest; most of it exists).** The daemon already runs
  sessions of different roots concurrently and shares daemon-wide owners between them (engine payloads, executor pools,
  procedure code, the `SharedStore` answer values and leaf proofs, output images), and most disk tiers are keyed by content or
  project-relative identity (lowering, ABI, initializer, tree, expansion records). Give each worktree its own root (a root per
  worktree instead of per variant, or no root: the request names the worktree, see (a)), and make the remaining path-keyed
  disk tiers project-relative so a worktree's first compile restores what another worktree stored: the variant spill key
  (it hashes the project path), the whole-build session records, and the prepared-input tier (keyed by path and stamp; it
  needs a content-hash fallback, since another worktree's file has another identity and mtime). Measured 2026-10-27 on the
  identical-worktree probe: a second worktree session added 1.24-1.39 GB to a 4.8 GB game session, so about a quarter of a
  session is per-view and three quarters is shared or shareable. On today's ~6.9 GiB steady state that suggests about
  1.7-2 GB per extra worktree; to be measured again first (most stores added since then are content-keyed).
- **(b) One session, one view per worktree.** Split `BuildHost` into the worktree-independent stores (shared, content-keyed,
  read-mostly) and a view (answer-table overlay, generation and patch base, retained front-end entry, prepared-source owner,
  watch marks, artifact digests); each view single-writer, views concurrent. This is (c) plus layers 2 and 3 of the key-pool
  plan in `incremental_core.md` (answer slots and derived tables shared per tree digest), which is where the per-view cost
  above lives. Same parallelism as (c), more work; worth it only if the per-view memory measured under (c) is too high.
- **(a) Real paths, root-relative identity, no junctions.** Both (b) and (c) need it for the disk tiers; it also removes the
  links and the copy-back (outputs go straight to the worktree). On its own it does not remove the single session.

**Proof rule, eviction, CPU.** Each view keeps its own patch base and history, so the byte-identity invariant holds per view:
a view's output equals a fresh compile of that worktree under today's rules. New: a test running two requests on different
views concurrently, each byte-identical to its fresh compile; shared stores stay content-keyed (found by the digest of their
inputs, never as "the current" value). Eviction under the 8 GB limit: shared stores count once; the least recently used view
goes first (store its base to disk, then drop it), never a view with a request running; a shared store goes only when no
view reads it. CPU: the executor pools are daemon-wide, so concurrent compiles share the same 8 worker threads; throughput
stays at the machine budget and each compile is slower. A hot body edit is mostly program-sized passes with little
parallelism, so two or three overlap well; whole compiles contend. The machine slot and the daemon's admission permits must
allow 2-3 compiles at the same thread cap.

**Slices.** 1 (gives parallelism first): a compile root per worktree (or the request's real worktree path) and the DM compile
slot and daemon permits raised to 2-3; concurrent sessions already work. 2: project-relative keys for the variant spill, the
session records and the prepared-input tier (content fallback), so a worktree's first visit restores another worktree's
state instead of compiling whole. 3: measure the memory per extra worktree on the identical-worktree probe and set the
per-view eviction order and budget. 4, only if 3 says so: the view split of (b).

## Several worktrees compiling at once: built (lane `compiler/concurrent-compiles`, 2026-11-30; slices 1-3 of the plan above)

**Slice 1: a root per concurrent compile, the slot raised.** Not a root per worktree: a pool of roots per root key, one per
machine-wide `dm_compile` slot (`tools/build/lib/compile_root.ts`). A native compile takes a `dm_compile` slot first, and slot N is
root N (`<key>` for 1, `<key>-rN` beyond, link suffix last: `fluffstation-l1`, `fluffstation-r2-l1`), so `SLOTS_DM_COMPILE` compiles run
at once, each in its own root and hence its own daemon session (the daemon already ran sessions of different roots concurrently).
Each root still takes its own `dmb_root_<name>` slot (capacity 1), which is what a compile from before the pool takes, so an older
lane never shares a root with a newer one, and holding `dm_compile` while waiting for it cannot deadlock (an old caller holds no
other class). A pool and not a root per worktree because the daemon's 8 GB budget keeps one session resident (below): a root per
worktree would mean one session per lane, all but one evicted. The slot a compile takes is the free root used most recently
(`rootPreference`, a `<roots>/<name>.last-compile` marker beside the root: never inside it, where a new name changed the root's
folder listing and declined the next patch), because the budget releases the least recently used idle session; the slot layer
gained an `order` option for this (`machine_slots.ts` `SlotOptions`, `slotOrder`), and a queue entry name carries a per-process
sequence so two waits of one process stay apart. Daemon admission (`daemon/service.rs`, `soft_memory.rs`):
- **Memory, counting the running builds.** A build is admitted only while free memory minus what the running builds are still
  expected to add (`InFlight::outstanding`: the sum of their expected growth less what the process grew since the earliest was
  admitted) covers its own expected growth on top of the 12 GB reserve; the check and the claim (`MemoryClaim`, held until the build
  ends) are atomic, so two requests arriving together cannot count the same free memory. With a build running, a request that does
  not fit waits for it (logged every 30 s) instead of being admitted after 300 s; with none running it is admitted anyway (the old
  progress rule). Before, two compiles admitted a second apart both saw the same free memory.
- **Workers unchanged.** At most 3 builds and 8 workers daemon-wide; a client asks 4 (`DMB_WORKERS`), so two compiles run at full
  width and a third waits in the daemon for workers. That is the queue a third concurrent compile meets (see the table).
- **Eviction.** A session with a build running is never released (unchanged: an `Arc` held by the request); a session released for
  the budget or for memory now stores its patch bases first (`store_and_drop`; a base already stored is not written again), so its
  next compile restores and patches instead of compiling whole.

**Slice 2: project-relative identity, so a root's first build patches another root's base.** Three things tied a stored base to its
root's directory: the variant spill key hashed the manifest path (`variant_spill::key` now hashes the manifest's name: every root of
a project, and a worktree compiled in place, is one variant), the program text key and every body digest hashed absolute file paths
(`SourceShape::capture`, `body_shape` now hash the path relative to the project, the directory of the shallowest `.dme`: the game
includes `code/genesis_call.dme`), and the non-text input comparison compared absolute paths (`InputSnapshot::non_text_content_changes`
compares paths below each snapshot's project relative to it when the two projects differ, and as they are outside it). Since two
sessions now write one variant file, a session re-reads its header before skipping a store. The declines for a stored base of other
text, for differing generated outputs and for a differing folder listing name what differed. Not done: the whole-build session
records and the prepared-input tier stay keyed by path and stamp, so a root's first visit re-prepares its inputs (6,865 files, about
3.4 s) and takes its front end from the stored tree; the one-shot plan/expansion work of lane `compiler/one-shot-stored-plan` is the
next cost there.

**Slice 3: memory per extra session, eviction order.** Measured below: a second session resident beside the first adds 1.5-2.4 GB at
peak (the shared store holds the rest), so two or three sessions peak at 8.2-10.0 GB private against 7.2-8.1 GB for one, and free
memory stayed at or above 16 GB (reserve 12 GB). The budget (8 GB, unchanged) is honoured at rest: after a concurrent batch the
least recently used idle session is stored and released (the `evicted:memory-budget` misses below), the most recently used root
keeps its session, and the next compile takes that root first. Eviction order is what the plan asked: never a session with a
request running, the least recently used idle one first, its base stored before it goes. Slice 4 (one session, a view per worktree)
is not needed for these numbers: it would only pay if a view cost well under the 1.5-2.4 GB an extra session costs now.

**Tests.** `daemon::service::tests::six_session_contract::concurrent_roots::two_roots_compiling_at_once_publish_their_serial_outputs_and_a_cancelled_one_poisons_nothing`
(two roots through the real request handler, both admitted at once (`running == 2`) before either builds; initial, body edit and
append revisions each byte-identical to the same builds one after the other in a second daemon and equivalent to a fresh compile;
root 0's request is held at its host and superseded (cancelled) while root 1 builds; root 1 and root 0's next build equal the
serial daemon's; every wait bounded, permits and workers back to 0),
`variant_spill::a_second_compile_roots_first_build_patches_the_base_another_root_stored` (one cache root, outputs in the roots, a
nested `.dme`: root 1's first build restores and patches root 0's stored base, equivalent to a fresh compile of root 1; root 0 still
patches its own live base), `soft_memory::adaptive_tests::running_builds_reserve_what_they_have_not_grown_yet`,
`variant_spill::tests::keys_separate_manifests_defines_and_policies_not_directories`; `compile_root.test.ts`: two worktrees take two
roots at once, each a view of its own worktree, a third waits until one frees, the marker lives beside the root. `cargo test -p dmbc`:
1170 pass; `bun test lib/compile_root.test.ts lib/machine_slots.test.ts`: 26 pass; `machine_slots.sh selftest`: ok.

**Proof on the real project** (production `fluffstation.dme`, release build, private daemon namespace and roots): pool-c1 compiled whole
in root 1; then pool-c2 in root 1 and, at the same time, pool-c1 with a body edit in root 2 (its first visit, a new session): root 2
restored root 1's stored base ("restored the stored patch base of this program text"), patched 1 body, 32.3 s (the whole compile was
73.7 s), and its `.dmb` and `.rsc` are byte-identical to a fresh `--no-daemon --no-cache` compile of the same tree (`dmb-equiv --all`
EQUIVALENT). Before the shallowest-manifest fix the same run declined on the restored base ("goodies_lefthand.dmi roster"), compiled
whole, and was byte-identical too: the outputs carry no root path.

**Measured** (2026-11-30, release `6643ebc8b6`, production `fluffstation.dme` with `-DCBT` through `tools/build/e2e_compile.ts`, three
worktrees pool-2, pool-c1, pool-c2 on one commit, a fresh private daemon, warm disk cache, 4 workers per compile, one sample per row;
the machine was shared with the user's desktop session and another lane, CPU load 50% before the run, so read the ratios). An edit
is a one-line body change in each worktree, a whole compile an added type in each. "Serial" is today's behaviour: one root, the
three worktrees one after the other (each a worktree switch: a patch where the trees' non-text inputs agree, a whole compile where
they do not, as between lanes). Walls are per compile, client side (slot wait included); peak is the daemon's private bytes.

| Run | Compiles | Wall each (s) | Batch wall (s) | Serial batch (s) | Peak private (GB) | Min free (GB) |
|---|---|---|---|---|---|---|
| serial, edits (2 rounds) | 3 | 32.2, 31.8, 38.5 / 32.0, 29.2, 42.9 | 103.5 / 104.9 | - | 7.25-7.53 | 25.0 |
| 2 edits at once (2 rounds) | 2 | 32.4, 20.1 / 9.2, 17.9 | 32.8 / 18.8 | about 64 | 8.16-8.57 | 26.2 |
| 3 edits at once, 3 slots (2 rounds) | 3 | 39.2, 55.3, 91.2 / 13.4, 45.1, 90.2 | 92.1 / 91.4 | about 104 | 9.17-9.47 | 24.3 |
| 3 edits submitted, 2 slots | 3 | 37.7, 56.8, 79.3 | 80.4 | about 104 | 9.18 | 25.0 |
| serial, whole | 3 | 61.2, 74.4, 61.1 | 198.0 | - | 7.97-8.09 | 23.6 |
| 2 whole at once | 2 | 53.2, 56.5 | 57.8 | about 136 | 9.62 | 16.0 |
| 3 whole at once, 3 slots | 3 | 47.5, 59.5, 118.5 | 119.9 | 198.0 | 9.30-9.58 | 17.3 |
| 3 whole submitted, 2 slots | 3 | 57.7, 73.2, 105.4 | 106.8 | 198.0 | 9.62-10.01 | 25.0 |

An earlier run of the same matrix on the slice-1 build (one sample, a lighter load, my own cargo build overlapping two rows): serial
whole 23.0-27.5 s each (78.6 s for three), two at once 35.8 s for two (1.4x), three at once 79.1 s (no gain); edits 75.9 s for three
serial, 34.4-48.6 s for two at once, 35.2-50.2 s for three at once.

Reading: two compiles at once cut a batch to 0.3-0.5 of serial for edits and to 0.4-0.7 for whole compiles. Besides the overlap,
each worktree tends to keep a root, so fewer compiles are worktree switches (the 9.2 s and 17.9 s round patched in both roots). A
third concurrent compile adds nothing: at 4 workers per compile the daemon's 8 workers admit two, so the third waits in the daemon
(its wall is about the other two plus its own compile) and holds a third session's memory meanwhile; with 2 slots the same third
compile queues for a slot instead and the batch is as fast or faster (80.4 vs 92 s edits, 106.8 vs 119.9 s whole). Memory stayed in
bounds in every row (peak 10.0 GB, free at least 16 GB against the 12 GB reserve), and the daemon runs below normal priority as before.

**Default: `SLOTS_DM_COMPILE=2`** (was 1; `tools/machine_slots.sh`, `tools/build/lib/machine_slots.ts`, AGENTS.md,
`doc/rewrite/agent_workflow.md` section 10). Two because the second compile is where the measured throughput is, a third is queued by
the daemon's worker cap anyway and costs another 1.5-2.4 GB at peak on the user's desktop. Raising it pays only together with more
daemon workers or fewer per compile, which this lane did not change.

**What remains.** Path-keyed session records and the prepared-input tier (a root's first visit re-prepares its inputs: a content
fallback, slice 2 of the plan, not done); root preference by worktree as well as by recency (a worktree that comes back to the root
it last used patches without a switch; with one resident session under the budget recency wins today); slice 4 only if the per-session
cost must fall below the budget.

## CPU of a one-shot whole compile, stage by stage (2026-11-29, lane `compiler/one-shot-frontend-disk`)

Release build `67ad016867` (master `b41fd0aa3a` plus the attribution below). The run is `dmbc compile fluffstation.dme
--no-daemon --progress --workers 8`, a declaration edit (one added proc, so new program text and a whole compile) through the
default one-shot host (patch-capable since 2026-11-29), with a warm disk cache, 8 rayon threads and `.measure-lock` held.
The machine was saturated: CPU load 63-99% before each sample, with 4-11 rv-cli processes running, so CPU is the figure to
read. Each of the three samples is an untraced run (process CPU, user and kernel time) followed by a traced run
(`--trace` at one fixed path; the stage table).
- **Untraced process CPU: 81.9-83.8 s** (user 68.0-70.8 s, kernel 13.0-14.4 s), wall 49.1-50.5 s (one 178.8 s sample at 99%
  load stalled), peak private 5.84-5.87 GB.
- **Traced: 116.1-117.7 s** (user 88.3-89.4, kernel 26.7-29.3). Tracing costs about 34 s of CPU: the Chrome writer (5-7 s), the
  per-item spans (105,883 units times several items) and about 14 s more kernel time. So the traced stage CPU overstates
  every stage that runs per-unit items (lowering, ABI). The shares are the reading.

Attribution (added here): the tree encode thread and the base store now run as stages. Rayon's global pool threads are
named under `--trace`, and a traced run prints every live thread's CPU by name (`native thread cpu:`,
`dm_profile::thread_cpu`). Worker CPU outside stages is the `dm-build-N` threads' CPU minus the CPU of their outermost
spans in the Chrome trace.

| Stage (traced, 3 samples) | CPU s (range) | share | main-thread wall s (untraced) | threads (CPU / wall) | redone although its inputs did not change? |
|---|---|---|---|---|---|
| process start, CLI, profiler setup | 0.1-0.3 | 0.2% | (in the next row) | 1 | no |
| stored-record checks (4 records: decode, 10,767 files, 1,689 folders, 13,824 negative probes) | 1.7-3.2 | 2.0% | 2.7-4.3 (with start) | 1 | yes: proves every stored record against every input, though a declaration edit serves none of them |
| input scan (6,921 prepared inputs from disk, 2 read; lexical restore) | 1.2-1.6 | 1.2% | 0.8-1.2 | 1-2 | partly: validation per file is required, re-preparing unchanged text is not |
| file reads, all stages (cache segments, resources) | 3.2-4.1 | 3.2% | (inside stages) | 8 | mostly yes (cache records of unchanged units) |
| front end: plan | 1.2-1.5 | 1.2% | 1.06-1.08 | 1.3 | yes (only the edited file's directives changed) |
| front end: expansion | 3.3-3.6 | 3.0% | 0.95-1.0 | 3.5 | yes (per-region records from disk, joined again) |
| front end: declaration parsing | 3.7-4.3 | 3.4% | 1.7-2.3 | 2 | yes for every chunk but the edited one |
| front end: tree resolution | 4.5-5.4 | 4.2% | 3.9-5.7 | 1.1 | required: new declarations mean a new tree (a rebuild with no predecessor in a new process) |
| front end: indexing, callable roster, other | 1.8-2.0 | 1.7% | 0.4 | 4 | yes |
| source checks, handoff | 0.3-0.4 | 0.3% | 1.5-4.0 (with source shape) | 1 | no (memo seeded from disk) |
| resources and maps | 4.3-4.4 | 3.7% | 6.8-7.1 | 0.6 | yes: resource capture and validation of unchanged assets |
| startup capture | 2.0-2.3 | 1.8% | 1.5-2.2 | 1.2 | mostly (6,202 static-bearing bodies recaptured) |
| ABI preparation (105,883 units, all `changed_layouts`, all receipts replayed) | 21.9-23.0 | 19.1% | 2.3-3.0 | 8 | mostly yes: a new answer world asks every unit again, though one proc was added |
| initializers (197,154 recomputed, 0 hits) | 7.7-8.5 | 7.1% | 3.7-4.5 | 2 | yes: nothing is reused across a declaration edit |
| lowering: 105,882 disk hits, 1 lowered | 26.9-30.2 | 24.2% | 5.6-6.3 | 5 | yes: all of it is admitting unchanged records. Item wall shares: read replay 50%, lookup and decode 22%, ABI key 16%, resident check 12% |
| linking | 3.7-4.2 | 3.4% | 3.1-3.2 | 1.3 | required (table assignment over the whole program) |
| composition and encode | 3.0-3.5 | 2.9% | 3.7-4.2 | 0.9 | required for a whole compile |
| publication (.dmb 74 MB, .rsc 217 MB, install) | 0.5-0.6 | 0.5% | 0.66-1.1 | 1 | required (the whole pair is published) |
| finalization, cache batch (published in place) | 0.8 | 0.7% | 0.8-0.9 | 1 | required (new records only) |
| main-thread glue (`build`, `request.compilation` exclusive) | 2.0-2.1 | 1.8% | - | - | - |
| other small stages | 0.7-0.9 | 0.7% | - | - | - |
| report, base store (135.5 MB spill) | (in `one_shot.base_store` and the unnamed threads) | - | 1.6-1.7 | 1-8 | required once per new program text |
| compiler workers outside stages (idle spin, unstaged work), 8 threads | 1.0-1.3 | 1.0% | - | - | - |
| rayon global pool, 8 threads (`par_iter` outside the build executor: preparation, digests, spill parts) | 5.8-6.2 | 5.1% | - | - | mixed |
| trace overhead (Chrome writer, memory sampler) | 5.2-7.1 | 5.1% | - | - | tracing only |
| main thread outside stages | 0.2-0.3 | 0.2% | - | - | - |
| **unattributed** (threads that exited before the profile ended, process exit) | 2.7-2.9 | **2.4%** | - | - | - |
| total (process CPU, traced) | 116.1-117.7 | 100% | 46.5-60 (traced wall) | | |

What a declaration edit truly requires is the new tree (about 5 s), linking, composition and publication (about 8 s): roughly
15% of the CPU. The rest re-derives facts whose inputs did not change. Three items stand out. Admitting 105,882 unchanged
lowering records costs 24% of the CPU, and half of that is replaying their recorded reads. Asking all 105,883 ABI units again
costs 19%: a new answer world invalidates every receipt, though the edit added one uncalled proc. Initializer classification
reuses nothing (7%). Allocator and free cost is not a separate line: the process frees nothing at exit (the host is left to
the exit), and frees during the build are inside the stage that drops the value. Kernel time is 13-14 s of 82 s untraced
(16%), mostly page faults on newly allocated memory and mapped cache segments.

Cold whole compile (1 sample, empty private cache `DMB_CACHE_DIR`, the same binary, load 67%, traced): 192.4 s CPU (user
140.3 s, kernel 52.1 s), wall 156.5 s, peak 4.57 GB. Lowering 59.6 s (31%; 105,883 lowered, 0 disk hits), ABI 22.9 s (12%),
declaration parsing 12.6 s, initializers 13.8 s, finalization 15.9 s (8%: publishing about 1.8 GB of new records in place,
main thread 30.5 s wall), expansion 6.5 s, file reads 7.6 s, tree 5.3 s, rayon global 6.2 s, trace overhead 9.4 s.
Unattributed: under 1% (by the same accounting).

## Worktree switches between declaration sets (lane `compiler/patch-pass-proportional`, 2026-11-29; item 2 of the worktree-switch work)

The measurement on master `19e3007e2d` (shared root, identical icons, a fresh daemon per variant) found no whole compile after
the first build: the "104857 bodies changed (limit 4096)" whole compile is gone. It came from line endings, not declarations:
`BodyShape::digest` hashes the expanded body text, and a CRLF checkout and an LF checkout of the same tree had equal program
text keys and equal body rosters but every body digest different, so the plain path saw every body changed. Since CRLF and
LF checkouts share one declaration identity and lease rewrites CRLF copies to LF (master `d4a68310db`, `f4c803f3ab`), the
bodies of equal trees are equal again. An added proc between worktrees takes the appended-callable path (`retained_output_append.rs`).

Which switches patch (hot session, lane A and lane B alternating, each with its own body edit, every output equal to a
fresh compile; `declaration_switch::switches_between_declaration_sets_patch_on_each_lanes_stored_base`): before this change,
added global proc and added type proc `[whole, patch, whole, patch]`, removed proc `[patch, whole, patch, whole]`, added
type, changed parent and edited default patched both ways. The direction that patched was the append (or the numeric default
edit), which moves the live base to the other program text without storing the base it leaves; the way back then found no
stored base of its text and compiled whole, every time. A patch that changes the program text now stores the base it
replaces under that base's own text (`RetainedGeneration::left_base`, then `spill_replaced` on its helper thread, as a whole
compile's replaced base already was), so the way back restores it (`restore_patch_base`) and patches: all six kinds patch
in both directions.

A fresh daemon's first build of a declaration set with no stored base of its text compiles whole although the variant file
holds another set's base ("stored patch base found ... no retained output"): `restore_patch_base` restores only a base of the
request's own program text and declaration identity, and the paths that admit another text (the appended callables, the
numeric default edits) are computed by the front end relative to the tree it built before, which a new process does not
have. Using the stored base of another declaration set needs that tree too (the stored tree of the base's skeleton,
`frontend_tree_disk`, as the predecessor of the change set): done in the next section. After that one whole compile the base of the new
text is stored and every later switch to it restores it.

## A new process patches another declaration set's stored base (lane `compiler/patch-pass-proportional`, 2026-11-30; end of item 2 of the worktree-switch work)

Before: a fresh daemon's or a one-shot compile's first build of a declaration set with no stored base and no stored tree of
its own text compiled whole, although the variant's spill directory held the base of another declaration set (lane A's) and
the cache held lane A's front-end tree. Now:
- **Trees by identity.** `FrontendTreeDisk::store` stages, beside each tree (stage 14, keyed by its skeleton rows and engine),
  an alias record keyed by the tree's declaration identity whose payload is the tree's key; `load_by_identity` follows it
  (`StoredTrees` gained both). A spill header records its variant (`Header::variant`, spill version 5) so
  `variant_spill::of_variant` lists the variant's stored bases, newest first.
- **Predecessor.** Before the front end runs, the request hands the semantic state the declaration identities of the
  variant's stored bases (`RetainedGeneration::stored_declaration_sets`, `RetainedSemanticTree::hint_predecessors`). A state
  with no entry whose own rows have no stored tree restores the first hinted tree stored (`restore_predecessor`:
  `tree_codec::decode_standalone` rebuilds the stored leaves with their meanings, the identity must match, the entry is
  materialized) and keeps it as its entry instead of dropping it. The request's tree is then derived from it by the ordinary
  update, splice or rebuild path, exactly as in a session that built lane A, so `appended_callables().from_identity` (and
  `default_edits`) name lane A's tree. A tree derived from a predecessor is not stored (only trees built without one are).
- **Base.** When no base of the request's text is stored and the edit is relative to a predecessor tree, admission restores
  the variant's stored base built from that tree (`restore_patch_base_of_tree`, by `Header::declarations`), and the appended
  path admits on it as it does on a live base.
Soundness: the predecessor is the tree a session that built lane A held (it was built without a predecessor, and the stored
form decodes to it field for field); every later step is the hot session's. The appended path's output is dmb-equiv
EQUIVALENT to a fresh compile, not byte-identical (as on a live base); numeric default edits still decline on a restored base
(the expanded program text is not stored), and removals, added types and changed parents still compile whole (no path admits
another text for them).

Tests: `declaration_switch::a_new_process_patches_another_declaration_sets_stored_base` (lane A whole in one daemon, lane B
with a body edit in a new daemon and in a new one-shot process; added global proc and added type proc patch in both, every
output equal to a fresh compile; the report lists the other four kinds, which compile whole and correctly),
`tree_codec::tests::a_hinted_predecessor_of_other_rows_is_restored_and_the_edit_is_computed_from_it` (standalone decode equal
to the built tree, every truncation an error, the appended edit from the hinted tree equals a fresh build, an unknown hint
builds and stores as before). Two tests whose subject is a whole compile now edit a type instead of adding a proc
(`a_one_shot_edit_patches_the_base_an_earlier_one_shot_stored`,
`a_crlf_checkout_with_a_continued_string_initializer_compiles_to_its_lf_twin`). `cargo test -p dmbc -p dm-tree`: 1167 + 329 pass.

Measured, production tree (`fluffstation.dme`, release, one-shot `--no-daemon --workers 8`, private `DMB_CACHE_DIR`, one output
directory as a worktree has, one sample each on a shared machine): lane A cold whole compile 47.1 s (stores tree 102 MB and
base 135.8 MB); lane B = one appended global proc. Before (inherited HEAD `b2ec6981f2` build, same warm cache copy): whole
compile, 80.9 s wall. After: 18.1 s wall: predecessor tree restored in 0.56 s (441,924 meanings decoded), splice dirty=1 in
0.08 s, base restored in 0.79 s, 1 callable appended, 1 body lowered, admit and patch 2.2 s. Output: `.rsc` byte-identical to a
fresh `--no-cache` compile, `.dmb` `dmb-equiv --all` EQUIVALENT (also with `--strict-order`). Not stored after such a patch:
lane B's own base and tree, so the next new process of lane B restores lane A's again (the same path, not a whole compile).

## The directive plan from disk (2026-11-30, lane `compiler/one-shot-stored-plan`; step 3 of "Plan: the front end of a new process from disk")

**Where a one-shot body edit's wall goes (before this change).** Release build of master `28cc06028c`, `dmbc compile
fluffstation.dme --no-daemon --progress --workers 8`, `DMB_TIMINGS_DETAIL=1`, numeric body edits in `code/content/admin/topic.dm`,
the user's machine loaded (CPU 34-93%). One sample (11.8 s in the request, 13.3 s process wall; the other two 13.9 and 14.8 s):

| Stage | s | sized by | lane |
|---|---|---|---|
| process start, exit, cache budget pass (outside the request) | 1.0 | program | |
| stored-record checks (2 records, 10,767 files, 1,689 folders, 13,824 negative probes each) | 1.13 (0.83-2.59) | program | `compiler/patch-pass-proportional` |
| input scan (6,921 prepared inputs from disk) | 0.44 | program | |
| front end: plan 0.54, expansion 0.68, declaration parsing 1.01, tree restore 0.96, callable roster 0.11, source index 0.09, other 0.1 | 3.49 | program | this lane |
| front-end handoff (source checks 0.33, source shape) | 0.41 | program | |
| captured facts | 0.16 | program | |
| resources and maps | 1.46 | program | |
| early admission (the proofs again) | 0.24 | program | `compiler/patch-pass-proportional` |
| startup capture (6,202 static-bearing bodies) | 0.86 | program | `compiler/patch-pass-proportional` |
| ABI preparation (105,882 units, waves 1.7) | 2.09 | program | `compiler/patch-pass-proportional` |
| base restore (74 MB), admit, lower one body, splice | 1.15 | base program-sized | `compiler/patch-pass-proportional` |
| publication | 0.44 | program | |

Largest non-proportional costs, in order: the front end (3.5 s, of it 2.2 s plan, expansion and declaration parsing), ABI
preparation (2.1 s), resources and maps (1.5 s), stored-record checks (1.1 s, and again in early admission), process start and
exit (1.0 s), startup capture (0.9 s), base restore (0.9 s). Nothing in this lane's reach is clearly larger and tractable than the
front end, so plan step 3 was done as asked, the plan first.

**What landed.** A request whose semantic state remembers no frontend (every one-shot compile, a daemon session's first request)
restores the newest stored directive plan of its project and compiler image (`dm_preprocess::regions::restore_plan`, cache stage 17)
and plans from it with `plan_regions_after`: the patch of `plan_patch.rs`, given the changed files directly instead of asking the
provider's `changes_since` (a revision of another process means nothing here). If the patch declines (the manifest changed, a
changed file read twice, a subtree that ends in another state), the ordered pass adopts from the restored plan as from a retained one.
- **Encoding** (`plan_codec.rs`): everything the plan holds except the source texts; for each file its text digest (xxh3-128) and
  length. Macro environments are one table, deduplicated by (length, fingerprint) and ordered by where the pass first holds them,
  each a delta from the one before (`MacroEnvironment::changed_bindings`, which skips the persistent map's shared nodes); decoding
  applies the deltas (`with_bindings`), so the restored snapshots share unchanged nodes as the pass's own do, and each decoded
  environment's length and fingerprint must equal the stored ones. Segments are runs of prepared line indexes of their region's
  file (`SegmentLines::index_runs`). The production plan is 6.67 MB (5,397 environments, 15,460 regions, 6,922 files).
- **Validation.** Restoring takes each file's text, line starts and prepared lines from the request's provider when its digest and
  length are the stored ones. A file whose text differs (or that the provider does not serve prepared) is left out of
  `source_texts`, its regions keep spans and effects but no segments, and it is in the restored plan's `changed` set. The patch
  plans exactly those files' subtrees again; the ordered pass never adopts a subtree that read one (its text is not in the plan) and
  never matches a region of one (`match_fresh_regions` now requires the previous plan to hold the region's file). The include path
  of a directive is a pure function of its operand (no probing), so the texts of the files a plan read are all it depends on.
- **Key and choice.** The lookup key is the project manifest and defines (`stored_plan_key`), hashed with the compiler image (a
  plan another planner made is never a base). Plans accumulate under the key, one per new program text a process plans, until the
  cache's size and age caps evict their segments (`tools/ci/disk_budget.toml`, `[cache.dmbd]`); a 24-byte pointer record per plan
  (sequence, input digest) lets a lookup take the newest without reading the others, and the plan itself is keyed by its input
  digest. A plan whose input digest equals the restored one's is not stored again; otherwise it is encoded on a low-priority helper
  thread (0.29-0.45 s CPU) and staged with the request's cache batch, as the stored tree is. Off for `--no-cache` and verification
  captures.
- **Fixed on the way:** a patched plan that replanned nothing (a restored plan of exactly the current inputs) asked the request's
  capture for no file, and the source index was built from that empty capture ("include region lies outside captured source"); it
  now takes the plan's texts whenever the plan was patched (`rebuilt_files`). That error now names the region, file and captured
  length.

Tests: `a_stored_plan_restores_as_the_previous_plan_of_a_new_process` (round trip, byte-identical re-encode, digest; the ordered pass
and the patch from a restored plan for no change, a body edit, a nested define change and a manifest change; truncated bytes),
`a_stored_plan_patches_a_file_the_provider_only_reads`, and in dm-tree
`a_new_state_plans_from_the_newest_stored_plan_and_stores_each_new_one_once` (the whole frontend against one built without a store:
the same inputs, a body edit, the newest of two, a revert, an unreadable newest record passed over) and
`a_provider_without_prepared_sources_plans_everything_again`.

Proof (release, production tree, one-shot default host against a fresh `--no-daemon --no-cache` compile of the same binary, numeric
edits: prime, body, body, added proc, body after it, revert): `.dmb` and `.rsc` byte-identical at all six. Every step after the
prime restored the stored plan (1 changed file) and patched one subtree (`1 replanned, 15459 regions of 15460 copied`).
`DMB_FRONTEND_VERIFY=1` (the incremental plan against a full pass): equal at the six steps (dev-fast, an earlier build that adopted
through the ordered pass) and at two more body edits through the patch (release).

Measured (release, one binary; A = restore and store turned off by a temporary switch, which is master's behaviour; B = this
change; interleaved per edit, 8 workers, CPU load 34-71%):

| | A | B |
|---|---|---|
| directive planning | 0.551, 0.567, 0.580, 0.604 s | 0.139, 0.141, 0.141, 0.169 s |
| front end total | 3.20, 3.82, 3.86, 3.98 s | 2.88, 3.18, 3.29, 3.46 s |
| process wall | 13.3, 13.3, 14.2, 14.5 s | 12.4, 13.2, 13.6, 13.9 s |

The restore is 0.13-0.16 s of B's planning (decode 0.024, file comparison 0.037 (lookup 0.025, digests on 8 threads 0.004), the
environments 0.035, the rest 0.035); the patch itself is about 0.01 s. Wall differences beyond the planning are machine noise.

**Not done, and why.** The expansion (0.58-0.65 s) is not stored. `expand_regions_reusing` needs the previous expansion whole: the
joined text (about 90 MB), its origin rows and every region's receipt with its `ExpansionRecord`. Stored per process that is a
record of well over 100 MB written after every edit, and reading it back costs about what the stage costs now (the stage already
hydrates 15,460 per-region records from the disk memo and joins them in parallel). What would make it proportional is consumers
that do not need the whole joined text rebuilt: the declaration parser works on chunks of it (10,499 chunks: scan 0.35 s, fragment
inflate 0.39 s), the origin mapping on rows per region. Declaration parsing (1.0-1.3 s) has the same shape: its reuse path
(`RetainedDeclarations`, the carried-text chunk table) is keyed to the previous revision's text in memory. Both need the retained
declaration state on disk keyed by chunk content and the macro reads (item 3 of the plan above), not a stored blob.

## Why builds are slow in practice (lane `compiler/slow-build-causes`, 2026-11-30)

The complaint: a hot daemon body edit is about 4.6 s, yet most builds people wait for take 20-100 s. Classified from the records,
then reproduced by hand.

**Where the records are.** `E:/fluff-cache/dmb-daemon/compile-stats.jsonl` (every daemon compile since 2026-10-25; no rotation yet),
`lifecycle.log` (+ `.1`, the last three days only: it rotates at 1 MiB), the per-namespace `stderr.log` crash traces, and the
post-push check logs `E:/fluff-cache/health/log-*.log`. Lane focused-run logs are deleted when the pool slot is released. What the
records lacked: which process served a compile (the shared daemon, a private experiment daemon, a development build), how old that
process was, the admission wait, the stage seconds, and above all **one-shot compiles at all**: `focused_test.sh` and
`post_push_check.sh` export `NATIVE_NO_DAEMON=1` (user order, 2026-10-28), so every focused-run and post-push compile runs
in its own process and was never recorded. The 4.6 s figure never applies to them.

**Daemon compiles, 2026-11-16 to 11-30** (`compile-stats.jsonl`, unit-test and probe projects excluded): 601 compiles, 22,616 s;
249 over 20 s, 19,841 s. Almost all of them are compiler-lane experiments: the shared daemon registered three times in the
lifecycle log's window, the rest are private namespaces (`bsn-*`, `ab-*`, `memw-*`, `conc-*`, `dev-*`) and worktree-local
experiment roots.

| Cause (compiles over 20 s) | Count | Total s | Mean s |
|---|---|---|---|
| whole: no session (a new daemon process: new compiler image, idle exit, experiment) | 84 | 7,927 | 94 |
| whole: declaration edit or another declaration set | 27 | 2,375 | 88 |
| failed (error) | 5 | 2,110 | 422 |
| whole: non-text input differs (`icons/gen` content, resource folder listing; worktree switches) | 37 | 2,035 | 55 |
| patch, hot session (mostly worktree switches, dev-fast builds, concurrent compiles) | 40 | 1,618 | 40 |
| whole: session holds no patch base | 3 | 1,484 | 495 |
| patch after restoring a stored base | 32 | 1,216 | 38 |
| whole: session evicted for the memory budget | 11 | 556 | 51 |
| no-op answered slowly | 10 | 522 | 52 |

**One-shot compiles** (no record before this lane). The only history is the post-push checks, 2026-11-02 to 11-13 (537
compiles, each a new master commit): all whole compiles, p50 53 s, p90 92 s; 13 of them relowered every body (a new compiler
image: no lowering memo of that image), p50 92 s, p90 133 s. Since 11-13 the post-push check compiles nothing (since 11-28 its
`dmbc` build fails in the health worktree, a separate problem).

**The biggest cause: every compiler publish made every lane's next compile cold, and the prewarm meant to prevent that never
ran.** Everything a compile reuses from disk is keyed by the compiler image (`daemon::compiler_identity`, a hash of the
executable): the lowering, expansion and map memos (`memo_policy`), the stored patch base (`variant_spill::key`), the stored
directive plan and tree. 55 master landings in the two weeks changed the compiler sources (34 on 11-29 alone); 51 of them touched
pipeline code, so a narrower identity (docs, tests, daemon plumbing excluded) would have kept the image for 4. The prewarm on
publish (`tools/build/lib/dmbc_prewarm.ts`) stages the new compiler as a candidate and compiles once with it before moving
`current`, but `planPrewarm` skipped any caller with `NATIVE_NO_DAEMON=1` or `DMB_DAEMON_AUTOSTART=0` ("a prewarm would be one
whole cold compile thrown away"), and focused runs, which build and publish most compilers in their tool-prep step, set both:
all 537 post-push logs say `dmbc prewarm skipped: NATIVE_NO_DAEMON=1`, and no prewarm log exists in `E:/fluff-cache/dmb-prewarm`
(3-day retention). Its variant choice read only daemon records, which never held the test variant focused runs compile (the
`DEBUG` define is in `memo_policy`, so the production variant's lowering memos do not serve it). A one-shot compile is not thrown
away: its disk state is exactly what every later one-shot reuses.

**Reproduced by hand** (2026-11-30, master `0b2deb7c54`, the published compiler `0b80003bc06c44d0` minutes after it became
`current`; a focused run's compile: one-shot, `fluffstation.test.dme` with the test defines, 4 workers, in the worktree; the machine was
saturated by other lanes (CPU 100%, two cargo builds and a 3.6-core Python job), so read the ratios, one sample each):

| Compile | Path | Compiler total (s) | Lowering memo |
|---|---|---|---|
| first compile on the new image (what every lane's next focused run paid after a publish) | whole | 151.2 | 0 hits, 120,216 relowered |
| same image, then a body edit | patch (stored base restored) | 50.7 | - |
| then an added global proc | append patch (predecessor tree and base restored) | 62.2 | - |
| then an added type | whole | 94.1 | 120,215 hits |
| `build.sh prewarm --prewarm-variant=test` daemon-less, through the shared root | patch (base stored by the worktree's compile) | 34.9 | - |

The cold compile costs about 1.6x a warm whole compile and 2.4-3x a warm patch; with the prewarm, the cold compile happens once per
publish in the publisher's tool-prep step instead of once per lane. Hot-daemon timings do not apply to any of these.

**Fixed.**
- One-shot compiles are recorded (`request_runner::OneShotRecord`, only for a process the CLI started, never for in-process tests),
  and every record carries `origin` (mode `daemon`/`one-shot`, pid, namespace, provenance, compiler image id, process age, compiles
  the process served before), `admission_wait_s` (a daemon request's wait from arrival to admission, outside `seconds`) and
  `stages` (the `native stages:` seconds). The summary line names them (` origin=one-shot pid=... image=... age=...s served=N`) and
  `dmbc --daemon-stats` groups compiles by origin with the count of first compiles of their process. Old records still load.
  `compile_root.ts` logs the time a compile queued for its slots.
- Prewarm serves daemon-less callers: under `NATIVE_NO_DAEMON=1` it runs (the child build inherits the switch, so the warm-up is
  a one-shot compile that leaves the image-keyed disk state and no daemon); `DMB_DAEMON_AUTOSTART=0` still skips a daemon prewarm.
  The variant is the last recent compile served by a published compiler (records of private daemons and development builds are
  passed over), and a daemon-less caller with no recent record warms the test variant it is about to compile. The publishing lane
  waits for the warm-up in its tool-prep step (not counted against the focused-run cap); its own compile right after is a hit on
  the tree the warm-up compiled, while every other lane keeps compiling with the old, warm compiler until the new one is warm.

Tests: `compile_stats::tests::a_record_names_its_process_counts_what_it_served_and_keeps_its_stages` (origin, served counter,
stages per request, the line, an old record loads, round trip, summary by origin), `dmbc_prewarm.test.ts` (daemon-less callers
prewarm, the test variant by default, a recent record decides; private and development records are passed over).

**What remains, by size.**
- Per-tier code identity instead of the image hash, so a landing that does not change a tier's code keeps that tier's disk state
  (lowering memo keyed by the lowering code's own sources and its inputs' keys). The right shape for query-based reuse, but every
  memo key must then be proven to cover what its computation reads; with 51 of 55 landings touching pipeline code the gain is
  smaller than the prewarm's, and an incomplete key is a wrong build. Estimated a multi-lane effort.
- Declaration edits and declaration-set switches that still compile whole (removed procs, added types, changed parents; the
  appended path declines any non-text difference): the `compiler/patch-pass-proportional` line of work.
- Worktree switches that decline on non-text inputs (`icons/gen` contents and resource folder listings differ between worktrees on
  one commit): 37 compiles, 2,035 s in the daemon records. Why the repacked icons differ per worktree is not yet known.
- Path-keyed prepared inputs and session records (a root's first visit re-prepares about 6.9k inputs): not measured as a separate
  cause here; the new `stages` field will show it (`input_preparation`).

## The test server keeps its compile state between restarts (lane `perf/test-server-warm-compile`, 2026-12-02)

**Symptom.** Every test-server restart (`tools/test_server.sh` -> `bin/server.cmd` -> `build.ts`, a daemon compile of `fluffstation.dme`)
compiled whole: 76-795 s in `compile-stats.jsonl` on 2026-12-02, each `session=miss(evicted:idle)` or `miss(no-session)` with
`incremental output declined: no retained output`, although each restart changed a handful of files (the 15:57 one: 9 files, three
added procs on `/obj/item/storage` and some body edits).

**Causes, from that restart's own log.**
1. *The newest stored base named a tree nobody stored.* `frontend stored tree of identity a420...: no alias`: the base the previous
   restart stored (`Header::declarations` = its tree) could not be the new session's predecessor, because only a tree resolved
   *without* a predecessor was ever stored (`store_built` ran only on that path). A session's declaration edit derives its tree from
   the tree before (update, splice, rebuild), so after the first restart every stored base named a derived, unstored tree. The new
   session fell back to an older stored tree (`stored predecessor 2177...: restored`), the edit against that much older tree needed a
   rebuild (`tree full (override without inherited declaration)`), and no path admits another text after a rebuild: whole compile.
2. *Two bases stored in one second tie.* `variant_spill::of_variant` sorted by `written_unix` (seconds) then by key, so the newest of
   two bases written in the same second could be offered second and the older tree became the predecessor.
3. *The root alternated and the warm session was released.* Compile roots were chosen by recency alone (`rootPreference`). Lanes'
   focused runs compile one-shot (`NATIVE_NO_DAEMON=1`, no session) in the same root family, so a lane holding `fluffstation-l1`
   sent the test server to `fluffstation-r2-l1`: a new session, and the daemon's memory budget released the test server's warm `l1`
   session to admit it (`dmbd memory budget: released least recently used idle session ...fluffstation-l1`).

**Changes.**
- `RetainedSemanticTree::store_entry` stages every new declaration set once, whichever path resolved it (`built`, `update`,
  `splice`, `rebuilt from a predecessor`), unless the store already holds it (`StoredTrees::holds_identity`: the alias and the tree
  record it names, so an alias left by an evicted segment does not block a new store) or this state restored or stored it. A derived
  tree keeps its session's member slots (stable-slot splice); compile output does not depend on slots (the `DMB_MEMBER_SLOT_SHUFFLE`
  proof), so restoring it is restoring the session's own tree. `DMB_FRONTEND_VERIFY` compares a restored tree with a built one by
  declaration position for the same reason. Cost: one tree encode (about 100 MB, 0.6-0.85 s CPU on a low-priority helper thread,
  joined before the request's cache flush) per new declaration set in a daemon session, as a whole build already paid.
- `variant_spill::of_variant` breaks a `written_unix` tie by the file's modification time.
- `compile_root.ts` `rootPreference(rootsDir, key, suffix, usable, worktree, daemon)`: first the root this worktree's daemon session
  lives in (`<roots>/<name>.last-daemon`, written only by a daemon compile), then any root this worktree compiled in last, then roots
  no other worktree's daemon session lives in (most recent first), and only then another worktree's session root (the one its
  daemon used least recently first). A lane's one-shot compile therefore keeps off the test server's root, and the test server goes
  back to it. A compile that did not get its preferred root says so (`compile root: <name> preferred (...) but busy; using <key>`).
  Nothing is pinned: a busy preferred root is still passed over (the queue head never waits for one root), and eviction is unchanged.

**What eviction keeps.** A session released for idleness or the memory budget already stored its patch bases (`store_and_drop`);
a daemon restart leaves the bases stored after each whole compile and every replaced base. With the trees now stored as well, a new
session restores the base of its own program text (a body edit) or the newest declaration set's tree as its predecessor (an appended
proc) and patches.

**Tests.** `tree_codec::tests::every_declaration_set_a_session_derives_is_stored_once_and_is_the_next_processs_predecessor`,
`a_hinted_predecessor_of_other_rows_is_restored_and_the_edit_is_computed_from_it` (a derived tree is stored and restored for its own
rows), `declaration_switch::a_new_session_after_an_eviction_patches_from_the_declaration_set_the_evicted_session_derived` (session 1:
whole, then an added type; session 2 after it is dropped: an appended proc plus a body edit patches, then a body edit patches; each
equal to a fresh compile; before the change it compiled whole); `compile_root.test.ts` (a worktree goes back to its session root;
one-shot compiles keep off other worktrees' session roots; the markers).

**Proof on the real project** (production `fluffstation.dme` compiled in place in a lane worktree, private daemon namespaces,
`DMB_WORKERS=4`, idle priority, a loaded shared machine; this lane's compiler as a dev-fast build, the published `2c8abb63` as
"before"). Edits in `code/content/interactions/menu.dm`; "eviction" is the memory budget releasing the session
(`DMB_DAEMON_MEMORY_BUDGET_GB=2`, a second tiny project compiled in the same daemon: `session=miss(evicted:memory-budget)`), "restart" is
`dmbc --daemon-retire`.

| Step | After (this lane) | Before (published) |
|---|---|---|
| A: first build | whole, 209.7 s (new compiler image: cold memos) | whole, 58.6 s |
| D1: added type, hot session | whole, 95.9 s; derived tree staged (`splice`) | whole, 25.3 s; tree not stored |
| D2: appended proc + body edit, hot | patch, 17.1 s | - |
| E: body edit after an eviction | patch, 35.1 s (base and tree restored) | - |
| F: body edit after a daemon restart | patch, 40.4 s | - |
| G: appended proc + body edit after a restart (the test server's case) | patch, 39.0 s: predecessor = the tree D2's session derived | whole, 46.9 s |

F and G against a fresh `--no-daemon --no-cache` compile of the same tree: `dmb-equiv --all` EQUIVALENT (G with `--rsc`; the `.rsc`
sizes are equal). Not byte-identical: an appended proc takes the next procedure index, as on a hot session.

**What is left.** A new session's patch is 35-40 s here against 17 s hot: the front end of a new process (declaration parsing 7 s,
expansion 2.5 s: `RetainedDeclarations` and the joined expansion are not on disk) and the program-sized preparation stages (about 14 s:
startup capture, ABI preparation, admission). The directive plan is still keyed by the absolute project path, so a root switch finds
none (`frontend stored plan: none`); prepared inputs restore from disk (`disk_hits=6919`). A new compiler image still makes the first
build after it cold (the prewarm on publish covers lanes, not the test server's production variant).

## Everything through the daemon (lane `fix/one-daemon-everywhere`, 2026-12-06)

User order 2026-12-06: "Fix it so everything always uses one daemon." Before it, 62 of the last 102 recorded compiles were one-shot
(`origin.mode` "one-shot": every focused run and post-push check) and the daemon's few compiles mostly missed (`no-session`,
`no-patch-base`).

**Why the 2026-10-28 order existed.** `0ada4bd05bb` ("train: no dmbc daemon"): the batch train's precheck workers each compiled in a root of
their own and the user wanted no resident 8-10 GB process next to the desktop; the commit records no incident. The hazards that could
matter now are handled by the daemon itself: memory (adaptive budget: 12 GB of RAM kept free, admission waits, an idle session is released
first, `DMB_DAEMON_MEMORY_BUDGET_GB` 16), capacity (a compile the daemon cannot admit exits 75 and `admission_retry.ts` queues it again, up
to `NATIVE_ADMISSION_MAX_MIN`), a client killed at the focused-run cap (the daemon cancels a build whose client disconnected, `8d184659382`;
`run_guard.js` kills only the run's own DreamDaemon worlds) and an idle daemon (exits after 3600 s with nothing to do).
`2026-11-30` (`a2b2fa7dbac`, branch `compiler/daemon-everywhere`) had already reversed the order, but that single commit was never merged:
master still exported `NATIVE_NO_DAEMON=1 DMB_DAEMON_AUTOSTART=0` from `focused_test.sh` and `post_push_check.sh`, and the rename commit
carried the old text over. This lane ports its prewarm part (a daemon session of the candidate, for the variants compiled in the last six
hours, else the unit-test variant) and removes the exports. `NATIVE_NO_DAEMON=1` stays an opt-out a caller sets on purpose.
`tools/ci/test_focused_caps.sh` fails when an entry point forces it again.

**How sessions are keyed and evicted.**
- One daemon process per compiler image (`Endpoint::generation(identity)`): a compiler publish starts a new, cold daemon (the old one drains
  and exits "superseded and idle"); the prewarm exists to make that daemon warm before `current` moves.
- One session per `(compile root directory, engine template, bootstrap flag)` (`SessionKey`, `daemon/service.rs`); the production and test
  variants of a root are variants inside it. The compile root is chosen by the machine compile slot: slot N is root N
  (`fluffstation-l1`, `fluffstation-r2-l1`, ...). A lane that runs with `SLOTS_DM_COMPILE=1` (the lane brief) always gets slot 1, so every lane
  shares the session of root 1 and each worktree switch is a patch or a whole compile; the test server (default capacity 2) lands in root 2.
  Two compile sessions are the usual day.
- `analyze` keeps a session of its own per worktree (`hosted_frontend`: bootstrap key, the worktree path itself), small (about 0.5-1 GB) but
  counted in the same budget. The budget is 16 GB (`DEFAULT_RETAINED_BUDGET`): two compile sessions are 12.7 GB p90, so a day with ratchet
  runs in five lanes can pass it, and the least recently used idle session (usually the test server's) is released whole
  (`evicted:memory-budget`); its next compile restores the stored patch base from disk (a patch, not a whole compile, unless the base is
  refused). No release was logged in the window below.
- Everything is dropped after 3600 s idle (`DMB_DAEMON_IDLE_EXIT_SECS`); the first compile of a new process answers a repeat of the stored
  text as a hit (`session=miss(no-session)`, `hit`, 6.6 s measured) and a changed text by restoring the stored patch base.

**Why the daemon rows said `no-session` and `no-patch-base`, even for back-to-back server restarts** (rows of 2026-12-05/06):
- `no-session`: each row was a new daemon process (pids 25536, 31636, 33216, 29336, 2676, 13336: `served_before` 0, `process_age_s` 87 to
  6290). Each earlier one had left for `superseded and idle` (a compiler publish: 25536) or `idle-seconds=3600`. Nothing else used the daemon in
  between, so it never stayed warm: the lanes compiled one-shot and kept no session. A restart of the test server is only "back to back" for
  the game; the daemon had been idle for an hour or replaced by a new image.
- `no-patch-base` / `incremental output declined: no retained output`: the first compile of a variant in a session has nothing to patch (a
  production compile after the test variant of the same root, 12-05 13:17/13:18), a `failed` compile leaves no output (12-05 00:07 to 00:16: three
  rows), and a `hit` served from a restored base does not retain it, so the compile after it restores the base from disk again.

**What still forces whole compiles** (measured with two focused runs in a row, then a one-line body edit, same worktree and root,
2026-12-06; `compile-stats.jsonl`):

| Run | origin | session | path | wall |
|---|---|---|---|---|
| 1, tree unchanged (daemon 13336, age 1430 s) | daemon | miss(no-session) | hit (stored base of the same text) | 6.6 s |
| 2, after the one-line body edit | daemon | miss(no-patch-base) | full: `non-text input changed: resource folder listing (tgui\public)` | 37.7 s |

Run 2 restored the stored patch base of this program text and then declined it because `tgui/public` lists differently from the worktree
that stored the base. `tgui/public` is gitignored build output holding every chunk a tgui build ever wrote, so each worktree's listing
differs (pool-3 920 entries, pool-c1 4, pool-2 1299, test-server 3098; the manifest names 404). The compiler records that folder's listing as
an input (`code/library/ui/asset_cache/assets/tgui.dm` reads chunks from it), and a shared root alternates worktrees, so **every worktree switch is a
whole compile, which is most compiles of a lane day** (doc table above: "non-text input differs", 37 compiles, mean 55 s). The fix is not a
tooling flag: the root should present the listing of the chunks the manifest names, not of the worktree's whole folder (a compile-root or
snapshot change), or the compiler should not record the listing of a folder the program only reads named files from. Left for its own lane.
Other causes unchanged: a declaration edit (whole), a new compiler image (cold), a failed compile (no retained output), a first compile of a
variant, and a daemon that idled out.
