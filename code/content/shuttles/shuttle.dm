//shuttle moving state defines are in setup.dm

/// A shuttle lives for the round (SSshuttles holds it by tag): never deleted unless forced (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/shuttle)
/datum/shuttle
	var/name = "" as text
	var/deck_size = 0 as num
	var/list/drives //: list(/obj/structure/shuttle/engine/propulsion)
	var/warmup_time = 0 as num
	var/moving_status = SHUTTLE_IDLE as num
	/// Throttles the hyperspace progress sound during a long jump (every 4 seconds).
	COOLDOWN_DECLARE(progress_sound_cooldown)

	var/list/shuttle_area /* The area types the shuttle is made of; New() swaps them for the areas themselves */ //: list(/area)
	var/tmp/obj/effect/shuttle_landmark/current_location	//Set current_location_tag, not this: New() resolves the tag into the landmark.
	var/current_location_tag as text|null	// the tag it starts as; resolved into current_location at init

	COOLDOWN_TMP_DECLARE(arrive_time) //the time at which the shuttle arrives when long jumping
	var/process_state = IDLE_STATE as num // Used with SHUTTLE_FLAGS_PROCESS, as well as to store current state. Written by set_process_state().
	var/always_process = FALSE as num // Automated shuttles may need idle-state checks.
	var/category = /datum/shuttle //: path
	var/multiz = 0 as num	//how many multiz levels, starts at 0 TODO Leshana - Are we porting this?

	var/ceiling_type /* Type path of turf to roof over the shuttle when at multi-z landmarks. Ignored if null. */ //: path|null


	var/knockdown = 1 as num //whether shuttle downs non-buckled people when it moves

	var/defer_initialisation = FALSE as num //If this this shuttle should be initialised automatically.
									//If set to true, you are responsible for initialzing the shuttle manually.
									//Useful for shuttles that are initialized by map_template loading, or shuttles that are created in-game or not used.

	var/mothershuttle 	/* tag of mothershuttle */ //: text|null
	var/motherdock		/* tag of mothershuttle landmark, defaults to starting location */ //: text|null

	var/tmp/depart_time = 0 as num //Similar to above, set when the shuttle leaves when long jumping. Used for progress bars.

	var/debug_logging = FALSE as num // If set to true, the shuttle will start broadcasting its debug messages to admins

	// Future Thoughts: Baystation put "docking" stuff in a subtype, leaving base type pure and free of docking stuff. Is this best?

/datum/shuttle/var/shuttle_flags = SHUTTLE_FLAGS_NONE as num
/// Landmark tag of an enclosed hangar berth with no lane out of it (the carrier craft of the Exploration Carrier): under
/// grid flight the ship leaves and enters it by transfer and flies only the lane at the other end of the leg
/// (start_base_grid_flight()), as escape pods 7 and 8 leave their bays by their transit corridor. Null: a lane at every berth.
/datum/shuttle/var/transfer_berth_tag as text|null
/// Long jump in transit. A field: the transit repeat runs while it is set. It is a flag rather than
/// the destination view itself, so a landmark destroyed mid-jump still ends the jump at arrival time
/// (falling back to the start) instead of stranding the shuttle in transit.
/datum/shuttle/var/tmp/transit_active = FALSE as num
/// Long jump in transit: the destination and start landmarks (relation views), and whether the
/// landing warning was made.
/datum/shuttle/var/tmp/obj/effect/shuttle_landmark/transit_dest
/datum/shuttle/var/tmp/obj/effect/shuttle_landmark/transit_start
/datum/shuttle/var/tmp/transit_warned = FALSE as num
/// A reserved arrival must commit via grid_dock or explicitly restore its source.
/datum/shuttle/var/tmp/transit_reserved = FALSE as num
/// Set by New() once the shuttle is registered with SSshuttles.
/datum/shuttle/var/tmp/registered = FALSE as num
/// TRUE while a registered shuttle has launch/move work (shuttle_working(), kept by refresh_working()): the 2 s step runs while it is, and an idle shuttle holds no timer.
/datum/shuttle/var/tmp/working = FALSE as num

CAPABILITIES(/datum/shuttle)
	ref_many(nameof(drives))
	every(5, then(PROC_REF(long_jump_transit)), when = nameof(transit_active))
	/// One shuttle_step() every 2 s while it has work (code/controllers/subsystems/shuttles.dm).
	every(2 SECONDS, then(PROC_REF(shuttle_tick)), when = nameof(working))
	on_change(nameof(shuttle_flags), ANY, then(PROC_REF(refresh_working)))
	ref_many(nameof(crash_locations))
	ref_one(nameof(current_location))
	ref_one(nameof(transit_dest))
	ref_one(nameof(transit_start))

/// Follows the process flag and the process state: only a shuttle New() registered runs its step (one that skipped registration is dropped by its creator).
/datum/shuttle/proc/refresh_working(datum/act/A) as null
	set_working(registered && shuttle_working())

/// TRUE while the shuttle has launch/move work: it processes and it is launching, moving or always processing.
/datum/shuttle/proc/shuttle_working() as num
	return (shuttle_flags & SHUTTLE_FLAGS_PROCESS) && (always_process || process_state != IDLE_STATE)

