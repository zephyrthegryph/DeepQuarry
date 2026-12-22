// Continuous exterior space, step 6 of doc/rewrite/proposals/continuous_space.md (production content on the route): navigation (a GPS on a page
// reads its canonical place on its deck's level and tracks the deck's units as local), distress (a beacon on a page calls its canonical place)
// and the authored restraints a deck's edge keeps once it is no longer the map's edge (nuke_disk_holds(); the disk itself counts on the station's pages).
// Each route test stops its route at teardown (exterior_route_tests.dm, /datum/unit_test/exterior); the off-route test proves the old answers.

/// The GPS signal row `G` shows for `other`, or null.
/proc/exterior_test_gps_row(obj/item/gps/G, obj/item/gps/other) as /list /*returns: list(text = null|num|text)*/
	var/list/data /*: list(text = json) */ = G.ui_data(null)
	for(var/list/row as anything in data["signals"])
		if(row["ref"] == handle_of(other))
			return row
	return null

/// A GPS on a page west of the deck reports the canonical cell on the deck's level (not the backing storage under the page), counts a GPS on the
/// deck as local, and gives its distance and bearing across the seam; the deck's GPS sees it the same way. A distress beacon on the page calls the
/// canonical place.
/datum/unit_test/exterior/navigation_and_distress_read_the_canonical_place/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	TEST_ASSERT_NOTNULL(R.request_page(-1, 1, "test"), "page -1,1 is resident")
	var/turf/out = R.owner_turf(-5, 40)
	TEST_ASSERT_NOTNULL(out, "canonical -5,40 has a live turf on the page")
	TEST_ASSERT(out.z != anchor, "and it is backing storage, not the deck")
	var/obj/item/gps/on_page = allocate(/obj/item/gps, out)
	var/obj/item/gps/on_deck = allocate(/obj/item/gps, locate(10, 40, anchor))
	on_page.set_tracking(TRUE)
	on_deck.set_tracking(TRUE)
	var/list/at /*: tuple(text, text, num) */ = exterior_position(out)
	TEST_ASSERT_NOTNULL(at, "the page cell has an exterior position")
	TEST_ASSERT_EQUAL(at[3], anchor, "on its deck's level")
	TEST_ASSERT_EQUAL(exterior_level(out), anchor, "it counts as its deck's level")
	var/list/data /*: list(text = json) */ = on_page.ui_data(null)
	TEST_ASSERT_EQUAL(data["currentCoords"], "-5, 40, [anchor]", "the page GPS reads its canonical cell and the deck's level")
	TEST_ASSERT_EQUAL(data["currentZName"], strip_improper(using_map.get_zlevel_name(anchor)), "and names the deck's level")
	TEST_ASSERT(on_page.can_track(on_deck), "the page GPS tracks the deck GPS")
	TEST_ASSERT(on_deck.can_track(on_page), "and the deck GPS tracks the page GPS")
	var/list/row /*: list(text = null|num|text) */ = exterior_test_gps_row(on_page, on_deck)
	TEST_ASSERT_NOTNULL(row, "the deck GPS is listed by the page GPS")
	TEST_ASSERT(row["local"], "as local (one deck through the seam)")
	TEST_ASSERT_EQUAL(row["coords"], "10, 40, [anchor]", "at its own cell")
	TEST_ASSERT_EQUAL(row["dist"], 15, "fifteen cells east through the seam")
	TEST_ASSERT_EQUAL(row["degrees"], 90, "due east")
	row = exterior_test_gps_row(on_deck, on_page)
	TEST_ASSERT_NOTNULL(row, "the page GPS is listed by the deck GPS")
	TEST_ASSERT(row["local"], "as local")
	TEST_ASSERT_EQUAL(row["coords"], "-5, 40, [anchor]", "at its canonical cell")
	TEST_ASSERT_EQUAL(row["degrees"], 270, "due west")
	var/obj/item/emergency_beacon/beacon = allocate(/obj/item/emergency_beacon, out)
	TEST_ASSERT_EQUAL(beacon.position_text(), "X-5, Y40", "the distress call names the canonical place")

