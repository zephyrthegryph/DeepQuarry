/datum/shuttle/autodock/ferry
	var/location = FERRY_LOCATION_STATION as num	//0 = at area_station, 1 = at area_offsite
	var/direction = FERRY_GOING_TO_STATION as num	//0 = going to station, 1 = going to offsite.

	var/tmp/obj/effect/shuttle_landmark/landmark_station	// the landmark (set the _tag var, New() resolves it)
	var/landmark_station_tag as text|null	// the tag it starts as; resolved into landmark_station at init
	var/tmp/obj/effect/shuttle_landmark/landmark_offsite	// the landmark (set the _tag var, New() resolves it)
	var/landmark_offsite_tag as text|null	// the tag it starts as; resolved into landmark_offsite at init

	/// Signed offset in tiles from a mapped berth. Set one axis on routes
	/// with a clear corridor. An enclosed remote hangar uses the station
	/// corridor in both directions, including departure from the station.
	var/approach_x = 0 as num
	var/approach_y = 0 as num
	var/station_corridor = FALSE as num
	/// Both berths have clear lanes pointing in opposite directions.
	var/through_corridor = FALSE as num
	/// Transit-deck exit for enclosed recovery berths. An enclosed launch
	/// bay uses the opposite end of this corridor for entry.
	var/transit_x = 0 as num
	var/transit_y = 0 as num

	/// An armed helm belongs to the pilot at the launch console, never to a remote viewer.
	var/tmp/mob/helm_pilot
	var/manual_flight = FALSE as num
	COOLDOWN_DECLARE(assist_arrival)

	category = /datum/shuttle/autodock/ferry

/datum/shuttle/autodock/ferry/New(_name)
	if(landmark_station_tag)
		rel_set(src, nameof(landmark_station), SSshuttles.get_landmark(landmark_station_tag))
	if(landmark_offsite_tag)
		rel_set(src, nameof(landmark_offsite), SSshuttles.get_landmark(landmark_offsite_tag))

	..(_name, get_location_waypoint(location))

	rel_set(src, nameof(next_location), get_location_waypoint(!location))


//Gets the shuttle landmark associated with the given location (defaults to current location)
/datum/shuttle/autodock/ferry/proc/get_location_waypoint(location_id = null)
	if (isnull(location_id))
		location_id = location

	if (location_id == FERRY_LOCATION_STATION)
		return landmark_station()
	return landmark_offsite()

/datum/shuttle/autodock/ferry/short_jump(destination)
	set_direction(!location) // Heading away from where we currently are
	. = ..()

/datum/shuttle/autodock/ferry/long_jump(destination, obj/effect/shuttle_landmark/interim, travel_time)
	set_direction(!location) // Heading away from where we currently are
	. = ..()

/datum/shuttle/autodock/ferry/perform_shuttle_move()
	..()
	if (current_location() == landmark_station()) set_location(FERRY_LOCATION_STATION)
	if (current_location() == landmark_offsite()) set_location(FERRY_LOCATION_OFFSITE)

// Once we have arrived where we are going, plot a course back!
/datum/shuttle/autodock/ferry/process_arrived()
	..()
	rel_set(src, nameof(next_location), get_location_waypoint(!location))

// Ferry shuttles should generally always be able to dock.  So read the docking codes off of the target.
/datum/shuttle/autodock/ferry/update_docking_target(obj/effect/shuttle_landmark/location)
	..()
	if(active_docking_controller() && active_docking_controller().docking_codes)
		set_docking_codes(active_docking_controller().docking_codes)

/// the landmark resolved from the _tag var
/datum/shuttle/autodock/ferry/proc/landmark_station() as /obj/effect/shuttle_landmark
	return landmark_station

/// the landmark resolved from the _tag var
/datum/shuttle/autodock/ferry/proc/landmark_offsite() as /obj/effect/shuttle_landmark
	return landmark_offsite

/// Only ferries with a native persistent frame can offer flight controls.
/datum/shuttle/autodock/ferry/proc/grid_enabled()
	return station_corridor && world.params[SHUTTLE_GRID_PARAMETER] == "1"

/// Rust reports the first swept contact after committing the whole physics step.
/// Treat gentle berthing as harmless. Only the two contacting surfaces take
/// damage, through the same material, armour and destruction hooks as other hits.
/datum/shuttle/autodock/ferry/proc/flight_impact(atom/hull, atom/obstacle, closing_speed as num, crush_energy = 0)
	if(closing_speed <= 2 || QDELETED(hull) || hull == obstacle)
		return
	// The solver reports normal kinetic energy above the berthing threshold.
	// Split it between the two contact surfaces. Keep a speed-based minimum
	// for small craft and the direct DM callers that have no mass data.
	var/amount = min(1200, round(max(2.5 * (closing_speed * closing_speed - 4), 0.5 * crush_energy)))
	if(amount < 1)
		return
	log_world("SHUTTLE_GRID: [name] impact [hull] at [COORD(hull)] with [obstacle] at [COORD(obstacle)], speed [closing_speed], crush energy [crush_energy], damage [amount]")
	hull.deal_damage(DAMAGE_BLUNT, amount, MELEE, obstacle, flags = DAMAGE_PACKET_HULL_IMPACT)
	if(!QDELETED(obstacle))
		obstacle.deal_damage(DAMAGE_BLUNT, amount, MELEE, QDELETED(hull) ? null : hull, flags = DAMAGE_PACKET_HULL_IMPACT)

