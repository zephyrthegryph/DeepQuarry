/obj/effect/overmap/visitable/planet/sif/navigation
	name = "Sif"
	desc = "The frozen garden world at the heart of inhabited Vir space."
	surface_color = "#477761"
	water_color = "#315f82"
	icecaps = "ice"

/obj/effect/overmap/visitable/ship/exploration_carrier
	name = "Exploration Carrier"
	desc = "Southern Cross expedition carrier and mobile hangar complex."
	vessel_mass = 250000
	vessel_size = SHIP_SIZE_LARGE

/// Physical station berth used by carrier-based expedition craft.
/obj/effect/shuttle_landmark/southern_cross/expedition_station
	name = "Southern Cross Hangar Three"
	landmark_tag = "hangar_3"
	base_area = /area/hangar/three
	base_turf = /turf/simulated/floor/reinforced
	use_docking_codes = FALSE
	var/list/accepted_shuttles //: list(text)

/obj/effect/shuttle_landmark/southern_cross/expedition_station/proc/accepts_shuttle(datum/shuttle/shuttle) as num
	return !LAZYLEN(accepted_shuttles) || (shuttle?.name in accepted_shuttles)

/obj/effect/shuttle_landmark/southern_cross/expedition_station/general
	landmark_tag = "hangar_3_expedition"
	accepted_shuttles = list("Stargazer", "Baby_mammoth", "Ursula", "Needle")

/obj/effect/shuttle_landmark/southern_cross/expedition_station/echidna
	name = "Southern Cross Hangar Three - Echidna alignment"
	landmark_tag = "hangar_3_echidna"
	accepted_shuttles = list("Echidna")

/datum/flight_destination
	var/id as text|null
	var/name = "Unknown Destination" as text
	var/description = "No navigational data is available." as text
	var/kind = FLIGHT_DEST_ORBIT as text
	/// Celestial body whose transform this destination inherits.
	var/orbit_parent_id //: text
	var/x = 0 as num
	var/y = 0 as num
	var/orbit_radius = 0 as num
	var/orbit_period = 0 as num
	var/orbit_phase = 0 as num
	var/orbit_inclination = 0 as num
	var/body_radius = 1 as num
	var/body_color = "#93a9c7" as text
	var/surface_latitude as num|null
	var/surface_longitude as num|null
	var/required_capabilities = 0 as num
	var/tmp/atom/target
	var/tmp/datum/expedition_site/expedition
	var/discovered = TRUE as num
	/// Relation list: the flight plans leasing this destination (a destroyed plan leaves it).
	var/list/datum/flight_plan/active_plans

/datum/flight_destination/proc/is_available() as num
	if(kind == FLIGHT_DEST_SYSTEM)
		return FALSE
	if(expedition())
		return !QDELETED(expedition()) && expedition().status != EXP_STATUS_EXPIRED
	return target() && !QDELETED(target())

/datum/flight_vessel
	var/id as text|null
	var/name = "Unregistered Vessel" as text
	var/capabilities = 0 as num
	var/tmp/obj/effect/overmap/visitable/ship/ship
	var/tmp/datum/shuttle/autodock/overmap/shuttle
	var/datum/flight_plan/active_plan
	var/tmp/datum/expedition_site/active_expedition
	/// Authoritative celestial context; replaces hidden overmap tile coordinates.
	var/orbit_parent_id as text|null
	/// Reserved port occupied by the vessel, if physically docked.
	var/docked_port_id as text|null

CAPABILITIES(/datum/flight_vessel)
	owns_one(nameof(active_plan), /datum/flight_plan)
	ref_one(nameof(ship), /obj/effect/overmap/visitable/ship)
	ref_one(nameof(shuttle), /datum/shuttle/autodock/overmap)
	ref_one(nameof(active_expedition), /datum/expedition_site)


/datum/flight_vessel/proc/has_capabilities(required as num) as num
	return (capabilities & required) == required

/datum/flight_vessel/proc/current_destination_id() as text
	if(docked_port_id)
		var/datum/flight_port/port = SSflight?.ports[docked_port_id]
		if(port?.host_destination_id)
			return port.host_destination_id
	return orbit_parent_id

/datum/flight_port
	var/id as text|null
	var/name = "Unnamed port" as text
	/// Destination which owns this physical port.
	var/host_destination_id //: text
	/// Logical destinations whose routes may terminate at this port. The physical
	/// host remains authoritative for rendering and occupancy.
	var/list/serves_destination_ids //: list(null|text)
	var/tmp/obj/effect/shuttle_landmark/landmark
	var/tmp/datum/flight_vessel/occupied_by
	var/tmp/datum/flight_plan/reserved_by
	/// Ports in the same physical bay exclude one another even when their alignment landmarks differ.
	var/berth_group as text|null


