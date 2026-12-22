// Profile records (doc/rewrite/proposals/base_vars.md, "profile records"): a human's look comes from its /datum/record/appearance.
// The looks below are compared with each other (a copy of a record looks like the original), not with recorded fingerprints.

/// The flat south icon of H, hashed.
/datum/unit_test/proc/profile_look_hash(mob/living/carbon/human/H) as text
	H.force_update_limbs()
	refresh_flush()
	return md5(icon2base64(getFlatIcon(H, SOUTH)))

/// The first style of `styles` the species of H may wear (deterministic: list order).
/datum/unit_test/proc/profile_style(mob/living/carbon/human/H, list/styles, skip as text)
	for(var/name in styles)
		if(name == skip)
			continue
		var/datum/sprite_accessory/S = styles[name]
		if(S?.species_allowed && (H.species.get_bodytype(H) in S.species_allowed))
			return name
	return null

/// Dresses H in a fixed, non-default appearance: every colour channel, both styles, a gradient, skin tone, lips.
/datum/unit_test/proc/profile_dress(mob/living/carbon/human/H, tone as num) as null
	H.looks.set_hair_style(profile_style(H, GLOB.hair_styles_list, "Bald"))
	H.looks.set_facial_style(profile_style(H, GLOB.facial_hair_styles_list, "Shaved"))
	H.looks.set_grad_style(GLOB.hair_gradients[min(2, length(GLOB.hair_gradients))])
	H.looks.set_hair_color(rgb(200, 40, 90))
	H.looks.set_grad_color(rgb(10, 220, 30))
	H.looks.set_facial_color(rgb(120, 130, 5))
	H.looks.set_eyes_color(rgb(0, 255, 128))
	H.looks.set_skin_color(rgb(90, 160, 70))
	H.looks.set_lip_style("red")

/datum/unit_test/profile_human_look_copies

/datum/unit_test/profile_human_look_copies/Run()
	var/turf/T = test_floor()
	var/list/got = list()

	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	human.set_species(SPECIES_HUMAN)
	profile_dress(human, -40)
	got["human"] = profile_look_hash(human)

	var/mob/living/carbon/human/taj = allocate(/mob/living/carbon/human, T)
	taj.set_species(SPECIES_TAJARAN)
	profile_dress(taj, 0)
	taj.looks.set_digitigrade(1)
	got["tajaran_digi"] = profile_look_hash(taj)

	var/mob/living/carbon/human/unathi = allocate(/mob/living/carbon/human, T)
	unathi.set_species(SPECIES_UNATHI)
	profile_dress(unathi, 0)
	got["unathi"] = profile_look_hash(unathi)

	// DNA carries the look: a body built from the human's UI looks the same.
	human.dna.ResetUIFrom(human)
	var/mob/living/carbon/human/clone = allocate(/mob/living/carbon/human, T)
	clone.set_species(SPECIES_HUMAN)
	clone.looks.set_lip_style("red")
	clone.dna = human.dna.Clone()
	clone.UpdateAppearance()
	got["dna_copy"] = profile_look_hash(clone)

	var/mob/living/carbon/human/copy = allocate(/mob/living/carbon/human, T)
	copy.set_species(SPECIES_HUMAN)
	copy.looks.set_lip_style("red")
	record_copy(copy.looks, human.looks)
	got["colour_copy"] = profile_look_hash(copy)

	for(var/name in got)
		log_test("profile look [name] [got[name]]")
	TEST_ASSERT_EQUAL(got["dna_copy"], got["human"], "a body built from the human's DNA looks the same")
	TEST_ASSERT_EQUAL(got["colour_copy"], got["human"], "a body given a copy of the human's look record looks the same")
	// the hash is of a real picture: two different looks hash differently
	TEST_ASSERT(got["human"] != got["unathi"], "a human and an unathi look different")
	TEST_ASSERT(got["human"] != got["tajaran_digi"], "a human and a digitigrade tajaran look different")

/// A human is made with its looks record: owned, edited through VV by its setters, shown in place, copied whole, gone with it.
/datum/unit_test/profile_record_basics

