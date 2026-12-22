/**
 * # The native system
 *
 * The one place Rust-owned change enters DM. Once per tick `frame()` makes the single call into the
 * simulation, `vg_frame()` (verdigris/ffi/src/frame.rs), which steps the Rust world, its pipe devices,
 * heat and timers and returns one outbox page of records:
 *
 * | record | meaning | delivered as |
 * |---|---|---|
 * | NATIVE_REC_CHANGED (entity, key) | a value changed | native_publish_change(), or the watch that asked |
 * | NATIVE_REC_NOTICE (entity, kind, args) | something happened | the generated `on_<component>_<event>()`, `native_publish_notice()` |
 * | NATIVE_REC_CROSSED (watch, band, detail) | a watch crossed a band | native_crossed() |
 * | NATIVE_REC_SENSED (key, band, previous band) | a sensed value moved to another band | SSsense.heard() |
 *
 * Nothing else drains the simulation: the old `vg_world_tick`, `vg_drain_events`, `vg_world_step`,
 * `vg_heat_take_wakes` and the gas observation drain are internal to Rust now.
 *
 * `native_read(E, key)` reads a Rust-owned value through a per-frame cache: the first read of an
 * (entity, key) crosses the FFI, later reads of it in the same frame (and until a CHANGED record for
 * the entity) do not.
 *
 * The three `native_*` delivery procs are the seam to the reaction framework (`publish_change`,
 * `PUBLISH` and `on_cross`): today they raise the scheduler's channels/events and call the watch's own
 * callback; integration points them at the new machinery.
 */
/// The most NATIVE_NOTICE_SLOW lines one frame writes.
#define NATIVE_NOTICE_SLOW_LINES 5

/datum/system/native
	name = "native"
	/// Frames run, and the outbox of the last one, for the profiler.
	var/frames = 0 as num
	var/last_records = 0 as num
	var/last_changed = 0 as num
	var/last_notices = 0 as num
	var/last_crossed = 0 as num
	var/last_frame_ms = 0 as num
	/// The part of the last frame spent in Rust (vg_frame), the rest being delivery.
	var/last_vg_ms = 0 as num
	/// The `frame.us.*` counters at the last slow-frame report, so the next report names the phases that grew (NATIVE_SLOW_FRAME_MS).
	var/list/slow_frame_prev //: list(text = num)
	var/slow_frames = 0 as num
	/// The slow-frame log's rate limit: when this minute began (REALTIMEOFDAY), the lines it has logged, and the reports it held back since the last line.
	var/slow_log_minute_start = 0 as num
	var/slow_log_lines = 0 as num
	var/slow_log_held_back = 0 as num
	/// The last delivery's time per record kind, ms (changed, notices, crossed), and its slowest single record: how long it took and what it was.
	var/delivery_changed_ms = 0 as num
	var/delivery_notices_ms = 0 as num
	var/delivery_crossed_ms = 0 as num
	var/last_slowest_ms = 0 as num
	var/last_slowest = "" as text
	/// What native_step spent after the frame was timed, ms: the APC charge drain, the slow-notice and deferral log lines, the slow-frame report (a log
	/// write can block the whole tick on a busy disk, and it sat in native_step's "not itemised" share until it was named here).
	var/last_post_apc_ms = 0 as num
	var/last_post_notice_log_ms = 0 as num
	var/last_post_deferral_log_ms = 0 as num
	var/last_post_report_ms = 0 as num
	/// The Rust phases (ms, frame.slow_us.*) the last slow-frame report named, and the frame of that report: the slow-tick trace shows them beside vg_frame.
	var/list/last_rust_phases //: list(text = num)
	var/last_rust_phases_frame = -1 as num
	/// NOTICE records delivered since boot, "[header]" -> count: which notices flood the delivery (a notice per APC per tick showed here as 65538).
	var/list/notice_counts //: list(text = num)
	/// NATIVE_NOTICE_SLOW lines waiting for the end of the frame: written inside the record they describe, the write was charged to that record.
	var/list/slow_notice_lines //: list(text)
	/// world.tick_lag as last sent to Rust.
	var/tick_lag_sent = 0 as num
	/// The wheel tick of the last frame (elapsed ticks are measured from it).
	var/last_tick = 0 as num
	/// "[entity]" -> ("[key]:[index]" -> value) read once this frame; cleared every frame and per entity by CHANGED.
	var/list/read_cache //: list(text = list(text = num|null))
	/// Reads answered from the cache and reads that crossed the FFI, since boot.
	var/cache_hits = 0 as num
	var/cache_misses = 0 as num
	/// Pipe devices stepped in the last frame.
	var/pipe_devices_last = 0 as num
	/// How long a paced frame delivers records (ms) before leaving the rest for the next frame; a test sets it to 0.
	var/delivery_budget_ms = NATIVE_DELIVERY_BUDGET_MS as num
	/// The records of earlier frames that deliver() ran out of budget for, in emission order (the next frame delivers them before its own).
	var/list/deferred_box //: list(num)
	/// The deferral streak being traced (NATIVE_DELIVERY_DEFERRED): frames that left records, records delivered late, the most waiting at once.
	var/deferred_frames = 0 as num
	var/deferred_late = 0 as num
	var/deferred_peak = 0 as num
	/// Closed deferral streaks not yet logged: streaks, frames, records delivered late and the most entries waiting at once. One line per
	/// NATIVE_DELIVERY_SUMMARY_INTERVAL covers them (a streak per line wrote 185 lines a round, and a slow log write stalled the frame it was in).
	var/summary_streaks = 0 as num
	var/summary_frames = 0 as num
	var/summary_late = 0 as num
	var/summary_peak = 0 as num
	/// REALTIMEOFDAY of the last NATIVE_DELIVERY_DEFERRED line.
	var/summary_logged_at = 0 as num

