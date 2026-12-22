/*!
 * External tgui definitions, such as src_object APIs.
 *
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/**
 * public
 *
 * Used to open and update UIs.
 * If this proc is not implemented properly, the UI will not update correctly.
 *
 * required user mob The mob who opened/is using the UI.
 * optional ui datum/tgui The UI to be updated, if it exists.
 * optional parent_ui datum/tgui A parent UI that, when closed, closes this UI as well.
 */

/datum/proc/tgui_interact(mob/user, datum/tgui/ui = null, datum/tgui/parent_ui = null, custom_state = null) /*returns: num|/datum/tgui*/
	// The type's declared interface entries open the window.
	return ui_open(src, user, ui, parent_ui, custom_state)

/// TRUE when `user` is a ghost looking at a window it may not act in: the read-only view (an admin's interactive window is not one).
/proc/tgui_is_observer_view(mob/user, datum/tgui/ui) as num
	return isobserver(user) && (!ui || ui.status != STATUS_INTERACTIVE)

/**
 * public
 *
 * Data to be sent to the UI.
 * This must be implemented for a UI to work.
 *
 * required user mob The mob interacting with the UI.
 *
 * return list Data to be sent to the UI.
 */
/datum/proc/tgui_data(mob/user, datum/tgui/ui, datum/tgui_state/state, full = FALSE as num) as /list /*returns: list(text = json)*/
	. = list()
	if(isatom(src))
		var/atom/A = src
		caps_ui_data(A, user, .) // capabilities add theirs (code/datums/capabilities/)
	present_tgui_data(src, user, ., tgui_is_observer_view(user, ui), ui?.lookup_scope, ui?.window()?.id, full) // the type's ui_data(A) output and its engine capabilities' data (code/engine/present/outputs.dm)

/**
 * public
 *
 * Forces an update on static data. Should be done manually whenever something
 * happens to change static data.
 *
 * required user the mob currently interacting with the ui
 * optional ui ui to be updated
 */
/datum/proc/update_tgui_static_data(mob/user, datum/tgui/ui) as null
	ui = SStgui.try_update_ui(user, src, ui)
	// If there was no ui to update, there's no static data to update either.
	if(!ui)
		ui = SStgui.get_open_ui(user, src)
	if(ui)
		ui.send_full_update()

/**
 * public
 *
 * Will force an update on static data for all viewers.
 * Should be done manually whenever something happens to
 * change static data.
 */
/datum/proc/update_static_data_for_all_viewers() as null
	for (var/datum/tgui/window as anything in open_tguis)
		window.send_full_update()

/// From datum ui_act (usr, action)
ACTION(ui_act, mob/usr_, action as text, FIXED, notice = /datum/notice/ui_act)

/**
 * public
 *
 * Called on a UI when the UI receieves a href.
 * Think of this as Topic().
 *
 * required action string The action/button that has been invoked by the user.
 * required params list A list of parameters attached to the button.
 *
 * return bool If the UI should be updated or not.
 */
