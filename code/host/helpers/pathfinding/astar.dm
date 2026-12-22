//* This file is explicitly licensed under the MIT license. *//
//* Copyright (c) 2023 Citadel Station developers.          *//

/// visualization; obviously slow as hell
// #define ASTAR_DEBUGGING

#ifdef ASTAR_DEBUGGING

#warn ASTAR pathfinding visualizations enabled
/// visualization delay
GLOBAL_VAR_INIT(astar_visualization_delay, 0.05 SECONDS)
/// how long to persist the visuals
GLOBAL_VAR_INIT(astar_visualization_persist, 3 SECONDS)
#define ASTAR_VISUAL_COLOR_CLOSED "#ff4444"
#define ASTAR_VISUAL_COLOR_OUT_OF_BOUNDS "#555555"
#define ASTAR_VISUAL_COLOR_OPEN "#4444ff"
#define ASTAR_VISUAL_COLOR_CURRENT "#ffff00"
#define ASTAR_VISUAL_COLOR_FOUND "#00ff00"

#define ASTAR_TRACE_COLOR_REDIRECTED "#7777ff"

/proc/astar_wipe_colors_after(list/turf/turfs, time)
	after(null, time, GLOBAL_PROC_REF(astar_wipe_colors_now), with = list(turfs))

/proc/astar_wipe_colors_now(list/turf/turfs)
	for(var/turf/T in turfs)
		T.set_color(null)
		T.maptext = null

/proc/get_astar_scan_overlay(dir, forwards, color)
	var/image/I = new
	I.icon = icon('icons/screen/debug/pathfinding.dmi', "jps_scan", dir)
	I.appearance_flags = KEEP_APART | RESET_ALPHA | RESET_COLOR | RESET_TRANSFORM
	I.plane = OBJ_PLANE
	I.color = color
	if(dir & NORTH)
		I.pixel_y = forwards? 16 : -16
	else if(dir & SOUTH)
		I.pixel_y = forwards? -16 : 16
	if(dir & EAST)
		I.pixel_x = forwards? 16 : -16
	else if(dir & WEST)
		I.pixel_x = forwards? -16 : 16
	return I

#endif

/// this is almost a megabyte
#define ASTAR_SANE_NODE_LIMIT 15000

// Search nodes are plain lists local to one search (LC-refs: nothing keeps a turf or a
// parent node past the search): list(pos, prev, score, weight, depth, cost).
#define ASTAR_NODE_POS 1
#define ASTAR_NODE_PREV 2
#define ASTAR_NODE_SCORE 3
#define ASTAR_NODE_WEIGHT 4
#define ASTAR_NODE_DEPTH 5
#define ASTAR_NODE_COST 6
#define ASTAR_NODE_NEW(pos, prev, score, weight, depth, cost) list(pos, prev, score, weight, depth, cost)

/proc/cmp_astar_node(list/A /*: tuple(/turf, nested(/turf|num|null)|null, num, num, num, num) */, list/B /*: tuple(/turf, nested(/turf|num|null)|null, num, num, num, num) */) as num
	return A[ASTAR_NODE_SCORE] - B[ASTAR_NODE_SCORE]

#define ASTAR_HEURISTIC_CALL(TURF) default_pathfinding_heuristic(TURF, goal)
#define ASTAR_ADJACENCY_CALL(A, B) default_pathfinding_adjacency(A, B, actor, src)
#define ASTAR_HEURISTIC_WEIGHT 1.2
#ifdef ASTAR_DEBUGGING
	#define ASTAR_HELL_DEFINE(TURF, DIR) \
		if(!isnull(TURF)) { \
			if(ASTAR_ADJACENCY_CALL(current, considering)) { \
				considering_cost = top[ASTAR_NODE_COST] + considering.path_weight; \
				considering_score = ASTAR_HEURISTIC_CALL(considering) * ASTAR_HEURISTIC_WEIGHT + considering_cost; \
				considering_node = node_by_turf[considering]; \
				if(isnull(considering_node)) { \
					considering_node = ASTAR_NODE_NEW(considering, top, considering_score, considering_cost, top[ASTAR_NODE_DEPTH] + 1, considering_cost); \
					open.enqueue(considering_node); \
					node_by_turf[considering] = considering_node; \
					turfs_got_colored[considering] = TRUE; \
					after(considering, debug_t, TYPE_PROC_REF(/atom, set_base_color), with = list(ASTAR_VISUAL_COLOR_OPEN)); \
					considering.maptext = MAPTEXT("[top[ASTAR_NODE_DEPTH] + 1], [considering_cost], [considering_score]"); \
					look_flash(considering, get_astar_scan_overlay(DIR), GLOB.astar_visualization_persist); \
				} \
				else { \
					if(considering_node[ASTAR_NODE_COST] > considering_cost) { \
						considering_node[ASTAR_NODE_COST] = considering_cost; \
						considering_node[ASTAR_NODE_DEPTH] = top[ASTAR_NODE_DEPTH] + 1; \
						considering.maptext = MAPTEXT("X [top[ASTAR_NODE_DEPTH] + 1], [considering_cost], [considering_score]"); \
						look_flash(considering, get_astar_scan_overlay(DIR, TRUE, ASTAR_TRACE_COLOR_REDIRECTED), GLOB.astar_visualization_persist); \
						considering_node[ASTAR_NODE_PREV] = top; \
					} \
				} \
			} \
		}
