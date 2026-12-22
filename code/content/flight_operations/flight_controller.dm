// The flight operations system (was SSflight_operations): vessels, destinations, ports and
// flight plans, with plan processing run by plan_step (1 s). Not on demand:
// every step also re-syncs vessel destinations, which the consoles read even with no plan in flight.
SYSTEM_DEF(flight)
	name = "Flight Operations"
	periodic_runlevels = RUNLEVEL_GAME | RUNLEVEL_POSTGAME
	// The old subsystem depended on SSshuttles (its ships register in REGISTRY_OVERMAP_SHIPS); boot right after it.
	needs = list(/datum/system/shuttles, /datum/system/expedition)
	// rebuild_registry() registers any live expedition sites.
	var/list/destinations = list() //: list(text = /datum/flight_destination)
	var/alist/destination_by_target = alist() //: alist(num|text = text)
	var/list/vessels = list() //: list(text = /datum/flight_vessel)
	var/list/ports = list() //: list(text = /datum/flight_port)
	var/alist/port_by_landmark = alist() //: alist(num|text = text)
	var/list/plans = list() //: list(text = /datum/flight_plan)
	var/tmp/list/current_run //: list(text = /datum/flight_plan)
	/// TRUE while a plan pass that ran out of budget waits to resume.
	VAR_PRIVATE/plans_resuming = FALSE as num

CAPABILITIES(/datum/system/flight)
	owns_many(nameof(destinations))
	owns_many(nameof(plans))
	owns_many(nameof(ports))
	owns_many(nameof(vessels))

/datum/system/flight/initialize()
	initialized = TRUE
	rebuild_registry()
	log_world("World service [name] initialized: [length(vessels)] vessels, [length(destinations)] destinations, [length(ports)] ports.")

/datum/system/flight/proc/rebuild_registry() as null
	var/has_sif = FALSE
	for(var/obj/effect/overmap/visitable/planet/planet as anything in REGISTRY_MEMBERS(REGISTRY_OVERMAP_VISITABLES))
		if(lowertext(planet.name) == "sif")
			has_sif = TRUE
	if(!has_sif)
		new /obj/effect/overmap/visitable/planet/sif/navigation(null)
	var/datum/flight_destination/system = new
	system.set_id("system-vir")
	system.set_name("Vir")
	system.set_description("The Vir system primary.")
	system.set_kind(FLIGHT_DEST_SYSTEM)
	system.set_body_radius(5)
	system.set_body_color("#ffd36a")
	rel_add(src, nameof(destinations), system, system.id)
	for(var/obj/effect/overmap/visitable/target as anything in REGISTRY_MEMBERS(REGISTRY_OVERMAP_VISITABLES))
		register_destination(target)
	normalize_celestial_hierarchy()
	for(var/obj/effect/overmap/visitable/ship/ship as anything in shuttles_ships())
		register_vessel(ship)
	// Ports reference destination IDs, including destinations created while
	// registering vessels. Resolve physical occupancy only after both registries exist.
	register_mapped_ports()
	sync_vessel_ports()
	sync_vessel_destinations()
	// Vessel registration can create destinations which were not present during the
	// initial overmap scan. Normalize after that final source of registry entries.
	normalize_celestial_hierarchy()
	for(var/key in SSexpedition?.sites)
		var/datum/expedition_site/site = expedition_sites()[key]
		if(istype(site))
			register_expedition(site)
	seed_expedition_catalog()

/datum/system/flight/proc/make_id(prefix as text, value as text) as text
	var/safe = lowertext(replacetext("[value]", " ", "-"))
	safe = replacetext(safe, "—", "-")
	var/base = "[prefix]-[safe]"
	var/candidate = base
	var/suffix = 2
	while(destinations?[candidate] || vessels?[candidate])
		candidate = "[base]-[suffix++]"
	return candidate

