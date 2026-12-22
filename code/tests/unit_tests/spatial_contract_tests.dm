// The spatial contract (code/world/systems/mapping_api.dm, mapping_census.dm; doc/rewrite/proposals/continuous_space.md step 1): level
// identities, logical deck links, same-space and displacement queries, edge classification and the census that runs them beside the old
// multi-z helpers. Nothing here generates an expedition station or loads generated content: the one loaded level is the 1x1 fixture.
// Links and sealed levels a test changes are put back by a deferred cleanup.

/// On the test map the new vertical queries agree with HasAbove()/HasBelow()/GetAbove()/GetBelow() on every level, the station's levels
/// share one space, and the census finds no vertical or connected-levels disagreement.
/datum/unit_test/spatial_vertical_matches_multiz/Run()
	for(var/z in 1 to world.maxz)
		var/up = SSmapping.deck_above(z)
		var/down = SSmapping.deck_below(z)
		TEST_ASSERT_EQUAL(!!HasAbove(z), !isnull(up), "z[z]: HasAbove() and deck_above() agree")
		TEST_ASSERT_EQUAL(!!HasBelow(z), !isnull(down), "z[z]: HasBelow() and deck_below() agree")
		var/turf/probe = locate(1, 1, z)
		var/turf/above = GetAbove(probe)
		var/turf/below = GetBelow(probe)
		TEST_ASSERT_EQUAL(above?.z, up, "z[z]: GetAbove() lands on the linked deck")
		TEST_ASSERT_EQUAL(below?.z, down, "z[z]: GetBelow() lands on the linked deck")
	var/datum/level_identity/first
	for(var/z in using_map.station_levels)
		var/datum/level_identity/here = SSmapping.level_identity(z)
		TEST_ASSERT_NOTNULL(here, "station level z[z] has an identity")
		TEST_ASSERT_EQUAL(here.owner_kind, LEVEL_OWNER_STATION, "station level z[z] belongs to the station")
		TEST_ASSERT_EQUAL(here.frame_levels[here.deck], z, "station level z[z] is its own deck of its frame")
		if(first)
			TEST_ASSERT_EQUAL(here.space_id, first.space_id, "station levels z[first.z] and z[z] share one space")
		first = here
	var/list/rows /*: list(/datum/spatial_disagreement) */ = SSmapping.spatial_census()
	for(var/datum/spatial_disagreement/row as anything in rows)
		TEST_ASSERT(row.policy != SPATIAL_POLICY_VERTICAL && row.policy != SPATIAL_POLICY_CONNECTED, "census: z[row.z] [row.check]: old [row.old_value] / new [row.new_value] ([row.policy])")

/// A sealed level's world edge reports sealed; unsealed, it is never reported clear; an on-grid step is continuous, past the top deck is sealed,
/// and a turf that is not there is unresolved.
/datum/unit_test/spatial_sealed_edge_reports_sealed/Run()
	TEST_ASSERT(length(using_map.station_levels), "the test map has a station level")
	var/z = using_map.station_levels[1] // the run block's level is a test template copy with no identity (the census lists it)
	var/turf/T = locate(2, 2, z)
	var/turf/corner = locate(1, 1, z)
	TEST_ASSERT_NOTNULL(SSmapping.level_identity(z), "the station level has an identity")
	TEST_ASSERT(isnull(get_step(corner, WEST)), "the world's west edge has no step past it")
	var/was_sealed = (z in using_map.sealed_levels)
	if(!was_sealed)
		defer_cleanup(src, PROC_REF(unseal_level), z)
		using_map.sealed_levels += z
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(corner, WEST), SPATIAL_EDGE_SEALED, "a sealed level's world edge is sealed")
	var/old /*: text */ = SSmapping.legacy_edge_outcome(corner)
	TEST_ASSERT(old == LEGACY_EDGE_SEALED || old == LEGACY_EDGE_NO_TRIGGER, "the old edge does not move anything there either ([old])")
	if(!was_sealed)
		unseal_level(z)
		var/kind = SSmapping.edge_kind(corner, WEST)
		TEST_ASSERT(kind != SPATIAL_EDGE_CONTINUOUS, "an unsealed world edge with no continuation is not clear ([spatial_edge_name(kind)])")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(T, EAST), SPATIAL_EDGE_CONTINUOUS, "a step on the level is continuous")
	if(isnull(SSmapping.deck_above(z)))
		TEST_ASSERT_EQUAL(SSmapping.edge_kind(T, UP), SPATIAL_EDGE_SEALED, "past the frame's top deck is sealed")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(null, NORTH), SPATIAL_EDGE_UNRESOLVED, "no turf is unresolved")