/datum/system/native/initialize()
	. = ..()
	send_tick_lag()

/// Tells Rust how long a wheel tick is (boot, and whenever world.tick_lag changes).
/datum/system/native/proc/send_tick_lag() as null
	tick_lag_sent = world.tick_lag
	vg_frame_set_tick_lag(world.tick_lag)

/// The singleton, cached.
/proc/native_system() as /datum/system/native
	var/static/datum/system/native/native
	if(!native)
		native = system(/datum/system/native)
	return native

/// The kernel's frame (phase N). Rust's scheduler clock is the wheel tick itself (timers and keys carry absolute ticks,
/// world_tick_of()), so the frame is told how many ticks passed since the last one: the whole tick count on the first
/// frame (that is what aligns the clocks), one tick on a normal one, more after a hitch. Rust bounds how much game time
/// it paces from that. `elapsed_ds` (the kernel caps it at NATIVE_MAX_CATCHUP ticks) only scales the wake `budget`
/// (normal/background wakes per tick), so a late tick takes the skipped ticks' share. Returns TRUE when a frame ran.
/datum/system/native/proc/kernel_frame(elapsed_ds as num, budget = NATIVE_WAKE_BUDGET as num) as num
	if(tick_lag_sent != world.tick_lag)
		send_tick_lag()
	var/tick_now = world_tick_of(world.time)
	var/ticks = max(tick_now - last_tick, 0) // never more than passed: Rust's clock must not run ahead of the wheel tick
	last_tick = tick_now
	var/budget_ticks = clamp(CEILING(elapsed_ds / world.tick_lag, 1), 1, NATIVE_MAX_CATCHUP)
	return run_frame(ticks, budget * budget_ticks)

/// Runs a frame for `elapsed` wheel ticks (0: no pacing, only drain: tests that stepped Rust by hand).
/datum/system/native/proc/run_frame(elapsed as num, budget = NATIVE_WAKE_BUDGET as num) as num
	var/start = TICK_USAGE_REAL
	frames++
	read_cache = null
	var/frame_ledger = km_ledger_enter(KM_CAT_NATIVE, "native frame", "bookkeeping")
	var/step_ledger = km_ledger_enter(KM_CAT_NATIVE, "native frame", "vg_frame")
	var/list/box = vg_frame(elapsed, budget)
	km_ledger_leave(step_ledger)
	var/vg_done = TICK_USAGE_REAL
	deliver(box, budgeted = elapsed > 0)
	var/post_start = TICK_USAGE_REAL
	if(length(GLOB.apc_charge_backlog))
		var/apc_ledger = km_ledger_enter(KM_CAT_NATIVE_DELIVERY, "native delivery", "apc charge drain")
		apc_charge_drain() // the APC reports the delivery deferred (code/modules/power/apc.dm): a few a tick
		km_ledger_leave(apc_ledger)
	last_post_apc_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - post_start)
	km_ledger_leave(frame_ledger)
	last_frame_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - start)
	last_vg_ms = TICK_DELTA_TO_MS(vg_done - start)
	// The log writes come after the frame is timed, so a stalled write is named here and never charged to the delivery or the vg_frame it describes.
	var/log_ledger = km_ledger_enter(KM_CAT_NATIVE_DELIVERY, "native delivery", "log lines after the frame")
	var/log_start = TICK_USAGE_REAL
	flush_slow_notice_lines()
	last_post_notice_log_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - log_start)
	log_start = TICK_USAGE_REAL
	flush_deferral_summary()
	last_post_deferral_log_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - log_start)
	log_start = TICK_USAGE_REAL
	if(last_frame_ms >= NATIVE_SLOW_FRAME_MS)
		report_slow_frame(TICK_DELTA_TO_MS(vg_done - start))
	last_post_report_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - log_start)
	km_ledger_leave(log_ledger)
	return TRUE

