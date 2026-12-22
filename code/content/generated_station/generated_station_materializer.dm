/// One resolved feature position within a generated functional room.
/datum/generated_room_placement
	var/datum/generated_room_feature/feature
	var/x as num|null
	var/y as num|null
	var/dir = SOUTH as num|null
	var/score = 0 as num

CAPABILITIES(/datum/generated_room_placement)
	owns_one(nameof(feature), /datum/generated_room_feature)

/// Complete, inspectable result of resolving one room definition.
/datum/generated_room_solution
	var/definition_id //: text|null
	var/module_id as text|null
	var/floor_type = /turf/simulated/floor/tiled //: path
	var/accent_color = COLOR_WHITE as text
	var/aesthetic_id = "general" as text
	var/trim_density = 0 as num
	var/decoration_density = 0 as num
	var/valid = FALSE as num
	var/score = 0 as num
	var/floor_tiles = 0 as num
	var/occupied_tiles = 0 as num
	var/list/placements //: list(/datum/generated_room_placement)
	var/list/circulation //: list(text = num)
	var/list/door_circulation //: list(text = num)

CAPABILITIES(/datum/generated_room_solution)
	owns_many(nameof(placements))

/datum/generated_room_solution/New()
	..()
	rel_take_all(src, nameof(placements))
	circulation = list()
	door_circulation = list()


/datum/generated_room_solution/proc/tile_key(x as num, y as num) as text
	return "[x],[y]"

/datum/generated_room_solution/proc/reserve_circulation(x as num, y as num) as null
	var/key = tile_key(x, y)
	circulation[key] = TRUE
	door_circulation[key] = TRUE

/// Area types owned by a materialized station. Separate instances are created
/// for every department so APC and alarm state cannot bleed between rooms.
/area/generated_station
	name = "Remote station"
	icon_state = "unknown"
	var/station_id //: text|null
	var/department_id //: text

/area/generated_station/command
	name = "Remote Station Command"

/area/generated_station/ai
	name = "Remote Station AI Core"

/area/generated_station/security
	name = "Remote Station Security"

/area/generated_station/medical
	name = "Remote Station Medical"

/area/generated_station/engineering
	name = "Remote Station Engineering"

/area/generated_station/logistics
	name = "Remote Station Logistics"

/area/generated_station/docking
	name = "Remote Station Docking"

/area/generated_station/transit
	name = "Remote Station Transit"

/area/generated_station/maintenance
	name = "Remote Station Maintenance"

/// Stable slot that later docking integration may replace with a shuttle port.
/obj/effect/landmark/generated_station_entry
	name = "generated station entry slot"
	// Owned by its station (materialization, endpoint or route): it ends with its owner and with a level wipe,
	// never kept like a map landmark (lifecycle_keep()).
	delete_me = TRUE
	var/station_id //: text|null

/obj/machinery/door/airlock/generated_station_exterior
	name = "exterior EVA airlock"
	desc = "The outer pressure door of a generated station EVA vestibule."

/obj/machinery/door/airlock/maintenance/generated_station
	name = "maintenance access"

/obj/structure/filingcabinet/generated_station_compact
	name = "shallow records cabinet"
	desc = "A wall-depth records cabinet designed not to obstruct a compact workspace."
	density = FALSE

/obj/item/card/id/generated_station_master
	name = "remote station authority card"
	desc = "An emergency authority credential for the isolated installation."

CAPABILITIES(/obj/item/card/id/generated_station_master)
	after_init(0, then(PROC_REF(grant_station_access)))

/obj/item/card/id/generated_station_master/proc/grant_station_access(datum/act/timer/A) as null
	include_access(SSaccess.get_all_station_access())

/// Shared baseline area used when generated geometry releases turf ownership.
/// Creates a generated-station area without letting it claim the global
/// per-type lookup. /area/New() writes `GLOB.areas_by_type[type] = src`, so every
/// generated room of one type would otherwise clobber the previous registrant
/// (including a mapped station area of that type). Whatever was registered before
/// this instance is restored, and a previously empty slot stays empty.
/proc/generated_station_create_area(area_type /*: path */) as /area
	var/area/previous = GLOB.areas_by_type[area_type]
	var/area/A = new area_type
	if(GLOB.areas_by_type[area_type] == A)
		if(previous)
			GLOB.areas_by_type[area_type] = previous
		else
			if(GLOB.areas_by_type)
				GLOB.areas_by_type -= area_type
	return A

/proc/generated_station_space_area() as /area/space
	var/area/space/space_area = GLOB.areas_by_type[/area/space]
	if(!space_area)
		space_area = new
	return space_area

/// Summary returned to callers and tests after a successful materialization.
/datum/generated_station_materialization
	var/station_id //: text|null
	var/z_level //: num|null
	var/origin_x //: num|null
	var/origin_y //: num|null
	var/floor_count = 0 as num
	var/wall_count = 0 as num
	var/corridor_count = 0 as num
	var/door_count = 0 as num
	var/styled_floor_count = 0 as num
	var/accent_decal_count = 0 as num
	/// The arrival landmark, created and owned by the materialization.
	var/tmp/obj/effect/landmark/generated_station_entry/entry
	var/area/generated_station/transit/transit_area
	var/tmp/area/generated_station/maintenance/maintenance_area
	var/list/department_areas //: list(text = /area/generated_station)
	var/list/module_areas //: list(text = /area/generated_station)
	var/list/modules //: list(/datum/generated_station_module)
	var/list/room_solutions //: list(/datum/generated_room_solution)
	var/list/control_landmarks //: list(/obj/effect/landmark/generated_station_department_core)
	var/list/service_endpoints //: list(/datum/generated_station_service_endpoint)
	var/list/service_routes //: list(/datum/generated_station_service_route)
	var/list/furnishings //: list(/atom/movable)
	var/list/owned_furnishing_atoms //: list(/atom/movable)
	var/list/doors //: list(/obj/machinery/door)
	var/list/landing_floors //: list(/turf)
	var/list/infrastructure //: list(/obj/machinery)
	var/list/degradation_events //: list(text)
	var/datum/generated_station_tile_plan/tile_plan
	var/datum/generated_station_validation_result/service_validation

CAPABILITIES(/datum/generated_station_materialization)
	ref_many(nameof(furnishings))
	owns_one(nameof(entry), /obj/effect/landmark/generated_station_entry)
	owns_one(nameof(service_validation), /datum/generated_station_validation_result)
	owns_one(nameof(tile_plan), /datum/generated_station_tile_plan)
	owns_many(nameof(control_landmarks))
	owns_many(nameof(doors))
	owns_many(nameof(infrastructure))
	owns_many(nameof(modules))
	owns_many(nameof(owned_furnishing_atoms))
	owns_many(nameof(room_solutions))
	owns_many(nameof(service_endpoints))
	owns_many(nameof(service_routes))
	owns_many(nameof(department_areas))
	owns_many(nameof(module_areas))
	// Owned as the department areas are: a bulk retirement hands an owned area to the teardown (region_retire_accepted()), so the
	// level's next occupant does not leave one transit and one maintenance area behind per retirement (cycles-retire-33).
	owns_one(nameof(transit_area), /area/generated_station/transit)
	owns_one(nameof(maintenance_area), /area/generated_station/maintenance)

/datum/generated_station_materialization/New()
	..()
	rel_take_all(src, nameof(owned_furnishing_atoms))
	rel_take_all(src, nameof(doors))
	rel_take_all(src, nameof(infrastructure))
	degradation_events = list()

/datum/generated_station_materialization/proc/world_turf(local_x as num, local_y as num) as /turf
	return locate(origin_x + local_x - 1, origin_y + local_y - 1, z_level)

/// Track placed objects and loose contents. Machine parts, batteries and other
/// owned components follow their original owner through teardown.
/datum/generated_station_materialization/proc/register_furnishing(atom/movable/furnishing) as null
	if(!furnishing || (furnishings && (furnishing in furnishings)))
		return
	rel_add(src, nameof(furnishings), furnishing)
	register_owned_furnishing_atom(furnishing)

/datum/generated_station_materialization/proc/register_owned_furnishing_atom(atom/movable/furnishing) as null
	if(!furnishing || owner_of(furnishing))
		return
	rel_add(src, nameof(owned_furnishing_atoms), furnishing)
	for(var/atom/movable/contained in furnishing)
		register_owned_furnishing_atom(contained)

/// The areas (transit, maintenance, department and module) are owned values (deleted in phase 4); their turfs revert to
/// space first. The entry landmark is owned and goes by policy.
/datum/generated_station_materialization/lifecycle_prerelease()
	var/area/space/space_area = generated_station_space_area()
	if(transit_area())
		var/list/owned_transit_turfs = transit_area().contents.Copy()
		for(var/turf/T in owned_transit_turfs)
			ChangeArea(T, space_area)
	if(maintenance_area())
		var/list/owned_maintenance_turfs = maintenance_area().contents.Copy()
		for(var/turf/T in owned_maintenance_turfs)
			ChangeArea(T, space_area)
	for(var/list/by_id in list(department_areas, module_areas))
		for(var/id in by_id)
			var/area/generated_station/A = by_id[id]
			if(!A)
				continue
			var/list/owned_turfs = A.contents.Copy()
			for(var/turf/T in owned_turfs)
				ChangeArea(T, space_area)
	return ..()

/// Converts planner-local coordinates into station turfs. This pass deliberately
/// creates no machinery: utility and room-content passes can safely follow it.
/datum/generated_station_materializer
	var/tmp/datum/generated_station_spec/spec
	var/z_level as num|null
	var/min_x //: num|null
	var/min_y //: num|null
	var/max_x //: num|null
	var/max_y //: num|null
	/// Layout node id -> its index in spec().layout_nodes (plain data; the spec owns the nodes). Read with node_by_id().
	var/list/node_index_by_id //: list(text = num)
	var/area/generated_station/transit/transit_area
	var/tmp/area/generated_station/maintenance/maintenance_area
	var/datum/generated_station_materialization/result
	var/datum/generated_station_tile_plan/tile_plan
	var/datum/generated_station_materialization_job/active_job
	/// Synthesis lookups, kept between its slices.
	var/tmp/list/synthesis_rooms //: list(text = /datum/generated_station_room_allocation)
	var/tmp/list/synthesis_solutions //: list(text = /datum/generated_room_solution)
	var/last_failure_details //: text|null
	var/last_yield_count = 0 as num
	var/last_elapsed_seconds = 0 as num
	var/last_peak_tick_usage = 0 as num
	var/last_peak_phase as text|null
	/// CI and focused diagnostics default to a fail-closed authored-room contract.
	/// Live expedition generation disables this: aesthetic shortfalls must degrade
	/// the affected room, never discard an otherwise playable station.
	var/strict_room_contracts = TRUE as num

	var/datum/closet_fill/fixture_stock
	var/supply_index = 0 as num
	var/list/maintenance_spots //: list(text)
	var/datum/turf_placement/placement

CAPABILITIES(/datum/generated_station_materializer)
	owns_one(nameof(fixture_stock))
	owns_one(nameof(placement), /datum/turf_placement)
	owns_one(nameof(active_job), /datum/generated_station_materialization_job)
	owns_one(nameof(result), /datum/generated_station_materialization)
	owns_one(nameof(tile_plan), /datum/generated_station_tile_plan)
	ref_one(nameof(spec), /datum/generated_station_spec)


/datum/generated_station_materializer/proc/materialize(datum/generated_station_spec/new_spec, new_z as num, origin_x = 1 as num, origin_y = 1 as num, datum/flight_plan/flight_plan = null, fast_mode = FALSE as num) as /datum/generated_station_materialization
	var/datum/generated_station_materialization_job/job = new(src, flight_plan, fast_mode)
	var/datum/generated_station_materialization/materialization = job.execute(new_spec, new_z, origin_x, origin_y)
	record_job_telemetry(job)
	spent(job)
	return materialization

/// materialize() as lane work (object_model_core.md §4.11): its phases run a budgeted slice at
/// a time and resume by cursor, so the live game keeps its ticks and nothing sleeps. once it ends,
/// after(owner, 0, then, with = with + the materialization (or null when it failed)) runs.
/datum/generated_station_materializer/proc/materialize_async(datum/generated_station_spec/new_spec, new_z, origin_x = 1 as num, origin_y = 1 as num, datum/flight_plan/flight_plan = null, fast_mode = FALSE as num, then = null as text, datum/owner = null, list/with = null) as null
	PROC_SLOT(then)
	var/datum/generated_station_materialization_job/job = new(src, flight_plan, fast_mode)
	job.execute_async(new_spec, new_z, origin_x, origin_y, then, owner, with)

/datum/generated_station_materializer/proc/record_job_telemetry(datum/generated_station_materialization_job/job) as null
	last_yield_count = job.yield_count
	last_elapsed_seconds = (job.finished_at - job.started_at) / 10
	last_peak_tick_usage = job.peak_tick_usage
	last_peak_phase = job.peak_phase
	log_world("Generated station materialization telemetry: [last_elapsed_seconds]s, [last_yield_count] yields, peak [last_peak_tick_usage]% during [last_peak_phase]. Mode [job.now ? "blocking" : "scheduled"], work [job.work_us / 1000] ms, longest slice [job.peak_slice_us / 1000] ms in phase [job.peak_slice_index], phase us [json_encode(job.timings)]")

/// Progress telemetry for the running job. TRUE when the current slice's budget is spent: a
/// phase loop returns its cursor then, and carries on from it in the next slice.
/datum/generated_station_materializer/proc/generation_checkpoint(phase as text, progress as num, force_yield = FALSE as num) as num
	return active_job ? active_job.checkpoint(phase, progress, force_yield) : FALSE