/datum/unit_test/spatial_sealed_edge_reports_sealed/proc/unseal_level(z as num) as null
	using_map.sealed_levels -= z

/// Two levels in different spaces have no displacement and are not the same space; two turfs of one level have their coordinate difference.
/datum/unit_test/spatial_unrelated_spaces_have_no_displacement/Run()
	TEST_ASSERT(length(using_map.station_levels), "the test map has a station level")
	var/z = using_map.station_levels[1] // the run block's level is a test template copy with no identity (the census lists it)
	var/turf/T = locate(10, 10, z)
	var/turf/near = locate(17, 13, z)
	var/datum/level_identity/here = SSmapping.level_identity(z)
	TEST_ASSERT_NOTNULL(here, "the station level has an identity")
	var/turf/other
	for(var/level in 1 to world.maxz)
		var/datum/level_identity/there = SSmapping.level_identity(level)
		if(there && there.space_id != here.space_id)
			other = locate(1, 1, level)
			break
	TEST_ASSERT_NOTNULL(other, "the test map has a level in another space (an overmap sector)")
	TEST_ASSERT(!SSmapping.same_space(T, other), "a sector level is not in the station's space")
	TEST_ASSERT_NULL(SSmapping.displacement(T, other), "no displacement into another space")
	TEST_ASSERT_NULL(SSmapping.displacement(other, T), "nor back")
	TEST_ASSERT(!SSmapping.same_space(T, null), "nothing is not in any space")
	TEST_ASSERT_NULL(SSmapping.displacement(T, null), "and has no displacement")
	TEST_ASSERT(SSmapping.same_space(T, near), "two turfs of one level share its space")
	var/list/d /*: list(num) */ = SSmapping.displacement(T, near)
	TEST_ASSERT_NOTNULL(d, "two turfs of one level have a displacement")
	TEST_ASSERT_EQUAL(d[1], near.x - T.x, "dx is the x difference")
	TEST_ASSERT_EQUAL(d[2], near.y - T.y, "dy is the y difference")
	TEST_ASSERT_EQUAL(d[3], 0, "one deck: no elevation change")
	// A level no map fact names (here the run block's level, when the census finds it unidentified) answers "unknown", never "clear".
	var/turf/block_turf = run_loc_floor_bottom_left
	if(!SSmapping.level_identity(block_turf.z))
		TEST_ASSERT(!SSmapping.same_space(block_turf, block_turf), "an unidentified level is in no known space")
		TEST_ASSERT_NULL(SSmapping.displacement(block_turf, block_turf), "and has no displacement")
		TEST_ASSERT_EQUAL(SSmapping.edge_kind(block_turf, EAST), SPATIAL_EDGE_UNRESOLVED, "and its edges are unresolved")

/// A level's identity is the same after its release (relation_drop_z()): it is derived from map facts the release does not touch.
/// The released level is a 1x1 fixture loaded for the test, so no view of the harness is cleared.
/datum/unit_test/spatial_identity_stable_across_release/Run()
	TEST_ASSERT(load_new_z_level("code/tests/unit_tests/fixtures/load_new_z_clean.dmm", "spatial identity probe"), "the probe level loads")
	var/z = world.maxz
	var/datum/level_identity/before = SSmapping.level_identity(z)
	TEST_ASSERT_NOTNULL(before, "a loaded template level has an identity")
	TEST_ASSERT_EQUAL(before.owner_kind, LEVEL_OWNER_TEMPLATE, "it belongs to its template")
	TEST_ASSERT_EQUAL(before.deck, 1, "an unlinked level is deck 1")
	TEST_ASSERT_EQUAL(before.deck_count, 1, "of a frame of one deck")
	var/generation = relation_z_generation(z)
	// The release counters go back at teardown (the state guard).
	set_global("z_releases", GLOB.z_releases)
	set_global("z_release_visited_total", GLOB.z_release_visited_total)
	set_global("z_release_last_visited", GLOB.z_release_last_visited)
	set_global("z_release_ms_total", GLOB.z_release_ms_total)
	set_global("z_release_last_ms", GLOB.z_release_last_ms)
	relation_drop_z(z)
	TEST_ASSERT_EQUAL(relation_z_generation(z), generation + 1, "the level was released")
	var/datum/level_identity/after = SSmapping.level_identity(z)
	TEST_ASSERT_NOTNULL(after, "the released level keeps an identity")
	TEST_ASSERT_EQUAL(after.space_id, before.space_id, "the same space")
	TEST_ASSERT_EQUAL(after.frame_id, before.frame_id, "the same frame")
	TEST_ASSERT_EQUAL(after.deck, before.deck, "the same deck")
	TEST_ASSERT_EQUAL(after.elevation, before.elevation, "the same elevation")
	TEST_ASSERT_EQUAL(after.owner_kind, before.owner_kind, "the same owner")

