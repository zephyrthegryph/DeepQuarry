// General holder prefs
/datum/preference/toggle/holder
	abstract_type = /datum/preference/toggle/holder

/datum/preference/toggle/holder/is_accessible(datum/preferences/preferences)
	. = ..(preferences)
	if(!.)
		return

	return check_rights_for(preferences.client(), R_HOLDER)

/datum/preference/toggle/holder/play_adminhelp_ping
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "SOUND_ADMINHELP"
	default_value = TRUE
	savefile_identifier = PREFERENCE_PLAYER