/// The nuclear objective on the route (decided 2026-12-21): the rule is nuke_disk_holds() (a player carrying the disk in a nuclear round is turned
/// back at a deck's edge); the disk itself crosses, a page of the station's exterior counts as the station (exterior_level(), so
/// check_nuke_disks() keeps it), and a page holding it, loose or in a crate, is pinned (EXTERIOR_REASON_OBJECTIVE): never set aside.
/datum/unit_test/exterior/nuclear_disk_counts_on_the_station_pages/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/obj/item/disk/nuclear/disk = allocate(/obj/item/disk/nuclear, locate(2, 50, anchor))
	var/refusals = GLOB.exterior_departure_refusals
	TEST_ASSERT(step(disk, WEST), "the disk steps off the deck")
	TEST_ASSERT(disk.z != anchor, "onto a page")
	TEST_ASSERT_EQUAL(GLOB.exterior_departure_refusals, refusals, "no departure refusal for the disk itself")
	TEST_ASSERT_EQUAL(exterior_level(disk), anchor, "on the page it counts as its deck's level")
	var/datum/exterior_page/P = R.page_on(get_turf(disk))
	TEST_ASSERT_NOTNULL(P, "the disk is on a page")
	var/alist/reasons = R.page_reasons(P)
	TEST_ASSERT_NOTNULL(reasons[EXTERIOR_REASON_OBJECTIVE], "the disk pins its page")
	TEST_ASSERT(!R.evict_page(P, "test"), "a page holding the disk is never evicted")
	TEST_ASSERT_EQUAL(P.state, EXTERIOR_PAGE_RESIDENT, "it stays resident")
	// In a crate: found at any depth.
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, get_turf(disk))
	disk.forceMove(crate)
	reasons = R.page_reasons(P)
	TEST_ASSERT_NOTNULL(reasons[EXTERIOR_REASON_OBJECTIVE], "a disk in a crate pins its page too")
	// check_nuke_disks() with the deck a station level: the disk on the page is kept, one on a level that is no station's is spent.
	var/list/stations /*: list(num) */ = using_map.station_levels
	var/was_station = (anchor in stations)
	if(!was_station)
		stations += anchor
	var/off = using_map.get_empty_zlevel()
	var/obj/item/disk/nuclear/stray = allocate(/obj/item/disk/nuclear, locate(10, 10, off))
	var/datum/game_mode/nuclear/mode = allocate(/datum/game_mode/nuclear)
	mode.check_nuke_disks()
	var/kept = !QDELETED(disk)
	var/spent_stray = QDELETED(stray)
	if(!was_station)
		stations -= anchor
	using_map.cache_empty_zlevel(off)
	TEST_ASSERT(kept, "check_nuke_disks() keeps the disk on the station's page")
	TEST_ASSERT(spent_stray, "and spends one off the station")
	// The body rule is unchanged: a body with no player is not held back (nuke_disk_holds() is FALSE without a client) and crosses.
	disk.forceMove(locate(3, 56, anchor))
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(2, 56, anchor))
	body.start_pulling(disk)
	TEST_ASSERT(!body.nuke_disk_holds(), "a body with no player is not held back (the authored rule)")
	TEST_ASSERT(step(body, WEST), "the body steps off the deck")
	TEST_ASSERT(body.z != anchor, "onto a page")
	TEST_ASSERT_EQUAL(get_turf(disk), locate(2, 56, anchor), "the pulled disk follows to the deck's last cell")
	step(body, WEST)
	TEST_ASSERT(disk.z != anchor, "and on across the seam behind its puller")
	TEST_ASSERT_EQUAL(GLOB.exterior_departure_refusals, refusals, "no refusal for any of it")

/// With no route the navigation and distress answers are the turf's own: coordinates, level, bearing, and a disk steps to the level's edge as before.
/datum/unit_test/exterior_navigation_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/z = using_map.get_empty_zlevel()
	defer_cleanup(using_map, TYPE_PROC_REF(/datum/map, cache_empty_zlevel), z)
	var/obj/item/gps/a = allocate(/obj/item/gps, locate(10, 40, z))
	var/obj/item/gps/b = allocate(/obj/item/gps, locate(25, 40, z))
	a.set_tracking(TRUE)
	b.set_tracking(TRUE)
	TEST_ASSERT_NULL(exterior_position(b), "no exterior position")
	TEST_ASSERT_EQUAL(exterior_level(b), z, "the level is the turf's own")
	var/list/data /*: list(text = json) */ = b.ui_data(null)
	TEST_ASSERT_EQUAL(data["currentCoords"], "25, 40, [z]", "the turf's own coordinates")
	TEST_ASSERT_EQUAL(data["currentZName"], strip_improper(using_map.get_zlevel_name(z)), "the turf's own level")
	var/list/row /*: list(text = null|num|text) */ = exterior_test_gps_row(b, a)
	TEST_ASSERT_NOTNULL(row, "the other GPS is listed")
	TEST_ASSERT(row["local"], "as local")
	TEST_ASSERT_EQUAL(row["coords"], "10, 40, [z]", "at its own coordinates")
	TEST_ASSERT_EQUAL(row["dist"], get_dist(a, b), "get_dist()")
	TEST_ASSERT_EQUAL(row["degrees"], round(Get_Angle(get_turf(b), get_turf(a))), "Get_Angle()")
	var/obj/item/emergency_beacon/beacon = allocate(/obj/item/emergency_beacon, locate(25, 40, z))
	TEST_ASSERT_EQUAL(beacon.position_text(), "X25, Y40", "the distress call names the turf's coordinates")
	var/obj/item/disk/nuclear/disk = allocate(/obj/item/disk/nuclear, locate(3, 50, z))
	var/refusals = GLOB.exterior_departure_refusals
	TEST_ASSERT(step(disk, WEST), "the disk steps west")
	TEST_ASSERT_EQUAL(get_turf(disk), locate(2, 50, z), "one cell, as before")
	TEST_ASSERT_EQUAL(GLOB.exterior_departure_refusals, refusals, "no departure refusal off a route")

/// The crates standing on the resident page px, py of deck 1 (every cell, one level of contents).
/proc/exterior_test_page_crates(datum/exterior_route/R, page_x as num, page_y as num) as /list /*returns: list(/obj/structure/closet/crate)*/
	. = list()
	var/x0 = R.origin + page_x * R.page_size
	var/y0 = R.origin + page_y * R.page_size
	for(var/cy in y0 to y0 + R.page_size - 1)
		for(var/cx in x0 to x0 + R.page_size - 1)
			var/turf/T = R.owner_turf(cx, cy)
			if(!T)
				continue
			FOR_CONTENTS(var/obj/structure/closet/crate/C, T)
				. += C

/// Step 6's cycle: construction on a page, docking on another, export to a placed destination, the pages retired (saved, their slots released)
/// and revisited, a hundred times. Construction: every crate built comes back exactly once on its own cell (no duplicate identity, none lost),
/// every wall built stands, and a handle taken on the page before each retirement resolves nothing afterwards (no stale reference into reused
/// storage). Docking: a crewed ship of the test map (the crew registered as a player, the protected stand-in) jumps onto a landmark on page
/// (-3, 1) leased for it, its whole footprint on resident cells, then on to the export destination and home; the dock page is retired every
/// cycle and a handle taken on it resolves nothing afterwards. Export: the destination is a level placed in the route's space (place_level(), as
/// an expedition site is, site_offset()) with a floored quay; each cycle the ship carries a named crate there and unloads it onto the quay.
/// At the end: a hundred exported crates on the quay, each once, each its own; none left aboard; the crew aboard at home every cycle.
/// A registered survivor boards from the dock page and disembarks at the export quay on each visit. This tests transfer, not free flight.
/datum/unit_test/exterior/hundred_build_retire_revisit_cycles
	timeout = 540

