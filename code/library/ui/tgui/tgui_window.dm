/*!
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/datum/tgui_window
	var/id //: text|null
	var/tmp/client/client
	var/pooled as num|null
	var/pool_index as num|null
	var/status = TGUI_WINDOW_CLOSED as num
	var/locked = FALSE as num
	var/visible = FALSE as num
	/// TRUE when the shared browser shell was initialized before a UI acquired it.
	var/prewarmed = FALSE as num
	/// Monotonic token identifying the current use of this reusable shell.
	var/generation = 0 as num
	/// Number only delivered snapshots within this acquisition, after duplicate suppression.
	var/tmp/snapshot_revision = 0 as num
	/// This document's recent command numbers. A chunked request can finish
	/// after a smaller request, so accept reordered arrivals once.
	var/tmp/latest_command = 0 as num
	var/tmp/command_bits = 0 as num
	/// Status uses independent whole replacements, never a base for UI deltas.
	var/tmp/station_revision = 0 as num
	/// Immutable shell/manifest/chunk publication loaded by this browser window.
	var/tmp/datum/tgui_asset_generation/asset_generation
	/// This channel uses a predeclared MAIN control with a browser child.
	var/native_shell = FALSE as num
	/// Rate limit for automatic local-development browser telemetry.
	COOLDOWN_DECLARE(perf_log_cooldown)
	/// Opaque token for the page most recently browse()'d into this window. Every
	/// message the page sends carries it, so a late message from a superseded page
	/// (e.g. its `ready` arriving after a reinitialize) cannot be mistaken for the
	/// current page's.
	var/document_id as text|null
	/// world.time at which a prewarm initialize() was issued, so an idle shell that
	/// never reports `ready` can be timed out and replaced.
	var/prewarm_started_at = 0 as num
	/// Ends the current one-second payload chunk budget window.
	COOLDOWN_DECLARE(payload_chunk_window_cooldown)
	/// payloadChunk topics accepted during the current accounting window.
	var/payload_chunks_this_window = 0 as num
	var/tmp/datum/tgui/locked_by
	var/tmp/datum/subscriber_object
	var/subscriber_delegate as text|null
	var/fatally_errored = FALSE as num
	var/message_queue //: list(text)|null
	var/sent_assets //: list(/datum/asset)|null
	// Vars passed to initialize proc (and saved for later)
	var/initial_strict_mode //: num|null
	var/initial_fancy //: num|null
	var/initial_assets //: list(/datum/asset)|null
	var/initial_inline_html //: text|null
	var/initial_inline_js //: text|null
	var/initial_inline_css //: text|null
	/// Times the ready watch opened this window's page again because it said nothing (ready_watch()); a ready resets it. It sets the
	/// watch's next delay (ready_watch_delay()).
	var/ready_watch_rounds = 0 as num

	var/list/oversized_payloads //: list(text = record(type = text, count = num, chunks = list(text)))
	/// The JSON of the last message sent under each skip-same key (send_message's `same_key`), so a push that would hand the page what it
	/// already shows is dropped. Forgotten whenever the page may have lost it: a new page, a close, another UI taking the window.
	var/tmp/list/last_sent //: list(text = null|text)
	/// State messages dropped because the page already showed them (send_message's same_key), for the trace and the tests.
	var/tmp/unchanged_skipped = 0 as num

/**
 * public
 *
 * Create a new tgui window.
 *
 * required client /client
 * required id string A unique window identifier.
 */
/datum/tgui_window/New(client/client, id as text, pooled = FALSE as num)
	src.id = id
	rel_set(src, nameof(client), client)
	var/client/owner = src.client()
	if(owner?.session)
		rel_add(owner.session, nameof(owner.session.tgui_windows), src, id)
	src.pooled = pooled
	// Pooled IDs are MAINs with a browser child. Dedicated controls are BROWSERs.
	native_shell = !!pooled
	if(pooled)
		src.pool_index = TGUI_WINDOW_INDEX(id)

/**
 * public
 *
 * Initializes the window with a fresh page. Puts window into the "loading"
 * state. You can begin sending messages right after initializing. Messages
 * will be put into the queue until the window finishes loading.
 *
 * optional strict_mode bool - Enables strict error handling and BSOD.
 * optional fancy bool - If TRUE and if this is NOT a panel, will hide the window titlebar.
 * optional assets list - List of assets to load during initialization.
 * optional inline_html string - Custom HTML to inject.
 * optional inline_js string - Custom JS to inject.
 * optional inline_css string - Custom CSS to inject.
 */