#else
	#define ASTAR_HELL_DEFINE(TURF, DIR) \
		if(!isnull(TURF)) { \
			if(ASTAR_ADJACENCY_CALL(current, considering)) { \
				considering_cost = top[ASTAR_NODE_COST] + considering.path_weight; \
				considering_score = ASTAR_HEURISTIC_CALL(considering) * ASTAR_HEURISTIC_WEIGHT + considering_cost; \
				considering_node = node_by_turf[considering]; \
				if(isnull(considering_node)) { \
					considering_node = ASTAR_NODE_NEW(considering, top, considering_score, considering_cost, top[ASTAR_NODE_DEPTH] + 1, considering_cost); \
					open.enqueue(considering_node); \
					node_by_turf[considering] = considering_node; \
				} \
				else { \
					if(considering_node[ASTAR_NODE_COST] > considering_cost) { \
						considering_node[ASTAR_NODE_COST] = considering_cost; \
						considering_node[ASTAR_NODE_DEPTH] = top[ASTAR_NODE_DEPTH] + 1; \
						considering_node[ASTAR_NODE_PREV] = top; \
					} \
				} \
			} \
		}
#endif

/**
 * AStar
 * * Non uniform grids
 * * Slower than JPS
 * * Inherently cardinals-only
 * * Node limit is manhattan, so 128 is a lot less than BYOND's get_dist(128).
 */
/datum/pathfinding/astar
#ifdef ASTAR_DEBUGGING
	/// Replay time (deciseconds) of the search visualisation: each step lands this long after the search started.
	var/debug_t = 0
#endif