/// Everything before the phases: the target, the areas and the result. FALSE if it can't start.
/// The layout node with `node_id`, or null.
/datum/generated_station_materializer/proc/node_by_id(node_id as text) as /datum/generated_station_layout_node
	var/index = node_index_by_id?[node_id]
	var/list/nodes = spec()?.layout_nodes
	if(!index || index > length(nodes))
		return null
	return nodes[index]

/datum/generated_station_materializer/proc/prepare_materialization(datum/generated_station_spec/new_spec, new_z as num, origin_x = 1 as num, origin_y = 1 as num, datum/generated_station_materialization_job/job) as num
	last_failure_details = null
	if(!istype(new_spec) || !isnum(new_z) || new_z < 1 || new_z > world.maxz)
		return FALSE
	if(origin_x < 1 || origin_y < 1 || origin_x + new_spec.grid_width - 1 > world.maxx || origin_y + new_spec.grid_height - 1 > world.maxy)
		return FALSE

	rel_set(src, nameof(spec), new_spec)
	rel_set(src, nameof(active_job), job)
	z_level = new_z
	min_x = origin_x
	min_y = origin_y
	max_x = origin_x + spec().grid_width - 1
	max_y = origin_y + spec().grid_height - 1
	node_index_by_id = list()
	var/area/generated_station/transit/transit = generated_station_create_area(/area/generated_station/transit)
	transit_area = transit
	transit.station_id = spec().id
	transit.name = "[spec().name] Transit"
	var/area/generated_station/maintenance/maintenance = generated_station_create_area(/area/generated_station/maintenance)
	maintenance_area = maintenance
	maintenance.station_id = spec().id
	maintenance.name = "[spec().name] Maintenance"
	rel_set(src, nameof(result), new /datum/generated_station_materialization)
	result.station_id = spec().id
	result.z_level = z_level
	result.origin_x = min_x
	result.origin_y = min_y
	rel_set(result, nameof(result.transit_area), transit_area())
	rel_set(result, nameof(result.maintenance_area), maintenance_area())
	var/list/layout_nodes = spec().layout_nodes
	for(var/node_index in 1 to length(layout_nodes))
		var/datum/generated_station_layout_node/node = layout_nodes?[node_index]
		if(!istype(node))
			continue
		node_index_by_id[node.id] = node_index
		var/datum/generated_station_department_instance/department = department_for_node(node)
		if(department)
			var/area/generated_station/department_area = make_department_area(department.definition().id)
			department_area.station_id = spec().id
			department_area.department_id = department.id
			department_area.name = "[spec().name] [department.definition().name]"
			rel_add(result, nameof(result.department_areas), department_area, node.id)
		generation_checkpoint("Allocating station areas", 25)
	return TRUE

/// Phase `index` of a materialization, in order, from `cursor`: null when it is done, GENERATED_STATION_PHASE_FAILED, or the cursor it
/// resumes from.
/datum/generated_station_materializer/proc/run_phase(index as num, cursor /*: num|text|list(num)|null */) /*returns: num|text|list(json)*/
	if(spec().workplace_cells)
		switch(index)
			if(1)
				// Only authored coordinates need an intent. Outside is already vacuum.
				rel_set(src, nameof(tile_plan), new /datum/generated_station_tile_plan(spec().grid_width, spec().grid_height, src, TRUE))
				return null
			if(2)
				return claim_workplace(cursor)
			if(7)
				if(length(tile_plan.errors))
					return abort_structural("workplace pressure seal")
				own_move(tile_plan, result, nameof(result.tile_plan))
				return null
			if(3, 4, 5, 6, 15, 16)
				return null
			if(10)
				return place_workplace(cursor)
			if(13)
				var/list/entry /*: list(num) */ = spec().workplace_anchors["entry"]
				var/turf/landing = world_turf(entry[1], entry[2])
				if(!cursor)
					rel_set(result, nameof(result.entry), new /obj/effect/landmark/generated_station_entry(landing))
					result.entry().station_id = spec().id
					if(!spec().workplace_anchors["inner"])
						result.register_furnishing(new /obj/item/card/id/generated_station_master(landing))
					place_planned_control_landmarks()
					return "start"
				return workplace_handover(landing, cursor)
			if(14)
				return furnish_workplace(cursor)
	switch(index)
		if(1)
			return phase_tile_grid(cursor)
		if(2)
			return phase_tile_nodes(cursor)
		if(3)
			return phase_tile_circulation(cursor)
		if(4)
			return phase_tile_maintenance(cursor)
		if(5)
			return phase_tile_structure(cursor)
		if(6)
			return phase_tile_hull(cursor)
		if(7)
			return phase_tile_seal(cursor)
		if(8)
			return phase_modules(cursor)
		if(9)
			return phase_utilities(cursor)
		if(10)
			return phase_apply_turfs(cursor)
		if(11)
			return phase_apply_doors(cursor)
		if(12)
			return phase_floor_styling(cursor)
		if(13)
			return phase_services(cursor)
		if(14)
			return phase_synthesis(cursor)
		if(15)
			return phase_emergency(cursor)
		if(16)
			return phase_access(cursor)
		if(17)
			return phase_walls(cursor)
		if(18)
			return phase_air(cursor)
		if(19)
			return phase_finalize(cursor)
	CRASH("run_phase(): no phase [index]")

/// A phase failed: drop the partial result. Returns GENERATED_STATION_PHASE_FAILED.
/datum/generated_station_materializer/proc/abort_materialization(stage as text, details as text) as text
	last_failure_details = details || last_failure_details || stage
	log_world("Generated station [spec()?.id] materialization failed during [stage].")
	rel_clear(src, nameof(result))
	rel_clear(src, nameof(tile_plan))
	rel_take(src, nameof(active_job))
	return GENERATED_STATION_PHASE_FAILED

/// A structural stage failed: its tile plan errors are the details.
/datum/generated_station_materializer/proc/abort_structural(stage as text) as text
	var/list/plan_errors /*: list(text) */ = result?.tile_plan?.errors || tile_plan?.errors
	for(var/plan_error in plan_errors)
		log_world("Generated station [spec().id] materialization rejected: [plan_error]")
	return abort_materialization(stage, "[stage]: [jointext(plan_errors, "; ")]")

/datum/generated_station_materializer/proc/tile_plan_floor_type() /*returns: path*/
	if(spec().architecture_style == "sterile")
		return /turf/simulated/floor/tiled/eris/white
	if(spec().architecture_style == "fortified")
		return /turf/simulated/floor/tiled/eris/steel/techfloor
	return /turf/simulated/floor/tiled

/// The tile grid, a column at a time.
/datum/generated_station_materializer/proc/phase_tile_grid(cursor) as num
	generation_checkpoint("Compiling structural ownership", 27)
	if(!cursor)
		rel_clear(src, nameof(tile_plan))
		rel_set(src, nameof(tile_plan), new /datum/generated_station_tile_plan(spec().grid_width, spec().grid_height, src, TRUE))
		cursor = 1
	for(var/x in cursor to tile_plan.grid_width)
		tile_plan.fill_column(x)
		if(x < tile_plan.grid_width && generation_checkpoint("Compiling tile grid", 27))
			return x + 1
	return null

/// Department territory, circulation, partitions, rooms, vestibules and frontages: a node a slice.
/datum/generated_station_materializer/proc/phase_tile_nodes(cursor) as num
	var/floor_type = tile_plan_floor_type()
	for(var/i in (cursor || 1) to length(spec().layout_nodes))
		var/datum/generated_station_layout_node/node = spec().layout_nodes?[i]
		var/datum/generated_station_department_instance/node_department = department_for_node(node)
		var/department_id = node_department?.definition()?.id
		for(var/key in node.territory)
			var/list/parts /*: list(text) */ = splittext(key, ",")
			tile_plan.claim(text2num(parts[1]), text2num(parts[2]), node.id, node.id, GENERATED_STATION_TILE_FLOOR, floor_type, department_id)
		for(var/key in node.local_circulation)
			var/list/parts /*: list(text) */ = splittext(key, ",")
			tile_plan.refine(text2num(parts[1]), text2num(parts[2]), node.id, GENERATED_STATION_TILE_FLOOR, floor_type)
		for(var/key in node.partition_walls)
			var/list/parts /*: list(text) */ = splittext(key, ",")
			tile_plan.refine(text2num(parts[1]), text2num(parts[2]), node.id, GENERATED_STATION_TILE_HULL, null)
		for(var/datum/generated_station_room_allocation/room in node.room_program)
			var/datum/generated_room_definition/definition
			if(room.definition_id == "[department_id]-compact-[room.role]")
				definition = generated_compact_room_definition_for(department_id, room.role)
			else if(room.definition_id == "[department_id]-micro-[room.role]")
				definition = generated_micro_room_definition_for(department_id, room.role)
			else
				definition = generated_room_definition_for(department_id, room.role)
			var/room_floor_type = definition?.room_style?.floor_type || floor_type
			for(var/key in room.tiles)
				var/list/parts /*: list(text) */ = splittext(key, ",")
				var/datum/generated_station_tile_intent/intent = tile_plan.tile(text2num(parts[1]), text2num(parts[2]))
				if(intent?.owner_id == node.id)
					intent.zone_id = room.id
					intent.floor_type = room_floor_type
			for(var/datum/generated_station_door_socket/socket in room.door_sockets)
				tile_plan.claim_door(socket.x, socket.y, node.id, /obj/machinery/door/airlock, socket.direction, department_id)
			spent(definition)
		for(var/datum/generated_station_eva_vestibule/vestibule in node.eva_vestibules)
			for(var/key in vestibule.tiles)
				var/list/parts /*: list(text) */ = splittext(key, ",")
				var/datum/generated_station_tile_intent/intent = tile_plan.tile(text2num(parts[1]), text2num(parts[2]))
				if(intent?.owner_id == node.id)
					intent.zone_id = vestibule.id
			for(var/datum/generated_station_door_socket/socket in vestibule.door_sockets)
				var/door_type = socket.kind == "eva-exterior" ? /obj/machinery/door/airlock/generated_station_exterior : /obj/machinery/door/airlock
				tile_plan.claim_door(socket.x, socket.y, node.id, door_type, socket.direction, department_id)
		for(var/datum/generated_station_door_socket/socket in node.frontage_sockets)
			tile_plan.claim_door(socket.x, socket.y, node.id, /obj/machinery/door/airlock, socket.direction, department_id)
		if(i < length(spec().layout_nodes) && generation_checkpoint("Compiling department ownership", 28))
			return i + 1
	return null

/// Public circulation, a chunk of keys at a time.
/datum/generated_station_materializer/proc/phase_tile_circulation(cursor) as num
	var/floor_type = tile_plan_floor_type()
	for(var/i in (cursor || 1) to length(spec().circulation_tiles))
		var/list/parts /*: list(text) */ = splittext(spec().circulation_tiles[i], ",")
		claim_transit_tile(text2num(parts[1]), text2num(parts[2]), floor_type)
		if(i < length(spec().circulation_tiles) && generation_checkpoint("Compiling public circulation", 28))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_tile_maintenance(cursor) as num
	for(var/i in (cursor || 1) to length(spec().maintenance_tiles))
		var/key = spec().maintenance_tiles[i]
		var/list/parts /*: list(text) */ = splittext(key, ",")
		var/x = text2num(parts[1])
		var/y = text2num(parts[2])
		if(tile_plan.claim(x, y, "maintenance", "maintenance", GENERATED_STATION_TILE_FLOOR, /turf/simulated/floor/tiled/eris/steel/techfloor, null) && spec().maintenance_doors?[key])
			var/datum/generated_station_maintenance_door/maintenance_door = spec().maintenance_doors?[key]
			var/datum/generated_station_layout_node/door_node = node_by_id(maintenance_door.owner_node_id)
			var/access_id
			if(maintenance_door.to_zone_id != "maintenance" && maintenance_door.to_zone_id != "public-circulation")
				access_id = department_for_node(door_node)?.definition()?.id
			tile_plan.claim_door(x, y, "maintenance", /obj/machinery/door/airlock/maintenance/generated_station, maintenance_door.direction, access_id)
		if(i < length(spec().maintenance_tiles) && generation_checkpoint("Compiling maintenance circulation", 29))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_tile_structure(cursor) as num
	for(var/i in (cursor || 1) to length(spec().structural_tiles))
		var/list/parts /*: list(text) */ = splittext(spec().structural_tiles[i], ",")
		tile_plan.claim(text2num(parts[1]), text2num(parts[2]), "station-structure", "structure", GENERATED_STATION_TILE_HULL, null, null)
		if(i < length(spec().structural_tiles) && generation_checkpoint("Compiling structural walls", 29))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_tile_hull(cursor /*: list(num)|null */) as /list /*returns: list(num)*/
	return tile_plan.derive_hull_step(cursor)

/// The pressure-hull proof; then the plan is the result's.
/datum/generated_station_materializer/proc/phase_tile_seal(cursor) as num|text
	. = tile_plan.validate_seal_step(cursor)
	if(!isnull(.))
		return
	if(length(tile_plan.errors))
		return abort_structural("tile-plan")
	own_move(tile_plan, result, nameof(result.tile_plan))
	return null

/datum/generated_station_materializer/proc/phase_modules(cursor) as text
	if(!build_planned_modules())
		return abort_structural("planned-modules")
	if(!build_room_areas())
		return abort_structural("room-areas")
	generation_checkpoint("Planning station utilities", 31)
	return null

/datum/generated_station_materializer/proc/phase_utilities(cursor) /*returns: text|list(json)|null*/
	return plan_generated_station_utilities(cursor)