/// Logs a frame that took NATIVE_SLOW_FRAME_MS or more with the Rust phases (`frame.us.<phase>`, microseconds) that grew since the
/// previous slow frame: a multi-second frame names its phase here instead of showing as an anonymous native_step overrun.
/datum/system/native/proc/report_slow_frame(vg_ms = 0 as num) as null
	slow_frames++
	if(abs(REALTIMEOFDAY - slow_log_minute_start) >= 1 MINUTES)
		slow_log_minute_start = REALTIMEOFDAY
		slow_log_lines = 0
	if(last_frame_ms < NATIVE_STALL_FRAME_MS && slow_log_lines >= NATIVE_SLOW_FRAME_LOG_PER_MINUTE)
		slow_log_held_back++
		return
	slow_log_lines++
	var/held_back = slow_log_held_back
	slow_log_held_back = 0
	// Only the frame family: a full verdigris_metrics_list() snapshot took about 90 ms, inside the slow tick it reports on.
	var/list/rust = verdigris_metrics_family("frame.")
	var/list/now_us = list()
	for(var/name in rust)
		if(findtext(name, "frame.slow_us.") == 1 && isnum(rust[name]))
			now_us[name] = rust[name]
	// What the machine did while the slow frames ran (frame.slow_n.*: counts, not milliseconds), and the priority class the server had.
	var/list/os_counts = list()
	for(var/name in rust)
		if(findtext(name, "frame.slow_n.") == 1 && isnum(rust[name]))
			now_us[name] = rust[name]
	var/list/grew /*: list(text = num) */ = list()
	for(var/name in now_us)
		var/delta = now_us[name] - (slow_frame_prev ? slow_frame_prev[name] : 0)
		if(findtext(name, "frame.slow_n.") == 1)
			if(delta > 0)
				os_counts[copytext(name, 14)] = delta
		else if(delta >= 1000)
			grew[copytext(name, 15)] = round(delta / 1000, 0.1)
	slow_frame_prev = now_us
	last_rust_phases = grew
	last_rust_phases_frame = frames
	if(isnum(rust["frame.priority_class"]))
		os_counts["priority_class"] = rust["frame.priority_class"]
	if(held_back)
		os_counts["reports_held_back_by_the_rate_limit"] = held_back
	log_world("NATIVE_SLOW_FRAME: frame [frames] took [round(last_frame_ms, 0.1)] ms, of which vg_frame [round(vg_ms, 0.1)] ms and delivery [round(last_frame_ms - vg_ms, 0.1)] ms (records [last_records], changed [last_changed], notices [last_notices]); delivery ms by kind: changed [round(delivery_changed_ms, 0.1)], notices [round(delivery_notices_ms, 0.1)], crossed [round(delivery_crossed_ms, 0.1)], slowest record [round(last_slowest_ms, 0.1)] ms ([last_slowest]); Rust phases of the slow frames since the previous report, ms (frame.slow_us.*, empty when Rust saw no frame over 20 ms; os_machine_busy against os_machine_capacity is the share of the whole machine in use, os_process_cpu the server's own CPU): [json_encode(grew)]; counts over the same frames (page_faults, io_ops) and the server's priority class (16384 below normal, 32 normal, 32768 above normal): [json_encode(os_counts)]")

