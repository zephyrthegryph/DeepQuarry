// Shared paths (doc/rewrite/ai_packs.md B3): a pack that sends several members at one goal builds one bounded flow field for it instead of each member
// searching for its own path.
//
// A field is a breadth-first distance map out from the goal turf over the turfs a mob can walk (open, not blocked by a dense object or a door), out to
// FLOW_RADIUS tiles. A member reads its next step from it: the neighbour with the smallest distance. The field is keyed by the goal and
// GLOB.ai_navigation_revision (a door opening or closing invalidates it), kept for FLOW_MAX_AGE, and reused while a moving goal stays within
// FLOW_GOAL_TOLERANCE tiles of the goal it was built for. A member the field does not cover (it is beyond the radius, or walled off in the field's
// view) gets null and falls back to the individual A* path. Only packs with more than one live member use fields; a pack of one is exactly the old path
// code.

#define FLOW_RADIUS 14
#define FLOW_MAX_AGE (10 SECONDS)
#define FLOW_GOAL_TOLERANCE 2
#define FLOW_MAX_FIELDS 3
/// What a large pack may hold: one field per member at most (members chasing different goals each need theirs), and never more than this.
#define FLOW_MAX_FIELDS_PACK 16

/// Flow fields built since boot (tests read this).
GLOBAL_VAR_INIT(ai_pack_flow_builds, 0) //: num|null

/datum/ai_pack
	/// Built fields, newest last (the pack owns them).
	var/list/flow_fields = null //: list(/datum/flow_field)
	var/flow_builds = 0 as num

/// One built field: the goal turf it was built for, the navigation revision it was built under, its distance map (turf => steps) and when.
/datum/flow_field
	var/turf/goal
	var/revision = 0 as num
	var/list/dist //: list(/turf = num)
	var/built_at = 0 as num

CAPABILITIES(/datum/flow_field)
	ref_one(nameof(goal), /turf)

/// Can a walker go from `origin` onto `dest`: open, no dense object on it (a window excepted), no door or window edge between them.
/proc/ai_flow_passable(turf/origin, turf/dest) as num
	if(!dest || dest.density)
		return FALSE
	if(TurfBlockedNonWindow(dest))
		return FALSE
	return !LinkBlocked(origin, dest)

/// ai_flow_passable() for a step `dir` from `origin` onto `dest` named on the canonical grid (the two may stand on two levels across a page seam, so
/// get_dir() between them says nothing): the same tests, the border directions and a diagonal's two corners taken from `dir`. Inside one grid it
/// answers as ai_flow_passable() does.
/proc/ai_flow_passable_dir(turf/origin, turf/dest, dir as num) as num
	if(!dest || dest.density)
		return FALSE
	if(TurfBlockedNonWindow(dest))
		return FALSE
	return !ai_flow_link_blocked(origin, dest, dir)

/// LinkBlocked() on the canonical grid: `dest` is one step `dir` from `origin` through the route's mapping. A diagonal is open through either corner
/// cell (exterior_get_step()), as LinkBlocked() walks it; a cardinal step is blocked by a border on either side.
/proc/ai_flow_link_blocked(turf/origin, turf/dest, dir as num) as num
	if(!origin || !dest)
		return TRUE
	var/ns = dir & (NORTH|SOUTH)
	var/ew = dir & (EAST|WEST)
	if(ns && ew)
		var/turf/first = exterior_get_step(origin, ns)
		if(first && !ai_flow_link_blocked(origin, first, ns) && !ai_flow_link_blocked(first, dest, ew))
			return FALSE
		var/turf/second = exterior_get_step(origin, ew)
		if(second && !ai_flow_link_blocked(origin, second, ew) && !ai_flow_link_blocked(second, dest, ns))
			return FALSE
		return TRUE
	return DirBlocked(origin, dir) || DirBlocked(dest, REVERSE_DIR(dir))

/// How many fields this pack keeps: one per member chasing its own goal (a spread pack sends members at different hostiles), but at least FLOW_MAX_FIELDS
/// and at most FLOW_MAX_FIELDS_PACK. A cache smaller than the number of live goals evicts the field the next member asks for, and every step rebuilds one.
/datum/ai_pack/proc/flow_field_capacity() as num
	return clamp(length(members), FLOW_MAX_FIELDS, FLOW_MAX_FIELDS_PACK)