/datum/tgui_window/proc/initialize(
		strict_mode /*: num */ = FALSE,
		fancy /*: num */ = FALSE,
		assets /*: list(/datum/asset) */ = list(),
		inline_html /*: text */ = "",
		inline_js /*: text */ = "",
		inline_css /*: text */ = "") as null
	#ifdef TGUI_DEBUGGING
	log_tgui(client(), "[id]/initiailize ([src])")
	#endif
	if(!reachable())
		return
	rel_set(src, nameof(asset_generation), SStgui.get_current_asset_generation())
	var/list/resolved_assets /*: list(/datum/asset|/datum/asset/simple|null) */ = list()
	var/include_tgui_shell = FALSE
	for(var/datum/asset/asset in assets)
		if(asset == get_asset_datum(/datum/asset/simple/tgui) || istype(asset, /datum/asset/simple/tgui_live_generation))
			include_tgui_shell = TRUE
			continue
		resolved_assets += asset
	if(include_tgui_shell && asset_generation()?.shell_assets())
		resolved_assets += asset_generation().shell_assets()
	src.initial_strict_mode = strict_mode
	src.initial_fancy = fancy
	src.initial_assets = resolved_assets
	src.initial_inline_html = inline_html
	src.initial_inline_js = inline_js
	src.initial_inline_css = inline_css
	status = TGUI_WINDOW_LOADING
	latest_command = 0
	command_bits = 0
	fatally_errored = FALSE
	last_sent = null // a fresh page holds nothing
	// A fresh page gets a fresh document token; see on_message().
	var/static/document_sequence = 0
	document_id = "[id]-[world.time]-[++document_sequence]"
	// Send assets in dependency order before publishing the page.
	for(var/datum/asset/asset in resolved_assets)
		if(!asset_generation()?.station_shell(asset))
			asset.send(client())
	log_tgui_lifecycle(client(), "open started ([document_id]).", window = src)
	open_browse()

/// Publish the page to its predeclared skin control without a client round trip.
/datum/tgui_window/proc/open_browse() as null
	// Build window options
	var/options = "file=[id].html;can_minimize=0;auto_format=0;"
	// Remove titlebar and resize handles for a fancy window
	if(initial_fancy)
		options += "titlebar=0;can_resize=0;"
	else
		options += "titlebar=1;can_resize=1;"
	// Open pooled (normal interface) windows hidden so BYOND doesn't paint the
	// freshly-browse()'d window at its default geometry for the window lifetime
	// before React mounts — that's the "bigger box flashes then resizes" flicker.
	// The window is revealed tgui-side once content is ready: a <Window> interface
	// reveals itself AFTER applying geometry (layouts/Window.tsx), the route-level
	// fallback reveals everything else on mount (routes.tsx), and resume()
	// (events/handlers/update.ts) is a delayed failsafe. All paths fire for a fresh
	// (suspended) window regardless of layout, so this can't strand a window hidden.
	// Scoped to pooled windows only — dedicated windows (lobby, media, tooltip)
	// manage their own visibility and are left alone.
	// Generate page html
	var/html = asset_generation()?.basehtml || tgui_basehtml()
	html = replacetextEx(html, "\[tgui:windowId]", id)
	html = replacetextEx(html, "\[tgui:strictMode]", initial_strict_mode)
	// Inject assets
	var/inline_assets_str = ""
	for(var/datum/asset/asset in initial_assets)
		var/stem = asset_generation()?.station_shell(asset)
		var/list/mappings
		if(stem)
			var/url_root = asset_generation().station_url
			mappings = list("[stem].bundle.js" = "[url_root][stem].bundle.js", "[stem].bundle.css" = "[url_root][stem].bundle.css")
		else
			mappings = asset.get_url_mappings()
		for(var/name in mappings)
			var/url = mappings[name]
			// Not encoding since asset strings are considered safe
			if(copytext(name, -4) == ".css")
				inline_assets_str += "Byond.loadCss('[url]', true);\n"
			else if(copytext(name, -3) == ".js")
				inline_assets_str += "Byond.loadJs('[url]', true);\n"
	if(length(inline_assets_str))
		inline_assets_str = "<script>\n" + inline_assets_str + "</script>\n"
	html = replacetextEx(html, "<!-- tgui:assets -->\n", inline_assets_str)
	// Inject inline HTML
	var/inline_html = initial_inline_html
	if (inline_html)
		html = replacetextEx(html, "<!-- tgui:inline-html -->", isfile(inline_html) ? file2text(inline_html) : inline_html)
	// Inject inline JS. The document shim runs first: it tags every tgui topic this
	// page sends with the page's document_id (helpers.js is already loaded at this
	// point, and both the shell's own `ready` and all React-side messages route
	// through Byond.topic), so the server can reject messages from a stale page.
	var/document_shim = "<script>\n(function(){var documentId=\"[document_id]\";Byond.documentId=documentId;if(Byond.crumb){Byond.crumb(\"document\",documentId);}var topic=Byond.topic;Byond.topic=function(params){if(params&&params.tgui){params.document_id=documentId;}return topic.call(Byond,params);};})();\n</script>\n"
	// A cold shell can receive session/open on its very first ready, before
	// the game thread has processed that event. No player data goes inline.
	var/list/offer /*: list(text = num|path|text) */ = lobby_shell_offer()
	if(offer)
		var/offer_json = replacetextEx(json_encode(offer), "<", "\\u003c")
		document_shim += "<script>Byond.lobbyShell=[offer_json];</script>\n"
	var/inline_js = initial_inline_js
	if (inline_js)
		inline_js = "<script>\n'use strict';\n[isfile(inline_js) ? file2text(inline_js) : inline_js]\n</script>"
	else
		inline_js = ""
	html = replacetextEx(html, "<!-- tgui:inline-js -->", document_shim + inline_js)
	// Inject inline CSS
	var/inline_css = initial_inline_css
	if (inline_css)
		inline_css = "<style>\n[isfile(inline_css) ? file2text(inline_css) : inline_css]\n</style>"
		html = replacetextEx(html, "<!-- tgui:inline-css -->", inline_css)
	// Open the window
	client() << browse(html, "window=[id];[options]")
	if(native_shell)
		winset(client(), id, "on-close=\"uiclose [id]\"")
	else
		arm_ready_watch()
	log_tgui_lifecycle(client(), "open finished ([document_id]): is_browser=[!native_shell] native_shell=[native_shell] queued=[length(message_queue)] status=[status].", window = src)

