/*!
 * Copyright (c) 2020 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

/**
 * tgui subsystem
 *
 * Contains all tgui state and subsystem code.
 *
 */

/// One coherent, immutable TGUI publication. Windows retain this datum so a
/// later live build cannot mix their shell runtime with another build's chunks.
/datum/tgui_asset_generation
	var/id as text|null
	var/station_url as text|null
	var/basehtml as text|null
	var/list/chunk_manifest //: list(text = json)
	var/list/chunk_files //: list(text = text)
	var/list/window_geometry_manifest //: list(text = json)
	/// A live generation's own shell/chunk bundles, created with it and owned by it.
	/// Null for the boot generation, which reads the asset registry's singletons.
	var/datum/asset/simple/live_shell_assets
	var/datum/asset/simple/namespaced/live_chunk_assets


/datum/tgui_asset_generation/proc/get_default_geometry(interface_name as text) as /list /*returns: list(text = json)*/
	var/list/geometry = LAZYACCESS(window_geometry_manifest, interface_name)
	if(!islist(geometry) || !isnum(geometry["width"]) || !isnum(geometry["height"]))
		return null
	return geometry

/datum/tgui_asset_generation/proc/get_interface_chunks(interface_name as text) /*returns: num|text|list(text)*/
	return LAZYACCESS(chunk_manifest, interface_name)

/datum/tgui_asset_generation/proc/station_shell(datum/asset/asset) as text|null
	if(station_url)
		if(istype(asset, /datum/asset/simple/tgui_panel))
			return "tgui-panel"
		if(istype(asset, /datum/asset/simple/tgui) || istype(asset, /datum/asset/simple/tgui_live_generation))
			return "tgui"
	return null

/datum/tgui_asset_generation/proc/get_chunk_base_url() as text
	if(station_url)
		return station_url
	if(istype(chunk_assets(), /datum/asset/simple/namespaced/tgui_live_generation_chunks))
		var/datum/asset/simple/namespaced/tgui_live_generation_chunks/live_chunks = chunk_assets()
		return live_chunks.get_public_base_url()
	if(istype(chunk_assets(), /datum/asset/simple/namespaced/tgui_chunks))
		var/datum/asset/simple/namespaced/tgui_chunks/boot_chunks = chunk_assets()
		return boot_chunks.get_public_base_url()
	return null

/datum/tgui_asset_generation/proc/get_chunk_assets(list/filenames) as /list /*returns: list(text = /datum/asset_cache_item)*/
	if(!islist(filenames) || !length(filenames))
		return null
	if(istype(chunk_assets(), /datum/asset/simple/namespaced/tgui_live_generation_chunks))
		var/datum/asset/simple/namespaced/tgui_live_generation_chunks/live_chunks = chunk_assets()
		return live_chunks.get_assets(filenames)
	var/list/result = list()
	for(var/filename in filenames)
		var/datum/asset_cache_item/item = chunk_assets()?.assets[filename]
		if(item)
			result[filename] = item
	return result

SYSTEM_DEF(tgui)
	name = "tgui"
	phase = KERNEL_PHASE_K
	latency_class = LATENCY_L0
	wait = 9
	periodic_runlevels = RUNLEVEL_LOBBY | RUNLEVELS_DEFAULT
	init_stage = INITSTAGE_MAIN
	needs = list(
		/datum/system/assets
	)

	/// A list of all open UIs
	var/list/all_uis = list() //: list(/datum/tgui)
	/// The current modal of each host datum, keyed by handle_of(host) (code/modules/tgui/modal.dm): owned here, a deleted modal leaves it.
	var/alist/modals //: alist(num = /datum/tgui_modal)
	/// The HTML base used for all UIs.
	var/basehtml as text|null
	/// interface name -> list of code-split chunk files (`*.chunk.js`/`.css`) that
	/// must be delivered to render it. Read from tgui-chunk-manifest.json at PreInit;
	/// consumed by /datum/tgui/proc/send_assets(). Null/empty means the build didn't
	/// emit a manifest (e.g. an unsplit bundle) — interfaces then rely on whatever is
	/// already in the main bundle.
	var/list/chunk_manifest //: list(text = json)
	/// Deduplicated sequential list of every file in chunk_manifest. Sent once to
	/// idle browser shells so Chromium can populate its HTTP cache without importing
	/// or evaluating every interface module.
	var/list/chunk_files //: list(text = text)
	/// Shared interface default geometry emitted from the same TS registry used by Window.
	var/list/window_geometry_manifest //: list(text = json)
	/// Number of idle reusable browser shells kept warm per client. The reserve
	/// is replenished as shells are acquired instead of opening the whole pool at
	/// login, avoiding a Chromium startup burst while keeping normal opens warm.
	var/prewarm_window_reserve = 2 as num
	/// Currently published coherent TGUI generation. New or reinitialized shells
	/// pin this object; older shells retain the generation they already loaded.
	var/datum/tgui_asset_generation/current_asset_generation
	/// All generations remain alive for the process lifetime so old content-addressed
	/// URLs and browse_rsc resources cannot disappear beneath an open shell.
	var/list/asset_generations = list() //: list(/datum/tgui_asset_generation)
	var/asset_generation_sequence = 0 as num

