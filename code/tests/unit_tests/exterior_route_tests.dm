// Continuous exterior space, step 2 of doc/rewrite/proposals/continuous_space.md (code/world/systems/mapping_exterior.dm, mapping_backing.dm):
// a route on an empty pooled level as its anchor deck, pages of 23 cells (4 x 4 slots on the 100 x 100 test map), crossings by steps,
// drift and pulls, kept steps, residency and release, and the platform page. Nothing here generates an expedition station. Each test that
// starts a route stops it (forced) in a deferred cleanup and returns its anchor level to the empty pool, so the next test reuses the levels.

/// A test with a route: begin_route() starts one; its cleanup stops it and hands the anchor back.
/datum/unit_test/exterior
	abstract_type = /datum/unit_test/exterior
	var/anchor = 0 as num
	/// Further empty levels a test took as the route's other decks (begin_route(decks =)); handed back at teardown with the anchor.
	var/list/extra_levels //: list(num)
	/// The longest kernel pass (ms of tick time) the last settle_streaming() ran.
	var/settle_worst_ms = 0 as num

/datum/unit_test/exterior/proc/begin_route(route_type = /datum/exterior_route, deck_count = 1 as num) as /datum/exterior_route
	guard_counters(src)
	anchor = using_map.get_empty_zlevel()
	defer_cleanup(src, PROC_REF(end_route))
	var/list/levels /*: list(num) */ = list(anchor)
	for(var/i in 2 to deck_count)
		var/z = using_map.get_empty_zlevel()
		LAZYADD(extra_levels, z)
		levels += z
	return SSmapping.start_exterior_route(route_type, TRUE, anchor, 23, deck_count > 1 ? levels : null)

/datum/unit_test/exterior/proc/end_route() as null
	TEST_ASSERT(SSmapping.stop_exterior_route(TRUE), "the route stops at teardown")
	if(anchor)
		using_map.cache_empty_zlevel(anchor)
	for(var/z in extra_levels)
		using_map.cache_empty_zlevel(z)
	extra_levels = null
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "a stopped route leaves no level registered (Move() back on its one length() check)")

/// The route's, the allocator's and the release counters go back at teardown (the state guard).
/proc/guard_counters(datum/unit_test/test) as null
	for(var/name in list("backing_leases", "backing_releases", "backing_levels_leased", "backing_lease_refusals", "backing_release_refusals",
		"z_slot_releases", "z_slot_release_views", "exterior_crossings", "exterior_refusals", "exterior_resumptions", "exterior_seam_catches",
		"exterior_prefetches", "exterior_click_refusals", "exterior_view_crossings", "exterior_view_traces", "z_releases", "z_release_visited_total", "z_release_last_visited", "z_release_ms_total", "z_release_last_ms",
		"exterior_pages_admitted", "exterior_pages_evicted", "exterior_pages_saved", "exterior_pages_restored", "exterior_pages_regenerated",
		"exterior_evict_refusals", "exterior_budget_refusals", "exterior_parked", "exterior_saved_cells", "exterior_saved_bytes", "exterior_save_ms",
		"exterior_restore_ms", "exterior_slice_max_ms", "exterior_budget_retries", "exterior_coord_refusals", "exterior_group_evictions",
		"exterior_links_cut", "exterior_work_faults", "exterior_world_timers_delivered", "exterior_mid_save_joins", "exterior_disk_writes",
		"exterior_disk_bytes_written", "exterior_disk_reads", "exterior_disk_bytes_read", "exterior_disk_failed_loads", "exterior_disk_discarded",
		"exterior_disk_evictions", "exterior_disk_kept", "exterior_disk_write_failures", "exterior_disk_ms", "backing_builds_started",
		"backing_builds_done", "backing_build_failures", "backing_build_waits", "backing_prebuilds", "backing_build_step_max_ms", "exterior_build_waits",
		"exterior_sweeps", "exterior_sweeps_overlapped", "exterior_sweep_slice_max_ms", "exterior_step_max_ms",
		"backing_build_native_ms", "backing_build_native_total_ms", "exterior_slow_page_changes", "exterior_disk_respawns", "exterior_disk_respawn_failures",
		"exterior_homes_fallen_back", "exterior_ship_waits", "exterior_ship_seam_refusals", "exterior_one_unit_stalls",
		"exterior_one_unit_stall_max_ms", "backing_build_steps", "backing_build_stall_steps", "exterior_departure_refusals", "exterior_departure_offers",
		"exterior_placements", "exterior_place_refusals"))
		test.set_global(name, global_var_by_name(name))

