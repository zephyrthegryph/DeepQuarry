// The world wave of the right-click menu removal (machines, structures, turfs, containers): each family's ops reached by an input of their own
// instead of the popup. One representative per family: a machine's eject on Alt-click and on the eject key, a machine's toggle on Alt-click, the
// second action of a type with several (in the Inspect tab's actions), getting into a machine by dragging yourself onto it and out by moving, a
// table flipped by Alt + right click, a container emptied by its grid window's button, a wall climbed by dragging yourself onto it.
// The harness is /datum/unit_test/dq_menu_removal (dq_menu_removal_engine_tests.dm).

/// An Alt-click on a DNA scanner lets its occupant out; the eject key does the same on a cryopod.
/datum/unit_test/dq_menu_removal/machine_eject_alt_and_key

/datum/unit_test/dq_menu_removal/machine_eject_alt_and_key/run_gate()
	var/turf/T = dq_containment_floor()
	var/turf/next = get_step(T, EAST)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/patient = allocate(/mob/living/carbon/human, next)
	var/obj/machinery/dna_scannernew/scanner = allocate(/obj/machinery/dna_scannernew, next)
	scanner.put_in(patient)
	TEST_ASSERT_EQUAL(patient.loc, scanner, "the patient lies in the scanner")
	var/datum/op_result/result = test_click(user, scanner, null, GESTURE_ALT)
	TEST_ASSERT_EQUAL(result?.key, "dna_scannernew_eject_effect", "the Alt-click is the scanner's eject: [explain_click(user, scanner, null, GESTURE_ALT)]")
	TEST_ASSERT_EQUAL(patient.loc, next, "and the patient is out on its tile")
	var/list/eject_row = dq_inspect_row(inspect_action_rows(user, scanner), "dna_scannernew_eject_effect")
	TEST_ASSERT(eject_row && ("Alt-click" in eject_row["keys"]), "the Actions list names the Alt-click: [json_encode(eject_row)]")

	var/obj/machinery/cryopod/pod = allocate(/obj/machinery/cryopod, next)
	TEST_ASSERT(move_into(pod, OCCUPANT_SLOT_CRYOPOD, patient), "the patient is put in the cryopod")
	TEST_ASSERT(try_interaction_category(user, pod, INTERACTION_CAT_EJECT), "the eject key runs an op on the pod")
	TEST_ASSERT_NULL(pod.slot_item(OCCUPANT_SLOT_CRYOPOD), "the pod is empty")
	TEST_ASSERT_EQUAL(patient.loc, next, "and the patient stands beside it")

/// An Alt-click toggles a machine's one mode: an IV drip's injecting or drawing.
/datum/unit_test/dq_menu_removal/machine_toggle_alt

/datum/unit_test/dq_menu_removal/machine_toggle_alt/run_gate()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/iv_drip/drip = allocate(/obj/machinery/iv_drip, get_step(T, EAST))
	var/was = !!drip.mode
	var/datum/op_result/result = test_click(user, drip, null, GESTURE_ALT)
	TEST_ASSERT_EQUAL(result?.key, "iv_drip_toggle_mode", "the Alt-click is the mode toggle: [explain_click(user, drip, null, GESTURE_ALT)]")
	TEST_ASSERT_EQUAL(!!drip.mode, !was, "the mode switched")
	TEST_ASSERT(try_interaction_category(user, drip, INTERACTION_CAT_TOGGLE), "the toggle key reaches it too")
	TEST_ASSERT_EQUAL(!!drip.mode, was, "and switched it back")

/// A type with two actions answers the Alt-click with its common one (a medical stand's IV mode); the other (its transfer amount) is a row of the
/// Inspect tab's actions, with no window of its own to go to.
/datum/unit_test/dq_menu_removal/multi_candidate_secondary

/datum/unit_test/dq_menu_removal/multi_candidate_secondary/run_gate()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/structure/medical_stand/stand = allocate(/obj/structure/medical_stand, get_step(T, EAST))
	var/was = stand.mode
	var/datum/op_result/result = test_click(user, stand, null, GESTURE_ALT)
	TEST_ASSERT_EQUAL(result?.key, "toggle_iv_mode", "the Alt-click toggles the IV mode: [explain_click(user, stand, null, GESTURE_ALT)]")
	TEST_ASSERT_EQUAL(!!stand.mode, !was, "the mode switched")
	var/list/rows = inspect_action_rows(user, stand)
	var/list/transfer = dq_inspect_row(rows, "set_iv_transfer")
	TEST_ASSERT(transfer && transfer["enabled"], "the transfer amount is an Inspect action: [json_encode(rows)]")
	TEST_ASSERT(!("Alt-click" in transfer["keys"]), "and the Alt-click is not its")

