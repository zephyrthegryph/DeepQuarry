// Organ data preference for character creation
// Stores an assoc list mapping organ tags to their prosthetic/modified status.
// Values can be: null (normal), "cyborg", "amputated", FBP_ASSISTED, FBP_MECHANICAL, or FBP_DIGITAL.

/datum/preference/organ_data
	savefile_key = "organ_data"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE

/datum/preference/organ_data/create_default_value()
	return list()

/datum/preference/organ_data/pref_deserialize(input /*: list(text = text) */, datum/preferences/preferences)
	if(!islist(input))
		return list()
	// Older slots could save a missing head or torso. Preserve other limb choices.
	for(var/limb in list(BP_HEAD, BP_TORSO))
		if(input[limb] == "amputated")
			input -= limb
	return input

/datum/preference/organ_data/pref_serialize(input /*: list(text = text) */)
	if(!islist(input))
		return list()
	return check_list_copy(input)

/datum/preference/organ_data/is_valid(value /*: list(text = text) */)
	return islist(value) && value[BP_HEAD] != "amputated" && value[BP_TORSO] != "amputated"

/datum/preference/organ_data/apply_to_human(mob/living/carbon/human/target, value /*: list(text = text) */)
	return // handled by /datum/preference_apply_hook/organs (apply_hooks/organs.dm)

/datum/preference/organ_data/apply_to_living(mob/living/target, value /*: list(text = text) */)
	return

/datum/preference/organ_data/apply_to_silicon(mob/living/silicon/target, value /*: list(text = text) */)
	return

/datum/preference/organ_data/apply_to_animal(mob/living/simple_mob/target, value /*: list(text = text) */)
	return
