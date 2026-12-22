/*!
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/**
 * tgui datum (represents a UI).
 */
/datum/tgui
	/// The mob who opened/is using the UI.
	var/mob/user
	var/datum/lookup_read_scope/lookup_scope
	/// The object which owns the UI.
	var/tmp/datum/src_object
	/// The title of the UI.
	var/title as text|null
	/// The window_id for browse() and onclose().
	var/tmp/datum/tgui_window/window
	/// Key that is used for remembering the window geometry.
	var/window_key //: text|null
	/// Deprecated: Window size.
	var/window_size //: list(num)|null
	/// The interface (template) to be used for this UI.
	var/interface //: text|null
	/// A bundled application-specific loading view (job search or the full editor size).
	var/early_shell = FALSE as num
	/// If the UI has been initialized yet.
	var/initialized = FALSE as num
	/// Ready confirms a document, not delivery of the interface assets.
	var/opening_assets = FALSE as num
	/// An asset acknowledgement for the previous display must not release a new one.
	var/surface_version = 0 as num
	/// Zombie timer rounds that found a core column window still unanswered (the backoff of its re-open).
	var/ping_rounds = 0 as num
	/// The document of the window's page the armed zombie timer is timing (a column window's page changes when the column page reloads).
	var/ping_document as text|null
	/// Time of opening the window.
	var/opened_at = 0 as num
	/// Stops further updates when close() was called.
	var/closing = FALSE as num
	/// The status/visibility of the UI.
	var/status = STATUS_INTERACTIVE as num
	/// Timed refreshing state
	var/refreshing = FALSE as num
	/// Topic state used to determine status/interactability.
	var/tmp/datum/tgui_state/state_static
	/// Rate limit client refreshes to prevent DoS.
	COOLDOWN_DECLARE(refresh_cooldown)
	/// The id of any ByondUi elements that we have opened
	var/list/open_byondui_elements //: list(null|num|text)
	/// The map z-level to display.
	var/map_z_level = 1 as num
	/// The Parent UI
	var/tmp/datum/tgui/parent_ui
	/// Children of this UI
	var/list/children = list() /* ALLOW(instance_list): d: tgui window tree; many call sites */ //: list(/datum/tgui)
	/// Any partial packets that we have received from TGUI, waiting to be sent
	var/partial_packets //: list(text = text)|null
	/// If the window should be closed with other windows when requested
	var/closeable = TRUE as num

/**
 * public
 *
 * Create a new UI.
 *
 * required user mob The mob who opened/is using the UI.
 * required src_object datum The object or datum which owns the UI.
 * required interface string The interface used to render the UI.
 * optional title string The title of the UI.
 * optional parent_ui datum/tgui The parent of this UI.
 * optional ui_x int Deprecated: Window width.
 * optional ui_y int Deprecated: Window height.
 * optional window datum/tgui_window: The window to display this TGUI within
 *
 * return datum/tgui The requested UI.
 */
/datum/tgui/New(mob/user, datum/src_object, interface as text, title as text, datum/tgui/parent_ui, ui_x as num, ui_y as num, datum/tgui_window/window)
	rel_set(src, nameof(user), user)
	rel_set(src, nameof(src_object), src_object)
	src.interface = interface
	if(title)
		src.title = title
	src.state_static = src_object.tgui_state()
	rel_set(src, nameof(parent_ui), parent_ui)
	if(parent_ui)
		rel_add(parent_ui, nameof(parent_ui.children), src)
	// Deprecated
	if(ui_x && ui_y)
		src.window_size = list(ui_x, ui_y)

	if(window)
		rel_set(src, nameof(window), window)
		src.window_key = window.id
	else
		// One saved place and size per interface, shared by every instance of it: a key per object (its ref) never matched the next
		// object's window, so no size was ever recalled, and each new key pushed a saved one out of the page's recent list.
		src.window_key = "[interface]-main"

/**
 * public
 *
 * Open this UI (and initialize it with data).
 *
 * Args:
 * preinitialized: bool - if TRUE, we will not attempt to force strict mode on the tgui's window datum
 *
 * return bool - TRUE if a new pooled window is opened, FALSE in all other situations including if a new pooled window didn't open because one already exists.
 */