CAPABILITIES(/datum/system/tgui)
	ref_one(nameof(current_asset_generation))
	owns_many(nameof(modals), /datum/tgui_modal)
	ref_many(nameof(all_uis), /datum/tgui)

/datum/system/tgui/preinit()
	basehtml = file2text('tgui/public/tgui.html')

	// Inject inline helper functions
	var/helpers = file2text('tgui/public/helpers.min.js')
	helpers = "<script type='text/javascript'>\n[helpers]\n</script>"
	basehtml = replacetextEx(basehtml, "<!-- tgui:helpers -->", helpers)

	// Inject inline ntos-error styles
	var/ntos_error = file2text('tgui/public/ntos-error.min.css')
	ntos_error = "<style type='text/css'>\n[ntos_error]\n</style>"
	basehtml = replacetextEx(basehtml, "<!-- tgui:ntos-error -->", ntos_error)

	basehtml = replacetextEx(basehtml, "<!-- tgui:nt-copyright -->", "Nanotrasen (c) 2284-[text2num(UTC_YEAR) + STATION_YEAR_OFFSET]") // This can't use the GLOB as it runs before those are populated

	// Load the code-split chunk manifest (interface name -> chunk files) emitted by
	// the rspack build. Just a file read here, same as basehtml above — safe at PreInit.
	// The chunk files themselves are registered into the asset cache later, by
	// SSassets/Initialize() which loads every /datum/asset subtype (including
	// /datum/asset/simple/tgui_chunks). We must NOT register them here: PreInit runs
	// before SSassets is ready, and hashing the files that early runtimes ("bad index").
	load_chunk_manifest()
	load_window_geometry_manifest()

/datum/system/tgui/proc/load_chunk_manifest(manifest_path = "tgui/public/tgui-chunk-manifest.json" as text) as null
	chunk_manifest = null
	chunk_files = null
	var/raw = fexists(manifest_path) ? file2text(manifest_path) : null
	if(!raw)
		return
	var/list/decoded_chunk_manifest /*: json */ = json_decode(raw)
	if(!islist(decoded_chunk_manifest))
		log_tgui(null, "Rejected invalid chunk manifest [manifest_path].")
		return
	chunk_manifest = decoded_chunk_manifest
	var/list/seen_files = list()
	chunk_files = list()
	for(var/interface_name in chunk_manifest)
		var/list/interface_files = chunk_manifest[interface_name]
		for(var/filename in interface_files)
			if(!seen_files[filename])
				seen_files[filename] = TRUE
				LAZYADD(chunk_files, filename)

/datum/system/tgui/proc/load_window_geometry_manifest(manifest_path = "tgui/public/tgui-window-manifest.json" as text) as null
	if(fexists(manifest_path))
		var/raw = file2text(manifest_path)
		if(raw)
			var/list/decoded_window_geometry_manifest /*: json */ = json_decode(raw)
			if(!islist(decoded_window_geometry_manifest))
				log_tgui(null, "Rejected invalid window geometry manifest [manifest_path].")
				return
			window_geometry_manifest = decoded_window_geometry_manifest

/datum/system/tgui/proc/get_default_geometry(interface_name as text) as /list /*returns: list(text = json)*/
	var/datum/tgui_asset_generation/generation = get_current_asset_generation()
	return generation?.get_default_geometry(interface_name)

