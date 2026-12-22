// Continuous exterior space, step 5 of doc/rewrite/proposals/continuous_space.md (code/world/systems/mapping_streaming.dm): the asynchronous
// path under the test clock (a save sliced over kernel passes, a request and a step meeting it, a second eviction queued behind it, the route
// stopping in the middle), timers of both clocks on set-aside things, links saved together and cut at a save's edge, two areas of one type,
// idle and busy AI mobs, faults in a save and a restore, a refused request retried when a page frees, the slice-cost distribution over twenty
// pages with no handle left behind, fast travel and two distant players (far origins: exterior_streaming_far_disk_tests.dm). Routes on an empty pooled level as their deck,
// pages of 23 cells (begin_route() in exterior_route_tests.dm); nothing here generates an expedition station.

/// A route whose save and restore fault on purpose: the save at its `save_fault_at`th cell, the restore at its first `restore_faults` cells.
/datum/exterior_route/unit_test_faulty
	var/save_fault_at = 0 as num
	var/restore_faults = 0 as num

/datum/exterior_route/unit_test_faulty/save_cell(datum/exterior_page/P, datum/exterior_page_save/S, cell as num)
	if(save_fault_at && cell == save_fault_at)
		save_fault_at = 0
		throw EXCEPTION("injected save fault")
	return ..()

/datum/exterior_route/unit_test_faulty/restore_cell(datum/exterior_page/P, list/rows /*: list(num|text|path|list(num|text|path)|null) */, i as num)
	if(restore_faults > 0)
		restore_faults--
		throw EXCEPTION("injected restore fault")
	return ..()

/// Runs kernel passes (a decisecond each) until nothing of the route is being saved or restored, no backing level is being built for it, no
/// residency sweep runs as a job and no retry of a refused request is due, at most `limit`. Returns the passes it ran; the longest pass is
/// settle_worst_ms.
/datum/unit_test/exterior/proc/settle_streaming(datum/exterior_route/R, limit = 1500 as num) as num
	. = 0
	settle_worst_ms = 0
	while(. < limit)
		var/list/busy /*: list(text) */ = list()
		for(var/datum/exterior_page/P as anything in R.pages)
			if(P.state == EXTERIOR_PAGE_SAVING || P.state == EXTERIOR_PAGE_RESTORING)
				busy += "[P.key] [P.state] phase [P.work_phase] index [P.work_index] slices [P.work_slices]"
		if(SSmapping.backing_builds_count(R.purpose))
			busy += "a backing level is being built"
		if(R.sweep_phase)
			busy += "residency sweep [R.sweep_run?.number] phase [R.sweep_phase] index [R.sweep_index]"
		if(R.rim_working)
			busy += "rim work: seams [R.rim_seams_due ? "due" : "done"], [LAZYLEN(R.rim_due)] cell(s) due"
		if(after_unique_pending(R, TYPE_PROC_REF(/datum/exterior_route, retry_refused)))
			busy += "a retry of [length(R.refused)] refused page(s) is due"
		if(!length(busy))
			return
		if(. % 100 == 99)
			log_world("EXTERIOR STREAMING: still settling after [. + 1] pass(es): [jointext(busy, "; ")]; working [R.working] ([istype(handle_get(R.working), /datum/exterior_page) ? "a page" : "none"]), [length(R.work_queue)] waiting")
		var/pass_started = TICK_USAGE
		test_time(1)
		settle_worst_ms = max(settle_worst_ms, TICK_USAGE_TO_MS(pass_started))
		.++
	TEST_FAIL("the route's saves and restores did not settle in [limit] pass(es)")

/// The route streams as jobs from now on (run_async()), with `levels` backing levels ready (taken from the empty pool or built as jobs and
/// settled), so the test's requests lease at once.
/datum/unit_test/exterior/proc/async_route(datum/exterior_route/R, levels = 1 as num) as null
	R.run_async("test")
	settle_streaming(R)
	while(SSmapping.backing_level_count(R.purpose) < levels)
		if(!SSmapping.prebuild_backing_level(R.purpose, R.page_size + 2, max(R.backing_budget, levels), INFINITY, "test"))
			TEST_FAIL("backing level [SSmapping.backing_level_count(R.purpose) + 1] of [levels] could not be begun")
			return
		settle_streaming(R)

