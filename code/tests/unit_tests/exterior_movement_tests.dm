// Continuous exterior space, step 3 of doc/rewrite/proposals/continuous_space.md (code/world/systems/mapping_exterior.dm): every movement kind
// through the one seam resolution (throws, fast projectiles, a seat and its occupant, a pulled chain, ghosts), boundaries at a seam (a wall, a
// window, a handhold, a seam that is not a place), the seam-translation comparison (one scene run wholly inside a page and straddling a seam,
// from each cardinal heading), clicks against a recycled page, the view across a seam, decks 2 and 3, and scheduled callbacks as a residency
// reason. A route on an empty pooled level as its deck, pages of 23 cells (begin_route() in exterior_route_tests.dm). Nothing here generates an
// expedition station.

/// Leases every page that holds a cell of the canonical box x1..x2, y1..y2 of deck `deck` and is not the deck's own (scene setup).
/datum/unit_test/exterior/proc/lease_box(datum/exterior_route/R, x1 as num, y1 as num, x2 as num, y2 as num, deck = 1 as num) as null
	for(var/cx in min(x1, x2) to max(x1, x2))
		for(var/cy in min(y1, y2) to max(y1, y2))
			if(R.anchor_owns(cx, cy) || R.owner_turf(cx, cy, deck))
				continue
			TEST_ASSERT_NOTNULL(R.request_page(R.page_coord(cx), R.page_coord(cy), "test scene", deck), "page of canonical [cx],[cy] deck [deck] is leased")

/// Drives a throw one server tick at a time until it lands (world.time is frozen in a test; its pace is read from start_time).
/datum/unit_test/exterior/proc/drive_throw(datum/thrownthing/TT, ticks = 60 as num) as null
	while(!QDELETED(TT) && ticks-- > 0)
		TT.start_time -= world.tick_lag
		TT.throw_step()

/// A plain piercing shot that cannot miss, at T.
/datum/unit_test/exterior/proc/make_shot(turf/T) as /obj/item/projectile
	var/obj/item/projectile/P = allocate(/obj/item/projectile, T)
	P.set_injury_kind(INJURY_PIERCE)
	P.set_injury_kinds(null)
	P.damage = 20
	P.nodamage = FALSE
	P.emp_on_hit = FALSE
	P.can_miss = FALSE
	return P

/// How many times exterior_test_callback() ran.
GLOBAL_VAR_INIT(exterior_test_callbacks, 0) //: num

/// What a timer on a page turf runs (the callback residency test): counts.
/proc/exterior_test_callback() as null
	GLOB.exterior_test_callbacks++

/// A throw aimed across the deck's edge at a cell of a page is accepted, flies one cell a tick across the seam (counted as a throw crossing,
/// nothing caught on a seam) and is stopped by a wall on the page exactly as a wall mid-page stops it: the item lands one cell short of it.
/datum/unit_test/exterior/throw_crosses_seam_and_stops_at_wall/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -8, 60, 6, 60)
	var/turf/wall = R.owner_turf(-6, 60)
	wall.ChangeTurf(/turf/simulated/wall)
	var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, R.owner_turf(5, 60))
	var/before = R.crossings_by_kind?[EXTERIOR_KIND_THROW] || 0
	var/catches = GLOB.exterior_seam_catches
	TEST_ASSERT(item.throw_at(R.owner_turf(-10, 60), 20, 1), "a throw at a cell on another level of one route deck is accepted")
	var/datum/thrownthing/TT = item.throwing
	TEST_ASSERT_NOTNULL(TT, "the item is in flight")
	drive_throw(TT)
	TEST_ASSERT(QDELETED(TT), "the throw landed")
	TEST_ASSERT_NULL(item.throwing, "and the item is no longer thrown")
	var/list/at /*: list(num) */ = R.canonical_of(get_turf(item))
	TEST_ASSERT_EQUAL(at[1], -5, "it stopped one cell short of the wall at canonical -6 (at [at[1]])")
	TEST_ASSERT_EQUAL(at[2], 60, "on its row")
	TEST_ASSERT(item.z != anchor, "it left the deck for the page")
	TEST_ASSERT_EQUAL((R.crossings_by_kind?[EXTERIOR_KIND_THROW] || 0) - before, 1, "one throw crossing")
	TEST_ASSERT_EQUAL(GLOB.exterior_seam_catches, catches, "nothing was put on a seam")

