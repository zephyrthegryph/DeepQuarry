// Timers: the owner's timer store and the deadline that fires it (doc/rewrite/framework_gaps.md C1; doc/rewrite/final_api.html section 3).
//
// timer_schedule(E, delay, proc, args...) is a one-shot call on the deadline wheel (after(), after_if_alive() and the keyed forms are in after.dm):
//   - owned by E: cancelled when E is deleted (entity_teardown_rest drops rec.timers);
//   - on E's clock: E's timer clock (timer_clock(), bio for living mobs, machine for machinery) scales it, and suspension or stasis
//     pauses it;
//   - weak: every datum argument is captured as a handle (handles.dm) and resolved when the timer fires. A gone argument arrives as null and
//     the call still runs (cleanup such as vend_ready = TRUE always happens; counted in sched.timers_nulled and logged). after_if_alive()
//     opts a pure effect out: its call is dropped instead (counted in sched.timers_dropped).
// No datum per timer: a timer is six slots in the owner's record (SCHED_TIMER_STRIDE, code/defines/engine/declare/time.dm) and the owner has one
// deadline on the wheel (the soonest of its timers), as tasks do. The list is sorted by id (binary search finds a timer); a per-owner
// min-heap of (due, id) pairs, rec.timer_heap, finds the next due timer in O(log n) with lazy deletion (cancelled timers leave stale heap
// entries that are skipped when they surface and compacted when they outnumber the live ones).
//
// Keyed timers (after(key =)) keep their key in the owner's record too: rec.timer_keys, a lazy list (null until a keyed timer is pending) of
// key -> list(timer id, token, clock). No /datum/rx_state and no ledger row per keyed timer.
//
// The behaviour-keyed deadline underneath is deadline_deadline() (code/engine/time/deadlines.dm).

/datum/scheduler_record/var/list/timers //: list(list(json|path|/datum))
/// The pending keyed timers (after(key =)) of this owner: key text -> list(timer id, token, clock). Null until one is pending (timer_key_set()).
/datum/scheduler_record/var/list/timer_keys //: list(num|text)
/// The soonest due time in rec.timers (timer-clock ds), or null with no timers. Kept in step by
/// every add/remove so arming the wheel never rescans the list.
/datum/scheduler_record/var/timer_soonest //: num|null
/// Timer ids, per record.
/datum/scheduler_record/var/timer_seq = 0 as num
/// A binary min-heap of (due, id) pairs over rec.timers (SCHED_TIMER_HEAP_STRIDE numbers per entry): the next due timer is its root. Entries are
/// deleted lazily: one whose id is no longer in rec.timers is stale and dropped when it reaches the root. Null with no timers.
/datum/scheduler_record/var/list/timer_heap //: list(num)
/// The record's timer clock: list(local ds, settled at (sched ds), rate). Null until a timer.
/datum/scheduler_record/var/list/tclock //: list(num)

/// The clock domain (CLOCK_*) E's timers and task steps follow, or null for real time.
/datum/proc/timer_clock() as text
	return null


// ---------------------------------------------------------------- global owner

/// The owner of timers that belong to no entity (round events, client real time). One per
/// scheduler, so tests get their own. Never deleted.
/datum/timer_owner

/datum/time_scheduler/var/datum/timer_owner/global_owner
/datum/time_scheduler/var/timers_dropped = 0 as num
/// Timers that ran with at least one deleted argument passed as null (the default, timer_schedule()/after()).
/datum/time_scheduler/var/timers_nulled = 0 as num
/// Deleted arguments resolve_captured_value() replaced with null during the current resolution.
GLOBAL_VAR_INIT(handle_resolve_nulled, 0) //: num|null

/proc/timer_global_owner() as /datum/timer_owner
	var/datum/time_scheduler/sched = time_scheduler()
	if(!sched.global_owner)
		sched.global_owner = sched.make_timer_owner()
		scheduler_record_of(sched.global_owner)
	return sched.global_owner
// ---------------------------------------------------------------- timers

/// Runs `proc` after `delay` deciseconds of E's timer clock. A
/// global proc (/proc/x) gets `call_args`; a type proc is called on E. Returns the timer id
/// (for timer_cancel()), or 0 if E or an argument is already gone. E null: the global owner.
/proc/timer_schedule(datum/E, delay as num, proc_ref /*: /proc|text */, ...) as num
	PROC_SLOT(proc_ref)
	return rx_after(E, delay, proc_ref, null, CLOCK_OWN, length(args) > 3 ? args.Copy(4) : null, FALSE)