/datum/proc/tgui_act(action as text, list/params /*: list(text = json) */, datum/tgui/ui, datum/tgui_state/state, list/receipt /*: list(text = json) */) as num
	SHOULD_CALL_PARENT(TRUE)
	PUBLISH(src, ui_act, usr_ = ui.user, action = action)
	// If UI is not interactive or usr calling Topic is not the UI user, bail.
	if(!ui || ui.status != STATUS_INTERACTIVE)
		if(ui && isobserver(ui.user))
			log_world("UI: [ui.user] (observer) pressed [action] in [src.type]'s window: refused, an observer's window is read-only")
		if(receipt)
			ui?.input_window_result(receipt, ACT_REFUSED)
		return TRUE
	// A window button is an op with a ui_act() binding: it runs first (code/engine/present/outputs.dm, present_ui_act()).
	var/datum/op_result/button = present_ui_act(src, ui.user, action, params, ui)
	if(button)
		if(receipt)
			if(isnull(button.outcome))
				button.window_receipt = receipt
			ui.input_window_result(receipt, button.outcome)
		return TRUE
	// The modal actions every window has (ComplexModal): the answer to, or the close of, the window's current modal (code/library/ui/tgui/modal.dm).
	if(action == OP_UI_MODAL_ANSWER)
		. = tgui_modal_window_answer(src, ui.user, params?["id"], params?["answer"])
		if(receipt)
			ui.input_window_result(receipt, . ? ACT_COMMITTED : ACT_REFUSED)
		return
	if(action == OP_UI_MODAL_CLOSE)
		. = tgui_modal_window_close(src, ui.user, params?["id"])
		if(receipt)
			ui.input_window_result(receipt, . ? ACT_COMMITTED : ACT_REFUSED)
		return
	// The one action every window has: the layout toggle (tgui LayoutToggle) writes the viewer's layout preference
	// (write_preference() validates the value).
	if(action == "change_ui_state")
		var/new_state = params?["new_state"]
		if(istext(new_state) && length(new_state) <= 64)
			var/applied = ui.user?.client?.session?.set_window_layout(new_state)
			if(receipt)
				ui.input_window_result(receipt, applied ? ACT_COMMITTED : ACT_REFUSED)
		else if(receipt)
			ui.input_window_result(receipt, ACT_REFUSED)
		return FALSE
	if(receipt)
		ui.input_window_result(receipt, ACT_REFUSED)
	// No op or forward answers `action`: a client sent a name the window does not declare (the ui_actions lint checks
	// literal act() names; this catches computed ones and stale clients). Logged, never silent.
	log_world("UI: [ui.user] pressed '[action]' in [src.type]'s window: no ui_act() op or forward answers it")
	return FALSE

/**
 * public
 *
 * Called on an object when a tgui object is being created, allowing you to
 * push various assets to tgui, for examples spritesheets.
 *
 * return list List of asset datums or file paths.
 */
/datum/proc/ui_assets(mob/user) as /list /*returns: list(/datum/asset|path)*/
	return list()

/**
 * private
 *
 * The UI's host object (usually src_object).
 * This allows modules/datums to have the UI attached to them,
 * and be a part of another object.
 */
/datum/proc/tgui_host(mob/user) as /datum
	return src // Default src.

/**
 * private
 *
 * The UI's state controller to be used for created uis
 * This is a proc over a var for memory reasons
 */
/datum/proc/tgui_state(mob/user) as /datum/tgui_state
	// interface(state =, rights =): the state the window's declaration carries, else ui_rights (an admin panel); an instance-dependent
	// state overrides this.
	var/datum/tgui_state/declared = interface_state(src)
	if(declared)
		return declared
	if(ui_rights)
		return ADMIN_STATE(ui_rights)
	return GLOB.tgui_default_state

/**
 * global
 *
 * Associative list of JSON-encoded shared states that were set by
 * tgui clients.
 */
/datum/var/tmp/list/tgui_shared_states //: list(text = text)

/**
 * global
 *
 * Tracks open UIs for a user.
 */
/mob/var/list/tgui_open_uis //: list(/datum/tgui)

/**
 * global
 *
 * Tracks open windows for a user.
 */
/client/proc/tgui_window_of(window_id as text) as /datum/tgui_window
	return session?.tgui_windows?[window_id]

/// Forgets one window id (the window datum is not deleted).
/client/proc/tgui_window_drop(window_id as text) as null
	if(session)
		rel_add(session, nameof(session.tgui_windows), null, window_id)

/// The all-interface HTTP chunk manifest has been dispatched to one browser
/// shell for this client. Chromium's cache is shared by that client's shells.
/client/var/tgui_chunk_warm_started = FALSE as num

/**
 * global
 *
 * TRUE if cache was reloaded by tgui dev server at least once.
 */
/client/var/tgui_cache_reloaded = FALSE as num

