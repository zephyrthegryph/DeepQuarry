// The mapping system's API (code/controllers/subsystems/mapping.dm declares the system).
//
//   SSmapping.set_multiz_level_count(count) / set_multiz_level_traits(level, traits)   the per-z up/down links
//   SSmapping.link_level_up(z, linked)                                                 join (or part) level z and the level above it
//   SSmapping.set_level_links_up(levels)                                               replace the whole set of joined levels (tests restore it)
//   SSmapping.set_engine_loader(loader)                                                the engine loader landmark
//   SSmapping.register_map_template(template)                                          a template by name
//   mapping_*()                                                                        reads (code/contracts/accessors/accessors.dm)
//
// The spatial contract (doc/rewrite/proposals/continuous_space.md, step 1), beside the old helpers (HasAbove() and the rest are unchanged):
//   SSmapping.level_identity(z)                                                         a level's space, frame and deck, or null
//   SSmapping.deck_above(z) / deck_below(z)                                             the linked deck, through the link, or null
//   SSmapping.deck_stack(z)                                                             the levels of z's frame, bottom deck first
//   SSmapping.link_decks(lower, upper, dx, dy)                                          join two decks that need not be neighbouring levels, shifted
//   SSmapping.vertical_turf(T, dir) / deck_shift(z, dir)                                the turf over or under T (GetAbove()/GetBelow() ask it)
//   SSmapping.decks_between(za, zb) / deck_dz(za, zb) / deck_dz_of(A, B)                which deck is higher, never by level number
//   exterior_vertical_step(mover, dir)                                                  up or down for a move (zMove(), fall()): requests a page
//   SSmapping.same_space(A, B) / displacement(A, B)                                     physical relation of two atoms (null across spaces)
//   SSmapping.edge_kind(T, dir) / edge_target(T, dir)                                   what lies across one edge of a turf (SPATIAL_EDGE_*), and where a crossing lands
//   SSmapping.spatial_census()                                                          the old helpers beside the new queries (mapping_census.dm)
//
// Continuous exterior space (continuous_space.md, step 2), opt-in (CONTINUOUS_EXTERIOR):
//   SSmapping.lease_backing_slot() / release_backing_slot()                             the backing allocator (mapping_backing.dm)
//   SSmapping.start_exterior_route(type) / stop_exterior_route(force)                    the map's exterior route (mapping_exterior.dm)
//   exterior_step_target(from, to, dir) / exterior_dist(A, B)                           the movement seam (Move(), the pull code)
//   exterior_next_cell() / exterior_get_step() / exterior_get_dir() / exterior_frame_delta() / exterior_frame_shift() / exterior_angle()
//                                                                                       steps, directions and frames through the seams
//   exterior_reach(A, B) / exterior_oview1(A) / exterior_click_refusal() / exterior_view_cells()   reach, handholds, clicks, the view

/datum/system/mapping/proc/set_multiz_level_count(count as num) as null
	multiz_levels.len = count

/datum/system/mapping/proc/set_multiz_level_traits(level as num, list/traits /*: list(num) */) as null
	multiz_levels[level] = traits

/// Joins level z to the level above it (linked = TRUE) or parts them. Logged: a stray link joins unrelated levels vertically.
/// Parts any other link up from z, and any other link down into z + 1 (link_decks()), first: a level has one deck above and one below.
/datum/system/mapping/proc/link_level_up(z as num, linked = TRUE as num) as null
	if(!isnum(z) || z < 1)
		stack_trace("link_level_up: bad level [z]")
		return
	part_deck_link(z)
	if(linked)
		for(var/lower in deck_links)
			var/list/link /*: list(num) */ = deck_links[lower]
			if(link[1] == z + 1)
				part_deck_link(lower)
				break
		if(!(z in z_links_up))
			log_mapping("multiz: level [z] joined to the level above")
		include_z_links_up(z)
	else
		if(z in z_links_up)
			log_mapping("multiz: level [z] parted from the level above")
		remove_z_links_up(z)

