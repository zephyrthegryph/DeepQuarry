// The emissive level of a character's colours (code/content/client/preferences/types/character/color_glow.dm): saved with the character, applied to the
// body, and drawn as an overlay on the emissive plane at that strength. The Glowing Eyes trait it replaced is migrated.

/// The glowing overlays among a layer's entry (an image, a list of images or null): on the emissive plane and dyed white, which an emissive blocker (dyed black) is not.
/datum/unit_test/proc/cg_emissive(entry) as /list
	. = list()
	var/list/entries = islist(entry) ? entry : list(entry)
	for(var/image/I in entries)
		if(I.plane == PLANE_EMISSIVE && islist(I.color) && I.color[17] > 0)
			. += I

/// The glowing overlays of the mob's own list (ACCESSORY_BLOCKER_LAYER) that are the eyes': the head's eye sprite on the emissive plane.
/datum/unit_test/proc/cg_eye_glow(mob/living/carbon/human/H, list/layers) as /list
	. = list()
	var/obj/item/organ/external/head/head_organ = H.limb_tagged(BP_HEAD)
	for(var/image/I in cg_emissive(layers[ACCESSORY_BLOCKER_LAYER]))
		if(head_organ && I.icon == head_organ.eye_icon_location && I.icon_state == head_organ.eye_icon)
			. += I

/// A slot saved with the Glowing Eyes trait loads without it, and its eye colour glows fully. A slot without it glows nowhere.
/datum/unit_test/color_glow_trait_save_migrates

/datum/unit_test/color_glow_trait_save_migrates/Run()
	var/datum/preferences/test_stub/plain = palette_test_prefs()
	TEST_ASSERT(!length(plain.read_preference_raw(/datum/preference/color_glow)), "an old save loads with no colour glowing")
	fdel(plain.path)
	var/datum/preferences/test_stub/P = palette_test_prefs(list("neu_traits" = list("/datum/trait/neutral/glowing_eyes", "/datum/trait/neutral/glowing_body")))
	var/list/levels = P.read_preference_raw(/datum/preference/color_glow)
	TEST_ASSERT_EQUAL(levels["eyes_color"], 100, "the eye colour glows at full")
	TEST_ASSERT_EQUAL(length(levels), 1, "and nothing else does")
	var/list/save_data = P.get_save_data_for_savefile_identifier(PREFERENCE_CHARACTER)
	TEST_ASSERT(!("/datum/trait/neutral/glowing_eyes" in save_data["neu_traits"]), "the trait is gone from the slot")
	TEST_ASSERT("/datum/trait/neutral/glowing_body" in save_data["neu_traits"], "the other traits stay")
	TEST_ASSERT(!ispath(text2type("/datum/trait/neutral/glowing_eyes")), "and the trait has no type any more")
	P.save_character()
	P.savefile.save()
	var/datum/json_savefile/again = new(P.path)
	TEST_ASSERT_EQUAL(again.get_entry("character1")?["color_glow"]?["eyes_color"], 100, "the level is in the saved file")
	fdel(P.path)

/// The editor writes a level, clamped; a name that is not a colour is refused; the human takes the levels and a character with glowing eyes gets the toggle.
/datum/unit_test/color_glow_editor_and_apply

/datum/unit_test/color_glow_editor_and_apply/Run()
	var/datum/preferences/test_stub/P = palette_test_prefs()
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
/datum/unit_test/color_glow_draws_emissive_overlay

