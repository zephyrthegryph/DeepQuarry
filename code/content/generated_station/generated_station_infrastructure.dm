/proc/generated_station_seed_air(turf/open/T) as num
	if(!turf_buildable(T) || T.density)
		return FALSE
	if(!T.turf_air())
		rel_set(T, nameof(T._air), T.create_gas_mixture())
		if(SSair?.initialized)
			T.update_air_ref(0)
	var/datum/gas_mixture/air = T.return_air()
	if(!air)
		return FALSE
	for(var/gas_type in GLOB.meta_gas_info)
		air.set_moles(gas_type, 0)
	heat_set(air, T20C)
	air.set_volume(CELL_VOLUME)
	var/standard_moles = ONE_ATMOSPHERE * air.return_volume() / (R_IDEAL_GAS_EQUATION * T20C)
	air.set_moles(/datum/gas/oxygen, standard_moles * O2STANDARD)
	air.set_moles(/datum/gas/nitrogen, standard_moles * N2STANDARD)
	return TRUE

/// Data/camera bridge whose destruction explicitly disconnects its department.
/obj/machinery/generated_station_data_relay
	name = "department sensor relay"
	desc = "A hardened camera and sensor uplink to the station director."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "doorctrl"
	density = FALSE
	anchored = TRUE
	max_integrity = 100
	var/station_id //: text|null
	var/department_id as text|null
	/// Relation views: the defense runtime it reports to, and its camera.
	var/datum/generated_station_defense_runtime/defense_runtime
	var/obj/machinery/camera/camera
	/// Six seconds of reserve for queued alerts during a power interruption.
	var/reserve_pulses = 3 as num
	var/uplink_ready = TRUE as num

CAPABILITIES(/obj/machinery/generated_station_data_relay)
	ref_one(nameof(defense_runtime), /datum/generated_station_defense_runtime)
	ref_one(nameof(camera), /obj/machinery/camera)

/// Camera software calls this when it positively identifies an intruder.
/obj/machinery/generated_station_data_relay/proc/report_hostile(atom/contact, confidence = 80 as num) as /datum/generated_station_knowledge_report
	var/datum/generated_station_defense_runtime/runtime = defense_runtime
	if(!uplink_ready || !runtime || !camera || QDELETED(camera) || (!camera.operable()) || !can_see(camera, contact, 7))
		return null
	var/datum/expedition_site/port = runtime.site()
	if(port?.port_pad("register"))
		var/situation = port.station_spec.workplace_history["situation"]
		if(situation == "abandoned" || port.in_terminal(contact) || (situation != "lockdown" && !(department_id in list("command-1", "ai-1"))))
			return null
	return runtime?.notify_sensor_contact(department_id, contact, "camera relay", confidence)

/obj/machinery/generated_station_data_relay/atom_destruction(damage_flag as num|text)
	var/datum/generated_station_simulation/simulation = generated_station_runtime(station_id)
	var/datum/expedition_site/site
	for(var/key in SSexpedition?.sites)
		var/datum/expedition_site/candidate = expedition_sites()[key]
		if(candidate.station_simulation == simulation)
			site = candidate
			break
	site?.station_director?.set_department_connected(department_id, FALSE)
	return ..()

/datum/expedition_site/proc/initialize_generated_station_infrastructure() as num
	if(!station_spec || !station_materialization || !station_director)
		return FALSE
	var/list/work = list()
	while(infrastructure_step(work))
		continue
	return TRUE

/// The job and synchronous callers use the same cursor. Keep the two air
/// passes ordered so adjacency changes finish before the final gas fill.
/datum/expedition_site/proc/infrastructure_step(list/work) as num
	if(!work["pass"])
		work["pass"] = 1
		work["i"] = 1
		work["floors"] = list()
	var/list/floors = work["floors"]
	var/pass = work["pass"]
	var/i = work["i"]
	var/list/tiles = station_materialization.tile_plan?.tiles
	if(pass == 1)
		if(i <= length(tiles))
			for(var/index in i to min(i + 31, length(tiles)))
				var/datum/generated_station_tile_intent/intent = tiles[tiles[index]]
				if(intent.structure_kind == GENERATED_STATION_TILE_FLOOR)
					var/turf/T = station_materialization.world_turf(intent.local_x, intent.local_y)
					if(istype(T, /turf/simulated/floor))
						floors[T] = TRUE
			work["i"] = i + 32
			return TRUE
		var/list/areas = list()
		for(var/id in station_materialization.department_areas)
			areas += station_materialization.department_areas[id]
		for(var/id in station_materialization.module_areas)
			areas += station_materialization.module_areas[id]
		areas += station_materialization.transit_area()
		areas += station_materialization.maintenance_area()
		work["areas"] = areas
	else if(pass == 2)
		var/list/areas = work["areas"]
		if(i <= length(areas))
			var/area/zone = areas[i]
			for(var/turf/simulated/floor/T in zone)
				floors[T] = TRUE
			work["i"]++
			return TRUE
	else if(pass <= 4)
		if(i <= length(floors))
			for(var/index in i to min(i + 7, length(floors)))
				var/turf/open/T = floors[index]
				generated_station_seed_air(T)
				if(pass == 3)
					T.air_update_turf(TRUE, FALSE)
			work["i"] = i + 8
			return TRUE
	else
		if(i > length(station_spec.layout_nodes))
			return FALSE
		install_department_relay(station_spec.layout_nodes[i])
		work["i"]++
		return TRUE
	work["pass"]++
	work["i"] = 1
	return TRUE

/datum/expedition_site/proc/install_department_relay(datum/generated_station_layout_node/node) as null
	var/datum/generated_station_department_instance/department
	for(var/datum/generated_station_department_instance/candidate in station_spec.departments)
		if(candidate.id == node.department_instance_id)
			department = candidate
			break
	if(!department)
		return
	var/area/generated_station/A = station_materialization.department_areas?[node.id]
	if(station_spec.workplace_cells)
		A = station_materialization.module_areas?["[node.id]-service"]
	var/turf/placement
	var/turf/camera_placement
	for(var/turf/T in area_contents_of_type(A, /turf))
		if(!T.density && !(locate_within(T, /obj/machinery)))
			placement = T
			break
	if(!placement)
		return
	for(var/turf/T in area_contents_of_type(A, /turf))
		if(T != placement && !T.density && !(locate_within(T, /obj/machinery)) && generated_station_adjacent_wall_direction(T))
			camera_placement = T
			break
	if(!camera_placement)
		return
	var/obj/machinery/generated_station_data_relay/relay = new(placement)
	relay.station_id = station_spec.id
	relay.department_id = department.id
	rel_add(station_materialization, nameof(station_materialization.infrastructure), relay)
	var/obj/machinery/camera/camera = new(camera_placement)
	camera.set_dir(turn(generated_station_adjacent_wall_direction(camera_placement), 180))
	rel_set(relay, nameof(relay.camera), camera)
	rel_add(station_materialization, nameof(station_materialization.infrastructure), camera)

/// A department radio consumes one reserve pulse per unpowered poll.
/// Camera operation and visual checks still run at detection time.
/obj/machinery/generated_station_data_relay/proc/expedition_relay_tick(online as num) as num
	if(online)
		src.reserve_pulses = min(3, src.reserve_pulses + 1)
		src.uplink_ready = TRUE
	else
		src.uplink_ready = src.reserve_pulses > 0
		src.reserve_pulses = max(0, src.reserve_pulses - 1)
	return src.uplink_ready
