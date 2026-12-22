// Native subscription delivery queues belong to the generic time scheduler.
/// Ticks of world budget one late step may take (skipped MC ticks carry over up to this).
#define NATIVE_WAKE_MAX_CATCHUP 8
/// World wakes a non-urgent lane delivers per pass even when its budget share is spent.
#define NATIVE_WAKE_MIN_PER_PASS 16

/datum/native_watch/world
	delivery_source = NATIVE_SRC_WORLD_WATCH
	/// lane the owner's proc runs on.
	var/lane = LANE_SIMULATION as num
	/// The Rust subscription token (a watch or rate watch).
	var/token //: num|null

/datum/native_watch/world/New(datum/owner, callback /*: /proc|text */, lane = LANE_SIMULATION as num)
	PROC_SLOT(callback)
	..(owner, callback)
	src.lane = lane

/datum/native_watch/world/unregister()
	if(handle)
		vg_world_clear(handle)
	token = null

/// A native record for this watch: queue it on the owner's lane (the world_q the scheduler drains).
/datum/native_watch/world/crossed(band as num, list/detail)
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	if(!sched)
		return FALSE
	sched.world_enqueue(src, detail[2], detail[3], detail[4])
	return TRUE

/// TRUE while the Rust subscription is live.
/datum/native_watch/world/proc/is_live() as num
	return handle && vg_world_subscriptions(handle) > 0

/datum/time_scheduler
	/// Normal plus background world wakes taken per tick (urgent wakes are never limited).
	var/world_budget = 2000 as num
	/// The wheel tick of the last world step, and of the one before it (tests check precision).
	var/world_step_tick = -1 as num
	var/world_previous_step_tick = -1 as num
	/// lane -> flat list of (watch, reason, source, source_kind) waiting for that lane.
	var/list/world_q //: list(list(num|text))
	/// lane -> world wakes delivered this pass (run_pass() zeroes it). The NATIVE_WAKE_MIN_PER_PASS
	/// floor counts against this, so run_pass()'s leftover round doesn't grant a second floor.
	var/list/world_pass_delivered //: list(num)
	/// Counters: wakes delivered, dropped (watch or owner gone), last step's wakes and ms.
	var/world_wakes = 0 as num
	var/world_dropped = 0 as num
	var/world_last_wakes = 0 as num
	var/world_last_ms = 0 as num
	/// Wakes by owner type, bounded at SCHED_MAX_STAT_TYPES types (the rest under "other").
	var/list/world_wakes_by_type = list() /* ALLOW(instance_list): d: one live scheduler (plus test ones); counted on every world wake */ //: list(path = num)

/// Opens the world side of the native frame for wheel tick `tick`: the lane queues, the step ticks tests read
/// and the wake count. FALSE when this tick already had its frame (exactly one frame per tick) or the scheduler
/// runs on injected time.
/datum/time_scheduler/proc/world_frame_begin(tick as num) as num
	if(!isnull(manual_time) || tick <= world_step_tick)
		return FALSE
	world_previous_step_tick = world_step_tick
	world_step_tick = tick
	if(!world_q)
		world_q = new /list(LANE_COUNT)
		for(var/lane in 1 to LANE_COUNT)
			world_q[lane] = list()
	world_last_wakes = 0
	return TRUE

/// Queues a world watch's wake on its lane (the native system's CHANGED/CROSSED delivery).
/datum/time_scheduler/proc/world_enqueue(datum/native_watch/world/W, reason as text, source, source_kind as text) as null
	if(!world_q)
		world_q = new /list(LANE_COUNT)
		for(var/lane in 1 to LANE_COUNT)
			world_q[lane] = list()
	world_last_wakes++
	var/list/Q = world_q[W.lane]
	Q.Add(W, reason, source, source_kind)

/// A record named a watch that is gone: counted like any dropped wake.
/proc/world_wake_dropped() as null
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	if(sched)
		sched.world_dropped++

/// Runs `lane`'s queued world wakes. FALSE when the budget ran out (resumed next run).
/datum/time_scheduler/proc/run_world_wakes(lane as num) as num
	var/list/Q /*: list(num|text) */ = world_q?[lane]
	if(!length(Q))
		return TRUE
	var/i = 1
	if(!world_pass_delivered)
		world_pass_delivered = new /list(LANE_COUNT)
	var/delivered = world_pass_delivered[lane] || 0
	if(REGION_SCOPE_BATCH_ON)
		return run_world_wakes_batched(lane, Q, delivered)
	while(i <= length(Q))
		var/datum/native_watch/world/W = Q[i]
		var/list/arguments /*: list(num|text) */ = list(Q[i + 1], Q[i + 2], Q[i + 3])
		i += 4
		if(QDELETED(W) || !W.handle)
			world_dropped++
			continue
		var/datum/owner = handle_get(W.owner_ref)
		if(!owner)
			world_dropped++
			W.cancel()
			continue
		world_wakes++
		world_count(owner.type)
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
		if(world_traced && world_traced[owner])
			world_traced[owner]++
