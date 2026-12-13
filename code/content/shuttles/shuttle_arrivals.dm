// The new arrivals shuttle.
/datum/shuttle/autodock/ferry/arrivals
	category = /datum/shuttle/autodock/ferry/arrivals

	name = "Arrivals"
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 25 // Warmup takes 5 seconds, so 30 total.
	always_process = TRUE
	var/launch_delay = 3 as num
	/// Signed north-south approach distance in the destination frame. Maps opt in
	/// only if both terminal corridors are clear.
	var/approach_distance = 0 as num
	/// Idle off-station with nobody aboard: it takes no step until a mob enters one of its areas (passenger_entered()).
	var/tmp/awaiting_passengers = FALSE as num

	// Maps must implement their own subtype for their arrivals shuttle, and define at least:
	// shuttle_area
	// landmark_station (Which should define its dock target)
	// landmark_offsite
	// docking_controller_tag

// For debugging.
/obj/machinery/computer/shuttle_control/arrivals
	name = "shuttle control console"
	req_access = list(ACCESS_CENT_GENERAL)
	shuttle_tag = "Arrivals"

// The shuttle subsystem owns arrivals automation through always_process. The
// mapped console is only a debugging/control surface and has no step work.

// This proc checks if anyone is on the shuttle.
/datum/shuttle/autodock/ferry/arrivals/proc/check_for_passengers()
	for(var/area/A in shuttle_area)
		for(var/mob/living/L in contents_of(A))
			return TRUE
	return FALSE

// This is to stop the shuttle if someone tries to stow away when its leaving.
/datum/shuttle/autodock/ferry/arrivals/post_warmup_checks()
	if(!location) // If we're at station.
		if(check_for_passengers())
			return FALSE
	return TRUE

/datum/shuttle/autodock/ferry/arrivals/shuttle_step()
	if(process_state == IDLE_STATE)

		if(location) // If we're off-station (space).
			if(!check_for_passengers())
				await_passengers()
			else // No point arriving with an empty shuttle.
				// Keep the same thirty-second countdown, including the moving leg.
				var/approach_seconds = approach_distance && world.params[SHUTTLE_GRID_PARAMETER] == "1" ? SHUTTLE_APPROACH_TIME / (1 SECOND) : 0
				set_warmup_time(max(0, initial(warmup_time) - approach_seconds))
				log_world("Arrivals [src]: passengers aboard at the offsite landmark; launching to the station.")
				launch()
				message_passengers("Arriving at [using_map.station_name] in thirty seconds...")
				after(src, 10 SECONDS, PROC_REF(message_passengers), with = list("Arriving at [using_map.station_name] in twenty seconds."))
				after(src, 20 SECONDS, PROC_REF(message_passengers), with = list("Arriving at [using_map.station_name] in ten seconds.  Please buckle up."))

		else // We are at the station.
			if(!check_for_passengers()) // Don't leave with anyone.
				if(launch_delay) // Give some time to get on the docks so people don't get trapped inbetween the dock airlocks.
					launch_delay--
				else
					launch_delay = initial(launch_delay)
					set_warmup_time(0) // Gotta go fast.
					log_world("Arrivals [src]: empty at the station; launching back off-station.")
					launch()

	..() // Do everything else


/// Waiting off-station: its step stops (shuttle_working()) and its areas wake it when a mob comes aboard. It used to search its areas for
/// passengers every 2 s for the whole round (2.3 ms a look on Southern Cross, with no players at all).
/datum/shuttle/autodock/ferry/arrivals/proc/await_passengers()
	awaiting_passengers = TRUE
	log_world("Arrivals [src] has nobody aboard (at [location ? "the offsite landmark" : "the station"]): waiting for a passenger to enter.")
	SSshuttles.watch_for_passengers(src, TRUE)
	refresh_working()

/// A mob (or something carrying one) entered one of its areas: it steps again and looks for passengers.
/datum/shuttle/autodock/ferry/arrivals/proc/passenger_entered()
	if(!awaiting_passengers)
		return
	awaiting_passengers = FALSE
	log_world("Arrivals [src]: a passenger entered; stepping again.")
	SSshuttles.watch_for_passengers(src, FALSE)
	refresh_working()

/datum/shuttle/autodock/ferry/arrivals/shuttle_working()
	return !awaiting_passengers && ..()

/datum/shuttle/autodock/ferry/arrivals/arrived()
	log_world("Arrivals [src] arrived at [current_location()] (location [location ? "offsite" : "station"], docking [shuttle_docking_controller ? "controller present" : "no controller"]).")
	return ..()

/// Arrivals has no transit landmark. Its last five seconds use the destination's
/// exterior coordinates. The native reservation detaches all perimeter contacts.
/datum/shuttle/autodock/ferry/arrivals/short_jump_transfer(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if(!approach_distance || world.params[SHUTTLE_GRID_PARAMETER] != "1")
		return ..()
	if(!start_location || !destination || current_location() != start_location || destination != next_location() || !destination.is_valid(src) || start_location.cannot_depart(src) || (!skip_docking_checks() && !check_undocked()))
		abort_scheduled_approach()
		return
	var/flight = load_ext("rustydream", "flight")
	var/turf/anchor = interior_origin()
	var/list/hull = list()
	for(var/area/A in shuttle_area)
		for(var/turf/T in contents_of(A))
			hull += T
	var/dy = destination == landmark_station() ? approach_distance : -approach_distance
	if(!call_ext(flight)("grid_depart", src, anchor, hull, get_turf(destination), 0, dy, SHUTTLE_APPROACH_TIME, get_turf(start_location)))
		abort_scheduled_approach()
		return
	var/list/proxies = project_sections(anchor, hull, FALSE)
	log_world("SHUTTLE_GRID: [src] approaching [destination] from [dy] tiles on Y with [length(hull)] turfs and [length(proxies)] exterior sections")
	after(src, SHUTTLE_APPROACH_TIME, PROC_REF(finish_scheduled_approach), with = list(start_location, destination, proxies), keeps_dead = TRUE)

/datum/shuttle/autodock/ferry/arrivals/proc/finish_scheduled_approach(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, list/proxies)
	var/valid = moving_status == SHUTTLE_INTRANSIT && !QDELETED(start_location) && !QDELETED(destination) && current_location() == start_location && destination == next_location()
	var/committed = valid && attempt_move(destination, FALSE, TRUE)
	if(!committed)
		var/flight = load_ext("rustydream", "flight")
		if(!call_ext(flight)("grid_abort", src))
			log_world("SHUTTLE_GRID: [src] could not restore [start_location], keeping cabin isolated")
			after(src, 1 SECOND, PROC_REF(finish_scheduled_approach), with = list(start_location, destination, proxies), keeps_dead = TRUE)
			return
	for(var/obj/effect/shuttle_section/section_sprite as anything in proxies)
		qdel(section_sprite)
	if(!committed)
		abort_scheduled_approach()
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)

/datum/shuttle/autodock/ferry/arrivals/proc/abort_scheduled_approach()
	log_world("SHUTTLE_GRID: [src] approach refused, redocking at [current_location()]")
	set_moving_status(SHUTTLE_WARMUP)
	cancel_launch(null)
	make_sounds(HYPERSPACE_END)
