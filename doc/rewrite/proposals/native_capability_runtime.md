# Native execution and DM capability authoring

Next design: [Construction and relationship execution](construction_execution.md). Its checklist covers the remaining performance work and distinguishes proposed behavior from the framework already available.

The contract is one authoritative set of DM fields, lists and live entities. The compiler resolves numeric field and proc identities. Rust can accelerate the bookkeeping, while DM defines gameplay policy and synchronous callback order. Unsupported shapes must fall back before mutations. Never replay an effect after a callback. Never carry a mutable world borrow across DM calls or a construction batch across a yield.

A Site Manager join motivated this work. The earlier trace attributed 138.5 ms to human creation and 113.3 ms to equipment. Five items took 4.1 ms to construct and 40.9 ms to wear. These are baseline observations. Targets are p95 ticks under 25 ms, human construction under 15 ms and simple equips under 0.5 ms. Measure production before claiming a gain.

A checked framework item has a callable implementation and a verification path. The verification record below distinguishes tests run from pending checks. Rollout and performance are separate gates.

## Native runtime

- [x] N1. Inspect per-operation execution costs, fallback and mutation counts. Protect references across deletion and reuse.
- [x] N2. Accelerate ownership and attachment with authoritative forward and reverse storage, preflight and ordered cleanup.
- [x] N3. Use compiled read metadata, current dynamic observers and ordered invalidations. Support stat folding and presentation updates.
- [x] N4. Run construction from shared plans with bounded jobs and ordered DM lifecycle hooks.
- [x] N5. Resolve spatial interest and materialize render state on demand. Workers consume immutable snapshots only.
- [x] N6. Compare native execution against DM for the covered operations including ordering and deletion.
- [ ] Rollout. Replay a full human loadout and machine removal, save and reload, inspect variables and measure startup and joins before retiring code.

## DM authoring

- [x] D1. Inspect resolved definitions with provenance and cost attribution.
- [x] D2. Validate configuration, composition, dependencies, conflicts and explicit overrides on declarations and grants.
- [x] D3. Explain relation endpoints, ownership and teardown.
- [x] D4. Provide typed activation-local state and tracked mutation.
- [x] D5. Expose derived values and their dependency graph.
- [x] D6. Derive lifecycle masks and guard batches against failed construction.
- [x] D7. Query required, excluded and active capabilities with changes, spatial scope and enter/exit tracking.
- [x] D8. Connect presentation invalidation to declared reads.
- [x] D9. Provide editor discovery, definition lookup, references and inheritance through the existing compiler model.
- [x] D10. Generate invariant checks and compare runtime behaviour.

Keep CAPABILITIES roots and ordered parts, interned capability definitions, scoped activation, generated setters, action requirements and system membership. Extend their existing owners. A query must never create state or activate a definition. Changes to derived views may coalesce. Gameplay admission and effects remain synchronous. For the first migration exercise a human with equipment and a machine with a removable capability, then verify the same operations with replacements disabled.

## Before and after in the game

### Gas watches

The old declaration repeated both its hook mask and the state type.

```dm
CAPABILITY_TYPE(gas_watch, CAP_GAS_WATCH, /datum/capability/lib/gas_watch, key = NONE, air = null, mask = GAS_DEPENDENCY_ALL, changed = null)

/datum/capability/lib/gas_watch
	holder_hooks = HOLDER_HOOK_INIT | HOLDER_HOOK_DESTROY

/datum/capability/lib/gas_watch/cap_data_type()
	return /datum/cap_data/gas_watch
```

The new declaration in [gas_watch.dm](../../../code/domains/atmos/gas_watch.dm) leaves the init and teardown methods in place.

```dm
CAPABILITY_TYPE(gas_watch, CAP_GAS_WATCH, /datum/capability/lib/gas_watch, key = NONE, state_type = /datum/cap_data/gas_watch, air = null, mask = GAS_DEPENDENCY_ALL, changed = null)
```

The generator emits the mask and type method. The existing helper now returns `gas_watch_state(act)`. The generated reader checks activation identity, handles a dead activation and uses the existing owned state. Mixture selection and the actual callback remain in DM.

### Tethered items

The two halves store different records. The previous code repeated the null check and selected a generic untyped allocator at each creation site.

```dm
var/datum/cap_data/tether_host/host_data = host_side ? activation_data(host_side) : null
var/datum/cap_data/tether_handheld/handheld_data = handheld_side ? activation_data(handheld_side) : null
```

