// A trolley carries a machine inside it (shown as an overlay) and anything else on its turf; both load and unload. The machine used to be
// held through a dummy datum that the vehicle's /atom/movable `load` refused, so loading a machine always failed.

/datum/unit_test/vehicle_trolley_load
	abstract_type = /datum/unit_test/vehicle_trolley_load
	/// The trolley under test.
	var/trolley_type = /obj/vehicle/train/trolley

/datum/unit_test/vehicle_trolley_load/Run()
	var/turf/T = test_floor()
	var/obj/vehicle/train/V = allocate(trolley_type, T)
	var/obj/machinery/sleeper/M = allocate(/obj/machinery/sleeper, T)
	M.set_anchored(FALSE)
	TEST_ASSERT(V.load(M), "[trolley_type] did not take an unanchored machine")
	TEST_ASSERT_EQUAL(V.load, M, "the machine is the load")
	TEST_ASSERT_EQUAL(M.loc, V, "a loaded machine sits inside the trolley")
	V.Move(get_step(V, EAST))
	TEST_ASSERT_EQUAL(M.loc, V, "a move leaves the machine inside the trolley")
	V.unload()
	TEST_ASSERT_NULL(V.load, "unloading empties the trolley")
	TEST_ASSERT(isturf(M.loc), "the unloaded machine is on a turf")
	TEST_ASSERT(!M.anchored, "the unloaded machine is not anchored")

	var/obj/structure/closet/crate/C = allocate(/obj/structure/closet/crate, get_turf(V))
	TEST_ASSERT(V.load(C), "[trolley_type] did not take a crate")
	TEST_ASSERT_EQUAL(V.load, C, "the crate is the load")
	TEST_ASSERT_EQUAL(C.loc, V.loc, "a loaded crate sits on the trolley's turf")
	V.unload()
	TEST_ASSERT_NULL(V.load, "unloading the crate empties the trolley")
	TEST_ASSERT(!C.anchored, "the unloaded crate is not anchored")

/datum/unit_test/vehicle_trolley_load/cargo
	trolley_type = /obj/vehicle/train/trolley

/datum/unit_test/vehicle_trolley_load/rover
	trolley_type = /obj/vehicle/train/rover/trolley