/// Build the final turf and area tables together. The shared loader defers
/// adjacency, lighting and air initialization until the mapped neighbors exist.
/datum/generated_station_materializer/proc/place_workplace(list/state) /*returns: list(json)|text|null*/
	if(!state)
		state = list("index" = 1, "types" = list(), "areas" = list())
	if(!placement)
		var/list/types = state["types"]
		var/list/areas = state["areas"]
		var/list/tiles = result.tile_plan.tiles
		var/list/cells = spec().workplace_cells
		var/wall_type = spec().architecture_style == "fortified" ? /turf/simulated/wall/r_wall : /turf/simulated/wall
		while(state["index"] <= length(tiles))
			var/key = tiles[state["index"]++]
			var/datum/generated_station_tile_intent/intent = tiles[key]
			var/turf/T = world_turf(intent.local_x, intent.local_y)
			if(!T)
				return abort_structural("workplace bounds")
			switch(intent.structure_kind)
				if(GENERATED_STATION_TILE_FLOOR)
					types[T] = intent.floor_type
					areas[T] = intent.owner_id == "transit" ? transit_area() : intent.owner_id == "maintenance" ? maintenance_area() : result.module_areas?[intent.zone_id] || result.department_areas?[intent.owner_id] || maintenance_area()
					if(intent.owner_id == "transit" || intent.owner_id == "maintenance")
						result.corridor_count++
					else
						result.floor_count++
				if(GENERATED_STATION_TILE_HULL)
					var/list/cell = cells[key]
					types[T] = cell[2] == "glass" ? /turf/simulated/wall/glass : wall_type
					areas[T] = transit_area()
					result.wall_count++
				else
					result.register_furnishing(new /obj/structure/lattice(T))
			if(!active_job.now && length(types) >= 24)
				break
			if(generation_checkpoint("Preparing workplace turfs", 35))
				return state
		if(!length(types))
			return null
		rel_set(src, nameof(placement), new /datum/turf_placement(types, areas, label = "expedition deck [z_level]"))
		state["types"] = list()
		state["areas"] = list()
		placement.slice_budget = active_job.tick_budget
	if(placement.advance(active_job.now) == JOB_MORE)
		return state
	var/failed = placement.failed
	rel_clear(src, nameof(placement))
	if(failed)
		return abort_structural("placing workplace turfs")
	return state["index"] <= length(result.tile_plan.tiles) ? state : null

/// Applies the completed plan exactly once, a tile at a time. Later passes may place atoms but
/// do not establish ownership.
/datum/generated_station_materializer/proc/phase_apply_turfs(cursor) as num|text
	var/datum/generated_station_tile_plan/plan = result.tile_plan
	if(!plan)
		return abort_structural("tile-application")
	var/area/space/space_area = generated_station_space_area()
	var/wall_type = spec().architecture_style == "fortified" ? /turf/simulated/wall/r_wall : /turf/simulated/wall
	var/list/tiles = plan.tiles
	for(var/i in (cursor || 1) to length(tiles))
		var/datum/generated_station_tile_intent/intent = tiles?[tiles?[i]]
		var/turf/T = world_turf(intent.local_x, intent.local_y)
		if(!T)
			return abort_structural("tile-application")
		for(var/atom/movable/occupant in contents_of(T))
			if(!ismob(occupant))
				spent(occupant, src)
		switch(intent.structure_kind)
			if(GENERATED_STATION_TILE_FLOOR)
				T = T.ChangeTurf(intent.floor_type, tell_universe = FALSE)
				if(intent.owner_id == "transit")
					ChangeArea(T, transit_area())
					result.corridor_count++
				else if(intent.owner_id == "maintenance")
					ChangeArea(T, maintenance_area())
					result.corridor_count++
				else
					var/area/generated_station/owner_area = result.module_areas?[intent.zone_id] || result.department_areas?[intent.owner_id]
					if(!owner_area)
						// ChangeArea() crashes on a null area. A floor whose planned
						// owner never received an area still needs a pressurised,
						// powered home; fold it into shared circulation and record it.
						owner_area = maintenance_area() || transit_area()
						log_world("Generated station [spec().id]: floor [intent.local_x],[intent.local_y] owned by [intent.owner_id]/[intent.zone_id] has no area; assigned to [owner_area].")
						LAZYADD(result.degradation_events, "floor [intent.local_x],[intent.local_y] fell back to [owner_area.name]")
					ChangeArea(T, owner_area)
					result.floor_count++
			if(GENERATED_STATION_TILE_HULL)
				var/list/cell /*: list(json) */ = spec().workplace_cells?["[intent.local_x],[intent.local_y]"]
				T = T.ChangeTurf(cell?[2] == "glass" ? /turf/simulated/wall/glass : wall_type, tell_universe = FALSE)
				ChangeArea(T, transit_area())
				result.wall_count++
			else
				if(!istype(T, /turf/space))
					T = T.ChangeTurf(/turf/space, tell_universe = FALSE)
				ChangeArea(T, space_area)
				if(spec().workplace_cells)
					var/list/exterior /*: list(json) */ = spec().workplace_cells["[intent.local_x],[intent.local_y]"]
					if(exterior?[2] == "grate")
						result.register_furnishing(new /obj/structure/lattice(T))
		if(i < length(tiles) && generation_checkpoint("Changing structural turfs", 42))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_apply_doors(cursor) as num
	var/list/tiles = result.tile_plan.tiles
	for(var/i in (cursor || 1) to length(tiles))
		var/datum/generated_station_tile_intent/intent = tiles?[tiles?[i]]
		// Energize each room before stocking it. Otherwise the first APC
		// marks every installed machine's has_power stat in the same pass.
		if(spec().workplace_cells && (GENERATED_STATION_UTILITY_APC in intent.utility_intents))
			var/turf/socket = world_turf(intent.local_x, intent.local_y)
			var/area/room = socket.loc
			var/facing = intent.utility_wall_directions?[GENERATED_STATION_UTILITY_APC]
			if(facing && !room.apc)
				var/obj/machinery/power/apc/controller = new(socket)
				controller.set_dir(facing)
		if(intent.door_type)
			var/turf/T = world_turf(intent.local_x, intent.local_y)
			var/obj/machinery/door/airlock/airlock = new intent.door_type(T)
			airlock.set_dir(intent.door_direction || NORTH)
			if(spec().workplace_cells)
				for(var/approach in list(intent.door_direction, turn(intent.door_direction, 180)))
					var/ax = intent.local_x + (approach == EAST) - (approach == WEST)
					var/ay = intent.local_y + (approach == NORTH) - (approach == SOUTH)
					var/list/adjacent /*: list(json) */ = spec().workplace_cells["[ax],[ay]"]
					if(!adjacent || adjacent[5])
						continue
					if(adjacent[3] == "Maintenance")
						floor_decal_paint(world_turf(ax, ay), /obj/effect/floor_decal/industrial/warning, turn(approach, 180), "#e4ba36")
					else if(adjacent[3] == "Concourse")
						floor_decal_paint(world_turf(ax, ay), /obj/effect/floor_decal/arrow, turn(approach, 180), "#8ed7dc")
				var/list/gate /*: list(num) */ = spec().workplace_anchors["shutter"]
				if(gate[1] == intent.local_x && gate[2] == intent.local_y)
					if(spec().workplace_history["incident"] == "welded")
						set_welded(airlock, TRUE)
					else
						airlock.drop_bolts(TRUE)
			else if(intent.owner_id != "transit" && intent.owner_id != "maintenance")
				configure_department_airlock(airlock, department_for_node(node_by_id(intent.owner_id)))
			else if(intent.access_id)
				configure_airlock_access(airlock, intent.access_id)
			rel_add(result, nameof(result.doors), airlock)
			result.door_count++
		if(i < length(tiles) && generation_checkpoint("Installing planned doors", 45))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_services(cursor) as null
	generation_checkpoint("Installing doors and station services", 46, TRUE)
	place_exterior_airlocks()
	generation_checkpoint("Installing exterior airlocks", 47)
	place_planned_control_landmarks()
	generation_checkpoint("Installing control landmarks", 47)
	furnish_transit_alcoves()
	generation_checkpoint("Furnishing transit alcoves", 48)
	place_entry()
	generation_checkpoint("Installing station entry", 48)
	build_services()
	generation_checkpoint("Furnishing functional rooms", 50, TRUE)
	return null

/datum/generated_station_materializer/proc/phase_synthesis(cursor) as num|text
	. = synthesize_rust_blueprint_step(cursor)
	if(!isnull(.) && . == FALSE)
		last_failure_details ||= "room synthesis"
		return abort_materialization("room synthesis")

/datum/generated_station_materializer/proc/phase_emergency(cursor) as text
	generation_checkpoint("Installing emergency equipment", 55, TRUE)
	if(!place_emergency_equipment())
		if(strict_room_contracts)
			return abort_materialization("emergency equipment placement", "emergency equipment")
		LAZYADD(result.degradation_events, "one or more rooms could not place emergency equipment")
		log_world("Generated station [spec().id] continued without complete emergency equipment placement.")
	return null

/datum/generated_station_materializer/proc/phase_access(cursor) as text
	generation_checkpoint("Validating furnishing access", 55, TRUE)
	if(!finalize_furnishing_access())
		if(strict_room_contracts)
			return abort_materialization("furnishing access validation", "furnishing access")
		// Live generation is explicitly best-effort. The repair pass has already
		// removed optional blockers, relocated required fixtures, and attempted an
		// interior access door; retain the playable result and let the independent
		// architecture audit report any concrete remaining defect.
		log_world("Generated station [spec().id] retained its best-effort furnishing layout after access repair was exhausted.")
	rel_set(result, nameof(result.service_validation), result.validate_services(spec(), src))
	generation_checkpoint("Finalizing walls and atmosphere", 57, TRUE)
	return null

/datum/generated_station_materializer/proc/phase_walls(cursor) as num
	var/list/tiles = result.tile_plan.tiles
	for(var/i in (cursor || 1) to length(tiles))
		var/datum/generated_station_tile_intent/intent = tiles?[tiles?[i]]
		if(intent.structure_kind == GENERATED_STATION_TILE_HULL)
			var/turf/simulated/wall/wall = result.world_turf(intent.local_x, intent.local_y)
			if(istype(wall))
				// Every generated wall is visited by this pass; propagating here would
				// recompute and redraw each neighbour repeatedly.
				wall.update_connections(FALSE)
		if(i < length(tiles) && generation_checkpoint("Updating wall adjacencies", 58))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_air(cursor) as num
	var/list/tiles = result.tile_plan.tiles
	for(var/i in (cursor || 1) to length(tiles))
		var/datum/generated_station_tile_intent/intent = tiles?[tiles?[i]]
		if(intent.structure_kind == GENERATED_STATION_TILE_FLOOR)
			var/turf/T = world_turf(intent.local_x, intent.local_y)
			generated_station_seed_air(T)
			if(spec().workplace_cells && expedition_is_walkable(T))
				LAZYADD(result.landing_floors, T)
		if(i < length(tiles) && generation_checkpoint("Seeding station atmosphere", 60))
			return i + 1
	return null

/datum/generated_station_materializer/proc/phase_finalize(list/state) as /list /*returns: list(num)*/
	// Generated areas are private until handoff. Checkpoint between machine
	// callbacks, then publish the area notification once its machines agree.
	if(!state)
		state = list(1, 1)
		SSair?.update_dynamic_multiz_atmos_level(result.z_level)
		if(generation_checkpoint("Linking atmosphere", 61))
			return state
	var/cursor = state[1]
	var/departments = length(result.department_areas)
	var/rooms = length(result.module_areas)
	while(cursor <= departments + rooms + 2)
		var/area/generated_station/zone
		if(cursor <= departments)
			zone = result.department_areas[result.department_areas[cursor]]
		else if(cursor <= departments + rooms)
			zone = result.module_areas[result.module_areas[cursor - departments]]
		else
			zone = cursor == departments + rooms + 1 ? transit_area() : maintenance_area()
		while(state[2] <= length(zone?.power_machines))
			var/obj/machinery/machine = zone.power_machines[state[2]++]
			if(!QDELETED(machine))
				machine.power_change()
				// Initial placement can draw a desk before adjacent terminals
				// exist or have their final facing. Bind its neighbour watches
				// against the completed room before handing it to the site.
				if(istype(machine, /obj/machinery/computer))
					draw_now(machine)
			if(generation_checkpoint("Powering equipment", 61))
				return state
		zone?.notify_power_change()
		state[1] = ++cursor
		state[2] = 1
		if(generation_checkpoint("Connecting area power", 61))
			return state
	rel_take(src, nameof(active_job))
	return null

