// Continuous exterior space, step 5 of doc/rewrite/proposals/continuous_space.md (code/world/systems/mapping_streaming.dm): pages leave
// residency saved and come back exactly, an untouched page is made again from its seed, interest has hysteresis, the resident budget evicts the
// least recently needed page nothing pins, a protected mob is never set aside, stale handles to an evicted slot are refused, a throw and a shot
// meeting a page as it is saved are resolved, and a sealed room holds its air across the eviction of its neighbour and of its own page. A route
// on an empty pooled level as its deck, pages of 23 cells (begin_route() in exterior_route_tests.dm). Nothing here generates an expedition
// station.

/// A route whose pages are made with a few walls from their seed (generated_cells()): a pure function of the page's coordinates and seed.
/datum/exterior_route/unit_test_terrain

/datum/exterior_route/unit_test_terrain/generated_cells(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck as num, page_seed as num)
	. = alist()
	var/alist/made = .
	var/state = page_seed % 65521
	for(var/i in 1 to 6)
		state = (state * 75 + 74) % 65537 // below 2^24 throughout: exact
		made[state % (page_size * page_size) + 1] = /turf/simulated/wall

/// What page px, py of deck 1 holds, one line per cell: its turf, area, dir and contents (nested one level). Compared before and after.
/datum/unit_test/exterior/proc/page_record(datum/exterior_route/R, page_x as num, page_y as num) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	var/x0 = R.origin + page_x * R.page_size
	var/y0 = R.origin + page_y * R.page_size
	for(var/cy in y0 to y0 + R.page_size - 1)
		for(var/cx in x0 to x0 + R.page_size - 1)
			var/turf/T = R.owner_turf(cx, cy)
			if(!T)
				record += "[cx],[cy] not resident"
				continue
			var/list/held /*: list(text) */ = list()
			FOR_CONTENTS(var/atom/movable/AM as anything, T)
				if(!atom_rules_of(AM).simulated)
					continue
				var/list/inner /*: list(text) */ = list()
				FOR_CONTENTS(var/atom/movable/I as anything, AM)
					inner += "[I.type]"
				held += "[AM.type]([AM.name])[length(inner) ? "{[jointext(sortList(inner), ",")]}" : ""]"
			if(T.type == /turf/space && !length(held) && istype(T.loc, /area/space))
				continue // bare vacuum: the record stays short
			record += "[cx],[cy] [T.type] [T.loc.type] dir [T.dir] [jointext(sortList(held), ";")]"