#endif
		try
			W.fire(arguments)
		catch(var/exception/e)
			report_caught(e, "world wake [owner.type] [W.callback]: [e] ([e.file]:[e.line])")
		// Urgent wakes drain in full, like Rust's urgent lane. The rest yield to the budget, but
		// only after NATIVE_WAKE_MIN_PER_PASS wakes: a lane whose share is already spent when it
		// starts (a pass behind on other work) still moves, so its wakes can't starve. The floor
		// is per lane per pass, not per call: run_pass() calls each lane twice (its share, then
		// the leftover round).
		delivered++
		if(lane != LANE_URGENT && delivered >= NATIVE_WAKE_MIN_PER_PASS && out_of_budget() && i <= length(Q))
			Q.Cut(1, i)
			world_pass_delivered[lane] = delivered
			return FALSE
	Q.Cut()
	world_pass_delivered[lane] = delivered
	return TRUE

/// run_world_wakes() as the batch form of its dispatch point (REGION_SCOPE_BATCH_ON, RustyDream): the queue as it stands is one
/// REGION_SCOPE_BATCH of world_wake_fire() calls, in queue order (wakes queued meanwhile are the next batch). Each call does what the
/// loop does for one wake except the scheduler's counters, kept here after the batch from its reply, in the same order. The same
/// wakes run in the same order as in the loop; the budget is checked between batches, not inside one.
/datum/time_scheduler/proc/run_world_wakes_batched(lane as num, list/Q /*: list(num|text) */, delivered as num) as num
	var/i = 1
	while(i <= length(Q))
		var/list/rows = list()
		var/end = length(Q)
		while(i <= end)
			var/datum/native_watch/world/W = Q[i]
			// The row's first value roots the call at the watch's owner (a read: world_wake_fire() checks the watch and resolves
			// its owner itself, as the loop does).
			var/datum/owner = istype(W) && W.handle ? handle_get(W.owner_ref) : null
			rows += list(owner, W, src, Q[i + 1], Q[i + 2], Q[i + 3])
			i += 4
		var/list/fired = list()
		REGION_SCOPE_BATCH(GLOBAL_PROC_REF(world_wake_fire), 6, rows, fired)
		for(var/k in 1 to length(rows) / 6)
			var/datum/owner = LAZYACCESS(fired, k)
			if(!owner)
				world_dropped++
				continue
			var/datum/native_watch/world/W = rows[(k - 1) * 6 + 2]
			world_wakes++
			world_count(owner.type)
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
			if(world_traced && world_traced[owner])
				world_traced[owner]++
#endif
			native_fired(W.delivery_source)
			delivered++
		if(lane != LANE_URGENT && delivered >= NATIVE_WAKE_MIN_PER_PASS && out_of_budget() && i <= length(Q))
			Q.Cut(1, i)
			world_pass_delivered[lane] = delivered
			return FALSE
	Q.Cut()
	world_pass_delivered[lane] = delivered
	return TRUE

/// One wake of a run_world_wakes_batched() batch: what run_world_wakes() does for one queued wake (and /datum/native_watch/fire()
/// once the owner is resolved) except the scheduler's and the delivery counters, which the drain keeps from the reply: the owner the
/// wake ran on, or null when it was dropped. `owner_hint` only roots the call (row values are positional).
/proc/world_wake_fire(datum/owner_hint, datum/native_watch/world/W, datum/time_scheduler/sched, reason as text, source, source_kind as text) as /datum
	if(QDELETED(W) || !W.handle)
		return null
	var/datum/owner = handle_get(W.owner_ref)
	if(!owner)
		W.cancel()
		return null
	try
		W.call_owner(owner, list(reason, source, source_kind))
	catch(var/exception/e)
		sched.report_caught(e, "world wake [owner.type] [W.callback]: [e] ([e.file]:[e.line])")
	return owner

/datum/time_scheduler/proc/world_count(type /*: path */) as null
	var/key = type
	if(!world_wakes_by_type[key] && length(world_wakes_by_type) >= SCHED_MAX_STAT_TYPES)
		key = "other"
	world_wakes_by_type[key]++