/// Applies the Rust room floor contract after structural turfs exist. Room
/// base tiles come from the selected authored definition; this pass adds the
/// continuous Southern Cross-style department paint around each room edge.
/datum/generated_station_materializer/proc/phase_floor_styling(list/state) as /list /*returns: list(num)*/
	if(!state)
		state = list(1, 1, 1)
	var/list/nodes = spec().layout_nodes
	while(state[1] <= length(nodes))
		var/datum/generated_station_layout_node/node = nodes[state[1]]
		while(state[2] <= length(node.room_program))
			var/datum/generated_station_room_allocation/room = node.room_program[state[2]]
			var/accent_color = generated_station_accent_color(room.accent_style)
			while(accent_color && state[3] <= length(room.tiles))
				if(state[3] % 8 == 0 && generation_checkpoint("Painting floor edges", 45))
					return state
				var/key = room.tiles[state[3]++]
				var/list/parts /*: list(text) */ = splittext(key, ",")
				var/local_x = text2num(parts[1])
				var/local_y = text2num(parts[2])
				var/turf/simulated/floor/floor = world_turf(local_x, local_y)
				if(!istype(floor))
					continue
				var/list/work /*: list(json) */ = spec().workplace_cells?[key]
				if(work && work[3] == "Maintenance" && !work[5])
					var/exits = 0
					var/edge = 0
					for(var/d in GLOB.cardinal)
						var/mx = local_x + (d == EAST) - (d == WEST)
						var/my = local_y + (d == NORTH) - (d == SOUTH)
						var/list/side /*: list(json) */ = spec().workplace_cells["[mx],[my]"]
						if(side?[3] == "Maintenance")
							exits++
						else if(side?[2] == "wall" && (!edge || d < edge))
							edge = d
					if(exits > 2)
						floor_decal_paint(floor, /obj/effect/floor_decal/industrial/hatch, SOUTH, "#977138")
						result.accent_decal_count++
					else if(edge && (local_x + local_y) % 4 == 0)
						floor_decal_paint(floor, /obj/effect/floor_decal/industrial/warning/dust, edge, "#b98944")
						result.accent_decal_count++
					continue
				if(work && (work[5] || work[3] == "Link" || work[3] == "Bypass"))
					continue
				if(work && work[3] == "Transfer")
					var/list/gate /*: list(num) */ = spec().workplace_anchors["bulkhead"]
					var/list/pier /*: list(num) */ = spec().workplace_anchors["outer"]
					if(gate && pier && (gate[1] == pier[1] ? local_x == gate[1] : local_y == gate[2]))
						var/heading = gate[1] == pier[1] ? (gate[2] < pier[2] ? NORTH : SOUTH) : (gate[1] < pier[1] ? EAST : WEST)
						var/distance = abs(local_x - pier[1]) + abs(local_y - pier[2])
						floor_decal_paint(floor, distance % 4 ? /obj/effect/floor_decal/spline/plain : /obj/effect/floor_decal/arrow, heading, "#78c7cf")
						result.accent_decal_count++
				for(var/direction in GLOB.cardinal)
					var/neighbor_x = local_x + (direction == EAST) - (direction == WEST)
					var/neighbor_y = local_y + (direction == NORTH) - (direction == SOUTH)
					var/list/next_cell /*: list(json) */ = spec().workplace_cells?["[neighbor_x],[neighbor_y]"]
					if(room.tiles?["[neighbor_x],[neighbor_y]"] && (!work || (next_cell && next_cell[3] == work[3] && !next_cell[5])))
						continue
					// `borderfloor` is a pre-shaded dark stripe and cannot be
					// recolored correctly. `bordercolor` is the tintable mask
					// Southern Cross uses for department paint.
					if(work && (work[3] in list("Transfer bay", "Dock floor", "Staging", "Breakers", "Casting")))
						floor_decal_paint(floor, /obj/effect/floor_decal/industrial/warning, direction, "#cfa44d")
					else
						floor_decal_paint(floor, /obj/effect/floor_decal/corner/white/border, direction, accent_color)
					result.accent_decal_count++
				result.styled_floor_count++
			state[2]++
			state[3] = 1
		state[1]++
		state[2] = 1
	return null

/proc/generated_station_accent_color(accent_style as num|text) as text
	switch(accent_style)
		if("command-blue") return COLOR_COMMAND_BLUE
		if("ai-cyan") return COLOR_CYAN_BLUE
		if("security-red") return COLOR_RED_GRAY
		if("medical-blue") return COLOR_BLUE_GRAY
		if("engineering-yellow") return COLOR_DARK_ORANGE
		if("science-purple") return COLOR_PURPLE_GRAY
		if("cargo-brown") return COLOR_YELLOW_GRAY
		if("docking-gray") return COLOR_DARK_GUNMETAL
		if("neutral-gray") return COLOR_GRAY
	return COLOR_WHITE

/datum/generated_station_materializer/proc/world_turf(local_x as num, local_y as num) as /turf
	return locate(min_x + local_x - 1, min_y + local_y - 1, z_level)

/// Resolves cross-room access constraints after every authored fragment and
/// generated furnishing exists, while the station can still be rejected safely.
/datum/generated_station_materializer/proc/finalize_furnishing_access() as num
	for(var/atom/movable/furnishing in LAZYCOPY(result.furnishings))
		var/turf/current = get_turf(furnishing)
		if(!current)
			continue
		if(furnishing.density && !istype(furnishing, /obj/machinery/door))
			var/blocks_door = FALSE
			for(var/direction in GLOB.cardinal)
				if(locate_in_list(get_step(current, direction), /obj/machinery/door))
					blocks_door = TRUE
					break
			if(blocks_door)
				var/turf/destination
				for(var/radius in 1 to 8)
					for(var/turf/simulated/floor/candidate in exterior_orange(radius, current))
						if(get_area(candidate) != get_area(current) || !generated_station_furnishing_access_tile(candidate))
							continue
						destination = candidate
						break
					if(destination)
						break
				if(!destination)
					if(generated_station_is_removable_decor(furnishing))
						rel_remove(result, nameof(result.furnishings), furnishing)
						own_take_member(result, nameof(result.owned_furnishing_atoms), furnishing)
						spent(furnishing)
						continue
					// Some functional wall-side machinery is legitimately adjacent
					// to one of a room's multiple doors. Keep it in place here; the
					// authoritative room connectivity/door-reachability audit below
					// still rejects it if it actually blocks access.
					continue
				furnishing.forceMove(destination)
				current = destination
		if(istype(furnishing, /obj/structure/bed/chair))
			var/turf/front = get_step(current, furnishing.dir)
			if(generated_station_architectural_passable(front))
				continue
			for(var/direction in GLOB.cardinal)
				front = get_step(current, direction)
				if(generated_station_architectural_passable(front))
					furnishing.set_dir(direction)
					break
		generation_checkpoint("Validating furnishing access", 55)
	// A later room or emergency fixture can change the final boundary graph
	// after an individual room was solved. Remove only non-functional decor,
	// newest first, until every room again has one component connected to a door.
	for(var/module_id in result.module_areas)
		var/area/generated_station/A = result.module_areas?[module_id]
		while(!generated_station_room_area_is_accessible(A))
			var/atom/movable/removable
			var/list/live_furnishings = LAZYCOPY(result.furnishings)
			for(var/i in length(live_furnishings) to 1 step -1)
				var/atom/movable/candidate = live_furnishings[i]
				if(get_area(candidate) == A && generated_station_is_removable_decor(candidate))
					removable = candidate
					break
			if(!removable)
				if(relocate_blocking_room_furnishing(A))
					continue
				// Playability outranks a required decoration contract. If a dense
				// authored fixture still partitions the room after relocation, drop
				// that fixture and publish a degraded but fully traversable room.
				var/atom/movable/required_blocker
				var/list/live_blockers = LAZYCOPY(result.furnishings)
				for(var/i in length(live_blockers) to 1 step -1)
					var/atom/movable/candidate = live_blockers[i]
					if(get_area(candidate) == A && candidate.density && !istype(candidate, /obj/machinery/door))
						required_blocker = candidate
						break
				if(required_blocker)
					LAZYADD(result.degradation_events, "removed [required_blocker.type] from [A.name] to preserve room access")
					rel_remove(result, nameof(result.furnishings), required_blocker)
					own_take_member(result, nameof(result.owned_furnishing_atoms), required_blocker)
					spent(required_blocker)
					continue
				if(install_emergency_room_access(A))
					continue
				var/list/blockers /*: list(text) */ = list()
				for(var/turf/simulated/floor/blocked_floor in area_contents_of_type(A, /turf/simulated/floor))
					for(var/atom/movable/blocker in blocked_floor)
						if(blocker.density && !istype(blocker, /obj/machinery/door))
							blockers += "[blocker.type]@[blocked_floor.x],[blocked_floor.y]"
				log_world("Generated station could not repair furnishing access for [A.name]: [jointext(blockers, ", ")]")
				return FALSE
			rel_remove(result, nameof(result.furnishings), removable)
			own_take_member(result, nameof(result.owned_furnishing_atoms), removable)
			spent(removable)
			generation_checkpoint("Opening final room circulation", 55)
	return TRUE

/// Moves a required dense furnishing to another valid socket when the complete
/// room graph proves its authored position is an articulation point.
/datum/generated_station_materializer/proc/relocate_blocking_room_furnishing(area/generated_station/A) as num
	for(var/atom/movable/furnishing in LAZYCOPY(result.furnishings))
		if(get_area(furnishing) != A || !furnishing.density || istype(furnishing, /obj/machinery/door))
			continue
		var/turf/original = get_turf(furnishing)
		for(var/turf/simulated/floor/candidate in area_contents_of_type(A, /turf/simulated/floor))
			if(candidate == original || !generated_station_furnishing_access_tile(candidate))
				continue
			furnishing.forceMove(candidate)
			if(generated_station_room_area_is_accessible(A))
				return TRUE
			furnishing.forceMove(original)
	return FALSE

/// Repairs the rare case where utilities/required machinery consume every
/// approach to a planned room door. This is an interior-only structural repair:
/// it opens a wall between the room and an already-walkable station tile, never
/// the exterior hull, then installs a tracked department airlock.
/datum/generated_station_materializer/proc/install_emergency_room_access(area/generated_station/A) as num
	for(var/turf/simulated/floor/inside in area_contents_of_type(A, /turf/simulated/floor))
		for(var/direction in GLOB.cardinal)
			var/turf/simulated/wall/wall = get_step(inside, direction)
			if(!istype(wall))
				continue
			var/turf/outside = get_step(wall, direction)
			if(!generated_station_architectural_passable(outside) || get_area(outside) == A)
				continue
			var/local_x = wall.x - min_x + 1
			var/local_y = wall.y - min_y + 1
			var/datum/generated_station_tile_intent/intent = result.tile_plan?.tile(local_x, local_y)
			if(intent)
				intent.structure_kind = GENERATED_STATION_TILE_FLOOR
				intent.floor_type = /turf/simulated/floor/tiled
				intent.door_type = /obj/machinery/door/airlock
				intent.door_direction = direction
			var/turf/simulated/floor/door_turf = wall.ChangeTurf(/turf/simulated/floor/tiled, tell_universe = FALSE)
			ChangeArea(door_turf, A)
			var/obj/machinery/door/airlock/airlock = new(door_turf)
			airlock.set_dir(direction)
			rel_add(result, nameof(result.doors), airlock)
			result.door_count++
			return TRUE
	return FALSE

/proc/generated_station_is_removable_decor(atom/movable/furnishing) as num
	return istype(furnishing, /obj/structure/table) || istype(furnishing, /obj/structure/bed/chair) || istype(furnishing, /obj/structure/filingcabinet) || istype(furnishing, /obj/structure/flora/pottedplant)

/// Returns whether a generated furnishing can move here without consuming an
/// airlock approach, utility fixture, or another blocking object's footprint.
/datum/generated_station_materializer/proc/generated_station_furnishing_access_tile(turf/simulated/floor/candidate) as num
	if(!candidate || candidate.density || locate_on(candidate, /obj/machinery/door))
		return FALSE
	for(var/atom/movable/occupant in turf_contents_of_type(candidate, /atom/movable))
		if(occupant.density || istype(occupant, /obj/machinery))
			return FALSE
	for(var/direction in GLOB.cardinal)
		if(locate_in_list(get_step(candidate, direction), /obj/machinery/door))
			return FALSE
	var/datum/generated_station_tile_intent/intent = result.tile_plan?.tile(candidate.x - min_x + 1, candidate.y - min_y + 1)
	return !intent?.has_utility_fixture()

/// Adapts planner-owned room programs to the existing furnishing solver without carving live turfs.
/datum/generated_station_materializer/proc/build_planned_modules() as num
	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		for(var/datum/generated_station_room_allocation/room in node.room_program)
			if(!length(room.tiles))
				return FALSE
			var/datum/generated_station_module/module = new
			module.id = room.id
			module.department_node_id = node.id
			module.role = room.role
			module.definition_id = room.definition_id
			module.x1 = spec().grid_width
			module.y1 = spec().grid_height
			module.x2 = 1
			module.y2 = 1
			for(var/key in room.tiles)
				var/list/parts /*: list(text) */ = splittext(key, ",")
				var/x = text2num(parts[1])
				var/y = text2num(parts[2])
				module.add_footprint_tile(x, y)
				module.x1 = min(module.x1, x)
				module.y1 = min(module.y1, y)
				module.x2 = max(module.x2, x)
				module.y2 = max(module.y2, y)
			module.core_x1 = module.x1
			module.core_y1 = module.y1
			module.core_x2 = module.x2
			module.core_y2 = module.y2
			module.footprint_x1 = module.x1
			module.footprint_y1 = module.y1
			module.footprint_x2 = module.x2
			module.footprint_y2 = module.y2
			rel_add(result, nameof(result.modules), module)
	return TRUE

/// Gives every planned room an independent area and therefore its own APC,
/// alarms, environmental controls, and machine-power accounting.
/datum/generated_station_materializer/proc/build_room_areas() as num
	var/list/designation_counts = list()
	for(var/datum/generated_station_module/module in result.modules)
		var/department_id = department_id_for_module(module)
		var/area/generated_station/A = make_department_area(department_id)
		if(!A)
			return FALSE
		A.station_id = spec().id
		A.department_id = department_id
		var/designation_key = "[department_id]/[module.role]"
		designation_counts[designation_key] = (designation_counts[designation_key] || 0) + 1
		var/designation_number = designation_counts[designation_key]
		var/department_name = capitalize(department_id)
		var/role_name = capitalize(replacetext(module.role, "-", " "))
		var/datum/generated_station_room_allocation/allocation = room_allocation_for_module(module)
		var/base_name = allocation?.area_name || "[spec().name] [department_name] [role_name]"
		A.name = designation_number > 1 ? "[base_name] [designation_number]" : base_name
		rel_add(result, nameof(result.module_areas), A, module.id)
	return TRUE

