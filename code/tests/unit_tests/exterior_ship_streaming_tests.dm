// Continuous exterior space, step 5 of doc/rewrite/proposals/continuous_space.md: ships, not players, carried across exterior pages. A ship of
// the test map (Ferry-Demo or Multi-Demo, whichever footprint fits a 23-cell page) is moved page to page by attempt_move() to a landmark made
// on the destination page (the DM ship move: a turf translation between landmarks; resident flight grids are off in the test world), several
// pages a move, with a crew member registered as a player; and two crewed ships are held far apart, one past 2^24 pages. Routes as in
// exterior_route_tests.dm (begin_route()). Every ship goes back to its own landmark at the end.

/// The shuttle of the test map whose footprint fits inside one page of `page_size` cells (an area turf list, in its own frame), or null.
/datum/unit_test/exterior/proc/ship_that_fits(page_size as num, datum/shuttle/except = null) as /datum/shuttle
	for(var/name in list("Multi-Demo", "Ferry-Demo"))
		var/datum/shuttle/S = SSshuttles.shuttles[name]
		if(!S || S == except || !S.current_location())
			continue
		var/list/box /*: list(num) */ = ship_box(S)
		if(box && box[3] - box[1] < page_size - 2 && box[4] - box[2] < page_size - 2)
			return S
	return null

/// The ship's footprint relative to its landmark: list(min dx, min dy, max dx, max dy), or null with no turfs.
/datum/unit_test/exterior/proc/ship_box(datum/shuttle/S) as /list /*returns: list(num)*/
	var/turf/origin = S.interior_origin()
	if(!origin)
		return null
	var/list/box /*: list(num) */ = null
	for(var/area/A as anything in S.shuttle_area)
		for(var/turf/T in contents_of(A))
			var/dx = T.x - origin.x
			var/dy = T.y - origin.y
			if(!box)
				box = list(dx, dy, dx, dy)
			else
				box = list(min(box[1], dx), min(box[2], dy), max(box[3], dx), max(box[4], dy))
	return box

/// The ship's turfs.
/datum/unit_test/exterior/proc/ship_turfs(datum/shuttle/S) as /list /*returns: list(/turf)*/
	. = list()
	var/list/found /*: list(/turf) */ = .
	for(var/area/A as anything in S.shuttle_area)
		for(var/turf/T in contents_of(A))
			found += T

/// Makes a landmark on page P where the ship's whole footprint lies inside the page, centred, and returns it.
/datum/unit_test/exterior/proc/ship_landmark_on(datum/exterior_route/R, datum/exterior_page/P, datum/shuttle/S) as /obj/effect/shuttle_landmark
	var/list/box /*: list(num) */ = ship_box(S)
	// Centred: the crew stands as far from the page's rim as the footprint allows.
	var/lx = round((R.page_size - (box[3] - box[1] + 1)) / 2) - box[1]
	var/ly = round((R.page_size - (box[4] - box[2] + 1)) / 2) - box[2]
	var/turf/T = R.cell_turf(P, ly * R.page_size + lx + 1)
	return allocate(/obj/effect/shuttle_landmark/automatic, T)

/// The pages under the ship's turfs that are not resident, as text (empty when every one is).
/datum/unit_test/exterior/proc/ship_cold_cells(datum/exterior_route/R, datum/shuttle/S) as text
	var/list/cold /*: list(text) */ = list()
	for(var/turf/T as anything in ship_turfs(S))
		var/datum/exterior_page/P = R.page_on(T)
		if(!P || P.state != EXTERIOR_PAGE_RESIDENT)
			cold += "[T.x],[T.y],[T.z] ([P ? "page [P.key] [P.state]" : "no page"])"
	return jointext(cold, "; ")

/// Moves ship S back to `home` (a test's deferred cleanup).
/proc/exterior_ship_home(datum/shuttle/S, obj/effect/shuttle_landmark/home) as null
	if(S && home && S.current_location() != home)
		if(!S.attempt_move(home))
			log_world("EXTERIOR SHIPS: WARNING [S] could not go back to [home]")

