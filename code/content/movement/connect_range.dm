/**
 * Tells a listener what happens on every turf in range of a tracked atom (like a loc hook, but for every turf in range).
 * A plain datum owned by whoever creates it (hold it in a declared var); it deletes itself when the tracked atom is deleted.
 *
 * It is one entry in the range watcher's grid (code/datums/range_watch.dm), not a hook per turf: the listener's procs `on_entered`, `on_exited`
 * and `on_initialized` are called as x(turf, thing, other) for RANGE_ENTERED, RANGE_EXITED and RANGE_INITIALIZED on any turf within `range` (a square) of the tracked
 * atom's turf. The atom's own movement, and the movement of every container it is nested in, moves the watcher.
 */
/datum/connect_range
	/// Who the connection is made for (their procs are called).
	var/datum/listener
	/// The listener's procs called for RANGE_ENTERED, RANGE_EXITED and RANGE_INITIALIZED on each turf in range (null: none). Proc-ref slot
	/// fields: New()'s slots fill them.
	var/on_entered //: text|/proc|null
	var/on_exited //: text|/proc|null
	var/on_initialized //: text|/proc|null
	/**
	 * The atom being tracked. The datum deletes itself if the tracked is deleted.
	 * The watcher is also moved whenever it moves (if it's a movable).
	 */
	var/atom/tracked

	/// The watcher is made only for turfs not farther from tracked than this.
	var/range //: num|null
	/// Whether this works when the movable isn't directly located on a turf.
	var/works_in_containers as num|null

	/// Where the watcher is: the tracked atom's turf. cz is null while it is not in the grid.
	var/cx as num|null
	var/cy as num|null
	var/cz as num|null
	/// The grid buckets the watcher is in.
	var/list/buckets //: list(num)


CAPABILITIES(/datum/connect_range)
	ref_one(nameof(listener))
	ref_one(nameof(tracked))

/datum/connect_range/New(datum/listener, atom/tracked, on_entered /*: /proc|text */, on_exited /*: /proc|text */, on_initialized /*: /proc|text */, range as num, works_in_containers = TRUE as num)
	PROC_SLOT(on_entered)
	PROC_SLOT(on_exited)
	PROC_SLOT(on_initialized)
	..()
	if(!isatom(tracked) || isarea(tracked) || range < 0)
		log_runtime("CONNECT_RANGE: [listener?.type] passed an invalid target [tracked] ([tracked?.type]) or range [range]")
		return
	rel_set(src, nameof(listener), listener)
	src.on_entered = on_entered
	src.on_exited = on_exited
	src.on_initialized = on_initialized
	src.range = range
	src.works_in_containers = works_in_containers
	set_tracked(tracked)

// owned state datum (was a component) leaves the grid and detaches from its owner.
/datum/connect_range/lifecycle_prerelease()
	..()
	var/atom/T = tracked()
	if(T)
		unobserve_containers(isturf(T) ? T : T.loc)
	range_unwatch()

/// Was re-adding the component: update the target, range and container setting in place.
/datum/connect_range/proc/update(atom/tracked, new_range as num, new_works_in_containers = TRUE as num) as null
	if(src.tracked() != tracked)
		set_tracked(tracked)
	if(range == new_range && works_in_containers == new_works_in_containers)
		return
	//Leave the grid with the old settings.
	unobserve_containers(isturf(tracked) ? tracked : tracked.loc)
	range_unwatch()
	range = new_range
	works_in_containers = new_works_in_containers
	//Join it again with the new settings.
	update_hooks(src.tracked())

/datum/connect_range/proc/set_tracked(atom/new_tracked) as null
	if(tracked()) //Leave the old tracked and its surroundings
		unobserve_containers(isturf(tracked()) ? tracked() : tracked().loc)
		range_unwatch()
		unobserve(tracked(), /datum/notice/moved, src)
		unobserve(tracked(), /datum/notice/qdeleting, src)
	rel_set(src, nameof(tracked), new_tracked)
	if(!tracked())
		return
	//Watch the new tracked atom and its surroundings.
	observe(tracked(), /datum/notice/moved, src, then(PROC_REF(on_moved)))
	observe(tracked(), /datum/notice/qdeleting, src, then(PROC_REF(handle_tracked_qdel)))
	update_hooks(tracked())

