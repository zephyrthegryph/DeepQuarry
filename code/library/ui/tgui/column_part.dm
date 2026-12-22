// A window inside the right-hand column's page (doc/rewrite/proposals/window_system.md section 12). The column is one browser, the
// chat's (tgui_panel); the stat panel and every docked tgui interface are windows in that page, each a column part: a /datum/tgui_window
// with its own id in the client's session, but no browser of its own. What it sends goes through the panel's window wrapped as
// `col/msg {wid, type, payload}`, one envelope encoded once (wrap_message(), asset mappings too); what the page sends for it comes back as `col/msg {wid, type, payload}` (tgui_panel on_message) and is handed to
// on_message() as if from its own page. A UI in a column part is routed, updated and closed exactly as in a native window.

/datum/tgui_window/column_part
	/// What the column page shows for it: COLUMN_PART_TGUI (a tgui interface).
	var/kind = COLUMN_PART_TGUI as text
	/// The host will deliver col/open from its own queue on first ready.
	var/open_queued = FALSE as num
	var/acknowledged = FALSE as num
	/// The column list index a drop asked for (null: wherever the page's saved arrangement puts this interface).
	var/at as num|null
	/// The body height (CSS px) the entry opens at, from a native window that docked (null: the page's saved height).
	var/height as num|null

/datum/tgui_window/column_part/New(client/client, id as text, kind = COLUMN_PART_TGUI as text)
	..(client, id, FALSE)
	src.kind = kind

/// The page that hosts the column: the chat's panel window.
/datum/tgui_window/column_part/proc/host() as /datum/tgui_window
	return client()?.tgui_panel?.window

/datum/tgui_window/column_part/reachable()
	return ..() && !!host()

/// Opens this window in the column page: no browse(), the page makes a window for it and reports `ready` through col/msg.
/datum/tgui_window/column_part/initialize(
		strict_mode = FALSE,
		fancy = FALSE,
		assets = list(),
		inline_html = "",
		inline_js = "",
		inline_css = "")
	if(!reachable())
		return
	rel_set(src, nameof(asset_generation), SStgui.get_current_asset_generation())
	initial_assets = assets
	status = TGUI_WINDOW_LOADING
	latest_command = 0
	command_bits = 0
	fatally_errored = FALSE
	last_sent = null
	var/static/document_sequence = 0
	document_id = "[id]-[world.time]-[++document_sequence]"
	for(var/datum/asset/asset in assets)
		asset.send(client())
	var/datum/tgui_window/page = host()
	open_queued = !page.is_ready()
	acknowledged = FALSE
	send_column_frame(page)
	if(!open_queued)
		watch_column_open()
	log_tgui_lifecycle(client(), "Column window opened ([kind], [document_id]).", window = src)
	// A new document for the window: the zombie timer of the one it replaced no longer counts, and the new one starts now.
	locked_by()?.ping_new_document()

/// Sending an empty view never reads interface data. An initial open or a
/// retransmission carries the same document identity and placement hint.
/datum/tgui_window/column_part/proc/send_column_frame(datum/tgui_window/page) as null
	var/datum/tgui/ui = locked_by()
	if(!ui || ui.closing || ui.user?.client != client())
		return
	page.send_message("col/open", list("wid" = id, "kind" = kind, "generation" = generation, "document" = document_id, "at" = at, "height" = height, "frame" = ui.full_config(opening = TRUE)))

/// Only start the clock when col/open has actually left the host's queue.
/datum/tgui_window/column_part/proc/watch_column_open(rounds = 0 as num) as null
	if(!acknowledged && status != TGUI_WINDOW_CLOSED)
		after(src, tgui_ready_watch_delay(rounds), PROC_REF(retry_column_open), key = "column_open", clock = CLOCK_WORLD, with = list(document_id, host()?.document_id, rounds))

/// The host answers a repeated open for the same document without remounting it.
/// A replaced host runs column_page_loaded() and owns its own fresh opens.
/datum/tgui_window/column_part/proc/retry_column_open(for_document, for_host, rounds) as null
	if(acknowledged || status == TGUI_WINDOW_CLOSED || document_id != for_document)
		return
	var/datum/tgui_window/page = host()
	if(!page?.is_ready() || page.document_id != for_host)
		return
	log_tgui_lifecycle(client(), "Retrying unacknowledged column open [for_document] on [for_host], round [rounds + 1].", window = src)
	send_column_frame(page)
	watch_column_open(rounds + 1)

/// Everything this window sends leaves through the column page, tagged with its id.
/// A column window's message is the panel page's `col/msg {wid, type, payload}`: the payload JSON nested in one envelope, url-encoded
/// once and scanned for admin links once (send_message()), not a native message wrapped and encoded again.
/datum/tgui_window/column_part/wrap_message(type as text, encoded_payload as text)
	return "[COLUMN_ENVELOPE_HEAD][id]%22%2c%22document%22%3a%22[document_id]%22%2c%22type%22%3a%22[type]%22%2c%22payload%22%3a[encoded_payload]%7d%7d"

/// Every message of a column window is an envelope (wrap_message()): it goes to the panel page as it is.
/datum/tgui_window/column_part/deliver(message as text)
	host()?.send_raw_message(message)

/datum/tgui_window/column_part/close(can_be_suspended = TRUE as num)
	cancel_after(src, "column_open")
	var/datum/tgui/closing_ui = locked_by()
	log_tgui_lifecycle(client(), "Column window closing: interface [closing_ui?.interface || "none"], status [status], host [host()?.id || "none"] status [host()?.status].", window = src)
	last_sent = null
	release_lock()
	visible = FALSE
	status = TGUI_WINDOW_CLOSED
	message_queue = null
	if(reachable())
		host().send_message("col/close", list("wid" = id, "document" = document_id))
	// Column ids are single-use. Retaining a closed slot grows the session
	// registry and slows every later dock count and page reattachment.
	if(client()?.tgui_window_of(id) == src)
		client().tgui_window_drop(id)
	log_tgui_lifecycle(client(), "Column window closed.", window = src)

/// Hook: a message from one of the column page's windows (`col/msg {wid, type, payload}`): to that window (content: window_dock.dm).
/datum/tgui_panel/proc/column_message(list/payload /*: list(text = json) */) as num
	return FALSE

/// Hook: a message of the column page itself (`col/page {type, payload}`: its layout saves, drop answers, logs), for the window dock.
/datum/tgui_panel/proc/column_page_message(list/payload /*: list(text = json) */) as num
	return FALSE

/// Hook: the column page (re)loaded and holds no windows: its saved arrangement and every open column window go to it again.
/datum/tgui_panel/proc/column_page_loaded() as null
	return
