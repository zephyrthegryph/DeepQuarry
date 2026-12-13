/*!
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/datum/tgui_window
	var/id
	var/tmp/client/client
	var/pooled
	var/pool_index as num|null
	var/is_browser = FALSE as num
	var/status = TGUI_WINDOW_CLOSED as num
	var/locked = FALSE as num
	var/visible = FALSE as num
	/// TRUE when the shared browser shell was initialized before a UI acquired it.
	var/prewarmed = FALSE as num
	/// Monotonic token identifying the current use of this reusable shell.
	var/generation = 0 as num
	/// Immutable shell/manifest/chunk publication loaded by this browser window.
	var/tmp/datum/tgui_asset_generation/asset_generation
	/// TRUE when this pooled shell was cloned from the hidden native skin template.
	var/native_shell = FALSE as num
	/// TRUE when acquire_lock applied a generated or previously observed size while hidden.
	var/geometry_preapplied = FALSE as num
	/// Exact native geometry applied by acquire_lock, included in the initial
	/// browser payload so React does not repeat an asynchronous storage lookup.
	var/list/preapplied_geometry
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
	var/subscriber_delegate
	var/fatally_errored = FALSE as num
	var/message_queue
	var/sent_assets
	// Vars passed to initialize proc (and saved for later)
	var/initial_strict_mode
	var/initial_fancy
	var/initial_assets
	var/initial_inline_html
	var/initial_inline_js
	var/initial_inline_css
	/// Times the ready watch opened this window's page again because it said nothing (ready_watch()); a ready resets it. It sets the
	/// watch's next delay (ready_watch_delay()).
	var/ready_watch_rounds = 0 as num

	var/list/oversized_payloads
	/// The JSON of the last message sent under each skip-same key (send_message's `same_key`), so a push that would hand the page what it
	/// already shows is dropped. Forgotten whenever the page may have lost it: a new page, a close, another UI taking the window.
	var/tmp/list/last_sent
	/// State messages dropped because the page already showed them (send_message's same_key), for the trace and the tests.
	var/tmp/unchanged_skipped = 0 as num
	/// TRUE from initialize() until the last client probe of the open answered. The output control depends on is_browser, which the last probe
	/// decides, so nothing is flushed to the page while this holds (the messages wait in message_queue).
	var/opening = FALSE as num

/**
 * public
 *
 * Create a new tgui window.
 *
 * required client /client
 * required id string A unique window identifier.
 */
/datum/tgui_window/New(client/client, id, pooled = FALSE)
	src.id = id
	rel_set(src, nameof(client), client)
	var/client/owner = src.client()
	if(owner?.session)
		rel_add(owner.session, nameof(owner.session.tgui_windows), src, id)
	src.pooled = pooled
	// Known now, not from the open's probes: a cold window's first payload is built before they answer, and a page told it has no native shell never raises its alpha.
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
		strict_mode = FALSE,
		fancy = FALSE,
		assets = list(),
		inline_html = "",
		inline_js = "",
		inline_css = "")
	#ifdef TGUI_DEBUGGING
	log_tgui(client(), "[id]/initiailize ([src])")
	#endif
	if(!reachable())
		return
	rel_set(src, nameof(asset_generation), SStgui.get_current_asset_generation())
	var/list/resolved_assets = list()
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
	fatally_errored = FALSE
	last_sent = null // a fresh page holds nothing
	// A fresh page gets a fresh document token; see on_message().
	var/static/document_sequence = 0
	document_id = "[id]-[world.time]-[++document_sequence]"
	// The shell assets go out now, in the caller's order; the page that loads them is built once the client has answered the probes below.
	for(var/datum/asset/asset in resolved_assets)
		asset.send(client())
	opening = TRUE
	log_tgui_lifecycle(client(), "open started ([document_id]).", window = src)
	after(src, TGUI_OPEN_PROBE_TIMEOUT, PROC_REF(open_probe_timeout), key = "open_probe_timeout", with = list(document_id))
	// browse() popup options cannot make a newly-created native window hidden.
	// Clone an already-hidden skin window first, so browse() targets its existing
	// browser control without ever painting a default popup on screen.
	if(pooled)
		open_probe(id, PROC_REF(open_probe_exists))
	else
		open_browse()

/// Asks the client whether control `control_id` exists; the answer arrives in `handler`(type, document_id). Nothing waits.
/datum/tgui_window/proc/open_probe(control_id, handler)
	PROC_SLOT(handler)
	if(!dx_winexists(src, client(), control_id, handler, document_id))
		abort_open("probe [control_id] could not be issued")

