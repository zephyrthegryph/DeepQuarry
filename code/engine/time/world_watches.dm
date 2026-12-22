// Rust world subscriptions (doc/rewrite/archive/object_model_core.md §4.8).
//
// The Rust world (verdigris/ffi/src/sched.rs) holds the watches on Rust-owned state (gas, heat, probe cells). It holds no DM timers and no DM-owned
// keys: a DM timer is the kernel's after() (a rule's hold_for is one), and a DM-owned fact is a tracked var or a rule key (code/content/rules/world_adapter.dm).
// The kernel steps it once per tick (phase N: native_frame() -> the native system's frame); each wake it returns names a subscriber, which is a
// /datum/native_watch/world (code/engine/time/native_wakes.dm): one subscription, its own SSvg handle. The wake is queued on the watch's lane and,
// when that lane runs, the owner's declared proc is called:
//
//   call(owner, callback)(watch, reason, source, source_kind)
//
// `reason` is WORLD_REASON_* class bits OR-ed with channel bits (a change watch) or the key's mask; wakes of one watch in one tick are merged by Rust.
// `source` is the first reason's source: the cell or the key id (with `source_kind` its kind). Read the current state; never count wakes. Cancel with
// qdel(watch) (or watch.cancel()). A watch holds its owner weakly, so an owner that forgets to cancel costs one dropped wake (the watch is cancelled
// then); owners that keep watches delete them in their teardown (an owned var, `kind = RELK_OWNED`).
//
//   world_watch_changed(owner, handle, mask, proc, lane)   a channel change on a Rust entity
//
// A threshold or a band of a value is not a world watch: it is sensing (sense_gas(), sense_heat(), a sensed() declaration: code/domains/verdigris/sense.dm).
//
// Periodic work is not a world watch: it is a periodic lane (every()) or the kernel clock.

/// Lane -> Rust wake lane (0 urgent, drained in full; 1 normal; 2 background).
/proc/world_rust_lane(lane as num) as num
	switch(lane)
		if(LANE_URGENT)
			return 0
		if(LANE_PRESENTATION, LANE_BACKGROUND)
			return 2
	return 1

/// The wheel tick for world.time `time`: the first tick at or after it.
/proc/world_tick_of(time as num) as num
	return CEILING(time / world.tick_lag, 1)

/proc/world_watch_new(datum/owner, callback /*: /proc|text */, lane as num) as /datum/native_watch/world
	PROC_SLOT(callback)
	if(!owner || !callback)
		CRASH("a world watch needs an owner and a proc")
	return new /datum/native_watch/world(owner, callback, isnull(lane) ? LANE_SIMULATION : lane)

/// `callback` runs when any channel in `mask` of the Rust entity `handle` (WORLD_HANDLE) changes.
/proc/world_watch_changed(datum/owner, list/handle /*: list(null|num) */, mask as num, callback /*: /proc|text */, lane as num) as /datum/native_watch/world
	PROC_SLOT(callback)
	var/datum/native_watch/world/W = world_watch_new(owner, callback, lane)
	world_watch_attach(W, handle, mask)
	return W

/// Registers the change watch `W` (world_watch_new()) with Rust on `handle` for `mask`. A watch on a handle that does not exist yet is made first and attached
/// when it does (a turf's air before the turfs register: SSair).
/proc/world_watch_attach(datum/native_watch/world/W, list/handle /*: list(null|num) */, mask as num) as null
	W.token = vg_world_watch_changed(handle[1], W.handle, world_rust_lane(W.lane), handle[2], mask)

// ---------------------------------------------------------------- the step, on the scheduler

/// Rust-side counters (vg_world_sched_stats) by name.
/proc/world_rust_stats() as /list /*returns: list(text = num)*/
	var/list/v = vg_world_sched_stats()
	var/static/list/names /*: list(text) */ = list("timers_pending", "crossings_fired", "models", "subscriptions", "wakes_received", "wakes_merged", "wakes_delivered", "wakes_deferred", "watch_wakes", "backlog_urgent", "backlog_normal", "backlog_background", "step_us")
	. = list()
	for(var/i in 1 to min(length(v), length(names)))
		.[names[i]] = v[i]

/// World-wake counters for the profiler and the benchmarks: the scheduler's delivery counters and Rust's own.
/proc/world_diagnostics(datum/time_scheduler/sched) as /list /*returns: list(text = json)*/
	sched = sched || GLOB.live_scheduler || time_scheduler()
	var/list/by_type /*: list(text = num) */ = list()
	for(var/type in sched.world_wakes_by_type)
		by_type["[type]"] = sched.world_wakes_by_type[type]
	var/list/queued /*: list(num) */ = list()
	for(var/lane in 1 to LANE_COUNT)
		queued += length(sched.world_q?[lane]) / 4
	return list(
		"total_wakes" = sched.world_wakes,
		"dropped" = sched.world_dropped,
		"last_wakes" = sched.world_last_wakes,
		"step_ms" = sched.world_last_ms,
		"queued" = queued,
		"wakes_by_type" = by_type,
		"rust" = world_rust_stats(),
	)
