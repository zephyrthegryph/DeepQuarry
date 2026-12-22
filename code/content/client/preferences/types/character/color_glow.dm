// How strongly each of a character's colours glows (its emissive level, 0-100, default 0). One saved list: colour field -> level.
// A level above 0 draws the part again on the emissive plane at that strength (human_glow_overlays()), so it shows in the dark.
//
// The keys are the colour fields' savefile keys ("eyes_color", "tail_color2", ...), "ear_secondary_color1" to "ear_secondary_color3"
// for the second ears' channels, and "marking:<name>" for a body marking (one level for all of its zones). A key the list
// lacks is 0, so a save from before the levels existed loads with nothing glowing. A palette slot has a level of its own, under
// "slot:<name>" ("slot:primary"): a field linked to a slot glows at the slot's level, not its own (read_preference() resolves it,
// as it resolves a link to a hex), and keeps its own saved level for when it is unlinked. read_preference_raw() is the stored form.

/// Colour field key -> the profile record var (/datum/record/appearance) that holds its level.
GLOBAL_LIST_INIT(glow_fields, list( //: list(text = text)
	"eyes_color" = "eyes_glow",
	"hair_color" = "hair_glow",
	"facial_color" = "facial_glow",
	"skin_color" = "skin_glow",
	"ears_color1" = "ears_glow",
	"ears_color2" = "ears_glow2",
	"ears_color3" = "ears_glow3",
	"ear_secondary_color1" = "ears2_glow",
	"ear_secondary_color2" = "ears2_glow2",
	"ear_secondary_color3" = "ears2_glow3",
	"tail_color1" = "tail_glow",
	"tail_color2" = "tail_glow2",
	"tail_color3" = "tail_glow3",
	"wing_color1" = "wing_glow",
	"wing_color2" = "wing_glow2",
	"wing_color3" = "wing_glow3",
))

/// The savefile key a body marking's level is kept under.
/proc/glow_marking_key(marking) as text
	return "marking:[marking]"

/// The savefile key a palette slot's level is kept under.
/proc/glow_slot_key(slot as text) as text
	return "slot:[slot]"

/// Whether `key` names something that can glow: a colour field, a palette slot, or a body marking that exists.
/proc/glow_key_valid(key) as num
	if(!istext(key))
		return FALSE
	if(key in GLOB.glow_fields)
		return TRUE
	if(copytext(key, 1, 6) == "slot:")
		return !!color_slot_type(copytext(key, 6))
	if(copytext(key, 1, 9) != "marking:")
		return FALSE
	return !!GLOB.body_marking_styles_list[copytext(key, 9)]

/// A level as a whole number from 0 to 100; anything else is 0.
/proc/glow_clamp(level as num) as num
	return isnum(level) ? clamp(round(level), 0, 100) : 0

/// The level `key` has in `levels` (0 when it has none).
/proc/glow_level_of(list/levels /*: list(num) */, key as text) as num
	return islist(levels) ? glow_clamp(levels[key]) : 0

/// The palette slot a stored colour names, or null when it is a hex.
/proc/glow_slot_of(stored as text) as text
	if(!istext(stored))
		return null
	var/slot = lowertext(stored)
	return color_slot_type(slot) ? slot : null

/// Sets `key` in `levels` to `level` (0 takes it off the list).
/proc/glow_put(list/levels /*: list(num) */, key as text, level as num) as null
	if(level)
		levels[key] = level
	else
		levels -= key

/// A level as the alpha of its emissive overlay.
/proc/glow_level_alpha(level as num) as num
	return round(clamp(level, 0, 100) * 255 / 100)

/datum/preference/color_glow
	savefile_key = "color_glow"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE

/datum/preference/color_glow/create_default_value()
	return list()

/// Every level a save holds that names something that can glow, clamped; the rest is dropped.
/datum/preference/color_glow/proc/clean(input as text) as /list /*returns: list(text = num)*/
	. = list()
	if(!islist(input))
		return
	for(var/key in input)
		var/level = glow_clamp(input[key])
		if(level && glow_key_valid(key))
			.[key] = level

/// The levels the characters draws: every field linked to a palette slot at the slot's level (0 included), the rest at their own.
/// A marking's level follows the slot its marking-level colour links to.
/datum/preference/color_glow/resolve_read(list/value /*: list(json|path) */, datum/preferences/preferences)
	if(!islist(value))
		return value
	var/list/out = value.Copy()
	for(var/key in GLOB.glow_fields)
		var/datum/preference/color/color_pref = GLOB.preference_entries_by_key[key]
		if(!istype(color_pref))
			continue
		var/slot = color_pref.linked_slot(preferences.read_preference_raw(color_pref.type))
		if(slot)
			glow_put(out, key, glow_level_of(value, glow_slot_key(slot)))
	var/list/markings = preferences.read_preference_raw(/datum/preference/body_markings)
	for(var/marking in markings)
		var/list/zones = markings[marking]
		var/slot = islist(zones) ? glow_slot_of(zones["color"]) : null
		if(slot)
			glow_put(out, glow_marking_key(marking), glow_level_of(value, glow_slot_key(slot)))
	return out