/datum/unit_test/exterior/hundred_build_retire_revisit_cycles/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/list/built /*: list(/obj/structure/closet/crate) */ = list()
	var/stale = 0
	var/duplicated = 0
	var/lost = 0
	// Docking and export: the ship, its crew, the destination.
	var/datum/shuttle/S = ship_that_fits(R.page_size)
	TEST_ASSERT_NOTNULL(S, "a ship of the test map fits a page of [R.page_size] cells")
	var/obj/effect/shuttle_landmark/home = S.current_location()
	defer_cleanup(null, GLOBAL_PROC_REF(exterior_ship_home), S, home)
	var/list/deck /*: list(/turf) */ = list()
	for(var/turf/T as anything in ship_turfs(S))
		if(!T.density && !(locate(/obj/machinery/door) in T))
			deck += T
	TEST_ASSERT(length(deck) >= 2, "the ship has two open cells (crew and cargo)")
	var/mob/living/carbon/human/crew = allocate(/mob/living/carbon/human, deck[1])
	registry_join(REGISTRY_PLAYERS, crew)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, crew)
	var/export_z = using_map.get_empty_zlevel()
	LAZYADD(extra_levels, export_z)
	var/list/offset /*: list(num) */ = R.site_offset()
	TEST_ASSERT(R.place_level(export_z, 1, offset[1], offset[2], "cycle export destination"), "the export destination is placed in the route's space")
	defer_cleanup(R, TYPE_PROC_REF(/datum/exterior_route, unplace_level), export_z, "cycle test teardown")
	var/turf/export_at = locate(round(world.maxx / 2), round(world.maxy / 2), export_z)
	var/obj/effect/shuttle_landmark/export_mark = allocate(/obj/effect/shuttle_landmark/automatic, export_at)
	// The quay: a floored row west of the berth, a crate a cell, five rows of twenty.
	var/quay_x = export_at.x - 40
	var/quay_y = export_at.y - 10
	for(var/turf/T as anything in block(locate(quay_x, quay_y, export_z), locate(quay_x + 19, quay_y + 4, export_z)))
		T.ChangeTurf(/turf/simulated/floor/plating)
	var/list/exported /*: list(/obj/structure/closet/crate) */ = list()
	var/docked = 0
	var/dock_refusals = 0
	var/dock_cold = 0
	var/mob/living/carbon/human/survivor = allocate(/mob/living/carbon/human, locate(quay_x, quay_y, export_z))
	registry_join(REGISTRY_PLAYERS, survivor)
	defer_cleanup(null, GLOBAL_PROC_REF(registry_leave), REGISTRY_PLAYERS, survivor)
	var/survivor_handle = handle_of(survivor)
	var/crew_lost = 0
	var/dock_stale = 0
	var/left_aboard = 0
	var/started = REALTIMEOFDAY
	for(var/i in 1 to 100)
		var/datum/exterior_page/P = R.request_page(-1, 1, "cycle [i]")
		TEST_ASSERT(P && P.state == EXTERIOR_PAGE_RESIDENT, "cycle [i]: the page is back")
		var/list/found /*: list(/obj/structure/closet/crate) */ = exterior_test_page_crates(R, -1, 1)
		if(length(found) > length(built) || length(found - built))
			duplicated++
		if(length(built - found))
			lost++
		var/cx = -21 + ((i - 1) % 20)
		var/cy = 25 + round((i - 1) / 20) * 2
		R.owner_turf(cx, cy).ChangeTurf(/turf/simulated/wall)
		var/obj/structure/closet/crate/C = allocate(/obj/structure/closet/crate, R.owner_turf(cx, cy + 1))
		C.name = "cycle crate [i]"
		built += C
		var/handle = handle_of(R.owner_turf(cx, cy + 1))
		TEST_ASSERT(R.evict_page(P, "cycle [i]"), "cycle [i]: the page retires")
		if(handle_get(handle))
			stale++
		// Docking: the cargo goes aboard at home, the ship jumps onto a landmark on the dock page leased for it.
		var/obj/structure/closet/crate/cargo = allocate(/obj/structure/closet/crate, deck[2])
		cargo.name = "export crate [i]"
		var/cargo_handle = handle_of(cargo)
		var/datum/exterior_page/D = R.request_page(-3, 1, "cycle [i] dock")
		settle_streaming(R)
		D = R.page_at(-3, 1)
		TEST_ASSERT_EQUAL(D?.state, EXTERIOR_PAGE_RESIDENT, "cycle [i]: the dock page is resident before the ship comes")
		var/obj/effect/shuttle_landmark/berth = ship_landmark_on(R, D, S)
		if(S.attempt_move(berth))
			docked++
			var/turf/distress = R.cell_turf(D, 1)
			survivor.forceMove(distress)
			TEST_ASSERT_EQUAL(R.page_on(get_turf(survivor)), D, "cycle [i]: survivor is on the rescue page")
			survivor.forceMove(get_turf(crew))
			TEST_ASSERT(get_turf(survivor) in ship_turfs(S), "cycle [i]: survivor boarded")
			if(length(ship_cold_cells(R, S)))
				dock_cold++
			if(get_turf(crew)?.z != berth.z)
				crew_lost++
		else
			dock_refusals++
			log_world("EXTERIOR STEP 6 CYCLES: cycle [i]: [S] refused the dock at [berth.x],[berth.y],[berth.z] (is_valid [berth.is_valid(S)])")
		// Export: on to the placed destination, the crate unloaded onto its quay cell.
		if(!S.attempt_move(export_mark))
			TEST_FAIL("cycle [i]: [S] refused to fly to the export destination at [COORD(export_at)] (is_valid [export_mark.is_valid(S)])")
			return
		if(get_turf(cargo)?.z != export_z || get_turf(crew)?.z != export_z)
			TEST_FAIL("cycle [i]: the cargo or the crew did not come to the destination (cargo [COORD(cargo)], crew [COORD(crew)])")
			return
		TEST_ASSERT_EQUAL(get_turf(survivor), get_turf(crew), "cycle [i]: survivor reached the destination with the crew")
		var/turf/safe = locate(quay_x, quay_y, export_z)
		survivor.forceMove(safe)
		cargo.forceMove(locate(quay_x + (i - 1) % 20, quay_y + round((i - 1) / 20), export_z))
		exported += cargo
		// Home, and the dock page retired: a handle taken on its berth cell resolves nothing afterwards.
		TEST_ASSERT(S.attempt_move(home), "cycle [i]: the ship goes home")
		if(!(get_turf(crew) in ship_turfs(S)))
			crew_lost++
		var/turf/berth_turf = get_turf(berth)
		qdel(berth) // the ship left it: the test has no further use for it (a landmark is saved with its page)
		var/dock_handle = handle_of(berth_turf)
		TEST_ASSERT_EQUAL(get_turf(survivor), safe, "cycle [i]: survivor remained ashore")
		TEST_ASSERT_EQUAL(handle_get(survivor_handle), survivor, "cycle [i]: survivor identity was preserved")
		TEST_ASSERT(R.evict_page(D, "cycle [i] dock"), "cycle [i]: the dock page retires")
		if(handle_get(dock_handle))
			dock_stale++
		if(handle_get(cargo_handle) != cargo)
			dock_stale++
	for(var/turf/T as anything in ship_turfs(S))
		FOR_CONTENTS(var/obj/structure/closet/crate/C, T)
			left_aboard++
	var/list/on_quay /*: list(/obj/structure/closet/crate) */ = list()
	var/misnamed = 0
	for(var/turf/T as anything in block(locate(quay_x, quay_y, export_z), locate(quay_x + 19, quay_y + 4, export_z)))
		FOR_CONTENTS(var/obj/structure/closet/crate/C, T)
			on_quay += C
	for(var/i in 1 to length(exported))
		var/obj/structure/closet/crate/C = exported[i]
		if(QDELETED(C) || C.name != "export crate [i]" || get_turf(C) != locate(quay_x + (i - 1) % 20, quay_y + round((i - 1) / 20), export_z))
			misnamed++
	log_world("EXTERIOR STEP 6 CYCLES: docking: [docked] dock(s) on page -3,1, [dock_refusals] refused, [dock_cold] with a cold cell under the ship, [crew_lost] crew loss(es), [dock_stale] stale handle(s); export: [length(on_quay)] crate(s) on the quay at canonical [quay_x + offset[1]],[quay_y + offset[2]] of the placed level z[export_z], [misnamed] misplaced or renamed, [left_aboard] left aboard")
	TEST_ASSERT_EQUAL(docked, 100, "the ship docked on the page every cycle")
	TEST_ASSERT_EQUAL(dock_cold, 0, "the docked ship stood only on resident cells")
	TEST_ASSERT_EQUAL(crew_lost, 0, "the crew (a registered player) stayed aboard every cycle")
	TEST_ASSERT_EQUAL(dock_stale, 0, "no handle on a retired dock page resolved after it, and every crate kept its handle")
	TEST_ASSERT_EQUAL(length(on_quay), 100, "a hundred crates exported")
	TEST_ASSERT_EQUAL(length(on_quay - exported), 0, "every crate on the quay one that was exported")
	TEST_ASSERT_EQUAL(misnamed, 0, "each crate on its own quay cell with its own name")
	TEST_ASSERT_EQUAL(left_aboard, 0, "nothing exported was left aboard")
	var/datum/exterior_page/Q = R.request_page(-1, 1, "the last revisit")
	TEST_ASSERT(Q && Q.state == EXTERIOR_PAGE_RESIDENT, "the page is back for the last revisit")
	var/list/final /*: list(/obj/structure/closet/crate) */ = exterior_test_page_crates(R, -1, 1)
	var/misplaced = 0
	var/walls = 0
	for(var/i in 1 to 100)
		var/cx = -21 + ((i - 1) % 20)
		var/cy = 25 + round((i - 1) / 20) * 2
		if(istype(R.owner_turf(cx, cy), /turf/simulated/wall))
			walls++
		var/obj/structure/closet/crate/C = built[i]
		if(get_turf(C) != R.owner_turf(cx, cy + 1) || C.name != "cycle crate [i]")
			misplaced++
	log_world("EXTERIOR STEP 6 CYCLES: 100 cycles in [round((REALTIMEOFDAY - started) / 10, 0.1)] s; [length(final)] crates on the page, [walls] walls, [misplaced] misplaced, [duplicated] cycle(s) with a duplicate, [lost] with a loss, [stale] stale handle(s); [GLOB.exterior_pages_saved] saves, [GLOB.exterior_pages_restored] restores, [round(GLOB.exterior_save_ms)] ms saving, [round(GLOB.exterior_restore_ms)] ms restoring")
	TEST_ASSERT_EQUAL(duplicated, 0, "no cycle found a crate twice or one it did not build")
	TEST_ASSERT_EQUAL(lost, 0, "no cycle lost a crate")
	TEST_ASSERT_EQUAL(stale, 0, "no handle taken before a retirement resolved after it")
	TEST_ASSERT_EQUAL(length(final), 100, "a hundred crates at the end, each once")
	TEST_ASSERT_EQUAL(length(final - built), 0, "every one of them one that was built")
	TEST_ASSERT_EQUAL(misplaced, 0, "each on its own cell with its own name")
	TEST_ASSERT_EQUAL(walls, 100, "every wall stands")

