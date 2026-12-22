/*!
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/**
 * tgui_panel datum
 * Hosts tgchat and other nice features.
 */
/datum/tgui_panel
	var/tmp/client/client
	var/datum/tgui_window/window
	var/broken = FALSE as num
	var/initialized_at = 0 as num
	var/oldchat = FALSE as num
	/// A long entry's packets received so far (speech.dm handle_packets()).
	var/tmp/list/partial_packets //: list(text = list(text))
	/// Each client notifies on protected playback, so this prevents spamming admins.
	var/static/admins_warned = 0 as num // COOLDOWN, shared by every panel
	/// This client's budget for tgui.log (allow_client_log()): the minute's window, what it let through, what it turned away.
	COOLDOWN_DECLARE(client_log_window)
	var/client_log_used = 0 as num
	var/client_log_dropped = 0 as num

CAPABILITIES(/datum/tgui_panel)
	owns_one(nameof(window), /datum/tgui_window)
	ref_one(nameof(client))

/// The browse document survives a browser refresh. The JS instance changes on every navigation.
/datum/tgui_window/panel
	var/instance as text|null
	var/subscribed_document as text|null
	var/list/previous_instances //: list(text)

/// Startup errors and telemetry may precede the column bundle's subscription.
/// Keep the queue and the silent-page watch intact until that document is ready.
/datum/tgui_window/panel/became_ready()
	if(document_id && subscribed_document == document_id)
		return ..()

/datum/tgui_window/panel/on_message(type as text, payload, href_list)
	if(type != "ready" || status == TGUI_WINDOW_CLOSED || (href_list?["document_id"] && href_list["document_id"] != document_id))
		return ..()
	var/token = islist(payload) ? payload["instance"] : null
	if(!istext(token) || !length(token) || length(token) > 80)
		// A legacy page has only the browse token. A bare retry cannot replace a live page.
		token = is_ready() && instance ? instance : document_id
	if(token == instance)
		send_message("panel/ack", list("instance" = token))
		log_tgui_lifecycle(client(), "Acknowledged repeated ready for [token].", window = src)
		return
	if(previous_instances && (token in previous_instances))
		log_tgui_lifecycle(client(), "Ignored retired panel instance [token].", window = src)
		return
	if(instance)
		LAZYADD(previous_instances, instance)
		if(length(previous_instances) > 16)
			previous_instances.Cut(1, 2)
	instance = "[token]"
	subscribed_document = document_id
	send_message("panel/ack", list("instance" = token))
	return ..()

/datum/tgui_panel/New(client/client, id as text)
	rel_set(src, nameof(client), client)
	rel_set(src, nameof(window), new /datum/tgui_window/panel(client, id))
	window.subscribe_messages(src, PROC_REF(on_message))

/datum/tgui_panel/Del()
	window?.unsubscribe(src)
	window?.close()
	return ..()

/**
 * public
 *
 * TRUE if panel is initialized and ready to receive messages.
 */
/datum/tgui_panel/proc/is_ready() as num
	return !broken && window.is_ready()

/**
 * public
 *
 * Initializes tgui panel.
 */
/datum/tgui_panel/proc/initialize(force = FALSE as num) as null
	initialize_window()

/// The page, its bundle (CSS and JS) and fonts go out now, at connect, like the stat panel's: a timer here waited for the whole
/// server init (timers start with the kernel), so the chat pane sat white and showed unstyled text until then. Only the chat
/// spritesheet waits for a timer: building it can sleep (ensure_ready), and the constructor never waits.
/datum/tgui_panel/proc/initialize_window() as null
	STAMP(src, initialized_at, CLOCK_WORLD)
	// Perform a clean initialization
	window.initialize(
		strict_mode = TRUE,
		inline_js = "Byond.panelInstance = Date.now().toString(36) + '-' + Math.random().toString(36).slice(2);",
		assets = list(
			get_asset_datum(/datum/asset/simple/tgui_panel),
		))
	window.send_asset(get_asset_datum(/datum/asset/simple/namespaced/fontawesome))
	window.send_asset(get_asset_datum(/datum/asset/simple/namespaced/tgfont))
	after(src, 1 TICKS, PROC_REF(send_chat_spritesheet))
	// Other setup
	request_telemetry()
	after(src, 5 SECONDS, PROC_REF(on_initialize_timed_out))

/datum/tgui_panel/proc/send_chat_spritesheet() as null
	window.send_asset(get_asset_datum(/datum/asset/spritesheet_batched/chat))

/**
 * private
 *
 * Called when initialization has timed out.
 */
