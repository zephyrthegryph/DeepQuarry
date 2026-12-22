// Subtype of shuttle that handles docking with docking controllers
// Consists of code pulled down from the old /datum/shuttle and up from /datum/shuttle/ferry
// Note: Since all known shuttles extend this type, this really could just be built into /datum/shuttle
// Why isn't it you ask? Eh, baystation did it this way and its convenient to keep the files smaller I guess.
/datum/shuttle/autodock
	/// Relation view: who holds the launch lock (the user or console that launched it). Tells the controller whether this shuttle needs processing, also attempts to prevent double-use
	var/tmp/datum/in_use
	var/last_dock_attempt_time = 0 as num
	/// When the launch was queued (the wait for the docking port to undock is bounded by DOCK_ATTEMPT_TIMEOUT from it).
	var/launch_queued_at = 0 as num

	var/docking_controller_tag = null as text|null // ID of the controller on the shuttle (If multiple, this is the default one)
	var/datum/docking_port/shuttle_docking_controller // Controller on the shuttle (the one in use)
	var/docking_codes as text|null

	var/tmp/obj/effect/shuttle_landmark/next_location	//This is only used internally.
	var/tmp/datum/docking_port/active_docking_controller	// Controller we are docked with (or trying to)

	var/tmp/obj/effect/shuttle_landmark/landmark_transition	// the landmark (set the _tag var, New() resolves it)
	var/landmark_transition_tag as text|null	// the tag it starts as; resolved into landmark_transition at init
	var/move_time = 240 as num		//the time spent in the transition area

	category = /datum/shuttle/autodock
	shuttle_flags = SHUTTLE_FLAGS_PROCESS | SHUTTLE_FLAGS_ZERO_G

/datum/shuttle/autodock/New(_name as text, obj/effect/shuttle_landmark/start_waypoint)
	..(_name, start_waypoint)
	// base New() may have early-returned without setting
	// current_location (landmark missing because the shuttle's home map
	// was removed). Skip the rest so we don't trip null derefs.
	if(!current_location())
		return

	//Initial dock (the landmark finds its controller now if its own timer has not run yet)
	current_location().resolve_docking_controller()
	set_active_docking_controller(current_location().docking_controller())
	update_docking_target(current_location())
	if(active_docking_controller())
		set_docking_codes(active_docking_controller().docking_codes)
	else if(using_map.use_overmap)
		var/obj/effect/overmap/visitable/location = get_overmap_sector(get_z(current_location()))
		if(location && location.docking_codes)
			set_docking_codes(location.docking_codes)
	dock()

	//Optional transition area
	if(landmark_transition_tag)
		rel_set(src, nameof(landmark_transition), SSshuttles.get_landmark(landmark_transition_tag))

// Its docking controllers are relation views (cleared by the framework); the qdeleting hook goes
// with the teardown.

/datum/shuttle/autodock/proc/set_docking_codes(code as text) as null
	docking_codes = code
	tracked_changed(src, nameof(docking_codes))
	if(shuttle_docking_controller)
		shuttle_docking_controller.docking_codes = code

/datum/shuttle/autodock/perform_shuttle_move()
	force_undock() //bye!
	..()

// Despite the name this actually updates the SHUTTLE docking conroller, not the active.
/datum/shuttle/autodock/proc/update_docking_target(obj/effect/shuttle_landmark/location) as null
	var/current_dock_target
	if(location && location.special_dock_targets && location.special_dock_targets[name])
		current_dock_target = location.special_dock_targets[name]
	else
		current_dock_target = docking_controller_tag
	set_shuttle_docking_controller(SSshuttles.docking_port(current_dock_target))
	if(current_dock_target && !shuttle_docking_controller)
		log_shuttle(span_danger("warning: shuttle [src] can't find its controller with tag [current_dock_target]!")) // No toggle because this is an error message that needs to be seen

/datum/shuttle/autodock/proc/set_shuttle_docking_controller(datum/docking_port/controller) as null
	if(shuttle_docking_controller == controller)
		return
	if(shuttle_docking_controller)
		unobserve(shuttle_docking_controller, /datum/notice/qdeleting, src)
	rel_set(src, nameof(shuttle_docking_controller), controller)
	if(shuttle_docking_controller)
		observe(shuttle_docking_controller, /datum/notice/qdeleting, src, then(PROC_REF(docking_controller_deleted)))
