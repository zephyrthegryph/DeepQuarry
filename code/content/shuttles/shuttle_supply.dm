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
	var/datum/signal/S = new()
	rel_set(S, nameof(S.source), src)
	S.data = list("command" = "supply")
	var/datum/radio_frequency/F = SSradio.return_frequency(1435)
	F.post_signal(src, S)

	//it would be cool to play a sound here
	set_moving_status(SHUTTLE_WARMUP)
	publish_schedule()
	after(src, warmup_time*10, PROC_REF(supply_warmed_up), with = list(destination))

/datum/shuttle/autodock/ferry/supply/proc/supply_warmed_up(obj/effect/shuttle_landmark/destination)
	make_sounds(HYPERSPACE_WARMUP)
	after(src, 5 SECONDS, PROC_REF(supply_depart), with = list(destination)) // so the sound finishes.

/datum/shuttle/autodock/ferry/supply/proc/supply_depart(obj/effect/shuttle_landmark/destination)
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
	COOLDOWN_START(src, arrive_time, supply_movetime())
	var/wait = supply_movetime()
	if (next_location() != away_waypoint && prob(late_chance))
		wait += rand(0,max_late_time)
	// Cargo bays are enclosed. Reserve the berth throughout travel and move
	// through the one clear tile west of the station's loading platform.
	if((approach_x || approach_y) && world.params[SHUTTLE_GRID_PARAMETER] == "1")
		wait = max(round(wait), SHUTTLE_APPROACH_TIME)
		COOLDOWN_START(src, arrive_time, wait)
		if(destination != next_location() || !start_grid_flight(current_location(), destination, destination == away_waypoint, approach_x, approach_y, wait))
			abort_scheduled_approach()
			return
		after(src, wait, PROC_REF(supply_grid_arrive), with = list(destination, away_waypoint), keeps_dead = TRUE)
		return
	if(next_location() == away_waypoint)
		attempt_move(away_waypoint)
	after(src, wait, PROC_REF(supply_arrive), with = list(destination, away_waypoint))

/datum/shuttle/autodock/ferry/supply/proc/supply_grid_arrive(obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/away_waypoint)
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

/datum/shuttle/autodock/ferry/supply/proc/supply_arrive(obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/away_waypoint)
	if (next_location() != away_waypoint)
		attempt_move(destination)

	set_moving_status(SHUTTLE_IDLE)
	make_sounds(HYPERSPACE_END)

	if (!at_station())	//at centcom
		SSsupply.sell()

// returns 1 if the supply shuttle should be prevented from moving because it contains forbidden atoms
/datum/shuttle/autodock/ferry/supply/proc/forbidden_atoms_check()
	if (!at_station())
		return 0	//if badmins want to send mobs or a nuke on the supply shuttle from centcom we don't care

	for(var/area/A in shuttle_area)
		if(SSsupply.forbidden_atoms_check(A))
			return 1

/datum/shuttle/autodock/ferry/supply/proc/at_station()
	return (!location)

//returns 1 if the shuttle is idle and we can still mess with the cargo shopping list
/datum/shuttle/autodock/ferry/supply/proc/idle()
	return (moving_status == SHUTTLE_IDLE)

//returns the ETA in minutes
/datum/shuttle/autodock/ferry/supply/proc/eta_minutes()
	return round((arrive_time - world.time) / (1 MINUTE)) // Floor, so it's an actual timer

// returns the ETA in seconds
/datum/shuttle/autodock/ferry/supply/proc/eta_seconds()
	return round((arrive_time - world.time) / (1 SECOND)) // Floor, so it's an actual timer

//returns the ETA in deciseconds
/datum/shuttle/autodock/ferry/supply/proc/eta_deciseconds()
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
