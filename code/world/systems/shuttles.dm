//
// SSshuttles subsystem - Handles initialization and processing of shuttles.
//
// Also handles initialization and processing of overmap sectors.
//

/// Temporary countdown radios are retained until arrival or refusal.
/datum/system/shuttles/var/list/specops_announcers //: list(/obj/machinery)

CAPABILITIES(/datum/system/shuttles)
	owns_many(nameof(specops_announcers))
	ref_many(nameof(process_shuttles), /datum/shuttle)
	ref_many(nameof(waiting_for_passengers), /datum/shuttle)
	ref_many(nameof(landmarks_awaiting_sector), /obj/effect/shuttle_landmark/automatic)

SYSTEM_DEF(shuttles)
	name = "Shuttles"
	init_stage = INITSTAGE_MAIN
	needs = list(
		/datum/system/air,
		/datum/system/atoms
	)
	// Shuttles with work run their shuttle_step() through its every() gated on `working` (shuttle.dm).

	var/overmap_halted = FALSE as num                     // Whether ships can move on the overmap; used for adminbus.

	var/list/shuttles = list() /* Maps shuttle tags to shuttle datums, so that they can be looked up. */ //: list(text = /datum/shuttle)
	var/list/process_shuttles = list() /* Simple list of shuttles, for processing */ //: list(/datum/shuttle)

	var/list/registered_shuttle_landmarks = list() /* Maps shuttle landmark tags to handle_of()s of the instances (get_landmark() resolves) */ //: list(text = null|num|text)
	var/last_landmark_registration_time = 0 as num // world.time of most recent addition to registered_shuttle_landmarks
	var/list/shuttle_logs = list() /* (Not Implemented) Keeps records of shuttle movement, format is list(datum/shuttle = datum/shuttle_log) */ //: list(list(text = json))
	var/list/shuttle_areas = list() /* All the areas of all shuttles. */ //: list(/area)
	var/list/docking_registry = list() /* Docking controller tag -> handle_of() of the docking port, mostly for init purposes (docking_port() resolves). */ //: list(text = null|num|text)

	var/list/landmarks_awaiting_sector = list() /* Stores automatic landmarks that are waiting for a sector to finish loading. */ //: list(/obj/effect/shuttle_landmark)
	var/list/landmarks_still_needed = list() /* Stores landmark_tags that need to be assigned to the sector (landmark_tag = handle_of() of the sector) when registered. */ //: list(text)
	var/list/shuttles_to_initialize /* A queue for shuttles to initialize at the appropriate time. */ //: list(path)
	var/list/sectors_to_initialize /* Used to find all sector objects at the appropriate time. */ //: list(/obj/effect/overmap/visitable)
	var/block_init_queue = TRUE as num                    // Block initialization of new shuttles/sectors

	var/tmp/list/current_run /* Shuttles remaining to process this fire() tick */ //: list(/datum/shuttle)

	// Lightweight cumulative work accounting. Timing only wraps shuttles that
	// actually process; idle registry scans remain counter-only.
	var/profile_entries_scanned = 0 as num
	var/profile_process_calls = 0 as num
	var/profile_idle_skips = 0 as num
	var/profile_kills = 0 as num
	var/profile_bad_entries = 0 as num
	var/profile_yields = 0 as num
	var/list/profile_type_cost_ms = list() //: list(text = num)
	/// Shuttles waiting for passengers (arrivals: await_passengers()): a mob entering one of their areas wakes them (/area/Entered()).
	var/list/waiting_for_passengers //: list(/datum/shuttle)
	var/list/profile_type_calls = list() //: list(text = num)

/datum/system/shuttles/initialize()
	STAMP(src, last_landmark_registration_time, CLOCK_WORLD)
	// Find all declared shuttle datums and initailize them. (Okay, queue them for initialization a few lines further down)
	for(var/shuttle_type /*: path /datum/shuttle */ in subtypesof(/datum/shuttle)) // This accounts for most shuttles, though away maps can queue up more.
		var/datum/shuttle/shuttle /*: path /datum/shuttle */ = shuttle_type
		if(initial(shuttle.category) == shuttle_type)
			continue // Its an "abstract class" datum, not for a real shuttle.
		if(!initial(shuttle.defer_initialisation)) // Skip if it asks not to be initialized at startup.
			LAZYDISTINCTADD(shuttles_to_initialize, shuttle_type)
	set_block_init_queue(FALSE)
	process_init_queues()

