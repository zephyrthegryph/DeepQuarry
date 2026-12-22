/// Preference middleware is code that helps to decentralize complicated preference features.
/datum/preference_middleware
	/// The preferences datum
	var/tmp/datum/preferences/preferences

	/// The key that will be used for get_constant_data().
	/// If null, will use the typepath minus /datum/preference_middleware.
	var/key = null as text|null

	/// Map of ui_act actions -> proc paths to call.
	/// Signature is `(list/params, mob/user) -> TRUE/FALSE.
	/// Return output is the same as ui_act--TRUE if it should update, FALSE if it should not
	var/list/action_delegations //: list(text = text)

/datum/preference_middleware/New(datum/preferences)
	rel_set(src, nameof(preferences), preferences)

	if (isnull(key))
		// + 2 coming from the off-by-one of copytext, and then another from the slash
		key = copytext("[type]", length("[parent_type]") + 2)

/// Append all of these into ui_data
/datum/preference_middleware/proc/get_ui_data(mob/user, output_window_id as text, full = FALSE as num) as /list /*returns: list(text = json)*/
	return list()

/// Append all of these into ui_static_data
/datum/preference_middleware/proc/get_ui_static_data(mob/user) as /list /*returns: list(text = json)*/
	return list()

/// Append all of these into ui_assets
/datum/preference_middleware/proc/get_ui_assets() as /list /*returns: list(/datum/asset|path)*/
	return list()

/// Append all of these into /datum/asset/json/preferences.
/datum/preference_middleware/proc/get_constant_data() as /list /*returns: list(text = list(text))*/
	return null

/// Merge this into the result of compile_character_preferences.
/datum/preference_middleware/proc/get_character_preferences(mob/user) as /list /*returns: list(text = list(text = num))*/
	return null

/// Called every set_preference, returns TRUE if this handled it.
/datum/preference_middleware/proc/pre_set_preference(mob/user, preference /*: text */, value /*: json|path|list(path) */) as num
	return FALSE

/// Called when a character is changed.
/datum/preference_middleware/proc/on_new_character(mob/user) as null
	return

/// The preferences this refers to (a relation view: null once that is deleted).
/datum/preference_middleware/proc/preferences() as /datum/preferences
	return preferences

CAPABILITIES(/datum/preference_middleware)
	ref_one(nameof(preferences))