/// Joins deck `lower` to deck `upper` above it, the cell over lower's x, y being upper's x + dx, y + dy (continuous_space.md step 4: a deck need not
/// be the next level in storage, and its origin need not be the one below it). The next level with no shift is link_level_up()'s link (z_links_up);
/// any other is a deck_links entry. Parts lower's link up and upper's link down first. Refused (FALSE, logged) for a level outside the world, a
/// level linked to itself, or a link that would close a loop. Logged.
/datum/system/mapping/proc/link_decks(lower as num, upper as num, dx = 0 as num, dy = 0 as num) as num
	if(!isnum(lower) || !isnum(upper) || lower != round(lower) || upper != round(upper) || lower < 1 || upper < 1 || lower > world.maxz || upper > world.maxz || lower == upper || dx != round(dx) || dy != round(dy))
		log_mapping("multiz: refused a deck link from level [lower] to [upper] shifted [dx],[dy]")
		return FALSE
	// A loop: upper is already below lower (parting the old links cuts neither the way down from lower nor the way into upper from above).
	var/level /*: num|null */ = deck_below(lower)
	for(var/guard in 1 to world.maxz)
		if(isnull(level))
			break
		if(level == upper)
			log_mapping("multiz: refused a deck link from level [lower] to [upper]: [upper] is already below [lower] (a loop)")
			return FALSE
		level = deck_below(level)
	part_deck_link(lower)
	var/below /*: num|null */ = deck_below(upper)
	if(!isnull(below))
		part_deck_link(below)
	if(upper == lower + 1 && !dx && !dy)
		link_level_up(lower)
		return TRUE
	var/alist/next = alist()
	for(var/other in deck_links)
		next[other] = deck_links[other]
	next[lower] = list(upper, dx, dy)
	set_deck_links(next)
	log_mapping("multiz: level [lower] joined to level [upper] above it, its cells shifted [dx],[dy]")
	return TRUE

/// Parts level z from whatever deck is linked above it (either form). Logged when there was one.
/datum/system/mapping/proc/part_deck_link(z as num) as null
	if(deck_links?[z])
		var/list/link /*: list(num) */ = deck_links[z]
		var/alist/next = alist()
		var/kept = 0
		for(var/lower in deck_links)
			if(lower != z)
				next[lower] = deck_links[lower]
				kept++
		set_deck_links(kept ? next : null)
		log_mapping("multiz: level [z] parted from level [link[1]] above it (shifted [link[2]],[link[3]])")
	if(z in z_links_up)
		log_mapping("multiz: level [z] parted from the level above")
		remove_z_links_up(z)

/// deck_links' setter: the table is read by the vertical helpers a requirement may ask (patching a ceiling needs a level above).
/datum/system/mapping/proc/set_deck_links(alist/value /*: alist(num = list(num))|null */) as null
	deck_links = value
	tracked_changed(src, nameof(deck_links))

SETTER(/datum/system/mapping, deck_links)

/// Replaces the set of levels joined to the level above them.
/datum/system/mapping/proc/set_level_links_up(list/levels /*: list(num) */) as null
	set_z_links_up(levels ? levels.Copy() : null)

/datum/system/mapping/proc/register_map_template(datum/map_template/template) as null
	map_templates[template.name] = template


/datum/system/mapping/proc/set_engine_loader(obj/effect/landmark/engine_loader/loader) as null
	rel_set(src, nameof(engine_loader), loader)

// ---- The spatial contract (doc/rewrite/proposals/continuous_space.md, "One spatial model") ----
// Every loaded level resolves to a space (a physical coordinate domain), a frame (for now one stationary frame per map or site, with an
// identity transform) and a deck (its index in the frame's stack of linked levels, bottom deck 1, and its elevation in decks above the
// bottom deck). Nothing here is stored: an identity is derived on each ask from the facts their own writers keep, so it cannot disagree
// with them: the level links (z_links_up, written only by link_level_up() and set_level_links_up()), SSexpedition's sites, the map's
// station_levels and zlevels datums, the overmap sector registry and GLOB.map_templates_loaded. A level none of them names has no
// identity, and every query on it answers "unknown" (null, FALSE, SPATIAL_EDGE_UNRESOLVED), never "clear".