/// The watch's delay after `rounds` resends: TGUI_READY_WATCH, doubled each round, then TGUI_READY_WATCH_MAX for good (3, 6, 12, 30, 30 s...).
/proc/tgui_ready_watch_delay(rounds as num) as num
	return rounds >= 3 ? TGUI_READY_WATCH_MAX : TGUI_READY_WATCH * (2 ** rounds)

/// Arms the silent-page watch for the current document of a dedicated window (replacing any pending one). On the world clock, never
/// the window's own: it runs while the player sits in the lobby. BYOND timers count server ticks, so while the server is still booting
/// (ticks overrun for minutes) it fires late; the log line says how late.
/datum/tgui_window/proc/arm_ready_watch() as null
	if(pooled)
		return
	var/delay = tgui_ready_watch_delay(ready_watch_rounds)
	after(src, delay, PROC_REF(ready_watch), key = "ready_watch", clock = CLOCK_WORLD, with = list(document_id, delay, REALTIMEOFDAY))

/// The kernel can be draining older deadline buckets during startup. The client
/// maintenance pass may claim an already due watch. Cancelling the exact timer
/// first leaves the wheel nothing to replay after the page has been replaced.
/datum/tgui_window/proc/recover_overdue_ready_watch() as null
	if(pooled || status != TGUI_WINDOW_LOADING || !after_pending(src, "ready_watch") || after_left(src, "ready_watch") > 0)
		return
	if(!reachable() || !cancel_after(src, "ready_watch"))
		return
	log_tgui_lifecycle(client(), "Client maintenance claimed overdue page watch for [document_id].", window = src, context = "tgui/ready_watch")
	ready_watch(document_id, tgui_ready_watch_delay(ready_watch_rounds), null)

/// A dedicated window's page has said nothing since it opened: logged, and opened again. A dedicated page (the chat column, the lobby,
/// the media panel) is watched until it reports ready or the window closes: no cap on rounds, the delay backs off to one page per
/// TGUI_READY_WATCH_MAX. The watch is the only thing that sends a page again.
/datum/tgui_window/proc/ready_watch(for_document as text, delay as num, armed_at_realtime as num) as null
	if(for_document != document_id || status != TGUI_WINDOW_LOADING || !reachable())
		return
	var/real_wait = isnum(armed_at_realtime) ? DisplayTimeText(REALTIMEOFDAY - armed_at_realtime) : "unknown"
	ready_watch_rounds++
	log_tgui_lifecycle(client(), "Page of [id] has sent nothing [DisplayTimeText(delay)] after it opened ([document_id], [real_wait] real): status [status], queued [length(message_queue)], world.time [world.time]; sending it again, watch round [ready_watch_rounds], next check in [DisplayTimeText(tgui_ready_watch_delay(ready_watch_rounds))].", window = src, context = "tgui/ready_watch")
	// What the superseded document was assembling is of no use to the next one; what it was sent (message_queue) is, and stays.
	oversized_payloads = null
	reinitialize()
	if(status == TGUI_WINDOW_LOADING && !after_pending(src, "ready_watch"))
		arm_ready_watch()

/// A `ready` from a document this window has left arrived. That is the normal case (a page replaced within moments of being sent
/// always gets far enough to say ready), not evidence that the current load failed: resending on it would supersede the page that is
/// loading and so make the next stale ready. Nothing is sent here; the silent-page watch is made sure of for the current document.
/datum/tgui_window/proc/stale_ready(reported_document as text) as null
	if(pooled || status != TGUI_WINDOW_LOADING || !reachable())
		return
	if(after_pending(src, "ready_watch"))
		return
	log_tgui_lifecycle(client(), "Stale ready from [reported_document] while [document_id] is silent: arming the watch for it, nothing is sent now.", window = src, context = "tgui/ready_watch")
	arm_ready_watch()

/// Whether there is a client to talk to (a seam: the tests give a window a stand-in transport).
/datum/tgui_window/proc/reachable() as num
	return !!client()

/// Writes one encoded message to the page. The only place a message leaves the window.
/datum/tgui_window/proc/deliver(message as text) as null
	client() << output(message, !native_shell \
		? "[id]:update" \
		: "[id].browser:update")

/**
 * public
 *
 * Reinitializes the panel with previous data used for initialization.
 */
