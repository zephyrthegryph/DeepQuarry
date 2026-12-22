// migrated: language scalar prefs.
// alternate_languages/language_custom_keys remain
// as monolithic lists for now (composite data — separate refactor).

/datum/preference/numeric/human/extra_languages
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "extra_languages"
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	minimum = 0
	maximum = 10

/datum/preference/numeric/human/extra_languages/create_default_value()
	return 0

/datum/preference/numeric/human/extra_languages/apply_to_human(mob/living/carbon/human/target, value as num)
	return


/datum/preference/text/human/preferred_language
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "preflang"   // disk-key match for existing savefiles
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE
	maximum_value_length = MAX_NAME_LEN

/datum/preference/text/human/preferred_language/create_default_value()
	return LANGUAGE_GALCOM

/datum/preference/text/human/preferred_language/get_pref_choices(datum/preferences/preferences)
	if(!GLOB.all_languages)
		return null
	// only surface languages the player can actually speak: their
	// species default plus everything in alternate_languages. The old "every
	// language ever" list was overwhelming and let the player pick a tongue
	// their character would never know.
	var/list/out /*: list(text) */ = list()
	var/list/picked /*: list(text) */ = preferences?.read_preference(/datum/preference/alternate_languages)
	if(islist(picked))
		for(var/name in picked)
			var/datum/language/L = GLOB.all_languages[name]
			if(istype(L) && !(L.name in out))
				out += L.name
	// Species default — pull from the currently-picked species so the dropdown
	// always offers at least one safe value even with no alternates picked.
	var/species_name = preferences?.read_preference(/datum/preference/choiced/species)
	var/datum/species/S = GLOB.all_species[species_name]
	if(S?.default_language)
		var/datum/language/D = GLOB.all_languages[S.default_language]
		if(istype(D) && !(D.name in out))
			out += D.name
	// Galactic Common as a universal fallback so the dropdown is never empty
	// for a freshly-loaded character with no alternate_languages set.
	if(!length(out))
		var/datum/language/C = GLOB.all_languages[LANGUAGE_GALCOM]
		if(istype(C))
			out += C.name
	return out

/// Preserve valid choices. Prefer Common when known, otherwise use the species language.
/datum/preference/text/human/preferred_language/sanitize(value as text, datum/preferences/preferences)
	var/list/known /*: list(text) */ = preferences.known_language_names()
	if(value in known)
		return value
	return (LANGUAGE_GALCOM in known) ? LANGUAGE_GALCOM : preferences.species_language_name()

/datum/preference/text/human/preferred_language/apply_to_human(mob/living/carbon/human/target, value as text)
	return