/// Whether a callback issued for `for_document` still belongs to the open in progress.
/datum/tgui_window/proc/open_current(for_document)
	return opening && for_document == document_id && status == TGUI_WINDOW_LOADING && reachable()

/// Probe 1: the pooled id exists, or it is cloned from the hidden template.
/datum/tgui_window/proc/open_probe_exists(exists, for_document)
	if(!open_current(for_document))
		return
	// The skin declares the soft pool hidden. winexists already returned
	// its control type, so only a newly cloned overflow slot needs a retry.
	if(exists)
		open_probe_shell(exists, for_document)
		return
	winclone(client(), "tgui_window_template", id)
	winset(client(), id, "is-visible=false;alpha=0")
	log_tgui_lifecycle(client(), "Requested hidden shell [id] for [document_id].", window = src)
	open_probe(id, PROC_REF(open_probe_shell))

/// Probe 2: a cloned skin window is a native shell; hide it before anything paints.
/datum/tgui_window/proc/open_probe_shell(control_type, for_document)
	if(!open_current(for_document))
		return
	native_shell = control_type == "MAIN"
	if(native_shell)
		winshow(client(), id, FALSE)
		winset(client(), id, "alpha=0;titlebar=[!initial_fancy];can-resize=[!initial_fancy];can-minimize=false;on-close=\"uiclose [id]\"")
	open_browse()

/// Builds the page and opens it, then asks what the window turned out to be.
/datum/tgui_window/proc/open_browse()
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
		var/mappings = asset.get_url_mappings()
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
		// Defensive across client versions: only the JS geometry transaction may
		// make a reusable shell visible.
		winshow(client(), id, FALSE)
	// Detect whether the control is a browser
	open_probe(id, PROC_REF(open_probe_browser))

/// Probe 3: a browser control takes the output directly; a window holds a browser child. The open is over.
/datum/tgui_window/proc/open_probe_browser(control_type, for_document)
	if(!open_current_or_ready(for_document))
		return
	is_browser = control_type == "BROWSER"
	// Instruct the client to signal UI when the window is closed.
	if(!is_browser)
		winset(client(), id, "on-close=\"uiclose [id]\"")
	opening = FALSE
	cancel_after(src, "open_probe_timeout")
	log_tgui_lifecycle(client(), "open finished ([document_id]): is_browser=[is_browser] native_shell=[native_shell] queued=[length(message_queue)] status=[status].", window = src)
	// The page may have reported ready before the last probe answered: what it was sent while it waited goes out now.
	if(status == TGUI_WINDOW_READY)
		flush_message_queue()
	else if(!pooled)
		// A dedicated browser (the lobby, the chat page, the media panel) that never says anything leaves no trace and no recovery.
		arm_ready_watch()

/// The watch's delay after `rounds` resends: TGUI_READY_WATCH, doubled each round, then TGUI_READY_WATCH_MAX for good (3, 6, 12, 30, 30 s...).
/proc/tgui_ready_watch_delay(rounds)
	return rounds >= 3 ? TGUI_READY_WATCH_MAX : TGUI_READY_WATCH * (2 ** rounds)

/// Arms the silent-page watch for the current document of a dedicated window (replacing any pending one). On the world clock, never
/// the window's own: it runs while the player sits in the lobby. BYOND timers count server ticks, so while the server is still booting
/// (ticks overrun for minutes) it fires late; the log line says how late.
/datum/tgui_window/proc/arm_ready_watch()
	if(pooled)
		return
	var/delay = tgui_ready_watch_delay(ready_watch_rounds)
	after(src, delay, PROC_REF(ready_watch), key = "ready_watch", clock = CLOCK_WORLD, with = list(document_id, delay, REALTIMEOFDAY))