/// timer_schedule()'s body. nulls_for_gone (after()'s keeps_dead = TRUE): a captured datum argument
/// deleted before the timer fires, or already deleted when it is scheduled, is passed as null and the
/// call runs. FALSE (the default): the call is dropped, and an already-deleted argument is
/// refused up front (returns 0).
/proc/timer_schedule_list(datum/E, delay as num, proc_ref /*: /proc|text */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */, nulls_for_gone = FALSE as num, owner_first = FALSE as num) as num
	PROC_SLOT(proc_ref)
	if(isnull(E))
		E = timer_global_owner()
	else if(!isdatum(E))
		stack_trace("a timer ([proc_ref]) needs a datum owner or null, got [E]")
		return 0
	if(!own_guard(E, null, "a timer ([proc_ref])")) // the one teardown guard (guard.dm)
		return 0
	var/datum/scheduler_record/rec = scheduler_record_of(E)
	if(!rec || rec.torn_down)
		return 0
	var/list/captured = null
	var/list/positions = null
	if(call_args)
		var/list/capture = capture_args(call_args, nulls_for_gone)
		if(!capture)
			return 0
		captured = capture[1]
		positions = capture[2]
	return timer_row_add(rec, delay, proc_ref, captured, positions, (deferred_proc_is_global(proc_ref) ? SCHED_TIMER_GLOBAL : 0) | (nulls_for_gone ? SCHED_TIMER_NULLS_FOR_GONE : 0) | (owner_first ? SCHED_TIMER_OWNER_FIRST : 0))

/// Adds a timer row to `rec`: due `delay` deciseconds of its timer clock from now, calling `proc_ref` with the already captured arguments. Returns the timer id.
/proc/timer_row_add(datum/scheduler_record/rec, delay as num, proc_ref /*: /proc|text */, list/captured, list/positions, flags as num) as num
	PROC_SLOT(proc_ref)
	var/local = timer_local(rec)
	var/id = ++rec.timer_seq
	var/due = local + max(delay, 0)
	LAZYADD(rec.timers, list(id, due, proc_ref, captured, positions, flags))
	timer_heap_push(rec, due, id)
	if(isnull(rec.timer_soonest) || due < rec.timer_soonest)
		rec.timer_soonest = due
		timers_arm(rec)
	return id

// ---------------------------------------------------------------- keyed timers: the key table

/// The pending keyed timer of `key` on `holder`: list(timer id, token, clock), or null.
/proc/timer_key_get(datum/holder, key /*: text|num */) as num|text
	return holder.sched_rec?.timer_keys?[istext(key) ? key : "[key]"]

/// Records `key` on `holder` as pending in timer `id` (token tells a replaced timer from the current one). The holder's record is made if it has none.
/proc/timer_key_set(datum/holder, key /*: text|num */, id as num, token as num, clock as num) as num
	var/datum/scheduler_record/rec = scheduler_record_of(holder)
	if(!rec)
		return FALSE
	var/list/keys = rec.timer_keys
	if(!keys)
		rec.timer_keys = keys = list()
	keys[istext(key) ? key : "[key]"] = list(id, token, clock)
	return TRUE

/// Forgets `key` on `holder`; the table goes when it is empty.
/proc/timer_key_clear(datum/holder, key /*: text|num */) as null
	var/datum/scheduler_record/rec = holder.sched_rec
	var/list/keys /*: list(num|text) */ = rec?.timer_keys
	if(!keys)
		return
	keys -= (istext(key) ? key : "[key]")
	if(!length(keys))
		rec.timer_keys = null

// ---------------------------------------------------------------- timer slots (legacy)
//
// LEGACY wrappers over the keyed after() (code/library/capabilities/timed.dm): a slot is an after() key on the
// owner, a TIMER relation, so fire, cancel and owner teardown leave it empty by construction and scheduling into
// an occupied slot replaces the pending timer. Nothing declares a slot (OWN_TIMER is gone).
//	after_slot(E, "name", d, proc, args...)   ->  after(E, d, proc, key = "name", with = list(args...))
//	timer_slot_pending(E, "name")           ->  after_pending(E, "name")
//	timer_cancel_slot(E, "name")            ->  cancel_after(E, "name")
//	timer_slot_left(E, "name")              ->  after_left(E, "name")