/// Every resident page idle past its grace, then a residency sweep and the streaming work settled.
/datum/unit_test/exterior/proc/idle_sweep(datum/exterior_route/R) as null
	for(var/datum/exterior_page/W as anything in R.pages)
		W.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	settle_streaming(R)

/// A crewed ship moved three pages at a time, twenty moves west: before each move the destination page is leased (the flight plan), the ship
/// lands wholly on resident cells, nothing under it is evicted by the sweeps after each move, the pages it left go, the resident pages stay
/// within the budget and no page (the flight plan's or a prefetch around the crew) is refused for it.
/datum/unit_test/exterior/ship_crosses_pages_at_speed/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/ship_crosses_pages_at_speed/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 9 // a crew member within nearby_margin of a page corner wants its 2 x 2 pages, and the flight plan leases one more ahead
	var/datum/shuttle/S = ship_that_fits(R.page_size)
	TEST_ASSERT_NOTNULL(S, "a ship of the test map fits a page of [R.page_size] cells")
	var/obj/effect/shuttle_landmark/home = S.current_location()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_ship_home), S, home)
	var/list/turfs /*: list(/turf) */ = ship_turfs(S)
	var/turf/deck_cell = null
	for(var/turf/T as anything in turfs)
		if(!T.density)
			deck_cell = T
			break
	TEST_ASSERT_NOTNULL(deck_cell, "the ship has an open cell")
	var/mob/living/carbon/human/crew = allocate(/mob/living/carbon/human, deck_cell)
	registry_join(REGISTRY_PLAYERS, crew)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, crew)
	var/refusals = GLOB.exterior_budget_refusals
	var/list/move_ms /*: list(num) */ = list()
	var/max_resident = 0
	var/crossed = 0
	var/obj/effect/shuttle_landmark/left = null
	for(var/i in 1 to 20)
		var/page_x = -3 * i
		var/started = TICK_USAGE_REAL
		var/datum/exterior_page/P = R.request_page(page_x, 1, "ship flight plan")
		settle_streaming(R)
		P = R.page_at(page_x, 1)
		TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "move [i]: page [page_x] ahead is resident before the ship comes")
		var/obj/effect/shuttle_landmark/mark = ship_landmark_on(R, P, S)
		if(!S.attempt_move(mark))
			TEST_FAIL("move [i]: [S] refused to move to [mark] on page [page_x] at [mark.x],[mark.y],[mark.z] (is_valid [mark.is_valid(S)], connected levels [json_encode(GetConnectedZlevels(mark.z))])")
			return
		crossed += 3
		var/cold = ship_cold_cells(R, S)
		TEST_ASSERT(!length(cold), "move [i]: the ship stands only on resident cells ([cold])")
		TEST_ASSERT_EQUAL(get_turf(crew)?.z, mark.z, "move [i]: the crew came with the ship")
		if(left && left != home)
			qdel(left) // the ship left it: a landmark is saved with its page (page_content()), and the test has no further use for it
		left = mark
		idle_sweep(R)
		cold = ship_cold_cells(R, S)
		TEST_ASSERT(!length(cold), "move [i]: nothing under the ship was evicted by the sweep ([cold])")
		TEST_ASSERT_EQUAL(R.page_at(page_x, 1)?.state, EXTERIOR_PAGE_RESIDENT, "move [i]: the ship's page stays")
		TEST_ASSERT_NULL(R.page_at(page_x + 3, 1), "move [i]: the page it left goes")
		max_resident = max(max_resident, length(R.pages))
		TEST_ASSERT(length(R.pages) <= R.resident_budget, "move [i]: within the budget ([length(R.pages)])")
		move_ms += TICK_USAGE_TO_MS(started)
	TEST_ASSERT_EQUAL(GLOB.exterior_budget_refusals - refusals, 0, "no page was refused for the budget")
	var/list/sorted /*: list(num) */ = sortList(move_ms, GLOBAL_PROC_REF(cmp_numeric_asc))
	log_world("EXTERIOR SHIPS: [S] crossed [crossed] page(s) in 20 moves of 3; at most [max_resident] page(s) resident; budget refusals [GLOB.exterior_budget_refusals - refusals]; ms a move p50 [round(sorted[10], 0.01)] max [round(sorted[20], 0.01)]")
	exterior_ship_home(S, home)
	if(left && left != home)
		qdel(left)
	idle_sweep(R)