/// One level's spatial identity, a value made per ask by SSmapping.level_identity(); never stored, so it never goes stale.
/datum/level_identity
	/// The backing level (storage only: two levels are related through their frame and deck, never through their numbers).
	var/z = 0 as num
	/// LEVEL_OWNER_*: which fact named the frame.
	var/owner_kind = "" as text
	/// The physical coordinate domain. Two atoms have a distance only when their spaces are the same.
	var/space_id = "" as text
	/// The frame within the space: one per deck stack, identity transform.
	var/frame_id = "" as text
	/// 1 for the bottom deck of the frame, counting up through the level links.
	var/deck = 0 as num
	var/deck_count = 0 as num
	/// Exterior elevation in decks above the frame's bottom deck.
	var/elevation = 0 as num
	/// The frame's levels, bottom deck first.
	var/list/frame_levels //: list(num)
	/// Where this deck's x, y = 0, 0 lies in the frame (the bottom deck's coordinates): the sum of the link shifts from the bottom deck up to this one
	/// (SSmapping.deck_shift()). A turf's frame position is its x, y minus this. 0, 0 unless a link shifts its deck.
	var/origin_x = 0 as num
	var/origin_y = 0 as num

/datum/level_identity/New(level as num, kind as text, owner_key as text, list/stack /*: list(num) */, deck_origin_x = 0 as num, deck_origin_y = 0 as num)
	..()
	z = level
	owner_kind = kind
	space_id = owner_key
	frame_id = "[owner_key]@[stack[1]]"
	deck = stack.Find(level)
	deck_count = length(stack)
	elevation = deck - 1
	frame_levels = stack
	origin_x = deck_origin_x
	origin_y = deck_origin_y

/// The level linked above `z`, or null. The one place that reads what an entry of z_links_up means (link_level_up(z) joins z to z + 1).
/// With `links` (an alist of lower level = upper level) that table is read instead: the resolution of a link that is not numerically adjacent.
/datum/system/mapping/proc/deck_above(z as num, alist/links /*: alist(num = num)|null */ = null) as num|null
	if(!isnum(z) || z != round(z) || z < 1 || z > world.maxz)
		return null
	if(links)
		var/above /*: num|null */ = links[z]
		return isnum(above) && above >= 1 && above <= world.maxz ? above : null
	if(deck_links)
		var/list/link /*: list(num)|null */ = deck_links[z]
		if(link)
			return link[1] <= world.maxz ? link[1] : null
	if(z >= world.maxz || !(z in z_links_up))
		return null
	return z + 1

/// The level linked below `z`, or null (deck_above() read the other way; with `links`, the first lower level that names z).
/datum/system/mapping/proc/deck_below(z as num, alist/links /*: alist(num = num)|null */ = null) as num|null
	if(!isnum(z) || z != round(z) || z < 1 || z > world.maxz)
		return null
	if(links)
		for(var/lower in links)
			if(links[lower] == z && isnum(lower) && lower >= 1 && lower <= world.maxz)
				return lower
		return null
	for(var/lower in deck_links)
		var/list/link /*: list(num) */ = deck_links[lower]
		if(link[1] == z)
			return lower
	if(z <= 1 || !((z - 1) in z_links_up))
		return null
	return z - 1

/// The planar shift of the link from `z` in `dir` (UP or DOWN), list(dx, dy): the cell over (or under) x, y is the linked deck's x + dx, y + dy.
/// list(0, 0) for an unshifted link or none.
/datum/system/mapping/proc/deck_shift(z as num, dir as num) as /list /*returns: list(num)*/
	if(dir == UP)
		var/list/up /*: list(num)|null */ = deck_links?[z]
		return up ? list(up[2], up[3]) : list(0, 0)
	for(var/lower in deck_links)
		var/list/link /*: list(num) */ = deck_links[lower]
		if(link[1] == z)
			return list(-link[2], -link[3])
	return list(0, 0)

