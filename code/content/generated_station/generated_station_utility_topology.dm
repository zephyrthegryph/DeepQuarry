/// Owned collection of real power and LINDA atmosphere machinery for one station.
/obj/structure/cable/generated_station
	icon_state = "0-1"

CAPABILITIES(/obj/structure/cable/generated_station)
	param(nameof(icon_state), pos = 1)

CAPABILITIES(/obj/machinery/power/smes/generated_station)
	configure(machine_rules(circuit_type = TRAIT_NONE))

/obj/machinery/power/smes/generated_station
	initial_charge = 5e6
	output_attempt = TRUE
	output_level = 200000

/// A tangible station source feeding the shared grid; destroying it removes generation.
/obj/machinery/power/generator/generated_station
	name = "compact station turbine"
	desc = "A self-contained turbine-generator supplying the installation's main bus."
	anchored = TRUE
	var/generation_rate = 350000 as num

/// A compact station turbine has no circulators or loops: it supplies its rate steadily while it is not broken.
/obj/machinery/power/generator/generated_station/reconsider(datum/act/A)
	gas_watch_many_clear(src, nameof(loop_watches))
	set_generating(FALSE)
	set_power_supply(broken_now() ? 0 : generation_rate)

/// Breaking or mending it changes what it supplies.
CAPABILITIES(/obj/machinery/power/generator/generated_station)
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(reconsider)))

/obj/machinery/atmospherics/pipe/tank/air/full/generated_station
	dir = EAST
	start_pressure = 50 * ONE_ATMOSPHERE
	connect_types = CONNECT_TYPE_SUPPLY
	piping_layer = PIPING_LAYER_SUPPLY