/// The route with the Salvage workplace as its platform, three pages' worth west of the anchor's edge.
/datum/exterior_route/unit_test_platform
	platform_mappath = "maps/expedition/workplaces/Salvage.dmm"
	platform_name = "exterior test platform"
	platform_x = -40
	platform_y = 10

/// A body and an item drifting west side by side cross the anchor's edge and the next page's seam together: each step lands on the one live
/// turf of its canonical cell, the item stays one cell north, the body keeps its heading and its drift, and nothing is caught on a seam.
/datum/unit_test/exterior/drift_keeps_offset_and_heading/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/drift_keeps_offset_and_heading/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(4, 40, anchor))
	var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, locate(4, 41, anchor))
	var/crossings = GLOB.exterior_crossings
	var/catches = GLOB.exterior_seam_catches
	TEST_ASSERT(step(body, WEST), "the body pushes off west")
	TEST_ASSERT(step(item, WEST), "the item is pushed west")
	item.drift(WEST, 10, 0.5 SECONDS)
	for(var/i in 1 to 6)
		test_time(0.5 SECONDS)
		var/list/at /*: list(num) */ = R.canonical_of(get_turf(body))
		var/list/beside /*: list(num) */ = R.canonical_of(get_turf(item))
		TEST_ASSERT_NOTNULL(at, "drift [i]: the body is on the route")
		TEST_ASSERT_NOTNULL(beside, "drift [i]: the item is on the route")
		TEST_ASSERT_EQUAL(at[1], 3 - i, "drift [i]: the body drifted one cell a step (velocity kept)")
		TEST_ASSERT_EQUAL(beside[1], at[1], "drift [i]: the item keeps pace")
		TEST_ASSERT_EQUAL(beside[2] - at[2], 1, "drift [i]: the item stays one cell north (relative offset kept)")
		TEST_ASSERT_EQUAL(body.z, item.z, "drift [i]: both on one level")
		TEST_ASSERT_EQUAL(R.owner_turf(at[1], at[2]), get_turf(body), "drift [i]: the body stands on its cell's one live turf, never a seam")
	TEST_ASSERT(body.z != anchor, "the body drifted off the anchor deck onto a page")
	TEST_ASSERT_EQUAL(body.dir, WEST, "the body kept its heading")
	TEST_ASSERT(after_left(body, "space_drift") > 0, "the body is still drifting after the crossings")
	var/list/d /*: list(num) */ = SSmapping.displacement(locate(4, 40, anchor), body)
	TEST_ASSERT_NOTNULL(d, "the anchor deck and the page are one frame")
	TEST_ASSERT_EQUAL(d[1], -7, "seven cells west of where it started")
	TEST_ASSERT_EQUAL(GLOB.exterior_crossings - crossings, 2, "one seam crossing each (the anchor's edge; page -1 holds canonical x 1 to -21)")
	TEST_ASSERT_EQUAL(GLOB.exterior_seam_catches, catches, "nothing was put on a seam")

/// A body pulling a crate west crosses with it as a pair, one cell apart and never on one coordinate, and the pen in its hand stays held.
/datum/unit_test/exterior/pulled_pair_and_held_item_cross/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/mob/living/carbon/human/puller = allocate(/mob/living/carbon/human, locate(4, 30, anchor))
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, locate(5, 30, anchor))
	var/obj/item/pen/pen = allocate(/obj/item/pen)
	TEST_ASSERT(puller.put_in_active_hand(pen), "the pen is in hand")
	puller.start_pulling(crate)
	TEST_ASSERT_EQUAL(puller.pulling_target(), crate, "the body pulls the crate")
	for(var/i in 1 to 5)
		TEST_ASSERT(step(puller, WEST), "step [i] west")
		var/list/at /*: list(num) */ = R.canonical_of(get_turf(puller))
		var/list/behind /*: list(num) */ = R.canonical_of(get_turf(crate))
		TEST_ASSERT_EQUAL(at[1], 4 - i, "step [i]: the body is one cell further west")
		TEST_ASSERT_EQUAL(puller.pulling_target(), crate, "step [i]: still pulling the crate")
		TEST_ASSERT_EQUAL(behind[1], at[1] + 1, "step [i]: the crate follows one cell behind")
		TEST_ASSERT_EQUAL(behind[2], at[2], "step [i]: on the same row")
		TEST_ASSERT_EQUAL(exterior_dist(puller, crate), 1, "step [i]: one cell apart through any seam")
	TEST_ASSERT(puller.z != anchor && crate.z != anchor, "both left the anchor deck")
	TEST_ASSERT_EQUAL(pen.loc, puller, "the pen is still carried")
	TEST_ASSERT_EQUAL(puller.get_active_hand(), pen, "and still in the active hand")