/// Two crewed ships far apart (page -2 and a page past 2^24) stay resident through idle sweeps, and so do their pages, while each keeps its
/// whole footprint on resident cells.
/datum/unit_test/exterior/distant_ships_stay_resident/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/distant_ships_stay_resident/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	R.resident_budget = 8
	var/datum/shuttle/A = ship_that_fits(R.page_size)
	var/datum/shuttle/B = ship_that_fits(R.page_size, A)
	TEST_ASSERT(A && B, "two ships of the test map fit a page ([A], [B])")
	var/list/places /*: list(num|list(num)) */ = list(-2, wide_add(wide_pow2(25), 7))
	var/list/ships /*: list(/datum/shuttle) */ = list(A, B)
	var/list/marks /*: list(/obj/effect/shuttle_landmark) */ = list()
	var/list/homes /*: list(/obj/effect/shuttle_landmark) */ = list()
	for(var/n in 1 to 2)
		var/datum/shuttle/S = ships[n]
		homes += S.current_location()
		defer_cleanup(null, GLOBAL_PROC_REF(exterior_ship_home), S, S.current_location())
		var/datum/exterior_page/P = R.request_page(places[n], 1, "ship flight plan")
		settle_streaming(R)
		TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page [wide_text(places[n])] is resident")
		var/obj/effect/shuttle_landmark/mark = ship_landmark_on(R, P, S)
		marks += mark
		var/turf/deck_cell = null
		for(var/turf/T as anything in ship_turfs(S))
			if(!T.density)
				deck_cell = T
				break
		var/mob/living/carbon/human/crew = allocate(/mob/living/carbon/human, deck_cell)
		registry_join(REGISTRY_PLAYERS, crew)
		defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, crew)
		TEST_ASSERT(S.attempt_move(mark), "[S] moves to page [wide_text(places[n])] ([mark.x],[mark.y],[mark.z])")
	for(var/sweep in 1 to 5)
		idle_sweep(R)
		for(var/n in 1 to 2)
			var/datum/shuttle/S = ships[n]
			var/cold = ship_cold_cells(R, S)
			TEST_ASSERT(!length(cold), "sweep [sweep]: [S] on page [wide_text(places[n])] stays on resident cells ([cold])")
			TEST_ASSERT_EQUAL(R.page_at(places[n], 1)?.state, EXTERIOR_PAGE_RESIDENT, "sweep [sweep]: its page stays")
	log_world("EXTERIOR SHIPS: [A] at page -2 and [B] at page [wide_text(places[2])] stayed resident through 5 idle sweeps; [length(R.pages)] page(s) resident")
	for(var/n in 1 to 2)
		var/datum/shuttle/S = ships[n]
		exterior_ship_home(S, homes[n])
	for(var/obj/effect/shuttle_landmark/mark as anything in marks)
		qdel(mark)

