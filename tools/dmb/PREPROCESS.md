# Preprocessing contract — Phase 0

Status: proposed architecture contract with 17 paired compile captures and 13
DreamMaker runtime probes; 10 native runtime observations match and three legal
DreamMaker inputs are rejected by the preserved native compiler. Human review
remains pending. Reference producer: `ac1af55d1a`. This document specifies the replacement's requirements;
it does not claim that the preserved producer already implements include regions.
Fixtures live in `fixtures/phase0/preprocess/manifest.json`. The compact DreamMaker records are in
`fixtures/phase0/preprocess/evidence/byond-runtime-observations.json`. Source
inspection and finite runtime observations are distinguished below.

## 1. Inputs and outputs

Inputs are the captured DME/DM bytes, define set, target/compiler version, canonical
project path mapping, and resource-search inventory. An include directive occurrence
is separate from a file identity. The captured
DreamMaker same-file probe suppresses its second expansion and its macro effects;
its distinct-file counterpart expands both. Retain directive occurrences, but only
accepted first visits produce child regions for this observed policy. Canonical
alias spellings and cyclic include behavior remain unmeasured.
Output is one ordered stream of expanded DM tokens and non-text items, complete
diagnostics, current token origins, and the terminal macro/search state.

The preserved producer's `preprocess_project` comment explicitly requires repeated
include expansion in occurrence order. Its `Context::visit` handles DMM includes
as ordered map items, DMF includes as read skin items, and other included files by
recursive traversal. These are source observations, not independently established
DreamMaker rules. The manifest distinguishes unsupported probes from those paths.

## 2. Ordered items and directive state

A text region is a maximal interval of one source file between include directives.
An active include splits its parent interval. A first accepted text-file visit
places the child's items at that exact position before traversal resumes in the
parent. A suppressed repeat retains an occurrence record but has no expansion
or macro effects; do not blindly execute every include occurrence. Keep occurrence identity, canonical
source path, source byte/line extent, include chain, and ordinal separately from the
reusable region value. Inactive includes produce no child tokens or resource items.

The sequential directive interpreter owns conditional state: each frame carries
parent-active, branch-taken, current-active, and whether `else` was seen. It evaluates
conditional expressions with the actual macro state at that directive. A parent
conditional spanning an include shares the encounter-wide stack with its child:
either file may open or close a frame. Inactive includes never execute child directives.
The pinned cross-file controls below certify this rule. Root EOF in an inactive
conditional is rejected; an active unfinished conditional is accepted by the pinned
compiler. Unmatched closing directives remain diagnostics at their actual location.

The directive pass computes both the active item list and exact incoming expansion
state. Parallel region expansion may begin only after that state exists. It must not
independently reevaluate a parent conditional against a child's later macro effects.
Regions receive active spans or an explicit conditional-entry snapshot; the choice
of representation cannot change which bytes are active. Structural directive reads
(`#if`, `#ifdef`, include selection) are recorded even if a text region is empty.

### Manifest context and ordering: preserved-native deferral is a divergence

The preserved base test `manifest_dm_is_deferred_but_macros_expand_at_encounter`
asserts that DME text expands at encounter but is emitted after ordinary DM.
That is a native implementation assertion, not a DreamMaker rule. The first
runtime probe (early=1, second=3, late=2) establishes values, not table ordering.
Its decoded DreamMaker output places global second at proc2 before global early
at proc3; both belong to the same owner. Blanket manifest-last ordering predicts
the reverse and is contradicted by this captured output. World late at proc0 and
World New at proc1 additionally show owner grouping; wire-table ordering remains
a LINK concern, not raw preprocessor text rearrangement.

The paths-origins fixture establishes that a manifest `/datum/a` header supplies
context to included indented members. Moving every manifest line after included
text loses that context and is the preserved native indentation failure. Parse
the joined encounter stream; included files are not independent programs.

Six compile-only precedence worlds are retained with decoded evidence in
`evidence/manifest-order-constants.json`. Defaults and overriding assignments
remain separate records. A manifest value1 assignment followed by child value2
assignment yields ordered overrides [1,2]. A proc base body0 followed by manifest
implicit override1 and child implicit override2 yields effective chain [2,1,0].
These finite probes support encounter precedence for same-owner overrides.
Preserve the exact semantic declaration ledger and source origins. Keep an
explicit linker ordering projection, but do not defer manifest declarations or
change override priority to mimic the preserved native test. Nested/cyclic
manifest cases and broader owner grouping still require their own evidence.