/// The HUD compass of a GPS places a tracked unit across a seam at its bearing and distance: on a page west of the deck, the deck's GPS is a
/// waypoint fifteen cells east of the page GPS's own cell (in its own frame), shown; seen from the deck, the page GPS is fifteen cells west.
/// A tracked unit nowhere on the map is hidden, as before. (Before: the waypoint took the raw coordinates of the storage under the page and was
/// hidden for standing on another z.)
/datum/unit_test/exterior/gps_compass_places_units_across_seam/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	TEST_ASSERT_NOTNULL(R.request_page(-1, 1, "test"), "page -1,1 is resident")
	var/turf/out = R.owner_turf(-5, 40)
	TEST_ASSERT(out.z != anchor, "the page cell is backing storage")
	var/obj/item/gps/on_page = allocate(/obj/item/gps, out)
	var/obj/item/gps/on_deck = allocate(/obj/item/gps, locate(10, 40, anchor))
	var/obj/item/gps/nowhere = allocate(/obj/item/gps)
	on_page.set_tracking(TRUE)
	on_deck.set_tracking(TRUE)
	nowhere.set_tracking(TRUE)
	var/deck_ref = "[handle_text(handle_of(on_deck))]"
	var/page_ref = "[handle_text(handle_of(on_page))]"
	var/nowhere_ref = "[handle_text(handle_of(nowhere))]"
	on_page.set_tracking_devices_at(deck_ref, "#00ffff")
	on_page.set_tracking_devices_at(nowhere_ref, "#00ffff")
	on_page.update_compass(on_page)
	// Twice, as its 2 s refresh does: a waypoint made by an update is hidden only by the next one (hide_waypoints() runs before set_waypoint()).
	on_page.update_compass(on_page)
	var/datum/compass_waypoint/wp = LAZYACCESS(on_page.compass.compass_waypoints, deck_ref)
	TEST_ASSERT_NOTNULL(wp, "the page GPS has a waypoint for the deck GPS")
	TEST_ASSERT(!wp.hidden, "shown: one deck through the seam")
	TEST_ASSERT_EQUAL(wp.x - out.x, 15, "fifteen cells east of the page GPS")
	TEST_ASSERT_EQUAL(wp.y - out.y, 0, "on its row")
	TEST_ASSERT_EQUAL(wp.z, out.z, "in the page GPS's own frame")
	var/datum/compass_waypoint/lost = LAZYACCESS(on_page.compass.compass_waypoints, nowhere_ref)
	TEST_ASSERT(lost && lost.hidden, "a unit off the map is hidden")
	on_deck.set_tracking_devices_at(page_ref, "#00ffff")
	on_deck.update_compass(on_deck)
	wp = LAZYACCESS(on_deck.compass.compass_waypoints, page_ref)
	TEST_ASSERT_NOTNULL(wp, "the deck GPS has a waypoint for the page GPS")
	TEST_ASSERT(!wp.hidden, "shown")
	TEST_ASSERT_EQUAL(wp.x, -5, "at the page GPS's canonical x in the deck's frame")
	TEST_ASSERT_EQUAL(wp.y, 40, "and y")
	TEST_ASSERT_EQUAL(wp.z, anchor, "on the deck")