/// A save that runs as a job is sliced over several kernel passes. A request for the page in the middle waits and gets the saved content back
/// (the same crate, not a fresh page), a step into it waits and lands once it is back, and a second eviction waits behind the first.
/datum/unit_test/exterior/async_save_meets_request_step_and_queue/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/async_save_meets_request_step_and_queue/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	async_route(R)
	R.slice_cells = 20
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/datum/exterior_page/Q = R.request_page(-1, 2, "test")
	TEST_ASSERT(P && Q, "two pages are leased")
	R.owner_turf(-10, 30).ChangeTurf(/turf/simulated/floor)
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.owner_turf(-10, 30))
	var/obj/item/tool/wrench/far_item = allocate(/obj/item/tool/wrench, R.owner_turf(-10, 55))
	var/mob/living/carbon/human/walker = allocate(/mob/living/carbon/human, locate(2, 30, anchor))
	var/releases = GLOB.backing_releases
	TEST_ASSERT(R.evict_page(P, "test"), "page -1,1 begins to leave as a job")
	TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_SAVING, "it is being saved")
	TEST_ASSERT(R.evict_page(Q, "test"), "page -1,2 begins to leave too")
	TEST_ASSERT_EQUAL(length(R.work_queue), 1, "its save waits behind the first")
	test_time(1)
	test_time(1)
	TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_SAVING, "two passes in, page -1,1 is still being saved")
	TEST_ASSERT(P.work_index > 1 && P.work_index <= R.page_size * R.page_size, "part way through its cells ([P.work_index - 1] saved)")
	TEST_ASSERT_EQUAL(Q.work_index, 1, "page -1,2 has not started")
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test"), P, "a request in the middle gets the page being saved (it waits)")
	TEST_ASSERT(P.wanted_back, "and the page is wanted back")
	step(walker, WEST)
	TEST_ASSERT_EQUAL(walker.z, anchor, "a step into the page being saved waits on the deck")
	var/passes = settle_streaming(R)
	log_world("EXTERIOR STREAMING: async save, restore and queued save settled in [passes] pass(es); [P.work_slices] slice(s) for page -1,1")
	TEST_ASSERT_EQUAL(GLOB.backing_releases - releases, 2, "each slot was released once")
	var/datum/exterior_page/back = R.page_at(-1, 1)
	TEST_ASSERT_EQUAL(back?.state, EXTERIOR_PAGE_RESIDENT, "page -1,1 is back")
	TEST_ASSERT_NULL(R.save_of(exterior_page_key(-1, 1, 1)), "restored from its save (consumed)")
	TEST_ASSERT_EQUAL(get_turf(crate), R.owner_turf(-10, 30), "the same crate is on its cell")
	TEST_ASSERT(istype(R.owner_turf(-10, 30), /turf/simulated/floor), "on its floor")
	TEST_ASSERT_NULL(R.page_at(-1, 2), "page -1,2 left after it")
	TEST_ASSERT_NOTNULL(R.save_of(exterior_page_key(-1, 2, 1)), "with its save")
	TEST_ASSERT_NULL(far_item.loc, "its wrench is set aside")
	TEST_ASSERT_NULL(R.work_queue, "nothing waits")
	TEST_ASSERT_NULL(R.working, "nothing runs")
	test_time(5)
	var/list/at /*: list(num) */ = R.canonical_of(get_turf(walker))
	log_world("EXTERIOR STREAMING: the walker who stepped into the page being saved is at canonical [at?[1]],[at?[2]] (z[walker.z])")
	TEST_ASSERT(at && at[1] <= 1, "the kept step landed on the page once it was back (and the walker drifts on in vacuum)")
	TEST_ASSERT_EQUAL(R.owner_turf(at[1], at[2]), get_turf(walker), "on a live cell of it")

/// The route asked to stop while a page is half saved: the save runs to its end first (its slot released once, everything set aside held by
/// the save), the stop is refused because the save holds what was left there, and nothing more happens to the slot afterwards.
/datum/unit_test/exterior/stop_mid_save_loses_nothing/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/stop_mid_save_loses_nothing/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	async_route(R)
	R.slice_cells = 20
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.owner_turf(-3, 44))
	var/obj/item/pen/pen = allocate(/obj/item/pen, crate)
	var/releases = GLOB.backing_releases
	TEST_ASSERT(R.evict_page(P, "test"), "the page begins to leave as a job")
	test_time(1)
	TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_SAVING, "it is half saved")
	TEST_ASSERT(!R.finish(FALSE), "the stop is refused: the save holds what was left")
	TEST_ASSERT_NULL(R.page_at(-1, 1), "the save ran to its end")
	TEST_ASSERT_EQUAL(GLOB.backing_releases - releases, 1, "its slot was released once")
	var/datum/exterior_page_save/S = R.save_of(exterior_page_key(-1, 1, 1))
	TEST_ASSERT(S && (crate in S.parked), "the crate is held by the save")
	TEST_ASSERT_EQUAL(pen.loc, crate, "with the pen in it")
	test_time(5)
	TEST_ASSERT_EQUAL(GLOB.backing_releases - releases, 1, "the job's end released nothing more")
	TEST_ASSERT(!QDELETED(crate), "nothing was deleted")