/datum/system/flight/proc/register_destination(obj/effect/overmap/visitable/target) as /datum/flight_destination
	if(!target || QDELETED(target))
		return null
	var/existing_id = destination_by_target[handle_of(target)]
	if(existing_id)
		return destinations?[existing_id]
	var/datum/flight_destination/destination = new
	destination.set_id(make_id("destination", target.name))
	destination.set_name(target.name)
	destination.set_description(text_or_null(target.desc))
	rel_set(destination, nameof(destination.target), target)
	if(istype(target, /obj/effect/overmap/visitable/planet))
		destination.set_kind(FLIGHT_DEST_SURFACE)
		destination.set_orbit_parent_id("system-vir")
		destination.set_required_capabilities(FLIGHT_CAP_STRATEGIC)
		destination.set_body_radius(3.4)
		destination.set_body_color("#5f9f8b")
		destination.set_orbit_radius(64)
		destination.set_orbit_period(12 HOURS)
		destination.set_orbit_inclination(4)
	else
		destination.set_kind(istype(target, /obj/effect/overmap/visitable/ship) ? FLIGHT_DEST_VESSEL : (target.base ? FLIGHT_DEST_STATION : FLIGHT_DEST_ORBIT))
		destination.set_orbit_parent_id(first_planet_id())
		destination.set_body_radius(destination.kind == FLIGHT_DEST_STATION ? 1.8 : 1.15)
		destination.set_body_color(destination.kind == FLIGHT_DEST_STATION ? "#bda5ff" : "#62d5ff")
		destination.set_orbit_radius(destination.kind == FLIGHT_DEST_STATION ? 14 : 19)
		destination.set_orbit_period(destination.kind == FLIGHT_DEST_STATION ? 45 MINUTES : 60 MINUTES)
		destination.set_orbit_inclination(destination.kind == FLIGHT_DEST_STATION ? -7 : 9)
	destination.set_orbit_phase(35)
	if(lowertext(destination.name) == "southern cross")
		destination.set_orbit_radius(13)
		destination.set_orbit_phase(210)
	if(istype(target, /obj/effect/overmap/visitable/ship/exploration_carrier))
		destination.set_orbit_radius(19)
		destination.set_orbit_phase(42)
	rel_add(src, nameof(destinations), destination, destination.id)
	var/target_ref = handle_of(target) // lookup keyed by the target's handle
	destination_by_target[target_ref] = destination.id
	return destination

/datum/system/flight/proc/first_planet_id() as text
	for(var/id in destinations)
		var/datum/flight_destination/destination = destinations?[id]
		if(destination.kind == FLIGHT_DEST_SURFACE)
			return destination.id
	return "system-vir"

/datum/system/flight/proc/planet_id_named(planet_name as text) as text
	for(var/id in destinations)
		var/datum/flight_destination/destination = destinations?[id]
		if(destination.kind == FLIGHT_DEST_SURFACE && lowertext(destination.name) == lowertext(planet_name))
			return destination.id
	return null

/datum/system/flight/proc/destination_id_named(destination_name as text) as text
	for(var/id in destinations)
		var/datum/flight_destination/destination = destinations?[id]
		if(lowertext(destination.name) == lowertext(destination_name))
			return destination.id
	return null

/datum/system/flight/proc/normalize_celestial_hierarchy() as null
	var/sif_id = planet_id_named("Sif") || first_planet_id()
	for(var/id in destinations)
		var/datum/flight_destination/destination = destinations?[id]
		if(destination.kind == FLIGHT_DEST_STATION)
			destination.set_orbit_parent_id(sif_id)
		else if(destination.kind == FLIGHT_DEST_VESSEL || destination.kind == FLIGHT_DEST_ORBIT)
			if(!destination.orbit_parent_id || destination.orbit_parent_id == "system-vir")
				destination.set_orbit_parent_id(sif_id)

/datum/system/flight/proc/seed_expedition_catalog() as null
	// Reserve one public stop per planet. Deal all specialties before repeats.
	var/list/services /*: list(path) */ = list()
	var/list/contracts /*: list(path) */ = list()
	for(var/mission_path in GLOB.expedition_mission_types)
		if(ispath(mission_path, /datum/expedition_mission/port))
			services += mission_path
		else
			contracts += mission_path
	var/list/remaining /*: list(path) */ = services.Copy()
	for(var/id in destinations.Copy())
		var/datum/flight_destination/planet = destinations?[id]
		if(planet.kind != FLIGHT_DEST_SURFACE)
			continue
		var/site_count = 0
		for(var/site_id in destinations)
			var/datum/flight_destination/site_destination = destinations?[site_id]
			if(site_destination.kind == FLIGHT_DEST_EXPEDITION && site_destination.orbit_parent_id == planet.id)
				site_count++
		while(site_count < 4)
			var/mission_type /*: path */ = pick(contracts)
			if(!site_count && length(services))
				if(!length(remaining))
					remaining = services.Copy()
				mission_type = pick(remaining)
				remaining -= mission_type
			var/difficulty = pick(EXP_DIFF_LOW, EXP_DIFF_LOW, EXP_DIFF_MED, EXP_DIFF_HIGH)
			var/datum/expedition_mission/mission = new mission_type(difficulty)
			mission.faction_type = expedition_pick_faction(difficulty)
			var/datum/expedition_site/site = SSexpedition.create_site_descriptor(mission, difficulty, null, null, planet.id)
			if(!site)
				spent(mission)
				break
			site_count++

