#define MAX_THROWING_DIST 1280 // 5 z-levels on default width
#define MAX_TICKS_TO_MAKE_UP 3 //how many missed ticks will we attempt to make up for this run.

// A throw in flight (fold wave F3; SSthrowing is gone). Each /datum/thrownthing runs on the
// throw_steps system (code/controllers/subsystems/tick_members.dm): throw_at() starts it,
// throw_step() moves it once per server tick, and it parks when it lands (finalize() deletes it).

/datum/thrownthing
	/// The movable being thrown (which holds this throw as `throwing`). Deleting the movable deletes the throw. Read with throw_subject().
	var/atom/movable/subject
	///The original intended target of the throw (a relation view).
	var/atom/initial_target
	///The turf that the target was on, if it's not a turf itself (a relation view).
	var/turf/target_turf
	///The turf that we were thrown from (a relation view).
	var/turf/starting_turf
	///If the target happens to be a carbon and that carbon has a body zone aimed at, this is carried on here.
	var/target_zone as text|null
	///The initial direction of the thrower of the thrownthing for building the trajectory of the throw.
	var/init_dir //: num|null
	var/cross_frame = FALSE as num
	///The maximum number of turfs that the thrownthing will travel to reach its target.
	var/maxrange //: num|null
	///Turfs to travel per tick
	var/speed //: num|null
	///If a mob is the one who has thrown the object, then it's moved here (a relation view). This can be null and must be null checked before trying to use it.
	var/mob/thrower
	///A variable that helps in describing objects thrown at an angle, if it should be moved diagonally first or last.
	var/diagonals_first //: num|null
	///Set to TRUE if the throw is exclusively diagonal (45 Degree angle throws for example)
	var/pure_diagonal as num|null
	///Tracks how far a thrownthing has traveled mid-throw for the purposes of maxrange
	var/dist_travelled = 0 as num
	///The start_time obtained via world.time for the purposes of tiles moved/tick.
	var/start_time as num|null
	///Distance to travel in the X axis/direction.
	var/dist_x //: num|null
	///Distance to travel in the y axis/direction.
	var/dist_y //: num|null
	///The Horizontal direction we're traveling (EAST or WEST)
	var/dx //: num|null
	///The VERTICAL direction we're traveling (NORTH or SOUTH)
	var/dy //: num|null
	///The movement force provided to a given object in transit. More info on these in move_force.dm
	var/force = 1 as num
	///If the throw is gentle, then the thrownthing is harmless on impact.
	var/gentle = FALSE as num
	///How many tiles that need to be moved in order to travel to the target.
	var/diagonal_error //: num|null
	///When the throw lands, then_owner.then(then_with...) runs: a PROC_REF on then_owner. Nothing runs when then_owner is gone.
	var/then //: text|/proc|null
	var/datum/then_owner
	var/list/then_with //: list(/datum|num|text|path|list(json))
	///Mainly exists for things that would freeze a thrown object in place, like a timestop'd tile. Or a Tractor Beam.
	var/paused = FALSE as num
	///How long an object has been paused for, to be added to the travel time.
	var/delayed_time = 0 as num
	///The last world.time value stored when the thrownthing was moving.
	var/last_move = 0 as num
	/// If our thrownthing has been blocked
	var/blocked = FALSE as num

CAPABILITIES(/datum/thrownthing)
	ref_one(nameof(initial_target))
	ref_one(nameof(thrower))
	ref_one(nameof(subject), /atom/movable, on_other_deleted = OTHER_DELETE_ME)
	ref_one(nameof(then_owner))
	ref_one(nameof(starting_turf))
	ref_one(nameof(target_turf))

/// The movable this throw carries, or null.
/datum/thrownthing/proc/throw_subject() as /atom/movable
	return subject

