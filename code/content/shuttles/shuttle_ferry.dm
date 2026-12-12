/datum/shuttle/autodock/ferry
	var/location = FERRY_LOCATION_STATION as num	//0 = at area_station, 1 = at area_offsite
	var/direction = FERRY_GOING_TO_STATION as num	//0 = going to station, 1 = going to offsite.

	var/tmp/obj/effect/shuttle_landmark/landmark_station	// the landmark (set the _tag var, New() resolves it)
	var/landmark_station_tag as text|null	// the tag it starts as; resolved into landmark_station at init
	var/tmp/obj/effect/shuttle_landmark/landmark_offsite	// the landmark (set the _tag var, New() resolves it)
	var/landmark_offsite_tag as text|null	// the tag it starts as; resolved into landmark_offsite at init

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
	return FALSE

/datum/shuttle/autodock/ferry/proc/release_helm()
	rel_clear(src, nameof(helm_pilot))
	manual_flight = FALSE

/datum/shuttle/autodock/ferry/cancel_launch(user, mob/actor)
	if(can_cancel() && manual_flight)
		release_helm()
	return ..()

/// A finite pulse. An overlapping command replaces the pending cutoff. Taking the helm
/// brakes the automatic leg once, then preserves momentum between subsequent impulses.
/datum/shuttle/autodock/ferry/proc/helm_command(mob/pilot, command)
	var/flight = load_ext("rustydream", "flight")
	if(helm_pilot != pilot)
		rel_set(src, nameof(helm_pilot), pilot)
	if(!manual_flight)
		manual_flight = TRUE
		call_ext(flight)("brake", src)
	if(command == "dock")
		return engage_docking_assist()
	if(command == "brake")
		call_ext(flight)("brake", src)
		return TRUE
	var/turn = command == "right" ? 3 : (command == "left" ? -3 : 0)
	call_ext(flight)("thrust", src, 0, command == "thrust" ? 5 : 0, turn)
	after(src, 0.2 SECONDS, PROC_REF(end_helm_burn), key = "helm_burn")
	return TRUE

/datum/shuttle/autodock/ferry/proc/end_helm_burn()
	if(manual_flight && moving_status == SHUTTLE_INTRANSIT)
		var/flight = load_ext("rustydream", "flight")
		call_ext(flight)("thrust", src, 0, 0, 0)

/datum/shuttle/autodock/ferry/proc/engage_docking_assist()
	var/flight = load_ext("rustydream", "flight")
	var/duration = MERCHANT_APPROACH_TIME
	while(duration <= 10 MINUTES)
		if(call_ext(flight)("grid_assist", src, duration))
			COOLDOWN_START(src, assist_arrival, duration)
			release_helm()
			log_world("[name] docking assist engaged for [duration / (1 SECOND)] seconds")
			return TRUE
		duration *= 2
	return FALSE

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