/// A shuttle with work: one shuttle_step() every 2 s while it is launching, moving or always
/// processing (the every() on shuttle_working, code/modules/shuttles/shuttle.dm); idle, its gate holds the step off.
/datum/shuttle/proc/shuttle_tick(datum/act/timer/A) as null
	var/profile_start = TICK_USAGE
	var/result = shuttle_step()
	flight_charts_changed()
	var/type_key = "[type]"
	SSshuttles.profile_type_cost_ms[type_key] += TICK_DELTA_TO_MS(TICK_USAGE - profile_start)
	SSshuttles.profile_type_calls[type_key]++
	SSshuttles.profile_process_calls++
	if(result == PROCESS_KILL)
		SSshuttles.profile_kills++
		set_process_state(IDLE_STATE)

/// One step of this shuttle's launch/move state machine.
/datum/shuttle/proc/shuttle_step() as num
	return PROCESS_KILL

/datum/system/shuttles/proc/hold_specops_announcer(obj/item/radio/intercom/announcer) as /datum
	return rel_add(src, nameof(specops_announcers), announcer)

/datum/system/shuttles/proc/release_specops_announcer(obj/item/radio/intercom/announcer) as num
	return rel_remove(src, nameof(specops_announcers), announcer)

/datum/system/shuttles/proc/performance_diagnostics() as /list /*returns: list(text = list(text = num))*/
	var/list/type_costs /*: list(text = num) */ = profile_type_cost_ms.Copy()
	sortTim(type_costs, /proc/cmp_numeric_desc, TRUE)
	if(length(type_costs) > 10)
		type_costs.Cut(11)
	var/active = 0
	var/always = 0
	for(var/datum/shuttle/S as anything in process_shuttles)
		if(!S || QDELETED(S))
			continue
		if(S.process_state)
			active++
		if(S.always_process)
			always++
	return list(
		"counts" = list("registered" = length(shuttles), "processing" = length(process_shuttles), "current" = length(current_run), "ships" = REGISTRY_COUNT(REGISTRY_OVERMAP_SHIPS), "landmarks" = length(registered_shuttle_landmarks), "active" = active, "always" = always),
		"work" = list("entries_scanned" = profile_entries_scanned, "process_calls" = profile_process_calls, "idle_skips" = profile_idle_skips, "kills" = profile_kills, "bad_entries" = profile_bad_entries, "yields" = profile_yields),
		"top_type_cost_ms" = type_costs,
		"type_calls" = profile_type_calls.Copy(),
	)

/datum/system/shuttles/proc/process_init_queues() as null
	if(block_init_queue)
		return
	initialize_shuttles()
	initialize_sectors()

// Initializes all shuttles in shuttles_to_initialize
/datum/system/shuttles/proc/initialize_shuttles() as null
	var/list/shuttles_made /*: list(/datum/shuttle|null) */ = list()
	for(var/shuttle_type in shuttles_to_initialize)
		var/shuttle = initialize_shuttle(shuttle_type)
		if(shuttle)
			shuttles_made += shuttle
	hook_up_motherships(shuttles_made)
	hook_up_shuttle_objects(shuttles_made)
	shuttles_to_initialize = null

/datum/system/shuttles/proc/initialize_sectors() as null
	for(var/sector in sectors_to_initialize)
		initialize_sector(sector)
	sectors_to_initialize = null

