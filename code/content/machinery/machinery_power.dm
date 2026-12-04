//
// /obj/machinery POWER USAGE CODE HERE! GO GO GADGET STATIC POWER!
// Note: You can find /obj/machinery/power power usage code in power.dm
//
// What a machine uses every power cycle: use_power (its mode) and its uses_power() trait (channel, idle and active draw).
// Change them with the procs below, never directly.
//

// ---- what a machine draws: the uses_power() type trait ----
//
// The channel a machine draws on and its idle and active draw are per-type data, declared in the type's CAPABILITIES block, not vars on
// /obj/machinery:
//
//	CAPABILITIES(/obj/machinery/firealarm)
//		configure(uses_power(channel = ENVIRON, idle = 2, active = 6))
//
// /obj/machinery declares uses_power(EQUIP, 0, 0); a subtype names only what it changes. Read with power_of(M).channel / .idle / .active
// (power_of_type(path) for a type's declared values, the old initial()). A machine whose draw changes at run time (its parts, a mode) writes
// it with set_idle_power_usage() / set_active_power_usage() / set_power_channel(): the machine gets its own copy of the trait, and the write
// publishes USES_POWER_KEY, the key power_of() reads as, so the area's demand follows.

STATIC_ENTRY(uses_power)

/// A machine's draw: the channel it draws on (EQUIP, LIGHT, ENVIRON), its idle draw and its active draw, in watts. Null inherits.
/proc/uses_power(channel = null, idle = null, active = null)
	RETURN_TYPE(/datum/entry)
	return entry_make(ENTRY_USES_POWER, null, list("channel" = channel, "idle" = idle, "active" = active))

/datum/type_trait/power
	var/channel = EQUIP
	var/idle = 0
	var/active = 0

/datum/type_trait/power/copy_values(datum/type_trait/power/into)
	into.channel = channel
	into.set_idle(idle)
	into.active = active

/datum/entry_engine/type_trait/power
	kind = ENTRY_USES_POWER
	trait_type = /datum/type_trait/power
	publish_key = USES_POWER_KEY
	base_type = /obj/machinery
	var_names = list("idle_power_usage" = "idle", "active_power_usage" = "active", "power_channel" = "channel")

/// What `M` draws: its channel, idle and active draw (its own values once one was set at run time). Read only. A reader subscribes to
/// USES_POWER_KEY, which the setters publish.
READS_AS(/proc/power_of, USES_POWER_KEY)
/proc/power_of(obj/machinery/M) as /datum/type_trait/power
	READS_FROM(M)
	return type_trait_of(M, ENTRY_USES_POWER)

/// What a machine type declares it draws (no instance): the old initial(active_power_usage).
/proc/power_of_type(type) as /datum/type_trait/power
	READS_FROM() // declared per type: constant
	return type_trait_of_type(type, ENTRY_USES_POWER)

/// Sets the idle draw (the area's demand follows while the machine is idle).
/obj/machinery/proc/set_idle_power_usage(value)
	return set_trait(src, ENTRY_USES_POWER, "idle", value)

/// Sets the active draw (the area's demand follows while the machine is active).
/obj/machinery/proc/set_active_power_usage(value)
	return set_trait(src, ENTRY_USES_POWER, "active", value)

/// Sets the channel the machine draws on (its draw moves between the area's channel demands).
/obj/machinery/proc/set_power_channel(value)
	return set_trait(src, ENTRY_USES_POWER, "channel", value)

// Current power consumption right now.
#define POWER_CONSUMPTION (use_power == USE_POWER_IDLE ? power_of(src).idle : (use_power >= USE_POWER_ACTIVE ? power_of(src).active : 0))

// returns true if the area has power on given channel (or doesn't require power).
// defaults to power_channel
/obj/machinery/proc/powered(chan = CURRENT_CHANNEL) // defaults to power_channel
	//Don't do this. It allows machines that set use_power to 0 when off (many machines) to
	//be turned on again and used after a power failure because they never gain the NOPOWER flag.
	//if(!use_power)
	//	return 1

	var/area/A = get_area(src)		// make sure it's in an area
	if(!A)
		return 0					// if not, then not powered
	if(chan == CURRENT_CHANNEL)
		chan = power_of(src).channel
	return A.powered(chan)			// return power status of the area

