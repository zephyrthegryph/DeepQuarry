# Packages for DM: tests first, then layers (proposal, 2026-11-28)

Question from the user: replace C-style conditional compilation with declared packages (features, modules), build the compiler around them
so variants share everything that does not depend on a differing feature, and keep a "define mode" that still preprocesses with plain
`#define`/`#if` for BYOND's compiler and SpacemanDMM-style tools. And: would packages speed compilation, since unchanged packages could be
reused?

Summary (10 lines):

1. The cost that started this is two variants of one tree in one daemon: production plus analysis is 8.0 GB and the sessions evict each other.
2. 96 % of game files (all but 287 of 6,861) expand identically in production, test and analysis; 1,557 test files are already one guarded package.
3. The compiler duplicates because its per-tree indexes are whole-program allocations keyed by session, not by file.
4. Option A (key each file by content plus the macro values it read) delivers the memory saving with no language change.
5. Stage 1, tests as a package by membership plus option A for the game/tests split, is where that saving lands; it also unparks the analyzer cutover.
6. Packages barely speed a warm body edit: the game stays one package of 86 % of the program until its layers split.
7. They do speed a test build after production (14,591 of 120,473 bodies), the analyzer, and a fresh process's first request.
8. Splitting the game into layer packages is blocked by open types: about 2,400 vars and 7,800 procs added to lower layers' types, plus 1,280 layering sites.
9. Macros cannot go (token pasting, statement injection, declarative forms); their visibility can be limited to package preludes.
10. Procedure lowering is already debug-independent; initializers, maps and modified instances are not; several counts here are text scans pending stage 0.

Short answer, from the measurements below:

- The memory and speed problem that started this is **two variants of one tree in one daemon** (production plus analysis, or production
  plus test). 96 % of the game files expand the same in every variant; the compiler keys its per-tree state by session, not by file, so it
  holds a second copy anyway. **The memory saving needs no language change**: key each file's front-end results by its content plus the
  macro values it actually read (option A). Tests as a package (stage 1) is the first place to do it, because the split is already almost
  clean.
- **Packages do not make a warm body edit much faster on their own.** The daemon already reuses 105,142 of 105,883 bodies on a body edit; the
  cost left is whole-program passes (about 5 s of the edit) that visit every unit to find it unchanged. A package boundary bounds those
  passes only to the package that changed, and the game is one package of 86 % of the program until the layers are split, which the open
  types and the 1,280 layering sites stand in the way of (section 4).
- Where packages do pay: a test build after a production build (compile only what the tests package adds: 14,591 of 120,473 bodies), the
  analyzer (one tree instead of two), the first request in a fresh process (skip an unchanged package's files by one digest), and the daemon
  fitting both sessions in its 8 GB budget, which today forces each to evict the other.

Numbers marked *measured* come from this tree (origin/master f5675b2020 for the text scans, release builds of master c22b8f98fa and the
parked branch `compiler/lints-native-tree-3` for the daemon figures); *estimated* ones state their basis. Text scans are scripts over the
DM source (one-off Python scans, not committed), not the compiler's
tree; the compiler-side check of each is stage 0 below.

## 1. Conditional compilation today

### 1.1 Sites (*measured*, text scan of code/, maps/, interface/ and the .dme files: 8,491 files, 1,206 conditional sites)

| Define(s) tested | Sites | Files | Whole-file | With declarations | Body/members only | Holding #defines |
|---|---|---|---|---|---|---|
| `UNIT_TESTS \|\| SPACEMAN_DMM` | 806 | 177 | 134 | 189 | 614 | 21 |
| debug switches and other options (REFERENCE_TRACKING 20, JPS_DEBUGGING 19, TGUI_DEV_DIAGNOSTICS 16, T_BOARD 15, ASTAR_DEBUGGING 13, ...) | 194 | 85 | 1 | 41 | 112 | 33 |
| `UNIT_TESTS` alone | 75 | 50 | 2 | 21 | 51 | 3 |
| `TESTING` | 40 | 24 | 0 | 9 | 31 | 2 |
| `BENCHMARK` (alone 19, with UNIT_TESTS 16, with SPACEMAN_DMM 7) | 42 | 27 | 1 | 9 | 25 | 4 |
| include guards | 14 | 10 | 2 | 0 | 0 | 14 |
| map selection (`MAP_*`, `USING_MAP_DATUM`) | 12 | 9 | 2 | 1 | 4 | 7 |
| `OPENDREAM` | 8 | 8 | 0 | 1 | 4 | 2 |
| `CITESTING`, `CIBUILDING`, `DEBUG`, version checks | 13 | 13 | 0 | 2 | 4 | 6 |

Of the 806 `UNIT_TESTS || SPACEMAN_DMM` sites, 164 are under `code/tests` and 597 are in the **generated** `code/engine/_generated/declare.dm`:
the generators emit the test types' declarations into guarded sections of game-side generated files (also `reads.dm`, `actions.dm`,
`stats.dm`, `tracked_lists.dm`, `auto_tracked.dm`, `system_accessors.dm`, `code/_generated/reads.dm`). The two test manifests
`code/tests/_tests.dm` (30 includes, 4,014 lines) and `code/tests/unit_tests/_unit_tests.dm` (1,527 includes, 221,539 lines) put **1,557
files wholly under one guard**; that is the "tests package" already, expressed as a conditional include.