/// A fast projectile (ten cells in one step of its lane) fired from the deck at a target on a page crosses the seam with its trajectory
/// translated into the page's frame (angle kept) and hits the target; a step into a page that cannot be leased holds the shot, never passes it.
/datum/unit_test/exterior/fast_projectile_crosses_seam/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/fast_projectile_crosses_seam/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	// First, with no backing level yet and none allowed: a shot toward a page the allocator cannot back holds where it is.
	R.backing_budget = 0
	var/obj/item/projectile/held = make_shot(R.owner_turf(4, 80))
	held.preparePixelProjectile(locate(3, 80, anchor), R.owner_turf(4, 80))
	held.fire()
	for(var/i in 1 to 6)
		if(QDELETED(held))
			break
		held.pixel_move(1, FALSE)
	TEST_ASSERT(!QDELETED(held), "the shot is not spent at a missing page")
	var/list/at /*: list(num) */ = R.canonical_of(get_turf(held))
	TEST_ASSERT_EQUAL(at?[1], 2, "it holds at the deck's last cell, never on a seam or past the missing page")
	TEST_ASSERT_EQUAL(held.z, anchor, "on the deck")
	qdel(held)
	R.backing_budget = 2
	lease_box(R, -12, 40, 8, 40)
	var/mob/living/simple_mob/fixture_damage_probe/probe = allocate(/mob/living/simple_mob/fixture_damage_probe, R.owner_turf(-8, 40))
	var/turf/start = R.owner_turf(6, 40)
	var/obj/item/projectile/P = make_shot(start)
	P.speed = 0.1
	var/before = R.crossings_by_kind?[EXTERIOR_KIND_PROJECTILE] || 0
	P.preparePixelProjectile(probe, start)
	TEST_ASSERT_EQUAL(round(P.Angle), 270, "aimed west through the mapping (raw coordinates on two levels would not say west)")
	P.fire()
	var/steps = 0
	while(!QDELETED(P) && steps++ < 5)
		P.last_projectile_move = world.time - 1 // one decisecond at 0.1 ds a cell: ten cells (the lane's cap) in one step
		P.projectile_step()
	TEST_ASSERT(QDELETED(P), "the shot ended")
	TEST_ASSERT(steps <= 2, "within two lane steps: more than one cell a step, across the seam ([steps])")
	TEST_ASSERT_EQUAL(probe.received, 1, "it hit the target on the page")
	TEST_ASSERT_EQUAL((R.crossings_by_kind?[EXTERIOR_KIND_PROJECTILE] || 0) - before, 1, "one projectile crossing")

/// An office chair with a body buckled to it rolls west across the deck's edge with it: the seat crosses (a seat crossing), its occupant follows onto
/// the same cell (a seated crossing), the buckle holds through the link refresh; a wall past the seam stops both and leaves the buckle intact.
/datum/unit_test/exterior/seat_and_occupant_cross/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/seat_and_occupant_cross/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -6, 70, 4, 70)
	var/turf/start = R.owner_turf(4, 70)
	var/obj/structure/bed/chair/office/chair = allocate(/obj/structure/bed/chair/office, start)
	var/mob/living/carbon/human/rider = allocate(/mob/living/carbon/human, start)
	TEST_ASSERT(chair.buckle_mob(rider, authority = GLOB.authority_forced), "the rider is buckled")
	var/seats = R.crossings_by_kind?[EXTERIOR_KIND_SEAT] || 0
	var/seated = R.crossings_by_kind?[EXTERIOR_KIND_SEATED] || 0
	for(var/i in 1 to 5)
		TEST_ASSERT(step(chair, WEST), "roll [i] west")
		var/list/at /*: list(num) */ = R.canonical_of(get_turf(chair))
		TEST_ASSERT_EQUAL(at[1], 4 - i, "roll [i]: the chair is one cell further west")
		TEST_ASSERT_EQUAL(get_turf(rider), get_turf(chair), "roll [i]: the rider is on the chair's cell")
		TEST_ASSERT_EQUAL(rider.buckled_to(), chair, "roll [i]: still buckled")
	TEST_ASSERT(chair.z != anchor, "both left the deck")
	TEST_ASSERT_EQUAL((R.crossings_by_kind?[EXTERIOR_KIND_SEAT] || 0) - seats, 1, "the seat crossed once")
	TEST_ASSERT_EQUAL((R.crossings_by_kind?[EXTERIOR_KIND_SEATED] || 0) - seated, 1, "its occupant crossed once")
	test_time(1 SECONDS)
	TEST_ASSERT_EQUAL(rider.buckled_to(), chair, "the buckle holds through the link refresh (in range on the canonical grid)")
	// Back east to the page's last cell, with a wall on the deck's first cell: the seat cannot cross, and nothing is torn apart. (The roll
	// set the chair drifting west through the second that passed: count from where it is.)
	var/back = 1 - R.canonical_of(get_turf(chair))[1]
	for(var/i in 1 to back)
		TEST_ASSERT(step(chair, EAST), "roll back east [i] of [back]")
	var/turf/wall = R.owner_turf(2, 70)
	wall.ChangeTurf(/turf/simulated/wall)
	var/turf/before = get_turf(chair)
	TEST_ASSERT_EQUAL(R.canonical_of(before)[1], 1, "the seat is on the page's last cell beside the deck")
	TEST_ASSERT(!step(chair, EAST), "the roll into the wall fails")
	TEST_ASSERT_EQUAL(get_turf(chair), before, "a wall across the seam stops the seat")
	TEST_ASSERT_EQUAL(get_turf(rider), before, "and its occupant with it")
	TEST_ASSERT_EQUAL(rider.buckled_to(), chair, "still buckled after the failed transfer")

