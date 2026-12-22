// Formerly /datum/shuttle/ferry/supply
/datum/shuttle/autodock/ferry/supply
	var/away_location = FERRY_LOCATION_OFFSITE as num	//the location to hide at while pretending to be in-transit
	var/late_chance = 80 as num
	var/max_late_time = 300 as num
	shuttle_flags = SHUTTLE_FLAGS_PROCESS|SHUTTLE_FLAGS_SUPPLY
	category = /datum/shuttle/autodock/ferry/supply

/datum/shuttle/autodock/ferry/supply/short_jump(obj/effect/shuttle_landmark/destination)
	if(moving_status != SHUTTLE_IDLE)
		return

	if(isnull(location))
		return

	// Set the supply shuttle displays to read out the ETA
	// No source: a signal's source is an /obj (the sending device) and the shuttle is a datum; the displays read only the command.
	var/datum/signal/S = new()
	S.data = list("command" = "supply")
	var/datum/radio_frequency/F = SSradio.return_frequency(1435)
	F.post_signal(null, S)

	//it would be cool to play a sound here
	set_moving_status(SHUTTLE_WARMUP)
	publish_schedule()
	after(src, warmup_time*10, PROC_REF(supply_warmed_up), with = list(destination))

/datum/shuttle/autodock/ferry/supply/proc/supply_warmed_up(obj/effect/shuttle_landmark/destination) as null
	make_sounds(HYPERSPACE_WARMUP)
	after(src, 5 SECONDS, PROC_REF(supply_depart), with = list(destination)) // so the sound finishes.

/datum/shuttle/autodock/ferry/supply/proc/supply_depart(obj/effect/shuttle_landmark/destination) as null
	if (moving_status == SHUTTLE_IDLE)
		make_sounds(HYPERSPACE_END)
		return	//someone cancelled the launch

	if (at_station() && forbidden_atoms_check())
		//cancel the launch because of forbidden atoms. announce over supply channel?
		set_moving_status(SHUTTLE_IDLE)
		make_sounds(HYPERSPACE_END)
		return

	if (!at_station())	//at centcom
		SSmail.create_mail()
		SSsupply.buy()

	//We pretend it's a long_jump by making the shuttle stay at centcom for the "in-transit" period.
	var/obj/effect/shuttle_landmark/away_waypoint = get_location_waypoint(away_location)
	set_moving_status(SHUTTLE_INTRANSIT)

	//wait ETA here, plus a late arrival sometimes.
	var/travel_time = clamp(supply_movetime(), 0, INFINITY)
	COOLDOWN_START(src, arrive_time, travel_time)
	var/wait = travel_time
	if (next_location() != away_waypoint && prob(late_chance))
		wait += rand(0,max_late_time)
	// Cargo bays are enclosed. Reserve the berth throughout travel. The station's bay is deck plate on every side
	// (shuttle_grid_berth_clearance, docking_end_to_end/supply_berth), so the lane is always at the depot: leaving
	// it (grid_leave, outbound) toward the station and arriving at it (grid_depart) from it; the station end is the
	// transfer.
	if((approach_x || approach_y) && SHUTTLE_GRIDS_ENABLED)
		var/flight_wait = max(round(wait), SHUTTLE_APPROACH_TIME)
		COOLDOWN_EXTEND(src, arrive_time, flight_wait)
		var/outbound = current_location() == away_waypoint
		log_world("SHUTTLE_GRID: [src] flies its depot lane ([approach_x], [approach_y]) [outbound ? "out of [current_location()]" : "into [destination]"]; the station bay end is a transfer")
		if(destination != next_location() || !start_grid_flight(current_location(), destination, outbound, approach_x, approach_y, flight_wait))
			abort_scheduled_approach()
			return
		after(src, flight_wait, PROC_REF(supply_grid_arrive), with = list(destination, away_waypoint), keeps_dead = TRUE)
		return
	if(next_location() == away_waypoint)
		attempt_move(away_waypoint)
	after(src, wait, PROC_REF(supply_arrive), with = list(destination, away_waypoint))

/datum/shuttle/autodock/ferry/supply/proc/supply_grid_arrive(obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/away_waypoint) as null
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	if(flight_grid_flying(ship = src))
		after(src, 0.2 SECONDS, PROC_REF(supply_grid_arrive), with = list(destination, away_waypoint), keeps_dead = TRUE)
		return
	if(QDELETED(destination) || destination != next_location() || !attempt_move(destination, FALSE, TRUE))
		if((!QDELETED(destination) && resume_grid_flight()) || !flight_grid_abort(ship = src))
			after(src, 1 SECOND, PROC_REF(supply_grid_arrive), with = list(destination, away_waypoint), keeps_dead = TRUE)
			return
		abort_scheduled_approach()
		return
	set_moving_status(SHUTTLE_IDLE)
	make_sounds(HYPERSPACE_END)
	if(destination == away_waypoint)
		SSsupply.sell()

/datum/shuttle/autodock/ferry/supply/proc/supply_arrive(obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/away_waypoint) as null
	if (next_location() != away_waypoint)
		attempt_move(destination)

	set_moving_status(SHUTTLE_IDLE)
	make_sounds(HYPERSPACE_END)

	if (!at_station())	//at centcom
		SSsupply.sell()

// returns 1 if the supply shuttle should be prevented from moving because it contains forbidden atoms
/datum/shuttle/autodock/ferry/supply/proc/forbidden_atoms_check() as num
	if (!at_station())
		return 0	//if badmins want to send mobs or a nuke on the supply shuttle from centcom we don't care

	for(var/area/A in shuttle_area)
		if(SSsupply.forbidden_atoms_check(A))
			return 1

/datum/shuttle/autodock/ferry/supply/proc/at_station() as num
	return (!location)

//returns 1 if the shuttle is idle and we can still mess with the cargo shopping list
/datum/shuttle/autodock/ferry/supply/proc/idle() as num
	return (moving_status == SHUTTLE_IDLE)

//returns the ETA in minutes
/datum/shuttle/autodock/ferry/supply/proc/eta_minutes() as num
	return round((arrive_time - world.time) / (1 MINUTE)) // Floor, so it's an actual timer

// returns the ETA in seconds
/datum/shuttle/autodock/ferry/supply/proc/eta_seconds() as num
	return round((arrive_time - world.time) / (1 SECOND)) // Floor, so it's an actual timer

//returns the ETA in deciseconds
/datum/shuttle/autodock/ferry/supply/proc/eta_deciseconds() as num
	return round(arrive_time - world.time)

/datum/shuttle/autodock/ferry/supply/cargo
	name = "Supply"
	location = FERRY_LOCATION_OFFSITE
	shuttle_area = list(/area/shuttle/supply)
	warmup_time = 10
	landmark_offsite_tag = "supply_cc"
	landmark_station_tag = "supply_station"
	docking_controller_tag = "supply_shuttle"
	shuttle_flags = SHUTTLE_FLAGS_PROCESS|SHUTTLE_FLAGS_SUPPLY
	move_direction = WEST