/datum/system/tgui/proc/get_current_asset_generation() as /datum/tgui_asset_generation
	if(current_asset_generation)
		return current_asset_generation
	var/datum/tgui_asset_generation/generation = new
	generation.id = "boot"
	generation.basehtml = basehtml
	generation.chunk_manifest = chunk_manifest
	generation.chunk_files = chunk_files
	generation.window_geometry_manifest = window_geometry_manifest
	asset_generations += generation
	rel_set(src, nameof(current_asset_generation), generation)
	return generation

/// Validates and atomically publishes a complete live TGUI generation. Nothing
/// in the current generation is mutated; failure leaves every window untouched.
/datum/system/tgui/proc/reload_development_chunks() as num
	var/development_directory = "tgui/public/.tmp"
	var/development_manifest = "[development_directory]/tgui-chunk-manifest.json"
	var/development_geometry = "[development_directory]/tgui-window-manifest.json"
	if(!fexists(development_manifest) || !fexists(development_geometry) || !fexists("[development_directory]/tgui.bundle.js") || !fexists("[development_directory]/tgui.bundle.css"))
		log_tgui(null, "Rejected incomplete live TGUI generation: required shell or manifest file missing.", context = "SStgui/reload_development_chunks")
		return FALSE
	var/list/new_manifest /*: json */ = json_decode(file2text(development_manifest))
	var/list/new_geometry_manifest /*: json */ = json_decode(file2text(development_geometry))
	if(!islist(new_manifest) || !islist(new_geometry_manifest))
		log_tgui(null, "Rejected invalid live TGUI generation manifest.", context = "SStgui/reload_development_chunks")
		return FALSE
	var/list/chunk_filenames = list()
	var/list/new_chunk_files = list()
	for(var/interface_name in new_manifest)
		var/list/interface_files = new_manifest[interface_name]
		if(!islist(interface_files) || !length(interface_files))
			log_tgui(null, "Rejected live TGUI generation: [interface_name] has no chunk files.", context = "SStgui/reload_development_chunks")
			return FALSE
		for(var/filename in interface_files)
			if(findtext(filename, "/") || findtext(filename, "\\") || !fexists("[development_directory]/[filename]"))
				log_tgui(null, "Rejected live TGUI generation: unsafe or missing chunk [filename].", context = "SStgui/reload_development_chunks")
				return FALSE
			if(!chunk_filenames[filename])
				new_chunk_files += filename
			chunk_filenames[filename] = TRUE
	var/generation_id = "live-[++asset_generation_sequence]"
	var/datum/asset/simple/tgui_live_generation/new_shell = new(development_directory, generation_id)
	var/datum/asset/simple/namespaced/tgui_live_generation_chunks/new_chunks = new(development_directory, chunk_filenames)
	var/datum/tgui_asset_generation/generation = new
	generation.id = generation_id
	generation.basehtml = basehtml
	generation.chunk_manifest = new_manifest
	generation.chunk_files = new_chunk_files
	generation.window_geometry_manifest = new_geometry_manifest
	generation.live_shell_assets = new_shell
	generation.live_chunk_assets = new_chunks
	asset_generations += generation
	// The single assignment is the publication point. A window sees the complete
	// old generation or the complete new one, never partially-updated state.
	rel_set(src, nameof(current_asset_generation), generation)
	for(var/client/client in GLOB.clients)
		client.tgui_chunk_warm_started = FALSE
	log_tgui(null, "Published immutable TGUI asset generation [generation_id] with [length(new_chunk_files)] chunks.", context = "SStgui/reload_development_chunks")
	return TRUE

/datum/system/tgui/OnConfigLoad()
	var/storage_iframe = CONFIG_GET(string/storage_cdn_iframe)

	if(storage_iframe && storage_iframe != /datum/config_entry/string/storage_cdn_iframe::default)
		basehtml = replacetextEx(basehtml, "\[tgui:storagecdn]", storage_iframe)
		return

	if(CONFIG_GET(string/asset_transport) == "webroot")
		var/datum/asset_cache_item/item = SSassets.register_asset("iframe.html", file("tgui/public/iframe.html"))
		basehtml = replacetextEx(basehtml, "\[tgui:storagecdn]", SSassets.get_asset_url("iframe.html", item))
		return

	if(!storage_iframe)
		return

	basehtml = replacetextEx(basehtml, "\[tgui:storagecdn]", storage_iframe)

/datum/system/tgui/on_shutdown()
	close_all_uis()

/datum/system/tgui/stat_entry(msg as text)
	msg = "P:[length(all_uis)]"
	return ..()

