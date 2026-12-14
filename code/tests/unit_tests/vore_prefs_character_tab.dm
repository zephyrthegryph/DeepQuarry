/// The Preferences tab of character setup changes the same stored values the Vore Panel's buttons did: its action runs the panel's own handler on the
/// live mob's vore prefs, the tab reads the panel's preference data, and the mob's settings go to the vore save.
/datum/unit_test/vore_prefs_character_tab

/datum/unit_test/vore_prefs_character_tab/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/preference_editor/vore_prefs/editor = GLOB.preference_editors_by_key["vore_prefs"]
	TEST_ASSERT_NOTNULL(editor, "the Preferences tab's editor is registered")
	TEST_ASSERT_EQUAL(editor.category, "preferences", "it is its own tab")
	var/datum/vore_look/panel = H.vore_panel_ensure()
	var/was = (pref_setting(H, PREF_DIGEST) == PREF_YES)
	TEST_ASSERT_EQUAL(panel.get_preference_data(H)["digestable"], was, "the tab reads the live mob's value")

	TEST_ASSERT_EQUAL(editor.apply_action(H, "toggle_digest", list()), PREF_UPDATE_ACCEPTED, "the toggle is accepted")
	TEST_ASSERT_NOTEQUAL((pref_setting(H, PREF_DIGEST) == PREF_YES), was, "it flips the live mob's own value")
	TEST_ASSERT_EQUAL(panel.get_preference_data(H)["digestable"], (pref_setting(H, PREF_DIGEST) == PREF_YES), "and the tab shows it")

	TEST_ASSERT_EQUAL(editor.apply_action(H, "set_max_voreoverlay_alpha", list("val" = 300)), PREF_UPDATE_ACCEPTED, "a number is accepted")
	TEST_ASSERT_EQUAL(H.vore_prefs.max_voreoverlay_alpha, 255, "and goes through the handler's clamp")
	editor.apply_action(H, "set_max_voreoverlay_alpha", list("val" = 100))
	TEST_ASSERT_EQUAL(H.vore_prefs.max_voreoverlay_alpha, 100, "a value in range is kept")

	editor.apply_action(H, "toggle_soulcatcher_allow_capture", list())
	TEST_ASSERT(pref_setting(H, PREF_SOUL_CAPTURE) == PREF_YES, "a soulcatcher flag is set on the live mob")
	editor.apply_action(H, "set_spont_belly", list("attribute" = "rear", "val" = "Gullet"))
	TEST_ASSERT_EQUAL(vore_spont_name(H, "rear"), "Gullet", "a spontaneous-vore belly is chosen through the same handler")

	var/datum/vore_preferences/save = allocate(/datum/vore_preferences)
	H.export_vore_settings(save)
	TEST_ASSERT_EQUAL(pref_setting_of(save.prefs, pref_mechanic_of(PREF_DIGEST)) == PREF_YES, (pref_setting(H, PREF_DIGEST) == PREF_YES), "the vore save takes the mob's value")
	TEST_ASSERT_EQUAL(save.prefs.max_voreoverlay_alpha, 100, "numbers too")
	TEST_ASSERT_EQUAL(pref_setting_of(save.prefs, pref_mechanic_of(PREF_SOUL_CAPTURE)), PREF_YES, "and flags")
	TEST_ASSERT_EQUAL(save.spont_belly_rear, "Gullet", "and the spontaneous-vore belly")

	var/nutrition_was = H.vore_prefs.nutrition_message_visible
	TEST_ASSERT_EQUAL(editor.handle_action(null, "toggle_nutrition_ex", list(), H), PREF_UPDATE_UNCHANGED, "an action that is not a preference is not this tab's")
	TEST_ASSERT_EQUAL(H.vore_prefs.nutrition_message_visible, nutrition_was, "and changes nothing")
	TEST_ASSERT_EQUAL(editor.handle_action(null, "toggle_digest", list(), H), PREF_UPDATE_REJECTED, "a preference action from a body without a client is refused")