/**
 * public
 *
 * Called on a UI's object when the UI is closed, not to be confused with
 * client/verb/uiclose(), which closes the ui window
 */
/datum/proc/tgui_close(mob/user) as null

/**
 * verb
 *
 * Called by UIs when they are closed.
 * Must be a verb so winset() can call it.
 *
 * required uiref ref The UI that was closed.
 */
/client/verb/tguiclose(window_id as text) as null
	// Name the verb, and hide it from the user panel.
	set name = "uiclose"
	set hidden = TRUE
	var/mob/user = src?.mob
	if(!user)
		return
	// Close all tgui datums based on window_id.
	SStgui.force_close_window(user, window_id)

/// The messages the client's own stat panel window sends (client/on_stat_panel_message()). It sends many while its tabs fill (a borg's verbs), so it has a budget of its own.
GLOBAL_LIST_INIT(stat_panel_message_types, list("ready", "ping", "log", "Update-Verbs", "Remove-Tabs", "Send-Tabs", "Reset-Tabs", "Set-Tab", "Inspect-Act", "Abilities-Act")) //: list(text)

/// Route verified window startup and column traffic to the bounded panel budget. The page
/// hosts multiple windows, so the outer id alone must never promote an enclosed UI action.
/proc/topic_rate_class(list/href_list /*: list(text = text) */, client/C) as text
	if(!C)
		return TOPIC_RATE_NORMAL
	var/window_id = href_list["window_id"]
	var/datum/tgui_window/window = istext(window_id) ? C.tgui_window_of(window_id) : null
	// Only the client's acquired preferences window can use the edit budget.
	if(window && href_list["tgui"] && window.locked_by()?.interface == "PreferencesMenu")
		var/message_type = href_list["type"]
		switch(message_type)
			if("act/prefetch_categories")
				return TOPIC_RATE_STAT_PANEL
			if("act/editor_action", "act/update_preference")
				return TOPIC_RATE_EDITOR
	return topic_rate_class_of(href_list, C.stat_panel?.id, !!window, window && window == C.tgui_panel?.window)

/// Both the host and stat panel identities come from this client's own window registry.
/proc/topic_rate_class_of(list/href_list /*: list(text = text) */, stat_panel_id as text, window_known as num, column_host = FALSE as num) as text
	// ALLOW(sys_topic_raw_dispatch): the tgui message protocol (tgui=1;type=...), not a datum href action; its messages reach tgui_act().
	if(!href_list["tgui"])
		return TOPIC_RATE_NORMAL
	var/window_id = href_list["window_id"]
	var/type = href_list["type"]
	if(!istext(window_id) || !istext(type))
		return TOPIC_RATE_NORMAL
	// Chunked messages will exceed the normal limit; the window and the client meter them (accept_payload_chunk())
	if(type == "payloadChunk" && window_known)
		return TOPIC_RATE_CHUNK
	// Login opens multiple pages together. Their diagnostics and lifecycle replies
	// used to exhaust the normal click budget before the first tab could initialize.
	if(window_known && (type in list("wm/error", "log", "ready", "ping/reply", "visible")))
		return TOPIC_RATE_STAT_PANEL
	if(window_known && column_host && (type == "col/msg" || type == "col/page"))
		// Bound inspection before metering. Larger envelopes take the ordinary path.
		var/raw = href_list["payload"]
		if(!istext(raw) || length(raw) > TGUI_RATE_ENVELOPE_LIMIT || !rustg_json_is_valid(raw))
			return TOPIC_RATE_NORMAL
		var/list/envelope /*: json */ = json_decode(raw)
		if(!islist(envelope))
			return TOPIC_RATE_NORMAL
		if(type == "col/page")
			return envelope["type"] == "WM-Error" ? TOPIC_RATE_STAT_PANEL : TOPIC_RATE_NORMAL
		window_id = envelope["wid"]
		type = envelope["type"]
		if(!istext(window_id) || !istext(type))
			return TOPIC_RATE_NORMAL
	if(stat_panel_id && window_id == stat_panel_id && (type in GLOB.stat_panel_message_types))
		return TOPIC_RATE_STAT_PANEL
	return TOPIC_RATE_NORMAL

