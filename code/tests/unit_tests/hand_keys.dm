// The hand keys: Q selects the left hand and E the right; the key of the hand already selected uses what it holds. X no longer swaps hands.
// A plain click on an item in your own hands runs its alt action when it has one.

/// A held item with an Alt-click op, recording that it ran.
/obj/item/fixture_hand_key_alt
	var/alt_ran = 0
	var/use_ran = 0

CAPABILITIES(/obj/item/fixture_hand_key_alt)
	op("hand_key_alt", hand(), ungated(), gesture(GESTURE_ALT), then(PROC_REF(hand_key_alt_ran)))
	op("hand_key_use", in_hand(), then(PROC_REF(hand_key_use_ran)))

/obj/item/fixture_hand_key_alt/proc/hand_key_alt_ran(datum/act/op/A)
	alt_ran++
	return OP_OK

/obj/item/fixture_hand_key_alt/proc/hand_key_use_ran(datum/act/op/A)
	use_ran++
	return OP_OK

/// An item with a use-in-hand op only (no alt action).
/obj/item/fixture_hand_key_plain
	var/use_ran = 0

CAPABILITIES(/obj/item/fixture_hand_key_plain)
	op("hand_key_plain_use", in_hand(), then(PROC_REF(hand_key_plain_ran)))

/obj/item/fixture_hand_key_plain/proc/hand_key_plain_ran(datum/act/op/A)
	use_ran++
	return OP_OK

/datum/unit_test/hand_keys_select_and_use

/datum/unit_test/hand_keys_select_and_use/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/obj/item/fixture_hand_key_plain/P = allocate(/obj/item/fixture_hand_key_plain, test_floor())
	H.activate_hand("r")
	TEST_ASSERT(H.hand_key(TRUE), "Q works")
	TEST_ASSERT(H.hand, "Q selects the left hand")
	TEST_ASSERT(H.hand_key(FALSE), "E works")
	TEST_ASSERT(!H.hand, "E selects the right hand")
	TEST_ASSERT(H.put_in_active_hand(P), "the human takes the item in the right hand")
	H.setClickCooldown(0)
	TEST_ASSERT(H.hand_key(FALSE), "E on the selected right hand uses the item")
	TEST_ASSERT_EQUAL(P.use_ran, 1, "E on the selected hand ran the item's use in hand")
	H.setClickCooldown(0)
	H.hand_key(TRUE)
	TEST_ASSERT_EQUAL(P.use_ran, 1, "Q on the unselected left hand only selects it")
	TEST_ASSERT(H.hand, "the left hand is selected")

/datum/unit_test/hand_keys_bindings

/datum/unit_test/hand_keys_bindings/Run()
	var/list/by_key = list()
	for(var/list/macro as anything in keybinding_macros(KEYBIND_PROFILE_DEFAULT, null))
		by_key[macro[1]] = macro[2]
	TEST_ASSERT_EQUAL(by_key["Q"], "select-left-hand", "Q selects the left hand")
	TEST_ASSERT_EQUAL(by_key["E"], "select-right-hand", "E selects the right hand")
	TEST_ASSERT_NULL(by_key["X"], "X is not bound")
	TEST_ASSERT_NULL(by_key["CTRL+X"], "Ctrl+X is not bound")
	TEST_ASSERT_NULL(by_key["Z"], "Z is not bound")
	TEST_ASSERT_EQUAL(by_key["NORTHEAST"], ".northeast", "the swap key on the numpad block stays")

/// A plain click on a held item runs its alt action; an item without one keeps the old use-in-hand click.
/datum/unit_test/hand_keys_click_runs_alt

/datum/unit_test/hand_keys_click_runs_alt/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/obj/item/fixture_hand_key_alt/A = allocate(/obj/item/fixture_hand_key_alt, test_floor())
	var/obj/item/fixture_hand_key_plain/P = allocate(/obj/item/fixture_hand_key_plain, test_floor())
	TEST_ASSERT(H.put_in_active_hand(A), "the human takes the item with an alt action")
	STATE_SET(H, cooldowns, next_click, 0)
	input_submit(new /datum/input_event/click(H, A, null, null, "left=1"))
	TEST_ASSERT_EQUAL(A.alt_ran, 1, "a click on the held item ran its alt action")
	TEST_ASSERT_EQUAL(A.use_ran, 0, "it did not also use the item in hand")
	H.drop_item()
	TEST_ASSERT(H.put_in_active_hand(P), "the human takes the item without one")
	STATE_SET(H, cooldowns, next_click, 0)
	input_submit(new /datum/input_event/click(H, P, null, null, "left=1"))
	TEST_ASSERT_EQUAL(P.use_ran, 1, "an item with no alt action is used in hand by the click as before")
	// An item on the floor is not the actor's own: no alt action from a plain click.
	var/obj/item/fixture_hand_key_alt/floor_item = allocate(/obj/item/fixture_hand_key_alt, test_floor())
	STATE_SET(H, cooldowns, next_click, 0)
	input_submit(new /datum/input_event/click(H, floor_item, null, null, "left=1"))
	TEST_ASSERT_EQUAL(floor_item.alt_ran, 0, "a click on an item on the floor does not run its alt action")
