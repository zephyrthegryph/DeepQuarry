// migrated: the resleeve and mind-scan consent prefs (the Backup group of the Preferences tab; read by the body backup apply hook).

/datum/preference/toggle/human/resleeve_lock
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "resleeve_lock"
	default_value = FALSE
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE

/datum/preference/toggle/human/resleeve_lock/apply_to_human(mob/living/carbon/human/target, value as num)
	return


/datum/preference/toggle/human/resleeve_scan
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "resleeve_scan"
	default_value = TRUE
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE

/datum/preference/toggle/human/resleeve_scan/apply_to_human(mob/living/carbon/human/target, value as num)
	return


/datum/preference/toggle/human/mind_scan
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	savefile_key = "mind_scan"
	default_value = TRUE
	savefile_identifier = PREFERENCE_CHARACTER
	can_randomize = FALSE

/datum/preference/toggle/human/mind_scan/apply_to_human(mob/living/carbon/human/target, value as num)
	return
