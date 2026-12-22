// Continuous exterior space, step 4 of doc/rewrite/proposals/continuous_space.md: one edge resolution for every kind of edge (SSmapping.edge_target(),
// the vertical helpers through the deck links, the map's transit link as its own kind), the fields across a page seam (gas and heat through the
// route's seam connection, vg_set_seam_links()), sight and hearing across a seam (exterior_view() in dview() and hear(), can_see()), starlight across
// a seam (exterior_turfs_around()) and the same-level distance gate (exterior_deck_dist()). Each seam test runs one scene wholly inside a page and
// again straddling a seam (the deck's edge, and two pages), and compares the records line for line, as step 3's translation test does. A route on
// an empty pooled level as its deck, pages of 23 cells (begin_route() in exterior_route_tests.dm). Nothing here generates an expedition station.

/// Every edge of every identified level is answered by the one resolution: edge_target()'s kind is edge_kind()'s, a step on the level or across a
/// dock seam lands on get_step()'s turf, up and down land on GetAbove()/GetBelow() (which read the deck links), the map's transit edges are named
/// as transit links, and the census lists no legacy transit and no raw vertical step that leaves the links.
/datum/unit_test/spatial_edge_target_resolves_every_edge/Run()
	var/transit = 0
	var/looked = 0
	for(var/z in 1 to world.maxz)
		var/datum/level_identity/here = SSmapping.level_identity(z)
		if(!here)
			continue
		var/list/probes /*: list(/turf) */ = list(locate(1, 1, z), locate(world.maxx, world.maxy, z), locate(2, round(world.maxy / 2), z), locate(round(world.maxx / 2), 2, z))
		for(var/turf/T as anything in probes)
			for(var/dir in GLOB.cardinals_multiz)
				looked++
				var/list/across /*: tuple(num, /turf|null) */ = SSmapping.edge_target(T, dir)
				TEST_ASSERT_EQUAL(across[1], SSmapping.edge_kind(T, dir), "z[z] [T.x],[T.y] [dir2text(dir)]: edge_target() and edge_kind() agree")
				switch(across[1])
					if(SPATIAL_EDGE_CONTINUOUS, SPATIAL_EDGE_PORTAL)
						var/turf/expected = dir == UP ? GetAbove(T) : (dir == DOWN ? GetBelow(T) : get_step(T, dir))
						TEST_ASSERT_EQUAL(across[2], expected, "z[z] [T.x],[T.y] [dir2text(dir)]: a known crossing lands on the linked cell")
					if(SPATIAL_EDGE_TRANSIT)
						transit++
						var/old /*: text */ = SSmapping.legacy_edge_outcome(T)
						TEST_ASSERT(old == LEGACY_EDGE_OVERMAP || old == LEGACY_EDGE_RANDOM, "z[z] [T.x],[T.y] [dir2text(dir)]: a transit link is where the map runs its transit ([old])")
						TEST_ASSERT_NULL(across[2], "a transit link names no cell: its policy picks the place")
					else
						TEST_ASSERT_NULL(across[2], "z[z] [T.x],[T.y] [dir2text(dir)]: no known crossing, no cell")
		var/list/connected /*: list(num) */ = GetConnectedZlevels(z)
		TEST_ASSERT_EQUAL(length(connected ^ here.frame_levels), 0, "z[z]: GetConnectedZlevels() is the frame's deck stack ([jointext(connected, ",")] / [jointext(here.frame_levels, ",")])")
		TEST_ASSERT_EQUAL(connected[1], z, "z[z]: GetConnectedZlevels() names z first")
	log_world("SPATIAL EDGES: [looked] probe edge(s), [transit] transit link(s)")
	var/list/rows /*: list(/datum/spatial_disagreement) */ = SSmapping.spatial_census()
	for(var/datum/spatial_disagreement/row as anything in rows)
		TEST_ASSERT(row.policy != SPATIAL_POLICY_LEGACY_TRANSIT, "census: z[row.z] [row.check]: the map's transit is a named link, not an unresolved edge ([row.old_value] / [row.new_value])")
		TEST_ASSERT(row.policy != SPATIAL_POLICY_VERTICAL, "census: z[row.z] [row.check]: old [row.old_value] / new [row.new_value] (a vertical step that leaves the links)")