/datum/shuttle/New(_name as text, obj/effect/shuttle_landmark/initial_location)
	..()
	if(_name)
		src.name = _name

	if(istype(src, /datum/shuttle/constructed))
		return

	var/list/areas /*: list(/area) */ = list()
	for(var/T in shuttle_area)
		var/area/A = locate(T)
		if(!istype(A))
			CRASH("Shuttle \"[name]\" couldn't locate area [T].")
		areas += A
	shuttle_area = areas

	if(initial_location)
		rel_set(src, nameof(current_location), initial_location)
	else
		rel_set(src, nameof(current_location), SSshuttles.get_landmark(current_location_tag))
	if(!istype(current_location(), /obj/effect/shuttle_landmark))
		// landmark missing usually means the shuttle's home map
		// was removed. Log once and skip registration so subtype New()s
		// don't trip null derefs on current_location.docking_controller.
		log_shuttle("Shuttle '[name]' could not find its starting location landmark; skipping registration.")
		return

	if(src.name in shuttles_shuttles())
		CRASH("A shuttle with the name '[name]' is already defined.")
	SSshuttles.register_shuttle(src)
	registered = TRUE
	refresh_working()
	if(shuttle_flags & SHUTTLE_FLAGS_PROCESS)
		SSshuttles.start_processing_shuttle(src)
	if(shuttle_flags & SHUTTLE_FLAGS_SUPPLY)
		SSsupply.register_cargo_shuttle(src)

// leaves SSshuttles and the supply shuttle slot.
/datum/shuttle/lifecycle_dematerialize()
	SSshuttles.unregister_shuttle(src)
	SSsupply.unregister_cargo_shuttle(src)
	return ..()

/// The process_state setter: a change publishes the tracked key; the step's gate follows.
/datum/shuttle/proc/set_process_state(new_state as num) as num
	var/wrote = FALSE
	if(process_state != new_state)
		log_shuttle("Shuttle [src] process state [process_state] -> [new_state] (moving [moving_status])")
		process_state = new_state
		tracked_changed(src, nameof(process_state))
		wrote = TRUE
	refresh_working()
	return wrote
SETTER(/datum/shuttle, process_state)

// This is called after all shuttles have been initialized by SSshuttles, but before sectors have been initialized.
// Importantly for subtypes, all shuttles will have been initialized and mothershuttles hooked up by the time this is called.
/datum/shuttle/proc/populate_shuttle_objects() as null
	// Scan for shuttle consoles on them needing auto-config.
	for(var/area/A in find_childfree_areas()) // Let sub-shuttles handle their areas, only do our own.
		for(var/obj/machinery/computer/shuttle_control/SC in contents_of(A))
			if(!SC.shuttle_tag)
				SC.set_shuttle_tag(src.name)
	return

// This creates a graphical warning to where the shuttle is about to land, in approximately five seconds.
/datum/shuttle/proc/create_warning_effect(obj/effect/shuttle_landmark/destination) as null
	if(SHUTTLE_GRIDS_ENABLED)
		return // No landing crush on resident grids.
	if(!destination) // No landmark, no warning to draw — callers may legitimately pass a null interim.
		return
	destination.create_warning_effect(src)

// Return false to abort a jump, before the 'warmup' phase.
/datum/shuttle/proc/pre_warmup_checks() as num
	return TRUE

// Ditto, but for afterwards.
/datum/shuttle/proc/post_warmup_checks() as num
	return TRUE

// If you need an event to occur when the shuttle jumps in short or long jump, override this.
// Keep in mind that destination is the intended destination, the shuttle may or may not actually reach it.s
/datum/shuttle/proc/on_shuttle_departure(obj/effect/shuttle_landmark/origin, obj/effect/shuttle_landmark/destination) as null
	return

// Similar to above, but when it finishes moving to the target. Short jump generally makes this occur immediately after the above proc.
// Keep in mind we might not actually have gotten to destination. Check current_location to be sure where we ended up.
/datum/shuttle/proc/on_shuttle_arrival(obj/effect/shuttle_landmark/origin, obj/effect/shuttle_landmark/destination) as null
	return

/datum/shuttle/proc/short_jump(obj/effect/shuttle_landmark/destination) as null
	if(!destination) // Jumping to nowhere would runtime in attempt_move; refuse up front.
		log_shuttle("Shuttle [src] refused short_jump(): null destination landmark.")
		return
	if(moving_status != SHUTTLE_IDLE)
		return

	if(!pre_warmup_checks())
		return

	var/obj/effect/shuttle_landmark/start_location = current_location()
	exterior_ship_plan(src, destination) // on the exterior route its pages load during the warmup
	// TODO - Figure out exactly when to play sounds. Before warmup_time delay? Should there be a sleep for waiting for sounds? or no?
	set_moving_status(SHUTTLE_WARMUP)
	publish_schedule()
	// Manual detachment has no jump sound or destination warning to wait for.
	if(istype(src, /datum/shuttle/autodock/ferry))
		var/datum/shuttle/autodock/ferry/F = src
		if(F.manual_flight && F.grid_enabled())
			short_jump_go(start_location, destination)
			return
	after(src, warmup_time*10, PROC_REF(short_jump_warmed_up), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE, with = list(start_location, destination))