/// A body pulling a body pulling a crate crosses the deck's edge as a chain, each one cell behind the one before; the pulls hold through the
/// link refresh. A crossing into a page that cannot be leased refuses the leader and moves nobody; when the page can be had the kept step
/// resumes and the whole chain follows.
/datum/unit_test/exterior/pulled_chain_crosses/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/pulled_chain_crosses/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/mob/living/carbon/human/leader = allocate(/mob/living/carbon/human, R.owner_turf(4, 80))
	var/mob/living/carbon/human/middle = allocate(/mob/living/carbon/human, R.owner_turf(5, 80))
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, R.owner_turf(6, 80))
	leader.start_pulling(middle)
	middle.start_pulling(crate)
	TEST_ASSERT_EQUAL(leader.pulling_target(), middle, "the leader pulls the middle")
	TEST_ASSERT_EQUAL(middle.pulling_target(), crate, "the middle pulls the crate")
	R.backing_budget = 0
	TEST_ASSERT(step(leader, WEST), "a step inside the deck")
	TEST_ASSERT(step(leader, WEST), "to the deck's last cell")
	TEST_ASSERT(!step(leader, WEST), "the crossing is refused: no backing slot")
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(leader))[1], 2, "the leader did not move")
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(middle))[1], 3, "nor the middle")
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(crate))[1], 4, "nor the crate")
	TEST_ASSERT_EQUAL(leader.pulling_target(), middle, "the failed transfer kept the first pull")
	TEST_ASSERT_EQUAL(middle.pulling_target(), crate, "and the second")
	R.backing_budget = 2
	R.residency_sweep()
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(leader))[1], 1, "the kept step resumed onto the page")
	for(var/i in 1 to 3)
		TEST_ASSERT(step(leader, WEST), "chain step [i]")
	var/lx = R.canonical_of(get_turf(leader))[1]
	TEST_ASSERT_EQUAL(lx, -2, "the leader is four cells past the edge")
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(middle))[1], lx + 1, "the middle one cell behind")
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(crate))[1], lx + 2, "the crate one cell behind it")
	TEST_ASSERT(leader.z != anchor && middle.z != anchor && crate.z != anchor, "all three on the page")
	test_time(1 SECONDS)
	TEST_ASSERT_EQUAL(leader.pulling_target(), middle, "the first pull holds through the link refresh")
	TEST_ASSERT_EQUAL(middle.pulling_target(), crate, "and the second")

/// A ghost crosses a seam onto a resident page as a step does, but leases nothing: past a page that is not resident it stops (no lease, no kept
/// step), and the ghost's own next-cell query reads unresolved.
/datum/unit_test/exterior/ghost_crosses_resident_pages_only/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/mob/observer/dead/ghost = allocate(/mob/observer/dead, R.owner_turf(2, 50))
	ghost.forceMove(R.owner_turf(2, 50)) // a ghost with no body starts at the observer spawn
	var/leases = SSmapping.backing_lease_count(R.purpose)
	TEST_ASSERT_EQUAL(exterior_next_cell(ghost, WEST, ghost, FALSE), EXTERIOR_STEP_REFUSED, "past the edge is unresolved for a ghost")
	step(ghost, WEST)
	TEST_ASSERT_EQUAL(get_turf(ghost), R.owner_turf(2, 50), "the ghost stopped at the deck's edge")
	TEST_ASSERT_EQUAL(SSmapping.backing_lease_count(R.purpose), leases, "a ghost leased nothing")
	TEST_ASSERT_EQUAL(length(R.pending), 0, "and keeps no step")
	TEST_ASSERT_NOTNULL(R.request_page(R.page_coord(1), R.page_coord(50), "test"), "the page is leased for someone else")
	var/ghosts = R.crossings_by_kind?[EXTERIOR_KIND_GHOST] || 0
	step(ghost, WEST)
	TEST_ASSERT_EQUAL(R.canonical_of(get_turf(ghost))[1], 1, "now the ghost crosses onto the page")
	TEST_ASSERT_EQUAL((R.crossings_by_kind?[EXTERIOR_KIND_GHOST] || 0) - ghosts, 1, "as a ghost crossing")
	TEST_ASSERT_EQUAL(exterior_get_step(ghost, EAST), R.owner_turf(2, 50), "and its next cell east is the deck's, through the seam")

