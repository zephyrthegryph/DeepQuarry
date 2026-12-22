// Vertical links that are not "the next level, same x and y" (continuous_space.md step 4: SSmapping.link_decks(), vertical_turf(), deck_dz()),
// and up and down from a page of the exterior route (exterior_route.vertical_cell(), exterior_vertical_step()).

/// Two decks on levels that are not neighbours (a third pooled level lies between them), linked with link_decks(): the vertical helpers, the
/// frame, open space's view, gas, a fall and a climb all go through the link. The /shifted variant links the upper deck with its origin moved
/// 3, 2: every one of those holds at the displaced cell, and nothing reaches the cell with the same x, y.
/datum/unit_test/noncontiguous_decks
	var/dx = 0 as num
	var/dy = 0 as num
	var/lower = 0 as num
	var/upper = 0 as num
	var/between = 0 as num
	/// The turfs the test changed and the area each had.
	var/list/changed //: list(/turf)
	var/area/old_area

/datum/unit_test/noncontiguous_decks/shifted
	dx = 3
	dy = 2

/datum/unit_test/noncontiguous_decks/Run()
	var/list/levels /*: list(num) */ = list(using_map.get_empty_zlevel(), using_map.get_empty_zlevel(), using_map.get_empty_zlevel())
	defer_cleanup(src, PROC_REF(take_down), levels)
	lower = min(levels)
	upper = max(levels)
	for(var/z in levels)
		if(z != lower && z != upper)
			between = z
	TEST_ASSERT(upper - lower >= 2, "the decks are not neighbouring levels (z[lower], z[upper])")
	log_world("NONCONTIGUOUS DECKS: z[lower] up to z[upper] shifted [dx],[dy]; z[between] lies between")
	TEST_ASSERT(SSmapping.link_decks(lower, upper, dx, dy), "link_decks() joins them")
	SSair.update_dynamic_multiz_atmos_level(lower)
	// A place to be in (a pooled level has no identity): the bottom deck holds a template load as far as the mapping system can tell.
	var/list/names /*: list(text|null) */ = GLOB.template_levels
	if(length(names) < upper)
		names.len = upper
	names[lower] = "noncontiguous decks test"
	var/datum/level_identity/top = SSmapping.level_identity(upper)
	TEST_ASSERT_NOTNULL(top, "the upper deck has an identity through its stack")
	TEST_ASSERT_EQUAL(top.deck, 2, "it is deck 2 of its frame")
	TEST_ASSERT_EQUAL(top.origin_x, dx, "its origin is the link's shift (x)")
	TEST_ASSERT_EQUAL(top.origin_y, dy, "its origin is the link's shift (y)")

	var/turf/low_raw = locate(30, 30, lower)
	var/turf/high_raw = locate(30 + dx, 30 + dy, upper)
	var/turf/same_xy = locate(30, 30, upper)
	// The helpers and the frame.
	TEST_ASSERT_EQUAL(SSmapping.deck_above(lower), upper, "deck_above() is the linked level")
	TEST_ASSERT_EQUAL(SSmapping.deck_below(upper), lower, "deck_below() reads the link back")
	TEST_ASSERT_NULL(SSmapping.deck_above(between), "the level between is not in the stack")
	TEST_ASSERT_EQUAL(GetAbove(low_raw), high_raw, "GetAbove() lands on the linked deck's cell over x, y")
	TEST_ASSERT_EQUAL(GetBelow(high_raw), low_raw, "GetBelow() lands back")
	TEST_ASSERT_EQUAL(deck_dz(lower, upper), 1, "the upper deck is one deck up")
	TEST_ASSERT_EQUAL(deck_dz(upper, lower), -1, "and the lower one deck down")
	TEST_ASSERT_EQUAL(get_dir_multiz(low_raw, high_raw), UP, "get_dir_multiz() goes up")
	var/list/d /*: list(num) */ = SSmapping.displacement(low_raw, high_raw)
	TEST_ASSERT_NOTNULL(d, "the decks are one frame")
	TEST_ASSERT_EQUAL(d[1], 0, "the cell over is straight up (x)")
	TEST_ASSERT_EQUAL(d[2], 0, "the cell over is straight up (y)")
	TEST_ASSERT_EQUAL(d[3], 1, "one deck up")
	var/list/edge /*: tuple(num, /turf|null) */ = SSmapping.edge_target(low_raw, UP)
	TEST_ASSERT_EQUAL(edge[2], high_raw, "edge_target() up lands on the same cell")

	// A column: a floor under open space, each ringed by walls, in the column's own area.
	var/turf/simulated/floor/low = change(low_raw, /turf/simulated/floor)
	var/turf/simulated/open/high = change(high_raw, /turf/simulated/open)
	for(var/direction in GLOB.cardinal)
		change(get_step(low, direction), /turf/simulated/wall)
		change(get_step(high, direction), /turf/simulated/wall)
	TEST_ASSERT((low in high.vis_contents), "open space shows the deck below through the link ([json_encode(high.vis_contents)])")
	TEST_ASSERT(!(same_xy in high.vis_contents) || same_xy == high, "and not the cell with the same x, y")

	// Gas: plasma put into the open turf reaches the floor below it, and only it.
	low.air_update_turf(TRUE, FALSE)
	high.air_update_turf(TRUE, FALSE)
	TEST_ASSERT(vg_atmos_turfs_share(high, low), "vertical atmos adjacency follows the link (rust upper=[json_encode(vg_atmos_cell_info(high))] lower=[json_encode(vg_atmos_cell_info(low))])")
	for(var/datum/gas/g as anything in high.turf_air().get_gases())
		high.turf_air().set_moles(g, 0)
	for(var/datum/gas/g as anything in low.turf_air().get_gases())
		low.turf_air().set_moles(g, 0)
	heat_set(low.turf_air(), T20C, HEAT_SOURCE_OTHER)
	var/datum/gas_mixture/donor = new(70)
	donor.adjust_gas(/datum/gas/plasma, 100)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	high.assume_air(donor)
	high.air_update_turf(TRUE, FALSE)
	var/frames = 0
	while(frames < 20 && low.turf_air().get_moles(/datum/gas/plasma) <= 1)
		SSair.run_gas_frames(1)
		frames++
	TEST_ASSERT(low.turf_air().get_moles(/datum/gas/plasma) > 1, "plasma reached the floor below through the link after [frames] frame(s)")
	var/turf/between_cell = locate(30, 30, between)
	var/datum/gas_mixture/between_air = between_cell.return_air()
	TEST_ASSERT(!between_air || between_air.get_moles(/datum/gas/plasma) < 0.01, "none reached the level between")

	// A climb (no gravity: the walls are the handhold) and a fall (with gravity).
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, low)
	TEST_ASSERT(body.zMove(UP), "the body climbs up through the link")
	TEST_ASSERT_EQUAL(get_turf(body), high, "onto the cell over the floor")
	old_area = get_area(low)
	var/area/grounded = get_area(run_loc_floor_bottom_left)
	TEST_ASSERT(grounded.get_gravity(), "the test floor's area has gravity")
	ChangeArea(low, grounded)
	ChangeArea(high, grounded)
	body.fall()
	TEST_ASSERT_EQUAL(get_turf(body), low, "the body falls through the open turf onto the floor below it")

