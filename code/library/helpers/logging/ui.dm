/proc/log_href(text as text, list/data) as null
	logger.Log(LOG_CATEGORY_HREF, text, data)

/**
 * Appends a tgui-related log entry. All arguments are optional.
 */
/proc/log_tgui(
	user /*: /mob|/client */,
	message /*: text */,
	context /*: text */,
	datum/tgui_window/window,
	datum/src_object,
) as null

	var/entry = ""
	// Insert user info
	if(!user)
		entry += "<nobody>"
	else if(istype(user, /mob))
		var/mob/mob = user
		entry += "[mob.ckey] (as [mob] at [mob.x],[mob.y],[mob.z])"
	else if(istype(user, /client))
		var/client/client = user
		entry += "[client.ckey]"
	// Insert context
	if(context)
		entry += " in [context]"
	else if(window)
		entry += " in [window.id]"
	// Resolve src_object
	if(!src_object && window?.locked_by())
		src_object = window.locked_by().src_object()
	// Insert src_object info
	if(src_object)
		entry += "\nUsing: [src_object.type] [REF(src_object)]"
	// Insert message
	if(message)
		entry += "\n[message]"
	logger.Log(LOG_CATEGORY_HREF_TGUI, entry)

/// Reports a client may put in tgui.log per minute; the rest are counted into the next minute's first line.
#define TGUI_CLIENT_LOG_PER_MINUTE 120

/// What a tgui page reported (tgui/errors.ts: a failure, or breadcrumbs of its lifecycle). A failure keeps its context-tagged line in href.log
/// as before and also goes to tgui.log; breadcrumbs go to tgui.log only. `claimed_document` is the document the page says it is.
/proc/log_tgui_client_error(user /*: /client|/mob */, list/payload /*: list(text = json) */, datum/tgui_window/window, claimed_document as text) as null
	if(!islist(payload))
		return
	if(payload["kind"] != "breadcrumb")
		log_tgui(user, "[copytext(json_encode(payload), 1, 8001)]", context = "tgui_error", window = window)
	log_tgui_client_report(user, payload, window, claimed_document)

/// A page text field, bounded: the page chooses what it sends.
/proc/tgui_client_text(value, max_length = 300 as num) as text
	if(istext(value))
		return copytext(value, 1, max_length + 1)
	if(isnum(value))
		return "[value]"
	return null

/// One report in tgui.log, with the window id, the document and generation, and the interface it concerns. Rate limited per client.
/proc/log_tgui_client_report(user /*: /client|/mob */, list/payload /*: list(text = json) */, datum/tgui_window/window, claimed_document as text) as null
	var/client/player
	if(istype(user, /client))
		player = user
	else if(istype(user, /mob))
		var/mob/mob_user = user
		player = mob_user.client
	if(player?.tgui_panel && !player.tgui_panel.allow_client_log())
		return
	var/kind = tgui_client_text(payload["kind"], 40) || "unknown"
	var/window_id = window?.id || tgui_client_text(payload["window"], 80)
	var/document = tgui_client_text(claimed_document || payload["document"], 120)
	var/interface_name = window?.locked_by()?.interface || tgui_client_text(payload["name"], 120)
	var/text = ""
	if(kind == "breadcrumb")
		var/list/crumbs = payload["crumbs"]
		if(islist(crumbs))
			for(var/list/crumb in crumbs)
				if(!islist(crumb))
					continue
				text += "[tgui_client_text(crumb[1], 60)]@[tgui_client_text(crumb[2], 12)]"
				var/detail = tgui_client_text(length(crumb) >= 3 ? crumb[3] : null, 160)
				if(detail)
					text += "([detail])"
				text += " "
		text = copytext(text, 1, 2001)
	else
		text = "outcome=[tgui_client_text(payload["outcome"], 40)] message=[tgui_client_text(payload["message"], 1000)]"
		var/stack = tgui_client_text(payload["stack"], 1500)
		if(stack)
			text += "\nstack: [stack]"
		var/component = tgui_client_text(payload["component"], 600)
		if(component)
			text += "\ncomponent: [component]"
		var/crumb_trail = tgui_client_text(payload["trail"], 600)
		if(crumb_trail)
			text += "\ntrail: [crumb_trail]"
	logger.Log(LOG_CATEGORY_TGUI_CLIENT, "[player?.ckey || "<nobody>"] [kind] window=[window_id] document=[document] server_document=[window?.document_id] generation=[window?.generation] interface=[interface_name]: [text]")

/// A page-lifecycle line the server saw (a window opened, a stale page ignored, a column window closed): href.log keeps it as it did, and
/// tgui.log keeps it beside what the pages report, so one file tells the story of a page from both ends.
/proc/log_tgui_lifecycle(user /*: /client|/mob */, message as text, datum/tgui_window/window, context as text) as null
	log_tgui(user, message, context = context, window = window)
	var/client/player
	if(istype(user, /client))
		player = user
	else if(istype(user, /mob))
		var/mob/mob_user = user
		player = mob_user.client
	logger.Log(LOG_CATEGORY_TGUI_CLIENT, "[player?.ckey || "<nobody>"] server window=[window?.id || context] document=[window?.document_id] generation=[window?.generation]: [message]")

/// Whether this client's report fits its per-minute budget for tgui.log (TGUI_CLIENT_LOG_PER_MINUTE).
/datum/tgui_panel/proc/allow_client_log() as num
	if(COOLDOWN_FINISHED(src, client_log_window))
		COOLDOWN_START(src, client_log_window, 1 MINUTES)
		if(client_log_dropped)
			logger.Log(LOG_CATEGORY_TGUI_CLIENT, "[client()?.ckey] [client_log_dropped] report(s) dropped by the per-minute budget.")
			client_log_dropped = 0
		client_log_used = 0
	if(client_log_used >= TGUI_CLIENT_LOG_PER_MINUTE)
		client_log_dropped++
		return FALSE
	client_log_used++
	return TRUE