[The new calls](../../../code/content/behaviours/tethered_item.dm) express which side is expected.

```dm
var/datum/cap_data/tether_host/host_data = tether_host_state(host_side)
var/datum/cap_data/tether_handheld/handheld_data = tether_handheld_state(handheld_side)
```

The read path uses `tether_host_state(A, FALSE)` to avoid creating state when checking an unpaired item. Passing the other activation returns null. The relation remains authoritative.

### Wires and swarming

[Wires](../../../code/library/machine/wires.dm) previously read `act?.data`. It now calls `wires_state(act, FALSE)` in the peek and teardown paths. The existing wire factory still chooses the concrete machine record. [Swarming](../../../code/content/behaviours/swarming.dm) retains its moved notice and init callback. The old two-line holder mask is generated from that callback.

### Late join

The existing cursor in [new_player.dm](../../../code/content/mob/new_player/new_player.dm) now requests `one_per_pass = TRUE`. Previously one pass could drain several phases of the same join. Preparation, preferences and commit can now give other jobs a turn. A single phase can still overrun. Only use `batch_writes = TRUE` for steps whose observers may safely wait for the step boundary.

## Production examples from history

These excerpts use commit `7346d72f07c` for the historical DM design. The content migrations were already in master at `f52ab1155b9`. The new framework changes the shared execution of those declarations.

### Smartfridge

Previously `code/datums/wires/smartfridge.dm` directly scheduled the machine when a wire was pulsed. Its cut handler repeated the scheduling decision.

```dm
/datum/wires/smartfridge/on_pulse(wire)
	var/obj/machinery/smartfridge/S = holder
	switch(wire)
		if(WIRE_THROW_ITEM)
			S.shoot_inventory = !S.shoot_inventory
		if(WIRE_ELECTRIFY)
			S.seconds_electrified = 30
		if(WIRE_IDSCAN)
			S.scan_id = !S.scan_id
	if(S.shoot_inventory || S.seconds_electrified > 0)
		MACHINE_WAKE(S)
	else
		MACHINE_SLEEP(S)
	..()
```

In [the current fridge](../../../code/content/food/kitchen/smartfridge/smartfridge.dm) the shared wire definitions change stats and the machine declares the combination that runs its work.

```dm
	space(SPACE_PANEL, door = nameof(panel_open))
	wires(name = "Smartfridge", count = 3, tools = FALSE, status_lines = PROC_REF(wire_lights))
	extend(/datum/act/touch_wires, instead(then(PROC_REF(wire_touch_shocks))))
	shock_wire(stat = STAT_ELECTRIFIED)
	id_scan(stat = STAT_SCAN_ID, pulse_value = FALSE)
	item_throw(stat = STAT_SHOOT_INVENTORY)
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(throw_frame)), when = all_of(STAT_OPERABLE, STAT_SHOOT_INVENTORY))
```

The secure version overrides just its differences.

```dm
CAPABILITIES(/obj/machinery/smartfridge/secure)
	configure(wires(count = 4, randomize = TRUE)) // a dud beside the three, and each fridge its own colours
	extend("release", needs(req(PROC_REF(ui_gate), silent = TRUE)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)
```

The shared wires definition now generates its lifecycle mask and typed state accessor. The smartfridge test exercises the actual machine.

### Atmospheric meter

The former `code/game/machinery/atmoalter/meter.dm` manually disarmed its watch and scheduled a machine step.

```dm
/obj/machinery/meter/proc/wake_from_gas()
	unregister_gas_dependency()
	MACHINE_WAKE(src)

/obj/machinery/meter/machine_step()
	if(!target_ref())
		icon_state = "meterX"
		return PROCESS_KILL

	if(!operable())
		icon_state = "meter0"
		return PROCESS_KILL

	var/datum/gas_mixture/environment = target_ref().return_air()
	if(!environment)
		icon_state = "meterX"
		return PROCESS_KILL

	var/env_pressure = environment.return_pressure()
	icon_state = pressure_icon_state(environment)
```

The current [pressure meter](../../../code/content/machinery/atmoalter/meter.dm) names its pressure dependency and follows a replacement mixture when a network is rebuilt. It suppresses unchanged radio reports.

