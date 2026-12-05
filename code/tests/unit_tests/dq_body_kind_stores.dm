// A character keeps one saved look per kind of body (organic, robot, pAI): switching kind and back loses nothing.

/// Writes values straight into the character, as editing the body in character setup does. Returns what it refused, or null.
/proc/dq_body_kind_set_look(datum/preferences/P, list/look)
	for(var/pref_type in look)
		if(!P.write_preference_by_type(pref_type, look[pref_type], WRITE_PREF_MANUAL))
			return "[pref_type] refused [json_encode(look[pref_type])]"
	return null

/// The first body marking, set on the whole body in a colour.
/proc/dq_body_kind_marking(datum/preferences/P, color)
	var/marking = GLOB.body_marking_styles_list[1]
	var/list/markings = list()
	markings[marking] = P.mass_edit_marking_list(marking, color = color)
	return markings

/proc/dq_body_kind_organic_look(datum/preferences/P)
	var/list/hair = P.get_valid_hairstyles()
	return list(
		/datum/preference/text/human/h_style = hair[1],
		/datum/preference/color/human/hair_color = "#123456",
		/datum/preference/color/human/tail_color1 = "#abcdef",
		/datum/preference/numeric/human/age = 31,
		/datum/preference/text/human/custom_species = "Quux",
		/datum/preference/body_markings = dq_body_kind_marking(P, "#aa0000"),
	)

/proc/dq_body_kind_robot_look(datum/preferences/P)
	var/list/hair = P.get_valid_hairstyles()
	return list(
		/datum/preference/text/human/h_style = hair[2],
		/datum/preference/color/human/hair_color = "#654321",
		/datum/preference/color/human/tail_color1 = "#fedcba",
		/datum/preference/numeric/human/age = 25,
		/datum/preference/text/human/custom_species = "Zork",
		/datum/preference/body_markings = dq_body_kind_marking(P, "#00aa00"),
	)

/proc/dq_body_kind_matches(datum/preferences/P, list/look)
	for(var/pref_type in look)
		var/datum/preference/pref = GLOB.preference_entries[pref_type]
		var/have = pref.pref_serialize(P.read_preference_raw(pref_type))
		var/want = pref.pref_serialize(P.read_preference_raw_of(pref_type, look[pref_type]))
		if(json_encode(have) != json_encode(want))
			return "[pref.savefile_key]: have [json_encode(have)] want [json_encode(want)]"
	return null

/// What a value reads as once the character holds it.
/datum/preferences/proc/read_preference_raw_of(pref_type, value)
	var/datum/preference/pref = GLOB.preference_entries[pref_type]
	return pref.pref_deserialize(pref.pref_serialize(value), src)

/datum/unit_test/dq_body_kind_organic_robot_organic