/// Reach across a seam is decided on the canonical cells with the same border rules as mid-page: a hand reaches the neighbour (cardinal and
/// diagonal), a window on the seam side blocks it exactly as the same window mid-page does, and a seam turf is not a place anyone reaches.
/// A body beside a seam holds on to a wall across it (a handhold), as it does beside a wall mid-page.
/datum/unit_test/exterior/reach_and_handhold_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	lease_box(R, -30, 30, 1, 34)
	var/turf/deck_cell = R.owner_turf(2, 30)
	var/turf/page_cell = R.owner_turf(1, 30)
	TEST_ASSERT(deck_cell.Adjacent(page_cell) && page_cell.Adjacent(deck_cell), "neighbours across the seam reach each other")
	TEST_ASSERT(deck_cell.Adjacent(R.owner_turf(1, 31)), "diagonally too")
	TEST_ASSERT(!deck_cell.Adjacent(R.owner_turf(0, 30)), "two cells apart is out of reach")
	var/turf/seam = locate(1, 30, anchor)
	TEST_ASSERT(istype(seam, /turf/space), "the deck's perimeter seam is vacuum (a breach at the seam leads to vacuum)")
	TEST_ASSERT(!deck_cell.Adjacent(seam), "a seam is not a place: nothing reaches it")
	var/obj/structure/window/basic/pane = allocate(/obj/structure/window/basic, page_cell)
	pane.set_dir(EAST)
	TEST_ASSERT(!deck_cell.Adjacent(page_cell), "a window on the seam side blocks the hand")
	var/turf/mid_a = R.owner_turf(-10, 32)
	var/turf/mid_b = R.owner_turf(-11, 32)
	var/obj/structure/window/basic/mid_pane = allocate(/obj/structure/window/basic, mid_b)
	mid_pane.set_dir(EAST)
	TEST_ASSERT_EQUAL(mid_a.Adjacent(mid_b), deck_cell.Adjacent(page_cell), "the same window mid-page answers the same")
	// Handholds: a wall across the seam, and a wall mid-page.
	var/turf/deck_wall = R.owner_turf(2, 34)
	deck_wall.ChangeTurf(/turf/simulated/wall)
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, R.owner_turf(1, 34))
	TEST_ASSERT(body.Check_Dense_Object(), "a wall across the seam is a handhold")
	var/turf/mid_wall = R.owner_turf(-20, 34)
	mid_wall.ChangeTurf(/turf/simulated/wall)
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, R.owner_turf(-21, 34))
	TEST_ASSERT_EQUAL(other.Check_Dense_Object(), body.Check_Dense_Object(), "as a wall beside the body mid-page is")
	var/mob/living/carbon/human/adrift = allocate(/mob/living/carbon/human, R.owner_turf(-15, 30))
	TEST_ASSERT(!adrift.Check_Dense_Object(), "open vacuum gives no handhold")

/// A click on a cell of a page is checked against the page it names: refused while the page is freshly leased (the client may still show the
/// slot's previous occupant), let through once it has settled; after the page is released and its slot leased to another page, the same
/// storage turf (a stale reference) is refused again, through the input gate too.
/datum/unit_test/exterior/click_refused_on_recycled_page/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	TEST_ASSERT_NOTNULL(P, "page -1,1 is leased")
	var/turf/T = R.owner_turf(-5, 30)
	var/mob/living/carbon/human/clicker = allocate(/mob/living/carbon/human, R.owner_turf(-4, 30))
	TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, T, world.time), "a click arriving as the page is leased is refused")
	P.leased_at = world.time - EXTERIOR_CLICK_SETTLE - 1
	TEST_ASSERT_NULL(exterior_click_refusal(clicker, T, world.time), "a click on a settled page goes through")
	var/datum/input_event/click/E = new /datum/input_event/click(clicker, T, null, null, null)
	E.arrived_time = world.time
	E.arrived_clock = op_now()
	TEST_ASSERT_NULL(E.gate(), "the input gate lets it through")
	TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, locate(P.lease.x, P.lease.y + 3, P.lease.z), world.time), "a seam is not a place")
	var/obj/item/pen/held = allocate(/obj/item/pen)
	clicker.put_in_active_hand(held)
	P.leased_at = world.time
	TEST_ASSERT_NULL(exterior_click_refusal(clicker, held, world.time), "what the clicker carries is no map reference")
	// Release the page and lease its slot to another page.
	clicker.forceMove(R.owner_turf(3, 30))
	var/slot = P.lease.slot
	var/incarnation = P.lease.incarnation
	TEST_ASSERT(R.release_page(P, TRUE, "test"), "the page is released")
	TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, T, world.time), "a stale click on the released slot is refused")
	var/datum/exterior_page/Q = R.request_page(-3, 3, "test")
	TEST_ASSERT_NOTNULL(Q, "another page is leased")
	TEST_ASSERT_EQUAL(Q.lease.slot, slot, "into the recycled slot")
	TEST_ASSERT(Q.lease.incarnation != incarnation, "with a new incarnation")
	var/list/now /*: list(num) */ = R.canonical_of(T)
	TEST_ASSERT(now[1] != -5 || now[2] != 30, "the same storage turf is another place now ([now[1]],[now[2]])")
	TEST_ASSERT_NOTNULL(exterior_click_refusal(clicker, T, world.time), "the stale reference is refused on the new occupant")
	var/datum/input_event/click/stale = new /datum/input_event/click(clicker, T, null, null, null)
	stale.arrived_time = world.time
	stale.arrived_clock = op_now()
	TEST_ASSERT_EQUAL(stale.gate(), /datum/msg/input/stale_target, "the input gate drops it")