/datum/tgui/proc/open(preinitialized = FALSE as num, datum/tgui_window/destination, placement as text) as num
	#ifdef TGUI_DEV_DIAGNOSTICS
	var/startup_timer = "tgui-open-[REF(src)]"
	var/list/startup_profile = list()
	rustg_time_reset(startup_timer)
	#endif
	if(!user?.client)
		return FALSE
	// A dock/float changes the presentation endpoint of this subscription.
	// Check both endpoints before releasing the source. No close hooks, action
	// replay or second UI registration. A full pool leaves the source intact.
	if(destination)
		if(closing || destination.locked || !destination.reachable() || destination.client() != user.client || window()?.locked_by() != src)
			return FALSE
	else if(window() && window().status > TGUI_WINDOW_LOADING && (window().pooled || window().locked))
		return FALSE
	process_status()
	if(status < STATUS_UPDATE)
		return FALSE
	if(destination)
		var/datum/tgui_window/previous = window()
		cancel_after(src, "ping")
		if(docked)
			dock_on_close()
		terminate_byondui_elements()
		open_byondui_elements = null
		previous.release_lock()
		previous.close()
		rel_set(src, nameof(window), destination)
		float_at = placement
		ping_rounds = 0
		initialized = FALSE
		view_hidden = FALSE
		view_stale = FALSE
	else if(!window())
		rel_set(src, nameof(window), dock_window() || SStgui.request_pooled_window(user, interface))
	#ifdef TGUI_DEV_DIAGNOSTICS
	startup_profile["pool_acquired_ms"] = rustg_time_milliseconds(startup_timer)
	#endif
	if(!window())
		return FALSE
	STAMP(src, opened_at, CLOCK_WORLD)
	if(!destination)
		tgui_count_open(interface)
	surface_version++
	opening_assets = TRUE
	window().acquire_lock(src)
	dock_on_open()
	if(!window().is_ready() && !preinitialized && !(window().prewarmed && window().status == TGUI_WINDOW_LOADING))
		window().initialize(
			strict_mode = TRUE,
			fancy = TRUE,
			assets = list(
				SStgui.get_current_asset_generation().shell_assets(),
				))
	// Acknowledging a page and receiving its first snapshot are separate.
	// Let the client recover that snapshot even when no later change occurs.
	if(window().native_shell || window().is_ready() || preinitialized)
		window().send_message("ping", list("generation" = window().generation))
	// The browser can place and close the frame before any interface-specific
	// assets or gameplay reads. Column parts carry this in their open envelope.
	if(window().native_shell)
		window().send_message("update", list("config" = full_config(opening = TRUE)))
	#ifdef TGUI_DEV_DIAGNOSTICS
	startup_profile["shell_ready_ms"] = rustg_time_milliseconds(startup_timer)
	var/needs_flush = send_assets(startup_profile, startup_timer)
	#else
	var/needs_flush = send_assets()
	#endif
	// The assets must have arrived before the first payload, or the page asks for chunks
	// that aren't there yet. The client's ack (not a poll) releases the payload; a client
	// that never answers gets it after ASSET_FLUSH_TIMEOUT.
	if(needs_flush && user.client.session)
		#ifdef TGUI_DEV_DIAGNOSTICS
		user.client.session.flush_assets(src, PROC_REF(send_open_payload), surface_version, startup_profile, startup_timer)
		#else
		user.client.session.flush_assets(src, PROC_REF(send_open_payload), surface_version)
		#endif
	else
		#ifdef TGUI_DEV_DIAGNOSTICS
		send_open_payload(surface_version, startup_profile, startup_timer)
		#else
		send_open_payload(surface_version)
		#endif
	if(!destination)
		SStgui.on_open(src)
		status_watch()
	// A shell that never answers is a zombie: one timer, cancelled when it does (or when the window closes).
	arm_ping_timeout()

	return TRUE

/// The first payload: config, data and static data together. Sent once assets have arrived.
/datum/tgui/proc/send_open_payload(for_surface as num, list/startup_profile /*: list(text = json) */, startup_timer) as null
	if(for_surface != surface_version || closing || QDELETED(src) || !window() || !user?.client || window().locked_by() != src)
		return
	opening_assets = FALSE
	if(!view_hidden)
		view_stale = FALSE
	// An asset acknowledgement can arrive after range or ownership changed.
	process_status()
	if(status == STATUS_CLOSE)
		close()
		return
	#ifdef TGUI_DEV_DIAGNOSTICS
	if(startup_profile)
		startup_profile["assets_flushed_ms"] = rustg_time_milliseconds(startup_timer)
		var/list/startup_payload = get_payload(
			with_data = status >= STATUS_UPDATE,
			with_static_data = TRUE,
			startup_profile = startup_profile,
			startup_timer = startup_timer)
		startup_profile["payload_ready_ms"] = rustg_time_milliseconds(startup_timer)
		startup_payload["config"]["startup_profile"] = startup_profile.Copy()
		window().send_message("update", startup_payload)
		startup_profile["update_sent_ms"] = rustg_time_milliseconds(startup_timer)
		startup_profile["interface"] = interface
		startup_profile["prewarmed"] = window().prewarmed ? TRUE : FALSE
		startup_profile["native_shell"] = window().native_shell ? TRUE : FALSE
		startup_profile["generation"] = window().generation
		startup_profile["browser_profiling"] = client_profiling_enabled() ? TRUE : FALSE
		log_tgui(user, "Automatic TGUI server startup telemetry: [json_encode(startup_profile)]", window = window())
		return
	#endif
	window().send_message("update", get_payload(
		with_data = status >= STATUS_UPDATE,
		with_static_data = TRUE))
	if(window()?.pooled)
		log_tgui_lifecycle(user, "Initial snapshot for [interface] generation [window().generation] queued at [ELAPSED(src, opened_at, CLOCK_WORLD)] ds after open.", window = window())
	// A window floated out of the column opens under the pointer once (window_dock.dm); later updates leave it where it is.
	float_at = null