/// The turf over (UP) or under (DOWN) turf T through the logical deck links: the linked deck's cell at T's x, y plus the link's shift (deck_shift()),
/// or null where no deck is linked or the shifted cell is off the level. The one place the cell above or below a turf is found through the deck
/// links: GetAbove(), GetBelow() and edge_target() ask it. A pure query of the links (requirements read it reactively): up or down from a page of
/// the live exterior route (a backing level, linked to nothing) is null here; that is edge_target()'s and exterior_vertical_step()'s, through
/// exterior_route.vertical_cell().
/datum/system/mapping/proc/vertical_turf(turf/T, dir as num) as /turf
	if(!T || (dir != UP && dir != DOWN))
		return null
	var/level /*: num|null */ = dir == UP ? deck_above(T.z) : deck_below(T.z)
	if(isnull(level))
		return null
	if(!deck_links)
		return locate(T.x, T.y, level)
	var/list/shift /*: list(num) */ = deck_shift(T.z, dir)
	return locate(T.x + shift[1], T.y + shift[2], level)

/// How many decks `to_z` is above `from_z` in one deck stack (negative: below; 0: the same level), through the links; null when they are not in one
/// stack. A comparison of which deck is higher, never of level numbers (a deck above need not have the higher number).
/datum/system/mapping/proc/decks_between(from_z as num, to_z as num) as num|null
	if(from_z == to_z)
		return 0
	var/level /*: num|null */ = from_z
	for(var/up in 1 to world.maxz)
		level = deck_above(level)
		if(isnull(level))
			break
		if(level == to_z)
			return up
	level = from_z
	for(var/down in 1 to world.maxz)
		level = deck_below(level)
		if(isnull(level))
			break
		if(level == to_z)
			return -down
	return null

/// Which way level `to_z` lies from `from_z` vertically: decks_between() where they share a deck stack, else the difference of their level numbers
/// (what every caller compared before deck links: unchanged for unlinked levels and for the usual next-level links).
/proc/deck_dz(from_z as num, to_z as num) as num
	var/decks /*: num|null */ = SSmapping?.decks_between(from_z, to_z)
	return isnull(decks) ? to_z - from_z : decks

/// deck_dz() of two atoms' turfs, and on the live exterior route the difference of their canonical decks (two pages of different decks may share a
/// backing level, or lie on levels in any order). 0 when either is nowhere.
/proc/deck_dz_of(atom/from, atom/to) as num
	var/turf/TF = get_turf(from)
	var/turf/TT = get_turf(to)
	if(!TF || !TT)
		return 0
	var/datum/exterior_route/R = SSmapping?.exterior_route
	if(R && R.places(TF) && R.places(TT))
		var/list/cf /*: list(num) */ = R.canonical_of(TF)
		var/list/ct /*: list(num) */ = R.canonical_of(TT)
		return ct[3] - cf[3]
	if(TF.z == TT.z)
		return 0
	return deck_dz(TF.z, TT.z)

/// The vertical links the live exterior route holds between the backing levels of its pages one deck over another, for the air only
/// (SSair.push_z_links() adds them where no deck link is): list(lower z, upper z, dx, dy, ...) (exterior_route.vertical_links()). Not deck
/// links: GetAbove()/GetBelow(), deck_above() and the frames never see them. Empty with no route.
/datum/system/mapping/proc/route_z_links() as /list /*returns: list(num)*/
	var/list/links /*: list(num) */ = exterior_route?.vertical_now
	return links ? links.Copy() : list()