/datum/unit_test/color_glow_draws_emissive_overlay/Run()
	test_driver_begin()
	var/mob/living/carbon/human/H = hd_body(list(), "glow")
	H.looks.set_hair_style(profile_style(H, GLOB.hair_styles_list, "Short Hair"))
	refresh_flush()
	var/list/layers = H.look_layers()
	TEST_ASSERT(!length(cg_emissive(layers[EYES_LAYER])), "eyes that do not glow draw no emissive overlay")
	var/list/stray = cg_emissive(layers[ACCESSORY_BLOCKER_LAYER])
	for(var/image/I in stray)
		log_test("color glow: stray overlay [I.icon] [I.icon_state] alpha [I.alpha] color [islist(I.color) ? jointext(I.color, ",") : I.color]")
	TEST_ASSERT(!length(stray), "nor does anything else of a character that does not glow")
	H.looks.set_eyes_glow(50)
	H.looks.set_hair_glow(100)
	H.looks.set_skin_glow(25)
	refresh_flush()
	layers = H.look_layers()
	TEST_ASSERT(!length(cg_emissive(layers[EYES_LAYER])), "the eye glow is not inside the eyes layer's picture")
	var/list/eyes = cg_eye_glow(H, layers)
	TEST_ASSERT_EQUAL(length(eyes), 1, "glowing eyes draw one emissive overlay among the mob's own")
	var/image/eye = eyes[1]
	TEST_ASSERT_EQUAL(emissive_strength_of(eye.color), glow_level_alpha(50), "at half the strength")
	TEST_ASSERT(length(cg_emissive(layers[HAIR_LAYER])) == 0, "the hair group itself stays on the lit plane")
	var/list/others = cg_emissive(layers[ACCESSORY_BLOCKER_LAYER])
	var/hair_alpha_seen = FALSE
	var/skin_alpha_seen = FALSE
	for(var/image/I in others)
		if(emissive_strength_of(I.color) == 255)
			hair_alpha_seen = TRUE
		if(emissive_strength_of(I.color) == glow_level_alpha(25))
			skin_alpha_seen = TRUE
	TEST_ASSERT(hair_alpha_seen, "full hair glow is an overlay at full alpha")
	TEST_ASSERT(skin_alpha_seen, "and the skin's limbs are overlays at a quarter")
	TEST_ASSERT(length(others) >= 6, "the skin glows limb by limb: [length(others)] overlays")
	TEST_ASSERT_EQUAL(glow_level_alpha(100), 255, "full is full alpha")
	TEST_ASSERT_EQUAL(glow_level_alpha(0), 0, "none is none")
	H.looks.set_skin_glow(0)
	H.looks.set_hair_glow(0)
	H.looks.set_eyes_glow(0)
	refresh_flush()
	layers = H.look_layers()
	TEST_ASSERT(!length(cg_emissive(layers[EYES_LAYER])) && !length(cg_emissive(layers[ACCESSORY_BLOCKER_LAYER])), "back at 0 nothing is drawn")
	test_driver_end()


/// A palette slot has a level of its own, written like any other, and it is saved with the character.
/datum/unit_test/color_glow_slot_level_saved

/datum/unit_test/color_glow_slot_level_saved/Run()
	var/datum/preferences/test_stub/P = palette_test_prefs()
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
/datum/unit_test/color_glow_linked_field_follows_slot

/datum/unit_test/color_glow_linked_field_follows_slot/Run()
	test_driver_begin()
	var/datum/preferences/test_stub/P = palette_test_prefs()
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
	var/mob/living/carbon/human/H = hd_body(list(), "glow")
	H.looks.set_hair_style(profile_style(H, GLOB.hair_styles_list, "Short Hair"))
	var/datum/preference/color_glow/pref = GLOB.preference_entries[/datum/preference/color_glow]
	pref.apply_to_human(H, levels)
	TEST_ASSERT_EQUAL(H.looks.hair_glow, 60, "the human takes the slot's level for the hair")
	TEST_ASSERT_EQUAL(H.looks.tail_glow2, 60, "and the tail")
	refresh_flush()
	var/list/hair_alphas = list()
	for(var/image/I in cg_emissive(H.look_layers()[ACCESSORY_BLOCKER_LAYER]))
		hair_alphas += emissive_strength_of(I.color)
	TEST_ASSERT(glow_level_alpha(60) in hair_alphas, "the hair's emissive overlay is drawn at the slot's level")
	// A change of the slot's level is a different cached look, drawn again.
	editor.write_level(P, "slot:secondary", 100)
	pref.apply_to_human(H, P.read_preference(/datum/preference/color_glow))
	refresh_flush()
	hair_alphas = list()
	for(var/image/I in cg_emissive(H.look_layers()[ACCESSORY_BLOCKER_LAYER]))
		hair_alphas += emissive_strength_of(I.color)
	TEST_ASSERT(255 in hair_alphas, "raising the slot redraws the hair at the new level")
	TEST_ASSERT(!(glow_level_alpha(60) in hair_alphas), "and the old level is gone")
	// Unlinked, the field is back on its own level.
	P.update_preference_by_type(/datum/preference/color/human/hair_color, "#123456")
	TEST_ASSERT_EQUAL(P.read_preference(/datum/preference/color_glow)["hair_color"], 20, "an unlinked field glows at its own level")
	test_driver_end()
	fdel(P.path)

