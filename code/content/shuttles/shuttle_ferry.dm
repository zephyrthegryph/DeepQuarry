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
	/// Both berths have a clear lane on the approach side: the route flies the
	/// same signed offset out of the source and into the destination berth.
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

/datum/shuttle/autodock/ferry/New(_name as text)
	if(landmark_station_tag)
		rel_set(src, nameof(landmark_station), SSshuttles.get_landmark(landmark_station_tag))
	if(landmark_offsite_tag)
		rel_set(src, nameof(landmark_offsite), SSshuttles.get_landmark(landmark_offsite_tag))

	..(_name, get_location_waypoint(location))

	rel_set(src, nameof(next_location), get_location_waypoint(!location))


//Gets the shuttle landmark associated with the given location (defaults to current location)
/datum/shuttle/autodock/ferry/proc/get_location_waypoint(location_id = null as num) as /obj/effect/shuttle_landmark
	if (isnull(location_id))
		location_id = location

	if (location_id == FERRY_LOCATION_STATION)
		return landmark_station()
	return landmark_offsite()

/datum/shuttle/autodock/ferry/short_jump(destination /*: /datum */)
	set_direction(!location) // Heading away from where we currently are
	. = ..()

/datum/shuttle/autodock/ferry/long_jump(destination /*: /obj/effect/shuttle_landmark */, obj/effect/shuttle_landmark/interim, travel_time as num)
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

/// Every ferry has a native persistent frame on the grid configuration, so every ferry offers flight controls.
/datum/shuttle/autodock/ferry/proc/grid_enabled() as num
	return SHUTTLE_GRIDS_ENABLED

/// Energy already includes the effective mass and lever arm of both bodies.
/// Preserve the speed estimate for callers without native contact data.
/datum/shuttle/proc/flight_impact(atom/hull, atom/obstacle, closing_speed as num, crush_energy = 0 as num) as null
	if(closing_speed <= 2 || QDELETED(hull) || hull == obstacle)
		return
	var/amount = round(crush_energy > 0 ? 0.75 * crush_energy : 2.5 * (closing_speed * closing_speed - 4))
	if(amount < 1)
		return
	log_world("SHUTTLE_GRID: [name] impact [hull] at [COORD(hull)] with [obstacle] at [COORD(obstacle)], speed [closing_speed], crush energy [crush_energy], damage budget per side [amount]")
	// Snapshot both surfaces at contact. Keep the two direct hits synchronous
	// so flight and passability see the breach before the next movement.
	var/started = TICK_USAGE_REAL
	var/list/hits = list()
	plan_crush(hull, get_turf(obstacle), obstacle ? handle_of(obstacle) : null, amount, hits)
	if(!QDELETED(obstacle))
		plan_crush(obstacle, get_turf(hull), handle_of(hull), amount, hits)
	var/planned_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	var/list/wave = list(hits, 1, 0, 0, 0)
	if(crush_slice(wave))
		job_cursor(src, PROC_REF(crush_slice), wave, budget = 24)
	log_world("SHUTTLE_GRID: [name] impact plan [planned_ms] ms, immediate [TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)] ms including plan, [length(hits)] targets")

/// Snapshot each ring before any damage replaces a wall. Vacuum breaks the
/// path. Interleave the two bodies by depth so neither waits for the other.
/datum/shuttle/proc/plan_crush(atom/contact, turf/excluded, source_key as num|text, budget as num, list/hits) as null
	var/turf/origin = get_turf(contact)
	if(!origin)
		return
	var/list/seen /*: list(/turf) */ = list(origin)
	var/list/front /*: list(/atom) */ = list(contact)
	for(var/depth in 0 to 3)
		if(!length(front) || budget < length(front))
			break
		var/share = min(1800, round(budget / length(front)))
		budget -= share * length(front)
		var/list/following /*: list(/atom) */ = list()
		var/insert_at = length(hits) + 1
		while(insert_at > 1 && hits[insert_at - 1][1] > depth)
			insert_at--
		for(var/atom/part as anything in front)
			if(QDELETED(part))
				continue
			var/turf/place = get_turf(part)
			hits.Insert(insert_at++, list(list(depth, handle_of(part), part.type, place, share, source_key)))
			if(budget > 0 && depth < 3)
				for(var/direction in GLOB.cardinal)
					var/turf/next_tile = get_step(place, direction)
					if(!next_tile || (next_tile in seen) || next_tile == excluded)
						continue
					seen += next_tile
					var/atom/target = next_tile.density ? next_tile : null
					if(!target)
						for(var/obj/fixture as anything in turf_contents_of_type(next_tile, /obj))
							if(fixture.density && fixture.anchored)
								target = fixture
								break
					if(!target && istype(next_tile, /turf/simulated/floor))
						target = next_tile
					if(target)
						following += target
		front = following