/// Queues this UI's assets. Returns TRUE when the caller must wait for the client's ack.
/datum/tgui/proc/send_assets(list/startup_profile /*: list(text = json) */, startup_timer) as num
	#ifdef TGUI_DEV_DIAGNOSTICS
	var/assets_started_ms = startup_profile ? rustg_time_milliseconds(startup_timer) : 0
	#endif

	var/flush_queue = window().send_asset(get_asset_datum(
		/datum/asset/simple/namespaced/fontawesome))
	flush_queue |= window().send_asset(get_asset_datum(
		/datum/asset/simple/namespaced/tgfont))
	flush_queue |= window().send_asset(get_asset_datum(
		/datum/asset/simple/namespaced/tgui_extra_fonts))
	flush_queue |= window().send_asset(get_asset_datum(
		/datum/asset/json/icon_ref_map))
	for(var/datum/asset/asset in src_object().ui_assets(user))
		flush_queue |= window().send_asset(asset)
	#ifdef TGUI_DEV_DIAGNOSTICS
	if(startup_profile)
		startup_profile["assets_queued_ms"] = rustg_time_milliseconds(startup_timer)
	#endif
	// Ship this interface's code-split chunk(s) before the window receives its
	// "update" payload, so the React side can lazy-import the interface module the
	// moment it mounts. Each interface chunk is self-contained (rspack splitChunks is
	// off), so the single manifest entry is the complete set of files needed — no
	// dependency closure. No-op when the build emitted no manifest (unsplit bundle).
	var/datum/tgui_asset_generation/asset_generation = window().asset_generation() || SStgui.get_current_asset_generation()
	var/list/interface_chunks = asset_generation.get_interface_chunks(interface)
	// Directly copying development chunks into BYOND's cache is not sufficient:
	// Chromium can request a file before BYOND has registered its browse_rsc name,
	// producing an intermittent ChunkLoadError. The asset transport deduplicates
	// files already sent to this client, so always use the reliable publication path.
	if(interface_chunks && !asset_generation.station_url)
		flush_queue |= SSassets.send_assets(user.client, asset_generation.get_chunk_assets(interface_chunks))
	#ifdef TGUI_DEV_DIAGNOSTICS
	if(startup_profile)
		startup_profile["asset_delivery_ms"] = rustg_time_milliseconds(startup_timer) - assets_started_ms
		startup_profile["asset_flush_required"] = flush_queue ? TRUE : FALSE
		startup_profile["interface_chunk_count"] = length(interface_chunks)
	#endif
	return flush_queue ? TRUE : FALSE

/datum/tgui/proc/client_profiling_enabled() as num
	return FALSE

/**
 * public
 *
 * Close the UI.
 *
 * optional can_be_suspended bool
 */
/datum/tgui/proc/close(can_be_suspended = TRUE as num, logout = FALSE as num) as null
	if(lookup_scope)
		rel_clear(src, nameof(lookup_scope))
	if(closing)
		return
	closing = TRUE
	for(var/datum/tgui/child in children)
		child.close(can_be_suspended, logout)
	// If we don't have window_id, open proc did not have the opportunity
	// to finish, therefore it's safe to skip this whole block.
	if(docked)
		dock_on_close()
	if(window())
		// Windows you want to keep are usually blue screens of death
		// and we want to keep them around, to allow user to read
		// the error message properly.
		window().release_lock()
		window().close(can_be_suspended, logout)
		if(!QDELETED(src_object()))
			src_object().tgui_close(user)
		if(user?.client)
			terminate_byondui_elements()
	// Whatever happened to the window (a deleted tgui_window clears this UI's
	// relation to it, so window() is null here), the UI must leave every list
	// that registered it: all_uis, the user's tgui_open_uis and
	// the src_object's open_tguis. Skipping this with the window gone left the
	// spent UI in those lists and it hard-deleted (ref count 3).
	SStgui.on_close(src)
	status_unwatch()
	cancel_after(src, "ping")

	// Unset machine just to be sure.
	if(!QDELETED(user))
		user.unset_machine()

	state_static = null
	var/datum/tgui/parent = parent_ui()
	if(parent)
		rel_remove(parent, nameof(parent.children), src)
	rel_clear(src, nameof(parent_ui))
	spent(src)

/**
 * public
 *
 * Closes all ByondUI elements, left dangling by a forceful TGUI exit,
 * such as via Alt+F4, closing in non-fancy mode, or terminating the process
 *
 */
/datum/tgui/proc/terminate_byondui_elements() as null

	for(var/byondui_element in open_byondui_elements)
		winset(user.client, byondui_element, list("parent" = ""))


/**
 * public
 *
 * Replace current ui.state with a new one.
 *
 * required state datum/ui_state/state Next state
 */
/datum/tgui/proc/set_state(datum/tgui_state/state) as null
	src.state_static = state

/**
 * public
 *
 * Makes an asset available to use in tgui.
 *
 * required asset datum/asset
 *
 * return bool - true if an asset was actually sent
 */