/// A character whose skin does not glow but one marking does: the emissive plane holds only that marking's sprite, never a limb's own sprite, so the rest of the
/// character stays in the dark. (A limb sprite on the emissive plane lights the whole limb, and a marking that is a copy of the limb does the same.)
/datum/unit_test/color_glow_marking_only_lights_the_marking

/datum/unit_test/color_glow_marking_only_lights_the_marking/Run()
	test_driver_begin()
	var/mob/living/carbon/human/H = hd_body(list(), "marking glow")
	var/datum/sprite_accessory/marking/style = GLOB.body_marking_styles_list["Tattoo (Campbell, Arms/Legs)"]
	TEST_ASSERT(style && length(style.body_parts), "a marking style to wear exists")
	TEST_ASSERT(H.add_marking(style, "#ff0000"), "the marking is worn")
	var/list/marked = list()
	for(var/part in style.body_parts)
		var/obj/item/organ/external/O = H.organs_by_name[part]
		if(!O || !O.markings[style.name])
			continue
		var/list/entry = O.markings[style.name].Copy()
		entry["glow"] = 80
		O.set_markings_at(style.name, entry)
		marked += O
	TEST_ASSERT(length(marked), "a limb wears the marking")
	TEST_ASSERT_EQUAL(H.looks.skin_glow, 0, "the skin does not glow")
	refresh_flush()
	var/list/glows = cg_emissive(H.look_layers()[ACCESSORY_BLOCKER_LAYER])
	TEST_ASSERT(length(glows), "the glowing marking draws on the emissive plane")
	var/list/marking_states = list()
	for(var/obj/item/organ/external/O as anything in marked)
		marking_states += "[style.icon_state]-[O.organ_tag]"
	var/list/limb_states = list()
	for(var/obj/item/organ/external/O in H.organs)
		limb_states += O.icon_name
	for(var/image/I in glows)
		log_test("marking glow: emissive overlay [I.icon] [I.icon_state] alpha [I.alpha]")
		TEST_ASSERT(I.icon_state in marking_states, "the emissive plane holds only the marking, not [I.icon_state] of [I.icon]")
		TEST_ASSERT(!(I.icon_state in limb_states), "no bare limb sprite ([I.icon_state]) is on the emissive plane")
		TEST_ASSERT_EQUAL(emissive_strength_of(I.color), glow_level_alpha(80), "at the marking's level")
	TEST_ASSERT_EQUAL(length(glows), length(marking_states), "one overlay per marked limb")
	test_driver_end()

/// The saved character that showed the whole body lit: skin on Primary (a level of its own), a marking and the tail/wings on Secondary, eyes on Tertiary.
/// Whatever the slot levels, only the parts linked to a glowing slot draw on the emissive plane.
/datum/unit_test/color_glow_slot_linked_marking_real_save