/// Schedules `proc_ref` after `delay` into E's slot `slot` (an after() key), replacing any timer pending there.
/// Returns TRUE if scheduled. E null: the global owner.
/proc/after_slot(datum/E, slot as text, delay as num, proc_ref as text, ...) as num
	PROC_SLOT(proc_ref)
	return !!rx_after(E, delay, proc_ref, slot, CLOCK_OWN, length(args) > 4 ? args.Copy(5) : null, FALSE)

/// TRUE while a timer is pending in E's slot `slot`.
/proc/timer_slot_pending(datum/E, slot as text) as num
	return after_pending(E, slot)

/// TRUE when `proc_ref` is a global proc (/proc/x), FALSE for a type proc. Decided once, when a
/// deferred call is recorded, so firing never stringifies the proc.
/proc/deferred_proc_is_global(proc_ref /*: /proc|text */) as num
	// Memoized per proc ref: stringifying a proc path costs microseconds, and reaction delivery (rx_call) asks on
	// every call. The set of proc refs is the code's, so the table is bounded.
	var/static/list/answers /*: list(/proc|text = num) */ = list()
	if(isnull(proc_ref))
		return FALSE
	. = answers[proc_ref]
	if(isnull(.))
		var/is_global = (copytext("[proc_ref]", 1, 7) == "/proc/")
		answers[proc_ref] = is_global
		. = is_global

/// The position in rec.timers of timer `id`, or 0. Binary search: the list is sorted by id.
/proc/timer_index(datum/scheduler_record/rec, id as num) as num
	var/list/T = rec?.timers
	if(!T || !isnum(id))
		return 0
	var/lo = 1
	var/hi = length(T) / SCHED_TIMER_STRIDE
	while(lo <= hi)
		var/mid = round((lo + hi) / 2)
		var/at = (mid - 1) * SCHED_TIMER_STRIDE + 1
		var/mid_id = T[at]
		if(mid_id == id)
			return at
		if(mid_id < id)
			lo = mid + 1
		else
			hi = mid - 1
	return 0

/// Removes the timer at position `at`, keeping timer_soonest right (a rescan only when the
/// soonest one leaves). Does not arm the wheel: the caller does, once.
/proc/timer_remove_at(datum/scheduler_record/rec, at as num) as num
	var/list/T = rec.timers
	var/due = T[at + 1]
	T.Cut(at, at + SCHED_TIMER_STRIDE)
	if(!length(T))
		timers_clear(rec)
		return TRUE
	if(due <= rec.timer_soonest)
		timers_recompute_soonest(rec)
		return TRUE
	return FALSE

/// The soonest due time of rec.timers, read from the heap root (stale entries above it are dropped). O(log n) amortized, never a scan.
/proc/timers_recompute_soonest(datum/scheduler_record/rec) as null
	timer_heap_clean_top(rec)
	var/list/H = rec.timer_heap
	rec.timer_soonest = length(H) ? H[1] : null

/// Drops every timer of the record (its owner's teardown, or its last timer leaving).
/proc/timers_clear(datum/scheduler_record/rec) as null
	rec.timers = null
	rec.timer_heap = null
	rec.timer_soonest = null

// ---- the due-order heap (rec.timer_heap) ----

/// Adds timer `id` due at `due` to the heap. A heap that has grown past the live timers (cancellations leave stale entries) is rebuilt first.
/proc/timer_heap_push(datum/scheduler_record/rec, due as num, id as num) as null
	var/list/H = rec.timer_heap
	if(!H)
		rec.timer_heap = H = list()
	else if(length(H) / SCHED_TIMER_HEAP_STRIDE > 2 * (length(rec.timers) / SCHED_TIMER_STRIDE) + SCHED_TIMER_HEAP_SLACK)
		timer_heap_rebuild(rec)
		H = rec.timer_heap
	H += due
	H += id
	var/child = length(H) / SCHED_TIMER_HEAP_STRIDE
	while(child > 1)
		var/parent = round(child / 2)
		var/c = (child - 1) * SCHED_TIMER_HEAP_STRIDE + 1
		var/p = (parent - 1) * SCHED_TIMER_HEAP_STRIDE + 1
		if(H[c] > H[p] || (H[c] == H[p] && H[c + 1] > H[p + 1]))
			break
		var/due_c = H[c]
		var/id_c = H[c + 1]
		H[c] = H[p]
		H[c + 1] = H[p + 1]
		H[p] = due_c
		H[p + 1] = id_c
		child = parent