/datum/unit_test/profile_record_basics/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/datum/record/appearance/looks = H.looks
	TEST_ASSERT(istype(looks), "a human is made with its looks record")
	TEST_ASSERT_EQUAL(owner_of(looks), H, "the human owns it")
	TEST_ASSERT_EQUAL(lowertext(looks.skin_color), "#eeceb3", "a human starts with the skin colour the old vars gave it")

	looks.vv_edit_var("hair_color", "#123456")
	TEST_ASSERT_EQUAL(looks.hair_color, "#123456", "an admin edit of a field goes through its setter")
	TEST_ASSERT(findtext(debug_variable("looks", looks, 0, H), "hair_color"), "VV shows the record's fields under the mob")

	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, T)
	record_copy(other.looks, looks)
	TEST_ASSERT(record_equal(other.looks, looks), "a copy holds every field: [jointext(record_diff(other.looks, looks), ", ")]")
	TEST_ASSERT(other.looks != looks, "and is its own record")

	qdel(H)
	TEST_ASSERT(QDELETED(looks), "the record goes with its holder")

#define PROFILE_SAVES "code/tests/unit_tests/data/profile_saves/"

/// A real character save (a headless test account's preferences.json) applied to a human lands in its profile records, and
/// written back from the records it saves the same values: the save format did not change (colours were already "#rrggbb"
/// strings on disk, so the profile move needs no savefile migration).
/datum/unit_test/profile_pref_save_roundtrip

/datum/unit_test/profile_pref_save_roundtrip/Run()
	var/static/saves_written = 0
	saves_written++ // each test reseeds rand: the time and a roll alone can name the same file twice
	var/path = "data/profile_saves/[world.realtime]_[saves_written]/preferences.json"
	TEST_ASSERT(fcopy(PROFILE_SAVES + "headless_preferences.json", path), "the fixture save is copied to a scratch path")
	var/datum/preferences/test_stub/P = allocate(/datum/preferences/test_stub)
	P.load_and_save = TRUE
	P.path = path
	P.load_savefile()
	TEST_ASSERT(P.load_character(1), "the real save loads")
	var/list/saved = P.savefile.get_entry("character1")
	TEST_ASSERT(islist(saved), "it has a first character")

	// savefile key -> list(record var, field)
	var/list/map = list(
		"hair_color" = list("looks", "hair_color"), "facial_color" = list("looks", "facial_color"),
		"eyes_color" = list("looks", "eyes_color"), "skin_color" = list("looks", "skin_color"),
		"hair_style_name" = list("looks", "hair_style"), "facial_style_name" = list("looks", "facial_style"),
		"digitigrade" = list("looks", "digitigrade"), "age" = list("bio", "age"),
	)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/list/applied = list()
	for(var/pref_type in GLOB.preference_entries)
		var/datum/preference/pref = GLOB.preference_entries[pref_type]
		if(pref.savefile_identifier != PREFERENCE_CHARACTER || !(pref.savefile_key in map))
			continue
		pref.apply(H, P.read_preference(pref_type), P)
		applied[pref.savefile_key] = pref_type
	TEST_ASSERT_EQUAL(length(applied), length(map), "every mapped key has its preference: [jointext(map - applied, ", ")]")

	var/list/wrong = list()
	for(var/key in map)
		var/list/where = map[key]
		var/datum/record/R = H.get_var_by_name(where[1])
		var/expected = P.read_preference(applied[key])
		var/got = R.get_var_by_name(where[2])
		if(istext(expected) && istext(got) ? lowertext(expected) != lowertext(got) : expected != got)
			wrong += "[key]: [expected] != [got]"
	TEST_ASSERT(!length(wrong), "the save's values land in the records: [jointext(wrong, "; ")]")

	// Written back from the records (the persistence path), saved and read again: the same values on disk.
	apply_coloration_to_prefs(H, P)
	P.save_character()
	P.savefile.save()
	var/datum/json_savefile/again = new(path)
	var/list/reloaded = again.get_entry("character1")
	var/list/moved = list()
	for(var/key in list("hair_color", "facial_color", "eyes_color", "skin_color", "hair_style_name", "facial_style_name"))
		if("[saved[key]]" != "[reloaded[key]]")
			moved += "[key]: [saved[key]] -> [reloaded[key]]"
	TEST_ASSERT(!length(moved), "a save written from the records holds the values it was loaded from: [jointext(moved, "; ")]")
	fdel(path)

