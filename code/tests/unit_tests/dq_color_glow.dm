// The emissive level of a character's colours (code/content/client/preferences/types/character/color_glow.dm): saved with the character, applied to the
// body, and drawn as an overlay on the emissive plane at that strength. The Glowing Eyes trait it replaced is migrated.

/// The glowing overlays among a layer's entry (an image, a list of images or null): on the emissive plane and dyed white, which an emissive blocker (dyed black) is not.
/datum/unit_test/proc/dq_cg_emissive(entry)
	. = list()
	var/list/entries = islist(entry) ? entry : list(entry)
	for(var/image/I in entries)
		if(I.plane == PLANE_EMISSIVE && islist(I.color) && I.color[17] == 1)
			. += I

/// A slot saved with the Glowing Eyes trait loads without it, and its eye colour glows fully. A slot without it glows nowhere.
/datum/unit_test/dq_color_glow_trait_save_migrates

/datum/unit_test/dq_color_glow_trait_save_migrates/Run()
	var/datum/preferences/dq_test_stub/plain = dq_palette_test_prefs()
	TEST_ASSERT(!length(plain.read_preference_raw(/datum/preference/color_glow)), "an old save loads with no colour glowing")
	fdel(plain.path)
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs(list("neu_traits" = list("/datum/trait/neutral/glowing_eyes", "/datum/trait/neutral/glowing_body")))
	var/list/levels = P.read_preference_raw(/datum/preference/color_glow)
	TEST_ASSERT_EQUAL(levels["eyes_color"], 100, "the eye colour glows at full")
	TEST_ASSERT_EQUAL(length(levels), 1, "and nothing else does")
	var/list/save_data = P.get_save_data_for_savefile_identifier(PREFERENCE_CHARACTER)
	TEST_ASSERT(!("/datum/trait/neutral/glowing_eyes" in save_data["neu_traits"]), "the trait is gone from the slot")
	TEST_ASSERT("/datum/trait/neutral/glowing_body" in save_data["neu_traits"], "the other traits stay")
	TEST_ASSERT(!ispath(text2path("/datum/trait/neutral/glowing_eyes")), "and the trait has no type any more")
	P.save_character()
	P.savefile.save()
	var/datum/json_savefile/again = new(P.path)
	TEST_ASSERT_EQUAL(again.get_entry("character1")?["color_glow"]?["eyes_color"], 100, "the level is in the saved file")
	fdel(P.path)

/// The editor writes a level, clamped; a name that is not a colour is refused; the human takes the levels and a character with glowing eyes gets the toggle.
/datum/unit_test/dq_color_glow_editor_and_apply

/datum/unit_test/dq_color_glow_editor_and_apply/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/datum/preference_editor/color_glow/editor = new
	TEST_ASSERT_EQUAL(editor.write_level(P, "hair_color", 250), PREF_UPDATE_ACCEPTED, "a level is written")
	TEST_ASSERT_EQUAL(P.read_preference_raw(/datum/preference/color_glow)["hair_color"], 100, "past the top it is full")
	TEST_ASSERT_EQUAL(editor.write_level(P, "tail_color2", 40), PREF_UPDATE_ACCEPTED, "another colour has its own level")
	TEST_ASSERT_EQUAL(editor.write_level(P, "hair_color", 0), PREF_UPDATE_ACCEPTED, "a level of 0 is written")
	TEST_ASSERT(!("hair_color" in P.read_preference_raw(/datum/preference/color_glow)), "and takes the colour off the list")
	TEST_ASSERT_EQUAL(editor.write_level(P, "not_a_colour", 50), PREF_UPDATE_REJECTED, "a name that is not a colour is refused")
	TEST_ASSERT_EQUAL(editor.write_level(P, "eyes_color", "full"), PREF_UPDATE_REJECTED, "so is a level that is not a number")
	TEST_ASSERT_EQUAL(editor.build_ui_data(P)["levels"]["tail_color2"], 40, "the window sees the levels")
	editor.write_level(P, "eyes_color", 70)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	H.set_species(SPECIES_HUMAN)
	var/datum/preference/color_glow/pref = GLOB.preference_entries[/datum/preference/color_glow]
	pref.apply_to_human(H, P.read_preference_raw(/datum/preference/color_glow))
	TEST_ASSERT_EQUAL(H.looks.tail_glow2, 40, "the human takes the tail's level")
	TEST_ASSERT_EQUAL(H.looks.eyes_glow, 70, "and the eyes'")
	TEST_ASSERT(granted(H, granted_verb(/mob/living/carbon/human/proc/toggle_eye_glow)), "glowing eyes bring the toggle")
	H.toggle_eye_glow()
	TEST_ASSERT_EQUAL(H.looks.eyes_glow, 0, "the toggle turns them off")
	H.toggle_eye_glow()
	TEST_ASSERT_EQUAL(H.looks.eyes_glow, 70, "and back to the level the character was made with")
	pref.apply_to_human(H, list())
	TEST_ASSERT(!granted(H, granted_verb(/mob/living/carbon/human/proc/toggle_eye_glow)), "eyes that do not glow have no toggle")
	fdel(P.path)

