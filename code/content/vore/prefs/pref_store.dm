// The preference store: /datum/record/vore_prefs (vore_profile.dm) is the one holder of a character's consent settings. A mob owns
// one (the live settings); a vore save (/datum/vore_preferences, vore.dm) holds one more for the character's slot, and
// pref_decode()/pref_encode() are the only code that turns a record to and from the saved JSON. Nothing outside this file and the
// evaluator (pref_allows.dm) reads or writes a consent field by name: callers ask pref_allows(), the settings panel and the
// setup code use pref_set()/pref_toggle().

/// The record that holds a mob's settings: its own, except for a mob that is no body (a ghost), which has the settings of the
/// character its player has loaded (the vore save's record).
/proc/pref_record_of(mob/M) as /datum/record/vore_prefs
	if(!isliving(M) && M.client?.prefs_vr?.prefs)
		return M.client.prefs_vr.prefs
	return M.vore_prefs

/// The record's setting for a mechanic: PREF_YES, PREF_NO or PREF_ASK.
/proc/pref_setting_of(datum/record/vore_prefs/R, datum/pref_mechanic/M) as num
	var/value = R.get_var_by_name(M.field)
	if(M.flag)
		return (value & M.flag) ? PREF_YES : PREF_NO
	if(value == PREF_ASK)
		return PREF_ASK
	return value ? PREF_YES : PREF_NO

/// A mob's own setting for a mechanic (what its owner chose, not what an actor is allowed: that is pref_allows()).
/proc/pref_setting(mob/owner, mechanic as text) as num
	var/datum/record/vore_prefs/R = istype(owner) ? pref_record_of(owner) : null
	if(!R)
		return PREF_NO
	return pref_setting_of(R, pref_mechanic_of(mechanic))

/// Writes a mob's setting for a mechanic.
/proc/pref_set(mob/owner, mechanic as text, setting as num) as null
	var/datum/record/vore_prefs/R = istype(owner) ? pref_record_of(owner) : null
	if(R)
		pref_record_set(R, pref_mechanic_of(mechanic), setting)

/// Flips a mechanic's setting between yes and no; returns the new setting.
/proc/pref_toggle(mob/owner, mechanic as text) as num
	var/setting = pref_setting(owner, mechanic) == PREF_YES ? PREF_NO : PREF_YES
	pref_set(owner, mechanic, setting)
	return setting

/proc/pref_record_set(datum/record/vore_prefs/R, datum/pref_mechanic/M, setting as num) as null
	var/value = setting
	if(M.flag)
		value = R.get_var_by_name(M.field)
		if(setting == PREF_YES)
			value |= M.flag
		else
			value &= ~M.flag
	else
		value = setting == PREF_ASK ? PREF_ASK : (setting ? PREF_YES : PREF_NO)
	record_write(R, M.field, value)

/// The saved-file keys of a record: every field but the ones the character settings own now (taste and smell).
/proc/pref_saved_fields(datum/record/vore_prefs/R) as /list /*returns: list(text)*/
	var/static/list/not_saved /*: list(text) */ = list("vore_taste", "vore_smell", "pref_grants")
	var/list/fields = list()
	for(var/field in record_fields(R))
		if(!(field in not_saved))
			fields += field
	return fields

/// The record as the saved JSON's settings (lists copied).
/proc/pref_encode(datum/record/vore_prefs/R) as /list /*returns: list(text = json)*/
	var/list/out = list()
	for(var/field in pref_saved_fields(R))
		var/value = R.get_var_by_name(field)
		if(islist(value))
			var/list/L = value
			value = L.Copy()
		out[field] = value
	return out