/// A page with a floor, a wall, laid flooring, air, a crate holding a pen and a renamed wrench with a pending timer leaves residency (its slot
/// released, its handles refused) and comes back identical: the same cells, the same contents (the same objects), the same air, and the
/// timer goes off after the time it had left, paused while the page was saved.
/datum/unit_test/exterior/page_saved_and_restored_is_identical/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/page_saved_and_restored_is_identical/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_NOTNULL(P, "page -1,1 is leased")
	var/turf/simulated/floor/F = R.owner_turf(-5, 30).ChangeTurf(/turf/simulated/floor)
	F.install_flooring(get_flooring_data(/datum/decl/flooring/tiling))
	F.set_dir(EAST)
	TEST_ASSERT_EQUAL(F.dir, EAST, "the floor faces east")
	R.owner_turf(-6, 30).ChangeTurf(/turf/simulated/wall)
	var/turf/simulated/floor/G = R.owner_turf(-4, 30).ChangeTurf(/turf/simulated/floor)
	atmos_test_fill_standard_air(F, T20C)
	atmos_test_fill_standard_air(G, T20C + 30)
	var/moles_f = F.turf_air().total_moles()
	var/temperature_g = G.turf_air().return_temperature()
	var/obj/item/tool/wrench/wrench = allocate(/obj/item/tool/wrench, F)
	wrench.name = "saved wrench"
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, G)
	var/obj/item/pen/pen = allocate(/obj/item/pen, crate)
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	var/ran = GLOB.exterior_test_callbacks
	after(wrench, 2 MINUTES, GLOBAL_PROC_REF(exterior_test_callback))
	TEST_ASSERT_NULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "a timer two minutes off is no pin: it pauses with its holder")
	var/list/before /*: list(text) */ = page_record(R, -1, 1)
	var/handle = handle_of(F)
	var/datum/backing_lease/old_lease = P.lease
	var/saved = GLOB.exterior_pages_saved
	var/evicted = GLOB.exterior_pages_evicted
	TEST_ASSERT(R.evict_page(P, "test"), "the page leaves residency")
	TEST_ASSERT_NULL(R.page_at(-1, 1), "it is no longer a page of the route")
	TEST_ASSERT_NULL(R.owner_turf(-5, 30), "its cells have no live turf")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_evicted - evicted, 1, "one eviction")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_saved - saved, 1, "one save")
	var/datum/exterior_page_save/S = R.save_of(exterior_page_key(-1, 1, 1))
	TEST_ASSERT_NOTNULL(S, "the route keeps its save")
	TEST_ASSERT_EQUAL(S.changed, 3, "three cells differ from vacuum")
	TEST_ASSERT_EQUAL(length(S.parked), 2, "the wrench and the crate are set aside (the pen inside the crate)")
	TEST_ASSERT(S.bytes > 0, "the recorded cells have a size")
	TEST_ASSERT_NULL(wrench.loc, "the wrench is out of the world")
	TEST_ASSERT_EQUAL(pen.loc, crate, "the pen is still in the crate")
	TEST_ASSERT_NULL(handle_get(handle), "a handle to the evicted slot's turf is refused")
	log_world("EXTERIOR STREAMING: saved page -1,1: [S.changed] cell(s), [S.bytes] bytes, [length(S.parked)] movable(s), [S.timers] timer(s); [round(GLOB.exterior_save_ms, 0.01)] ms saving so far")
	test_time(1 MINUTES)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks - ran, 0, "the timer is paused while the page is saved")
	var/restored = GLOB.exterior_pages_restored
	var/datum/exterior_page/Q = R.request_page(-1, 1, "test")
	TEST_ASSERT_NOTNULL(Q, "the page is requested again")
	TEST_ASSERT_EQUAL(Q.state, EXTERIOR_PAGE_RESIDENT, "and restored at once (sync)")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_restored - restored, 1, "one restore")
	TEST_ASSERT_NULL(R.save_of(exterior_page_key(-1, 1, 1)), "the save is consumed")
	TEST_ASSERT(Q.lease.slot != old_lease.slot || Q.lease.incarnation != old_lease.incarnation, "on a new incarnation")
	TEST_ASSERT_NULL(handle_get(handle), "the old handle still resolves nothing")
	var/list/after /*: list(text) */ = page_record(R, -1, 1)
	TEST_ASSERT(records_match(before, after, "the restored page"), "the restored page matches what was saved")
	var/turf/simulated/floor/F2 = R.owner_turf(-5, 30)
	TEST_ASSERT(istype(F2), "the floor is back")
	TEST_ASSERT_EQUAL(F2.flooring?.type, /datum/decl/flooring/tiling, "with its laid flooring")
	TEST_ASSERT(abs(F2.turf_air().total_moles() - moles_f) < 0.01, "and its air ([moles_f] -> [F2.turf_air().total_moles()] mol)")
	var/turf/simulated/floor/G2 = R.owner_turf(-4, 30)
	TEST_ASSERT(abs(G2.turf_air().return_temperature() - temperature_g) < 0.1, "the warm floor kept its temperature")
	TEST_ASSERT_EQUAL(get_turf(wrench), F2, "the same wrench is back on its cell")
	TEST_ASSERT_EQUAL(wrench.name, "saved wrench", "with its state")
	TEST_ASSERT_EQUAL(crate.loc, G2, "the crate on its cell")
	TEST_ASSERT_EQUAL(pen.loc, crate, "the pen in the crate")
	test_time(90 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks - ran, 0, "two and a half minutes on, the timer has not run: it had two minutes left of its own clock")
	test_time(40 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks - ran, 1, "after the time it had left, it ran")

