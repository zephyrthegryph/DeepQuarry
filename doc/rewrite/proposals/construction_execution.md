# Construction and relationship execution

Implementation on `framework`, 14 December 2026. These changes keep the existing public DM forms. [Current contract and measurements](native_capability_runtime.md) · [Relation profile](join_relation_cost.md) · [Authoring reference](../api_reference.md)

## Implementation and evidence

| Operation | Selected path | How to compare or disable |
|---|---|---|
| Single relationship | [own_validate_table](../../../code/engine/refs/table.dm) derives a sparse dispatch table from resolved declarations. [rel_set](../../../code/engine/declare/relations.dm) specializes attaching an empty plain reference and adopting without movement. Dynamic hooks, type checks, publication and ownership stay live. | `GLOB.rel_write_shadow` compares the choice and executes ordinary dispatch. Clear `GLOB.rel_write_specialize` for ordinary writes. See `relation_write_plan_parity`. |
| Human anatomy | [private_join_body](../../../code/content/mob/new_player/new_player.dm) marks the root's own constructor record. [The builder](../../../code/content/mob/living/carbon/human/species/species.dm) resolves parents before children. [ledger_birth](../../../code/engine/refs/containment/api.dm) admits each newborn where it already lives. Observed children publish at normal init completion. The rest publish in order after validation. | Clear `GLOB.direct_human_birth` before factory entry. Live creation, custom parts and transplants retain normal placement. `join_private_tree` alternates paths under paired seeds. |
| Storage | [Grid settlement](../../../code/library/containers/cell_grid.dm) uses one forward cursor for single cells and exact sizing for compatible ledgers. The cursor expires at the end of the pass. | Clear `GLOB.cell_grid_single_fill`. `construction_grid_fills` separates spawned contents from transfers. A live transfer still checks admission and resettles after movement. |
| Chemistry | [Starting doses](../../../code/library/reagents/reagents.dm) reuse the declaration's proof of inertness. The oxygen kit had 46 additions to 46 separate holders. Each dose still runs the ordinary insertion callback. | Clear `GLOB.reagent_single_template`. See `construction_reagent_fills`. |
| Wear | [Equipment](../../../code/content/mob/inventory.dm) checks the actual lobby-owned body before skipping a redundant final refresh. Ledger and item callbacks still run. | Omit the optional lobby argument to `wear_next` for ordinary wear. See `join_outfit_drawn_staged` and `join_outfit_drawn_interrupted`. |

### Profiling procedure

Build the runtime's `explore` example with `--features rustydream-bvm/boundary-profile` for [replacement counters](../../../runtime/crates/bvm/src/replace/boundary.rs). Run `join_dispatch_cost` alone, then repeat with `profile_private=1`. The first window covers four warm bodies and the second covers rank equipment. Arguments count values passed to callbacks. Allocation counts come from the process allocator and can include concurrent activity. Local time excludes explicit callbacks. A callback can enter another replacement, so never sum inclusive rows. Use the normal executable for elapsed runs.

The initial ordinary construction window recorded 172 ledger entries, 3,608 callbacks, 2,832 field accesses and 860 index operations. Of 31.70 ms inside that replacement, 30.79 ms ran under callbacks. There were zero fallbacks in that row. The whole window took 286.71 ms. Even eliminating all 0.92 ms of local ledger work would save at most 0.23 ms per body. Keep admission and gameplay in DM and avoid intermediate transfers. This is an attribution run only. The first image ran the DM version of `ctor_setup_rows` because a diagnostic line moved.

For elapsed runs set `body_samples=21` in the world parameters, check every test result and pass five independent logs from one host to [construction_report.py](../../../tools/ci/construction_report.py) with `--gate`. It rejects fallback or missing pairs and drops the first pair per boot. The body fixture includes construction through synchronous publication. Cleanup, queued presentation, outfit and user interaction fall outside its timer.

### Results on the framework branch

The direct trace had 88 ledger entries for four bodies (22 each), 1,928 callbacks, 1,584 field accesses and 440 index operations, with zero ledger fallbacks. This removes 21 intermediate entries per human. No additional native replacement is justified by those counts. Specialized reference dispatch passed behavioral comparison, but its independent time benefit remains unproven. A new ownership mirror would not remove the observed downstream callback cost.

