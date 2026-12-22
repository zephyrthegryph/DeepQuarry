# Codex tasks (2026-10-14)

Each task stands alone and touches its own directories, so they can all run at once.
Paste the **common rules** above every task.

## Common rules (paste on top of every task)

> Read `AGENTS.md` first. Work in a new worktree `E:/projects/dq-wt/codex-<task-id>`, on branch `codex/<task-id>`, from `origin/master`.
> Build caches go only under `E:/dq-cache`.
>
> Never:
> - run `git checkout`, `stash`, `reset`, `restore` or `cherry-pick`, or apply `-R`;
> - delete lock files, or kill processes;
> - run `tools/build/build.sh dm-test` (the full suite). Test only with `bash tools/dq_focused_test.sh <tests>`;
> - add `// ALLOW(...)` annotations, or raise or hand-edit a baseline. After fixing sites, run `analyze baseline --update --lint <name>`; it only drops rows;
> - rename an old API to dodge a lint, or keep duplicate or shadow state;
> - remove debug or AI logging.
>
> Edit everything first, then compile once (`tools/build/build.sh dm`), then run one focused test batch covering the types you touched.
> Run `bash tools/ci/check_ratchets.sh` and DreamChecker before finishing.
>
> Stay inside the files listed in your task. Leave these alone, because other lanes are converting them:
> - `TRACKED(...)` lines and setter calls;
> - relation, `OWN`/`REL` and stored-reference var declarations;
> - the `untracked_inputs`, `tracked_tests` and `stored_refs` baselines.
>
> If a merge of master conflicts on those, take master's side. If a `tools/ci/*_baseline.txt` conflicts, take master's side, run `analyze baseline --migrate`, and then run `analyze baseline --update`.
>
> When done, run `bash tools/dq_lane_ready.sh --tests "<the tests you ran>"`. Then stop and report the branch name, the baseline counts before and after, and any site you left because it is genuinely per-instance or needs a form that doesn't exist yet. Don't merge or push.

---

## Group A: Initialize() sweep (`init_lines`, 4016 sites in `tools/ci/init_baseline.txt`)

Same instructions for every A task, with a different directory each:

> Fix the `init_lines` and `world_reads` rows of `tools/ci/init_baseline.txt` whose file is under **<DIRS>**.
> Each row is an imperative line in an `Initialize()` override. Move its job into a declared form:
> - starting contents: `starts =` (`owns_one` / `owns_many` / `slot`);
> - choices and randomness: `rolls()`, `keeps_if()`, `param(apply =)`, `spawns_many()`, `finds()`;
> - capability setup: `on_holder_init(A)`;
> - work after the map load, or on a timer: `after_init(delay, then(PROC_REF(x)))`;
> - otherwise, a named `setup(PROC_REF(x))` hook in `CAPABILITIES`.
>
> A constant value becomes the type's default var value. Delete the override once its last line is gone.
> Before using a form, `git grep` for its definition and an existing user, and copy that pattern. If a form you need isn't on master, leave the site and list it.
> Leave lines that only set per-instance state (constructor args, map-placed vars) and list them.
> Behaviour must not change: run the focused tests for touched types, plus `dq_look_pin`.

| ID | <DIRS> | Approx. sites |
|---|---|---|
| A1 | `code/modules/xenoarcheaology/` | 783 |
| A2 | `code/game/objects/items/` | ~350 |
| A3 | `code/game/objects/` except `items/` (structures, effects, ...) | ~220 |
| A4 | `code/game/machinery/` | 364 |
| A5 | `code/modules/mob/` | 272 |
| A6 | `code/modules/power/` | 191 |
| A7 | `code/modules/clothing/`, `code/game/turfs/` | 258 |
| A8 | `code/modules/overmap/`, `code/modules/shuttles/`, `code/modules/mining/` | 223 |
| A9 | `code/modules/projectiles/`, `code/game/mecha/`, `code/modules/vore/` | 187 |
| A10 | `code/modules/hydroponics/`, `code/modules/recycling/`, `code/modules/reagents/`, `code/modules/food/` | 287 |
| A11 | `code/game/gamemodes/`, `code/modules/research/`, `code/ATMOSPHERICS/` | ~190 |
| A12 | `code/modules/body/`, `code/modules/integrated_electronics/`, `code/modules/pda/`, `code/modules/economy/`, `code/modules/materials/` | 250 |
| A13 | Every other directory in the baseline not listed above (run `cut -f2 tools/ci/init_baseline.txt \| sort -u`) | ~600 |

## Group B: system boundaries (`tools/ci/system_boundary_baseline.txt`, 146 rows)