/// An untouched page leaves no save and is made again identically from its seed; a page whose seed-made wall was broken keeps exactly that change.
/datum/unit_test/exterior/untouched_page_regenerates_identically/Run()
	var/datum/exterior_route/R = begin_route(/datum/exterior_route/unit_test_terrain)
	TEST_ASSERT_NOTNULL(R, "the route with terrain starts")
	var/regenerated = GLOB.exterior_pages_regenerated
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page -1,1 is made")
	TEST_ASSERT(length(P.generated) > 0, "its seed made walls ([length(P.generated)])")
	var/list/first /*: list(text) */ = page_record(R, -1, 1)
	TEST_ASSERT_EQUAL(length(first), length(P.generated), "the record is the seed's walls")
	var/saved = GLOB.exterior_pages_saved
	TEST_ASSERT(R.evict_page(P, "test"), "the untouched page leaves residency")
	TEST_ASSERT_NULL(R.save_of(exterior_page_key(-1, 1, 1)), "it left no save")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_saved, saved, "nothing was saved")
	P = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "it is made again")
	TEST_ASSERT(records_match(first, page_record(R, -1, 1), "the regenerated page"), "it is made identically")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_regenerated - regenerated, 2, "made from its seed twice")
	TEST_ASSERT(R.page_seed(-1, 1, 1) != R.page_seed(-2, 1, 1), "another page has another seed")
	// Break one of the seed's walls: the save holds that one cell, and the page comes back with it broken and the others standing.
	var/cell = 0
	for(var/c in P.generated)
		cell = c
		break
	var/turf/broken = R.cell_turf(P, cell)
	var/list/at /*: list(num) */ = R.canonical_of(broken)
	broken.ChangeTurf(/turf/space)
	var/list/changed /*: list(text) */ = page_record(R, -1, 1)
	TEST_ASSERT(R.evict_page(P, "test"), "the changed page leaves residency")
	var/datum/exterior_page_save/S = R.save_of(exterior_page_key(-1, 1, 1))
	TEST_ASSERT_EQUAL(S?.changed, 1, "its save holds the one broken wall")
	P = R.request_page(-1, 1, "test")
	TEST_ASSERT(records_match(changed, page_record(R, -1, 1), "the restored terrain"), "it comes back with the wall broken and the rest standing")
	TEST_ASSERT(istype(R.owner_turf(at[1], at[2]), /turf/space), "the broken cell is vacuum")

/// A player pacing across the admission line admits the pages ahead of them once: inside keep_margin nothing is evicted, so no page is saved,
/// restored or leased again however often they cross it. Far away, past the grace period, the pages leave.
/datum/unit_test/exterior/oscillating_anchor_causes_no_churn/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	registry_join(REGISTRY_PLAYERS, body)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, body)
	R.residency_sweep()
	TEST_ASSERT_NULL(R.page_at(-1, 1), "nine cells from page -1,1 nothing is admitted (nearby_margin [R.nearby_margin])")
	body.forceMove(locate(9, 30, anchor))
	R.residency_sweep()
	TEST_ASSERT_NOTNULL(R.page_at(-1, 1), "eight cells away the page ahead is admitted")
	var/admitted = GLOB.exterior_pages_admitted
	var/evicted = GLOB.exterior_pages_evicted
	var/leases = GLOB.backing_leases
	for(var/i in 1 to 5)
		body.forceMove(locate(10, 30, anchor))
		for(var/datum/exterior_page/P as anything in R.pages)
			P.idle_since = world.time - R.idle_grace - 1
		R.residency_sweep()
		TEST_ASSERT_NOTNULL(R.page_at(-1, 1), "pass [i]: nine cells away the page is kept (keep_margin [R.keep_margin])")
		body.forceMove(locate(9, 30, anchor))
		R.residency_sweep()
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_admitted, admitted, "no page admitted again")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_evicted, evicted, "none evicted")
	TEST_ASSERT_EQUAL(GLOB.backing_leases, leases, "no slot leased again")
	body.forceMove(locate(60, 30, anchor))
	R.residency_sweep()
	for(var/datum/exterior_page/P as anything in R.pages)
		P.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	TEST_ASSERT_NULL(R.page_at(-1, 1), "far away, past the grace period, the page leaves")