/// Dragging yourself onto a cryopod gets you in (after its wait); pressing a direction inside gets you out.
/datum/unit_test/dq_menu_removal/drag_into_cryopod

/datum/unit_test/dq_menu_removal/drag_into_cryopod/run_gate()
	var/turf/T = dq_containment_floor()
	var/turf/next = get_step(T, EAST)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/cryopod/pod = allocate(/obj/machinery/cryopod, next)
	test_drag(user, user, pod)
	test_time(3 SECONDS)
	TEST_ASSERT_EQUAL(pod.slot_item(OCCUPANT_SLOT_CRYOPOD), user, "the one who dragged themselves onto the pod is inside it")
	pod.relaymove(user, WEST)
	TEST_ASSERT_NULL(pod.slot_item(OCCUPANT_SLOT_CRYOPOD), "moving gets them out")
	TEST_ASSERT_EQUAL(user.loc, next, "onto the pod's tile")

/// Alt + right click flips a table over (putting it back stays an Inspect action).
/datum/unit_test/dq_menu_removal/table_flip_alt_right

/datum/unit_test/dq_menu_removal/table_flip_alt_right/run_gate()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/structure/table/steel/table = allocate(/obj/structure/table/steel, get_step(T, EAST)) // a sturdy one: a standard table can break when flipped (take_damage in flip())
	TEST_ASSERT_EQUAL(table.flipped, 0, "the table stands")
	var/datum/op_result/result = test_click(user, table, null, GESTURE_ALT_RIGHT)
	TEST_ASSERT_EQUAL(result?.key, "flip", "the Alt + right click flips it: [explain_click(user, table, null, GESTURE_ALT_RIGHT)]")
	TEST_ASSERT_EQUAL(table.flipped, 1, "it lies on its side")
	// the same gesture on the flipped table puts it back (put_back's own input; the Inspect tab is not its only home)
	TEST_ASSERT(!QDELETED(table), "the flipped table is still there (integrity [table.get_integrity()] of [table.max_integrity], at [table.loc], user at [user.loc])")
	if(QDELETED(table))
		return
	var/datum/op_result/back = test_click(user, table, null, GESTURE_ALT_RIGHT)
	TEST_ASSERT_EQUAL(back?.key, "put_back", "the Alt + right click on a flipped table puts it back: [explain_click(user, table, null, GESTURE_ALT_RIGHT)]")
	TEST_ASSERT_EQUAL(table.flipped, 0, "it stands again")

/// A carried bag's grid window has an Empty button (and a Gather one): pressing it dumps what the bag holds on the floor.
/datum/unit_test/dq_menu_removal/container_empty_button

/datum/unit_test/dq_menu_removal/container_empty_button/run_gate()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/bag/bag = allocate(/obj/item/storage/bag, T)
	var/obj/item/rod = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(user.put_in_active_hand(bag), "the user holds the bag")
	TEST_ASSERT(move_into(bag, CONTAINER_SLOT_STORAGE, rod), "a small thing goes in the bag")
	TEST_ASSERT(cell_grid_show(bag, user), "the bag's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(bag, user)
	var/atom/movable/screen/grid_button/empty_button = null
	var/list/keys = list()
	for(var/atom/movable/screen/grid_button/B as anything in V.buttons)
		keys += B.op_key
		if(B.op_key == "storage.empty")
			empty_button = B
	TEST_ASSERT_NOTNULL(empty_button, "the window has an Empty button: [json_encode(keys)]")
	TEST_ASSERT("storage.gather_mode" in keys, "and a Gather one: [json_encode(keys)]")
	TEST_ASSERT_NOTNULL(empty_button?.screen_loc, "laid out beside the close button")
	input_dispatch(empty_button, user, INPUT_CLICK_ON, "left=1;icon-x=16;icon-y=16")
	TEST_ASSERT_EQUAL(rod.loc, T, "pressing it empties the bag onto the floor")

/// Dragging yourself onto a climbable wall climbs it (the turf's crawl does not take that drag).
/datum/unit_test/dq_menu_removal/wall_climb_drag

/datum/unit_test/dq_menu_removal/wall_climb_drag/run_gate()
	var/turf/T = dq_containment_floor()
	var/turf/simulated/wall = get_step(T, EAST)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(istype(wall), "the tile beside is simulated")
	if(!wall.climbable)
		wall.toggle_climbability()
	TEST_ASSERT(assert_resolves(user, wall, user, GESTURE_DRAG, "climb_wall"), "a drag of yourself onto a climbable wall climbs it: [explain_click(user, wall, user, GESTURE_DRAG)]")
	wall.toggle_climbability()
	TEST_ASSERT(!assert_resolves(user, wall, user, GESTURE_DRAG, "climb_wall"), "on an unclimbable one it does not")