/// A real vore save (a headless test account's vore/character1.json) decoded into a record, copied onto a mob and encoded again
/// gives back every field it had.
/datum/unit_test/profile_vore_prefs_roundtrip

/datum/unit_test/profile_vore_prefs_roundtrip/Run()
	var/list/json = json_decode(file2text(PROFILE_SAVES + "headless_vore_character1.json"))
	TEST_ASSERT(length(json) > 50, "the real vore save decodes")
	var/datum/record/vore_prefs/loaded = allocate(/datum/record/vore_prefs)
	pref_decode(loaded, json)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	record_copy(H.vore_prefs, loaded)
	TEST_ASSERT_EQUAL(pref_setting(H, PREF_DIGEST) == PREF_YES, !!json["digestable"], "and is as digestable as saved")

	var/list/saved = pref_encode(H.vore_prefs)
	var/list/moved = list()
	var/compared = 0
	for(var/field in saved)
		if(!(field in json) || findtext(field, "no_latejoin")) // the latejoin answers are kept only when the player chose to
			continue
		compared++
		if(json_encode(saved[field]) != json_encode(json[field]))
			moved += field
	TEST_ASSERT(compared > 40, "most of the record is in the save ([compared] fields)")
	TEST_ASSERT(!length(moved), "a save made from the record holds what was loaded: [jointext(moved, ", ")]")

	// tf_form and shapeshift copy the whole record
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, test_floor())
	record_copy(other.vore_prefs, H.vore_prefs)
	TEST_ASSERT(record_equal(other.vore_prefs, H.vore_prefs), "a copy holds every vore field: [jointext(record_diff(other.vore_prefs, H.vore_prefs), ", ")]")
	TEST_ASSERT(other.vore_prefs.nutrition_messages != H.vore_prefs.nutrition_messages, "and its message lists are its own")

/// Every mob has an identity and vore record, not only humans: a robot's flavour text and a simple mob's say verb live there.
/datum/unit_test/profile_records_on_every_mob

/datum/unit_test/profile_records_on_every_mob/Run()
	var/mob/living/simple_mob/animal/passive/mouse/mouse = allocate(/mob/living/simple_mob/animal/passive/mouse, test_floor())
	TEST_ASSERT(istype(mouse.bio, /datum/record/identity), "a simple mob has an identity record")
	TEST_ASSERT(istype(mouse.vore_prefs, /datum/record/vore_prefs), "and a vore record")
	TEST_ASSERT(!("looks" in mouse.vars), "but no human looks")

/// profile(fields =) gives the declaring type's starting values only: the plain profile() of a base type, built before or after a
/// declaration with fields, keeps no fields (entries are interned, so a declaration must not write into the shared one).
/datum/unit_test/profile_fields_do_not_leak_to_the_base_declaration

/datum/unit_test/profile_fields_do_not_leak_to_the_base_declaration/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/mob/living/simple_mob/animal/passive/mouse/mouse = allocate(/mob/living/simple_mob/animal/passive/mouse, test_floor())
	var/list/fields = list("digest_leave_remains" = TRUE, "can_be_drop_prey" = TRUE)
	var/datum/entry/plain_first = profile(nameof(H.vore_prefs), /datum/record/vore_prefs)
	var/datum/entry/with_fields = profile(nameof(H.vore_prefs), /datum/record/vore_prefs, fields = fields)
	var/datum/entry/plain_after = profile(nameof(H.vore_prefs), /datum/record/vore_prefs)
	TEST_ASSERT(with_fields != plain_first, "a declaration with fields is an entry of its own")
	TEST_ASSERT_EQUAL(plain_first, plain_after, "the plain declaration is the same entry before and after it")
	TEST_ASSERT_NULL(LAZYACCESS(plain_after.args, "profile_set"), "and it carries no starting fields")
	TEST_ASSERT_EQUAL(LAZYACCESS(with_fields.args, "profile_set"), fields, "while the declaration with fields carries them")
	// The built records: a human declares no fields, a mouse declares its own.
	TEST_ASSERT(mouse.vore_prefs.digest_leave_remains, "the simple mob starts with its own vore field")
	TEST_ASSERT(!H.vore_prefs.digest_leave_remains, "and the human does not take it")
	TEST_ASSERT((pref_setting(H, PREF_SPONT_PREY) != PREF_YES), "or the next one")