/// The levels of `z`'s frame, bottom deck first, followed through the links (a loop in the links stops at the first repeat), or null for a z outside the world.
/datum/system/mapping/proc/deck_stack(z as num, alist/links /*: alist(num = num)|null */ = null) as /list /*returns: list(num)*/
	if(!isnum(z) || z != round(z) || z < 1 || z > world.maxz)
		return null
	var/list/stack /*: list(num) */ = list(z)
	var/level = z
	for(var/guard in 1 to world.maxz)
		var/below = deck_below(level, links)
		if(isnull(below) || (below in stack))
			break
		stack.Insert(1, below)
		level = below
	level = z
	for(var/guard in 1 to world.maxz)
		var/above = deck_above(level, links)
		if(isnull(above) || (above in stack))
			break
		stack += above
		level = above
	return stack

/// Who owns a deck stack: list(LEVEL_OWNER_*, key), the key naming the space; or null when no map fact names any of its levels.
/// Asked in order: an expedition site, the station's levels, an overmap sector, an exterior route's backing level, a loaded template, an
/// authored map level.
/datum/system/mapping/proc/stack_owner(list/stack /*: list(num) */) as /list /*returns: list(text)*/
	for(var/level in stack)
		var/datum/expedition_site/site = SSexpedition?.site_on_level(level)
		if(site)
			return list(LEVEL_OWNER_SITE, "[LEVEL_OWNER_SITE]:[site.deck_levels?[1] || site.z_level]")
	for(var/level in stack)
		if(level in using_map?.station_levels)
			return list(LEVEL_OWNER_STATION, "[LEVEL_OWNER_STATION]:[using_map.path]")
	for(var/level in stack)
		var/obj/effect/overmap/visitable/sector = get_overmap_sector(level)
		if(sector)
			var/root = level
			for(var/sector_level in sector.map_z)
				if(isnum(sector_level) && sector_level < root)
					root = sector_level
			return list(LEVEL_OWNER_SECTOR, "[LEVEL_OWNER_SECTOR]:[root]")
	for(var/level in stack)
		var/route_space = exterior_backing_space(level)
		if(route_space)
			return list(LEVEL_OWNER_BACKING, route_space)
	for(var/level in stack)
		// The loader's per-level record (template_level_name()), so two loads of one template are two places: the space is keyed by the
		// stack's bottom level as well as the template's name.
		var/template_name = template_level_name(level)
		if(template_name)
			return list(LEVEL_OWNER_TEMPLATE, "[LEVEL_OWNER_TEMPLATE]:[template_name]@[stack[1]]")
	for(var/level in stack)
		var/datum/map_z_level/authored = using_map?.zlevels["[level]"]
		if(authored)
			return list(LEVEL_OWNER_MAP, "[LEVEL_OWNER_MAP]:[using_map.path]:[authored.name || level]")
	return null

/// Level `z`'s space, frame and deck, or null when no map fact names it. Stable while the facts are: a release of the level
/// (relation_drop_z()) changes none of them. `links` resolves through that table instead of the live links (see deck_above()).
/datum/system/mapping/proc/level_identity(z as num, alist/links /*: alist(num = num)|null */ = null) as /datum/level_identity
	var/list/stack /*: list(num) */ = deck_stack(z, links)
	if(!stack)
		return null
	var/list/owner /*: list(text) */ = stack_owner(stack)
	if(!owner)
		return null
	var/ox = 0
	var/oy = 0
	if(deck_links && !links)
		for(var/level in stack)
			if(level == z)
				break
			var/list/shift /*: list(num) */ = deck_shift(level, UP)
			ox += shift[1]
			oy += shift[2]
	return new /datum/level_identity(z, owner[1], owner[2], stack, ox, oy)

/// TRUE when A and B are both on identified levels of one space. FALSE for anything unknown (off the map, an unidentified level).
/datum/system/mapping/proc/same_space(atom/A, atom/B) as num
	var/turf/TA = get_turf(A)
	var/turf/TB = get_turf(B)
	if(!TA || !TB)
		return FALSE
	if(exterior_route?.places(TA) && exterior_route.places(TB))
		return TRUE // both on the route's anchor deck or its pages: one space, one frame
	var/datum/level_identity/IA = level_identity(TA.z)
	if(!IA)
		return FALSE
	if(TA.z == TB.z)
		return TRUE
	var/datum/level_identity/IB = level_identity(TB.z)
	return !!(IB && IA.space_id == IB.space_id)