/// A step into a page the allocator cannot back (budget spent) is refused and kept, the body stays where it was; once a slot can be had the
/// residency sweep leases the page and resumes the same step from the same place.
/datum/unit_test/exterior/missing_page_refuses_and_resumes/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(2, 60, anchor))
	R.backing_budget = 0
	var/refusals = GLOB.exterior_refusals
	TEST_ASSERT(!step(body, WEST), "no backing slot within the budget: the step is refused")
	TEST_ASSERT_EQUAL(get_turf(body), locate(2, 60, anchor), "the body stays where it was (missing data is not vacuum)")
	TEST_ASSERT_EQUAL(GLOB.exterior_refusals - refusals, 1, "the refusal is counted")
	TEST_ASSERT_EQUAL(length(R.pending), 1, "the step is kept")
	R.backing_budget = 2
	R.residency_sweep()
	TEST_ASSERT_EQUAL(length(R.pending), 0, "the kept step resumed")
	var/list/at /*: list(num) */ = R.canonical_of(get_turf(body))
	TEST_ASSERT_EQUAL(at[1], 1, "the resumed step took the body one cell west, onto the page")
	TEST_ASSERT(body.z != anchor, "the page holds it")

/// A protected mob on a page blocks its release, forced or not, even inside a locker; without it the page releases, and a turf handle taken
/// on the page stops resolving (the slot's incarnation moved on).
/datum/unit_test/exterior/protected_mob_blocks_page_release/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_NOTNULL(P, "page -1,1 is leased")
	TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_RESIDENT, "a vacuum page is resident at once")
	var/turf/T = R.owner_turf(-5, 30)
	TEST_ASSERT_NOTNULL(T, "canonical -5,30 is on it")
	var/handle = handle_of(T)
	TEST_ASSERT_EQUAL(handle_get(handle), T, "a handle of the page's turf resolves")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, T)
	var/datum/mind/mind = own(new /datum/mind("exterior_protection_test"))
	body.mind = mind
	TEST_ASSERT(mob_is_protected(body), "a body with a mind is protected")
	TEST_ASSERT(!R.release_page(P, TRUE), "a protected body blocks even a forced release")
	TEST_ASSERT(!SSmapping.stop_exterior_route(TRUE), "and stopping the route")
	var/obj/structure/closet/locker = allocate(/obj/structure/closet, T)
	body.forceMove(locker)
	TEST_ASSERT(!R.release_page(P, TRUE), "inside a locker it still blocks the release")
	body.mind = null
	TEST_ASSERT(!R.release_page(P, FALSE), "an unforced release keeps a page with a locker on it")
	var/leases = SSmapping.backing_lease_count(R.purpose)
	TEST_ASSERT(R.release_page(P, TRUE), "with no protected mob a forced release goes through")
	TEST_ASSERT_EQUAL(SSmapping.backing_lease_count(R.purpose), leases - 1, "its slot is free")
	TEST_ASSERT_NULL(handle_get(handle), "a handle taken on the released page no longer resolves")
	TEST_ASSERT(istype(T, /turf/space) && istype(T.loc, /area/space), "the slot was left vacuum")

