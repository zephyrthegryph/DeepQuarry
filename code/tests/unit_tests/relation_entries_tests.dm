// The relations the machinery files declare in CAPABILITIES (ref_one / ref_many by id, links for a pair), proven one at a time: the
// holder finds its targets by id when both exist, a pair writes both sides, and either end dying clears the other.

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/obj/machinery/button/remote/airlock/fixture_keyed_button
	id = "keyed_airlock"

/obj/machinery/door/airlock/fixture_keyed_button
	id_tag = "keyed_airlock"

/obj/machinery/button/remote/shields/fixture_keyed_button
	id = "keyed_shield"

/obj/machinery/shield_gen/fixture_keyed_button
	id = "keyed_shield"

/obj/machinery/button/doorbell/fixture_keyed_button
	id = "keyed_bell"

/obj/machinery/doorbell_chime/fixture_keyed_button
	id_tag = "keyed_bell"

/obj/machinery/button/flasher/fixture_keyed_button
	id = "keyed_flash"

/obj/machinery/flasher/fixture_keyed_button
	id = "keyed_flash"

/obj/machinery/button/holosign/fixture_keyed_button
	id = "keyed_holo"

/obj/machinery/holosign/fixture_keyed_button
	id = "keyed_holo"

/obj/machinery/button/neonsign/fixture_keyed_button
	id = "keyed_neon"

/obj/machinery/neonsign/fixture_keyed_button
	id = "keyed_neon"

/obj/machinery/button/ignition/fixture_keyed_button
	id = "keyed_ignite"

/obj/machinery/sparker/fixture_keyed_button
	id = "keyed_ignite"

/obj/machinery/igniter/fixture_keyed_button
	id = "keyed_ignite"

/obj/machinery/computer/pod/fixture_keyed_button
	id = "keyed_pod"

/obj/machinery/mass_driver/fixture_keyed_button
	id = "keyed_pod"

/obj/machinery/door/blast/fixture_keyed_button
	id = "keyed_pod"

/datum/unit_test/proc/keyed_found(list/held, datum/target, what as text) as null
	TEST_ASSERT_EQUAL(length(held), 1, "[what]: the holder found one target by id")
	TEST_ASSERT_EQUAL(held[1], target, "[what]: and it is the one with the same id")

/// A remote button finds the airlock whose id_tag is its id, and the shield generator whose id is its id.
/datum/unit_test/relation_keyed_remote_buttons

/datum/unit_test/relation_keyed_remote_buttons/Run()
	var/turf/floor = test_floor()
	var/obj/machinery/button/remote/airlock/fixture_keyed_button/button = allocate(/obj/machinery/button/remote/airlock/fixture_keyed_button, floor)
	var/obj/machinery/door/airlock/fixture_keyed_button/door = allocate(/obj/machinery/door/airlock/fixture_keyed_button, floor)
	keyed_found(button.controlled_airlocks, door, "airlock button")
	qdel(door)
	TEST_ASSERT_EQUAL(length(button.controlled_airlocks), 0, "a deleted airlock leaves the button")
	var/obj/machinery/button/remote/shields/fixture_keyed_button/shield_button = allocate(/obj/machinery/button/remote/shields/fixture_keyed_button, floor)
	var/obj/machinery/shield_gen/fixture_keyed_button/gen = allocate(/obj/machinery/shield_gen/fixture_keyed_button, floor)
	keyed_found(shield_button.controlled_shields, gen, "shield button")

/// The id-keyed buttons of the signs, the flasher, the doorbell and the igniters.
/datum/unit_test/relation_keyed_sign_buttons

