// The hand keys: Q selects the left hand and E the right; the key of the hand already selected uses what it holds. X no longer swaps hands.
// A plain click on an item in your own hands runs its alt action when it has one.

/// A held item with an Alt-click op, recording that it ran.
/obj/item/fixture_hand_key_alt
	var/alt_ran = 0
	var/use_ran = 0

CAPABILITIES(/obj/item/fixture_hand_key_alt)
	op("hand_key_alt", hand(), ungated(), gesture(GESTURE_ALT), then(PROC_REF(hand_key_alt_ran)))
	op("hand_key_use", in_hand(), then(PROC_REF(hand_key_use_ran)))

/obj/item/fixture_hand_key_alt/proc/hand_key_alt_ran(datum/act/op/A) as num
	alt_ran++
	return OP_OK

/obj/item/fixture_hand_key_alt/proc/hand_key_use_ran(datum/act/op/A) as num
	use_ran++
	return OP_OK

/// An item with a use-in-hand op only (no alt action).
/obj/item/fixture_hand_key_plain
	var/use_ran = 0

CAPABILITIES(/obj/item/fixture_hand_key_plain)
	op("hand_key_plain_use", in_hand(), then(PROC_REF(hand_key_plain_ran)))

/obj/item/fixture_hand_key_plain/proc/hand_key_plain_ran(datum/act/op/A) as num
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

/// The screen column offset from CENTER of a HUD screen_loc ("CENTER-1:16,SOUTH:5" is -1).
/proc/hand_keys_column(screen_loc as text) as num
	var/column = splittext(screen_loc, ",")[1]
	var/offset = 0
	var/at = findtext(column, "CENTER")
	if(at)
		var/rest = copytext(column, at + length("CENTER"))
		var/colon = findtext(rest, ":")
		if(colon)
			rest = copytext(rest, 1, colon)
		offset = rest ? text2num(rest) : 0
	return offset

/// Q acts on the hand drawn on the left of the screen and E on the one drawn on the right: the key's hand slot and its HUD box agree.
/datum/unit_test/hand_keys_match_screen_sides

/datum/unit_test/hand_keys_match_screen_sides/Run()
	var/left_column = hand_keys_column(ui_lhand)
	var/right_column = hand_keys_column(ui_rhand)
	TEST_ASSERT(left_column < right_column, "the left hand box is drawn left of the right hand box ([left_column] vs [right_column])")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/obj/item/fixture_hand_key_plain/L = allocate(/obj/item/fixture_hand_key_plain, test_floor())
	var/obj/item/fixture_hand_key_plain/R = allocate(/obj/item/fixture_hand_key_plain, test_floor())
	var/list/by_key = list()
	for(var/list/macro as anything in keybinding_macros(KEYBIND_PROFILE_DEFAULT, null))
		by_key[macro[1]] = macro[2]
	TEST_ASSERT_EQUAL(by_key["Q"], "select-left-hand", "Q is the left hand key")
	TEST_ASSERT_EQUAL(by_key["E"], "select-right-hand", "E is the right hand key")
	H.hand_key(TRUE)
	TEST_ASSERT(H.put_in_active_hand(L), "the item goes in the hand Q selected")
	TEST_ASSERT_EQUAL(H.get_equipped_item(SLOT_ID_HAND_L), L, "Q selects the left hand slot")
	H.hand_key(FALSE)
	TEST_ASSERT(H.put_in_active_hand(R), "the item goes in the hand E selected")
	TEST_ASSERT_EQUAL(H.get_equipped_item(SLOT_ID_HAND_R), R, "E selects the right hand slot")
	var/datum/hud/hud = hud_of(H)
	if(hud?.l_hand_hud_object && hud.r_hand_hud_object)
		TEST_ASSERT(hand_keys_column(hud.l_hand_hud_object.screen_loc) < hand_keys_column(hud.r_hand_hud_object.screen_loc), "the drawn left hand box sits left of the drawn right hand box")

/// A catwalk of any kind or state is drawn under the mobs standing on it.
/datum/unit_test/catwalk_draws_under_mobs

/datum/unit_test/catwalk_draws_under_mobs/Run()
	var/list/types = typesof(/obj/structure/catwalk) + typesof(/obj/effect/catwalk_plated)
	TEST_ASSERT(length(types) >= 6, "the catwalk types were found")
	for(var/obj/type as anything in types)
		TEST_ASSERT(initial(type.plane) < MOB_PLANE, "[type] is on a plane under the mobs")
		TEST_ASSERT(initial(type.plane) >= TURF_PLANE, "[type] is not under the floor")
	var/obj/structure/catwalk/C = allocate(/obj/structure/catwalk, test_floor())
	var/list/states = list(list(FALSE, null), list(TRUE, null), list(FALSE, "#4f4f4f"), list(TRUE, "#363f43"))
	for(var/list/state in states)
		C.set_hatch_open(state[1])
		C.set_plating_color(state[2])
		TEST_ASSERT(C.plane < MOB_PLANE, "the catwalk (hatch [state[1]], plating [state[2]]) stays under the mobs")
		for(var/mutable_appearance/overlay as anything in C.overlays)
			// The emissive blocker is a mask drawn into the emissive render target, never onto the map.
			TEST_ASSERT(overlay.plane == FLOAT_PLANE || overlay.plane == PLANE_EMISSIVE || overlay.plane < MOB_PLANE, "an overlay of the catwalk (hatch [state[1]], plating [state[2]]) ([overlay.icon_state] plane [overlay.plane] layer [overlay.layer]) is not drawn above the mobs")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, C.loc)
	TEST_ASSERT(H.plane > C.plane, "a mob standing on the catwalk is on a plane above it")