/datum/preference/color_glow/pref_deserialize(input as text, datum/preferences/preferences)
	return clean(input)

/datum/preference/color_glow/pref_serialize(input as text)
	return islist(input) ? check_list_copy(input) : list()

/datum/preference/color_glow/is_valid(value as text)
	return islist(value)

/datum/preference/color_glow/sanitize(value as text, datum/preferences/preferences)
	return clean(value)

/datum/preference/color_glow/apply_to_human(mob/living/carbon/human/target, value as text)
	var/list/levels = islist(value) ? value : list()
	var/datum/record/appearance/looks = target.looks
	looks.set_eyes_glow(glow_level_of(levels, "eyes_color"))
	looks.set_eyes_glow_base(looks.eyes_glow)
	looks.set_hair_glow(glow_level_of(levels, "hair_color"))
	looks.set_facial_glow(glow_level_of(levels, "facial_color"))
	looks.set_skin_glow(glow_level_of(levels, "skin_color"))
	looks.set_ears_glow(glow_level_of(levels, "ears_color1"))
	looks.set_ears_glow2(glow_level_of(levels, "ears_color2"))
	looks.set_ears_glow3(glow_level_of(levels, "ears_color3"))
	looks.set_ears2_glow(glow_level_of(levels, "ear_secondary_color1"))
	looks.set_ears2_glow2(glow_level_of(levels, "ear_secondary_color2"))
	looks.set_ears2_glow3(glow_level_of(levels, "ear_secondary_color3"))
	looks.set_tail_glow(glow_level_of(levels, "tail_color1"))
	looks.set_tail_glow2(glow_level_of(levels, "tail_color2"))
	looks.set_tail_glow3(glow_level_of(levels, "tail_color3"))
	looks.set_wing_glow(glow_level_of(levels, "wing_color1"))
	looks.set_wing_glow2(glow_level_of(levels, "wing_color2"))
	looks.set_wing_glow3(glow_level_of(levels, "wing_color3"))
	// A character made with glowing eyes can switch them off and on.
	if(looks.eyes_glow_base)
		grant(target, granted_verb(/mob/living/carbon/human/proc/toggle_eye_glow), target)
	else
		revoke(target, granted_verb(/mob/living/carbon/human/proc/toggle_eye_glow), target)

/datum/preference/color_glow/apply_to_living(mob/living/target, value as text)
	return
/datum/preference/color_glow/apply_to_silicon(mob/living/silicon/target, value as text)
	return
/datum/preference/color_glow/apply_to_animal(mob/living/simple_mob/target, value as text)
	return

// ---- the creator's side: one editor writes a level ----
//
// Wire action:
//   "set_glow" { key, level }   the colour field, "slot:<name>" or "marking:<name>", and 0-100

/datum/preference_editor/color_glow
	key = "color_glow"
	category = "appearance"
	group = "ears"
	sort_order = 46
	display_name = "Colour glow"
	pref_keys = list("color_glow")

/// The wire shape of /datum/preference_editor/color_glow's build_ui_data(): colour key (or "slot:<name>") -> level, what glows; the stored levels, links unresolved.
UI_SCHEMA(pref_editor_color_glow, row(levels = map_of(schema_text(), num())))

/datum/preference_editor/color_glow/build_ui_data(datum/preferences/preferences)
	return list("levels" = preferences.read_preference_raw(/datum/preference/color_glow) || list())

/// Sets one colour's level (0 removes it).
/datum/preference_editor/color_glow/proc/write_level(datum/preferences/preferences, key as text, level as num|text) as num
	if(!glow_key_valid(key) || !isnum(level))
		return PREF_UPDATE_REJECTED
	var/list/levels = (preferences.read_preference_raw(/datum/preference/color_glow) || list()).Copy()
	glow_put(levels, key, glow_clamp(level))
	preferences.update_preference_by_type(/datum/preference/color_glow, levels)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/color_glow/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user)
	if(action != "set_glow")
		return ..()
	var/list/typed = payload_args(src, params, list("key" = schema_text(80), "level" = null))
	if(!typed)
		return PREF_UPDATE_REJECTED
	before_action(preferences, user, action)
	return write_level(preferences, typed["key"], typed["level"])