/// Changes T to `path`, remembering it so take_down() puts space back.
/datum/unit_test/noncontiguous_decks/proc/change(turf/T, path) as /turf
	LAZYADD(changed, T)
	return T.ChangeTurf(path)

/datum/unit_test/noncontiguous_decks/proc/take_down(list/levels /*: list(num) */) as null
	for(var/turf/T as anything in changed)
		if(old_area && get_area(T) != old_area)
			ChangeArea(T, old_area)
		if(!istype(T, /turf/space))
			T.ChangeTurf(/turf/space)
	changed = null
	if(lower)
		clear_template_level(lower)
		SSmapping.part_deck_link(lower)
		SSair.update_dynamic_multiz_atmos_level(lower)
		SSair.update_dynamic_multiz_atmos_level(upper)
	for(var/z in levels)
		using_map.cache_empty_zlevel(z)

/// link_decks() keeps one deck above and one below each level: relinking parts the old link, a loop is refused, and link_level_up() parts a
/// deck link that named its level.
/datum/unit_test/deck_links_stay_one_to_one/Run()
	var/list/levels /*: list(num) */ = list(using_map.get_empty_zlevel(), using_map.get_empty_zlevel(), using_map.get_empty_zlevel())
	defer_cleanup(src, PROC_REF(give_back), levels)
	var/a = levels[1]
	var/b = levels[2]
	var/c = levels[3]
	TEST_ASSERT(SSmapping.link_decks(a, c, 1, 0), "a up to c")
	TEST_ASSERT(SSmapping.link_decks(b, c), "b up to c parts a's link")
	TEST_ASSERT_NULL(SSmapping.deck_above(a), "a has nothing above now")
	TEST_ASSERT_EQUAL(SSmapping.deck_below(c), b, "c's deck below is b")
	TEST_ASSERT(!SSmapping.link_decks(c, b), "c up to b would close a loop: refused")
	TEST_ASSERT_EQUAL(SSmapping.decks_between(b, c), 1, "b to c is one deck up")
	TEST_ASSERT_NULL(SSmapping.decks_between(a, c), "a is in no stack with c")
	TEST_ASSERT_EQUAL(deck_dz(a, c), c - a, "deck_dz() of unrelated levels is the level difference")

/datum/unit_test/deck_links_stay_one_to_one/proc/give_back(list/levels /*: list(num) */) as null
	for(var/z in levels)
		SSmapping.part_deck_link(z)
		using_map.cache_empty_zlevel(z)