/// Decks resolve through the links, not through z + 1: a table that links z1 to z3 makes them decks 1 and 2 of one frame and leaves z2 out;
/// a loop in a table stops; a live link (link_level_up()) is resolved the same way and HasAbove() agrees.
/datum/unit_test/spatial_decks_resolve_through_links/Run()
	TEST_ASSERT(world.maxz >= 3, "the test map has three levels")
	var/alist/links /*: alist(num = num) */ = alist()
	links[1] = 3
	TEST_ASSERT_EQUAL(SSmapping.deck_above(1, links), 3, "z1's deck above is z3")
	TEST_ASSERT_EQUAL(SSmapping.deck_below(3, links), 1, "z3's deck below is z1")
	TEST_ASSERT_NULL(SSmapping.deck_above(2, links), "z2, between them in storage, has no deck above")
	TEST_ASSERT_NULL(SSmapping.deck_below(2, links), "nor below")
	var/datum/level_identity/lower = SSmapping.level_identity(1, links)
	var/datum/level_identity/upper = SSmapping.level_identity(3, links)
	TEST_ASSERT_NOTNULL(lower, "z1 has an identity")
	TEST_ASSERT_NOTNULL(upper, "z3 has an identity")
	TEST_ASSERT_EQUAL(upper.frame_id, lower.frame_id, "linked levels are one frame")
	TEST_ASSERT_EQUAL(lower.deck, 1, "z1 is deck 1")
	TEST_ASSERT_EQUAL(upper.deck, 2, "z3 is deck 2")
	TEST_ASSERT_EQUAL(upper.elevation, 1, "one deck up")
	TEST_ASSERT_EQUAL(jointext(upper.frame_levels, ","), "1,3", "the frame's decks are z1 and z3")
	var/list/d /*: list(num) */ = SSmapping.displacement(locate(5, 5, 1), locate(5, 5, 1)) // same turf: the live links
	TEST_ASSERT_EQUAL(d?[3], 0, "a turf is no distance from itself")
	var/alist/loop /*: alist(num = num) */ = alist()
	loop[2] = 3
	loop[3] = 2
	TEST_ASSERT_EQUAL(length(SSmapping.deck_stack(2, loop)), 2, "a loop in the links stops at the first repeat")
	// The live links: join z2 to z3 for the test, then put the links back.
	var/list/links_before /*: list(num) */ = LAZYCOPY(mapping_z_links_up())
	defer_cleanup(SSmapping, TYPE_PROC_REF(/datum/system/mapping, set_level_links_up), links_before)
	SSmapping.link_level_up(2)
	TEST_ASSERT(HasAbove(2), "HasAbove() sees the live link")
	TEST_ASSERT_EQUAL(SSmapping.deck_above(2), 3, "deck_above() resolves it")
	TEST_ASSERT_EQUAL(SSmapping.deck_below(3), 2, "deck_below() resolves it")
	var/datum/level_identity/live_lower = SSmapping.level_identity(2)
	var/datum/level_identity/live_upper = SSmapping.level_identity(3)
	TEST_ASSERT_EQUAL(live_upper.frame_id, live_lower.frame_id, "live-linked levels are one frame")
	TEST_ASSERT_EQUAL(live_upper.deck, live_lower.deck + 1, "and stacked through the link")
	var/list/up /*: list(num) */ = SSmapping.displacement(locate(4, 4, 2), locate(6, 4, 3))
	TEST_ASSERT_NOTNULL(up, "two decks of one frame have a displacement")
	TEST_ASSERT_EQUAL(jointext(up, ","), "2,0,1", "two tiles east and one deck up")
	SSmapping.set_level_links_up(links_before)