Five boots on each host passed the eight focused workloads. The RustyDream runs used the normal build without boundary tracing. Construction figures are milliseconds from the fixture timer. Both arms shared a world, alternated order and reset the RNG for each pair. The sample series spans revisions of the cleanup and parity tests. Builds and other test worlds overlapped portions of these runs. Treat them as development measurements. Repeat on an idle machine with a single pinned image before setting a release threshold.

| Host and path | Warm samples | Median | p95 | Max | Below 25 ms |
|---|---:|---:|---:|---:|---:|
| RustyDream ordinary | 100 | 99.03 | 133.10 | 162.23 | 0 |
| RustyDream direct | 100 | 89.21 | 110.38 | 147.63 | 0 |
| DreamDaemon ordinary | 100 | 87.25 | 100.11 | 151.35 | 0 |
| DreamDaemon direct | 100 | 77.40 | 89.19 | 92.53 | 0 |

The median within-pair saving was 15.05 ms on RustyDream. The first ordinary/direct pairs per boot were 97.42/96.27, 71.65/87.30, 128.67/126.13, 110.50/89.13 and 122.57/99.24. DreamDaemon saved a median 10.33 ms per pair. Its first pairs were 67.78/52.53, 88.67/82.34, 83.24/77.54, 84.46/74.68 and 91.57/85.27. The fixture creates an unrelated human before timing, so these first pairs do not measure a cold first join.

| RustyDream staged wear, five boots | Median cumulative wear | Largest slot | Median final equip | Largest final equip |
|---|---:|---:|---:|---:|
| Intern | 22.71 | 10.92 | 28.22 | 28.75 |
| Site Manager | 64.59 | 21.79 | 56.21 | 60.29 |

Staged wear executes first in this fixture. The ordinary equip following it benefits from warm caches. These figures locate long steps and cannot establish an overall equipment speedup. The final handoff still exceeds one tick. The interruption fixture checks both ranks after each slot, repeated full inventory, rejected wear and cancellation. The staged path eliminates one of three uniform refreshes.

| Spawned single-cell items | Ordinary resident visits | Cursor placement visits | Extra sizing reads | Independent transfer visits |
|---:|---:|---:|---:|---:|
| 1 | 2 | 1 | 1 | 1 |
| 8 | 16 | 8 | 8 | 92 |
| 32 | 160 | 32 | 32 | 1,520 |
| 64 | 576 | 64 | 64 | 6,112 |

Each optimized fill made one settlement and no trial. Individual transfers still conduct independent refusal and commit checks. Sharing those results across moves would require invalidation for changes made by gameplay hooks.

### Follow-up on organ and equipment callbacks

The generated keyed setter for blood DNA already creates its list and publishes a change. Organ creation also allocated an empty list and sent an explicit notification. After the human's final DNA was ready, the reset cleared and repopulated each record, with additional explicit notifications. The new path publishes the final donor once and skips a reset if the sole donor and blood type already match. A second donor still forces replacement. RGB values use independent copies of the consecutive DNA blocks. The `join_organ_snapshot` test covers repeated synchronization, contamination, clearing, and color independence.

In `join_dispatch_cost`, construction calls to `tracked_changed` fell from 301 to 191 per human and `state_changed` from 457 to 347. These are nested counts of the same 110 saved notifications. Inclusive time in `state_changed` was 16.5 ms before and 10.75 and 12.25 ms in the two follow-up profiles. These profiles include test guards.

Equipment sync reuses the mob's compiled button pairs and marks matched keys in place. It still checks every source and grants all new actions in order. The baseline profile recorded 9 ms across 40 action grants per outfit and 11.75 ms in ability sync. Sync took 10.5 and 7.75 ms across the two revisions. Those timings include callbacks and vary with host load. No grant or removal event was deferred.