/// Up and down from a page of a two-deck route: the cell above a page cell is the canonical cell of deck 2, unresolved (never clear) while its
/// page is not resident; a move up requests it (a vacuum page, leased at once), and the body climbs to it and back down, on the same canonical
/// cell. Past the top deck is sealed.
/datum/unit_test/exterior/vertical_from_a_page/Run()
	var/datum/exterior_route/R = begin_route(deck_count = 2)
	TEST_ASSERT_NOTNULL(R, "a two-deck route starts")
	lease_box(R, -3, 60, -1, 60, 1)
	var/turf/low = R.owner_turf(-2, 60, 1)
	TEST_ASSERT_NOTNULL(low, "deck 1's page is resident")
	TEST_ASSERT_NULL(SSmapping.edge_target(low, UP)[2], "the cell above is unknown while deck 2's page is not resident")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(low, UP), SPATIAL_EDGE_UNRESOLVED, "unresolved, not sealed")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, low)
	allocate(/obj/structure/lattice, R.owner_turf(-3, 60, 1)) // a handhold
	var/turf/high = exterior_vertical_step(body, UP)
	TEST_ASSERT_NOTNULL(high, "a move up requests deck 2's page")
	TEST_ASSERT_EQUAL(high, R.owner_turf(-2, 60, 2), "the cell above is deck 2's canonical cell")
	TEST_ASSERT_EQUAL(SSmapping.edge_target(low, UP)[2], high, "edge_target() follows the route up")
	TEST_ASSERT_EQUAL(SSmapping.edge_target(high, DOWN)[2], low, "and back down")
	TEST_ASSERT_NULL(GetAbove(low), "GetAbove() reads only the deck links: a backing level is linked to nothing")
	TEST_ASSERT_EQUAL(deck_dz_of(low, high), 1, "deck 2 is one deck up, whatever its backing level")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(high, UP), SPATIAL_EDGE_SEALED, "past the top deck is sealed")
	TEST_ASSERT(body.zMove(UP), "the body climbs up")
	TEST_ASSERT_EQUAL(get_turf(body), high, "onto deck 2's cell")
	allocate(/obj/structure/lattice, R.owner_turf(-3, 60, 2))
	TEST_ASSERT(body.zMove(DOWN), "and back down")
	TEST_ASSERT_EQUAL(get_turf(body), low, "onto deck 1's cell")

/// The converted same-level gates (exterior_deck_within(), the form of pref_ask_near(), the blueprints, crayons, petrification, the rig
/// teleporter, radio_service and the rest of continuous_space.md step 4's list) across a page seam: a deck cell and a page cell read as far apart
/// as their canonical cells. Each row: canonical x of A, canonical x of B (row 60, deck 1), range, expected.
/datum/unit_test/exterior/same_level_gates_cross_a_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -10, 60, 1, 60)
	var/list/rows /*: list(list(num)) */ = list(
		list(2, 1, 1, TRUE), // across the seam, neighbours
		list(3, 1, 1, FALSE),
		list(3, 1, 2, TRUE),
		list(10, -10, 20, TRUE), // the anchor's cells to a page cell far past the seam
		list(10, -10, 19, FALSE),
		list(1, 1, 0, TRUE)) // one cell (the blueprints' "same turf" gate)
	for(var/list/row as anything in rows)
		var/turf/A = R.owner_turf(row[1], 60)
		var/turf/B = R.owner_turf(row[2], 60)
		TEST_ASSERT_EQUAL(exterior_deck_within(A, B, row[3]), row[4], "canonical [row[1]] to [row[2]] within [row[3]]")
		if(row[3] == 1)
			TEST_ASSERT_EQUAL(!!pref_ask_near(A, B), row[4], "pref_ask_near() canonical [row[1]] to [row[2]]")
	TEST_ASSERT(R.owner_turf(2, 60).z != R.owner_turf(1, 60).z, "the first row crosses levels")

/// With no route the converted gates are the raw `A.z == B.z && get_dist(A, B) <= r` exactly: on one level, across levels, and for an atom
/// inside another (z 0).
/datum/unit_test/exterior_deck_gate_off_is_raw/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/turf/floor = run_loc_floor_bottom_left
	var/turf/near = locate(floor.x + 3, floor.y + 1, floor.z)
	var/turf/far = locate(floor.x + 9, floor.y, floor.z)
	var/z2 = using_map.get_empty_zlevel()
	defer_cleanup(using_map, TYPE_PROC_REF(/datum/map, cache_empty_zlevel), z2)
	var/turf/other = locate(floor.x, floor.y, z2)
	var/obj/structure/closet/locker = allocate(/obj/structure/closet, floor)
	var/obj/item/pen/held = allocate(/obj/item/pen, locker)
	var/obj/item/pen/loose = allocate(/obj/item/pen, near)
	var/list/things /*: list(/atom) */ = list(floor, near, far, other, held, loose, locker)
	for(var/atom/A as anything in things)
		for(var/atom/B as anything in things)
			for(var/r in list(0, 1, 3, 7))
				var/raw = A.z == B.z && get_dist(A, B) <= r
				TEST_ASSERT_EQUAL(!!exterior_deck_within(A, B, r), !!raw, "[A] ([A.z]) to [B] ([B.z]) within [r]")