/datum/shuttle/proc/short_jump_warmed_up(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination) as null
	if(moving_status != SHUTTLE_WARMUP)
		return
	if(QDELETED(start_location) || current_location() != start_location || QDELETED(destination))
		recover_departure()
		return
	make_sounds(HYPERSPACE_WARMUP)
	create_warning_effect(destination)
	after(src, 5 SECONDS, PROC_REF(short_jump_go), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE, with = list(start_location, destination)) // so the sound finishes.

/datum/shuttle/proc/short_jump_go(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination) as null
	if(moving_status != SHUTTLE_WARMUP)
		return
	if(QDELETED(start_location) || current_location() != start_location || QDELETED(destination))
		recover_departure()
		return
	if(!post_warmup_checks())
		recover_departure()
		return

	if(!fuel_check())
		recover_departure()
		return

	if (moving_status == SHUTTLE_IDLE)
		make_sounds(HYPERSPACE_END)
		return	//someone cancelled the launch

	set_moving_status(SHUTTLE_INTRANSIT) //shouldn't matter but just to be safe
	on_shuttle_departure(start_location, destination)
	short_jump_transfer(start_location, destination)

/// Use one registration and reservation path for every leg, including
/// non-interactive freight and emergency flights with their own deadlines.
/// `transfer`: one end of the leg is a transfer (an enclosed berth): never sweep both berths, even on one level.
/datum/shuttle/proc/start_grid_flight(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, outbound as num, dx as num, dy as num, duration as num, through = FALSE as num, manual = FALSE as num, transfer = FALSE as num) as num
	if(QDELETED(start_location) || QDELETED(destination) || current_location() != start_location || !destination.is_valid(src) || start_location.cannot_depart(src))
		return FALSE
	var/turf/anchor = interior_origin()
	var/list/hull /*: list(/turf) */ = hull_turfs()
	var/list/sections /*: list(/turf) */ = list()
	for(var/turf/T as anything in hull)
		if(T.icon && !istype(T, /turf/space))
			sections += T
	var/command = outbound ? "grid_leave" : "grid_depart"
	var/two_ended = through || (!transfer && start_location.z == destination.z)
	if(two_ended)
		command = manual ? "grid_free" : "grid_route"
	// Trace a lane the map blocks before the native frame detaches the hull: a lane into the map pins the
	// free body and refuses every dock, and the grid configuration has no jump to fall back on (attempt_move()).
	// Same judgement as shuttle_grid_berth_clearance; the destination's own footprint is left to the reservation.
	if(two_ended || outbound)
		trace_blocked_lane(command, start_location, hull, dx, dy)
	if(two_ended || !outbound)
		trace_blocked_lane(command, destination, hull, dx, dy)
	if(two_ended)
		// Both offsets name the exterior cell beside a berth, on the side the ship
		// arrives or leaves by. Every pose here faces north, so the ship leaves its
		// source berth on the same side it reaches the destination (never into the station).
		if(!flight_grid_corridor(manual = manual, ship = src, anchor = anchor, hull = hull, destination = get_turf(destination), approach_x = dx, approach_y = dy, duration_ds = duration, source = get_turf(start_location), sections = sections, departure_x = dx, departure_y = dy))
			return FALSE
	else if(!flight_grid_leg(outbound = outbound, ship = src, anchor = anchor, hull = hull, destination = get_turf(destination), approach_x = dx, approach_y = dy, duration_ds = duration, source = get_turf(start_location), sections = sections))
		return FALSE
	bind_drives(sections)
	power_net_commit() // the departure split the source berth's shore contacts
	if(through || outbound || dx || start_location.z == destination.z)
		log_world("SHUTTLE_GRID: [src] [command] to [destination] via ([dx], [dy]) with [length(hull)] turfs and [length(sections)] exterior sections")
	else
		log_world("SHUTTLE_GRID: [src] approaching [destination] from [dy] tiles on Y with [length(hull)] turfs and [length(sections)] exterior sections")
	return TRUE

/// The enclosed hangar berth named by transfer_berth_tag, or null.
/datum/shuttle/proc/transfer_berth() as /obj/effect/shuttle_landmark
	if(!transfer_berth_tag)
		return null
	return handle_get(SSshuttles.registered_shuttle_landmarks[transfer_berth_tag])

/// The base route's leg: the default (0, -1) lane at both berths (grid_route). When one end is the ship's enclosed
/// hangar (transfer_berth()), only the other end's lane is flown: out of the hangar the ship transfers onto the
/// destination's lane and flies in (grid_depart); into it, it flies out along the source's lane and transfers at the
/// stopped exit pose (grid_leave).
/datum/shuttle/proc/start_base_grid_flight(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, duration as num) as num
	var/obj/effect/shuttle_landmark/hangar = transfer_berth()
	if(hangar && start_location == hangar && destination != hangar)
		log_world("SHUTTLE_GRID: [src] leaves its enclosed hangar [hangar] ([hangar.x],[hangar.y],[hangar.z]) by transfer; the lane (0, -1) is flown at [destination] only")
		return start_grid_flight(start_location, destination, FALSE, 0, -1, duration, transfer = TRUE)
	if(hangar && destination == hangar && start_location != hangar)
		log_world("SHUTTLE_GRID: [src] flies the lane (0, -1) out of [start_location] and enters its enclosed hangar [hangar] ([hangar.x],[hangar.y],[hangar.z]) by transfer")
		return start_grid_flight(start_location, destination, TRUE, 0, -1, duration, transfer = TRUE)
	return start_grid_flight(start_location, destination, FALSE, 0, -1, duration, TRUE)