```dm
CAPABILITIES(/obj/machinery/meter)
	setup(PROC_REF(aim_at_pipe))
	configure(uses_power(channel = ENVIRON, idle = 15))
	gas_watch(air = nameof(watched_air), changed = PROC_REF(gas_changed), mask = GAS_DEPENDENCY_PRESSURE)
	on_change(nameof(needle), ANY, then(PROC_REF(needle_moved)))
	examine_line(PROC_REF(gauge_text))

/obj/machinery/meter/proc/gas_changed(list/observation, index)
	refresh()

/// Reads its gas again: the needle, and a radio meter's report when the kPa it sends changed. Follows the pipe to a new mixture (a rebuilt network).
/obj/machinery/meter/proc/refresh()
	var/datum/gas_mixture/environment = target_ref()?.return_air()
	if(environment != watched_air)
		atmos_air_set(src, nameof(watched_air), environment)
	if(!target_ref() || !environment)
		set_needle("meterX")
		return
	if(!operable())
		set_needle("meter0")
		return
	set_needle(pressure_icon_state(environment))
	var/kpa = round(environment.return_pressure())
	if(frequency && kpa != sent_kpa)
		sent_kpa = kpa
		broadcast(kpa)
```

The gas watch registration and typed state changes above apply to this path. The following two examples compare master directly with this branch.

### Equipment and storage

[The DM ledger](../../../code/engine/refs/containment/ledger.dm) is still the reference and fallback. Previously the VM interpreted the entire transition, including this accounting and notification sequence.

```dm
	var/list/things = slots[id]
	things += thing
	used[id] += cost
	tracked++
	. = TRUE
	if(thing.containment_move_flags())
		adjust_hooked(1)
	PUBLISH_CHANGE(holder(), SLOT_OCCUPANCY_KEY)
	holder().on_slot_changed(id, thing, TRUE)
	PUBLISH(holder(), slot_inserted, thing = thing, slot_id = id)
	entity_slot_entered(holder(), thing, def)
	activations_slot_enter(thing, holder(), id)
	if(thing.slot_hooks_enabled())
		thing.on_slotted(holder(), id, flags)
```

[The native transition](../../../runtime/crates/game-fast/src/attachment.rs) now applies both directions to the same lists. The binding supplies field and call IDs. This excerpt ends at the first publication.

```rust
    let op = if INSERT { ADD } else { SUB };
    let step = if INSERT { 1 } else { -1 };
    let slots = n.get(ledger, FieldKey(1))?;
    let contents = n.index(&slots, &id)?;
    n.augment(op, contents, thing.clone())?;
    let used = n.get(ledger, FieldKey(2))?;
    let old = n.index(&used, &id)?;
    let new = n.augment(op, old, cost)?;
    n.set_index(&used, &id, new)?;
    increment(n, ledger, FieldKey(3), step)?;
    if n.call(thing, CallKey(2), vec![])?.truthy() {
        n.call(ledger, CallKey(3), vec![Value::num(step)])?;
    }
    // From here every listener sees the committed slots and accounting.
    let h = holder(n)?;
    n.call_def(
        ProcKey(1),
        Value::Null,
        vec![h, Value::text("slot_occupancy")],
    )?;
```

Once mutation begins there is no retry through the interpreter. DM still handles the slot policy and callbacks. The differential tests exercise duplicate insertion, removal and repeated removal.

### Relation callbacks that delete an owner or throw

Master resolved the owner once and let the first fault terminate delivery.

```dm
/proc/rel_write_batch_commit()
	if(GLOB.rel_write_batch_depth <= 0)
		stack_trace("rel_write_batch_commit() without rel_write_batch_begin()")
		return
	if(--GLOB.rel_write_batch_depth)
		return
	var/list/batch = GLOB.rel_write_batch
	GLOB.rel_write_batch = null
	for(var/handle in batch)
		var/datum/holder = handle_get(handle)
		if(QDELETED(holder))
			continue
		for(var/var_name in batch[handle])
			own_field_changed(holder, var_name)
```

[The new commit path](../../../code/engine/refs/table.dm) checks liveness for each field, restores evaluation guards and drains the other receivers before throwing the original fault.

```dm
/proc/rel_write_batch_commit()
	if(GLOB.rel_write_batch_depth <= 0)
		stack_trace("rel_write_batch_commit() without rel_write_batch_begin()")
		return
	if(--GLOB.rel_write_batch_depth)
		return
	var/list/batch = GLOB.rel_write_batch
	GLOB.rel_write_batch = null
	// A publication can delete its receiver or throw. Leave the next
	// relation readable and report the original fault after the whole batch.
	var/exception/first_fault
	for(var/handle in batch)
		for(var/var_name in batch[handle])
			var/datum/holder = handle_get(handle)
			if(!holder || QDELING(holder))
				break
			var/prior_pure_depth = GLOB.op_pure_depth
			var/prior_output_depth = GLOB.derived_evaluating
			try
				own_field_changed(holder, var_name)
			catch(var/exception/fault)
				GLOB.op_pure_depth = prior_pure_depth
				GLOB.derived_evaluating = prior_output_depth
				if(first_fault)
					report_caught_exception(fault, "Additional relation batch publication fault")
				else
					first_fault = fault
	if(first_fault)
		throw first_fault
```

