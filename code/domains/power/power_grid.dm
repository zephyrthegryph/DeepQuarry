READ_LOOKUP(/proc/power_grid_lookup, registry = GLOBAL_PROC_REF(power_grid_registry), key = GLOBAL_PROC_REF(power_grid_identity_key), argument = 1, result = /datum/power_grid)

// DM state for the Rust domain's numeric cable-region identities. Real field
// setters publish once on the region datum; numeric lookup dependencies bind
// the registry identity key and the selected datum, including empty regions.
// Negative identities remain detached test ledgers and are never sent to Rust.

/datum/power_grid
	var/avail = 0 as num
	var/load = 0 as num
	var/brownout = FALSE as num
	var/problem_timed = FALSE as num
	var/material_problem = FALSE as num
	var/list/nodes //: list(/obj/machinery/power)


CAPABILITIES(/datum/power_grid)
	ref_many(nameof(nodes), /obj/machinery/power)
	on_change(any_of(nameof(problem_timed), nameof(material_problem)), ENTER | EXIT, then(PROC_REF(warning_changed)))
	on_change(nameof(avail), ANY, then(PROC_REF(reading_changed)))
	on_change(nameof(load), ANY, then(PROC_REF(reading_changed)))

/// The grid's warning (power_problem()) turned on or off: the power monitors recheck their sensors.
/datum/power_grid/proc/warning_changed(datum/act/A) as null
	power_monitors_recheck()

/// Its supply or load changed: its sensors close their history up to now on the old reading and hold the new one.
/datum/power_grid/proc/reading_changed(datum/act/A) as null
	for(var/obj/machinery/power/sensor/S in nodes)
		S.reading_changed()

/datum/power_grid/lifecycle_unbind()
	var/datum/holder = owner_of(src)
	if(istype(holder, /datum/power_grid_registry))
		var/datum/power_grid_registry/registry = holder
		registry.forget(src)
	. = ..()

/datum/power_grid_registry
	/// Numeric identities are alist keys, never ordinary list indices.
	var/alist/by_id //: alist(num = /datum/power_grid)
	var/list/owned_grids //: list(/datum/power_grid)

CAPABILITIES(/datum/power_grid_registry)
	owns_many(nameof(owned_grids), /datum/power_grid)
	ref_many(nameof(by_id), /datum/power_grid)

/proc/power_grid_registry() as /datum/power_grid_registry
	return SSmachines.power_grid_registry()

/// A pure lookup: a requirement or draw does not create simulation state.
/proc/power_grid_lookup(id as num) as /datum/power_grid
	return id ? power_grid_registry()?.lookup(id) : null

/proc/power_grid_identity_key(id as num) as text
	return "power_grid:[num2text(id, 20)]"

/datum/power_grid_registry/proc/lookup(id as num) as /datum/power_grid
	return by_id?[id]

/datum/power_grid_registry/proc/ids() as /list /*returns: alist(num = /datum/power_grid)*/
	return by_id ? by_id.Copy() : alist()

/// Actual lookup consumers may warm a Rust-only numeric ID before DM custody exists.
/// The system's write step synchronizes those real watched identities; pure reads never do.
/datum/power_grid_registry/proc/watched_native_ids() as /list /*returns: list(num)*/
	. = list()
	for(var/key in lookup_registry_watched_keys(src))
		if(findtext(key, "power_grid:") != 1)
			continue
		var/id = text2num(copytext(key, 12))
		if(id > 0)
			. |= list(id)

/datum/power_grid_registry/proc/put(id as num, datum/power_grid/grid) as null
	if(!id || !grid || lookup(id) == grid)
		return
	if(lookup(id))
		drop(id)
	rel_add(src, nameof(owned_grids), grid)
	rel_add(src, nameof(by_id), grid, id)
	tracked_changed(src, power_grid_identity_key(id))

/datum/power_grid_registry/proc/drop(id as num) as null
	var/datum/power_grid/grid = lookup(id)
	if(!grid)
		return
	rel_add(src, nameof(by_id), null, id)
	tracked_changed(src, power_grid_identity_key(id))
	rel_take(src, nameof(owned_grids), grid)
	lifeform_end(grid, END_SCOPE)