/// The vertical helpers follow the live links, and a link that is parted leaves them nothing: GetAbove()/GetBelow(), edge_target(UP/DOWN) and
/// GetConnectedZlevels() all answer from deck_above()/deck_below().
/datum/unit_test/spatial_vertical_helpers_follow_links/Run()
	var/first = using_map.get_empty_zlevel()
	var/second = using_map.get_empty_zlevel()
	defer_cleanup(src, PROC_REF(give_back), first, second)
	var/list/links_before /*: list(num) */ = LAZYCOPY(mapping_z_links_up())
	defer_cleanup(SSmapping, TYPE_PROC_REF(/datum/system/mapping, set_level_links_up), links_before)
	var/lower = min(first, second)
	var/upper = max(first, second)
	var/turf/T = locate(7, 9, lower)
	TEST_ASSERT_NULL(GetAbove(T), "an unlinked level has nothing above")
	if(upper != lower + 1)
		log_world("SPATIAL VERTICAL: the pool gave z[first] and z[second], not neighbouring levels: the live links join z to z + 1 only, so the link half is skipped")
		return
	log_world("SPATIAL VERTICAL: linking z[lower] up to z[upper]")
	SSmapping.link_level_up(lower)
	TEST_ASSERT_EQUAL(GetAbove(T), locate(7, 9, upper), "GetAbove() lands on the linked deck")
	TEST_ASSERT_EQUAL(GetBelow(locate(7, 9, upper)), T, "GetBelow() lands back")
	TEST_ASSERT(HasAbove(lower) && HasBelow(upper), "HasAbove()/HasBelow() see the link")
	TEST_ASSERT((upper in GetConnectedZlevels(lower)) && (lower in GetConnectedZlevels(upper)), "the levels are connected")
	SSmapping.link_level_up(lower, FALSE)
	TEST_ASSERT_NULL(GetAbove(T), "a parted link leaves nothing above")
	TEST_ASSERT_NULL(GetBelow(locate(7, 9, upper)), "nor below")
	TEST_ASSERT_EQUAL(length(GetConnectedZlevels(lower)), 1, "nor connected")

/datum/unit_test/spatial_vertical_helpers_follow_links/proc/give_back(lower as num, upper as num) as null
	using_map.cache_empty_zlevel(upper)
	using_map.cache_empty_zlevel(lower)

/// The same-level distance gate: off a route exterior_deck_dist() is get_dist() on one level and null across levels; on a route a deck cell and
/// a page cell are as far apart as their canonical cells, and link_in_range() reads it.
/datum/unit_test/exterior/deck_dist_is_the_same_level_gate/Run()
	var/turf/A = locate(10, 10, run_loc_floor_bottom_left.z)
	var/turf/B = locate(14, 12, run_loc_floor_bottom_left.z)
	TEST_ASSERT_EQUAL(exterior_deck_dist(A, B), get_dist(A, B), "one level, no route: get_dist()")
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	TEST_ASSERT_NULL(exterior_deck_dist(A, locate(10, 10, anchor)), "two unrelated levels have no deck distance")
	lease_box(R, -3, 60, 1, 60)
	var/turf/deck_cell = R.owner_turf(3, 60)
	var/turf/page_cell = R.owner_turf(-2, 60)
	TEST_ASSERT(deck_cell.z != page_cell.z, "the cells are on two levels")
	TEST_ASSERT_EQUAL(exterior_deck_dist(deck_cell, page_cell), 5, "a deck cell and a page cell are five canonical cells apart")
	TEST_ASSERT(deck_cell.link_in_range(page_cell, 5) && !deck_cell.link_in_range(page_cell, 4), "link_in_range() measures the canonical cells")

/// Across a seam a crossing lands where the route says: before the page is leased the deck's edge is unresolved (no cell), after it the next cell
/// is the page's turf of the canonical neighbour; a page has nothing above it. The seam connection follows the pages: published while a page is
/// beside a live cell, removed with the route.
/datum/unit_test/exterior/edge_target_through_seams/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/turf/edge = locate(2, 60, anchor)
	var/list/before /*: tuple(num, /turf|null) */ = SSmapping.edge_target(edge, WEST)
	TEST_ASSERT_EQUAL(before[1], SPATIAL_EDGE_UNRESOLVED, "an unleased page is unresolved")
	TEST_ASSERT_NULL(before[2], "and names no cell")
	TEST_ASSERT_EQUAL(R.seam_faces, 0, "no page: no seam connection")
	lease_box(R, 1, 60, 1, 60)
	var/list/after /*: tuple(num, /turf|null) */ = SSmapping.edge_target(edge, WEST)
	TEST_ASSERT_EQUAL(after[1], SPATIAL_EDGE_CONTINUOUS, "a resident page continues the deck")
	TEST_ASSERT_EQUAL(after[2], R.owner_turf(1, 60), "onto the canonical neighbour's live turf")
	TEST_ASSERT(after[2] != get_step(edge, WEST), "not the backing level's perimeter")
	var/list/up /*: tuple(num, /turf|null) */ = SSmapping.edge_target(R.owner_turf(1, 60), UP)
	TEST_ASSERT_EQUAL(up[1], SPATIAL_EDGE_SEALED, "a page of a one-deck route has nothing above it (past the top deck is sealed)")
	TEST_ASSERT(R.seam_faces >= 23, "the page's east side is joined to the deck for the fields ([R.seam_faces] faces)")
	TEST_ASSERT(R.seam_revision > 0, "at a published grid revision")