/datum/unit_test/color_glow_slot_linked_marking_real_save/Run()
	test_driver_begin()
	var/datum/preferences/test_stub/P = palette_test_prefs(list(
		"species" = "Unathi", "digitigrade" = 1, "skin_color" = "primary", "hair_color" = "primary", "eyes_color" = "tertiary",
		"palette_linked" = TRUE, "palette_primary" = "#f29f04", "palette_secondary" = "#c66ba0", "palette_tertiary" = "#e23272",
		"body_markings" = list("Full Wide Chest Fur (Vulp)" = list("torso" = list("on" = 1, "color" = "secondary"), "groin" = list("on" = 1, "color" = "secondary"), "color" = "secondary")),
		"color_glow" = list("eyes_color" = 100, "slot:secondary" = 100, "slot:tertiary" = 100),
	))
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	P.copy_to(H)
	refresh_flush()
	TEST_ASSERT_EQUAL(H.looks.skin_glow, 0, "the skin on Primary does not glow")
	var/list/layers = H.look_layers()
	var/marking_overlays = 0
	for(var/layer in 1 to length(layers))
		for(var/image/I in cg_emissive(layers[layer]))
			if(findtext("[I.icon_state]", "vulp_fullchestplus"))
				marking_overlays++
				TEST_ASSERT_EQUAL(emissive_strength_of(I.color), 255, "the marking glows at Secondary's level")
				continue
			TEST_ASSERT(I.plane == PLANE_EMISSIVE && layer == ACCESSORY_BLOCKER_LAYER, "only the marking and the eyes glow, not [I.icon_state] of [I.icon]")
	TEST_ASSERT_EQUAL(marking_overlays, 2, "the torso and groin zones of the marking glow, and nothing else of the body")
	fdel(P.path)
	test_driver_end()

/// The emissive plane flattens every plane, and a FLOAT_LAYER overlay takes its parent's layer, so a floor object's blocker (a catwalk: DECAL_LAYER, plane under the mobs)
/// used to outrank a mob's own emissive and punch its mesh out of the mob's glow. A mob's blocker and glows draw above every floor-level layer.
/datum/unit_test/emissive_mob_sorts_over_floor_blockers

/datum/unit_test/emissive_mob_sorts_over_floor_blockers/Run()
	var/turf/T = test_floor()
	var/obj/structure/catwalk/walk = allocate(/obj/structure/catwalk, T)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	H.looks.set_skin_glow(50)
	H.looks.set_eyes_glow(100)
	refresh_flush()
	var/walk_layer = walk.layer
	var/mob_overlays = 0
	var/list/own = list()
	if(H.em_block)
		TEST_ASSERT(H.em_block.layer > walk_layer, "the mob's blocker (layer [H.em_block.layer]) sorts over the catwalk's blocker (layer [walk_layer])")
		mob_overlays++
	var/list/layers = H.look_layers()
	for(var/layer in 1 to length(layers))
		var/entry = layers[layer]
		own += islist(entry) ? entry : list(entry)
	for(var/image/I in own)
		if(I.plane != PLANE_EMISSIVE)
			continue
		mob_overlays++
		TEST_ASSERT(I.layer > walk_layer, "the mob's emissive overlay [I.icon_state] (layer [I.layer]) sorts over the catwalk's blocker (layer [walk_layer])")
	TEST_ASSERT(mob_overlays >= 2, "the mob has emissive overlays to compare: [mob_overlays]")
	// Every object standing on a plane under the mobs is below a mob's emissive (effects aside).
	for(var/path in typesof(/obj) - typesof(/obj/effect)) // map markers and effects are invisible, with layer 99 and no blocker
		var/obj/O = path
		if(initial(O.plane) <= MOB_PLANE && initial(O.layer) >= EMISSIVE_MOB_LAYER)
			TEST_FAIL("[path] (plane [initial(O.plane)], layer [initial(O.layer)]) would sort over a mob's emissive overlays")

/// One pixel (r, g, b, a, each 0-1) through a 20-entry colour matrix, the way BYOND applies it: row i of the first sixteen entries is what input channel i adds to each output channel, the last four are added.
/datum/unit_test/proc/cg_matrix_apply(list/matrix /*: list(num) */, r as num, g as num, b as num, a as num) as /list
	var/list/in_px = list(r, g, b, a)
	. = list(0, 0, 0, 0)
	for(var/out in 1 to 4)
		var/sum = matrix[16 + out]
		for(var/inp in 1 to 4)
			sum += in_px[inp] * matrix[4 * (inp - 1) + out]
		.[out] = sum

