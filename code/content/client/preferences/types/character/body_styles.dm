// migrated: body-style + character preview prefs.

/datum/preference/text/human/ear_style
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "ear_style"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/ear_style/create_default_value()
	return null

/datum/preference/text/human/ear_style/get_pref_choices(datum/preferences/preferences)
	return sprite_accessory_names(GLOB.ear_styles_list)

/datum/preference/text/human/ear_style/get_pref_thumbnails(datum/preferences/preferences)
	return part_style_thumbs(GLOB.ear_styles_list, preferences)

/datum/preference/text/human/ear_style/apply_to_human(mob/living/carbon/human/target, value as text)
	return


/datum/preference/text/human/ear_secondary_style
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "ear_secondary_style"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/ear_secondary_style/create_default_value()
	return null

/datum/preference/text/human/ear_secondary_style/get_pref_choices(datum/preferences/preferences)
	return sprite_accessory_names(GLOB.ear_styles_list)

/datum/preference/text/human/ear_secondary_style/get_pref_thumbnails(datum/preferences/preferences)
	return part_style_thumbs(GLOB.ear_styles_list, preferences)

/datum/preference/text/human/ear_secondary_style/apply_to_human(mob/living/carbon/human/target, value as text)
	return


/datum/preference/text/human/tail_style
	widget = PREF_WIDGET_THUMBGRID
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "tail_style"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/tail_style/create_default_value()
	return null

/datum/preference/text/human/tail_style/get_pref_choices(datum/preferences/preferences)
	var/list/choices /*: list(text) */ = sprite_accessory_names(GLOB.tail_styles_list)
	choices -= initial(/datum/sprite_accessory/tail/invisible::name)
	return choices

/datum/preference/text/human/tail_style/pref_deserialize(input as text, datum/preferences/preferences)
	if(input == initial(/datum/sprite_accessory/tail/invisible::name))
		return ""
	return ..()

/// A null runtime style permits a species fallback. Explicit None suppresses it.
/datum/preferences/proc/selected_tail_style() as /datum/sprite_accessory
	var/style = read_preference(/datum/preference/text/human/tail_style)
	if(!style)
		return GLOB.tail_styles_list[/datum/sprite_accessory/tail/invisible]
	var/list/styles /*: list(text = /datum/sprite_accessory|null) */ = get_available_styles(GLOB.tail_styles_list)
	return styles[style]

/// The tail styles with None as the bare body (as the ears and wings have), and the Legs picker's Normal and Digitigrade (it shows the taur bodies among the tails' thumbnails and leaves the None body out).
/datum/preference/text/human/tail_style/get_pref_thumbnails(datum/preferences/preferences)
	var/list/out = part_style_thumbs(GLOB.tail_styles_list, preferences)
	out["plantigrade"] = list("layers" = body_thumb_layers(preferences))
	out["digitigrade"] = list("layers" = body_thumb_layers(preferences, digitigrade = TRUE))
	return out

/datum/preference/text/human/tail_style/apply_to_human(mob/living/carbon/human/target, value as text)
	return


/datum/preference/text/human/wing_style
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "wing_style"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/wing_style/create_default_value()
	return null

/datum/preference/text/human/wing_style/get_pref_choices(datum/preferences/preferences)
	return sprite_accessory_names(GLOB.wing_styles_list)

/datum/preference/text/human/wing_style/get_pref_thumbnails(datum/preferences/preferences)
	return part_style_thumbs(GLOB.wing_styles_list, preferences)

/datum/preference/text/human/wing_style/apply_to_human(mob/living/carbon/human/target, value as text)
	return

/// The style choices of a sprite_accessory global: instance names, what a saved style holds and the apply hook looks up.
/proc/sprite_accessory_names(list/accessory_list /*: list(path = /datum/sprite_accessory/ears) */) /*returns: list(text)*/
	if(!accessory_list)
		return null
	var/list/out /*: list(text) */ = list()
	for(var/key in accessory_list)
		var/datum/sprite_accessory/S = accessory_list[key]
		if(istype(S))
			out += S.name
	return out

