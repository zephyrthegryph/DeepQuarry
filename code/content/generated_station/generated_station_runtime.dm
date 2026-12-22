/// Destructible, event-driven bridge between physical station damage and the
/// authoritative department simulation.
/obj/machinery/generated_station_department_control
	name = "department control node"
	desc = "A hardened automation core coordinating this department's systems."
	icon = 'icons/obj/machines/research.dmi'
	icon_state = "server"
	density = TRUE
	anchored = TRUE
	max_integrity = 200
	var/station_id //: text|null
	var/department_id as text|null
	var/captured = FALSE as num
	var/captured_by as text|null

/obj/machinery/generated_station_department_control/on_update_integrity(old_value as num, new_value as num)
	. = ..()
	publish_integrity()
	if(new_value > 0 && new_value < old_value)
		SSexpedition.site_on_level(z)?.station_defense?.request_physical_repair(src)

/obj/machinery/generated_station_department_control/atom_destruction(damage_flag as num|text)
	var/datum/generated_station_simulation/simulation = generated_station_runtime(station_id)
	simulation?.set_integrity(department_id, 0)
	return ..()

/obj/machinery/generated_station_department_control/proc/publish_integrity() as null
	var/datum/generated_station_simulation/simulation = generated_station_runtime(station_id)
	if(simulation)
		simulation.set_integrity(department_id, round(100 * get_integrity() / max_integrity))

/obj/machinery/generated_station_department_control/examine(mob/user)
	. = ..()
	var/datum/generated_station_simulation/simulation = generated_station_runtime(station_id)
	var/state = simulation?.department_state(department_id) || GENERATED_DEPARTMENT_OFFLINE
	var/state_name = state == GENERATED_DEPARTMENT_OPERATIONAL ? "operational" : (state == GENERATED_DEPARTMENT_DEGRADED ? "degraded" : "offline")
	. += span_notice("Department status: [state_name]. Control integrity: [round(100 * get_integrity() / max_integrity)]%.")
	if(captured)
		. += span_notice("Control authority has been captured by [captured_by || "an expedition team"].")

CAPABILITIES(/obj/machinery/generated_station_department_control)
	op("department_control_override", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Override"), when(req_is(nameof(captured), FALSE)), when(req(PROC_REF(has_integrity))),
		begins(MSG(generated_station_department_control/overriding)), wait(3 SECONDS), then(PROC_REF(override_done)))

MSG_DEF(generated_station_department_control/overriding, span_notice("You begin overriding %T%."), span_notice("%U% begins overriding %T%."))


/// The control is not wrecked.
/obj/machinery/generated_station_department_control/proc/has_integrity(datum/act/op/A) /*returns: path*/
	return (get_integrity_damage() < read_once(max_integrity)) ? null : /datum/msg/req_failed

/obj/machinery/generated_station_department_control/proc/override_done(datum/act/op/A) as null
	var/mob/user = A.actor
	if(get_integrity() <= 0)
		return
	set_captured(TRUE)
	captured_by = user.ckey || user.name
	visible_message(span_notice("[src] accepts the new control authority."))

/datum/generated_station_director
	var/list/registered_defenders //: list(/mob/living)
	var/security_reserves = 6 as num

/datum/generated_station_director/proc/register_defender(mob/living/defender) as num
	if(!defender || QDELETED(defender))
		return FALSE
	rel_add(src, nameof(registered_defenders), defender)
	return TRUE

/datum/generated_station_director/proc/unregister_defender(mob/living/defender) as null
	rel_remove(src, nameof(registered_defenders), defender)

/datum/generated_station_director/proc/engineering_repair(department_id as text, amount as num) as num
	if(amount <= 0 || simulation().department_state("engineering-1") == GENERATED_DEPARTMENT_OFFLINE)
		return FALSE
	var/datum/generated_station_department_runtime/target = simulation().departments?[department_id]
	var/datum/generated_station_department_runtime/engineering = simulation().departments?["engineering-1"]
	var/datum/generated_station_department_runtime/logistics = simulation().departments?["logistics-1"]
	var/cost = max(1, CEILING(amount / 10, 1))
	if(!target || (engineering.stockpiles["fuel"] || 0) < cost || (logistics.stockpiles["supplies"] || 0) < cost)
		return FALSE
	simulation().consume_stockpile("engineering-1", "fuel", cost)
	simulation().consume_stockpile("logistics-1", "supplies", cost)
	simulation().set_integrity(department_id, target.integrity + amount)
	on_capabilities_changed()
	return TRUE