/// Past resident_budget pages, a request evicts the least recently needed page nothing pins; a pinned page is passed over; with every page
/// pinned the request is refused (counted) and nothing is evicted.
/datum/unit_test/exterior/budget_and_eviction_order/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 3
	var/datum/exterior_page/A = R.request_page(-1, 1, "test")
	var/datum/exterior_page/B = R.request_page(-1, 2, "test")
	var/datum/exterior_page/C = R.request_page(-1, 3, "test")
	TEST_ASSERT(A && B && C, "three pages are leased")
	A.needed_at = world.time - 30
	B.needed_at = world.time - 50
	C.needed_at = world.time - 40
	TEST_ASSERT_NOTNULL(R.request_page(-1, 0, "test"), "a fourth page is admitted")
	TEST_ASSERT_EQUAL(length(R.pages), 3, "within the budget")
	TEST_ASSERT_NULL(R.page_at(-1, 2), "the least recently needed page (B) was evicted")
	TEST_ASSERT(R.page_at(-1, 1) && R.page_at(-1, 3), "the others stay")
	LAZYADD(C.leases, "test")
	C.needed_at = world.time - 100
	TEST_ASSERT_NOTNULL(R.request_page(-2, 1, "test"), "a fifth page is admitted")
	TEST_ASSERT_NOTNULL(R.page_at(-1, 3), "the leased page is passed over though least recently needed")
	TEST_ASSERT_NULL(R.page_at(-1, 1), "the next least recently needed (A) was evicted")
	for(var/datum/exterior_page/P as anything in R.pages)
		LAZYOR(P.leases, "test")
	var/refusals = GLOB.exterior_budget_refusals
	var/evicted = GLOB.exterior_pages_evicted
	TEST_ASSERT_NULL(R.request_page(-2, 2, "test"), "with every page pinned a sixth is refused")
	TEST_ASSERT_EQUAL(GLOB.exterior_budget_refusals - refusals, 1, "the refusal is counted")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_evicted, evicted, "nothing was evicted")

/// A protected mob (a body with a mind), even inside a locker, keeps its page: an eviction is refused, the sweep past the grace period keeps
/// it, and the budget passes over it. One put onto a page while it is being saved is moved to the deck, never set aside.
/datum/unit_test/exterior/protected_mob_page_never_evicted/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, R.owner_turf(-5, 30))
	var/datum/mind/mind = own(new /datum/mind("exterior_streaming_protection_test"))
	body.mind = mind
	var/obj/structure/closet/locker = allocate(/obj/structure/closet, R.owner_turf(-5, 30))
	body.forceMove(locker)
	TEST_ASSERT(mob_is_protected(body), "the body is protected")
	var/refusals = GLOB.exterior_evict_refusals
	TEST_ASSERT(!R.evict_page(P, "test"), "its page is not evicted")
	TEST_ASSERT_EQUAL(GLOB.exterior_evict_refusals - refusals, 1, "the refusal is counted")
	P.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	P.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	TEST_ASSERT_EQUAL(R.page_at(-1, 1), P, "past the grace period the sweep keeps it")
	R.resident_budget = 1
	TEST_ASSERT_NULL(R.request_page(-1, 2, "test"), "with a budget of one a second page is refused rather than evict it")
	TEST_ASSERT_EQUAL(body.loc, locker, "the body is where it was")
	// The window of a save: someone protected reaches the page after it began to leave.
	R.resident_budget = 24
	body.forceMove(locate(10, 30, anchor))
	var/datum/exterior_page/Q = R.request_page(-1, 2, "test")
	var/turf/inside = R.owner_turf(-5, 55)
	TEST_ASSERT(R.evict_page(Q, "test", TRUE, FALSE), "page -1,2 begins to leave")
	body.forceMove(inside)
	R.drive_work(Q)
	TEST_ASSERT_NOTNULL(body.loc, "the protected body was never set aside")
	TEST_ASSERT_EQUAL(body.z, anchor, "it was put on the deck")
	TEST_ASSERT(mob_is_protected(body), "and is still protected")
	body.mind = null

/// A turf handle, a lease and a click taken on a page refuse once it is evicted and stay refused after it is restored on a new incarnation.
/datum/unit_test/exterior/stale_handles_refused_after_eviction/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/turf/T = R.owner_turf(-5, 30)
	var/handle = handle_of(T)
	var/datum/backing_lease/lease = P.lease
	var/incarnation = lease.incarnation
	allocate(/obj/item/tool/wrench, T)
	var/mob/living/carbon/human/clicker = allocate(/mob/living/carbon/human, locate(10, 30, anchor))
	TEST_ASSERT(R.evict_page(P, "test", TRUE, FALSE), "the page begins to leave")
	TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, T, world.time), "a click on a page being saved is refused")
	R.drive_work(P)
	TEST_ASSERT_NULL(handle_get(handle), "the turf handle is refused")
	TEST_ASSERT(relation_slot_generation(lease.z, lease.slot) != incarnation, "the slot's incarnation moved on")
	TEST_ASSERT(!SSmapping.release_backing_slot(lease), "the old lease releases nothing")
	TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, T, world.time), "a click on the evicted slot is refused")
	var/datum/exterior_page/Q = R.request_page(-1, 1, "test")
	TEST_ASSERT_EQUAL(Q?.state, EXTERIOR_PAGE_RESIDENT, "the page is restored")
	TEST_ASSERT_NULL(handle_get(handle), "the old handle stays refused")
	TEST_ASSERT(!SSmapping.release_backing_slot(lease), "and the old lease")
	if(Q.lease.z == lease.z && Q.lease.slot == lease.slot)
		TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, T, world.time), "a stale click on the reused slot is refused")