// / Shared helper: build a {style_name -> {icon, icon_state}} payload from a
/// sprite_accessory global. Lives on /datum/preferences so any subtype can call it.
/// `state_suffix`: what the drawing code appends to icon_state (hair and beards are drawn from "<state>_s").
/proc/sprite_accessory_thumbs(list/accessory_list, state_suffix = "" as text) as /list /*returns: list(text = list(text = null|num|text))*/
	if(!accessory_list)
		return null
	var/list/out /*: list(text = list(text = null|num|text)) */ = list()
	for(var/key in accessory_list)
		var/datum/sprite_accessory/S = accessory_list[key]
		if(!istype(S) || !S.icon)
			continue
		out[S.name] = list(
			"icon" = "[REF(S.icon)]",
			"icon_state" = "[S.icon_state][state_suffix]",
			"channels" = S.get_color_channel_count(),
			"taur" = istaurtail(S),
		)
	return out


/// The character's body as thumbnail layers, bottom first: the species' parts (its custom base's for a custom species),
/// in the body's gender, the legs and feet digitigrade when `digitigrade`. A species with a chosen skin colour names
/// it "skin" with the blend its body uses; the window fills in the colour. Drawn by the None style of a part and by the
/// Normal and Digitigrade legs, so they show the body the way the other styles show their sprites.
/proc/body_thumb_layers(datum/preferences/preferences, digitigrade = FALSE as num) as /list /*returns: list(list(text = json|/file|/icon))*/
	var/datum/species/S = GLOB.all_species[preferences?.read_preference(/datum/preference/choiced/species)]
	if(S?.name == SPECIES_CUSTOM)
		S = GLOB.all_species[preferences.read_preference(/datum/preference/text/human/custom_base)] || S
	if(!S)
		S = GLOB.all_species[SPECIES_HUMAN]
	if(!S)
		return list()
	var/gender = preferences?.read_preference(/datum/preference/choiced/gender/biological) == FEMALE ? "f" : "m"
	var/tint = (S.appearance_flags & HAS_SKIN_COLOR) ? "skin" : null
	var/blend = S.color_mult ? "multiply" : "add"
	var/static/list/leg_states /*: list(text) */ = list("r_leg", "l_leg", "r_foot", "l_foot")
	var/list/out = list()
	for(var/state in leg_states + list("groin_[gender]", "torso_[gender]", "r_arm", "l_arm", "r_hand", "l_hand", "head_[gender]"))
		var/file = (digitigrade && (state in leg_states)) ? S.icodigi : S.icobase
		if(!file)
			continue
		out += list(list("icon" = "[REF(file)]", "icon_state" = state, "color" = tint, "blend" = blend))
	return out

/// The character's own body for the marking try-on preview: the layers of body_thumb_layers() with the skin colour filled in, the way the
/// window would, so a marking is shown on this species, gender and skin and not a generic human.
/proc/own_body_layers(datum/preferences/preferences) as /list /*returns: list(list(text = json|/file|/icon))*/
	var/skin = preferences?.read_preference(/datum/preference/color/human/skin_color) || "#ffffff"
	var/list/out = list()
	for(var/list/layer as anything in body_thumb_layers(preferences))
		var/list/copy = layer.Copy()
		if(copy["color"] == "skin")
			copy["color"] = skin
		out += list(copy)
	return out

/// The character's hair as one preview layer (null for the "none" style or a style without a sprite), drawn over the markings.
/proc/own_hair_layer(datum/preferences/preferences) as /list /*returns: list(text = text)*/
	var/datum/sprite_accessory/hair/hair_style = GLOB.hair_styles_list[preferences?.read_preference(/datum/preference/text/human/h_style)]
	if(!istype(hair_style) || !hair_style.icon || hair_style.name == "Bald")
		return null
	return list(
		"icon" = "[REF(hair_style.icon)]",
		"icon_state" = "[hair_style.icon_state]_s",
		"color" = preferences.read_preference(/datum/preference/color/human/hair_color) || "#ffffff",
		"blend" = "multiply",
	)