/// A level above 0 draws the part again on the emissive plane, at the level's alpha; at 0 nothing is drawn.
/datum/unit_test/dq_color_glow_draws_emissive_overlay

/datum/unit_test/dq_color_glow_draws_emissive_overlay/Run()
	test_driver_begin()
	var/mob/living/carbon/human/H = dq_hd_body(list(), "glow")
	H.looks.set_hair_style(dq_profile_style(H, GLOB.hair_styles_list, "Short Hair"))
	refresh_flush()
	var/list/layers = H.look_layers()
	TEST_ASSERT(!length(dq_cg_emissive(layers[EYES_LAYER])), "eyes that do not glow draw no emissive overlay")
	var/list/stray = dq_cg_emissive(layers[ACCESSORY_BLOCKER_LAYER])
	for(var/image/I in stray)
		log_test("color glow: stray overlay [I.icon] [I.icon_state] alpha [I.alpha] color [islist(I.color) ? jointext(I.color, ",") : I.color]")
	TEST_ASSERT(!length(stray), "nor does anything else of a character that does not glow")
	H.looks.set_eyes_glow(50)
	H.looks.set_hair_glow(100)
	H.looks.set_skin_glow(25)
	refresh_flush()
	layers = H.look_layers()
	var/list/eyes = dq_cg_emissive(layers[EYES_LAYER])
	TEST_ASSERT_EQUAL(length(eyes), 1, "glowing eyes draw one emissive overlay")
	var/image/eye = eyes[1]
	TEST_ASSERT_EQUAL(eye.alpha, dq_glow_alpha(50), "at half the strength")
	TEST_ASSERT(length(dq_cg_emissive(layers[HAIR_LAYER])) == 0, "the hair group itself stays on the lit plane")
	var/list/others = dq_cg_emissive(layers[ACCESSORY_BLOCKER_LAYER])
	var/hair_alpha_seen = FALSE
	var/skin_alpha_seen = FALSE
	for(var/image/I in others)
		if(I.alpha == 255)
			hair_alpha_seen = TRUE
		if(I.alpha == dq_glow_alpha(25))
			skin_alpha_seen = TRUE
	TEST_ASSERT(hair_alpha_seen, "full hair glow is an overlay at full alpha")
	TEST_ASSERT(skin_alpha_seen, "and the skin's limbs are overlays at a quarter")
	TEST_ASSERT(length(others) >= 6, "the skin glows limb by limb: [length(others)] overlays")
	TEST_ASSERT_EQUAL(dq_glow_alpha(100), 255, "full is full alpha")
	TEST_ASSERT_EQUAL(dq_glow_alpha(0), 0, "none is none")
	H.looks.set_skin_glow(0)
	H.looks.set_hair_glow(0)
	H.looks.set_eyes_glow(0)
	refresh_flush()
	layers = H.look_layers()
	TEST_ASSERT(!length(dq_cg_emissive(layers[EYES_LAYER])) && !length(dq_cg_emissive(layers[ACCESSORY_BLOCKER_LAYER])), "back at 0 nothing is drawn")
	test_driver_end()


/// A palette slot has a level of its own, written like any other, and it is saved with the character.
/datum/unit_test/dq_color_glow_slot_level_saved