/// B's position relative to A in A's frame: list(dx, dy, decks up), in tiles and decks. Null when either is off the map, on an
/// unidentified level, in another space, or in another frame of the space (no transform between frames is authored yet).
/datum/system/mapping/proc/displacement(atom/A, atom/B) as /list /*returns: list(num)*/
	var/turf/TA = get_turf(A)
	var/turf/TB = get_turf(B)
	if(!TA || !TB)
		return null
	if(exterior_route?.places(TA) && exterior_route.places(TB))
		// The route's decks and their pages are one frame: the difference of their canonical cells and decks, whatever backing level holds them.
		// Exact whenever the true difference is at most 2^24 (cell_delta(): wide page coordinates, far frames); past it x and y saturate at
		// +-2^24 and a fourth entry, TRUE, says so.
		var/list/ca /*: list(num) */ = exterior_route.canonical_of(TA)
		var/list/cb /*: list(num) */ = exterior_route.canonical_of(TB)
		var/list/d /*: list(num) */ = exterior_route.cell_delta(ca, cb)
		return d[3] ? list(d[1], d[2], cb[3] - ca[3], TRUE) : list(d[1], d[2], cb[3] - ca[3])
	var/datum/level_identity/IA = level_identity(TA.z)
	var/datum/level_identity/IB = TA.z == TB.z ? IA : level_identity(TB.z)
	if(!IA || !IB || IA.space_id != IB.space_id || IA.frame_id != IB.frame_id)
		return null
	// Each deck's own x, y less its origin in the frame: a shifted deck (link_decks()) is measured where it lies over the deck below.
	return list((TB.x - IB.origin_x) - (TA.x - IA.origin_x), (TB.y - IB.origin_y) - (TA.y - IA.origin_y), IB.elevation - IA.elevation)

/// What lies across the `dir` edge of turf T (SPATIAL_EDGE_*). A query, not a route: crossing still goes through the movement code.
/datum/system/mapping/proc/edge_kind(turf/T, dir as num) as num
	if(!istype(T))
		return SPATIAL_EDGE_UNRESOLVED
	return edge_kind_on(T, dir, level_identity(T.z))

/// edge_kind() with T's level identity already in hand (the census asks it for every perimeter turf of a level).
/datum/system/mapping/proc/edge_kind_on(turf/T, dir as num, datum/level_identity/here) as num
	var/list/across /*: tuple(num, /turf|null) */ = edge_target_on(T, dir, here)
	return across[1]

/// The one edge resolution (continuous_space.md step 4): what lies across the `dir` edge of T and where a crossing lands, list(SPATIAL_EDGE_*,
/// turf or null). Every kind of edge is answered here the same way: a step on the level, the linked deck above or below (UP, DOWN), a page seam
/// of the live exterior route, a dock seam, a sealed or mission-governed edge, the map's transit link. The turf is set only when the crossing
/// lands on a known cell (CONTINUOUS and PORTAL); a transit link's destination is its policy's choice, and anything unknown is no turf.
/datum/system/mapping/proc/edge_target(turf/T, dir as num) as /list /*returns: tuple(num, /turf|null)*/
	if(!istype(T))
		return list(SPATIAL_EDGE_UNRESOLVED, null)
	return edge_target_on(T, dir, level_identity(T.z))

/// Places level `z` in the live exterior route's space (exterior_route.place_level(): its cells at canonical x + ox, y + oy of route deck
/// `deck`). FALSE with no live route or when the route refuses (logged).
/datum/system/mapping/proc/place_exterior_level(z as num, deck as num, ox as num, oy as num, name as text) as num
	return exterior_route?.live ? exterior_route.place_level(z, deck, ox, oy, name) : FALSE