/// The communicator's GPS and custodial locator on a page read the canonical place: the commcard's position on the deck's level, a deck GPS
/// fifteen cells east (offset, distance, bearing, local, its own cell), a mop on the deck listed green (on the same level) at its own cell.
/datum/unit_test/exterior/communicator_locators_read_the_canonical_place/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	TEST_ASSERT_NOTNULL(R.request_page(-1, 1, "test"), "page -1,1 is resident")
	var/turf/out = R.owner_turf(-5, 40)
	var/obj/item/gps/on_deck = allocate(/obj/item/gps, locate(10, 40, anchor))
	on_deck.set_tracking(TRUE)
	var/obj/item/commcard/explorer/card = allocate(/obj/item/commcard/explorer, out)
	var/list/lists /*: tuple(list(list(text = num|text)), list(list(text = /obj/item/gps|null|num|text)), list(text = null|num|text)) */ = card.get_GPS_lists()
	var/list/status /*: list(text = null|num|text) */ = lists[3]
	TEST_ASSERT_EQUAL(status["curr_x"], -5, "the card reads its canonical x")
	TEST_ASSERT_EQUAL(status["curr_y"], 40, "and y")
	TEST_ASSERT_EQUAL(status["curr_z"], anchor, "on the deck's level")
	var/list/row /*: list(text = /obj/item/gps|null|num|text) */
	for(var/list/candidate as anything in lists[2])
		if(candidate["ref"] == on_deck)
			row = candidate
	TEST_ASSERT_NOTNULL(row, "the deck GPS is listed")
	TEST_ASSERT(row["local"], "as local")
	TEST_ASSERT_EQUAL(row["distX"], 15, "fifteen cells east")
	TEST_ASSERT_EQUAL(row["distY"], 0, "on the row")
	TEST_ASSERT_EQUAL(row["distance"], 15, "fifteen cells away")
	TEST_ASSERT_EQUAL(row["degrees"], 90, "due east")
	TEST_ASSERT_EQUAL(row["direction"], "East", "named east")
	TEST_ASSERT_EQUAL(row["x"], 10, "at its own x")
	TEST_ASSERT_EQUAL(row["y"], 40, "and y")
	var/obj/item/commcard/janitor/jcard = allocate(/obj/item/commcard/janitor, out)
	allocate(/obj/item/mop, locate(10, 42, anchor))
	var/zname = using_map.get_zlevel_name(anchor)
	var/list/jani /*: list(record(field = text, val = text)) */ = jcard.get_janitorial_locations()
	var/list/first = jani[1]
	TEST_ASSERT_EQUAL(first["val"], span_green("-5, 40, [zname]"), "the locator's place is the canonical cell on the deck's level")
	var/found = FALSE
	for(var/list/entry as anything in jani)
		if(entry["val"] == span_green("10, 42, [zname]"))
			found = TRUE
	TEST_ASSERT(found, "the mop on the deck is listed green (this level) at its own cell")