/// Only the development asset watcher runs periodically.
/datum/system/tgui/reactions()
	. = ..()
	. += work_every(0.5 SECONDS, PROC_REF(refresh_station_ui), phase = KERNEL_PHASE_K, when_proc = PROC_REF(station_ui_ready), lane = LANE_URGENT)

// Evaluate the launch flags at runtime. Declaration tables may be baked in another process.
/datum/system/tgui/proc/station_ui_ready() as num
	return world.params["rustydream-ui"] == "1" && world.params["rustydream-session"] == "1" && work_ready()

/datum/system/tgui/proc/refresh_station_ui(dt as num) as num
	if(!fexists("data/rd-ui-current"))
		return STEP_DONE
	var/token = file2text("data/rd-ui-current")
	if(!token || token == current_asset_generation?.id)
		return STEP_DONE
	try
		publish_station_ui(token, CONFIG_GET(string/asset_cdn_url))
	catch(var/exception/e)
		report_caught_exception(e, "station UI reload")
	return STEP_DONE

/// The local watcher validates all route dependencies before the atomic marker swap.
/// Direct HTTP URLs avoid blocking the game to register hundreds of assets per edit.
/datum/system/tgui/proc/publish_station_ui(token as text, cdn as text) as num
	var/static/regex/valid_id = regex("^\[0-9a-f\]{32}$")
	if(length(token) != 32 || !valid_id.Find(token) || findtext(cdn, "http://127.0.0.1:") != 1)
		return FALSE
	var/directory = "data/asset-store/rd-ui/[token]"
	for(var/file_name in list("tgui.bundle.js", "tgui.bundle.css", "tgui-panel.bundle.js", "tgui-panel.bundle.css", "tgui-chunk-manifest.json", "tgui-window-manifest.json"))
		if(!fexists("[directory]/[file_name]"))
			return FALSE
	var/list/routes /*: json */ = json_decode(file2text("[directory]/tgui-chunk-manifest.json"))
	var/list/geometry /*: json */ = json_decode(file2text("[directory]/tgui-window-manifest.json"))
	if(!islist(routes) || !length(routes) || !islist(geometry) || !length(geometry))
		return FALSE
	var/datum/tgui_asset_generation/generation = new
	generation.id = token
	generation.basehtml = basehtml
	generation.station_url = "[cdn]rd-ui/[token]/"
	generation.chunk_manifest = routes
	generation.window_geometry_manifest = geometry
	var/datum/tgui_asset_generation/previous = current_asset_generation
	asset_generations += generation
	rel_set(src, nameof(current_asset_generation), generation)
	var/refreshed = 0
	for(var/client/C in GLOB.clients)
		var/alist/windows /*: alist(text = /datum/tgui_window) */ = C.session?.tgui_windows
		for(var/window_id in windows)
			var/datum/tgui_window/W = windows[window_id]
			// The panel's ready callback restores its docked children.
			if(!W || W.status == TGUI_WINDOW_CLOSED || istype(W, /datum/tgui_window/column_part))
				continue
			for(var/datum/asset/asset in W.initial_assets)
				if(generation.station_shell(asset))
					W.reinitialize()
					refreshed++
					break
	if(previous?.station_url)
		asset_generations -= previous
	log_tgui(null, "Published station UI [token], refreshed [refreshed] windows.", context = "SStgui/refresh_station_ui")
	return TRUE

/**
 * public
 *
 * Requests a usable tgui window from the pool.
 * Returns null if pool was exhausted.
 *
 * required user mob
 * return datum/tgui
 */