RustyDream development runs `framework-next-base` and `framework-next-final` used the same three join tests and 11 warm pairs per build. Private median was 83.99 then 59.75 ms, p95 88.49 then 63.66 ms. Warm organ sync was 3.8/3.4 then 1.0/1.2 ms. The whole boot ran substantially faster in the second run, so these two boots cannot isolate the patch's total speedup. No body finished within 25 ms. Site Manager finish still took 49.6 ms after staged wear. Both builds of the revised code passed 99 focused DreamDaemon tests. The final RustyDream runs passed all nine ability panel cases, the organ snapshot and the three join fixtures with zero runtime errors.

### Action grants, callbacks and equipment admission

The first item with a button could trigger a scan of every innate ability on a lobby-owned body. Before a client arrived this granted even hidden actions. The lobby body now uses the existing deferred menu path for its own buttons. Item and seat actions remain live, and an ordinary clientless human still receives its abilities. The staged equipment test releases the body without attaching a client, so it can pay the clientless grant cost in the finish step. Include that cost in the total and measure a connected join separately.

RustyDream stack samples put most grant work below relation writes. Adds now reuse the declaration they just checked. Inserting into an empty plain reference can use the direct path even with a removal hook. Replacement and teardown still deliver that hook. An observer of an unrelated key no longer forces reactive delivery. Starting child lists adopt existing instances and single children directly, preserving the construction order of counted groups.

Admission also paid for menu dependency lists during ordinary placement and reset pooled contexts by field name even on empty checks. Transfer prechecks now merge only requirements when they need an instance plan. Menu evaluation and explicit dependency queries retain the full read set. In the DreamDaemon profile of an ordinary outfit, nine placement attempts took 26.75 ms inclusive. Ability sync took 6 ms across four calls, and the equipment path read fields by name 2,104 times. These measurements overlap. The largest construction self time in that profile was a test-only shared-cache guard, at 3.25 ms across 524 calls.

For stack collection run `join_dispatch_cost` with `join_stack_slices=1` and optionally `profile_private=1`. RustyDream consumes profile requests between VM slices. Use separate unprofiled runs for elapsed time. The paired fixture yields between pairs, outside both timers. An uninterrupted 42-body loop let the kernel reset action depth during construction. The report rejects logs containing that reset or test failure in gate mode. Add `--require-tick` to check warm private bodies and staged outfit totals against 25 ms. Wear includes the peak slot already. The finish step is additional.

Five isolated RustyDream test boots (`framework-grant-pairs1` through `5`) passed all four fixtures with 100 warm pairs. Ordinary body median was 55.06 ms, private median 48.40 ms, private p95 49.99 ms and maximum 52.92 ms. The paired median saving of 6.55 ms compares routes on this build. The anatomy phase alone took a median 26.10 ms, including 16.0 ms for limbs and 9.7 ms for internal organs. Median remaining work was 22.27 ms.

| Role, five samples each | Median peak slot | Median wear | Median finish | Median staged total | Ordinary run second |
|---|---:|---:|---:|---:|---:|
| Site Manager | 8.42 ms | 31.39 ms | 33.60 ms | 65.43 ms | 29.21 ms |
| Intern | 2.64 ms | 9.27 ms | 16.61 ms | 25.88 ms | 25.06 ms |

No private body or complete staged outfit met the tick budget. The fixture always runs staged equipment first, so the ordinary comparison includes warm caches. In the first boot the Site Manager ID and PDA took 9.6 and 14.1 ms on first use, then 2.6 and 3.4 ms. Alternate first use and measure a connected handoff before attributing that gap to staging. The benchmark yield protects this test only. The runtime can still interrupt other sufficiently long synchronous workloads.

### Remaining costs

The ordinary DreamDaemon body trace recorded 234 calls to `rel_set` (2 ms self, 13 ms inclusive) and 457 calls to `state_changed` (4.75 ms self, 16.5 ms inclusive) per body. These overlap. Even removing all the dispatcher self time would leave most of the work. Check the actual consumers before reducing notifications. In the fifth RustyDream oxygen kit trace the 46 link-and-fill calls together took 16.20 ms and 46 total updates took 3.70 ms. The outer setup timer included nested creation and cannot be added to those figures.

### Verification and release boundaries

