// Character employment, medical, and security records.
// Separated from background preferences where it was handled.

/datum/preference/text/human/med_record
	savefile_key = "med_record"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	can_randomize = FALSE
	maximum_value_length = MAX_RECORD_LENGTH

/datum/preference/text/human/med_record/apply_to_human(mob/living/carbon/human/target, value as text)
	target.bio.med_record = value

/datum/preference/text/human/sec_record
	savefile_key = "sec_record"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	can_randomize = FALSE
	maximum_value_length = MAX_RECORD_LENGTH

/datum/preference/text/human/sec_record/apply_to_human(mob/living/carbon/human/target, value as text)
	target.bio.sec_record = value

/datum/preference/text/human/gen_record
	savefile_key = "gen_record"
	savefile_identifier = PREFERENCE_CHARACTER
	category = PREFERENCE_CATEGORY_NON_CONTEXTUAL
	can_randomize = FALSE
	maximum_value_length = MAX_RECORD_LENGTH

/datum/preference/text/human/gen_record/apply_to_human(mob/living/carbon/human/target, value as text)
	target.bio.gen_record = value

// /datum/category_item/player_setup_item/general/records was the Bay-prefs UI
// wrapper for the three record prefs above. New auto-renderer handles them through the
// medical_records group; the records widgets render as longtext editors.
