/datum/preferences
	COOLDOWN_DECLARE(ui_refresh_cooldown)

// The middleware reads preferences dynamically, beyond the static ui_data read graph.
/datum/preferences/ui_watch_data(datum/tgui/ui)
	..()
	ui.watch_data(src, list(nameof(editor_data_version)))
	if(savefile)
		ui.watch_data(savefile, list(nameof(savefile.load_failed), nameof(savefile.write_failed)))

/datum/preferences/tgui_status(mob/user, datum/tgui_state/state)
	return user.client == client() ? STATUS_INTERACTIVE : STATUS_CLOSE

/datum/preferences/ui_assets(mob/user)
	var/list/assets = list()
	// The FluffStation character editor renders its active category from the compact
	// middleware payload and base64 preview. The legacy preference spritesheet and
	// JSON catalog are only consumed by the game-preferences renderer; sending them
	// on every character-editor cold open was the measured 760 ms asset stall.
	if(current_window != PREFERENCE_TAB_CHARACTER_PREFERENCES)
		assets += get_asset_datum(/datum/asset/simple/preferences)
		assets += get_asset_datum(/datum/asset/spritesheet/preferences)
		assets += get_asset_datum(/datum/asset/json/preferences)

	for (var/datum/preference_middleware/preference_middleware as anything in middleware)
		assets += preference_middleware.get_ui_assets()

	return assets

/datum/preferences/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["active_slot"] = default_slot
	var/list/merged_1 = ui_data_datum_preferences(A.actor, A.output_window_id, A.output_full)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/preferences's window data.
/datum/preferences/proc/ui_data_datum_preferences(mob/user, output_window_id as text, full = FALSE as num) as /list /*returns: list(text = json)*/
	var/list/data = list()

	if(tainted_character_profiles)
		data["character_profiles"] = create_character_profiles()
		set_tainted_character_profiles(FALSE)

	// CharacterSetup consumes current_values/editor patches below. Building the legacy
	// all-preferences structure for that route duplicated the same work and accounted
	// for another ~650 ms in the first-open trace.
	if(current_window != PREFERENCE_TAB_CHARACTER_PREFERENCES)
		data["character_preferences"] = compile_character_preferences(user)

	data["preview_mode"] = !!preview_slot_data
	data["saved_notification"] = !COOLDOWN_FINISHED(src, saved_notification)
	data["persistence"] = !savefile?.path ? "memory" : savefile.load_failed ? "unreadable" : savefile.write_failed ? "failed" : "available"

	// preview assets ship in ui_data so they reach React via the
	// normal polling channel (send_update — ui_data only) instead of via
	// send_full_update (ui_data + static_data + heavy editor catalogs).
	// Posting preview rebuilds through send_full_update was reconciling the
	// entire React tree on every pref edit, which caused interactable
	// elements under the pointer to briefly unmount and the cursor to
	// flicker between pointer / default. Catalogs stay in static_data;
	// preview lives here. The frames are shipped to a window only when its copy is older
	// (preview_version), not on every update: React keeps the last copy it received and
	// only PreviewPane re-renders when a new one arrives.
	// New frames go to every open window: each one's data carries them until the push that reaches them all has run. (They were once
	// versioned per window, keyed by get_open_ui(), which answers the user's first window only: the window on screen could be marked
	// as having frames it never received.)
	data["character_preview_version"] = preview_version
	data["character_preview_background"] = read_preference(/datum/preference/text/human/bgstate)
	if(character_preview_b64 && (preview_unsent || full))
		data["character_preview_assets"] = character_preview_b64

	for(var/datum/preference_middleware/preference_middleware as anything in middleware)
		data += preference_middleware.get_ui_data(user, output_window_id, full)

	data["server_profile"] = list(
		"pre_backend_ms" = open_requested_at ? (REALTIMEOFDAY - open_requested_at) * 100 : 0,
		"preview_render_ms" = last_preview_render_ms,
	)
	set_open_requested_at(null)

	return data