SETTER(/datum/shuttle/autodock, shuttle_docking_controller)

/// The active controller is a relation view: it reads null once the controller is deleted, so it
/// needs no qdeleting hook.
/datum/shuttle/autodock/proc/set_active_docking_controller(datum/docking_port/controller) as null
	rel_set(src, nameof(active_docking_controller), controller)

/datum/shuttle/autodock/proc/docking_controller_deleted(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/source = A.target
	if(shuttle_docking_controller == source)
		rel_clear(src, nameof(shuttle_docking_controller))
/*
	Docking stuff
*/
/datum/shuttle/autodock/dock()
	if(active_docking_controller() && shuttle_docking_controller)
		shuttle_docking_controller.initiate_docking(active_docking_controller().id_tag)
		STAMP(src, last_dock_attempt_time, CLOCK_WORLD)

/datum/shuttle/autodock/undock()
	if(shuttle_docking_controller)
		shuttle_docking_controller.initiate_undocking()

/datum/shuttle/autodock/force_undock()
	if(shuttle_docking_controller)
		shuttle_docking_controller.force_undock()

/datum/shuttle/autodock/check_docked()
	if(shuttle_docking_controller)
		return shuttle_docking_controller.docked()
	return TRUE

/datum/shuttle/autodock/check_undocked()
	if(shuttle_docking_controller)
		return shuttle_docking_controller.can_launch()
	return TRUE

// You also could just directly reference active_docking_controller
/datum/shuttle/autodock/proc/current_dock_target() as text
	if(active_docking_controller())
		return active_docking_controller().id_tag
	return null

// These checks are built into the check_docked() and check_undocked() procs
/datum/shuttle/autodock/proc/skip_docking_checks() as num
	if (!shuttle_docking_controller || !current_dock_target())
		return TRUE	//shuttles without docking controllers or at locations without docking ports act like old-style shuttles
	return FALSE

/*
	Please ensure that long_jump() and short_jump() are only called from here. This applies to subtypes as well.
	Doing so will ensure that multiple jumps cannot be initiated in parallel.
*/
/datum/shuttle/autodock/shuttle_step()
	switch(process_state)
		if (WAIT_LAUNCH)
			if(check_undocked())
				//*** ready to go
				process_launch()
			else if(ELAPSED(src, launch_queued_at, CLOCK_WORLD) > DOCK_ATTEMPT_TIMEOUT)
				// The docking port never finished undocking (a stuck airlock cycle): leave anyway, as the arrival wait does.
				log_shuttle("Shuttle [src] waited over [DOCK_ATTEMPT_TIMEOUT / 10] s to undock from [current_dock_target() || "none"]; forcing the undock and launching")
				force_undock()
				process_launch()

		if (FORCE_LAUNCH)
			// Complete the port handshake before synchronous grid detachment.
			force_undock()
			process_launch()

		if (WAIT_ARRIVE)
			if (moving_status == SHUTTLE_IDLE)
				//*** we made it to the destination, update stuff
				process_arrived()
				set_process_state(WAIT_FINISH)

		if (WAIT_FINISH)
			if(after_pending(src, SHUTTLE_ROUTE_TIMER))
				return
			if (ELAPSED(src, last_dock_attempt_time, CLOCK_WORLD) > DOCK_ATTEMPT_TIMEOUT || check_docked())
				//*** all done here
				set_process_state(IDLE_STATE)
				arrived()

//not to be confused with the arrived() proc
/datum/shuttle/autodock/proc/process_arrived() as null
	set_active_docking_controller(next_location().docking_controller())
	update_docking_target(next_location())
	dock()

	rel_clear(src, nameof(next_location))
	rel_clear(src, nameof(in_use))	//release lock

/datum/shuttle/autodock/proc/get_travel_time() as num
	return move_time

/datum/shuttle/autodock/proc/process_launch() as null
	if(!current_location() || !next_location() || !next_location().is_valid(src) || current_location().cannot_depart(src))
		recover_departure()
		return
	if (get_travel_time() && landmark_transition())
		. = long_jump(next_location(), landmark_transition(), get_travel_time())
	else
		. = short_jump(next_location())
	// A synchronous departure failure has already queued source recovery.
	if(process_state != WAIT_FINISH)
		if(moving_status == SHUTTLE_IDLE && current_location() != next_location())
			recover_departure()
			return
		set_process_state(WAIT_ARRIVE)

/*
	Guards - (These don't take docking status into account, just the state machine and move safety)
*/
/datum/shuttle/autodock/proc/can_launch() as num
	return (next_location() && next_location().is_valid(src) && !current_location().cannot_depart(src) && moving_status == SHUTTLE_IDLE && !in_use)

/datum/shuttle/autodock/proc/can_force() as num
	return (next_location() && next_location().is_valid(src) && !current_location().cannot_depart(src) && moving_status == SHUTTLE_IDLE && process_state == WAIT_LAUNCH)

/datum/shuttle/autodock/proc/can_cancel() as num
	return (moving_status == SHUTTLE_WARMUP || process_state == WAIT_LAUNCH || process_state == FORCE_LAUNCH)

/*
	"Public" procs
*/
// Queue shuttle for undock and launch by shuttle subsystem.
/datum/shuttle/autodock/proc/launch(user, mob/actor) as null
	if (!can_launch()) return

	cancel_after(src, SHUTTLE_ROUTE_TIMER)
	rel_set(src, nameof(in_use), user)	//obtain an exclusive lock on the shuttle

	set_process_state(WAIT_LAUNCH)
	STAMP(src, launch_queued_at, CLOCK_WORLD)
	undock()

// Queue shuttle for forced undock and launch by shuttle subsystem.
/datum/shuttle/autodock/proc/force_launch(user /*: /client|/obj/machinery/computer/shuttle_control|/obj/machinery/computer/supplycomp */, mob/actor) as null
	if (!can_force()) return

	rel_set(src, nameof(in_use), user)	//obtain an exclusive lock on the shuttle

	set_process_state(FORCE_LAUNCH)

// Cancel queued launch.
/datum/shuttle/autodock/cancel_launch(user /*: /datum/system/emergency_shuttle|/obj/machinery/computer/shuttle_control|/obj/machinery/computer/supplycomp */, mob/actor)
	if (!can_cancel()) return
	recover_departure()

/datum/shuttle/autodock/recover_departure()
	..()
	set_process_state(WAIT_FINISH)
	rel_clear(src, nameof(in_use))

	//whatever we were doing with docking: stop it, then redock
	force_undock()
	after(src, 1 SECOND, PROC_REF(redock_after_cancel), key = SHUTTLE_ROUTE_TIMER)

/datum/shuttle/autodock/proc/redock_after_cancel() as null
	if(process_state == WAIT_FINISH && moving_status == SHUTTLE_IDLE)
		dock()

//returns 1 if the shuttle is getting ready to move, but is not in transit yet
/datum/shuttle/autodock/proc/is_launching() as num
	return (moving_status == SHUTTLE_WARMUP || process_state == WAIT_LAUNCH || process_state == FORCE_LAUNCH)

// /datum/shuttle/autodock/get_location_name() defined in shuttle.dm

/datum/shuttle/autodock/proc/get_destination_name() as text
	if(!next_location())
		return "None"
	return next_location().name

//This gets called when the shuttle finishes arriving at it's destination
//This can be used by subtypes to do things when the shuttle arrives.
//Note that this is called when the shuttle leaves the WAIT_FINISHED state, the proc name is a little misleading
/datum/shuttle/autodock/proc/arrived() as null
	return	//do nothing for now

/obj/effect/shuttle_landmark/transit
	flags = SLANDMARK_FLAG_ZERO_G|SLANDMARK_FLAG_AUTOSET

/// This is only used internally.
/datum/shuttle/autodock/proc/next_location() as /obj/effect/shuttle_landmark
	return next_location

/// Controller we are docked with (or trying to)
/datum/shuttle/autodock/proc/active_docking_controller() as /datum/docking_port
	return active_docking_controller

/// the landmark resolved from the _tag var
/datum/shuttle/autodock/proc/landmark_transition() as /obj/effect/shuttle_landmark
	return landmark_transition

// Owned by its docking console elsewhere; set_shuttle_docking_controller() tracks its deletion.

CAPABILITIES(/datum/shuttle/autodock)
	ref_one(nameof(active_docking_controller))
	ref_one(nameof(in_use))
	ref_one(nameof(landmark_transition))
	ref_one(nameof(next_location))
	ref_one(nameof(shuttle_docking_controller))