/// With no route the compass, the communicator's GPS and the custodial locator answer as they always did: raw coordinates, a waypoint shown only
/// on the same z, get_adir()/Get_Angle() bearings.
/datum/unit_test/exterior_locators_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/z = using_map.get_empty_zlevel()
	defer_cleanup(using_map, TYPE_PROC_REF(/datum/map, cache_empty_zlevel), z)
	var/obj/item/gps/a = allocate(/obj/item/gps, locate(10, 40, z))
	var/obj/item/gps/b = allocate(/obj/item/gps, locate(25, 40, z))
	var/obj/item/gps/elsewhere = allocate(/obj/item/gps, locate(10, 40, z == 1 ? 2 : 1))
	a.set_tracking(TRUE)
	b.set_tracking(TRUE)
	elsewhere.set_tracking(TRUE)
	var/a_ref = "[handle_text(handle_of(a))]"
	var/elsewhere_ref = "[handle_text(handle_of(elsewhere))]"
	b.set_tracking_devices_at(a_ref, "#00ffff")
	b.set_tracking_devices_at(elsewhere_ref, "#00ffff")
	b.update_compass(b)
	// Twice, as its 2 s refresh does: a waypoint made by an update is hidden only by the next one (hide_waypoints() runs before set_waypoint()).
	b.update_compass(b)
	var/datum/compass_waypoint/wp = LAZYACCESS(b.compass.compass_waypoints, a_ref)
	TEST_ASSERT_NOTNULL(wp, "a waypoint for the other GPS")
	TEST_ASSERT(!wp.hidden, "shown on the same z")
	TEST_ASSERT_EQUAL(wp.x, 10, "at its raw x")
	TEST_ASSERT_EQUAL(wp.y, 40, "and y")
	TEST_ASSERT_EQUAL(wp.z, z, "and z")
	var/datum/compass_waypoint/far = LAZYACCESS(b.compass.compass_waypoints, elsewhere_ref)
	TEST_ASSERT(far && far.hidden, "a unit on another z is hidden")
	TEST_ASSERT_EQUAL(far.z, elsewhere.z, "its waypoint keeps its raw place")
	var/obj/item/commcard/explorer/card = allocate(/obj/item/commcard/explorer, locate(25, 40, z))
	var/list/lists /*: tuple(list(list(text = num|text)), list(list(text = /obj/item/gps|null|num|text)), list(text = null|num|text)) */ = card.get_GPS_lists()
	var/list/status /*: list(text = null|num|text) */ = lists[3]
	TEST_ASSERT_EQUAL(status["curr_x"], 25, "raw x")
	TEST_ASSERT_EQUAL(status["curr_y"], 40, "raw y")
	TEST_ASSERT_EQUAL(status["curr_z"], z, "raw z")
	var/list/row /*: list(text = /obj/item/gps|null|num|text) */
	for(var/list/candidate as anything in lists[2])
		if(candidate["ref"] == a)
			row = candidate
	TEST_ASSERT_NOTNULL(row, "the other GPS is listed")
	TEST_ASSERT(row["local"], "as local")
	TEST_ASSERT_EQUAL(row["distX"], -15, "raw offset")
	TEST_ASSERT_EQUAL(row["distY"], 0, "raw offset y")
	TEST_ASSERT_EQUAL(row["x"], 10, "raw x")
	TEST_ASSERT_EQUAL(row["degrees"], round(Get_Angle(locate(25, 40, z), locate(10, 40, z))), "Get_Angle()")
	TEST_ASSERT_EQUAL(row["direction"], get_adir(locate(25, 40, z), locate(10, 40, z)), "get_adir()")
	var/obj/item/commcard/janitor/jcard = allocate(/obj/item/commcard/janitor, locate(25, 40, z))
	allocate(/obj/item/mop, locate(10, 42, z))
	var/zname = using_map.get_zlevel_name(z)
	var/list/jani /*: list(record(field = text, val = text)) */ = jcard.get_janitorial_locations()
	var/list/first = jani[1]
	TEST_ASSERT_EQUAL(first["val"], span_green("25, 40, [zname]"), "the locator's raw place")
	var/found = FALSE
	for(var/list/entry as anything in jani)
		if(entry["val"] == span_green("10, 42, [zname]"))
			found = TRUE
	TEST_ASSERT(found, "the mop listed green at its raw cell")

/// The custodial locator data (`janitor` of the app's update_ui()) of janitor PDA P.
/proc/exterior_test_pda_janitor(obj/item/pda/P) as /list /*returns: list(text = json)*/
	var/datum/data/pda/app/janitor/app = P.find_program(/datum/data/pda/app/janitor)
	if(!app)
		return null
	var/list/data /*: list(text = json) */ = list()
	app.update_ui(null, data)
	return data["janitor"]