/// Every backing turf of the hull: the turfs of the shuttle's areas. A player-built deck has no area of its own (constructed.dm).
/datum/shuttle/proc/hull_turfs() as /list /*returns: list(/turf)*/
	. = list()
	for(var/area/A in shuttle_area)
		for(var/turf/T in contents_of(A))
			. += T

/// The first turf that blocks this hull with its origin placed on `origin_at` and moved `steps` tiles along
/// (`dx`, `dy`), checking every step in between, or null when the whole sweep is clear. A cell is blocked as
/// the native grid sweep blocks it (grid_cell_blocks()). The hull's own backing cells never block it. A missing
/// turf (the map edge) blocks.
/datum/shuttle/proc/grid_footprint_blocker(turf/origin_at, list/hull /*: list(/turf) */, dx as num, dy as num, steps as num) as /turf
	var/turf/origin = interior_origin()
	if(!origin_at || !origin)
		return origin_at
	for(var/step in 0 to steps)
		for(var/turf/T as anything in hull)
			var/turf/cell = locate(origin_at.x + T.x - origin.x + dx * step, origin_at.y + T.y - origin.y + dy * step, origin_at.z)
			if(!cell)
				return origin_at
			if(cell in hull)
				continue
			if(grid_cell_blocks(cell))
				return cell
	return null

/// Whether `cell` stops a moving hull as the native grid sweep does (grid_obstacle() in
/// runtime/crates/bworld/src/shuttle/grid.rs): a dense turf, any /turf/simulated/floor (a deck plate occupies the
/// space), or a dense, lattice or catwalk occupant. A non-floor open turf (sky, fixed CentCom floor) is clear there.
/datum/shuttle/proc/grid_cell_blocks(turf/cell) as num
	if(cell.density || istype(cell, /turf/simulated/floor))
		return TRUE
	for(var/atom/movable/AM as anything in cell)
		if(AM.density || istype(AM, /obj/structure/lattice) || istype(AM, /obj/structure/catwalk))
			return TRUE
	return FALSE

/// The first cell that blocks the lane this hull flies at `berth` by the signed offset (`dx`, `dy`), or null when
/// the lane is clear. The cells of the berth's own footprint are not the lane: a hull docked there owns them, and
/// an arrival's footprint is the reservation's to judge (grid_footprint_blocker(at, hull, 0, 0, 0)), so they are
/// skipped and every other cell the hull sweeps is judged. (Comparing the sweep's first blocker with the
/// footprint's, as this did before 2026-12-21, hid every lane blocker behind a floor-backed berth such as
/// Supply's cargo pad.)
/datum/shuttle/proc/grid_lane_blocker(obj/effect/shuttle_landmark/berth, list/hull /*: list(/turf) */, dx as num, dy as num) as /turf
	var/turf/at = get_turf(berth)
	var/steps = max(abs(dx), abs(dy))
	var/turf/origin = interior_origin()
	if(!at || !steps || !origin)
		return null
	var/list/skip = list() // Turf keys mapped to numeric flags.
	for(var/turf/T as anything in hull)
		skip[T] = TRUE
		var/turf/seat = locate(at.x + T.x - origin.x, at.y + T.y - origin.y, at.z)
		if(seat)
			skip[seat] = TRUE
	var/sx = dx / steps
	var/sy = dy / steps
	for(var/step in 1 to steps)
		for(var/turf/T as anything in hull)
			var/turf/cell = locate(at.x + T.x - origin.x + sx * step, at.y + T.y - origin.y + sy * step, at.z)
			if(!cell)
				return at
			if(skip[cell])
				continue
			if(grid_cell_blocks(cell))
				return cell
	return null

/// Log the lane a `command` leg flies at `berth` when the map blocks it (start_grid_flight()).
/datum/shuttle/proc/trace_blocked_lane(command as text, obj/effect/shuttle_landmark/berth, list/hull /*: list(/turf) */, dx as num, dy as num) as null
	var/turf/blocker = grid_lane_blocker(berth, hull, dx, dy)
	if(blocker)
		log_world("SHUTTLE_GRID: [src] [command] lane ([dx], [dy]) at [berth] ([berth.x],[berth.y],[berth.z]) is blocked at [blocker.x],[blocker.y],[blocker.z] by [blocker.type]; the native sweep stops the hull there")

/// An impact interrupts the current burn. Replan from the physical pose,
/// keeping the original claim and the cabin isolated until the lane clears.
/datum/shuttle/proc/resume_grid_flight() as num
	var/duration = SHUTTLE_APPROACH_TIME
	while(duration <= 10 MINUTES)
		if(flight_grid_assist(ship = src, duration_ds = duration))
			log_world("SHUTTLE_GRID: [src] resuming interrupted approach from current pose")
			return TRUE
		duration *= 2
	return FALSE