/// A part's style thumbnails with None as the body without the part: its layers sit under every other style's sprite.
/proc/part_style_thumbs(list/accessory_list /*: list(path = /datum/sprite_accessory/ears) */, datum/preferences/preferences) as /list /*returns: list(text = list(text = json|/file|/icon))*/
	var/list/out = sprite_accessory_thumbs(accessory_list) || list()
	out[""] = list("layers" = body_thumb_layers(preferences), "base" = TRUE)
	return out

/// The choices of a part whose "none" style is saved under an older name (Bald, Shaved): a value -> label list with that style first, labelled
/// "None", then the others under their own names. The saved value stays the style's name.
/proc/none_first_choices(list/styles, none_key as text) as /list /*returns: list(text)*/
	if(!styles)
		return null
	var/list/out = list()
	if(none_key in styles)
		out[none_key] = "None"
	for(var/key in styles)
		if(key == none_key)
			continue
		out[key] = key
	return out

/// A style that means "none" (Bald, Shaved, no gradient) shown as the body without the part, so its box matches the rest.
/// Keeps the style's channel count when it has a thumbnail already.
/proc/none_style_thumb(list/thumbs /*: list(text = list(text = text)) */, none_key as text, datum/preferences/preferences) as /list /*returns: list(text = list(text = text))*/
	if(!thumbs)
		thumbs = list()
	var/list/old /*: list(text = text) */ = thumbs[none_key]
	var/list/entry = list("layers" = body_thumb_layers(preferences))
	if(old && !isnull(old["channels"]))
		entry["channels"] = old["channels"]
	thumbs[none_key] = entry
	return thumbs

/datum/preference/text/human/bgstate
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "bgstate"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN
	// own the choice list here so get_pref_choices() returns it directly.
	var/static/list/bgstate_choices = list("steel", "000", "midgrey", "FFF", "white", "techmaint", "desert", "grass", "snow") //: list(text)

/datum/preference/text/human/bgstate/create_default_value()
	return "steel"

/datum/preference/text/human/bgstate/get_pref_choices(datum/preferences/preferences)
	return bgstate_choices

/datum/preference/text/human/bgstate/get_widget(datum/preferences/preferences)
	return PREF_WIDGET_DROPDOWN

/datum/preference/text/human/bgstate/apply_to_human(mob/living/carbon/human/target, value as text)
	return


// What the preview mannequin wears: the loadout, the job outfit. Both default on; the character setup's
// "Show loadout" / "Show job outfit" switches write them.
/datum/preference/toggle/human/preview_loadout
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "preview_loadout"
	savefile_identifier = PREFERENCE_CHARACTER
	default_value = TRUE
	can_randomize = FALSE

/datum/preference/toggle/human/preview_loadout/apply_to_human(mob/living/carbon/human/target, value as num)
	return

/datum/preference/toggle/human/preview_job
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "preview_job"
	savefile_identifier = PREFERENCE_CHARACTER
	default_value = TRUE
	can_randomize = FALSE

/datum/preference/toggle/human/preview_job/apply_to_human(mob/living/carbon/human/target, value as num)
	return


/datum/preference/toggle/human/animations_toggle
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "animations_toggle"
	default_value = FALSE
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE

/datum/preference/toggle/human/animations_toggle/apply_to_human(mob/living/carbon/human/target, value as num)
	return


// Ears, tail and wings are optional: an empty value (the default) means the character has none, and the
// character setup's "Remove" writes it. Any other value must still be one of the styles on offer.
/datum/preference/text/human/ear_style/validate(datum/preferences/preferences, value as text)
	return !value || ..()

/datum/preference/text/human/ear_secondary_style/validate(datum/preferences/preferences, value as text)
	return !value || ..()

/datum/preference/text/human/tail_style/validate(datum/preferences/preferences, value as text)
	return !value || ..()

/datum/preference/text/human/wing_style/validate(datum/preferences/preferences, value as text)
	return !value || ..()