/// Removes the root of the heap (the earliest (due, id) pair).
/proc/timer_heap_pop(datum/scheduler_record/rec) as null
	var/list/H = rec.timer_heap
	var/count = length(H) / SCHED_TIMER_HEAP_STRIDE
	if(count <= 1)
		rec.timer_heap = null
		return
	var/last = (count - 1) * SCHED_TIMER_HEAP_STRIDE + 1
	H[1] = H[last]
	H[2] = H[last + 1]
	H.Cut(last, last + SCHED_TIMER_HEAP_STRIDE)
	count--
	var/parent = 1
	while(TRUE)
		var/left = parent * 2
		if(left > count)
			break
		var/best = left
		var/b = (best - 1) * SCHED_TIMER_HEAP_STRIDE + 1
		var/right = left + 1
		if(right <= count)
			var/r = (right - 1) * SCHED_TIMER_HEAP_STRIDE + 1
			if(H[r] < H[b] || (H[r] == H[b] && H[r + 1] < H[b + 1]))
				best = right
				b = r
		var/p = (parent - 1) * SCHED_TIMER_HEAP_STRIDE + 1
		if(H[p] < H[b] || (H[p] == H[b] && H[p + 1] < H[b + 1]))
			break
		var/due_p = H[p]
		var/id_p = H[p + 1]
		H[p] = H[b]
		H[p + 1] = H[b + 1]
		H[b] = due_p
		H[b + 1] = id_p
		parent = best

/// Drops stale entries (timers cancelled or fired since they were pushed) from the root until it names a live timer.
/proc/timer_heap_clean_top(datum/scheduler_record/rec) as null
	var/list/H = rec.timer_heap
	while(length(H))
		if(rec.timers && timer_index(rec, H[2]))
			return
		timer_heap_pop(rec)
		H = rec.timer_heap

/// Rebuilds the heap from the live timers (a heap that outgrew them through cancellations, or one lost to a bad write).
/proc/timer_heap_rebuild(datum/scheduler_record/rec) as null
	rec.timer_heap = null
	var/list/T = rec.timers
	for(var/i in 1 to length(T) step SCHED_TIMER_STRIDE)
		var/list/H = rec.timer_heap
		if(!H)
			rec.timer_heap = H = list()
		H += T[i + 1]
		H += T[i]
		var/child = length(H) / SCHED_TIMER_HEAP_STRIDE
		while(child > 1)
			var/parent = round(child / 2)
			var/c = (child - 1) * SCHED_TIMER_HEAP_STRIDE + 1
			var/p = (parent - 1) * SCHED_TIMER_HEAP_STRIDE + 1
			if(H[c] > H[p] || (H[c] == H[p] && H[c + 1] > H[p + 1]))
				break
			var/due_c = H[c]
			var/id_c = H[c + 1]
			H[c] = H[p]
			H[c + 1] = H[p + 1]
			H[p] = due_c
			H[p + 1] = id_c
			child = parent

/// Cancels timer `id` on E. Always safe: nothing is suspended inside a timer.
/proc/timer_cancel(datum/E, id as num) as num
	var/datum/owner = E || timer_global_owner()
	var/datum/scheduler_record/rec = owner.sched_rec
	var/at = timer_index(rec, id)
	if(!at)
		return FALSE
	if(timer_remove_at(rec, at))
		timers_arm(rec)
	return TRUE

/// How many timer_schedule() timers E has pending.
/datum/time_scheduler/proc/timer_count(datum/E) as num
	return length(E?.sched_rec?.timers) / SCHED_TIMER_STRIDE

/proc/timer_pending(datum/E, id as num) as num
	var/datum/owner = E || timer_global_owner()
	return timer_index(owner.sched_rec, id) != 0

