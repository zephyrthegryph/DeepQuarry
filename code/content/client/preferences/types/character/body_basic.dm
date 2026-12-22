// migrated: basic body scalar prefs.

/datum/preference/text/human/b_type
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "b_type"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = 8
	var/static/list/b_type_choices = list("A-", "A+", "B-", "B+", "AB-", "AB+", "O-", "O+") //: list(text)

/datum/preference/text/human/b_type/create_default_value()
	return DEFAULT_BLOOD_TYPE

/datum/preference/text/human/b_type/get_pref_choices(datum/preferences/preferences)
	return b_type_choices

/datum/preference/text/human/b_type/apply_to_human(mob/living/carbon/human/target, value as text)
	if(target.dna)
		target.dna.set_b_type(text_or_null(value))



/datum/preference/text/human/blood_reagents
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "blood_reagents"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN
	var/static/list/blood_reagent_choices = list("default", "blood", "ammonia", "vinegar", "milk", "water", "wine") //: list(text)

/datum/preference/text/human/blood_reagents/create_default_value()
	return "blood"

/datum/preference/text/human/blood_reagents/get_pref_choices(datum/preferences/preferences)
	return blood_reagent_choices

/datum/preference/text/human/blood_reagents/apply_to_human(mob/living/carbon/human/target, value as text)
	return


/datum/preference/text/human/h_style
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "hair_style_name"  // disk-key match
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/h_style/create_default_value()
	return "Bald"

/datum/preference/text/human/h_style/get_pref_choices(datum/preferences/preferences)
	return none_first_choices(GLOB.hair_styles_list, "Bald")

/datum/preference/text/human/h_style/get_pref_thumbnails(datum/preferences/preferences)
	return none_style_thumb(sprite_accessory_thumbs(GLOB.hair_styles_list, "_s"), "Bald", preferences)

/datum/preference/text/human/h_style/apply_to_human(mob/living/carbon/human/target, value as text)
	target.looks.set_hair_style(value)


/datum/preference/text/human/f_style
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "facial_style_name"  // disk-key match
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/f_style/create_default_value()
	return "Shaved"

/datum/preference/text/human/f_style/get_pref_choices(datum/preferences/preferences)
	return none_first_choices(GLOB.facial_hair_styles_list, "Shaved")

/datum/preference/text/human/f_style/get_pref_thumbnails(datum/preferences/preferences)
	return none_style_thumb(sprite_accessory_thumbs(GLOB.facial_hair_styles_list, "_s"), "Shaved", preferences)

/datum/preference/text/human/f_style/apply_to_human(mob/living/carbon/human/target, value as text)
	target.looks.set_facial_style(value)



/datum/preference/text/human/grad_style
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "grad_style_name"  // disk-key match
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/grad_style/create_default_value()
	return "none"

/datum/preference/text/human/grad_style/get_pref_choices(datum/preferences/preferences)
	// GLOB.hair_gradients is display-name -> internal-id; the saved pref is the internal id,
	// so flatten the values for the dropdown.
	if(!GLOB.hair_gradients)
		return null
	var/list/out /*: list(text) */ = list()
	for(var/key in GLOB.hair_gradients)
		out += "[GLOB.hair_gradients[key]]"
	return out

/// Each gradient on a sample head of hair; the window composes the two sprites.
/datum/preference/text/human/grad_style/get_pref_thumbnails(datum/preferences/preferences)
	var/datum/sprite_accessory/hair/sample = GLOB.hair_styles_list["Very Long Hair"] || GLOB.hair_styles_list["Long Hair"]
	if(!sample || !GLOB.hair_gradients)
		return null
	var/list/out /*: list(text = list(text = text)) */ = list()
	var/gradient_icon = "[REF('icons/mob/hair_gradients.dmi')]"
	for(var/name in GLOB.hair_gradients)
		var/state = GLOB.hair_gradients[name]
		out[state] = list(
			"icon" = gradient_icon,
			"icon_state" = state,
			"hair_icon" = "[REF(sample.icon)]",
			"hair_state" = "[sample.icon_state]_s",
		)
	return none_style_thumb(out, "none", preferences)

/datum/preference/text/human/grad_style/apply_to_human(mob/living/carbon/human/target, value as text)
	target.looks.set_grad_style(value)


/datum/preference/toggle/human/digitigrade
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "digitigrade"
	default_value = FALSE
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE

/datum/preference/toggle/human/digitigrade/apply_to_human(mob/living/carbon/human/target, value as num)
	target.looks.set_digitigrade(value)


