// Continuous exterior space: one playable route (doc/rewrite/proposals/continuous_space.md, steps 2 and 3). Opt-in: nothing here runs unless
// a route is started (CONTINUOUS_EXTERIOR at boot, or SSmapping.start_exterior_route() by an admin or a test); with no route the old edge
// handling (/turf/space/Entered(), touch_map_edge(), overmap_spacetravel()) is untouched and GLOB.exterior_route_levels stays empty.
//
// The model. A route extends a frame's decks (Southern Cross decks 1 to 3) past their map edges. Its cells have canonical coordinates in the
// frame: a deck turf's canonical cell is its own x, y and its deck (1 at the bottom of the route's stack). Each deck owns the canonical cells
// 2..maxx-1 by 2..maxy-1 of its level; its perimeter row (x 1, x maxx, ...) is a seam, not a place. Every other canonical cell belongs to an
// exterior page of its deck: a square of page_size cells, page (px, py) covering canonical x origin + px * page_size ... + page_size - 1
// (Euclidean: negative pages work the same). A page is not a level: it is one slot of a backing level that the mapping system's allocator leases
// (mapping_backing.dm), page_size + 2 tiles wide, the outer ring of which is again a seam. A canonical cell maps to at most one live turf: its
// deck's or its resident page's, never a ring. Up and down from a page cell is the canonical cell of the deck above or below (vertical_cell():
// SSmapping.edge_target() answers it, exterior_vertical_step() requests a page that is not resident for a mover; GetAbove()/GetBelow() read only
// the deck links, so from a page they are null); past the route's top or bottom deck is sealed.
//
// Movement (step 3: every movement kind goes through the one seam resolution). Move() asks exterior_step_target() before anything else: a step
// whose next cell is a seam, or a move that names a canonical neighbour on another level outright (a pullee following its puller, a seat's
// occupant following the seat, a throw or a projectile stepping onto a resolved cell), lands on the owner's turf as one ordinary step (one
// Exit/Enter, one Exited/Entered pair, the usual Moved(), its drift, its pull and its buckled occupants) and never on a seam; the storage z
// change runs onTransitZ() for the registries keyed by storage z, and no edge (touch_map_edge(), overmap transit, lost-in-space disposal) runs.
// Code that picks a step itself asks the mapping too: exterior_next_cell() / exterior_get_step() instead of get_step(), exterior_get_dir()
// instead of get_dir(), exterior_frame_delta() / exterior_frame_dist() instead of raw coordinate differences, exterior_angle() instead of
// Get_Angle(), and a trajectory carried in a level's raw pixels is translated by exterior_frame_shift() when its body crosses. Each crossing is
// logged with its kind (EXTERIOR_KIND_*) and counted per kind on the route.
//
// A step into a page that is not resident requests it: an empty vacuum page is leased at once; a page that loads content (the platform) or a
// lease past the budget refuses the step, which is kept (mover, origin, direction, time) and resumed when the page is resident, never treated as
// vacuum and never duplicated (a throw holds its flight instead). A ghost never leases: past a page that is not resident it stops. Anything placed
// on a seam without a step (forceMove) is caught by /turf/space/Entered() and moved to the owner turf (counted: a mover that does this is a bug).
//
// Residency. A page is kept while it has a reason (EXTERIOR_REASON_*): a player, a disconnected body, another occupant, machinery, construction,
// property, motion, a scheduled callback, a pending step, an explicit lease, or a player within nearby_margin cells of it (the interest set: the
// page is leased ahead and kept, so turning around reloads nothing). A page with no reason for idle_grace is released (hysteresis); release goes
// through the allocator's checks (a protected mob blocks it) and clears the slot's views and handles. Step 5 (mapping_streaming.dm): only pins
// (a player, a body, motion, a kept move, a lease, interest, a near callback) keep a page; what it holds is saved when it leaves and restored when
// it comes back, within resident_budget pages, least recently needed first.
//
// Presentation. A client clicking a cell of a page is checked against the page it names (exterior_click_refusal()): a click on backing storage
// no page holds, on a page leased after (or within EXTERIOR_CLICK_SETTLE before) the click arrived, or from another space, is refused, so a stale
// reference never acts on the next occupant of a recycled slot. What a client sees past a seam is the runtime's (continuous_space.md step 3):
// exterior_view_cells() lists the cells of a window whose live turf is not the backing neighbour, and GLOB.exterior_page_frames carries every
// resident page's frame for the map feed.
//
// Fields across a seam (continuous_space.md step 4). Gas, heat, power and pipes see a seam as the face it stands for: every pair of live cells
// that are canonical neighbours across a seam is published to verdigris as one field connection of the route (publish_seams(): the dock
// transaction a ship's berth uses, vg_set_seam_links()), so a room straddling a seam is one room, the backing neighbours the seam displaced (a
// ring, a deck's perimeter) are sealed from it, and a cell with no live neighbour past the seam keeps its own backing neighbour, vacuum.
// Sight and hearing (exterior_view(): dview(), hear(), so visible_message(), audible_message(), say and emotes; can_see()) and starlight
// (exterior_turfs_around()) read the canonical cells past a seam the same way.
//
// Not done here: light sources across a seam (a light's reach is walked per level in the Rust sight layer), gas between the pages of two decks
// (vertical seams are not published), page contents across a round (saves live as long as the route: mapping_streaming.dm).

/// Per z-level: the handle of the live exterior route that level belongs to (one of its decks or one of its backing levels), 0 or null for
/// none. Written only by the route (register_level()); empty while no route is live, so Move() pays one length() check.
GLOBAL_LIST_EMPTY(exterior_route_levels) //: list(num|null)

/// Every resident page's frame, for the map feed (the runtime's view across a seam, runtime/crates/bworld/src/mapnet/seam.rs): EXTERIOR_FRAME_STRIDE
/// numbers per page, in lease order: backing z, the slot's ring corner x, y, its span, the canonical x, y of the page's first cell in its own frame, its
/// deck, the slot's incarnation, the deck's level, and the frame's base page x and y as wide limbs (frame_row()). Edited in place (the runtime reads this one list) on every lease and release (publish_frames()); empty with no route.
GLOBAL_LIST_EMPTY(exterior_page_frames) //: list(num)

// Counters, always on (logged with each decision).
GLOBAL_VAR_INIT(exterior_crossings, 0) //: num
GLOBAL_VAR_INIT(exterior_refusals, 0) //: num
GLOBAL_VAR_INIT(exterior_resumptions, 0) //: num
GLOBAL_VAR_INIT(exterior_seam_catches, 0) //: num
GLOBAL_VAR_INIT(exterior_prefetches, 0) //: num
GLOBAL_VAR_INIT(exterior_click_refusals, 0) //: num
/// Steps off a deck refused by an authored restraint (exterior_route.departure_refusal(): the nuclear objective).
GLOBAL_VAR_INIT(exterior_departure_refusals, 0) //: num
/// Overmap jumps a deck's edge offered a piloted fighter where space used to end (departure_offers()).
GLOBAL_VAR_INIT(exterior_departure_offers, 0) //: num
/// Levels placed in a route's space (place_level(): the carrier, expedition sites) and placements refused.
GLOBAL_VAR_INIT(exterior_placements, 0) //: num
GLOBAL_VAR_INIT(exterior_place_refusals, 0) //: num
/// View lists rebuilt across a seam (exterior_view()), and how many of them were logged (the first EXTERIOR_VIEW_TRACE_LIMIT a round: one comes per
/// message heard beside a seam).
GLOBAL_VAR_INIT(exterior_view_crossings, 0) //: num
GLOBAL_VAR_INIT(exterior_view_traces, 0) //: num

/// The live route `z` belongs to, or null.
/proc/exterior_route_on(z as num) as /datum/exterior_route
	var/list/levels /*: list(num|null) */ = GLOB.exterior_route_levels
	if(z < 1 || z > length(levels))
		return null
	var/h = levels[z]
	if(!h)
		return null
	var/datum/exterior_route/R = handle_get(h)
	return istype(R) ? R : null

/// Move()'s seam: null when the step from `from` to `to` is no business of a route; a list(turf, direction) when it is resolved through the
/// spatial mapping (the real cell, and the canonical direction of the step); EXTERIOR_STEP_REFUSED when its page is not resident yet (requested,
/// and the step is kept to resume).
/proc/exterior_step_target(atom/movable/mover, turf/from, turf/to, direct as num) /*returns: list(/turf|num)|text|null*/
	var/datum/exterior_route/R = exterior_route_on(to.z)
	if(!R)
		R = exterior_route_on(from.z)
		if(!R)
			return null
	return R.step_target(mover, from, to, direct)

/// The kind of a crossing (EXTERIOR_KIND_*), for its log line and the route's per-kind count.
/proc/exterior_mover_kind(atom/movable/AM) as text
	if(isobserver(AM))
		return EXTERIOR_KIND_GHOST
	if(istype(AM, /obj/item/projectile))
		return EXTERIOR_KIND_PROJECTILE
	if(AM.throwing)
		return EXTERIOR_KIND_THROW
	if(ismob(AM))
		var/mob/M = AM
		if(M.buckled_to())
			return EXTERIOR_KIND_SEATED
	if(AM.has_buckled_mobs())
		return EXTERIOR_KIND_SEAT
	if(AM.pulled_by_mob())
		return EXTERIOR_KIND_PULLED
	return EXTERIOR_KIND_STEP

/// Both turfs on one route and one deck of it: list(route, canonical of A, canonical of B); else null.
/proc/exterior_frame_pair(atom/A, atom/B) as /list /*returns: list(/datum/exterior_route|list(num))*/
	if(!length(GLOB.exterior_route_levels))
		return null
	var/turf/TA = get_turf(A)
	var/turf/TB = get_turf(B)
	if(!TA || !TB)
		return null
	var/datum/exterior_route/R = exterior_route_on(TA.z)
	if(!R || R != exterior_route_on(TB.z))
		return null
	var/list/ca /*: list(num) */ = R.canonical_of(TA)
	var/list/cb /*: list(num) */ = R.canonical_of(TB)
	if(!ca || !cb || ca[3] != cb[3])
		return null
	return list(R, ca, cb)

/// B's position from A in tiles through the route's mapping (list(dx, dy)), or null when they are not on one deck of one route (then raw
/// coordinates, and get_dir()/get_dist(), are the answer as they always were). Exact whenever the true distance is at most 2^24; past it each
/// axis saturates at +-2^24 and a third entry, TRUE, says so (exterior_route.cell_delta()).
/proc/exterior_frame_delta(atom/A, atom/B) as /list /*returns: list(num)*/
	var/list/pair /*: list(/datum/exterior_route|list(num)) */ = exterior_frame_pair(A, B)
	if(!pair)
		return null
	var/datum/exterior_route/R = pair[1]
	var/list/ca /*: list(num) */ = pair[2]
	var/list/cb /*: list(num) */ = pair[3]
	var/list/d /*: list(num) */ = R.cell_delta(ca, cb)
	return d[3] ? d : list(d[1], d[2])

/// get_dist() through the route's mapping, or null when A and B are not on one deck of one route.
/proc/exterior_frame_dist(atom/A, atom/B) as num|null
	var/list/d /*: list(num) */ = exterior_frame_delta(A, B)
	if(!d)
		return null
	return max(abs(d[1]), abs(d[2]))

/// The direction of a tile delta, as get_dir() names it (a diagonal whenever both are non-zero).
/proc/exterior_dir_of(dx as num, dy as num) as num
	. = 0
	if(dx > 0)
		. |= EAST
	else if(dx < 0)
		. |= WEST
	if(dy > 0)
		. |= NORTH
	else if(dy < 0)
		. |= SOUTH

/// get_dir() that reads a route's canonical cells: the same answer inside one grid, the canonical direction across a seam.
/proc/exterior_get_dir(atom/A, atom/B) as num
	if(!length(GLOB.exterior_route_levels))
		return get_dir(A, B)
	var/list/d /*: list(num) */ = exterior_frame_delta(A, B)
	if(!d)
		return get_dir(A, B)
	return exterior_dir_of(d[1], d[2])

/// The turf one step `dir` from A through the spatial mapping: get_step() inside one grid and off a route; across a seam the cell's one live
/// turf. EXTERIOR_STEP_REFUSED when that cell's page is not resident (`request`: it was requested, a vacuum page is leased at once; a ghost
/// asks without `request`, and never leases one). `mover` names who asks, for the log.
/proc/exterior_next_cell(atom/A, dir as num, atom/movable/mover = null, request = TRUE as num) /*returns: /turf|text|null*/
	if(!length(GLOB.exterior_route_levels) || !dir)
		return get_step(A, dir)
	var/turf/T = get_turf(A)
	if(!T)
		return get_step(A, dir)
	var/datum/exterior_route/R = exterior_route_on(T.z)
	if(!R)
		return get_step(A, dir)
	var/atom/movable/asker = mover
	if(!asker && istype(A, /atom/movable))
		asker = A
	return R.next_cell(T, dir, asker, request)

/// exterior_next_cell() for a query: an unresolved cell is null (unknown, never clear).
/proc/exterior_get_step(atom/A, dir as num) as /turf
	var/next = exterior_next_cell(A, dir, null, FALSE)
	return isturf(next) ? next : null

/// Where `mover` lands going UP or DOWN: GetAbove()/GetBelow() (SSmapping.vertical_turf()), except that on a page of the live route it is the
/// canonical cell of the deck above or below (exterior_route.vertical_cell()), and a page of the
/// deck above or below that is not resident is requested for it (a vacuum page is leased at once; a ghost leases nothing), as a step across a seam
/// requests its page. Null when nothing is there, or while the page is loading (logged). With no route it is exactly GetAbove()/GetBelow(). The
/// movement side of up and down (zMove(), fall()); GetAbove()/GetBelow() stay queries.
/proc/exterior_vertical_step(atom/movable/mover, dir as num) as /turf
	var/turf/T = get_turf(mover)
	if(!T)
		return null
	var/datum/exterior_route/R = length(GLOB.exterior_route_levels) ? exterior_route_on(T.z) : null
	if(!R || R.fixed_level(T.z) || !R.places(T))
		return dir == UP ? GetAbove(T) : GetBelow(T)
	var/through = R.vertical_cell(T, dir, mover, !isobserver(mover))
	if(through == EXTERIOR_STEP_REFUSED)
		log_mapping("exterior: [global.log_info_line(mover)] waits to go [dir2text(dir)] from z[T.z] [T.x],[T.y]: the page there is not resident yet")
		return null
	return isturf(through) ? through : null

/// The live route when T is a cell of one of its pages (a page is not a deck: its backing level has no deck links), else null.
/proc/exterior_page_route(turf/T) as /datum/exterior_route
	if(!T || !length(GLOB.exterior_route_levels))
		return null
	var/datum/exterior_route/R = exterior_route_on(T.z)
	if(!R || R.fixed_level(T.z) || !R.places(T))
		return null
	return R

/// What is below T for open space to show (and what the air's vertical link meets): GetBelow(), except that on a page of the live route it is the
/// canonical cell of the deck below (exterior_route.vertical_cell()), null while that page is not resident (exterior_below_waits()). A query: it
/// requests nothing, and GetAbove()/GetBelow() keep reading only the deck links.
/proc/exterior_below(turf/T) as /turf
	var/datum/exterior_route/R = exterior_page_route(T)
	if(!R)
		return GetBelow(T)
	var/through = R.vertical_cell(T, DOWN)
	return isturf(through) ? through : null

/// TRUE when T is a page cell whose page below is not resident: what is below is unknown (not nothing), so open space there waits for it
/// (exterior_route.refresh_vertical() shows it when the page arrives) instead of falling back to a floor.
/proc/exterior_below_waits(turf/T) as num
	var/datum/exterior_route/R = exterior_page_route(T)
	return R ? (R.vertical_cell(T, DOWN) == EXTERIOR_STEP_REFUSED) : FALSE

/// How far the raw coordinates of `to`'s frame are from those of `from`'s frame (list(dx, dy, z of `to`)): what a trajectory or a cached
/// coordinate carried in `from`'s level must be translated by after its body crossed onto `to`. Null when no route holds both on one deck;
/// list(0, 0, z) inside one grid.
/proc/exterior_frame_shift(turf/from, turf/to) as /list /*returns: list(num)*/
	var/list/pair /*: list(/datum/exterior_route|list(num)) */ = exterior_frame_pair(from, to)
	if(!pair)
		return null
	var/datum/exterior_route/R = pair[1]
	var/list/ca /*: list(num) */ = pair[2]
	var/list/cb /*: list(num) */ = pair[3]
	var/list/d /*: list(num) */ = R.cell_delta(ca, cb)
	return list((to.x - from.x) - d[1], (to.y - from.y) - d[2], to.z)

/// Get_Angle() through the route's mapping: the same formula on the canonical delta, so an aim across a seam points at the real cell.
/proc/exterior_angle(atom/start, atom/end) as num
	var/list/d /*: list(num) */ = exterior_frame_delta(start, end)
	if(!d)
		return Get_Angle(start, end)
	if(!start || !end)
		return 0
	var/dy = (32 * d[2] + end.pixel_y) - start.pixel_y
	var/dx = (32 * d[1] + end.pixel_x) - start.pixel_x
	if(!dy)
		return (dx >= 0) ? 90 : 270
	. = arctan(dx / dy)
	if(dy < 0)
		. += 180
	else if(dx < 0)
		. += 360

/// get_dist() that measures through a route's seams: two atoms on one deck of the route (the deck or its pages) are as far apart as their
/// canonical cells. Anything else, and everything while no route is live, is get_dist() itself.
/proc/exterior_dist(atom/A, atom/B) as num
	if(!length(GLOB.exterior_route_levels))
		return get_dist(A, B)
	var/turf/TA = get_turf(A)
	var/turf/TB = get_turf(B)
	if(!TA || !TB)
		return get_dist(A, B)
	if(TA.z == TB.z)
		var/datum/exterior_route/here = exterior_route_on(TA.z)
		if(!here || here.fixed_level(TA.z))
			return get_dist(A, B) // one deck's (or placed level's) own grid, or no route: get_dist() is exact
	var/d = exterior_frame_dist(TA, TB)
	return isnull(d) ? get_dist(A, B) : d

/// Where an instrument (a GPS, a distress beacon) reports A to be: on the live route, list(x text, y text, level), its canonical cell with the
/// level of its deck (a page continues its deck: its backing level is storage, no place a player can name, and a level-keyed lookup such as
/// using_map.get_map_levels() must ask the deck's); null off a route, where A's own x, y, z are the answer, as they always were. The text is
/// exact at any distance (exterior_route.position_of()).
/proc/exterior_position(atom/A) as /list /*returns: tuple(text, text, num)*/
	if(!length(GLOB.exterior_route_levels))
		return null
	var/turf/T = get_turf(A)
	if(!T)
		return null
	var/datum/exterior_route/R = exterior_route_on(T.z)
	if(!R)
		return null
	var/list/c /*: list(num) */ = R.canonical_of(T)
	if(!c)
		return null
	var/list/at /*: tuple(text, text, num) */ = R.position_of(c)
	if(R.placed_row(T.z))
		at[3] = T.z // a level placed in the route's space (the carrier, a mission site) is its own place: its cells, its level
	return at