/datum/tgui/proc/send_asset(datum/asset/asset) /*returns: num|list(text|list(text))*/
	if(!window())
		CRASH("send_asset() was called either without calling open() first or when open() did not return TRUE.")
	return window().send_asset(asset)

/**
 * public
 *
 * Send a full update to the client (includes static data).
 *
 * optional custom_data list Custom data to send instead of ui_data.
 * optional force bool Send an update even if UI is not interactive.
 */
/datum/tgui/proc/send_full_update(custom_data, force as num) as null
	if(closing)
		return
	if(!initialized || opening_assets || view_hidden)
		view_stale = TRUE
		return
	if(!user?.client)
		return
	var/should_update_data = force || status >= STATUS_UPDATE
	window().send_message("update", get_payload(
		custom_data,
		with_data = should_update_data,
		with_static_data = TRUE))

/**
 * public
 *
 * Send a partial update to the client (excludes static data).
 *
 * optional custom_data list Custom data to send instead of ui_data.
 * optional force bool Send an update even if UI is not interactive.
 */
/datum/tgui/proc/send_update(custom_data, force as num) as null
	if(closing)
		return
	if(!initialized || opening_assets || view_hidden)
		view_stale = TRUE
		return
	if(!user?.client)
		return
	var/should_update_data = force || status >= STATUS_UPDATE
	// A data push the page already shows (the reads that marked the window changed, the data did not) is dropped by the window.
	window().send_message("update", get_payload(
		custom_data,
		with_data = should_update_data), same_key = "update")

/**
 * private
 *
 * The per-push config: only what can change between pushes.
 */
/datum/tgui/proc/slim_config() as /list /*returns: list(text = num|text)*/
	return list(
		"title" = title,
		"status" = status,
		"refreshing" = FALSE,
		"mapZLevel" = map_z_level,
	)

/**
 * private
 *
 * The complete config block, sent once on open, ready and full updates.
 */
/datum/tgui/proc/full_config(opening = FALSE as num) as /list /*returns: list(text = json)*/
	var/datum/tgui_asset_generation/asset_generation = window()?.asset_generation() || SStgui.get_current_asset_generation()
	var/list/default_geometry = asset_generation.get_default_geometry(interface)
	return list(
		"opening" = opening,
		"early_shell" = early_shell,
		"chunk_base_url" = asset_generation.get_chunk_base_url(),
		"title" = title,
		"status" = status,
		"interface" = list(
			"name" = interface,
			"layout" = user.client?.session?.window_layout(),
		),
		"refreshing" = FALSE,
		"mapZLevel" = map_z_level,
		"mapInfo" = list(
			"maxx" = world.maxx,
			"maxy" = world.maxy,
		),
		"window" = list(
			"key" = window_key,
			"size" = window_size,
			"fancy" = TRUE,
			"locked" = FALSE,
			"scale" = FALSE,
			"prewarmed" = window()?.prewarmed ? TRUE : FALSE,
			"generation" = window()?.generation || 0,
			"native_shell" = window()?.native_shell ? TRUE : FALSE,
			"default_geometry" = default_geometry,
			"docked" = docked ? TRUE : FALSE,
			"float_at" = float_at,
			// These states only allow use or close the window. No range or incapacitation indicator applies.
			"hide_status" = (istype(state_static, /datum/tgui_state/always_state) || istype(state_static, /datum/tgui_state/admin_state) || istype(state_static, /datum/tgui_state/mentor_state) || istype(state_static, /datum/tgui_state/ticket_state) || istype(state_static, /datum/tgui_state/observer_state)) ? TRUE : FALSE,
			"dockable" = dockable() ? TRUE : FALSE,
			// Docked: whether the column offers float for it (never for an always-docked interface such as the stat panel).
			"floatable" = GLOB.window_dock_always_docked[interface] ? FALSE : TRUE,
			// Docked: whether an entry holding it can fold to its header (never an always-docked interface).
			"collapsible" = GLOB.window_dock_always_docked[interface] ? FALSE : TRUE,
			// Docked: whether the column offers close (and float, with floatable) buttons and a drag out for it (never an always-docked or always-open interface).
			"closable" = (GLOB.window_dock_always_docked[interface] || GLOB.window_dock_always_open[interface]) ? FALSE : TRUE,
		),
		"client" = opening ? list() : list(
			"ckey" = user.client.ckey,
			"chatlog_token" = user.client.chatlog_token || "",
			"address" = user.client.address,
			"computer_id" = user.client.computer_id,
			// The development cache handshake is the explicit live-profiling switch
			// (see client_profiling_enabled()). A normal server running production
			// assets therefore pays no browser-profiler overhead.
			"profiling" = client_profiling_enabled() ? TRUE : FALSE,
		),
		"user" = opening ? list() : list(
			"name" = "[user]",
			"observer" = isobserver(user),
		),
	)

/**
 * private
 *
 * Package the data to send to the UI, as JSON.
 *
 * return list
 */