/// A throw toward a page that begins to leave residency mid-flight holds at the deck's last cell (never onto the slot being saved, never set
/// aside) and goes on once the page is back; a throw in flight on a page pins it; a shot meeting a page being saved holds, and once the page
/// is restored (its target set aside and back) it crosses and hits.
/datum/unit_test/exterior/throw_and_projectile_cross_evicting_page/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/throw_and_projectile_cross_evicting_page/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	// The throw.
	lease_box(R, -12, 60, 1, 60)
	var/datum/exterior_page/P = R.page_at(-1, 2)
	var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, R.owner_turf(8, 60))
	TEST_ASSERT(item.throw_at(R.owner_turf(-10, 60), 20, 1), "the throw is accepted")
	var/datum/thrownthing/TT = item.throwing
	drive_throw(TT, 2)
	TEST_ASSERT(!QDELETED(TT) && item.z == anchor, "two ticks in it is still in flight on the deck")
	var/slot_z = P.lease.z
	TEST_ASSERT(R.evict_page(P, "test", TRUE, FALSE), "its page begins to leave")
	for(var/i in 1 to 40)
		drive_throw(TT, 1)
		TEST_ASSERT(item.z != slot_z, "tick [i]: the item never entered the slot being saved")
	var/list/held_at /*: list(num) */ = R.canonical_of(get_turf(item))
	TEST_ASSERT_EQUAL(held_at?[1], 2, "it waits at the deck's last cell ([held_at?[1]])")
	var/parked = GLOB.exterior_parked
	R.drive_work(P)
	TEST_ASSERT_EQUAL(GLOB.exterior_parked, parked, "it was not set aside")
	TEST_ASSERT_NULL(R.save_of(exterior_page_key(-1, 2, 1)), "the page was saved empty (no save)")
	TEST_ASSERT_EQUAL(R.page_at(-1, 2)?.state, EXTERIOR_PAGE_RESIDENT, "the held throw asked for the page while it was saved: it came back as the save ended")
	drive_throw(TT)
	var/turf/landed = get_turf(item)
	var/list/at /*: list(num) */ = R.canonical_of(landed)
	TEST_ASSERT_NOTNULL(at, "the item is in the world")
	TEST_ASSERT_EQUAL(R.owner_turf(at[1], at[2]), landed, "on a live cell, not a seam or a stale slot")
	log_world("EXTERIOR STREAMING: the throw held at canonical 2 through the save and ended at canonical [at[1]],[at[2]] ([QDELETED(TT) ? "landed" : "still flying"])")
	// A throw in flight on a page pins it.
	var/obj/item/tool/wrench/flying = allocate(/obj/item/tool/wrench, R.owner_turf(-3, 60))
	TEST_ASSERT(flying.throw_at(R.owner_turf(-11, 60), 20, 1), "a throw on the page")
	TEST_ASSERT(!R.evict_page(R.page_at(-1, 2), "test"), "a page with a throw in flight on it is not evicted")
	drive_throw(flying.throwing)
	// The shot.
	lease_box(R, -12, 80, 1, 80)
	var/datum/exterior_page/S = R.page_at(-1, 3)
	var/mob/living/simple_mob/fixture_damage_probe/probe = allocate(/mob/living/simple_mob/fixture_damage_probe, R.owner_turf(-8, 80))
	var/turf/start = R.owner_turf(6, 80)
	var/obj/item/projectile/shot = make_shot(start)
	shot.speed = 0.1
	shot.preparePixelProjectile(probe, start)
	log_world("EXTERIOR STREAMING: the target's page before the shot: [R.page_reasons(S)[EXTERIOR_REASON_CALLBACK] || "no callback pin"]")
	R.callback_horizon = 0 // only timers already due pin now: the probe's is paused with it while the page is saved
	TEST_ASSERT(R.evict_page(S, "test", TRUE, FALSE), "the target's page begins to leave")
	shot.fire()
	for(var/i in 1 to 2)
		if(QDELETED(shot))
			break
		shot.last_projectile_move = world.time - 1
		shot.projectile_step()
	TEST_ASSERT(!QDELETED(shot), "the shot is not spent at a page being saved")
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(shot))?[1], 2, "it holds at the deck's last cell")
	TEST_ASSERT_EQUAL(probe.received, 0, "nothing was hit")
	var/saved = GLOB.exterior_pages_saved
	var/restored = GLOB.exterior_pages_restored
	R.drive_work(S)
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_saved - saved, 1, "the target's page was saved, the target set aside with it")
	TEST_ASSERT_EQUAL(GLOB.exterior_pages_restored - restored, 1, "the held shot asked for it while it was saved: it was restored from that save as the save ended")
	TEST_ASSERT_EQUAL(get_turf(probe), R.owner_turf(-8, 80), "the target is back on its cell")
	var/steps = 0
	while(!QDELETED(shot) && steps++ < 5)
		shot.last_projectile_move = world.time - 1
		shot.projectile_step()
	TEST_ASSERT_EQUAL(R.page_at(-1, 3)?.state, EXTERIOR_PAGE_RESIDENT, "the held shot asked for the page again and it came back")
	TEST_ASSERT(QDELETED(shot), "the shot ended")
	TEST_ASSERT_EQUAL(probe.received, 1, "it hit the restored target")

