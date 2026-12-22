// The flight operations system's API (code/modules/flight_operations/flight_controller.dm declares the system).
//
//   SSflight.register_vessel(ship) / unregister_vessel(ship, id) / vessel_for_ship(ship)   vessels
//   SSflight.destination_by_id(id) / index_destination_target(destination)                    destination lookups
//   SSflight.register_expedition(site) / unregister_destination(id) / destination_for_target(target)   destinations
//   SSflight.reserve_arrival_port(...) / port_for_landmark(landmark)    ports
//   SSflight.create_plan(vessel, destination)                       a flight plan

/datum/system/flight/proc/register_vessel(obj/effect/overmap/visitable/ship/ship) as /datum/flight_vessel
	if(!ship || QDELETED(ship))
		return null
	var/existing_id = ship.flight_vessel_id
	if(existing_id)
		var/datum/flight_vessel/existing = vessels?[existing_id]
		if(istype(ship, /obj/effect/overmap/visitable/ship/landable))
			var/obj/effect/overmap/visitable/ship/landable/landable = ship
			rel_set(existing, nameof(existing.shuttle), shuttles_shuttles()[landable.shuttle])
			if(existing.shuttle())
				existing.capabilities |= FLIGHT_CAP_LAND | FLIGHT_CAP_EXPEDITION
		return existing
	var/datum/flight_vessel/vessel = new
	vessel.id = make_id("vessel", ship.name)
	vessel.name = ship.name
	rel_set(vessel, nameof(vessel.ship), ship)
	vessel.capabilities = FLIGHT_CAP_STRATEGIC | FLIGHT_CAP_DOCK
	if(istype(ship, /obj/effect/overmap/visitable/ship/landable))
		var/obj/effect/overmap/visitable/ship/landable/landable = ship
		rel_set(vessel, nameof(vessel.shuttle), shuttles_shuttles()[landable.shuttle])
		vessel.capabilities |= FLIGHT_CAP_LAND | FLIGHT_CAP_EXPEDITION
	rel_add(src, nameof(vessels), vessel, vessel.id)
	ship.flight_vessel_id = vessel.id
	register_destination(ship)
	var/obj/effect/overmap/visitable/physical_target
	if(vessel.shuttle()?.current_location())
		physical_target = waypoint_sector(vessel.shuttle().current_location())
	var/datum/flight_destination/physical_context = destination_for_target(physical_target)
	vessel.orbit_parent_id = physical_context?.orbit_parent_id || planet_id_named("Sif") || first_planet_id()
	if(vessel.shuttle()?.current_location())
		var/datum/flight_port/current_port = port_for_landmark(vessel.shuttle().current_location())
		if(current_port)
			vessel.docked_port_id = current_port.id
			rel_set(current_port, nameof(current_port.occupied_by), vessel)
	else if(istype(ship, /obj/effect/overmap/visitable/ship/exploration_carrier))
		vessel.orbit_parent_id = planet_id_named("Sif") || first_planet_id()
		vessel.docked_port_id = null
	return vessel

/datum/system/flight/proc/vessel_for_ship(obj/effect/overmap/visitable/ship/ship) as /datum/flight_vessel
	var/id = ship?.flight_vessel_id
	return vessels?[id]

/datum/system/flight/proc/register_expedition(datum/expedition_site/site) as /datum/flight_destination
	if(!site || QDELETED(site))
		return null
	if(site.flight_destination_id && destinations?[site.flight_destination_id])
		return destinations?[site.flight_destination_id]
	var/datum/flight_destination/destination = new
	destination.set_id(make_id("expedition", site.name))
	destination.set_name(site.name)
	var/brief = site.mission?.desc || "A procedurally surveyed expedition site."
	switch(site.mission?.situation)
		if("lockdown")
			brief += " Lockdown in effect. Keep to the public concourse."
		if("takeover")
			brief += " Hostile boarding party reported inside."
		if("outage")
			brief += " Counter power out. Bring a charged cell."
		if("abandoned")
			brief += " No response from station personnel."
		if("open")
			brief += " Trading open. Staff only beyond the orange stripe."
	destination.set_description(brief)
	destination.set_kind(FLIGHT_DEST_EXPEDITION)
	rel_set(destination, nameof(destination.expedition), site)
	rel_set(destination, nameof(destination.target), site.overmap_sector())
	destination.set_required_capabilities(FLIGHT_CAP_EXPEDITION | FLIGHT_CAP_LAND)
	destination.set_orbit_parent_id(site.parent_destination_id || first_planet_id())
	destination.set_body_radius(0.45)
	destination.set_body_color("#ffc45c")
	destination.set_surface_latitude(rand(-75, 75))
	destination.set_surface_longitude(rand(-180, 180))
	rel_add(src, nameof(destinations), destination, destination.id)
	index_destination_target(destination)
	site.flight_destination_id = destination.id
	return destination