/datum/system/tgui/proc/request_pooled_window(mob/user, requested_interface as text) as /datum/tgui_window
	if(!user.client)
		return null
	var/alist/windows = user.client.session?.tgui_windows || alist()
	var/datum/tgui_window/window
	var/datum/tgui_window/warming
	var/cold_index
	var/datum/tgui_asset_generation/current_assets = get_current_asset_generation()
	// Keep a pending local lobby frame and its authoritative publication on
	// the same channel. In play all nine slots are general purpose again.
	var/in_lobby = isnewplayer(user)
	var/reserved = 0
	if(in_lobby)
		if(requested_interface == "PreferencesMenu")
			reserved = TGUI_LOBBY_PREFERENCES
		else if(requested_interface == "LateChoices")
			reserved = TGUI_LOBBY_JOBS
	for(var/i in 1 to TGUI_WINDOW_HARD_LIMIT)
		if(reserved ? i != reserved : (in_lobby && (i == TGUI_LOBBY_PREFERENCES || i == TGUI_LOBBY_JOBS)))
			continue
		// The browser reports readiness. Prefer a live matching document over
		// a lower-numbered cold slot. Do not start two Browses for one lease.
		var/datum/tgui_window/candidate = windows[TGUI_WINDOW_ID(i)]
		if(candidate?.locked)
			continue
		if(!candidate || candidate.status == TGUI_WINDOW_CLOSED || candidate.asset_generation() != current_assets)
			if(!cold_index)
				cold_index = i
			continue
		if(candidate.is_ready())
			window = candidate
			break
		if(!warming && candidate.prewarmed && candidate.status == TGUI_WINDOW_LOADING)
			warming = candidate
	if(!window)
		window = warming
	if(!window && cold_index)
		var/window_id = TGUI_WINDOW_ID(cold_index)
		window = windows[window_id]
		if(!window)
			window = new(user.client, window_id, pooled = TRUE)
		window.prewarmed = FALSE
		window.status = TGUI_WINDOW_LOADING
	if(!window)
		log_tgui(user, "Error: Pool exhausted",
			context = "SStgui/request_pooled_window")
		return null
	if(!after_pending(src, "prewarm:[REF(user.client)]"))
		after(src, 1 SECOND, PROC_REF(maintain_client_prewarm), key = "prewarm:[REF(user.client)]", with = list(user.client))
	return window

/**
 * Warm the reusable browser pool for a newly connected client.
 *
 * Slots are staggered by the caller so asset delivery and browser startup do
 * not create one large login spike. A slot already opened or acquired by a
 * real UI is left untouched.
 */
/datum/system/tgui/proc/prewarm_client_window(client/client, pool_index as num) as null
	if(!client || QDELETED(client) || pool_index < 1 || pool_index > TGUI_WINDOW_SOFT_LIMIT)
		return
	var/window_id = TGUI_WINDOW_ID(pool_index)
	var/datum/tgui_window/window = client.tgui_window_of(window_id)
	if(!window)
		window = new(client, window_id, pooled = TRUE)
	if(window.locked || window.status != TGUI_WINDOW_CLOSED)
		return
	window.prewarmed = TRUE
	STAMP(window, prewarm_started_at, CLOCK_WORLD)
	window.initialize(
		strict_mode = TRUE,
		fancy = TRUE,
		assets = list(get_current_asset_generation().shell_assets()),
	)
	var/flush_queue = window.send_asset(get_asset_datum(/datum/asset/simple/namespaced/fontawesome))
	flush_queue |= window.send_asset(get_asset_datum(/datum/asset/simple/namespaced/tgfont))
	flush_queue |= window.send_asset(get_asset_datum(/datum/asset/simple/namespaced/tgui_extra_fonts))
	flush_queue |= window.send_asset(get_asset_datum(/datum/asset/json/icon_ref_map))
	if(flush_queue)
		client.session?.flush_assets()

/** Keep a small idle reserve warm, starting at most one browser per call. */
/datum/system/tgui/proc/maintain_client_prewarm(client/client) as null
	if(!client || QDELETED(client))
		return
	var/reserve_count = 0
	var/closed_index
	for(var/index in 1 to TGUI_WINDOW_SOFT_LIMIT)
		var/window_id = TGUI_WINDOW_ID(index)
		var/datum/tgui_window/window = client.tgui_window_of(window_id)
		if(!window)
			if(!closed_index)
				closed_index = index
			continue
		// A prewarmed shell that never reported `ready` (browser hung, page lost)
		// would otherwise count toward the reserve forever. Tear it down so the
		// slot is rebuilt.
		if(!window.locked && window.prewarmed && window.status == TGUI_WINDOW_LOADING \
			&& window.prewarm_started_at && ELAPSED(window, prewarm_started_at, CLOCK_WORLD) > TGUI_PREWARM_LOAD_TIMEOUT)
			log_tgui(client, "Prewarmed shell never became ready after [DisplayTimeText(world.time - window.prewarm_started_at)]; replacing it.", window = window)
			window.prewarmed = FALSE
			window.prewarm_started_at = 0
			window.close(can_be_suspended = FALSE)
		if(!window.locked && (window.status == TGUI_WINDOW_READY || (window.prewarmed && window.status == TGUI_WINDOW_LOADING)))
			reserve_count++
		else if(!window.locked && window.status == TGUI_WINDOW_CLOSED && !closed_index)
			closed_index = index
	// General-purpose idle windows cannot satisfy the two dedicated lobby routes.
	if(closed_index && (reserve_count < prewarm_window_reserve || (isnewplayer(client.mob) && (closed_index == TGUI_LOBBY_PREFERENCES || closed_index == TGUI_LOBBY_JOBS))))
		prewarm_client_window(client, closed_index)