/// The level A counts as for a level-keyed lookup: its deck's level on a page of the live route (exterior_position()), else its own z (0 off the map).
/proc/exterior_level(atom/A) as num
	var/list/at /*: tuple(text, text, num) */ = exterior_position(A)
	if(at)
		return at[3]
	var/turf/T = get_turf(A)
	return T ? T.z : 0

/// TRUE when A and B are on two different levels of one route and their canonical cells touch along an edge on one deck (a seam a pull may cross).
/proc/exterior_seam(atom/A, atom/B) as num
	if(!length(GLOB.exterior_route_levels))
		return FALSE
	var/turf/TA = get_turf(A)
	var/turf/TB = get_turf(B)
	if(!TA || !TB || TA.z == TB.z)
		return FALSE
	var/list/d /*: list(num) */ = exterior_frame_delta(TA, TB)
	return !!(d && abs(d[1]) + abs(d[2]) == 1)

/// /turf/space/Entered()'s catch, before the old edge: `A` was put on seam `T` without a step. Moves it to the cell's owner (or requests the
/// page and keeps the move) and returns TRUE; FALSE when T is no seam.
/proc/exterior_seam_catch(turf/T, atom/movable/A) as num
	var/datum/exterior_route/R = exterior_route_on(T.z)
	if(!R)
		return FALSE
	return R.catch_on_seam(T, A)

/// Turf adjacency (/turf/Adjacent()) across a seam: null when the pair is no business of a route (then the ordinary rule runs, unchanged inside
/// one grid); TRUE or FALSE when the two turfs are on one deck of a route and their raw positions do not say how they touch. A seam is not a
/// place: nothing reaches into or out of one. Across a seam the same border rules run on the canonical directions: a window or a door at the
/// seam blocks a hand exactly as it does mid-page.
/proc/exterior_reach(turf/here, turf/there, atom/target) as num|null
	if(here.z == there.z)
		var/datum/exterior_route/same = exterior_route_on(here.z)
		if(!same || (same.fixed_level(here.z) && here.x > 1 && here.x < world.maxx && here.y > 1 && here.y < world.maxy && there.x > 1 && there.x < world.maxx && there.y > 1 && there.y < world.maxy))
			return null // off the route, or inside one deck's own cells: the ordinary rule
	var/list/pair /*: list(/datum/exterior_route|list(num)) */ = exterior_frame_pair(here, there)
	if(!pair)
		return null
	var/datum/exterior_route/R = pair[1]
	var/list/ch /*: list(num) */ = pair[2]
	var/list/ct /*: list(num) */ = pair[3]
	var/list/delta /*: list(num) */ = R.cell_delta(ch, ct)
	var/dx = delta[1]
	var/dy = delta[2]
	if(here.z == there.z && there.x - here.x == dx && there.y - here.y == dy && R.owner_turf(ch[1], ch[2], ch[3], ch[4]) == here && R.owner_turf(ct[1], ct[2], ct[3], ct[4]) == there)
		return null // one grid: the ordinary rule
	if(R.owner_turf(ch[1], ch[2], ch[3], ch[4]) != here || R.owner_turf(ct[1], ct[2], ct[3], ct[4]) != there)
		return FALSE // a seam is not a place
	if(max(abs(dx), abs(dy)) != 1)
		return FALSE
	var/edge = exterior_dir_of(dx, dy)
	var/back = exterior_dir_of(-dx, -dy)
	if(IS_CARDINAL(edge))
		return !!(there.ClickCross(back, border_only = 1) && here.ClickCross(edge, border_only = 1, target_atom = target))
	// A diagonal: through either mutual neighbour, as /turf/Adjacent() does, on the canonical grid.
	for(var/d in list(back & (NORTH|SOUTH), back & (EAST|WEST)))
		if(!there.ClickCross(d, border_only = 1))
			continue
		var/turf/T1 = R.owner_turf(ct[1] + ((d & EAST) ? 1 : ((d & WEST) ? -1 : 0)), ct[2] + ((d & NORTH) ? 1 : ((d & SOUTH) ? -1 : 0)), ct[3], ct[4])
		if(!T1 || T1.density)
			continue
		var/list/c1 /*: list(num) */ = R.canonical_of(T1)
		var/list/to_there /*: list(num) */ = R.cell_delta(c1, ct)
		var/list/to_here /*: list(num) */ = R.cell_delta(c1, ch)
		if(!T1.ClickCross(exterior_dir_of(to_there[1], to_there[2]) | exterior_dir_of(to_here[1], to_here[2]), border_only = 0))
			continue
		if(!here.ClickCross(exterior_dir_of(-to_here[1], -to_here[2]), border_only = 1, target_atom = target))
			continue
		return TRUE
	return FALSE

/// The atoms within one cell of `center` through the route's mapping: oview(1, center) inside one grid; beside a seam, the real neighbours
/// (turfs and their contents) stand in for the seam's. What a body can push off or hold on to (/mob/proc/Check_Dense_Object()).
/proc/exterior_oview1(atom/center) as /list /*returns: list(/atom)*/
	. = oview(1, center)
	if(!length(GLOB.exterior_route_levels))
		return
	var/turf/T = get_turf(center)
	var/datum/exterior_route/R = T ? exterior_route_on(T.z) : null
	if(!R)
		return
	var/list/found /*: list(/atom) */ = .
	for(var/dir in GLOB.alldirs)
		var/turf/raw = get_step(T, dir)
		var/turf/real = exterior_get_step(T, dir)
		if(raw == real)
			continue
		if(raw)
			found -= raw
			found -= contents_of(raw)
		if(real)
			found += real
			found += contents_of(real)

/// RANGE_TURFS(r, center) through the route's mapping: off a route and inside one grid exactly that; beside a seam the real cells stand in for
/// the raw ones past it (a seam turf is never one; a cell whose page is not resident is left out). What a cell's surroundings are to starlight
/// (/turf/space/update_starlight()) and to the turfs a changed turf refreshes (r 1), and the square a teleport scatters over (get_teleport_turfs()).
/proc/exterior_turfs_around(atom/center, r = 1 as num) as /list /*returns: list(/turf)*/
	. = RANGE_TURFS(r, center)
	if(!length(GLOB.exterior_route_levels))
		return
	var/turf/T = get_turf(center)
	var/datum/exterior_route/R = T ? exterior_route_on(T.z) : null
	if(!R)
		return
	var/list/found /*: list(/turf) */ = .
	if(r != 1)
		// The canonical square: each cell whose live turf is not the raw one there (view_cells()) replaces it.
		for(var/list/row /*: list(num|/turf|null) */ as anything in R.view_cells(T, r, r))
			var/turf/raw = locate(T.x + row[1], T.y + row[2], T.z)
			if(raw)
				found -= raw
			var/turf/real = row[3]
			if(real)
				found |= real
		return
	for(var/dir in GLOB.alldirs)
		var/turf/raw = get_step(T, dir)
		var/turf/real = exterior_get_step(T, dir)
		if(raw == real)
			continue
		if(raw)
			found -= raw
		if(real)
			found |= real

/// get_dist() on one deck: through the route's canonical cells when A and B are on one deck of a live route (the deck or its pages), get_dist()
/// when they share a level, else null (not on one deck: no distance). The same-level distance gate (`A.z == B.z && get_dist(A, B) <= r`) written
/// once: `var/d = exterior_deck_dist(A, B)`, `!isnull(d) && d <= r` (exterior_deck_within()). With no live route it is exactly that gate, on A's and
/// B's own z (an atom inside another has z 0, as the gate read it).
/proc/exterior_deck_dist(atom/A, atom/B) as num|null
	if(!A || !B)
		return null
	if(!length(GLOB.exterior_route_levels))
		return A.z == B.z ? get_dist(A, B) : null
	var/turf/TA = get_turf(A)
	var/turf/TB = get_turf(B)
	if(!TA || !TB)
		return null
	var/through = exterior_frame_dist(TA, TB)
	if(!isnull(through))
		return through
	return A.z == B.z ? get_dist(A, B) : null

/// The same-level range gate `A.z == B.z && get_dist(A, B) <= range` through the route's seams (exterior_deck_dist()).
/proc/exterior_deck_within(atom/A, atom/B, range as num) as num
	var/d = exterior_deck_dist(A, B)
	return !isnull(d) && d <= range

/// A view list through the route's seams (continuous_space.md step 4): `seen` is what BYOND's view of `range` (a number or "WxH") around `center`
/// listed. Off a route, and while the window lies inside the center's own grid (its deck's cells or its page's), it is returned unchanged. Beside
/// a seam what stands on the raw cells past the center's grid (a seam, another page's storage) leaves the list, and each canonical cell past it
/// joins with its contents (those `see_invisible` sees) when its one live turf is resident and the canonical line from the center reaches it
/// without crossing an opaque cell. Darkness is ignored, as dview() and hear() ignore it. The one list of what can see or hear a place across a
/// seam: dview() (visible_message(), audible_message(), say, emotes), hear() (get_mobs_in_view()).
/proc/exterior_view(list/seen /*: list(/atom) */, range /*: num|text */, atom/center, see_invisible = 0 as num) as /list /*returns: list(/atom)*/
	if(!length(GLOB.exterior_route_levels))
		return seen
	var/turf/T = get_turf(center)
	var/datum/exterior_route/R = T ? exterior_route_on(T.z) : null
	if(!R)
		return seen
	return R.view_across(seen, T, range, see_invisible)

/// TRUE when nothing on turf T blocks sight (BYOND's view: an opaque turf or an opaque movable on it).
/proc/exterior_cell_clear(turf/T) as num
	if(T.opacity)
		return FALSE
	FOR_CONTENTS(var/atom/movable/AM as anything, T)
		if(AM.opacity)
			return FALSE
	return TRUE

/// Refuses a click or drop on `target` by `actor` that may name the previous occupant of a recycled page (exterior_click_refusal()). Null to let it
/// through; else why not (logged and counted).
/proc/exterior_click_refusal(mob/actor, atom/target, arrived as num) as text|null
	if(!length(GLOB.exterior_route_levels) || !target)
		return null
	// The actor itself and what it carries are no map reference: a click on them names no cell.
	for(var/atom/held = target; held && !isturf(held); held = held.loc)
		if(held == actor)
			return null
	var/turf/T = get_turf(target)
	if(!T)
		return null
	var/datum/exterior_route/R = exterior_route_on(T.z)
	if(!R)
		return null
	. = R.click_refusal(actor, T, arrived)
	if(.)
		GLOB.exterior_click_refusals++
		log_mapping("exterior: refused [key_name(actor)]'s click on [global.log_info_line(target)] at z[T.z] [T.x],[T.y]: [.]; refusal [GLOB.exterior_click_refusals]")

/// One page of a route: a square of canonical cells of one deck, held in one leased backing slot.
/datum/exterior_page
	/// Its page coordinates: wide integers (mapping_wide.dm), exact at any distance.
	var/px //: num|list(num)|null
	var/py //: num|list(num)|null
	/// The frame its canonical cells are numbered in (0: the deck's; else a far frame of the route, frame_base()), and its page coordinates in
	/// that frame (plain numbers: px, py themselves in frame 0).
	var/frame = 0 as num
	var/lx = 0 as num
	var/ly = 0 as num
	/// Which deck of the route (1 is its bottom deck).
	var/deck = 1 as num
	var/key = "" as text
	var/state = "" as text
	/// The slot it is held in (the ring's bottom left corner is lease.x, lease.y; its first cell one tile in).
	var/datum/backing_lease/lease
	/// When it was leased (world.time): a click that arrived before this, plus EXTERIOR_CLICK_SETTLE, may name the slot's previous occupant.
	var/leased_at = 0 as num
	/// Explicit leases (purposes), kept whatever else the page holds: the platform's page holds "platform".
	var/list/leases //: list(text)
	/// The reasons the last residency sweep found (reason = what), and since when it has had none (0 while it has some).
	var/alist/reasons //: alist(text = text)
	var/idle_since = 0 as num
	/// The reasons as last logged (residency_sweep() logs a change once).
	var/reasons_said = "" as text
	/// The page whose content is loaded from the route's platform template.
	var/platform = FALSE as num
	/// The page of the deck below this one shows through its open turfs ("z:slot:incarnation" of its lease, "" for none): what
	/// exterior_route.refresh_vertical() last showed, so a page below that comes or goes is shown once.
	var/shown_below = "" as text

CAPABILITIES(/datum/exterior_page)
	owns_one(nameof(lease), /datum/backing_lease)

/datum/exterior_page/New(page_x /*: num|list(num) */, page_y /*: num|list(num) */, page_deck = 1 as num, page_frame = 0 as num, local_x = 0 as num, local_y = 0 as num)
	..()
	px = page_x
	py = page_y
	deck = page_deck
	frame = page_frame
	lx = local_x
	ly = local_y
	key = exterior_page_key(page_x, page_y, page_deck)

/// The key of page px, py of deck `deck` (wide coordinates, exact text): "lead@px,py,deck", lead from exterior_page_key_lead(). The same
/// text for the same page whatever frame it was reached from. The lead changes on every one-page step in any direction: keys that start
/// with the same text (a "-" of every page west or south, the fixed high digits of a far coordinate) held BYOND for 0.7-1.2 s at every
/// ~980th key kept (page_keys_do_not_stall, doc/rewrite/byond_string_stall.md).
/proc/exterior_page_key(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck as num) as text
	return "[exterior_page_key_lead(page_x, page_y, deck)]@[wide_text(page_x)],[wide_text(page_y)],[deck]"

/// The lead of a page key: the low six digits of both coordinates mixed, below EXTERIOR_KEY_LEAD_MOD (a prime), so a step of one page
/// along x or y always changes it.
/proc/exterior_page_key_lead(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck as num) as num
	var/list/X /*: list(num) */ = wide_limbs(page_x)
	var/list/Y /*: list(num) */ = wide_limbs(page_y)
	return ((X[3] % EXTERIOR_KEY_LEAD_MOD) * 31 + (Y[3] % EXTERIOR_KEY_LEAD_MOD) * 17 + deck) % EXTERIOR_KEY_LEAD_MOD

/// The page a key names (exterior_page_key()): list(page x, page y, deck), or null for text that is no page key (a wrong lead included).
/proc/exterior_page_key_coords(key as text) as /list /*returns: list(num|list(num)|null)*/
	if(!istext(key))
		return null
	var/at = findtext(key, "@")
	if(!at)
		return null
	var/list/parts /*: list(text) */ = splittext(copytext(key, at + 1), ",")
	if(length(parts) != 3)
		return null
	var/page_x = wide_parse(parts[1])
	var/page_y = wide_parse(parts[2])
	var/deck = text2num(parts[3])
	if(isnull(page_x) || isnull(page_y) || !deck || deck != round(deck))
		return null
	if(copytext(key, 1, at) != "[exterior_page_key_lead(page_x, page_y, deck)]")
		return null
	return list(page_x, page_y, deck)

/// The route: a frame's decks, their pages, and the fixed destination placed on one of them.
/datum/exterior_route
	/// The deck the route is started from (its frame's bottom deck for Southern Cross).
	var/anchor_z = 0 as num
	/// The route's decks, bottom first (deck 1 is decks[1]): the anchor's deck stack (SSmapping.deck_stack()) unless set before begin().
	var/list/decks //: list(num)
	/// Cells per page side. A backing slot is page_size + 2 tiles (its ring).
	var/page_size = 49 as num
	/// Canonical x and y of page 0's first cell: a deck's first owned cell.
	var/origin = 2 as num
	/// Backing levels the route may hold at once (the allocator refuses past it).
	var/backing_budget = 2 as num
	/// How long a page with no reason is kept before it is released.
	var/idle_grace = 1 MINUTES as num
	/// A player this close (cells) to a page keeps it, and has it leased ahead.
	var/nearby_margin = 8 as num
	/// The fixed destination: an existing authored map loaded on its page of deck 1, its bottom left at canonical platform_x, platform_y.
	var/platform_mappath = null as text|null
	var/platform_name = "exterior platform" as text
	var/platform_x = 0 as num
	var/platform_y = 0 as num
	var/datum/map_template/platform_template
	/// The anchor's space (SSmapping.level_identity()), and the allocator purpose the pages are leased under.
	var/space_id = "" as text
	var/purpose = "" as text
	/// Running: the residency sweep runs while it is.
	var/live = FALSE as num
	/// Loads run to completion at once (boot and tests) instead of as a job.
	var/sync_loads = FALSE as num
	/// The rim work of the last changes of the resident pages (queue_rim()): the cells whose glow and starlight are due, whether the seam
	/// connection is due, and whether its job runs.
	var/list/rim_due //: list(/turf)
	var/list/rim_starlight_due //: list(/turf/space)
	var/rim_seams_due = FALSE as num
	/// The seam pairs gathered so far for the next publish_seams() (rim_slice(): a page or a few a slice), and the index in `pages` of the next
	/// page to gather; a change of the resident pages starts the gathering again (queue_rim()).
	var/list/rim_seam_links //: list(num)
	var/rim_seam_next = 0 as num
	/// Slices the rim work has run since it last started (tracing: a spin is logged at EXTERIOR_RIM_SPIN_SLICES).
	var/rim_slices = 0 as num
	var/rim_working = FALSE as num
	var/list/pages //: list(/datum/exterior_page)
	/// Page key -> the page's handle; z * EXTERIOR_SLOT_KEY + slot -> the page's handle.
	var/alist/page_handles //: alist(text = num)
	var/alist/slot_pages //: alist(num = num)
	/// Steps (and seam catches) waiting for a page: list(mover handle, origin turf handle, direction or 0, time, page key, canonical x, y, deck).
	var/list/pending //: list(list(num|text))
	/// TRUE once pending_callbacks() logged a timer that can never run.
	var/told_dead_timers = FALSE as num
	/// Crossings this route resolved, per kind (EXTERIOR_KIND_* = count).
	var/alist/crossings_by_kind //: alist(text = num)
	/// The grid revision verdigris published the route's seam connection at (0: none published), and how many seam faces it holds: joined
	/// pairs (seam_faces) and unpaired page edges, with no resident page past them (seam_open_faces).
	var/seam_revision = 0 as num
	var/seam_faces = 0 as num
	var/seam_open_faces = 0 as num
	/// Vertical seam faces of the last publish: page cells joined UP to the cell of their page one deck over (and DOWN back) where the
	/// level-wide air link (vertical_links()) cannot carry the pair: two decks' pages on one backing level, or slots that disagree.
	var/seam_vertical_faces = 0 as num
	/// Seam faces the last publish left to another connection that holds them (a ship docked at the hull): the residency sweep publishes
	/// again while any are, so the route takes them back once that connection is gone.
	var/seam_yielded = 0 as num
	/// The vertical links the air holds between the backing levels of pages one deck over another (vertical_links(): lower z, upper z, dx,
	/// dy a link), as last given to SSair.push_z_links() through SSmapping.route_z_links().
	var/list/vertical_now //: list(num)
	/// Frames (continuous_space.md step 5, far origins). A canonical cell is list(x, y, deck, frame): in frame 0 x and y are the frame's own
	/// coordinates (the deck's cells; a page px, py owns origin + px * page_size onward); a page whose coordinates reach near_pages is in a far
	/// frame, one per EXTERIOR_REGION_PAGES square of pages, whose cells are numbered from its base page (frame_base()): x = origin + (px - base
	/// x) * page_size + offset. Within a frame every number is small and exact; across frames cell_delta() adds the wide difference of the
	/// bases. A far frame is interned on first use and kept while the route runs (one per region of a thousand pages a side ever visited).
	var/near_pages = 0 as num
	var/alist/frame_ids //: alist(text = num)
	var/list/frame_bases //: list(list(num|list(num)))
	/// With loads as jobs: the next backing level is built ahead of need once the route's levels have fewer free slots than this
	/// (SSmapping.prebuild_backing_level()), so a page request seldom waits for one.
	var/prebuild_free_slots = 4 as num
	/// The residency sweep in progress (sweep_slice()): its run (a new sweep's run replaces the one before it, whose slices then stop), phase
	/// (EXTERIOR_SWEEP_*; 0 none), next index, the interest set it admits from and keeps by, the pages it admits, the kept moves and pages it
	/// walks, and its cost so far.
	var/datum/exterior_sweep/sweep_run
	var/sweep_phase = 0 as num
	var/sweep_index = 0 as num
	var/alist/sweep_wanted //: alist(text = list(num|list(num)))
	var/list/sweep_admits //: list(text)
	var/list/sweep_rows //: list(list(num|text))
	var/list/sweep_pages //: list(num|text)
	var/sweep_ms = 0 as num
	var/sweep_slices = 0 as num
	var/sweep_slice_max = 0 as num