/datum/tgui_window/proc/reinitialize() as null
	// A window that was never given a page has nothing to reopen. Doing it anyway sent a bare page (no assets) to the chat column at
	// login (a preference applied in client/New() refreshes every window before the panel's own initialize()), and that page's late
	// ready then made the real page be sent again.
	if(isnull(initial_assets))
		log_tgui_lifecycle(client(), "Not reopening [id]: it has never been opened.", window = src)
		return
	initialize(
		strict_mode = initial_strict_mode,
		fancy = initial_fancy,
		assets = initial_assets,
		inline_html = initial_inline_html,
		inline_js = initial_inline_js,
		inline_css = initial_inline_css)
	// Resend assets
	for(var/datum/asset/asset in sent_assets)
		send_asset(asset)

/**
 * public
 *
 * Checks if the window is ready to receive data.
 *
 * return bool
 */
/datum/tgui_window/proc/is_ready() as num
	return status == TGUI_WINDOW_READY

/**
 * public
 *
 * Checks if the window can be sanely suspended.
 *
 * return bool
 */
/datum/tgui_window/proc/can_be_suspended() as num
	return !fatally_errored \
		&& pooled \
		&& pool_index > 0 \
		&& pool_index <= TGUI_WINDOW_SOFT_LIMIT \
		&& status == TGUI_WINDOW_READY

/**
 * public
 *
 * Acquire the window lock. Pool will not be able to provide this window
 * to other UIs for the duration of the lock.
 *
 * Can be given an optional tgui datum, which will be automatically
 * subscribed to incoming messages via the on_message proc.
 *
 * optional ui /datum/tgui
 */
/datum/tgui_window/proc/acquire_lock(datum/tgui/ui, list/default_geometry) as null
	// The page owns layout and visibility. An ordered suspend for the old
	// generation precedes any snapshot for the next owner.
	#ifdef TGUI_DEV_DIAGNOSTICS
	if(pooled)
		log_tgui(client(), "TGUI transition: stage=server-acquire generation=[generation + 1] previous_visible=[visible] status=[status] native_shell=[native_shell].", window = src)
	#endif
	generation++
	latest_command = 0
	command_bits = 0
	snapshot_revision = 0
	station_revision = 0
	last_sent = null // the next UI's page starts over
	locked = TRUE
	rel_set(src, nameof(locked_by), ui)
	visible = FALSE

/**
 * public
 *
 * Release the window lock.
 */
/datum/tgui_window/proc/release_lock() as null
	// Clean up assets sent by tgui datum which requested the lock
	if(locked)
		sent_assets = null
		oversized_payloads = null
	locked = FALSE
	rel_clear(src, nameof(locked_by))

/**
 * public
 *
 * Subscribes the datum to consume window messages on a specified proc.
 *
 * Note, that this supports only one subscriber, because code for that
 * is simpler and therefore faster. If necessary, this can be rewritten
 * to support multiple subscribers.
 */
/datum/tgui_window/proc/subscribe_messages(datum/object, delegate as text) as null
	PROC_SLOT(delegate)
	rel_set(src, nameof(subscriber_object), object)
	subscriber_delegate = delegate

/**
 * public
 *
 * Unsubscribes the datum. Do not forget to call this when cleaning up.
 */
/datum/tgui_window/proc/unsubscribe(datum/object) as null
	rel_clear(src, nameof(subscriber_object))
	subscriber_delegate = null

/**
 * public
 *
 * Close the UI.
 *
 * optional can_be_suspended bool
 */
/datum/tgui_window/proc/close(can_be_suspended = TRUE as num) as null
	cancel_after(src, "ready_watch")
	last_sent = null
	if(!reachable())
		release_lock()
		status = TGUI_WINDOW_CLOSED
		message_queue = null
		return
	if(can_be_suspended && can_be_suspended())
		#ifdef TGUI_DEBUGGING
		log_tgui_lifecycle(client(), "[id]/close: suspending")
		#endif
		#ifdef TGUI_DEV_DIAGNOSTICS
		log_tgui(client(), "TGUI transition: stage=server-release generation=[generation] previous_visible=[visible] status=[status] native_shell=[native_shell].", window = src)
		#endif
		visible = FALSE
		status = TGUI_WINDOW_READY
		send_message("suspend", list("generation" = generation))
		offer_lobby_shell()
		return
	#ifdef TGUI_DEBUGGING
	log_tgui_lifecycle(client(), "[id]/close")
	#endif
	release_lock()
	visible = FALSE
	status = TGUI_WINDOW_CLOSED
	message_queue = null
	// Do not close the window to give user some time
	// to read the error message.
	if(!fatally_errored)
		client() << browse(null, "window=[id]")

/**
 * public
 *
 * Sends a message to tgui window.
 *
 * required type string Message type
 * required payload list Message payload
 * optional force bool Send regardless of the ready status.
 */