/datum/unit_test/dq_body_kind_organic_robot_organic/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/refusal
	var/list/organic = dq_body_kind_organic_look(P)
	refusal = dq_body_kind_set_look(P, organic)
	TEST_ASSERT(isnull(refusal), "the look is written: [refusal]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "robot"), "the character switches to a robot body")
	TEST_ASSERT_EQUAL(P.current_body_kind(), BODY_KIND_ROBOT, "the body is a robot now")
	// Editing the robot body does not reach the organic one.
	var/list/robot = dq_body_kind_robot_look(P)
	refusal = dq_body_kind_set_look(P, robot)
	TEST_ASSERT(isnull(refusal), "the look is written: [refusal]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "human"), "and back to an organic body")
	var/mismatch = dq_body_kind_matches(P, organic)
	TEST_ASSERT(isnull(mismatch), "the organic look comes back exactly: [mismatch]")
	// The robot's settings persist across a second switch.
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "robot"), "robot again")
	mismatch = dq_body_kind_matches(P, robot)
	TEST_ASSERT(isnull(mismatch), "the robot look comes back exactly: [mismatch]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "human"), "organic again")
	mismatch = dq_body_kind_matches(P, organic)
	TEST_ASSERT(isnull(mismatch), "the organic look is still exact: [mismatch]")
	fdel(P.path)
	qdel(P, TRUE)

/datum/unit_test/dq_body_kind_pai_keeps_organic

/datum/unit_test/dq_body_kind_pai_keeps_organic/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/refusal
	var/list/organic = dq_body_kind_organic_look(P)
	refusal = dq_body_kind_set_look(P, organic)
	TEST_ASSERT(isnull(refusal), "the look is written: [refusal]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "pai"), "the character switches to a pAI")
	TEST_ASSERT_EQUAL(P.current_body_kind(), BODY_KIND_PAI, "the body is a pAI now")
	refusal = dq_body_kind_set_look(P, dq_body_kind_robot_look(P))
	TEST_ASSERT(isnull(refusal), "the look is written: [refusal]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "human"), "back to organic")
	var/mismatch = dq_body_kind_matches(P, organic)
	TEST_ASSERT(isnull(mismatch), "the organic look comes back after a pAI: [mismatch]")
	fdel(P.path)
	qdel(P, TRUE)

/datum/unit_test/dq_body_kind_shared_identity

/datum/unit_test/dq_body_kind_shared_identity/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/name = P.read_preference(/datum/preference/name/real_name)
	var/gender = P.read_preference(/datum/preference/choiced/gender/biological)
	var/religion = GLOB.religion_choices[length(GLOB.religion_choices)]
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "robot"), "robot")
	var/refusal = dq_body_kind_set_look(P, list(/datum/preference/text/human/religion = religion))
	TEST_ASSERT(isnull(refusal), "a shared setting is edited as a robot: [refusal]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "human"), "organic")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/name/real_name), name, "the name is shared")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/choiced/gender/biological), gender, "the gender is shared")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/text/human/religion), religion, "a setting edited as a robot is kept as an organic body")
	fdel(P.path)
	qdel(P, TRUE)

/datum/unit_test/dq_body_kind_save_round_trip

/datum/unit_test/dq_body_kind_save_round_trip/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/refusal
	var/list/organic = dq_body_kind_organic_look(P)
	refusal = dq_body_kind_set_look(P, organic)
	TEST_ASSERT(isnull(refusal), "the look is written: [refusal]")
	TEST_ASSERT(P.update_preference_by_type(/datum/preference/text/human/play_mode, "robot"), "robot")
	var/list/robot = dq_body_kind_robot_look(P)
	refusal = dq_body_kind_set_look(P, robot)
	TEST_ASSERT(isnull(refusal), "the look is written: [refusal]")
	P.save_character(TRUE)
	P.savefile.save()
	var/datum/preferences/dq_test_stub/Q = allocate(/datum/preferences/dq_test_stub)
	Q.path = P.path
	Q.load_savefile()
	TEST_ASSERT(Q.load_character(1), "the saved character loads again")
	TEST_ASSERT_EQUAL(Q.current_body_kind(), BODY_KIND_ROBOT, "the robot body is still the played one")
	var/mismatch = dq_body_kind_matches(Q, robot)
	TEST_ASSERT(isnull(mismatch), "the robot look survives the save: [mismatch]")
	TEST_ASSERT(Q.update_preference_by_type(/datum/preference/text/human/play_mode, "human"), "organic after loading")
	mismatch = dq_body_kind_matches(Q, organic)
	TEST_ASSERT(isnull(mismatch), "the organic look survives the save: [mismatch]")
	fdel(P.path)
	qdel(P, TRUE)

/datum/unit_test/dq_body_kind_legacy_save_migrates

/datum/unit_test/dq_body_kind_legacy_save_migrates/Run()
	var/list/raw_save = json_decode(file2text("code/tests/unit_tests/data/profile_saves/headless_preferences.json"))
	TEST_ASSERT(isnull(raw_save["character1"]["body_stores"]), "the fixture is a save from before the stores")
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/list/stores = P.body_kind_stores()
	TEST_ASSERT(islist(stores[BODY_KIND_ORGANIC]), "the current look became the organic store")
	TEST_ASSERT(isnull(stores[BODY_KIND_ROBOT]) && isnull(stores[BODY_KIND_PAI]), "and no other kind has one")
	var/list/store = stores[BODY_KIND_ORGANIC]
	for(var/datum/preference/pref as anything in P.body_kind_prefs())
		TEST_ASSERT(pref.savefile_key in store, "[pref.savefile_key] is in the store")
		TEST_ASSERT_EQUAL(json_encode(store[pref.savefile_key]), json_encode(pref.pref_serialize(P.read_preference_raw(pref.type))), "[pref.savefile_key] is stored as it was")
	// Nothing about the character changed.
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/choiced/species), raw_save["character1"]["species"], "the species is as saved")
	TEST_ASSERT_EQUAL(lowertext(P.read_preference(/datum/preference/color/human/hair_color)), "#5c50e1", "the hair colour is as saved")
	// A robot save migrates into the robot store.
	fdel(P.path)
	qdel(P, TRUE)
	P = dq_palette_test_prefs(list("play_mode" = "robot"))
	stores = P.body_kind_stores()
	TEST_ASSERT(islist(stores[BODY_KIND_ROBOT]) && isnull(stores[BODY_KIND_ORGANIC]), "a robot save fills the robot store")
	fdel(P.path)
	qdel(P, TRUE)

/datum/unit_test/dq_body_kind_look_excludes_identity

/datum/unit_test/dq_body_kind_look_excludes_identity/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/list/keys = list()
	for(var/datum/preference/pref as anything in P.body_kind_prefs())
		keys += pref.savefile_key
	for(var/shared in list("real_name", "gender", "play_mode", "body_stores", "job_priorities", "flavor_texts", "religion"))
		TEST_ASSERT(!(shared in keys), "[shared] is shared by every body")
	for(var/body in list("species", "hair_color", "body_markings", "tail_style", "ear_style", "skin_color", "size_multiplier", "age", "organ_data", "rlimb_data", "palette_primary"))
		TEST_ASSERT(body in keys, "[body] belongs to the body's look")
	fdel(P.path)
	qdel(P, TRUE)