#define EXTERIOR_SLOT_KEY 100000
/// A step kept for a page is dropped (logged) after this long.
#define EXTERIOR_PENDING_TIMEOUT (30 SECONDS)
/// The residency sweep's phases (sweep_slice()): admit the wanted pages, ask again for kept moves' pages, recompute each page's reasons,
/// evict the idle ones, finish.
#define EXTERIOR_SWEEP_ADMIT 1
#define EXTERIOR_SWEEP_PENDING 2
#define EXTERIOR_SWEEP_REASONS 3
#define EXTERIOR_SWEEP_EVICT 4

CAPABILITIES(/datum/exterior_route)
	owns_many(nameof(pages), /datum/exterior_page)
	owns_many(nameof(flight_plans), /datum/exterior_flight_plan)
	owns_one(nameof(platform_template), /datum/map_template)
	owns_one(nameof(sweep_run), /datum/exterior_sweep)
	every(5 SECONDS, then(PROC_REF(sweep_tick)), when = nameof(live))

// ---- Geometry ----

/// The page coordinate of canonical coordinate `c` (Euclidean: page -1 holds the cells just below origin).
/datum/exterior_route/proc/page_coord(c as num) as num
	return round((c - origin) / page_size)

/// The route's deck number of level `z` (1 at the bottom), or 0 when z is none of its decks.
/datum/exterior_route/proc/deck_of(z as num) as num
	return decks ? decks.Find(z) : 0

/// TRUE when a deck owns canonical cell cx, cy (every deck owns the same cells of its own level).
/datum/exterior_route/proc/anchor_owns(cx as num, cy as num) as num
	return cx >= 2 && cx <= world.maxx - 1 && cy >= 2 && cy <= world.maxy - 1

/// The row of the level placed in the route's space (place_level(), mapping_exterior_places.dm) that owns canonical cell cx, cy of `deck` in
/// frame 0: list(z, deck, ox, oy, name), or null. A placed level owns its cells 2..maxx-1 by 2..maxy-1 at x + ox, y + oy, as a deck owns its own.
/datum/exterior_route/proc/placed_owner(cx as num, cy as num, deck = 1 as num) as /list /*returns: list(num|text)*/
	for(var/list/row as anything in placed)
		if(row[2] == deck && cx >= 2 + row[3] && cx <= world.maxx - 1 + row[3] && cy >= 2 + row[4] && cy <= world.maxy - 1 + row[4])
			return row
	return null

/// The placed row of level `z` (placed_owner()), or null when `z` is not placed in the route's space.
/datum/exterior_route/proc/placed_row(z as num) as /list /*returns: list(num|text)*/
	for(var/list/row as anything in placed)
		if(row[1] == z)
			return row
	return null

/// TRUE when level `z` is one of the route's own grids, not backing storage: a deck, or a level placed in its space.
/datum/exterior_route/proc/fixed_level(z as num) as num
	return deck_of(z) || !!placed_row(z)

/// TRUE when canonical cell cx, cy of `deck` in `frame` is a fixed level's own (a deck's or a placed level's): no page holds it.
/datum/exterior_route/proc/cell_owned(cx as num, cy as num, deck = 1 as num, frame = 0 as num) as num
	if(frame)
		return FALSE
	return anchor_owns(cx, cy) || !!placed_owner(cx, cy, deck)

/// TRUE when the page whose first cell is canonical x0, y0 of `deck` in `frame` lies wholly in one fixed level's own cells: no page is made there.
/datum/exterior_route/proc/page_wholly_owned(x0 as num, y0 as num, deck = 1 as num, frame = 0 as num) as num
	if(frame)
		return FALSE
	var/x1 = x0 + page_size - 1
	var/y1 = y0 + page_size - 1
	if(anchor_owns(x0, y0) && anchor_owns(x1, y1))
		return TRUE
	var/list/row /*: list(num|text) */ = placed_owner(x0, y0, deck)
	return !!row && placed_owner(x1, y1, deck) == row

/// Page px, py of deck `deck` (wide coordinates), or null.
/datum/exterior_route/proc/page_at(page_x /*: num|list(num)|null */, page_y /*: num|list(num)|null */, deck = 1 as num) as /datum/exterior_page
	if(isnull(page_x) || isnull(page_y))
		return null
	var/h = page_handles?[exterior_page_key(page_x, page_y, deck)]
	if(!h)
		return null
	var/datum/exterior_page/P = handle_get(h)
	return istype(P) ? P : null

/// The base page of frame `frame`: list(base x, base y), wide (list(0, 0) for frame 0).
/datum/exterior_route/proc/frame_base(frame as num) as /list /*returns: list(num|list(num))*/
	if(!frame || frame > length(frame_bases))
		return list(0, 0)
	return frame_bases[frame]

/// The page coordinate along x (`axis` 1) or y (2) of local page coordinate `local` in frame `frame` (wide; null past the range).
/datum/exterior_route/proc/frame_page(frame as num, local as num, axis as num) /*returns: num|list(num)|null*/
	if(!frame)
		return local
	var/list/base /*: list(num|list(num)) */ = frame_base(frame)
	return wide_add(base[axis], local)

/// The frame page px, py is numbered in and its coordinates there: list(frame, local x, local y). Frame 0 while both are within near_pages;
/// else the far frame of its EXTERIOR_REGION_PAGES square (interned).
/datum/exterior_route/proc/frame_of_page(page_x /*: num|list(num) */, page_y /*: num|list(num) */) as /list /*returns: list(num)*/
	if(isnum(page_x) && isnum(page_y) && abs(page_x) < near_pages && abs(page_y) < near_pages)
		return list(0, page_x, page_y)
	var/base_x = wide_floor(page_x, EXTERIOR_REGION_PAGES)
	var/base_y = wide_floor(page_y, EXTERIOR_REGION_PAGES)
	var/frame_key = "[wide_text(base_x)],[wide_text(base_y)]"
	var/frame = frame_ids?[frame_key]
	if(!frame)
		if(!frame_ids)
			frame_ids = alist()
		if(!frame_bases)
			frame_bases = list()
		frame_bases += list(list(base_x, base_y))
		frame = length(frame_bases)
		frame_ids[frame_key] = frame
		log_mapping("exterior: far frame [frame] of [space_id] begins at page [frame_key] (pages there are numbered from it; [length(frame_bases)] far frame(s))")
	return list(frame, wide_sub(page_x, base_x), wide_sub(page_y, base_y))

/// The page holding canonical cell cx, cy of frame `frame`: list(page x, page y), wide.
/datum/exterior_route/proc/cell_page(cx as num, cy as num, frame = 0 as num) as /list /*returns: list(num|list(num)|null)*/
	return list(frame_page(frame, page_coord(cx), 1), frame_page(frame, page_coord(cy), 2))

/// The first canonical cell of page P in its own frame: list(x, y).
/datum/exterior_route/proc/page_corner(datum/exterior_page/P) as /list /*returns: list(num)*/
	return list(origin + P.lx * page_size, origin + P.ly * page_size)

/// B's canonical cell less A's (both list(x, y, deck, frame)): list(dx, dy, saturated). Exact whenever the true difference is at most 2^24
/// (always within one frame); past it each axis saturates at +-2^24 and `saturated` is TRUE.
/datum/exterior_route/proc/cell_delta(list/ca /*: list(num) */, list/cb /*: list(num) */) as /list /*returns: list(num)*/
	if(ca[4] == cb[4])
		return list(cb[1] - ca[1], cb[2] - ca[2], FALSE)
	var/list/base_a /*: list(num|list(num)) */ = frame_base(ca[4])
	var/list/base_b /*: list(num|list(num)) */ = frame_base(cb[4])
	var/list/dx /*: list(num) */ = wide_cells(wide_sub(base_b[1], base_a[1]), page_size, cb[1] - ca[1])
	var/list/dy /*: list(num) */ = wide_cells(wide_sub(base_b[2], base_a[2]), page_size, cb[2] - ca[2])
	return list(dx[1], dy[1], dx[2] || dy[2])

/// A canonical cell as log text: "x,y deck d" in frame 0, else the page and the cell's offset in it (exact at any distance).
/datum/exterior_route/proc/cell_text(list/c /*: list(num) */) as text
	if(!c[4])
		return "[c[1]],[c[2]] deck [c[3]]"
	var/lpx = page_coord(c[1])
	var/lpy = page_coord(c[2])
	return "page [wide_text(frame_page(c[4], lpx, 1))],[wide_text(frame_page(c[4], lpy, 2))] cell [c[1] - origin - lpx * page_size],[c[2] - origin - lpy * page_size] deck [c[3]]"

/// A canonical cell as an instrument reads it (exterior_position()): list(x text, y text, the deck's level). In frame 0 the cell's own
/// coordinates (wide_text(): exact past 999999, never exponent text); in a far frame "page:cell" along each axis (the page coordinate's exact
/// decimal and the cell's offset in that page), since the absolute cell past 2^24 is no DM number.
/datum/exterior_route/proc/position_of(list/c /*: list(num) */) as /list /*returns: tuple(text, text, num)*/
	var/level = (c[3] >= 1 && c[3] <= length(decks)) ? decks[c[3]] : 0
	if(!c[4])
		return list(wide_text(c[1]), wide_text(c[2]), level)
	var/lpx = page_coord(c[1])
	var/lpy = page_coord(c[2])
	return list("[wide_text(frame_page(c[4], lpx, 1))]:[c[1] - origin - lpx * page_size]", "[wide_text(frame_page(c[4], lpy, 2))]:[c[2] - origin - lpy * page_size]", level)

/// The page whose slot holds turf T, or null.
/datum/exterior_route/proc/page_on(turf/T) as /datum/exterior_page
	var/slot = relation_slot_index(T.x, T.y, T.z)
	if(!slot)
		return null
	var/h = slot_pages?[T.z * EXTERIOR_SLOT_KEY + slot]
	if(!h)
		return null
	var/datum/exterior_page/P = handle_get(h)
	return istype(P) ? P : null

/// TRUE when T is a turf of the route: on one of its decks, on a level placed in its space, or in one of its pages' slots.
/datum/exterior_route/proc/places(turf/T) as num
	if(!T)
		return FALSE
	return deck_of(T.z) || !!placed_row(T.z) || !!page_on(T)

/// T's canonical cell, list(x, y, deck, frame), or null for a turf that is not the route's. A seam turf (a deck's perimeter, a slot's ring) has
/// the canonical cell of the neighbour it stands for. x and y are numbered in `frame` (0: the deck's; a far page's own far frame).
/datum/exterior_route/proc/canonical_of(turf/T) as /list /*returns: list(num)*/
	if(!T)
		return null
	var/d = deck_of(T.z)
	if(d)
		return list(T.x, T.y, d, 0)
	var/list/row /*: list(num|text) */ = placed_row(T.z)
	if(row)
		return list(T.x + row[3], T.y + row[4], row[2], 0)
	var/datum/exterior_page/P = page_on(T)
	if(!P)
		return null
	return list(origin + P.lx * page_size + (T.x - P.lease.x) - 1, origin + P.ly * page_size + (T.y - P.lease.y) - 1, P.deck, P.frame)

/// The one live turf of canonical cell cx, cy of deck `deck` in frame `frame`: the deck's own, or its resident page's. Null when that page is
/// not resident (unresolved) or the route has no such deck.
/datum/exterior_route/proc/owner_turf(cx as num, cy as num, deck = 1 as num, frame = 0 as num) as /turf
	if(deck < 1 || deck > length(decks))
		return null
	if(!frame)
		if(anchor_owns(cx, cy))
			return locate(cx, cy, decks[deck])
		var/list/row /*: list(num|text) */ = placed_owner(cx, cy, deck)
		if(row)
			return locate(cx - row[3], cy - row[4], row[1])
	var/local_x = page_coord(cx)
	var/local_y = page_coord(cy)
	var/datum/exterior_page/P = frame ? page_at(frame_page(frame, local_x, 1), frame_page(frame, local_y, 2), deck) : page_at(local_x, local_y, deck)
	if(!P || P.state != EXTERIOR_PAGE_RESIDENT)
		return null
	return locate(P.lease.x + (cx - origin - local_x * page_size) + 1, P.lease.y + (cy - origin - local_y * page_size) + 1, P.lease.z)

/// The space of backing level `z` when the route holds it, or null (SSmapping.level_identity()).
/datum/exterior_route/proc/backing_space(z as num) as text|null
	return (!fixed_level(z) && exterior_route_on(z) == src) ? space_id : null

/// exterior_next_cell() for this route: the live turf one step `dir` from T, EXTERIOR_STEP_REFUSED while its page is not resident.
/datum/exterior_route/proc/next_cell(turf/T, dir as num, atom/movable/mover, request = TRUE as num) /*returns: /turf|text|null*/
	var/turf/raw = get_step(T, dir)
	if(raw && raw.x > 1 && raw.x < world.maxx && raw.y > 1 && raw.y < world.maxy && fixed_level(T.z))
		return raw // inside a deck's (or a placed level's) own cells
	var/list/c /*: list(num) */ = canonical_of(T)
	if(!c)
		return raw
	var/cx = c[1] + ((dir & EAST) ? 1 : ((dir & WEST) ? -1 : 0))
	var/cy = c[2] + ((dir & NORTH) ? 1 : ((dir & SOUTH) ? -1 : 0))
	var/turf/owner = owner_turf(cx, cy, c[3], c[4])
	if(owner)
		return owner
	var/list/page /*: list(num|list(num)|null) */ = cell_page(cx, cy, c[4])
	if(!request || isobserver(mover))
		if(isobserver(mover))
			log_mapping("exterior: [global.log_info_line(mover)] stops at canonical [cell_text(c)]: page [wide_text(page[1])],[wide_text(page[2])] is not resident and a ghost leases nothing")
		return EXTERIOR_STEP_REFUSED
	var/datum/exterior_page/P = request_page(page[1], page[2], "[exterior_mover_kind(mover)] of [global.log_info_line(mover)]", c[3])
	if(P && P.state == EXTERIOR_PAGE_RESIDENT)
		owner = owner_turf(cx, cy, c[3], c[4])
	return owner || EXTERIOR_STEP_REFUSED

/// Up (UP) or down (DOWN) from turf T of this route: the live turf of the canonical cell one deck up or down (the same x, y in the frame), null past
/// the route's top or bottom deck or from a seam (not a place), EXTERIOR_STEP_REFUSED while its page is not resident (`request`: it is requested
/// for `mover`, a vacuum page leased at once, as next_cell() does). Each resolved crossing that changes the backing level is logged.
/datum/exterior_route/proc/vertical_cell(turf/T, dir as num, atom/movable/mover = null, request = FALSE as num) /*returns: /turf|text|null*/
	var/list/c /*: list(num) */ = canonical_of(T)
	if(!c || owner_turf(c[1], c[2], c[3], c[4]) != T)
		return null
	var/deck = c[3] + (dir == UP ? 1 : -1)
	if(deck < 1 || deck > length(decks))
		return null
	var/turf/owner = owner_turf(c[1], c[2], deck, c[4])
	if(!owner && request)
		var/list/page /*: list(num|list(num)|null) */ = cell_page(c[1], c[2], c[4])
		var/datum/exterior_page/P = request_page(page[1], page[2], "[EXTERIOR_KIND_VERTICAL] [dir2text(dir)] of [global.log_info_line(mover)]", deck)
		if(P && P.state == EXTERIOR_PAGE_RESIDENT)
			owner = owner_turf(c[1], c[2], deck, c[4])
	if(!owner)
		return EXTERIOR_STEP_REFUSED
	if(mover)
		log_mapping("exterior: [EXTERIOR_KIND_VERTICAL] [global.log_info_line(mover)] goes [dir2text(dir)] from canonical [cell_text(c)] to deck [deck] (z[T.z] -> z[owner.z])")
	return owner

/// The cells of a `radius_x` by `radius_y` window around `eye` whose live turf is not the turf the backing level holds there: what a client
/// on a page (or beside a deck's edge) must be shown instead of the backing neighbours. list(list(dx, dy, turf or null)), null for a cell whose
/// page is not resident (unknown: drawn as nothing, never as vacuum). Empty when the whole window is one grid.
/datum/exterior_route/proc/view_cells(turf/eye, radius_x as num, radius_y as num) as /list /*returns: list(list(num|/turf|null))*/
	. = list()
	var/list/c /*: list(num) */ = canonical_of(eye)
	if(!c)
		return
	var/list/rows /*: list(list(num|/turf|null)) */ = .
	for(var/dy in -radius_y to radius_y)
		for(var/dx in -radius_x to radius_x)
			var/turf/real = owner_turf(c[1] + dx, c[2] + dy, c[3], c[4])
			var/turf/raw = locate(eye.x + dx, eye.y + dy, eye.z)
			if(real != raw)
				rows += list(list(dx, dy, real))

/// The canonical box of the grid turf T is on (the deck's own cells, or its page's), list(x1, y1, x2, y2), or null for a seam or another level.
/datum/exterior_route/proc/grid_box(turf/T) as /list /*returns: list(num)*/
	var/list/c /*: list(num) */ = canonical_of(T)
	if(!c)
		return null
	var/list/box /*: list(num) */
	var/list/row /*: list(num|text) */ = deck_of(T.z) ? null : placed_row(T.z)
	if(deck_of(T.z))
		box = list(2, 2, world.maxx - 1, world.maxy - 1)
	else if(row)
		box = list(2 + row[3], 2 + row[4], world.maxx - 1 + row[3], world.maxy - 1 + row[4])
	else
		var/datum/exterior_page/P = page_on(T)
		var/list/corner /*: list(num) */ = page_corner(P)
		box = list(corner[1], corner[2], corner[1] + page_size - 1, corner[2] + page_size - 1)
	if(c[1] < box[1] || c[1] > box[3] || c[2] < box[2] || c[2] > box[4])
		return null // a seam: not a place, it has no grid
	return box

