// A* pathfinding integration for the brain.
//
// The legacy ai_holder stores the cached path on itself; we do the same on
// the brain. A search is a /datum/io/path request served by the path system (code/engine/io/path.dm), which runs the same
// /datum/pathfinding/astar the legacy holder used; the brain never waits for it. ID-card access is
// honoured so doors a mob can open are walked through instead of avoided.
//
// Behaviors that want smart movement call brain.smart_step_toward(target).
// Dumb behaviors keep using step_to() and pay nothing for the pathing infra.

/// Backoff after a failed A*: first retry after MIN, doubling per consecutive
/// failure up to MAX. Without this an unreachable goal costs one pathfind per
/// 250ms fast tick for every mob chasing it.
#define PATH_BACKOFF_MIN (1 SECOND)
#define PATH_BACKOFF_MAX (8 SECONDS)

/datum/ai_brain
	/// Cached A* path. List of turfs from current position to path_goal.
	var/list/planned_path = null //: list(/turf)
	/// Turf the cached path was computed to. Recomputed when target moves far.
	var/tmp/turf/path_goal
	/// Consecutive failed step attempts. After 3 we recompute.
	var/failed_steps = 0 as num
	/// How far the goal can drift before recompute. Keeps us from recomputing
	/// every tick when chasing a moving target.
	var/path_recompute_tolerance = 2 as num
	var/path_navigation_revision = 0 as num
	/// When the last A* failed (zero when the last pathfind succeeded): a failed A* toward (roughly) the same goal is
	/// not retried until path_fail_backoff has passed from then.
	var/path_failed_at = 0 as num
	/// Current failure backoff (deciseconds); grows with consecutive failures.
	var/path_fail_backoff = 0 as num
	/// TRUE while a /datum/io/path request for this brain is open: only one is, and the brain steps directly meanwhile.
	var/path_pending = FALSE as num

/datum/ai_brain/proc/clear_path() as null
	planned_path = null
	rel_clear(src, nameof(path_goal))
	failed_steps = 0

/// Asks the path system for a path from the holder to `goal`. The answer arrives in have_path().
/datum/ai_brain/proc/request_path(turf/goal, min_dist = 1 as num, max_path = 128 as num) as num
	var/turf/start = get_turf(holder)
	if(!start || !goal)
		return FALSE
	var/obj/item/card/id/potential_id = holder.GetIdCard()
	path_pending = TRUE
	open_request(src, /datum/io/path, PROC_REF(have_path), start = start, goal = goal, mover = holder, target_distance = min_dist, max_path_length = max_path * 2, access = potential_id?.access?.Copy())
	return TRUE

/// The path system's answer (or its refusal): the cached path, or the failure backoff.
/datum/ai_brain/proc/have_path(datum/act/request/A) as null
	path_pending = FALSE
	var/datum/io/path/R = A.request
	var/turf/target_turf = R.goal
	if(!holder || QDELETED(holder))
		return
	planned_path = A.answer ? R.path : null
	rel_set(src, nameof(path_goal), target_turf)
	path_navigation_revision = num_or_null(GLOB.ai_navigation_revision)
	failed_steps = 0
	if(!length(planned_path))
		path_fail_backoff = path_fail_backoff ? min(path_fail_backoff * 2, PATH_BACKOFF_MAX) : PATH_BACKOFF_MIN
		STAMP(src, path_failed_at, CLOCK_WORLD)
		ai_trace_log("[holder] brain: A* to [target_turf] failed, backing off [path_fail_backoff]ds")
		return
	path_fail_backoff = 0
	path_failed_at = 0