/// Test hook: drains what Rust holds now without pacing it (after vg_world_run_steps()).
/datum/system/native/proc/drain() as num
	return run_frame(0, NATIVE_WAKE_BUDGET * 4)

/// Hands every record of `box` to its consumer, in emission order. A `budgeted` (paced) frame stops after NATIVE_DELIVERY_BUDGET_MS and keeps the
/// rest for the next frame, which delivers it first; a hand-stepped frame (tests, drain()) delivers all of it.
/datum/system/native/proc/deliver(list/box /*: list(num) */, budgeted = FALSE as num) as null
	var/started = TICK_USAGE_REAL
	var/had_deferred = !!deferred_box
	if(had_deferred)
		box = deferred_box + box
		deferred_box = null
	var/n = length(box)
	last_records = 0
	last_changed = 0
	last_notices = 0
	last_crossed = 0
	pipe_devices_last = 0
	delivery_changed_ms = 0
	delivery_notices_ms = 0
	delivery_crossed_ms = 0
	last_slowest_ms = 0
	last_slowest = ""
	var/i = 1
	while(i + 3 <= n)
		if(budgeted && last_records && TICK_DELTA_TO_MS(TICK_USAGE_REAL - started) >= delivery_budget_ms)
			deferred_box = box.Copy(i)
			deferred_frames++
			deferred_peak = max(deferred_peak, length(deferred_box))
			break
		var/kind = box[i]
		var/a = box[i + 1]
		var/b = box[i + 2]
		var/count = box[i + 3]
		var/p = i + 4
		i = p + count
		last_records++
		var/record_start = TICK_USAGE_REAL
		var/record_ledger = km_ledger_enter(KM_CAT_NATIVE_DELIVERY, "native delivery", kind == NATIVE_REC_CHANGED ? "changed" : (kind == NATIVE_REC_NOTICE ? "notice" : "crossed or sensed"))
		switch(kind)
			if(NATIVE_REC_CHANGED)
				last_changed++
				on_changed(a, b, box, p, count)
			if(NATIVE_REC_NOTICE)
				last_notices++
				on_notice(a, b, box, p, count)
			if(NATIVE_REC_CROSSED)
				last_crossed++
				on_crossed(a, b, box, p, count)
			if(NATIVE_REC_SENSED)
				last_crossed++
				SSsense.heard(a, b, box[p])
		km_ledger_leave(record_ledger)
		var/record_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - record_start)
		switch(kind)
			if(NATIVE_REC_CHANGED)
				delivery_changed_ms += record_ms
			if(NATIVE_REC_NOTICE)
				delivery_notices_ms += record_ms
			if(NATIVE_REC_CROSSED, NATIVE_REC_SENSED)
				delivery_crossed_ms += record_ms
		if(record_ms > last_slowest_ms)
			// Named only when it is the slowest so far: a delivery's records are many and quick, and only the slow one is worth a string.
			last_slowest_ms = record_ms
			var/datum/target = SSvg.entity_lookup(a)
			last_slowest = "[kind == NATIVE_REC_CHANGED ? "CHANGED" : (kind == NATIVE_REC_NOTICE ? "NOTICE" : "CROSSED")] a=[a] b=[b] payload=[count] target=[target ? target.type : "none"]"
	if(had_deferred)
		deferred_late += last_records
	if(!deferred_box && deferred_frames)
		summary_streaks++
		summary_frames += deferred_frames
		summary_late += deferred_late
		summary_peak = max(summary_peak, deferred_peak)
		deferred_frames = 0
		deferred_late = 0
		deferred_peak = 0

/// Writes the NATIVE_NOTICE_SLOW lines the frame's records raised (at most NATIVE_NOTICE_SLOW_LINES a frame; the rest are counted in the last line).
/datum/system/native/proc/flush_slow_notice_lines() as null
	if(!length(slow_notice_lines))
		return
	var/list/lines /*: list(text) */ = slow_notice_lines
	slow_notice_lines = null
	var/dropped = length(lines) - NATIVE_NOTICE_SLOW_LINES
	if(dropped > 0)
		lines.Cut(NATIVE_NOTICE_SLOW_LINES + 1)
	for(var/line in lines)
		log_world(line)
	if(dropped > 0)
		log_world("NATIVE_NOTICE_SLOW: [dropped] more slow notice(s) in that frame were not written")