/datum/generated_station_director/proc/logistics_resupply(department_id as text, resource_id as text, amount as num) as num
	if(amount <= 0 || simulation().department_state("logistics-1") == GENERATED_DEPARTMENT_OFFLINE)
		return FALSE
	var/datum/generated_station_department_runtime/logistics = simulation().departments?["logistics-1"]
	if(!simulation().departments?[department_id] || (logistics.stockpiles["supplies"] || 0) < amount)
		return FALSE
	simulation().consume_stockpile("logistics-1", "supplies", amount)
	simulation().add_stockpile(department_id, resource_id, amount)
	on_capabilities_changed()
	return TRUE

/datum/generated_station_director/proc/request_security_reserve() as num
	if(security_reserves <= 0 || simulation().department_state("security-1") == GENERATED_DEPARTMENT_OFFLINE)
		return FALSE
	security_reserves--
	return TRUE

/datum/generated_station_director/proc/ai_can_coordinate() as num
	process_dirty()
	return strategic_online

/datum/expedition_site
	var/datum/generated_station_simulation/station_simulation
	var/datum/generated_station_director/station_director
	var/list/station_controls //: list(/obj/machinery/generated_station_department_control)

/// Finds a clear, inspectable department position for the destructible control.
/// Leave a three-tile walk around the control, even if the direct route is sealed.
/// A five-cell pocket preserves local connectivity along the wall and into the room.
/proc/generated_station_control_pocket(turf/T) as num
	var/back = generated_station_adjacent_wall_direction(T)
	if(!back || locate_within(T, /obj/structure))
		return FALSE
	var/turf/front = get_step(T, turn(back, 180))
	for(var/turf/spot in list(front, get_step(T, turn(back, 90)), get_step(T, turn(back, -90)), get_step(front, turn(back, 90)), get_step(front, turn(back, -90))))
		if(!istype(spot, /turf/simulated/floor) || spot.density || locate_within(spot, /obj/machinery/door))
			return FALSE
		for(var/obj/occupant in contents_of(spot))
			if(occupant.density || istype(occupant, /obj/structure/bed/chair))
				return FALSE
	return TRUE

/proc/generated_station_control_turf(atom/core, workplace = FALSE as num) as /turf
	var/turf/origin = get_turf(core)
	var/area/department_area = get_area(origin)
	var/turf/fallback
	for(var/turf/simulated/floor/T in exterior_range(8, origin))
		if(get_area(T) != department_area || T.density || locate_within(T, /obj/machinery/door))
			continue
		var/blocked = FALSE
		for(var/atom/movable/occupant in contents_of(T))
			if(occupant.density || istype(occupant, /obj/machinery))
				blocked = TRUE
				break
		if(blocked)
			continue
		if(generated_station_control_pocket(T))
			return T
		if(workplace)
			continue
		if(!fallback || (!generated_station_adjacent_wall_direction(fallback) && generated_station_adjacent_wall_direction(T)))
			fallback = T
	// A department core is a semantic anchor, not a promise that an otherwise
	// suitable control tile exists within eight tiles. Large and irregular
	// departments can put their authored core farther from the nearest free wall.
	// Search the complete department before accepting the local fallback so every
	// planned department deterministically receives its control node.
	for(var/turf/simulated/floor/T in area_contents_of_type(department_area, /turf/simulated/floor))
		if(T.density || locate_within(T, /obj/machinery/door))
			continue
		var/blocked = FALSE
		for(var/atom/movable/occupant in contents_of(T))
			if(occupant.density || istype(occupant, /obj/machinery))
				blocked = TRUE
				break
		if(blocked)
			continue
		if(generated_station_control_pocket(T))
			return T
		if(workplace)
			continue
		if(!fallback || (!generated_station_adjacent_wall_direction(fallback) && generated_station_adjacent_wall_direction(T)))
			fallback = T
	return fallback

/datum/expedition_site/proc/initialize_generated_station_runtime() as num
	var/list/work = list()
	while(runtime_step(work))
		continue
	return !!station_director