CAPABILITIES(/obj/machinery/atmospherics/pipe/tank/air/full/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

/obj/machinery/atmospherics/pipe/tank/generated_station_scrub
	dir = WEST
	connect_types = CONNECT_TYPE_SCRUBBER
	piping_layer = PIPING_LAYER_SCRUBBER

CAPABILITIES(/obj/machinery/atmospherics/pipe/tank/generated_station_scrub)
	param(nameof(dir), pos = 1, overrides = TRUE)

CAPABILITIES(/obj/machinery/atmospherics/pipe/simple/hidden/supply/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

CAPABILITIES(/obj/machinery/atmospherics/pipe/simple/hidden/scrubbers/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

CAPABILITIES(/obj/machinery/atmospherics/pipe/manifold/hidden/supply/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

CAPABILITIES(/obj/machinery/atmospherics/pipe/manifold/hidden/scrubbers/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

CAPABILITIES(/obj/machinery/atmospherics/pipe/cap/hidden/supply/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

CAPABILITIES(/obj/machinery/atmospherics/pipe/cap/hidden/scrubbers/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

/obj/machinery/atmospherics/unary/vent_pump/on/generated_station
	connect_types = CONNECT_TYPE_SUPPLY
	dir = WEST
	piping_layer = PIPING_LAYER_SUPPLY

// Adjacent devices can face each other over a shared trunk. The node
// must be the pipe on the selected layer, regardless of creation order.
/obj/machinery/atmospherics/unary/vent_pump/on/generated_station/check_connectable(obj/machinery/atmospherics/target)
	return istype(target, /obj/machinery/atmospherics/pipe) && ..()

CAPABILITIES(/obj/machinery/atmospherics/unary/vent_pump/on/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

/obj/machinery/atmospherics/unary/vent_scrubber/on/generated_station
	connect_types = CONNECT_TYPE_SCRUBBER
	dir = EAST
	piping_layer = PIPING_LAYER_SCRUBBER

// Adjacent devices can face each other over a shared trunk. The node
// must be the pipe on the selected layer, regardless of creation order.
/obj/machinery/atmospherics/unary/vent_scrubber/on/generated_station/check_connectable(obj/machinery/atmospherics/target)
	return istype(target, /obj/machinery/atmospherics/pipe) && ..()

CAPABILITIES(/obj/machinery/atmospherics/unary/vent_scrubber/on/generated_station)
	param(nameof(dir), pos = 1, overrides = TRUE)

/datum/generated_station_utility_topology
	var/station_id //: text|null
	/// Everything the topology placed (owned); the lists below index members of these (relations).
	var/list/power_objects //: list(/obj/machinery|/obj/structure/cable)
	var/list/atmos_objects //: list(/obj/machinery)
	var/list/apcs //: list(/obj/machinery/power/apc)
	var/list/supply_vents //: list(/obj/machinery/atmospherics/unary/vent_pump)
	var/list/supply_tanks //: list(/obj/machinery/atmospherics/pipe/tank/air/full/generated_station)
	var/list/scrubbers //: list(/obj/machinery/atmospherics/unary/vent_scrubber)
	var/list/scrub_tanks //: list(/obj/machinery/atmospherics/pipe/tank/generated_station_scrub)
	var/list/alarms //: list(/obj/machinery/alarm|/obj/machinery/firealarm)

CAPABILITIES(/datum/generated_station_utility_topology)
	owns_many(nameof(atmos_objects))
	owns_many(nameof(power_objects))
	ref_many(nameof(alarms))
	ref_many(nameof(apcs))
	ref_many(nameof(scrub_tanks))
	ref_many(nameof(scrubbers))
	ref_many(nameof(supply_tanks))
	ref_many(nameof(supply_vents))

/datum/generated_station_utility_topology/New()
	..()


/datum/generated_station_utility_topology/proc/power_available() as num
	var/has_source = FALSE
	for(var/obj/machinery/power/generator/generated_station/generator in power_objects)
		if(!QDELETED(generator) && !generator.broken_now() && generator.power_supply_rate > 0 && generator.power_region)
			has_source = TRUE
			break
	for(var/obj/machinery/power/smes/SMES in power_objects)
		if(has_source)
			break
		if(QDELETED(SMES) || (SMES.broken_now()) || SMES.stored_charge() <= 0)
			continue
		for(var/obj/machinery/power/terminal/terminal in SMES.terminals)
			if(terminal.power_region)
				has_source = TRUE
				break
		if(has_source)
			break
	if(!has_source)
		return FALSE
	for(var/obj/machinery/power/apc/APC in apcs)
		if(!QDELETED(APC) && !APC.broken_now() && APC.cell && APC.terminal?.power_region)
			return TRUE
	return FALSE

/datum/generated_station_utility_topology/proc/atmosphere_available() as num
	for(var/obj/machinery/atmospherics/unary/vent_pump/vent in supply_vents)
		if(!QDELETED(vent) && !vent.broken_now() && vent.node && vent.network && vent.air_contents?.return_pressure() > ONE_ATMOSPHERE)
			return TRUE
	return FALSE

/datum/generated_station_utility_topology/proc/power_network_is_global() as num
	var/shared = 0
	for(var/obj/machinery/power/apc/APC in apcs)
		if(!APC.terminal?.power_region)
			return FALSE
		if(!shared)
			shared = APC.terminal.power_region
		else if(APC.terminal.power_region != shared)
			return FALSE
	if(!shared)
		return FALSE
	for(var/obj/machinery/power/generator/generated_station/generator in power_objects)
		if(generator.power_region == shared)
			return TRUE
	return FALSE

/datum/generated_station_utility_topology/proc/atmosphere_networks_are_global() as num
	var/datum/pipe_network/supply_network
	for(var/obj/machinery/atmospherics/unary/vent_pump/vent in supply_vents)
		if(!vent.network)
			return FALSE
		if(!supply_network)
			supply_network = vent.network
		else if(vent.network != supply_network)
			return FALSE
	var/datum/pipe_network/scrub_network
	for(var/obj/machinery/atmospherics/unary/vent_scrubber/scrubber in scrubbers)
		if(!scrubber.network)
			return FALSE
		if(!scrub_network)
			scrub_network = scrubber.network
		else if(scrubber.network != scrub_network)
			return FALSE
	if(!supply_network || !scrub_network)
		return FALSE
	return supply_network != scrub_network

/datum/generated_station_utility_topology/proc/atmosphere_network_break_summary() as text
	var/list/parts /*: list(text) */ = list()
	for(var/obj/machinery/atmospherics/unary/device in atmos_objects)
		if(!istype(device.node, /obj/machinery/atmospherics/pipe) || !device.network)
			parts += "Disconnected [device.type] at [generated_station_coordinate(device)] dir=[device.dir] node=[device.node?.type]"
	for(var/obj/machinery/atmospherics/pipe/pipe in atmos_objects)
		if(!pipe.parent?.network)
			continue
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor_turf = pipe_step(pipe, direction) // the stored neighbour, as node discovery reads it
			for(var/obj/machinery/atmospherics/pipe/neighbor in turf_contents_of_type(neighbor_turf, /obj/machinery/atmospherics/pipe))
				if(neighbor.piping_layer == pipe.piping_layer && neighbor.parent?.network && neighbor.parent.network != pipe.parent.network)
					parts += "[generated_station_coordinate(pipe)] [pipe.type] dir=[pipe.dir] net=[REF(pipe.parent.network)] beside [generated_station_coordinate(neighbor)] [neighbor.type] dir=[neighbor.dir] net=[REF(neighbor.parent.network)]"
	return jointext(parts, "; ")

/proc/generated_station_utility_topology(station_id as text) as /datum/generated_station_utility_topology
	for(var/key in SSexpedition?.sites)
		var/datum/expedition_site/site = expedition_sites()[key]
		if(site.station_spec?.id == station_id)
			return site.station_utilities
	return null

/datum/generated_station_utility_builder
	var/tmp/datum/generated_station_spec/spec
	var/tmp/datum/generated_station_materialization/materialization
	var/datum/generated_station_utility_topology/result

CAPABILITIES(/datum/generated_station_utility_builder)
	ref_one(nameof(spec), /datum/generated_station_spec)
	ref_one(nameof(materialization), /datum/generated_station_materialization)
	owns_one(nameof(result), /datum/generated_station_utility_topology)

/// Reserves fixtures and station-wide routes against local coordinates before live turfs exist.
/datum/generated_station_materializer/proc/plan_generated_station_utilities(list/state) /*returns: text|list(json)|null*/
	var/datum/generated_station_tile_plan/plan = result.tile_plan
	if(!state)
		state = list("index" = 0)
	if(!state["reserved"])
		state["index"] = plan.index_utility_floors(state["index"])
		if(state["index"])
			return state
		var/list/reserved = list()
		// The native blueprint is installed after utility planning. Reserve
		// its machinery now so an independent vent never gets buried by it.
		for(var/datum/generated_station_fixture_placement/placement in spec().fixture_blueprint)
			if(placement.fixture_id in list("vent", "scrubber", "apc", "air_alarm", "fire_alarm", "wall_light"))
				continue
			var/fixture_type = spec().fixture_type_registry[placement.fixture_id] || generated_station_rust_fixture_type(placement.fixture_id)
			if(ispath(fixture_type, /obj/machinery))
				reserved[plan.coordinate_key(placement.x, placement.y)] = TRUE
		for(var/list/fixture in spec().workplace_fixtures)
			var/fixture_key = plan.coordinate_key(fixture[1], fixture[2])
			reserved[fixture_key] = TRUE
			reserved["wall-floor:[fixture_key]"] = TRUE
		for(var/mark in spec().workplace_anchors)
			var/list/spot /*: list(num) */ = spec().workplace_anchors[mark]
			reserved[plan.coordinate_key(spot[1], spot[2])] = TRUE
		var/engineering_owner
		for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
			var/datum/generated_station_department_instance/department = department_for_node(node)
			if(department?.definition()?.id == "engineering")
				engineering_owner = node.id
		state["reserved"] = reserved
		state["targets"] = list()
		state["engineering"] = engineering_owner
		state["module"] = 1
	var/list/reservations = state["reserved"]
	var/list/route_targets /*: list(/datum/generated_station_tile_intent) */ = state["targets"]
	while(state["module"] <= length(result.modules))
		var/datum/generated_station_module/module = result.modules[state["module"]]
		if(state["lighting"])
			var/finished = plan_generated_station_lights(plan, module.department_node_id, reservations, module.id, state["lighting"])
			if(isnull(finished))
				return state
			if(!finished)
				return abort_structural("utilities")
			state["lighting"] = null
			state["module"]++
			if(generation_checkpoint("Planning module utilities", 32))
				return state
			continue
		var/datum/generated_station_tile_intent/apc = planned_utility_floor(plan, module.department_node_id, reservations, TRUE, module.id)
		var/list/vent = planned_utility_pair(plan, module.department_node_id, reservations, module.id)
		var/list/scrubber = planned_utility_pair(plan, module.department_node_id, reservations, module.id)
		var/datum/generated_station_tile_intent/alarm = planned_utility_floor(plan, module.department_node_id, reservations, TRUE, module.id)
		var/datum/generated_station_tile_intent/fire_alarm = planned_utility_floor(plan, module.department_node_id, reservations, TRUE, module.id)
		if(!apc || !vent || !scrubber || !alarm || !fire_alarm)
			LAZYADD(plan.errors, "No complete utility fixture set for [module.id].")
			return abort_structural("utilities")
		var/datum/generated_station_tile_intent/vent_device = vent["device"]
		var/datum/generated_station_tile_intent/vent_connector = vent["connector"]
		var/datum/generated_station_tile_intent/scrubber_device = scrubber["device"]
		var/datum/generated_station_tile_intent/scrubber_connector = scrubber["connector"]
		if(!plan.claim_utility_fixture(apc.local_x, apc.local_y, module.department_node_id, GENERATED_STATION_UTILITY_APC) || !plan.claim_utility(apc.local_x, apc.local_y, module.department_node_id, GENERATED_STATION_UTILITY_APC_TERMINAL) || !plan.claim_utility_fixture(alarm.local_x, alarm.local_y, module.department_node_id, GENERATED_STATION_UTILITY_AIR_ALARM) || !plan.claim_utility_fixture(fire_alarm.local_x, fire_alarm.local_y, module.department_node_id, GENERATED_STATION_UTILITY_FIRE_ALARM) || !plan.claim_utility_fixture(vent_device.local_x, vent_device.local_y, module.department_node_id, GENERATED_STATION_UTILITY_VENT) || !plan.claim_utility_fixture(scrubber_device.local_x, scrubber_device.local_y, module.department_node_id, GENERATED_STATION_UTILITY_SCRUBBER))
			return abort_structural("utilities")
		route_targets |= vent_connector
		route_targets |= scrubber_connector
		route_targets |= apc
		state["lighting"] = list("scan" = 1, "candidates" = list(), "distances" = list(), "remaining" = 0)
		if(generation_checkpoint("Planning module utilities", 32))
			return state
	if(!state["route"])
		var/engineering_owner = state["engineering"]
		if(!engineering_owner)
			LAZYADD(plan.errors, "Utility planning requires an engineering department.")
			return abort_structural("utilities")
		var/list/smes = planned_utility_pair(plan, engineering_owner, reservations, exclusive = TRUE)
		var/list/generator = planned_utility_pair(plan, engineering_owner, reservations, exclusive = TRUE)
		var/list/supply_tank = planned_utility_pair(plan, engineering_owner, reservations, exclusive = TRUE)
		var/list/scrub_tank = planned_utility_pair(plan, engineering_owner, reservations, exclusive = TRUE)
		if(!smes || !generator || !supply_tank || !scrub_tank)
			LAZYADD(plan.errors, "Engineering has no complete source fixture set.")
			return abort_structural("utilities")
		var/datum/generated_station_tile_intent/smes_device = smes["device"]
		var/datum/generated_station_tile_intent/smes_connector = smes["connector"]
		var/datum/generated_station_tile_intent/generator_device = generator["device"]
		var/datum/generated_station_tile_intent/supply_device = supply_tank["device"]
		var/datum/generated_station_tile_intent/supply_connector = supply_tank["connector"]
		var/datum/generated_station_tile_intent/scrub_device = scrub_tank["device"]
		var/datum/generated_station_tile_intent/scrub_connector = scrub_tank["connector"]
		if(!plan.claim_utility_fixture(smes_device.local_x, smes_device.local_y, engineering_owner, GENERATED_STATION_UTILITY_SMES) || !plan.claim_utility_fixture(generator_device.local_x, generator_device.local_y, engineering_owner, GENERATED_STATION_UTILITY_GENERATOR) || !plan.claim_utility_fixture(supply_device.local_x, supply_device.local_y, engineering_owner, GENERATED_STATION_UTILITY_SUPPLY_TANK) || !plan.claim_utility_fixture(scrub_device.local_x, scrub_device.local_y, engineering_owner, GENERATED_STATION_UTILITY_SCRUB_TANK))
			return abort_structural("utilities")
		route_targets |= smes_connector
		route_targets |= generator_device
		route_targets |= supply_connector
		route_targets |= scrub_connector
		state["route"] = list()
		state["claim"] = 1
	if(!state["routed"])
		if(active_job && !active_job.now)
			if(!route_shared_deck(plan, route_targets, state))
				return state
		else if(!planned_global_utility_route(plan, route_targets, state))
			return state
		state["routed"] = TRUE
	var/list/route = state["route"]
	if(!length(route) || length(plan.errors))
		return abort_structural("utilities")
	while(state["claim"] <= length(route))
		var/key = route[state["claim"]++]
		var/datum/generated_station_tile_intent/intent = route[key]
		if(!plan.claim_utility(intent.local_x, intent.local_y, intent.owner_id, GENERATED_STATION_UTILITY_POWER_ROUTE) || !plan.claim_utility(intent.local_x, intent.local_y, intent.owner_id, GENERATED_STATION_UTILITY_SUPPLY_ROUTE) || !plan.claim_utility(intent.local_x, intent.local_y, intent.owner_id, GENERATED_STATION_UTILITY_SCRUB_ROUTE))
			return abort_structural("utilities")
		if(generation_checkpoint("Committing utility routes", 34))
			return state
	return null

/datum/generated_station_materializer/proc/planned_utility_floor(datum/generated_station_tile_plan/plan, owner_id as text, list/reserved, against_hull = FALSE as num, zone_id as text) as /datum/generated_station_tile_intent
	for(var/datum/generated_station_tile_intent/intent in plan.utility_floors(owner_id, zone_id))
		var/key = plan.coordinate_key(intent.local_x, intent.local_y)
		if(intent.owner_id != owner_id || (zone_id && intent.zone_id != zone_id) || intent.structure_kind != GENERATED_STATION_TILE_FLOOR || intent.door_type)
			continue
		if(against_hull)
			var/wall_reservation = "wall-floor:[key]"
			if(reserved[wall_reservation])
				continue
			var/has_hull = FALSE
			for(var/list/offset in list(list(1, 0), list(-1, 0), list(0, 1), list(0, -1)))
				var/wall_x = intent.local_x + offset[1]
				var/wall_y = intent.local_y + offset[2]
				if(plan.tile(wall_x, wall_y)?.structure_kind == GENERATED_STATION_TILE_HULL)
					has_hull = TRUE
					break
			if(!has_hull)
				continue
			// Wall fixtures may share the floor with one vent or scrubber, but two
			// wall-mounted machines may not occupy the same floor coordinate.
			reserved[wall_reservation] = TRUE
		else
			if(reserved[key])
				continue
			reserved[key] = TRUE
		return intent
	return null

/datum/generated_station_materializer/proc/planned_utility_pair(datum/generated_station_tile_plan/plan, owner_id as text, list/reserved, zone_id as text, exclusive = FALSE as num) as /list /*returns: list(text = /datum/generated_station_tile_intent)*/
	for(var/datum/generated_station_tile_intent/device in plan.utility_floors(owner_id, zone_id))
		var/key = plan.coordinate_key(device.local_x, device.local_y)
		if(device.owner_id != owner_id || (zone_id && device.zone_id != zone_id) || device.structure_kind != GENERATED_STATION_TILE_FLOOR || device.door_type || reserved[key])
			continue
		// A source machine (SMES, generator, tank) takes its whole tile: wall fixtures and
		// vents already planned there would make claim_utility_fixture refuse it.
		if(exclusive && spec().workplace_cells)
			// Keep floor-standing sources in the machinery hall, clear of every
			// threshold, even when another room shares the engineering network.
			var/list/cell /*: list(json) */ = spec().workplace_cells["[device.local_x],[device.local_y]"]
			if(cell?[3] != "Plant")
				continue
		if(exclusive)
			var/at_threshold = FALSE
			for(var/list/step in list(list(1, 0), list(-1, 0), list(0, 1), list(0, -1)))
				var/datum/generated_station_tile_intent/neighbor = plan.tile(device.local_x + step[1], device.local_y + step[2])
				if(neighbor?.door_type)
					at_threshold = TRUE
					break
			if(at_threshold)
				continue
		if(exclusive && plan.has_visible_utility_fixture(device))
			continue
		for(var/list/offset in list(list(1, 0), list(-1, 0), list(0, 1), list(0, -1)))
			var/datum/generated_station_tile_intent/connector = plan.tile(device.local_x + offset[1], device.local_y + offset[2])
			if(!connector || connector.owner_id != owner_id || (zone_id && connector.zone_id != zone_id) || connector.structure_kind != GENERATED_STATION_TILE_FLOOR || connector.door_type)
				continue
			// The connector is underfloor routing, not another physical fixture.
			// Supply and scrubber pipes use separate layers and may share this tile
			// with each other, cables, or a wall-mounted APC/alarm. Reserving it as
			// occupied made otherwise valid compact rooms require seven clear tiles
			// for five actual machines.
			reserved[key] = TRUE
			return list("device" = device, "connector" = connector)
	return null

/// Wall lights are placed on clear floor sockets directly adjacent to structure.
/datum/generated_station_materializer/proc/plan_generated_station_lights(datum/generated_station_tile_plan/plan, owner_id as text, list/reserved, zone_id as text, list/progress) as num|null
	var/list/candidates /*: list(/datum/generated_station_tile_intent) */ = progress["candidates"]
	var/list/floors = plan.utility_floors(owner_id, zone_id)
	while(progress["scan"] <= length(floors))
		var/datum/generated_station_tile_intent/intent = floors[progress["scan"]++]
		if(intent.owner_id != owner_id || (zone_id && intent.zone_id != zone_id) || intent.structure_kind != GENERATED_STATION_TILE_FLOOR || intent.door_type)
			continue
		// Wall fixtures are owned per structural edge, not per floor tile. A
		// corner floor may therefore support (for example) an alarm on one wall
		// and a light on the other; claim_utility_fixture selects a free edge.
		var/has_free_wall_edge = FALSE
		for(var/list/offset in list(list(1, 0), list(-1, 0), list(0, 1), list(0, -1)))
			var/datum/generated_station_tile_intent/support = plan.tile(intent.local_x + offset[1], intent.local_y + offset[2])
			if(!support?.is_structural_wall())
				continue
			var/direction
			if(offset[1] > 0)
				direction = EAST
			else if(offset[1] < 0)
				direction = WEST
			else if(offset[2] > 0)
				direction = NORTH
			else
				direction = SOUTH
			var/edge_key = "[support.local_x],[support.local_y],[direction]"
			if(!plan.wall_fixture_edges[edge_key])
				has_free_wall_edge = TRUE
				break
		if(has_free_wall_edge)
			candidates += intent
		if(generation_checkpoint("Selecting utility fixtures", 32))
			return null
	if(!length(candidates))
		var/missing_socket = "No wall light socket is available for [zone_id || owner_id]."
		LAZYADD(plan.errors, missing_socket)
		return FALSE
	// Incremental farthest-first placement. Update nearest distances only
	// against the last light, preserving stable order on equal scores.
	var/list/distances /*: list(num) */ = progress["distances"]
	if(!length(distances))
		distances.len = length(candidates)
		progress["remaining"] = max(1, CEILING(length(candidates) / 25, 1))
		progress["index"] = 1
		progress["best"] = -1
	while(progress["remaining"] > 0)
		var/datum/generated_station_tile_intent/last = progress["last"]
		while(progress["index"] <= length(candidates))
			var/i = progress["index"]++
			var/datum/generated_station_tile_intent/candidate = candidates[i]
			if(isnull(distances[i]))
				distances[i] = abs(candidate.local_x - round(plan.grid_width / 2)) + abs(candidate.local_y - round(plan.grid_height / 2))
			else if(distances[i] >= 0)
				var/distance = abs(candidate.local_x - last.local_x) + abs(candidate.local_y - last.local_y)
				distances[i] = progress["has_minimum"] ? min(distances[i], distance) : distance
			if(distances[i] > progress["best"])
				progress["best"] = distances[i]
				progress["pick"] = i
			if(!(i % 8) && generation_checkpoint("Spacing station lights", 32))
				return null
		var/datum/generated_station_tile_intent/light = candidates[progress["pick"]]
		reserved[plan.coordinate_key(light.local_x, light.local_y)] = TRUE
		if(!plan.claim_utility_fixture(light.local_x, light.local_y, owner_id, GENERATED_STATION_UTILITY_LIGHT))
			return FALSE
		distances[progress["pick"]] = -1
		progress["has_minimum"] = !!last
		progress["last"] = light
		progress["index"] = 1
		progress["best"] = -1
		progress["remaining"]--
	return TRUE

/// Only the owner resolves live references. Workers receive compact coordinates
/// and return one-based indices into the immutable floor snapshot.
/datum/generated_station_materializer/proc/route_shared_deck(datum/generated_station_tile_plan/plan, list/targets /*: list(/datum/generated_station_tile_intent) */, list/state) as num
	var/list/keys = state["floor_keys"]
	if(!keys)
		keys = list()
		state["floor_keys"] = keys
		state["cells"] = list()
		state["scan"] = 1
	if(!active_job.route_job)
		var/list/cells = state["cells"]
		while(state["scan"] <= length(plan.tiles))
			var/i = state["scan"]++
			var/key = plan.tiles[i]
			var/datum/generated_station_tile_intent/cell = plan.tiles[key]
			if(cell.structure_kind == GENERATED_STATION_TILE_FLOOR)
				keys += key
				cells += list(list(cell.local_x, cell.local_y))
			if(!(i % 64) && generation_checkpoint("Mapping station utilities", 33))
				return FALSE
		var/list/points = list()
		for(var/datum/generated_station_tile_intent/target in targets)
			points += list(list(target.local_x, target.local_y))
		active_job.route_job = native_station_layout_submit(json_encode(list("utility_route" = list("cells" = cells, "targets" = points))))
		state["cells"] = null
		if(!active_job.route_job)
			LAZYADD(plan.errors, "Unable to submit station utility route.")
			return TRUE
		return FALSE
	var/status = native_job_poll(active_job.route_job)
	if(status == "PENDING")
		return FALSE
	var/list/path = state["route"]
	var/done = FALSE
	try
		if(status == "CANCELLED" || findtext(status, "ERROR:") == 1)
			LAZYADD(plan.errors, "Station utility routing failed: [status]")
			done = TRUE
		else
			var/list/page = json_decode(native_station_layout_section(active_job.route_job, "route", num2text(length(path), 20), "64"))
			for(var/index in page)
				var/key = keys[index]
				path[key] = plan.tiles[key]
			done = length(page) < 64
	catch(var/exception/error)
		report_caught_exception(error, "Reading station route")
		LAZYADD(plan.errors, "Invalid station route: [error]")
		done = TRUE
	if(done)
		native_job_finish(active_job.route_job)
		active_job.route_job = null
	return done

/// Synchronous reference route for blocking materialization tests.
/datum/generated_station_materializer/proc/planned_global_utility_route(datum/generated_station_tile_plan/plan, list/targets /*: list(/datum/generated_station_tile_intent) */, list/state) as num
	var/list/path = state["route"]
	var/datum/generated_station_tile_intent/first = targets[1]
	path[plan.coordinate_key(first.local_x, first.local_y)] = first
	var/static/list/steps = list(list(1, 0), list(-1, 0), list(0, 1), list(0, -1))
	for(var/index in (state["target"] || 2) to length(targets))
		var/datum/generated_station_tile_intent/target = targets[index]
		var/list/frontier = state["frontier"] || list(target)
		var/list/came_from = state["parents"] || list()
		var/head = state["head"] || 1
		came_from[plan.coordinate_key(target.local_x, target.local_y)] = FALSE
		var/datum/generated_station_tile_intent/reached
		while(head <= length(frontier))
			var/datum/generated_station_tile_intent/current = frontier[head++]
			var/current_key = plan.coordinate_key(current.local_x, current.local_y)
			if(path[current_key])
				reached = current
				break
			for(var/list/offset in steps)
				var/datum/generated_station_tile_intent/next = plan.tile(current.local_x + offset[1], current.local_y + offset[2])
				var/next_key = next && plan.coordinate_key(next.local_x, next.local_y)
				if(!next || next.structure_kind != GENERATED_STATION_TILE_FLOOR || (next_key in came_from))
					continue
				came_from[next_key] = current
				frontier += next
			if(head % 8 == 0 && generation_checkpoint("Routing station utilities", 33))
				state["target"] = index
				state["head"] = head
				state["frontier"] = frontier
				state["parents"] = came_from
				return FALSE
		state["head"] = null
		state["frontier"] = null
		state["parents"] = null
		if(!reached)
			var/list/neighbor_descriptions /*: list(text) */ = list()
			var/list/component_zones = list()
			var/list/component_doors /*: list(text) */ = list()
			for(var/visited_key in came_from)
				var/datum/generated_station_tile_intent/visited = plan.tiles?[visited_key]
				component_zones[visited?.zone_id] = (component_zones[visited?.zone_id] || 0) + 1
				if(visited?.door_type)
					component_doors += "[visited.local_x],[visited.local_y]"
			for(var/list/offset in steps)
				var/datum/generated_station_tile_intent/neighbor = plan.tile(target.local_x + offset[1], target.local_y + offset[2])
				neighbor_descriptions += "[neighbor?.local_x],[neighbor?.local_y]=[neighbor?.owner_id]/[neighbor?.zone_id]/[neighbor?.structure_kind]"
			var/neighbor_summary = jointext(neighbor_descriptions, "; ")
			var/component_summary = json_encode(component_zones)
			var/door_summary = jointext(component_doors, ", ")
			LAZYADD(plan.errors, "Utility target [target.owner_id]/[target.zone_id] at [target.local_x],[target.local_y] is disconnected; component zones=[component_summary], doors=[door_summary], neighbors: [neighbor_summary].")
			return TRUE
		var/datum/generated_station_tile_intent/current /*: /datum/generated_station_tile_intent|bool */ = reached
		while(current)
			var/current_key = plan.coordinate_key(current.local_x, current.local_y)
			path[current_key] = current
			current = came_from[current_key]
	return TRUE

/// Builds one station-wide physical power bus and shared supply/scrubber trunks.
/datum/generated_station_utility_builder/proc/build(datum/generated_station_spec/new_spec, datum/generated_station_materialization/new_materialization) as /datum/generated_station_utility_topology
	if(!new_spec || !new_materialization)
		return null
	begin_build(new_spec, new_materialization)
	var/list/state = list()
	while(build_step(state))
		continue
	return result

/datum/generated_station_utility_builder/proc/begin_build(datum/generated_station_spec/new_spec, datum/generated_station_materialization/new_materialization) as null
	rel_set(src, nameof(spec), new_spec)
	rel_set(src, nameof(materialization), new_materialization)
	rel_set(src, nameof(result), new /datum/generated_station_utility_topology)
	result.station_id = spec().id

/// One module, one cable or pipe tile, or one registration at a time.
/// Discover all neighbors before growing connected pipenets in small batches.
/datum/generated_station_utility_builder/proc/build_step(list/state) as num|null
	if(!state["pass"])
		state["pass"] = 1
		state["i"] = 1
		state["power"] = list()
		state["supply"] = list()
		state["scrub"] = list()
	var/list/power_targets = state["power"]
	var/list/supply_connections = state["supply"]
	var/list/scrub_connections = state["scrub"]
	var/list/path = state["path"]
	var/pass = state["pass"]
	var/i = state["i"]
	if(pass >= 3)
		state["i"]++
		if(pass <= 5 && i <= length(path))
			if(pass == 3)
				build_global_cables(path, i)
			else
				build_global_pipe_network(path, state["tree"], pass == 4 ? supply_connections : scrub_connections, pass == 4, i)
			return TRUE
		if(pass == 3 && i <= length(path) + length(power_targets))
			ensure_global_power_connections(path, list(power_targets[i - length(path)]))
			return TRUE
		if(pass == 6 && i <= length(materialization().tile_plan.tiles))
			build_planned_lights(i)
			return TRUE
		if(pass == 7)
			if(!state["pipes"])
				state["pipes"] = list()
			if(i <= length(result.atmos_objects))
				var/obj/machinery/atmospherics/AM = result.atmos_objects[i]
				if(istype(AM))
					AM.atmos_init()
					var/list/pipes = state["pipes"]
					pipes[AM] = TRUE
				return TRUE
		if(pass == 8)
			if(extend_pipenets(state))
				return TRUE
		// Some devices only advertise a connection from one end. Replay
		// edges with every port present before pressurizing the tanks.
		if(pass == 9 && i <= length(result.atmos_objects))
			var/obj/machinery/atmospherics/device = result.atmos_objects[i]
			if(istype(device))
				device.rust_register_pipe_edges()
			return TRUE
		if(pass == 10)
			if(i == 1)
				SSair.rust_commit_pending_pipenets()
				return TRUE
			if(i <= length(result.supply_tanks) + 1)
				initialize_global_atmos(result.supply_tanks[i - 1])
				return TRUE
		if(pass == 11)
			var/list/zones = materialization().department_areas
			if(i > length(zones) + 1)
				return FALSE
			var/area/zone = i > length(zones) ? materialization().transit_area() : zones[zones[i]]
			zone?.power_change()
			return TRUE
		state["i"] = 1
		state["pass"]++
		return TRUE
	var/datum/generated_station_materialization/built = materialization()
	if(pass == 1 && i <= length(built.modules))
		var/datum/generated_station_module/module = built.modules[i]
		var/area/generated_station/A = materialization().module_areas?[module.id]
		var/device = state["device"] || 1
		state["device"] = device + 1
		if(device == 1)
			var/turf/apc_turf = planned_fixture_turf(module.department_node_id, GENERATED_STATION_UTILITY_APC, module.id)
			if(!apc_turf)
				return fail_global_build("no APC floor in [A]")
			var/apc_wall_direction = planned_fixture_direction(module.department_node_id, GENERATED_STATION_UTILITY_APC, module.id)
			if(!apc_wall_direction)
				return fail_global_build("APC socket in [A] is not wall-mounted")
			// Adopt the controller fitted during construction. Legacy plans
			// without an early controller use the same socket here.
			var/obj/machinery/power/apc/APC = A?.apc
			if(!APC || APC.loc != apc_turf)
				APC = new(apc_turf)
			// APC construction faces into its supporting wall, unlike generic wall frames.
			APC.set_dir(apc_wall_direction)
			rel_add(result, nameof(result.power_objects), APC)
			rel_add(result, nameof(result.apcs), APC)
			rel_set(A, nameof(A.apc), APC)
			var/turf/apc_terminal_turf = get_turf(APC.terminal)
			if(!apc_terminal_turf)
				return fail_global_build("APC in [A] did not create a terminal")
			power_targets += apc_terminal_turf
			return TRUE
		if(device == 2)
			var/list/supply_pair = planned_fixture_pair(module.department_node_id, GENERATED_STATION_UTILITY_VENT, module.id)
			if(!supply_pair)
				return fail_global_build("no vent/scrubber pair in [A]")
			var/turf/supply_device = supply_pair["device"]
			var/turf/supply_connector = supply_pair["connector"]
			var/obj/machinery/atmospherics/unary/vent_pump/on/generated_station/vent = new(supply_device, get_dir(supply_device, supply_connector))
			rel_add(result, nameof(result.atmos_objects), vent)
			rel_add(result, nameof(result.supply_vents), vent)
			add_external_connection(supply_connections, supply_connector, get_dir(supply_connector, supply_device))
			return TRUE
		if(device == 3)
			var/list/scrub_pair = planned_fixture_pair(module.department_node_id, GENERATED_STATION_UTILITY_SCRUBBER, module.id)
			if(!scrub_pair)
				return fail_global_build("no vent/scrubber pair in [A]")
			var/turf/scrub_device = scrub_pair["device"]
			var/turf/scrub_connector = scrub_pair["connector"]
			var/obj/machinery/atmospherics/unary/vent_scrubber/on/generated_station/scrubber = new(scrub_device, get_dir(scrub_device, scrub_connector))
			rel_add(result, nameof(result.atmos_objects), scrubber)
			rel_add(result, nameof(result.scrubbers), scrubber)
			add_external_connection(scrub_connections, scrub_connector, get_dir(scrub_connector, scrub_device))
			return TRUE
		state["device"] = 1
		state["i"]++
		var/turf/alarm_turf = planned_fixture_turf(module.department_node_id, GENERATED_STATION_UTILITY_AIR_ALARM, module.id)
		if(!alarm_turf)
			return fail_global_build("no alarm floor in [A]")
		var/alarm_wall_direction = planned_fixture_direction(module.department_node_id, GENERATED_STATION_UTILITY_AIR_ALARM, module.id)
		if(!alarm_wall_direction)
			return fail_global_build("air alarm socket in [A] is not wall-mounted")
		var/obj/machinery/alarm/alarm = new(alarm_turf)
		alarm.set_dir(turn(alarm_wall_direction, 180))
		alarm.offset_airalarm()
		rel_add(result, nameof(result.atmos_objects), alarm)
		rel_add(result, nameof(result.alarms), alarm)

		return TRUE
	state["i"] = 1
	var/area/generated_station/engineering_area
	var/engineering_owner

	for(var/datum/generated_station_layout_node/node in spec().layout_nodes)
		var/area/generated_station/department_area = materialization().department_areas?[node.id]
		if(department_area?.department_id == "engineering-1")
			engineering_area = department_area
			engineering_owner = node.id
	if(!engineering_area)
		return fail_global_build("engineering area was not found")
	if(pass == 1)
		var/list/source_pair = planned_fixture_pair(engineering_owner, GENERATED_STATION_UTILITY_SMES)
		if(!source_pair)
			return fail_global_build("no SMES pair in engineering")
		var/turf/smes_turf = source_pair["device"]
		var/turf/smes_terminal_turf = source_pair["connector"]
		var/obj/machinery/power/terminal/smes_terminal = new(smes_terminal_turf)
		smes_terminal.set_dir(get_dir(smes_terminal, smes_turf))
		rel_add(result, nameof(result.power_objects), smes_terminal)
		var/obj/machinery/power/smes/generated_station/SMES = new(smes_turf)
		rel_add(result, nameof(result.power_objects), SMES)
		power_targets += smes_terminal_turf
		state["pass"] = 2
		return TRUE
	if(!state["source"])
		var/list/generator_pair = planned_fixture_pair(engineering_owner, GENERATED_STATION_UTILITY_GENERATOR)
		if(!generator_pair)
			return fail_global_build("no generator pair in engineering")
		var/turf/generator_turf = generator_pair["device"]
		var/obj/machinery/power/generator/generated_station/generator = new(generator_turf)
		rel_add(result, nameof(result.power_objects), generator)
		power_targets += generator_turf
		state["source"] = 1
		return TRUE
	if(state["source"] == 1)
		var/list/supply_source_pair = planned_fixture_pair(engineering_owner, GENERATED_STATION_UTILITY_SUPPLY_TANK)
		if(!supply_source_pair)
			return fail_global_build("no supply tank pair in engineering")
		var/turf/supply_tank_turf = supply_source_pair["device"]
		var/turf/supply_tank_connector = supply_source_pair["connector"]
		var/obj/machinery/atmospherics/pipe/tank/air/full/generated_station/supply_tank = new(supply_tank_turf, get_dir(supply_tank_turf, supply_tank_connector))
		rel_add(result, nameof(result.atmos_objects), supply_tank)
		rel_add(result, nameof(result.supply_tanks), supply_tank)
		add_external_connection(supply_connections, supply_tank_connector, get_dir(supply_tank_connector, supply_tank_turf))
		state["source"] = 2
		return TRUE
	if(state["source"] == 2)
		var/list/scrub_source_pair = planned_fixture_pair(engineering_owner, GENERATED_STATION_UTILITY_SCRUB_TANK)
		if(!scrub_source_pair)
			return fail_global_build("no scrub tank pair in engineering")
		var/turf/scrub_tank_turf = scrub_source_pair["device"]
		var/turf/scrub_tank_connector = scrub_source_pair["connector"]
		var/obj/machinery/atmospherics/pipe/tank/generated_station_scrub/scrub_tank = new(scrub_tank_turf, get_dir(scrub_tank_turf, scrub_tank_connector))
		rel_add(result, nameof(result.atmos_objects), scrub_tank)
		rel_add(result, nameof(result.scrub_tanks), scrub_tank)
		add_external_connection(scrub_connections, scrub_tank_connector, get_dir(scrub_tank_connector, scrub_tank_turf))
		state["source"] = 3
		return TRUE
	if(!path)
		path = planned_route_turfs()
		if(!length(path))
			return fail_global_build("global floor routing failed")
		state["path"] = path
		state["tree"] = list()
		var/list/seen = list()
		seen[path[1]] = TRUE
		state["visited"] = seen
		state["queue"] = list(path[path[1]])
		state["cursor"] = 1
		return TRUE
	if(extend_route_tree(path, state))
		return TRUE
	state["visited"] = null
	state["queue"] = null
	state["pass"] = 3
	return TRUE

/// Walk from each root outwards. Each newly registered machine links to
/// its already registered neighbors. The next batch extends those same
/// networks in place, with no station-wide wrapper rebuild on the last tick.
/datum/generated_station_utility_builder/proc/extend_pipenets(list/state) as num
	var/list/pipes = state["pipes"]
	if(!state["frontier"])
		state["frontier"] = list()
		state["head"] = 1
		state["root"] = 1
	var/list/frontier = state["frontier"]
	for(var/n in 1 to 4)
		if(state["head"] > length(frontier))
			while(state["root"] <= length(pipes))
				var/obj/machinery/atmospherics/root = pipes[state["root"]++]
				if(pipes[root])
					pipes[root] = FALSE
					frontier += root
					break
		if(state["head"] > length(frontier))
			SSair.rust_commit_pending_pipenets()
			return FALSE
		var/obj/machinery/atmospherics/device = frontier[state["head"]++]
		device.rust_register_pipe_topology(FALSE)
		for(var/index in 1 to device.rust_pipe_port_count())
			for(var/obj/machinery/atmospherics/neighbor as anything in device.rust_pipe_port_neighbors(index))
				if(neighbor && pipes[neighbor])
					pipes[neighbor] = FALSE
					frontier += neighbor
	SSair.rust_commit_pending_pipenets()
	return TRUE

/datum/generated_station_utility_builder/proc/planned_fixture_turf(owner_id as text, utility_id as text, zone_id as text) as /turf
	for(var/datum/generated_station_tile_intent/intent in materialization().tile_plan.utility_floors(owner_id, zone_id))
		if(intent.owner_id == owner_id && (!zone_id || intent.zone_id == zone_id) && (utility_id in intent.utility_intents))
			return materialization().world_turf(intent.local_x, intent.local_y)
	return null

/datum/generated_station_utility_builder/proc/planned_fixture_direction(owner_id as text, utility_id as text, zone_id as text) as num
	for(var/datum/generated_station_tile_intent/intent in materialization().tile_plan.utility_floors(owner_id, zone_id))
		if(intent.owner_id == owner_id && (!zone_id || intent.zone_id == zone_id) && (utility_id in intent.utility_intents))
			return intent.utility_wall_directions[utility_id]
	return 0

/datum/generated_station_utility_builder/proc/planned_fixture_pair(owner_id as text, utility_id as text, zone_id as text) as /list /*returns: list(text = /turf|null)*/
	var/datum/generated_station_tile_intent/device_intent
	for(var/datum/generated_station_tile_intent/intent in materialization().tile_plan.utility_floors(owner_id, zone_id))
		if(intent.owner_id == owner_id && (!zone_id || intent.zone_id == zone_id) && (utility_id in intent.utility_intents))
			device_intent = intent
			break
	if(!device_intent)
		return null
	var/datum/generated_station_tile_intent/connector_intent
	for(var/list/offset in list(list(1, 0), list(-1, 0), list(0, 1), list(0, -1)))
		var/datum/generated_station_tile_intent/candidate = materialization().tile_plan.tile(device_intent.local_x + offset[1], device_intent.local_y + offset[2])
		if(candidate?.structure_kind == GENERATED_STATION_TILE_FLOOR && (GENERATED_STATION_UTILITY_POWER_ROUTE in candidate.utility_intents))
			connector_intent = candidate
			break
	if(!connector_intent)
		return null
	return list(
		"device" = materialization().world_turf(device_intent.local_x, device_intent.local_y),
		"connector" = materialization().world_turf(connector_intent.local_x, connector_intent.local_y)
	)

/datum/generated_station_utility_builder/proc/planned_route_turfs() as /list /*returns: list(num|text = /turf)*/
	var/list/route = list()
	for(var/key in materialization().tile_plan.tiles)
		var/datum/generated_station_tile_intent/intent = materialization().tile_plan.tiles?[key]
		if(GENERATED_STATION_UTILITY_POWER_ROUTE in intent.utility_intents)
			var/turf/T = materialization().world_turf(intent.local_x, intent.local_y)
			route[handle_of(T)] = T
	return route

/datum/generated_station_utility_builder/proc/build_planned_lights(index as num) as null
	var/key = materialization().tile_plan.tiles[index]
	var/datum/generated_station_tile_intent/intent = materialization().tile_plan.tiles?[key]
	if(!(GENERATED_STATION_UTILITY_LIGHT in intent.utility_intents))
		return
	var/turf/T = materialization().world_turf(intent.local_x, intent.local_y)
	var/wall_direction = intent.utility_wall_directions[GENERATED_STATION_UTILITY_LIGHT]
	if(!wall_direction)
		return
	var/obj/machinery/light/light = new(T)
	// Light frames use reverse wall placement and therefore face their support.
	light.set_dir(wall_direction)
	switch(wall_direction)
		if(NORTH)
			light.set_pixel_x((T.x % 2) ? 8 : -8)
			light.set_pixel_y(26)
		if(SOUTH)
			light.set_pixel_x((T.x % 2) ? 8 : -8)
			light.set_pixel_y(-26)
		if(EAST)
			light.set_pixel_x(26)
			light.set_pixel_y((T.y % 2) ? 8 : -8)
		if(WEST)
			light.set_pixel_x(-26)
			light.set_pixel_y((T.y % 2) ? 8 : -8)
	rel_add(result, nameof(result.power_objects), light)

/// Publishes power and lighting only after the power and atmosphere graphs exist.
/datum/generated_station_utility_builder/proc/fail_global_build(reason as text) as null
	log_world("Generated station utility build failed for [spec()?.id]: [reason]")
	rel_clear(src, nameof(result))
	return null

/datum/generated_station_utility_builder/proc/add_external_connection(list/connections, turf/T, direction as num) as null
	var/key = handle_of(T)
	connections[key] = (connections[key] || 0) | direction

/datum/generated_station_utility_builder/proc/path_directions(list/path, turf/T) as num
	var/directions = 0
	for(var/direction in GLOB.cardinal)
		if(path[handle_of(get_step(T, direction))])
			directions |= direction
	return directions

/datum/generated_station_utility_builder/proc/direction_list(direction_mask as num) as /list /*returns: list(num)*/
	var/list/result_directions /*: list(num) */ = list()
	for(var/direction in GLOB.cardinal)
		if(direction_mask & direction)
			result_directions += direction
	return result_directions

/datum/generated_station_utility_builder/proc/simple_pipe_direction(first as num, second as num) as num
	if((first == NORTH && second == SOUTH) || (first == SOUTH && second == NORTH))
		return NORTH
	if((first == EAST && second == WEST) || (first == WEST && second == EAST))
		return EAST
	return first | second

/datum/generated_station_utility_builder/proc/build_global_cables(list/path, index as num) as null
	var/key = path[index]
	var/turf/T = path[key]
	var/list/directions = direction_list(path_directions(path, T))
	if(!length(directions))
		return
	if(length(directions) <= 2)
		var/cable_state = length(directions) == 1 ? "0-[directions[1]]" : "[min(directions[1], directions[2])]-[max(directions[1], directions[2])]"
		rel_add(result, nameof(result.power_objects), make(/obj/structure/cable/generated_station, at = T, icon_state = cable_state))
	else
		for(var/direction in directions)
			rel_add(result, nameof(result.power_objects), make(/obj/structure/cable/generated_station, at = T, icon_state = "0-[direction]"))

/// Gives every terminal/source an explicit center tap even when the routed cable bends on its tile.
/datum/generated_station_utility_builder/proc/ensure_global_power_connections(list/path, list/targets /*: list(/turf) */) as null
	for(var/turf/T as anything in targets)
		var/list/directions = direction_list(path_directions(path, T))
		if(!length(directions))
			continue
		var/required_state = "0-[directions[1]]"
		var/found = FALSE
		for(var/obj/structure/cable/cable in contents_of(T))
			if(cable.icon_state == required_state)
				found = TRUE
				break
		if(!found)
			rel_add(result, nameof(result.power_objects), make(/obj/structure/cable/generated_station, at = T, icon_state = required_state))

/datum/generated_station_utility_builder/proc/extend_route_tree(list/path, list/state) as num
	var/list/tree_directions = state["tree"]
	var/list/visited = state["visited"]
	var/list/queue = state["queue"]
	var/head = state["cursor"]
	var/limit = head + 16
	while(head <= length(queue) && head < limit)
		var/turf/current = queue[head++]
		var/current_key = handle_of(current)
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(current, direction)
			var/neighbor_key = handle_of(neighbor)
			if(!path[neighbor_key] || visited[neighbor_key])
				continue
			visited[neighbor_key] = TRUE
			queue += neighbor
			tree_directions[current_key] = (tree_directions[current_key] || 0) | direction
			tree_directions[neighbor_key] = (tree_directions[neighbor_key] || 0) | get_dir(neighbor, current)
	state["cursor"] = head
	return head <= length(queue)

/datum/generated_station_utility_builder/proc/build_global_pipe_network(list/path, list/tree_directions, list/external_connections, supply as num, index as num) as null
	var/key = path[index]
	var/turf/T = path[key]
	var/direction_mask = (tree_directions[key] || 0) | (external_connections[key] || 0)
	var/list/directions = direction_list(direction_mask)
	var/obj/machinery/atmospherics/pipe/pipe
	switch(length(directions))
		if(1)
			pipe = supply ? make(/obj/machinery/atmospherics/pipe/cap/hidden/supply/generated_station, at = T, dir = directions[1]) : make(/obj/machinery/atmospherics/pipe/cap/hidden/scrubbers/generated_station, at = T, dir = directions[1])
		if(2)
			var/generated_dir = simple_pipe_direction(directions[1], directions[2])
			pipe = supply ? make(/obj/machinery/atmospherics/pipe/simple/hidden/supply/generated_station, at = T, dir = generated_dir) : make(/obj/machinery/atmospherics/pipe/simple/hidden/scrubbers/generated_station, at = T, dir = generated_dir)
		if(3)
			var/missing_direction = (NORTH|SOUTH|EAST|WEST) & ~direction_mask
			pipe = supply ? make(/obj/machinery/atmospherics/pipe/manifold/hidden/supply/generated_station, at = T, dir = missing_direction) : make(/obj/machinery/atmospherics/pipe/manifold/hidden/scrubbers/generated_station, at = T, dir = missing_direction)
		if(4)
			pipe = supply ? new /obj/machinery/atmospherics/pipe/manifold4w/hidden/supply(T) : new /obj/machinery/atmospherics/pipe/manifold4w/hidden/scrubbers(T)
	if(pipe)
		rel_add(result, nameof(result.atmos_objects), pipe)

/datum/generated_station_utility_builder/proc/initialize_global_atmos(obj/machinery/atmospherics/pipe/tank/air/full/generated_station/tank) as null
	var/datum/pipe_network/network = tank.parent?.network
	if(!network?.air)
		return
	var/datum/gas_mixture/network_air = network.air
	if(!network_air.total_moles())
		heat_set(network_air, T20C)
		var/supply_moles = MOLES_CELLSTANDARD * (network_air.return_volume() / CELL_VOLUME) * 50
		network_air.adjust_multi(GAS_O2, supply_moles * O2STANDARD, GAS_N2, supply_moles * N2STANDARD)
	gas_touched(network_air)
	network.reconcile()

/datum/expedition_site
	var/datum/generated_station_utility_topology/station_utilities

/datum/expedition_site/proc/initialize_generated_station_utilities() as num
	if(!station_spec || !station_materialization || station_utilities)
		return FALSE
	var/datum/generated_station_utility_builder/builder = new
	var/datum/generated_station_utility_topology/network = builder.build(station_spec, station_materialization)
	if(network)
		own_move(network, src, nameof(station_utilities))
	spent(builder)
	return !!station_utilities



/// Accessor for the spec var.
/datum/generated_station_utility_builder/proc/spec() as /datum/generated_station_spec
	return spec

/// Accessor for the materialization var.
/datum/generated_station_utility_builder/proc/materialization() as /datum/generated_station_materialization
	return materialization