## How to inspect a change

1. Run `analyze sem caps definition CAP_GAS_WATCH` for the declared selector, defaults and generated state reader. `analyze sem caps refs gas_watch` finds source candidates. `analyze sem caps plan /obj/machinery` lists the inherited declaration order. See [editor protocol](../../../tools/analyze/README.md).
2. Use Explain Type on a live holder to check its merged definitions, active sources, relation policies and output dependencies. Use the existing opt-in census to see inclusive attach and detach counts, total time and peak time grouped by definition and holder type.
3. Use `BVM_PROFILE` for replacement counters. The new native paths cover initialization and input plan lookup, ownership guard and stamps, reverse rows, slot definitions and ledger updates, activation lookup, reactive readers and stat folding. A body mismatch leaves DM in charge.
4. Compare demand-driven map population with `BWORLD_MAP_INTEREST=0`. The first camera materializes its regions. Unobserved regions become eligible for eviction after five seconds. This avoids building every appearance before a player needs it. Dense world storage, shared appearance IDs, live wire identities and simulation still exist.

## Verification

Compile both images through the shared build. Compare every covered body with the replacement lock, including test-only variants. Run the native_game integration suite against a production image. BVM_PROFILE reports inclusive peak time, DM creations and deletions, pushed frames, change in list generation and faults alongside calls, fallback and verify counts. List generation includes mutable borrows. Nested costs overlap and must not be summed. An empty result and an unmeasured result are different.

### Branch verification, 2026-12-14

- 71 focused DM tests passed. The first run exposed a by-name writer that refused null on an uninitialized test-only list. The generator now accounts for the test declarations omitted from the production write census. The rerun includes `e1/list_state_dimensions`, nested reconfiguration, grant replacement, relation faults, job completion faults and the real machine and behaviour tests.
- 15 native game tests passed on each of the production and test images, including replacement installation. 20 game-fast tests and 186 world tests passed, with 22 ignored in the world run. The analyzer passed 24 declaration and two editor tests.
- The production build succeeded. Repository-wide checks still report lint violations and invalid UTF-8 in other files. No baselines were changed.

### Performance implementation checklist

- [x] Split ordinary rank wear across scheduler passes. The lobby holds an unplaced body. Site Manager, Head of Personnel, Secretary, Assistant, Visitor and Intern jobs opt in when there is no custom loadout. The DNA input copy has a dedicated pass. Each wear pass equips one slot from a private snapshot. Validate the job, outfit, title and spawn before publishing. Jobs with custom equipment, loadouts, silicon and consent-dependent routes retain their ordering. Account creation, access cards, survival gear, hand items, fingerprints and post-equip effects still run at commit. Body construction and an individual slot are indivisible.
- [x] Separate cacheable look preparation from presentation. If a first draw exhausts its budget after storing a pure result, refile the atom once. Recompute its key on retry and apply current state. Direct draws, watchers, effects and nonvisual outputs retain synchronous semantics. The existing cache tracks its size and trims 64 entries at capacity instead of dropping all 40,000. The connection worker checks source registrations, reuses byte-identical recipes and skips checksumming an already registered frozen DMI. Dream Seeker renders the supplied layers. The server chooses those layers and resolves authoritative appearance state.
- [x] Index registered capability queries. A subscription checks its initial population once. Subsequent reads consume changed candidates and departed handles. The existing snapshot query remains available for ad hoc lists. Dispose a subscription with its owner. There is no subscription overhead per member when no query is active beyond the guard checks.
- [x] Guard empty slot link and activation paths in the native runtime. Keep custom callbacks, live subscriptions and state reads in DM. Coalesce repeated draw-only marks after publication when the entity has no owner, preserving accounting and probe behavior.
- [x] Retire inactive render chunks. Sweep once per second with a soft limit of 16 chunks and a 100 ms retry under churn. Linked chunks may retire together. Retain all active cameras, linked decks and remote bodies. Rebuild evicted scenery from current state on return.

### Measurement boundaries