/// Pin the landmark order before consuming landmarks. Each scheduled
/// step allocates at most one control or one strategic subsystem.
/datum/expedition_site/proc/runtime_step(list/work) as num
	if(!work["pass"])
		if(!station_spec || station_simulation)
			return FALSE
		rel_set(src, nameof(station_simulation), new /datum/generated_station_simulation(station_spec))
		work["pass"] = 1
		return TRUE
	if(work["pass"] == 1)
		rel_set(src, nameof(station_director), new /datum/generated_station_director(station_simulation))
		rel_take_all(src, nameof(station_controls))
		work["covered"] = list()
		work["cores"] = station_materialization?.control_landmarks?.Copy()
		work["i"] = 1
		work["pass"] = 2
		return TRUE
	var/list/controlled_departments = work["covered"]
	var/list/cores = work["cores"]
	var/i = work["i"]
	work["i"]++
	if(i <= length(cores))
		var/obj/effect/landmark/generated_station_department_core/core = cores[i]
		if(!QDELETED(core))
			install_core_control(core, controlled_departments)
		return TRUE
	i -= length(cores)
	if(i > length(station_spec.departments))
		return FALSE
	return restore_control(station_spec.departments[i], controlled_departments)

/datum/expedition_site/proc/install_core_control(obj/effect/landmark/generated_station_department_core/core, list/controlled_departments) as num
	var/datum/generated_station_layout_node/node
	for(var/datum/generated_station_layout_node/candidate in station_spec.layout_nodes)
		if(candidate.id == core.department_node_id)
			node = candidate
			break
	if(!node)
		return TRUE
	var/datum/generated_station_department_instance/department
	for(var/datum/generated_station_department_instance/candidate in station_spec.departments)
		if(candidate.id == node.department_instance_id)
			department = candidate
			break
	if(!department)
		return TRUE
	var/list/pad /*: list(num) */ = station_spec.workplace_anchors?["control-[node.id]"]
	var/turf/control_turf = pad ? get_turf(core) : generated_station_control_turf(core, !!station_spec.workplace_cells)
	if(!control_turf)
		spent(core)
		return TRUE
	var/obj/machinery/generated_station_department_control/control = new(control_turf)
	control.station_id = station_spec.id
	control.department_id = department.id
	rel_add(src, nameof(station_controls), control)
	controlled_departments[department.id] = TRUE
	spent(core)
	return TRUE
// Landmarks are useful publication anchors, but they must not be a failure
// route for a required gameplay object. A late structural/furnishing pass can
// legitimately replace a landmark's original turf. Reconstruct any missing
// department anchor from the authoritative module footprint instead.
/datum/expedition_site/proc/restore_control(datum/generated_station_department_instance/department, list/controlled_departments) as num
	if(controlled_departments[department.id])
		return TRUE
	var/datum/generated_station_layout_node/department_node
	for(var/datum/generated_station_layout_node/candidate_node in station_spec.layout_nodes)
		if(candidate_node.department_instance_id == department.id)
			department_node = candidate_node
			break
	if(!department_node)
		return TRUE
	var/turf/control_turf
	for(var/datum/generated_station_module/module in station_materialization.modules)
		if(module.department_node_id != department_node.id)
			continue
		for(var/key in module.footprint)
			var/list/parts /*: list(text) */ = splittext(key, ",")
			var/turf/module_turf = station_materialization.world_turf(text2num(parts[1]), text2num(parts[2]))
			control_turf = generated_station_control_turf(module_turf, !!station_spec.workplace_cells)
			if(control_turf)
				break
		if(control_turf)
			break
	if(!control_turf)
		return TRUE
	var/obj/machinery/generated_station_department_control/control = new(control_turf)
	control.station_id = station_spec.id
	control.department_id = department.id
	rel_add(src, nameof(station_controls), control)
	controlled_departments[department.id] = TRUE
	return TRUE