/// A ferry may defer the physical transfer while its exterior approaches the berth.
/datum/shuttle/proc/short_jump_transfer(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination) as null
	if(SHUTTLE_GRIDS_ENABLED)
		if(!start_base_grid_flight(start_location, destination, SHUTTLE_APPROACH_TIME))
			recover_departure()
			return
		after(src, SHUTTLE_APPROACH_TIME, PROC_REF(finish_grid_leg), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination), keeps_dead = TRUE)
		return
	if(!attempt_move(destination))
		recover_departure()
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)

/// Web shuttles use the same reserved flight for direct and interim legs.
/datum/shuttle/proc/finish_grid_leg(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim) as null
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	if(QDELETED(destination) || current_location() != start_location || (interim && QDELETED(interim)))
		if(flight_grid_abort(ship = src))
			recover_departure()
		return
	if(flight_grid_flying(ship = src) || (!attempt_move(interim ? interim : destination, !!interim, TRUE) && resume_grid_flight()))
		after(src, 0.2 SECONDS, PROC_REF(finish_grid_leg), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)
		return
	if(current_location() == start_location)
		if(flight_grid_abort(ship = src))
			recover_departure()
		return
	if(interim)
		continue_long_transit(start_location, destination, interim)
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)

// TODO - Far Future - Would be great if this was driven by process too.
/datum/shuttle/proc/long_jump(obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim, travel_time as num) as null
	if(!destination || !interim) // Both landmarks get dereferenced below; a null either way is a config error (e.g. a destination whose map landmark was trimmed).
		log_shuttle("Shuttle [src] refused long_jump(): destination=[destination || "null"], interim=[interim || "null"].")
		return
	if(moving_status != SHUTTLE_IDLE)
		return

	if(!pre_warmup_checks())
		return

	var/obj/effect/shuttle_landmark/start_location = current_location()
	exterior_ship_plan(src, destination) // on the exterior route its pages load during the warmup and the transit
	// TODO - Figure out exactly when to play sounds. Before warmup_time delay? Should there be a sleep for waiting for sounds? or no?
	set_moving_status(SHUTTLE_WARMUP)
	publish_schedule()
	after(src, warmup_time*10, PROC_REF(long_jump_warmed_up), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE, with = list(start_location, destination, interim, travel_time))

/datum/shuttle/proc/long_jump_warmed_up(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim, travel_time) as null
	if(moving_status != SHUTTLE_WARMUP)
		return
	if(QDELETED(start_location) || current_location() != start_location || QDELETED(interim) || QDELETED(destination))
		recover_departure()
		return
	make_sounds(HYPERSPACE_WARMUP)
	create_warning_effect(interim) // Really doubt someone is gonna get crushed in the interim area but for completeness's sake we'll make the warning.
	after(src, 5 SECONDS, PROC_REF(long_jump_depart), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE, with = list(start_location, destination, interim, travel_time)) // so the sound finishes.

/datum/shuttle/proc/long_jump_depart(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim, travel_time as num) as null
	if(moving_status != SHUTTLE_WARMUP)
		return
	if(QDELETED(start_location) || current_location() != start_location || QDELETED(interim) || QDELETED(destination))
		recover_departure()
		return
	if(!post_warmup_checks())
		recover_departure()

	if (moving_status == SHUTTLE_IDLE)
		make_sounds(HYPERSPACE_END)
		return	//someone cancelled the launch

	COOLDOWN_START(src, arrive_time, travel_time*10)
	STAMP(src, depart_time, CLOCK_WORLD)

	set_moving_status(SHUTTLE_INTRANSIT)
	on_shuttle_departure(start_location, destination)

	begin_long_transit(start_location, destination, interim)

/datum/shuttle/proc/begin_long_transit(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim) as null
	if(SHUTTLE_GRIDS_ENABLED)
		if(!start_base_grid_flight(start_location, interim, SHUTTLE_APPROACH_TIME))
			recover_departure()
			return
		after(src, SHUTTLE_APPROACH_TIME, PROC_REF(finish_grid_leg), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, interim), keeps_dead = TRUE)
		return
	if(!attempt_move(interim, TRUE))
		long_jump_arrived(start_location, destination)
		return
	continue_long_transit(start_location, destination, interim)

/datum/shuttle/proc/reserve_long_arrival(obj/effect/shuttle_landmark/destination) as num
	if(!SHUTTLE_GRIDS_ENABLED)
		return FALSE
	var/duration = max(SHUTTLE_APPROACH_TIME, round(COOLDOWN_TIMELEFT(src, arrive_time)))
	return start_base_grid_flight(current_location(), destination, duration) ? TRUE : -1

/datum/shuttle/proc/continue_long_transit(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, obj/effect/shuttle_landmark/interim) as null
	interim.shuttle_arrived()

	if(process_longjump(current_location(), destination)) // To hook custom shuttle code in
		return // It handled it for us (shuttle crash or such)

	transit_reserved = reserve_long_arrival(destination)
	COOLDOWN_RESET(src, progress_sound_cooldown)
	rel_set(src, nameof(transit_start), start_location)
	rel_set(src, nameof(transit_dest), destination)
	transit_warned = FALSE
	set_transit_active(TRUE) // the transit repeat runs while this is set
	long_jump_transit()

