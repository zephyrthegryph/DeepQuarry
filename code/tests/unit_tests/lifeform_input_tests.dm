// Input with an actor (code/engine/lifeforms/input.dm): click_on(), drag_onto(), hover(), tooltip() and with_actor(). BYOND's native callbacks are the engine's
// (code/engine/kernel/entry.dm); the test drives them through with_actor(), as a client's input would arrive with its usr.

/obj/item/fixture_input_probe
	name = "input probe"
	var/mob/clicked_by = null
	var/atom/dropped_on = null
	var/mob/dragged_by = null
	var/list/hovers = null
	var/mob/tip_for = null
	var/pokes = 0

CAPABILITIES(/obj/item/fixture_input_probe)
	click_on(PROC_REF(clicked))
	drag_onto(PROC_REF(dragged), onto = /obj/structure)
	hover(PROC_REF(hovered))
	tooltip(PROC_REF(tip))
	op("poke", hand(), label("Poke"), then(PROC_REF(poked)))

/obj/item/fixture_input_probe/proc/clicked(datum/act/input/A) as null
	clicked_by = A.actor

/obj/item/fixture_input_probe/proc/dragged(datum/act/input/A) as null
	dropped_on = A.over
	dragged_by = A.actor

/obj/item/fixture_input_probe/proc/hovered(datum/act/input/A) as null
	LAZYADD(hovers, A.entered)

/obj/item/fixture_input_probe/proc/tip(mob/user) as /list
	tip_for = user
	return list("Probe", "a probe")

/obj/item/fixture_input_probe/proc/poked(datum/act/op/A) as null
	pokes++

/// A click bound to an op key: the click performs the op with the clicking mob as its actor.
/obj/item/fixture_input_probe/op_bound

CAPABILITIES(/obj/item/fixture_input_probe/op_bound)
	click_on("poke")

/obj/structure/fixture_input_target
	name = "input target"

/datum/unit_test/lifeform_input

/datum/unit_test/lifeform_input/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/item/fixture_input_probe/P = allocate(/obj/item/fixture_input_probe, T)
	var/obj/structure/fixture_input_target/target = allocate(/obj/structure/fixture_input_target, T)

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(P, T, null, ""))
	TEST_ASSERT_EQUAL(P.clicked_by, user, "click_on() hands the handler the clicking mob")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_MouseDrop), list(P, target, T, T, null, null, ""))
	TEST_ASSERT_EQUAL(P.dropped_on, target, "drag_onto() hands the handler the drop target")
	TEST_ASSERT_EQUAL(P.dragged_by, user, "and the dragging mob")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_MouseEntered), list(P, T, null, ""))
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_MouseExited), list(P, T, null, ""))
	TEST_ASSERT_EQUAL(jointext(P.hovers, ","), "1,0", "hover() runs on enter and on exit")
	TEST_ASSERT_EQUAL(P.tip_for, user, "tooltip() asks its proc for the hovering mob")
	TEST_ASSERT_NULL(usr, "with_actor() restores the acting mob")

	var/obj/item/fixture_input_probe/op_bound/B = allocate(/obj/item/fixture_input_probe/op_bound, T)
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(B, T, null, ""))
	TEST_ASSERT_EQUAL(B.pokes, 1, "a click bound to an op key performs the op")

/// A click entry its subtype replaces, and a drag watched while it happens (drag_over()).
/obj/item/fixture_input_layer
	name = "input layer"
	var/base_clicks = 0
	var/sub_clicks = 0
	var/atom/dragged_over = null

CAPABILITIES(/obj/item/fixture_input_layer)
	click_on(PROC_REF(base_click))
	drag_over(PROC_REF(drag_watched))

/obj/item/fixture_input_layer/proc/base_click(datum/act/input/A) as null
	base_clicks++

/obj/item/fixture_input_layer/proc/drag_watched(datum/act/input/A) as text
	dragged_over = A.over
	return INPUT_FALLTHROUGH

/obj/item/fixture_input_layer/sub

CAPABILITIES(/obj/item/fixture_input_layer/sub)
	click_on(PROC_REF(sub_click))

/obj/item/fixture_input_layer/sub/proc/sub_click(datum/act/input/A) as text
	sub_clicks++
	return INPUT_FALLTHROUGH

/datum/unit_test/lifeform_input_layers

/datum/unit_test/lifeform_input_layers/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/item/fixture_input_layer/sub/S = allocate(/obj/item/fixture_input_layer/sub, T)
	var/obj/structure/fixture_input_target/target = allocate(/obj/structure/fixture_input_target, T)

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(S, T, null, ""))
	TEST_ASSERT_EQUAL(S.sub_clicks, 1, "the subtype's click_on() runs once, and its answering INPUT_FALLTHROUGH sends the click on to the default handling, not to the parent's entry")
	TEST_ASSERT_EQUAL(S.base_clicks, 0, "the parent's replaced entry does not run")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(S, T, null, ""))
	TEST_ASSERT_EQUAL(S.sub_clicks, 2, "the next click runs it again")

	input_submit(new /datum/input_event/click/client_mouse(user, INPUT_MOUSE_DRAG, S, target, T, null, ""))
	TEST_ASSERT_EQUAL(S.dragged_over, target, "drag_over() hands the handler what the holder is dragged over")