/// Timers of both clocks on things set aside never run out of the world: an own-clock timer pauses with its holder and runs after the time it
/// had left; a world-clock timer that comes due is held and goes off when its holder is back. Nested things are held as well.
/datum/unit_test/exterior/set_aside_timers_hold_on_both_clocks/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/set_aside_timers_hold_on_both_clocks/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.callback_horizon = 0 // a timer due soon does not pin the page here: it is paused or held with its holder
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/obj/item/tool/wrench/own = allocate(/obj/item/tool/wrench, R.owner_turf(-5, 30))
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.owner_turf(-6, 30))
	var/obj/item/tool/wrench/world_one = allocate(/obj/item/tool/wrench, crate)
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	var/holds = GLOB.world_timer_hold_count
	var/delivered = GLOB.exterior_world_timers_delivered
	after(own, 5 SECONDS, GLOBAL_PROC_REF(exterior_test_callback))
	after(world_one, 5 SECONDS, GLOBAL_PROC_REF(exterior_test_callback), clock = CLOCK_WORLD)
	TEST_ASSERT(R.evict_page(P, "test"), "the page leaves residency")
	TEST_ASSERT(GLOB.world_timer_hold_count > holds, "the set-aside things' world-clock timers are held")
	test_time(20 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 0, "twenty seconds on, neither timer ran out of the world")
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page is back")
	TEST_ASSERT_EQUAL(GLOB.world_timer_hold_count, holds, "every hold is released")
	test_time(1)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 1, "the world-clock timer that came due went off once its holder was back")
	TEST_ASSERT_EQUAL(GLOB.exterior_world_timers_delivered - delivered, 1, "counted")
	test_time(6 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks, 2, "the own-clock timer ran after the five seconds it had left")

/// A buckle, a pull and a grab between things saved with one page come back with them; a pull from someone off the page is cut at the save
/// (logged, counted), and the puller is let go cleanly.
/datum/unit_test/exterior/links_survive_a_page_and_cut_at_its_edge/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/links_survive_a_page_and_cut_at_its_edge/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.callback_horizon = 0
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/turf/T = R.owner_turf(-10, 30)
	var/turf/U = R.owner_turf(-9, 30)
	var/obj/structure/bed/chair/office/chair = allocate(/obj/structure/bed/chair/office, T)
	var/mob/living/carbon/human/sitter = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(chair.buckle_mob(sitter), "setup: buckled")
	var/mob/living/carbon/human/puller = allocate(/mob/living/carbon/human, U)
	var/obj/structure/closet/crate/pulled = allocate(/obj/structure/closet/crate, R.owner_turf(-8, 30))
	puller.start_pulling(pulled)
	TEST_ASSERT_EQUAL(puller.pulling_target(), pulled, "setup: pulling")
	var/mob/living/carbon/human/assailant = allocate(/mob/living/carbon/human, R.owner_turf(-10, 32))
	var/mob/living/carbon/human/victim = allocate(/mob/living/carbon/human, R.owner_turf(-10, 32))
	if(!hud_of(assailant)?.zone_sel)
		rel_set(test_hud(assailant), nameof(/datum/hud::zone_sel), allocate(/atom/movable/screen/zone_sel))
	var/obj/item/grab/G = allocate(/obj/item/grab, assailant, victim)
	TEST_ASSERT_EQUAL(G.grab_target(), victim, "setup: grabbed")
	// A pull across the save's edge: the puller on the deck's last cell, what it pulls on the page's first, across the seam.
	var/mob/living/carbon/human/outside = allocate(/mob/living/carbon/human, locate(2, 40, anchor))
	var/obj/structure/closet/crate/left = allocate(/obj/structure/closet/crate, R.owner_turf(1, 40))
	outside.start_pulling(left)
	TEST_ASSERT_EQUAL(outside.pulling_target(), left, "setup: the pull across the seam")
	var/cut = GLOB.exterior_links_cut
	TEST_ASSERT(R.evict_page(P, "test"), "the page leaves residency")
	TEST_ASSERT_NULL(sitter.loc, "the sitter is set aside")
	TEST_ASSERT_EQUAL(GLOB.exterior_links_cut - cut, 1, "one link was cut at the save's edge")
	TEST_ASSERT_NULL(outside.pulling_target(), "the puller on the deck was let go")
	TEST_ASSERT_NULL(left.pulled_by_mob(), "and the crate it pulled")
	test_time(1 SECONDS)
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page is back")
	test_time(1 SECONDS) // the links' own rechecks run now everything is back
	TEST_ASSERT_EQUAL(sitter.buckled_to(), chair, "the sitter is still buckled")
	TEST_ASSERT_EQUAL(get_turf(sitter), get_turf(chair), "on the chair")
	TEST_ASSERT_EQUAL(puller.pulling_target(), pulled, "the pull inside the page came back")
	TEST_ASSERT(!QDELETED(G) && G.grab_target() == victim, "the grab came back")
	TEST_ASSERT(G in victim.grabbed_by_list(), "the victim lists it")

