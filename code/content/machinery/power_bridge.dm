// M3 (rust_architecture.md step 3): the DM side of the Rust power domain
// (verdigris/domains/power; binds in verdigris/ffi/src/power.rs, generated
// accessors in code/__defines/verdigris/_bindings_types.dm).
//
// Rust owns the cable graph, the per-region ledger, the APC distributor and
// SMES charge, run as ordinary `vg_core::world::World` laws -- the native system's
// frame (`vg_frame()`, code/datums/native/system.dm) already feeds them elapsed time
// and dispatches their events (`vg_dispatch_notice()`),
// exactly as gas's laws are. DM:
//   - every power machine (APC, SMES, producer/generator/solar/...) is a
//     `#[vg::component]` on `/obj/machinery/power` or a subtype, bound
//     automatically by `on_materialize()`'s `vg_bind()` -- there is no
//     per-machine registration call;
//   - a cable or a machine's own network node is placed with
//     `vg_power_bind_cable`/`vg_power_bind_machine` (topology is not a
//     component: it is a network node's cell, not a field);
//   - a region's numbers are read with `vg_power_region_read`, polled by
//     `power_grid_refresh()` (power_grid.dm) instead of pushed by an event stream (a
//     `POWER_EV_REGION` per step is gone with `PowerHost`).
// There is no DM topology code: no flood fills, merges or rebuilds, and no
// `power_key`/edit queue -- a bound atom's `vg_entity` (or, for a cable,
// the entity `vg_power_bind_cable` hands back) is the only identity Rust
// needs.

/datum/system/machines
	/// Region id (Rust's raw handle bits + 1; negative for detached test
	/// grids) -> its tracked state datum (power_grid.dm). An alist: the ids are
	/// numbers, and a plain list would treat them as positions.
	VAR_PRIVATE/datum/power_grid_registry/power_grids
	/// Region id -> /datum/material_power_overlay, for regions holding an engineered conductor.
	var/alist/power_material_overlays = alist()
	/// Last id handed to a detached test grid (counts down from 0).
	var/power_test_grid_serial = 0 as num
	/// Areas whose static or one-off loads changed since the last step.
	var/list/power_dirty_areas = list() // SSmachines singleton (M3 power); one instance
	/// Cables with an engineered conductor; their regions run the material overlay.
	var/list/power_material_cables = list() // a relation list: a deleted cable leaves it
	/// The APCs and SMES the current power step still has to poll, while a budgeted step is yielded between
	/// ticks; null when no poll is in progress (poll_power_storage()).
	var/list/power_poll_queue
	var/power_poll_index = 1 as num

CAPABILITIES(/datum/system/machines)
	owns_one(nameof(power_grids), /datum/power_grid_registry, starts = /datum/power_grid_registry)
	owns_many(nameof(power_material_overlays), /datum/material_power_overlay)
	ref_many(nameof(power_material_cables), /obj/structure/cable)

/// Queues an area's loads for its APC.
/area/proc/power_loads_changed()
	SSmachines.power_dirty_areas[src] = TRUE

/datum/system/machines/proc/power_flush_areas()
	stat_drain_point() // the on_change hooks that mark an area dirty run at a drain: take them before reading the set
	// Only the areas whose loads changed: an area is marked when a demand stat of it changes, when its APC changes, when its APC's node is
	// bound again (Rust lost its copy) and when a one-off is booked (power_loads_changed()). An idle station sends nothing and walks nothing.
	for(var/area/A as anything in power_dirty_areas)
		var/obj/machinery/power/apc/serving = A.apc
		if(serving?.vg_entity && serving.area == A)
			var/equip_load = A.demand(EQUIP)
			var/light_load = A.demand(LIGHT)
			var/environ_load = A.demand(ENVIRON)
			var/list/sent = serving.pushed_demand
			if(!sent || sent[1] != equip_load || sent[2] != light_load || sent[3] != environ_load)
				native_write(serving, NATIVE_APC_STATIC_LOAD, equip_load, 0)
				native_write(serving, NATIVE_APC_STATIC_LOAD, light_load, 1)
				native_write(serving, NATIVE_APC_STATIC_LOAD, environ_load, 2)
				serving.pushed_demand = list(equip_load, light_load, environ_load)
				log_world("POWER_DEMAND: [serving] ([A]) now carries [equip_load] W equipment, [light_load] W lighting, [environ_load] W environment")
			// The one-offs: a pulse, handed over once and cleared.
			if(A.oneoff_equip || A.oneoff_light || A.oneoff_environ)
				native_write(serving, NATIVE_APC_ONEOFF, A.oneoff_equip, 0)
				native_write(serving, NATIVE_APC_ONEOFF, A.oneoff_light, 1)
				native_write(serving, NATIVE_APC_ONEOFF, A.oneoff_environ, 2)
		A.oneoff_equip = 0
		A.oneoff_light = 0
		A.oneoff_environ = 0
	power_dirty_areas.Cut()