Non-text includes retain source ordinal and directive provenance. DMM and DMF bytes
do not enter the DM token parser. Their content identity and existence are captured
by their actual consuming stage. Missing active inputs are errors; missing inactive
inputs are not read. Duplicate non-text items are retained until their downstream
ordering contract explicitly permits deduplication. Unknown include extensions and
macro-computed include operands remain pending probes, not invented support.

## 3. Macro dependencies and effects

Every macro-table lookup records positive or negative answers, including recursive
expansion, function-like macro argument expansion, and conditional tests. Definition
identity must include parameter order and replacement tokens, not physical IDs.
Effects are the ordered successful define/undef operations actually performed.

An incoming dependency is a lookup whose answer originated outside this region.
A lookup after an internal definition is not an incoming read of that defined name,
but external names reached through its replacement still are. For example:

```dm
#define LOCAL EXTERNAL
var/value = LOCAL
```

`LOCAL` is internal; `EXTERNAL` is incoming. A local definition selected by `#if FLAG`
also depends on the incoming `FLAG` test. A local `#undef X` makes subsequent absence
of X internal; it does not erase earlier incoming reads of X. Do not collapse distinct
incoming answers at different lookup sites when intervening effects can change them.

The cache key is region bytes plus the reviewed preprocessor/lexer contract version.
Variants contain dependency answers, output tokens, relative origins, diagnostics,
and ordered effects. Reuse requires every external state dependency to match. Effects
are replayed only from a validated variant and in their original order. A speculative
parallel validation result beyond the first failed region is discarded/rechecked
after that region's new effects have established the real following state.

The delta-name optimization is permitted only when matching occurrence lists and
previous per-position states exist. It represents differences at that exact boundary,
including removal/reconvergence, not a monotonic set of everything changed anywhere.
Fresh processes and changed item lists validate all dependencies directly.

## 4. FILE_DIR is a stack and a search domain

In the preserved source, an object-like `#define FILE_DIR value` with nonempty value
pushes a directory and its macro definition. `#undef FILE_DIR` pops one directory and
restores the previous definition; on an empty stack it leaves the name absent.
Command-line FILE_DIR initialization also enters the stack. A child include's push/pop
effects persist after returning to its parent. Do not model this as ordinary last-write
macro assignment. Empty definitions, function-like definitions, and unmatched pops
are probes whose runtime results must be recorded before claiming parity.

The entire ordered incoming stack is an external dependency when a region pops or
observes a stack entry not pushed inside that region. Tracking only the top definition
is insufficient: two equal tops can reveal different predecessors after one pop.
Internal pushes can be replayed; a pop's effect must operate on the validated incoming
stack rather than caching the old revealed directory as an unconditional assignment.

Resource lookup is a separate domain from declaration-tree identity. Capture ordered
search roots, root existence, directory inventory, failed earlier candidates, and the
selected path/content according to the resource contract. Adding `early/icon.dmi`
must invalidate a lookup formerly selecting `late/icon.dmi`, even with an unchanged
tree and unchanged literal. Expansion records FILE_DIR macro reads; lowering records
actual resource-search queries. Neither may substitute the other's narrower proof.

## 5. Paths and portability

Use two representations: host access paths and semantic paths. Semantic paths use `/`
separators and a stable project-relative form for in-project files. Host access
identities may normalize `.` and resolvable `..` lexically without discarding
unresolved leading `..` or escaping the root silently. Emitted `__FILE__` must
preserve include spelling: the captured `a/../a/body.dm` remains exactly that
string in DreamMaker output, even though its access identity is `a/body.dm`.
The paired slash fixture and separate backslash-input DreamMaker compile both
emit `/` separators; see `evidence/path-separator-constants.json`. Preserve spelling/case unless target filesystem equivalence has been
established; do not lowercase string literals or resource names globally. Host paths
may retain drive/UNC prefixes; those prefixes are not silently inserted into reusable
semantic values. External inputs need an explicit stable mount mapping or must decline
cross-root sharing. Symlink/junction identity and case aliasing require captured policy.

