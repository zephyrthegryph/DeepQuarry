// Per-connection delivery and the policy interface used by pooled shells.
/client/var/tmp/datum/client_session/session

/datum/client_session
	/// The connection this session belongs to. A /client isn't a datum, so this is a plain ref
	/// that Destroy() drops.
	var/tmp/client/client
	/// job id text -> TRUE, for acked asset jobs.
	var/tmp/list/completed_asset_jobs //: list(text = num)
	var/tmp/last_asset_job = 0 as num
	var/tmp/last_completed_asset_job = 0 as num
	/// job id text -> /datum/asset_waiter: who continues when the ack arrives.
	var/tmp/list/asset_waiters //: list(text = /datum/asset_waiter)
	/// Window id -> the /datum/tgui_window open on this connection (a declared keyed relation: a deleted window leaves it).
	var/tmp/alist/tgui_windows //: alist(text = /datum/tgui_window)

/// Sends the verify page: the client's browse queue is FIFO, so its ack means every browse_rsc
/// sent before it has arrived. With a `target`, `proc_ref` (with any extra args) runs when the
/// ack arrives, or after ASSET_FLUSH_TIMEOUT if it never does. Nothing sleeps or polls.
/// Returns the job id.
/datum/client_session/proc/flush_assets(datum/target, proc_ref as text, ...) as num
	PROC_SLOT(proc_ref)
	var/job = ++last_asset_job
	client << browse({"<script>window.location.href="byond://?asset_cache_confirm_arrival=[job]"</script>"}, "window=asset_cache_browser&file=asset_cache_send_verify.htm")
	if(target && proc_ref)
		// A weak ref (doc/rewrite/proposals/reference_storage.md): a window closed before the ack must not be held by its waiter.
		rel_add(src, nameof(asset_waiters), new /datum/asset_waiter(handle_of(target), proc_ref, length(args) > 2 ? args.Copy(3) : list()), "[job]")
		after(src, ASSET_FLUSH_TIMEOUT, PROC_REF(asset_job_finished), with = list(job))
	return job

/// A job's ack arrived, or its timeout fired: runs the waiter, once.
/datum/client_session/proc/asset_job_finished(job as num) as null
	var/datum/asset_waiter/waiter = rel_take(src, nameof(asset_waiters), key = "[job]")
	if(!waiter)
		return
	var/datum/target = handle_get(waiter.target_h)
	if(QDELETED(target))
		return
	asset_waiter_run(target, waiter.proc_ref, waiter.call_args) // the continuation of an asset flush, run from the ack topic or the timeout

/// A flush_assets() waiter: the target's handle (a weak reference), its proc (`proc_ref`, a proc-ref slot field) and the arguments.
/datum/asset_waiter
	var/target_h //: num|text|null
	var/proc_ref //: text|/proc|null
	var/list/call_args //: list(text = /datum|json|path)

/datum/asset_waiter/New(target_h as num|text, proc_ref /*: /proc|text */, list/call_args /*: list(text = json|path|/datum) */)
	PROC_SLOT(proc_ref)
	src.target_h = target_h
	src.proc_ref = proc_ref
	src.call_args = call_args

/// The ack of job `job` arrived: its waiter runs, and so do the waiters of every earlier job still pending. Every verify page goes to the same
/// browser window, so a page sent before the previous one has loaded replaces it and the earlier job's ack is never sent, though the browse queue is FIFO
/// and the later ack proves every resource sent before it has arrived. Without this, a burst of glow shape deliveries (one job each) answered only its last
/// job and the rest waited out ASSET_FLUSH_TIMEOUT, then swapped their glows to an icon the client may not have had: the glows blinked while walking.
/datum/client_session/proc/asset_jobs_finished_through(job as num) as null
	var/list/earlier /*: list(num) */ = list()
	for(var/key in asset_waiters)
		if(text2num(key) < job)
			earlier += text2num(key)
	sortTim(earlier, GLOBAL_PROC_REF(cmp_numeric_asc))
	for(var/earlier_job in earlier)
		asset_job_finished(earlier_job)
	asset_job_finished(job)

/// Process asset cache client topic calls for `"asset_cache_confirm_arrival=[INT]"`.
/// Returns null for a valid arrival (handled), else the job id (or TRUE) for the caller to reject.
/datum/client_session/proc/confirm_asset_arrival(job_id as text) as num
	var/asset_cache_job = round(text2num(job_id))
	// Because we skip the limiter, this must be a valid arrival and not somebody tricking us
	// into letting them append to a list without limit.
	if(asset_cache_job > 0 && asset_cache_job <= last_asset_job && !LAZYACCESS(completed_asset_jobs, "[asset_cache_job]"))
		LAZYSET(completed_asset_jobs, "[asset_cache_job]", TRUE)
		last_completed_asset_job = max(last_completed_asset_job, asset_cache_job)
		asset_jobs_finished_through(asset_cache_job)
		return null
	return asset_cache_job || TRUE

/datum/client_session/proc/window_layout() /*returns: num|text|path*/
	return TGUI_LAYOUT_GRID

/datum/client_session/proc/set_window_layout(value as text) as num
	return FALSE

/datum/client_session/proc/admin_audio_gain() as num
	return 1

/mob/proc/is_lobby_viewer() as num
	return FALSE