/// Cursor holds the ordered hits, next index, applied count, total and peak ms.
/// Complete each neighbourhood batch before yielding to gameplay.
/datum/shuttle/proc/crush_slice(list/wave) as /list /*returns: list(list(/atom)|num)*/
	var/list/hits = wave[1]
	var/started = TICK_USAGE_REAL
	var/first = wave[2]
	var/outer_open = GLOB.turf_move_open
	GLOB.turf_move_open = TRUE
	try
		while(wave[2] <= length(hits))
			var/list/hit = hits[wave[2]]
			// Never split the contact pair, even when one cell was expensive.
			if(hit[1] && wave[2] != first && TICK_USAGE_REAL - started >= 16)
				break
			wave[2]++
			var/atom/part = handle_get(hit[2])
			if(QDELETED(part) || part.type != hit[3] || get_turf(part) != hit[4])
				continue
			var/atom/other = hit[6] ? handle_get(hit[6]) : null
			part.deal_damage(DAMAGE_BLUNT, hit[5], MELEE, QDELETED(other) ? null : other, flags = DAMAGE_PACKET_HULL_IMPACT)
			wave[3]++
	catch(var/exception/fault)
		if(!outer_open)
			turf_move_finish()
		throw fault
	if(!outer_open)
		turf_move_finish()
	var/elapsed = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	wave[4] += elapsed
	wave[5] = max(wave[5], elapsed)
	if(wave[2] <= length(hits))
		return wave
	log_world("SHUTTLE_GRID: [name] impact resolved [wave[3]]/[length(hits)] cells in [wave[4]] ms, peak slice [wave[5]] ms")
	return null

/datum/shuttle/autodock/ferry/proc/release_helm() as null
	rel_clear(src, nameof(helm_pilot))
	manual_flight = FALSE

/datum/shuttle/autodock/ferry/recover_departure()
	COOLDOWN_RESET(src, assist_arrival)
	release_helm()
	return ..()

/// A pilot sends one authoritative vector per change and refreshes it
/// while held. The native frame expires abandoned vectors independently.
/datum/shuttle/autodock/ferry/proc/helm_command(mob/pilot, command as text, lateral = 0 as num, forward = 0 as num, turn = 0 as num) as num
	if(command == "dock")
		return engage_docking_assist()
	if(command == "return")
		return engage_local_dock()
	if(command == "brake")
		if(!flight_dampen(ship = src))
			return FALSE
	else if(!burn(lateral, forward, turn))
		return FALSE
	if(helm_pilot != pilot)
		rel_set(src, nameof(helm_pilot), pilot)
	manual_flight = TRUE
	return TRUE

/// Return through the departure berth without consuming the far reservation. The native
/// side refuses a ship without a reversible departure lane (a level change with no crossing).
/datum/shuttle/autodock/ferry/proc/engage_local_dock() as num
	if(!grid_enabled())
		return FALSE
	var/duration = 2 SECONDS
	while(duration <= 10 MINUTES)
		if(flight_grid_return(ship = src, duration_ds = duration))
			begin_docking_assist(duration)
			log_world("SHUTTLE_GRID: [name] returning to [current_location()] in [duration / (1 SECOND)] seconds")
			return TRUE
		duration *= 2
	log_world("SHUTTLE_GRID: [name] return to [current_location()] refused by the native frame")
	return FALSE

