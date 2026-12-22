// The machine system's API (code/content/machinery/machine_service.dm declares the system).
//
//   SSmachines.queue_pump_transfer(...)                   a pump queues its gas transfer for the batched commit

/datum/system/machines/proc/queue_pump_transfer(obj/machinery/atmospherics/M, datum/gas_mixture/source, datum/gas_mixture/sink, requested_moles as num, specific_power, source_moles, source_volume) as num
	if(!M || !source || !sink || requested_moles <= 0)
		return FALSE
	// Machine and sink by handle, both mixes by arena id and generation: a queued transfer never keeps a machine or a mixture wrapper alive.
	var/machine_h = handle_of(M)
	var/sink_h = handle_of(sink)
	if(!machine_h || !sink_h)
		return FALSE
	pending_pump_transfers += list(list(machine_h, source.arena_id(), sink.arena_id(), requested_moles, specific_power, source_moles, source_volume, sink_h, source.arena_generation(), sink.arena_generation()))
	return TRUE

/// The domain's stable lookup provider. Registry identity persists across repair.
/datum/system/machines/proc/power_grid_registry() as /datum/power_grid_registry
	return power_grids

/// Preserve the existing public collection API: callers receive numeric IDs.
/proc/machines_power_grids() as /list /*returns: alist(num = /datum/power_grid)*/
	return SSmachines.power_grid_registry().ids()

/// An engineered conductor joins the material power overlay's cable set.
/datum/system/machines/proc/track_material_cable(obj/structure/cable/cable) as null
	rel_add(src, nameof(power_material_cables), cable)

/datum/system/machines/proc/untrack_material_cable(obj/structure/cable/cable) as null
	rel_remove(src, nameof(power_material_cables), cable)

/// The next id of a detached test grid (they count down from -1; Rust never sees them).
/datum/system/machines/proc/next_test_grid_id() as num
	return --power_test_grid_serial

/// Profile reads for the time-track log (the machine system's own cost and fire count).
/datum/system/machines/proc/profile_fire_cost() as num
	return fire_cost

/datum/system/machines/proc/cycles_run() as num
	return times_fired

/// Connection mask for a proposed fitting. This also runs inside pure
/// wrench requirements. Never construct a device to answer a geometry query.
/// The fixture checks these masks against init_dir() + get_init_dirs().
/datum/system/machines/proc/get_init_dirs(type /*: path */, dir as num) as num
	READS_FROM()
	var/obj/machinery/atmospherics/device /*: path /obj/machinery/atmospherics */ = type
	if(ispath(type, /obj/machinery/atmospherics/unary) || ispath(type, /obj/machinery/atmospherics/portables_connector) || ispath(type, /obj/machinery/atmospherics/pipe/cap) || ispath(type, /obj/machinery/atmospherics/pipe/vent) || ispath(type, /obj/machinery/atmospherics/pipe/tank))
		return dir
	if(ispath(type, /obj/machinery/atmospherics/trinary))
		var/obj/machinery/atmospherics/trinary/T /*: path /obj/machinery/atmospherics/trinary */ = type
		return get_initialize_directions_trinary(dir, initial(T.mirrored), initial(T.tee))
	if(ispath(type, /obj/machinery/atmospherics/tvalve))
		var/obj/machinery/atmospherics/tvalve/V /*: path /obj/machinery/atmospherics/tvalve */ = type
		return get_initialize_directions_trinary(dir, initial(V.mirrored))
	if(ispath(type, /obj/machinery/atmospherics/pipe/zpipe))
		switch(dir)
			if(NORTHEAST)
				return NORTH
			if(NORTHWEST)
				return WEST
			if(SOUTHEAST)
				return EAST
			if(SOUTHWEST)
				return SOUTH
		return dir
	var/simple = ispath(type, /obj/machinery/atmospherics/pipe/simple)
	if(dir in GLOB.cardinal)
		if(simple || ispath(type, /obj/machinery/atmospherics/binary) || ispath(type, /obj/machinery/atmospherics/valve))
			return dir | turn(dir, 180)
		if(ispath(type, /obj/machinery/atmospherics/pipe/manifold))
			return (NORTH|SOUTH|EAST|WEST) & ~dir
	else if(simple && (dir in GLOB.alldirs))
		return dir // bent pipes, including the combined HE and normal ports
	return initial(device.initialize_directions)

/// A door or firedoor woke from a gas change: counted for the machine profile.
/datum/system/machines/proc/note_gas_woken() as null
	gas_woken_last++