/// What a client on a page must be shown past a seam: exterior_view_cells() lists the window's cells whose live turf is not the backing
/// neighbour (the deck's turfs, the station side, across the deck's edge; nothing where a page is not resident), and the page frames are
/// published for the map feed.
/datum/unit_test/exterior/view_cells_name_the_real_neighbours/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-1, 1, "test")
	var/turf/eye = R.owner_turf(0, 30)
	var/list/rows /*: list(list(num|/turf|null)) */ = exterior_view_cells(eye, 3, 3)
	TEST_ASSERT(length(rows), "the window crosses the deck's edge")
	var/alist/by_cell = alist()
	for(var/list/row as anything in rows)
		by_cell["[row[1]],[row[2]]"] = row[3]
	TEST_ASSERT_EQUAL(by_cell["2,0"], R.owner_turf(2, 30), "two cells east is the deck's own turf")
	TEST_ASSERT_EQUAL(by_cell["3,0"], locate(3, 30, anchor), "and three")
	TEST_ASSERT(!("0,0" in by_cell), "the eye's own cell is the backing turf")
	TEST_ASSERT(!("-1,0" in by_cell), "and so is its page neighbour")
	var/turf/far_eye = R.owner_turf(-20, 30)
	var/list/edge_rows /*: list(list(num|/turf|null)) */ = exterior_view_cells(far_eye, 3, 0)
	var/listed = FALSE
	for(var/list/row as anything in edge_rows)
		if(row[1] == -2 && row[2] == 0)
			listed = TRUE
			TEST_ASSERT_NULL(row[3], "past the page's west edge a cell of an unleased page is unknown (drawn as nothing, never vacuum)")
	TEST_ASSERT(listed, "and it is listed, so the backing ring there is not shown")
	var/list/frames /*: list(num) */ = GLOB.exterior_page_frames
	TEST_ASSERT_EQUAL(length(frames), EXTERIOR_FRAME_STRIDE * length(R.pages), "one frame per resident page")
	var/at = 0
	for(var/i in 1 to length(frames) step EXTERIOR_FRAME_STRIDE)
		if(frames[i] == P.lease.z && frames[i + 1] == P.lease.x && frames[i + 2] == P.lease.y)
			at = i
	TEST_ASSERT(at, "the page's frame is published")
	TEST_ASSERT_EQUAL(frames[at + 4], -21, "its first cell's canonical x")
	TEST_ASSERT_EQUAL(frames[at + 5], 25, "and y")
	TEST_ASSERT_EQUAL(frames[at + 6], 1, "its deck")
	TEST_ASSERT_EQUAL(frames[at + 7], P.lease.incarnation, "its incarnation")
	TEST_ASSERT_EQUAL(frames[at + 8], anchor, "and the level of the deck it extends (the runtime projects a deck's cells from it)")

/// Decks 2 and 3 use the same mechanism: a route over two decks extends each past its own edge onto its own pages. A step off deck 2 lands on a
/// deck-2 page (not deck 1's page of the same cells), the displacement counts the deck, vertical exterior movement is sealed, and a deck-1 cell
/// below is no seam neighbour.
/datum/unit_test/exterior/upper_decks_on_the_route/Run()
	var/datum/exterior_route/R = begin_route(deck_count = 2)
	TEST_ASSERT_NOTNULL(R, "a two-deck route starts")
	TEST_ASSERT_EQUAL(length(R.decks), 2, "it has two decks")
	var/upper = R.decks[2]
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(3, 40, upper))
	TEST_ASSERT(step(body, WEST), "a step on deck 2")
	TEST_ASSERT(step(body, WEST), "off deck 2's edge")
	var/list/at /*: list(num) */ = R.canonical_of(get_turf(body))
	TEST_ASSERT_EQUAL(at[1], 1, "one cell past the edge")
	TEST_ASSERT_EQUAL(at[3], 2, "on deck 2")
	TEST_ASSERT(body.z != upper && body.z != anchor, "on a page")
	TEST_ASSERT_NOTNULL(R.page_at(R.page_coord(1), R.page_coord(40), 2), "deck 2's page is leased")
	TEST_ASSERT_NULL(R.page_at(R.page_coord(1), R.page_coord(40), 1), "deck 1's page of the same cells is not")
	var/list/d /*: list(num) */ = SSmapping.displacement(locate(10, 40, anchor), body)
	TEST_ASSERT_NOTNULL(d, "deck 1 and deck 2's page are one frame")
	TEST_ASSERT_EQUAL(d[3], 1, "one deck up")
	TEST_ASSERT_EQUAL(SSmapping.edge_kind(get_turf(body), UP), SPATIAL_EDGE_SEALED, "up from a page is sealed (vertical exterior movement is not modelled)")
	var/datum/exterior_page/lower = R.request_page(R.page_coord(1), R.page_coord(40), "test", 1)
	TEST_ASSERT_NOTNULL(lower, "deck 1's page of the same cells")
	TEST_ASSERT(lower != R.page_at(R.page_coord(1), R.page_coord(40), 2), "is another page")
	TEST_ASSERT(!exterior_seam(body, R.owner_turf(1, 40, 1)), "the cell below is no seam neighbour")
	TEST_ASSERT(step(body, EAST), "back east")
	TEST_ASSERT_EQUAL(get_turf(body), locate(2, 40, upper), "onto deck 2, not deck 1")