/// A dedicated window's page has said nothing since it opened: logged, and opened again. A dedicated page (the chat column, the lobby,
/// the media panel) is watched until it reports ready or the window closes: no cap on rounds, the delay backs off to one page per
/// TGUI_READY_WATCH_MAX. The watch is the only thing that sends a page again.
/datum/tgui_window/proc/ready_watch(for_document, delay, armed_at_realtime)
	if(for_document != document_id || status != TGUI_WINDOW_LOADING || !reachable())
		return
	var/real_wait = isnum(armed_at_realtime) ? DisplayTimeText(REALTIMEOFDAY - armed_at_realtime) : "unknown"
	ready_watch_rounds++
	log_tgui_lifecycle(client(), "Page of [id] has sent nothing [DisplayTimeText(delay)] after it opened ([document_id], [real_wait] real): status [status], queued [length(message_queue)], world.time [world.time]; sending it again, watch round [ready_watch_rounds], next check in [DisplayTimeText(tgui_ready_watch_delay(ready_watch_rounds))].", window = src, context = "tgui/ready_watch")
	// What the superseded document was assembling is of no use to the next one; what it was sent (message_queue) is, and stays.
	oversized_payloads = null
	reinitialize()
	// The open in flight re-arms the watch when it finishes (open_probe_browser()); armed here too, so an open that never finishes is
	// still watched.
	if(status == TGUI_WINDOW_LOADING)
		arm_ready_watch()

/// A `ready` from a document this window has left arrived. That is the normal case (a page replaced within moments of being sent
/// always gets far enough to say ready), not evidence that the current load failed: resending on it would supersede the page that is
/// loading and so make the next stale ready. Nothing is sent here; the silent-page watch is made sure of for the current document.
/datum/tgui_window/proc/stale_ready(reported_document)
	if(pooled || status != TGUI_WINDOW_LOADING || !reachable())
		return
	if(opening || after_pending(src, "ready_watch"))
		return // the open arms the watch when it finishes; an armed watch stands
	log_tgui_lifecycle(client(), "Stale ready from [reported_document] while [document_id] is silent: arming the watch for it, nothing is sent now.", window = src, context = "tgui/ready_watch")
	arm_ready_watch()

/// The last probe may answer after the page already reported ready; any other state means the open was superseded.
/datum/tgui_window/proc/open_current_or_ready(for_document)
	return opening && for_document == document_id && status != TGUI_WINDOW_CLOSED && reachable()

/// A probe never answered: the open is abandoned and the shell can be handed out again.
/datum/tgui_window/proc/open_probe_timeout(for_document)
	if(for_document != document_id || !opening)
		return
	log_tgui_lifecycle(client(), "open timed out ([document_id]) after [DisplayTimeText(TGUI_OPEN_PROBE_TIMEOUT)].", window = src)
	abort_open("timed out")

/// Ends an open in progress without a page: nothing queued is delivered, the shell goes back to CLOSED.
/datum/tgui_window/proc/abort_open(why)
	if(!opening)
		return
	opening = FALSE
	cancel_after(src, "open_probe_timeout")
	log_tgui_lifecycle(client(), "open abandoned ([document_id]): [why].", window = src)
	status = TGUI_WINDOW_CLOSED
	message_queue = null

/// Whether there is a client to talk to (a seam: the tests give a window a stand-in transport).
/datum/tgui_window/proc/reachable()
	return !!client()

/// Writes one encoded message to the page. The only place a message leaves the window.
/datum/tgui_window/proc/deliver(message)
	client() << output(message, is_browser \
		? "[id]:update" \
		: "[id].browser:update")

/**
 * public
 *
 * Reinitializes the panel with previous data used for initialization.
 */
/datum/tgui_window/proc/reinitialize()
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
/datum/tgui_window/proc/is_ready()
	return status == TGUI_WINDOW_READY

/**
 * public
 *
 * Checks if the window can be sanely suspended.
 *
 * return bool
 */
/datum/tgui_window/proc/can_be_suspended()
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
/datum/tgui_window/proc/acquire_lock(datum/tgui/ui, list/default_geometry)
	// A READY pooled window may still be visibly painting its previous interface:
	// close() sends the browser-side suspend asynchronously, and a rapid reopen can
	// acquire the shell before that message is processed. Hide it synchronously on
	// the server before the new owner can send content, otherwise the new content
	// flashes at the previous interface's geometry and React hides it a frame later.
	if(client() && pooled)
		geometry_preapplied = FALSE
		preapplied_geometry = null
		#ifdef TGUI_DEV_DIAGNOSTICS
		log_tgui(client(), "TGUI transition: stage=server-acquire-hide-sending generation=[generation + 1] previous_visible=[visible] status=[status] native_shell=[native_shell].", window = src)
		#endif
		if(native_shell)
			log_tgui(client(), "Native alpha=0 sent: acquire, generation [generation + 1].", window = src)
			winset(client(), id, "alpha=0")
		winshow(client(), id, FALSE)
		var/list/resolved_geometry = LAZYACCESS(client().tgui_resolved_geometries, ui?.interface)
		if(islist(resolved_geometry))
			var/list/native_settings = list()
			if(resolved_geometry["size"])
				native_settings["size"] = resolved_geometry["size"]
			if(resolved_geometry["pos"])
				native_settings["pos"] = resolved_geometry["pos"]
			if(length(native_settings))
				winset(client(), id, native_settings)
				preapplied_geometry = native_settings.Copy()
			geometry_preapplied = TRUE
		else if(islist(default_geometry))
			var/width = default_geometry["width"]
			var/height = default_geometry["height"]
			if(isnum(width) && isnum(height))
				var/default_size = "[width]x[height]"
				winset(client(), id, "size=[default_size]")
				preapplied_geometry = list("size" = default_size)
				geometry_preapplied = TRUE
		#ifdef TGUI_DEV_DIAGNOSTICS
		log_tgui(client(), "TGUI transition: stage=server-acquire-hide-sent generation=[generation + 1].", window = src)
		#endif
	generation++
	last_sent = null // the next UI's page starts over
	locked = TRUE
	rel_set(src, nameof(locked_by), ui)
	visible = FALSE