/datum/system/shuttles/proc/register_landmark(shuttle_landmark_tag as text, obj/effect/shuttle_landmark/shuttle_landmark) as null
	if (get_landmark(shuttle_landmark_tag))
		CRASH("Attempted to register shuttle landmark with tag [shuttle_landmark_tag], but it is already registered!")
	if (istype(shuttle_landmark))
		registered_shuttle_landmarks[shuttle_landmark_tag] = handle_of(shuttle_landmark)
		STAMP(src, last_landmark_registration_time, CLOCK_WORLD)

		var/obj/effect/overmap/visitable/O = handle_get(landmarks_still_needed[shuttle_landmark_tag])
		if(O) //These need to be added to sectors, which we handle.
			try_add_landmark_tag(shuttle_landmark_tag, O)
			landmarks_still_needed -= shuttle_landmark_tag
		else if(istype(shuttle_landmark, /obj/effect/shuttle_landmark/automatic)) //These find their sector automatically
			O = get_overmap_sector(get_z(shuttle_landmark))
			if(O)
				O.add_landmark(shuttle_landmark, shuttle_landmark.shuttle_restricted)
			else
				rel_add(src, nameof(landmarks_awaiting_sector), shuttle_landmark)

/// Landmark L registers again under its own tag (a landmark made again from a saved exterior page: its tag was written over by the saved one
/// after its setup registered it under a fresh tag). Any entry naming L under another tag goes; a tag held by another live landmark is refused.
/datum/system/shuttles/proc/reregister_landmark(obj/effect/shuttle_landmark/L) as num
	var/datum/held = get_landmark(L.landmark_tag)
	if(held == L)
		return TRUE
	if(held)
		log_shuttle("Landmark [L] could not register again under [L.landmark_tag]: [held] holds that tag")
		return FALSE
	var/me = handle_of(L)
	for(var/old_tag in registered_shuttle_landmarks.Copy())
		if(registered_shuttle_landmarks[old_tag] == me)
			registered_shuttle_landmarks -= old_tag
			log_shuttle("Landmark [L] leaves its interim tag [old_tag]")
	register_landmark(L.landmark_tag, L)
	log_shuttle("Landmark [L] registered again under [L.landmark_tag] at [L.x],[L.y],[L.z]")
	return TRUE

/// The docking port registered under `tag`, or null (no port, or it was deleted).
/datum/system/shuttles/proc/docking_port(tag /*: /datum/docking_port/escape_pod_berth|text */) as /datum
	return handle_get(docking_registry[tag])

/datum/system/shuttles/proc/get_landmark(shuttle_landmark_tag as text) as /datum
	return handle_get(registered_shuttle_landmarks[shuttle_landmark_tag])

//Checks if the given sector's landmarks have initialized; if so, registers them with the sector, if not, marks them for assignment after they come in.
//Also adds automatic landmarks that were waiting on their sector to spawn.
/datum/system/shuttles/proc/initialize_sector(obj/effect/overmap/visitable/given_sector) as null
	given_sector.populate_sector_objects() // This is a late init operation that sets up the sector's map_z and does non-overmap-related init tasks.

	for(var/landmark_tag in given_sector.initial_generic_waypoints)
		if(!try_add_landmark_tag(landmark_tag, given_sector))
			landmarks_still_needed[landmark_tag] = handle_of(given_sector) // Landmark isn't registered yet, queue it to be added once it is.

	for(var/shuttle_name in given_sector.initial_restricted_waypoints)
		for(var/landmark_tag in given_sector.initial_restricted_waypoints[shuttle_name])
			if(!try_add_landmark_tag(landmark_tag, given_sector))
				landmarks_still_needed[landmark_tag] = handle_of(given_sector) // Landmark isn't registered yet, queue it to be added once it is.

	var/landmarks_to_check = landmarks_awaiting_sector.Copy()
	for(var/obj/effect/shuttle_landmark/automatic/landmark as anything in landmarks_to_check)
		if(landmark.z in given_sector.map_z)
			given_sector.add_landmark(landmark, landmark.shuttle_restricted)
			rel_remove(src, nameof(landmarks_awaiting_sector), landmark)