/datum/unit_test/relation_keyed_sign_buttons/Run()
	var/turf/floor = test_floor()
	var/obj/machinery/button/doorbell/fixture_keyed_button/bell = allocate(/obj/machinery/button/doorbell/fixture_keyed_button, floor)
	var/obj/machinery/doorbell_chime/fixture_keyed_button/chime = allocate(/obj/machinery/doorbell_chime/fixture_keyed_button, floor)
	keyed_found(bell.chimes, chime, "doorbell")
	var/obj/machinery/button/flasher/fixture_keyed_button/flash_button = allocate(/obj/machinery/button/flasher/fixture_keyed_button, floor)
	var/obj/machinery/flasher/fixture_keyed_button/flasher = allocate(/obj/machinery/flasher/fixture_keyed_button, floor)
	keyed_found(flash_button.controlled_flashers, flasher, "flasher")
	var/obj/machinery/button/holosign/fixture_keyed_button/holo_button = allocate(/obj/machinery/button/holosign/fixture_keyed_button, floor)
	var/obj/machinery/holosign/fixture_keyed_button/holo = allocate(/obj/machinery/holosign/fixture_keyed_button, floor)
	keyed_found(holo_button.controlled_signs, holo, "holosign")
	var/obj/machinery/button/neonsign/fixture_keyed_button/neon_button = allocate(/obj/machinery/button/neonsign/fixture_keyed_button, floor)
	var/obj/machinery/neonsign/fixture_keyed_button/neon = allocate(/obj/machinery/neonsign/fixture_keyed_button, floor)
	keyed_found(neon_button.controlled_signs, neon, "neon sign")
	var/obj/machinery/button/ignition/fixture_keyed_button/ignition = allocate(/obj/machinery/button/ignition/fixture_keyed_button, floor)
	var/obj/machinery/sparker/fixture_keyed_button/sparker = allocate(/obj/machinery/sparker/fixture_keyed_button, floor)
	var/obj/machinery/igniter/fixture_keyed_button/igniter = allocate(/obj/machinery/igniter/fixture_keyed_button, floor)
	keyed_found(ignition.controlled_sparkers, sparker, "sparker")
	keyed_found(ignition.controlled_igniters, igniter, "igniter")

/// The pod computer finds its mass driver (one) and its blast doors and drivers (many) by id.
/datum/unit_test/relation_keyed_pod_computer

/datum/unit_test/relation_keyed_pod_computer/Run()
	var/turf/floor = test_floor()
	var/obj/machinery/computer/pod/fixture_keyed_button/computer = allocate(/obj/machinery/computer/pod/fixture_keyed_button, floor)
	var/obj/machinery/mass_driver/fixture_keyed_button/driver = allocate(/obj/machinery/mass_driver/fixture_keyed_button, floor)
	var/obj/machinery/door/blast/fixture_keyed_button/door = allocate(/obj/machinery/door/blast/fixture_keyed_button, floor)
	TEST_ASSERT_EQUAL(computer.connected, driver, "the computer's one driver is the one with its id")
	keyed_found(computer.pod_drivers, driver, "pod drivers")
	keyed_found(computer.pod_doors, door, "pod doors")
	qdel(driver)
	TEST_ASSERT_NULL(computer.connected, "a deleted driver leaves the computer")
	TEST_ASSERT_EQUAL(length(computer.pod_drivers), 0, "and its list")

/// A pair writes both sides and a deleted end clears the other.
/datum/unit_test/relation_links_pairs

/datum/unit_test/relation_links_pairs/Run()
	var/turf/floor = test_floor()
	var/obj/machinery/clonepod/pod = allocate(/obj/machinery/clonepod, floor)
	var/obj/machinery/computer/cloning/console = allocate(/obj/machinery/computer/cloning, floor)
	rel_set(pod, nameof(pod.connected), console)
	TEST_ASSERT(pod in console.pods, "a pod linked to a cloning console is one of its pods")
	qdel(console)
	TEST_ASSERT_NULL(pod.connected, "a deleted console leaves the pod")

	var/obj/machinery/optable/table = allocate(/obj/machinery/optable, floor)
	var/obj/machinery/computer/operating/operating = allocate(/obj/machinery/computer/operating, floor)
	rel_set(operating, nameof(operating.table), table)
	TEST_ASSERT_EQUAL(table.computer, operating, "the table names its computer back")
	qdel(table)
	TEST_ASSERT_NULL(operating.table, "a deleted table leaves the computer")

	var/obj/structure/cable/cable = allocate(/obj/structure/cable, floor)
	var/datum/material_power_overlay/overlay = new
	rel_set(cable, nameof(cable.material_overlay), overlay)
	TEST_ASSERT(cable in overlay.cables, "the overlay lists the cable")
	rel_set(cable, nameof(cable.material_overlay), null)
	TEST_ASSERT(!(cable in overlay.cables), "unlinking the cable takes it off the overlay")
	qdel(overlay)