CAPABILITIES(/datum/flight_port)
	ref_one(nameof(landmark), /obj/effect/shuttle_landmark)
	ref_one(nameof(occupied_by), /datum/flight_vessel)
	ref_one(nameof(reserved_by), /datum/flight_plan)

/datum/flight_port/proc/serves(destination_id) as num
	return host_destination_id == destination_id || (destination_id in serves_destination_ids)

/datum/flight_port/proc/can_accept(datum/flight_vessel/vessel, datum/flight_plan/requesting_plan) as num
	if(!vessel?.shuttle() || !landmark() || QDELETED(landmark()) || !landmark().is_valid(vessel.shuttle()))
		return FALSE
	if(istype(landmark(), /obj/effect/shuttle_landmark/southern_cross/expedition_station))
		var/obj/effect/shuttle_landmark/southern_cross/expedition_station/station_berth = landmark()
		if(!station_berth.accepts_shuttle(vessel.shuttle()))
			return FALSE
	if(berth_group)
		for(var/id in SSflight.ports)
			var/datum/flight_port/sibling = SSflight.ports[id]
			if(sibling != src && sibling.berth_group == berth_group && (sibling.occupied_by() || (sibling.reserved_by() && sibling.reserved_by() != requesting_plan)))
				return FALSE
	if(occupied_by() && occupied_by() != vessel)
		return FALSE
	return !reserved_by() || reserved_by() == requesting_plan

/datum/flight_plan
	var/id as text|null
	var/datum/flight_vessel/vessel
	var/tmp/datum/flight_destination/origin
	var/tmp/datum/flight_destination/destination
	var/tmp/datum/flight_port/arrival_port
	var/state = FLIGHT_PLAN_DRAFT as num
	var/failure_reason as text|null
	var/created_at = 0 as num
	var/departure_at = 0 as num
	var/arrival_at = 0 as num
	COOLDOWN_DECLARE(estimated_arrival_at)
	COOLDOWN_DECLARE(departure_deadline)
	COOLDOWN_DECLARE(terminal_cleanup_at)
	var/generation_state = FLIGHT_GENERATION_NONE as num
	var/generation_progress = 0 as num
	var/generation_stage = "Not required" as text
	var/cancel_requested = FALSE as num

CAPABILITIES(/datum/flight_plan)
	ref_one(nameof(vessel), /datum/flight_vessel)
	ref_one(nameof(origin), /datum/flight_destination)
	ref_one(nameof(destination), /datum/flight_destination)
	ref_one(nameof(arrival_port), /datum/flight_port)

/datum/flight_plan/New(datum/flight_vessel/new_vessel, datum/flight_destination/new_origin, datum/flight_destination/new_destination)
	..()
	rel_set(src, nameof(vessel), new_vessel)
	rel_set(src, nameof(origin), new_origin)
	rel_set(src, nameof(destination), new_destination)
	if(destination())
		rel_add(destination(), nameof(/datum/flight_destination::active_plans), src)
	STAMP(src, created_at, CLOCK_WORLD)
	id = "flight-[REF(src)]"
	if(destination()?.expedition() && destination().expedition().z_level <= 0)
		generation_state = FLIGHT_GENERATION_QUEUED
		generation_stage = "Awaiting departure"

// its leases are released.
/datum/flight_plan/on_destroy(force as num)
	release_leases(state != FLIGHT_PLAN_ARRIVED)
	..()

/datum/flight_plan/proc/release_leases(release_assignment = FALSE as num) as null
	if(destination())
		rel_remove(destination(), nameof(/datum/flight_destination::active_plans), src)
	if(arrival_port()?.reserved_by == src)
		rel_clear(arrival_port(), nameof(/datum/flight_port::reserved_by))
	// A plan whose destination was unregistered (a forced station release) has no site to release: without
	// the site check, a plan with no vessel compared null with null and cleared a null site.
	var/datum/expedition_site/site = destination()?.expedition()
	if(release_assignment && site && site.assigned_flight_vessel() == vessel)
		rel_clear(site, nameof(/datum/expedition_site::assigned_flight_vessel))
		rel_clear(site, nameof(/datum/expedition_site::assigned_shuttle))
		if(vessel?.active_expedition() == site)
			rel_clear(vessel, nameof(vessel.active_expedition))