/datum/system/flight/proc/sync_vessel_destinations() as null
	var/sif_id = planet_id_named("Sif") || first_planet_id()
	for(var/id in vessels)
		var/datum/flight_vessel/vessel = vessels?[id]
		var/datum/flight_destination/destination = destination_for_target(vessel.ship())
		if(!destination)
			continue
		if(istype(vessel.ship(), /obj/effect/overmap/visitable/ship/exploration_carrier))
			vessel.orbit_parent_id = sif_id
			vessel.docked_port_id = null
			destination.set_orbit_parent_id(sif_id)
			destination.set_orbit_radius(19)
			destination.set_orbit_period(60 MINUTES)
			destination.set_orbit_phase(42)
		else
			destination.set_orbit_parent_id(vessel.orbit_parent_id || sif_id)
			destination.set_orbit_radius(vessel.docked_port_id ? 0 : 11)
		destination.set_orbit_inclination(0)
		if(!istype(vessel.ship(), /obj/effect/overmap/visitable/ship/exploration_carrier))
			destination.set_orbit_period(600)

/datum/system/flight/proc/register_mapped_ports() as null
	rel_clear(src, nameof(ports))
	port_by_landmark.Cut()
	if(length(using_map.station_levels))
		var/station_z = using_map.station_levels[1]
		if(!handle_get(shuttles_registered_shuttle_landmarks()["hangar_3_expedition"]))
			var/turf/general_berth = locate(161, 140, station_z)
			if(istype(get_area(general_berth), /area/hangar/three))
				new /obj/effect/shuttle_landmark/southern_cross/expedition_station/general(general_berth)
		if(!handle_get(shuttles_registered_shuttle_landmarks()["hangar_3_echidna"]))
			var/turf/echidna_berth = locate(155, 141, station_z)
			if(istype(get_area(echidna_berth), /area/hangar/three))
				new /obj/effect/shuttle_landmark/southern_cross/expedition_station/echidna(echidna_berth)
	var/carrier_id = destination_id_named("Exploration Carrier")
	var/station_id = destination_id_named("Southern Cross")
	var/static/list/carrier_port_tags /*: list(text) */ = list(
		"exphangar_1",
		"baby_mammoth_dock",
		"ursula_dock",
		"stargazer_dock",
		"needle_dock",
		"echidna_dock",
	)
	for(var/landmark_tag in shuttles_registered_shuttle_landmarks())
		var/obj/effect/shuttle_landmark/landmark = handle_get(shuttles_registered_shuttle_landmarks()[landmark_tag])
		if(!landmark)
			continue
		var/host_id
		if(landmark.landmark_tag in carrier_port_tags)
			host_id = carrier_id
		else if(landmark.landmark_tag in list("hangar_3_expedition", "hangar_3_echidna"))
			host_id = station_id
		if(!host_id)
			continue
		register_port(landmark, host_id, host_id == station_id ? "southern-cross-hangar-three" : null)

/datum/system/flight/proc/register_port(obj/effect/shuttle_landmark/landmark, host_id as text, group_id = null as text|null) as null
	var/datum/flight_port/port = new
	port.id = "port-[landmark.landmark_tag]"
	port.name = landmark.name
	port.host_destination_id = host_id
	port.serves_destination_ids = list(host_id)
	rel_set(port, nameof(port.landmark), landmark)
	port.berth_group = group_id
	rel_add(src, nameof(ports), port, port.id)
	port_by_landmark[handle_of(landmark)] = port.id

/datum/system/flight/proc/sync_vessel_ports() as null
	for(var/id in ports)
		var/datum/flight_port/port = ports?[id]
		rel_clear(port, nameof(port.occupied_by))
	for(var/id in vessels)
		var/datum/flight_vessel/vessel = vessels?[id]
		if(istype(vessel.ship(), /obj/effect/overmap/visitable/ship/exploration_carrier))
			vessel.docked_port_id = null
			continue
		var/datum/flight_port/current_port = port_for_landmark(vessel.shuttle()?.current_location())
		vessel.docked_port_id = current_port?.id
		if(current_port)
			rel_set(current_port, nameof(current_port.occupied_by), vessel)