/// A devour waits out the swallow time as an op on the prey: nothing happens before it ends, the prey is in the belly at the end, and the
/// prey leaving ends it.
/datum/unit_test/vore_devour_is_an_op_with_a_wait

/datum/unit_test/vore_devour_is_an_op_with_a_wait/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	var/list/pair = vore_test_pair()
	var/mob/living/carbon/human/pred = pair[1]
	var/mob/living/carbon/human/prey = pair[2]
	var/obj/belly/belly = pred.vore_organs[1]
	TEST_ASSERT(attempt_to_devour_prey(pred, prey, pred, belly, 3 SECONDS), "the devour starts")
	TEST_ASSERT_NOTNULL(op_pending_of(pred), "the swallow is a pending op of the pred")
	test_time(2 SECONDS)
	TEST_ASSERT(prey.loc != belly, "the prey is not eaten before the swallow time")
	test_time(1.5 SECONDS)
	TEST_ASSERT_EQUAL(prey.loc, belly, "the prey is in the belly when the time is up")
	TEST_ASSERT_NULL(op_pending_of(pred), "and nothing is left pending")
	belly.release_all_contents(TRUE, TRUE)

	TEST_ASSERT(attempt_to_devour_prey(pred, prey, pred, belly, 3 SECONDS), "a second devour starts")
	prey.forceMove(get_step(pred, pred.dir) || pred.loc)
	prey.forceMove(locate(pred.x + 1, pred.y, pred.z))
	test_time(4 SECONDS)
	TEST_ASSERT(prey.loc != belly, "a prey that left the pred's reach is not eaten")

/// The `by =` pin (relations proposal D4): a keyed relation links whichever end materializes second, re-links when either end's id is
/// written through keyed_set_id(), and clears when the target is deleted.
/datum/unit_test/relation_keyed_by_pin

/datum/unit_test/relation_keyed_by_pin/Run()
	var/turf/floor = test_floor()
	// The target first, then the holder: the holder's materialize finds it.
	var/obj/machinery/mass_driver/fixture_keyed_button/driver = allocate(/obj/machinery/mass_driver/fixture_keyed_button, floor)
	var/obj/machinery/computer/pod/fixture_keyed_button/computer = allocate(/obj/machinery/computer/pod/fixture_keyed_button, floor)
	TEST_ASSERT_EQUAL(computer.connected, driver, "a holder made after its target links on materialize")
	// The target's id changes: it leaves the holder.
	keyed_set_id(driver, nameof(driver.id), "keyed_pod_other")
	TEST_ASSERT_NULL(computer.connected, "a target whose id changed leaves the holder")
	TEST_ASSERT(!(driver in computer.pod_drivers), "and the holder's list")
	// The holder's id follows: it links again.
	keyed_set_id(computer, nameof(computer.id), "keyed_pod_other")
	TEST_ASSERT_EQUAL(computer.connected, driver, "a holder whose id changed to the target's links to it")
	TEST_ASSERT(driver in computer.pod_drivers, "and lists it")
	// The target dies: the holder clears.
	qdel(driver)
	TEST_ASSERT_NULL(computer.connected, "a deleted target leaves the holder")
	TEST_ASSERT_EQUAL(length(computer.pod_drivers), 0, "and its list")

#endif