/// Deciseconds of E's timer clock left on timer `id`, or null.
/proc/timer_left(datum/E, id as num) as num
	var/datum/owner = E || timer_global_owner()
	var/datum/scheduler_record/rec = owner.sched_rec
	var/at = timer_index(rec, id)
	if(!at)
		return null
	return max(rec.timers[at + 1] - timer_local(rec), 0)

/// The rate of E's timer clock: 0 while suspended, else its clock domain's rate.
/proc/timer_rate(datum/scheduler_record/rec) as num
	if(entity_suspended(rec))
		return 0
	var/clock_id = rec.owner()?.timer_clock()
	if(!clock_id)
		return 1
	var/datum/clock_definition/C = definition_registry().clock_by_id[clock_id]
	return C ? clock_rate(rec, C.idx) : 1

/proc/timer_local(datum/scheduler_record/rec) as num
	var/list/K /*: list(null|num) */ = rec.tclock
	if(!K)
		rec.tclock = K = list(OWN_CLOCK_START, rec.sched.now(), timer_rate(rec))
	return K[1] + (rec.sched.now() - K[2]) * K[3]

/// A clock effect or suspension changed on `rec`: fold elapsed time in at the old rate,
/// take the new one, and move the wheel deadline.
/proc/timers_rate_changed(datum/scheduler_record/rec) as null
	var/list/K /*: list(null|num) */ = rec.tclock
	if(!K)
		return
	var/new_rate = timer_rate(rec)
	if(new_rate == K[3])
		return
	K[1] = timer_local(rec)
	K[2] = rec.sched.now()
	K[3] = new_rate
	timers_arm(rec)

/// Rescans rec.timers for the soonest due time and arms the wheel for it.
/proc/timers_reschedule(datum/scheduler_record/rec) as null
	timers_recompute_soonest(rec)
	timers_arm(rec)

/// Arms (or cancels) the owner's wheel deadline for the cached timer_soonest. O(1) in timers.
/proc/timers_arm(datum/scheduler_record/rec) as null
	if(rec.torn_down)
		return
	var/datum/owner = rec.owner() // resolved once: a turf's text handle is parsed or looked up, not a slot read
	if(!owner)
		return
	var/datum/scheduled_behaviour/B = definition_registry().timer_behaviour
	var/soonest = rec.timer_soonest
	if(!rec.timers || isnull(soonest))
		deadline_cancel_after(owner, B)
		return
	var/rate = rec.tclock[3]
	if(rate <= 0)
		deadline_cancel_after(owner, B)
		return
	if(istext(rec.owner_h))
		timer_turf_first_arm_note(owner, rec)
	deadline_deadline(owner, CEILING(max(soonest - timer_local(rec), 0) / rate, 1), B)

/// Turf timers armed on the wheel since boot (each arming of a turf owner's soonest timer), for the boot census and the metrics.
GLOBAL_VAR_INIT(timers_turf_armed, 0) //: num

/// A timer owned by a turf is armed: counted, and the first arming per turf type is logged (turf timers did not run from 2026-11-05 until the
/// scheduler read text handles, so what a type starts doing is worth one line).
/proc/timer_turf_first_arm_note(datum/owner, datum/scheduler_record/rec) as null
	GLOB.timers_turf_armed++
	var/static/alist/told = alist()
	if(told[owner.type])
		return
	told[owner.type] = TRUE
	// The owner handle is the turf's key text: "<scramble>t<x>:<y>:<z>", then "#<generation>" on a released level or a backing slot.
	log_world("scheduler: first timer armed on a turf of [owner.type] ([length(rec.timers) / SCHED_TIMER_STRIDE] pending on [owner], handle [rec.owner_h]; first handler [rec.timers[3]]); [GLOB.timers_turf_armed] turf timer arming(s) since boot")

/// Calls a stored proc: a global proc with the arguments, or a type proc on `E`. proc_ref is a timer row's, written only by the proc-ref
/// slots of timer_schedule_list() / timer_row_add() (an IO job's callback runs through io_callback_fire(), io/jobs.dm, behind the guard).
/// `is_global`: deferred_proc_is_global(proc_ref), when the caller recorded it; null decides here.
/proc/deferred_invoke(datum/E, proc_ref /*: /proc */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */, is_global = null as num) /*returns: dispatch(E,proc_ref)*/
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	if(E && GLOB.pipeline_traced[E.handle_slot])
		GLOB.pipeline_traced[E.handle_slot]++