/datum/system/tgui/proc/schedule_client_prewarm(client/client) as null
	if(!client)
		return
	// Lobby documents were published with their menu. Only replenish
	// the general pool here, staggering new pages for direct game logins.
	maintain_client_prewarm(client)
	for(var/index in 2 to prewarm_window_reserve)
		after(src, (index - 1) TICKS, PROC_REF(maintain_client_prewarm), clock = CLOCK_WORLD, with = list(client))

/// Fixed native controls are part of the skin. Teardown is ordered before the
/// next Browse. A delayed existence reply must never hide the next document.
/datum/system/tgui/proc/hide_stale_window(client/client, window_id as text) as null
	if(!client || client.tgui_window_of(window_id)?.locked)
		return
	log_tgui(client, "Native alpha=0 sent: stale window [window_id].")
	winset(client, window_id, "alpha=0;is-visible=false")

/**
 * public
 *
 * Force closes all tgui windows.
 *
 * required user mob
 */
/datum/system/tgui/proc/force_close_all_windows(mob/user) as null
	log_tgui(user, context = "SStgui/force_close_all_windows")
	var/client/client = user?.client
	if(!client)
		return
	// Only the pooled slots are torn down. Dedicated windows (browseroutput, mapwindow.tooltip, rpane.mediapanel, lobby_browser, ...) share
	// this registry and must stay registered, exactly as reconcile_client_windows does.
	for(var/i in 1 to TGUI_WINDOW_HARD_LIMIT)
		var/window_id = TGUI_WINDOW_ID(i)
		var/datum/tgui_window/window = client.tgui_window_of(window_id)
		if(window)
			// Drop any UI still attached so it does not keep a dead window around.
			if(window.locked_by())
				window.locked_by().close(can_be_suspended = FALSE)
			window.release_lock()
			window.status = TGUI_WINDOW_CLOSED
			window.message_queue = null
			client.tgui_window_drop(window_id)
		hide_stale_window(client, window_id)
		client << browse(null, "window=[window_id]")

/// DreamSeeker retains native controls across reconnects and server process
/// restarts. Hide and close those shells before this client builds a fresh pool,
/// otherwise an old page can surface without a matching server-side datum.
/datum/system/tgui/proc/reconcile_client_windows(client/client) as null
	if(!client)
		return
	client.tgui_chunk_warm_started = FALSE
	for(var/index in 1 to TGUI_WINDOW_HARD_LIMIT)
		var/window_id = TGUI_WINDOW_ID(index)
		// Dedicated windows (statbrowser, browseroutput, etc.) share
		// this registry but do not use TGUI_WINDOW_ID and must remain registered.
		var/datum/tgui_window/stale_window = client.tgui_window_of(window_id)
		if(stale_window)
			client.tgui_window_drop(window_id)
		hide_stale_window(client, window_id)
		client << browse(null, "window=[window_id]")

/**
 * public
 *
 * Force closes the tgui window by window_id.
 *
 * required user mob
 * required window_id string
 */
/datum/system/tgui/proc/force_close_window(mob/user, window_id as text) as null
	log_tgui(user, context = "SStgui/force_close_window")
	// Close all tgui datums based on window_id.
	for(var/datum/tgui/ui in user.tgui_open_uis)
		if(ui.window() && ui.window().id == window_id)
			ui.close(can_be_suspended = FALSE)
	// Close window directly just to be sure.
	hide_stale_window(user.client, window_id)
	user << browse(null, "window=[window_id]")

/**
 * public
 *
 * Try to find an instance of a UI, and push an update to it.
 *
 * required user mob The mob who opened/is using the UI.
 * required src_object datum The object/datum which owns the UI.
 * optional ui datum/tgui The UI to be updated, if it exists.
 * optional force_open bool If the UI should be re-opened instead of updated.
 *
 * return datum/tgui The found UI.
 */