Rule B1: no `SSx.<var>` from outside the system's folder. Rule B3: no proc of a system defined outside its folder.
The fix is the system's `api.dm`. Examples on master: `code/modules/asset_cache/api.dm`, `code/modules/expedition/api.dm`.
Add a named proc to the owner's `api.dm` (create the file and add it to `deepquarry.dme` if needed). Callers call that proc; B3 procs move into the owner's folder.
Keep behaviour identical. Run focused tests for the touched callers.

| ID | Owner systems (rows naming them) |
|---|---|
| B1 | `SSassets` (asset_cache, tgui, iconforge, belly_overlay, client procs, icons) |
| B2 | `SSlighting`, `SSplanets` (lighting, sunlight, solar, turf_changing, weather events, look_up) |
| B3 | `SSsupply`, `SScontracts`, plus every B3 `contracts` row (`code/modules/contracts/`, computers, PDA, shipping events) |
| B4 | `SSemergency_shuttle`, `SSticker`, `SSjob` (gamemodes, admin panels, new_player, timeclock, roundend) |
| B5 | `SSair`, `SSmachines`, `SSgarbage`, `SSatoms`, `SSmapping` (atmos, power grid, benchmarks, map_template, map_resolvers, reference_tracking) |
| B6 | Everything else: `SSshuttles`, `SSpersistence`, `SSmedia_tracks`, `SSplants`, `SSxenoarch`, `SSflight`, `SSnightshift`, `SSevents`, `SSantag`, `SSmotiontracker`, `SSnerdle`, `SSdbcore`, `SSradiation`, and `holomaps` B3 |

## Group C: silicon entry (`tools/ci/silicon_entry_baseline.txt`, 103 rows)

`helper_actor_check` (89) and `handler_actor_istype` (14) are legacy ways silicons reach machines (`issilicon(user)` / `istype(user, /mob/living/silicon)` inside handlers).
Read `tools/analyze/src/lints/silicon_entry.rs` for the intended form, and follow a type that already uses it (`git grep`).

| ID | Files |
|---|---|
| C1 | rows under `code/game/machinery/` |
| C2 | rows under `code/_onclick/`, `code/_helpers/`, `code/modules/` |
| C3 | all remaining rows |

## Group D: small cleanups

| ID | Task |
|---|---|
| D1 | Remove the 36 leftover edit-marker comments (`git grep -i -E '//\s*(CHOMP\|VORE\|YW\|DQ)(Edit\|Add\|Remove)' -- code`). Keep the code; delete dead commented-out code inside markers. No behaviour change. |
| D2 | Fix the 50 rows of `tools/ci/doc_snippets_baseline.txt`: update snippets in `doc/rewrite/*.md` (not `archive/`) to names that exist today, or delete snippets for things that are gone. Docs only. |
| D3 | `tools/ci/decl_baseline.txt` `init_visuals` (23): constant `icon_state` etc. set in `Initialize()` becomes the type default. Run `dq_look_pin`. |
| D4 | `tools/ci/decl_baseline.txt` `destroy_drop` (6) and `destroy_effects` (5): move each `Destroy()` override's consequences into `on_destroy(force)` and delete the override. Add a focused test per type showing that qdel still drops the contents or plays the effect. |
| D5 | `tools/ci/decl_baseline.txt` `init_new_child` (10), `init_reagents` (1), `init_registry` (1), `init_scheduling` (1): follow each rule's hint in `tools/analyze/src/lints/decl*.rs`. |
| D6 | `tools/ci/escape_hatches_baseline.txt`, `usr_content` (130): replace `usr` outside verb procs with the acting mob passed in. Split by top-level directory if large. |
| D7 | `tools/ci/op_order_baseline.txt` (`relative_priority` 27) and `tools/ci/lifecycle_counts_baseline.txt` (the SDQL `qdel` define): follow the lint hints. |

## Group E: gate speed (test-only; no gameplay code)

| ID | Task |
|---|---|
| E1 | `all_clothing_shall_be_valid` takes about 130 s of the 8-minute gate test world. Move the whole-type sweep to the exhaustive tier (`--tier=all`). Add a `.../representative` normal-tier test that checks one subtype per clothing slot and per distinct icon file, following the exhaustive/representative pattern in `doc/testing.md`. |
| E2 | The breathing tests take about 58 s of the gate world: they wait in real time. Make them advance with `test_driver_begin()` / `test_time()` (doc/testing.md, "The kernel clock") and keep the same assertions. |
| E3 | `dx_menu_order` takes about 36 s. Profile it with `--profile-tests` and remove the waste without weakening what it checks. |
| E4 | The merge gates rebuild the analyzer's `cargo test` binary every time (4 min 13 s). Cache the built test binary by the hash of `tools/analyze` sources + `Cargo.lock` + toolchain, under `E:/dq-cache/analyze-test`, the same way `tools/build` caches the analyzer binary. On a hit, only run the tests. Add a `tools/ci/` test for hit, miss and invalidation. |