/datum/system/flight/proc/set_vessel_docked_port(datum/flight_vessel/vessel, datum/flight_port/new_port) as null
	if(!vessel)
		return
	var/datum/flight_port/old_port = ports?[vessel.docked_port_id]
	if(old_port?.occupied_by() == vessel)
		rel_clear(old_port, nameof(old_port.occupied_by))
	vessel.docked_port_id = new_port?.id
	if(new_port)
		rel_set(new_port, nameof(new_port.occupied_by), vessel)

/datum/system/flight/reactions()
	. = ..()
	. += work_every(1 SECOND, PROC_REF(plan_step), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/datum/system/flight/proc/plan_step(dt as num) as num
	if(!plans_resuming)
		sync_vessel_destinations()
		current_run = plans.Copy()
	plans_resuming = FALSE
	while(length(current_run))
		var/id = current_run[length(current_run)]
		current_run.len--
		var/datum/flight_plan/plan = plans?[id]
		if(!plan || QDELETED(plan))
			own_take_member(src, nameof(plans), id)
			continue
		process_plan(plan)
		SStgui?.refresh_interface("FlightOperations")
		if(KERNEL_OVER_BUDGET)
			plans_resuming = TRUE
			return STEP_YIELD
	return STEP_DONE

/datum/system/flight/proc/process_plan(datum/flight_plan/plan) as null
	if(plan.state == FLIGHT_PLAN_FAILED)
		if(COOLDOWN_LAPSED(plan, terminal_cleanup_at))
			finish_plan(plan)
		return
	if(plan.cancel_requested)
		plan.state = FLIGHT_PLAN_ABORTING
		plan.failure_reason = "Flight cancelled by operator."
		plan.release_leases(TRUE)
		finish_plan(plan)
		return
	if(plan.state == FLIGHT_PLAN_PREPARING)
		var/obj/effect/overmap/visitable/ship/landable/landable = plan.vessel.ship()
		if(istype(landable) && landable.status == SHIP_STATUS_LANDED)
			if(!landable.landmark || !plan.vessel.shuttle())
				plan.fail("The vessel has no open-space departure landmark.")
				return
			plan.state = FLIGHT_PLAN_UNDOCKING
			COOLDOWN_START(plan, departure_deadline, 20 SECONDS)
			plan.vessel.shuttle().short_jump(landable.landmark)
			return
		enter_transit(plan)
		return
	if(plan.state == FLIGHT_PLAN_UNDOCKING)
		var/obj/effect/overmap/visitable/ship/landable/landable = plan.vessel.ship()
		if(istype(landable) && landable.status == SHIP_STATUS_OVERMAP && plan.vessel.shuttle().moving_status == SHUTTLE_IDLE)
			enter_transit(plan)
			return
		if(ELAPSED(plan, departure_deadline, CLOCK_WORLD) > 0)
			plan.fail("The vessel could not complete undocking.")
		return
	if(plan.state == FLIGHT_PLAN_TRANSIT)
		if(COOLDOWN_RUNNING(plan, estimated_arrival_at))
			return
		if(plan.generation_state == FLIGHT_GENERATION_RUNNING)
			plan.state = FLIGHT_PLAN_HOLDING
			return
		if(plan.generation_state == FLIGHT_GENERATION_FAILED)
			plan.fail("Destination generation failed: [plan.generation_stage]")
			return
		plan.state = FLIGHT_PLAN_APPROACH
	if(plan.state == FLIGHT_PLAN_HOLDING)
		if(plan.generation_state == FLIGHT_GENERATION_READY)
			plan.state = FLIGHT_PLAN_APPROACH
		else
			return
	if(plan.state == FLIGHT_PLAN_APPROACH)
		if(!execute_arrival(plan))
			plan.fail("The reserved arrival port became unavailable.")
			return
		if(!plan.arrival_port() && !plan.destination().expedition()?.landing_waypoint)
			plan.state = FLIGHT_PLAN_ARRIVED
			STAMP(plan, arrival_at, CLOCK_WORLD)
			plan.release_leases()
			finish_plan(plan)
			return
		plan.state = FLIGHT_PLAN_ARRIVING
		COOLDOWN_START(plan, departure_deadline, 30 SECONDS)
		return
	if(plan.state == FLIGHT_PLAN_ARRIVING)
		var/obj/effect/overmap/visitable/ship/landable/landable = plan.vessel.ship()
		var/obj/effect/shuttle_landmark/expected_landmark = plan.arrival_port()?.landmark() || plan.destination().expedition()?.landing_waypoint
		if(!plan.vessel.shuttle() || (istype(landable) && landable.status == SHIP_STATUS_LANDED && plan.vessel.shuttle().moving_status == SHUTTLE_IDLE && plan.vessel.shuttle().current_location() == expected_landmark))
			set_vessel_docked_port(plan.vessel, plan.arrival_port())
			plan.state = FLIGHT_PLAN_ARRIVED
			STAMP(plan, arrival_at, CLOCK_WORLD)
			plan.release_leases()
			finish_plan(plan)
			return
		if(ELAPSED(plan, departure_deadline, CLOCK_WORLD) > 0)
			plan.fail("The vessel could not complete its landing sequence.")

/datum/system/flight/proc/enter_transit(datum/flight_plan/plan) as num
	var/datum/expedition_site/departing = plan.origin()?.expedition()
	if(departing?.resident_port && departing.assigned_flight_vessel() == plan.vessel && departing != plan.destination()?.expedition())
		rel_clear(departing, nameof(departing.assigned_flight_vessel))
		rel_clear(departing, nameof(departing.assigned_shuttle))
		if(plan.vessel.active_expedition() == departing)
			rel_clear(plan.vessel, nameof(plan.vessel.active_expedition))
	set_vessel_docked_port(plan.vessel, null)
	plan.state = FLIGHT_PLAN_TRANSIT
	STAMP(plan, departure_at, CLOCK_WORLD)
	COOLDOWN_START(plan, estimated_arrival_at, FLIGHT_DEFAULT_TRANSIT_TIME)
	if(plan.generation_state != FLIGHT_GENERATION_RUNNING)
		return TRUE
	plan.generation_stage = "Generating destination during transit"
	if(SSexpedition.materialize_site(plan.destination().expedition(), plan))
		return TRUE
	plan.fail("Destination generation could not be started.")
	return FALSE

/datum/system/flight/proc/execute_arrival(datum/flight_plan/plan) as num
	var/datum/flight_vessel/vessel = plan.vessel
	var/datum/flight_destination/destination = plan.destination()
	if(vessel.shuttle() && destination.expedition())
		var/datum/expedition_site/site = destination.expedition()
		var/obj/effect/shuttle_landmark/berth = site.landing_waypoint
		var/turf/target = site.berth_origin(vessel.shuttle())
		var/turf/previous = get_turf(berth)
		if(!previous || !target || site.assigned_shuttle() != vessel.shuttle())
			return FALSE
		if(!port_for_landmark(berth))
			register_port(berth, destination.id)
		var/datum/flight_port/port = port_for_landmark(berth)
		// Resident piers are built before a hull is assigned. Only translate the
		// origin of an empty berth, then validate the actual landing footprint.
		if(previous != target)
			if(!site.resident_port || !port || port.occupied_by() || (port.reserved_by() && port.reserved_by() != plan))
				return FALSE
			berth.forceMove(target)
		if(get_turf(berth) != target || !port?.serves(destination.id) || !port.can_accept(vessel, plan))
			if(previous != target)
				berth.forceMove(previous)
			return FALSE
		rel_set(port, nameof(port.reserved_by), plan)
		rel_set(plan, nameof(plan.arrival_port), port)
	if(vessel.shuttle() && plan.arrival_port()?.can_accept(vessel, plan))
		vessel.shuttle().set_destination(plan.arrival_port().landmark())
		vessel.shuttle().short_jump(plan.arrival_port().landmark())
		vessel.orbit_parent_id = destination.orbit_parent_id
		return TRUE
	if(vessel.ship() && destination.kind != FLIGHT_DEST_STATION && destination.kind != FLIGHT_DEST_VESSEL)
		vessel.orbit_parent_id = destination.id
		vessel.docked_port_id = null
		return TRUE
	return FALSE

/datum/system/flight/proc/finish_plan(datum/flight_plan/plan) as null
	own_take_member(src, nameof(plans), plan.id)
	if(plan.vessel?.active_plan == plan)
		own_clear(plan.vessel, nameof(/datum/flight_vessel::active_plan), OWN_DELETE)
		return
	spent(plan)

/datum/system/flight/stat_entry(msg as text)
	return "[..()]V:[length(vessels)] D:[length(destinations)] F:[length(plans)]"