/// Logs the closed deferral streaks as one NATIVE_DELIVERY_DEFERRED line, at most once per NATIVE_DELIVERY_SUMMARY_INTERVAL (`force`: now).
/// Called after the frame's time is taken, so the log write is never counted in, or stalls, the delivery it describes.
/datum/system/native/proc/flush_deferral_summary(force = FALSE as num) as num
	if(!summary_streaks)
		return FALSE
	if(!force && summary_logged_at && abs(REALTIMEOFDAY - summary_logged_at) < NATIVE_DELIVERY_SUMMARY_INTERVAL)
		return FALSE
	summary_logged_at = REALTIMEOFDAY
	var/streaks = summary_streaks
	var/frames_late = summary_frames
	var/late = summary_late
	var/peak = summary_peak
	summary_streaks = 0
	summary_frames = 0
	summary_late = 0
	summary_peak = 0
	log_world("NATIVE_DELIVERY_DEFERRED: [streaks] paced frame(s) ran out of delivery budget since the last line and left records for [frames_late] later frame(s): [late] records were delivered by those frames, at most [peak] list entries waited at once, and a frame delivers for [delivery_budget_ms] ms")
	return TRUE

/// CHANGED (`a`, `key`): a world watch's change wake goes to its lane, anything else is a change of the entity's datum.
/datum/system/native/proc/on_changed(a as num, key, list/box /*: list(num) */, p /*: num */, count as num) as null
	if(read_cache)
		read_cache -= num2text(a, 12)
	var/datum/target = SSvg.entity_lookup(a)
	if(istype(target, /datum/native_watch/world))
		var/datum/native_watch/world/W = target
		if(W.handle == a && !QDELETED(W))
			native_crossed(W, 0, list(box[p], key, box[p + 1], 0))
		return
	if(target && !QDELETED(target))
		native_publish_change(target, key)

/// A native notice that takes this many ms (handler, lookup, publish) is logged with its phases (NATIVE_NOTICE_SLOW).
#define NATIVE_NOTICE_SLOW_MS 25

/// NOTICE (`entity`, `header`, fields at box[p]): a pipe device's step, else a generated typed event.
/datum/system/native/proc/on_notice(entity as num, header as num, list/box /*: list(num) */, p as num, count as num) as null
	if(header == NATIVE_NOTICE_PIPE_DEVICE)
		pipe_devices_last++
		var/obj/machinery/atmospherics/device = SSvg.entity_lookup(entity)
		if(istype(device) && device.rust_owns_device(entity))
			device.rust_device_stepped(box[p], box[p + 1], box[p + 2])
		return
	if(header == NATIVE_NOTICE_PIPE_DOCK)
		SSair.rust_pipe_dock_changed()
		return
	var/header_key = "[header]"
	LAZYINITLIST(notice_counts)
	notice_counts[header_key] = (notice_counts[header_key] || 0) + 1
	var/start = TICK_USAGE
	vg_dispatch_notice(header, entity, box, p)
	var/dispatch_ms = TICK_USAGE_TO_MS(start)
	if(!entity)
		return
	var/lookup_start = TICK_USAGE
	var/datum/target = SSvg.entity_lookup(entity)
	var/lookup_ms = TICK_USAGE_TO_MS(lookup_start)
	var/wanted_ms = 0
	var/publish_ms = 0
	if(target && !QDELETED(target))
		// The record's fields are copied only for a notice somebody hears: most entities have no reaction or observer on /datum/notice/native.
		var/wanted_start = TICK_USAGE
		var/wanted = notice_wanted(target, /datum/notice/native)
		wanted_ms = TICK_USAGE_TO_MS(wanted_start)
		if(wanted)
			var/publish_start = TICK_USAGE
			native_publish_notice(target, header, box.Copy(p, p + count))
			publish_ms = TICK_USAGE_TO_MS(publish_start)
	var/total_ms = TICK_USAGE_TO_MS(start)
	if(total_ms >= NATIVE_NOTICE_SLOW_MS)
		var/log_line = "NATIVE_NOTICE_SLOW: header [header] entity [entity] ([target ? target.type : "none"]) payload [count] took [round(total_ms, 0.1)] ms: handler (vg_dispatch_notice) [round(dispatch_ms, 0.1)], entity lookup [round(lookup_ms, 0.1)], notice_wanted [round(wanted_ms, 0.1)], publish [round(publish_ms, 0.1)], unaccounted [round(total_ms - dispatch_ms - lookup_ms - wanted_ms - publish_ms, 0.1)]"
		LAZYADD(slow_notice_lines, log_line)