Text includes resolve relative to the containing file, as observed in the base source.
FILE_DIR resource roots resolve against the project directory. Host canonicalization is shared by fresh directive execution and cached effect
replay. Provenance retains both that access identity and include spelling.
Include spelling is carried directly from the authored operand. It is never
recovered by stripping a parent directory from the host access path: on Windows,
joining onto a verbatim (`\\?\`) host path removes `.` and `..` components, so a
sibling include can cease to have its containing directory as a prefix. Falling
back to that access path would insert the worktree root into semantic values.
The nested-parent regression covers ordinary and verbatim roots independently.
`__FILE__` uses the emitted spelling, not the normalized access identity. `__LINE__` is the current consuming line. These expansions
are position dependencies; regions not observing them may share values across files.
The base's simple `normalize` implementation drops parent components by popping; this
document does not treat that implementation as proof for unresolved/external paths.

## 6. Parsing and provenance

Concatenate expanded tokens in item order. A declaration chunk entirely contained in
one region may reuse its parsed fragment. A chunk spanning regions is parsed from the
joined stream each build; it must retain indentation, token boundary, continuation,
and enclosing declaration context. Never parse each included file as an independent
top-level program when it appears inside an expression or type declaration.

Reusable values store relative origins. Each token origin identifies its source span
and macro expansion chain; each macro origin preserves both invocation and definition
locations. The current occurrence table binds them to actual files/include chains.
Sharing identical text does not share absolute diagnostic locations. Moving a region
without changing its bytes refreshes provenance, body handles, debug lines, and analysis
locations. Metadata `set` statements remain in the semantic declaration projection;
only executable bodies are excluded from skeleton identity.

Diagnostics are part of the cached result and are replayed on every hit, in current
source order. A cached error must appear on a second identical build, then disappear
after correction. Source/read errors are not represented as absent dependencies or
successful empty expansion. No output is published while errors remain.

## 7. Evidence and fixture protocol

Each manifest case has separate source-support, preserved-producer execution, and
paired DreamMaker status. `pending` means no receipt exists. A successful parser run
does not establish macro semantics or DMB behavior. Record exact compiler binaries,
target/defines, input hashes, stdout/stderr, and observable output for each execution.
Paired receipts compare expanded/diagnostic behavior where observable and game-visible
results otherwise. Unsupported probes may legitimately diagnose, but neither accept
nor reject outcomes are predetermined by these fixtures.

Apply each listed mutation and revert it: compare incremental versus cold results
using the same captured snapshot. The fixture scripts are input data, not a test runner.
`phase0_preprocess.dme` wrappers intentionally avoid station includes to isolate the
specified behavior. The contract remains reviewable before implementation proceeds.

### Existing base assertion inventory

Inspected at `ac1af55d1a`, `dm-preprocess/src/lib.rs`:

| Contract | Existing assertion |
| --- | --- |
| Repeated include sees current macro state | `include_order_and_macro_environment` |
| Inactive map includes omitted | `map_includes_follow_active_conditional_branches` |
| Child origins/effects survive replay | `nested_cache_replays_child_origins_macro_effects_and_rejects_child_edit` |
| FILE_DIR ordered roots and restored definition | `file_dirs_keep_active_order_through_leaf_disk_replay`, `undef_file_dir_restores_previous_definition`, `cached_undef_file_dir_restores_previous_macro` |
| Recursive macros disabled without infinite recursion | `recursive_macro_names_are_disabled_without_copying_the_table` |
| Continuation origin is first physical source line | `continued_source_line_origin_is_first_physical_line` |
| Variadic macros and token pasting | `fluffstation_token_paste_and_variadic_macros` |
| Deferred DME text expands at encounter | `manifest_dm_is_deferred_but_macros_expand_at_encounter` |

`dm-preprocess/tests/native_semantics.rs` additionally asserts nested macros,
conditionals/location literals and CRLF continuation line numbers. Its comment
reports a historical 516.1687 compilation; Phase 0 must preserve or locate the raw
receipt before marking a new paired comparison validated. The root's active base
gate will provide separate execution evidence; this inventory does not predict it.

## 8. Captured DreamMaker observations and corrected predictions

Eight observation wrappers compiled and ran with exit0 under BYOND516.1687 in
`D:/dmb-native-v2-phase0/preprocess-observations-byond`. Compact evidence preserves
the original actual/expected/equality records, commands, log hashes, input hashes,
tool receipt, and outcome timings. The six child-effects, incoming-internal,
conditional-boundary, joined-expression, paths-origins and deferred-manifest
cases matched their source-derived predictions. This is finite DreamMaker
evidence; native runtime parity remains pending. File observations normalize
only final suffixes, so they do not certify complete provenance.

### Repeated inclusion: observed1, previous prediction2

The repeated fixture includes the same `body.dm` twice under VALUE1 then VALUE2.
DreamMaker's final global result is1. The prior prediction2 is preserved as a
failed equality record. The wrapper now expects1 for this exact input. This
observation cannot distinguish suppression of the second same-file include from
first-initializer behavior on repeated declarations. The preserved native source
expands repeated occurrences, but that implementation is not an oracle for
DreamMaker declaration behavior. The corrected distinguishing captures below now separate these hypotheses.
Ordered include directives remain necessary architecture state; expanding every
repeated same-file directive conflicts with the captured DreamMaker behavior.

### FILE_DIR: archived payload versus search-state ambiguity

The original wrapper read four characters from `during`; actual `earl` differed
from predicted `late`. `after` read `early` as predicted. Both fixture assets have
different bytes (`early\n`, `late\n`) but the same literal archive name
`marker.txt`. The captured RSC is39 bytes with one named marker.txt entry whose
payload is `early\n`; its complete bytes/hash are preserved in the compact
evidence. This is not an equal-content alias collision. It demonstrates the
selected archived payload, without proving when either reference resolved.
Possible same-name archive convergence and final search-domain resolution are
not separated by this fixture. The preserved native resolver searches final
FILE_DIR roots in reverse order; after the pop that list contains only early.
That explains native-source behavior but does not establish DreamMaker's
encounter-time search rule.

The updated wrapper reads five characters for both references and expects
`early`; the old four-character mismatch remains immutable evidence. The updated
wrapper has now completed with equal observations under both producers. The FILE_DIR stack description in §4
is preserved-source evidence and a proposed state representation, not a proven
per-reference search/alias rule. Future disambiguation must use different archive
names or independently inspect selected payload identities at each occurrence.

### Corrected paired captures

`evidence/paired-final-capture.json` preserves all 17 capture receipts, the full
compile/runtime logs with hashes, exact fixture inventories, binary hashes and
builtins hash. Raw working directories remain at
`E:/dmb-native-v2-phase0/preprocess-final-1`. All DreamMaker compile outcomes agree
with the intended positive/negative case status. Thirteen positive wrappers
complete their DreamMaker observation records and shutdown with exit zero.
Ten preserved-native wrappers complete with equal JSON observations. Three legal
DreamMaker inputs are rejected by native: `repeated`, `repeat-same-include`
(duplicate global), and `paths-origins` (unexpected indentation). The diagnostics
and distinct-file duplicate negative inputs are rejected by both; matching reject
outcomes do not establish complete diagnostic parity. Both active and inactive
non-text cases compile under both; downstream map/skin bytes are not compared by
these compile-only receipts.

#### Include suppression is distinguishable from initializer precedence

The corrected same-file input observes result=1, first_value=1, second_present=0,
second_value=null, saw_one=1, saw_two=0. The separately named second-file input
observes first_value=1, second_present=1, second_value=2, saw_one=1, saw_two=1.
The second same-file include is suppressed even for preprocessor effects; a
first-global-initializer rule cannot explain the missing SAW_TWO macro effect.
The distinct-file duplicate-global input diagnoses duplicate result under both
producers. The preserved native same-file expansion diverges from DreamMaker and
fails on the duplicate global. Phase 1 must use the observed first-visit rule,
while retaining a directive occurrence for diagnostics and traversal bookkeeping.
This finite pair does not establish canonical-path alias or recursive-cycle rules.

#### Resource selection follows terminal roots in these probes

Unique names eliminate same-archive-name convergence as an explanation. After a
child pushes late and the parent pops it, before/during/after payloads are
`early-before\n`, `early-during\n`, `early-after\n` under both producers. When the
late push remains, all three payloads are `late-before\n`, `late-during\n`,
`late-after\n`. Even the before token selects late in the retained case; token
encounter state is not the resource search domain for these inputs. Resolve these
resource literals against terminal FILE_DIR state in the resource consumer,
separately from encounter-time macro expansion. Both roots contain all three
unique names, establishing late-before-early priority for that inventory. Missing
candidates, empty/function-like FILE_DIR and unmatched pops remain unmeasured.

The same-name input also matches: all references read `early-shared\n`, stringify
as shared.txt, and before/during compare equal. Its archived payload is consistent
with the unique-name terminal-state findings. These observations do not establish
all RSC alias/filename deduplication rules.

### First failed capture retained

The initial run remains in `evidence/distinguishing-first-capture.json`, including
complete logs and hashes. Its same-file observer read an absent global without a
membership guard; its distinct-file positive input accidentally duplicated result;
its unique FILE_DIR wrappers attempted to evaluate an unquoted path macro as DM.
Those fixture defects were repaired before the corrected capture. No original
receipt has been overwritten or reclassified as a successful capture.

## 9. Remaining contract review questions

- Canonical alias and recursive include suppression; unknown extensions and
  macro-computed include operands.
- Nested manifest context and further unmatched/duplicate conditional diagnostics.
- Empty/function-like FILE_DIR, unmatched pops, and missing earlier candidates.
- Full external-path/case/junction policy and complete diagnostic provenance.
  The existing fixture now pins full `__FILE__` constants in
  `evidence/file-path-constants.json`. The separate backslash-input compile
  in `evidence/path-separator-constants.json` emits the same slash strings;
  include separators normalize to `/` in these captured cases.
- Mutation/revert cache-oracle cases belong to later caching phases; this finite
  cold fixture capture does not certify incremental behavior.

The observed inclusion and terminal-resource rules above constrain Phase 1.
Unmeasured cases remain explicit; the preserved compiler is evidence, not the
DreamMaker oracle. Human contract review is still required.

### Phase 1 conditional-boundary admission audit

`fixtures/phase1/native_cross_file_conditionals/receipt.json` captures seven
compile-only controls with BYOND 516.1687 and compiler/source/output hashes.
Parent opens active/child closes, and child opens active or inactive/parent closes,
are accepted. An inactive parent suppresses its include, so its child's closing
directive cannot run: native rejects root EOF at line 4. Unclosed root `#if 1`
is accepted, while unclosed root `#if 0` is rejected at EOF line 3.

The region interpreter now retains one conditional stack throughout ordered include
traversal and checks inactivity only at root EOF. The focused
`native_cross_file_conditionals_share_encounter_stack_and_root_eof_policy` fixture
checks those captured cases and unmatched child-close provenance. Its newly authored
gate awaits execution. Exact native EOF message wording and broader malformed-frame
diagnostics remain outside this finite acceptance proof; runtime was not executed.


### Phase 2 expansion memo prototype

The optional `regions::ExpansionMemo` boundary reuses region expansion after a fresh
ordered directive plan. The plan still executes all includes, conditionals and macro
effects; this is not an incremental directive interpreter. A record key includes exact
raw region bytes and current active logical-line/segment topology. Actual macro lookups
record positive definitions and negative absence per segment, including rescans and
pasted-token lookup. Unread incoming bindings do not invalidate expansion. Executed
`__FILE__` and `__LINE__` substitutions validate their current location values.

Records contain self-contained replacement definitions and relative output/source-line
references. Hits rebind current include occurrences, source spans and macro definition
origins from the fresh plan. They do not reuse absolute debug coordinates. Versioned
serialization validates identity and output spans; invalid records are misses. Storage
and admission budgets belong to the caller, with no hidden process cache or disk access
inside the preprocessor. Declaration parsing and the directive replay remain fresh in
this prototype; no claim of whole-include-region minimal recomputation is made.


Parser fragments are now optional neutral payloads within the same expansion record
(version 5, bounded binary codec). The frontend still discovers joined-stream grammar-safe descriptors.
Only descriptors wholly contained in an issued region can reuse compact relative
headers/settings and diagnostics; descriptors crossing includes parse fresh. Procedure
body ranges remain current-arena ranges, with no executable AST persisted. Normalization,
allocation facts, source-origin mapping and tree resolution remain fresh. Malformed
fragment payloads fall back to parsing that descriptor. A parser/settings schema change
must bump the fragment version. Version 5 replaces guarded-setting metadata with lexical
proc-wide settings: runtime control-flow ancestors are retained for executable parsing
and source origins, but are never evaluated to select settings. Lexical encounter order
and last-assignment precedence are preserved, including settings inside `spawn`. Removing
setting leaves keeps executable guards even when their branches become empty. This prototype does not skip the boundary scan or reuse
cross-region parser contexts.


Directive replay now extends that initial expansion-only milestone. With the optional
memo, prepared source is partitioned at every include directive, including inactive or
invalid includes. An interval receipt validates exact source and logical-line topology,
its incoming conditional stack, and actual incoming macro reads. Presence checks
(`#ifdef`, `defined`) depend on presence, while expansion reads depend on exact macro
meaning; locally defined/undefined bindings are issued by the interval and do not add
false incoming dependencies. FILE_DIR pops additionally validate the entry directory
and definition stack. Ordered text, freeze, define, undef and diagnostic instructions
replay against current environments and reissue current source/definition origins.
Outgoing conditional frames are restored only after admission. Includes still perform
fresh recursion, first-visit suppression and source demand; root EOF conditional checks
remain fresh. Directive record format is version 2 in the caller's stage-4 namespace.
The same caller-owned memo carries these receipts; no separate hidden cache exists.


Current memo DTOs use the shared `dm-wire` bounded binary codec rather than JSON byte
arrays: expansion version 3, directive version 2 and compact parser schema 2. These
versions deliberately expire previous formats. Record key/source/topology checks,
relative span admission and fragment count/byte limits remain unchanged. Expansion
and directive decoding cap encoded input at 16 MiB, and parser fragments at 4 MiB.