/datum/generated_station_materializer/proc/room_allocation_for_module(datum/generated_station_module/module) as /datum/generated_station_room_allocation
	var/datum/generated_station_layout_node/node = node_by_id(module?.department_node_id)
	for(var/datum/generated_station_room_allocation/room in node?.room_program)
		if(room.id == module.id)
			return room
	return null

/// Materializes the exact content plane returned by Rust. Existing DM utility
/// construction remains authoritative for APC/power/atmos network plumbing;
/// its endpoints correspond to the service fixtures in this blueprint.
/datum/generated_station_materializer/proc/synthesize_rust_blueprint_step(cursor) as num
	if(cursor)
		return synthesize_fixtures(cursor)
	if(!length(spec().fixture_blueprint))
		last_failure_details = "Rust content blueprint is empty"
		return FALSE
	var/list/rooms_by_native_id /*: list(text = /datum/generated_station_room_allocation) */ = list()
	var/list/solutions_by_native_id /*: list(text = /datum/generated_room_solution) */ = list()
	synthesis_rooms = rooms_by_native_id
	synthesis_solutions = solutions_by_native_id
	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		for(var/datum/generated_station_room_allocation/room in node.room_program)
			rooms_by_native_id["[room.rust_room_id]"] = room
			var/datum/generated_room_solution/solution = new
			solution.module_id = room.id
			solution.definition_id = room.selected_variant
			solution.aesthetic_id = room.aesthetic_id
			solution.valid = TRUE
			solution.score = room.occupancy_micros
			solution.floor_tiles = length(room.tiles)
			solution.occupied_tiles = CEILING(solution.floor_tiles * room.occupancy_micros / 1000000, 1)
			for(var/key in room.content_circulation)
				var/list/parts /*: list(text) */ = splittext(key, ",")
				solution.reserve_circulation(text2num(parts[1]), text2num(parts[2]))
			solutions_by_native_id["[room.rust_room_id]"] = solution
			rel_add(result, nameof(result.room_solutions), solution)
	return synthesize_fixtures(1)

/// The Rust fixtures, one at a time from `cursor`: the next cursor, null when done, FALSE on a
/// contract error.
/datum/generated_station_materializer/proc/synthesize_fixtures(cursor as num) as num
	var/list/rooms_by_native_id /*: list(text = /datum/generated_station_room_allocation) */ = synthesis_rooms
	var/list/solutions_by_native_id /*: list(text = /datum/generated_room_solution) */ = synthesis_solutions
	for(var/fixture_index in cursor to length(spec().fixture_blueprint))
		var/datum/generated_station_fixture_placement/fixture = spec().fixture_blueprint[fixture_index]
		if(fixture_index > cursor && generation_checkpoint("Materializing Rust room blueprint", 52))
			return fixture_index
		if(fixture.fixture_id in list("vent", "scrubber", "apc", "air_alarm", "fire_alarm", "wall_light"))
			continue
		var/atom_type = spec().fixture_type_registry[fixture.fixture_id] || generated_station_rust_fixture_type(fixture.fixture_id)
		if(!atom_type)
			last_failure_details = "unknown Rust fixture '[fixture.fixture_id]'"
			return FALSE
		var/turf/target = world_turf(fixture.x, fixture.y)
		var/datum/generated_station_room_allocation/room = rooms_by_native_id["[fixture.room_numeric_id]"]
		if(!target || (room && !room.tiles?["[fixture.x],[fixture.y]"]))
			last_failure_details = "Rust fixture [fixture.id] lies outside room [fixture.room_numeric_id]"
			return FALSE
		var/atom/movable/created = new atom_type(target)
		created.set_dir(fixture.direction)
		if(fixture.layer == "Wall")
			var/wall_offset = 24
			switch(fixture.direction)
				if(NORTH)
					created.set_pixel_y(wall_offset)
				if(SOUTH)
					created.set_pixel_y(-wall_offset)
				if(EAST)
					created.set_pixel_x(wall_offset)
				if(WEST)
					created.set_pixel_x(-wall_offset)
		result.register_furnishing(created)
		var/datum/generated_room_solution/solution = solutions_by_native_id["[fixture.room_numeric_id]"]
		if(solution)
			var/datum/generated_room_placement/placement = new
			rel_set(placement, nameof(placement.feature), new /datum/generated_room_feature)
			placement.feature.id = fixture.fixture_id
			placement.feature.atom_type = atom_type
			placement.x = fixture.x
			placement.y = fixture.y
			placement.dir = fixture.direction
			rel_add(solution, nameof(solution.placements), placement)
	synthesis_rooms = null
	synthesis_solutions = null
	return null

/// Stable Rust fixture vocabulary. Every identifier has an intentional live
/// game counterpart; unknown identifiers are contract errors, never generic
/// crates silently standing in for missing content.
/proc/generated_station_rust_fixture_type(fixture_id as text) /*returns: path*/
	switch(fixture_id)
		if("sales_case", "stockroom") return /obj/structure/port_display
		if("guest_bed") return /obj/structure/bed/padded
		if("guest_locker") return /obj/structure/closet/cabinet
		if("operating_table") return /obj/machinery/optable
		if("anesthetic", "medical_bed") return /obj/structure/bed
		if("privacy_screen") return /obj/structure/curtain/open/privacy
		if("medical_console") return /obj/machinery/computer/operating
		if("instrument_table", "experiment_table", "workbench", "conference_table", "food_prep", "serving_counter", "loading_table", "reception_desk", "worktable", "table", "side_table", "packing_table") return /obj/structure/table/standard
		if("medical_cabinet", "reagent_storage", "evidence_cabinet", "parts_bin", "parts_cabinet", "medicine_cart") return /obj/structure/filingcabinet
		if("medical_locker") return /obj/structure/closet/secure_closet/medical1
		if("stool") return /obj/structure/bed/chair
		if("analyzer", "plant_analyzer", "package_scanner", "role_console", "visitor_console", "control_console", "data_terminal") return /obj/machinery/computer/crew
		if("research_console") return /obj/machinery/computer/rdconsole_tg
		if("id_console") return /obj/machinery/computer/card
		if("robotics_console") return /obj/machinery/computer/robotics
		if("crew_monitor") return /obj/machinery/computer/crew
		if("ai_upload") return /obj/machinery/computer/aiupload
		if("power_monitor") return /obj/machinery/computer/power_monitor
		if("atmos_control") return /obj/machinery/computer/atmoscontrol
		if("equipment_recharger") return /obj/machinery/recharger
		if("charger_table") return /obj/structure/table/standard
		if("engineering_vendor") return /obj/machinery/vending/engineering
		if("air_canister") return /obj/machinery/portable_atmospherics/canister/air
		if("oxygen_canister") return /obj/machinery/portable_atmospherics/canister/oxygen
		if("autolathe") return /obj/machinery/autolathe
		if("armory_autolathe") return /obj/machinery/autolathe/armory
		if("electrical_locker") return /obj/structure/closet/secure_closet/engineering_electrical
		if("security_records") return /obj/machinery/computer/secure_data
		if("reinforced_table") return /obj/structure/table/reinforced
		if("chem_master") return /obj/machinery/chem_master
		if("reagent_grinder") return /obj/machinery/reagentgrinder
		if("sleeper") return /obj/machinery/sleeper
		if("iv_drip") return /obj/machinery/iv_drip
		if("medical_vendor") return /obj/machinery/vending/medical
		if("air_sensor") return /obj/machinery/air_sensor
		if("supply_console") return /obj/machinery/computer/supplycomp
		if("communications_console") return /obj/machinery/computer/communications
		if("disposal_unit") return /obj/machinery/disposal
		if("security_console", "flash") return /obj/machinery/computer/security
		if("weapon_rack", "secure_locker", "department_locker", "locker", "tool_rack", "supply_locker") return /obj/structure/closet/secure_closet/security
		if("chair", "waiting_bench", "work_chair", "operator_chair") return /obj/structure/bed/chair/office
		if("visitor_bench") return /obj/structure/bed/chair/comfy
		if("executive_chair") return /obj/structure/bed/chair/comfy/black
		if("engineering_console", "generator_control") return /obj/machinery/computer/power_monitor
		if("command_console", "holotable") return /obj/machinery/computer/communications
		if("filing_cabinet") return /obj/structure/filingcabinet/generated_station_compact
		if("manifest_board") return /obj/structure/noticeboard
		if("notice_board") return /obj/structure/noticeboard
		if("grill") return /obj/machinery/appliance/cooker/grill
		if("sink", "wash_station") return /obj/structure/sink
		if("fridge", "produce_bin") return /obj/machinery/smartfridge
		if("water_cooler") return /obj/structure/reagent_dispensers/water_cooler/full
		if("hydroponics_tray") return /obj/machinery/portable_atmospherics/hydroponics
		if("seed_extractor") return /obj/machinery/seed_extractor
		if("iv_stand") return /obj/machinery/iv_drip
		if("water_tank") return /obj/structure/closet/crate/internals
		if("internals_crate") return /obj/structure/closet/crate/internals
		if("freight_cart", "tool_cart") return /obj/structure/closet/crate/trashcart
		if("crate_rack") return /obj/structure/closet/crate/secure
		if("supply_crate") return /obj/structure/closet/crate
		if("pallet") return /obj/structure/closet/crate/plastic
		if("cargo_bin") return /obj/structure/closet/crate/bin
		if("cargo_console") return /obj/machinery/computer/supplycomp
		if("ai_core") return /obj/machinery/computer/aiupload
		if("server_rack") return /obj/machinery/telecomms/server
		if("server", "coolant_unit") return /obj/machinery/recharger
		if("tool_vendor") return /obj/machinery/vending/tool
		if("coffee_vendor") return /obj/machinery/vending/coffee
		if("snack_vendor") return /obj/machinery/vending/snack
		if("microwave") return /obj/machinery/microwave
		if("chem_dispenser") return /obj/machinery/chemical_dispenser
		if("plant") return /obj/structure/flora/pottedplant
		if("display_case") return /obj/structure/displaycase
		if("shelf") return /obj/structure/table/rack/shelf/steel
	return null

/// Instantiates semantic control points only after the authoritative structure exists.
/datum/generated_station_materializer/proc/place_planned_control_landmarks() as null
	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		var/datum/generated_station_module/control_module
		for(var/datum/generated_station_module/module in result.modules)
			if(module.department_node_id == node.id)
				control_module = module
		if(!control_module)
			continue
		var/turf/control_turf
		var/list/pad /*: list(num) */ = spec().workplace_anchors?["control-[node.id]"]
		if(pad)
			control_turf = world_turf(pad[1], pad[2])
		for(var/key in control_module.footprint)
			if(control_turf)
				break
			var/list/parts /*: list(text) */ = splittext(key, ",")
			control_turf = world_turf(text2num(parts[1]), text2num(parts[2]))
			if(control_turf)
				break
		if(control_turf)
			var/obj/effect/landmark/generated_station_department_core/core = new(control_turf)
			core.station_id = spec().id
			core.department_node_id = node.id
			core.module_role = control_module.role
			rel_add(result, nameof(result.control_landmarks), core)

/// Transit cannot overwrite a department reservation; department frontages are opened later as doors.
/datum/generated_station_materializer/proc/claim_transit_tile(local_x as num, local_y as num, floor_type /*: path */) as null
	var/datum/generated_station_tile_intent/current = tile_plan.tile(local_x, local_y)
	if(!current || current.structure_kind != GENERATED_STATION_TILE_EXTERIOR)
		return
	tile_plan.claim(local_x, local_y, "transit", "transit", GENERATED_STATION_TILE_FLOOR, floor_type, null)

/// Installs baseline fire detection and emergency supplies independently of room decoration.
/datum/generated_station_materializer/proc/place_emergency_equipment() as num
	for(var/module_id in result.module_areas)
		var/area/generated_station/A = result.module_areas?[module_id]
		var/turf/alarm_turf
		for(var/datum/generated_station_tile_intent/intent in result.tile_plan.utility_floors(null, module_id))
			if(intent.zone_id == module_id && (GENERATED_STATION_UTILITY_FIRE_ALARM in intent.utility_intents))
				alarm_turf = world_turf(intent.local_x, intent.local_y)
				break
		if(!alarm_turf)
			return FALSE
		generation_checkpoint("Installing fire detection", 55, TRUE)
		var/obj/machinery/firealarm/alarm = new(alarm_turf)
		var/datum/generated_station_tile_intent/alarm_intent = result.tile_plan.tile(alarm_turf.x - min_x + 1, alarm_turf.y - min_y + 1)
		var/wall_direction = alarm_intent?.utility_wall_directions[GENERATED_STATION_UTILITY_FIRE_ALARM]
		alarm.set_dir(turn(wall_direction, 180))
		alarm.offset_alarm()
		result.register_furnishing(alarm)
		var/turf/closet_turf = find_emergency_fixture_turf(A, list(alarm_turf))
		if(closet_turf)
			generation_checkpoint("Installing emergency closet", 55, TRUE)
			var/obj/structure/closet/firecloset/full/generated_station/fire_closet = new(closet_turf)
			var/static/list/emergency_supply_types /*: list(path) */ = list(
				/obj/item/clothing/suit/fire,
				/obj/item/clothing/mask/gas/clear,
				/obj/item/flashlight,
				/obj/item/tank/oxygen/red,
				/obj/item/extinguisher,
				/obj/item/clothing/head/hardhat/red,
				/obj/item/storage/toolbox/emergency,
			)
			// Closet contents are created by the budgeted late-initialization pass.
			// Instantiating this equipment inline can monopolize several game ticks.
			fire_closet.set_starts_with(emergency_supply_types.Copy())
			result.register_furnishing(fire_closet)
		generation_checkpoint("Installing emergency equipment", 55)
	return TRUE