* DreamDaemon completed 93 tests with no failures. The [body tests](../../../code/tests/unit_tests/join_cost.dm) exercise the seeded structure, ownership, remaining flags, first settled draw, RNG position, dynamic observer delivery, refusal of a live transfer, missing child exception and cleanup. [Equipment](../../../code/tests/unit_tests/join_outfit_drawn_tests.dm), [relation](../../../code/tests/unit_tests/relations_tests.dm), [grid](../../../code/tests/unit_tests/j_closet_resident_cost_tests.dm) and [dose](../../../code/tests/unit_tests/reagent_starting_template.dm) fixtures cover the other paths.
* The bounded staleness sweep saw four queued refreshes after the paired fixture, zero after staged wear and one after the abort test. It found no stale values at those boundaries. The warm construction deletion census was empty. Use the `STEP_COST` self rows for DM execution cost. The `total` rows overlap, including constructors recursively creating other atoms.
* RustyDream separately passed `join_private_tree`, `join_tree_abort`, `join_outfit_drawn_interrupted` and `relation_write_plan_parity` with zero runtime errors. Both test and production images accepted 85 native replacements with no stale or refused rows. The isolated Southern Cross smoke run, started before the last validation extraction and test-input directory change, reached tick 5,852.5 with zero runtime errors before its configured 600-second time limit. No player connected during this smoke run.
* The two early failures were a test expecting only one required uniform refresh and an asynchronous portrait reading a temporary icon after it disappeared. The final suite checks two mandatory refreshes. Test worlds now keep content-addressed portrait inputs beside the output cache, outside the shared temporary directory that other boots wipe.
* Documentation truth passed. The full repository ratchet failed on pre-existing lint families and four unrelated non-UTF-8 files. After replacing an invalid direct deletion in the abort handler with the lifecycle verb, the final changed-file check reported no diagnostics on the affected paths. No baseline was edited.
* Open release gates include isolated performance measurements across the other workloads, a loaded Southern Cross player replay, and resolving the repository gates. The anatomy parity checks compare observable state. They do not prove the order of every possible callback on custom organs. Such bodies remain ineligible.

## Decision

Build a new human's anatomy directly in its final containment tree. Use the same relationship declarations, fields, ledger and callbacks as live gameplay. Separate getting the structure right from notifying observers that it is ready. Prove this on anatomy before extending it to inventories. Keep the public DM experience unchanged.

There are two independent optimizations. Specialize ordinary writes where their obligations are known. During construction, avoid generating temporary moves and repeated work in the first place. Ship and measure these separately. Keep one authoritative graph, including for saves, variable inspection and deletion.

### Budget and evidence

At 40 Hz the entire server has 25 ms. Target warm human creation p95 below 15 ms, leaving 10 ms for other work. Report whether p95 is below 25 ms separately. A staged join can meet the frame budget while still costing much more than a tick in total. Track both costs.

| Observation | Design implication |
|---|---|
| Two RustyDream test boots gave 64.5–80.9 ms for four warm bodies, 105.8–126.8 ms on first measured joins. Warm measured join phases summed to 136.5–165.5 ms. | Keep first-use, warm body, per-frame and total join results separate. These samples establish no percentile. |
| A 64.5 ms body spent 38.3 ms creating organs. Eliminating that whole phase would still leave 26.2 ms. | Also measure capability setup, appearance, species, DNA and vessel work outside the organ phase. |
| DreamDaemon profiled 234 calls to `rel_set` per body, 1.5 ms self and 10 ms inclusive. There were 457 calls to `state_changed` but only 110 to `publish_change`. | Count skipped checks separately from work actually delivered. Never sum overlapping inclusive rows or transfer host timings between engines. |
| The profile recorded 22 organ placements, 21 physical moves, 43 ledger entries and 44 slot callbacks. | Trace each object's first and final holder. Determine which intermediate events have real consumers before removing them. |
| RustyDream created 32 pens in about 5 ms and individually inserted them in about 36 ms. The oxygen kit initialized 50 atoms with 46 reagent additions. | Benchmark placement separately from spawning. Count distinct holders. Forty-six independent fills could leave no chemistry batching opportunity. |

## The execution contract

### 1. Compile the work required by each field