/datum/shuttle/autodock/ferry/proc/engage_docking_assist() as num
	var/duration = SHUTTLE_APPROACH_TIME
	while(duration <= 10 MINUTES)
		if(flight_grid_assist(ship = src, duration_ds = duration))
			begin_docking_assist(duration)
			log_world("[name] docking assist engaged for [duration / (1 SECOND)] seconds")
			return TRUE
		duration *= 2
	return FALSE

/// Manual flight persists independently of the pilot. Loss of access stops
/// the hull at its current pose. Only an explicit docking command may guide it.
/datum/shuttle/autodock/ferry/proc/helm_wait() as num
	if(manual_flight)
		var/obj/machinery/computer/shuttle_control/console = in_use
		if(helm_pilot)
			var/reason = istype(console) ? console.helm_access_failure(helm_pilot) : "console missing"
			if(reason)
				flight_brake(ship = src)
				rel_clear(src, nameof(helm_pilot))
				log_world("[name] holding position in manual flight: [reason]")
		return 1 SECOND
	if(flight_grid_flying(ship = src))
		return 0.2 SECONDS
	if(COOLDOWN_RUNNING(src, assist_arrival))
		return COOLDOWN_TIMELEFT(src, assist_arrival)
	return 0

/// Scheduled short jumps reuse one hull. Only the visible station leg
/// moves through a mapped corridor when the remote berth is enclosed.
/// A ferry without a mapped lane takes the north-facing default: it
/// leaves and arrives by the exterior cell south of each berth.
/// A through corridor flies grid_route, which applies the one offset at each
/// berth from that berth (start_grid_flight()), so it keeps the mapped sign in
/// both directions: negating it on the way out pointed the departure into the
/// station (the Arrivals left SC Dock 2-C/D by (0, 6) into the deck).
/datum/shuttle/autodock/ferry/short_jump_transfer(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if(!SHUTTLE_GRIDS_ENABLED)
		return ..()
	if(QDELETED(start_location) || QDELETED(destination) || current_location() != start_location || destination != next_location() || (!skip_docking_checks() && !check_undocked()))
		abort_scheduled_approach()
		return
	var/lane = approach_x || approach_y
	var/outbound = lane && station_corridor && start_location == landmark_station()
	var/sign = (through_corridor || outbound || destination == landmark_station()) ? 1 : -1
	var/dx = lane ? sign * approach_x : 0
	var/dy = lane ? sign * approach_y : -1
	if(!start_grid_flight(start_location, destination, outbound, dx, dy, SHUTTLE_APPROACH_TIME, lane ? through_corridor : TRUE, manual_flight))
		abort_scheduled_approach()
		return
	COOLDOWN_RESET(src, assist_arrival)
	if(manual_flight)
		flight_brake(ship = src)
	after(src, manual_flight ? (1 SECOND) : SHUTTLE_APPROACH_TIME, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)

/// Do not let the autodock state machine connect a rejected destination.
/datum/shuttle/autodock/ferry/long_jump_arrived(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if(current_location() == start_location && (transit_x || transit_y) && SHUTTLE_GRIDS_ENABLED)
		abort_scheduled_approach()
		return
	return ..()

/// On evacuation routes the first five seconds detach the ship from its
/// launch deck. The remaining time belongs to the transit or arrival lane.
/datum/shuttle/autodock/ferry/begin_long_transit(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim)
	if((!transit_x && !transit_y) || !SHUTTLE_GRIDS_ENABLED)
		return ..()
	var/outbound = approach_x || approach_y
	if(!start_grid_flight(start_location, interim, outbound, outbound ? approach_x : -transit_x, outbound ? approach_y : -transit_y, SHUTTLE_APPROACH_TIME))
		abort_scheduled_approach()
		return
	after(src, SHUTTLE_APPROACH_TIME, PROC_REF(enter_grid_transit), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)

/datum/shuttle/autodock/ferry/proc/enter_grid_transit(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim) as null
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	if(flight_grid_flying(ship = src))
		after(src, 0.2 SECONDS, PROC_REF(enter_grid_transit), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)
		return
	if(QDELETED(destination) || destination != next_location() || QDELETED(interim) || !attempt_move(interim, TRUE, TRUE))
		if((!QDELETED(interim) && resume_grid_flight()) || !flight_grid_abort(ship = src))
			after(src, 1 SECOND, PROC_REF(enter_grid_transit), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)
			return
		abort_scheduled_approach()
		return
	continue_long_transit(start_location, destination, interim)

/datum/shuttle/autodock/ferry/reserve_long_arrival(obj/effect/shuttle_landmark/destination)
	if((!transit_x && !transit_y) || !SHUTTLE_GRIDS_ENABLED)
		return ..()
	var/outbound = destination != landmark_station()
	var/duration = max(1, round(COOLDOWN_TIMELEFT(src, arrive_time)))
	return start_grid_flight(current_location(), destination, outbound, outbound ? transit_x : approach_x, outbound ? transit_y : approach_y, duration) ? TRUE : -1

/datum/shuttle/autodock/ferry/proc/finish_scheduled_approach(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination) as null
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	var/valid = !QDELETED(start_location) && !QDELETED(destination) && current_location() == start_location && destination == next_location()
	if(valid)
		var/remaining = helm_wait()
		if(remaining)
			after(src, remaining, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
			return
	release_helm()
	// A pilot's return reached the departure berth: redock there and keep the far reservation unused.
	if(valid && flight_grid_redock(ship = src, source = get_turf(start_location)))
		power_net_commit() // the dock transaction paired the departure berth's contacts again
		recover_departure()
		log_world("SHUTTLE_GRID: [name] redocked at [start_location] after manual flight")
		return
	var/committed = valid && (skip_docking_checks() || check_undocked()) && attempt_move(destination, FALSE, TRUE)
	if(!committed)
		if(grid_enabled() && flight_grid_free_active(ship = src))
			// An interrupted manual approach retains the live hull and reservation.
			manual_flight = TRUE
			after(src, 1 SECOND, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
			return
		if((valid && resume_grid_flight()) || !flight_grid_abort(ship = src))
			log_world("SHUTTLE_GRID: [src] could not restore [start_location], keeping cabin isolated")
			after(src, 1 SECOND, PROC_REF(finish_scheduled_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
			return
		power_net_commit() // the abort redocked at the source: its contacts paired again
		abort_scheduled_approach()
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)

/datum/shuttle/autodock/ferry/proc/abort_scheduled_approach() as null
	log_world("SHUTTLE_GRID: [src] approach refused, redocking at [current_location()]")
	recover_departure()
	make_sounds(HYPERSPACE_END)

CAPABILITIES(/datum/shuttle/autodock/ferry)
	ref_one(nameof(helm_pilot))
	ref_one(nameof(landmark_offsite))
	ref_one(nameof(landmark_station))

/// The tag of the landmark a shuttle type starts at. A ferry names its stops rather than a start, and starts at the one its location selects.
/proc/shuttle_start_tag(shuttle_type /*: path */) as text
	if(ispath(shuttle_type, /datum/shuttle/autodock/ferry))
		var/datum/shuttle/autodock/ferry/ferry_type /*: path /datum/shuttle/autodock/ferry */ = shuttle_type
		return initial(ferry_type.location) == FERRY_LOCATION_STATION ? initial(ferry_type.landmark_station_tag) : initial(ferry_type.landmark_offsite_tag)
	var/datum/shuttle/plain_type /*: path /datum/shuttle */ = shuttle_type
	return initial(plain_type.current_location_tag)

/// A fresh approach takes over the helm and replaces any previous ETA.
/datum/shuttle/autodock/ferry/proc/begin_docking_assist(duration as num) as null
	COOLDOWN_RESET(src, assist_arrival)
	COOLDOWN_EXTEND(src, assist_arrival, duration)
	release_helm()