#endif
	if(isnull(is_global))
		is_global = deferred_proc_is_global(proc_ref)
	if(!call_args)
		call_args = list()
	if(is_global)
		return PLANNED_CALL_GLOBAL(proc_ref)(arglist(call_args))
	return PLANNED_CALL(E, proc_ref)(arglist(call_args))

// ---------------------------------------------------------------- sleep guard

/datum/time_scheduler/var/callees_slept = 0 as num
/// Test hook: while set, a sleeping callee is counted and logged but does not fail the test.
GLOBAL_VAR_INIT(timer_expect_sleep, FALSE) //: num|null

/// Runs a scheduler callback without letting it stall the scheduler. The call goes through
/// a waitfor = FALSE trampoline: if the callee sleeps, control comes back here at once, the
/// rest of the callee finishes on its own later, and the sleep is reported. Returns the
/// callee's return value, or CALLEE_SLEPT. Runtimes re-throw as before.
/proc/deferred_guarded_call(datum/E, proc_ref /*: /proc */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */, is_global = null as num) as num|text
	var/list/state /*: list(null|num) */ = list(TRUE, null, null, FALSE) // running, result, exception, abandoned
	deferred_trampoline(state, E, proc_ref, call_args, is_global)
	if(state[3])
		throw state[3]
	if(!state[1])
		return state[2]
	// The callee slept: nobody reads state[3] any more, so a runtime it raises
	// later must be reported by the trampoline itself (see deferred_trampoline()).
	state[4] = TRUE
	var/datum/time_scheduler/sched = time_scheduler()
	sched.callees_slept++
	log_runtime("scheduler: SLEPT [proc_ref] on [E]")
#ifdef UNIT_TESTS
	if(!GLOB.timer_expect_sleep && GLOB.current_test)
		var/datum/unit_test/test = GLOB.current_test
		test.Fail("scheduler: SLEPT [proc_ref] on [E]: scheduler callbacks must not sleep")
#endif
	return CALLEE_SLEPT

/proc/deferred_trampoline(list/state /*: list(null|num) */, datum/E, proc_ref /*: /proc */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */, is_global = null as num) as null
	set waitfor = FALSE // ALLOW(scheduler): scheduler sleep-guard trampoline (detects callees that sleep)
	try
		state[2] = deferred_invoke(E, proc_ref, call_args, E ? is_global : TRUE)
	catch(var/exception/e)
		// Still synchronous: deferred_guarded_call() rethrows it. After a sleep the
		// caller is gone and would never look, so report it here -- a silent
		// swallow here once hid a double-qdel CRASH and hung a test batch.
		if(state[4])
			report_caught_exception(e, "scheduler trampoline (after sleep) [proc_ref] on [E]")
		else
			state[3] = e
	state[1] = FALSE


/datum/scheduled_behaviour/internal/timers
	name = "om: timers"
	lane = LANE_URGENT