/datum/generated_station_materializer/proc/find_emergency_fixture_turf(area/generated_station/A, list/excluded /*: list(/turf) */) as /turf/simulated/floor
	for(var/turf/simulated/floor/T in area_contents_of_type(A, /turf/simulated/floor))
		generation_checkpoint("Selecting emergency closet position", 55)
		if((excluded && (T in excluded)) || T.density || locate_within(T, /obj/machinery/door))
			continue
		var/datum/generated_station_tile_intent/intent = result.tile_plan?.tile(T.x - min_x + 1, T.y - min_y + 1)
		if(intent?.has_utility_fixture())
			continue
		var/blocked = FALSE
		for(var/atom/movable/occupant in contents_of(T))
			if(occupant.density || istype(occupant, /obj/machinery))
				blocked = TRUE
				break
		if(blocked || !generated_station_adjacent_wall_direction(T))
			continue
		for(var/direction in GLOB.cardinal)
			if(locate_in_list(get_step(T, direction), /obj/machinery/door))
				blocked = TRUE
				break
		if(!blocked && generated_station_area_removal_preserves_connectivity(T, A))
			return T
	return null

/// Emergency cabinets are placed after authored room solving. Prove that
/// occupying their selected floor cannot cut the room into sealed pockets.
/proc/generated_station_area_removal_preserves_connectivity(turf/blocked_turf, area/generated_station/A) as num
	var/list/available /*: list(/turf/simulated/floor) */ = list()
	for(var/turf/simulated/floor/T in area_contents_of_type(A, /turf/simulated/floor))
		if(T != blocked_turf && generated_station_architectural_passable(T))
			available |= T
	if(length(available) <= 1)
		return TRUE
	var/list/frontier /*: list(/turf|/turf/simulated/floor) */ = list(available[1])
	var/list/visited /*: list(/turf = num) */ = list()
	while(length(frontier))
		var/turf/current = frontier[1]
		frontier.Cut(1, 2)
		if(visited[current])
			continue
		visited[current] = TRUE
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(current, direction)
			if(neighbor != blocked_turf && (neighbor in available) && !visited[neighbor])
				frontier += neighbor
	return length(visited) == length(available)

/proc/generated_station_area_is_connected(area/generated_station/A) as num
	var/list/available /*: list(/turf/simulated/floor) */ = list()
	for(var/turf/simulated/floor/T in area_contents_of_type(A, /turf/simulated/floor))
		if(generated_station_architectural_passable(T))
			available |= T
	if(length(available) <= 1)
		return TRUE
	var/list/frontier /*: list(/turf|/turf/simulated/floor) */ = list(available[1])
	var/list/visited /*: list(/turf = num) */ = list()
	while(length(frontier))
		var/turf/current = frontier[1]
		frontier.Cut(1, 2)
		if(visited[current])
			continue
		visited[current] = TRUE
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(current, direction)
			if((neighbor in available) && !visited[neighbor])
				frontier += neighbor
	return length(visited) == length(available)

/// A room can be internally connected yet sealed away from its doorway. This
/// checks both the internal component and a clear connection to a physical
/// planned door on its boundary.
/proc/generated_station_room_area_is_accessible(area/generated_station/A) as num
	if(!generated_station_area_is_connected(A))
		return FALSE
	for(var/turf/simulated/floor/T in area_contents_of_type(A, /turf/simulated/floor))
		if(!generated_station_architectural_passable(T))
			continue
		if(locate_within(T, /obj/machinery/door))
			return TRUE
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(T, direction)
			if(generated_station_architectural_passable(neighbor) && locate_on(neighbor, /obj/machinery/door))
				return TRUE
	return FALSE

/proc/generated_station_adjacent_wall_direction(turf/T) as num
	for(var/direction in GLOB.cardinal)
		if(istype(get_step(T, direction), /turf/simulated/wall))
			return direction
	return null

/datum/generated_station_materializer/proc/department_for_node(datum/generated_station_layout_node/node) as /datum/generated_station_department_instance
	for(var/datum/generated_station_department_instance/department in spec().departments)
		if(department.id == node.department_instance_id)
			return department
	return null

/datum/generated_station_materializer/proc/make_department_area(department_id as text) as /area
	var/area_type = /area/generated_station
	switch(department_id)
		if("command")
			area_type = /area/generated_station/command
		if("ai")
			area_type = /area/generated_station/ai
		if("security")
			area_type = /area/generated_station/security
		if("medical")
			area_type = /area/generated_station/medical
		if("engineering")
			area_type = /area/generated_station/engineering
		if("logistics")
			area_type = /area/generated_station/logistics
		if("docking")
			area_type = /area/generated_station/docking
	return generated_station_create_area(area_type)

/datum/generated_station_materializer/proc/fill_exterior() as null
	var/area/space/space_area = generated_station_space_area()
	for(var/x in 1 to spec().grid_width)
		for(var/y in 1 to spec().grid_height)
			var/turf/T = world_turf(x, y)
			if(T)
				for(var/atom/movable/occupant in turf_contents_of_type(T, /atom/movable))
					if(!ismob(occupant))
						spent(occupant)
				T.ChangeTurf(/turf/space, tell_universe = FALSE)
				ChangeArea(T, space_area)
		CHECK_TICK

/datum/generated_station_materializer/proc/node_at(local_x as num, local_y as num) as /datum/generated_station_layout_node
	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		if(local_x >= node.x && local_x < node.x + node.width && local_y >= node.y && local_y < node.y + node.height)
			return node
	return null

/datum/generated_station_materializer/proc/carve_corridor_tile(local_x as num, local_y as num) as null
	if(local_x < 1 || local_y < 1 || local_x > spec().grid_width || local_y > spec().grid_height)
		return
	var/datum/generated_station_layout_node/node = node_at(local_x, local_y)
	if(node)
		return
	var/turf/T = world_turf(local_x, local_y)
	if(!T)
		return
	if(istype(T, /turf/space))
		T.ChangeTurf(/turf/simulated/floor/tiled, tell_universe = FALSE)
		ChangeArea(T, transit_area())
		result.corridor_count++

/// Applies the generated station's department access policy to an entrance.
/datum/generated_station_materializer/proc/configure_department_airlock(obj/machinery/door/airlock/airlock, datum/generated_station_department_instance/department) as null
	configure_airlock_access(airlock, department?.definition()?.id)

/// Applies one department definition's access policy to an airlock.
/datum/generated_station_materializer/proc/configure_airlock_access(obj/machinery/door/airlock/airlock, department_id as text) as null
	if(spec().security_tier > 1)
		switch(department_id)
			if("command", "ai")
				airlock.set_req_access(list(ACCESS_HEADS))
			if("security")
				airlock.set_req_access(list(ACCESS_SECURITY))
			if("medical")
				airlock.set_req_access(list(ACCESS_MEDICAL))
			if("engineering")
				airlock.set_req_access(list(ACCESS_ENGINE))
			if("logistics")
				airlock.set_req_access(list(ACCESS_CARGO))

/// Turns unavoidable short route termini into deliberate rest alcoves.
/datum/generated_station_materializer/proc/furnish_transit_alcoves() as null
	var/list/transit_floors /*: list(/turf/simulated/floor = num) */ = list()
	for(var/turf/simulated/floor/T in transit_area())
		transit_floors[T] = TRUE
	for(var/turf/simulated/floor/T as anything in transit_floors)
		var/list/neighbors /*: list(/turf) */ = list()
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(T, direction)
			if(transit_floors[neighbor])
				neighbors += neighbor
		if(length(neighbors) != 1)
			continue
		var/branch_length = generated_station_dead_end_branch_length(T, transit_floors, 5)
		if(branch_length < 3 || branch_length > 4)
			continue
		var/near_entrance = FALSE
		for(var/obj/machinery/door/door in exterior_range(2, T))
			if(!istype(get_area(door), /area/generated_station/transit))
				near_entrance = TRUE
				break
		if(near_entrance || locate_within(T, /obj/structure/bed/chair))
			continue
		var/obj/structure/bed/chair/seat = new(T)
		seat.set_dir(get_dir(T, neighbors[1]))
		result.register_furnishing(seat)

/// Resolves a world turf to its planned tile intent, or null when the turf is
/// missing or lies outside the planned grid.
/datum/generated_station_materializer/proc/exterior_airlock_intent(turf/T) as /datum/generated_station_tile_intent
	if(!T || !result?.tile_plan)
		return null
	return result.tile_plan.tile(T.x - result.origin_x + 1, T.y - result.origin_y + 1)

/// Adds a sealed two-door EVA vestibule instead of placing a naked maintenance hatch in the hull.
/datum/generated_station_materializer/proc/place_exterior_airlocks() as null
	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		var/turf/hull_turf
		var/outward
		for(var/x in node.x to node.x + node.width - 1)
			for(var/y in node.y to node.y + node.height - 1)
				var/candidate_outward
				if(x == node.x && y > node.y + 1 && y < node.y + node.height - 2)
					candidate_outward = WEST
				else if(x == node.x + node.width - 1 && y > node.y + 1 && y < node.y + node.height - 2)
					candidate_outward = EAST
				else if(y == node.y && x > node.x + 1 && x < node.x + node.width - 2)
					candidate_outward = SOUTH
				else if(y == node.y + node.height - 1 && x > node.x + 1 && x < node.x + node.width - 2)
					candidate_outward = NORTH
				else
					continue
				var/turf/candidate = world_turf(x, y)
				var/turf/chamber_candidate = get_step(candidate, candidate_outward)
				var/turf/outer_candidate = get_step(chamber_candidate, candidate_outward)
				var/turf/vacuum_candidate = get_step(outer_candidate, candidate_outward)
				var/turf/interior_candidate = get_step(candidate, turn(candidate_outward, 180))
				if(generated_station_architectural_passable(interior_candidate) && istype(chamber_candidate, /turf/space) && istype(outer_candidate, /turf/space) && istype(vacuum_candidate, /turf/space))
					hull_turf = candidate
					outward = candidate_outward
					break
			if(hull_turf)
				break
		if(!hull_turf)
			continue
		var/area/generated_station/A = result.department_areas?[node.id]
		if(!A)
			continue
		var/turf/chamber = get_step(hull_turf, outward)
		var/turf/outer = get_step(chamber, outward)
		if(!chamber || !outer)
			continue
		var/datum/generated_station_tile_intent/hull_intent = exterior_airlock_intent(hull_turf)
		var/datum/generated_station_tile_intent/chamber_intent = exterior_airlock_intent(chamber)
		var/datum/generated_station_tile_intent/outer_intent = exterior_airlock_intent(outer)
		// Every tile the vestibule touches must lie inside the planned grid: at
		// the grid edge tile() returns null and the old code crashed on it.
		if(!hull_intent || !chamber_intent || !outer_intent)
			continue
		// The exterior seal was validated against the plan before this pass. The
		// vestibule may only consume tiles the plan left as exterior; converting a
		// planned floor (a neighbouring corridor or room) into hull would breach
		// that seal or wall a walkway, so re-validate before mutating anything.
		var/list/side_turfs /*: list(/turf) */ = list()
		var/list/side_intents /*: list(/datum/generated_station_tile_intent) */ = list()
		var/sides_valid = TRUE
		for(var/side in list(turn(outward, 90), turn(outward, -90)))
			for(var/turf/side_turf in list(get_step(chamber, side), get_step(outer, side)))
				var/datum/generated_station_tile_intent/side_intent = exterior_airlock_intent(side_turf)
				if(!side_intent || side_intent.structure_kind == GENERATED_STATION_TILE_FLOOR || side_intent.door_type)
					sides_valid = FALSE
					break
				side_turfs += side_turf
				side_intents += side_intent
			if(!sides_valid)
				break
		if(!sides_valid || length(side_turfs) != 4)
			continue
		if(chamber_intent.structure_kind == GENERATED_STATION_TILE_FLOOR || outer_intent.structure_kind == GENERATED_STATION_TILE_FLOOR)
			continue
		for(var/datum/generated_station_tile_intent/floor_intent in list(hull_intent, chamber_intent, outer_intent))
			floor_intent.owner_id = node.id
			floor_intent.zone_id = node.id
			floor_intent.structure_kind = GENERATED_STATION_TILE_FLOOR
			floor_intent.floor_type = /turf/simulated/floor/tiled/steel_ridged
		hull_intent.door_type = /obj/machinery/door/airlock/maintenance
		hull_intent.door_direction = (outward in list(EAST, WEST)) ? EAST : NORTH
		outer_intent.door_type = /obj/machinery/door/airlock/generated_station_exterior
		outer_intent.door_direction = (outward in list(EAST, WEST)) ? EAST : NORTH
		hull_turf.ChangeTurf(/turf/simulated/floor/tiled/steel_ridged, tell_universe = FALSE)
		chamber.ChangeTurf(/turf/simulated/floor/tiled/steel_ridged, tell_universe = FALSE)
		outer.ChangeTurf(/turf/simulated/floor/tiled/steel_ridged, tell_universe = FALSE)
		ChangeArea(hull_turf, A)
		ChangeArea(chamber, A)
		ChangeArea(outer, A)
		for(var/index in 1 to length(side_turfs))
			var/turf/side_turf = side_turfs[index]
			var/datum/generated_station_tile_intent/side_intent = side_intents[index]
			side_intent.owner_id = "station-structure"
			side_intent.zone_id = "station-structure"
			side_intent.structure_kind = GENERATED_STATION_TILE_HULL
			side_turf.ChangeTurf(spec().architecture_style == "fortified" ? /turf/simulated/wall/r_wall : /turf/simulated/wall, tell_universe = FALSE)
			ChangeArea(side_turf, A)
		var/obj/machinery/door/airlock/maintenance/inner = new(hull_turf)
		inner.set_dir((outward in list(EAST, WEST)) ? EAST : NORTH)
		inner.set_req_access(list(ACCESS_MAINT_TUNNELS))
		var/obj/machinery/door/airlock/generated_station_exterior/exterior = new(outer)
		exterior.set_dir((outward in list(EAST, WEST)) ? EAST : NORTH)
		exterior.set_req_access(list(ACCESS_MAINT_TUNNELS))
		rel_add(result, nameof(result.doors), inner)
		rel_add(result, nameof(result.doors), exterior)
		result.door_count += 2