// Called when the machine's has_power flips (has_power_changed(), the stat's on_change hook), and by hand where a type re-reads its own power.
// Returns TRUE when has_power changed since the last call. Can be overridden.
/obj/machinery/proc/power_change()
	var/now = !!stat_value(src, STAT_HAS_POWER) // the grid's reading, a contribution (the area_gives_* reads), recomputed on read when its inputs moved
	if(now == power_seen)
		return FALSE
	power_seen = now
	condition_announce() // the `stat` publish: gates and layers that read the machine's power hear the flip
	if(power_lost())
		PUBLISH(src, machinery_power_lost)
	else
		PUBLISH(src, machinery_power_restored)
	update_heat_output()
	return TRUE

/// STAT_HAS_POWER changed (the on_change hook in the machine's CAPABILITIES): the machine acts on the flip.
/obj/machinery/proc/has_power_changed(datum/act/A)
	power_change()

/// STAT_HAS_POWER's reading of the grid, one proc per channel (each reads only its own channel var, so a flip of one channel re-evaluates only the
/// machines drawing on it): the machine's area has the channel energized. A machine with no area has power (nothing darkens it).
/obj/machinery/proc/area_gives_equip(datum/act/A)
	var/area/served = power_area
	return !served || served.equip_powered()

/obj/machinery/proc/area_gives_light(datum/act/A)
	var/area/served = power_area
	return !served || served.light_powered()

/obj/machinery/proc/area_gives_environ(datum/act/A)
	var/area/served = power_area
	return !served || served.environ_powered()

/**
 * COMPATIBILITY SHIM. The grid no longer writes the powered state: the machine's STAT_HAS_POWER is the area's channel read (the area_gives_* reads),
 * and power_change() only acts on its flips. set_powered() remains as a manual override (a hold on STAT_HAS_POWER, source SRC_GRID, the NOPOWER
 * bit's own writer) for the benchmark's old path and for callers that force a machine dark; it goes with them.
 * The power capability's "powered" state (G8): a change publishes MACHINE_KEY_STAT and MACHINE_KEY_POWERED to its readers.
 * power_lost() and operable() read it. Returns TRUE when the state changed.
 */
/obj/machinery/proc/set_powered(powered)
	if(!set_grid_power(powered))
		return FALSE
	PUBLISH_CHANGE(src, MACHINE_KEY_POWERED)
	return TRUE

// Get the amount of power this machine will consume each cycle.  Override by experts only!
/obj/machinery/proc/get_power_usage()
	return POWER_CONSUMPTION

// Do not do power stuff in New/Initialize until after ..()
/// Whether this machine never draws power (unpowered_machine(), a pipe): it has no power_area and is not among its area's power_machines.
/obj/machinery/proc/draws_no_power()
	return !!cap_of(src, CAP_UNPOWERED_MACHINE)

/// Whether the machine has begun to follow its area's power: it is initialized (machine_power_start() runs in its init; a move before that
/// has nothing to update). Read from the init flag, not a per-machine lazy-state row.
/obj/machinery/proc/power_started()
	return !!(flags & ATOM_INITIALIZED)

/// Phase 0 (setup(early = TRUE), before the Initialize() chain): the machine joins the power of the area it stands in. Its stats are not initialized
/// yet, so the write is construction (own_field_changed() spares the stat layer's work for it) and stat_holder_init() computes its draws on the
/// area's demand, its has_power and its hop to the area's channels once, from the joined area. Joined after the chain instead, every machine's
/// stats were computed twice: once with no area at init, again for the join (map load: about 13 k machines). A machine that never draws joins
/// nothing; one made in nullspace joins in machine_power_start() once it has a place.
/obj/machinery/proc/machine_power_join()
	if(draws_no_power())
		return
	var/area/here = get_area(src)
	if(here)
		rel_set(src, nameof(power_area), here) // the machine's draw reaches the area's demand with the relation

/// The machine's power setup once it is made: a machine made inside something follows its holder's moves, and one that had no area in phase 0
/// (machine_power_join()) joins the area it stands in now.
/obj/machinery/proc/machine_power_start()
	// only add this if we init on a non-turf (and non-null)
	if(!STATE_PEEK(src, machinery_misc, recursive_set) && loc && !isturf(loc))
		STATE_SET(src, machinery_misc, recursive_set, TRUE)
		dq_add_recursive_move(src)
		observe(src, /datum/notice/movable_attempted_move, src, then(PROC_REF(update_power_on_move))) //we only need this for recursive moving
	if(draws_no_power() || power_area)
		return
	rel_set(src, nameof(power_area), get_area(src)) // made without a place: it joins its area now

// Or in Destroy at all, but especially after the ..().
// the base machine: its power draw leaves the area budget.
/obj/machinery/on_destroy(force)
	rel_set(src, nameof(power_area), null) // the draw leaves the area's demand
	..()