/// Two areas of one type on one page are two places: each cell comes back in its own area instance.
/datum/unit_test/exterior/two_areas_of_one_type_restore_apart/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/area/first = new /area/shadekin()
	var/area/second = new /area/shadekin()
	var/turf/A = R.owner_turf(-10, 30).ChangeTurf(/turf/simulated/floor)
	var/turf/B = R.owner_turf(-5, 30).ChangeTurf(/turf/simulated/floor)
	ChangeArea(A, first)
	ChangeArea(B, second)
	TEST_ASSERT(R.evict_page(P, "test"), "the page leaves residency")
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page is back")
	TEST_ASSERT_EQUAL(R.owner_turf(-10, 30).loc, first, "the first cell is in the first area")
	TEST_ASSERT_EQUAL(R.owner_turf(-5, 30).loc, second, "the second cell is in the second, not the first of its type")

/// An AI mob nobody is near is saved with its page (its timers pause with it) and comes back; one that is busy or fighting a player keeps it.
/datum/unit_test/exterior/idle_ai_mob_saved_busy_one_pins/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/idle_ai_mob_saved_busy_one_pins/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse, R.owner_turf(-10, 30))
	TEST_ASSERT_NOTNULL(M.ai_brain, "setup: the mouse has a brain")
	var/alist/reasons = R.page_reasons(P)
	log_world("EXTERIOR STREAMING: an idle mouse's page reasons: [json_encode(reasons)]")
	TEST_ASSERT(!R.reasons_pin(reasons), "an idle AI mob pins nothing")
	TEST_ASSERT(R.evict_page(P, "test"), "its page leaves residency")
	TEST_ASSERT_NULL(M.loc, "the mouse is set aside")
	TEST_ASSERT(R.save_of(exterior_page_key(-1, 1, 1))?.timers > 0, "its timers are paused with it")
	test_time(30 SECONDS)
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page is back")
	TEST_ASSERT_EQUAL(get_turf(M), R.owner_turf(-10, 30), "the mouse with it")
	TEST_ASSERT_NOTNULL(M.ai_brain, "its brain too")
	// Fighting a player keeps it.
	var/mob/living/carbon/human/player = allocate(/mob/living/carbon/human, locate(80, 30, anchor))
	registry_join(REGISTRY_PLAYERS, player)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, player)
	M.ai_brain.set_primary_target(player)
	TEST_ASSERT_NOTNULL(R.page_reasons(R.page_at(-1, 1))[EXTERIOR_REASON_ACTIVE], "a mob fighting a player is active")
	TEST_ASSERT(!R.evict_page(R.page_at(-1, 1), "test"), "and keeps its page")
	M.ai_brain.set_primary_target(null)
	hold_busy(M, 1 MINUTE)
	TEST_ASSERT_NOTNULL(R.page_reasons(R.page_at(-1, 1))[EXTERIOR_REASON_ACTIVE], "a busy mob is active")
	TEST_ASSERT(!R.evict_page(R.page_at(-1, 1), "test"), "and keeps its page")
	release_busy(M)