Compare JOIN_TIMING_STAGED peak slot and total with JOIN_TIMING commit wall time. Staged wear is included in the equip total, so do not add that total to commit. DRAW_SLOW now breaks down key creation, serving or building, test verification, storage, watch bookkeeping and application. A dry repeat excludes application, queued effects and test verification. The earlier rock tile at (41,56,3) took 108.5 ms and repeated dry in 0.12 ms. Carpet at (44,35,3) took 32.9 ms and repeated dry in 0.17 ms. Those pairs alone cannot establish a file read or garbage collection as the cause. Monitor chunks_resident, chunks_evicted and chunks_materialized over the same camera route.

### Dispatch and join measurements, 2026-12-14

The production image ran the same attachment fixture in four separate processes. Each run performed 5,000 ownership and ledger iterations, including duplicate calls, setup and assertions. Set `BWORLD_GAME_DMB` to the image and `BWORLD_SLOT_TRACE_ROUNDS=5000` for `attachment_matches_interpreter` with `--ignored --nocapture`. Set `BWORLD_SLOT_TRACE_BASELINE=1` to turn off only the five new dispatch replacements in this comparison. Unset it for the optimized run.

| Dispatch | Median (Âµs) | p95 (Âµs) |
|---|---:|---:|
| Original, first | 106.3 | 118.6 |
| Optimized, first | 91.7 | 150.2 |
| Optimized, repeat | 91.7 | 112.3 |
| Original, repeat | 108.6 | 238.0 |

Median cost fell 14â€“16%. Tail latency was inconsistent. These are synthetic ledger calls on the production game image. They do not establish a change to live TPS.

The focused DreamDaemon run on the test map measured three synchronous Intern joins. Body construction took 89.5â€“95.9 ms, preferences 39.4â€“45.7 ms and rank equipment 46.3â€“51.1 ms. The 900-draw comparison measured 0.355 ms mean with the cache off and 0.351 ms with it on, both p95 2 ms. Cache hits alone did little for this sample. These are different workloads and hosts from the original Site Manager observation. The 25 ms tick target remains unverified.

The final 58-test run passed, including the staged Site Manager comparison against synchronous wear. Five slots cost 64.8 ms total with a peak individual slot of 17.6 ms. This fixture calls each step directly. The lobby schedules those steps on separate passes. The first PDA still cost 27.2 ms during commit. The three Intern bodies took 95.4â€“112 ms. In this run with concurrent checks the cache comparison was slower when enabled (0.640 vs 0.470 ms mean, 5 vs 2 ms p95). Neither run establishes a cache speedup. A cartridge refresh took 26.4 ms with 1.3 ms in recorded appearance stages. The residual covers the surrounding refresh logic and any process pauses. It is unattributed.

The production and test images each installed 85 replacements with zero stale or refused. Each passed 15 native integration checks. The Rust library run passed 336 tests with 23 ignored. The documentation checks passed. Repository-wide ratchets remain red. No live round was changed.

### Human construction and equipment follow-up

The `join_dispatch_cost` fixture warms one Site Manager, profiles construction of four bodies, then profiles equipping those bodies separately. It counts deletions by type immediately around each phase. `join_phase_cost` measures three Intern joins without the procedure profiler. `join_outfit_drawn_staged` times five Site Manager slots. The fixtures use DreamDaemon on the test map. Inclusive procedure times overlap and cannot be added together.

- [x] Identify transient destruction. In the instrumented run (`9ab17400-1ce4-4b23-9231-3cfacb3e65d6`), all 176 construction deletions and 164 of 175 equipment deletions were action plans. The transfer requirement check created a snapshot and ran full gameplay destruction on it, including on the empty path. This cost 44 deletions for 22 organs. Inclusive `qdel` cost averaged 18 ms per body and 20 ms per outfit including the other deletions.
- [x] Borrow the sorted type plan when instance state cannot change it. Skip empty plans. Live hooks and shadowing still use a private snapshot when needed. A regression assertion checks both phases for plan destruction.
- [x] Skip equipment invalidation for internal staging. Keep organ attachment synchronous, compute limb stance at the end of fresh skeleton construction and retain one pending refresh per organ or pain key. Existing bodies still update immediately on injury or a transplant.
- [x] Partition slow draw time from scratch reset through metering, with nested appearance detail. The historical 26.4 ms cartridge draw predates these checkpoints. The deletion counts do not explain its unmeasured interval.