/datum/tgui/proc/get_payload(custom_data, with_data as num, with_static_data as num, list/startup_profile /*: list(text = json) */, startup_timer) as /list /*returns: list(text = json)*/
	var/list/json_data = list()
	// The full config block (window, client, preferences, geometry) only goes out with
	// static data: open, ready and full updates. A data push carries the slim block --
	// the frontend merges config, so everything not resent keeps its value.
	json_data["config"] = with_static_data ? full_config() : slim_config()
	if(with_data)
		prepare_lookup_reads()
	var/data = custom_data || with_data && src_object().tgui_data(user, src, state(), !!with_static_data)
	#ifdef TGUI_DEV_DIAGNOSTICS
	if(startup_profile)
		startup_profile["dynamic_data_ms"] = rustg_time_milliseconds(startup_timer)
	#endif
	if(data)
		json_data["data"] = data
	var/static_data = with_static_data && present_tgui_static_data(src_object(), user, tgui_is_observer_view(user, src))
	#ifdef TGUI_DEV_DIAGNOSTICS
	if(startup_profile)
		startup_profile["static_data_ms"] = rustg_time_milliseconds(startup_timer)
	#endif
	if(static_data)
		json_data["static_data"] = static_data
	if(src_object().tgui_shared_states)
		json_data["shared"] = src_object().tgui_shared_states
	return json_data

/**
 * public
 *
 * Asks for a coalesced push, delivered in phase R (code/modules/tgui/ui_push.dm). Every request in one
 * tick becomes one push, so 50 update_uis() calls in a tick cost one tgui_data() per UI.
 *
 * optional reinteract bool Re-run tgui_interact on the push (update_uis semantics),
 * rather than only re-sending data.
 */
/datum/tgui/proc/request_push(reinteract = TRUE as num) as null
	if(closing || QDELETED(src))
		return
	ui_push_queue(src, reinteract ? UI_PUSH_INTERACT : UI_PUSH_DATA)

/**
 * private
 *
 * Run an update cycle for this UI. Called internally by SStgui
 * every second or so.
 */
/datum/tgui/process(force = FALSE as num)
	if(closing)
		return
	if(!ui_participants_alive())
		return
	// Update through the declared UI's refresh (its ui_prepare() hook, then the push)
	if(status != STATUS_DISABLED && force)
		ui_refresh(src_object(), user, src)
		return
	// Update status only
	var/needs_update = process_status()
	if(status <= STATUS_CLOSE && !keeps_open("status check"))
		close()
		return
	if(needs_update)
		send_status_update()

/**
 * private
 *
 * TRUE while the window's object, window and user are all still there. Closes the window (or, for a persistent
 * UI on a dedicated window, follows the client to its current mob) and returns FALSE otherwise.
 */
/datum/tgui/proc/ui_participants_alive() as num
	if(QDELETED(src_object()) || QDELETED(window()))
		close(can_be_suspended = FALSE)
		return FALSE
	// A persistent UI on a dedicated window (tooltip, media panel) outlives the
	// mob it was opened against: follow the client to its current mob rather than
	// tearing the page down with the dead mob.
	if(QDELETED(user) && !closeable && !window().pooled)
		var/mob/current_mob = window().client()?.mob
		if(QDELETED(current_mob) || !SStgui.transfer_ui(src, current_mob))
			close(can_be_suspended = FALSE)
			return FALSE
	var/datum/host = src_object().tgui_host(user)
	// If the object or user died (or something else), abort.
	if(QDELETED(host) || QDELETED(user))
		close(can_be_suspended = FALSE)
		return FALSE
	return TRUE

/// Arms the one zombie-window timer (cancelled when the window reports ready, or closes). It times the document the window holds now:
/// a column window gets longer than a native one, its page may still be starting, and a core column window backs off each round.
/datum/tgui/proc/arm_ping_timeout() as null
	ping_document = window()?.document_id
	var/delay = TGUI_PING_TIMEOUT
	if(istype(window(), /datum/tgui_window/column_part))
		delay = TGUI_COLUMN_PING_TIMEOUT
	if(ping_rounds)
		delay = min(delay * (2 ** ping_rounds), TGUI_PING_BACKOFF_MAX)
	after(src, delay, PROC_REF(ping_timeout), key = "ping", clock = CLOCK_WORLD)

/// The window holds a new document (the column page reloaded and the window was opened in it again): the old document's timer is
/// void, the new one starts now, when the page that must answer is up.
/datum/tgui/proc/ping_new_document() as null
	if(closing || initialized || QDELETED(src))
		return
	log_tgui_lifecycle(user, "Ping timer restarted for [interface]: window [window()?.id] now holds document [window()?.document_id] (was [ping_document || "none"]).", window = window(), context = "tgui/ping_timeout")
	ping_rounds = 0
	arm_ping_timeout()

/// Whether this UI is one of the two columns the player must always have (the stat panel and the chat): nothing closes them.
/datum/tgui/proc/core_column() as num
	return !!(GLOB.window_dock_always_docked[interface] || GLOB.window_dock_always_open[interface])