/// A grid ended externally: remove its actual identity while it still has an owner.
/datum/power_grid_registry/proc/forget(datum/power_grid/grid) as null
	for(var/id in ids())
		if(lookup(id) != grid)
			continue
		rel_add(src, nameof(by_id), null, id)
		tracked_changed(src, power_grid_identity_key(id))
		rel_take(src, nameof(owned_grids), grid)

/datum/power_grid_registry/proc/clear() as null
	for(var/id in ids())
		drop(id)

/// Explicit ensure for writers and network binding, not a requirement read.
/proc/power_grid(id as num, list/sample = null) as /datum/power_grid
	if(!id)
		return null
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(grid)
		return grid
	grid = new
	// Readers warmed against Rust already see the real native values. Hydrate
	// before identity publication so adopting the record cannot expose zero defaults.
	if(sample)
		grid.apply_native_sample(sample)
	else
		grid.poll_native(id)
	power_grid_registry().put(id, grid)
	return grid

/// Hydrate a new record when no native batch sample is available.
/datum/power_grid/proc/poll_native(id as num) as num
	if(id <= 0)
		return TRUE // detached ledgers retain their real tracked values
	var/list/info /*: list(num) */ = vg_power_region_read(id)
	if(!info)
		return FALSE
	return apply_native_sample(info)

/// A Rust ledger sample is one coherent state: every field is set before any
/// observer rechecks, with each actual changed key published once afterward.
/datum/power_grid/proc/apply_native_sample(list/info /*: list(num) */) as num
	return state_batch(src, PROC_REF(write_native_sample), list(info))

/datum/power_grid/proc/write_native_sample(list/info) as num
	set_avail(num_or_null(info[1]))
	set_load(num_or_null(info[2]))
	set_brownout(!!info[3])
	return TRUE

// ---- reads ------------------------------------------------------------------

/// The fallback below reads Rust's numbers for a region that has no datum yet: a sampled read (the grid datum mirrors them and is what a look hears).
PROC_SUMMARY(/proc/vg_power_region_read)
/proc/power_avail(id as num) as num
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(grid)
		return grid.avail
	var/list/info /*: list(num) */ = id > 0 ? vg_power_region_read(id) : null
	return info ? info[1] : 0

/proc/power_load(id as num) as num
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(grid)
		return grid.load
	var/list/info /*: list(num) */ = id > 0 ? vg_power_region_read(id) : null
	return info ? info[2] : 0

/// Supply minus load at the last step (may be negative when overdrawn).
/proc/power_netexcess(id as num) as num
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(grid)
		return grid.avail - grid.load
	var/list/info /*: list(num) */ = id > 0 ? vg_power_region_read(id) : null
	return info ? info[1] - info[2] : 0

/// Spare power right now, never negative.
/proc/power_surplus(id as num) as num
	return max(power_netexcess(id), 0)

/// What a monitor shows for supply: the raw ledger value (the UI eases it client-side).
/proc/power_view_avail(id as num) as num
	return power_avail(id)

/// What a monitor shows for load: the raw ledger value.
/proc/power_view_load(id as num) as num
	return power_load(id)

/proc/power_brownout(id as num) as num
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(grid)
		return grid.brownout
	var/list/info /*: list(num) */ = id > 0 ? vg_power_region_read(id) : null
	return info ? !!info[3] : FALSE

/// TRUE while power monitors should show a warning for region `id`.
/proc/power_problem(id as num) as num
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(!grid)
		return FALSE
	return grid.material_problem || grid.problem_timed

/// The machines bound to region `id` (do not modify).
/proc/power_grid_nodes(id as num) as /list /*returns: list(/obj/machinery/power)*/
	var/datum/power_grid/grid = power_grid_lookup(id)
	return grid?.nodes || list()

/proc/power_electrocute_damage(id as num) as num
	return power_discharge_damage(power_avail(id))

/// Shared electrical discharge curve for real circuits and onboard utility supplies.
/proc/power_discharge_damage(avail as num) as num
	// Logarithmic damage scaling:
	// 1kW=5, 10kW=24, 100kW=45, 250kW=53, 1MW=66, 10MW=88, 100MW=110, 1GW=132
	if(avail >= 1000)
		var/damage = log(1.1, avail)
		damage = damage - (log(1.1, damage) * 1.5)
		return round(damage)
	return 0

// ---- writes -----------------------------------------------------------------