/datum/tgui_window/proc/send_message(type as text, payload, force as num, same_key as text) as null
	if(!reachable())
		return
	// The one point every tgui push to a client goes through: the HREF_TOKEN_PLACEHOLDER of an admin link in the payload (ui_data text that
	// holds an ADMIN_* or VV_* macro) is filled for this client, or stripped for a player (href_deliver()). The JSON is scanned once.
	var/payload_json = json_encode(payload)
	if(findtext(payload_json, HREF_TOKEN_PLACEHOLDER))
		payload_json = href_deliver(client(), payload_json)
	// `same_key`: a state message (the page replaces what it shows with it). One identical to the last sent under the key is dropped: the
	// page would re-render the same thing. Any message of the type sent without a key (a full update, a reset) supersedes the record.
	if(same_key)
		if(last_sent && last_sent[same_key] == payload_json)
			unchanged_skipped++
			return
		if(!last_sent)
			last_sent = list()
		last_sent[same_key] = payload_json
	else if(last_sent && (type in last_sent))
		last_sent?.Remove(type)
	// Keep the dedup key independent of the sequence. Add two numeric fields to
	// the already encoded object so a large UI snapshot is serialized only once.
	if(type == "update" && locked && islist(payload) && islist(payload["config"]))
		snapshot_revision++
		payload_json = "{\"generation\":[generation],\"revision\":[snapshot_revision],[copytext(payload_json, 2)]"
	else if(type == "update_stat" && locked && islist(payload) && islist(payload["global_data"]))
		station_revision++
		payload_json = "{\"generation\":[generation],\"revision\":[station_revision],[copytext(payload_json, 2)]"
	var/message = encode_message(type, payload_json)
	// Place into queue if window is still loading
	if(!force && status != TGUI_WINDOW_READY)
		if(!message_queue)
			message_queue = list()
		message_queue += list(message)
		return
	deliver(message)

/// The message string a page gets for `type` with its JSON payload, url-encoded once (TGUI_CREATE_MESSAGE's format).
/datum/tgui_window/proc/encode_message(type as text, payload_json as text) as text
	return wrap_message(type, url_encode(payload_json))

/// The message string for `type` around a payload already JSON- and url-encoded (a cached one: asset mappings).
/datum/tgui_window/proc/wrap_message(type as text, encoded_payload as text) as text
	return "%7b%22type%22%3a%22[type]%22%2c%22payload%22%3a[encoded_payload]%7d"

/// Sends `type` with a payload already encoded (wrap_message()): no JSON or url encoding, no admin-link scan (the payload is the server's
/// own, never ui_data text).
/datum/tgui_window/proc/send_encoded(type as text, encoded_payload as text, force as num) as null
	send_raw_message(wrap_message(type, encoded_payload), force)

/// Forgets what was last sent under `same_key`: the page dropped that state (a tab it removed), so the next message under it goes out.
/datum/tgui_window/proc/forget_sent(same_key as text) as null
	if(last_sent)
		last_sent -= same_key

/**
 * public
 *
 * Sends a raw payload to tgui window.
 *
 * required message string JSON+urlencoded blob to send.
 * optional force bool Send regardless of the ready status.
 */
/datum/tgui_window/proc/send_raw_message(message as text, force as num) as null
	if(!reachable())
		return
	// Place into queue if window is still loading
	if(!force && status != TGUI_WINDOW_READY)
		if(!message_queue)
			message_queue = list()
		message_queue += list(message)
		return
	deliver(message)

/**
 * public
 *
 * Makes an asset available to use in tgui.
 *
 * required asset datum/asset
 *
 * return bool - TRUE if any assets had to be sent to the client
 */
/datum/tgui_window/proc/send_asset(datum/asset/asset) /*returns: num|list(text|list(text))*/
	if(!client() || !asset)
		return
	LAZYOR(sent_assets, list(asset))
	. = asset.send(client())
	if(istype(asset, /datum/asset/spritesheet))
		var/datum/asset/spritesheet/spritesheet = asset
		send_message("asset/stylesheet", spritesheet.css_filename())
	else if(istype(asset, /datum/asset/spritesheet_batched))
		var/datum/asset/spritesheet_batched/spritesheet = asset
		send_message("asset/stylesheet", spritesheet.css_filename())
	send_encoded("asset/mappings", asset.get_encoded_url_mappings())

/**
 * private
 *
 * Sends queued messages if the queue wasn't empty.
 */
/datum/tgui_window/proc/flush_message_queue() as null
	if(!reachable() || !message_queue || status != TGUI_WINDOW_READY)
		return
	for(var/message in message_queue)
		deliver(message)
	message_queue = null

/**
 * public
 *
 * Replaces the inline HTML content.
 *
 * required inline_html string HTML to inject
 */
/datum/tgui_window/proc/replace_html(inline_html = "" as text) as null
	client() << output(url_encode(inline_html), !native_shell \
		? "[id]:replaceHtml" \
		: "[id].browser:replaceHtml")

/// Offer one future shell generation. No character, jobs or permission data
/// crosses this boundary. The pool reclaims both slots when the actor changes.
/datum/tgui_window/proc/lobby_shell_offer() as /list /*returns: list(text = num|path|text)*/
	var/mob/owner = client()?.mob
	if(!owner?.is_lobby_viewer() || locked || !pooled || (pool_index != TGUI_LOBBY_PREFERENCES && pool_index != TGUI_LOBBY_JOBS))
		return
	return list(
		"generation" = generation + 1,
		"layout" = client()?.session?.window_layout(),
		"scale" = FALSE,
	)

/datum/tgui_window/proc/offer_lobby_shell() as null
	var/list/offer /*: list(text = num|path|text) */ = lobby_shell_offer()
	if(offer)
		send_message("session/standby", offer)