/// One smart step toward an atom. Re-uses a cached path when the goal is
/// close to the previous goal; recomputes otherwise. Returns TRUE if the mob
/// moved this call, FALSE if the path is exhausted or movement failed.
/datum/ai_brain/proc/smart_step_toward(atom/target, get_to = 1 as num) as num
	if(!target || !holder)
		clear_path()
		return FALSE
	var/turf/target_turf = get_turf(target)
	if(!target_turf)
		clear_path()
		return FALSE
	// Across a page seam of the continuous exterior (one route deck, two levels) the search and the steps run on the canonical grid: the pack's
	// flow field, the A* (its seam search, code/host/helpers/pathfinding/astar.dm) and, while that answer is pending or empty, seam_step_toward().
	// Any other pair of levels: no path. With no live route `across` is FALSE and every distance below is get_dist().
	var/across = target_turf.z != holder.z
	if(across && !exterior_frame_pair(holder, target_turf))
		clear_path()
		return FALSE

	// A pack of several members shares one flow field per goal (pack/flowfield.dm): a member the field covers steps along it and never searches.
	if(pack?.shares_paths())
		if(get_to > 0 && exterior_dist(holder, target_turf) <= get_to)
			return FALSE
		var/turf/shared_next = pack.flow_step(src, target_turf)
		if(shared_next)
			holder.face_atom(shared_next)
			var/turf/shared_from = get_turf(holder)
			act_step(shared_next)
			if(get_turf(holder) != shared_from)
				failed_steps = 0
				return TRUE

	// Recompute if no cached path, goal moved too far, or we keep failing.
	var/need_recompute = !length(planned_path)
	if(!need_recompute && path_goal() && exterior_dist(path_goal(), target_turf) > path_recompute_tolerance)
		need_recompute = TRUE
	if(!need_recompute && failed_steps >= 3)
		need_recompute = TRUE
	if(!need_recompute && path_navigation_revision != GLOB.ai_navigation_revision)
		need_recompute = TRUE
	if(need_recompute)
		// A recent A* to this same goal (same nav revision, goal hasn't
		// drifted) came back empty: honour the backoff instead of recomputing
		// on every fast tick. A moved goal or a map change retries at once.
		if(path_failed_at && ELAPSED(src, path_failed_at, CLOCK_WORLD) < path_fail_backoff \
			&& path_goal() && exterior_dist(path_goal(), target_turf) <= path_recompute_tolerance \
			&& path_navigation_revision == GLOB.ai_navigation_revision)
			return across ? seam_step_toward(target_turf, get_to) : FALSE
		if(path_pending)
			return across ? seam_step_toward(target_turf, get_to) : FALSE
		// The answer lands in have_path(): at once when the path system has the tick to search in (the request is already
		// answered when it returns), else a few ticks later, and until then the caller steps directly.
		request_path(target_turf, get_to)
		if(path_pending || !length(planned_path))
			return across ? seam_step_toward(target_turf, get_to) : FALSE

	// Strip any path entries we've already reached (mob moved by other means).
	while(length(planned_path) && planned_path[1] == get_turf(holder))
		planned_path.Cut(1, 2)
	if(!length(planned_path))
		clear_path()
		return FALSE

	var/turf/next = planned_path[1]
	if(exterior_dist(holder, next) > 1)
		// Path desynced — recompute next tick.
		failed_steps++
		return FALSE
	var/turf/old_loc = get_turf(holder)
	if(next.z != old_loc.z)
		holder.set_dir(exterior_get_dir(old_loc, next))
		trace("path step across a seam: z[old_loc.z] [old_loc.x],[old_loc.y] -> z[next.z] [next.x],[next.y] toward [target_turf] (z[target_turf.z])")
	else
		holder.face_atom(next)
	act_step(next)
	if(get_turf(holder) != old_loc)
		planned_path.Cut(1, 2)
		failed_steps = 0
		return TRUE
	failed_steps++
	return FALSE

/// One direct step toward `target_turf` on another level of the holder's exterior route deck (doc/rewrite/proposals/continuous_space.md step 4),
/// while smart_step_toward()'s seam-aware A* answer is pending or came back empty: the pack's flow field when it shares paths (it crosses seams
/// on the canonical grid), else the passable canonical neighbour nearest the target (exterior_get_step(), ai_flow_passable_dir()). FALSE with no
/// live route, when the two are not on one route deck, within `get_to`, or with no better cell; each step and each refusal is traced.
/datum/ai_brain/proc/seam_step_toward(turf/target_turf, get_to = 1 as num) as num
	var/turf/here = get_turf(holder)
	if(!here || !length(GLOB.exterior_route_levels) || !exterior_frame_pair(here, target_turf))
		return FALSE
	var/apart = exterior_dist(here, target_turf)
	if(get_to > 0 && apart <= get_to)
		return FALSE
	var/turf/next = pack?.shares_paths() ? pack.flow_step(src, target_turf) : null
	if(!next)
		var/best = apart
		for(var/dir in GLOB.alldirs)
			var/turf/T = exterior_get_step(here, dir)
			if(!T || !ai_flow_passable_dir(here, T, dir))
				continue
			var/d = exterior_dist(T, target_turf)
			if(d < best)
				best = d
				next = T
	if(!next)
		trace("seam step: no open canonical neighbour of z[here.z] [here.x],[here.y] nearer [target_turf] (z[target_turf.z]), [apart] cell(s) away")
		failed_steps++
		return FALSE
	holder.set_dir(exterior_get_dir(here, next))
	act_step(next)
	if(get_turf(holder) != here)
		trace("seam step: z[here.z] [here.x],[here.y] -> z[holder.z] [holder.x],[holder.y] toward [target_turf] (z[target_turf.z]), [exterior_dist(holder, target_turf)] cell(s) left")
		failed_steps = 0
		return TRUE
	trace("seam step refused: z[here.z] [here.x],[here.y] -> z[next.z] [next.x],[next.y] toward [target_turf]")
	failed_steps++
	return FALSE

/// the path_goal this refers to (a relation view: null once it is deleted).
/datum/ai_brain/proc/path_goal() as /turf
	return path_goal