/// A scheduled callback is a residency reason: a timer pending on a movable on a page is named among the page's reasons until it has run,
/// then it is not. (A turf's own timer counts the same way: turf_timer_keeps_page.)
/datum/unit_test/exterior/scheduled_callback_keeps_page/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/scheduled_callback_keeps_page/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-2, 2, "test")
	var/turf/T = R.owner_turf(-30, 55)
	TEST_ASSERT_EQUAL(length(R.page_reasons(P)), 0, "an empty page has no reason")
	var/obj/item/pen/marker = allocate(/obj/item/pen, T)
	TEST_ASSERT_NULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "an item with no timer is property, not a callback")
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	var/ran = GLOB.exterior_test_callbacks
	after(marker, 20 SECONDS, GLOBAL_PROC_REF(exterior_test_callback))
	TEST_ASSERT_NOTNULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "a pending timer on the page is a reason")
	test_time(21 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks - ran, 1, "the callback ran")
	TEST_ASSERT_NOTNULL(R.page_at(-2, 2), "the page was kept while it was pending")
	TEST_ASSERT_NULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "once it ran it is no reason")
	qdel(marker)
	R.residency_sweep()
	P.idle_since = world.time - R.idle_grace - 1
	R.residency_sweep()
	TEST_ASSERT_NULL(R.page_at(-2, 2), "then the empty page is released")

/// A timer owned by a page's turf is a residency reason like a movable's (pending_callbacks()): the scheduler reaches the turf through its text
/// handle (level and backing slot generation included), so the timer runs, and the page is kept until it has. A record from before the slot's
/// release (the previous page's) is no reason: its timer never runs.
/datum/unit_test/exterior/turf_timer_keeps_page/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/turf_timer_keeps_page/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/datum/exterior_page/P = R.request_page(-2, 2, "test")
	var/turf/T = R.owner_turf(-30, 55)
	TEST_ASSERT_NOTNULL(T, "the page has the turf")
	TEST_ASSERT_NULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "an empty page has no callback reason")
	set_global(nameof(GLOB.exterior_test_callbacks), 0) // restored at teardown
	var/ran = GLOB.exterior_test_callbacks
	TEST_ASSERT(after(T, 20 SECONDS, GLOBAL_PROC_REF(exterior_test_callback)), "a timer on the page's turf is scheduled")
	TEST_ASSERT_EQUAL(T.sched_rec?.owner(), T, "the turf's record resolves its owner (handle [T.sched_rec?.owner_h])")
	TEST_ASSERT_NOTNULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "a pending timer on the page's turf is a reason")
	test_time(21 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.exterior_test_callbacks - ran, 1, "the turf's callback ran")
	TEST_ASSERT_NOTNULL(R.page_at(-2, 2), "the page was kept while it was pending")
	TEST_ASSERT_NULL(R.page_reasons(P)[EXTERIOR_REASON_CALLBACK], "once it ran it is no reason")
	// A timer from before the slot's release belongs to the previous page: it never runs and keeps nothing.
	var/slot = relation_slot_index(T.x, T.y, T.z)
	TEST_ASSERT(slot > 0, "the page's turf is on a backing slot ([T.x],[T.y],[T.z])")
	after(T, 20 SECONDS, GLOBAL_PROC_REF(exterior_test_callback))
	var/alist/by_slot = GLOB.z_slot_generations[T.z]
	// The slot's release, handle half (relation_drop_slot() would also clear the route's own views); put back before any assertion.
	by_slot[slot] = (by_slot[slot] || 0) + 1
	var/stale_reason = R.page_reasons(P)[EXTERIOR_REASON_CALLBACK]
	test_time(21 SECONDS)
	var/stale_runs = GLOB.exterior_test_callbacks - ran
	var/stale_owner = T.sched_rec?.owner()
	// The slot's next occupant: its own timer is armed on a fresh record and runs.
	var/next_scheduled = after(T, 1 SECOND, GLOBAL_PROC_REF(exterior_test_callback))
	var/next_owner = T.sched_rec?.owner()
	test_time(2 SECONDS)
	var/next_runs = GLOB.exterior_test_callbacks - ran
	by_slot[slot]--
	scheduler_record_of(T) // the test occupant's record goes with the generation put back: the turf is left with a record that names it
	TEST_ASSERT_NULL(stale_reason, "a timer of the slot's previous occupant is no reason")
	TEST_ASSERT_EQUAL(stale_runs, 1, "and it never ran on the slot's next occupant")
	TEST_ASSERT(stale_owner != T, "the stale record names nobody")
	TEST_ASSERT(next_scheduled && next_owner == T, "the next occupant's timer is on a fresh record that names the turf")
	TEST_ASSERT_EQUAL(next_runs, 2, "and it runs")
	TEST_ASSERT_EQUAL(T.sched_rec?.owner(), T, "with the generation put back the turf's record names it")

// ---- The seam-translation comparison ----