/// In transit: every half second until arrival time (the every() while transit_active is set),
/// the travel sound every four seconds (the sound file is five) and the landing warning five seconds out.
/datum/shuttle/proc/long_jump_transit(datum/act/timer/A) as null
	var/obj/effect/shuttle_landmark/start_location = transit_start
	var/obj/effect/shuttle_landmark/destination = transit_dest
	if(COOLDOWN_LAPSED(src, arrive_time))
		if(transit_reserved && SHUTTLE_GRIDS_ENABLED)
			if(transit_reserved < 0)
				transit_reserved = reserve_long_arrival(destination)
				return
			if(flight_grid_flying(ship = src))
				return
			if(!attempt_move(destination, FALSE, TRUE))
				resume_grid_flight()
				return
		else if(transit_reserved < 0 || !attempt_move(destination, FALSE, transit_reserved))
			if(transit_reserved > 0)
				if(!flight_grid_abort(ship = src))
					return
				transit_reserved = -1
			if(!attempt_move(start_location))
				return
		transit_reserved = FALSE
		set_transit_active(FALSE)
		rel_clear(src, nameof(transit_dest))
		rel_clear(src, nameof(transit_start))
		long_jump_arrived(start_location, destination)
		return
	if(COOLDOWN_FINISHED(src, progress_sound_cooldown))
		make_sounds(HYPERSPACE_PROGRESS)
		COOLDOWN_START(src, progress_sound_cooldown, 4 SECONDS)

	if(COOLDOWN_TIMELEFT(src, arrive_time) <= 5 SECONDS && !transit_warned)
		transit_warned = TRUE
		create_warning_effect(destination)

/datum/shuttle/proc/long_jump_arrived(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination) as null
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)

//////////////////////////////
// Forward declarations of public procs. They do nothing because this is not auto-dock.

/datum/shuttle/proc/fuel_check() as num
	return 1 //fuel check should always pass in non-overmap shuttles (they have magic engines)

/datum/shuttle/proc/cancel_launch(user /*: /datum/system/emergency_shuttle|/obj/machinery/computer/shuttle_control|/obj/machinery/computer/supplycomp */, mob/actor) as null
	if(moving_status == SHUTTLE_WARMUP)
		recover_departure()

/// Internal rollback after a failed preflight or a released reservation.
/// Player cancellation policy still belongs to cancel_launch().
/datum/shuttle/proc/recover_departure() as null
	cancel_after(src, SHUTTLE_ROUTE_TIMER)
	set_moving_status(SHUTTLE_IDLE)
	exterior_ship_plan_end(src, "the departure was recovered")
/*
	Docking stuff
*/
/datum/shuttle/proc/dock() as null
	return

/datum/shuttle/proc/undock() as null
	return

/datum/shuttle/proc/force_undock() as null
	return

// Check if we are docked (or never dock) and thus have properly arrived.
/datum/shuttle/proc/check_docked() as num
	return TRUE

// Check if we are undocked and thus probably ready to depart.
/datum/shuttle/proc/check_undocked() as num
	return TRUE

/*****************
* Shuttle Moved Handling * (Observer Pattern Implementation: Shuttle Moved)
* Shuttle Pre Move Handling * (Observer Pattern Implementation: Shuttle Pre Move)
*****************/

/// A shuttle finished moving: from old_location to destination.
ACTION(observer_shuttle_moved, old_location /*: /obj/effect/shuttle_landmark */, destination /*: /datum */, FIXED, notice = /datum/notice/observer_shuttle_moved)

/// A shuttle is about to move: from old_location to destination.
ACTION(observer_shuttle_pre_move, old_location /*: /obj/effect/shuttle_landmark */, destination /*: /datum */, FIXED, notice = /datum/notice/observer_shuttle_pre_move)

/// Physical origin of the mapped interior. A resident grid keeps this origin through every docking.
/datum/shuttle/proc/interior_origin() as /turf
	if(SHUTTLE_GRIDS_ENABLED)
		var/turf/origin = flight_grid_origin(ship = src)
		if(origin)
			return origin
	return get_turf(current_location())