/// Draws from region `id` for `consumer` (or anonymously). Returns what was
/// delivered; never more than the spare supply this step.
/proc/power_draw(id as num, amount as num, atom/consumer) as num
	var/datum/power_grid/grid = power_grid(id)
	if(!grid || amount <= 0)
		return 0
	var/datum/material_power_overlay/overlay = machines_power_material_overlays()[id]
	var/efficiency = 1
	if(consumer && overlay?.material_graph)
		efficiency = overlay.material_graph.efficiency_for(consumer)
	var/drawn
	if(id < 0)
		drawn = between(0, amount / efficiency, grid.avail - grid.load)
	else
		drawn = vg_power_region_draw(id, amount / efficiency)
	grid.set_load(grid.load + drawn)
	var/delivered = drawn * efficiency
	if(consumer && overlay?.material_graph)
		overlay.add_material_consumption(consumer, delivered)
	return delivered

/// Flags a problem visible on power monitors for `duration` deciseconds.
/proc/power_warn(id as num, duration = 2 SECONDS as num) as null
	var/datum/power_grid/grid = power_grid(id)
	if(!grid)
		return
	grid.set_problem_timed(TRUE)
	after(null, max(duration, 0.1 SECONDS), GLOBAL_PROC_REF(power_warn_expire), key = "power_warn:[id]", with = list(id))

/// Ends a timed power_warn() on region `id` once its duration has run out.
/proc/power_warn_expire(id as num) as null
	var/datum/power_grid/grid = power_grid_lookup(id)
	if(!grid)
		return
	grid.set_problem_timed(FALSE)

/proc/power_set_material_warning(id as num, active as num) as null
	var/datum/power_grid/grid = power_grid(id)
	if(!grid || grid.material_problem == !!active)
		return
	grid.set_material_problem(!!active)

/// Binds `M` onto region `new_id` (0 = none), leaving its old one.
/proc/power_grid_move_node(obj/machinery/power/M, old_id as num, new_id as num) as null
	var/datum/power_grid/old_grid = power_grid_lookup(old_id)
	if(old_grid)
		rel_remove(old_grid, nameof(old_grid.nodes), M)
	var/datum/power_grid/new_grid = power_grid(new_id)
	if(new_grid)
		rel_add(new_grid, nameof(new_grid.nodes), M)
	var/datum/material_power_overlay/overlay = machines_power_material_overlays()[old_id]
	overlay?.material_cache_dirty = TRUE
	overlay = machines_power_material_overlays()[new_id]
	overlay?.material_cache_dirty = TRUE

// ---- detached test grids ----------------------------------------------------

/// A detached grid holding `avail` W that Rust never sees (tests). Returns its id.
/proc/power_test_grid(avail = 0 as num) as num
	var/id = SSmachines.next_test_grid_id()
	var/datum/power_grid/grid = power_grid(id)
	grid.set_avail(avail)
	return id

/proc/power_test_set_brownout(id as num, value as num) as null
	var/datum/power_grid/grid = power_grid(id)
	grid.set_brownout(!!value)

/// Puts `M` on detached grid `id` without a Rust node.
/proc/power_test_join(id as num, obj/machinery/power/M) as null
	var/old = M.power_region
	M.set_power_region(id)
	power_grid_move_node(M, old, id)

/proc/power_test_drop_grid(id as num) as null
	var/list/nodes /*: list(/obj/machinery/power) */ = power_grid_nodes(id)
	for(var/obj/machinery/power/M as anything in nodes.Copy())
		if(M.power_region == id)
			M.set_power_region(0)
	power_grid_registry().drop(id)

// ---- material overlay -------------------------------------------------------
// The CG voltage solver (material_power.rs) runs only for regions holding an
// engineered conductor. Member cables point at the overlay while it owns them.

/datum/material_power_overlay
	/// The region this overlays (0 for a detached test overlay).
	var/region_id = 0 as num
	/// Member cables (two-sided with each cable's material_overlay), rebuilt with the material graph.
	var/list/obj/structure/cable/cables
	var/material_cache_dirty = TRUE as num
	var/datum/material_power_graph/material_graph
	/// Demand this interval: vertex index -> watts (material_graph.vertex_for()).
	var/alist/material_consumers //: alist(num = num)
	var/material_loss_watts = 0 as num
	var/material_pending_heat = 0 as num
	var/material_pending_heat_elapsed = 0 as num
	var/last_material_process = 0 as num

CAPABILITIES(/datum/material_power_overlay)
	owns_one(nameof(material_graph), /datum/material_power_graph)

