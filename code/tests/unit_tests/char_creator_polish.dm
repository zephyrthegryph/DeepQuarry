// The character creator's polish: the hair and beard lists name their none style "None" and offer it first, the marking try-on preview is
// built from the player's own body, and a window opened without frames asks for a render.

/datum/unit_test/style_choices_none_first

/datum/unit_test/style_choices_none_first/Run()
	var/datum/preferences/test_stub/P = palette_test_prefs()
	check_style(P, /datum/preference/text/human/h_style, "Bald", GLOB.hair_styles_list)
	check_style(P, /datum/preference/text/human/f_style, "Shaved", GLOB.facial_hair_styles_list)
	fdel(P.path)

/datum/unit_test/style_choices_none_first/proc/check_style(datum/preferences/P, pref_type /*: path */, none_key as text, list/styles) as null
	var/datum/preference/pref = GLOB.preference_entries[pref_type]
	var/list/choices = pref.get_pref_choices(P)
	TEST_ASSERT(length(choices), "[pref_type] offers choices")
	TEST_ASSERT_EQUAL(choices[1], none_key, "[pref_type]: the none style comes first")
	TEST_ASSERT_EQUAL(choices[none_key], "None", "[pref_type]: and is labelled None")
	TEST_ASSERT_EQUAL(length(choices), length(styles), "[pref_type]: no style is lost or doubled")
	for(var/key in choices)
		if(key != none_key)
			TEST_ASSERT(choices[key] != "None", "[pref_type]: only the none style is called None ([key])")
	TEST_ASSERT(pref.validate(P, none_key), "[pref_type]: the saved name still validates")

/datum/unit_test/marking_preview_own_body

/datum/unit_test/marking_preview_own_body/Run()
	var/datum/preferences/test_stub/P = palette_test_prefs()
	defer_cleanup(null, GLOBAL_PROC_REF(release_preview_fixture), P)
	P.update_preference_by_type(/datum/preference/choiced/species, SPECIES_HUMAN)
	P.update_preference_by_type(/datum/preference/color/human/skin_color, "#123456")
	var/datum/preference_editor/body_markings/editor = new
	var/list/data = editor.build_ui_data(P)
	var/list/body = data["body"]
	TEST_ASSERT(length(body), "the editor sends the character's body layers")
	var/tinted = FALSE
	for(var/list/layer as anything in body)
		TEST_ASSERT(layer["color"] != "skin", "the skin colour placeholder is filled in")
		if(lowertext("[layer["color"]]") == "#123456")
			tinted = TRUE
	TEST_ASSERT(tinted, "a body part wears the character's own skin colour")
	var/datum/species/human = GLOB.all_species[SPECIES_HUMAN]
	TEST_ASSERT_EQUAL(body[1]["icon"], "[REF(human.icobase)]" , "the layers come from the character's species body, not a generic silhouette")
	var/datum/species/other = GLOB.all_species[SPECIES_TESHARI]
	if(other && other.icobase != human.icobase && P.update_preference_by_type(/datum/preference/choiced/species, SPECIES_TESHARI))
		var/list/other_body = editor.build_ui_data(P)["body"]
		TEST_ASSERT_EQUAL(other_body[1]["icon"], "[REF(other.icobase)]", "another species draws its own body")
	fdel(P.path)

/datum/unit_test/character_preview_requested_on_open

/datum/unit_test/character_preview_requested_on_open/Run()
	var/datum/preferences/test_stub/P = palette_test_prefs()
	defer_cleanup(null, GLOBAL_PROC_REF(release_preview_fixture), P)
	P.set_character_preview_b64(null)
	TEST_ASSERT(P.ensure_character_preview("test"), "a window opened with no frames queues a render")
	P.set_character_preview_b64(list("south" = "x"))
	TEST_ASSERT(!P.ensure_character_preview("test"), "a window opened with cached frames queues none")
	fdel(P.path)

/// A window that never got the frames of the version it was announced asks for them: the op marks them unsent again, and with none cached it renders.
/datum/unit_test/character_preview_resend_op

/datum/unit_test/character_preview_resend_op/Run()
	var/datum/preferences/test_stub/P = palette_test_prefs()
	defer_cleanup(null, GLOBAL_PROC_REF(release_preview_fixture), P)
	P.set_character_preview_b64(list("south" = "x"))
	P.set_preview_unsent(FALSE)
	P.ui_act_resend_preview(null)
	TEST_ASSERT(P.preview_unsent, "the cached frames ride the next push to every open window")
	P.set_character_preview_b64(null)
	P.set_preview_unsent(FALSE)
	P.ui_act_resend_preview(null)
	TEST_ASSERT(!P.preview_unsent, "with no frames cached nothing is marked: a render is queued instead")
	fdel(P.path)

/// A cyborg's looks have no colour palette (it links organic colour fields); an organic body keeps it.
/datum/unit_test/robot_look_has_no_palette

/datum/unit_test/robot_look_has_no_palette/Run()
	TEST_ASSERT("palette" in GLOB.group_order["appearance"], "the palette group is an appearance group")
	var/datum/preferences/test_stub/human = palette_test_prefs()
	var/datum/preference_middleware/character_setup/human_setup = new(human)
	TEST_ASSERT("palette" in test_group_names(human_setup), "an organic body offers the palette")
	var/datum/preferences/test_stub/robot = palette_test_prefs(list("play_mode" = "robot"))
	var/datum/preference_middleware/character_setup/robot_setup = new(robot)
	var/list/robot_groups = test_group_names(robot_setup)
	TEST_ASSERT(length(robot_groups), "a robot look still has groups (the chassis)")
	TEST_ASSERT(!("palette" in robot_groups), "a robot look has no palette: [json_encode(robot_groups)]")
	fdel(human.path)
	fdel(robot.path)

/proc/test_group_names(datum/preference_middleware/character_setup/setup) as /list
	var/list/names = list()
	for(var/list/category as anything in setup.build_category_structure(null, FALSE))
		for(var/list/group as anything in category["groups"])
			names += group["group"]
	return names

/// Clientless preferences have no disconnect to cancel pending preview and save timers.
/proc/release_preview_fixture(datum/preferences/P) as null
	if(!QDELETED(P))
		qdel(P, TRUE)