/datum/preferences/ui_static_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	data["character_profiles"] = create_character_profiles()

	// preview assets now ship in ui_data (see /datum/preferences/tgui_data).
	// data["overflow_role"] = SSjob.get_jobType(SSjob.overflow_role).title

	data["window"] = current_window

	for(var/datum/preference_middleware/preference_middleware as anything in middleware)
		data += preference_middleware.get_ui_static_data(user)

	return data

/datum/preferences/proc/ui_act_load(datum/act/op/A) as num
	open_load_dialog(A.actor)
	return TRUE

/datum/preferences/proc/discard_slot_preview() as null
	if(!preview_slot_data)
		return
	set_preview_slot_data(null)
	load_character()
	sanitize_preferences()
	belly_setup_rebuild(null, "character preview discarded")
	update_preview_icon_lazy()
	schedule_data_push()

/datum/preferences/proc/ui_act_preview_slot(datum/act/op/A, owner as text, decision as text) as num
	if(owner != "[REF(src)]-[default_slot]" || selecting_slots || !savefile?.path || savefile.load_failed)
		return OP_REFUSED
	var/slot_key = "character[default_slot]"
	if(decision == "begin")
		if(preview_slot_data || !save_character() || !save_preferences())
			return OP_REFUSED
		if(belly_setup_panel()?.unsaved_changes && !belly_setup_save())
			return OP_REFUSED
		// Isolate nested lists too. Account-level saves may run while a slot is being edited.
		var/list/draft /*: json */ = json_decode(json_encode(savefile.get_entry(slot_key)))
		if(!islist(draft))
			return OP_REFUSED
		set_preview_slot_data(draft)
	else if(!preview_slot_data)
		return OP_REFUSED
	else if(decision == "discard")
		discard_slot_preview()
	else if(decision == "save")
		if(!save_character())
			return OP_REFUSED
		var/list/original = savefile.get_entry(slot_key)
		savefile.set_entry(slot_key, preview_slot_data)
		if(!save_preferences())
			savefile.set_entry(slot_key, original)
			return OP_REFUSED
		set_preview_slot_data(null)
		finish_slot_save()
	else
		return OP_REFUSED
	schedule_data_push()
	return OP_OK

/datum/preferences/proc/ui_act_save(datum/act/op/A, owner) as num
	if(preview_slot_data)
		return OP_REFUSED
	if(!isnull(owner) && owner != "[REF(src)]-[default_slot]")
		return OP_REFUSED
	if(!save_character() || !save_preferences())
		return OP_REFUSED
	finish_slot_save()
	return OP_OK

/datum/preferences/proc/finish_slot_save() as null
	belly_setup_flush("the creator saved")
	COOLDOWN_START(src, saved_notification, 1 SECONDS)

/datum/preferences/proc/ui_act_reload(datum/act/op/A) as num
	if(preview_slot_data)
		return OP_REFUSED
	load_preferences(TRUE)
	load_character()
	client().prefs_vr.load_vore()
	sanitize_preferences()
	belly_setup_rebuild(null, "the creator reloaded the slot")
	return OP_OK

/datum/preferences/proc/ui_act_resetslot(datum/act/op/A) as num
	if(A.step_value("first") != "Yes" || A.step_value("second") != "Yes")
		return FALSE
	reset_slot()
	sanitize_preferences()
	// The slot is gone and slot 1 is open: its vore save is loaded (the bellies were still the reset slot's) and the belly setup follows it.
	client()?.prefs_vr?.load_vore()
	belly_setup_rebuild(null, "the slot was reset")
	return TRUE

/// Why the slot can't be reset, or null: only a player in the lobby may.
/datum/preferences/proc/slot_reset_refusal(datum/act/op/A) as /datum/msg/instance
	if(preview_slot_data)
		return msg_reason("Save or discard the character preview first.")
	return isnewplayer(A.actor) ? null : msg_reason("you can't change your character slot while being in round")