/// CROSSED (`watch`, `band`): the watch's own delivery.
/datum/system/native/proc/on_crossed(handle /*: num */, band as num, list/box /*: list(num) */, p /*: num */, count as num) as null
	var/datum/native_watch/W = kernel_native_native_watch_of(handle)
	if(!W)
		world_wake_dropped()
		return
	native_crossed(W, band, box.Copy(p, p + count))

/datum/system/native/metrics()
	return alist("name" = name, "members" = 0, "initialized" = initialized, "cost" = last_frame_ms, "tick_usage" = last_frame_ms, "overran" = 0, \
		"frames" = frames, "records" = last_records, "changed" = last_changed, "notices" = last_notices, "crossed" = last_crossed, \
		"cache_hits" = cache_hits, "cache_misses" = cache_misses)

// ---------------------------------------------------------------- delivery seam

/// NATIVE_KEY / channel value -> the name `native("...")` specs use for it. Register a Rust-owned value once
/// with native_key_name_add(); a key without a name publishes to no reaction (only the bridge sees it).
GLOBAL_LIST_EMPTY(native_key_names) //: list(text = text)

/// Names the Rust key `key` (a NATIVE_KEY or a channel mask) `name`, the text `native(name)` reads.
/proc/native_key_name_add(key as num, name as text) as null
	GLOB.native_key_names[num2text(key, 12)] = name

/// The `native("...")` name of `key`, or null.
/proc/native_key_name(key as num) as text
	return GLOB.native_key_names[num2text(key, 12)]

/// `E`'s value under `key` (a Rust channel mask) changed. Reactions hear it through
/// publish_change() under the key's `native("...")` name (READERS demand-gates it). The entity_raise_change() call is
/// the bridge for old readers that key on channel bits: change_listen listeners, declared appearances, caches
/// and periodic work (code/engine/entity.dm dispatch_change).
/proc/native_publish_change(datum/E, key as num) as num
	if(QDELETED(E) || !key)
		return FALSE
	GLOB.native_deliveries[NATIVE_SRC_OTHER]++
	var/name = native_key_name(key)
	if(name && rx_readers(E, name))
		publish_change(E, name)
	entity_raise_change(E, key)
	return TRUE

/// Something of `kind` (an event header) happened to `E`, with `args`. Published as a /datum/notice/native:
/// nothing is allocated unless E's reactions or an observer want that type.
/proc/native_publish_notice(datum/E, kind as num, list/args) as num
	if(QDELETED(E))
		return FALSE
	PUBLISH(E, native, kind = kind, record = args)
	return TRUE

/// A native watch crossed `band` with `detail` (the record's numbers). A watch declared by a reaction
/// (`rx_reaction`, set by native_watch_for_reaction()) delivers through rx_crossed() on its holder (bands,
/// hysteresis, urgent path); any other watch calls its owner's own callback (a world watch queues on its lane,
/// a heat watch picks the wake or set-crossing form).
/proc/native_crossed(datum/native_watch/watch, band as num, list/detail /*: list(num) */) as num
	if(QDELETED(watch) || !watch.handle)
		return FALSE
	if(watch.rx_reaction)
		var/datum/holder = handle_get(watch.owner_ref)
		if(!holder)
			ended_with(watch)
			return FALSE
		GLOB.native_deliveries[watch.delivery_source]++
		rx_crossed(holder, watch.rx_reaction, band, watch.rx_listener)
		return TRUE
	return watch.crossed(band, detail)

/// Marks `watch` as the Rust side of the on_cross reaction `R` (and the observer `L`, when dynamic) on its
/// owner: its crossings deliver through rx_crossed().
/proc/native_watch_for_reaction(datum/native_watch/watch, datum/reaction/R, datum/rx_listener/L) as /datum/native_watch
	// Flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	watch.rx_reaction = R
	// ALLOW(ownership): flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	watch.rx_listener = L
	return watch

/// A native notice: the event header (`kind`, a NATIVE_NOTICE_* or generated event code) and the record's fields (`record`).
ACTION(native, kind /*: num|text */, record /*: list(num|text|/datum|path) */, FIXED, notice = /datum/notice/native)