/// exterior_view() for an eye on this route.
/datum/exterior_route/proc/view_across(list/seen /*: list(/atom) */, turf/eye, range /*: num|text */, see_invisible as num) as /list /*returns: list(/atom)*/
	var/rx = 0
	var/ry = 0
	if(isnum(range))
		rx = range
		ry = range
	else if(istext(range))
		var/list/size /*: list(text) */ = splittext(range, "x")
		rx = round((text2num(size[1]) - 1) / 2)
		ry = round((text2num(length(size) > 1 ? size[2] : size[1]) - 1) / 2)
	var/list/box /*: list(num) */ = grid_box(eye)
	var/list/c /*: list(num) */ = canonical_of(eye)
	if(!box || (c[1] - rx >= box[1] && c[1] + rx <= box[3] && c[2] - ry >= box[2] && c[2] + ry <= box[4]))
		return seen // the window is the eye's own grid (or the eye is on a seam): BYOND's view is the answer
	var/ox = eye.x - c[1]
	var/oy = eye.y - c[2]
	. = list()
	var/list/out /*: list(/atom) */ = .
	var/dropped = 0
	for(var/atom/A as anything in seen)
		var/turf/AT = isarea(A) ? null : get_turf(A)
		if(!AT || AT.z != eye.z)
			out += A
			continue
		var/cx = AT.x - ox
		var/cy = AT.y - oy
		if(cx >= box[1] && cx <= box[3] && cy >= box[2] && cy <= box[4])
			out += A
		else
			dropped++
	var/added = 0
	for(var/dy in -ry to ry)
		for(var/dx in -rx to rx)
			var/cx = c[1] + dx
			var/cy = c[2] + dy
			if(cx >= box[1] && cx <= box[3] && cy >= box[2] && cy <= box[4])
				continue
			var/turf/real = owner_turf(cx, cy, c[3], c[4])
			if(!real || !canonical_sight(c[1], c[2], cx, cy, c[3], c[4]))
				continue
			out += real
			added++
			FOR_CONTENTS(var/atom/movable/AM as anything, real)
				if(AM.invisibility <= see_invisible)
					out += AM
	GLOB.exterior_view_crossings++
	if(GLOB.exterior_view_traces < EXTERIOR_VIEW_TRACE_LIMIT)
		GLOB.exterior_view_traces++
		log_mapping("exterior: a view of [rx]x[ry] from canonical [cell_text(c)] (z[eye.z]) crosses a seam: [dropped] backing atom(s) dropped, [added] canonical cell(s) seen past it; view crossing [GLOB.exterior_view_crossings] (trace [GLOB.exterior_view_traces] of [EXTERIOR_VIEW_TRACE_LIMIT])")

/// TRUE when the canonical line from x0, y0 to x1, y1 on `deck` passes no unknown or opaque cell between them (the end cells themselves may be
/// opaque: a wall is seen). A Bresenham line on the canonical grid.
/datum/exterior_route/proc/canonical_sight(x0 as num, y0 as num, x1 as num, y1 as num, deck as num, frame = 0 as num) as num
	var/dx = abs(x1 - x0)
	var/dy = abs(y1 - y0)
	var/sx = x0 < x1 ? 1 : -1
	var/sy = y0 < y1 ? 1 : -1
	var/err = dx - dy
	var/x = x0
	var/y = y0
	while(TRUE)
		var/e2 = 2 * err
		if(e2 > -dy)
			err -= dy
			x += sx
		if(e2 < dx)
			err += dx
			y += sy
		if(x == x1 && y == y1)
			return TRUE
		var/turf/T = owner_turf(x, y, deck, frame)
		if(!T || !exterior_cell_clear(T))
			return FALSE

// ---- Movement ----

/// Notes one crossing of `mover` from canonical `cf` to `ct` (counted per kind, logged).
/datum/exterior_route/proc/note_crossing(atom/movable/mover, turf/from, turf/to, list/cf /*: list(num) */, list/ct /*: list(num) */, direct as num) as null
	GLOB.exterior_crossings++
	var/kind = exterior_mover_kind(mover)
	if(!crossings_by_kind)
		crossings_by_kind = alist()
	crossings_by_kind[kind] = (crossings_by_kind[kind] || 0) + 1
	var/datum/exterior_page/into = fixed_level(to.z) ? null : page_on(to)
	if(into)
		STAMP(into, needed_at, FALSE) // least recently needed is evicted first
	log_mapping("exterior: [kind] [global.log_info_line(mover)] crosses [dir2text(direct)] from canonical [cell_text(cf)] to [cell_text(ct)] (z[from.z] -> z[to.z]); crossing [GLOB.exterior_crossings], [crossings_by_kind[kind]] [kind]")

/// TRUE when every tile `mover`'s bounds cover standing on `at` is the one live turf of its canonical cell (no seam, no other grid's storage).
/datum/exterior_route/proc/footprint_fits(atom/movable/mover, turf/at) as num
	var/width = CEILING(mover.bound_width / world.icon_size, 1)
	var/height = CEILING(mover.bound_height / world.icon_size, 1)
	for(var/dx in 0 to width - 1)
		for(var/dy in 0 to height - 1)
			var/turf/T = locate(at.x + dx, at.y + dy, at.z)
			if(!T)
				return FALSE
			var/list/c /*: list(num) */ = canonical_of(T)
			if(c && owner_turf(c[1], c[2], c[3], c[4]) != T)
				return FALSE
	return TRUE

/// The authored restraints a deck's edge keeps when it stops being the map's edge (continuous_space.md "Queries and connectivity" and step 6):
/// a reason when `mover` may not step off its deck onto the deck's pages, else null. The nuclear objective's rule is /mob/living/nuke_disk_holds()
/// (decided 2026-12-21): a body that carries the authentication disk in a nuclear round is held back as the map's edge held it (the same
/// message). The disk itself may cross: a page of the station's exterior counts as the station (exterior_level(), check_nuke_disks()), and a page
/// holding the disk is pinned (EXTERIOR_REASON_OBJECTIVE). Asked only by a move from a deck's own cell to a cell the deck does not own; every
/// refusal is logged and counted.
/datum/exterior_route/proc/departure_refusal(atom/movable/mover) as text|null
	if(isliving(mover))
		var/mob/living/L = mover
		if(L.nuke_disk_holds())
			to_chat(L, span_warning("Something you are carrying is preventing you from leaving."))
			return "it carries the nuclear authentication disk in a nuclear round"
	return null

/// departure_refusal() for a move from `from` (a fixed level's own cell: a deck's, or a placed level's such as the carrier) toward canonical
/// cell cx, cy of the same deck: TRUE (refused, logged, counted, not kept: the restraint does not lift by waiting) when no fixed level owns the
/// cell (it is a page's: where the map's edge was) and a restraint holds the mover.
/datum/exterior_route/proc/departure_refused(atom/movable/mover, turf/from, cx as num, cy as num, frame as num) as num
	if(!mover || from.x <= 1 || from.x >= world.maxx || from.y <= 1 || from.y >= world.maxy || !fixed_level(from.z))
		return FALSE
	var/list/cf /*: list(num) */ = canonical_of(from)
	if(cell_owned(cx, cy, cf[3], frame))
		return FALSE
	var/why = departure_refusal(mover)
	if(!why)
		departure_offers(mover, from, cx, cy, frame)
		return FALSE
	GLOB.exterior_departure_refusals++
	log_mapping("exterior: refused [exterior_mover_kind(mover)] [global.log_info_line(mover)] a step off [deck_of(from.z) ? "deck" : "placed level"] z[from.z] [from.x],[from.y] toward canonical [cell_text(list(cx, cy, cf[3], frame))]: [why]; departure refusal [GLOB.exterior_departure_refusals]")
	return TRUE

/// What a deck's edge offered when it was the map's edge and still offers where space used to end (continuous_space.md step 6, decided
/// 2026-12-21): a piloted fighter leaving a deck's own cells for the resident cell cx, cy of a page is offered its overmap jump
/// (/obj/mecha/combat/fighter/offer_overmap_jump(), the existing prompt) as it was at the map's edge; it flies on meanwhile. Logged.
/datum/exterior_route/proc/departure_offers(atom/movable/mover, turf/from, cx as num, cy as num, frame as num) as null
	if(!istype(mover, /obj/mecha/combat/fighter))
		return
	var/list/cf /*: list(num) */ = canonical_of(from)
	var/turf/there = owner_turf(cx, cy, cf[3], frame)
	if(!there)
		return // not resident yet: the step waits and asks again when it is
	var/obj/mecha/combat/fighter/F = mover
	var/edge = exterior_dir_of(cx - cf[1], cy - cf[2])
	if(F.offer_overmap_jump(edge, there))
		GLOB.exterior_departure_offers++
		log_mapping("exterior: [global.log_info_line(F)] leaves z[from.z] [from.x],[from.y] [dir2text(edge)] toward canonical [cell_text(list(cx, cy, cf[3], frame))]: offered its overmap jump; offer [GLOB.exterior_departure_offers]")

/// exterior_step_target() for this route.
/datum/exterior_route/proc/step_target(atom/movable/mover, turf/from, turf/to, direct as num) /*returns: list(/turf|num)|text|null*/
	// A movable wider than one tile stands in one grid: a step whose footprint would cover a seam, or cells of two grids, is refused (logged)
	// and not kept. Its tiles past the first are the backing level's raw neighbours, which past a seam are another grid's storage.
	if(mover && (mover.bound_width > world.icon_size || mover.bound_height > world.icon_size) && !footprint_fits(mover, to))
		log_mapping("exterior: refused [global.log_info_line(mover)] ([mover.bound_width]x[mover.bound_height] px) a step onto z[to.z] [to.x],[to.y]: its footprint would straddle a seam")
		return EXTERIOR_STEP_REFUSED
	// Most steps on a deck: both inside its own cells.
	if(from.z == to.z && to.x > 1 && to.x < world.maxx && to.y > 1 && to.y < world.maxy && fixed_level(from.z))
		return null
	var/list/cf /*: list(num) */ = canonical_of(from)
	if(!cf)
		return null
	var/step_dir = direct || get_dir(from, to)
	var/plain = from.z == to.z && get_step(from, step_dir) == to && IS_CARDINAL(step_dir)
	if(!plain)
		// A move that names a cell outright (a pullee following its puller, an occupant following its seat, a throw, a projectile or a resumed
		// step onto a resolved cell): the route's business only when the two cells touch on one deck; then it is one ordinary step in that
		// canonical direction (a diagonal one is split into cardinal steps by Move(), each resolved here).
		var/list/ct /*: list(num) */ = canonical_of(to)
		if(!ct || ct[3] != cf[3])
			return null
		var/list/delta /*: list(num) */ = cell_delta(cf, ct)
		var/ddx = delta[1]
		var/ddy = delta[2]
		if(max(abs(ddx), abs(ddy)) != 1)
			return null
		if(owner_turf(ct[1], ct[2], ct[3], ct[4]) != to)
			return null // `to` is a seam or a stale cell, not the cell's owner
		var/seam_dir = exterior_dir_of(ddx, ddy)
		if(from.z == to.z && get_step(from, seam_dir) == to)
			return null // a diagonal inside one grid: the ordinary split
		if(departure_refused(mover, from, ct[1], ct[2], ct[4]))
			return EXTERIOR_STEP_REFUSED
		if(IS_CARDINAL(seam_dir))
			note_crossing(mover, from, to, cf, ct, seam_dir)
		return list(to, seam_dir)
	if(!direct)
		direct = get_dir(from, to)
	var/cx = cf[1] + ((direct & EAST) ? 1 : ((direct & WEST) ? -1 : 0))
	var/cy = cf[2] + ((direct & NORTH) ? 1 : ((direct & SOUTH) ? -1 : 0))
	if(departure_refused(mover, from, cx, cy, cf[4]))
		return EXTERIOR_STEP_REFUSED
	var/turf/owner = owner_turf(cx, cy, cf[3], cf[4])
	if(owner == to)
		return null
	if(!owner)
		var/list/page /*: list(num|list(num)|null) */ = cell_page(cx, cy, cf[4])
		if(isobserver(mover))
			log_mapping("exterior: [global.log_info_line(mover)] stops at canonical [cell_text(cf)]: page [wide_text(page[1])],[wide_text(page[2])] is not resident and a ghost leases nothing")
			return EXTERIOR_STEP_REFUSED
		var/datum/exterior_page/P = request_page(page[1], page[2], "[exterior_mover_kind(mover)] of [global.log_info_line(mover)]", cf[3])
		if(P && P.state == EXTERIOR_PAGE_RESIDENT)
			owner = owner_turf(cx, cy, cf[3], cf[4])
	if(!owner)
		keep_pending(mover, from, direct, cx, cy, cf[3], cf[4])
		return EXTERIOR_STEP_REFUSED
	note_crossing(mover, from, owner, cf, list(cx, cy, cf[3], cf[4]), direct)
	return list(owner, direct)

/// A step (or a seam catch, `direct` 0) waiting for the page of canonical cell cx, cy of deck `deck` in frame `frame`.
/datum/exterior_route/proc/keep_pending(atom/movable/mover, turf/from, direct as num, cx as num, cy as num, deck = 1 as num, frame = 0 as num) as null
	var/list/page /*: list(num|list(num)|null) */ = cell_page(cx, cy, frame)
	var/key = exterior_page_key(page[1], page[2], deck)
	var/mover_h = handle_of(mover)
	for(var/list/row as anything in pending)
		if(row[1] == mover_h)
			LAZYREMOVE(pending, list(row)) // one kept move per mover: the latest
			break
	var/list/kept /*: list(num|text) */ = list(mover_h, handle_of(from), direct, TIME_NOW(FALSE, src), key, cx, cy, deck, frame)
	LAZYADD(pending, list(kept))
	GLOB.exterior_refusals++
	log_mapping("exterior: [exterior_mover_kind(mover)] [global.log_info_line(mover)] waits at canonical [cell_text(list(cx, cy, deck, frame))] for page [key] ([direct ? dir2text(direct) : "seam catch"]); refusal [GLOB.exterior_refusals], [length(pending)] waiting")

/// Resumes every kept move whose page is now resident, with its original origin and direction: a mover that is no longer where it was is
/// dropped (its move happened some other way), as is one kept past EXTERIOR_PENDING_TIMEOUT. Returns how many resumed.
/datum/exterior_route/proc/resume_pending() as num
	. = 0
	for(var/list/row as anything in pending?.Copy())
		var/atom/movable/mover = handle_get(row[1])
		var/turf/from = handle_get(row[2])
		var/turf/owner = owner_turf(row[6], row[7], row[8], row[9])
		if(!mover || QDELETED(mover) || mover.loc != from)
			LAZYREMOVE(pending, list(row))
			log_mapping("exterior: dropped a kept move for page [row[5]]: its mover is gone or moved")
			continue
		if(!owner)
			if(TIME_NOW(FALSE, src) - row[4] > EXTERIOR_PENDING_TIMEOUT)
				LAZYREMOVE(pending, list(row))
				log_mapping("exterior: dropped [global.log_info_line(mover)]'s kept move for page [row[5]] after [EXTERIOR_PENDING_TIMEOUT / 10] s")
			continue
		LAZYREMOVE(pending, list(row))
		GLOB.exterior_resumptions++
		.++
		log_mapping("exterior: resumes [exterior_mover_kind(mover)] [global.log_info_line(mover)]'s kept [row[3] ? dir2text(row[3]) : "seam catch"] into page [row[5]]; resumption [GLOB.exterior_resumptions]")
		if(row[3])
			step(mover, row[3])
		else
			mover.forceMove(owner)

/// /turf/space/Entered()'s catch (exterior_seam_catch()).
/datum/exterior_route/proc/catch_on_seam(turf/T, atom/movable/A) as num
	if(T.x > 1 && T.x < world.maxx && T.y > 1 && T.y < world.maxy && fixed_level(T.z))
		return FALSE
	if(!atom_rules_of(A).simulated)
		return FALSE
	var/list/c /*: list(num) */ = canonical_of(T)
	if(!c)
		return FALSE
	var/turf/owner = owner_turf(c[1], c[2], c[3], c[4])
	if(owner == T)
		return FALSE
	var/datum/exterior_page/here = page_on(T)
	if(here && (here.state == EXTERIOR_PAGE_SAVING || here.state == EXTERIOR_PAGE_RESTORING) && cell_index(here, T))
		// A cell of a page being saved or restored: a save sets what reaches it aside late (save_done(); protected things go to the deck),
		// a restore owns what it places. Neither is a step to keep nor a reason to ask for the page back.
		if(here.state == EXTERIOR_PAGE_SAVING)
			log_mapping("exterior: [global.log_info_line(A)] reached page [here.key] while it is being saved: it is set aside with the page")
		return FALSE
	GLOB.exterior_seam_catches++
	if(!owner)
		var/list/page /*: list(num|list(num)|null) */ = cell_page(c[1], c[2], c[4])
		var/datum/exterior_page/P = request_page(page[1], page[2], "seam catch of [global.log_info_line(A)]", c[3])
		if(P && P.state == EXTERIOR_PAGE_RESIDENT)
			owner = owner_turf(c[1], c[2], c[3], c[4])
	log_mapping("exterior: [exterior_mover_kind(A)] [global.log_info_line(A)] was put on a seam at z[T.z] [T.x],[T.y] (canonical [cell_text(c)]); [owner ? "moved to its cell" : "kept until its page is resident"]; catch [GLOB.exterior_seam_catches]")
	if(owner)
		A.forceMove(owner)
	else
		keep_pending(A, T, 0, c[1], c[2], c[3], c[4])
	return TRUE

/// exterior_click_refusal() for a turf T of this route.
/datum/exterior_route/proc/click_refusal(mob/actor, turf/T, arrived as num) as text|null
	if(actor && !SSmapping.same_space(actor, T))
		return "the clicker is in another space"
	if(fixed_level(T.z))
		return null
	var/datum/exterior_page/P = page_on(T)
	if(!P)
		return "backing storage no page holds (a released slot)"
	if(P.state != EXTERIOR_PAGE_RESIDENT)
		return "page [P.key] is still loading"
	if(P.lease.incarnation != relation_slot_generation(P.lease.z, P.lease.slot))
		return "page [P.key]'s slot moved on to another incarnation"
	if(arrived < P.leased_at + EXTERIOR_CLICK_SETTLE)
		return "page [P.key] (incarnation [P.lease.incarnation]) was leased at [P.leased_at], within [EXTERIOR_CLICK_SETTLE / 10] s of the click at [arrived]: the client may still show the slot's previous occupant"
	var/list/c /*: list(num) */ = canonical_of(T)
	if(c && owner_turf(c[1], c[2], c[3], c[4]) != T)
		return "a seam is not a place"
	return null

// ---- Pages ----

