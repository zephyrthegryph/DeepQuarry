// Rigid assemblies on the DM side (code/content/shuttles/cutter.dm, runtime/docs/flight_contract.md "Rigid assemblies"):
// the helm's Dock command locks a free ship to the one its hull touches (grid_lock), Return releases it (grid_unlock),
// and every refusal is the helm op's requirement reason. The flown half needs RustyDream with shuttle-grids=1.

/// Without the native frame the lock and release commands are refused by their requirement, with a reason, and change nothing.
/datum/unit_test/cutter_lock_refusals
	timeout = 60

/datum/unit_test/cutter_lock_refusals/Run()
	if(SHUTTLE_GRIDS_ENABLED)
		log_test("CUTTER_LOCK refusal test skipped: the native grid is on (cutter_lock_flown covers it)")
		return
	var/datum/shuttle/constructed/test_stand_in/S = test_stand_in_cutter(3, 3, 1, 2, 2)
	own(S)
	TEST_ASSERT_EQUAL(S.lock_refusal(), "No native grid.", "Lock refusal without the native frame")
	TEST_ASSERT_EQUAL(S.unlock_refusal(), "No native grid.", "Release refusal without the native frame")
	TEST_ASSERT(!S.lock_to_mate(), "A lock went ahead with no ship alongside")
	TEST_ASSERT(S.unlock_from_parent("unit test"), "Releasing an unlocked ship is not a no-op")
	TEST_ASSERT_EQUAL(S.dock_state, CUTTER_FREE, "A refused lock changed the dock state")
	TEST_ASSERT_EQUAL(length(S.assembly_mates()), 0, "An unregistered ship has assembly mates")

/// Two cutters commissioned apart in open space; the second is jumped flush against the first's east face, its
/// helm's Dock locks it on (its root is the first), the assembly refuses a station dock as a whole, Return releases it.
/datum/unit_test/cutter_lock_flown
	timeout = 300

/datum/unit_test/cutter_lock_flown/Run()
	if(!SHUTTLE_GRIDS_ENABLED)
		log_test("CUTTER_LOCK skipped: no native grid (shuttle-grids=[world.params[SHUTTLE_GRID_PARAMETER]])")
		return
	var/z = run_loc_floor_bottom_left.z
	var/datum/shuttle/constructed/parent = cutter_lock_deck(4, 4, z, "Test lock parent")
	var/datum/shuttle/constructed/child = cutter_lock_deck(12, 4, z, "Test lock child")
	TEST_ASSERT(parent && child, "The decks were not commissioned")
	// Flush against the parent's east face: the child's origin one tile east of the parent's 2x2 deck.
	var/turf/target = locate(6, 4, z)
	TEST_ASSERT(flight_grid_jump(ship = child, destination = target), "The child could not be brought alongside")
	test_time(1 SECOND)
	TEST_ASSERT_NULL(child.lock_refusal(), "Lock refused before the call: [child.lock_refusal()]")
	TEST_ASSERT(child.lock_to_mate(), "The native frame refused the lock: [child.report]")
	TEST_ASSERT_EQUAL(flight_grid_root(ship = child), parent, "The child's root after the lock")
	TEST_ASSERT_EQUAL(child.lock_refusal(), "Already locked.", "A locked ship may lock again")
	TEST_ASSERT_NULL(child.unlock_refusal(), "A locked ship cannot release")
	TEST_ASSERT(child in parent.assembly_mates(), "The parent does not list the child")
	TEST_ASSERT_EQUAL(parent.unlock_refusal(), "Not locked.", "The root may release a lock it does not hold")
	TEST_ASSERT(child.unlock_from_parent("unit test"), "The native frame refused the release: [child.report]")
	TEST_ASSERT_EQUAL(flight_grid_root(ship = child), child, "The child's root after the release")
	TEST_ASSERT_EQUAL(length(parent.assembly_mates()), 0, "The parent kept a released mate")

/// A 2x2 plating deck with an aft vector thruster, commissioned as a free cutter. Null when it was not.
/datum/unit_test/proc/cutter_lock_deck(x as num, y as num, z as num, name as text) as /datum/shuttle/constructed
	for(var/turf/T as anything in block(locate(x, y, z), locate(x + 1, y + 1, z)))
		if(!istype(T, /turf/space) || !istype(get_area(T), /area/space))
			log_test("CUTTER_LOCK deck at [COORD(T)] is not open space")
			return null
		T.ChangeTurf(/turf/simulated/floor/plating)
	own(new /obj/structure/shuttle/engine/propulsion/vector(locate(x, y, z)))
	var/datum/shuttle/constructed/S = new("[name] [REF(locate(x, y, z))]")
	if(!S.commission(locate(x, y, z)))
		qdel(S)
		return null
	own(S)
	return S