/// The seam-translation comparison (continuous_space.md step 3): one small scene (a wall, a welded door, a body walking into the door, a body
/// pulling a crate, an item thrown at the wall, a shot fired at a target) is built in the scene's own frame and run with the same scripted
/// inputs three times per heading: wholly inside one page, straddling the deck's edge, and straddling the seam between two pages. Every tick
/// records each actor's cell, facing, motion and hits in the scene's frame; the three records must be identical. Repeated with the actors
/// approaching from each cardinal heading.
/datum/unit_test/exterior/seam_translation_matches_mid_page/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	// Per heading: the scene's origin wholly inside page (-2, 0), across the deck's edge (the seam between u 2 and 3), across pages -2|-1.
	var/list/placements = list(
		list(EAST, list(-38, 13), list(-1, 60), list(-24, 13)),
		list(NORTH, list(-33, 8), list(60, -1), list(-33, -1)),
		list(WEST, list(-28, 13), list(4, 60), list(-19, 13)),
		list(SOUTH, list(-33, 18), list(60, 4), list(-33, 4)))
	for(var/list/placement as anything in placements)
		var/heading = placement[1]
		var/list/inside /*: list(text) */ = run_scene(R, heading, placement[2])
		var/crossings_before = GLOB.exterior_crossings
		var/list/deck_seam /*: list(text) */ = run_scene(R, heading, placement[3])
		var/deck_crossings = GLOB.exterior_crossings - crossings_before
		crossings_before = GLOB.exterior_crossings
		var/list/page_seam /*: list(text) */ = run_scene(R, heading, placement[4])
		var/page_crossings = GLOB.exterior_crossings - crossings_before
		log_world("EXTERIOR SEAM TRANSLATION: heading [dir2text(heading)]: [length(inside)] records; deck seam [deck_crossings] crossing(s) [same_record(inside, deck_seam) ? "IDENTICAL" : "DIFFERENT"]; page seam [page_crossings] crossing(s) [same_record(inside, page_seam) ? "IDENTICAL" : "DIFFERENT"]")
		TEST_ASSERT(deck_crossings >= 5, "heading [dir2text(heading)]: the deck-seam run crossed the seam ([deck_crossings] crossings)")
		TEST_ASSERT(page_crossings >= 5, "heading [dir2text(heading)]: the page-seam run crossed the seam ([page_crossings] crossings)")
		compare_records(inside, deck_seam, "heading [dir2text(heading)], across the deck's edge")
		compare_records(inside, page_seam, "heading [dir2text(heading)], across two pages")
		// The outcome itself, so two equally broken runs cannot pass: the scene's frame is the same for every heading.
		if(!("end item 5,2 landed" in inside) || !("end target hits 1" in inside) || !("end walker 5,0 forward" in inside))
			log_world("EXTERIOR SEAM TRANSLATION: heading [dir2text(heading)] mid-page record: [jointext(inside, " | ")]")
		TEST_ASSERT(("end walker 5,0 forward" in inside), "heading [dir2text(heading)]: the walker stopped at the welded door")
		TEST_ASSERT(("end puller 8,-2 forward" in inside), "heading [dir2text(heading)]: the puller walked eight cells")
		TEST_ASSERT(("end crate 7,-2 pulled" in inside), "heading [dir2text(heading)]: the crate followed one behind")
		TEST_ASSERT(("end item 5,2 landed" in inside), "heading [dir2text(heading)]: the throw stopped at the wall")
		TEST_ASSERT(("end target hits 1" in inside), "heading [dir2text(heading)]: the shot hit its target")
		TEST_ASSERT(("end door closed" in inside), "heading [dir2text(heading)]: the door held")

/// TRUE when two records are equal line for line.
/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/same_record(list/a /*: list(text) */, list/b /*: list(text) */) as num
	if(length(a) != length(b))
		return FALSE
	for(var/i in 1 to length(a))
		if(a[i] != b[i])
			return FALSE
	return TRUE

/// Fails at the first line where two records differ, naming it.
/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/compare_records(list/inside /*: list(text) */, list/other /*: list(text) */, what as text) as null
	for(var/i in 1 to max(length(inside), length(other)))
		var/a = i <= length(inside) ? inside[i] : "(none)"
		var/b = i <= length(other) ? other[i] : "(none)"
		if(a != b)
			TEST_FAIL("[what]: record [i] differs: mid-page \"[a]\", across the seam \"[b]\"")
			return

