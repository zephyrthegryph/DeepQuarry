// A player-built ship (code/content/shuttles/cutter.dm) docks at a real generated station through the generic grid
// route and dock transaction, undocks, and is an occupant of the station's lifecycle: release_site()
// (code/content/expedition/api.dm) never retires the station under it. local_grids.md, "Dock transaction and services".
// The berth and lifecycle tests run on DreamDaemon; the flown dock needs the native frame (RustyDream, shuttle-grids=1).

/// A stand-in hull for the berth and lifecycle checks: never commissioned, its deck is a fixed block of turfs.
/datum/shuttle/constructed/test_stand_in
	name = "Test stand-in cutter"
	/// The turfs the stand-in deck is made of; the first is its origin.
	var/list/deck //: list(/turf)

/datum/shuttle/constructed/test_stand_in/hull_turfs()
	return deck.Copy()

/datum/shuttle/constructed/test_stand_in/interior_origin()
	return deck[1]

/// A `w` x `h` stand-in deck with its origin at (x, y, z).
/proc/test_stand_in_cutter(x as num, y as num, z as num, w as num, h as num) as /datum/shuttle/constructed/test_stand_in
	var/datum/shuttle/constructed/test_stand_in/S = new("Test stand-in cutter [REF(locate(x, y, z))]")
	S.deck = list()
	for(var/turf/T as anything in block(locate(x, y, z), locate(x + w - 1, y + h - 1, z)))
		S.deck += T
	S.deck -= locate(x, y, z)
	S.deck.Insert(1, locate(x, y, z))
	return S

/// Waits (real time) until `S` reaches dock state `state` or `limit_ds` passes. TRUE when it did.
/datum/unit_test/proc/await_cutter_state(datum/shuttle/constructed/S, state as text, limit_ds as num) as num
	var/waited = 0
	while(S.dock_state != state && waited < limit_ds)
		sleep(1)
		waited++
	log_test("CUTTER [S.name] state [S.dock_state] (wanted [state]) after [waited / 10] s: [S.report]")
	return S.dock_state == state

/// The smallest generated port gives a player-built hull a berth: its edge meets the outer door, the whole
/// footprint is clear and a lane leads straight out of it.
/datum/unit_test/cutter_station_berth
	timeout = 300