Two consecutive focused runs passed 32 cases each, covering action hooks, transfer requirements, equip parity, limb injury and recovery, staged wear and draw deferral. The final run (`bb422314-ecd9-49f7-8c7e-f8553e3aedf6`) recorded zero construction deletions and 11 equipment deletions across four bodies. The latter were four headsets, two hop watches and five viral traits. All 340 plan deletions disappeared. Mean `get_var_by_name` call counts fell from 4,772 to 2,472.5 per body and from 4,825.5 to 2,693.5 per outfit.

| DreamDaemon run | Intern body range (ms) | Intern equipment range (ms) | Five staged slots total (ms) | Peak slot (ms) |
|---|---:|---:|---:|---:|
| Before plan reuse and stance batching | 135.2â€“172.5 | 63.4â€“111.2 | 46.1 | 14.1 |
| First passing repeat | 111.7â€“137.4 | 60.7â€“93.6 | 294.6 | 210.2 |
| Final repeat | 81.6â€“84.6 | 45.2â€“68.8 | 26.8 | 9.2 |

Elapsed times vary with machine load. An earlier run during concurrent builds failed the 250 ms preference budget at 1,112.1 ms. The last three preference copies took 51.5â€“59 ms. The final run also caught a 173.5 ms pill draw with 170.3 ms in audit tracking, which includes a test-only full sweep index, and a mineral draw with 63.1 ms in the cache key. These are elapsed intervals and can include process pauses. The outlying slot remains unexplained. The 15 ms body target and live tick budget remain open. Both final images passed the 85-entry replacement check. No live deployment was made.

### Construction and container follow-up, 14 December

- [x] [Resolve relation declarations once](join_relation_cost.md) and keep validation and ownership callbacks. Reuse item type defaults, read grid placement once and handle a single cell directly. Both builds install 85 native replacements after checking grid parity.
- [x] Build fresh UI and SE block arrays privately, including all appearance overrides, before publishing each list once. Individual gene edits retain their existing setters. In the 69-test run the body issued 457 state notifications and 1,972 named reads. The earlier run had 678 and 2,472.5. Post-preference `ready_dna` fell from 13.2–14.8 ms to 0.7–0.8 ms on DreamDaemon.
- [x] Fix registration on RustyDream. The previous named portrait scratch file invoked binary object serialization in `icon2base64`, failing twice in preview warmup and once during record creation. An anonymous savefile supports synchronous text export without persisting the icon. The test alternates two icons and checks the original bytes on reuse.
- [ ] Get an entire fresh body below 25 ms at 40 Hz. Keep the 15 ms working target for headroom. The measured join phases include body, preferences, the separate body tail, equipment, draw flush and registration. Their sum excludes mind creation, scheduling and network delivery.

DreamDaemon evidence comes from `7739f6e8-5eba-4c7d-8ba0-fb708ce06f66` (intermediate), `ee401f88-114e-4c1e-ba95-bc3dde75e3bd` (69 passed) and `1309941e-b28a-4faa-b194-c6d1596c660e` (23 passed after the portrait change). Creating 32 pens took 10.1, 7.6 and 7.5 ms respectively. Inserting them individually took 84.8, 51.6 and 51.5 ms. Another 32 full layout passes took 45.3, 22.0 and 22.3 ms. The extra passes are a separate benchmark. Host load and test order varied.

Two headless RustyDream runs (`data/boot-profile/framework-portrait` and `framework-confirm`) each passed 9 tests with zero runtime errors on the test map. Times in ms follow. First means the first measured Intern join in each run. Warm means the next two. These are small samples.

| Run | First body | Warm bodies | First phase sum | Warm phase sums | Create / insert 32 pens |
|---|---:|---:|---:|---:|---:|
| portrait | 126.8 | 67.6, 80.9 | 332.3 | 153.2, 165.5 | 4.74 / 35.30 |
| confirm | 105.8 | 64.5, 65.4 | 275.6 | 136.5, 138.4 | 4.99 / 35.96 |

Prioritize fresh anatomy assembly. The repeat spent 38.3–38.7 ms just making 11 limbs and 11 internal organs. The DreamDaemon profile counted 22 ledger commits and 21 containment moves. Measure a single construction transaction with one final publication against normal transplant semantics. Even subtracting 38.3 ms from 64.5 leaves 26.2 ms. For storage, profile batching admission and placement for starting contents while preserving individual transfer checks. The oxygen kit initializes 50 atoms with 46 reagent additions. Its medians were 43.9 and 54.5 ms over 30 items per run, versus 3.4 and 3.1 ms for an emergency toolbox. Inclusive profile times overlap.