Extend the existing generated change plans in [plans.rs](../../../tools/analyze/src/gens/plans.rs) and the baked ownership declarations. Resolve inherited entries and capability contributions in their existing order. Reuse interned field keys and the compiler's field and proc identities. Never serialize these build-local numbers into player saves.

For each resolved type and field, the plan references the existing declaration and carries these facts.

| Fact | Contents |
|---|---|
| Store | Typed access, nullability, equality rules, singular or collection, relationship kind, expected target type |
| Structural obligations | Ownership stamp, disposal, inverse endpoint, conflict policy, uniqueness, slot identity, indexes |
| Synchronous readers | Admission, stat inputs, activation, lifecycle, required draw hops and ordered hooks |
| Deferred readers | Existing birth keys, downstream invalidations, baseline requirements and initial presentation |
| Uncertainty | Unknown override, dynamic key, unresolved dependency or callback requiring the general path, with reason |

Generate shared execution paths by obligation set. Avoid a separate generated procedure for every type and field. Account for generated code size, cold load, retained bytes and compile time. Emit no extra table for fields that use the general implementation exclusively.

**Example.** A simple single reference can read once, return on equality, validate the target, maintain required reference bookkeeping and store. It may skip static publication probes only if the plan proves them unnecessary and the live receiver has no applicable dynamic readers. An owned field must also preserve adoption, stamps and old-child disposal. A paired link still resolves conflicts on both endpoints. A slot still runs admission. These are different obligations even when they all look like assignments.

Check live watches, pending operation reads, instance hooks, grants and overrides at the write. Recheck after any callback that can change them. Use the existing registration and invalidation mechanisms. When the proof is incomplete use normal dispatch before making any mutation. Preserve existing no-op, null versus zero, invalid input, deletion and refusal behavior. Keep the current pre-table startup path. Extend `explain_capability_plan` to show selected path, obligations and fallback reason.

### 2. Scope construction to one fresh tree

Extend [atom init](../../../code/world/systems/atoms_init.dm) and [construction birth](../../../code/engine/change/refresh.dm). A construction transaction here means a synchronous boundary for a private graph's publication. Arbitrary DM effects cannot be rolled back.

* Start only from a verified factory building a fresh, unpublished root, initially the staged late-join body made in nullspace. A null location alone does not prove privacy. A spawn directly on a live turf stays on the ordinary path until its visibility and entry effects are audited.
* Enroll only new children explicitly created by the root's approved starting relationships. Nested approved children share the root boundary. A callback creating an unrelated object receives normal behavior. Existing objects, transplants and equipment taken from a player never become private merely because the builder touches them.
* Keep scope state in the existing init context. Retain the root and children through normal ownership. Track participating handles in deterministic construction order, their actual final slot, the existing construction notes and whether each birth has run. Use existing generation-checked handles. Add no permanent field to every atom.
* Keep field values, inverse links, capacity, parent, location, slot indexes, required stats and synchronous gameplay queries correct immediately. Defer only proven final-state work. Independent events such as a transfer notice are ordered occurrences and cannot be collapsed like repeated invalidations.
* Finish the scope before any yield, job checkpoint, player exposure, world registration or external effect. Do not enclose the whole join in a global batch. The [existing state batch](../../../code/engine/change/batch.dm) covers unrelated writes while active and publishes completed writes on exceptions. Retain it for its existing synchronous uses.

| Stage | Actions and boundaries |
|---|---|
| Plan | Resolve type, parent order, exact destination and known requirements. Decline the optimized route for dynamic construction, unknown callbacks, observable temporary slots or dependencies on intermediate movement. Do this before allocating or consuming randomness. |
| Construct | Create in existing deterministic order. Keep each mandatory setup step, baseline capture and derived read at the point gameplay expects it. Write final relationships once. Account for every new child immediately so cleanup can find it even on refusal. |
| Validate | Verify liveness, owner and inverse consistency, occupancy, capacity and key uniqueness for touched members. Check mandatory children. Compare the actual structure with planned destinations. Never scan the world. |
| Publish | Seal enrollment. Finish each deferred birth once in recorded normal completion order, preserving held-record delivery and setup baselines. Use existing relation-before-state ordering where a batch applies. Deduplicate only equivalent final-state keys per receiver in first-write order. Keep channel bits and delivery flags. Draw from settled state through the normal refresh queue. |
| Exit | Release temporary storage and restore init flags even on faults. Only now hand the completed root to the caller. A later join job stores ordinary committed objects. |