/datum/tgui_panel/proc/on_initialize_timed_out() as null
	// Currently does nothing but sending a message to old chat.
	// SEND_TEXT(client, span_userdanger("Failed to load fancy chat, click <a href='byond://?src=[REF(src)];reload_tguipanel=1'>HERE</a> to attempt to reload it."))

/**
 * private
 *
 * Callback for handling incoming tgui messages.
 */
/datum/tgui_panel/proc/on_message(type as text, payload /*: json */, href_list /*: list(text = text) */) as num
	if(type == "col/page")
		// The column page's own messages (window_dock.dm).
		var/page_ok = column_page_message(payload)
		var/page_type = islist(payload) ? tgui_client_text(payload["type"], 40) : null
		// A page's own reports (WM-Error) are written by their handler; every other message, and every drop, is a line here.
		if(!page_ok || page_type != "WM-Error")
			log_tgui_lifecycle(client(), "Column page message [page_type || "none"] from document [tgui_client_text(href_list?["document_id"], 120)]: [page_ok ? "handled" : "dropped (not a message of the column page)"].", window = window, context = "column_page")
		return TRUE
	if(type == "col/msg")
		// A message from one of the column page's windows (the stat panel, a docked interface): to that window (column_part.dm).
		var/routed = column_message(payload)
		var/message_type = islist(payload) ? tgui_client_text(payload["type"], 40) : null
		// A window's acts and replies to the server's ping are the steady traffic; every other message, and every drop, is a line.
		if(!routed || !(copytext(message_type, 1, 5) == "act/" || message_type == "ping/reply"))
			log_tgui_lifecycle(client(), "Column window message [message_type || "none"] for [islist(payload) ? tgui_client_text(payload["wid"], 80) : "none"] from document [tgui_client_text(href_list?["document_id"], 120)]: [routed ? "handed to its window" : "dropped (no such column window of this client, or a malformed message)"].", window = window, context = "column_page")
		return TRUE
	if(type == "ready")
		broken = FALSE
		send_chat_config(window)
		// A (re)loaded column page holds no windows: its arrangement and every column window go to it again (column_part.dm).
		column_page_loaded()
		// The page is up, so the chat pane can move to where the preference wants it without interrupting the load.
		client()?.chat_layout_sync()
		client()?.chat_send_input_state()
		return TRUE
	// The chat input row: speech, typing bubbles and the live preview's rules (code/content/client/chat_speech.dm).
	if(client()?.chat_speech_message(type, payload, href_list))
		return TRUE
	// The column page's left edge drags the map/column split.
	if(type == "layout/mapsplit")
		client()?.map_split_report(payload?["split"])
		return TRUE
	if(type == "audio/setAdminMusicVolume")
		client().admin_music_volume = num_or_null(payload["volume"])
		return TRUE

	if(type == "audio/protected")
		if(COOLDOWN_FINISHED(src, admins_warned))
			message_admins(span_notice("Audio returned a protected playback error, likely due to being copyrighted."))
			COOLDOWN_START(src, admins_warned, 10 SECONDS)
		return TRUE

	if(type == "telemetry")
		analyze_telemetry(payload)
		return TRUE

/// The chat's connect messages to `window`: the round and chatlog settings ("connected") and the client's config (`update_type`: the
/// column page's "update"; a floating chat window's "chat/config", since a tgui window's own update is its data).
/datum/tgui_panel/proc/send_chat_config(datum/tgui_window/window, update_type = "update" as text) as null
	var/list/stored_rounds = CONFIG_GET(flag/chatlog_database_backend) ? vchatlog_get_recent_roundids(client().ckey) : null
	window.send_message("connected", list(
		"staff_filters" = !!client().holder,
		"round_id" = GLOB.round_id, // Sends the round ID to the chat, requires round IDs
		"chatlog_db_backend" = CONFIG_GET(flag/chatlog_database_backend),
		"chatlog_api_endpoint" = CONFIG_GET(string/chatlog_database_api_endpoint),
		"chatlog_stored_rounds" = islist(stored_rounds) ? list("0") + stored_rounds : list("0"),
	))
	window.send_message(update_type, list(
		"config" = list(
			"client" = list(
				"ckey" = client().ckey,
				"chatlog_token" = client().chatlog_token,
				"address" = client().address,
				"computer_id" = client().computer_id,
			),
			"server" = list(
				"round_id" = GLOB.round_id,
			),
			"window" = list(
				"fancy" = FALSE,
				"locked" = FALSE,
			),
		),
	))

/**
 * public
 *
 * Sends a round restart notification.
 */
/datum/tgui_panel/proc/send_roundrestart() as null
	window.send_message("roundrestart")


/// The client this refers to (a relation view: null once that is deleted).
/datum/tgui_panel/proc/client() as /client
	return client