#undef PROFILE_SAVES

/// Writes the fixture save with character1's keys overridden, to a scratch path; returns the path.
/proc/test_write_character_save(list/overrides) as text
	var/list/save = json_decode(file2text("code/tests/unit_tests/data/profile_saves/headless_preferences.json"))
	var/list/character = save["character1"]
	for(var/key in overrides)
		character[key] = overrides[key]
	var/static/saves_written = 0
	saves_written++ // each test reseeds rand: the time and a roll alone can name the same file twice
	var/path = "data/profile_saves/[world.realtime]_[saves_written]/preferences.json"
	text2file(json_encode(save), path)
	return path

/// A loaded character keeps its saved name, age and birthday even when the prefs datum has no client (a disconnected
/// player's prefs, a headless load): the save data comes from the savefile, not from client().
/datum/unit_test/pref_load_keeps_saved_name

/datum/unit_test/pref_load_keeps_saved_name/Run()
	var/path = test_write_character_save(list("real_name" = "Tsim Che", "age" = 19, "bday_month" = 3, "bday_day" = 5))
	var/datum/preferences/test_stub/P = allocate(/datum/preferences/test_stub)
	P.load_and_save = TRUE
	P.path = path
	P.load_savefile()
	TEST_ASSERT(P.load_character(1), "the save loads")
	TEST_ASSERT_NULL(P.client(), "the stub has no client")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/name/real_name), "Tsim Che", "the saved name is kept, not re-randomized")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/numeric/human/age), 19, "the saved age is kept")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/numeric/human/bday_month), 3, "the saved birthday month is kept")
	fdel(path)

/// A character whose saved trait budget is the old default of 0 still gets its species' points, so a positive trait is affordable.
/datum/unit_test/pref_trait_budget_from_species

/datum/unit_test/pref_trait_budget_from_species/Run()
	var/path = test_write_character_save(list("starting_trait_points" = 0, "species" = SPECIES_HUMAN, "traits_cheating" = 0))
	var/datum/preferences/test_stub/P = allocate(/datum/preferences/test_stub)
	P.load_and_save = TRUE
	P.path = path
	P.load_savefile()
	TEST_ASSERT(P.load_character(1), "the save loads")
	var/datum/species/human = GLOB.all_species[SPECIES_HUMAN]
	TEST_ASSERT(human.trait_points > 0, "humans have a trait budget")
	TEST_ASSERT_EQUAL(P.trait_point_budget(), human.trait_points, "the budget is the species' points, not the stale saved 0")
	var/datum/preference_editor/trait_picker/picker = GLOB.preference_editors_by_key?["trait_picker"]
	if(picker)
		var/list/data = picker.build_ui_data(P)
		TEST_ASSERT(data["starting_trait_points"] > 0, "the trait picker shows a non-zero budget")
	fdel(path)

/datum/unit_test/pref_trait_variant/Run()
	var/path = test_write_character_save(list("species" = SPECIES_HUMAN))
	var/datum/preferences/test_stub/P = allocate(/datum/preferences/test_stub)
	P.load_and_save = TRUE
	P.path = path
	P.load_savefile()
	TEST_ASSERT(P.load_character(1), "the trait fixture loads")
	var/datum/preference_editor/trait_picker/picker = GLOB.preference_editors_by_key["trait_picker"]
	var/bucket = /datum/preference/typed_list/traits/neu_traits
	var/old_trait = /datum/trait/neutral/addiction_coffee
	var/new_trait = /datum/trait/neutral/addiction_nicotine
	TEST_ASSERT(P.update_preference_by_type(bucket, list(old_trait)), "Initial selection saves")
	var/list/change = list("category" = "neu", "previous" = "[old_trait]", "trait_path" = "[new_trait]")
	TEST_ASSERT_EQUAL(picker.handle_action(P, "replace_trait", change, null), PREF_UPDATE_ACCEPTED, "Replace in one write")
	TEST_ASSERT_EQUAL(picker.handle_action(P, "replace_trait", change, null), PREF_UPDATE_REJECTED, "Reject stale previous selection")
	change["previous"] = "[new_trait]"
	change["trait_path"] = "/datum/trait/neutral/addiction_alcohol"
	TEST_ASSERT_EQUAL(picker.handle_action(P, "replace_trait", change, null), PREF_UPDATE_REJECTED, "Hidden traits stay unavailable")
	var/list/current = P.read_preference(bucket)
	TEST_ASSERT_EQUAL(length(current), 1, "Only the replacement remains")
	TEST_ASSERT(new_trait in current, "Failed swaps preserve the replacement")
	fdel(path)