**Failure rules.** A refused optional child follows the same skip or replacement policy as today. Missing required children fail the build. Before publication, dispose of the private tree and any unattached allocations through normal lifecycle cleanup. Discard only unpublished private notes. A live external write always keeps its normal delivery. If a runtime guard changes after mutation, finish from the current cursor using ordinary semantics only if previously skipped work remains provably unobservable. Otherwise fail the private build. Never replay constructors, random rolls, callbacks or notices. During publication, revalidate handles after callbacks, skip deleted receivers and use the existing fault-drain rules. Preserve the original fault, suppress handoff of a failed body and log any irreversible effects. Once exposed, use ordinary live teardown.

An unknown hook is a reason to stay general. A proven hook needing early publication is a boundary. Close the private portion before the hook, then continue normally. Do not defer a hook that supplies a value needed by the next line. Do not change global `silent_construction` during a build.

### 3. Apply the contract to actual workloads

**Anatomy first.** [Species construction](../../../code/content/mob/living/carbon/human/species/species.dm) already selects parents before children. Today [organ setup](../../../code/domains/body/organs/organ.dm) uses a living location to discover the body. Simply constructing in the final limb would skip body setup. Pass the intended body and final parent through the existing construction parameters before setup, then share one initialization path for species, DNA and required ownership. Resolve the root to the human, each child limb to its parent and internals to their declared containing parts. Preserve species-specific placement overrides.

For a supported fresh body, the target is one final ledger registration per part and zero temporary location transfers. Use the normal ledger as the sole writer. Preserve [attachment](../../../code/domains/body/parts/attach.dm), owner queries, tag indexes and the ability of later setup to find earlier limbs. Trace the two blood DNA passes against actual DNA revisions. Keep both if the data changed. Keep live replacement, surgery, damage and recovery unchanged. Compare the final tree and hook traces with the ordinary route, allowing only documented unobserved intermediate events to disappear.

**Storage.** [Spawn lists](../../../code/engine/refs/containment/runtime.dm) create children directly. The pen benchmark instead measures individual transfers. Cover both. Reuse [grid settlement](../../../code/library/containers/cell_grid.dm) with one scratch occupancy for a stable holder, in spawn order. Preserve saved cells, rotation, nesting, expansion and first-free order. Update the authoritative ledger and required placement before the next admission. Rebuild scratch occupancy if a callback changes size or moves an earlier item. Handle uncertain sizes using existing trial placement. Retain per-item refusal, spill and overflow behavior. Never bypass player transfer requirements. Test 1, 8, 32 and 64 entries and count layout scans, including trials. For a fixed grid of single-cell items, aim for one occupancy build and a monotonic free-cell cursor.

**Reagents.** Group metrics by holder in [add_reagent](../../../code/domains/world_model/reagents/holder.dm). Only combine work inside an initially empty holder with multiple predetermined additions and no intermediate reader or reaction. Maintain capacity and ordered merges on every addition. Preserve per-entry data, incompatible blood, lookup order, volume, flags and return values. Any custom mixing, observable per-add callback or intermediate reaction stays on its original route. If most holders receive one addition, optimize fresh holder setup and linking instead. No cross-holder merging.

**Equipment and joins.** Keep [late join](../../../code/content/mob/new_player/new_player.dm) and [outfit wear](../../../code/content/outfits/outfit.dm) as the scheduling and policy owners. Each scheduled slice ends with coherent state. Within it preserve slot order, prior equipment reads, restrictions, refusal messages, held actions, factors, ID and PDA dependencies. Combine only redundant final inventory and presentation refreshes. An interrupted join releases the prepared body and reserved job through existing cancellation. If an indivisible operation exceeds budget, report the overrun. Smaller job slices cannot fix its execution time.

### 4. Native boundary

