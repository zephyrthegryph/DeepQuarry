// One /datum/client_session per connection. It owns the connection-scoped datums (panels,
// the tgui say windows, the tgui window pool, tooltips, media, the loot panel, the
// inspect panel, the keybind editor, the volume panel) and the asset-delivery jobs, so
// client/Destroy is qdel(session) and nothing is missed. /datum/persistent_client stays per
// player; the session is per connection.

/client/var/tmp/datum/client_session/session

/datum/client_session
	/// The connection this session belongs to. A /client isn't a datum, so this is a plain ref
	/// that Destroy() drops.
	var/tmp/client/client
	/// job id text -> TRUE, for acked asset jobs.
	var/tmp/list/completed_asset_jobs
	var/tmp/last_asset_job = 0 as num
	var/tmp/last_completed_asset_job = 0 as num
	/// job id text -> /datum/asset_waiter: who continues when the ack arrives.
	var/tmp/list/asset_waiters
	/// Window id -> the /datum/tgui_window open on this connection (a declared keyed relation: a deleted window leaves it).
	var/tmp/alist/tgui_windows

// The client's own hrefs (the stat panel, the Discord link, the command bar): ops of its session, so they run as every other link does. Each does
// what the matching /client/proc/topic_* proc says.
CAPABILITIES(/datum/client_session)
	ref_many(nameof(tgui_windows), /datum/tgui_window)
	owns_many(nameof(asset_waiters), /datum/asset_waiter)
	op("priv_msg", topic("priv_msg", arg("priv_msg", schema_text(64), optional = TRUE)), then(PROC_REF(topic_priv_msg)))
	op("mentorhelp_msg", topic("mentorhelp_msg", arg("mentorhelp_msg", schema_text(64), optional = TRUE)), then(PROC_REF(topic_mentorhelp_msg)))
	op("discord_reg", topic("discord_reg", arg("discord_reg", schema_text(128), optional = TRUE)), then(PROC_REF(topic_discord_reg)))
	op("reload_statbrowser", topic("reload_statbrowser"), then(PROC_REF(topic_reload_statbrowser)))
	op("asset_cache_preload_data", topic("asset_cache_preload_data", arg("asset_cache_preload_data", schema_text(), optional = TRUE)), then(PROC_REF(topic_asset_cache_preload_data)))
	op("commandbar_typing", topic("commandbar_typing", arg("verb", schema_text(64), optional = TRUE), arg("argument_length", num(), optional = TRUE)), then(PROC_REF(topic_commandbar_typing)))
	op("open_link", topic("action=openLink", arg("link", schema_text(1024), optional = TRUE)), then(PROC_REF(topic_open_link)))

/datum/client_session/proc/topic_priv_msg(datum/act/op/A, href_priv_msg)
	client?.topic_priv_msg(A.actor, href_priv_msg)

/datum/client_session/proc/topic_mentorhelp_msg(datum/act/op/A, href_mentorhelp_msg)
	client?.topic_mentorhelp_msg(A.actor, href_mentorhelp_msg)

/datum/client_session/proc/topic_discord_reg(datum/act/op/A, href_discord_reg)
	client?.topic_discord_reg(A.actor, href_discord_reg)

/datum/client_session/proc/topic_reload_statbrowser(datum/act/op/A)
	client?.topic_reload_statbrowser(A.actor)

/datum/client_session/proc/topic_asset_cache_preload_data(datum/act/op/A, href_asset_cache_preload_data)
	client?.topic_asset_cache_preload_data(A.actor, href_asset_cache_preload_data)

/datum/client_session/proc/topic_commandbar_typing(datum/act/op/A, href_verb, href_argument_length)
	client?.topic_commandbar_typing(A.actor, href_verb, href_argument_length)

/datum/client_session/proc/topic_open_link(datum/act/op/A, href_link)
	client?.topic_open_link(A.actor, href_link)

/datum/client_session/New(client/C)
	..()
	client = C

/// Deletes every connection-scoped datum the client holds, then drops the waiters.
/datum/client_session/on_destroy(force)
	if(client)
		var/static/list/owned_vars = list("stat_panel", "tgui_panel", "loot_panel", "tooltips", "media", "inspect_panel", "ability_panel", "window_dock", "keybind_editor", "volume_panel", "fakeConversations")
		for(var/var_name in owned_vars)
			var/datum/owned = client.get_var_by_name(var_name)
			if(owned)
				ended_with(owned, src)
			client.set_var_by_name(var_name, null)
		for(var/window_id in tgui_windows)
			var/datum/tgui_window/window = tgui_windows[window_id]
			if(window)
				ended_with(window, src)
	rel_clear(src, nameof(asset_waiters))
	completed_asset_jobs = null
	client = null
	..()