/datum/material_power_overlay/New(id as num)
	region_id = id
	..()


/datum/material_power_overlay/proc/add_cable(obj/structure/cable/C) as null
	rel_add(src, nameof(cables), C) // two-sided: sets C.material_overlay
	invalidate_material_cache()

/datum/material_power_overlay/proc/remove_cable(obj/structure/cable/C) as null
	rel_remove(src, nameof(cables), C)
	invalidate_material_cache()

/// Books `watts` delivered to `consumer` this interval, at its vertex.
/datum/material_power_overlay/proc/add_material_consumption(atom/consumer, watts as num) as null
	var/index = material_graph?.vertex_for(consumer)
	if(!index)
		return
	if(!material_consumers)
		material_consumers = alist()
	material_consumers[index] += watts

/datum/material_power_overlay/proc/invalidate_material_cache() as null
	material_cache_dirty = TRUE

/datum/material_power_overlay/proc/release_material_cables() as null
	rel_clear(src, nameof(cables)) // two-sided: each cable's material_overlay lets go

/datum/material_power_overlay/proc/rebuild_material_cache() as null
	material_cache_dirty = FALSE
	if(region_id)
		release_material_cables()
		for(var/entity in vg_power_region_members(region_id))
			var/obj/structure/cable/C = SSvg.entity_lookup(entity)
			if(istype(C) && C.power_entity == entity)
				rel_add(src, nameof(cables), C)
	// Demand booked so far is keyed by the old graph's vertices: it can't carry over.
	material_consumers = null
	rel_set(src, nameof(material_graph), new /datum/material_power_graph)
	material_graph.build(cables, region_id)

/// Supply by vertex for the solver: each bound machine's registered rate, at its vertex.
/datum/material_power_overlay/proc/material_sources() as /list /*returns: alist(num = num)*/
	var/alist/sources = alist()
	for(var/obj/machinery/power/M as anything in power_grid_nodes(region_id))
		if(M.power_supply_rate > 0)
			var/index = material_graph?.vertex_for(M)
			if(index)
				sources[index] += M.power_supply_rate
	return sources

/// One overlay step: settle heat for the last interval, solve, and pay the
/// resistive loss from the grid. FALSE when the region holds no engineered
/// conductor any more (the caller drops the overlay).
/datum/material_power_overlay/proc/process_material_network() as num
	var/elapsed_seconds = last_material_process ? max(ELAPSED(src, last_material_process, CLOCK_WORLD) / (1 SECONDS), 0.1) : 1
	STAMP(src, last_material_process, CLOCK_WORLD)
	if(material_cache_dirty)
		rebuild_material_cache()
	if(!material_graph?.has_custom_conductors && !material_graph?.has_superconductors)
		power_set_material_warning(region_id, FALSE)
		return FALSE
	for(var/obj/machinery/power/terminal/T in power_grid_nodes(region_id))
		var/obj/machinery/power/apc/A = T.master()
		if(istype(A))
			add_material_consumption(T, A.channel_load_total())

	material_pending_heat += material_loss_watts * elapsed_seconds
	material_pending_heat_elapsed += elapsed_seconds
	if(material_cache_dirty || material_graph.has_superconductors || material_pending_heat_elapsed >= MATERIAL_POWER_HEAT_SETTLEMENT_INTERVAL)
		material_graph.deposit_losses(material_pending_heat, material_pending_heat_elapsed)
		material_pending_heat = 0
		material_pending_heat_elapsed = 0
	material_graph.resolve_loads(material_sources(), material_consumers)
	material_loss_watts = material_graph.loss_watts
	material_consumers = null
	var/datum/power_grid/grid = region_id ? power_grid(region_id) : null
	if(material_loss_watts > 0 && grid)
		grid.set_load(grid.load + vg_power_region_draw(region_id, material_loss_watts))
	power_set_material_warning(region_id, material_loss_watts > max((grid ? grid.load : 0) * 0.1, 1000))
	return TRUE


////////////////////////////////////////////////
// Misc.
///////////////////////////////////////////////

// return a knot cable (O-X) if one is present in the turf, null otherwise.
/turf/proc/get_cable_node() as /obj/structure/cable
	for(var/obj/structure/cable/C in turf_contents_of_type(src, /obj/structure/cable))
		if(C.d1 == 0)
			return C
	return null

/area/proc/get_apc() as /obj/machinery/power/apc
	return apc