/datum/scheduled_behaviour/internal/timers/on_deadline(datum/E)
	var/datum/scheduler_record/rec = E.sched_rec
	if(!rec?.timers)
		return
	var/local = timer_local(rec) + 0.001
	// Due timers leave the list before they run, soonest first: a timer that cancels
	// another, or schedules a new one, sees a consistent list.
	while(rec.timers && !rec.torn_down)
		// The next due timer is the heap root: O(log n), not a scan of the owner's whole list per pop.
		timer_heap_clean_top(rec)
		var/list/H = rec.timer_heap
		if(!length(H))
			if(rec.timers) // timers with no heap: it was lost, so it is rebuilt once and the pass goes on
				timer_heap_rebuild(rec)
				H = rec.timer_heap
			if(!length(H))
				break
		if(H[1] > local)
			break
		var/list/T = rec.timers
		var/best = timer_index(rec, H[2])
		timer_heap_pop(rec)
		if(!best)
			continue
		var/proc_ref = T[best + 2]
		var/list/captured = T[best + 3]
		var/list/positions = T[best + 4]
		var/timer_flags = T[best + 5]
		var/is_global = !!(timer_flags & SCHED_TIMER_GLOBAL)
		T.Cut(best, best + SCHED_TIMER_STRIDE)
		if(!length(T))
			timers_clear(rec)
		var/saved_nulled = GLOB.handle_resolve_nulled
		GLOB.handle_resolve_nulled = 0
		var/resolved = FALSE
		try
			resolved = resolve_captured(captured, positions, !!(timer_flags & SCHED_TIMER_NULLS_FOR_GONE))
		catch(var/exception/resolve_fault)
			// This timer is dropped (it already left the list) and reported; the owner's other timers still fire and are re-armed below.
			GLOB.handle_resolve_nulled = saved_nulled
			rec.sched.timers_dropped++
			report_caught_exception(resolve_fault, "scheduler: resolving timer [proc_ref] on [E] ([E.type]) threw; the timer is dropped, the owner's other timers stay armed")
			continue
		var/nulled = GLOB.handle_resolve_nulled
		GLOB.handle_resolve_nulled = saved_nulled
		if(!resolved)
			rec.sched.timers_dropped++
			log_qdel("scheduler: dropped timer [proc_ref] on [E] ([E.type]): a captured argument was deleted before it fired (the default drop; keeps_dead = TRUE lets it run with null)")
			continue
		if(nulled)
			rec.sched.timers_nulled++
			log_qdel("scheduler: timer [proc_ref] on [E] ([E.type]) runs with [nulled] deleted argument(s) passed as null")
		if(timer_flags & SCHED_TIMER_OWNER_FIRST)
			captured = captured ? list(E) + captured : list(E)
		CHURN_COUNT(timers, "[E.type] [timer_census_name(proc_ref, captured)]")
		GLOB.timer_fire_quiet = FALSE
		// Attribution (controllers/measure/attribution.dm): a dispatcher inside the call may name the real handler (km_attr_a / km_attr_b).
		var/attr_start = TICK_USAGE
		GLOB.km_attr_a = null
		GLOB.km_attr_b = null
		GLOB.km_attr_entry = null
		GLOB.km_attr_depth++
		// The tick ledger (measure/ledger.dm) charges the callback's own time here, under the name a dispatcher inside it gives (km_attr_a).
		var/timer_ledger = km_ledger_enter(KM_CAT_TIMER, E.type, proc_ref)
		try
			deferred_guarded_call(E, proc_ref, captured, is_global)
		catch(var/exception/e)
			report_caught_exception(e, "om timer [proc_ref] on [E]")
		km_ledger_leave(timer_ledger)
		GLOB.km_attr_depth--
		var/call_ms = TICK_USAGE_TO_MS(attr_start)
		rec.sched.meter.attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, GLOB.km_attr_a || E.type, GLOB.km_attr_entry || GLOB.km_attr_b || proc_ref, call_ms)
		if(call_ms >= KM_SLOW_CALL_MS)
			km_slow_call(E, GLOB.km_attr_entry || GLOB.km_attr_b || proc_ref, call_ms)
		GLOB.km_attr_a = null
		GLOB.km_attr_b = null
		GLOB.km_attr_entry = null
		// A timer is a dispatched call: its owner may have state_changed (dx_conventions.md §1). Its derived procs
		// re-run; no channel is raised (refresh_dispatched()). A fire that ran nothing of the owner's (an every() whose gate
		// skipped the run, or that only queued it: timer_fire_quiet) changed nothing to redraw: a polling every() on an idle or
		// unpowered machine redrew it on every interval. A fire that ran re-derives the rest but not the look (refresh_dispatched()).
		var/quiet = GLOB.timer_fire_quiet
		GLOB.timer_fire_quiet = FALSE
		if(!quiet && !istype(E, /datum/timer_owner))
			// Guarded like the call: a throw here must not leave the owner's later timers unarmed (timers_reschedule() below).
			try
				refresh_dispatched(E, TRUE) // its tracked writes marked their own outputs: no blanket redraw
			catch(var/exception/refresh_fault)
				report_caught_exception(refresh_fault, "scheduler: refresh after timer [proc_ref] on [E] ([E.type])")
	timers_reschedule(rec)

// ---------------------------------------------------------------- keyed timers
//
// SStimer's TIMER_UNIQUE and TIMER_OVERRIDE, as the key they really were: the owner, the
// proc and its arguments. No extra state: the owner's timer list is the index. These live on
// the scheduler; call them through the
// time_scheduler().after_unique() / time_scheduler().after_replace() / time_scheduler().cancel_calls() / time_scheduler().timer_count() macros.

