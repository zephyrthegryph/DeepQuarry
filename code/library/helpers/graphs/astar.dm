// todo: DO NOT FUCKING USE THIS
// it is *EXTREMELY* inefficient, and scales up quadratically in time complexity
// DO NOT USE THIS UNTIL IT IS REWRITTEN
// notably that "bad node trimming" is actually horrifying.

/**
 * A Star pathfinding algorithm
 *
 * This file's AStar should not be used generally; it's the generic graph search algorithm, as opposed
 * to the optimized turf-grid-only search algorithm.
 *
 * Returns a list of tiles forming a path from A to B, taking dense objects as well as walls, and the orientation of
 * windows along the route into account.
 *
 *
 * Use:
 * your_list = AStar(start location, end location, adjacent turf proc, distance proc)
 * For the adjacent turf proc i wrote:
 * /turf/proc/AdjacentTurfs
 * And for the distance one i wrote:
 * /turf/proc/Distance
 *
 * So an example use might be:
 *
 * src.path_list = AStar(src.loc, target.loc, TYPE_PROC_REF(/turf, AdjacentTurfs), TYPE_PROC_REF(/turf, Distance))
 *
 * Note: The path is returned starting at the END node, so i wrote reverselist to reverse it for ease of use.
 *
 * src.path_list = reverselist(src.pathlist)
 *
 * Then to start on the path, all you need to do it:
 * Step_to(src, src.path_list[1])
 * src.path_list -= src.path_list[1] or equivilent to remove that node from the list.
 *
 * Optional extras to add on (in order):
 * MaxNodes: The maximum number of nodes the returned path can be (0 = infinite)
 * Maxnodedepth: The maximum number of nodes to search (default: 30, 0 = infinite)
 * Mintargetdist: Minimum distance to the target before path returns, could be used to get
 * near a target, but not right to it - for an AI mob with a gun, for example.
 * Minnodedist: Minimum number of nodes to return in the path, could be used to give a path a minimum
 * length to avoid portals or something i guess?? Not that they're counted right now but w/e.
 */

// Modified to provide ID argument - supplied to 'adjacent' proc, defaults to null
// Used for checking if route exists through a door which can be opened

// Also added 'exclude' turf to avoid travelling over; defaults to null

// Search nodes are plain lists local to one search (LC-refs: no datum holds a position or a
// parent reference past the search): list(position, parent node, best estimate, estimate,
// nodes traversed).
#define ASTAR_GRAPHA_POS 1
#define ASTAR_GRAPHA_PREV 2
#define ASTAR_GRAPHA_BEST 3
#define ASTAR_GRAPHA_EST 4
#define ASTAR_GRAPHA_DEPTH 5
#define ASTAR_GRAPHA_NEW(pos, prev, known, cost, depth) list(pos, prev, (cost) + (known), (cost) + (known), depth)

/proc/cmp_graph_astar_node(list/a /*: tuple(/turf, nested(/turf|num|null)|null, num, num, num) */, list/b /*: tuple(/turf, nested(/turf|num|null)|null, num, num, num) */) as num
	return a[ASTAR_GRAPHA_EST] - b[ASTAR_GRAPHA_EST]

/proc/graph_astar(start /*: /turf */, end /*: /turf */, adjacent as text, dist as text, max_nodes as num, max_node_depth = 30 as num, min_target_dist = 0 as num, min_node_dist, id, datum/exclude) /*returns: num|list(/turf)*/
	PROC_SLOT(adjacent)
	PROC_SLOT(dist)
	PROC_SLOT(min_node_dist)
	// adjacent, dist and min_node_dist are turf procs named at every call (proc-ref slots: the proc_slots lint), so no guard.
	var/datum/priority_queue/open = new /datum/priority_queue(/proc/cmp_graph_astar_node)
	var/list/closed = list()
	var/list/path
	var/list/path_node_by_position = list()
	start = get_turf(start)
	if(!start)
		return 0

	open.enqueue(ASTAR_GRAPHA_NEW(start, null, 0, PLANNED_CALL(start, dist)(end), 0))

	while(!open.is_empty() && !path)
		var/list/current = open.dequeue()
		closed.Add(current[ASTAR_GRAPHA_POS])

		if(current[ASTAR_GRAPHA_POS] == end || PLANNED_CALL(current[ASTAR_GRAPHA_POS], dist)(end) <= min_target_dist)
			path = new /list(current[ASTAR_GRAPHA_DEPTH] + 1)
			path[path.len] = current[ASTAR_GRAPHA_POS]
			var/index = path.len - 1

			while(current[ASTAR_GRAPHA_PREV])
				current = current[ASTAR_GRAPHA_PREV]
				path[index--] = current[ASTAR_GRAPHA_POS]
			break

		if(min_node_dist && max_node_depth)
			if(PLANNED_CALL(current[ASTAR_GRAPHA_POS], min_node_dist)(end) + current[ASTAR_GRAPHA_DEPTH] >= max_node_depth)
				continue

		if(max_node_depth)
			if(current[ASTAR_GRAPHA_DEPTH] >= max_node_depth)
				continue

		for(var/datum/datum in PLANNED_CALL(current[ASTAR_GRAPHA_POS], adjacent)(id))
			if(datum == exclude)
				continue

			var/best_estimated_cost = current[ASTAR_GRAPHA_EST] + PLANNED_CALL(current[ASTAR_GRAPHA_POS], dist)(datum)

			//handle removal of sub-par positions
			if(datum in path_node_by_position)
				var/list/target = path_node_by_position[datum]
				if(target[ASTAR_GRAPHA_BEST])
					if(best_estimated_cost + PLANNED_CALL(datum, dist)(end) < target[ASTAR_GRAPHA_BEST])
						open.remove_entry(target)
					else
						continue

			var/list/next_node = ASTAR_GRAPHA_NEW(datum, current, best_estimated_cost, PLANNED_CALL(datum, dist)(end), current[ASTAR_GRAPHA_DEPTH] + 1)
			path_node_by_position[datum] = next_node
			open.enqueue(next_node)

			if(max_nodes && length(open.array) > max_nodes)
				open.remove_index(length(open.array))

	return path

#undef ASTAR_GRAPHA_POS
#undef ASTAR_GRAPHA_PREV
#undef ASTAR_GRAPHA_BEST
#undef ASTAR_GRAPHA_EST
#undef ASTAR_GRAPHA_DEPTH
#undef ASTAR_GRAPHA_NEW