/datum/generated_station_materializer/proc/place_entry() as null
	var/datum/generated_station_layout_node/docking
	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		var/datum/generated_station_department_instance/department = department_for_node(node)
		if(department?.definition()?.id == "docking")
			docking = node
			break
	if(!docking)
		return
	var/turf/T
	for(var/datum/generated_station_module/module in result.modules)
		if(module.department_node_id != docking.id || module.role != "berth")
			continue
		var/turf/candidate = world_turf(round((module.x1 + module.x2) / 2), round((module.y1 + module.y2) / 2))
		if(istype(candidate, /turf/simulated/floor) && !candidate.density)
			T = candidate
			break
	if(!T)
		var/area/generated_station/docking/docking_area = result.department_areas?[docking.id]
		for(var/turf/simulated/floor/candidate in area_contents_of_type(docking_area, /turf/simulated/floor))
			if(!candidate.density && !(locate_on(candidate, /obj/machinery/door)))
				T = candidate
				break
	if(T)
		rel_set(result, nameof(result.entry), new /obj/effect/landmark/generated_station_entry(T))
		result.entry().station_id = spec().id
		result.register_furnishing(new /obj/item/card/id/generated_station_master(T))

/// Accessor for the spec var.
/datum/generated_station_materializer/proc/spec() as /datum/generated_station_spec
	return spec

/// Accessor for the maintenance_area var.
/datum/generated_station_materializer/proc/maintenance_area() as /area/generated_station/maintenance
	return maintenance_area

/// Accessor for the maintenance_area var.
/datum/generated_station_materialization/proc/maintenance_area() as /area/generated_station/maintenance
	return maintenance_area

/// Accessor for the entry var.
/datum/generated_station_materialization/proc/entry() as /obj/effect/landmark/generated_station_entry
	return entry

/// Accessor for the transit_area var.
/datum/generated_station_materialization/proc/transit_area() as /area/generated_station/transit
	return transit_area

/// Accessor for the transit_area var.
/datum/generated_station_materializer/proc/transit_area() as /area/generated_station/transit
	return transit_area

/// The suite owns its shell. Deriving another hull would enclose the EVA trusses.
/datum/generated_station_materializer/proc/claim_workplace(cursor as num) as num
	var/list/cells /*: list(text = list(json)) */ = spec().workplace_cells
	for(var/i in (cursor || 1) to length(cells))
		var/key = cells[i]
		var/list/cell /*: list(json) */ = cells[key]
		var/list/xy /*: list(text) */ = splittext(key, ",")
		var/x = text2num(xy[1])
		var/y = text2num(xy[2])
		if(x < 1 || y < 1 || x > tile_plan.grid_width || y > tile_plan.grid_height)
			LAZYADD(tile_plan.errors, "Out of bounds workplace at [key].")
			continue
		rel_add(tile_plan, nameof(tile_plan.tiles), new /datum/generated_station_tile_intent(x, y), key)
		var/owner_id = text_or_null(cell[4])
		switch(cell[2])
			if("wall", "glass")
				tile_plan.claim(x, y, "station-structure", "structure", GENERATED_STATION_TILE_HULL, null, null)
			if("grate")
				// Retain the exterior intent so the lattice is installed.
				owner_id = null
			else
				tile_plan.claim(x, y, owner_id, "[owner_id]-service", GENERATED_STATION_TILE_FLOOR, generated_workplace_floor(cell[2]), null)
				if(cell[3] == "Maintenance" && !cell[5])
					LAZYADD(maintenance_spots, key)
				// The emitted mask has no implicit pressurised cells. Every floor
				// edge must meet a neighbor or be sealed by an exterior airlock.
				var/door_path = /obj/machinery/door/airlock
				for(var/direction in GLOB.cardinal)
					var/dx = (direction == EAST) - (direction == WEST)
					var/dy = (direction == NORTH) - (direction == SOUTH)
					var/list/neighbor /*: list(json) */ = cells["[x + dx],[y + dy]"]
					if(!neighbor || neighbor[2] == "grate")
						if(!cell[5])
							LAZYADD(tile_plan.errors, "Exterior vacuum reaches floor at [key].")
						door_path = /obj/machinery/door/airlock/generated_station_exterior
						break
				if(cell[5])
					if(spec().workplace_anchors["inner"])
						for(var/leaf in list("outer", "inner"))
							var/list/pad /*: list(num) */ = spec().workplace_anchors[leaf]
							if(pad[1] == x && pad[2] == y)
								door_path = /obj/machinery/door/airlock/expedition_collar
					tile_plan.claim_door(x, y, owner_id, door_path, num_or_null(cell[5]), null)
		if(i < length(cells) && generation_checkpoint("Placing workplace masks", 28))
			return i + 1
	return null

/proc/workplace_supply_type(id as text) /*returns: path*/
	switch(id)
		if("wrench") return /obj/item/tool/wrench
		if("cutters") return /obj/item/tool/wirecutters
		if("driver") return /obj/item/tool/screwdriver
		if("pry") return /obj/item/tool/crowbar
		if("welder") return /obj/item/weldingtool
		if("helmet") return /obj/item/clothing/head/hardhat
		if("steel") return /obj/item/stack/material/steel
		if("tester") return /obj/item/multitool
		if("lamp") return /obj/item/flashlight
		if("scanner") return /obj/item/t_scanner
		if("analyzer") return /obj/item/healthanalyzer
		if("scalpel") return /obj/item/surgical/scalpel
		if("ointment") return /obj/item/stack/medical/ointment
		if("gauze") return /obj/item/stack/medical/bruise_pack
		if("beaker") return /obj/item/reagent_containers/glass/beaker
		if("cup") return /obj/item/reagent_containers/food/drinks/coffee
		if("donut") return /obj/item/reagent_containers/food/snacks/donut
		if("sandwich") return /obj/item/reagent_containers/food/snacks/sandwich
		if("cookie") return /obj/item/reagent_containers/food/snacks/cookie
		if("pen") return /obj/item/pen
		if("paper") return /obj/item/paper
		if("gas_meter") return /obj/item/analyzer
		if("binoculars") return /obj/item/binoculars
		if("book") return /obj/item/book
		if("camera") return /obj/item/camera
		if("cell") return /obj/item/cell/high
		if("material") return /obj/item/clothing/glasses/material
		if("meson") return /obj/item/clothing/glasses/meson
		if("sunglasses") return /obj/item/clothing/glasses/sunglasses
		if("welding") return /obj/item/clothing/glasses/welding
		if("flare") return /obj/item/flashlight/flare
		if("glowstick") return /obj/item/flashlight/glowstick
		if("lantern") return /obj/item/flashlight/lantern
		if("maglight") return /obj/item/flashlight/maglight
		if("penlight") return /obj/item/flashlight/pen
		if("gps") return /obj/item/gps
		if("hand_labeler") return /obj/item/hand_labeler
		if("megaphone") return /obj/item/megaphone
		if("fountain") return /obj/item/pen/fountain
		if("multi") return /obj/item/pen/multi
		if("pickaxe") return /obj/item/pickaxe
		if("radio") return /obj/item/radio
		if("aid") return /obj/item/storage/firstaid/regular
		if("hydro") return /obj/item/storage/toolbox/hydro
		if("lunchbox") return /obj/item/storage/toolbox/lunchbox
		if("bonegel") return /obj/item/surgical/bonegel
		if("cautery") return /obj/item/surgical/cautery
		if("hemostat") return /obj/item/surgical/hemostat
		if("retractor") return /obj/item/surgical/retractor
		if("roll") return /obj/item/tape
		if("eight_ball") return /obj/item/toy/eight_ball
		if("chess") return /obj/item/toy/chess/knight_white
		if("gnome") return /obj/item/toy/gnome
		if("snowglobe") return /obj/item/toy/snowglobe/snowvillage
		if("partypopper") return /obj/item/toy/partypopper
		if("baseball") return /obj/item/toy/baseball
		if("bouquet") return /obj/item/toy/bouquet
		if("brick") return /obj/item/salvage/ruin/brick
		if("carp") return /obj/item/salvage/ruin/carp
		if("coin") return /obj/item/aliencoin/basic
		if("candy") return /obj/item/reagent_containers/food/snacks/candy
		if("cheeseburger") return /obj/item/reagent_containers/food/snacks/cheeseburger
		if("chips") return /obj/item/reagent_containers/food/snacks/chips
		if("chocolatebar") return /obj/item/reagent_containers/food/snacks/chocolatebar
		if("cracker") return /obj/item/reagent_containers/food/snacks/cracker
		if("fries") return /obj/item/reagent_containers/food/snacks/fries
		if("muffin") return /obj/item/reagent_containers/food/snacks/muffin
		if("popcorn") return /obj/item/reagent_containers/food/snacks/popcorn
		if("insulated") return /obj/item/clothing/gloves/yellow
		if("mask") return /obj/item/clothing/mask/breath
		if("gasmask") return /obj/item/clothing/mask/gas
		if("magboots") return /obj/item/clothing/shoes/magboots
		if("extinguisher") return /obj/item/extinguisher
		if("survival") return /obj/item/storage/box/survival
		if("oxygen") return /obj/item/tank/oxygen
		if("industrial_welder") return /obj/item/weldingtool/largetank
		if("torch") return /obj/item/weldingtool/mini
		if("diagnostic") return /obj/item/storage/firstaid/diagnostic
		if("burnkit") return /obj/item/storage/firstaid/fire
		if("clotting") return /obj/item/storage/firstaid/clotting
		if("oxygenkit") return /obj/item/storage/firstaid/o2
		if("toxkit") return /obj/item/storage/firstaid/toxin
		if("bonekit") return /obj/item/storage/firstaid/bonemed
		if("antitoxin") return /obj/item/reagent_containers/glass/bottle/antitoxin
		if("bicaridine") return /obj/item/reagent_containers/glass/bottle/bicaridine
		if("supercell") return /obj/item/cell/super
		if("electrical") return /obj/item/storage/toolbox/electrical
		if("mechanical") return /obj/item/storage/toolbox/mechanical
		if("bonesetter") return /obj/item/surgical/bonesetter
		if("surgicaldrill") return /obj/item/surgical/surgicaldrill
		if("circular_saw") return /obj/item/surgical/circular_saw
		if("weldpack") return /obj/item/weldpack
		if("slimelight") return /obj/item/flashlight/slime
		if("propellant") return /obj/item/tank/phoron/pressurized
		if("jetpack") return /obj/item/tank/jetpack/oxygen
		if("hypercell") return /obj/item/cell/hyper
		if("rescue") return /obj/item/storage/firstaid/adv
		if("defib") return /obj/item/defib_kit
		if("laser") return /obj/item/gun/energy/laser/old
		if("diamond") return /obj/item/stack/material/diamond
		if("platinum") return /obj/item/stack/material/platinum
		if("steak") return /obj/item/reagent_containers/food/snacks/meatsteak
		if("pie") return /obj/item/reagent_containers/food/snacks/meatpie
		if("soup") return /obj/item/reagent_containers/food/snacks/mushroomsoup
		if("longhaul") return /obj/item/weldingtool/largetank/longhaul
		if("helmboard") return /obj/item/circuitboard/shuttle_console/explore
		if("rolling_pin") return /obj/item/material/kitchen/rollingpin
		if("spoon") return /obj/item/material/kitchen/utensil/spoon
		if("tray") return /obj/item/tray
		if("peridaxon") return /obj/item/reagent_containers/glass/bottle/peridaxon
		if("rezadone") return /obj/item/reagent_containers/glass/bottle/rezadone
		if("alkysine") return /obj/item/reagent_containers/glass/bottle/alkysine
		if("hyronalin") return /obj/item/reagent_containers/glass/bottle/hyronalin
		if("dexplus") return /obj/item/reagent_containers/glass/beaker/vial/dexalinplus
		if("cryoxadone") return /obj/item/reagent_containers/glass/beaker/cryoxadone
		if("taser") return /obj/item/gun/energy/taser
		if("ion") return /obj/item/gun/energy/ionrifle
		if("xray") return /obj/item/gun/energy/xray
		if("lasercannon") return /obj/item/gun/energy/lasercannon
		if("riotshield") return /obj/item/shield/riot
		if("vest") return /obj/item/clothing/suit/armor/vest
		if("combathelmet") return /obj/item/clothing/head/helmet
		if("baton") return /obj/item/melee/baton
		if("cuffs") return /obj/item/handcuffs
		if("sec_hud") return /obj/item/clothing/glasses/hud/security
		if("flashkit") return /obj/item/flash
		if("stuns") return /obj/item/storage/box/flashbangs
		if("ore_gold") return /obj/item/stack/material/gold
		if("ore_silver") return /obj/item/stack/material/silver
		if("ore_osmium") return /obj/item/stack/material/osmium
		if("ore_titanium") return /obj/item/stack/material/titanium
		if("ore_plastitanium") return /obj/item/stack/material/plastitanium
		if("ore_uranium") return /obj/item/stack/material/uranium
		if("ore_phoron") return /obj/item/stack/material/phoron
		if("plasteel") return /obj/item/stack/material/plasteel
		if("durasteel") return /obj/item/stack/material/durasteel
		if("graphite") return /obj/item/stack/material/graphite
		if("lead") return /obj/item/stack/material/lead
		if("copper") return /obj/item/stack/material/copper
		if("glass_reinforced") return /obj/item/stack/material/glass/reinforced
		if("titanium_glass") return /obj/item/stack/material/glass/titanium
		if("crystal") return /obj/item/bluespace_crystal
		if("parts_tool") return /obj/item/storage/part_replacer
		if("bluespace_tool") return /obj/item/storage/part_replacer/adv/bluespace
		if("laser_part") return /obj/item/stock_parts/micro_laser
		if("capacitor") return /obj/item/stock_parts/capacitor
		if("scanner_part") return /obj/item/stock_parts/scanning_module
		if("manipulator") return /obj/item/stock_parts/manipulator
		if("bluespace_beaker") return /obj/item/reagent_containers/glass/beaker/bluespace
		if("pillow") return /obj/item/bedsheet/pillow/teal
		if("blanket") return /obj/item/bedsheet
		if("slippers") return /obj/item/clothing/shoes/slippers
		if("towel") return /obj/item/towel
		if("soap") return /obj/item/soap/deluxe
		if("omelette") return /obj/item/reagent_containers/food/snacks/omelette
		if("waffles") return /obj/item/reagent_containers/food/snacks/waffles
		if("tape") return /obj/item/taperecorder
	return null