/// A save that faults part way rolls the page back in place (resident, nothing lost); a restore that faults is undone (the slot released, the
/// save untouched) and retried after EXTERIOR_RETRY_DELAY, coming back whole.
/datum/unit_test/exterior/faults_roll_back_and_retry/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/faults_roll_back_and_retry/proc/exercise() as null
	var/datum/exterior_route/unit_test_faulty/R = begin_route(/datum/exterior_route/unit_test_faulty)
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	R.owner_turf(-10, 30).ChangeTurf(/turf/simulated/wall)
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.owner_turf(-10, 40))
	var/list/before /*: list(text) */ = page_record(R, -1, 1)
	var/faults = GLOB.exterior_work_faults
	set_global(nameof(GLOB.caught_capture), list()) // the faults are reported here, not as runtimes; restored at teardown
	R.save_fault_at = 300 // past the wall (cell 165), before the crate (cell 395)
	R.evict_page(P, "test")
	TEST_ASSERT_EQUAL(GLOB.exterior_work_faults - faults, 1, "the save fault is caught and counted")
	TEST_ASSERT_EQUAL(R.page_at(-1, 1)?.state, EXTERIOR_PAGE_RESIDENT, "the page is rolled back in place")
	TEST_ASSERT(records_match(before, page_record(R, -1, 1), "the rolled back page"), "nothing was lost")
	TEST_ASSERT_NULL(R.save_of(exterior_page_key(-1, 1, 1)), "no save is left")
	TEST_ASSERT(R.evict_page(R.page_at(-1, 1), "test"), "it leaves cleanly afterwards")
	R.restore_faults = 1
	TEST_ASSERT_NULL(R.request_page(-1, 1, "test"), "a restore that faults gives no page")
	TEST_ASSERT_EQUAL(GLOB.exterior_work_faults - faults, 2, "counted")
	TEST_ASSERT_NULL(R.page_at(-1, 1), "the slot is released")
	var/datum/exterior_page_save/S = R.save_of(exterior_page_key(-1, 1, 1))
	TEST_ASSERT(S && (crate in S.parked) && S.changed == 1, "the save is untouched")
	TEST_ASSERT_NULL(crate.loc, "the crate is out of the world again")
	test_time(EXTERIOR_RETRY_DELAY + 2)
	TEST_ASSERT_EQUAL(R.page_at(-1, 1)?.state, EXTERIOR_PAGE_RESIDENT, "the retry restored it")
	TEST_ASSERT(records_match(before, page_record(R, -1, 1), "the retried page"), "whole")
	TEST_ASSERT_EQUAL(length(GLOB.caught_capture), 2, "both faults were reported ([jointext(GLOB.caught_capture, "; ")])")

/// A request refused for the budget is asked again as soon as a page frees (counted), not at the next sweep.
/datum/unit_test/exterior/budget_refusal_retried_when_page_frees/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/budget_refusal_retried_when_page_frees/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 2
	var/datum/exterior_page/A = R.request_page(-1, 1, "test")
	var/datum/exterior_page/B = R.request_page(-1, 2, "test")
	LAZYADD(A.leases, "test")
	LAZYADD(B.leases, "test")
	var/retries = GLOB.exterior_budget_retries
	TEST_ASSERT_NULL(R.request_page(-1, 3, "test"), "a third page is refused")
	TEST_ASSERT_NOTNULL(R.refused?[exterior_page_key(-1, 3, 1)], "the refusal is noted")
	LAZYREMOVE(A.leases, "test")
	TEST_ASSERT(R.evict_page(A, "test"), "a page leaves")
	test_time(1)
	TEST_ASSERT_EQUAL(R.page_at(-1, 3)?.state, EXTERIOR_PAGE_RESIDENT, "the refused page was asked for again and came")
	TEST_ASSERT_EQUAL(GLOB.exterior_budget_retries - retries, 1, "the retry is counted")
	TEST_ASSERT_NULL(R.refused, "nothing is left noted")
	LAZYREMOVE(B.leases, "test")