/datum/system/tgui/proc/try_update_ui(
		mob/user,
		datum/src_object,
		datum/tgui/ui) as /datum/tgui
	// Look up a UI if it wasn't passed
	if(isnull(ui))
		ui = get_open_ui(user, src_object)
	// Couldn't find a UI.
	if(isnull(ui))
		return null
	ui.process_status()
	// UI ended up with the closed status
	// or is actively trying to close itself.
	// FIXME: Doesn't actually fix the paper bug.
	if(ui.status <= STATUS_CLOSE)
		ui.close()
		return null
	ui.send_update()
	return ui

/**
 * public
 *
 * Get a open UI given a user and src_object.
 *
 * required user mob The mob who opened/is using the UI.
 * required src_object datum The object/datum which owns the UI.
 *
 * return datum/tgui The found UI.
 */
/datum/system/tgui/proc/get_open_ui(mob/user, datum/src_object) as /datum/tgui
	// No UIs opened for this src_object
	if(!LAZYLEN(src_object?.open_tguis))
		return null
	for(var/datum/tgui/ui in src_object.open_tguis)
		// Make sure we have the right user
		if(read_once(ui.user) == user)
			return ui
	return null

/**
 * public
 *
 * Update all UIs attached to src_object.
 *
 * Pushes are coalesced (one per UI per UI_PUSH_THROTTLE window). `now_ui` is the UI
 * whose user just acted: it is pushed inline so the click feels instant.
 *
 * required src_object datum The object/datum which owns the UIs.
 * optional now_ui datum/tgui A UI to push immediately instead of coalescing.
 *
 * return int The number of UIs updated.
 */
/datum/system/tgui/proc/update_uis(datum/src_object, datum/tgui/now_ui) as num
	// No UIs opened for this src_object
	if(!LAZYLEN(src_object?.open_tguis))
		return 0
	var/count = 0
	for(var/datum/tgui/ui in src_object.open_tguis)
		// Check if UI is valid.
		if(ui?.src_object() && ui.user && ui.src_object().tgui_host(ui.user))
			if(ui == now_ui)
				ui.push_reply()
			else
				ui.request_push()
			count++
	return count

/**
 * public
 *
 * Close all UIs attached to src_object.
 *
 * required src_object datum The object/datum which owns the UIs.
 *
 * return int The number of UIs closed.
 */
/datum/system/tgui/proc/close_uis(datum/src_object) as num
	// No UIs opened for this src_object
	if(!LAZYLEN(src_object?.open_tguis))
		return 0
	var/count = 0
	for(var/datum/tgui/ui in src_object.open_tguis)
		// Check if UI is valid.
		if(ui?.src_object() && ui.user && ui.src_object().tgui_host(ui.user))
			ui.close()
			count++
	return count

/**
 * public
 *
 * Close all UIs regardless of their attachment to src_object.
 *
 * return int The number of UIs closed.
 */
/datum/system/tgui/proc/close_all_uis() as num
	var/count = 0
	for(var/datum/tgui/ui in all_uis)
		// Check if UI is valid.
		if(ui?.src_object() && ui.user && ui.src_object().tgui_host(ui.user))
			ui.close()
			count++
	return count

/**
 * public
 *
 * Update all UIs belonging to a user.
 *
 * required user mob The mob who opened/is using the UI.
 * optional src_object datum If provided, only update UIs belonging this src_object.
 *
 * return int The number of UIs updated.
 */
/datum/system/tgui/proc/update_user_uis(mob/user, datum/src_object) as num
	var/count = 0
	if(length(user?.tgui_open_uis) == 0)
		return count
	for(var/datum/tgui/ui in user.tgui_open_uis)
		if(isnull(src_object) || (ui.src_object == src_object))
			ui.process(TRUE)
			count++
	return count

/**
 * public
 *
 * Close all UIs belonging to a user.
 *
 * required user mob The mob who opened/is using the UI.
 * optional src_object datum If provided, only close UIs belonging this src_object.
 *
 * return int The number of UIs closed.
 */
/datum/system/tgui/proc/close_user_uis(mob/user, datum/src_object, logout = FALSE as num) as num
	var/count = 0
	if(length(user?.tgui_open_uis) == 0)
		return count
	for(var/datum/tgui/ui in user.tgui_open_uis)
		if((isnull(src_object) || (ui.src_object == src_object)) && ui.closeable)
			ui.close(logout = logout)
			count++
	return count