/// Sends the verify page: the client's browse queue is FIFO, so its ack means every browse_rsc
/// sent before it has arrived. With a `target`, `proc_ref` (with any extra args) runs when the
/// ack arrives, or after ASSET_FLUSH_TIMEOUT if it never does. Nothing sleeps or polls.
/// Returns the job id.
/datum/client_session/proc/flush_assets(datum/target, proc_ref, ...)
	PROC_SLOT(proc_ref)
	var/job = ++last_asset_job
	client << browse({"<script>window.location.href="byond://?asset_cache_confirm_arrival=[job]"</script>"}, "window=asset_cache_browser&file=asset_cache_send_verify.htm")
	if(target && proc_ref)
		// A weak ref (doc/rewrite/proposals/reference_storage.md): a window closed before the ack must not be held by its waiter.
		rel_add(src, nameof(asset_waiters), new /datum/asset_waiter(handle_of(target), proc_ref, length(args) > 2 ? args.Copy(3) : list()), "[job]")
		after(src, ASSET_FLUSH_TIMEOUT, PROC_REF(asset_job_finished), with = list(job))
	return job

/// A job's ack arrived, or its timeout fired: runs the waiter, once.
/datum/client_session/proc/asset_job_finished(job)
	var/datum/asset_waiter/waiter = rel_take(src, nameof(asset_waiters), key = "[job]")
	if(!waiter)
		return
	var/datum/target = handle_get(waiter.target_h)
	if(QDELETED(target))
		return
	asset_waiter_run(target, waiter.proc_ref, waiter.call_args) // the continuation of an asset flush, run from the ack topic or the timeout

/// Runs an asset flush's continuation `proc_ref` on `target` with `call_args`.
/proc/asset_waiter_run(datum/target, proc_ref, list/call_args)
	PROC_SLOT(proc_ref)
	PLANNED_CALL(target, proc_ref)(arglist(call_args))

/// A flush_assets() waiter: the target's handle (a weak reference), its proc (`proc_ref`, a proc-ref slot field) and the arguments.
/datum/asset_waiter
	var/target_h
	var/proc_ref
	var/list/call_args

/datum/asset_waiter/New(target_h, proc_ref, list/call_args)
	PROC_SLOT(proc_ref)
	src.target_h = target_h
	src.proc_ref = proc_ref
	src.call_args = call_args

/// The ack of job `job` arrived: its waiter runs, and so do the waiters of every earlier job still pending. Every verify page goes to the same
/// browser window, so a page sent before the previous one has loaded replaces it and the earlier job's ack is never sent, though the browse queue is FIFO
/// and the later ack proves every resource sent before it has arrived. Without this, a burst of glow shape deliveries (one job each) answered only its last
/// job and the rest waited out ASSET_FLUSH_TIMEOUT, then swapped their glows to an icon the client may not have had: the glows blinked while walking.
/datum/client_session/proc/asset_jobs_finished_through(job)
	var/list/earlier = list()
	for(var/key in asset_waiters)
		if(text2num(key) < job)
			earlier += text2num(key)
	sortTim(earlier, GLOBAL_PROC_REF(cmp_numeric_asc))
	for(var/earlier_job in earlier)
		asset_job_finished(earlier_job)
	asset_job_finished(job)

/// Process asset cache client topic calls for `"asset_cache_confirm_arrival=[INT]"`.
/// Returns null for a valid arrival (handled), else the job id (or TRUE) for the caller to reject.
/datum/client_session/proc/confirm_asset_arrival(job_id)
	var/asset_cache_job = round(text2num(job_id))
	// Because we skip the limiter, this must be a valid arrival and not somebody tricking us
	// into letting them append to a list without limit.
	if(asset_cache_job > 0 && asset_cache_job <= last_asset_job && !LAZYACCESS(completed_asset_jobs, "[asset_cache_job]"))
		LAZYSET(completed_asset_jobs, "[asset_cache_job]", TRUE)
		last_completed_asset_job = max(last_completed_asset_job, asset_cache_job)
		asset_jobs_finished_through(asset_cache_job)
		return null
	return asset_cache_job || TRUE