/// One power step: send area loads, commit topology, refresh every known
/// region's numbers and the machines/material overlay that read them.
/// Rust's own tick (the native frame) runs independently -- this only
/// publishes its results to DM's cache (`power_grids`) and drives the
/// machinery-tick-cadence bookkeeping (SMES icons, APC displays) that isn't
/// itself simulated in Rust.
/// The rest of the power step: the engineered-conductor overlays.
/datum/system/machines/proc/process_power_finish()
	for(var/obj/structure/cable/cable as anything in power_material_cables)
		if(QDELETED(cable))
			rel_remove(src, nameof(power_material_cables), cable)
			continue
		var/id = cable.get_power_region()
		if(id && !power_material_overlays[id])
			rel_add(src, nameof(power_material_overlays), new /datum/material_power_overlay(id), id)
	for(var/id in assoc_to_keys(power_material_overlays)) // a copy: an overlay removed below must not shift the walk
		var/datum/material_power_overlay/overlay = power_material_overlays[id]
		if(!power_grids.lookup(id) || !overlay.process_material_network())
			rel_remove(src, nameof(power_material_overlays), overlay) // owned: removing it disposes of it

/// The cable network's topology was edited (a node bound or unbound): regions may split, merge or gain members at
/// the next commit, so the next power step re-reads every machine's region. Every vg_power_bind_* and
/// vg_power_unbind_* call is followed by this; nothing else changes a region. `source` (the object or type that edited
/// it) is counted for the churn metrics: an idle grid should make none.
/proc/power_topology_edited(source)
	var/datum/source_datum = source
	CHURN_COUNT(power_edits, istype(source_datum) ? source_datum.type : source)
	var/datum/system/machines/service = SSmachines
	if(service)
		service.power_regions_stale = TRUE

/// Clears every DM-side power cache and re-registers every cable, power
/// machine, APC and SMES (admin repair): unbinds and rebinds every
/// `vg_entity` a power object holds, so a divergence from Rust's own state
/// cannot survive it.
/datum/system/machines/proc/power_reregister_all()
	rel_clear(src, nameof(power_material_overlays))
	power_grids.clear()
	power_regions_stale = TRUE
	for(var/obj/structure/cable/cable as anything in REGISTRY_MEMBERS(REGISTRY_CABLES))
		cable.power_unregister()
		cable.power_register()
	for(var/obj/machinery/power/machine in world)
		if(istype(machine, /obj/machinery/power/apc))
			continue
		if(machine.vg_entity && isturf(machine.loc))
			machine.power_send_node(force = TRUE)
	for(var/obj/machinery/power/apc/apc in world)
		apc.power_send_node(force = TRUE)
	for(var/obj/machinery/power/apc/apc in world)
		apc.pushed_demand = null // Rust lost its copy of the standing load with the rebind
		apc.area?.power_loads_changed()
	process_power()

/// Registers every cable and power machine again (admin repair, and after
/// bulk moves that bypass Moved()).
/datum/system/machines/proc/power_reregister(list/turfs)
	for(var/turf/T as anything in turfs)
		for(var/obj/structure/cable/cable in contents_of(T))
			cable.power_register()
		for(var/obj/machinery/power/machine in contents_of(T))
			if(!istype(machine, /obj/machinery/power/apc))
				machine.power_send_node(force = TRUE)
