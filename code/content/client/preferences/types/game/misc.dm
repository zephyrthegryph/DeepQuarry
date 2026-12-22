// Toggles

/datum/preference/toggle/browser_dev_tools
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "BrowserDevTools"
	default_value = FALSE
	savefile_identifier = PREFERENCE_PLAYER

/// A developer setting: staff with debug rights only.
/datum/preference/toggle/browser_dev_tools/is_accessible(datum/preferences/preferences)
	. = ..()
	if(!.)
		return
	return check_rights_for(preferences.client(), R_DEBUG)

/datum/preference/toggle/browser_dev_tools/apply_to_client(client/client, value as num)
	if(value)
		winset(client, null, "browser-options=[DEFAULT_CLIENT_BROWSER_OPTIONS],devtools")
	else
		winset(client, null, "browser-options=[DEFAULT_CLIENT_BROWSER_OPTIONS]")

// Text

/datum/preference/text/lastchangelog
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "lastchangelog"
	savefile_identifier = PREFERENCE_PLAYER

/datum/preference/text/lastchangelog/is_accessible(datum/preferences/preferences)
	..()
	return FALSE