/// A ship with nobody aboard on a page: the plan's residency rule is that a ship anchors its pages. The ship's own reason
/// (EXTERIOR_REASON_SHIP: a turf of a shuttle's area in the slot, page_reasons() in mapping_exterior.dm) pins the page, before and after its
/// incidental timers have run, through idle sweeps and an explicit eviction attempt.
/datum/unit_test/exterior/uncrewed_ship_keeps_its_page/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/uncrewed_ship_keeps_its_page/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/shuttle/S = ship_that_fits(R.page_size)
	TEST_ASSERT_NOTNULL(S, "a ship fits a page")
	var/obj/effect/shuttle_landmark/home = S.current_location()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_ship_home), S, home)
	var/datum/exterior_page/P = R.request_page(-2, 1, "ship flight plan")
	settle_streaming(R)
	var/obj/effect/shuttle_landmark/mark = ship_landmark_on(R, P, S)
	TEST_ASSERT(S.attempt_move(mark), "[S] moves onto page -2")
	var/alist/reasons = R.page_reasons(P)
	var/list/shown /*: list(text) */ = list()
	for(var/reason in reasons)
		shown += "[reason]=[reasons[reason]]"
	log_world("EXTERIOR SHIPS: an uncrewed [S] on page -2: reasons [jointext(shown, ", ")]; pin [R.reasons_pin(reasons)]")
	TEST_ASSERT_NOTNULL(reasons[EXTERIOR_REASON_SHIP], "the ship is its page's reason")
	TEST_ASSERT(R.reasons_pin(reasons), "and the reason pins it")
	// What its timers are (incidental: the ship's own reason pins the page whatever they are).
	var/list/timed /*: list(text) */ = list()
	for(var/turf/T as anything in ship_turfs(S))
		var/list/rows = T.sched_rec?.timers
		for(var/i in 1 to length(rows) step SCHED_TIMER_STRIDE)
			timed += "[T.type] at [T.x],[T.y]: [rows[i + 2]] due [rows[i + 1]]"
	log_world("EXTERIOR SHIPS: timers on the ship's turfs: [length(timed) ? jointext(timed, "; ") : "none"]")
	test_time(R.callback_horizon + 1 MINUTES)
	reasons = R.page_reasons(P)
	shown = list()
	for(var/reason in reasons)
		shown += "[reason]=[reasons[reason]]"
	log_world("EXTERIOR SHIPS: [R.callback_horizon + 1 MINUTES] ds later: reasons [jointext(shown, ", ")]; pin [R.reasons_pin(reasons)]")
	TEST_ASSERT_NOTNULL(reasons[EXTERIOR_REASON_SHIP], "the ship still pins its page once its timers have run")
	TEST_ASSERT(!R.evict_page(P, "test: an eviction under the ship"), "an eviction under the ship is refused")
	idle_sweep(R)
	var/cold = ship_cold_cells(R, S)
	log_world("EXTERIOR SHIPS: after an idle sweep the page is [R.page_at(-2, 1)?.state || "gone"]; cold ship cells: [length(cold) ? cold : "none"]")
	TEST_ASSERT_EQUAL(R.page_at(-2, 1)?.state, EXTERIOR_PAGE_RESIDENT, "the uncrewed ship's page stays resident")
	TEST_ASSERT(!length(cold), "nothing under the ship is evicted ([cold])")
	if(!R.page_at(-2, 1))
		R.request_page(-2, 1, "test: the ship's page back before it goes home")
		settle_streaming(R)
	exterior_ship_home(S, home)
	qdel(mark)