/// What the emissive plane's mask leaves of an opaque white sprite pixel drawn with `matrix` (the overlay's colour): the opacity of the hole it cuts in the darkness.
/datum/unit_test/proc/cg_mask_alpha(list/matrix /*: list(num) */)
	var/list/px = cg_matrix_apply(matrix, 1, 1, 1, 1)
	return cg_matrix_apply(GLOB.em_mask_matrix, px[1], px[2], px[3], px[4])[4]

/// A glow level is the opacity of the hole its overlay cuts in the darkness: 2% is barely there, 100% is fully lit, a blocker cuts nothing. (Strength used to ride on the atom's
/// alpha, which the mask ignores, so any level above 0 lit the part fully.)
/datum/unit_test/color_glow_level_scales_the_mask

/datum/unit_test/color_glow_level_scales_the_mask/Run()
	for(var/level in list(0, 1, 2, 10, 25, 50, 80, 100))
		var/mutable_appearance/glow = emissive_appearance('icons/effects/effects.dmi', "nothing", EMISSIVE_MOB_LAYER, glow_level_alpha(level), KEEP_APART)
		TEST_ASSERT_EQUAL(glow.alpha, 255, "the overlay is drawn opaque at level [level]; its strength is in the colour")
		var/expected = level / 100
		var/got = cg_mask_alpha(glow.color)
		TEST_ASSERT(abs(got - expected) <= 1 / 255 + 0.0001, "level [level] cuts a hole of [expected], not [got]")
		TEST_ASSERT_EQUAL(emissive_strength_of(glow.color), glow_level_alpha(level), "level [level]: the strength reads back")
	TEST_ASSERT(cg_mask_alpha(GLOB.emissive_color) == 1, "an emissive at full strength cuts a fully opaque hole")
	TEST_ASSERT_EQUAL(cg_mask_alpha(GLOB.em_block_color), 0, "a blocker cuts no hole, whatever its alpha")
	var/list/half_blocker = cg_matrix_apply(GLOB.em_block_color, 1, 1, 1, 0.3)
	TEST_ASSERT_EQUAL(cg_matrix_apply(GLOB.em_mask_matrix, half_blocker[1], half_blocker[2], half_blocker[3], half_blocker[4])[4], 0, "a translucent blocker cuts no hole either")
	var/list/low = cg_matrix_apply(emissive_color_at(5), 1, 1, 1, 1)
	TEST_ASSERT_EQUAL(low[4], 1, "a weak emissive stays opaque, so over a blocker it shows at its own strength")

/// The user's saved Unathi (eyes on Tertiary, Tertiary glowing): the eyes draw one emissive overlay at full strength, from a sprite that has pixels, and no
/// whole-body blocker of the mob covers it: they share one layer and the blocker is the earlier overlay.
/datum/unit_test/color_glow_eyes_real_save