// ---------------------------------------------------------------- declared pushes

/// Writes `value` to the Rust config field `key` (a generated NATIVE_<STRUCT>_<FIELD>) of `E` (a bound atom or an
/// entity number); `index` selects an element of an array field. Returns the stored value (Rust clamps or
/// rejects). This is the one write door: a DM var that mirrors a field is TRACKED with a rust_push read,
/// and its push_to_rust() calls this; a Rust-only field has one hand-written setter that calls it.
/proc/native_write(E /*: num|/datum */, key as num, value as num, index = -1 as num) as num
	var/entity = isnum(E) ? E : native_entity_of(E)
	if(!entity)
		return null
	. = vg_component_set(entity, NATIVE_KEY_CODE(key), NATIVE_KEY_FIELD(key), index, value)
	native_read_invalidate(entity)

/// A freshly bound (or rebound) entity sends its settings: its push_to_rust() runs at phase S (refresh_drain_pushes()), before the next native step, coalesced with any other change of
/// what it reads. The bind itself is not a tracked write, so the hook that learns of a (re)bind (power_registered()) calls this instead of
/// calling push_to_rust() by hand.
/proc/native_resync(datum/E) as null
	if(!E || QDELING(E))
		return
	refresh_mark(E, DEP_PUSH, 0)

// ---------------------------------------------------------------- reads

/// The Rust-owned value of `key` (NATIVE_KEY) on `E` (a bound atom or an entity number), read through the
/// frame's cache. `index` selects an element of an array field.
/proc/native_read(E /*: /datum|num */, key as num, index = 0 as num) as num
	var/entity = isnum(E) ? E : native_entity_of(E)
	if(!entity)
		return null
	var/datum/system/native/N = native_system()
	// Text keys (num2text with full digits: "[entity]" rounds a large handle to six): a number would index the list.
	var/entity_key = num2text(entity, 12)
	var/list/cached /*: list(text = null|num) */ = N.read_cache?[entity_key]
	var/slot = "[num2text(key, 12)]:[num2text(index, 12)]"
	if(cached && (slot in cached))
		N.cache_hits++
		return cached[slot]
	N.cache_misses++
	var/value = vg_component_get(entity, NATIVE_KEY_CODE(key), NATIVE_KEY_FIELD(key), index)
	if(!N.read_cache)
		N.read_cache = list()
	if(!cached)
		cached = list()
		N.read_cache[entity_key] = cached
	cached[slot] = value
	return value

/// `E`'s entity handle (its vg_entity), or 0.
/proc/native_entity_of(datum/E) as num
	if(istype(E, /atom/movable))
		var/atom/movable/mover = E
		return mover.vg_entity
	return 0

/// Forgets what native_read() cached for `E` (a write through DM that Rust does not report back).
/proc/native_read_invalidate(E /*: /datum|num */) as null
	var/entity = isnum(E) ? E : native_entity_of(E)
	var/datum/system/native/N = native_system()
	if(entity && N.read_cache)
		N.read_cache?.Remove(num2text(entity, 12))

// ---- the step length (cadence holds reach Rust here; the grant holder is code/engine/cadence.dm) ----

/// The step length last handed to Rust (vg_world_set_dt), seconds.
/datum/system/native/var/current_dt = CADENCE_BASE_DT as num
/// Holds the cadence holds for the gas step, created on first use.
/datum/system/native/var/datum/step_cadence/native/step_cadence

CAPABILITIES(/datum/system/native)
	owns_one(nameof(step_cadence), /datum/step_cadence/native)

/// The cadence datum to hold cadence holds on.
/datum/system/native/proc/get_step_cadence() as /datum/step_cadence
	if(!step_cadence)
		rel_set(src, nameof(step_cadence), new /datum/step_cadence/native)
	return step_cadence

/// Runs the world at the shortest step any cadence grant names.
/datum/system/native/proc/apply_step_cadence() as null
	set_step_dt(get_step_cadence().dt_seconds())

/// Sets the step length: Rust integrates it from the next step (the native frame runs every tick either way).
/datum/system/native/proc/set_step_dt(dt as num) as null
	if(dt == current_dt)
		return
	current_dt = vg_world_set_dt(dt)