/datum/flight_plan/proc/state_name() as text
	switch(state)
		if(FLIGHT_PLAN_DRAFT) return "Flight plan ready"
		if(FLIGHT_PLAN_PREPARING) return "Preparing"
		if(FLIGHT_PLAN_UNDOCKING) return "Undocking"
		if(FLIGHT_PLAN_TRANSIT) return "In transit"
		if(FLIGHT_PLAN_HOLDING) return "Holding for destination"
		if(FLIGHT_PLAN_APPROACH) return "Approach"
		if(FLIGHT_PLAN_ARRIVING) return "Landing"
		if(FLIGHT_PLAN_ARRIVED) return "Arrived"
		if(FLIGHT_PLAN_ABORTING) return "Aborting"
		if(FLIGHT_PLAN_FAILED) return "Failed"
	return "Unknown"

/datum/flight_plan/proc/start() as num
	if(state != FLIGHT_PLAN_DRAFT || !vessel || !destination()?.is_available())
		return FALSE
	if(!vessel.has_capabilities(destination().required_capabilities))
		fail("Vessel lacks the capabilities required for this destination.")
		return FALSE
	if(destination().kind == FLIGHT_DEST_STATION)
		rel_set(src, nameof(arrival_port), SSflight.reserve_arrival_port(src))
		if(!arrival_port())
			fail("No compatible station berth is available.")
			return FALSE
	if(destination().kind == FLIGHT_DEST_VESSEL)
		rel_set(src, nameof(arrival_port), SSflight.reserve_arrival_port(src))
		if(!arrival_port())
			fail("No compatible arrival port is available.")
			return FALSE
	state = FLIGHT_PLAN_PREPARING
	COOLDOWN_START(src, estimated_arrival_at, FLIGHT_DEFAULT_TRANSIT_TIME)
	if(generation_state == FLIGHT_GENERATION_QUEUED)
		generation_state = FLIGHT_GENERATION_RUNNING
		generation_stage = "Reserving destination"
	log_world("Flight plan [id] engaged: [vessel.name] from [origin()?.name || "local orbit"] to [destination().name].")
	return TRUE

/datum/flight_plan/proc/fail(reason as text) as null
	if(state == FLIGHT_PLAN_FAILED || state == FLIGHT_PLAN_ARRIVED)
		return
	failure_reason = reason
	state = FLIGHT_PLAN_FAILED
	release_leases(TRUE)
	COOLDOWN_START(src, terminal_cleanup_at, 10 SECONDS)
	log_world("Flight plan [id] for [vessel?.name || "unknown vessel"] failed: [reason]")

/datum/flight_plan/proc/request_abort() as num
	if(state == FLIGHT_PLAN_ARRIVED || state == FLIGHT_PLAN_ABORTING)
		return FALSE
	cancel_requested = TRUE
	return TRUE

/// Accessor for the landmark var.
/datum/flight_port/proc/landmark() as /obj/effect/shuttle_landmark
	return landmark

/// Accessor for the origin var.
/datum/flight_plan/proc/origin() as /datum/flight_destination
	return origin

/// Accessor for the ship var.
/datum/flight_vessel/proc/ship() as /obj/effect/overmap/visitable/ship
	return ship

/// Accessor for the occupied_by var.
/datum/flight_port/proc/occupied_by() as /datum/flight_vessel
	return occupied_by

/// Accessor for the reserved_by var.
/datum/flight_port/proc/reserved_by() as /datum/flight_plan
	return reserved_by

/// Accessor for the expedition var.
/datum/flight_destination/proc/expedition() as /datum/expedition_site
	return expedition

/// Accessor for the destination var.
/datum/flight_plan/proc/destination() as /datum/flight_destination
	return destination

/// Accessor for the arrival_port var.
/datum/flight_plan/proc/arrival_port() as /datum/flight_port
	return arrival_port

/// Accessor for the shuttle var.
/datum/flight_vessel/proc/shuttle() as /datum/shuttle/autodock/overmap
	return shuttle

/// Accessor for the target var.
/datum/flight_destination/proc/target() as /atom
	return target

/// Accessor for the active_expedition var.
/datum/flight_vessel/proc/active_expedition() as /datum/expedition_site
	return active_expedition


CAPABILITIES(/datum/flight_destination)
	ref_many(nameof(active_plans))
	ref_one(nameof(target), /atom)
	ref_one(nameof(expedition), /datum/expedition_site)