/// Page px, py of deck `deck`: resident or loading, leased now if it is not (a vacuum page at once; the platform's page loads its template).
/// Null when it was refused (the budget is spent even after evicting what nothing pins, the allocator has no slot, or its coordinates are past
/// the exact range; the first two are asked again when a page frees, retry_refused()) or its restore was undone (a fault): the caller keeps its
/// move. A page being saved is returned as it is (not resident: the move waits) and is restored from that save once it ends.
/datum/exterior_route/proc/request_page(page_x /*: num|list(num)|null */, page_y /*: num|list(num)|null */, why as text, deck = 1 as num) as /datum/exterior_page
	var/started = TICK_USAGE
	. = take_page(page_x, page_y, why, deck)
	note_slice(TICK_USAGE_TO_MS(started), 5) // what the request cost its caller's step (a nested request for a joined page is counted in it too)

/// request_page()'s body.
/datum/exterior_route/proc/take_page(page_x /*: num|list(num)|null */, page_y /*: num|list(num)|null */, why as text, deck = 1 as num) as /datum/exterior_page
	var/limit = coord_refusal(page_x, page_y)
	if(limit)
		GLOB.exterior_coord_refusals++
		log_mapping("exterior: page [islist(page_x) ? jointext(page_x, ":") : page_x],[islist(page_y) ? jointext(page_y, ":") : page_y],[deck] refused for [why]: [limit]; coordinate refusal [GLOB.exterior_coord_refusals]")
		return null
	page_x = wide_norm(page_x)
	page_y = wide_norm(page_y)
	var/datum/exterior_page/P = page_at(page_x, page_y, deck)
	if(P)
		if(P.state == EXTERIOR_PAGE_SAVING && !P.wanted_back)
			P.wanted_back = why
			log_mapping("exterior: page [P.key] is asked for ([why]) while it is being saved: it waits, and is restored from that save once the save ends")
		return P
	var/key = exterior_page_key(page_x, page_y, deck)
	if(deck < 1 || deck > length(decks))
		log_mapping("exterior: page [key] refused for [why]: the route has no deck [deck]")
		return null
	// Back-pressure: with too many saves that could not be written, nothing new is made or read (mapping_exterior_disk.dm).
	var/pressure = disk_pressure_refusal(key)
	if(pressure)
		GLOB.exterior_disk_backpressure++
		note_refused(page_x, page_y, deck, why)
		log_mapping("exterior: page [key] refused for [why]: [pressure]; asked again when writes succeed; back-pressure refusal [GLOB.exterior_disk_backpressure]")
		return null
	// A save that left with a joined group comes back with it: room for all of them, or none (mapping_streaming.dm).
	var/need = 1
	for(var/member in save_of(key)?.group)
		if(member != key && !page_handles?[member])
			need++
	while(length(pages) + need > resident_budget)
		if(!make_room("page [key] for [why]"))
			break
	if(length(pages) + need > resident_budget)
		// The budget is full and nothing could leave at once (every page pinned, or the evicted page's save runs as a job): the caller's move waits.
		GLOB.exterior_budget_refusals++
		note_refused(page_x, page_y, deck, why)
		log_mapping("exterior: page [key] refused for [why]: [length(pages)] page(s) resident, [need] needed, budget [resident_budget]; asked again when a page frees; budget refusal [GLOB.exterior_budget_refusals]")
		return null
	var/list/framed /*: list(num) */ = frame_of_page(page_x, page_y)
	P = new /datum/exterior_page(page_x, page_y, deck, framed[1], framed[2], framed[3])
	var/list/prefer /*: list(num) */ = preferred_slot(page_x, page_y, deck)
	// With loads as jobs the allocator never grows the world in this step: a level it must build is built as a job and the request waits.
	var/datum/exterior_route/waiter = sync_loads ? null : src
	var/what_lease = "lease a backing slot for page [P.key] ([why])"
	var/lease_started = trace_begin(what_lease)
	var/datum/backing_lease/lease = SSmapping.lease_backing_slot(purpose, page_size + 2, backing_budget, P, P.key, prefer[1], prefer[2], prefer[3], waiter)
	trace_end(what_lease, lease_started)
	if(!lease && waiter && SSmapping.backing_builds_count(purpose))
		GLOB.exterior_build_waits++
		note_refused(page_x, page_y, deck, why)
		log_mapping("exterior: page [P.key] waits for [why]: a backing level is being built; asked again once it is ready; build wait [GLOB.exterior_build_waits]")
		lifeform_end(P, END_SCOPE) // never registered: it ends with this request
		return null
	if(!lease && make_room("a backing slot for page [P.key] ([why])"))
		lease = SSmapping.lease_backing_slot(purpose, page_size + 2, backing_budget, P, P.key, prefer[1], prefer[2], prefer[3], waiter)
	if(!lease)
		note_refused(page_x, page_y, deck, why)
		log_mapping("exterior: page [P.key] refused for [why]: no backing slot within the budget of [backing_budget] level(s); asked again when a page frees")
		lifeform_end(P, END_SCOPE) // never registered: it ends with this request
		return null
	rel_set(P, nameof(/datum/exterior_page::lease), lease)
	rel_add(src, nameof(pages), P)
	STAMP(P, leased_at, CLOCK_WORLD)
	if(waiter)
		SSmapping.prebuild_backing_level(purpose, page_size + 2, backing_budget, prebuild_free_slots, "ahead of the route of [space_id]")
	var/lease_ms = TICK_USAGE_TO_MS(lease_started)
	var/what_admit = "admit page [P.key] at z[lease.z] slot [lease.slot]"
	var/admit_started = trace_begin(what_admit)
	if(!page_handles)
		page_handles = alist()
	if(!slot_pages)
		slot_pages = alist()
	page_handles[P.key] = handle_of(P)
	slot_pages[lease.z * EXTERIOR_SLOT_KEY + lease.slot] = handle_of(P)
	register_level(lease.z)
	// The slot is vacuum: a fresh pool level is, and a released slot was left so (release_backing_slot()).
	var/scrubbed = 0
	for(var/turf/T as anything in block(lease.x, lease.y, lease.z, lease.x + lease.span - 1, lease.y + lease.span - 1, lease.z))
		if(!istype(T, /turf/space))
			T.ChangeTurf(/turf/space)
			scrubbed++
	var/is_platform = platform_mappath && deck == 1 && isnum(page_x) && isnum(page_y) && page_x == page_coord(platform_x) && page_y == page_coord(platform_y)
	log_mapping("exterior: page [P.key] leased for [why] at z[lease.z] slot [lease.slot] incarnation [lease.incarnation][P.frame ? " (far frame [P.frame], local page [P.lx],[P.ly])" : ""][scrubbed ? ", [scrubbed] turf(s) made vacuum" : ""][is_platform ? ", the platform's page" : ""]; [length(pages)] page(s)")
	if(is_platform)
		P.platform = TRUE
		LAZYADD(P.leases, "platform")
		STAMP(P, needed_at, FALSE)
		load_platform(P)
		pages_changed(P)
	else
		admit_page(P, why) // restored from its save, made from its seed, or vacuum at once (mapping_streaming.dm)
	trace_end(what_admit, admit_started)
	var/admit_ms = TICK_USAGE_TO_MS(admit_started)
	if(lease_ms + admit_ms >= EXTERIOR_SLOW_STEP_MS)
		log_mapping("exterior: SLOW request of page [P.key] for [why]: lease and slot [round(lease_ms, 0.01)] ms, vacuum scrub, registration and admission [round(admit_ms, 0.01)] ms")
	return page_at(page_x, page_y, deck) // null when its restore faulted and was undone

/// The slot a new page would best take. Over or under its own page of the deck below or above (a leased partner) first, so the air can link
/// their levels (vertical_links()): the slot the published link puts over the partner's, or, with no link yet, the partner's slot number on
/// another level (never the partner's own level, which cannot link to itself). Else beside a resident canonical neighbour's slot of the same
/// deck on the same level, so what a client sees past a ring is that neighbour where the level allows. list(z, slot, z to avoid): z 0 with a
/// slot is that slot on any level but the avoided one (0, 0, 0 for none).
/datum/exterior_route/proc/preferred_slot(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck = 1 as num) as /list /*returns: list(num)*/
	for(var/dd in list(-1, 1))
		var/datum/exterior_page/V = page_at(page_x, page_y, deck + dd)
		if(!V?.lease)
			continue
		var/list/links /*: list(num) */ = vertical_now || list()
		for(var/i in 0 to length(links) / 4 - 1)
			var/from_z = dd < 0 ? links[i * 4 + 1] : links[i * 4 + 2]
			if(from_z != V.lease.z)
				continue
			var/sign = dd < 0 ? 1 : -1
			var/to_z = dd < 0 ? links[i * 4 + 2] : links[i * 4 + 1]
			var/datum/backing_level/level = SSmapping.backing_level_of(to_z)
			var/tx = V.lease.x + sign * links[i * 4 + 3]
			var/ty = V.lease.y + sign * links[i * 4 + 4]
			var/slot = level ? relation_slot_index(tx, ty, to_z) : 0
			if(slot && level.slot_x(slot) == tx && level.slot_y(slot) == ty)
				return list(to_z, slot, V.lease.z)
		return list(0, V.lease.slot, V.lease.z)
	for(var/offset in list(list(-1, 0), list(1, 0), list(0, -1), list(0, 1)))
		var/list/d /*: list(num) */ = offset
		var/datum/exterior_page/N = page_at(wide_add(page_x, d[1]), wide_add(page_y, d[2]), deck)
		if(!N?.lease)
			continue
		var/datum/backing_level/level = SSmapping.backing_level_of(N.lease.z)
		if(!level)
			continue
		var/col = (N.lease.slot - 1) % level.cols - d[1]
		var/row = round((N.lease.slot - 1) / level.cols) - d[2]
		if(col < 0 || row < 0 || col >= level.cols || row >= level.rows)
			continue
		return list(level.z, row * level.cols + col + 1, 0)
	return list(0, 0, 0)

/// Rewrites GLOB.exterior_page_frames from the resident pages (the map feed's view across a seam reads it).
/datum/exterior_route/proc/publish_frames() as null
	var/list/frames /*: list(num) */ = GLOB.exterior_page_frames
	frames.Cut()
	for(var/datum/exterior_page/P as anything in pages)
		if(P.state != EXTERIOR_PAGE_RESIDENT || !P.lease)
			continue
		frames.Add(frame_row(P))
	for(var/list/row as anything in placed)
		frames.Add(placed_frame_row(row))

/// Page P's row of GLOB.exterior_page_frames (EXTERIOR_FRAME_STRIDE numbers): backing z, ring corner x, y, span, its first cell's canonical x, y
/// in its own frame, deck, incarnation, deck level, then its frame's base page x and y as wide limbs (high, mid, low each; 0, 0, 0 in frame 0).
/// Every number is exact in a float: the local cell is below 2^23, a limb below WIDE_HIGH_MAX or WIDE_LIMB. The reader (the runtime's seam
/// window, runtime/crates/bworld/src/mapnet/seam.rs) gets the first cell's canonical cell at any distance as base * page_size + local with wide
/// integers, so no float ever carries an absolute far coordinate.
/datum/exterior_route/proc/frame_row(datum/exterior_page/P) as /list /*returns: list(num)*/
	var/list/corner /*: list(num) */ = page_corner(P)
	var/list/base /*: list(num|list(num)) */ = frame_base(P.frame)
	var/list/bx /*: list(num) */ = wide_limbs(base[1])
	var/list/by /*: list(num) */ = wide_limbs(base[2])
	return list(P.lease.z, P.lease.x, P.lease.y, P.lease.span, corner[1], corner[2], P.deck, P.lease.incarnation, decks[P.deck], bx[1], bx[2], bx[3], by[1], by[2], by[3])

/// The resident pages changed (`P` became resident; `beside`: the live cells that were across the seams of a page just released): the frames
/// the map feed reads, the seam connection the fields and the sight walk read, the light reaches that cross (or crossed) a seam that changed
/// (the glowing lights whose reach holds a cell either side walk it again at the next lighting step, client_glow_reconsider(), as after an
/// opacity change: a lamp beside the seam lights the page that came and stops lighting the one that left), the vertical links and open space
/// between pages one deck over another (refresh_vertical()), and the starlight of those cells.
/datum/exterior_route/proc/pages_changed(datum/exterior_page/P = null, list/beside /*: list(/turf) */ = null) as null
	var/started = TICK_USAGE
	publish_frames()
	var/frames_ms = TICK_USAGE_TO_MS(started)
	var/part = TICK_USAGE
	refresh_vertical()
	var/vertical_ms = TICK_USAGE_TO_MS(part)
	var/list/cells /*: list(/turf) */ = beside ? beside.Copy() : list()
	if(P)
		cells |= seam_neighbours(P)
		cells |= page_rim(P)
	part = TICK_USAGE
	queue_rim(cells)
	var/ms = TICK_USAGE_TO_MS(started)
	if(ms >= EXTERIOR_SLOW_STEP_MS)
		GLOB.exterior_slow_page_changes++
		log_mapping("exterior: SLOW change of the resident pages[P ? " (page [P.key])" : ""]: [round(ms, 0.01)] ms (frames [round(frames_ms, 0.01)], vertical [round(vertical_ms, 0.01)], seams, glow and starlight of [length(cells)] cell(s) [rim_working ? "queued" : "at once"] [round(TICK_USAGE_TO_MS(part), 0.01)]); slow change [GLOB.exterior_slow_page_changes]")

/// The work at the rim of a change of the resident pages: the seam connection (its pairs gathered a few pages a slice, then publish_seams() in one verdigris call: the grids' dock) and, for
/// each cell in `cells`, its glow (client_glow_reconsider()) and a space cell's starlight (turf.update_starlight(): a cell beside a simulated one,
/// through the seams, glows). At once with sync_loads or before the kernel runs; else a job: the seam pairs (about 1 ms a page), then the cells in
/// EXTERIOR_SLICE_MS slices (about a hundred cells a page: 20-75 ms in one step on the loaded test machine). The frames are published before
/// (the map feed and canonical_of() read them at once); until the seams are published gas, heat, power and pipes do not cross the new seam, and
/// a lamp beside it lights the new page at its next glow step. One job at a time; cells queued meanwhile join it.
/datum/exterior_route/proc/queue_rim(list/cells /*: list(/turf) */) as null
	rim_seams_due = TRUE
	rim_seam_links = null // the pages changed: what was gathered may name a page that left or miss one that came
	for(var/turf/T as anything in cells)
		LAZYOR(rim_due, T)
		if(istype(T, /turf/space))
			LAZYOR(rim_starlight_due, T)
	if(rim_working)
		return
	if(sync_loads || !Kernel.processing)
		rim_slices = 0
		while(rim_slice(1))
			continue
		return
	rim_working = TRUE
	rim_slices = 0
	job_cursor(src, PROC_REF(rim_slice), 1, PROC_REF(rim_done), FALSE, null, 10)

/// One slice of the rim work (cursor: always 1, a job_cursor() cursor must be true): the seam connection alone, or the next cells until EXTERIOR_SLICE_MS is spent. Null when done.
/datum/exterior_route/proc/rim_slice(cursor) as num|null
	var/started = trace_begin("rim slice [rim_slices + 1] ([rim_seams_due ? "seams from page [rim_seam_next || 1] of [length(pages)]" : "[LAZYLEN(rim_due)] glow, [LAZYLEN(rim_starlight_due)] starlight cell(s) due"])")
	var/what = "seams"
	var/units = 0
	if(rim_seams_due)
		// The seam pairs page by page (each page's four edges look up its neighbours: about 1 ms a page), published in one call once all are in.
		if(!rim_seam_links)
			rim_seam_links = list()
			rim_seam_next = 1
		var/count = length(pages)
		while(rim_seam_next <= count)
			var/datum/exterior_page/P = pages[rim_seam_next]
			rim_seam_next++
			units++
			if(live)
				seam_links_of(P, rim_seam_links)
			if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
				break
		if(rim_seam_next > count)
			rim_seams_due = FALSE
			var/list/links /*: list(num) */ = rim_seam_links
			rim_seam_links = null
			what = "seams, published"
			units++ // the publish itself is work of its own
			publish_seams(links)
		else
			what = "seams, page [rim_seam_next - 1] of [count] gathered"
	else if(LAZYLEN(rim_due))
		// Every cell's glow first, then the starlight (the order pages_changed() always had: a glow walk reads the lights as they were).
		what = "glow"
		var/list/redraw /*: list(/turf) */ = list()
		while(LAZYLEN(rim_due))
			var/turf/T = rim_due[length(rim_due)]
			rim_due.len--
			units++
			client_glow_reconsider(T)
			redraw += T
			if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
				break
		// The corner gradients either side of the seams that changed: a tile there reads its neighbours through the seam connection just published
		// (verdigris corners.rs), so it is drawn again even when no sample changed (a lit deck edge meeting a page that came or went).
		corner_layer_queue(redraw)
		what = "glow, [length(redraw)] corner tile(s) queued for a redraw"
	else
		what = "starlight"
		var/starlight = CONFIG_GET(number/starlight)
		while(LAZYLEN(rim_starlight_due))
			var/turf/space/S = rim_starlight_due[length(rim_starlight_due)]
			rim_starlight_due.len--
			units++
			if(starlight && istype(S))
				S.update_starlight()
			if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
				break
	var/ms = TICK_USAGE_TO_MS(started)
	note_slice(ms, 4, units)
	rim_slices++
	if(rim_slices == EXTERIOR_RIM_SPIN_SLICES)
		// Tracing: the rim work of one change is a few dozen slices; this many says something keeps queueing it or a step makes no progress.
		log_mapping("exterior: the rim work has spun [rim_slices] slices[rim_working ? " as a job" : " at once"]: seams due [rim_seams_due] (page [rim_seam_next] of [length(pages)]), [LAZYLEN(rim_due)] glow and [LAZYLEN(rim_starlight_due)] starlight cell(s) due; last slice [what]")
	if(ms >= EXTERIOR_SLOW_STEP_MS)
		log_mapping("exterior: SLOW rim slice ([what]): [round(ms, 0.01)] ms for one step of [units] unit(s); [LAZYLEN(rim_due)] glow and [LAZYLEN(rim_starlight_due)] starlight cell(s) still due")
	return (rim_seams_due || LAZYLEN(rim_due) || LAZYLEN(rim_starlight_due)) ? cursor : null

/// The rim job finished: work queued while its last slice ran starts it again.
/datum/exterior_route/proc/rim_done(cursor) as null
	rim_working = FALSE
	if(rim_seams_due || LAZYLEN(rim_due) || LAZYLEN(rim_starlight_due))
		queue_rim(list())

/// Up and down between pages after the resident pages changed. The air's vertical links follow vertical_links() (pushed through
/// SSair.push_z_links() when they changed, which reads them back from SSmapping.route_z_links()), and the open turfs of every page whose page
/// below came or went show what is below now (turf.z_transparency_refresh()). GetAbove()/GetBelow() are untouched: they read the deck links,
/// and a backing level has none.
/datum/exterior_route/proc/refresh_vertical() as null
	if(length(decks) < 2)
		return
	var/list/links /*: list(num) */ = vertical_links()
	var/key = jointext(links, ",")
	if(key != jointext(vertical_now || list(), ","))
		vertical_now = links
		log_mapping("exterior: vertical links between page levels now [key || "none"] (lower z, upper z, dx, dy a link); the air relinks")
		var/what = "push the air's vertical links to verdigris"
		var/traced = trace_begin(what)
		SSair?.push_z_links()
		trace_end(what, traced)
	for(var/datum/exterior_page/P as anything in pages)
		if(P.state != EXTERIOR_PAGE_RESIDENT || !P.lease || P.deck < 2)
			continue
		var/datum/exterior_page/B = page_at(P.px, P.py, P.deck - 1)
		var/below = (B && B.state == EXTERIOR_PAGE_RESIDENT && B.lease) ? "[B.lease.z]:[B.lease.slot]:[B.lease.incarnation]" : ""
		if(below == P.shown_below)
			continue
		P.shown_below = below
		var/shown = 0
		for(var/turf/T as anything in block(P.lease.x, P.lease.y, P.lease.z, P.lease.x + P.lease.span - 1, P.lease.y + P.lease.span - 1, P.lease.z))
			if(T.z_transparency)
				T.z_transparency_refresh()
				shown++
		log_mapping("exterior: page [P.key] shows [below ? "page [B.key] below (z[B.lease.z] slot [B.lease.slot])" : "nothing below (its page is not resident)"] through [shown] open turf(s)")

/// The vertical links that carry the route's pages one deck over another between their backing levels: list(lower z, upper z, dx, dy, ...), the
/// shift taking a cell of the lower level to the cell over it. The air's table links a level as a whole (one link up, one down:
/// vg_set_z_link_table()), so a pair of levels is linked only where that is right for every slot of both: each page on either level meets,
/// at the pair's shift, its own canonical page one deck over, or a free slot (vacuum). A pair that is not (and two pages on one level, which
/// cannot link to itself) is left to the vertical seam links (add_vertical_seam_links(): cell by cell, published with the seams) and logged; a
/// new page prefers the slot over its partner (preferred_slot()), so most pairs line up and take the cheaper level-wide link.
/datum/exterior_route/proc/vertical_links() as /list /*returns: list(num)*/
	. = list()
	var/list/out /*: list(num) */ = .
	var/alist/linked_up = alist()
	var/alist/linked_down = alist()
	for(var/datum/exterior_page/P as anything in pages)
		if(P.state != EXTERIOR_PAGE_RESIDENT || !P.lease || P.deck >= length(decks))
			continue
		var/datum/exterior_page/Q = page_at(P.px, P.py, P.deck + 1)
		if(!Q || Q.state != EXTERIOR_PAGE_RESIDENT || !Q.lease || Q.lease.z == P.lease.z || linked_up[P.lease.z] || linked_down[Q.lease.z])
			continue
		var/dx = Q.lease.x - P.lease.x
		var/dy = Q.lease.y - P.lease.y
		var/refusal /*: text|null */ = vertical_pair_refusal(P.lease.z, Q.lease.z, dx, dy)
		if(refusal)
			log_mapping("exterior: pages [P.key] and [Q.key] are one deck apart on z[P.lease.z] and z[Q.lease.z], not linked level-wide for the air ([refusal]): the vertical seam links join their cells")
			continue
		linked_up[P.lease.z] = TRUE
		linked_down[Q.lease.z] = TRUE
		out.Add(P.lease.z, Q.lease.z, dx, dy)

/// Why levels `lower` and `upper` cannot be linked level-wide at shift dx, dy (vertical_links()), or null when every leased slot of either meets
/// its own page one deck over, or a free slot, there.
/datum/exterior_route/proc/vertical_pair_refusal(lower as num, upper as num, dx as num, dy as num) as text|null
	for(var/datum/exterior_page/G as anything in pages)
		if(!G.lease || (G.lease.z != lower && G.lease.z != upper))
			continue
		var/up = G.lease.z == lower
		var/to_z = up ? upper : lower
		var/turf/at = locate(G.lease.x + (up ? dx : -dx), G.lease.y + (up ? dy : -dy), to_z)
		var/datum/backing_level/level = SSmapping.backing_level_of(to_z)
		var/slot = at ? relation_slot_index(at.x, at.y, at.z) : 0
		if(!level || !slot || level.slot_x(slot) != at.x || level.slot_y(slot) != at.y)
			return "page [G.key]'s slot has no slot of z[to_z] over it"
		if(!level.holders[slot])
			continue // a free slot: vacuum
		var/datum/exterior_page/H = page_on(at)
		if(!H || H != page_at(G.px, G.py, G.deck + (up ? 1 : -1)))
			return "page [G.key] would meet [H ? "page [H.key]" : "another holder's slot"]"
	return null

/// The live cells of page P along its four sides (canonical rim).
/datum/exterior_route/proc/page_rim(datum/exterior_page/P) as /list /*returns: list(/turf)*/
	. = list()
	var/list/rim /*: list(/turf) */ = .
	var/list/corner /*: list(num) */ = page_corner(P)
	var/x0 = corner[1]
	var/y0 = corner[2]
	for(var/i in 0 to page_size - 1)
		for(var/list/at /*: list(num) */ as anything in list(list(x0 + i, y0), list(x0 + i, y0 + page_size - 1), list(x0, y0 + i), list(x0 + page_size - 1, y0 + i)))
			var/turf/T = owner_turf(at[1], at[2], P.deck, P.frame)
			if(T)
				rim |= T

/// The live cells across page P's seams: the canonical neighbours of its rim that another page or the deck holds.
/datum/exterior_route/proc/seam_neighbours(datum/exterior_page/P) as /list /*returns: list(/turf)*/
	. = list()
	var/list/found /*: list(/turf) */ = .
	var/list/corner /*: list(num) */ = page_corner(P)
	var/x0 = corner[1]
	var/y0 = corner[2]
	var/x1 = x0 + page_size - 1
	var/y1 = y0 + page_size - 1
	for(var/cx in x0 - 1 to x1 + 1)
		for(var/cy in y0 - 1 to y1 + 1)
			if(cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1)
				continue
			var/turf/T = owner_turf(cx, cy, P.deck, P.frame)
			if(T)
				found |= T

/// Every pair of live cells that are canonical neighbours across a seam, as verdigris's flat seam list (vg_set_seam_links(): x, y, z, face,
/// peer x, y, z, peer face a pair). Each pair once: a page-to-deck pair from the page's side, a page-to-page pair from the west or south page.
/// And every unpaired page edge (a page cell whose canonical neighbour no resident page holds) once, from its page, peer 0, 0, 0, 0. And every
/// vertical pair the level-wide air link cannot carry (add_vertical_seam_links()) once, from its lower page, UP with the peer's DOWN.
/datum/exterior_route/proc/seam_links() as /list /*returns: list(num)*/
	. = list()
	for(var/datum/exterior_page/P as anything in pages)
		seam_links_of(P, .)

/// The seam pairs of seam_links() that page P publishes (its four edges, and its vertical pairs: add_vertical_seam_links()), added to `links`;
/// none while P is not resident.
/datum/exterior_route/proc/seam_links_of(datum/exterior_page/P, list/links /*: list(num) */) as null
	if(P.state == EXTERIOR_PAGE_RESIDENT && P.lease)
		var/list/corner /*: list(num) */ = page_corner(P)
		var/x0 = corner[1]
		var/y0 = corner[2]
		for(var/i in 0 to page_size - 1)
			add_seam_link(links, P.deck, x0 + i, y0, SOUTH, P.frame)
			add_seam_link(links, P.deck, x0 + i, y0 + page_size - 1, NORTH, P.frame)
			add_seam_link(links, P.deck, x0, y0 + i, WEST, P.frame)
			add_seam_link(links, P.deck, x0 + page_size - 1, y0 + i, EAST, P.frame)
		add_vertical_seam_links(P, links)

/// The vertical seam pairs page P publishes (from the lower page of each pair): every cell of P joined UP to the cell over it on its page one
/// deck up (that cell's DOWN back), when that page is resident and the level-wide air link cannot carry the pair (vertical_links(): the two
/// pages on one backing level, which a level cannot link to itself, or a level pair already linked at another shift or refused). A pair the
/// level-wide link carries is left to it (vertical_link_covers()). Air still crosses only through the upper cell's open floor (verdigris reads
/// its DOWN face mask on the port as on a z link). A page with no resident page over it publishes nothing up: its cells keep what the z links
/// give (a free slot or nothing).
/datum/exterior_route/proc/add_vertical_seam_links(datum/exterior_page/P, list/links /*: list(num) */) as null
	if(P.deck >= length(decks))
		return
	var/datum/exterior_page/Q = page_at(P.px, P.py, P.deck + 1)
	if(!Q || Q.state != EXTERIOR_PAGE_RESIDENT || !Q.lease || vertical_link_covers(P, Q))
		return
	var/list/corner /*: list(num) */ = page_corner(P)
	var/turf/low = owner_turf(corner[1], corner[2], P.deck, P.frame)
	var/turf/high = owner_turf(corner[1], corner[2], Q.deck, Q.frame)
	if(!low || !high || page_on(low) != P || page_on(high) != Q)
		log_mapping("exterior: pages [P.key] and [Q.key] are one deck apart but their first cells do not resolve to them (low [low ? "[low.x],[low.y],[low.z]" : "none"], high [high ? "[high.x],[high.y],[high.z]" : "none"]): no vertical seam link")
		return
	var/lx = low.x
	var/ly = low.y
	var/lz = low.z
	var/hx = high.x
	var/hy = high.y
	var/hz = high.z
	for(var/j in 0 to page_size - 1)
		for(var/i in 0 to page_size - 1)
			links.Add(lx + i, ly + j, lz, UP, hx + i, hy + j, hz, DOWN)

/// Whether the level-wide air link (vertical_now, vertical_links()) joins page P's level to page Q's (one deck over P) at exactly the shift
/// that puts Q's slot over P's: then every cell of P already meets its cell of Q and no vertical seam link is published for them.
/datum/exterior_route/proc/vertical_link_covers(datum/exterior_page/P, datum/exterior_page/Q) as num
	var/list/now /*: list(num) */ = vertical_now
	if(!length(now) || P.lease.z == Q.lease.z)
		return FALSE
	var/dx = Q.lease.x - P.lease.x
	var/dy = Q.lease.y - P.lease.y
	for(var/i in 0 to length(now) / 4 - 1)
		if(now[i * 4 + 1] == P.lease.z && now[i * 4 + 2] == Q.lease.z && now[i * 4 + 3] == dx && now[i * 4 + 4] == dy)
			return TRUE
	return FALSE

/// One seam link of seam_links(): canonical cell cx, cy of `deck` (a page's edge cell) and its neighbour across `dir`. Both live: the pair.
/// The neighbour not live (its page is not resident): the edge unpaired, peer 0, 0, 0, 0. Unpaired, the walks that read verdigris's seam window
/// (a light's reach, sight, EMP, radiation) stop at the edge as at any page that is not resident, where with no link they read the slot's ring
/// and the next slot's storage (another page's cells, or junk); the fields vent it to vacuum, as its ring did.
/datum/exterior_route/proc/add_seam_link(list/links /*: list(num) */, deck as num, cx as num, cy as num, dir as num, frame = 0 as num) as null
	var/nx = cx + ((dir & EAST) ? 1 : ((dir & WEST) ? -1 : 0))
	var/ny = cy + ((dir & NORTH) ? 1 : ((dir & SOUTH) ? -1 : 0))
	var/turf/far = owner_turf(nx, ny, deck, frame)
	if(far && !cell_owned(nx, ny, deck, frame) && (dir & (SOUTH|WEST)))
		return // a pair of two pages: published from its west or south page only
	var/turf/near = owner_turf(cx, cy, deck, frame)
	if(!near)
		return
	if(!far)
		links.Add(near.x, near.y, near.z, dir, 0, 0, 0, 0)
		return
	if(get_step(near, dir) == far)
		return
	links.Add(near.x, near.y, near.z, dir, far.x, far.y, far.z, turn(dir, 180))

/// Publishes the route's seam connection to the fields (gas, heat, power, pipes): every pair of seam_links(), replacing the last set; an empty
/// set (a stopped route, no page beside a live cell) removes it. A face another connection holds (a ship docked at the hull) is left to it and
/// the rest is published (seam_yielded counts those; the residency sweep publishes again until none are). Logged with its counts and
/// revision; a malformed set is refused, logged, and keeps the last set.
/// `links`: the pairs gathered already (rim_slice() gathers them page by page); null gathers them all now.
/datum/exterior_route/proc/publish_seams(list/links /*: list(num) */ = null) as null
	if(!live)
		links = list()
	else if(isnull(links))
		links = seam_links()
	if(!length(links) && !seam_revision)
		return
	var/what = "publish the seam connection of [space_id] in verdigris ([length(links) / EXTERIOR_SEAM_STRIDE] face(s))"
	var/call_started = trace_begin(what)
	var/list/result /*: list(num) */ = vg_set_seam_links(EXTERIOR_SEAM_OWNER, links)
	trace_end(what, call_started)
	var/call_ms = TICK_USAGE_TO_MS(call_started)
	var/faces = length(links) / EXTERIOR_SEAM_STRIDE
	var/open = 0
	var/vertical = 0
	for(var/at in 1 to length(links) step EXTERIOR_SEAM_STRIDE)
		if(!links[at + 4])
			open++
		else if(links[at + 3] & (UP|DOWN))
			vertical++
	var/revision = length(result) ? result[1] : -1
	if(!isnum(revision) || revision < 0)
		log_mapping("exterior: verdigris refused the seam connection of [space_id] ([faces] face(s)): malformed or claiming a face twice; [seam_faces] face(s) at revision [seam_revision] stay")
		return
	var/yielded = length(result) - 1
	var/open_yielded = 0
	var/vertical_yielded = 0
	if(yielded)
		for(var/i in 2 to length(result))
			if(!links[(result[i] - 1) * EXTERIOR_SEAM_STRIDE + 5])
				open_yielded++
			else if(links[(result[i] - 1) * EXTERIOR_SEAM_STRIDE + 4] & (UP|DOWN))
				vertical_yielded++
	if(yielded)
		var/list/said /*: list(text) */ = list()
		for(var/i in 2 to min(length(result), 9))
			var/at = (result[i] - 1) * EXTERIOR_SEAM_STRIDE
			said += "[links[at + 1]],[links[at + 2]],[links[at + 3]] [dir2text(links[at + 4])]"
		log_mapping("exterior: seam connection of [space_id] left [yielded] face(s) to another connection that holds them ([jointext(said, "; ")][yielded > 8 ? "; ..." : ""]); taken back when it is gone")
	else if(seam_yielded)
		log_mapping("exterior: seam connection of [space_id] took back the [seam_yielded] face(s) another connection held")
	seam_yielded = yielded
	seam_revision = faces ? revision : 0
	seam_faces = faces - open - vertical - (yielded - open_yielded - vertical_yielded)
	seam_open_faces = open - open_yielded
	seam_vertical_faces = vertical - vertical_yielded
	log_mapping("exterior: seam connection of [space_id]: [seam_faces] face(s) joined for gas, heat, power and pipes, [seam_vertical_faces] vertical face(s) joining a page to its page one deck up that the level-wide air link cannot carry, [seam_open_faces] unpaired page edge(s) closed to light, sight, EMP and radiation and venting to vacuum, at grid revision [revision] ([round(call_ms, 0.01)] ms in verdigris)")

/// Loads the platform template onto its page: at once with sync_loads, else as a map load job (the page is LOADING and steps into it wait).
/datum/exterior_route/proc/load_platform(datum/exterior_page/P) as null
	if(!platform_template)
		rel_set(src, nameof(platform_template), new /datum/map_template(platform_mappath, platform_name))
	var/turf/corner = locate(P.lease.x + (platform_x - origin - P.lx * page_size) + 1, P.lease.y + (platform_y - origin - P.ly * page_size) + 1, P.lease.z)
	P.state = EXTERIOR_PAGE_LOADING
	if(sync_loads)
		platform_loaded(platform_template.load(corner))
		return
	log_mapping("exterior: loading [platform_name] onto page [P.key] at [global.log_info_line(corner)]")
	platform_template.load_async(corner, FALSE, PROC_REF(platform_loaded), src)

/// The platform load finished (ok: it loaded). The page is resident either way: a failed load leaves vacuum, which is logged.
/datum/exterior_route/proc/platform_loaded(ok as num) as null
	var/datum/exterior_page/P = page_at(page_coord(platform_x), page_coord(platform_y), 1)
	if(!P)
		return
	P.state = EXTERIOR_PAGE_RESIDENT
	log_mapping("exterior: [platform_name] [ok ? "loaded" : "FAILED to load"] on page [P.key] (canonical [platform_x],[platform_y], [platform_template?.width]x[platform_template?.height])")
	if(ok)
		cut_platform_door()
		// A turf replacement inherits the old cell's gas (vacuum here).
		// Seed only the fresh template. Saved pages restore their own air.
		for(var/cx in platform_x to platform_x + platform_template.width - 1)
			for(var/cy in platform_y to platform_y + platform_template.height - 1)
				var/turf/open/floor = owner_turf(cx, cy)
				if(istype(floor, /turf/simulated/floor) && !floor.immutable_atmos && !floor.blocks_air)
					floor.turf_air().copy_from(floor.air_template())
	pages_changed(P)
	if(length(pending))
		after(src, 0, PROC_REF(resume_pending))

/// The platform's room has no door: the workplace bake keeps a template's outer wall a wall (it refuses any perimeter door), so the route cuts
/// one when it loads the platform. On the template's side that faces the anchor deck, the wall cell nearest that side's middle (a tie: the
/// lower or western one) whose inner neighbour is the room's open floor with nothing dense on it and whose outer neighbour is open space
/// becomes that floor with an external airlock facing out. The room has no APC, so the airlock is unpowered like the room: a crowbar forces
/// it, as any derelict's. Logged with its cell; a template with no such cell is logged and left as it is. Returns the airlock, or null.
/datum/exterior_route/proc/cut_platform_door() as /obj/machinery/door/airlock
	var/width = platform_template?.width
	var/height = platform_template?.height
	if(!width || !height)
		log_mapping("exterior: no door cut in [platform_name]: its template has no size")
		return null
	var/to_deck_x = (world.maxx + 1) / 2 - (platform_x + (width - 1) / 2)
	var/to_deck_y = (world.maxy + 1) / 2 - (platform_y + (height - 1) / 2)
	var/facing = abs(to_deck_x) >= abs(to_deck_y) ? (to_deck_x >= 0 ? EAST : WEST) : (to_deck_y >= 0 ? NORTH : SOUTH)
	var/out_x = (facing == EAST) - (facing == WEST)
	var/out_y = (facing == NORTH) - (facing == SOUTH)
	var/span = out_x ? height : width
	var/middle = (span + 1) / 2
	var/turf/chosen
	var/turf/chosen_inner
	var/best = INFINITY
	var/considered = 0
	for(var/i in 1 to span)
		// Template cell (tx, ty) of the facing side, at canonical platform_x + tx - 1, platform_y + ty - 1.
		var/tx = out_x ? (out_x > 0 ? width : 1) : i
		var/ty = out_y ? (out_y > 0 ? height : 1) : i
		var/cx = platform_x + tx - 1
		var/cy = platform_y + ty - 1
		var/turf/wall = owner_turf(cx, cy)
		var/turf/inner = owner_turf(cx - out_x, cy - out_y)
		var/turf/outer = owner_turf(cx + out_x, cy + out_y)
		considered++
		if(!istype(wall, /turf/simulated/wall) || !istype(inner, /turf/simulated/floor) || (outer && !istype(outer, /turf/space)))
			continue
		var/blocked = FALSE
		for(var/atom/movable/AM as anything in inner)
			if(AM.density)
				blocked = TRUE
				break
		if(blocked || abs(i - middle) >= best)
			continue
		best = abs(i - middle)
		chosen = wall
		chosen_inner = inner
	if(!chosen)
		log_mapping("exterior: no door cut in [platform_name]: none of the [considered] wall cell(s) of its [dir2text(facing)] side has the room's floor inside and open space outside")
		return null
	var/list/at /*: list(num) */ = canonical_of(chosen)
	var/turf/T = chosen.ChangeTurf(chosen_inner.type)
	var/obj/machinery/door/airlock/external/door = make(/obj/machinery/door/airlock/external, at = T, dir = facing)
	log_mapping("exterior: cut a door in [platform_name]'s [dir2text(facing)] wall at canonical [at?[1]],[at?[2]] ([global.log_info_line(T)]): [T.type] with [door?.type], unpowered (the room has no APC), opening onto [chosen_inner.loc] inside")
	return door

/// Releases page P through the allocator's checks (`force`: an explicit lease or content does not keep it; a protected mob always does).
/datum/exterior_route/proc/release_page(datum/exterior_page/P, force = FALSE as num, why = "" as text) as num
	if(length(P.leases) && !force)
		log_mapping("exterior: kept page [P.key] ([why]): leased for [english_list(P.leases)]")
		return FALSE
	var/datum/backing_lease/lease = P.lease
	if(lease && !SSmapping.release_backing_slot(lease, force))
		log_mapping("exterior: kept page [P.key] ([why]): its slot refused release")
		return FALSE
	if(lease)
		LAZYREMOVE(slot_pages, lease.z * EXTERIOR_SLOT_KEY + lease.slot)
	LAZYREMOVE(page_handles, P.key)
	log_mapping("exterior: released page [P.key] ([why])[force ? ", forced" : ""]; [length(pages) - 1] page(s) left")
	var/list/beside /*: list(/turf) */ = seam_neighbours(P) // the live cells across its seams, before it goes
	rel_remove(src, nameof(pages), P) // owned: removing it ends it
	pages_changed(null, beside)
	return TRUE

/// Why page P is kept now (EXTERIOR_REASON_* = what), from what is on it: occupants, machinery, construction, property, motion, scheduled
/// callbacks, kept moves and explicit leases. The interest set (players nearby) is the sweep's.
/datum/exterior_route/proc/page_reasons(datum/exterior_page/P) as /list /*returns: alist(text = text)*/
	. = alist()
	var/alist/found = .
	for(var/purpose_text in P.leases)
		found[EXTERIOR_REASON_LEASE] = purpose_text
	var/datum/exterior_flight_plan/plan = flight_plan_holding(P.key)
	if(plan)
		found[EXTERIOR_REASON_LEASE] = "the flight plan of [plan.ship_name] to [plan.destination_text]"
	for(var/list/row as anything in pending)
		if(row[5] == P.key)
			found[EXTERIOR_REASON_PENDING] = "[length(pending)] kept move(s)"
			break
	var/datum/backing_lease/lease = P.lease
	if(!lease || P.state != EXTERIOR_PAGE_RESIDENT)
		return
	// The nuclear authentication disk on the page, at any depth: an objective is never set aside with a page (it counts as on the station there,
	// and must stay findable and in the world).
	for(var/obj/item/disk/nuclear/disk in REGISTRY_MEMBERS(REGISTRY_NUKE_DISKS))
		var/turf/at = get_turf(disk)
		if(at && at.z == lease.z && page_on(at) == P)
			found[EXTERIOR_REASON_OBJECTIVE] = "[global.log_info_line(disk)] at [at.x],[at.y]"
			break
	var/datum/time_scheduler/sched = time_scheduler()
	// A ship standing on the page (a turf of some shuttle's area in the slot) pins it: a ship is never set aside with a page (its location, docking
	// and landmarks would name a slot given back to the allocator), crewed or not.
	var/list/ship_areas /*: list(/area) */ = shuttles_shuttle_areas()
	var/area/last_area = null
	for(var/turf/T as anything in block(lease.x, lease.y, lease.z, lease.x + lease.span - 1, lease.y + lease.span - 1, lease.z))
		if(!istype(T, /turf/space) && !found[EXTERIOR_REASON_CONSTRUCTION])
			found[EXTERIOR_REASON_CONSTRUCTION] = "[T.type]"
		if(T.loc != last_area)
			last_area = T.loc
			if(!found[EXTERIOR_REASON_SHIP] && length(ship_areas) && (last_area in ship_areas))
				found[EXTERIOR_REASON_SHIP] = "[last_area.type] at [T.x],[T.y]"
		if(!found[EXTERIOR_REASON_CALLBACK] && pending_callbacks(T, sched))
			found[EXTERIOR_REASON_CALLBACK] = "[sched.timer_count(T)] timer(s) on [global.log_info_line(T)]"
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			if(!atom_rules_of(AM).simulated)
				continue
			if(AM.throwing)
				found[EXTERIOR_REASON_MOTION] = global.log_info_line(AM)
			if(isobserver(AM))
				continue // a ghost watches: it keeps nothing awake
			// A mob nobody plays and nobody protects is idle unless it is doing something (mapping_streaming.dm mob_activity()): an idle AI mob's
			// timers (its brain's, its life's) pause with it when the page is saved, so they pin nothing.
			var/idle_mob = FALSE
			if(ismob(AM))
				var/mob/occupant = AM
				idle_mob = !occupant.client && !mob_is_protected(occupant)
				if(idle_mob && !found[EXTERIOR_REASON_ACTIVE])
					var/active = mob_activity(occupant)
					if(active)
						found[EXTERIOR_REASON_ACTIVE] = active
			if(!idle_mob && !found[EXTERIOR_REASON_CALLBACK] && pending_callbacks(AM, sched))
				// A scheduled callback (an after(), a door's close) runs on its owner's clock: the page stays until it has run.
				found[EXTERIOR_REASON_CALLBACK] = "[sched.timer_count(AM)] timer(s) on [global.log_info_line(AM)]"
			if(!found[EXTERIOR_REASON_MOTION] && after_pending(AM, "space_drift"))
				found[EXTERIOR_REASON_MOTION] = "[global.log_info_line(AM)] drifting"
			if(istype(AM, /obj/item/projectile))
				var/obj/item/projectile/shot = AM
				if(shot.fired)
					found[EXTERIOR_REASON_MOTION] = global.log_info_line(AM)
			if(ismob(AM))
				var/mob/M = AM
				if(M.client)
					found[EXTERIOR_REASON_PLAYER] = global.log_info_line(M)
				else if(mob_is_protected(M))
					found[EXTERIOR_REASON_BODY] = global.log_info_line(M)
				else
					found[EXTERIOR_REASON_OCCUPANT] = global.log_info_line(M)
			else if(istype(AM, /obj/machinery))
				found[EXTERIOR_REASON_MACHINERY] = global.log_info_line(AM)
			else if(istype(AM, /obj/structure))
				found[EXTERIOR_REASON_CONSTRUCTION] = global.log_info_line(AM)
			else if(isobj(AM) && !istype(AM, /obj/effect))
				found[EXTERIOR_REASON_PROPERTY] = global.log_info_line(AM)

/// How many timers pending on `E` must run on its page first: its own-clock timers due within callback_horizon, when the scheduler can reach E
/// again. A turf's timers count like a movable's (sched_resolve() reads its text handle). A periodic every() is the holder's behaviour, not a
/// callback: it pauses with its holder when the page is saved (step 5), as does a timer due later (a turf's is carried with the save and re-armed
/// on the restored turf: carried_timers(), mapping_streaming.dm). A record whose owner handle no longer names E
/// (a turf's from before its level or backing slot was released: the previous occupant's) never runs: counted as none, logged once per route.
/datum/exterior_route/proc/pending_callbacks(datum/E, datum/time_scheduler/sched) as num
	var/count = sched.timer_count(E)
	if(!count)
		return 0
	var/datum/scheduler_record/rec = E.sched_rec
	if(rec.owner() != E)
		if(!told_dead_timers)
			told_dead_timers = TRUE
			log_mapping("exterior: [count] timer(s) on [global.log_info_line(E)] will never run (the scheduler cannot resolve its owner's handle): not a residency reason")
		return 0
	var/rate = timer_rate(rec)
	if(rate <= 0)
		return 0 // suspended: nothing of it runs while it is
	var/local = timer_local(rec)
	. = 0
	var/list/T = rec.timers
	for(var/i in 1 to length(T) step SCHED_TIMER_STRIDE)
		if(T[i + 2] == GLOBAL_PROC_REF(rx_timer_fire))
			var/list/captured = T[i + 3]
			if(length(captured) && captured[1] == GLOBAL_PROC_REF(type_every_fire))
				continue
		if((T[i + 1] - local) / rate <= callback_horizon)
			.++ // a later one is paused with its holder, or (a turf's) carried with the page's save

/// The residency sweep: admits the pages players are near (ahead of them, wanted_pages()), recomputes every resident page's reasons, evicts
/// (saves) a page that nothing has pinned for idle_grace (evict_if_idle(), mapping_streaming.dm), and resumes kept moves whose pages are
/// resident. What a page holds is no pin: it is saved with it. Called directly it runs to its end at once; every 5 s while live it runs as a job
/// in slices of EXTERIOR_SLICE_MS (sweep_tick()), unless the route's loads are synchronous.
/datum/exterior_route/proc/residency_sweep(datum/act/timer/A) as null
	start_sweep(TRUE)

/// The periodic sweep (every 5 s while live): a job in slices with loads as jobs, else at once.
/datum/exterior_route/proc/sweep_tick(datum/act/timer/A) as null
	start_sweep(sync_loads)

/// Starts a residency sweep: at once (`now`) or as a job. A new sweep ends the one in flight (its slices find their run gone); a periodic
/// sweep that finds one still running leaves it be (logged).
/datum/exterior_route/proc/start_sweep(now as num) as null
	if(!now && sweep_phase)
		GLOB.exterior_sweeps_overlapped++
		log_mapping("exterior: the residency sweep [sweep_run?.number] still runs (phase [sweep_phase], index [sweep_index], [sweep_slices] slice(s)): the next waits for it; overlap [GLOB.exterior_sweeps_overlapped]")
		return
	GLOB.exterior_sweeps++
	var/datum/exterior_sweep/run = new
	run.number = GLOB.exterior_sweeps
	rel_set(src, nameof(sweep_run), run) // the run before it, if any, ends: its slices find it gone
	var/run_h = handle_of(run)
	var/started = TICK_USAGE
	expire_flight_plans()
	var/alist/wanted = wanted_pages()
	// The pages of the ships' flight plans are admitted like a player's (their reason is the plan's lease: page_reasons()).
	for(var/datum/exterior_flight_plan/F as anything in flight_plans)
		for(var/list/row as anything in F.pages)
			if(!wanted[row[4]])
				wanted[row[4]] = list(row[1], row[2], row[3], TRUE, F.ship_name)
	sweep_wanted = wanted
	sweep_admits = list()
	for(var/key in wanted)
		var/list/at /*: list(num|list(num)) */ = wanted[key]
		if(at[4] && !page_handles?[key])
			LAZYADD(sweep_admits, key) // only kept (between the margins), or already there: nothing to admit
	sweep_rows = pending?.Copy()
	sweep_pages = null
	sweep_phase = EXTERIOR_SWEEP_ADMIT
	sweep_index = 1
	sweep_ms = TICK_USAGE_TO_MS(started)
	sweep_slices = 0
	sweep_slice_max = sweep_ms
	job_cursor(src, PROC_REF(sweep_slice), run_h, PROC_REF(sweep_done), now, list(run_h), 10)

/// One slice of the sweep whose run has handle `h`: units of its phases until EXTERIOR_SLICE_MS has gone (one unit at least: one page's reasons,
/// one request, one eviction). The handle while there is more; null when it is done or superseded.
/datum/exterior_route/proc/sweep_slice(h as num) as num|null
	if(h != handle_of(sweep_run) || !sweep_phase || !live)
		return null
	var/started = trace_begin("sweep slice [sweep_slices + 1] (phase [sweep_phase], index [sweep_index])")
	var/more = TRUE
	while(more)
		more = sweep_unit()
		if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
			break
	var/ms = TICK_USAGE_TO_MS(started)
	sweep_ms += ms
	sweep_slices++
	sweep_slice_max = max(sweep_slice_max, ms)
	note_slice(ms, 3)
	if(h != handle_of(sweep_run))
		return null // a request inside it started another sweep (synchronously): that one finished this one's work
	return more ? h : null

/// One unit of the sweep in progress. FALSE when the sweep has nothing left to do.
/datum/exterior_route/proc/sweep_unit() as num
	switch(sweep_phase)
		if(EXTERIOR_SWEEP_ADMIT)
			if(sweep_index > length(sweep_admits))
				sweep_phase = EXTERIOR_SWEEP_PENDING
				sweep_index = 1
				return TRUE
			var/key = sweep_admits[sweep_index++]
			var/list/at /*: list(num|list(num)) */ = sweep_wanted?[key]
			if(at && !page_handles?[key] && request_page(at[1], at[2], length(at) >= 5 ? "the flight plan of [at[5]]" : "a player nearby", at[3]))
				GLOB.exterior_prefetches++
		if(EXTERIOR_SWEEP_PENDING)
			// Kept moves whose page was refused: ask again (a slot may have freed).
			if(sweep_index > length(sweep_rows))
				sweep_phase = EXTERIOR_SWEEP_REASONS
				sweep_index = 1
				var/list/walk /*: list(num|text) */ = list()
				for(var/datum/exterior_page/P as anything in pages)
					walk += handle_of(P)
				sweep_pages = walk
				return TRUE
			var/list/row /*: list(num|text) */ = sweep_rows[sweep_index++]
			if((row in pending) && !page_handles?[row[5]])
				var/list/page /*: list(num|list(num)|null) */ = cell_page(row[6], row[7], row[9])
				request_page(page[1], page[2], "a kept move", row[8])
		if(EXTERIOR_SWEEP_REASONS)
			if(sweep_index > length(sweep_pages))
				sweep_phase = EXTERIOR_SWEEP_EVICT
				sweep_index = 1
				return TRUE
			var/datum/exterior_page/P = handle_get(sweep_pages[sweep_index++])
			if(istype(P) && P.state == EXTERIOR_PAGE_RESIDENT) // loading, saving or restoring: its work decides
				sweep_reasons(P)
		if(EXTERIOR_SWEEP_EVICT)
			if(sweep_index > length(sweep_pages))
				sweep_phase = 0
				return FALSE
			var/datum/exterior_page/P = handle_get(sweep_pages[sweep_index++])
			if(istype(P))
				evict_if_idle(P)
		else
			return FALSE
	return TRUE

/// Page P's reasons, recomputed by the sweep (a player within keep_margin of the sweep's interest set is one): a change is logged once, and
/// the page's idle clock starts when nothing pins it.
/datum/exterior_route/proc/sweep_reasons(datum/exterior_page/P) as null
	var/alist/now = page_reasons(P)
	var/list/wanted_row /*: list(num|list(num)|text) */ = sweep_wanted?[P.key]
	if(wanted_row && length(wanted_row) < 5)
		now[EXTERIOR_REASON_NEARBY] = "a player within [keep_margin] cells"
	var/list/said /*: list(text) */ = list()
	for(var/reason in now)
		said += "[reason]: [now[reason]]"
	var/summary = jointext(said, "; ")
	if(summary != P.reasons_said)
		// Each change of why a page stays, logged once (what keeps a page resident is otherwise invisible).
		log_mapping("exterior: page [P.key] [length(said) ? "stays for [summary]" : "lost its last reason"]")
		P.reasons_said = summary
	P.reasons = now
	if(reasons_pin(now))
		P.idle_since = 0
		STAMP(P, needed_at, FALSE)
	else if(!P.idle_since)
		STAMP(P, idle_since, FALSE)
		log_mapping("exterior: page [P.key] has nothing pinning it resident[length(said) ? " (what it holds is saved with it)" : ""]; evicted after [idle_grace / 10] s unless something does")

/// The sweep whose run has handle `h` ran its last slice: the seam faces another connection held are taken back, and kept moves whose pages came resume. A slow
/// slice (over EXTERIOR_SLOW_CELL_MS) is logged with the sweep's cost.
/datum/exterior_route/proc/sweep_done(h as num) as null
	if(h != handle_of(sweep_run))
		return
	sweep_phase = 0
	sweep_wanted = null
	sweep_admits = null
	sweep_rows = null
	sweep_pages = null
	GLOB.exterior_sweep_slice_max_ms = max(GLOB.exterior_sweep_slice_max_ms, sweep_slice_max)
	if(sweep_slice_max >= EXTERIOR_SLOW_CELL_MS)
		log_mapping("exterior: residency sweep [sweep_run.number] took [round(sweep_ms, 0.01)] ms in [sweep_slices] slice(s), the longest [round(sweep_slice_max, 0.01)] ms; [length(pages)] page(s)")
	if(!live)
		return
	if(seam_yielded)
		publish_seams() // a face held by another connection (a docked ship): taken back once it is gone
	if(length(pending))
		resume_pending()

/// Starts streaming in the round: loads, saves, restores, the sweep and backing levels run as jobs from now on (the route was begun with them
/// synchronous so its platform loaded at boot), and the first backing level is built ahead of need.
/datum/exterior_route/proc/run_async(why as text) as null
	if(!sync_loads)
		return
	sync_loads = FALSE
	log_mapping("exterior: the route of [space_id] streams as jobs from now on ([why])")
	SSmapping.prebuild_backing_level(purpose, page_size + 2, backing_budget, prebuild_free_slots, "ahead of the route of [space_id]")

/// Marks level `z` as this route's (GLOB.exterior_route_levels).
/datum/exterior_route/proc/register_level(z as num) as null
	var/list/levels /*: list(num|null) */ = GLOB.exterior_route_levels
	if(length(levels) < z)
		levels.len = z
	if(levels[z] != handle_of(src))
		levels[z] = handle_of(src)
		log_mapping("exterior: z[z] joins the route of [space_id] ([deck_of(z) ? "deck [deck_of(z)]" : (placed_row(z) ? "placed level" : "backing level")])")

// ---- Start and stop ----

/// Starts the route: checks its geometry and its platform, registers its decks, and leases and loads the platform's page.
/// Returns TRUE when it runs.
/datum/exterior_route/proc/begin(sync as num) as num
	sync_loads = sync
	if(anchor_z < 1 || anchor_z > world.maxz || page_size < 4 || page_size + 2 > world.maxx || page_size + 2 > world.maxy)
		log_mapping("exterior: refused a route on z[anchor_z] with pages of [page_size] (world [world.maxx]x[world.maxy]x[world.maxz])")
		return FALSE
	// Frame 0 holds the pages whose cells stay within 2^22 (and whose coordinates print exactly): every cell, margin and difference in it exact.
	near_pages = min(WIDE_SMALL_MAX, round((EXTERIOR_COORD_LIMIT / 2 - origin) / page_size))
	if(!length(decks))
		decks = SSmapping.deck_stack(anchor_z) || list(anchor_z)
	if(!(anchor_z in decks))
		log_mapping("exterior: refused a route on z[anchor_z]: its decks [english_list(decks)] do not hold it")
		return FALSE
	for(var/z in decks)
		if(z < 1 || z > world.maxz || exterior_route_on(z))
			log_mapping("exterior: refused a route on z[anchor_z]: deck level z[z] is outside the world or on another route")
			return FALSE
		// A deck's canonical cells are its own x, y: a deck whose origin is shifted from the one below it (SSmapping.link_decks()) has no
		// common frame of pages with it.
		var/list/shift /*: list(num) */ = SSmapping.deck_shift(z, UP)
		if((shift[1] || shift[2]) && (SSmapping.deck_above(z) in decks))
			log_mapping("exterior: refused a route on z[anchor_z]: deck z[z] is linked up with a shift of [shift[1]],[shift[2]]; route decks share one origin")
			return FALSE
	var/datum/level_identity/here = SSmapping.level_identity(anchor_z)
	space_id = here ? here.space_id : "exterior:[anchor_z]"
	purpose = "[BACKING_PURPOSE_EXTERIOR]:[space_id]"
	if(platform_mappath)
		var/datum/map_template/T = new /datum/map_template(platform_mappath, platform_name)
		rel_set(src, nameof(platform_template), T)
		var/fits = T.width > 0 && T.height > 0 && !anchor_owns(platform_x, platform_y) && !anchor_owns(platform_x + T.width - 1, platform_y + T.height - 1)
		fits = fits && page_coord(platform_x) == page_coord(platform_x + T.width - 1) && page_coord(platform_y) == page_coord(platform_y + T.height - 1)
		if(!fits)
			log_mapping("exterior: refused a route whose platform [platform_mappath] ([T.width]x[T.height] at canonical [platform_x],[platform_y]) is not inside one page off the anchor deck")
			return FALSE
	for(var/z in decks)
		register_level(z)
	set_live(TRUE)
	disk_open() // the pages' files, when the route keeps them (mapping_exterior_disk.dm)
	place_authored_levels() // the map's levels beside the decks (mapping_exterior_places.dm: the carrier)
	log_mapping("exterior: route of [space_id] live on decks z[jointext(decks, ",z")]: pages of [page_size], origin [origin], budget [backing_budget] level(s), platform [platform_mappath || "none"] at canonical [platform_x],[platform_y] deck 1[sync_loads ? "" : "; loads as jobs"]")
	if(!sync_loads)
		SSmapping.prebuild_backing_level(purpose, page_size + 2, backing_budget, prebuild_free_slots, "ahead of the route of [space_id]")
	if(platform_mappath)
		request_page(page_coord(platform_x), page_coord(platform_y), "the platform", 1)
	return TRUE

/// Stops the route. Refused (FALSE) while a protected mob is on any page. Without `force`, also refused while a page holds anything but
/// vacuum or is leased (the platform's page is); with `force` the pages' unprotected contents are deleted. Then the backing levels go back
/// to the map's pool and the route's levels leave GLOB.exterior_route_levels.
/datum/exterior_route/proc/finish(force = FALSE as num) as num
	// A save or restore half done ends first (mapping_streaming.dm): its slot is released once, by the save, and what it set aside is in a save.
	settle_all_work(force ? "the route stops, forced" : "the route is asked to stop")
	// With files (mapping_exterior_disk.dm): every page that may leave is saved to its file, and the saves its files hold leave memory.
	disk_persist_all(force ? "the route stops, forced" : "the route stops")
	if(!force && length(saves))
		log_mapping("exterior: refused to stop the route of [space_id]: [length(saves)] saved page(s) hold what players left there")
		return FALSE
	for(var/datum/exterior_page/P as anything in pages)
		if(P.lease && length(SSmapping.backing_protected_in(P.lease)))
			log_mapping("exterior: refused to stop the route of [space_id]: a protected mob is on page [P.key]")
			return FALSE
		var/alist/holds = force ? null : page_reasons(P)
		if(!force && (length(P.leases) || length(holds)))
			var/list/said /*: list(text) */ = list()
			for(var/reason in holds)
				said += "[reason]: [holds[reason]]"
			for(var/purpose_text in P.leases)
				said += "lease: [purpose_text]"
			log_mapping("exterior: refused to stop the route of [space_id]: page [P.key] still holds [jointext(said, "; ")]")
			return FALSE
	set_live(FALSE)
	for(var/datum/exterior_page/P as anything in pages?.Copy())
		release_page(P, TRUE, "route stopped")
	for(var/datum/exterior_page_save/S as anything in saves?.Copy())
		discard_save(S, "route stopped")
	var/list/levels /*: list(num|null) */ = GLOB.exterior_route_levels
	var/me = handle_of(src)
	for(var/z in 1 to length(levels))
		if(levels[z] == me)
			levels[z] = null
	// Trailing empty entries go, so a stopped route leaves the list empty and Move() back on its one length() check.
	while(length(levels) && !levels[length(levels)])
		levels.len--
	pending = null
	placed = null // its placed levels left GLOB.exterior_route_levels with its decks
	GLOB.exterior_page_frames.Cut()
	publish_seams() // not live: removes the seam connection, if a page left one
	var/returned = SSmapping.release_backing_levels(purpose)
	var/list/kinds /*: list(text) */ = list()
	for(var/kind in crossings_by_kind)
		kinds += "[crossings_by_kind[kind]] [kind]"
	log_mapping("exterior: route of [space_id] stopped[force ? " (forced)" : ""]; [returned] backing level(s) back to the pool; [GLOB.exterior_crossings] crossing(s) ([length(kinds) ? jointext(kinds, ", ") : "none on this route"]), [GLOB.exterior_refusals] refusal(s), [GLOB.exterior_resumptions] resumption(s), [GLOB.exterior_seam_catches] seam catch(es), [GLOB.exterior_click_refusals] click refusal(s) this round; streaming: [exterior_streaming_summary()]")
	return TRUE

/// Starts the map's exterior route (or `route_type`): one at a time. `anchor` and `size` override the type's anchor deck and page size, and
/// `deck_levels` its decks (tests). Returns the route, or null when one is already live or it refused (logged).
/datum/system/mapping/proc/start_exterior_route(route_type /*: path /datum/exterior_route */, sync_loads = FALSE as num, anchor = 0 as num, size = 0 as num, list/deck_levels /*: list(num) */ = null) as /datum/exterior_route
	if(exterior_route)
		log_mapping("exterior: a route is already live on z[exterior_route.anchor_z]")
		return null
	var/datum/exterior_route/R = new route_type()
	if(anchor)
		R.anchor_z = anchor
	if(size)
		R.page_size = size
	if(length(deck_levels))
		R.decks = deck_levels.Copy()
	rel_set(src, nameof(exterior_route), R)
	if(!R.begin(sync_loads))
		rel_clear(src, nameof(exterior_route))
		return null
	return R

/// Stops the live route (exterior_route.finish()). TRUE when it stopped (or none was live).
/datum/system/mapping/proc/stop_exterior_route(force = FALSE as num) as num
	if(!exterior_route)
		return TRUE
	if(!exterior_route.finish(force))
		return FALSE
	rel_clear(src, nameof(exterior_route))
	return TRUE

/// The space of backing level `z` when the live route holds it, or null (stack_owner()).
/datum/system/mapping/proc/exterior_backing_space(z as num) as text|null
	return exterior_route?.backing_space(z)

/// The cells around `eye` a client must be shown from elsewhere than its backing level (exterior_route.view_cells()), or an empty list off the
/// route. The DM half of the view across a seam (continuous_space.md step 3); the runtime's map feed is the other.
/proc/exterior_view_cells(atom/eye, radius_x as num, radius_y as num) as /list /*returns: list(list(num|/turf|null))*/
	var/turf/T = get_turf(eye)
	var/datum/exterior_route/R = T ? exterior_route_on(T.z) : null
	return R ? R.view_cells(T, radius_x, radius_y) : list()

// ---- Ships ----
//
// A ship of the DM shuttle code moves by a landmark jump: its turfs are translated from its landmark to the destination's in one step
// (shuttle.dm attempt_move()). On the route the destination may be on a page that is not resident (or not yet in the world: a landmark is
// saved with its page, mapping_streaming.dm page_content()). So a ship declares its destination to the route before it moves (its flight plan,
// exterior_ship_plan(): from short_jump()/long_jump(), and from the landmark's own arrival check), and the route leases every page under the
// ship's footprint at the destination and under the footprint's one-cell rim (the approach: the cells the hull arrives beside, whose seams
// and air it joins; a landmark jump crosses nothing between). Until every one is resident the arrival is refused with that reason by the
// landmark's is_valid() (the existing arrival-refusal path: the jump's own retries or recovery apply, no new timer). The plan pins its pages
// (an explicit lease reason) until the ship arrives, gives up (recover_departure()) or the plan is EXTERIOR_FLIGHT_PLAN_TTL old (dropped by
// the sweep, logged). A footprint is then checked cell by cell through the canonical cells: a hull cell whose one live turf is not the turf the
// translation would put it on (it crosses a seam between pages, or from the deck onto a page) is refused: a ship moves by turf translation
// within one level, and a seam cell's neighbour is on another slot.

/// A ship's declared destination on the route: the pages it needs resident before it moves there.
/// One residency sweep of a route (start_sweep()): owned by the route while it runs, so a new sweep replacing it stops the old one's slices
/// (they compare the handle they were given with the route's sweep_run). `number` is the round's count of sweeps when it began (the log's name).
/datum/exterior_sweep
	var/number = 0 as num

/datum/exterior_flight_plan
	var/ship_name = "" as text
	var/destination_text = "" as text
	/// list(page x, page y, deck, key) a page (x, y wide).
	var/list/pages //: list(list(num|list(num)|text))
	var/made_at = 0 as num

/datum/exterior_route
	/// The ships' flight plans (exterior_flight_plan): one a ship.
	var/list/flight_plans //: list(/datum/exterior_flight_plan)

/// Ships' arrivals refused because a page of their plan was not resident yet, and because their footprint crossed a seam.
GLOBAL_VAR_INIT(exterior_ship_waits, 0) //: num
GLOBAL_VAR_INIT(exterior_ship_seam_refusals, 0) //: num

/// The flight plan of ship `name`, or null.
/datum/exterior_route/proc/flight_plan_of(name as text) as /datum/exterior_flight_plan
	for(var/datum/exterior_flight_plan/F as anything in flight_plans)
		if(F.ship_name == name)
			return F
	return null

/// The flight plan that needs page `key` resident, or null.
/datum/exterior_route/proc/flight_plan_holding(key as text) as /datum/exterior_flight_plan
	for(var/datum/exterior_flight_plan/F as anything in flight_plans)
		for(var/list/row as anything in F.pages)
			if(row[4] == key)
				return F
	return null

/// Landmark L's canonical cell: where it stands, or (set aside with a saved page) the cell it goes back to. Null when it is not the route's.
/datum/exterior_route/proc/landmark_canonical(obj/effect/shuttle_landmark/L) as /list /*returns: list(num)*/
	var/turf/T = get_turf(L)
	if(T)
		return canonical_of(T)
	for(var/datum/exterior_page_save/S as anything in saves)
		if(!(L in S.parked))
			continue
		var/h = handle_of(L)
		var/cell = S.parked_cells?[h]
		if(!cell)
			return null
		var/list/framed /*: list(num) */ = frame_of_page(S.px, S.py)
		var/lx = framed[2]
		var/ly = framed[3]
		return list(origin + lx * page_size + (cell - 1) % page_size, origin + ly * page_size + round((cell - 1) / page_size), S.deck, framed[1])
	return null

/// The hull of ship S as offsets from its interior origin on the origin's level: list(dx, dy) a cell.
/datum/exterior_route/proc/ship_offsets(datum/shuttle/S) as /list /*returns: list(list(num))*/
	. = list()
	var/list/offsets /*: list(list(num)) */ = .
	var/turf/origin = S.interior_origin()
	if(!origin)
		return
	for(var/turf/T as anything in S.hull_turfs())
		if(T.z == origin.z)
			offsets += list(list(T.x - origin.x, T.y - origin.y))

/// Ship S declares `destination` (a landmark) to the route: its flight plan is made or renewed, and every page of it that is not resident is
/// asked for. Returns the plan, or null when the destination is not the route's.
/datum/exterior_route/proc/plan_ship(datum/shuttle/S, obj/effect/shuttle_landmark/destination) as /datum/exterior_flight_plan
	var/list/dc /*: list(num) */ = landmark_canonical(destination)
	if(!dc)
		return null
	var/alist/keys = alist()
	var/list/rows /*: list(list(num|list(num)|text)) */ = list()
	for(var/list/offset as anything in ship_offsets(S))
		for(var/list/nudge as anything in list(list(0, 0), list(1, 0), list(-1, 0), list(0, 1), list(0, -1)))
			var/cx = dc[1] + offset[1] + nudge[1]
			var/cy = dc[2] + offset[2] + nudge[2]
			if(cell_owned(cx, cy, dc[3], dc[4]))
				continue // a fixed level's own cell (the deck's, a placed level's): no page there
			var/list/page /*: list(num|list(num)|null) */ = cell_page(cx, cy, dc[4])
			if(isnull(page[1]) || isnull(page[2]))
				continue
			var/key = exterior_page_key(page[1], page[2], dc[3])
			if(keys[key])
				continue
			keys[key] = TRUE
			rows += list(list(page[1], page[2], dc[3], key))
	var/datum/exterior_flight_plan/F = flight_plan_of(S.name)
	if(!length(rows))
		// The whole footprint and its rim are the deck's own cells: nothing to lease, and the deck's turfs are the live ones.
		if(F)
			end_flight_plan(S.name, "its new destination [destination] is on the deck")
		return null
	var/where = "[destination] at [cell_text(dc)]"
	if(!F || F.destination_text != where)
		if(!F)
			F = new
			F.ship_name = S.name
			rel_add(src, nameof(flight_plans), F)
		F.destination_text = where
		log_mapping("exterior: [S.name] plans its arrival at [where]: [length(rows)] page(s) under its footprint and its rim ([jointext(keys, " ")])")
	F.pages = rows
	STAMP(F, made_at, FALSE)
	for(var/list/row as anything in rows)
		if(!page_handles?[row[4]])
			request_page(row[1], row[2], "the flight plan of [S.name]", row[3])
	return F

/// Why ship S cannot arrive at `destination` now (its flight plan made or renewed first), or null. A page of its plan not resident yet, a hull
/// cell not resident, or a footprint across a seam.
/datum/exterior_route/proc/ship_arrival_refusal(datum/shuttle/S, obj/effect/shuttle_landmark/destination) as text|null
	var/datum/exterior_flight_plan/F = plan_ship(S, destination)
	if(!F)
		return null
	var/list/cold /*: list(text) */ = list()
	for(var/list/row as anything in F.pages)
		var/datum/exterior_page/P = page_at(row[1], row[2], row[3])
		if(!P || P.state != EXTERIOR_PAGE_RESIDENT)
			cold += "[row[4]] ([P ? P.state : "not leased"])"
	if(length(cold))
		GLOB.exterior_ship_waits++
		return "waits for [length(cold)] page(s) of its flight plan to be resident: [jointext(cold, ", ")]; wait [GLOB.exterior_ship_waits]"
	var/turf/at = get_turf(destination)
	var/list/dc /*: list(num) */ = canonical_of(at)
	if(!dc)
		return "its destination [destination] is not back in the world yet"
	for(var/list/offset as anything in ship_offsets(S))
		var/turf/live = owner_turf(dc[1] + offset[1], dc[2] + offset[2], dc[3], dc[4])
		if(!live)
			return "its hull cell [offset[1]],[offset[2]] from [destination] (canonical [dc[1] + offset[1]],[dc[2] + offset[2]]) is not resident"
		var/turf/raw = locate(at.x + offset[1], at.y + offset[2], at.z)
		if(live != raw)
			GLOB.exterior_ship_seam_refusals++
			return "its footprint crosses a seam at hull cell [offset[1]],[offset[2]] (canonical [cell_text(list(dc[1] + offset[1], dc[2] + offset[2], dc[3], dc[4]))]: the live turf is [live.x],[live.y],[live.z], the translation would use [raw ? "[raw.x],[raw.y],[raw.z]" : "no turf"]): a ship moves by turf translation within one level; seam refusal [GLOB.exterior_ship_seam_refusals]"
	return null

/// Ship `name`'s flight plan ends (`why`, logged): its pages are no longer pinned for it.
/datum/exterior_route/proc/end_flight_plan(name as text, why as text) as null
	var/datum/exterior_flight_plan/F = flight_plan_of(name)
	if(!F)
		return
	log_mapping("exterior: the flight plan of [name] to [F.destination_text] ends ([why]); its [length(F.pages)] page(s) are free to go")
	rel_remove(src, nameof(flight_plans), F)

/// Drops flight plans older than EXTERIOR_FLIGHT_PLAN_TTL (a ship that never moved and never gave up). Called by the sweep.
/datum/exterior_route/proc/expire_flight_plans() as null
	for(var/datum/exterior_flight_plan/F as anything in flight_plans?.Copy())
		var/age = ELAPSED(F, made_at, FALSE)
		if(age > EXTERIOR_FLIGHT_PLAN_TTL)
			end_flight_plan(F.ship_name, "it is [round(age / 10)] s old: the ship never arrived nor gave up")

/// Ship S declares `destination` to the route of its level (the shuttle code's entry: short_jump(), long_jump()). Null when it is not on one.
/proc/exterior_ship_plan(datum/shuttle/S, obj/effect/shuttle_landmark/destination) as /datum/exterior_flight_plan
	var/datum/exterior_route/R = SSmapping.exterior_route
	if(!R || !S || !destination)
		return null
	return R.plan_ship(S, destination)

/// Why ship S cannot arrive at `destination` on the route now, or null (also null when it is not the route's). The landmark's is_valid().
/proc/exterior_ship_arrival_refusal(datum/shuttle/S, obj/effect/shuttle_landmark/destination) as text|null
	var/datum/exterior_route/R = SSmapping.exterior_route
	if(!R || !S || !destination)
		return null
	return R.ship_arrival_refusal(S, destination)

/// Ship S arrived or gave up: its flight plan ends.
/proc/exterior_ship_plan_end(datum/shuttle/S, why as text) as null
	SSmapping.exterior_route?.end_flight_plan(S.name, why)

#undef EXTERIOR_SLOT_KEY
#undef EXTERIOR_PENDING_TIMEOUT
#undef EXTERIOR_SWEEP_ADMIT
#undef EXTERIOR_SWEEP_PENDING
#undef EXTERIOR_SWEEP_REASONS
#undef EXTERIOR_SWEEP_EVICT