/// Re-runs the room-access solver after utility and strategic machinery exists.
/// Utility sockets are authoritative and remain fixed; authored furnishings are
/// relocated or degraded when their combination with those sockets creates an
/// articulation pocket. This makes the published live map playable by
/// construction rather than merely detecting the defect afterward.
/datum/expedition_site/proc/repair_generated_station_runtime_access() as num
	if(!station_materialization)
		return FALSE
	// Legacy repair relocates authored workstations and carves through pressure boundaries.
	if(station_spec?.workplace_cells)
		return station_materialization.workplace_route_open(station_spec)
	// The repairer works on its own `result`: the site lends it the materialization by transfer and takes it
	// back the same way (rel_set() on the owned slot made a second owner: an OWN runtime).
	var/datum/generated_station_materializer/repairer = new
	if(!own_transfer(src, nameof(station_materialization), repairer, nameof(repairer.result)))
		log_world("Expedition: [name] could not lend its materialization for the access repair.")
		spent(repairer)
		return FALSE
	repairer.min_x = repairer.result.origin_x
	repairer.min_y = repairer.result.origin_y
	var/succeeded = repairer.finalize_furnishing_access()
	own_transfer(repairer, nameof(repairer.result), src, nameof(station_materialization))
	spent(repairer)
	return succeeded

/datum/expedition_site/proc/generated_station_status_text() as text
	if(!station_simulation)
		return null
	var/power = station_simulation.capability_available("power") ? "Power online" : "POWER OFFLINE"
	var/atmosphere = station_simulation.capability_available("atmosphere") ? "life support online" : "LIFE SUPPORT OFFLINE"
	var/coordination = station_director?.ai_can_coordinate() ? "AI coordinated" : "local control only"
	var/profile = station_spec ? "[station_spec.faction_id] [station_spec.architecture_style], security [station_spec.security_tier], [station_spec.size_class]" : "unprofiled"
	return "[power] · [atmosphere] · [coordination] · [profile]"


/// Check the built route with real machinery installed, without moving workstations.
/datum/generated_station_materialization/proc/workplace_route_open(datum/generated_station_spec/spec, list/progress = null) as num|null
	var/list/gate /*: list(num) */ = spec.workplace_anchors["shutter"]
	var/list/goal /*: list(num) */ = spec.workplace_anchors["objective"]
	var/turf/blocked = world_turf(gate[1], gate[2])
	var/turf/target = world_turf(goal[1], goal[2])
	var/turf/start = get_turf(entry())
	if(!start || !target)
		return FALSE
	var/list/queue /*: list(/turf) */ = progress?["queue"] || list(start)
	var/list/seen = progress?["seen"] || list()
	var/list/reachable = progress?["reachable"] || list()
	seen[start] = TRUE
	var/i = progress?["head"] || 1
	var/stop = i + 24
	while(i <= length(queue))
		if(progress && i >= stop)
			progress["queue"] = queue
			progress["seen"] = seen
			progress["reachable"] = reachable
			progress["head"] = i
			return null
		var/turf/current = queue[i++]
		reachable[current] = TRUE
		// Finish the flood so side wings and both approaches to each gate are checked too.
		for(var/direction in GLOB.cardinal)
			var/turf/T = get_step(current, direction)
			if(!T || T == blocked || T.density || seen[T])
				continue
			seen[T] = TRUE
			var/list/cell /*: list(json) */ = spec.workplace_cells["[T.x - origin_x + 1],[T.y - origin_y + 1]"]
			if(!cell || (cell[2] == "grate" && !locate_on(T, /obj/structure/lattice)))
				continue
			var/obstructed = FALSE
			for(var/obj/O in contents_of(T))
				if(O.density && !istype(O, /obj/machinery/door))
					obstructed = TRUE
					break
			if(!obstructed)
				queue += T
	if(progress)
		progress["head"] = i
		progress["reachable"] = reachable
		progress["queue"] = queue
	if(!reachable[target])
		log_world("Expedition [spec.id] recovery route obstructed after utility installation.")
		return FALSE
	var/list/outer /*: list(num) */ = spec.workplace_anchors["outer"]
	var/turf/exterior = world_turf(outer[1], outer[2])
	var/first = progress?["door"] || 1
	for(var/index in first to length(spec.workplace_cells))
		if(progress && index >= first + 80)
			progress["door"] = index
			return null
		var/key = spec.workplace_cells[index]
		var/list/row /*: list(json) */ = spec.workplace_cells[key]
		if(!row[5])
			continue
		var/list/xy /*: list(text) */ = splittext(key, ",")
		var/turf/threshold = world_turf(text2num(xy[1]), text2num(xy[2]))
		for(var/d in list(row[5], turn(row[5], 180)))
			var/turf/side = get_step(threshold, d)
			if(threshold == exterior && d == row[5])
				continue
			if(!reachable[side] && side != blocked)
				log_world("Expedition [spec.id] blocked approach [d] at door [key].")
				return FALSE
	return TRUE