/// The reset questions open only in the lobby.
/datum/preferences/proc/slot_reset_open(datum/act/op/A) as num
	return isnewplayer(A.actor)

/// The second, are-you-sure question opens after a "Yes" to the first.
/datum/preferences/proc/slot_reset_confirmed_once(datum/act/op/A) as num
	return isnewplayer(A.actor) && A.step_value("first") == "Yes"

/datum/preferences/proc/ui_act_copy(datum/act/op/A) as num
	open_copy_dialog(A.actor)
	return TRUE

/// A button of the Game options window: opens the volume mixer.
/datum/preferences/proc/ui_act_open_tool(datum/act/op/A, tool) as num
	var/client/player = A.actor.client
	if(!player || player != client())
		return OP_REFUSED
	switch(tool)
		if(PREF_TOOL_VOLUME)
			player.open_volume_panel()
		else
			return OP_REFUSED
	log_input("Game options: [key_name(A.actor)] opened the [tool] tool.")
	return OP_OK

/datum/preferences/proc/ui_act_refresh_character_preview(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!COOLDOWN_FINISHED(src, ui_refresh_cooldown))
		return FALSE
	update_preview_icon_lazy()
	update_tgui_static_data(user)
	COOLDOWN_START(src, ui_refresh_cooldown, 5 SECONDS)
	return TRUE
// The browser tiles the selected atlas cell independently of subject rendering.

/datum/preferences/proc/ui_act_cycle_background(datum/act/op/A) as num
	var/datum/preference/text/human/bgstate/bg = GLOB.preference_entries[/datum/preference/text/human/bgstate]
	if(bg && length(bg.bgstate_choices))
		var/current = read_preference(/datum/preference/text/human/bgstate) || bg.bgstate_choices[1]
		var/idx = bg.bgstate_choices.Find(current)
		idx = (idx % bg.bgstate_choices.len) + 1
		update_preference_by_type(/datum/preference/text/human/bgstate, bg.bgstate_choices[idx])
		schedule_data_push()
	return OP_OK

/// A window announced a preview version it never received the frames of (it drained its queued messages in one go and rendered only the
/// frameless last one, or its page was replaced): the frames go out again to every open window, or are rendered if there are none yet.
/datum/preferences/proc/ui_act_resend_preview(datum/act/op/A) as num
	log_world("preferences preview ([client_ckey]): a window asked for the frames again (version [preview_version], frames cached [!!character_preview_b64], windows open [length(open_tguis)])")
	if(!character_preview_b64)
		ensure_character_preview("window request")
		return OP_OK
	set_preview_unsent(TRUE)
	schedule_data_push()
	return OP_OK

// Pref-value actions

/datum/preferences/proc/ui_act_set_preference(datum/act/op/A, preference, value_arg) as num
	var/mob/user = A.actor
	var/requested_preference_key = preference
	var/value = value_arg

	for(var/datum/preference_middleware/preference_middleware as anything in middleware)
		if(preference_middleware.pre_set_preference(user, requested_preference_key, value))
			return TRUE

	var/datum/preference/requested_preference = GLOB.preference_entries_by_key[requested_preference_key]
	if(isnull(requested_preference))
		return FALSE

	// SAFETY: `update_preference` performs validation checks
	if(!update_preference(requested_preference, value))
		return FALSE

	return TRUE

/datum/preferences/proc/ui_act_set_color_preference(datum/act/op/A, preference) as num
	var/datum/preference/requested_preference = GLOB.preference_entries_by_key[preference]
	if(!istype(requested_preference, /datum/preference/color))
		return FALSE
	var/picked = A.step_value("color")
	if(isnull(picked))
		return FALSE
	return update_preference(requested_preference, picked)

/// The colour picker opens only for a colour preference.
/datum/preferences/proc/color_pref_valid(datum/act/op/A) as num
	return istype(GLOB.preference_entries_by_key[A.args["preference"]], /datum/preference/color)

/datum/preferences/proc/color_pref_key(datum/act/op/A) as text
	return A.args["preference"]