/// One run of the scene with its origin at canonical `at` (list(x, y)), its actors moving `heading`. Returns the record.
/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/run_scene(datum/exterior_route/R, heading as num, list/at /*: list(num) */) as /list /*returns: list(text)*/
	. = list()
	var/list/record /*: list(text) */ = .
	test_rng(1337)
	var/fx = (heading & EAST) ? 1 : ((heading & WEST) ? -1 : 0)
	var/fy = (heading & NORTH) ? 1 : ((heading & SOUTH) ? -1 : 0)
	var/lx = -fy
	var/ly = fx
	var/ox = at[1]
	var/oy = at[2]
	// Lease what the scene covers (u -1..10, v -4..4).
	lease_box(R, ox - fx + -4 * lx, oy - fy + -4 * ly, ox + 10 * fx + 4 * lx, oy + 10 * fy + 4 * ly)
	var/list/scene_turfs /*: list(/turf) */ = list()
	var/turf/wall = scene_cell(R, ox, oy, fx, fy, 6, 2)
	wall.ChangeTurf(/turf/simulated/wall)
	scene_turfs += wall
	var/obj/machinery/door/airlock/door = allocate(/obj/machinery/door/airlock, scene_cell(R, ox, oy, fx, fy, 6, 0))
	set_welded(door, TRUE)
	var/mob/living/carbon/human/walker = allocate(/mob/living/carbon/human, scene_cell(R, ox, oy, fx, fy, 0, 0))
	var/mob/living/carbon/human/puller = allocate(/mob/living/carbon/human, scene_cell(R, ox, oy, fx, fy, 0, -2))
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, scene_cell(R, ox, oy, fx, fy, -1, -2))
	var/obj/item/tool/wrench/item = allocate(/obj/item/tool/wrench, scene_cell(R, ox, oy, fx, fy, 0, 2))
	var/mob/living/simple_mob/fixture_damage_probe/target = allocate(/mob/living/simple_mob/fixture_damage_probe, scene_cell(R, ox, oy, fx, fy, 7, -4))
	var/turf/muzzle = scene_cell(R, ox, oy, fx, fy, 0, -4)
	var/obj/item/projectile/shot = make_shot(muzzle)
	walker.set_dir(heading)
	puller.set_dir(heading)
	puller.start_pulling(crate)
	var/datum/thrownthing/flight
	var/heading_angle = dir2angle(heading)
	for(var/tick in 1 to 30) // a throw at speed 1 crosses a cell every few server ticks
		if(tick <= 8)
			step(walker, heading)
			step(puller, heading)
		if(tick == 1)
			item.throw_at(scene_cell(R, ox, oy, fx, fy, 10, 2), 20, 1)
			flight = item.throwing
			shot.preparePixelProjectile(target, muzzle)
			shot.fire()
		else
			if(!QDELETED(flight))
				flight.start_time -= world.tick_lag
				flight.throw_step()
			if(!QDELETED(shot))
				shot.pixel_move(1, FALSE)
		record += "[tick] walker [scene_where(R, walker, ox, oy, fx, fy)] [scene_dir(walker.dir, fx, fy)]"
		record += "[tick] puller [scene_where(R, puller, ox, oy, fx, fy)] [scene_dir(puller.dir, fx, fy)] pulling [puller.pulling_target() == crate]"
		record += "[tick] crate [scene_where(R, crate, ox, oy, fx, fy)]"
		record += "[tick] item [scene_where(R, item, ox, oy, fx, fy)] [item.throwing ? "flying" : "still"]"
		if(QDELETED(shot))
			record += "[tick] shot gone"
		else
			var/px = shot.trajectory ? shot.trajectory.return_px() : 0
			var/py = shot.trajectory ? shot.trajectory.return_py() : 0
			record += "[tick] shot [scene_where(R, shot, ox, oy, fx, fy)] angle [round(MODULUS(shot.Angle - heading_angle + 360, 360), 0.01)] offset [round(px * fx + py * fy, 0.01)],[round(px * lx + py * ly, 0.01)]"
		record += "[tick] target [scene_where(R, target, ox, oy, fx, fy)] hits [target.received]"
	record += "end walker [scene_where(R, walker, ox, oy, fx, fy)] [scene_dir(walker.dir, fx, fy)]"
	record += "end puller [scene_where(R, puller, ox, oy, fx, fy)] [scene_dir(puller.dir, fx, fy)]"
	record += "end crate [scene_where(R, crate, ox, oy, fx, fy)] [puller.pulling_target() == crate ? "pulled" : "loose"]"
	record += "end item [scene_where(R, item, ox, oy, fx, fy)] [item.throwing ? "flying" : "landed"]"
	record += "end target hits [target.received]"
	record += "end door [door.density ? "closed" : "open"]"
	// Clear the scene for the next run.
	for(var/atom/movable/AM as anything in list(walker, puller, crate, item, target, door, shot))
		if(!QDELETED(AM))
			qdel(AM)
	for(var/turf/T as anything in scene_turfs)
		T.ChangeTurf(/turf/space)

/// The live turf of the scene's cell (u, v): u along the heading, v to its left.
/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/scene_cell(datum/exterior_route/R, ox as num, oy as num, fx as num, fy as num, u as num, v as num) as /turf
	return R.owner_turf(ox + u * fx - v * fy, oy + u * fy + v * fx)

/// Where `A` is in the scene's frame, "u,v" (or "nowhere").
/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/scene_where(datum/exterior_route/R, atom/A, ox as num, oy as num, fx as num, fy as num) as text
	var/list/c /*: list(num) */ = R.canonical_of(get_turf(A))
	if(!c)
		return "nowhere"
	var/dx = c[1] - ox
	var/dy = c[2] - oy
	return "[dx * fx + dy * fy],[-dx * fy + dy * fx]"

/// A facing in the scene's frame: forward, back, left or right of the heading.
/datum/unit_test/exterior/seam_translation_matches_mid_page/proc/scene_dir(dir as num, fx as num, fy as num) as text
	var/dx = (dir & EAST) ? 1 : ((dir & WEST) ? -1 : 0)
	var/dy = (dir & NORTH) ? 1 : ((dir & SOUTH) ? -1 : 0)
	var/u = dx * fx + dy * fy
	var/v = -dx * fy + dy * fx
	if(u > 0)
		return "forward"
	if(u < 0)
		return "back"
	if(v > 0)
		return "left"
	if(v < 0)
		return "right"
	return "none"