// ---- The seam-translation scenes ----

/// A two-cell scene's placements, list(origin x, origin y) each, its cells u 0 and u 1 heading west: wholly inside page (-2, 0) (canonical
/// x -44..-22), across the deck's west edge (u 0 the deck's x 2, u 1 the page's x 1), across the seam of pages -1 and -2 (x -21 | -22).
/// The scenes run west (u grows west, v grows south).
/datum/unit_test/exterior/proc/seam_placements() as /list /*returns: list(list(num))*/
	return list(list(-30, 13), list(2, 60), list(-21, 13))

/// The live turf of a scene cell (u, v) heading west from origin ox, oy.
/datum/unit_test/exterior/proc/west_cell(datum/exterior_route/R, ox as num, oy as num, u as num, v as num) as /turf
	return R.owner_turf(ox - u, oy - v)

/// TRUE when two records are equal line for line; logs the first difference.
/datum/unit_test/exterior/proc/records_match(list/a /*: list(text) */, list/b /*: list(text) */, what as text) as num
	for(var/i in 1 to max(length(a), length(b)))
		var/x = i <= length(a) ? a[i] : "(none)"
		var/y = i <= length(b) ? b[i] : "(none)"
		if(x != y)
			TEST_FAIL("[what]: record [i] differs: mid-page \"[x]\", across the seam \"[y]\"")
			return FALSE
	return TRUE