/// Twenty pages of mixed content (walls, floors with air, a crate with things in it, a mouse) are saved and restored as jobs under the test
/// clock: the slice costs are logged as a distribution, nothing of the evicted pages is left behind (no page, no handle to a page or a slot's
/// turf, no queue), and every page comes back.
/datum/unit_test/exterior/twenty_pages_slice_costs_and_no_handles_left/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/twenty_pages_slice_costs_and_no_handles_left/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	async_route(R, 2)
	R.callback_horizon = 0
	var/list/pages /*: list(/datum/exterior_page) */ = list()
	var/list/page_hs /*: list(num|text) */ = list()
	var/list/turf_hs /*: list(num|text) */ = list()
	var/list/crates /*: list(/obj/structure/closet/crate) */ = list()
	for(var/i in 1 to 20)
		var/page_x = -1 - (i - 1) % 5
		var/page_y = 1 + round((i - 1) / 5)
		var/datum/exterior_page/P = R.request_page(page_x, page_y, "test")
		TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page [page_x],[page_y] is leased")
		pages += P
		page_hs += handle_of(P)
		var/x0 = R.origin + page_x * R.page_size
		var/y0 = R.origin + page_y * R.page_size
		for(var/dx in 4 to 10)
			for(var/dy in 4 to 8)
				var/edge = dx == 4 || dx == 10 || dy == 4 || dy == 8
				var/turf/T = R.owner_turf(x0 + dx, y0 + dy).ChangeTurf(edge ? /turf/simulated/wall : /turf/simulated/floor)
				if(!edge)
					atmos_test_fill_standard_air(T, T20C)
		var/turf/inside = R.owner_turf(x0 + 6, y0 + 6)
		turf_hs += handle_of(inside)
		var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, inside)
		allocate(/obj/item/pen, crate)
		allocate(/obj/item/tool/wrench, crate)
		crates += crate
		if(i % 4 == 0)
			allocate(/mob/living/simple_mob/animal/passive/mouse, R.owner_turf(x0 + 7, y0 + 6))
	R.slice_samples = null
	var/holds = GLOB.world_timer_hold_count
	var/started = REALTIMEOFDAY
	for(var/datum/exterior_page/P as anything in pages)
		TEST_ASSERT(R.evict_page(P, "test"), "page [P.key] begins to leave")
	var/passes = settle_streaming(R)
	var/save_wall = REALTIMEOFDAY - started
	TEST_ASSERT_EQUAL(length(R.pages), 0, "every page left")
	TEST_ASSERT_EQUAL(length(R.saves), 20, "twenty saves")
	var/bytes = 0
	for(var/datum/exterior_page_save/S as anything in R.saves)
		bytes += S.bytes
	for(var/h in page_hs)
		TEST_ASSERT_NULL(handle_get(h), "no handle to an evicted page resolves")
	for(var/h in turf_hs)
		TEST_ASSERT_NULL(handle_get(h), "no handle to an evicted slot's turf resolves")
	TEST_ASSERT_EQUAL(length(R.page_handles), 0, "no page key is left")
	TEST_ASSERT_EQUAL(length(R.slot_pages), 0, "no slot is left")
	TEST_ASSERT_NULL(R.work_queue, "no queue is left")
	TEST_ASSERT_NULL(R.working, "nothing runs")
	var/list/save_d /*: list(num) */ = R.slice_distribution(1)
	R.slice_samples = null
	started = REALTIMEOFDAY
	for(var/i in 1 to 20)
		R.request_page(-1 - (i - 1) % 5, 1 + round((i - 1) / 5), "test")
	var/back_passes = settle_streaming(R)
	var/restore_wall = REALTIMEOFDAY - started
	var/list/restore_d /*: list(num) */ = R.slice_distribution(2)
	log_world("EXTERIOR STREAMING: 20 pages saved in [passes] pass(es) ([save_wall / 10] s wall): [save_d[1]] slice(s), p50 [round(save_d[2], 0.01)] ms, p90 [round(save_d[3], 0.01)] ms, p99 [round(save_d[4], 0.01)] ms, max [round(save_d[5], 0.01)] ms, most one pass paid [round(save_d[6], 0.01)] ms; [bytes] bytes saved ([round(bytes / 20)] a page)")
	log_world("EXTERIOR STREAMING: 20 pages restored in [back_passes] pass(es) ([restore_wall / 10] s wall): [restore_d[1]] slice(s), p50 [round(restore_d[2], 0.01)] ms, p90 [round(restore_d[3], 0.01)] ms, p99 [round(restore_d[4], 0.01)] ms, max [round(restore_d[5], 0.01)] ms, most one pass paid [round(restore_d[6], 0.01)] ms")
	TEST_ASSERT_EQUAL(length(R.pages), 20, "every page is back")
	for(var/datum/exterior_page/P as anything in R.pages)
		TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_RESIDENT, "page [P.key] is resident")
	for(var/obj/structure/closet/crate/crate as anything in crates)
		TEST_ASSERT(isturf(crate.loc), "every crate is back in the world")
		TEST_ASSERT_EQUAL(length(crate.contents), 2, "with its contents")
	TEST_ASSERT_EQUAL(length(R.saves), 0, "every save is consumed")
	TEST_ASSERT_EQUAL(GLOB.world_timer_hold_count, holds, "no world-clock hold is left")
	TEST_ASSERT(save_d[3] < EXTERIOR_SLICE_MS + 50, "nine save slices in ten stay within one turf change of the budget ([save_d[3]] ms)")
	TEST_ASSERT(restore_d[3] < EXTERIOR_SLICE_MS + 50, "nine restore slices in ten stay within one turf change of the budget ([restore_d[3]] ms)")