/// Retire a pending lobby frame when an action refused to bind an interface.
/// A delayed close can only target this reservation, never the next acquisition.
/datum/tgui_window/proc/decline_lobby_shell(reoffer = TRUE as num) as null
	if(locked || !pooled || status == TGUI_WINDOW_CLOSED)
		return
	generation++
	send_message("suspend", list("generation" = generation))
	if(reoffer)
		offer_lobby_shell()

/** Verify an idle pooled native shell (prewarmed, or released by its UI) is not visible on the client. */
/datum/tgui_window/proc/audit_prewarmed_hidden() as null
	if(!client() || locked || !pooled || !native_shell || (client().mob?.is_lobby_viewer() && (pool_index == TGUI_LOBBY_PREFERENCES || pool_index == TGUI_LOBBY_JOBS)))
		return
	if(status == TGUI_WINDOW_READY)
		send_message("session/idle", list("generation" = generation))

/// Generation checks prevent delayed browser messages from crossing acquisitions.
/// The bitset permits bounded reordering when a large action finishes chunking.
/// No authorization depends on the sequence. Gameplay still checks the actor.
/datum/tgui_window/proc/accept_command(list/payload /*: list(text = json) */) as num
	if(!islist(payload) || payload["__window_generation"] != generation)
		return FALSE
	var/sequence = payload["__window_request"]
	if(!isnum(sequence) || sequence < 1 || sequence > 16777215 || round(sequence) != sequence)
		return FALSE
	var/ahead = sequence - latest_command
	if(ahead > 0)
		command_bits = ahead >= 24 ? 0 : ((command_bits << ahead) & 0xffffff)
		latest_command = sequence
	else if(ahead <= -24)
		return FALSE
	var/mask = 1 << (latest_command - sequence)
	if(command_bits & mask)
		return FALSE
	command_bits |= mask
	payload -= "__window_generation"
	payload -= "__window_request"
	return TRUE

/// Window is fully visible and we can make fragile calls
ACTION(tgui_window_visible, client/client, FIXED, notice = /datum/notice/tgui_window_visible)

/// The page reported in: the window is READY and what it was sent while loading goes out.
/datum/tgui_window/proc/became_ready() as null
	if(status != TGUI_WINDOW_LOADING)
		return
	status = TGUI_WINDOW_READY
	flush_message_queue()

/**
 * private
 *
 * Callback for handling incoming tgui messages.
 */