/// A close that comes from a check (status, a stale timer) is refused for a core column: logged, and the caller carries on.
/datum/tgui/proc/keeps_open(why as text) as num
	if(!core_column())
		return FALSE
	log_tgui_lifecycle(user, "Core column [interface] kept open: [why] (window [window()?.id], status [status]).", window = window(), context = "tgui/keeps_open")
	return TRUE

/// Sends the window its current status and data.
/datum/tgui/proc/send_status_update() as null
	window().send_message("update", get_payload())

/// The user, the host or the window stopped being referenced (deleted, or cleared): the status check decides what
/// that means for the window. Deferred to the presentation lane: this runs inside the other end's destruction.
/datum/tgui/proc/participant_gone(datum/other) as null
	if(closing || QDELETED(src))
		return
	ui_push_queue(src, UI_PUSH_STATUS)

/// The ping timer fired: a window that never reported ready is a zombie.
/datum/tgui/proc/ping_timeout() as null
	if(closing || initialized || QDELETED(src))
		return
	// A column window answers through the column page (the chat's browser): while that page is still loading the window cannot have
	// answered, so its time has not started. Killing it then closed the stat panel at login on a slow page load and nothing reopened it.
	var/datum/tgui_window/column_part/part = window()
	if(istype(part))
		var/datum/tgui_window/host = part.host()
		if(host && host.status == TGUI_WINDOW_LOADING)
			log_tgui_lifecycle(user, "Ping timer deferred: column window [part.id] ([interface]) waits on its column page [host.id], still loading; opened_at [opened_at] world.time [world.time].", context = "tgui/ping_timeout")
			arm_ping_timeout()
			return
		// The timer was armed for an earlier document: the page has since been given a new one, which has had no time of its own yet.
		if(part.document_id != ping_document)
			log_tgui_lifecycle(user, "Ping timer fired for document [ping_document || "none"] but [part.id] holds [part.document_id]: timing the new one.", window = part, context = "tgui/ping_timeout")
			arm_ping_timeout()
			return
	// The stat panel and the chat are never closed: an unanswered one is logged and opened in the page again, each round later than the last.
	if(core_column())
		ping_rounds++
		log_tgui_lifecycle(user, "Core column [interface] has not answered (round [ping_rounds]): window [window()?.id] status [window()?.status] host status [istype(part) ? part.host()?.status : "none"] opened_at [opened_at] world.time [world.time]; opening it again, not closing it.", window = window(), context = "tgui/ping_timeout")
		if(istype(part))
			var/rounds = ping_rounds
			part.reinitialize() // a new document restarts the timer (ping_new_document()); the backoff stays
			ping_rounds = rounds
		else if(window())
			window().send_message("ping", list("generation" = window().generation))
		arm_ping_timeout()
		return
	log_tgui_lifecycle(user, "Error: Zombie window detected, killing it with fire. window_id: [window()?.id] interface: [interface] window status: [window()?.status] opened_at: [opened_at] world.time: [world.time]", context = "tgui/ping_timeout")
	close(can_be_suspended = FALSE)

/**
 * private
 *
 * Updates the status, and returns TRUE if status has changed.
 */
/datum/tgui/proc/process_status() as num
	var/prev_status = status
	if(src_object())
		status = src_object().tgui_status(user, state())
	if(parent_ui())
		status = min(status, parent_ui().status)
	return prev_status != status

/datum/tgui/proc/set_map_z_level(nz as num) as null
	map_z_level = nz

/**
 * private
 *
 * Callback for handling incoming tgui messages.
 */