/datum/unit_test/color_glow_eyes_real_save/Run()
	test_driver_begin()
	var/datum/preferences/test_stub/P = palette_test_prefs(list(
		"species" = "Unathi", "digitigrade" = 1, "skin_color" = "primary", "hair_color" = "primary", "eyes_color" = "tertiary",
		"palette_linked" = TRUE, "palette_primary" = "#f29f04", "palette_secondary" = "#c66ba0", "palette_tertiary" = "#e23272",
		"color_glow" = list("eyes_color" = 100, "slot:tertiary" = 100),
	))
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	P.copy_to(H)
	refresh_flush()
	TEST_ASSERT_EQUAL(H.looks.eyes_glow, 100, "the eyes on Tertiary take its level")
	var/obj/item/organ/external/head/head_organ = H.limb_tagged(BP_HEAD)
	log_test("eyes: head [head_organ] eye_icon [head_organ?.eye_icon] at [head_organ?.eye_icon_location], should_have_organ [H.should_have_organ(O_EYES)], dispersed [H.species.dispersed_eyes]")
	var/list/layers = H.look_layers()
	TEST_ASSERT(!length(cg_emissive(layers[EYES_LAYER])), "the eye glow is not inside the eyes layer, where the mob's buffer would take it")
	var/list/eyes = cg_eye_glow(H, layers)
	TEST_ASSERT_EQUAL(length(eyes), 1, "the glowing eyes draw one emissive overlay among the mob's own, with the marking glows")
	TEST_ASSERT(eyes[1] in layers[ACCESSORY_BLOCKER_LAYER], "in the list of the mob's own overlays")
	var/image/eye = eyes[1]
	log_test("eye glow: [eye.icon] [eye.icon_state] layer [eye.layer] plane [eye.plane] strength [emissive_strength_of(eye.color)]")
	TEST_ASSERT_EQUAL(emissive_strength_of(eye.color), 255, "at the Tertiary level")
	var/list/states = icon_states(eye.icon)
	TEST_ASSERT(eye.icon_state in states, "the eye sprite [eye.icon_state] exists in [eye.icon]")
	TEST_ASSERT(H.em_block, "a human has its own emissive blocker")
	TEST_ASSERT_EQUAL(H.em_block.layer, eye.layer, "the body's blocker and the eye glow share one layer, so they stay one run among other mobs")
	TEST_ASSERT(cg_blocker_precedes_glows(H), "the body's blocker is drawn before every glow of the mob (same layer: the overlay order decides), so it never covers the eyes")
	fdel(P.path)
	test_driver_end()

/// True when every emissive overlay of the mob sits on EMISSIVE_MOB_LAYER and every glow among them comes after a blocker in the mob's overlay list.
/datum/unit_test/proc/cg_blocker_precedes_glows(mob/M) as num
	var/seen_blocker = FALSE
	var/glows = 0
	for(var/image/I as anything in M.overlays.Copy())
		if(I.plane != PLANE_EMISSIVE)
			continue
		if(I.layer != EMISSIVE_MOB_LAYER)
			TEST_FAIL("[M]'s emissive overlay [I.icon_state] is on layer [I.layer], not the shared EMISSIVE_MOB_LAYER: it would sort against other mobs' emissive by that layer, not by the mob")
			return FALSE
		if(islist(I.color) && I.color[17] > 0)
			glows++
			if(!seen_blocker)
				return FALSE
		else
			seen_blocker = TRUE
	return glows > 0

/// Two glowing characters, one in front of the other: each one's emissive overlays (blocker, marking and eye glows) draw on one shared layer, the blocker first, so the
/// plane's sort keeps each character's overlays one run and orders the runs as it orders the mobs. (A glow on a higher layer than another mob's blocker would draw over
/// that mob whoever stands in front.)
/datum/unit_test/color_glow_mobs_stack_as_units

/datum/unit_test/color_glow_mobs_stack_as_units/Run()
	test_driver_begin()
	var/datum/preferences/test_stub/P = palette_test_prefs(list(
		"species" = "Unathi", "digitigrade" = 1, "skin_color" = "primary", "hair_color" = "primary", "eyes_color" = "tertiary",
		"palette_linked" = TRUE, "palette_primary" = "#f29f04", "palette_secondary" = "#c66ba0", "palette_tertiary" = "#e23272",
		"color_glow" = list("eyes_color" = 100, "slot:tertiary" = 100, "slot:primary" = 100),
	))
	var/turf/T = test_floor()
	var/mob/living/carbon/human/back = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/front = allocate(/mob/living/carbon/human, T)
	P.copy_to(back)
	P.copy_to(front)
	refresh_flush()
	for(var/mob/living/carbon/human/H in list(back, front))
		TEST_ASSERT(H.em_block, "[H] has its own emissive blocker")
		TEST_ASSERT_EQUAL(H.em_block.layer, EMISSIVE_MOB_LAYER, "[H]'s blocker is on the shared emissive layer")
		TEST_ASSERT(cg_blocker_precedes_glows(H), "[H]'s overlays on the emissive plane are on one layer, the blocker before every glow")
	fdel(P.path)
	test_driver_end()