/// A sealed room on a page holds its air while the page beside it leaves residency and comes back, and through its own page's eviction and
/// restore (the same moles and temperature); a room straddling the seam keeps both pages resident (evicting either would vent it).
/datum/unit_test/exterior/seam_air_holds_across_neighbour_eviction/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -23, 28, -18, 42)
	// A room wholly on page -1,1, its west wall on the page's west rim, beside page -2,1.
	for(var/cx in -21 to -18)
		for(var/cy in 29 to 31)
			R.owner_turf(cx, cy).ChangeTurf((cy == 30 && (cx == -20 || cx == -19)) ? /turf/simulated/floor : /turf/simulated/wall)
	var/turf/simulated/floor/A = R.owner_turf(-20, 30)
	var/turf/simulated/floor/B = R.owner_turf(-19, 30)
	atmos_test_fill_standard_air(A, T20C)
	atmos_test_fill_standard_air(B, T20C)
	A.air_update_turf(TRUE, FALSE)
	B.air_update_turf(TRUE, FALSE)
	var/start = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(R.evict_page(R.page_at(-2, 1), "test"), "the neighbour page leaves residency")
	SSair.run_gas_frames(8)
	var/held = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(abs(held - start) < 0.01 * start, "the room held its air while its neighbour was gone ([start] -> [held] mol)")
	TEST_ASSERT_EQUAL(R.request_page(-2, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the neighbour is back")
	SSair.run_gas_frames(8)
	held = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(abs(held - start) < 0.01 * start, "and after it came back ([start] -> [held] mol)")
	TEST_ASSERT(R.evict_page(R.page_at(-1, 1), "test"), "the room's own page leaves residency")
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "and comes back")
	A = R.owner_turf(-20, 30)
	B = R.owner_turf(-19, 30)
	TEST_ASSERT(istype(A) && istype(B), "the room's floors are back")
	held = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(abs(held - start) < 0.01 * start, "with the air they had ([start] -> [held] mol)")
	SSair.run_gas_frames(8)
	held = A.turf_air().total_moles() + B.turf_air().total_moles()
	TEST_ASSERT(abs(held - start) < 0.01 * start, "and it holds ([start] -> [held] mol)")
	// A room straddling the seam between pages -2,1 and -1,1.
	for(var/cx in -23 to -20)
		for(var/cy in 39 to 41)
			R.owner_turf(cx, cy).ChangeTurf((cy == 40 && (cx == -22 || cx == -21)) ? /turf/simulated/floor : /turf/simulated/wall)
	var/turf/simulated/floor/C = R.owner_turf(-22, 40)
	var/turf/simulated/floor/D = R.owner_turf(-21, 40)
	atmos_test_fill_standard_air(C, T20C)
	atmos_test_fill_standard_air(D, T20C)
	C.air_update_turf(TRUE, FALSE)
	D.air_update_turf(TRUE, FALSE)
	var/straddle = C.turf_air().total_moles() + D.turf_air().total_moles()
	TEST_ASSERT_NOTNULL(R.seam_coupling(R.page_at(-1, 1)), "the pages are joined across the seam")
	var/groups = GLOB.exterior_group_evictions
	TEST_ASSERT(R.evict_page(R.page_at(-2, 1), "test"), "a page joined to its neighbour leaves with it")
	TEST_ASSERT_EQUAL(GLOB.exterior_group_evictions - groups, 1, "one group eviction")
	TEST_ASSERT(!R.page_at(-2, 1) && !R.page_at(-1, 1), "both pages left together")
	TEST_ASSERT_EQUAL(length(R.save_of(exterior_page_key(-2, 1, 1))?.group), 2, "the saves know their group")
	TEST_ASSERT_EQUAL(R.request_page(-2, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "asking for one page")
	TEST_ASSERT_EQUAL(R.page_at(-1, 1)?.state, EXTERIOR_PAGE_RESIDENT, "brings back both together")
	C = R.owner_turf(-22, 40)
	D = R.owner_turf(-21, 40)
	TEST_ASSERT(istype(C) && istype(D), "the straddling room's floors are back")
	SSair.run_gas_frames(8)
	held = C.turf_air().total_moles() + D.turf_air().total_moles()
	TEST_ASSERT(abs(held - straddle) < 0.01 * straddle, "the straddling room kept its air across the group's eviction ([straddle] -> [held] mol)")
	// A page joined to the deck itself never leaves (the deck stays).
	var/refusals = GLOB.exterior_evict_refusals
	R.owner_turf(1, 30).ChangeTurf(/turf/simulated/wall)
	R.owner_turf(2, 30).ChangeTurf(/turf/simulated/wall)
	TEST_ASSERT(!R.evict_page(R.page_at(-1, 1), "test"), "a page joined to the deck is kept")
	TEST_ASSERT_EQUAL(GLOB.exterior_evict_refusals - refusals, 1, "the refusal is counted")

/// A save and a restore of a page with many changed cells run in slices that each stop near EXTERIOR_SLICE_MS (a slice ends after the cell that
/// crossed it: one turf change past the budget at most; a wall made vacuum costs 3 to 30 ms, most of it the starlight refresh of its
/// neighbours), and the costs are logged for the census.
/datum/unit_test/exterior/save_slices_stay_within_budget/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_NOTNULL(P, "page -1,1 is leased")
	var/walls = 0
	for(var/cx in -20 to -2 step 2)
		for(var/cy in 26 to 46 step 2)
			R.owner_turf(cx, cy).ChangeTurf(/turf/simulated/wall)
			walls++
	set_global(nameof(GLOB.exterior_slice_max_ms), 0) // restored at teardown
	var/save_ms = GLOB.exterior_save_ms
	TEST_ASSERT(R.evict_page(P, "test"), "the page leaves residency")
	var/datum/exterior_page_save/S = R.save_of(exterior_page_key(-1, 1, 1))
	TEST_ASSERT_EQUAL(S?.changed, walls, "every wall is recorded")
	var/save_cost = GLOB.exterior_save_ms - save_ms
	var/save_slice = GLOB.exterior_slice_max_ms
	set_global(nameof(GLOB.exterior_slice_max_ms), 0)
	var/restore_ms = GLOB.exterior_restore_ms
	TEST_ASSERT_EQUAL(R.request_page(-1, 1, "test")?.state, EXTERIOR_PAGE_RESIDENT, "the page is restored")
	var/restore_cost = GLOB.exterior_restore_ms - restore_ms
	var/restore_slice = GLOB.exterior_slice_max_ms
	log_world("EXTERIOR STREAMING: [walls] walls: save [round(save_cost, 0.01)] ms (longest slice [round(save_slice, 0.01)] ms, [S.bytes] bytes), restore [round(restore_cost, 0.01)] ms (longest slice [round(restore_slice, 0.01)] ms)")
	TEST_ASSERT(save_cost > save_slice, "the save took more than one slice")
	TEST_ASSERT(save_slice < EXTERIOR_SLICE_MS + 50, "no save slice ran past the budget by more than one turf change ([save_slice] ms)")
	TEST_ASSERT(restore_slice < EXTERIOR_SLICE_MS + 50, "no restore slice ran past the budget by more than one turf change ([restore_slice] ms)")
	var/count = 0
	for(var/cx in -20 to -2 step 2)
		for(var/cy in 26 to 46 step 2)
			if(istype(R.owner_turf(cx, cy), /turf/simulated/wall))
				count++
	TEST_ASSERT_EQUAL(count, walls, "every wall is back")