// Move the shuttle to destination if possible.
// Returns TRUE if we actually moved, otherwise FALSE.
/datum/shuttle/proc/attempt_move(obj/effect/shuttle_landmark/destination, interim = FALSE as num, scheduled = FALSE as num) as num
	if(!destination)
		log_shuttle("Shuttle [src] aborting attempt_move(): null destination landmark.")
		return FALSE
	if(current_location() == destination)
		if(debug_logging)
			log_shuttle("Shuttle [src] attempted to move to [destination] but is already there!")
		return FALSE

	if(!destination.is_valid(src))
		if(debug_logging)
			log_shuttle("Shuttle [src] aborting attempt_move() because destination=[destination] is not valid")
		return FALSE
	if(current_location().cannot_depart(src))
		if(debug_logging)
			log_shuttle("Shuttle [src] aborting attempt_move() because current_location=[current_location()] refuses.")
		return FALSE

	// The native transaction can reject a stale or occupied berth. Never publish
	// departure, change controllers or fall back to translating turfs on refusal.
	var/obj/effect/shuttle_landmark/old_location = current_location()
	var/resident = SHUTTLE_GRIDS_ENABLED
	if(resident)
		if(!scheduled || !flight_grid_dock(ship = src, destination = get_turf(destination), direction = NORTH))
			log_shuttle("Resident shuttle [src] refused unplanned or unfinished docking at [destination].")
			return FALSE
		power_net_commit() // the dock transaction paired this berth's shore contacts
		log_world("SHUTTLE_GRID: [src] docked at [destination] with origin [REF(flight_grid_origin(ship = src))]")

	// Observer pattern pre-move
	PUBLISH(src, observer_shuttle_pre_move, old_location = old_location, destination = destination)
	current_location().shuttle_departed(src)

	if(debug_logging)
		log_shuttle("[src] moving to [destination]. Areas are [english_list(shuttle_area)]")
	var/list/translation /*: list(/turf = /turf) */
	if(!resident)
		translation = list()
		for(var/area/A in shuttle_area)
			if(debug_logging)
				log_shuttle("Translating [A]")
			translation += get_turf_translation(get_turf(current_location()), get_turf(destination), A.contents)

	// Actually do it! (This never fails)
	perform_shuttle_move(destination, translation)

	// Observer pattern post-move
	destination.shuttle_arrived(src)
	PUBLISH(src, observer_shuttle_moved, old_location = old_location, destination = destination)
	if(!interim)
		exterior_ship_plan_end(src, "it arrived at [destination]")

	return TRUE

//just moves the shuttle from A to B
//A note to anyone overriding move in a subtype. perform_shuttle_move() must absolutely not, under any circumstances, fail to move the shuttle.
//If you want to conditionally cancel shuttle launches, that logic must go in short_jump() or long_jump()
/datum/shuttle/proc/perform_shuttle_move(obj/effect/shuttle_landmark/destination, list/turf_translation) as null
	if(debug_logging)
		log_shuttle("perform_shuttle_move() current=[current_location()] destination=[destination]")

	ASSERT(current_location() != destination)
	// If shuttle has no internal gravity, update our gravity with destination gravity
	if((shuttle_flags & SHUTTLE_FLAGS_ZERO_G))
		var/new_grav = 1
		if(destination.flags & SLANDMARK_FLAG_ZERO_G)
			var/area/new_area = get_area(destination)
			new_grav = new_area.get_gravity()
		for(var/area/our_area in shuttle_area)
			if(our_area.get_gravity() != new_grav)
				our_area.gravitychange(new_grav)

	// The same subtype callbacks handle ferry direction, docking and route state.
	// A committed resident frame owns its turfs and power nodes for the entire round.
	if(SHUTTLE_GRIDS_ENABLED)
		rel_set(src, nameof(current_location), destination)
		return

	// TODO - Old code used to throw stuff out of the way instead of squashing. Should we?

	// Move, gib, or delete everything in our way! Everything crushed goes as
	// one batched destroy (code/datums/lifecycle/batch.dm).
	destroy_collect_begin()
	for(var/turf/src_turf in turf_translation)
		var/turf/dst_turf = turf_translation[src_turf]
		if(src_turf.is_solid_structure()) // in case someone put a hole in the shuttle and you were lucky enough to be under it
			for(var/atom/movable/AM in turf_contents_of_type(dst_turf, /atom/movable))
				//if(AM.movable_flags & MOVABLE_FLAG_DEL_SHUTTLE)
				//	qdel(AM)
				//	continue
				if(!atom_rules_of(AM).simulated)
					continue
				if(isobserver(AM) || isEye(AM))
					continue
				if(isliving(AM))
					var/mob/living/bug = AM
					bug.gib()
				else
					spent(AM) //it just gets atomized I guess? TODO throw it into space somewhere, prevents people from using shuttles as an atom-smasher
	destroy_collect_end()
	// If there was a zlevel above our origin and we own the ceiling, erase our ceiling now we're leaving (one load for all of it)
	var/list/ceiling_erase /*: list(/turf = null|path) */ = list()
	if(ceiling_type && HasAbove(current_location().z))
		for(var/area/A in shuttle_area)
			for(var/turf/TO in contents_of(A))
				var/turf/TA = GetAbove(TO)
				if(istype(TA, ceiling_type))
					ceiling_erase[TA] = get_base_turf_by_area(TA)
	if(length(ceiling_erase))
		place_turfs(ceiling_erase, clear = FALSE, label = "shuttle ceiling erase", tell_universe = TRUE, force_lighting_update = TRUE)
	for(var/area/A in shuttle_area)
		if(knockdown)
			for(var/mob/living/M in contents_of(A))
				if(M.is_incorporeal())
					continue
				if(M?.buckled_to())
					to_chat(M, span_red("Sudden acceleration presses you into \the [M?.buckled_to()]!"))
					shake_camera(M, 3, 1)
				else
					to_chat(M, span_red("The floor lurches beneath you!"))
					shake_camera(M, 10, 1)
					// TODO - tossing?
					//M.visible_message(span_warning("[M.name] is tossed around by the sudden acceleration!"))
					//M.throw_at_random(FALSE, 4, 1)
					if(istype(M, /mob/living/carbon))
						M.status_at_least(STAT_WEAKENED, 3)
						if(move_direction)
							throw_a_mob(M,move_direction)

	// Update our base turfs before we move, so that transparent turfs look good.
	var/new_base = destination.base_turf || /turf/space
	for(var/area/A as anything in shuttle_area)
		A.base_turf = new_base

	// Actually do the movement of everything - This replaces origin.move_contents_to(destination)
	var/translate_start = TICK_USAGE_REAL
	translate_turfs(turf_translation, current_location().landing_area(), current_location().base_turf)
	rel_set(src, nameof(current_location), destination)
	var/translate_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - translate_start)

	// If there's a zlevel above our destination, paint in a ceiling on it so we retain our air
	if(ceiling_type && HasAbove(current_location().z))
		var/list/ceiling_paint /*: list(/turf = path) */ = list()
		for(var/area/A in shuttle_area)
			for(var/turf/TD in contents_of(A))
				var/turf/TA = GetAbove(TD)
				if(istype(TA, get_base_turf_by_area(TA)) || isopenspace(TA))
					if(get_area(TA) in shuttle_area)
						continue
					ceiling_paint[TA] = ceiling_type
		if(length(ceiling_paint))
			place_turfs(ceiling_paint, clear = FALSE, label = "shuttle ceiling paint", tell_universe = TRUE, force_lighting_update = TRUE, preserve_outdoors = TRUE)

	// translate_turfs() moves objects by loc, so cables and power machines send
	// their new turfs to the power network here (one commit).
	var/list/moved_turfs = list()
	for(var/turf/source in turf_translation)
		moved_turfs += turf_translation[source]
	var/power_start = TICK_USAGE_REAL
	SSmachines.power_reregister(moved_turfs)
	log_world("SHUTTLE_MOVE_PROFILE: [src] to [destination]: translate_turfs [round(translate_ms, 0.1)] ms, power re-register of [length(moved_turfs)] turf(s) [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - power_start), 0.1)] ms")
	// Adjust areas of mothershuttle so it doesn't try and bring us with it if it jumps while we aren't on it.
	if(mothershuttle)
		var/datum/shuttle/MS = shuttles_shuttles()[mothershuttle]
		if(MS)
			if(current_location().landmark_tag == motherdock)
				MS.include_shuttle_area(shuttle_area) // We are now on mothershuttle! Bring us along!
			else
				MS.remove_shuttle_area(shuttle_area) // We have left mothershuttle! Don't bring us along!

	return