// Registering moved_event observers for all machines is too expensive.  Instead we do it ourselves.
// 99% of machines are always on a turf anyway, very few need recursive move handling.
/obj/machinery/Moved(atom/old_loc, direction, forced = FALSE)
	. = ..()
	power_area_moved(old_loc, loc)

	// only add this if we move into a non-turf (not null) and we've never been given recursive move handling
	if(!STATE_PEEK(src, machinery_misc, recursive_set) && loc && !isturf(loc))
		STATE_SET(src, machinery_misc, recursive_set, TRUE)
		dq_add_recursive_move(src)
		observe(src, /datum/notice/movable_attempted_move, src, then(PROC_REF(update_power_on_move))) //we only need this for recursive moving

/obj/machinery/proc/update_power_on_move(datum/act/notice/A)
	SHOULD_NOT_SLEEP(TRUE)
	if(istype(loc, /obj/item/tabletop_pack))
		return // carried: the pack's own moves change no area's power
	var/datum/notice/movable_attempted_move/event = A
	power_area_moved(event.old_loc, event.new_loc)

/obj/machinery/proc/power_area_moved(atom/old_loc, atom/new_loc)
	var/area/old_area = power_served_area(old_loc)
	var/area/new_area = power_served_area(new_loc)
	if(old_area != new_area)
		area_changed(old_area, new_area)

/// The area whose power a machine standing in `where` draws on: its area, and none while it is carried inside a tabletop pack (it draws nothing and
/// belongs to no area's power until it is set down).
/obj/machinery/proc/power_served_area(atom/where)
	if(istype(where, /obj/item/tabletop_pack))
		return null
	return get_area(where)

/obj/machinery/proc/area_changed(area/old_area, area/new_area)
	if(old_area == new_area)
		return
	// A machine joins in phase 0 (machine_power_join()): one moved by its own init after that follows the move, as an initialized one does.
	var/started = power_started()
	if((!started && !power_area) || draws_no_power())
		return
	rel_set(src, nameof(power_area), new_area) // the draw follows the relation: it leaves the old area's demand and joins the new one's
	if(started)
		power_change() // Force check in case the old area was powered and the new one isn't or vice versa.

//
// Usage Update Procs - the only way to change use_power and the uses_power() trait at run time
//

// Sets the use_power var. The draw is a contribution to the area's demand that reads it, so the write is the whole update.
/obj/machinery/proc/set_use_power(new_use_power)
	if(use_power == new_use_power)
		return
	use_power = new_use_power
	// use_power is the power capability's tracked draw mode: the change publishes nameof(use_power) to its readers, and the
	// area's demand stat that sums it recomputes before this returns.
	tracked_changed(src, nameof(use_power))
	return TRUE

/// Sets the channel the machine draws on; the draw moves between the area's channel demands with it.
/obj/machinery/proc/update_power_channel(new_channel)
	return set_power_channel(new_channel)

/// Convenience wrapper: sets idle or active power consumption depending on use_power_mode.
/// Prefer calling update_idle_power_usage() / update_active_power_usage() directly in new code.
/obj/machinery/proc/change_power_consumption(new_power_consumption, use_power_mode = USE_POWER_IDLE)
	switch(use_power_mode)
		if(USE_POWER_IDLE)
			update_idle_power_usage(new_power_consumption)
		if(USE_POWER_ACTIVE)
			update_active_power_usage(new_power_consumption)

/// Sets the idle draw (tracked: the area's demand follows while the machine is idle).
/obj/machinery/proc/update_idle_power_usage(new_power_usage)
	return set_idle_power_usage(new_power_usage)

/// Sets the active draw (tracked: the area's demand follows while the machine is active).
/obj/machinery/proc/update_active_power_usage(new_power_usage)
	return set_active_power_usage(new_power_usage)

// ---- the draw as the area's demand (doc/rewrite/power_grid.md) ----

/// The channel the machine draws on is EQUIP (the cond of its equipment contribution).
/obj/machinery/proc/draws_equip(datum/act/A)
	return power_of(src).channel == EQUIP

/obj/machinery/proc/draws_light(datum/act/A)
	return power_of(src).channel == LIGHT

/obj/machinery/proc/draws_environ(datum/act/A)
	return power_of(src).channel == ENVIRON

/// What the machine asks of its channel right now: its idle or active draw by the mode it is in, or nothing.
/obj/machinery/proc/power_demand(datum/act/A)
	return get_power_usage()

#undef POWER_CONSUMPTION