/datum/unit_test/pref_species_trait_catalog/Run()
	var/path = test_write_character_save(list("species" = SPECIES_HUMAN))
	var/datum/preferences/test_stub/P = allocate(/datum/preferences/test_stub)
	P.load_and_save = TRUE
	P.path = path
	P.load_savefile()
	TEST_ASSERT(P.load_character(1), "the species fixture loads")
	var/datum/preference_editor/trait_picker/picker = GLOB.preference_editors_by_key["trait_picker"]
	var/list/human = editor_static_shared_payload(picker, P)
	var/species_key = /datum/preference/choiced/species
	var/bucket = /datum/preference/typed_list/traits/neu_traits
	var/feet = /datum/trait/positive/hardfeet/xenochimera
	TEST_ASSERT(P.update_preference_by_type(species_key, SPECIES_XENOCHIMERA), "Switch to Xenochimera")
	var/list/chimera = editor_static_shared_payload(picker, P)
	TEST_ASSERT("[feet]" in chimera["neutral_traits"], "Xenochimeras can select Hard Feet")
	for(var/key in chimera["all_traits"])
		var/datum/trait/entry = GLOB.all_traits[text2type(key)]
		if((SPECIES_XENOCHIMERA in entry.allowed_species) && !(SPECIES_HUMAN in entry.allowed_species))
			TEST_ASSERT(!human["all_traits"][key], "Human catalog should omit [entry.name]")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.set_species(SPECIES_XENOCHIMERA)
	TEST_ASSERT(P.update_preference_by_type(bucket, list(feet)), "Pick Hard Feet")
	var/datum/species/S = H.species.produceCopy(P.read_preference(bucket), H, null)
	TEST_ASSERT(S.flags & NO_MINOR_CUT, "Hard Feet protects from glass")
	TEST_ASSERT(S.flags & NO_DNA, "Hard Feet retains existing flags")
	TEST_ASSERT(P.update_preference_by_type(species_key, SPECIES_XENOMORPH_HYBRID), "Switch to Xenomorph Hybrid")
	var/list/hybrid = editor_static_shared_payload(picker, P)
	TEST_ASSERT(!hybrid["all_traits"]["[feet]"], "No stale Hard Feet after switching")
	TEST_ASSERT(!(feet in P.read_preference(bucket)), "Changing species drops the old trait")
	H.set_species(SPECIES_XENOMORPH_HYBRID)
	var/list/castes = list(/datum/trait/neutral/xenomorph_praetorian = 175, /datum/trait/neutral/xenomorph_warrior = 150, /datum/trait/neutral/xenomorph_hunter = 125, /datum/trait/neutral/xenomorph_queen = 200)
	for(var/caste in castes)
		TEST_ASSERT("[caste]" in hybrid["neutral_traits"], "Hybrid catalog includes [caste]")
		TEST_ASSERT(!human["all_traits"]["[caste]"], "Caste is restricted to hybrids")
		TEST_ASSERT(P.update_preference_by_type(bucket, list(caste)), "Pick [caste]")
		S = H.species.produceCopy(P.read_preference(bucket), H, null)
		TEST_ASSERT_EQUAL(S.total_health, castes[caste], "[caste] applies to the constructed species")
		if(caste == /datum/trait/neutral/xenomorph_warrior)
			TEST_ASSERT_EQUAL(S.stun_mod, 0.8, "Warrior stun modifier")
			TEST_ASSERT_EQUAL(S.weaken_mod, 0.8, "Warrior weaken modifier")
		if(caste == /datum/trait/neutral/xenomorph_hunter)
			TEST_ASSERT(H.pass_flags & PASSTABLE, "Hunter can pass tables")
	fdel(path)