/// A tgui message the server dropped before any window saw it (no usr, the per-minute budget): one line in tgui.log, so a page whose
/// reports never arrive is distinguishable from a page that sent none. Counted per client and logged at most once a minute.
/proc/tgui_topic_dropped(client/C, list/href_list /*: list(text = text) */, why as text) as null
	if(!C || !href_list["tgui"])
		return
	C.tgui_topics_dropped++
	if(!COOLDOWN_FINISHED(C, tgui_drop_log))
		return
	COOLDOWN_START(C, tgui_drop_log, 1 MINUTES)
	log_tgui_lifecycle(C, "Dropped tgui topic '[tgui_client_text(href_list["type"], 40)]' from window [tgui_client_text(href_list["window_id"], 80)] ([why]); [C.tgui_topics_dropped] dropped on this connection so far.", context = "tgui/topic_dropped")

/**
 * Middleware for /client/Topic.
 *
 * return bool Whether the topic is passed (TRUE), or cancelled (FALSE).
 */
/proc/tgui_Topic(href_list /*: list(text = text) */, mob/user) as num
	// Skip non-tgui topics
	// ALLOW(sys_topic_raw_dispatch): the tgui message protocol (tgui=1;type=...), not a datum href action; its messages reach tgui_act().
	if(!href_list["tgui"])
		return FALSE
	var/type = href_list["type"]
	// Unconditionally collect tgui logs
	if(type == "log")
		var/context = href_list["window_id"]
		// ALLOW(sys_topic_raw_dispatch): the tgui message protocol (tgui=1;type=...), not a datum href action; its messages reach tgui_act().
		if (href_list["ns"])
			context += " ([href_list["ns"]])"
		log_tgui(user, href_list["message"],
			context = context)
		log_tgui_client_report(user, list("kind" = "log", "window" = href_list["window_id"], "name" = href_list["ns"], "outcome" = href_list["fatal"] ? "fatal" : "logged", "message" = href_list["message"]), user?.client?.tgui_window_of(href_list["window_id"]), href_list["document_id"])
	// Reload all tgui windows
	if(type == "cacheReloaded")
		#ifdef DEBUG
		if(user.client.address != "127.0.0.1" && user.client.address != "::1")
			return TRUE
		// Every development build may assign new async chunk ids. Refresh the
		// manifest and registrations before any browser is told to reload.
		if(!SStgui.reload_development_chunks())
			return TRUE
		#else
		if(user.client.tgui_cache_reloaded)
			return TRUE
		#endif
		// Mark as reloaded
		user.client.tgui_cache_reloaded = TRUE
		// Notify windows
		var/alist/windows = user.client.session?.tgui_windows || alist()
		for(var/window_id in windows)
			var/datum/tgui_window/window = windows[window_id]
			if (window.status == TGUI_WINDOW_READY)
				window.on_message(type, null, href_list)
		return TRUE
	// Locate window
	var/window_id = href_list["window_id"]
	var/datum/tgui_window/window
	if(window_id)
		window = user.client.tgui_window_of(window_id)
		if(!window)
			log_tgui(user,
				"Error: Couldn't find the window datum, force closing.",
				context = window_id)
			SStgui.force_close_window(user, window_id)
			return TRUE

	// Decode payload
	var/payload
	// ALLOW(sys_topic_raw_dispatch): the tgui message protocol (tgui=1;type=...), not a datum href action; its messages reach tgui_act().
	if(href_list["payload"])
		var/payload_text = href_list["payload"]

		if (!rustg_json_is_valid(payload_text))
			log_tgui(user, "Error: Invalid JSON")
			return TRUE

		payload = json_decode(payload_text)

	// Pass message to window
	if(window)
		window.on_message(type, payload, href_list)
	return TRUE