/**
 * public
 *
 * Release the window lock.
 */
/datum/tgui_window/proc/release_lock()
	// Clean up assets sent by tgui datum which requested the lock
	if(locked)
		sent_assets = null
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
/datum/tgui_window/proc/subscribe_messages(datum/object, delegate)
	PROC_SLOT(delegate)
	rel_set(src, nameof(subscriber_object), object)
	subscriber_delegate = delegate

/**
 * public
 *
 * Unsubscribes the datum. Do not forget to call this when cleaning up.
 */
/datum/tgui_window/proc/unsubscribe(datum/object)
	rel_clear(src, nameof(subscriber_object))
	subscriber_delegate = null

/**
 * public
 *
 * Close the UI.
 *
 * optional can_be_suspended bool
 */
/datum/tgui_window/proc/close(can_be_suspended = TRUE as num)
	last_sent = null
	if(!reachable())
		abort_open("closed without a client")
		release_lock()
		status = TGUI_WINDOW_CLOSED
		message_queue = null
		return
	if(can_be_suspended && can_be_suspended())
		#ifdef TGUI_DEBUGGING
		log_tgui_lifecycle(client(), "[id]/close: suspending")
		#endif
		// Do not rely on the asynchronous browser suspend handler to hide the shell.
		// The pool can hand this READY window to another UI immediately after return.
		if(pooled)
			#ifdef TGUI_DEV_DIAGNOSTICS
			log_tgui(client(), "TGUI transition: stage=server-release-hide-sending generation=[generation] previous_visible=[visible] status=[status] native_shell=[native_shell].", window = src)
			#endif
			if(native_shell)
				log_tgui(client(), "Native alpha=0 sent: release, generation [generation].", window = src)
				winset(client(), id, "alpha=0")
			winshow(client(), id, FALSE)
			#ifdef TGUI_DEV_DIAGNOSTICS
			log_tgui(client(), "TGUI transition: stage=server-release-hide-sent generation=[generation].", window = src)
			#endif
		visible = FALSE
		status = TGUI_WINDOW_READY
		send_message("suspend")
		return
	#ifdef TGUI_DEBUGGING
	log_tgui_lifecycle(client(), "[id]/close")
	#endif
	abort_open("closed")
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
/datum/tgui_window/proc/send_message(type, payload, force, same_key)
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
		last_sent -= type
	var/message = encode_message(type, payload_json)
	// Place into queue if window is still loading
	if(!force && (status != TGUI_WINDOW_READY || opening))
		if(!message_queue)
			message_queue = list()
		message_queue += list(message)
		return
	deliver(message)

/// The message string a page gets for `type` with its JSON payload, url-encoded once (TGUI_CREATE_MESSAGE's format).
/datum/tgui_window/proc/encode_message(type, payload_json)
	return wrap_message(type, url_encode(payload_json))

/// The message string for `type` around a payload already JSON- and url-encoded (a cached one: asset mappings).
/datum/tgui_window/proc/wrap_message(type, encoded_payload)
	return "%7b%22type%22%3a%22[type]%22%2c%22payload%22%3a[encoded_payload]%7d"

/// Sends `type` with a payload already encoded (wrap_message()): no JSON or url encoding, no admin-link scan (the payload is the server's
/// own, never ui_data text).
/datum/tgui_window/proc/send_encoded(type, encoded_payload, force)
	send_raw_message(wrap_message(type, encoded_payload), force)

