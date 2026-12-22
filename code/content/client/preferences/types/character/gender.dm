// Gender/Pronoun preferences for character creation
// Handles biological sex and identifying gender (pronouns)

/// Abstract gender preference type that provides species-aware validation
/datum/preference/choiced/gender
	abstract_type = /datum/preference/choiced/gender
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_MANUALLY_RENDERED
	can_randomize = FALSE
	var/default_species = SPECIES_HUMAN as text

/// FBP check
/datum/preference/choiced/gender/proc/is_fbp(datum/preferences/preferences) as num
	var/list/organ_data /*: list(text = text) */ = preferences?.read_preference(/datum/preference/organ_data)
	if(!organ_data)
		return FALSE
	return organ_data[BP_TORSO] == "cyborg"

/// Get the list of valid bio genders for the species
/datum/preference/choiced/gender/proc/get_valid_biological_genders(datum/preferences/preferences) as /list /*returns: list(text)*/
	var/datum/species/S
	var/species_name = preferences?.read_preference(/datum/preference/choiced/species)
	if(species_name)
		S = GLOB.all_species[species_name]
	if(!S)
		S = GLOB.all_species[SPECIES_HUMAN]
	var/list/possible_genders = S.genders
	if(!is_fbp(preferences))
		return possible_genders
	possible_genders = possible_genders.Copy()
	possible_genders |= NEUTER
	return possible_genders

/datum/preference/choiced/gender/apply_to_human(mob/living/carbon/human/target, value /*: text|num|path */)
	return

/datum/preference/choiced/gender/apply_to_living(mob/living/target, value /*: text|num|path */)
	return

/datum/preference/choiced/gender/apply_to_silicon(mob/living/silicon/target, value /*: text|num|path */)
	return

/datum/preference/choiced/gender/apply_to_animal(mob/living/simple_mob/target, value /*: text|num|path */)
	return

/datum/preference/choiced/gender/biological
	savefile_key = "gender"

// Actual validation happens in pref_deserialize
TYPE_TABLE(/datum/preference/choiced/gender/biological, pref_choices, list(MALE, FEMALE, PLURAL, NEUTER))

/datum/preference/choiced/gender/biological/create_default_value()
	return MALE

/datum/preference/choiced/gender/biological/pref_deserialize(input /*: text|num|path */, datum/preferences/preferences)
	var/list/valid_genders = get_valid_biological_genders(preferences)
	return sanitize_inlist(input, valid_genders, pick(valid_genders))

/datum/preference/choiced/gender/identifying
	savefile_key = "id_gender"

TYPE_TABLE(/datum/preference/choiced/gender/identifying, pref_choices, list(MALE, FEMALE, PLURAL, NEUTER, HERM))

/datum/preference/choiced/gender/identifying/create_default_value()
	return MALE

/datum/preference/choiced/gender/identifying/pref_deserialize(input /*: text|num|path */, datum/preferences/preferences)
	// id_gender is merged into biological gender. We always return the
	// biological value here so any reader of /datum/preference/choiced/gender/
	// identifying sees the same value as biological. The savefile slot still
	// exists for back-compat; old saves with a distinct id_gender are ignored.
	var/bio_gender = preferences?.read_preference(/datum/preference/choiced/gender/biological)
	return bio_gender || MALE