// Attempts to add a landmark instance with a sector (returns false if landmark isn't registered yet)
/datum/system/shuttles/proc/try_add_landmark_tag(landmark_tag as text, obj/effect/overmap/visitable/given_sector) as num
	var/obj/effect/shuttle_landmark/landmark = get_landmark(landmark_tag)
	if(!landmark)
		return

	if(landmark.landmark_tag in given_sector.initial_generic_waypoints)
		given_sector.add_landmark(landmark)
		. = 1
	for(var/shuttle_name in given_sector.initial_restricted_waypoints)
		if(landmark.landmark_tag in given_sector.initial_restricted_waypoints[shuttle_name])
			given_sector.add_landmark(landmark, shuttle_name)
			. = 1

/// A shuttle was created and registered with the shuttles system.
ACTION(observer_shuttle_added, datum/shuttle/shuttle, FIXED, notice = /datum/notice/observer_shuttle_added)

/datum/system/shuttles/proc/initialize_shuttle(shuttle_type /*: /datum/shuttle|path */) as /datum/shuttle
	var/datum/shuttle/shuttle = shuttle_type
	if(initial(shuttle.category) != shuttle_type) // Skip if its an "abstract class" datum
		var/start_tag = shuttle_start_tag(shuttle_type)
		if(!istype(get_landmark(start_tag), /obj/effect/shuttle_landmark))
			// Its home map is not here: New() would skip registering it and nothing would own it, so it is not made.
			log_shuttle("Shuttle type [shuttle_type] not initialized: no landmark '[start_tag]'.")
			return null
		shuttle = new shuttle()
		shuttle_areas |= shuttle.shuttle_area
		log_world("Initialized shuttle [shuttle] ([shuttle.type])")
		PUBLISH(src, observer_shuttle_added, shuttle = shuttle)
		return shuttle
		// Historical note:  No need to call shuttle.init_docking_controllers(), controllers register themselves
		// and shuttles fetch refs in New().  Shuttles also dock() themselves in new if they want.

// TODO - Leshana to hook up more of this when overmap is ported.
/datum/system/shuttles/proc/hook_up_motherships(shuttles_list /*: list(/datum/shuttle|null) */) as null
	for(var/datum/shuttle/S in shuttles_list)
		if(S.mothershuttle && !S.motherdock)
			var/datum/shuttle/mothership = shuttles[S.mothershuttle]
			if(mothership)
				S.motherdock = S.current_location().landmark_tag
				mothership.include_shuttle_area(S.shuttle_area)
			else
				log_world("## ERROR Shuttle [S] was unable to find mothership [mothership]!")

// Let shuttles scan their owned areas for objects they want to configure (Called after mothership hookup)
/datum/system/shuttles/proc/hook_up_shuttle_objects(shuttles_list /*: list(/datum/shuttle|null) */) as null
	for(var/datum/shuttle/S in shuttles_list)
		S.populate_shuttle_objects()

// Admin command to halt/resume overmap
/datum/system/shuttles/stat_entry(msg as text)
	msg = "Shuttles:[length(process_shuttles)]/[length(shuttles)], Ships:[REGISTRY_COUNT(REGISTRY_OVERMAP_SHIPS)], L:[length(registered_shuttle_landmarks)][overmap_halted ? ", HALT" : ""]"
	return ..()

/// `shuttle` waits for a mob to enter one of its areas (FALSE: it stops waiting).
/datum/system/shuttles/proc/watch_for_passengers(datum/shuttle/shuttle, waiting as num) as null
	if(waiting)
		rel_add(src, nameof(waiting_for_passengers), shuttle)
	else
		rel_remove(src, nameof(waiting_for_passengers), shuttle)

/// `AM` entered `A`: a shuttle waiting for passengers there wakes when it is a mob or carries one.
/datum/system/shuttles/proc/area_entered(area/A, atom/movable/AM) as null
	for(var/datum/shuttle/autodock/ferry/arrivals/S as anything in waiting_for_passengers)
		if((A in S.shuttle_area) && (isliving(AM) || locate_within(AM, /mob/living)))
			S.passenger_entered()

/// A body was made in place (a late joiner on the arrivals shuttle): it never moved into its area, so area/Entered did not run for it; tell a shuttle waiting there.
/datum/system/shuttles/proc/body_placed(mob/living/M) as null
	if(length(waiting_for_passengers))
		area_entered(get_area(M), M)