/datum/pathfinding/astar/search()
	var/turf/start = search_start()
	// On a level of a live exterior route the search runs on the route's canonical grid (search_seams()); everywhere else, and always while no
	// route is live, the search below is unchanged.
	if(length(GLOB.exterior_route_levels) && start && exterior_route_on(start.z))
		return search_seams()
	ASSERT(isturf(start) && isturf(search_goal()) && start.z == search_goal().z)
	if(start == search_goal())
		return list()
	// too far away
	if(get_manhattan_dist(start, search_goal()) > max_path_length)
		return null
	#ifdef ASTAR_DEBUGGING
	var/list/turf/turfs_got_colored = list()
	#endif
	// cache for sanic speed
	var/max_depth = src.max_path_length
	var/turf/goal = search_goal()
	var/target_distance = src.target_distance
	var/atom/movable/actor = search_actor()
	// add operating vars
	var/turf/current
	var/turf/considering
	var/considering_score
	var/considering_cost
	var/list/considering_node
	var/list/node_by_turf = list()
	// make queue
	var/datum/priority_queue/open = new /datum/priority_queue(/proc/cmp_astar_node)
	// add initial node
	var/list/initial_node /*: list(/turf|null|num) */ = ASTAR_NODE_NEW(start, null, ASTAR_HEURISTIC_CALL(start), 0, 0, 0)
	open.enqueue(initial_node)
	node_by_turf[start] = initial_node

	#ifdef ASTAR_DEBUGGING
	turfs_got_colored[start] = TRUE
	after(start, debug_t, TYPE_PROC_REF(/atom, set_base_color), with = list(ASTAR_VISUAL_COLOR_OPEN))
	#endif

	while(length(open.array))
		// get best node
		var/list/top = open.dequeue()
		current = top[ASTAR_NODE_POS]
		#ifdef ASTAR_DEBUGGING
		after(top[ASTAR_NODE_POS], debug_t, TYPE_PROC_REF(/atom, set_base_color), with = list(ASTAR_VISUAL_COLOR_CURRENT))
		turfs_got_colored[top[ASTAR_NODE_POS]] = TRUE
		debug_t += GLOB.astar_visualization_delay // the replay moves on a step (after(), no sleep)
		#else
		CHECK_TICK
		#endif

		// get distance and check completion
		if(get_dist(current, goal) <= target_distance && (target_distance != 1 || !require_adjacency_when_going_adjacent || current.TurfAdjacency(goal)))
			// found; build path end to start of nodes
			var/list/path_built = list()
			while(top)
				path_built += top[ASTAR_NODE_POS]
				#ifdef ASTAR_DEBUGGING
				after(top[ASTAR_NODE_POS], debug_t, TYPE_PROC_REF(/atom, set_base_color), with = list(ASTAR_VISUAL_COLOR_FOUND))
				turfs_got_colored[top] = TRUE
				#endif
				top = top[ASTAR_NODE_PREV]
			// reverse
			var/head = 1
			var/tail = length(path_built)
			while(head < tail)
				path_built.Swap(head++, tail--)
			#ifdef ASTAR_DEBUGGING
			astar_wipe_colors_after(turfs_got_colored, GLOB.astar_visualization_persist + debug_t)
			#endif
			return path_built

		// too deep, abort
		if(top[ASTAR_NODE_DEPTH] + get_dist(current, goal) > max_depth)
			#ifdef ASTAR_DEBUGGING
			after(top[ASTAR_NODE_POS], debug_t, TYPE_PROC_REF(/atom, set_base_color), with = list(ASTAR_VISUAL_COLOR_OUT_OF_BOUNDS))
			turfs_got_colored[top[ASTAR_NODE_POS]] = TRUE
			#endif
			continue

		considering = get_step(current, NORTH)
		ASTAR_HELL_DEFINE(considering, NORTH)
		considering = get_step(current, SOUTH)
		ASTAR_HELL_DEFINE(considering, SOUTH)
		considering = get_step(current, EAST)
		ASTAR_HELL_DEFINE(considering, EAST)
		considering = get_step(current, WEST)
		ASTAR_HELL_DEFINE(considering, WEST)

		#ifdef ASTAR_DEBUGGING
		after(top[ASTAR_NODE_POS], debug_t, TYPE_PROC_REF(/atom, set_base_color), with = list(ASTAR_VISUAL_COLOR_CLOSED))
		turfs_got_colored[top[ASTAR_NODE_POS]] = TRUE
		#endif

		if(length(open.array) > ASTAR_SANE_NODE_LIMIT)
			#ifdef ASTAR_DEBUGGING
			astar_wipe_colors_after(turfs_got_colored, GLOB.astar_visualization_persist + debug_t)
			#endif
			var/list/fields = list()
			for(var/name in vars)
				fields[name] = get_var_by_name(name)
			CRASH("A* hit node limit - something went horribly wrong! args: [json_encode(args)]; vars: [json_encode(fields)]")

	#ifdef ASTAR_DEBUGGING
	astar_wipe_colors_after(turfs_got_colored, GLOB.astar_visualization_persist + debug_t)
	#endif

/**
 * The A* on a live exterior route's canonical grid (doc/rewrite/proposals/continuous_space.md step 4): the same search, order and weights as
 * search(), with the neighbour of a cell its canonical step (exterior_get_step(): across a page seam, the cell on the other level), the estimate
 * and the reach the canonical distance (exterior_dist()) and a step across a seam judged by exterior_pathfinding_adjacency(). Inside one grid
 * every one of those is the builtin's answer, so a path that never comes near a seam is search()'s path. The start and the goal are on one route
 * deck (the path system refuses any other pair of levels).
 */