/// Forgets what was last sent under `same_key`: the page dropped that state (a tab it removed), so the next message under it goes out.
/datum/tgui_window/proc/forget_sent(same_key)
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
/datum/tgui_window/proc/send_raw_message(message, force)
	if(!reachable())
		return
	// Place into queue if window is still loading
	if(!force && (status != TGUI_WINDOW_READY || opening))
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
/datum/tgui_window/proc/send_asset(datum/asset/asset)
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
/datum/tgui_window/proc/flush_message_queue()
	if(!reachable() || !message_queue || opening)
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
/datum/tgui_window/proc/replace_html(inline_html = "" as text)
	client() << output(url_encode(inline_html), is_browser \
		? "[id]:replaceHtml" \
		: "[id].browser:replaceHtml")

/** Verify an idle pooled native shell (prewarmed, or released by its UI) is not visible on the client. */
/datum/tgui_window/proc/audit_prewarmed_hidden()
	if(!client() || locked || !pooled || !native_shell)
		return
	dx_winget(src, client(), id, "is-visible", PROC_REF(prewarmed_visibility_read))

/// dx_winget() callback for audit_prewarmed_hidden(): re-checks, then hides a shown shell.
/datum/tgui_window/proc/prewarmed_visibility_read(is_visible)
	if(!client() || locked || !pooled || !native_shell)
		return
	if(is_visible == "true")
		log_tgui(client(), "Idle pooled shell was visible (prewarmed [prewarmed], status [status]); forcing it hidden.", window = src)
		winshow(client(), id, FALSE)

/// Window is fully visible and we can make fragile calls
ACTION(tgui_window_visible, client, FIXED, notice = /datum/notice/tgui_window_visible)

/// The page reported in: the window is READY and what it was sent while loading goes out (held back while the open's last probe is pending).
/datum/tgui_window/proc/became_ready()
	if(status == TGUI_WINDOW_READY)
		return
	status = TGUI_WINDOW_READY
	flush_message_queue()

/**
 * private
 *
 * Callback for handling incoming tgui messages.
 */
/datum/tgui_window/proc/on_message(type, payload, href_list)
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
	// A reusable shell's browser keeps retrying `suspend` until the server confirms
	// it. If the shell was reacquired by a new UI in the meantime, that retry must
	// not close the new occupant.
	if(type == "suspend")
		var/suspend_generation = text2num("[payload?["generation"]]")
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
	if(type == "ready" && prewarmed && !locked)
		audit_prewarmed_hidden()
	// Pass message to UI that requested the lock
	if(locked && locked_by())
		var/prevent_default = locked_by().on_message(type, payload, href_list)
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
				log_tgui_lifecycle(client(), "Reveal acknowledged for [locked_by()?.interface] generation [generation] in [id] native_shell=[native_shell].", window = src)
			visible = TRUE
			var/reported_size = payload?["geometry"]?["size"]
			var/reported_pos = payload?["geometry"]?["pos"]
			if(locked_by()?.interface && istext(reported_size))
				var/static/regex/safe_size = regex(@"^\d+x\d+$")
				if(safe_size.Find(reported_size))
					var/list/safe_geometry = list("size" = reported_size)
					if(istext(reported_pos))
						var/static/regex/safe_pos = regex(@"^-?\d+,-?\d+$")
						if(safe_pos.Find(reported_pos))
							safe_geometry["pos"] = reported_pos
					var/client/geometry_client = client()
					LAZYSET(geometry_client.tgui_resolved_geometries, locked_by().interface, safe_geometry)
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
/datum/tgui_window/proc/truncated_perf_payload(payload)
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

/datum/tgui_window/vv_edit_var(var_name, var_value)
	return var_name != NAMEOF(src, id) && ..()

/datum/tgui_window/proc/create_oversized_payload(payload_id, message_type, chunk_count)
	if(LAZYACCESS(oversized_payloads, payload_id))
		stack_trace("Attempted to create oversized tgui payload with duplicate ID.")
		return
	LAZYINITLIST(oversized_payloads); oversized_payloads[payload_id] = list(
		"type" = message_type,
		"count" = chunk_count,
		"chunks" = list(),
	)
	after(src, 10 SECONDS, PROC_REF(remove_oversized_payload), key = "payload_timeout:[payload_id]", with = list(payload_id))

/datum/tgui_window/proc/append_payload_chunk(payload_id, chunk)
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

/datum/tgui_window/proc/remove_oversized_payload(payload_id)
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