//returns 1 if the shuttle has a valid arrive time
/datum/shuttle/proc/has_arrive_time() as num
	return (moving_status == SHUTTLE_INTRANSIT)

/datum/shuttle/proc/make_sounds(sound_type as num) as null
	var/sound_to_play = null
	switch(sound_type)
		if(HYPERSPACE_WARMUP)
			sound_to_play = SFX_EFFECTS_SHUTTLES_HYPERSPACE_BEGIN
		if(HYPERSPACE_PROGRESS)
			sound_to_play = SFX_EFFECTS_SHUTTLES_HYPERSPACE_PROGRESS
		if(HYPERSPACE_END)
			sound_to_play = SFX_EFFECTS_SHUTTLES_HYPERSPACE_END
	for(var/area/A in shuttle_area)
		for(var/obj/machinery/door/E in contents_of(A))	//dumb, I know, but playing it on the engines doesn't do it justice
			playsound(E, sound_to_play, 50, FALSE)

/datum/shuttle/proc/message_passengers(message as text) as null
	for(var/area/A in shuttle_area)
		for(var/mob/M in contents_of(A))
			M.show_message(message, 2)

/datum/shuttle/proc/find_children() as /list /*returns: list(/datum/shuttle)*/
	. = list()
	for(var/shuttle_name in shuttles_shuttles())
		var/datum/shuttle/shuttle = shuttles_shuttles()[shuttle_name]
		if(shuttle.mothershuttle == name)
			. += shuttle

//Returns the areas in shuttle_area that are not actually child shuttles.
/datum/shuttle/proc/find_childfree_areas() as /list /*returns: list(/area)*/
	. = shuttle_area.Copy()
	for(var/datum/shuttle/child in find_children())
		. -= child.shuttle_area

/datum/shuttle/proc/get_location_name() as text
	if(moving_status == SHUTTLE_INTRANSIT)
		return "In transit"
	return current_location().name

/// Wakes the status displays that show this shuttle's schedule (KEY_SHUTTLE_SCHEDULE).
/datum/shuttle/proc/publish_schedule() as null
	if(src == SSemergency_shuttle?.shuttle)
		PUBLISH(SSemergency_shuttle, shuttle_schedule_change)
	else if(src == SSsupply?.shuttle)
		PUBLISH(SSsupply, shuttle_schedule_change)

/// Set current_location_tag, not this: New() resolves the tag into the landmark.
/datum/shuttle/proc/current_location() as /obj/effect/shuttle_landmark
	return current_location

/// Refresh mapped thrusters on each launch. Player-built additions also
/// join the current flight when their installation completes.
/datum/shuttle/proc/bind_drives(list/sections /*: list(/turf) */) as null
	deck_size = length(sections)
	rel_clear(src, nameof(drives))
	for(var/turf/T in sections)
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			var/obj/structure/shuttle/engine/propulsion/E = AM
			if(istype(E))
				rel_add(src, nameof(drives), E)