/datum/tgui_window/proc/on_message(type as text, payload /*: json */, href_list /*: list(text = text) */) as null
	// Drop messages from a page this window has since replaced. Without this a
	// superseded page's late `ready` would flip the window READY and flush the new
	// page's queued first update into the old document, where it is lost. Logs are
	// still collected so a stale page's errors remain visible.
	var/reported_document = href_list?["document_id"]
	if(document_id && reported_document && reported_document != document_id && type != "log")
		log_tgui_lifecycle(client(), "Ignored [type] from stale document [reported_document]; current document is [document_id].", window = src)
		if(type == "ready")
			stale_ready(reported_document)
		// A superseded page's failure is still a finding (it may be the one that never mounted): it is kept, and it changes nothing else.
		if(type == "wm/error" && islist(payload))
			log_tgui_client_error(client(), payload, src, reported_document)
		return
	if(status == TGUI_WINDOW_CLOSED && type == "ready")
		log_tgui_lifecycle(client(), "Ignored ready after [id] closed ([reported_document]).", window = src)
		return
	// A reusable shell's browser keeps retrying `suspend` until the server confirms
	// it. If the shell was reacquired by a new UI in the meantime, that retry must
	// not close the new occupant.
	if(type == "suspend")
		var/suspend_generation = text2num("[payload?["generation"]]")
		if(!locked && pooled && suspend_generation == generation + 1 && (pool_index == TGUI_LOBBY_PREFERENCES || pool_index == TGUI_LOBBY_JOBS))
			decline_lobby_shell()
			return
		if(suspend_generation && suspend_generation != generation)
			log_tgui_lifecycle(client(), "Ignored stale suspend for generation [suspend_generation]; current generation is [generation].", window = src)
			return
	if(type == "ready")
		ready_watch_rounds = 0
		cancel_after(src, "ready_watch")
		log_tgui_lifecycle(client(), "Page reported ready: [id] document [document_id], status [status], queued [length(message_queue)].", window = src, context = "tgui/ready")
	// Status can be READY if user has refreshed the window.
	if(type == "ready" && status == TGUI_WINDOW_READY)
		// Resend the assets
		for(var/asset in sent_assets)
			send_asset(asset)
	// Mark this window as fatally errored which prevents it from
	// being suspended.
	if(type == "log" && href_list["fatal"])
		fatally_errored = TRUE
	// Mark window as ready since we received this message from somewhere (a page's early lifecycle line says only how far it got)
	if(!(type == "log" && href_list["ns"] == "lifecycle"))
		became_ready()
	if(type == "ready" && client() && !client().tgui_chunk_warm_started)
		var/chunk_base_url = asset_generation()?.get_chunk_base_url()
		if((findtext(chunk_base_url, "http://") == 1 || findtext(chunk_base_url, "https://") == 1) && length(asset_generation()?.chunk_files))
			client().tgui_chunk_warm_started = TRUE
			var/list/ranked = tgui_ranked_chunk_files(asset_generation())
			send_message("chunk/warm", list(
				"url" = chunk_base_url,
				"files" = ranked[1],
				"priority" = ranked[2], // the first this many are the most opened interfaces' chunks: fetched first, the rest at low priority
			))
	if(type == "ready" && pooled && !locked)
		// Page refresh loses browser state. Reissue the current offer only.
		offer_lobby_shell()
		if(prewarmed)
			audit_prewarmed_hidden()
	if(type == "snapshot/resync" && !locked && pooled && payload?["generation"] == generation + 1 && (pool_index == TGUI_LOBBY_PREFERENCES || pool_index == TGUI_LOBBY_JOBS))
		// No game view acquired the local frame. Retire it without replaying
		// the action. A later successful acquisition gets a fresh generation.
		decline_lobby_shell()
		return
	// A geometry read or drag may complete after the native slot was reused.
	if(native_shell && (type in list("wm/dock", "wm/dropped", "wm/drophint", "wm/floated", "wm/geometry")))
		if(!locked || !islist(payload) || payload["generation"] != generation)
			return
	// Each hosted view gets the same acquisition-scoped replay guard.
	// Dedicated standalone controls already have distinct document ids.
	var/list/receipt
	if((native_shell || istype(src, /datum/tgui_window/column_part)) && type && copytext(type, 1, 5) == "act/")
		var/request = islist(payload) ? payload["__window_request"] : null
		if(!locked || !accept_command(payload))
			log_tgui_lifecycle(client(), "Ignored stale or duplicate action in [id] generation [generation].", window = src)
			return
		receipt = list("generation" = generation, "request" = request, "document" = document_id)
	// Pass message to UI that requested the lock
	if(locked && locked_by())
		var/prevent_default = locked_by().on_message(type, payload, href_list, receipt)
		if(prevent_default)
			return
	// Pass message to the subscriber
	else if(subscriber_object())
		var/prevent_default = PLANNED_CALL(subscriber_object(), subscriber_delegate)(type, payload, href_list)
		if(prevent_default)
			return
	// If not locked, handle these message types
	switch(type)
		if("ping")
			send_message("ping/reply", payload)
		if("wm/error")
			// A shell nobody holds has no tgui datum to take the page's report (a held one logs it itself).
			if(!locked_by())
				log_tgui_client_error(client(), payload, src, href_list?["document_id"])
		if("visible")
			var/reported_generation = text2num("[payload?["generation"]]")
			if(reported_generation && reported_generation != generation)
				log_tgui_lifecycle(client(), "Ignored stale reveal for generation [reported_generation]; current generation is [generation].", window = src)
				return
			if(pooled && !visible)
				var/timing = isnum(payload?["layout_ms"]) && isnum(payload?["reveal_ms"]) ? " layout_ms=[payload["layout_ms"]] reveal_ms=[payload["reveal_ms"]]" : ""
				log_tgui_lifecycle(client(), "Reveal acknowledged for [locked_by()?.interface] generation [generation] in [id] native_shell=[native_shell].[timing]", window = src)
			visible = TRUE
			PUBLISH(src, tgui_window_visible, client = client())
		if("perf/flicker")
			if(!accept_perf_telemetry())
				return
			log_tgui(client(), "Automatic TGUI flicker telemetry: [truncated_perf_payload(payload)]", window = src)
		if("perf/status")
			if(!accept_perf_telemetry())
				return
			log_tgui(client(), "Automatic TGUI performance telemetry: [truncated_perf_payload(payload)]", window = src)
		if("perf/transition")
			if(!accept_perf_telemetry())
				return
			log_tgui(client(), "TGUI transition: [truncated_perf_payload(payload)]", window = src)
		if("suspend")
			close(can_be_suspended = TRUE)
		if("close")
			close(can_be_suspended = FALSE)
		if("openLink")
			client() << link(href_list["url"])
		if("cacheReloaded")
			reinitialize()
		if("chat/resend")
			SSchat.handle_resend(client(), payload)
		if("oversizedPayloadRequest")
			var/payload_id = payload["id"]
			var/chunk_count = text2num(payload["chunkCount"])
			// Cap both the size of one assembly and how many a single window may
			// hold open at once, so a client cannot park unbounded partial buffers.
			var/permit_payload = istext(payload_id) \
				&& istext(payload["type"]) \
				&& payload["type"] != "payloadChunk" \
				&& payload["type"] != "oversizedPayloadRequest" \
				&& chunk_count \
				&& chunk_count <= MAX_MESSAGE_CHUNKS \
				&& length(oversized_payloads) < TGUI_MAX_OVERSIZED_PAYLOADS \
				&& !oversized_payloads[payload_id]
			if(permit_payload)
				create_oversized_payload(payload_id, payload["type"], chunk_count)
			send_message("oversizePayloadResponse", list("allow" = permit_payload, "id" = payload_id))
		if("payloadChunk")
			if(!accept_payload_chunk())
				return
			var/payload_id = payload["id"]
			append_payload_chunk(payload_id, payload["chunk"])
			send_message("acknowledgePayloadChunk", list("id" = payload_id))