/// Crossing back and forth three pages deep, twice, leases one slot per page and at most one backing level: no level per crossing. Pages
/// with no reason are kept through idle_grace (turning around reloads nothing) and released after it.
/datum/unit_test/exterior/crossings_lease_pages_not_levels/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/maxz_before = world.maxz
	var/levels_before = GLOB.backing_levels_leased
	var/leases_before = GLOB.backing_leases
	var/crossings_before = GLOB.exterior_crossings
	var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, locate(3, 12, anchor))
	for(var/trip in 1 to 2)
		for(var/i in 1 to 60)
			TEST_ASSERT(step(item, WEST), "trip [trip]: step [i] west")
		for(var/i in 1 to 60)
			TEST_ASSERT(step(item, EAST), "trip [trip]: step [i] east")
	TEST_ASSERT_EQUAL(get_turf(item), locate(3, 12, anchor), "the item is back where it started")
	var/leased = SSmapping.backing_lease_count(R.purpose)
	log_world("EXTERIOR TEST: 2 round trips to canonical x -57: world.maxz [maxz_before] -> [world.maxz], backing levels leased [GLOB.backing_levels_leased - levels_before], slot leases [GLOB.backing_leases - leases_before], [leased] leased now, crossings [GLOB.exterior_crossings - crossings_before]")
	TEST_ASSERT_EQUAL(leased, 3, "pages -1, -2 and -3 of row 0 are leased, once each")
	TEST_ASSERT_EQUAL(GLOB.backing_leases - leases_before, 3, "one lease per page, not per crossing")
	TEST_ASSERT(GLOB.backing_levels_leased - levels_before <= 1, "at most one backing level")
	TEST_ASSERT(world.maxz - maxz_before <= 1, "the world grew by at most that level")
	TEST_ASSERT_EQUAL(GLOB.exterior_crossings - crossings_before, 12, "three seams out and three back, twice")
	R.residency_sweep()
	TEST_ASSERT_EQUAL(SSmapping.backing_lease_count(R.purpose), 3, "idle pages are kept through the grace period")
	for(var/i in 1 to 3)
		step(item, WEST)
	for(var/i in 1 to 3)
		step(item, EAST)
	TEST_ASSERT_EQUAL(GLOB.backing_leases - leases_before, 3, "turning around inside the grace period leased nothing")
	for(var/datum/exterior_page/P as anything in R.pages)
		P.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	TEST_ASSERT_EQUAL(SSmapping.backing_lease_count(R.purpose), 0, "past the grace period every idle page is released")
	TEST_ASSERT(world.maxz - maxz_before <= 1, "and the world did not grow")

/// The platform (the Salvage workplace map, loaded as authored) sits on its page at its canonical position, leased so it is never released
/// for idleness; the page is one space and one frame with the anchor deck, and the anchor's edge resolves through the route.
/datum/unit_test/exterior/platform_page_holds_salvage/Run()
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_platform)
	TEST_ASSERT_NOTNULL(R, "the route with a platform starts")
	var/datum/exterior_page/P = R.page_at(R.page_coord(R.platform_x), R.page_coord(R.platform_y))
	TEST_ASSERT_NOTNULL(P, "the platform's page is leased at the start")
	TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_RESIDENT, "and resident (a synchronous load)")
	TEST_ASSERT(P.platform, "it is the platform's page")
	var/turf/corner = R.owner_turf(R.platform_x, R.platform_y)
	TEST_ASSERT(istype(corner, /turf/simulated/wall), "the Salvage map's bottom left wall is at the platform's canonical corner ([corner?.type])")
	TEST_ASSERT_NOTNULL(R.page_reasons(P)[EXTERIOR_REASON_LEASE], "the page is kept by its lease")
	TEST_ASSERT(!R.release_page(P), "an unforced release keeps the platform")
	var/datum/level_identity/here = SSmapping.level_identity(corner.z)
	TEST_ASSERT_NOTNULL(here, "the backing level has an identity")
	TEST_ASSERT_EQUAL(here.owner_kind, LEVEL_OWNER_BACKING, "it belongs to the route")
	var/turf/home = locate(10, 10, anchor)
	TEST_ASSERT(SSmapping.same_space(home, corner), "the platform is in the anchor deck's space")
	var/list/d /*: list(num) */ = SSmapping.displacement(home, corner)
	TEST_ASSERT_NOTNULL(d, "and has a displacement from it")
	TEST_ASSERT_EQUAL(d[1], R.platform_x - 10, "dx is the canonical difference")
	TEST_ASSERT_EQUAL(d[2], R.platform_y - 10, "dy is the canonical difference")
	var/turf/inner_edge = locate(2, 10, anchor)
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(inner_edge, WEST), SPATIAL_EDGE_UNRESOLVED, "past the anchor's edge is unresolved while its page is not resident")
	TEST_ASSERT_NOTNULL(R.request_page(-1, 0, "test"), "page -1,0 is leased")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(inner_edge, WEST), SPATIAL_EDGE_CONTINUOUS, "then it is continuous")