### 1.2 Who sets what

| Build | Defines | Where |
|---|---|---|
| production `build.sh dm` | `CBT` (+ any `-D` the caller passes) | `tools/build/build.ts` |
| test world | `CBT CIBUILDING CITESTING DEBUG` on `fluffstation.test.dme` | `TEST_DEFINES`, build.ts; `code/defines/host/_compile_options.dm` turns `CIBUILDING` into `UNIT_TESTS`, and `UNIT_TESTS` into `REFERENCE_TRACKING` and the GC lookup switches |
| benchmark | the test set plus `BENCHMARK` | build.ts |
| analysis (analyze-core, DreamChecker) | the pinned target's predefines plus `SPACEMAN_DMM` | `dmbc::analysis_frontend::analysis_defines` |
| map variants | `MAP_TEST`, `USING_MAP_DATUM` | `_compile_options.dm`, `fluffstation.mapping.dme` |

### 1.3 How different the variants are (*measured*)

- Proc bodies: production 105,882 (`dmbc syntax-coverage`, production defines), analysis 120,473 (the analyzer's model): **14,591 (13.8 %)
  only with the tests**.
- Game files (6,861 included by `fluffstation.dme` outside `code/tests`) whose expansion can differ between production and test/analysis:
  **287** (4.2 %), the union of 88 files that hold an inline test guard (8 of them generated) and 229 that name one of the 26 macros defined
  inside test guards outside `code/tests` (with `#else` twins: `LIFECYCLE_KEEP_UNLESS_FORCED` in 138 files, `TEST_REC_*` hooks, `TEST_ROLL`,
  `E0_GATE`, `ENGINE_STUB`, `REFERENCE_TRACKING`). The text scan over-counts (a file can name a macro and expand the same); stage 0 counts
  it exactly from the preprocessor's own records.
- `DEBUG`: procedure lowering is already variant-independent (`FrontendDebugProvider::emits_debug_ops` is always true and composition strips
  `DbgFile`/`DbgLine` for a source without `DEBUG`, `symbolic/debug_strip.rs`; shared-store part 2). Initializer, map and modified-instance
  lowering still decide on `DEBUG` themselves (`initializer_lowering.rs`, `debug_defined`) and key on the full policy. Not yet measured: the
  count of non-test procs whose lowered words differ between the two define sets beyond those ops; stage 0 measures it.

## 2. What the compiler duplicates per variant, and why

A retained session is one per (project root, variant): plan, expansion, declarations, tree, indexes and memos are built per session. The
shared store (retained_frontend.md, "Shared store" parts 1-4) already shares every value keyed purely by content: preprocessor memo records,
prepared sources, lowering records (variant-independent since part 2), procedure words, artifact cores with one-bit lease rosters. What stays
per session is the per-tree indexes over that content: the directive plan, the whole-project vectors of the preprocessor (plan items and
regions, joined text, origin arena, macro environments), `RetainedMetadata`, `MetadataDependencies`, the answer table, the output image.

Measured cost of a second variant:

- October (one daemon, allocation-sites build): a second root of the same tree +1.9 GB, the test variant +3.45 GB (part 4).
- Today, production plus the analyzer's session (this lane, *measured*): a production compile 6.10 GB; the analysis front end alone 3.3 GB on
  a fresh daemon, +1.9 GB on top of a resident production session (shared-store memo records 24,350 / 548 MB to 31,095 / 812 MB). The sum
  passes the daemon's 8 GB session budget, so the daemon released the production session, and in a `build.sh dm` loop with the analyzer
  the two sessions evicted each other on every request: edit build 52 s against master's 20 s.

Why the per-tree indexes cannot be shared by content today: they are single allocations over the whole expanded program, so two trees that
differ in 4 % of their files share nothing. The preprocessor already records what each region read: `region_memo` and `directive_memo`
records carry the macro reads of every region (the basis of the memo hits that let a second root claim the first one's expansion). That is
the information a per-file key needs: a file whose region reads have the same values in two variants expands identically.

## 3. The hard part: DM macros are global and ordered

A `#define` in one file applies to every later file in include order. *Measured* (text scan): 25,375 `#define` lines (25,183 names, 1,116
function-like) in 962 files, 637 of them outside `code/defines` and `code/__defines`; 6,731 lines are in generated files (the `CGK_*` keys,
ids); 1,747 `#undef`; 153 names defined more than once.

| Class | Count | What it could become | Codemod |
|---|---|---|---|
| constant: literal or numeric expression | 20,569 | a typed `const` or an enum | mechanical for the literal ones; the generated 6,731 change in the generators |
| constant built from other constants | 306 | the same | mechanical |
| constant that is a type path | 26 | the path itself | mechanical |
| file-local (defined and `#undef`'d in one file) | 1,630 | stays (no cross-file effect) | none needed |
| object-like expression (aliases such as `VAR_FINAL var/SpacemanDMM_final`, `LIBCALL call_ext`) | 1,540 | mostly stays: aliases of syntax | case by case |
| object-like statement or block | 208 | a proc or stays | by hand |
| function-like pure expression (`get_turf(A)`) | 721 | an inline proc (a cost per call in BYOND) | mechanical in form, a performance decision per macro |
| function-like injecting statements or control flow | 86 | stays (DM has no alternative) | no |
| function-like with token pasting (`PROC_REF`, `GLOBAL_VAR_INIT`, the declarative forms the generators read) | 77 + 70 that declare | stays (DM has no alternative) | no |
| empty markers (`RETURN_TYPE(X)`) | 57 | stay | no |
| compile switches | 21 | features (section 5, option B) | yes |

What must stay a macro: token pasting, statement injection and the declarative forms (`CAPABILITIES`, `GLOBAL_*`, `PROC_REF`). They are what
the framework is written in. So "remove defines" is not available; "make a file's meaning independent of include order" is, with one rule:
**a file may read only macros from its own package's prelude, the preludes of the packages it depends on, and its own file-local
macros.** Today 624-637 files outside the defines directories define macros that later files may read; the rule turns each into either a
prelude entry or a file-local one. That is a lint plus a codemod, measured in stage 0 by how many files read a macro defined by a non-prelude
file of another package.

## 4. Open types, layers and what a compiled package can be reused for

DM types are open: any file can add a var or a proc to any type or override a proc, and the output is one `.dmb` with global tables (strings,
the type tree, proc and var slots).

*Measured* (text scan, layers ranked host/defines < engine < library < domains < content < world < generated < tests):

- 48,895 types have members; 9,275 have members declared in more than one file, 8,372 in more than one layer.
- Proc overrides: 22,987 resolve to a code declaration (17,166 more override builtins such as `New`); 5,257 of the 22,987 are in a
  different layer from the proc they override (engine to generated 1,521, domains to content 1,506, engine to content 715, engine to
  library 378, library to content 201, engine to tests 151, content to tests 131).
- Members added to a type by a higher layer than the lowest layer that declares members of it: **vars 3,321** (2,378 outside generated and
  tests; domains to content 1,105, library to content 411, library to domains 232), **new procs 16,488** (7,781 outside generated and tests;
  library to content 2,789, domains to content 1,399, host to content 1,346).
- `library_layering/external_dependency`: 1,280 sites in 142 library files that name content types (`/obj/item` 224, `/mob/living` 141,
  `/mob/living_abilities` 49, `/obj/machinery` 33; by directory helpers 225, ui 151, machine 128, mob 116, transformations 113, reagents
  95, ownership 86). `engine_layering`: 0.

A rule that would make a lower package's type layout independent of the packages above it: **a package may add subtypes and override
procs of types it depends on, but may not add vars or new procs to a type another package owns.** Today it breaks about 2,400 var and 7,800
proc sites in hand-written code plus every generated file (the generators add accessors and setters to content types by design, which in a
package design means generated code belongs to the package of the type it extends). For the tests package alone it breaks **24 procs and
2 vars in 3 files** (`kernel_clock.dm` reopens `/datum/controller/kernel` with 7 test procs and 1 var and adds `test_reset` to
`/datum/work_item/sequence`; `factor_oracle.dm` adds `oracle_*` procs to `/datum/affliction`, `/mob/living`, `/datum/reagent`,
`/datum/body` and overrides them on 11 subtypes; `materialize_batch_tests.dm` adds `batch_trace` to `/datum/system/atoms`). The rule fits
the existing ratchets: it is `engine_layering`/`library_layering` extended from naming types to adding members, and it is what
`ownership.md` already says of state (a type's state is declared in its home file) and `containment.md` of who may reach in.

What a compiled package can be reused for when another is added on top (today, from the code):

- **Lowered proc code**: yes for procs, already (variant-independent lowering, debug ops stripped at composition). Not for initializers, map
  and modified-instance code, which still lower on `DEBUG`.
- **Layout (type ids, proc and var slots, strings)**: today a package on top renumbers. Adding the tests' 1,027 global procs and 24 procs and
  2 vars on game types, and their strings, changes the global tables; stable member slots (master, `compiler/stable-member-slots`) keep a
  member's slot across edits of the same tree, not across variants. Reuse needs append-only numbering: the lower package's tables first and
  frozen, the upper package's entries after them. BYOND reads the tables as a whole; nothing in the format forbids an order where the game's
  entries come first, but proc and var slots of a type are per type, so an upper package that adds a var to a game type changes that type's
  layout: that is exactly what the rule above forbids.
- **Link and publication**: always global (one `.dmb`). Today 0.55-0.85 s per body edit (two 77 MB writes) and the image rebuilt; the
  retained_frontend.md plan (assemble the new DMB from the retained image by copying unchanged sections) is per section, which a package
  maps onto once the lower package's sections are frozen.

## 5. Options

### A. No language change: files keyed by content plus the macro values they read

The compiler keys each file's front-end products (directive plan entries, expansion regions, declaration chunks, body table rows, demand)
by its content digest plus the digest of the macro values its regions actually read (the reads `region_memo` already records), and the
whole-tree structures become an ordered list of those per-file products instead of single allocations. Two variants share every file
whose inputs are equal.

- DM source: no change.
- Compiler: the per-file chunking of the preprocessor plan and the per-tree indexes that retained_frontend.md part 4 names as "the
  realistic route to 1 GB" and `incremental_core.md` calls per-file query keys; the plan, regions and joined text become per file.
- Memory, production + analysis (*estimated*, basis: the analysis variant's differing share is 14,591 bodies plus up to 287 files, about 18 %
  of the program by bodies): the analysis session's 3.3 GB alone (1.9 GB beside production today) would fall to the differing share plus
  per-session machinery, roughly 0.6-1.0 GB. Production + test: the test variant's +3.45 GB falls to its differing share (tests, the 287
  files, `DEBUG`-lowered initializers and maps), roughly 1.0-1.5 GB.
- Edit speed: unchanged for a body edit (no pass becomes smaller); a second variant's first request becomes a claim, not a build.
- Define mode: nothing to produce; the tree is unchanged.

### B. Packages as first-class: a manifest of packages, conditionals as package membership

A manifest (`packages.toml`, read by the native manifest step in `tools/dmb/crates/dm-buildsteps`, which generates the `.dme` today) names
packages (`game`, `tests`, later layers), their directories, their dependencies and their prelude files. Whole-file guards become membership
(the two test manifests and the 134 whole-file guards); in-file `#if defined(UNIT_TESTS)` blocks either move into the package's own files or
become package queries the compiler understands (`#if PACKAGE(tests)`, which define mode spells as today's `#if defined(...)`).

- DM source: the 1,557 test files move nowhere (they already sit under `code/tests`); the 88 game files with inline guards and the 229 that
  read test-variant macros need their hooks turned into a proc the tests package overrides (the hooks are calls already: `TEST_REC_DELTA(...)
  -> test_rec_delta(...)` in tests, nothing in production); the 3 test files that add members to game types move those members to a test
  subtype or into the game package. Mechanical for the hooks (a codemod per macro), by hand for the 3 files.
- Compiler: per-package sessions and keys (a package's products keyed by its files and its dependencies' outputs), append-only layout per
  package, the generators writing one output per package (the test sections out of the game's generated files).
- Memory: as A for the tests package, without needing per-file sharing inside the game package (the whole game package is one shared unit).
- Edit speed: an edit in the tests package does not touch the game package's passes; an edit in the game package still runs every
  whole-program pass over 86 % of the program.
- Define mode: the manifest flattens to today's form: an ordered include list (the game's files in today's order, then each package's files
  under its guard) plus the defines; `fluffstation.dme` is generated from it exactly as `gen_dme.py` generates it now. Verified by compiling the
  flattened `.dme` with the package path off and comparing the `.dmb`/`.rsc` byte for byte, and by the DreamMaker cross-check
  (`tools/ci/dm_equiv.sh`) on the flattened tree.

### C. Full modules: imports and exports instead of global macro visibility

Each package declares what it exports (types, procs, macros) and imports; a file sees only its imports. This is what bounds the
whole-program passes for an edit in the game, because the game becomes several packages.

- DM source: the layering debt first: 1,280 library sites naming content, about 2,400 vars and 7,800 procs added to lower layers' types by
  higher layers, 5,257 cross-layer overrides (allowed: overriding is the extension mechanism), and the macro visibility rule (section 3) over
  624-637 defining files. Not a codemod: each library site is a design change (the layering lints have ratcheted it for a year).
- Compiler: module-scoped name resolution and macro environments, per-module type layout.
- Memory: as B. Edit speed: a body edit's whole-program passes (record decode 1.1 s, resource input validation 1.5 s, startup capture 0.8 s,
  ABI preparation 1.8 s over all units, measured by the edit-loop lane) bounded to the edited module; with the game in, say, 5 layer
  modules, an edit in content (the largest) still visits about half the program. *Estimated* saving: 2-3 s of a body edit, the same order
  as making those passes incremental in place (retained_frontend.md "Model"), which needs no language change.
- Define mode: as B, plus exports/imports erased (flattening to one global namespace is always valid when the modular program compiles).

## 6. Speed, per scenario

| Scenario | Today (measured) | With tests as a package (B, stage 1-3) | Basis |
|---|---|---|---|
| warm body edit, daemon | `build.sh dm` edit 20 s, hosted `check` 4-6 s (master) | unchanged for game edits; a test-file edit skips the game's passes | the whole-program passes are over the game package either way |
| first edit in a fresh process | reads and lexes about 6,900 files | about 23 % fewer (the unchanged tests package's 1,557 files claimed by one digest) | file counts |
| test build after a production build | a second full variant: +3.45 GB, full compile of the test variant | compile the tests package (14,591 bodies) on the game package's frozen layout; initializers and maps still relowered for `DEBUG` until they are variant-independent | body counts; `DEBUG` lowering as in 1.3 |
| production + analyzer in one daemon | 8.0 GB, sessions evict each other, edit build 52 s | one game package claimed by both; analysis adds the tests package and the 287 differing files | 1.3 and the shared-store probe |
| cold build | 79-91 s `build.sh dm` | unchanged | same work |

## 7. The four questions, answered

1. **Limit open types?** Yes, as a ratchet, not a rewrite: "a package may add subtypes and override procs of types it depends on, but may
   not add vars or new procs to a type another package owns". It makes a lower package's layout independent of what sits on top. For the
   tests package it costs 24 procs and 2 vars in 3 files (enforce at stage 2). For splitting the game into layers it costs about 2,400 vars
   and 7,800 procs of hand-written code plus the generators' placement (section 4): a long ratchet, like `library_layering`'s 1,280.
2. **Rewrite or limit defines?** Not remove: token pasting, statement injection and the declarative forms (about 300 macros the framework is
   written in) have no DM alternative. Limit their visibility: macros come only from package preludes and the file itself. Constants (about
   20,900) can become typed consts mechanically, but that buys readability, not sharing: what decides sharing is which macro values a file
   reads, which option A keys on directly.
3. **How different are debug and non-debug builds?** Procedure lowering is already the same for both (ops always emitted, stripped at
   composition without `DEBUG`). Initializers, maps and modified instances still lower on `DEBUG`. Not measured yet: the count of non-test
   procs whose lowered words differ beyond the debug ops (stage 0).
4. **Fix the single output file?** The format stays. What can change: per-package sections built ahead (strings, types, proc bodies) and a
   link pass proportional to the changed packages, with append-only numbering so a package on top never renumbers the one below; the
   member-ownership rule of answer 1 is what makes that numbering possible. The pair-store write and image rebuild (0.55-0.85 s of a body
   edit in October's measurements, not re-measured) remain per build.

## 8. Not measured yet

- The compiler-side confirmation of every text-scan count above (files whose expansion differs, declarations per variant, openness and
  layer counts from the semantic tree): stage 0.
- Lowering the same procs under both define sets and counting differences beyond the debug ops.
- Link and publication time on a body edit and on a cold build today (October's figures quoted).
- The memory estimates of options A and B (sections 5 and 6): sketches from body and file counts, not probes.

## 9. Recommended path

Each stage is landable alone, with byte-identical `.dmb`/`.rsc` for production and the test world (`bench/shared_store_equiv.sh` with
`BASE_DIR`) and the analyzer's `check --raw --no-cache` and cold `gen` identical.

0. **Measure from the compiler (small).** A `dmbc` report over two define sets: per file, whether its expansion differs (from the region
   reads the preprocessor records), the declarations and bodies present in one variant only, and the non-test procs whose lowered words
   differ beyond debug ops. Replaces this document's text-scan counts with exact ones.
1. **Tests as a package by membership, no language change.** The manifest step names `tests` as the files under `code/tests` (it generates
   their include lists already, `gen_test_includes.py`); the compiler keys the game files' front-end products by content plus macro reads so
   the test and analysis variants claim them from the shared store (option A, restricted to the game/tests split). **This stage delivers the
   memory saving, and it needs no language change.** It also unparks the analyzer cutover (`lean_unified.md`, "2a parked"): the hosted
   analyzer's session would then claim the production session's game files instead of holding its own.
2. **Make the game expand the same in every variant.** Replace the test hooks (26 macros, read by 229 files; 88 files with inline guards)
   by procs the tests package overrides; move the 24 procs and 2 vars the tests add to game types; the generators write the tests'
   declarations to a tests-package output instead of guarded sections of the game's generated files. After it, 0 game files differ.
3. **Append-only layout per package.** The game package's strings, types and slots first and frozen, the tests' after; a test build reuses
   the game package's link tables and lowered code; initializer, map and modified-instance lowering made `DEBUG`-independent as procedure
   lowering already is.
4. **Package queries and define mode (option B).** `PACKAGE(x)` conditionals, the manifest flattened to `fluffstation.dme`, verified byte
   identical, and the debug switches (21 compile switches, 194 sites) as features.
5. **Layer packages (option C), only if the edit numbers ask for it.** Gated on `library_layering` reaching 0 and the member-ownership rule
   of section 4 as a ratchet; measured against making the whole-program passes incremental in place first.

Fit with doc/rewrite: stage 1 is `incremental_core.md`'s per-file keys applied to variants; stage 2 is the containment and ownership rules
(`containment.md`, `ownership.md`) applied to tests; stage 5 is the layering the ratchets already enforce for names, extended to members.