/**
 * private
 *
 * Gate for browser perf/... telemetry topics. Outside a diagnostics build only
 * localhost clients may submit them, and every window is limited to one accepted
 * topic per TGUI_PERF_LOG_COOLDOWN regardless of build.
 */
/datum/tgui_window/proc/accept_perf_telemetry() as num
	#ifndef TGUI_DEV_DIAGNOSTICS
	if(client()?.address != "127.0.0.1" && client()?.address != "::1")
		return FALSE
	#endif
	if(!COOLDOWN_FINISHED(src, perf_log_cooldown))
		return FALSE
	COOLDOWN_START(src, perf_log_cooldown, TGUI_PERF_LOG_COOLDOWN)
	return TRUE

/// Bounds a browser telemetry payload before it is written to the log.
/datum/tgui_window/proc/truncated_perf_payload(payload /*: json */) as text
	var/encoded_payload = json_encode(payload)
	if(length(encoded_payload) > 8000)
		encoded_payload = copytext(encoded_payload, 1, 8001)
	return encoded_payload

/// Per-window and per-client, per-second budget for payloadChunk topics (which bypass the
/// client Topic rate limiter). The client's budget is shared by all its windows, so opening
/// several windows does not multiply what it may send.
/datum/tgui_window/proc/accept_payload_chunk() as num
	var/client/player = client()
	if(player)
		if(!COOLDOWN_TIMELEFT(player, payload_chunk_cooldown))
			COOLDOWN_START(player, payload_chunk_cooldown, 1 SECOND)
			player.payload_chunks_this_second = 0
		if(player.payload_chunks_this_second >= TGUI_MAX_PAYLOAD_CHUNKS_PER_SECOND)
			return FALSE
		player.payload_chunks_this_second++
	if(!COOLDOWN_TIMELEFT(src, payload_chunk_window_cooldown))
		COOLDOWN_START(src, payload_chunk_window_cooldown, 1 SECOND)
		payload_chunks_this_window = 0
	if(payload_chunks_this_window >= TGUI_MAX_PAYLOAD_CHUNKS_PER_SECOND)
		return FALSE
	payload_chunks_this_window++
	return TRUE

/datum/tgui_window/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	return var_name != NAMEOF(src, id) && ..()

/datum/tgui_window/proc/create_oversized_payload(payload_id as text, message_type as text, chunk_count as num) as null
	if(LAZYACCESS(oversized_payloads, payload_id))
		stack_trace("Attempted to create oversized tgui payload with duplicate ID.")
		return
	LAZYINITLIST(oversized_payloads); oversized_payloads[payload_id] = list(
		"type" = message_type,
		"count" = chunk_count,
		"chunks" = list(),
	)
	after(src, 10 SECONDS, PROC_REF(remove_oversized_payload), key = "payload_timeout:[payload_id]", with = list(payload_id))

/datum/tgui_window/proc/append_payload_chunk(payload_id, chunk) as null
	var/list/payload = LAZYACCESS(oversized_payloads, payload_id)
	if(!payload)
		return
	var/list/chunks = payload["chunks"]
	chunks += chunk
	if(length(chunks) >= payload["count"])
		cancel_after(src, "payload_timeout:[payload_id]")
		var/message_type = payload["type"]
		var/final_payload = chunks.Join()
		remove_oversized_payload(payload_id)
		if (!rustg_json_is_valid(final_payload))
			log_tgui(client(), "Error: Invalid JSON in reassembled oversized payload", window = src)
			return
		on_message(message_type, json_decode(final_payload), list("type" = message_type, "payload" = final_payload, "tgui" = TRUE, "window_id" = id))
	else
		after(src, 10 SECONDS, PROC_REF(remove_oversized_payload), key = "payload_timeout:[payload_id]", with = list(payload_id))

/datum/tgui_window/proc/remove_oversized_payload(payload_id) as null
	LAZYREMOVE(oversized_payloads, payload_id)

/// The asset_generation this refers to (a relation view: null once that is deleted).
/datum/tgui_window/proc/asset_generation() as /datum/tgui_asset_generation
	return asset_generation

/// The subscriber_object this refers to (a relation view: null once that is deleted).
/datum/tgui_window/proc/subscriber_object() as /datum
	return subscriber_object

/// The locked_by this refers to (a relation view: null once that is deleted).
/datum/tgui_window/proc/locked_by() as /datum/tgui
	return locked_by

/// The client this refers to (a relation view: null once that is deleted).
/datum/tgui_window/proc/client() as /client
	return client

CAPABILITIES(/datum/tgui_window)
	ref_one(nameof(asset_generation))
	ref_one(nameof(client))
	ref_one(nameof(locked_by))
	ref_one(nameof(subscriber_object))

/// Runs an asset flush's continuation `proc_ref` on `target` with `call_args`.
/proc/asset_waiter_run(datum/target, proc_ref /*: /proc|text */, list/call_args /*: list(text = json|path|/datum) */) as null
	PROC_SLOT(proc_ref)
	PLANNED_CALL(target, proc_ref)(arglist(call_args))
