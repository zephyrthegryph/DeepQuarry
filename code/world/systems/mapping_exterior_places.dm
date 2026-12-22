// Levels placed in a route's space (continuous_space.md step 6, decided 2026-12-21): a whole authored or generated level (the Southern Cross
// carrier, an expedition site's decks) is put beside the route's decks in frame 0, its own cells 2..maxx-1 by 2..maxy-1 at canonical
// x + ox, y + oy of one route deck, exactly as a deck owns its own cells. It is a fixed level of the route (fixed_level()): its cells never
// stream, its own grid answers steps inside it, its edge is a seam onto the route's pages (its edges no longer transit or end the mission
// level), and up and down keep its own deck links (vertical_turf()). The runtime's seam window reads it as a frame row whose slot is the whole
// level (placed_frame_row()), so the map feed projects it with no change of its own.
//
// Placement (recorded in the plan): the carrier north of the station, one page clear of deck 1's north edge (/datum/exterior_route/southern_cross);
// expedition sites in a row east of the station, one level's width and one page apart, site deck d on route deck d (site_offset(),
// SSexpedition's link_station_decks()). A placement that would overlap a deck, another placed level or a page that is not vacuum is refused.

/datum/exterior_route
	/// Levels placed in the route's space (place_level()): list(z, deck, ox, oy, name) a level.
	var/list/placed //: list(list(num|text))

/// Places level `z` in the route's space: its own cells at canonical x + ox, y + oy of route deck `deck` in frame 0. Refused (FALSE, logged)
/// when the level is a deck, already placed, another route's or a backing level, when the deck is not the route's, or when its cells would
/// overlap a deck's, another placed level's or a page's (a page there holds cells the level would take over). Republishes the frames and the
/// seams. TRUE when placed.
/datum/exterior_route/proc/place_level(z as num, deck as num, ox as num, oy as num, name as text) as num
	var/refusal = place_refusal(z, deck, ox, oy)
	if(refusal)
		GLOB.exterior_place_refusals++
		log_mapping("exterior: refused to place z[z] ([name]) on deck [deck] of the route of [space_id] at offset [ox],[oy]: [refusal]; placement refusal [GLOB.exterior_place_refusals]")
		return FALSE
	LAZYADD(placed, list(list(z, deck, ox, oy, name))) // one row (a list inside the list added)
	register_level(z)
	GLOB.exterior_placements++
	log_mapping("exterior: z[z] ([name]) placed on deck [deck] of the route of [space_id]: its cells at canonical [2 + ox],[2 + oy] to [world.maxx - 1 + ox],[world.maxy - 1 + oy]; placement [GLOB.exterior_placements], [length(placed)] placed level(s)")
	pages_changed()
	return TRUE

/// Why level `z` cannot be placed at offset ox, oy of route deck `deck` (place_level()), or null.
/datum/exterior_route/proc/place_refusal(z as num, deck as num, ox as num, oy as num) as text|null
	if(!live)
		return "the route is not live"
	if(z < 1 || z > world.maxz)
		return "no such level"
	if(deck < 1 || deck > length(decks))
		return "the route has no deck [deck]"
	if(deck_of(z))
		return "it is a deck of the route"
	if(placed_row(z))
		return "it is placed already"
	var/datum/exterior_route/other = exterior_route_on(z)
	if(other)
		return other == src ? "it is a backing level of the route" : "it is another route's"
	if(round(ox) != ox || round(oy) != oy)
		return "the offset is not whole"
	var/x1 = 2 + ox
	var/y1 = 2 + oy
	var/x2 = world.maxx - 1 + ox
	var/y2 = world.maxy - 1 + oy
	if(abs(x1) > EXTERIOR_COORD_LIMIT || abs(x2) > EXTERIOR_COORD_LIMIT || abs(y1) > EXTERIOR_COORD_LIMIT || abs(y2) > EXTERIOR_COORD_LIMIT)
		return "its cells would pass the exact range of frame 0"
	if(x1 <= world.maxx - 1 && x2 >= 2 && y1 <= world.maxy - 1 && y2 >= 2)
		return "its cells would overlap the decks' own"
	for(var/list/row as anything in placed)
		if(row[2] == deck && x1 <= world.maxx - 1 + row[3] && x2 >= 2 + row[3] && y1 <= world.maxy - 1 + row[4] && y2 >= 2 + row[4])
			return "its cells would overlap z[row[1]] ([row[5]])"
	for(var/datum/exterior_page/P as anything in pages)
		if(P.deck != deck || P.frame)
			continue
		var/list/corner /*: list(num) */ = page_corner(P)
		if(corner[1] <= x2 && corner[1] + page_size - 1 >= x1 && corner[2] <= y2 && corner[2] + page_size - 1 >= y1)
			return "page [P.key] holds cells it would take over"
	for(var/datum/exterior_page_save/S as anything in saves)
		if(S.deck != deck)
			continue
		var/list/page /*: list(num|list(num)|null) */ = list(S.px, S.py)
		if(!isnum(page[1]) || !isnum(page[2]))
			continue // a wide (far) page is nowhere near frame 0's placements
		var/sx = origin + page[1] * page_size
		var/sy = origin + page[2] * page_size
		if(sx <= x2 && sx + page_size - 1 >= x1 && sy <= y2 && sy + page_size - 1 >= y1)
			return "a saved page there holds what players left"
	return null

