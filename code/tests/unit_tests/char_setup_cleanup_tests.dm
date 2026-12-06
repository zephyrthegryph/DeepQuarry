// The character setup cleanup: where each setting sits now, what a borg sees, and what is no longer carried or chosen.

/// The groups of one page of the setup, in order, for a character of `mode` ("human" or "robot").
/proc/cleanup_test_groups(mode, category)
	var/datum/preferences/test_stub/prefs = palette_test_prefs(mode == "human" ? null : list("play_mode" = mode))
	var/datum/preference_middleware/character_setup/setup = new(prefs)
	var/list/groups = list()
	for(var/list/page as anything in setup.build_category_structure(category, FALSE))
		for(var/list/group as anything in page["groups"])
			groups += group["group"]
	fdel(prefs.path)
	return groups

/// The pieces that moved sit where the request put them: taste and smell on Identity, sensors then the NIF under the Loadout slots, the capture crystal and backup switches on the Preferences tab.
/datum/unit_test/char_setup_cleanup_layout

/datum/unit_test/char_setup_cleanup_layout/Run()
	var/list/identity = cleanup_test_groups("human", "identity")
	TEST_ASSERT("taste_smell" in identity, "taste and smell are on Identity: [json_encode(identity)]")
	TEST_ASSERT(!("chassis" in identity), "a human has no chassis group")
	var/list/loadout = cleanup_test_groups("human", "loadout")
	TEST_ASSERT_EQUAL(json_encode(loadout), json_encode(list("gear", "sensors", "nif")), "the slots, then the suit sensors, then the NIF")
	var/list/preferences = cleanup_test_groups("human", "preferences")
	TEST_ASSERT_EQUAL(json_encode(preferences), json_encode(list("", "backup", "capture")), "the Preferences tab: the vore editor, backup, capture crystals; no borg petting for a human")
	for(var/mode in list("human", "robot", "pai"))
		TEST_ASSERT(!("vore" in character_category_index(mode)), "the Vore tab is the Preferences tab in [mode] mode")
	TEST_ASSERT(!("persistence" in cleanup_test_groups("human", "game")), "there is no persistence group")
	for(var/gone in list("persistence_settings", "vore_egg_type", "custom_heat", "custom_cold"))
		TEST_ASSERT_NULL(GLOB.preference_entries_by_key[gone], "[gone] is no longer a setting")
		TEST_ASSERT(gone in GLOB.retired_character_pref_keys, "[gone] is dropped from old slots")
	for(var/editor_key in list("persistence", "vore_messages"))
		TEST_ASSERT_NULL(GLOB.preference_editors_by_key[editor_key], "the [editor_key] editor is gone")
	var/datum/preference_editor/nif = GLOB.preference_editors_by_key["nif_status"]
	TEST_ASSERT_EQUAL(nif.category, "loadout", "the NIF status is on the Loadout tab")

/// A borg has the chassis under its species on Identity, no Looks tab, and the borg petting setting; a human has none of those.
/datum/unit_test/char_setup_cleanup_borg_pages

/datum/unit_test/char_setup_cleanup_borg_pages/Run()
	var/list/identity = cleanup_test_groups("robot", "identity")
	var/species_at = identity.Find("species")
	TEST_ASSERT(species_at, "a borg has the species picker: [json_encode(identity)]")
	TEST_ASSERT_EQUAL(identity.Find("chassis"), species_at + 1, "the department and chassis sit directly under the species")
	TEST_ASSERT(!("appearance" in character_category_index("robot")), "a borg has no Looks tab")
	TEST_ASSERT("appearance" in character_category_index("human"), "a human keeps it")
	TEST_ASSERT("borg" in cleanup_test_groups("robot", "preferences"), "borg petting shows for a borg")
	TEST_ASSERT(!("borg" in cleanup_test_groups("human", "preferences")), "and not for a human")
	TEST_ASSERT(!("borg" in cleanup_test_groups("pai", "preferences")), "nor for a pAI")
	var/datum/preference_editor/chassis = GLOB.preference_editors_by_key["robot_chassis"]
	TEST_ASSERT_EQUAL(chassis.category, "identity", "the chassis editor is an Identity editor")

/// The adult content settings are changed from the Preferences tab and are no longer Game options.
/datum/unit_test/char_setup_cleanup_adult_content

/datum/unit_test/char_setup_cleanup_adult_content/Run()
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	var/datum/preference_editor/vore_prefs/editor = GLOB.preference_editors_by_key["vore_prefs"]
	var/list/data = editor.build_ui_data(prefs)
	TEST_ASSERT(islist(data["adult"]), "the tab carries the adult content settings")
	var/was = prefs.read_preference(/datum/preference/toggle/micro_pickup)
	TEST_ASSERT_EQUAL(editor.handle_action(prefs, "toggle_adult", list("pref" = "micro_pickup"), null), PREF_UPDATE_ACCEPTED, "the toggle is accepted")
	TEST_ASSERT_NOTEQUAL(prefs.read_preference(/datum/preference/toggle/micro_pickup) ? TRUE : FALSE, was ? TRUE : FALSE, "it flips the setting")
	TEST_ASSERT_EQUAL(editor.handle_action(prefs, "toggle_adult", list("pref" = "nonsense"), null), PREF_UPDATE_REJECTED, "a name that is not an adult setting is refused")
	for(var/type in list(/datum/preference/toggle/micro_pickup, /datum/preference/toggle/tummy_sprites))
		var/datum/preference/pref = GLOB.preference_entries[type]
		TEST_ASSERT(pref.category != PREFERENCE_CATEGORY_GAME_PREFERENCES, "[type] is not a Game options setting any more")
	fdel(prefs.path)

/// Mind & Body is not a tab for now (its prefs, editor and saved data stay), and the ignore-shoes setting has no button but still saves.
/datum/unit_test/char_setup_hidden_tab_and_button

/datum/unit_test/char_setup_hidden_tab_and_button/Run()
	for(var/mode in list("human", "robot", "pai"))
		TEST_ASSERT(!("mind_body" in character_category_index(mode)), "Mind & Body is not offered in [mode] mode: [json_encode(character_category_index(mode))]")
	TEST_ASSERT_NOTNULL(GLOB.preference_editors_by_key["mind_body"], "the Mind & Body editor still exists")
	TEST_ASSERT(!("roleplay" in cleanup_test_groups("human", "game")), "the ignore-shoes button is gone from the Game tab")
	var/datum/preference/pref = GLOB.preference_entries[/datum/preference/toggle/human/ignore_shoes]
	TEST_ASSERT_EQUAL(pref.get_widget(null), PREF_WIDGET_HIDDEN, "ignore shoes has no widget")