/// The PDA's custodial locator on a page reads the canonical place: its own position is the canonical cell, and a mop on the deck is listed at
/// its own cell, north-east through the seam. (Before: the backing level's raw coordinates, and the deck's mop was dropped for another z.)
/datum/unit_test/exterior/pda_janitor_locator_reads_the_canonical_place/Run()
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	TEST_ASSERT_NOTNULL(R.request_page(-1, 1, "test"), "page -1,1 is resident")
	var/turf/out = R.owner_turf(-5, 40)
	TEST_ASSERT(out.z != anchor, "the page cell is backing storage")
	allocate(/obj/item/mop, locate(10, 42, anchor))
	var/list/jani /*: list(text = json) */ = exterior_test_pda_janitor(allocate(/obj/item/pda/janitor, out))
	TEST_ASSERT_NOTNULL(jani, "the janitor PDA has its custodial locator")
	var/list/here = jani["user_loc"]
	TEST_ASSERT_NOTNULL(here, "the PDA has a position")
	TEST_ASSERT_EQUAL(here["x"], -5, "its canonical x")
	TEST_ASSERT_EQUAL(here["y"], 40, "and y")
	var/list/row
	for(var/list/candidate as anything in jani["mops"])
		if(candidate["x"] == 10 && candidate["y"] == 42)
			row = candidate
	TEST_ASSERT_NOTNULL(row, "the deck's mop is listed at its own cell")
	TEST_ASSERT_EQUAL(row["dir"], "NORTHEAST", "north-east through the seam")

/// With no route the PDA's custodial locator answers as it always did: raw x and y, get_dir() directions, nothing from another z; and a PDA
/// with no turf reads no position (null), not 0, 0.
/datum/unit_test/exterior_pda_janitor_locator_off_route/Run()
	TEST_ASSERT_EQUAL(length(GLOB.exterior_route_levels), 0, "no route is live")
	var/z = using_map.get_empty_zlevel()
	defer_cleanup(using_map, TYPE_PROC_REF(/datum/map, cache_empty_zlevel), z)
	var/obj/item/mop/near = allocate(/obj/item/mop, locate(10, 42, z))
	allocate(/obj/item/mop, locate(10, 42, z == 1 ? 2 : 1))
	var/list/jani /*: list(text = json) */ = exterior_test_pda_janitor(allocate(/obj/item/pda/janitor, locate(25, 40, z)))
	TEST_ASSERT_NOTNULL(jani, "the janitor PDA has its custodial locator")
	var/list/here = jani["user_loc"]
	TEST_ASSERT_EQUAL(here["x"], 25, "raw x")
	TEST_ASSERT_EQUAL(here["y"], 40, "raw y")
	var/listed = 0
	var/list/row
	for(var/list/candidate as anything in jani["mops"])
		if(candidate["x"] == 10 && candidate["y"] == 42)
			listed++
			row = candidate
	TEST_ASSERT_EQUAL(listed, 1, "only the mop on this z is listed")
	TEST_ASSERT_EQUAL(row["dir"], uppertext(dir2text(get_dir(locate(25, 40, z), near))), "get_dir()")
	TEST_ASSERT_EQUAL(json_encode(row), json_encode(list("x" = 10, "y" = 42, "dir" = "NORTHWEST", "status" = "Dry")), "the row as it always was")
	var/obj/item/pda/janitor/nowhere = allocate(/obj/item/pda/janitor)
	nowhere.moveToNullspace()
	var/list/lost /*: list(text = json) */ = exterior_test_pda_janitor(nowhere)
	TEST_ASSERT_NOTNULL(lost, "the janitor PDA off the map has its custodial locator")
	TEST_ASSERT_NULL(lost["user_loc"], "no turf: no position")
	TEST_ASSERT_NULL(lost["mops"], "and nothing listed")

/// A level placed in the route's space (place_level(): the carrier's and an expedition site's form, continuous_space.md step 6): its own
/// cells are canonical cells beside the deck, a body walks off its edge onto a page and back, its edge is a seam (continuous, never transit),
/// the frame row the runtime reads is published, overlapping placements are refused, and taking it out leaves nothing of it on the route.
/datum/unit_test/exterior/placed_level_sits_in_the_route_space/Run()
	test_driver_begin()
	exercise()
	test_driver_end()