/// Takes level `z` out of the live exterior route's space (exterior_route.unplace_level()). FALSE when it was not placed.
/datum/system/mapping/proc/unplace_exterior_level(z as num, why as text) as num
	return exterior_route ? exterior_route.unplace_level(z, why) : FALSE

/// The offset of the next expedition site in the live route's space (exterior_route.site_offset()), or null with no live route.
/datum/system/mapping/proc/exterior_site_offset() as /list /*returns: list(num)*/
	return exterior_route?.live ? exterior_route.site_offset() : null

/// The live exterior route's deck count (0 with none).
/datum/system/mapping/proc/exterior_deck_count() as num
	return exterior_route?.live ? length(exterior_route.decks) : 0

/// edge_target() with T's level identity already in hand.
/datum/system/mapping/proc/edge_target_on(turf/T, dir as num, datum/level_identity/here) as /list /*returns: tuple(num, /turf|null)*/
	if(!istype(T) || !dir)
		return list(SPATIAL_EDGE_UNRESOLVED, null)
	if(exterior_route?.places(T))
		if(dir != UP && dir != DOWN)
			// On the route the next cell is resolved through the spatial mapping, not the backing grid: continuous where its page is resident,
			// unresolved (a page to request, never clear) where it is not. The route's anchor deck is the frame, whatever names its level.
			var/next = exterior_route.next_cell(T, dir, null, FALSE)
			return isturf(next) ? list(SPATIAL_EDGE_CONTINUOUS, next) : list(SPATIAL_EDGE_UNRESOLVED, null)
		if(!exterior_route.fixed_level(T.z))
			// Up or down from a page: the canonical cell one deck up or down (vertical_cell()); past the route's top or bottom deck is sealed.
			var/through = exterior_route.vertical_cell(T, dir)
			if(isturf(through))
				return list(SPATIAL_EDGE_CONTINUOUS, through)
			return list(through == EXTERIOR_STEP_REFUSED ? SPATIAL_EDGE_UNRESOLVED : SPATIAL_EDGE_SEALED, null)
	if(!here)
		return list(SPATIAL_EDGE_UNRESOLVED, null)
	if(dir == UP || dir == DOWN)
		// Through the logical link (deck_above()/deck_below() and its shift: vertical_turf()); past the frame's top or bottom deck is closed, as is
		// a shifted cell that falls off the linked level.
		var/turf/across = vertical_turf(T, dir)
		return across ? list(SPATIAL_EDGE_CONTINUOUS, across) : list(SPATIAL_EDGE_SEALED, null)
	var/turf/next = get_step(T, dir)
	if(next)
		// A step that lands on another backing level is a dock seam (code/host/adjacent.dm): a real connection, never the same grid.
		return list(next.z == T.z ? SPATIAL_EDGE_CONTINUOUS : SPATIAL_EDGE_PORTAL, next)
	if(T.z in using_map?.sealed_levels)
		return list(SPATIAL_EDGE_SEALED, null)
	if(here.owner_kind == LEVEL_OWNER_SITE)
		return list(SPATIAL_EDGE_MISSION, null)
	var/old /*: text */ = legacy_edge_outcome(T)
	if(old == LEGACY_EDGE_OVERMAP || old == LEGACY_EDGE_RANDOM)
		// The map keeps its transit here on purpose (overmap travel, or randomized level transit through accessible_z_levels): an explicit
		// link to a place its policy picks, not a physical continuation.
		return list(SPATIAL_EDGE_TRANSIT, null)
	return list(SPATIAL_EDGE_UNRESOLVED, null)

/// A SPATIAL_EDGE_* value's name, for logs and the census.
/proc/spatial_edge_name(kind as num) as text
	switch(kind)
		if(SPATIAL_EDGE_CONTINUOUS)
			return "continuous"
		if(SPATIAL_EDGE_SEALED)
			return "sealed"
		if(SPATIAL_EDGE_PORTAL)
			return "portal"
		if(SPATIAL_EDGE_MISSION)
			return "mission-governed"
		if(SPATIAL_EDGE_TRANSIT)
			return "transit link"
	return "unresolved"
