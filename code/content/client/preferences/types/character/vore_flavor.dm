// What the character tastes and smells like, in the words a pred reads ("X tastes of ..."). Saved with the character like
// its other settings; the vore save used to hold them (/datum/vore_preferences/proc/migrate_flavor_to_character() takes an old save's text across).

/datum/preference/text/living/vore_taste
	category = "identity"
	group = "taste_smell"
	savefile_key = "vore_taste"
	savefile_identifier = PREFERENCE_CHARACTER
	applies_live = TRUE
	can_randomize = FALSE
	maximum_value_length = FLAVOR_MAX

/datum/preference/text/living/vore_taste/create_default_value()
	return VORE_FLAVOR_DEFAULT

/datum/preference/text/living/vore_taste/apply_to_living(mob/living/target, value as text)
	target.vore_prefs.vore_taste = value

/datum/preference/text/living/vore_smell
	category = "identity"
	group = "taste_smell"
	savefile_key = "vore_smell"
	savefile_identifier = PREFERENCE_CHARACTER
	applies_live = TRUE
	can_randomize = FALSE
	maximum_value_length = FLAVOR_MAX

/datum/preference/text/living/vore_smell/create_default_value()
	return VORE_FLAVOR_DEFAULT

/datum/preference/text/living/vore_smell/apply_to_living(mob/living/target, value as text)
	target.vore_prefs.vore_smell = value