/datum/system/flight/proc/unregister_destination(id as text) as null
	var/datum/flight_destination/destination = destinations?[id]
	if(!destination)
		return
	if(destination.target())
		destination_by_target.Remove(handle_of(destination.target()))
	var/obj/effect/shuttle_landmark/berth = destination.expedition()?.landing_waypoint
	if(berth)
		var/datum/flight_port/port = port_for_landmark(berth)
		if(port && port.host_destination_id == id)
			port_by_landmark.Remove(handle_of(berth))
			own_take_member(src, nameof(ports), port.id)
			spent(port)
	own_take_member(src, nameof(destinations), id)
	spent(destination)

/datum/system/flight/proc/destination_for_target(atom/target) as /datum/flight_destination
	if(!target)
		return null
	var/id = destination_by_target[handle_of(target)]
	return destinations?[id]

/datum/system/flight/proc/reserve_arrival_port(datum/flight_plan/plan) as /datum/flight_port
	if(!plan?.vessel?.shuttle())
		return null
	for(var/id in ports)
		var/datum/flight_port/port = ports?[id]
		if(!port.serves(plan.destination().id) || !port.can_accept(plan.vessel, plan))
			continue
		rel_set(port, nameof(port.reserved_by), plan)
		return port
	return null

/datum/system/flight/proc/port_for_landmark(obj/effect/shuttle_landmark/landmark) as /datum/flight_port
	return ports?[port_by_landmark[handle_of(landmark)]]

/datum/system/flight/proc/create_plan(datum/flight_vessel/vessel, destination_id as text) as /datum/flight_plan
	var/datum/flight_destination/destination = destinations?[destination_id]
	if(!vessel || !destination?.is_available() || vessel.active_plan)
		return null
	if(destination.expedition())
		var/datum/expedition_site/site = destination.expedition()
		if(site.contract_ship || (vessel.active_expedition() && vessel.active_expedition() != site) || (site.assigned_flight_vessel() && site.assigned_flight_vessel() != vessel))
			return null
		rel_set(site, nameof(site.assigned_flight_vessel), vessel)
		rel_set(site, nameof(site.assigned_shuttle), vessel.shuttle())
		rel_set(vessel, nameof(vessel.active_expedition), site)
	var/datum/flight_destination/origin = destinations?[vessel.current_destination_id()]
	var/datum/flight_plan/plan = new(vessel, origin, destination)
	rel_set(vessel, nameof(vessel.active_plan), plan) // the vessel owns its active plan; plans is the service's id lookup
	rel_add(src, nameof(plans), plan, plan.id)
	return plan

/// Drops a ship's flight vessel (the ship is leaving the world).
/datum/system/flight/proc/unregister_vessel(obj/effect/overmap/visitable/ship/ship, vessel_id as text) as null
	var/datum/flight_vessel/vessel = own_take_member(src, nameof(vessels), vessel_id)
	if(vessel)
		ship.flight_vessel_id = null
		spent(vessel)

/datum/system/flight/proc/destination_by_id(id as text) as /datum/flight_destination
	return destinations?[id]

/// Makes a destination the one found for its overmap target.
/datum/system/flight/proc/index_destination_target(datum/flight_destination/destination) as null
	if(destination.target())
		destination_by_target[handle_of(destination.target())] = destination.id
