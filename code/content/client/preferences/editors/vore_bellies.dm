// The Bellies tab of character setup: the open slot's bellies, a summary and the buttons that open the Vore Panel on the creator's belly
// setup body (code/content/client/preferences/belly_setup.dm), save its edits to the slot or discard them. The bellies are edited in the
// Vore Panel itself (setup mode); this tab stores nothing of its own.

/datum/preference_editor/vore_bellies
	key = "vore_bellies"
	data_reads_outside_prefs = TRUE // the body's vore state and the belly setup body, not only the settings
	category = "bellies"
	sort_order = 10

/// The wire shape of /datum/preference_editor/vore_bellies's build_ui_data(): the bellies' names (the setup body's while it exists, else the
/// slot's saved ones), whether the setup body is open and holds unsaved edits, and whether the player has a body in the round.
UI_SCHEMA(pref_editor_vore_bellies, row(slot = int(), bellies = list_of(schema_text()), open = bool(), unsaved = bool(), in_round = bool()))

/datum/preference_editor/vore_bellies/build_ui_data(datum/preferences/preferences)
	var/list/names = list()
	var/mob/body = preferences.belly_setup_body
	if(body)
		for(var/obj/belly/B as anything in body.vore_organs)
			names += B.name
	else
		var/datum/vore_preferences/store = preferences.belly_setup_store()
		for(var/list/blob in store?.belly_prefs)
			var/belly_name = blob[STATE_KEY_VARS]?["name"]
			names += istext(belly_name) ? belly_name : "Stomach"
	var/mob/viewer = preferences.client()?.mob
	return list(
		"slot" = preferences.default_slot,
		"bellies" = names,
		"open" = !!body,
		"unsaved" = !!preferences.belly_setup_panel()?.unsaved_changes,
		"in_round" = !!(viewer && !isnewplayer(viewer)),
	)

/// The tab's buttons: "open" the Vore Panel on the setup body, "save" its edits to the slot, "discard" them (rebuilt from the slot).
/datum/preference_editor/vore_bellies/handle_action(datum/preferences/preferences, action, list/params, mob/user)
	if(!user?.client || user.client != preferences.client())
		return PREF_UPDATE_REJECTED
	switch(action)
		if("open")
			before_action(preferences, user, action)
			return preferences.belly_setup_open(user) ? PREF_UPDATE_ACCEPTED : PREF_UPDATE_REJECTED
		if("save")
			before_action(preferences, user, action)
			return preferences.belly_setup_save(user) ? PREF_UPDATE_ACCEPTED : PREF_UPDATE_REJECTED
		if("discard")
			before_action(preferences, user, action)
			return preferences.belly_setup_rebuild(user, "the player discarded the edits") ? PREF_UPDATE_ACCEPTED : PREF_UPDATE_REJECTED
	return ..()