/datum/preferences/proc/prefs_self(datum/act/op/A) as /datum/preferences
	return src

/datum/preferences/proc/color_pref_default(datum/act/op/A) /*returns: json|path*/
	var/datum/preference/requested_preference = GLOB.preference_entries_by_key[A.args["preference"]]
	return (requested_preference && read_preference(requested_preference.type)) || COLOR_WHITE



/datum/preferences/tgui_close(mob/user)
	if(preview_slot_data)
		discard_slot_preview()
	// Edits already persist as they happen: update_preference() ends every change with
	// end_update_batch() → save_character() + save_preferences(), flushing to the savefile
	// at edit time. The old load_character() + save_preferences() here therefore changed no
	// state — load_character() re-read the whole savefile (which already matched the in-memory
	// cache) and re-ran the priority-order read/sanitize loop, and save_preferences() re-wrote
	// already-written player prefs — costing ~2s of synchronous, blocking savefile I/O on the
	// close click. Keep the preview byte cache warm and queue one async straggler-flush.
	SScharacter_setup.queue_preferences_save(src)
	log_creator_counters("the window closed")
	// A reopened window may have a fresh page: send it the preview again.
	set_preview_unsent(TRUE)
	// The belly setup body lives as long as the window (its unsaved edits are saved first, like every other edit of the creator).
	belly_setup_end("the creator window closed")

/datum/preferences/proc/create_character_profiles() as /list /*returns: list(text|null)*/
	var/list/profiles = list()

	for(var/index in 1 to CONFIG_GET(number/character_slots))
		// TODO: It won't be updated in the savefile yet, so just read the name directly
		// if(index == default_slot)
		// 	profiles += read_preference(/datum/preference/name/real_name)
		// 	continue

		var/tree_key = "character[index]"
		var/save_data = savefile.get_entry(tree_key)
		var/name = save_data?["real_name"]

		if(isnull(name))
			profiles += null
			continue

		profiles += name

	return profiles

/datum/preferences/proc/compile_character_preferences(mob/user) as /list /*returns: list(text = json)*/
	var/list/preferences = list()

	for(var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if(!preference.is_accessible(src))
			continue

		var/value = read_preference(preference.type)
		var/data = preference.compile_ui_data(user, value)

		LAZYINITLIST(preferences[preference.category])
		preferences[preference.category][preference.savefile_key] = data

	for(var/datum/preference_middleware/preference_middleware as anything in middleware)
		var/list/append_character_preferences /*: list(text = list(text = num)) */ = preference_middleware.get_character_preferences(user)
		if(isnull(append_character_preferences))
			continue

		for(var/category in append_character_preferences)
			if(category in preferences)
				preferences[category] += append_character_preferences[category]
			else
				preferences[category] = append_character_preferences[category]

	return preferences

/datum/prompt/choice/preference_slot_reset
	title = "Reset current slot?"
	choices = list("No", "Yes")
	buttons = TRUE
	timeout = 0

/// Logs (PREFS_OPEN_COUNTERS) and resets the counters of one window open: answers sent, catalogs built by the catalog job and inline (an
/// answer that built one: must be 0), tab pages built by the job and inline (an answer for a tab whose page the job had not built yet), preview requests (edits that change the preview) and previews rendered (at most one per request).
/datum/preferences/proc/log_creator_counters(why as text) as null
	log_world("PREFS_OPEN_COUNTERS: [client_ckey] ([why]): [creator_answers_sent] answers sent, [creator_catalogs_built_in_job] catalogs built by the job, [creator_catalogs_built_inline] built inline, tab pages [creator_pages_built_in_job] built by the job and [creator_pages_built_inline] inline, [preview_requests] preview requests, [previews_rendered] previews rendered")
	creator_answers_sent = 0
	creator_catalogs_built_in_job = 0
	creator_catalogs_built_inline = 0
	creator_pages_built_in_job = 0
	creator_pages_built_inline = 0
	preview_requests = 0
	previews_rendered = 0