Start with DM parity and operation counts. Measure the [existing Rust attachment path](../../../runtime/crates/game-fast/src/attachment.rs) for VM calls, field access, argument allocations, index operations and callback time. Choose one native experiment only when the remaining cost is demonstrated. A pure placement calculation over compact footprints is a good candidate if occupancy dominates. If DM callbacks dominate, remove redundant triggers first.

Accept a bounded sequence of existing handles, field or slot IDs and primitive inputs. Validate plan version, types, handles and all supported shapes before effects. For pure work return proposed placements or indexes for the authoritative writer to validate and apply. For effectful work use the existing replacement contract, release mutable borrows before calling DM, revalidate on return and track the next unexecuted step. No second ECS mirror, worker access to live objects or native copies of gameplay policy. Count refusals and fallback reasons. Gate each replacement on differential tests for both test and production images and account for marshaling in the timing.

## Delivery checklist

Checked stages have implementation and fixture evidence above. Release gates are tracked separately below. A stage can conclude that an optimization is unwarranted if the profile and decision are recorded.

- [x] **Baseline.** Capture both hosts, counts, first and warm measurements. See linked reports above.
- [x] **1. Attribution.** Extend existing profiler and join fixtures. Split each workload into allocation, relationship validation, storage/index writes, gameplay callbacks, reactive delivery and presentation. Count callbacks across the VM boundary, native hits and fallbacks, temporary allocations, queue depth and discarded work. Use exclusive times or nested spans, never an inclusive sum. Collect timing with tracing off separately.
- [x] **2. Specialized writes.** Compare the generated decision with ordinary dispatch in read-only shadow mode. Enable only proven cases. Test null, same target, invalid type, ownership conflicts, paired refusal, dynamic observers registered mid-operation, reentrancy and handle reuse.
- [x] **3. Private anatomy.** Add the scoped birth boundary and final-parent route for a default human. Compare normalized graphs, callback order, RNG position and first rendered state. Inject refusal, deletion, exceptions, new observers and unrelated live writes. Verify zero surviving construction flags, leaked records or duplicated hooks. Expand species only with parity.
- [x] **4. Storage and chemistry.** Test spawn fills, individual inserts, mixed footprints, nesting, save/reload, reactive and inert fills. Compare refusal details, placement order, indexes and actual contents. Record scan growth and distinct reagent holders.
- [x] **5. Equipment.** Compare Intern and Site Manager, cold and staged joins, interruption after each slot, full inventory, a rejected item, and a live equip immediately after handoff. Record largest atomic step separately from total CPU and wall time.
- [x] **6. Native decision.** Benchmark each justified candidate enabled and disabled on the same image. Require preserved observable behavior and a repeatable end-to-end gain beyond run variation. Document a DM-only decision if faster or simpler at equivalent cost.
- [ ] **7. Rollout.** Rebuild through the shared compiler, run focused and broader regressions, ratchets, replacement checks, and a Southern Cross replay. Independently disable each optimization at an operation boundary through existing plan selection. Retain the ordinary path for unsupported cases. Update the API reference when implementation changes any supported form.

### Measurement and release gates

Use identical seeds, map, outfit, admission order, build settings and machine priority. Alternate baseline and candidate. Separate profiler runs from elapsed runs and exclude concurrent builds. Start with the existing `join_dispatch_cost`, `join_phase_cost`, `join_outfit_drawn_staged`, `closet_fill_cost` and `item_cost_one` cases. Collect at least 100 warm samples per workload across five independent boots per host. Report first samples individually, then warm median, p95, maximum, total CPU, wall time, peak atomic step and memory. Include cleanup and any delayed work in a separate through-settlement measurement. Report actual live tick distributions separately from headless tests.

Targets are provisional. Warm p95 body under 15 ms, ordinary equip under 0.5 ms, and loaded p95 tick under 25 ms. Track warm total join work toward 30–50 ms across scheduled steps. Report cold joins independently. Do not claim success by reducing visible stalls while moving equivalent work to the next frame. Reject a path that changes gameplay, loses an event, exposes an incomplete graph or leaks ownership even if it hits every timing target.