/datum/connect_range/proc/handle_tracked_qdel(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	ended_with(src)

/datum/connect_range/proc/update_hooks(atom/target, atom/old_loc) as null
	var/turf/current_turf = get_turf(target)
	if(isnull(current_turf))
		unobserve_containers(old_loc)
		range_unwatch()
		return

	var/loc_is_movable = ismovable(target.loc)

	if(loc_is_movable)
		if(!works_in_containers)
			unobserve_containers(old_loc)
			range_unwatch()
			return

	//Only move the watcher if it's moved to a new turf.
	if(current_turf == get_turf(old_loc))
		unobserve_containers(old_loc)
		return
	unobserve_containers(old_loc)
	if(loc_is_movable)
		//Keep track of possible movement of all movables the target is in.
		for(var/atom/movable/container as anything in get_nested_locs(target))
			observe(container, /datum/notice/moved, src, then(PROC_REF(on_moved)))
	if(!listener)
		return
	range_watch(current_turf)

/// Stops watching the movement of the containers around `location` (the places the tracked atom was nested in).
/datum/connect_range/proc/unobserve_containers(atom/location) as null
	//The location is null or is a container and we shouldn't have been watching it
	if(isnull(location) || (!works_in_containers && !isturf(location)))
		return
	if(ismovable(location))
		for(var/atom/movable/target as anything in (get_nested_locs(location) + location))
			unobserve(target, /datum/notice/moved, src)

/// Puts the watcher in the grid around `center`: in every bucket the square of its range touches, and out of the ones it no longer does.
/datum/connect_range/proc/range_watch(turf/center) as null
	cx = center.x
	cy = center.y
	var/was_watching = !isnull(cz)
	cz = center.z
	var/list/wanted /*: list(num) */ = list()
	// Bit shifts are unsigned in DM: clamp to the first turf before shifting, never shift a negative coordinate.
	for(var/bx in (max(cx - range, 1) >> RANGE_BUCKET_SHIFT) to (max(cx + range, 1) >> RANGE_BUCKET_SHIFT))
		for(var/by in (max(cy - range, 1) >> RANGE_BUCKET_SHIFT) to (max(cy + range, 1) >> RANGE_BUCKET_SHIFT))
			wanted += RANGE_BUCKET_KEY(cz, bx, by)
	var/list/was_in /*: list(num) */ = buckets || list()
	for(var/key in was_in - wanted)
		range_leave_bucket(key)
	for(var/key in wanted - was_in)
		var/list/bucket = range_watch_cell(round(key / 1000000), round((key % 1000000) / 1000), key % 1000, TRUE)
		bucket += src
	buckets = wanted
	if(!was_watching)
		GLOB.range_watch_count++

/// Takes the watcher out of the grid.
/datum/connect_range/proc/range_unwatch() as null
	for(var/key in buckets)
		range_leave_bucket(key)
	buckets = null
	if(!isnull(cz))
		cz = null
		GLOB.range_watch_count--

/datum/connect_range/proc/range_leave_bucket(key as num) as null
	var/list/bucket = range_watch_cell(round(key / 1000000), round((key % 1000000) / 1000), key % 1000)
	bucket?.Remove(src)

/// A turf in a bucket the watcher is in had `kind` happen to `thing`: if the turf is in range, the listener hears it.
/datum/connect_range/proc/notify(turf/location, kind as text, atom/movable/thing, other /*: /atom */) as null
	if(location.z != cz || abs(location.x - cx) > range || abs(location.y - cy) > range)
		return
	if(QDELETED(listener))
		return
	switch(kind)
		if(RANGE_ENTERED)
			if(on_entered)
				PLANNED_CALL(listener, on_entered)(location, thing, other)
		if(RANGE_EXITED)
			if(on_exited)
				PLANNED_CALL(listener, on_exited)(location, thing, other)
		if(RANGE_INITIALIZED)
			if(on_initialized)
				PLANNED_CALL(listener, on_initialized)(location, thing, other)

/datum/connect_range/proc/on_moved(datum/notice/moved/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/atom/movable/moved_thing = A.target
	update_hooks(moved_thing, A.old_loc)

/// The atom being tracked (a relation view).
/datum/connect_range/proc/tracked() as /atom
	return tracked