/datum/tgui/proc/on_message(type as text, list/payload /*: list(text = json) */, list/href_list /*: list(text = text) */, list/receipt /*: list(text = json) */) as num
	// Pass act type messages to tgui_act
	if(type && copytext(type, 1, 5) == "act/")
		var/act_type = copytext(type, 5)
		// The connection task echoes the local route timer to the offered
		// browser. It is never a game argument, permission or world clock.
		if(interface == "LobbyMenu" && islist(payload) && (act_type in list("late_join", "game_options", "character_setup")))
			payload -= "request"
			payload -= "started"
		#ifdef TGUI_DEBUGGING
		log_tgui(user, "Action: [act_type] [href_list["payload"]], Window: [window().id], Source: [src_object()]")
		#endif
		var/datum/input_event/ui_act/event = new(user, src, act_type, payload, state())
		if(receipt)
			receipt["actor"] = handle_of(user)
		event.window_receipt = receipt
		input_submit(event)
		return FALSE
	switch(type)
		if("snapshot/resync")
			if(!closing && window()?.locked_by() == src && payload?["generation"] == window().generation && COOLDOWN_FINISHED(src, refresh_cooldown))
				COOLDOWN_EXTEND(src, refresh_cooldown, 1 SECOND)
				process_status()
				if(status == STATUS_CLOSE)
					close()
				else
					send_full_update()
			return TRUE
		if("ready", "ping/reply")
			// An update between the initial snapshot and the first acknowledgement
			// would otherwise be lost. Rebuild once from current authorized data.
			var/reloaded = initialized && type == "ready"
			initialized = TRUE
			ping_rounds = 0
			cancel_after(src, "ping")
			if(reloaded || (view_stale && !view_hidden))
				view_stale = FALSE
				send_full_update()
			if(type == "ready")
				log_tgui_lifecycle(user, "UI [interface] reported ready: window [window()?.id] document [window()?.document_id].", window = window(), context = "tgui/ready")
		if("wm/dock", "wm/float", "wm/floated", "wm/geometry", "wm/dropped", "wm/drophint", "wm/view", "wm/log")
			dock_message(type, payload)
		if("wm/error")
			log_tgui_client_error(user, payload, window(), href_list?["document_id"])
		if("suspend")
			if(keeps_open("the page asked to suspend it"))
				return TRUE
			close(can_be_suspended = TRUE)
			return TRUE
		if("close")
			// A docked window the column must keep (always docked, or its last) is not closed from the page.
			if(docked && !may_leave_column(TRUE))
				log_tgui(user, "Refused to close [interface]: the column keeps it.", window = window())
				window()?.reinitialize()
				return TRUE
			close(can_be_suspended = FALSE)
			return TRUE
		if("log")
			// ALLOW(sys_topic_raw_dispatch): tgui protocol message field (fatal log flag), not a datum href action.
			if(href_list["fatal"])
				close(can_be_suspended = FALSE)
		if("setSharedState")
			if(status != STATUS_INTERACTIVE)
				return
			if(set_shared_state(href_list["key"], href_list["value"]))
				SStgui.update_uis(src_object())
		if(TGUI_MANAGED_BYONDUI_TYPE_RENDER)
			var/byond_ui_id = payload[TGUI_MANAGED_BYONDUI_PAYLOAD_ID]
			if(!byond_ui_id || LAZYLEN(open_byondui_elements) > TGUI_MANAGED_BYONDUI_LIMIT)
				return

			LAZYOR(open_byondui_elements, byond_ui_id)
		if(TGUI_MANAGED_BYONDUI_TYPE_UNMOUNT)
			var/byond_ui_id = payload[TGUI_MANAGED_BYONDUI_PAYLOAD_ID]
			if(!byond_ui_id)
				return

			LAZYREMOVE(open_byondui_elements, byond_ui_id)
		else
			// A window with a protocol of its own (the stat panel): its host handles what tgui does not.
			if(type && src_object()?.ui_raw_message(user, type, payload))
				return TRUE

/**
 * Stores one client-sent shared state (useSharedState) on the host datum, bounded: the key and value must be text, the key at most
 * TGUI_SHARED_STATE_MAX_KEY_LEN and the value at most TGUI_SHARED_STATE_MAX_VALUE_LEN characters, and a new key is refused once the host
 * holds TGUI_SHARED_STATE_MAX_KEYS. Every refusal is logged. Returns TRUE when the value was stored.
 */
/datum/tgui/proc/set_shared_state(key as text, value as text) as num
	var/datum/shared_state_owner = src_object()
	var/reason = shared_state_refusal(shared_state_owner, key, value)
	if(reason)
		log_tgui(user, "Refused setSharedState: [reason].", window = window(), src_object = shared_state_owner)
		return FALSE
	LAZYINITLIST(shared_state_owner.tgui_shared_states)
	shared_state_owner.tgui_shared_states[key] = value
	return TRUE

/// Why a client's shared state may not be stored on `owner`, or null when it may.
/datum/tgui/proc/shared_state_refusal(datum/owner, key as text, value as text) as text
	if(!owner)
		return "no host"
	if(!istext(key) || !length(key))
		return "key is not text"
	if(!istext(value))
		return "value for [copytext(key, 1, 33)] is not text"
	if(length(key) > TGUI_SHARED_STATE_MAX_KEY_LEN)
		return "key of [length(key)] characters over [TGUI_SHARED_STATE_MAX_KEY_LEN]"
	if(length(value) > TGUI_SHARED_STATE_MAX_VALUE_LEN)
		return "value for [key] of [length(value)] characters over [TGUI_SHARED_STATE_MAX_VALUE_LEN]"
	if(!(key in owner.tgui_shared_states) && LAZYLEN(owner.tgui_shared_states) >= TGUI_SHARED_STATE_MAX_KEYS)
		return "new key [key] past the [TGUI_SHARED_STATE_MAX_KEYS] key limit"
	return null

/// Wrapper for behavior to potentially wait until the next tick if the server is overloaded
/datum/tgui/proc/on_act_message(act_type as text, payload /*: list(text = json) */, state /*: /datum */) as null
	if(closing || QDELETED(src) || QDELETED(src_object()) || (window() && window().locked_by() != src))
		return
	var/datum/input_event/ui_act/event = input_resolving()
	var/list/receipt /*: list(text = json) */
	if(istype(event) && event.ui == src)
		receipt = event.window_receipt
		if(event.actor != user || (receipt && !current_command(receipt)))
			return
	process_status()
	if(src_object().tgui_act(act_type, payload, src, state, receipt))
		SStgui.update_uis(src_object(), src)
		if(isatom(src_object()) && !QDELETED(src_object()))
			var/atom/A = src_object()
			A.interaction_ran(user)