/// Takes level `z` out of the route's space (place_level() undone): it leaves the route's levels, its cells are no canonical cells any more
/// and the pages beside it see an unpaired edge. FALSE when it is not placed. Logged with `why`.
/datum/exterior_route/proc/unplace_level(z as num, why as text) as num
	var/list/row /*: list(num|text) */ = placed_row(z)
	if(!row)
		return FALSE
	LAZYREMOVE(placed, list(row)) // the row itself (a list inside the list removed)
	var/list/levels /*: list(num|null) */ = GLOB.exterior_route_levels
	if(z <= length(levels) && levels[z] == handle_of(src))
		levels[z] = null
	while(length(levels) && !levels[length(levels)])
		levels.len--
	log_mapping("exterior: z[z] ([row[5]]) taken out of the route of [space_id] ([why]); [LAZYLEN(placed)] placed level(s) left")
	pages_changed()
	return TRUE

/// A placed level's row of GLOB.exterior_page_frames (frame_row()'s layout): the whole level as one slot, ring corner 1, 1 and the square
/// span of the level, its first cell at canonical 2 + ox, 2 + oy, incarnation 0 (a placed level is never recycled while placed), the deck's
/// level, frame 0. The runtime projects a cell through a row whose span is square, so a level wider than tall (or taller than wide) shows its
/// square part through the seam window and the rest as unknown (blank, never vacuum); Southern Cross's levels are square.
/datum/exterior_route/proc/placed_frame_row(list/row /*: list(num|text) */) as /list /*returns: list(num)*/
	var/span = min(world.maxx, world.maxy)
	return list(row[1], 1, 1, span, 2 + row[3], 2 + row[4], row[2], 0, decks[row[2]], 0, 0, 0, 0, 0, 0)

/// The offset of the next expedition site placed in the route's space: in a row east of the station, site i at x offset
/// i * (maxx - 2 + page_size) (one level's width and one page apart), the first free i from 1. list(ox, oy).
/datum/exterior_route/proc/site_offset() as /list /*returns: list(num)*/
	var/stride = world.maxx - 2 + page_size
	var/i = 1
	while(TRUE)
		var/taken = FALSE
		for(var/list/row as anything in placed)
			if(row[3] == i * stride && row[4] == 0)
				taken = TRUE
				break
		if(!taken)
			return list(i * stride, 0)
		i++

/// The levels the route places when it begins (an authored map's: the carrier): list(list(z, deck, ox, oy, name)). None on the base route.
/datum/exterior_route/proc/authored_placements() as /list /*returns: list(list(num|text))*/
	return list()

/// Places the route's authored levels (authored_placements()), each refused one logged by place_level().
/datum/exterior_route/proc/place_authored_levels() as null
	for(var/list/row as anything in authored_placements())
		place_level(row[1], row[2], row[3], row[4], row[5])
