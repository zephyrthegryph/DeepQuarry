// Contains all of the variables and such to make tg prefs work
/// A player's preferences persist for the round (GLOB.preferences_datums, keyed by ckey): only a forced qdel() removes one.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/preferences)

/datum/preferences

	/// A list of keys that have been updated since the last save.
	var/list/recently_updated_keys //: list(path)

	/// A cache of preference entries to values.
	/// Used to avoid expensive READ_FILE every time a preference is retrieved.
	var/list/value_cache //: list(path = json|path|list(text = path)|list(path))

	/// If set to TRUE, will update character_profiles on the next ui_data tick.
	var/tainted_character_profiles = FALSE as num

	var/current_window = PREFERENCE_TAB_GAME_PREFERENCES as num

	/// A list of instantiated middleware
	var/list/datum/preference_middleware/middleware

/// Applies all PREFERENCE_PLAYER preferences
/datum/preferences/proc/apply_all_client_preferences() as null
	for(var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if(preference.savefile_identifier != PREFERENCE_PLAYER)
			continue

		remove_value_cache(preference.type)
		preference.apply_to_client(client(), read_preference(preference.type))