/datum/unit_test/exterior/placed_level_sits_in_the_route_space/proc/exercise() as null
	var/datum/exterior_route/R = begin_route()
	TEST_ASSERT_NOTNULL(R, "the route starts")
	var/z = using_map.get_empty_zlevel()
	LAZYADD(extra_levels, z)
	var/oy = world.maxy - 2 + R.page_size // the carrier's placement: north of the deck, one page clear of its edge
	var/refusals = GLOB.exterior_place_refusals
	TEST_ASSERT(!R.place_level(z, 1, 0, 0, "overlapping the deck"), "a placement over the deck's own cells is refused")
	TEST_ASSERT(!R.place_level(z, 2, 0, oy, "no such deck"), "a placement on a deck the route does not have is refused")
	TEST_ASSERT(!R.place_level(anchor, 1, 0, oy, "the anchor"), "a deck cannot be placed")
	TEST_ASSERT_EQUAL(GLOB.exterior_place_refusals - refusals, 3, "each refusal counted")
	TEST_ASSERT(R.place_level(z, 1, 0, oy, "test carrier"), "the level is placed north of the deck")
	TEST_ASSERT(!R.place_level(z, 1, 0, oy + 400, "twice"), "a level is placed once")
	var/turf/inside = locate(10, 10, z)
	TEST_ASSERT(R.places(inside), "the placed level is the route's")
	TEST_ASSERT(R.fixed_level(z), "and a fixed level, not backing storage")
	TEST_ASSERT_NULL(R.backing_space(z), "it is no backing level")
	var/list/c /*: list(num) */ = R.canonical_of(inside)
	TEST_ASSERT_EQUAL(c[1], 10, "canonical x is the level's own")
	TEST_ASSERT_EQUAL(c[2], 10 + oy, "canonical y is the level's own plus its offset")
	TEST_ASSERT_EQUAL(c[3], 1, "on deck 1")
	TEST_ASSERT_EQUAL(R.owner_turf(10, 10 + oy, 1), inside, "the level's turf is its cell's one live turf")
	TEST_ASSERT_EQUAL(exterior_level(inside), z, "an instrument reads the placed level as its own level")
	TEST_ASSERT(SSmapping.same_space(locate(10, 10, anchor), inside), "the deck and the placed level are one space")
	var/list/d /*: list(num) */ = SSmapping.displacement(locate(10, 10, anchor), inside)
	TEST_ASSERT_EQUAL(d[2], oy, "and one frame: the displacement is the offset")
	var/found_row = FALSE
	var/list/frames /*: list(num) */ = GLOB.exterior_page_frames
	for(var/i in 0 to length(frames) / EXTERIOR_FRAME_STRIDE - 1)
		if(frames[i * EXTERIOR_FRAME_STRIDE + 1] == z)
			found_row = TRUE
			TEST_ASSERT_EQUAL(frames[i * EXTERIOR_FRAME_STRIDE + 5], 2, "the row's first cell x is the level's first own cell")
			TEST_ASSERT_EQUAL(frames[i * EXTERIOR_FRAME_STRIDE + 6], 2 + oy, "the row's first cell y is offset")
			TEST_ASSERT_EQUAL(frames[i * EXTERIOR_FRAME_STRIDE + 9], anchor, "the row names the deck's level")
	TEST_ASSERT(found_row, "the placed level has a frame row for the runtime's seam window")
	// Off its south edge onto a page and back.
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, locate(10, 2, z))
	var/crossings = GLOB.exterior_crossings
	TEST_ASSERT(step(body, SOUTH), "the body steps off the placed level's south edge")
	var/list/at /*: list(num) */ = R.canonical_of(get_turf(body))
	TEST_ASSERT(body.z != z, "it is on a page now")
	TEST_ASSERT_EQUAL(at[2], 1 + oy, "one cell south of the level's first row")
	TEST_ASSERT_EQUAL(R.owner_turf(at[1], at[2], 1), get_turf(body), "on the cell's one live turf")
	var/list/across /*: tuple(num, /turf|null) */ = SSmapping.edge_target(locate(10, 2, z), SOUTH)
	TEST_ASSERT_EQUAL(across[1], SPATIAL_EDGE_CONTINUOUS, "the placed level's edge is a seam, not transit")
	TEST_ASSERT_EQUAL(across[2], get_turf(body), "onto the page's cell")
	TEST_ASSERT(step(body, NORTH), "the body steps back")
	TEST_ASSERT_EQUAL(get_turf(body), locate(10, 2, z), "onto the level's own edge cell")
	TEST_ASSERT_EQUAL(GLOB.exterior_crossings - crossings, 2, "two crossings")
	// A second level beside it would overlap: refused. Out again.
	var/z2 = using_map.get_empty_zlevel()
	LAZYADD(extra_levels, z2)
	TEST_ASSERT(!R.place_level(z2, 1, 10, oy + 10, "overlapping"), "a placement over another placed level is refused")
	qdel(body)
	TEST_ASSERT(R.unplace_level(z, "test"), "the level is taken out")
	TEST_ASSERT(!R.places(inside), "its cells are no longer the route's")
	TEST_ASSERT_NULL(exterior_route_on(z), "and the level left the route's levels")
	TEST_ASSERT_NULL(R.owner_turf(10, 60 + oy, 1), "a canonical cell deep inside it has no live turf now (no page leased there)")
	var/turf/shadowed = R.owner_turf(10, 2 + oy, 1)
	TEST_ASSERT(shadowed && shadowed.z != z, "its first row's cells belong to the page the body walked onto (it overlapped them while the level was placed)")
	for(var/i in 0 to length(frames) / EXTERIOR_FRAME_STRIDE - 1)
		TEST_ASSERT(frames[i * EXTERIOR_FRAME_STRIDE + 1] != z, "no frame row names it")

/// An expedition station's decks are placed in the station's exterior space when its decks are joined (link_station_decks()), deck d on route
/// deck d in the row east of the station, and taken out when they are parted (unlink_station_decks()); up and down keep the station's own links.
/datum/unit_test/exterior/expedition_station_placed_beside_the_route/Run()
	var/datum/exterior_route/R = begin_route(deck_count = 2)
	TEST_ASSERT_NOTNULL(R, "the route starts with two decks")
	var/lower = using_map.get_empty_zlevel()
	var/upper = using_map.get_empty_zlevel()
	LAZYADD(extra_levels, lower)
	LAZYADD(extra_levels, upper)
	var/datum/expedition_station/station = allocate(/datum/expedition_station)
	station.serial = "test"
	station.levels = list(lower, upper)
	var/list/expected /*: list(num) */ = R.site_offset()
	TEST_ASSERT_EQUAL(expected[1], world.maxx - 2 + R.page_size, "the first site sits one level's width and one page east")
	TEST_ASSERT(SSexpedition.link_station_decks(station), "the decks are joined")
	TEST_ASSERT(R.fixed_level(lower) && R.fixed_level(upper), "both decks are placed")
	var/list/c /*: list(num) */ = R.canonical_of(locate(10, 10, upper))
	TEST_ASSERT_EQUAL(c[1], 10 + expected[1], "the upper deck's cells are offset east")
	TEST_ASSERT_EQUAL(c[3], 2, "on route deck 2")
	TEST_ASSERT_EQUAL(GetAbove(locate(10, 10, lower)), locate(10, 10, upper), "up from the lower deck is still the station's own link")
	var/list/next /*: list(num) */ = R.site_offset()
	TEST_ASSERT_EQUAL(next[1], 2 * expected[1], "the next site goes one place further east")
	SSexpedition.unlink_station_decks(station.levels, "test")
	station.linked = FALSE
	TEST_ASSERT(!R.fixed_level(lower) && !R.fixed_level(upper), "parted decks leave the route's space")
	TEST_ASSERT_NULL(exterior_route_on(lower), "the lower deck is no route level")
	TEST_ASSERT_NULL(exterior_route_on(upper), "nor the upper")