/datum/thrownthing/New(atom/movable/thrownthing, atom/target, init_dir as num, maxrange as num, speed as num, mob/thrower, diagonals_first as num, force as num, gentle as num, then /*: /proc|text */, datum/then_owner, list/then_with /*: list(/datum|num|text|path|list(json)) */, target_zone as text)
	PROC_SLOT(then)
	. = ..()
	rel_set(src, nameof(subject), thrownthing)
	rel_set(src, nameof(starting_turf), get_turf(thrownthing))
	var/turf/target_turf = get_turf(target)
	rel_set(src, nameof(target_turf), target_turf)
	if(target_turf != target)
		rel_set(src, nameof(initial_target), target)
	src.init_dir = init_dir
	src.maxrange = maxrange
	src.speed = speed
	if(thrower)
		rel_set(src, nameof(thrower), thrower)
	src.diagonals_first = diagonals_first
	src.force = force
	src.gentle = gentle
	src.then = then
	if(then_owner)
		rel_set(src, nameof(then_owner), then_owner)
	src.then_with = then_with
	src.target_zone = target_zone
	if(!QDELETED(thrower) && ismob(thrower))
		src.target_zone = hud_of(thrower)?.zone_sel ? hud_of(thrower)?.zone_sel?.selecting : null

	var/delta_x = target.x - thrownthing.x
	var/delta_y = target.y - thrownthing.y
	// On an exterior route the throw is aimed through the spatial mapping: the canonical delta, the same as the raw one inside one grid
	// (code/world/systems/mapping_exterior.dm). Its steps below are resolved the same way, so a throw across a seam flies as one mid-page.
	var/list/through /*: list(num) */ = length(GLOB.exterior_route_levels) ? exterior_frame_delta(thrownthing, target) : null
	if(through)
		delta_x = through[1]
		delta_y = through[2]
	if(SHUTTLE_GRIDS_ENABLED && starting_turf && target_turf)
		var/list/displacement = flight_throw_delta(departure = starting_turf, target = target_turf)
		if(length(displacement))
			cross_frame = TRUE
			delta_x = displacement[1]
			delta_y = displacement[2]
	dist_x = abs(delta_x)
	dist_y = abs(delta_y)
	dx = delta_x > 0 ? EAST : WEST
	dy = delta_y > 0 ? NORTH : SOUTH
	if(cross_frame)
		src.init_dir = (dist_x ? dx : 0) | (dist_y ? dy : 0)

	if (dist_x == dist_y)
		pure_diagonal = TRUE

	else if(dist_x <= dist_y)
		var/olddist_x = dist_x
		var/olddx = dx
		dist_x = dist_y
		dist_y = olddist_x
		dx = dy
		dy = olddx

	diagonal_error = dist_x/2 - dist_y

	STAMP(src, start_time, CLOCK_WORLD)


/// Phase 2: the throw leaves the throwing lane (the throw_of unlink clears the movable's `throwing`).
/datum/thrownthing/lifecycle_dematerialize()
	. = ..()
	SSthrow_steps.kernel_leave(src)

/// One server tick of flight on the throwing lane (was SSthrowing.fire()).
/datum/thrownthing/proc/throw_step() as num
	if(QDELETED(src) || QDELETED(throw_subject()))
		return PROCESS_KILL
	tick()
	if(QDELETED(src))
		return PROCESS_KILL

/// Returns the thrower, or null
/datum/thrownthing/proc/get_thrower() as /mob
	return QDELETED(thrower) ? null : thrower