/**
 * private
 *
 * Add a UI to the list of open UIs.
 *
 * required ui datum/tgui The UI to be added.
 */
/datum/system/tgui/proc/on_open(datum/tgui/ui) as null
	if(ui.user)
		LAZYOR(ui.user.tgui_open_uis, ui)
	var/datum/ui_owner = ui.src_object()
	ui_owner.include_open_tguis(ui)
	rel_add(src, nameof(all_uis), ui)

/**
 * private
 *
 * Remove a UI from the list of open UIs.
 *
 * required ui datum/tgui The UI to be removed.
 *
 * return bool If the UI was removed or not.
 */
/datum/system/tgui/proc/on_close(datum/tgui/ui) as num
	// Remove it from the list of processing UIs.
	rel_remove(src, nameof(all_uis), ui)
	// If the user exists, remove it from them too.
	if(ui.user)
		LAZYREMOVE(ui.user.tgui_open_uis, ui)
	var/datum/ui_owner = ui.src_object()
	if(ui_owner)
		ui_owner.remove_open_tguis(ui)
	return TRUE

/**
 * private
 *
 * Handle client logout, by closing all their UIs.
 *
 * required user mob The mob which logged out.
 *
 * return int The number of UIs closed.
 */
/datum/system/tgui/proc/on_logout(mob/user) as null
	close_user_uis(user, logout = TRUE)

/**
 * private
 *
 * Handle clients switching mobs, by transferring their UIs.
 *
 * required user source The client's original mob.
 * required user target The client's new mob.
 *
 * return bool If the UIs were transferred.
 */
/datum/system/tgui/proc/on_transfer(mob/source, mob/target) as num
	// The old mob had no open UIs.
	if(length(source?.tgui_open_uis) == 0 || QDELETED(target))
		return FALSE
	// Transfer all the UIs.
	for(var/datum/tgui/ui in source.tgui_open_uis)
		transfer_ui(ui, target)
	// Clear the old list.
	source.tgui_open_uis.Cut()
	return TRUE

/**
 * private
 *
 * Re-home one UI onto a different mob, keeping both mobs' open-UI lists coherent.
 *
 * required ui datum/tgui The UI to move.
 * required target mob The UI's new user.
 *
 * return bool If the UI was transferred.
 */
/datum/system/tgui/proc/transfer_ui(datum/tgui/ui, mob/target) as num
	if(QDELETED(ui) || ui.closing || QDELETED(target))
		return FALSE
	var/mob/source = ui.user
	if(source == target)
		return FALSE
	// One write: the declared link (/datum/tgui::user <-> /mob::tgui_open_uis) leaves the old user's list and joins the new one's.
	rel_set(ui, nameof(ui.user), target)
	ui.status_watch()
	return TRUE

/// The shell asset bundle of this generation: its own for a live build, else the registry singleton.
/datum/tgui_asset_generation/proc/shell_assets() as /datum/asset/simple
	return live_shell_assets || get_asset_datum(/datum/asset/simple/tgui)

/// The chunk asset bundle of this generation: its own for a live build, else the registry singleton.
/datum/tgui_asset_generation/proc/chunk_assets() as /datum/asset/simple/namespaced
	return live_chunk_assets || get_asset_datum(/datum/asset/simple/namespaced/tgui_chunks)

// ---- Modals of host datums (code/modules/tgui/modal.dm): the one place that touches `modals` ----

/// The modal `host` shows now, or null.
/proc/tgui_modal_current(datum/host) as /datum/tgui_modal
	return ALAZYACCESS(SStgui.modals, entity_handle_of(host))

/// Takes `host`'s modal out of SStgui without disposing of it.
/proc/tgui_modal_detach(datum/host) as /datum
	return rel_take(SStgui, nameof(SStgui.modals), key = entity_handle_of(host))

/// Makes `modal` the one `host` shows; SStgui owns it from here.
/proc/tgui_modal_attach(datum/host, datum/tgui_modal/modal) as /datum
	return rel_add(SStgui, nameof(SStgui.modals), modal, handle_of(host))

/// Changes to a dynamic collection can affect any viewer of its interface,
/// including a viewer who opened the window when the collection was empty.
/datum/system/tgui/proc/refresh_interface(interface_id as text) as null
	for(var/datum/tgui/ui as anything in all_uis)
		if(ui?.interface == interface_id && !ui.closing)
			ui_push_queue(ui)