/// A player crossing twenty pages with a budget of six: the resident set never passes the budget, untouched pages leave no save, the backing
/// pool does not grow; jumping three pages a move costs no more slots. Two players far apart keep both their pages, and a crate left behind
/// by one is saved and comes back when they return.
/datum/unit_test/exterior/fast_travel_and_distant_players/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 6
	var/mob/living/carbon/human/traveller = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	registry_join(REGISTRY_PLAYERS, traveller)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, traveller)
	var/saved = GLOB.exterior_pages_saved
	var/levels = GLOB.backing_levels_leased
	var/started = REALTIMEOFDAY
	var/max_resident = 0
	for(var/stride in list(1, 3))
		for(var/i in 1 to 20)
			var/page_x = -i * stride
			var/cx = R.origin + page_x * R.page_size + 11
			TEST_ASSERT_NOTNULL(R.request_page(page_x, 1, "test"), "stride [stride] page [page_x] comes")
			traveller.forceMove(R.owner_turf(cx, 36))
			for(var/datum/exterior_page/P as anything in R.pages)
				P.idle_since = world.time - R.idle_grace - 1
			R.residency_sweep()
			max_resident = max(max_resident, length(R.pages))
			TEST_ASSERT(length(R.pages) <= R.resident_budget, "stride [stride] step [i]: within the budget ([length(R.pages)])")
		log_world("EXTERIOR STREAMING: travel at [stride] page(s) a move: 20 moves in [(REALTIMEOFDAY - started) / 10] s, at most [max_resident] page(s) resident, [GLOB.backing_levels_leased - levels] backing level(s) added")
		started = REALTIMEOFDAY
		traveller.forceMove(locate(10, 30, anchor))
		for(var/datum/exterior_page/P as anything in R.pages)
			P.idle_since = world.time - R.idle_grace - 1
		R.residency_sweep()
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_saved, saved, "untouched pages left no save")
	TEST_ASSERT(GLOB.backing_levels_leased - levels <= 1, "the backing pool grew by one level at most")
	// Two players far apart.
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	registry_join(REGISTRY_PLAYERS, other)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, other)
	R.request_page(-2, 1, "test")
	traveller.forceMove(R.owner_turf(-35, 36))
	R.request_page(-30, 1, "test")
	other.forceMove(R.owner_turf(R.origin - 30 * R.page_size + 11, 36))
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.owner_turf(-35, 37))
	R.residency_sweep()
	TEST_ASSERT(R.page_at(-2, 1) && R.page_at(-30, 1), "both players' pages are resident")
	R.request_page(-10, 1, "test")
	traveller.forceMove(R.owner_turf(R.origin - 10 * R.page_size + 11, 36))
	for(var/datum/exterior_page/P as anything in R.pages)
		P.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	TEST_ASSERT_NULL(R.page_at(-2, 1), "the page the crate was left on leaves")
	TEST_ASSERT_NULL(crate.loc, "the crate is saved with it")
	TEST_ASSERT_NOTNULL(R.page_at(-30, 1), "the other player's page stays")
	R.request_page(-2, 1, "test")
	traveller.forceMove(R.owner_turf(-34, 36))
	R.residency_sweep()
	TEST_ASSERT_EQUAL(get_turf(crate), R.owner_turf(-35, 37), "the crate is back where it was left")
	TEST_ASSERT_NOTNULL(R.page_at(-30, 1), "and the other player's page never left")
	traveller.forceMove(locate(10, 30, anchor))
	other.forceMove(locate(12, 30, anchor))