/datum/unit_test/dq_color_glow_slot_level_saved/Run()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/datum/preference_editor/color_glow/editor = new
	TEST_ASSERT_EQUAL(editor.write_level(P, "slot:secondary", 60), PREF_UPDATE_ACCEPTED, "a palette slot takes a level")
	TEST_ASSERT_EQUAL(editor.write_level(P, "slot:nonsense", 60), PREF_UPDATE_REJECTED, "a slot that does not exist is refused")
	TEST_ASSERT_EQUAL(editor.build_ui_data(P)["levels"]["slot:secondary"], 60, "the window sees the slot's level")
	P.save_character()
	P.savefile.save()
	var/datum/json_savefile/again = new(P.path)
	TEST_ASSERT_EQUAL(again.get_entry("character1")?["color_glow"]?["slot:secondary"], 60, "the level is in the saved file")
	editor.write_level(P, "slot:secondary", 0)
	TEST_ASSERT(!("slot:secondary" in P.read_preference_raw(/datum/preference/color_glow)), "0 takes the slot off the list")
	fdel(P.path)

/// A field linked to a glowing slot glows at the slot's level and draws its emissive overlay there; unlinked, it goes back to its own level.
/datum/unit_test/dq_color_glow_linked_field_follows_slot

/datum/unit_test/dq_color_glow_linked_field_follows_slot/Run()
	test_driver_begin()
	var/datum/preferences/dq_test_stub/P = dq_palette_test_prefs()
	var/datum/preference_editor/color_glow/editor = new
	P.update_preference_by_type(/datum/preference/color/human/hair_color, "secondary")
	P.update_preference_by_type(/datum/preference/color/human/tail_color2, "secondary")
	P.update_preference_by_type(/datum/preference/color/human/eyes_color, "#abcdef")
	editor.write_level(P, "hair_color", 20)
	editor.write_level(P, "tail_color2", 15)
	editor.write_level(P, "eyes_color", 35)
	editor.write_level(P, "slot:secondary", 60)
	var/list/levels = P.read_preference(/datum/preference/color_glow)
	TEST_ASSERT_EQUAL(levels["hair_color"], 60, "a linked field reads at the slot's level, not its own")
	TEST_ASSERT_EQUAL(levels["tail_color2"], 60, "every field on the slot does")
	TEST_ASSERT_EQUAL(levels["eyes_color"], 35, "a field with its own colour keeps its own level")
	TEST_ASSERT_EQUAL(P.read_preference_raw(/datum/preference/color_glow)["hair_color"], 20, "and the field's own level is still saved")
	var/mob/living/carbon/human/H = dq_hd_body(list(), "glow")
	H.looks.set_hair_style(dq_profile_style(H, GLOB.hair_styles_list, "Short Hair"))
	var/datum/preference/color_glow/pref = GLOB.preference_entries[/datum/preference/color_glow]
	pref.apply_to_human(H, levels)
	TEST_ASSERT_EQUAL(H.looks.hair_glow, 60, "the human takes the slot's level for the hair")
	TEST_ASSERT_EQUAL(H.looks.tail_glow2, 60, "and the tail")
	refresh_flush()
	var/list/hair_alphas = list()
	for(var/image/I in dq_cg_emissive(H.look_layers()[ACCESSORY_BLOCKER_LAYER]))
		hair_alphas += I.alpha
	TEST_ASSERT(dq_glow_alpha(60) in hair_alphas, "the hair's emissive overlay is drawn at the slot's level")
	// A change of the slot's level is a different cached look, drawn again.
	editor.write_level(P, "slot:secondary", 100)
	pref.apply_to_human(H, P.read_preference(/datum/preference/color_glow))
	refresh_flush()
	hair_alphas = list()
	for(var/image/I in dq_cg_emissive(H.look_layers()[ACCESSORY_BLOCKER_LAYER]))
		hair_alphas += I.alpha
	TEST_ASSERT(255 in hair_alphas, "raising the slot redraws the hair at the new level")
	TEST_ASSERT(!(dq_glow_alpha(60) in hair_alphas), "and the old level is gone")
	// Unlinked, the field is back on its own level.
	P.update_preference_by_type(/datum/preference/color/human/hair_color, "#123456")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/color_glow)["hair_color"], 20, "an unlinked field glows at its own level")
	test_driver_end()
	fdel(P.path)