/// The distance map for `goal`: the cached field when one is current, else built now. Null when the goal has no turf.
/datum/ai_pack/proc/flow_field_for(turf/goal) as /list /*returns: list(/turf = num)*/
	if(!goal)
		return null
	for(var/datum/flow_field/field as anything in flow_fields)
		var/turf/built_for = field.goal
		if(built_for && built_for.z == goal.z && get_dist(built_for, goal) <= FLOW_GOAL_TOLERANCE && field.revision == GLOB.ai_navigation_revision && ELAPSED(field, built_at, CLOCK_WORLD) < FLOW_MAX_AGE)
			return field.dist
	var/list/dist = list()
	dist[goal] = 0
	var/list/frontier /*: list(/turf) */ = list(goal)
	var/head = 1
	if(length(GLOB.exterior_route_levels) && exterior_route_on(goal.z))
		// On a live exterior route the field crosses page seams on the canonical grid (flow_walk_seams()); asked once per build, so with no route on
		// the goal's level the walk below is the plain per-level one, unchanged.
		flow_walk_seams(dist, frontier)
	else
		while(head <= length(frontier))
			var/turf/cur = frontier[head++]
			var/steps = dist[cur]
			if(steps >= FLOW_RADIUS)
				continue
			for(var/dir in GLOB.alldirs)
				var/turf/next = get_step(cur, dir)
				if(!next || !isnull(dist[next]) || !ai_flow_passable(cur, next))
					continue
				dist[next] = steps + 1
				frontier += next
	flow_builds++
	GLOB.ai_pack_flow_builds++
	var/datum/flow_field/built = new
	rel_set(built, nameof(built.goal), goal)
	built.revision = num_or_null(GLOB.ai_navigation_revision)
	built.dist = dist
	STAMP(built, built_at, CLOCK_WORLD)
	rel_add(src, nameof(flow_fields), built)
	var/capacity = flow_field_capacity()
	while(length(flow_fields) > capacity)
		rel_remove(src, nameof(flow_fields), flow_fields[1])
	trace("flow field built for [goal] (revision [GLOB.ai_navigation_revision]): [length(dist)] cell(s)")
	return dist

/// The field's breadth-first walk on a live exterior route's canonical grid (doc/rewrite/proposals/continuous_space.md step 4): each cell's
/// neighbours are exterior_get_step()'s (get_step() inside one grid; across a seam the one live turf of the canonical neighbour, nothing while its
/// page is not resident), passable by ai_flow_passable_dir() with the canonical direction. A deck and its pages are one grid; a seam's own cells
/// are never in the field. Fills `dist` and `frontier` as flow_field_for()'s own walk does, out to FLOW_RADIUS.
/datum/ai_pack/proc/flow_walk_seams(list/dist /*: list(/turf = num) */, list/frontier /*: list(/turf) */) as null
	var/head = 1
	var/crossed = 0
	while(head <= length(frontier))
		var/turf/cur = frontier[head++]
		var/steps = dist[cur]
		if(steps >= FLOW_RADIUS)
			continue
		for(var/dir in GLOB.alldirs)
			var/turf/next = exterior_get_step(cur, dir)
			if(!next || !isnull(dist[next]) || !ai_flow_passable_dir(cur, next, dir))
				continue
			dist[next] = steps + 1
			frontier += next
			if(next.z != cur.z)
				crossed++
	trace("flow field for [frontier[1]] walked on the exterior route's canonical grid: [length(dist)] cell(s), [crossed] seam crossing(s)")

/// The turf `B` should step onto next on the way to `goal`, read from the shared field; null when the field does not cover B or has no better turf.
/datum/ai_pack/proc/flow_step(datum/ai_brain/B, turf/goal) as /turf
	var/turf/here = get_turf(B.get_owner())
	if(!here || !goal)
		return null
	// A member and a goal on two levels share a field only across an exterior page seam (one route deck: exterior_frame_pair()).
	var/seams = !!(length(GLOB.exterior_route_levels) && exterior_route_on(goal.z))
	if(here.z != goal.z && !(seams && exterior_frame_pair(here, goal)))
		return null
	var/list/dist = flow_field_for(goal)
	var/here_steps = dist?[here]
	if(isnull(here_steps) || here_steps == 0)
		return null
	var/turf/best = null
	var/best_steps = here_steps
	for(var/dir in GLOB.alldirs)
		var/turf/next = seams ? exterior_get_step(here, dir) : get_step(here, dir)
		var/steps = next ? dist[next] : null
		if(isnull(steps) || steps >= best_steps || !(seams ? ai_flow_passable_dir(here, next, dir) : ai_flow_passable(here, next)))
			continue
		best = next
		best_steps = steps
	if(best && best.z != here.z)
		B.trace("flow step across an exterior seam: z[here.z] [here.x],[here.y] -> z[best.z] [best.x],[best.y] toward [goal] (z[goal.z]), [best_steps] step(s) left")
	return best

/// TRUE when this pack shares paths for its members (more than one is alive).
/datum/ai_pack/proc/shares_paths() as num
	return length(members) > 1