/// A room of two cells straddling a seam is one room: the warmer cell's gas flows into the cooler one and the room holds what it had, nothing
/// leaks into the backing cells the seam displaced, and a breach in its far wall vents it. The same room run inside one page gives the same
/// record, frame for frame.
/datum/unit_test/exterior/sealed_room_holds_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(room_scene(R, at[1], at[2]))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR SEAM ROOM: mid-page record: [jointext(inside, " | ")]")
	TEST_ASSERT(records_match(inside, records[2], "the room across the deck's edge"), "the room across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "the room across two pages"), "the room across two pages matches mid-page")

/// One run of the room with its first cell at canonical ox, oy (cells u 0 and 1 heading west, walled round; the breach is the wall at u 2).
/// Returns the record: each cell's pressure and temperature after the frames, then after the breach.
/datum/unit_test/exterior/sealed_room_holds_across_seam/proc/room_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_box(R, ox + 1, oy - 1, ox - 2, oy + 1)
	var/list/made /*: list(/turf) */ = list()
	for(var/u in -1 to 2)
		for(var/v in -1 to 1)
			var/turf/T = west_cell(R, ox, oy, u, v)
			TEST_ASSERT_NOTNULL(T, "room cell [u],[v] is live")
			made += T.ChangeTurf((v == 0 && (u == 0 || u == 1)) ? /turf/simulated/floor : /turf/simulated/wall)
	var/turf/simulated/floor/A = west_cell(R, ox, oy, 0, 0)
	var/turf/simulated/floor/B = west_cell(R, ox, oy, 1, 0)
	TEST_ASSERT(istype(A) && istype(B), "the room's two floors are made")
	atmos_test_fill_standard_air(A, T20C)
	atmos_test_fill_standard_air(B, T20C * 2)
	A.air_update_turf(TRUE, FALSE)
	B.air_update_turf(TRUE, FALSE)
	var/start_moles = A.turf_air().total_moles() + B.turf_air().total_moles()
	for(var/i in 1 to 3)
		SSair.run_gas_frames(4)
		record += "frame [i * 4] A [round(A.turf_air().return_pressure(), 1)] kPa [round(A.turf_air().return_temperature(), 1)] K B [round(B.turf_air().return_pressure(), 1)] kPa [round(B.turf_air().return_temperature(), 1)] K"
	var/held = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(abs(held - start_moles) < 0.01 * start_moles, "at [ox],[oy] the sealed room held its gas ([start_moles] -> [held] mol)")
	TEST_ASSERT(abs(A.turf_air().return_pressure() - B.turf_air().return_pressure()) < 2, "at [ox],[oy] the room is one room: its cells evened out ([A.turf_air().return_pressure()] / [B.turf_air().return_pressure()] kPa)")
	record += "held [round(held / start_moles, 0.01)]"
	var/turf/breach = west_cell(R, ox, oy, 2, 0)
	breach = breach.ChangeTurf(/turf/space)
	made += breach
	SSair.run_gas_frames(8)
	var/left = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(left < 0.5 * start_moles, "at [ox],[oy] a breach in the far wall vents the room ([left] of [start_moles] mol left)")
	record += "breached [left < 0.5 * start_moles ? "vented" : "held"]"
	for(var/turf/T as anything in made)
		if(!QDELETED(T))
			T.ChangeTurf(/turf/space)

/// Who hears and sees a speaker beside a seam is who would mid-page: a listener three cells away across the seam, not one behind a wall in line,
/// not one out of range, and none of the backing level's storage; dview() (visible_message(), say, emotes), hear() (get_mobs_in_view()) and
/// can_see() agree with their mid-page answers.
/datum/unit_test/exterior/sight_and_hearing_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	var/crossings = GLOB.exterior_view_crossings
	for(var/list/at /*: list(num) */ as anything in list(list(-30, 13), list(4, 60), list(-19, 13)))
		records += list(hearing_scene(R, at[1], at[2]))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR SEAM SIGHT: mid-page record: [jointext(inside, " | ")]")
	TEST_ASSERT(("dview L1,L4" in inside) && ("hear L1,L4" in inside), "mid-page the speaker reaches the clear listeners only")
	TEST_ASSERT(GLOB.exterior_view_crossings > crossings, "the seam runs rebuilt their view lists")
	TEST_ASSERT(records_match(inside, records[2], "sight across the deck's edge"), "sight across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "sight across two pages"), "sight across two pages matches mid-page")

/// One run: the speaker at canonical ox, oy; L1 three cells west, L2 five west behind a wall at four, L3 nine west (out of range), L4 two west and
/// two south. Returns the record.
/datum/unit_test/exterior/sight_and_hearing_across_seam/proc/hearing_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	lease_box(R, ox + 7, oy - 7, ox - 10, oy + 7)
	// The scene starts from clear cells: smoke an earlier test's blast spread onto the deck's cells (it drifts in on timers after that test
	// ends and lingers ten seconds) is cleared, logged, so only the scene's own wall stops sight.
	var/smoke = 0
	for(var/dy in -7 to 7)
		for(var/dx in -10 to 7)
			var/turf/C = R.owner_turf(ox - dx, oy - dy)
			for(var/obj/effect/effect/smoke/S in C)
				qdel(S)
				smoke++
	if(smoke)
		log_world("EXTERIOR SEAM SIGHT: scene at [ox],[oy]: [smoke] smoke cloud(s) left by an earlier test cleared first")
	var/turf/wall = west_cell(R, ox, oy, 4, 0).ChangeTurf(/turf/simulated/wall)
	var/turf/here = west_cell(R, ox, oy, 0, 0)
	var/list/labels /*: list(/mob = text) */ = list()
	var/list/places = list("L1" = list(3, 0), "L2" = list(5, 0), "L3" = list(9, 0), "L4" = list(2, 2))
	for(var/label in places)
		var/list/uv /*: list(num) */ = places[label]
		var/mob/living/simple_mob/fixture_damage_probe/L = allocate(/mob/living/simple_mob/fixture_damage_probe, west_cell(R, ox, oy, uv[1], uv[2]))
		labels[L] = label
	var/list/fast /*: record(mobs = list(/mob), objs = list(/obj)) */ = get_mobs_and_objs_in_view_fast(here, 7)
	record += "dview [scene_labels(fast["mobs"], labels)]"
	record += "hear [scene_labels(get_mobs_in_view(7, here, TRUE), labels)]"
	var/list/seen /*: list(text) */ = list()
	for(var/mob/L as anything in labels)
		if(can_see(here, L, 7))
			seen += labels[L]
	sortTim(seen, GLOBAL_PROC_REF(cmp_text_asc))
	record += "can_see [jointext(seen, ",")]"
	// Tracing: where each listener stands, what BYOND's own view() around the speaker listed, and every opaque cell of the window, so a record
	// that differs says whether the builtin, the seam rebuild or the scene's cells differ.
	var/list/where /*: list(text) */ = list()
	for(var/mob/L as anything in labels)
		var/turf/LT = get_turf(L)
		where += "[labels[L]] [LT ? "[LT.x],[LT.y],[LT.z] [LT.type]" : "nowhere"] canonical [json_encode(LT ? R.canonical_of(LT) : null)]"
	var/list/raw /*: list(text) */ = list()
	for(var/mob/M in view(7, here))
		if(labels[M])
			raw += labels[M]
	var/list/opaque /*: list(text) */ = list()
	for(var/dy in -7 to 7)
		for(var/dx in -10 to 7)
			var/turf/C = R.owner_turf(ox - dx, oy - dy)
			if(C && !exterior_cell_clear(C))
				var/list/blockers /*: list(text) */ = list()
				FOR_CONTENTS(var/atom/movable/AM as anything, C)
					if(AM.opacity)
						blockers += "[AM.type] '[AM.name]'[QDELETED(AM) ? " (deleted)" : ""]"
				opaque += "[ox - dx],[oy - dy] [C.type] [jointext(blockers, ", ")]"
	log_world("EXTERIOR SEAM SIGHT: scene at [ox],[oy] (here [here.x],[here.y],[here.z] [here.type], dview mob [GLOB.dview_mob.type] sight [GLOB.dview_mob.sight]): [jointext(record, " | ")]; listeners [jointext(where, "; ")]; BYOND's view of the speaker's level lists [jointext(raw, ",")]; opaque canonical cells [length(opaque) ? jointext(opaque, "; ") : "none"]")
	for(var/mob/L as anything in labels)
		qdel(L)
	wall.ChangeTurf(/turf/space)

/// The scene's labels among `mobs`, sorted and joined.
/datum/unit_test/exterior/sight_and_hearing_across_seam/proc/scene_labels(list/mobs /*: list(/mob) */, list/labels /*: list(/mob = text) */) as text
	var/list/found /*: list(text) */ = list()
	for(var/mob/M as anything in mobs)
		if(labels[M])
			found |= labels[M]
	sortTim(found, GLOBAL_PROC_REF(cmp_text_asc))
	return jointext(found, ",")

/// A vacuum cell beside a floor glows with starlight whether the floor is in its grid or across a seam: when its page is leased beside the deck's
/// floor, and when a floor is built across the seam after the page is there.
/datum/unit_test/exterior/starlight_across_seam/Run()
	if(!CONFIG_GET(number/starlight))
		log_world("EXTERIOR STARLIGHT: starlight is off in this config: the glow is 0 on every side, the records still compare")
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/records /*: list(list(text)) */ = list()
	for(var/list/at /*: list(num) */ as anything in seam_placements())
		records += list(starlight_scene(R, at[1], at[2]))
	var/list/inside /*: list(text) */ = records[1]
	log_world("EXTERIOR STARLIGHT: mid-page record: [jointext(inside, " | ")]")
	if(CONFIG_GET(number/starlight))
		TEST_ASSERT(("lit 1" in inside) && ("built 1" in inside), "mid-page the vacuum beside a floor glows")
	TEST_ASSERT(records_match(inside, records[2], "starlight across the deck's edge"), "starlight across the deck's edge matches mid-page")
	TEST_ASSERT(records_match(inside, records[3], "starlight across two pages"), "starlight across two pages matches mid-page")

/// One run: a floor at u 0 and its vacuum neighbour at u 1 (its glow), then a floor built at u 0 of the next row and the vacuum at u 1 there.
/datum/unit_test/exterior/starlight_across_seam/proc/starlight_scene(datum/exterior_route/R, ox as num, oy as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	// The floor first, then the page across the seam: the lease lights the vacuum beside it.
	lease_box(R, ox, oy, ox, oy)
	var/turf/floor = R.owner_turf(ox, oy).ChangeTurf(/turf/simulated/floor)
	lease_box(R, ox, oy - 3, ox - 2, oy + 3)
	var/turf/space/dark = west_cell(R, ox, oy, 1, 0)
	TEST_ASSERT(istype(dark), "the cell beside the floor is vacuum")
	record += "lit [glow_of(dark).range > 0]"
	// A floor built after both sides are there: the turf change lights its neighbour across the seam.
	var/turf/built = west_cell(R, ox, oy, 0, 2).ChangeTurf(/turf/simulated/floor)
	var/turf/space/beside = west_cell(R, ox, oy, 1, 2)
	record += "built [glow_of(beside).range > 0]"
	var/turf/space/far = west_cell(R, ox, oy, 2, 0)
	record += "far [glow_of(far).range > 0]"
	floor.ChangeTurf(/turf/space)
	built.ChangeTurf(/turf/space)