/datum/thrownthing/proc/tick() as null
	var/atom/movable/AM = throw_subject()
	if (!AM || !isturf(AM.loc) || !AM.throwing)
		finalize()
		return

	if(paused)
		delayed_time += world.time - last_move
		return

	if (dist_travelled && hitcheck(get_turf(AM))) //to catch sneaky things moving on our tile while we slept
		finalize()
		return

	STAMP(src, last_move, CLOCK_WORLD)

	var/area/A = get_area(AM.loc)
	var/atom/step
	var/flight = SHUTTLE_GRIDS_ENABLED

	//calculate how many tiles to move, making up for any missed ticks.
	var/turf/target_turf = src.target_turf
	var/tilestomove = CEILING(min(((((world.time+world.tick_lag) - start_time + delayed_time) * speed) - (dist_travelled ? dist_travelled : -1)), speed*MAX_TICKS_TO_MAKE_UP) * world.tick_lag, 1) // one lane step per server tick (SSthrowing.wait was 1 tick)
	while (tilestomove-- > 0)
		if ((dist_travelled >= maxrange || AM.loc == target_turf) && (A && A.get_gravity()))
			finalize()
			return

		// The step's direction, then its cell. Both go through the spatial mapping (exterior_get_dir(), exterior_next_cell(): get_dir() and
		// get_step() off an exterior route and inside one grid), so a throw keeps its line across a page seam.
		var/step_dir
		if (!cross_frame && dist_travelled <= max(dist_x, dist_y)) //if we haven't reached the target yet we home in on it, otherwise we use the initial direction
			step_dir = exterior_get_dir(AM, target_turf)
		else
			step_dir = init_dir

		var/error_before = diagonal_error
		if (!pure_diagonal) // not a purely diagonal trajectory and we don't want all diagonal moves to be done first
			if (diagonal_error >= 0 && max(dist_x,dist_y) - dist_travelled != 1) //we do a step forward unless we're right before the target
				step_dir = dx
			diagonal_error += (diagonal_error < 0) ? dist_x/2 : -dist_y
		var/next = exterior_next_cell(AM, step_dir, AM)
		if(next == EXTERIOR_STEP_REFUSED)
			// The next cell's page is not resident (requested): the throw holds its flight, as a paused one does, and takes this step again on
			// a later tick with its line intact. Missing data is never vacuum and the step is never taken twice.
			diagonal_error = error_before
			delayed_time += world.tick_lag
			log_mapping("exterior: throw of [global.log_info_line(AM)] holds at [global.log_info_line(AM.loc)] going [dir2text(step_dir)]: its next cell's page is not resident")
			return
		if(isturf(next))
			step = next
		else
			step = null

		// Once the throw is coasting, preserve fractional motion independently
		// of the thrower's frame. Hit and arrival policy still belong here.
		var/atom/previous = AM.loc
		if(flight && (cross_frame || dist_travelled >= max(dist_x, dist_y)))
			var/list/stride = flight_drift_stride(body = AM, departure = previous, direction = init_dir, tiles_per_second = speed * (1 SECOND))
			if(length(stride))
				init_dir = stride[1]
				step = init_dir ? get_step(AM, init_dir) : null

		if (!step) // going off the edge of the map makes get_step return null, don't let things go off the edge
			finalize()
			return

		if (hitcheck(step))
			finalize()
			return

		if(flight && (cross_frame || isspace(previous) || dist_travelled >= max(dist_x, dist_y)))
			flight_drift_commit(body = AM, arrival = step)
		AM.Move(step, exterior_get_dir(AM, step))

		if (!AM)		// Us moving somehow destroyed us?
			return

		if (!AM.throwing) // we hit something during our move
			finalize(hit = TRUE)
			return

		if(AM.loc != step)
			finalize(hit = TRUE)
			return
		if(flight && isspace(AM.loc) && !isspace(previous))
			flight_drift_launch(body = AM, departure = previous, direction = init_dir, tiles_per_second = speed * (1 SECOND))
		dist_travelled++

		if (dist_travelled > MAX_THROWING_DIST)
			finalize()
			return

		A = get_area(AM.loc)

/datum/thrownthing/proc/finalize(hit = FALSE as num, t_target /*: /atom */=null) as null
	//done throwing, either because it hit something or it finished moving
	var/atom/movable/thrownthing = throw_subject()
	if(QDELETED(thrownthing))
		return
	if(SHUTTLE_GRIDS_ENABLED)
		flight_drift_finish(release_motion = !hit && dist_travelled > MAX_THROWING_DIST && isitem(thrownthing), body = thrownthing)
	rel_clear(thrownthing, nameof(thrownthing.throwing))
	if (!hit)
		var/atom/movable/actual_target = initial_target
		for (var/thing in get_turf(thrownthing)) //looking for our target on the turf we land on.
			var/atom/A = thing
			if (A == actual_target)
				hit = TRUE
				thrownthing.throw_impact(A, src)
				break
		if (!hit)
			thrownthing.throw_impact(get_turf(thrownthing), src)  // we haven't hit something yet and we still must, let's hit the ground.

	if(ismob(thrownthing))
		var/mob/M = thrownthing
		STATE_SET(M, mob_misc, inertia_dir, init_dir)

	if(t_target && !QDELETED(thrownthing))
		thrownthing.throw_impact(t_target, src)

	if(then && !QDELETED(then_owner))
		holder_call(then_owner, then, then_with)

	if (!QDELETED(thrownthing))
		thrownthing.fall()

	spent(src)

/datum/thrownthing/proc/hitcheck(turf/T) as num
	var/atom/movable/hit_thing
	var/atom/movable/thrownthing = throw_subject()
	var/mob/thrower = get_thrower()
	for (var/thing in contents_of(T))
		var/atom/movable/AM = thing
		if (AM == thrownthing || (AM == thrower && !ismob(thrownthing)))
			continue
		if (!AM.density || atom_rules_of(AM).throwpass)//check if ATOM_FLAG_CHECKS_BORDER as an atom_flag is needed
			continue
		if (!hit_thing || AM.layer > hit_thing.layer)
			hit_thing = AM

	if(hit_thing)
		finalize(hit=TRUE, t_target=hit_thing)
		return TRUE

#undef MAX_THROWING_DIST
#undef MAX_TICKS_TO_MAKE_UP

/// Where a thrown movable was thrown from (the weak throw_source slot: a bottle thrown in anger). A global helper keeps the proc off the base type.
/proc/movable_throw_source(atom/movable/AM) as /turf
	return STATE_REF(AM, movable_misc, throw_source)