/// The position in rec.timers of a pending timer calling `proc_ref` with `call_args`, or 0.
/datum/time_scheduler/proc/timer_find(datum/scheduler_record/rec, proc_ref /*: /proc|text */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) as num
	var/list/T = rec?.timers
	for(var/i in 1 to length(T) step SCHED_TIMER_STRIDE)
		if(T[i + 2] != proc_ref)
			continue
		var/list/captured = T[i + 3]
		if(length(captured) != length(call_args))
			continue
		var/same = TRUE
		for(var/j in 1 to length(call_args))
			var/arg = call_args[j]
			if(captured[j] != arg && !captured_matches(captured[j], arg))
				same = FALSE
				break
		if(same)
			return i
	return 0

/// TRUE when a captured argument is what capturing `arg` now would give (datums as handles).
/proc/captured_matches(captured_value, arg) as num
	var/list/result = capture_value(arg, 0)
	if(!result)
		return FALSE
	var/now = result[1]
	if(!islist(now) || !islist(captured_value))
		return now == captured_value
	return json_encode(now) == json_encode(captured_value)

/// timer_schedule(), unless the same call (owner, proc, arguments) is already pending: then
/// nothing, and the pending timer's id is returned. (Was TIMER_UNIQUE.)
/datum/time_scheduler/proc/after_unique(datum/E, delay as num, proc_ref /*: /proc|text */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */ = null) /*returns: num|list(json|path|/datum)*/
	PROC_SLOT(proc_ref)
	if(isnull(E))
		E = timer_global_owner()
	call_args ||= list()
	var/datum/scheduler_record/rec = scheduler_record_of(E)
	var/i = timer_find(rec, proc_ref, call_args)
	if(i)
		return rec.timers[i]
	return rx_after(E, delay, proc_ref, null, CLOCK_OWN, length(call_args) ? call_args : null, FALSE)

/// timer_schedule(), replacing the same call if it is pending: the delay restarts. (Was
/// TIMER_UNIQUE | TIMER_OVERRIDE.)
/datum/time_scheduler/proc/after_replace(datum/E, delay as num, proc_ref /*: /proc|text */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */ = null) as num
	PROC_SLOT(proc_ref)
	if(isnull(E))
		E = timer_global_owner()
	call_args ||= list()
	var/datum/scheduler_record/rec = scheduler_record_of(E)
	var/i = timer_find(rec, proc_ref, call_args)
	if(i)
		timer_cancel(E, rec.timers[i])
	return rx_after(E, delay, proc_ref, null, CLOCK_OWN, length(call_args) ? call_args : null, FALSE)

/// Cancels every pending timer on E that calls `proc_ref`, whatever its arguments.
/datum/time_scheduler/proc/cancel_calls(datum/E, proc_ref /*: /proc|text */) as num
	var/datum/scheduler_record/rec = E?.sched_rec
	var/list/T = rec?.timers
	. = 0
	for(var/i = length(T) - SCHED_TIMER_STRIDE + 1, i >= 1, i -= SCHED_TIMER_STRIDE)
		if(T[i + 2] == proc_ref)
			T.Cut(i, i + SCHED_TIMER_STRIDE)
			.++
	if(.)
		if(!length(T))
			timers_clear(rec)
		timers_reschedule(rec)

/// The timer owner is extensible so downstream compatibility-owned relations survive.
/datum/time_scheduler/proc/make_timer_owner() as /datum/timer_owner
	return new /datum/timer_owner

/// Set by an every() fire that ran none of its holder's work (its gate skipped the run, or it only queued it): the timer that fired it does not
/// redraw the holder (refresh_dispatched()). Cleared around each timer call.
GLOBAL_VAR_INIT(timer_fire_quiet, FALSE) //: num|null

/// The churn census name of a fired timer: the handler an after() timer wraps (rx_timer_fire), and the number of a type-level every().
/proc/timer_census_name(proc_ref /*: /proc|text */, list/captured) as text
	if(proc_ref != GLOBAL_PROC_REF(rx_timer_fire) || length(captured) < 5)
		return "[proc_ref]"
	var/handler = captured[2]
	if(handler == GLOBAL_PROC_REF(type_every_fire))
		var/list/every_args = captured[5]
		return "every #[length(every_args) >= 3 ? every_args[3] : "?"]"
	return "[handler]"