/datum/shuttle/autodock/ferry/proc/release_helm()
	rel_clear(src, nameof(helm_pilot))
	manual_flight = FALSE

/datum/shuttle/autodock/ferry/recover_departure()
	COOLDOWN_RESET(src, assist_arrival)
	release_helm()
	return ..()

/// A pilot sends one authoritative vector per change and refreshes it
/// while held. The native frame expires abandoned vectors independently.
/datum/shuttle/autodock/ferry/proc/helm_command(mob/pilot, command, lateral = 0, forward = 0, turn = 0)
	if(command == "dock")
		return engage_docking_assist()
	if(command == "return")
		return engage_local_dock()
	if(command == "brake")
		flight_brake(ship = src)
	else if(!flight_pilot(ship = src, right = lateral, forward = forward, turn = turn))
		return FALSE
	if(helm_pilot != pilot)
		rel_set(src, nameof(helm_pilot), pilot)
	manual_flight = TRUE
	return TRUE

/// Only ferries with a reversible departure lane can dock at the origin.
/datum/shuttle/autodock/ferry/proc/engage_local_dock()
	return FALSE

/datum/shuttle/autodock/ferry/proc/engage_docking_assist()
	var/duration = MERCHANT_APPROACH_TIME
	while(duration <= 10 MINUTES)
		if(flight_grid_assist(ship = src, duration_ds = duration))
			COOLDOWN_START(src, assist_arrival, duration)
			release_helm()
			log_world("[name] docking assist engaged for [duration / (1 SECOND)] seconds")
			return TRUE
		duration *= 2
	return FALSE

/// Manual flight persists independently of the pilot. Loss of access stops
/// the hull at its current pose. Only an explicit docking command may guide it.
/datum/shuttle/autodock/ferry/proc/helm_wait()
	if(manual_flight)
		var/obj/machinery/computer/shuttle_control/console = in_use
		if(helm_pilot)
			var/reason = istype(console) ? console.helm_access_failure(helm_pilot) : "console missing"
			if(reason)
				flight_brake(ship = src)
				rel_clear(src, nameof(helm_pilot))
				log_world("[name] holding position in manual flight: [reason]")
		return 1 SECOND
	if(COOLDOWN_RUNNING(src, assist_arrival))
		return COOLDOWN_TIMELEFT(src, assist_arrival)
	return 0