/datum/generated_station_materializer/proc/furnish_workplace(cursor as num) as num
	var/list/items /*: list(list(json)) */ = spec().workplace_fixtures
	for(var/i in (cursor || 1) to length(items))
		var/list/row /*: list(json) */ = items[i]
		if(!fixture_stock)
			rel_set(src, nameof(fixture_stock), new /datum/closet_fill)
		var/turf/target = world_turf(row[1], row[2])
		if(!supply_index)
			var/atom_type = generated_station_rust_fixture_type(row[3])
			// A cold machine constructor can use nearly a tick by itself.
			// Never append it to a slice that has already loaded other stock.
			if(ispath(atom_type, /obj/machinery))
				if(i != (cursor || 1) && generation_checkpoint("Starting machinery", 50, TRUE))
					return i
				// The first instance of a console decodes the entire set of
				// declared actions. Let that work finish before construction.
				if(!type_table_cache()?[atom_type] && table_of_type(atom_type) && generation_checkpoint("Loading machinery declarations", 50, TRUE))
					return i
			var/start_us = rustg_time_microseconds(active_job.timer_id)
			var/atom/movable/fixture
			if(ispath(atom_type, /obj/structure/closet))
				var/obj/structure/closet/rack = make(atom_type, at = target, stage_contents = TRUE)
				fixture_stock.queue_closet(rack)
				fixture = rack
			else
				fixture = new atom_type(target)
			fixture.set_dir(row[4])
			result.register_furnishing(fixture)
			if(istype(target, /turf/simulated/floor))
				if(row[3] in list("filing_cabinet", "water_cooler", "sink", "coffee_vendor", "snack_vendor", "microwave"))
					floor_decal_paint(target, /obj/effect/floor_decal/industrial/outline, SOUTH, "#789a95")
				else if(row[3] in list("sales_case", "stockroom", "shelf", "equipment_recharger", "engineering_vendor", "medical_locker", "fridge", "power_monitor", "cargo_console", "workbench"))
					floor_decal_paint(target, /obj/effect/floor_decal/industrial/outline, SOUTH, "#97b7bf")
				else if(row[3] in list("pallet", "supply_crate", "freight_cart"))
					floor_decal_paint(target, /obj/effect/floor_decal/industrial/loading, SOUTH, "#c4a340")
				else if(row[3] in list("sleeper", "operating_table", "anesthetic", "iv_stand"))
					floor_decal_paint(target, /obj/effect/floor_decal/industrial/outline, SOUTH, "#51b6c6")
				else if(row[3] in list("autolathe", "air_canister", "chem_dispenser", "server_rack"))
					floor_decal_paint(target, /obj/effect/floor_decal/industrial/warning, row[4], "#f5d462")
			supply_index = 1
			var/us = rustg_time_microseconds(active_job.timer_id) - start_us
			if(us >= 5000)
				log_world("WORKPLACE_COST: [row[3]] [i] fixture=[us] us")
			if(generation_checkpoint("Installing workplaces", 50))
				return i
		while(length(fixture_stock.waiting))
			fixture_stock.fill_step(null)
			if(generation_checkpoint("Stocking lockers", 50))
				return i
		if(length(row) >= 5)
			var/list/supplies /*: list(text) */ = row[5]
			while(supply_index <= length(supplies))
				var/id = supplies[supply_index]
				var/start_us = rustg_time_microseconds(active_job.timer_id)
				var/obj/item/supply = fixture_stock.product_step(target, workplace_supply_type(id))
				if(supply)
					if(length(supplies) > 1)
						supply.set_pixel_x(supply_index == 1 ? -6 : 6)
						supply.set_pixel_y(supply_index == 1 ? -3 : 3)
					result.register_furnishing(supply)
					supply_index++
				var/us = rustg_time_microseconds(active_job.timer_id) - start_us
				if(us >= 5000)
					log_world("WORKPLACE_COST: [row[3]] [i] [id]=[us] us")
				if(generation_checkpoint("Stocking work surfaces", 50))
					return i
		supply_index = 0
	var/static/list/finds = list("yard" = list("ore_osmium", "helmboard", "hypercell"), "clinic" = list("peridaxon", "rezadone", "alkysine"), "listening" = list("sec_hud", "hypercell", "binoculars"))
	var/list/pool = finds[spec().workplace_history["purpose"]]
	while(length(maintenance_spots) && length(pool))
		var/key = pick(maintenance_spots)
		LAZYREMOVE(maintenance_spots, key)
		var/datum/generated_station_tile_intent/spot = result.tile_plan.tiles[key]
		var/turf/drop = world_turf(spot.local_x, spot.local_y)
		if(!expedition_is_walkable(drop) || locate_in_list(drop, /obj/structure) || locate_in_list(drop, /obj/machinery))
			continue
		var/loot_path = workplace_supply_type(pick(pool))
		result.register_furnishing(new loot_path(drop))
		break
	return null

/// Leave physical evidence and equipment for either route, including the exposed return.
/datum/generated_station_materializer/proc/workplace_handover(turf/landing, choice as text) as text|null
	var/list/history /*: list(text = json) */ = spec().workplace_history
	var/list/goal /*: list(num) */ = spec().workplace_anchors["objective"]
	var/turf/target = world_turf(goal[1], goal[2])
	var/list/via /*: list(num) */ = spec().workplace_anchors["via"]
	var/list/waypoint /*: list(json) */ = spec().workplace_cells["[via[1]],[via[2]]"]
	var/list/destination /*: list(json) */ = spec().workplace_cells["[goal[1]],[goal[2]]"]
	// Separate manifests for each stop. The shift note names the actual find.
	var/static/list/manifests = list(
		"yard" = list(list("welding", "welder", "pickaxe"), list("meson", "material", "cell"), list("maglight", "gps", "tester")),
		"clinic" = list(list("aid", "analyzer", "penlight"), list("bonegel", "retractor", "hemostat"), list("cautery", "scalpel", "hydro")),
		"listening" = list(list("tape", "radio", "megaphone"), list("camera", "binoculars", "gps"), list("cell", "scanner", "tester")))
	var/list/manifest = manifests[history["purpose"]]
	var/deck = history["deck"] || 1
	if(choice == "start")
		var/list/options = manifest[history["decks"] > 1 ? deck : rand(1, 3)]
		choice = pick(options)
		if(!fixture_stock)
			rel_set(src, nameof(fixture_stock), new /datum/closet_fill)
	var/obj/item/prize = fixture_stock.product_step(target, workplace_supply_type(choice))
	if(!prize)
		return choice
	result.register_furnishing(prize)
	if(spec().workplace_anchors["inner"])
		var/turf/cache = world_turf(via[1], via[2])
		result.register_furnishing(new /obj/item/card/id/generated_station_master(cache))
		var/list/bench /*: list(num) */ = spec().workplace_anchors["inspection"]
		var/turf/scene = world_turf(bench[1], bench[2])
		var/obj/item/tool/wrench/tool = new(scene)
		tool.name = "worn wrench marked with shift [deck]"
		result.register_furnishing(tool)
		var/record = "The shutter jammed on test. Left my badge in the cable chase while crawling back."
		switch(history["situation"])
			if("outage")
				record = "Lost the feed during diagnostics. The freight team has a spare cell. My badge is in the cable chase."
				result.register_furnishing(new /obj/item/tool/wirecutters(scene))
			if("takeover", "lockdown")
				record = "They sealed the gate behind us. Take the freight hatch and look for my badge in the chase."
				result.register_furnishing(new /obj/item/stack/medical/bruise_pack(scene))
			if("abandoned")
				record = "Last boat leaves before dawn. I left the prototype behind. Badge is in the cable chase."
				result.register_furnishing(new /obj/item/cell/high(scene))
		result.register_furnishing(new /obj/item/paper(scene, record, "unfinished maintenance ticket"))
		floor_decal_paint(scene, /obj/effect/floor_decal/industrial/warning, SOUTH, "#b75b37")
		if(tool.max_integrity && atom_rules_of(tool).uses_integrity)
			tool.update_integrity(tool.max_integrity * 0.55)
	var/directive = "Recover the last shift's [prize.name]."
	if(history["decks"] > 1)
		directive = "Deck [deck] of [history["decks"]]. Use the freight elevator to move loads or the escape ladder for a second route. [directive]"
	if(history["incident"] == "welded")
		result.register_furnishing(new /obj/item/weldingtool(landing))
	else
		result.register_furnishing(new /obj/item/multitool(landing))
		result.register_furnishing(new /obj/item/tool/screwdriver(landing))
	var/instructions = "[history["situation"] ? "Shift status — [history["situation"]]. " : ""][directive] Check [destination[3]]. The main gate is [history["incident"]] shut. Go around through [waypoint[3]] if you need to."
	if(history["site"] == "orders" || history["site"] == "tow")
		instructions += " Suit up before crossing the outside span."
		result.register_furnishing(new /obj/item/clothing/suit/space/emergency(landing))
		result.register_furnishing(new /obj/item/clothing/head/helmet/space/emergency(landing))
	result.register_furnishing(new /obj/item/paper(landing, instructions, "[spec().name] shift handover"))
	return null

/// The opposite leaf must finish closing before the valve can transfer air.
/// Re-resolve the ship face each step so a departing ship cannot be pumped
/// from its former position. A forced opening remains an EVA override.
/obj/machinery/door/airlock/expedition_collar
	name = "boarding collar"
	desc = "An interlocked boarding tunnel. Cycle one door at a time. A forced opening bypasses pressure protection."
	var/cycling = FALSE as num

/obj/machinery/door/airlock/expedition_collar/open(forced = 0 as num)
	if(forced)
		cycling = FALSE
		return ..()
	if(cycling || !can_open())
		return FALSE
	cycling = TRUE
	return cycle_leaf(12)

/obj/machinery/door/airlock/expedition_collar/proc/cycle_leaf(remaining as num) as num
	if(!cycling)
		return FALSE
	cycling = FALSE
	var/datum/expedition_site/port = SSexpedition.site_on_level(z)
	var/turf/inner = port?.port_pad("inner")
	var/turf/outer = port?.port_pad("outer")
	if(!inner || !outer || !can_open() || !remaining)
		return FALSE
	var/exiting = get_turf(src) == outer
	var/obj/machinery/door/airlock/peer = locate_in_list(exiting ? inner : outer, /obj/machinery/door/airlock/expedition_collar)
	if(!peer)
		return FALSE
	if(!peer.operating && peer.density)
		var/normal = get_dir(inner, outer)
		var/turf/far = exiting ? flight_ghost_step(tile = outer, direction = normal) : get_step(inner, turn(normal, 180))
		if(!far || istype(far, /turf/space) || far.density)
			visible_message(span_warning("The collar reports an unsealed berth. Use the manual override for EVA."))
			return FALSE
		var/turf/near = get_step(get_turf(src), exiting ? turn(normal, 180) : normal)
		var/datum/gas_mixture/chamber = near?.return_air()
		var/datum/gas_mixture/destination = far.return_air()
		if(!chamber || !destination)
			return FALSE
		var/a = chamber.return_pressure()
		var/b = destination.return_pressure()
		if(abs(a - b) <= 5)
			return open(TRUE)
		if(a > b)
			gas_release(chamber, far, (a + b) / 2)
		else
			gas_release(destination, near, (a + b) / 2)
	else if(!peer.operating)
		peer.close()
	cycling = TRUE
	after(src, 0.5 SECONDS, PROC_REF(cycle_leaf), with = list(remaining - 1))
	return TRUE