/datum/unit_test/cutter_station_berth/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/power, EXP_DIFF_LOW, 6262)
	release_site_at_teardown(site, "cutter berth test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	var/turf/pier = site.port_pad("outer")
	var/turf/entry = site.port_pad("entry")
	TEST_ASSERT(pier && entry, "The port has no outer door or entry pad")
	var/datum/shuttle/constructed/test_stand_in/S = test_stand_in_cutter(3, 3, 1, 3, 4)
	own(S)
	var/list/hull = S.hull_turfs()
	var/refusal = S.berth_refusal(site, hull)
	TEST_ASSERT_NULL(refusal, "A 3x4 hull has no berth at [site.name]: [refusal]")
	var/turf/target = site.berth_origin(S)
	var/outward = S.berth_outward(site)
	TEST_ASSERT(outward in GLOB.cardinal, "The port faces no cardinal lane ([outward])")
	var/turf/edge = get_step(pier, outward)
	var/turf/origin = S.interior_origin()
	var/touching = FALSE
	for(var/turf/T as anything in hull)
		var/turf/placed = locate(target.x + T.x - origin.x, target.y + T.y - origin.y, target.z)
		TEST_ASSERT(istype(placed, /turf/space), "The berth footprint covers [placed?.type] at [COORD(placed)]")
		if(placed == edge)
			touching = TRUE
	TEST_ASSERT(touching, "No hull cell meets the outer door at [COORD(pier)] across its face")
	var/reach = S.berth_lane(site, hull)
	TEST_ASSERT(reach >= 1 && reach <= CUTTER_APPROACH_TILES, "The approach lane is [reach] tiles")
	log_test("CUTTER berth at [site.name]: origin [COORD(target)], outer door [COORD(pier)] facing [dir2text(outward)], lane [reach] tiles")

/// A docked ship is an occupant: an unforced release is refused, a forced one starts its undocking and is
/// refused too, and neither touches the ship. Once it has left, the station is released.
/datum/unit_test/cutter_station_release_waits_for_docked_ship
	timeout = 300

/datum/unit_test/cutter_station_release_waits_for_docked_ship/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/power, EXP_DIFF_LOW, 6262)
	release_site_at_teardown(site, "cutter release test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	var/datum/shuttle/constructed/test_stand_in/S = test_stand_in_cutter(3, 3, 1, 3, 4)
	own(S)
	SSshuttles.register_shuttle(S)
	S.registered = TRUE
	defer_cleanup(SSshuttles, TYPE_PROC_REF(/datum/system/shuttles, unregister_shuttle), S)
	// Docked as finish_leg() leaves it, without the native frame: this checks the lifecycle, not the flight.
	S.dock_state = CUTTER_DOCKED
	rel_set(S, nameof(S.dock_site), site)
	rel_set(S, nameof(S.dock_turf), site.berth_origin(S))
	var/list/found = grid_ships_docked_on(site.deck_levels || list(site.z_level))
	TEST_ASSERT(length(found) == 1 && found[1] == S, "The docked ship is not found on the station ([length(found)] found)")
	var/datum/expedition_station/station = SSexpedition.station_of_level(site.z_level)
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: docked ship"), "A release went ahead with a ship docked")
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: forced, docked ship", TRUE), "A forced release went ahead with a ship docked")
	TEST_ASSERT(!QDELETED(S), "A release deleted the docked ship")
	TEST_ASSERT_EQUAL(S.dock_state, CUTTER_DOCKED, "An undocking that cannot fly changed the ship's state")
	TEST_ASSERT_EQUAL(S.dock_site, site, "A refused release dropped the ship's station")
	TEST_ASSERT_EQUAL(station?.state, EXP_STATION_ACTIVE, "A refused release changed the station's state")
	TEST_ASSERT_EQUAL(SSexpedition.site_on_level(site.z_level), site, "A refused release unregistered the deck")
	// The ship has left (arrived_home() clears these): the station is released.
	S.dock_state = CUTTER_FREE
	rel_clear(S, nameof(S.dock_site))
	rel_clear(S, nameof(S.dock_turf))
	TEST_ASSERT(SSexpedition.release_site(site, "unit test: ship gone"), "The station was not released once the ship left")
	TEST_ASSERT(!QDELETED(S), "The release deleted the departed ship")
	TEST_ASSERT(await_station_reclaimed(station), "The released station was not reclaimed")

/// The flown dock on the native frame: a 3x3 cutter commissioned in space docks at the smallest generated port
/// through the generic route, its faces meet the station's, a release waits for it, it undocks home, and the
/// station is released. Needs RustyDream with shuttle-grids=1 (or merchant-grid=1); elsewhere it logs and passes.
/datum/unit_test/cutter_station_dock_flown
	timeout = 540

/datum/unit_test/cutter_station_dock_flown/Run()
	if(!SHUTTLE_GRIDS_ENABLED)
		log_test("CUTTER skipped: no native grid (shuttle-grids=[world.params[SHUTTLE_GRID_PARAMETER]])")
		return
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/power, EXP_DIFF_LOW, 6262)
	release_site_at_teardown(site, "cutter flown dock test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	TEST_ASSERT_NOTNULL(site.landing_waypoint, "The station has no berth")
	// A 3x3 deck in open space on the station's level, with an aft nozzle.
	var/turf/home = locate(4, 4, site.z_level)
	for(var/turf/T as anything in block(locate(4, 4, site.z_level), locate(6, 6, site.z_level)))
		TEST_ASSERT(istype(T, /turf/space) && istype(get_area(T), /area/space), "The cutter's home at [COORD(T)] is not open space")
		T.ChangeTurf(/turf/simulated/floor/plating)
	home = locate(4, 4, site.z_level)
	new /obj/structure/shuttle/engine/propulsion/vector(locate(5, 4, site.z_level))
	var/datum/shuttle/constructed/S = new("Test cutter [REF(home)]")
	TEST_ASSERT(S.commission(home), "The cutter was not commissioned")
	TEST_ASSERT_EQUAL(length(S.hull_turfs()), 9, "The commissioned deck")
	var/list/hull_before = S.hull_turfs()
	TEST_ASSERT(S.plot(site.flight_destination_id), "The cutter could not plot the station: [S.report]")
	TEST_ASSERT(await_cutter_state(S, CUTTER_DOCKED, 600), "The cutter did not dock: [S.report]")
	var/turf/target = S.dock_turf
	TEST_ASSERT_EQUAL(target, site.berth_origin(S), "The cutter docked away from the station's berth")
	TEST_ASSERT_EQUAL(S.berth?.destination()?.expedition(), site, "The stay holds no lease on the station")
	TEST_ASSERT(site.has_travel_lease(), "The station is not leased while the ship is docked")
	// Both faces: the hull cell on the outer door's lane and the door are neighbours in both directions.
	var/turf/pier = site.port_pad("outer")
	var/outward = S.berth_outward(site)
	var/turf/origin = S.interior_origin()
	var/turf/edge = get_step(pier, outward)
	var/turf/contact
	for(var/turf/T as anything in S.hull_turfs())
		if(T.x - origin.x == edge.x - target.x && T.y - origin.y == edge.y - target.y)
			contact = T
	TEST_ASSERT_NOTNULL(contact, "No hull cell sits on the outer door's lane")
	TEST_ASSERT(contact.Adjacent(pier) && pier.Adjacent(contact), "The docked faces do not meet both ways ([COORD(contact)] and [COORD(pier)])")
	log_test("CUTTER docked at [site.name] berth [COORD(target)]; contact [COORD(contact)] meets [pier.type] at [COORD(pier)]")
	// A docked ship is an occupant: the station waits for it.
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: docked"), "A release went ahead with the ship docked")
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: forced, docked", TRUE), "A forced release went ahead with the ship docked")
	TEST_ASSERT(!QDELETED(S), "A release deleted the docked ship")
	TEST_ASSERT(S.dock_state == CUTTER_UNDOCKING || S.dock_state == CUTTER_FREE, "A forced release did not undock the ship ([S.dock_state])")
	TEST_ASSERT(await_cutter_state(S, CUTTER_FREE, 600), "The cutter did not return home: [S.report]")
	var/list/hull_after = S.hull_turfs()
	TEST_ASSERT(length(hull_after) == length(hull_before) && !length(hull_after - hull_before), "The deck changed on the round trip")
	TEST_ASSERT_NULL(S.berth, "The ship kept the station's lease after leaving")
	TEST_ASSERT(SSexpedition.release_site(site, "unit test: ship gone"), "The station was not released once the ship left")
	TEST_ASSERT(!QDELETED(S), "The release deleted the departed ship")
	qdel(S, TRUE)