/// Scheduled short jumps reuse one hull. Only the visible station leg
/// moves through a mapped corridor when the remote berth is enclosed.
/datum/shuttle/autodock/ferry/short_jump_transfer(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if((!approach_x && !approach_y) || world.params[SHUTTLE_GRID_PARAMETER] != "1")
		return ..()
	if(QDELETED(start_location) || QDELETED(destination) || current_location() != start_location || destination != next_location() || (!skip_docking_checks() && !check_undocked()))
		abort_scheduled_approach()
		return
	var/outbound = station_corridor && start_location == landmark_station()
	var/sign = (outbound || destination == landmark_station()) ? 1 : -1
	var/dx = sign * approach_x
	var/dy = sign * approach_y
	if(!start_grid_coast(start_location, destination, outbound, dx, dy, SHUTTLE_APPROACH_TIME))
		abort_scheduled_approach()
		return
	COOLDOWN_RESET(src, assist_arrival)
	if(manual_flight)
		flight_brake(ship = src)
	after(src, manual_flight ? (1 SECOND) : SHUTTLE_APPROACH_TIME, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)

/// Use one registration and reservation path for every leg, including
/// non-interactive freight and emergency flights with their own deadlines.
/datum/shuttle/autodock/ferry/proc/start_grid_coast(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, outbound, dx, dy, duration)
	if(QDELETED(start_location) || QDELETED(destination) || current_location() != start_location || !destination.is_valid(src) || start_location.cannot_depart(src))
		return FALSE
	var/turf/anchor = interior_origin()
	var/list/hull = list()
	var/list/sections = list()
	for(var/area/A in shuttle_area)
		for(var/turf/T in contents_of(A))
			hull += T
			if(T.icon && !istype(T, /turf/space))
				sections += T
	var/command = outbound ? "grid_leave" : "grid_depart"
	if(through_corridor)
		command = manual_flight ? "grid_free" : "grid_route"
		if(!flight_grid_corridor(manual = manual_flight, ship = src, anchor = anchor, hull = hull, destination = get_turf(destination), approach_x = dx, approach_y = dy, duration_ds = duration, source = get_turf(start_location), sections = sections, departure_x = -dx, departure_y = -dy))
			return FALSE
	else if(!flight_grid_leg(outbound = outbound, ship = src, anchor = anchor, hull = hull, destination = get_turf(destination), approach_x = dx, approach_y = dy, duration_ds = duration, source = get_turf(start_location), sections = sections))
		return FALSE
	if(through_corridor || station_corridor || outbound || dx || destination == landmark_transition())
		log_world("SHUTTLE_GRID: [src] [command] to [destination] via ([dx], [dy]) with [length(hull)] turfs and [length(sections)] exterior sections")
	else
		log_world("SHUTTLE_GRID: [src] approaching [destination] from [dy] tiles on Y with [length(hull)] turfs and [length(sections)] exterior sections")
	return TRUE

/// Do not let the autodock state machine connect a rejected destination.
/datum/shuttle/autodock/ferry/long_jump_arrived(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if(current_location() == start_location && (transit_x || transit_y) && world.params[SHUTTLE_GRID_PARAMETER] == "1")
		abort_scheduled_approach()
		return
	return ..()

/// On evacuation routes the first five seconds detach the ship from its
/// launch deck. The remaining time belongs to the transit or arrival lane.
/datum/shuttle/autodock/ferry/begin_long_transit(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim)
	if((!transit_x && !transit_y) || world.params[SHUTTLE_GRID_PARAMETER] != "1")
		return ..()
	var/outbound = approach_x || approach_y
	if(!start_grid_coast(start_location, interim, outbound, outbound ? approach_x : -transit_x, outbound ? approach_y : -transit_y, SHUTTLE_APPROACH_TIME))
		abort_scheduled_approach()
		return
	after(src, SHUTTLE_APPROACH_TIME, PROC_REF(enter_grid_transit), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)

/datum/shuttle/autodock/ferry/proc/enter_grid_transit(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim)
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	if(QDELETED(destination) || destination != next_location() || QDELETED(interim) || !attempt_move(interim, TRUE, TRUE))
		if(!flight_grid_abort(ship = src))
			after(src, 1 SECOND, PROC_REF(enter_grid_transit), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)
			return
		abort_scheduled_approach()
		return
	continue_long_transit(start_location, destination, interim)

/datum/shuttle/autodock/ferry/reserve_long_arrival(obj/effect/shuttle_landmark/destination)
	if((!transit_x && !transit_y) || world.params[SHUTTLE_GRID_PARAMETER] != "1")
		return ..()
	var/outbound = destination != landmark_station()
	var/duration = max(1, round(COOLDOWN_TIMELEFT(src, arrive_time)))
	return start_grid_coast(current_location(), destination, outbound, outbound ? transit_x : approach_x, outbound ? transit_y : approach_y, duration) ? TRUE : -1

/datum/shuttle/autodock/ferry/proc/finish_scheduled_approach(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	var/valid = !QDELETED(start_location) && !QDELETED(destination) && current_location() == start_location && destination == next_location()
	if(valid && grid_enabled())
		var/remaining = helm_wait()
		if(remaining)
			after(src, remaining, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
			return
	release_helm()
	var/committed = valid && (skip_docking_checks() || check_undocked()) && attempt_move(destination, FALSE, TRUE)
	if(!committed)
		if(grid_enabled() && flight_grid_free_active(ship = src))
			// An interrupted manual approach retains the live hull and reservation.
			manual_flight = TRUE
			after(src, 1 SECOND, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
			return
		if(!flight_grid_abort(ship = src))
			log_world("SHUTTLE_GRID: [src] could not restore [start_location], keeping cabin isolated")
			after(src, 1 SECOND, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
			return
		abort_scheduled_approach()
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)

/datum/shuttle/autodock/ferry/proc/abort_scheduled_approach()
	log_world("SHUTTLE_GRID: [src] approach refused, redocking at [current_location()]")
	recover_departure()
	make_sounds(HYPERSPACE_END)

CAPABILITIES(/datum/shuttle/autodock/ferry)
	ref_one(nameof(helm_pilot))
	ref_one(nameof(landmark_offsite))
	ref_one(nameof(landmark_station))

/// The tag of the landmark a shuttle type starts at. A ferry names its stops rather than a start, and starts at the one its location selects.
/proc/shuttle_start_tag(shuttle_type)
	if(ispath(shuttle_type, /datum/shuttle/autodock/ferry))
		var/datum/shuttle/autodock/ferry/ferry_type = shuttle_type
		return initial(ferry_type.location) == FERRY_LOCATION_STATION ? initial(ferry_type.landmark_station_tag) : initial(ferry_type.landmark_offsite_tag)
	var/datum/shuttle/plain_type = shuttle_type
	return initial(plain_type.current_location_tag)