/// The src_object this refers to (a relation view: null once that is deleted).
/datum/tgui/proc/src_object() as /datum
	return src_object

/// The window this refers to (a relation view: null once that is deleted).
/datum/tgui/proc/window() as /datum/tgui_window
	return window

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui/proc/state() as /datum/tgui_state
	return state_static

CAPABILITIES(/datum/tgui)
	owns_one(nameof(lookup_scope), /datum/lookup_read_scope)
	links(/datum/tgui::user, /mob::tgui_open_uis, b_many = TRUE, a_on_unlink = PROC_REF(participant_gone))
	ref_one(nameof(src_object), on_unlink = PROC_REF(participant_gone))
	ref_one(nameof(window), on_unlink = PROC_REF(participant_gone))
	ref_many(nameof(children))
	ref_one(nameof(parent_ui))

/// The parent_ui this refers to (a relation view: null once that is deleted).
/datum/tgui/proc/parent_ui() as /datum/tgui
	return parent_ui


/// Bind contextual window reads before its pure output runs. The real window
/// owns these bindings; participant teardown and closing dispose of them.
/datum/tgui/proc/prepare_lookup_reads() as null
	var/datum/host = src_object()
	if(!host || QDELETED(host))
		return
	if(!lookup_scope)
		var/datum/lookup_read_scope/scope = new
		rel_set(src, nameof(lookup_scope), scope)
	var/datum/act/eval/A = present_eval_context(host, user)
	lookup_reads_prepare(host, A, lookup_scope)
	var/datum/unit = present_forwarded_unit(host)
	if(unit)
		lookup_reads_prepare(unit, A, lookup_scope)
	A.release()

/// Where the open counts of every interface are kept across rounds (the chunk prefetch ranks by them).
#define TGUI_OPEN_COUNTS_FILE "data/tgui_open_counts.json"
/// How many of the most opened interfaces have their chunks prefetched first.
#define TGUI_PREFETCH_TOP 30
/// The counts are written back to disk every this many opens (and lost at most that many on a crash).
#define TGUI_OPEN_COUNTS_FLUSH_EVERY 20

/// Interface name -> how many times players opened it, over every round so far (read once from TGUI_OPEN_COUNTS_FILE).
/proc/tgui_open_counts() as /list /*returns: list(text = num)*/
	var/static/alist/counts
	if(!counts)
		counts = alist()
		var/raw = rustg_file_exists(TGUI_OPEN_COUNTS_FILE) ? rustg_file_read(TGUI_OPEN_COUNTS_FILE) : null
		var/list/saved /*: json */ = raw ? json_decode(raw) : null
		for(var/interface in saved)
			if(isnum(saved[interface]))
				counts[interface] = saved[interface]
	return counts

/// Counts a window open of `interface` (kept across rounds) and logs it with this round's running count (the tgui log, "TGUI OPEN <interface> <n>").
/proc/tgui_count_open(interface as text) as num
	var/static/alist/round_counts = alist()
	var/static/unsaved = 0
	var/count = (round_counts[interface] || 0) + 1
	round_counts[interface] = count
	var/alist/counts = tgui_open_counts()
	counts[interface] = (counts[interface] || 0) + 1
	logger.Log(LOG_CATEGORY_HREF_TGUI, "TGUI OPEN [interface] [count]")
	if(++unsaved >= TGUI_OPEN_COUNTS_FLUSH_EVERY)
		unsaved = 0
		var/list/plain = list()
		for(var/name in counts)
			plain[name] = counts[name]
		rustg_file_write(json_encode(plain), TGUI_OPEN_COUNTS_FILE)
	return count

/// The chunk files of `generation` in prefetch order: the TGUI_PREFETCH_TOP most opened interfaces' chunks first (most opened first), then every
/// other chunk in manifest order. list(files, how many of them are the top interfaces').
/proc/tgui_ranked_chunk_files(datum/tgui_asset_generation/generation) as /list /*returns: tuple(list(text), num)*/
	var/list/manifest = generation?.chunk_manifest
	var/list/all_files /*: list(text = text) */ = generation?.chunk_files || list()
	if(!islist(manifest))
		return list(all_files, 0)
	var/alist/counts = tgui_open_counts()
	var/list/ranked_names = list()
	for(var/interface in manifest)
		if(counts[interface])
			ranked_names[interface] = counts[interface]
	ranked_names = sortTim(ranked_names, GLOBAL_PROC_REF(cmp_numeric_dsc), associative = TRUE)
	var/list/files = list()
	var/list/seen = list()
	var/taken = 0
	for(var/interface in ranked_names)
		if(++taken > TGUI_PREFETCH_TOP)
			break
		for(var/filename in manifest[interface])
			if(!seen[filename])
				seen[filename] = TRUE
				files += filename
	var/priority = length(files)
	for(var/filename in all_files)
		if(!seen[filename])
			files += filename
	return list(files, priority)

#undef TGUI_OPEN_COUNTS_FILE
#undef TGUI_PREFETCH_TOP
#undef TGUI_OPEN_COUNTS_FLUSH_EVERY