/// Fills a record from saved JSON: a key that is missing or of the wrong type keeps the record's own default, text and numbers are
/// bounded, so a hand-edited or old file cannot load something the panel could not set.
/proc/pref_decode(datum/record/vore_prefs/R, list/json /*: list(text = list(num|text)|num|text) */) as null
	for(var/field in pref_saved_fields(R))
		if(!(field in json))
			continue
		var/value = json[field]
		var/default = R.get_var_by_name(field)
		if(isnum(default))
			if(!isnum(value))
				continue
		else if(istext(default))
			if(!istext(value))
				continue
		else if(islist(default))
			if(!islist(value))
				continue
		else if(!isnull(value) && !istext(value))
			continue
		if(islist(value))
			var/list/L = value
			value = L.Copy()
		record_write(R, field, value)
	// The rule lists start empty, so the type check above skipped them: take them as saved and let the sanitiser judge each row.
	if(islist(json["pref_rules"]))
		record_write(R, "pref_rules", json["pref_rules"])
	if(islist(json["pref_global_rules"]))
		record_write(R, "pref_global_rules", json["pref_global_rules"])
	if(islist(json["pref_allow_names"]))
		record_write(R, "pref_allow_names", json["pref_allow_names"])
	if(islist(json["pref_block_names"]))
		record_write(R, "pref_block_names", json["pref_block_names"])
	pref_sanitize(R)
	// The latejoin warning answers are saved only when the player chose to keep them.
	if(!R.no_latejoin_vore_warning_persists)
		R.no_latejoin_vore_warning = FALSE
		R.no_latejoin_vore_warning_time = initial(R.no_latejoin_vore_warning_time)
	if(!R.no_latejoin_prey_warning_persists)
		R.no_latejoin_prey_warning = FALSE
		R.no_latejoin_prey_warning_time = initial(R.no_latejoin_prey_warning_time)

/// Bounds a freshly loaded record: settings 0..2, the examine message lists exactly 10 texts, the overlay alpha 0..255.
/proc/pref_sanitize(datum/record/vore_prefs/R) as null
	for(var/id in GLOB.pref_mechanics)
		var/datum/pref_mechanic/M = GLOB.pref_mechanics[id]
		if(M.flag)
			continue
		record_write(R, M.field, clamp(round(R.get_var_by_name(M.field)), PREF_NO, PREF_ASK))
	pref_rules_sanitize(R)
	pref_names_sanitize(R)
	R.max_voreoverlay_alpha = clamp(R.max_voreoverlay_alpha, 0, 255)
	R.soulcatcher_pref_flags = R.soulcatcher_pref_flags & (SOULCATCHER_ALLOW_CAPTURE | SOULCATCHER_ALLOW_TRANSFER | SOULCATCHER_ALLOW_DELETION | SOULCATCHER_ALLOW_DELETION_INSTANT | SOULCATCHER_ALLOW_TAKEOVER)
	R.nutrition_messages = pref_message_list(R.nutrition_messages)
	R.weight_messages = pref_message_list(R.weight_messages)

/// Exactly ten texts, each within the examine limit; a missing one is empty.
/proc/pref_message_list(list/messages /*: list(text) */) as /list /*returns: list(text)*/
	var/list/fixed /*: list(text) */ = list()
	for(var/i in 1 to 10)
		var/entry = i <= length(messages) ? messages[i] : ""
		fixed += copytext(istext(entry) ? entry : "", 1, BELLIES_EXAMINE_MAX + 1)
	return fixed

/// Puts a saved record's settings on a body's record: everything but what a body keeps of its own (what it tastes and smells like, its
/// nutrition and weight examine texts: a player in an animal's body does not take their character's).
/proc/pref_apply_saved(datum/record/vore_prefs/into, datum/record/vore_prefs/from) as null
	var/taste = into.vore_taste
	var/smell = into.vore_smell
	var/list/nutrition /*: list(text) */ = into.nutrition_messages
	var/list/weight /*: list(text) */ = into.weight_messages
	var/nutrition_visible = into.nutrition_message_visible
	var/weight_visible = into.weight_message_visible
	record_copy(into, from)
	into.vore_taste = taste
	into.vore_smell = smell
	into.nutrition_messages = nutrition
	into.weight_messages = weight
	into.nutrition_message_visible = nutrition_visible
	into.weight_message_visible = weight_visible
