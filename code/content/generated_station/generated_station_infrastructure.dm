/proc/generated_station_seed_air(turf/open/T)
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
	var/station_id
	var/department_id as text|null
	/// Relation views: the defense runtime it reports to, and its camera.
	var/datum/generated_station_defense_runtime/defense_runtime
	var/obj/machinery/camera/camera

CAPABILITIES(/obj/machinery/generated_station_data_relay)
	ref_one(nameof(defense_runtime), /datum/generated_station_defense_runtime)
	ref_one(nameof(camera), /obj/machinery/camera)

/// Camera software calls this when it positively identifies an intruder.
/obj/machinery/generated_station_data_relay/proc/report_hostile(atom/contact, confidence = 80)
	var/datum/generated_station_defense_runtime/runtime = defense_runtime
	if(!runtime || !camera || QDELETED(camera) || (!camera.operable()) || !can_see(camera, contact, 7))
		return null
	return runtime?.notify_sensor_contact(department_id, contact, "camera relay", confidence)

/obj/machinery/generated_station_data_relay/atom_destruction(damage_flag)
	var/datum/generated_station_simulation/simulation = generated_station_runtime(station_id)
	var/datum/expedition_site/site
	for(var/key in SSexpedition?.sites)
		var/datum/expedition_site/candidate = expedition_sites()[key]
		if(candidate.station_simulation == simulation)
			site = candidate
			break
	site?.station_director?.set_department_connected(department_id, FALSE)
	return ..()

/datum/expedition_site/proc/initialize_generated_station_infrastructure()
	if(!station_spec || !station_materialization || !station_director)
		return FALSE
	var/list/pressurized_turfs = list()
	for(var/key in station_materialization.tile_plan?.tiles)
		var/datum/generated_station_tile_intent/intent = station_materialization.tile_plan.tiles?[key]
		if(intent.structure_kind != GENERATED_STATION_TILE_FLOOR)
			continue
		var/turf/open/planned_floor = station_materialization.world_turf(intent.local_x, intent.local_y)
		if(istype(planned_floor, /turf/simulated/floor))
			pressurized_turfs[planned_floor] = TRUE
	for(var/node_id in station_materialization.department_areas)
		var/area/generated_station/A = station_materialization.department_areas?[node_id]
		for(var/turf/T in area_contents_of_type(A, /turf))
			if(istype(T, /turf/simulated/floor))
				pressurized_turfs[T] = TRUE
	for(var/module_id in station_materialization.module_areas)
		var/area/generated_station/room_area = station_materialization.module_areas?[module_id]
		for(var/turf/T in area_contents_of_type(room_area, /turf))
			if(istype(T, /turf/simulated/floor))
				pressurized_turfs[T] = TRUE
	for(var/turf/T in station_materialization.transit_area())
		if(istype(T, /turf/simulated/floor))
			pressurized_turfs[T] = TRUE
	for(var/turf/T in station_materialization.maintenance_area())
		if(istype(T, /turf/simulated/floor))
			pressurized_turfs[T] = TRUE
	for(var/turf/open/T as anything in pressurized_turfs)
		generated_station_seed_air(T)
		T.air_update_turf(TRUE, FALSE)
	for(var/turf/open/T as anything in pressurized_turfs)
		generated_station_seed_air(T)
	for(var/datum/generated_station_layout_node/node in station_spec.layout_nodes)
		var/datum/generated_station_department_instance/department
		for(var/datum/generated_station_department_instance/candidate in station_spec.departments)
			if(candidate.id == node.department_instance_id)
				department = candidate
				break
		if(!department)
			continue
		var/area/generated_station/A = station_materialization.department_areas?[node.id]
		var/turf/placement
		var/turf/camera_placement
		for(var/turf/T in area_contents_of_type(A, /turf))
			if(!T.density && !(locate_within(T, /obj/machinery)))
				placement = T
				break
		if(!placement)
			continue
		for(var/turf/T in area_contents_of_type(A, /turf))
			if(T != placement && !T.density && !(locate_within(T, /obj/machinery)) && generated_station_adjacent_wall_direction(T))
				camera_placement = T
				break
		if(!camera_placement)
			continue
		var/obj/machinery/generated_station_data_relay/relay = new(placement)
		relay.station_id = station_spec.id
		relay.department_id = department.id
		rel_add(station_materialization, nameof(station_materialization.infrastructure), relay)
		var/obj/machinery/camera/camera = new(camera_placement)
		camera.set_dir(turn(generated_station_adjacent_wall_direction(camera_placement), 180))
		rel_set(relay, nameof(relay.camera), camera)
		rel_add(station_materialization, nameof(station_materialization.infrastructure), camera)
	return TRUE