/// A ship's flight plan on the route (mapping_exterior.dm, Ships), with loads as jobs. A landmark leaves with its page (set aside, not left on
/// the slot) and the ship asked to move there is refused with the plan's reason while its page is not resident; the plan asks for the page,
/// which comes back with the landmark on its cell; the plan pins the page through an idle sweep; then the ship moves and the plan ends. A
/// landmark whose footprint would cross the seam to the next page is refused cell by cell, counted, and the ship stays where it was.
/datum/unit_test/exterior/ship_flight_plan_waits_and_refuses_seams/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/ship_flight_plan_waits_and_refuses_seams/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	async_route(R)
	var/datum/shuttle/S = ship_that_fits(R.page_size)
	TEST_ASSERT_NOTNULL(S, "a ship fits a page")
	var/obj/effect/shuttle_landmark/home = S.current_location()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_ship_home), S, home)
	// The landmark leaves with its page.
	R.request_page(-4, 1, "test")
	settle_streaming(R)
	var/datum/exterior_page/P = R.page_at(-4, 1)
	TEST_ASSERT_EQUAL(P?.state, EXTERIOR_PAGE_RESIDENT, "page -4 is resident")
	var/obj/effect/shuttle_landmark/mark = ship_landmark_on(R, P, S)
	var/list/mark_cell /*: list(num) */ = R.canonical_of(get_turf(mark))
	TEST_ASSERT(R.evict_page(P, "test"), "page -4 leaves")
	settle_streaming(R)
	TEST_ASSERT_NULL(R.page_at(-4, 1), "and is gone")
	TEST_ASSERT(!QDELETED(mark) && isnull(mark.loc), "the landmark was set aside with its page, not left on the slot")
	// The move waits for the plan's pages.
	var/waits = GLOB.exterior_ship_waits
	TEST_ASSERT(!S.attempt_move(mark), "the ship is refused while its destination's page is not resident")
	TEST_ASSERT_EQUAL(GLOB.exterior_ship_waits - waits, 1, "the wait is counted")
	TEST_ASSERT_EQUAL(S.current_location(), home, "the ship has not moved")
	var/datum/exterior_flight_plan/F = R.flight_plan_of(S.name)
	TEST_ASSERT_NOTNULL(F, "the ship has a flight plan")
	log_world("EXTERIOR SHIPS: [S]'s flight plan to [F?.destination_text]: [json_encode(F?.pages)]")
	settle_streaming(R)
	TEST_ASSERT_EQUAL(R.page_at(-4, 1)?.state, EXTERIOR_PAGE_RESIDENT, "the plan brought the page back")
	TEST_ASSERT_EQUAL(json_encode(R.canonical_of(get_turf(mark))), json_encode(mark_cell), "with the landmark on its cell")
	idle_sweep(R)
	TEST_ASSERT_EQUAL(R.page_at(-4, 1)?.state, EXTERIOR_PAGE_RESIDENT, "the plan pins its page through an idle sweep")
	TEST_ASSERT_NOTNULL(R.page_reasons(R.page_at(-4, 1))[EXTERIOR_REASON_LEASE], "as an explicit lease")
	TEST_ASSERT(S.attempt_move(mark), "then the ship moves")
	var/cold = ship_cold_cells(R, S)
	TEST_ASSERT(!length(cold), "onto resident cells only ([cold])")
	TEST_ASSERT_NULL(R.flight_plan_of(S.name), "and its plan ends on arrival")
	exterior_ship_home(S, home)
	qdel(mark)
	// A footprint across a seam is refused cell by cell.
	R.request_page(-6, 1, "test")
	R.request_page(-5, 1, "test")
	settle_streaming(R)
	var/datum/exterior_page/W = R.page_at(-6, 1)
	TEST_ASSERT(W?.state == EXTERIOR_PAGE_RESIDENT && R.page_at(-5, 1)?.state == EXTERIOR_PAGE_RESIDENT, "pages -6 and -5 are resident")
	var/list/box /*: list(num) */ = ship_box(S)
	// Its westmost hull cell two from page -6's east edge: the rest of the hull is on page -5 (the landmark on whichever page that puts it).
	var/cx = R.origin - 6 * R.page_size + R.page_size - 2 - box[1]
	var/cy = R.origin + R.page_size + round((R.page_size - (box[4] - box[2] + 1)) / 2) - box[2]
	var/turf/edge_turf = R.owner_turf(cx, cy)
	TEST_ASSERT_NOTNULL(edge_turf, "the edge landmark's cell is resident")
	var/obj/effect/shuttle_landmark/edge = allocate(/obj/effect/shuttle_landmark/automatic, edge_turf)
	var/seams = GLOB.exterior_ship_seam_refusals
	TEST_ASSERT(!edge.is_valid(S), "a footprint across the seam to page -5 is refused")
	TEST_ASSERT_EQUAL(GLOB.exterior_ship_seam_refusals - seams, 1, "the seam refusal is counted")
	TEST_ASSERT(!S.attempt_move(edge), "and the ship does not move there")
	TEST_ASSERT_EQUAL(S.current_location(), home, "it stays home")
	exterior_ship_plan_end(S, "test: done")
	qdel(edge)