/datum/pathfinding/astar/proc/search_seams() as /list /*returns: list(/turf)*/
	var/turf/start = search_start()
	var/turf/goal = search_goal()
	if(!isturf(start) || !isturf(goal))
		return null
	if(start.z != goal.z && !exterior_frame_pair(start, goal))
		return null
	if(start == goal)
		return list()
	var/list/delta /*: list(num) */ = start.z == goal.z ? null : exterior_frame_delta(start, goal)
	if((delta ? abs(delta[1]) + abs(delta[2]) : get_manhattan_dist(start, goal)) > max_path_length)
		return null
	var/max_depth = src.max_path_length
	var/target_distance = src.target_distance
	var/atom/movable/actor = search_actor()
	var/list/node_by_turf = list()
	var/datum/priority_queue/open = new /datum/priority_queue(/proc/cmp_astar_node)
	var/list/initial_node /*: list(/turf|null|num) */ = ASTAR_NODE_NEW(start, null, exterior_dist(start, goal), 0, 0, 0)
	open.enqueue(initial_node)
	node_by_turf[start] = initial_node
	var/crossings = 0
	while(length(open.array))
		var/list/top = open.dequeue()
		var/turf/current = top[ASTAR_NODE_POS]
		CHECK_TICK
		var/apart = exterior_dist(current, goal)
		if(apart <= target_distance && (target_distance != 1 || !require_adjacency_when_going_adjacent || (current.z == goal.z ? current.TurfAdjacency(goal) : current.Adjacent(goal))))
			var/list/path_built = list()
			while(top)
				path_built += top[ASTAR_NODE_POS]
				top = top[ASTAR_NODE_PREV]
			var/head = 1
			var/tail = length(path_built)
			while(head < tail)
				path_built.Swap(head++, tail--)
			if(start.z != goal.z || crossings)
				log_mapping("exterior A*: z[start.z] [start.x],[start.y] -> z[goal.z] [goal.x],[goal.y]: [length(path_built)] step(s), [length(node_by_turf)] node(s), [crossings] seam crossing(s) considered")
			return path_built
		if(top[ASTAR_NODE_DEPTH] + apart > max_depth)
			continue
		for(var/dir in GLOB.cardinal)
			var/turf/considering = exterior_get_step(current, dir)
			if(isnull(considering))
				continue
			if(considering.z != current.z)
				crossings++
			if(!exterior_pathfinding_adjacency(current, considering, dir, actor, src))
				continue
			var/considering_cost = top[ASTAR_NODE_COST] + considering.path_weight
			var/considering_score = exterior_dist(considering, goal) * ASTAR_HEURISTIC_WEIGHT + considering_cost
			var/list/considering_node = node_by_turf[considering]
			if(isnull(considering_node))
				considering_node = ASTAR_NODE_NEW(considering, top, considering_score, considering_cost, top[ASTAR_NODE_DEPTH] + 1, considering_cost)
				open.enqueue(considering_node)
				node_by_turf[considering] = considering_node
			else if(considering_node[ASTAR_NODE_COST] > considering_cost)
				considering_node[ASTAR_NODE_COST] = considering_cost
				considering_node[ASTAR_NODE_DEPTH] = top[ASTAR_NODE_DEPTH] + 1
				considering_node[ASTAR_NODE_PREV] = top
		if(length(open.array) > ASTAR_SANE_NODE_LIMIT)
			CRASH("exterior A* hit node limit: z[start.z] [start.x],[start.y] -> z[goal.z] [goal.x],[goal.y]")
	return null

/// default_pathfinding_adjacency() for one cardinal canonical step `dir` from A to B: the builtin's check when both are on one level; across a
/// page seam the same density, danger, exit and entry checks with the canonical direction (get_dir() has none between two levels).
/proc/exterior_pathfinding_adjacency(turf/A, turf/B, dir as num, atom/movable/actor, datum/pathfinding/search) as num
	if(A.z == B.z)
		return default_pathfinding_adjacency(A, B, actor, search)
	if(B.density)
		return FALSE
	if((B.turf_path_danger & search.turf_path_danger_ignore) != B.turf_path_danger)
		return FALSE
	var/rdir = turn(dir, 180)
	for(var/atom/movable/AM as anything in contents_of(A))
		if(!AM.can_pathfinding_exit(actor, dir, search))
			return FALSE
	for(var/atom/movable/AM as anything in B)
		if(!AM.can_pathfinding_enter(actor, rdir, search))
			return FALSE
	return TRUE

#undef ASTAR_HELL_DEFINE
#undef ASTAR_HEURISTIC_CALL
#undef ASTAR_ADJACENCY_CALL

#undef ASTAR_SANE_NODE_LIMIT
#undef ASTAR_HEURISTIC_WEIGHT

#ifdef ASTAR_DEBUGGING
	#undef ASTAR_DEBUGGING

	#undef ASTAR_VISUAL_COLOR_CLOSED
	#undef ASTAR_VISUAL_COLOR_OPEN
	#undef ASTAR_VISUAL_COLOR_CURRENT
	#undef ASTAR_VISUAL_COLOR_FOUND
#endif

#undef ASTAR_NODE_POS
#undef ASTAR_NODE_PREV
#undef ASTAR_NODE_SCORE
#undef ASTAR_NODE_WEIGHT
#undef ASTAR_NODE_DEPTH
#undef ASTAR_NODE_COST
#undef ASTAR_NODE_NEW