/// With no route the old edge runs unchanged: nothing is registered, a step onto a level's edge ends where the old edge leaves it, the
/// seam-aware distance is get_dist(), and the edge is unresolved; nothing streams (no page admitted, evicted, saved or restored, no slot leased).
/datum/unit_test/exterior_route_off_keeps_legacy/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	guard_counters(src)
	var/z = using_map.get_empty_zlevel()
	defer_cleanup(using_map, TYPE_PROC_REF(/datum/map, cache_empty_zlevel), z)
	var/turf/edge = locate(1, 50, z)
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(2, 50, z))
	var/outcome = SSmapping.legacy_edge_outcome(edge)
	var/crossings = GLOB.exterior_crossings
	var/list/streaming /*: list(num) */ = list(GLOB.exterior_pages_admitted, GLOB.exterior_pages_evicted, GLOB.exterior_pages_saved, GLOB.exterior_pages_restored, GLOB.exterior_pages_regenerated, GLOB.exterior_evict_refusals, GLOB.exterior_budget_refusals, GLOB.exterior_parked, GLOB.backing_leases)
	step(body, WEST)
	if(outcome == LEGACY_EDGE_RANDOM)
		TEST_ASSERT(body.z != z, "the old random transit moved the body off the level")
	else
		TEST_ASSERT_EQUAL(get_turf(body), edge, "the old edge ([outcome]) left the body on the edge turf")
	TEST_ASSERT_EQUAL(GLOB.exterior_crossings, crossings, "no route crossing")
	var/turf/far = locate(40, 70, z)
	TEST_ASSERT_EQUAL(exterior_dist(body, far), get_dist(body, far), "exterior_dist() is get_dist()")
	TEST_ASSERT(!exterior_seam(body, far), "and there is no seam")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(edge, WEST), SPATIAL_EDGE_UNRESOLVED, "past an unidentified level's edge is unresolved")
	var/list/now /*: list(num) */ = list(GLOB.exterior_pages_admitted, GLOB.exterior_pages_evicted, GLOB.exterior_pages_saved, GLOB.exterior_pages_restored, GLOB.exterior_pages_regenerated, GLOB.exterior_evict_refusals, GLOB.exterior_budget_refusals, GLOB.exterior_parked, GLOB.backing_leases)
	TEST_ASSERT_EQUAL(jointext(now, ","), jointext(streaming, ","), "nothing streamed: no page admitted, evicted, saved, restored or refused, no slot leased")
	TEST_ASSERT_NULL(SSmapping.exterior_route, "no route exists")

/// Two loads of one template on two new levels are two places: each level keeps its own record (template_level_name()), so both have an
/// identity, and different spaces.
/datum/unit_test/template_levels_keep_identity/Run()
	TEST_ASSERT(load_new_z_level("code/tests/unit_tests/fixtures/load_new_z_clean.dmm", "exterior twin probe"), "the first load")
	var/first = world.maxz
	TEST_ASSERT(load_new_z_level("code/tests/unit_tests/fixtures/load_new_z_clean.dmm", "exterior twin probe"), "the second load")
	var/second = world.maxz
	TEST_ASSERT_EQUAL(template_level_name(first), "exterior twin probe", "the first level keeps its record")
	TEST_ASSERT_EQUAL(template_level_name(second), "exterior twin probe", "the second has its own")
	var/datum/level_identity/a = SSmapping.level_identity(first)
	var/datum/level_identity/b = SSmapping.level_identity(second)
	TEST_ASSERT_NOTNULL(a, "the first load has an identity (it lost it when only the last level per name was kept)")
	TEST_ASSERT_NOTNULL(b, "the second load has an identity")
	TEST_ASSERT_EQUAL(a.owner_kind, LEVEL_OWNER_TEMPLATE, "the first belongs to its template")
	TEST_ASSERT_EQUAL(b.owner_kind, LEVEL_OWNER_TEMPLATE, "the second too")
	TEST_ASSERT(a.space_id != b.space_id, "two loads are two spaces ([a.space_id], [b.space_id])")
