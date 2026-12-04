// Praying and changing robotic eye colour are abilities (the Abilities tab's General section, no hotkey), not verb-tab entries; Ghost and OOC
// Escape are hidden verbs the Status tab's quick row runs by name; the key list printed to chat is gone.

/// Praying is the General-section ability "pray", with no hotkey, and the old Pray verb is gone; the prayer goes out and is logged.
/datum/unit_test/dq_pray_is_an_ability

/datum/unit_test/dq_pray_is_an_ability/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.sync_op_abilities()
	var/datum/action/op_ability/entry = dq_op_entry(H, "pray")
	TEST_ASSERT_NOTNULL(entry, "pray is one of the mob's abilities")
	TEST_ASSERT_EQUAL(entry?.ability_category, ABILITY_CATEGORY_GENERAL, "in the General section")
	TEST_ASSERT(!entry?.ability_bindable(), "it opts in to no hotkey")
	TEST_ASSERT_NULL(GLOB.keybindings[ABILITY_KEYBIND("pray")], "and has no keybinding row")
	var/list/names = dq_command_verb_names()
	TEST_ASSERT(!names["pray"], "the Pray verb is gone from the verb tabs")
	TEST_ASSERT_EQUAL(H.send_prayer("test prayer"), OP_OK, "a prayer is sent")

/// Robotic eyes bring the eye colour ability to their owner; organic eyes do not; the old verb is gone.
/datum/unit_test/dq_eye_color_is_an_ability

/datum/unit_test/dq_eye_color_is_an_ability/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.sync_op_abilities()
	TEST_ASSERT_NULL(dq_op_entry(H, "robotic_eyes.change_eye_color"), "organic eyes give no eye colour ability")
	var/obj/item/organ/internal/eyes/E = H.organ_in(O_EYES)
	TEST_ASSERT_NOTNULL(E, "the human has eyes")
	E.robotize()
	TEST_ASSERT(granted(H, robotic_eyes()), "robotic eyes grant the ability to their owner")
	H.sync_op_abilities()
	var/datum/action/op_ability/entry = dq_op_entry(H, "robotic_eyes.change_eye_color")
	TEST_ASSERT_NOTNULL(entry, "the eye colour is one of the owner's abilities")
	TEST_ASSERT_EQUAL(entry?.ability_category, ABILITY_CATEGORY_GENERAL, "in the General section")
	TEST_ASSERT(!entry?.ability_bindable(), "it opts in to no hotkey")
	E.apply_eye_color("#12ab34")
	TEST_ASSERT_EQUAL(lowertext(H.looks.eyes_color), "#12ab34", "picking a colour sets the owner's eyes")
	TEST_ASSERT_EQUAL(lowertext(E.eye_rgb()), "#12ab34", "and the organ's own colour")
	TEST_ASSERT(!verb_panel_listed(/obj/item/organ/internal/eyes/proc/change_eye_color), "the eye colour prompt is no verb-tab entry")

/// Ghost and OOC Escape are not in any verb tab, still run by name; the printed key list is gone.
/datum/unit_test/dq_status_quick_verbs_hidden

/datum/unit_test/dq_status_quick_verbs_hidden/Run()
	TEST_ASSERT(!verb_panel_listed(/mob/living/verb/ghost), "Ghost is not listed in a verb tab")
	TEST_ASSERT(!verb_panel_listed(/mob/living/proc/escapeOOC), "OOC Escape is not listed in a verb tab")
	var/list/names = dq_command_verb_names()
	TEST_ASSERT(names["ghost"], "the ghost command still exists")
	TEST_ASSERT(names["ooc-escape"], "the ooc-escape command still exists")
	TEST_ASSERT(!names["hotkeys-help"], "the hotkey list printed to chat is gone")
	for(var/command in list("keybindings", "station-wiki", "request-help"))
		TEST_ASSERT(names[command], "the escape menu's [command] command exists")
