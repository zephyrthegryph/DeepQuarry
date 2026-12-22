// engine core: per-entity record, roster membership, change dispatch
// (doc/rewrite/archive/object_model_core.md sections A and B).
//
// Any datum can be an entity. It costs two vars on /datum, both at their
// default (free) until the entity joins: `sched_rec` and `change_listen`.

/// The entity's record. Null until the entity first joins. The entity owns it; the engine writes the var raw and lets the record go itself
/// (entity_teardown_rest(), at the start of the destroy transaction's links phase, before the ownership teardown would dispose of it).
/datum/var/tmp/datum/scheduler_record/sched_rec
/// Union of every channel something listens to on this entity. A setter's
/// state_changed() returns on `!(change_listen & bits)` without a proc call more.
/datum/var/tmp/change_listen = 0 as num

/datum/scheduler_record
	/// The entity the record belongs to, as its handle (handle_of()): the entity holds the record, the record only names the entity. Read with owner().
	var/owner_h //: num|text|null
	var/datum/time_scheduler/sched
	/// Cadence phase shared by all of this entity's rings.
	var/phase = 0 as num
	var/relevance = RELEVANCE_NONE as num
	var/datum/scheduler_type_table/table
	var/started = FALSE as num
	var/torn_down = FALSE as num
	/// Attached behaviours, sorted by id (= run order), with parallel lists. All four are null until the first behaviour attaches (entity_attach()),
	/// so a record that only holds timers allocates none of them; `length()`, `for ... in` and `?.Find()` read a null as empty.
	var/list/att //: list(/datum/scheduled_behaviour)
	var/list/att_pend //: list(num)
	var/list/att_ring //: list(/datum/cadence_ring)
	var/list/att_state //: list(num)
	/// Bumped whenever att changes shape (attach, detach), so loops over att re-find their
	/// position only when a hook actually reshaped it.
	var/att_ver = 0 as num
	/// Lane bits this rec is queued in.
	var/queued = 0 as num
	/// Union of att_pend: channels with an on_wake already queued. A change whose bits are all
	/// pending, and that nothing else watches (slow_mask), has nothing new to do.
	var/pend_union = 0 as num
	/// Channels that need the full dispatch every time: requires re-checks, watches,
	/// derived inputs, services and tasks. Recomputed with the listen mask.
	var/slow_mask = 0 as num
	/// Stride 3: behaviour id, generation, local target (clocked) or null.
	var/list/deadlines //: list(null|num)
	/// Stride 3: watching entity (its handle), mask, behaviour id.
	var/list/watches_in //: list(num)
	/// The handles of the entities this one watches (their watches_in lists name it).
	var/list/watching //: list(null|num|text)
	/// Cross-entity derived inputs (fields.dm, "rel.field"): stride 2, holder entity (its handle), mask. A raise of
	/// `mask` here raises CHANGE_RELATED on the holder (its derived field's channel includes it).
	var/list/relay_in //: list(num)
	/// The handles of the entities this one relays from (their relay_in lists name it), for relink and teardown.
	var/list/relay_out //: list(null|num|text)
	/// Verb store: VERB_NAMED key -> the renamed verb instance on this entity (grant_verbs.dm).
	var/list/named_verbs //: list(text = /procpath)
	/// Stride 4: derived idx, value, dirty, computed at.
	var/list/dv //: list(null|num)
	/// Stride 4: clock idx, rate, local time (ds), settled at (ds).
	var/list/clocks //: list(null|num)
	/// Step accumulators (seconds), indexed by the behaviour's step_idx. Grown on first use.
	var/list/steps //: list(/datum/seq_step)
	/// Pipeline state (/datum/work_frame): the record owns one per pipeline it runs, found by pipeline (pipeline_frame_of()). Null until the first.
	var/list/pipes //: list(/datum/work_frame)
	/// Stride 2: behaviour id, time of its last on_wake (min_interval behaviours only).
	var/list/throttle //: list(null|num)
	var/bulk_bits = 0 as num
	var/service_pend = 0 as num
	var/native_bits = 0 as num

CAPABILITIES_PART(/datum, scheduler)
	owns_one(nameof(sched_rec), /datum/scheduler_record)

CAPABILITIES(/datum/scheduler_record)
	owns_many(nameof(pipes), /datum/work_frame)

/datum/scheduler_record/New(datum/owner, datum/time_scheduler/sched)
	owner_h = handle_of(owner)
	src.sched = sched
	phase = sched.next_phase()

/// The entity this record belongs to, or null once its teardown ended. Resolved while the entity is being deleted too (handle_get() reads such a datum as
/// null): the destroy transaction's hooks, on_stop() and the timers' clearing still need the owner they are tearing down.
/datum/scheduler_record/proc/owner() as /datum
	return sched_resolve(owner_h)

/// The datum handle `h` names, also while it is being deleted (handle_get() reads such a datum as null, but the engine's own lists must reach a
/// dying entity to clear what names it), or null once its slot is released. A slot handle (a number) is read here; a turf's handle (text: its
/// position, then its level's and backing slot's generation) has no slot and is read by resolve_handle_keyed(), null once that generation moved
/// on, so a record of a released level or slot never reaches the turf's next occupant. Not for anything outside the engine's paths.
/proc/sched_resolve(h as num|text) as /datum
	READS_FROM() // identity bookkeeping, not reactive state
	if(isnum(h))
		if(!h)
			return null
		var/id = h & (SLOT_SPAN - 1)
		if(!id || id > length(handle_gens) || handle_gens[id] != (h >> 19))
			return null
		return slot_datum(id)
	if(istext(h))
		return resolve_handle_keyed(h) // a turf's (or a client's): no slot, never deleted, so the generation is the whole check
	return null

/// E's handle for the engine's lists: the one it has (also while it is being deleted), else a new one. Null only for a deleted E that never had a slot.
/proc/sched_handle(datum/E) as num|text
	return entity_handle_of(E) || handle_of(E)

/// The handle the queues and cross-entity lists name this record by.
/datum/scheduler_record/proc/handle() as num|text
	return handle_of(src)

/// The entity's record, created on first use in the current scheduler.
/proc/scheduler_record_of(datum/E) as /datum/scheduler_record
	var/datum/scheduler_record/rec = E.sched_rec
	if(rec)
		// A turf is never deleted: its record outlives a release of its level or backing slot, and its text handle (generation included) then
		// names nobody. The record belongs to the previous occupant: it goes, and the turf's next occupant gets a record of its own.
		if(!istext(rec.owner_h) || rec.owner_h == handle_keyed_of(E))
			if(rec.sched != GLOB.home_scheduler && GLOB.home_scheduler && !rec.torn_down)
				scheduler_rehome(rec, GLOB.home_scheduler)
			return rec
		scheduler_record_stale_drop(E, rec)
	if(QDELETED(E))
		return null
	rec = new /datum/scheduler_record(E, time_scheduler())
	E.sched_rec = rec
	rec.table = definition_registry().type_table(E.type)
	if(rec.table.service_mask | rec.table.relay_mask)
		E.change_listen |= rec.table.service_mask | rec.table.relay_mask
	if(rec.table.derived_relays)
		scheduler_field_derived_relink(E, rec)
	return rec

/// Turf records dropped because their level or backing slot was released under them (scheduler_record_stale_drop()), since boot.
GLOBAL_VAR_INIT(sched_stale_turf_records, 0) //: num

/// `rec` is turf E's record from before a release of E's level or backing slot (its owner handle carries the old generation, so it names
/// nobody and its timers never fire): it is torn down by the ordinary teardown (timers, keys, behaviours, watches dropped; its hooks see no owner,
/// so nothing of the previous occupant runs on the turf's new one) and E is left with no record. Counted; the first per type is logged.
/proc/scheduler_record_stale_drop(datum/E, datum/scheduler_record/rec) as null
	var/static/alist/told = alist()
	GLOB.sched_stale_turf_records++
	if(!told[E.type])
		told[E.type] = TRUE
		log_world("scheduler: dropped a stale record on [E.type] at [E] (owner handle [rec.owner_h], now [handle_keyed_of(E)]; [length(rec.timers) / SCHED_TIMER_STRIDE] timer(s) of the previous occupant never run); [GLOB.sched_stale_turf_records] stale turf record(s) since boot")
	entity_teardown_rest(E)

/// Moves a record to `sched`, the scheduler that is current now. An entity first touched under one clock (the live one, a test's) and used under
/// another (a test driver's injected clock began or ended since) would otherwise keep its timers and ring slots on a wheel nothing steps: a door
/// whose auto-close or animation timer sits on the live wheel never fires under test_time(). Local clocks keep their values (settled to now, then
/// re-based on the new scheduler's time), its ring slots move, and its pending timers are re-armed there. Every other deadline (throttle
/// releases, pipeline stage rewakes) moves with its remaining time, read from the old wheel entry; nothing is dropped.
/proc/scheduler_rehome(datum/scheduler_record/rec, datum/time_scheduler/sched) as null
	var/datum/time_scheduler/old = rec.sched
	var/list/D /*: list(null|num) */ = rec.deadlines
	var/moved = length(D) / 3
	// Remaining deciseconds of each unclocked deadline, by its position in D (a number key would index the list, not key it).
	var/list/remaining = new /list(length(D) / 3)
	var/old_t = old.now()
	var/rec_handle = length(D) ? handle_of(rec) : null // the wheel names the record by its handle (insert_deadline())
	for(var/i in 1 to length(D) step 3)
		if(!isnull(D[i + 2]))
			continue
		// An unclocked deadline's due time lives only in its wheel entry; find it (a rehome is rare).
		var/found = FALSE
		for(var/list/L as anything in old.buckets)
			for(var/j in 1 to length(L) step 4)
				if(L[j] == rec_handle && L[j + 1] == D[i] && L[j + 2] == D[i + 1])
					remaining[(i + 2) / 3] = max(L[j + 3] - old_t, 0)
					found = TRUE
					break
			if(found)
				break
		if(!found)
			remaining[(i + 2) / 3] = 0
			log_world("scheduler: rehome of [rec.owner()] ([rec.owner()?.type]) found no wheel entry for deadline key [D[i]]; it fires at once")
	var/list/K /*: list(null|num) */ = rec.tclock
	if(K)
		K[1] = timer_local(rec)
	var/list/C /*: list(null|num) */ = rec.clocks
	for(var/i in 1 to length(C) step 4)
		C[i + 2] = clock_local(rec, C[i])
	for(var/i in 1 to length(rec.att))
		var/datum/cadence_ring/current = rec.att_ring[i]
		if(current)
			current.remove(rec.owner(), rec.phase)
			rec.att_ring[i] = null
	rec.queued = 0
	rec.sched = sched
	rec.phase = sched.next_phase()
	var/t = sched.now()
	if(K)
		K[2] = t
	for(var/i in 1 to length(C) step 4)
		C[i + 3] = t
	// Times stamped on the old scheduler's clock keep their age: a throttle's last wake and a pipeline stage's last run
	// (read as `now - last` by the min_interval gates). Left as they were they sit far in the new clock's future (the
	// live clock is world.time, a test's starts at 0) and hold the behaviour back for as long as the gap.
	var/list/throttled /*: list(num) */ = rec.throttle
	for(var/i in 1 to length(throttled) step 2)
		throttled[i + 1] = t - (old_t - throttled[i + 1])
	for(var/datum/work_frame/frame in rec.pipes)
		var/list/last_runs = frame.last_run
		for(var/i in 1 to length(last_runs))
			if(!isnull(last_runs[i]))
				last_runs[i] = t - (old_t - last_runs[i])
	// Every pending deadline (the timer wake, min_interval throttle releases, pipeline stage rewakes) moves
	// with its remaining time on the new wheel, under a fresh generation; the old wheel's entries go stale.
	for(var/i in 1 to length(D) step 3)
		var/gen = ++sched.gen
		D[i + 1] = gen
		var/local_target = D[i + 2]
		if(isnull(local_target))
			sched.insert_deadline(rec, D[i], gen, t + remaining[(i + 2) / 3])
			continue
		var/datum/scheduled_behaviour/B = definition_registry().behaviours[D[i] % DEADLINE_SUB]
		var/rate = clock_rate(rec, B.clock_idx)
		if(rate > 0)
			sched.insert_deadline(rec, D[i], gen, t + max(local_target - clock_local(rec, B.clock_idx), 0) / rate)
	entity_sync_all(rec)
	if(rec.timers)
		timers_recompute_soonest(rec)
		timers_arm(rec)
	log_world("scheduler: rehomed [rec.owner()] ([rec.owner()?.type]) to another scheduler ([length(rec.timers) / SCHED_TIMER_STRIDE] timers re-armed, [moved] deadlines moved, was on [old == GLOB.live_scheduler ? "live" : "test"] clock)")

// ---------------------------------------------------------------- start / attach

/// Joins `E` to the engine: attaches every behaviour its decls name and
/// applies its self effects and grants. Atoms call this from Initialize()
/// when their type has a decl; plain datums call it themselves.
/proc/entity_start(datum/E) as /datum/scheduler_record
	var/datum/scheduler_record/rec = scheduler_record_of(E)
	if(!rec || rec.started)
		return rec
	rec.started = TRUE
	var/datum/scheduler_type_table/T = rec.table
	for(var/datum/scheduled_behaviour/B as anything in T.behaviours)
		entity_attach(E, B)
	return rec

/// Attaches behaviour `B` (type or def) to `E`. Idempotent.
/proc/entity_attach(datum/E, B /*: /datum/scheduled_behaviour */) as num
	var/datum/scheduled_behaviour/def = definition_registry().behaviour(B)
	var/datum/scheduler_record/rec = scheduler_record_of(E)
	if(!rec)
		return FALSE
	var/n = length(rec.att)
	if(!n && isnull(rec.att))
		rec.att = list()
		rec.att_pend = list()
		rec.att_ring = list()
		rec.att_state = list()
	var/pos = n + 1
	for(var/i in 1 to n)
		var/datum/scheduled_behaviour/other = rec.att[i]
		if(other == def)
			return TRUE
		if(other.id > def.id)
			pos = i
			break
	rec.att_ver++
	rec.att.Insert(pos, def)
	rec.att_pend.Insert(pos, 0)
	rec.att_ring.Insert(pos, null)
	rec.att_state.Insert(pos, 0)
	entity_recompute_listen(rec)
	if(def.wake_on_native)
		entity_native_watch(rec)
	entity_sync(rec, pos, TRUE)
	return TRUE

/// Parks `B` on `E`: off its cadence ring until entity_unpark(). Wakes and deadlines still arrive.
/proc/entity_park(datum/E, B /*: /datum/work_pipeline */) as null
	var/datum/scheduler_record/rec = E.sched_rec
	var/i = rec?.att?.Find(definition_registry().behaviour(B))
	if(!i)
		return
	rec.att_state[i] |= ATT_PARKED
	entity_sync(rec, i, FALSE)

/proc/entity_unpark(datum/E, B /*: /datum/work_pipeline */) as null
	var/datum/scheduler_record/rec = E.sched_rec
	var/i = rec?.att?.Find(definition_registry().behaviour(B))
	if(!i)
		return
	rec.att_state[i] &= ~ATT_PARKED
	entity_sync(rec, i, FALSE)

/// Roster membership for attachment `i`: started (on_start/on_stop) and which
/// cadence ring it sits on. `recheck` re-evaluates `requires`.
/proc/entity_sync(datum/scheduler_record/rec, i as num, recheck as num) as null
	var/datum/scheduled_behaviour/B = rec.att[i]
	var/state = rec.att_state[i]
	if(recheck)
		if(entity_requires_pass(rec.owner(), B))
			state |= ATT_REQ_OK
		else
			state &= ~ATT_REQ_OK
		rec.att_state[i] = state
	var/eligible = !rec.torn_down && (state & ATT_REQ_OK) && !entity_suspended(rec)
	if(eligible && !(state & ATT_STARTED))
		rec.att_state[i] = state | ATT_STARTED
		var/ver = rec.att_ver
		rec.sched.call_hook(rec, B, SCHED_HOOK_START)
		// on_start may have detached or reordered.
		if(rec.att_ver != ver)
			i = rec.att.Find(B)
		if(!i)
			return
		state = rec.att_state[i]
	else if(!eligible && (state & ATT_STARTED))
		entity_stop_behaviour(rec, i)
		return
	var/datum/cadence_ring/desired = null
	if(eligible && !(state & ATT_PARKED))
		var/interval = B.compiled_intervals[rec.relevance + 1]
		if(interval > 0 && (!B.clock_idx || clock_rate(rec, B.clock_idx) > 0))
			desired = rec.sched.ring_for(B, interval)
	var/datum/cadence_ring/current = rec.att_ring[i]
	if(desired == current)
		return
	if(current)
		current.remove(rec.owner(), rec.phase)
	if(desired)
		desired.add(rec.owner(), rec.phase)
	rec.att_ring[i] = desired

/// Leaves the roster: off its ring, holds released, on_stop called.
/proc/entity_stop_behaviour(datum/scheduler_record/rec, i as num) as null
	var/datum/scheduled_behaviour/B = rec.att[i]
	var/datum/cadence_ring/current = rec.att_ring[i]
	if(current)
		current.remove(rec.owner(), rec.phase)
		rec.att_ring[i] = null
	// Conservative: bits another behaviour still pends take the full dispatch path next time.
	rec.pend_union &= ~rec.att_pend[i]
	rec.att_pend[i] = 0
	if(!(rec.att_state[i] & ATT_STARTED))
		return
	rec.att_state[i] &= ~ATT_STARTED
	rec.sched.call_hook(rec, B, SCHED_HOOK_STOP)

/proc/entity_requires_pass(datum/E, datum/scheduled_behaviour/B) as num
	for(var/datum/requirement_definition/C as anything in B.compiled_requires)
		if(!isnull(C.why_not(E, null)))
			return FALSE
	return TRUE

/proc/entity_suspended(datum/scheduler_record/rec) as num
	var/datum/owner = rec.owner()
	if(!owner?.rx?.stats)
		return FALSE
	return stat_value(owner, STAT_SUSPENDED)

/// Re-syncs every attachment (relevance, suspension or clock rate changed).
/proc/entity_sync_all(datum/scheduler_record/rec, recheck = FALSE as num) as null
	var/i = 1
	while(i <= length(rec.att))
		var/datum/scheduled_behaviour/B = rec.att[i]
		var/ver = rec.att_ver
		entity_sync(rec, i, recheck)
		if(rec.att_ver == ver)
			i++
			continue
		// A hook detached or attached behaviours; continue from B's position.
		var/at = rec.att.Find(B)
		i = (at ? at : i - 1) + 1

// ---------------------------------------------------------------- listen mask

/// Recomputed only when attachments, watches or derived storage change.
/proc/entity_recompute_listen(datum/scheduler_record/rec) as null
	var/slow = rec.table?.service_mask
	var/mask = slow
	for(var/datum/scheduled_behaviour/B as anything in rec.att)
		mask |= B.interest
		slow |= B.requires_mask
	for(var/i in 1 to length(rec.watches_in) step 3)
		slow |= rec.watches_in[i + 1]
	for(var/i in 1 to length(rec.relay_in) step 2)
		slow |= rec.relay_in[i + 1]
	slow |= rec.table?.relay_mask
	if(rec.dv)
		var/list/defs /*: list(/datum/derived_definition) */ = definition_registry().derived
		for(var/i in 1 to length(rec.dv) step 4)
			var/datum/derived_definition/D = defs[rec.dv[i]]
			slow |= D.inputs
	rec.slow_mask = slow
	rec.owner().change_listen = mask | slow

/// The mask other entities and behaviours observe (decides eager derived values).
/proc/entity_observed_mask(datum/scheduler_record/rec) as num
	. = 0
	for(var/datum/scheduled_behaviour/B as anything in rec.att)
		. |= B.wake_on
	for(var/i in 1 to length(rec.watches_in) step 3)
		. |= rec.watches_in[i + 1]

// ---------------------------------------------------------------- change dispatch

/// The kernel's change dispatch, reached only through state_changed() (the public change API). Level-triggered:
/// it says "these channels may have changed"; observers re-read current state. Any raise on an atom
/// whose type derives something (a look, hidden verbs, capabilities, periodic work) queues its refresh
/// (dx_conventions.md section 1); `force_refresh` queues it for any entity.
/proc/entity_raise_change(datum/E, bits as num, force_refresh = FALSE as num) as null
	if(E.change_listen & bits)
		entity_dispatch_change(E, bits)
	if(force_refresh || (isatom(E) && REFRESH_IDLE(E) && (GLOB.type_derives_cache[E.type])))
		refresh_mark(E, DEP_ALL, bits)

/proc/entity_dispatch_change(datum/E, bits as num) as null
	var/datum/scheduler_record/rec = E.sched_rec
	if(!rec || rec.torn_down)
		return
	var/datum/time_scheduler/sched = rec.sched
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	// Tests count raises (a status change must raise its channel once, not twice).
	if(sched.test_raises)
		sched.test_raises += list(list(E, bits))
#endif
	if(sched.bulk_depth)
		if(!rec.bulk_bits)
			var/member_handle = rec.handle()
			LAZYADD(sched.bulk_list, member_handle)
		rec.bulk_bits |= bits
		return
	// Repeats of a change whose wake is already queued (a body raising health changes several
	// times in one frame) cost one test.
	if(!(bits & rec.slow_mask) && !(bits & ~rec.pend_union))
		return
	var/i = 1
	while(i <= length(rec.att))
		var/datum/scheduled_behaviour/B = rec.att[i]
		if(B.interest & bits)
			if(B.requires_mask & bits)
				var/ver = rec.att_ver
				entity_sync(rec, i, TRUE)
				if(rec.att_ver != ver)
					i = rec.att.Find(B)
					if(!i)
						i = 1
						continue
			if((B.wake_on & bits) && (rec.att_state[i] & ATT_STARTED))
				rec.att_pend[i] |= B.wake_on & bits
				rec.pend_union |= B.wake_on & bits
				sched.enqueue(rec, B.lane)
		i++
	// A field a cross-entity derived input reads changed here: relay it to the holders.
	if(rec.relay_in)
		var/list/R = rec.relay_in
		for(var/j in 1 to length(R) step 2)
			if(R[j + 1] & bits)
				var/datum/holder = sched_resolve(R[j])
				if(holder)
					state_changed(holder, CHANGE_RELATED)
	// A relation var a cross-entity derived input follows changed: resubscribe.
	if(rec.table.relay_mask & bits)
		scheduler_field_derived_relink(E, rec)
	if(rec.watches_in)
		var/list/W = rec.watches_in
		for(var/j in 1 to length(W) step 3)
			if(W[j + 1] & bits)
				entity_wake_id(sched_resolve(W[j]), W[j + 2], CHANGE_RELATED)
	if(rec.dv)
		derived_derived_inputs_changed(rec, bits)
	if(rec.table.service_mask & bits)
		if(!rec.service_pend)
			var/member_handle = rec.handle()
			LAZYADD(sched.service_queue, member_handle)
		rec.service_pend |= bits & rec.table.service_mask

/// Queues on_wake for behaviour id `bid` on `E` with `bits`.
/proc/entity_wake_id(datum/E, bid as num, bits as num) as null
	var/datum/scheduler_record/rec = E?.sched_rec
	if(!rec || rec.torn_down)
		return
	for(var/i in 1 to length(rec.att))
		var/datum/scheduled_behaviour/B = rec.att[i]
		if(B.id == bid)
			if(rec.att_state[i] & ATT_STARTED)
				rec.att_pend[i] |= bits
				rec.pend_union |= bits
				rec.sched.enqueue(rec, B.lane)
			return

// ---------------------------------------------------------------- watches

/// Dynamic watch: `owner`'s behaviour `B` wakes (CHANGE_RELATED) when `target`
/// changes any of `mask`. Removed when either end is torn down.
/proc/entity_watch(datum/owner, datum/target, mask as num, B) as num
	var/datum/scheduled_behaviour/def = definition_registry().behaviour(B)
	var/datum/scheduler_record/trec = scheduler_record_of(target)
	var/datum/scheduler_record/orec = scheduler_record_of(owner)
	if(!trec || !orec)
		return FALSE
	LAZYINITLIST(trec.watches_in)
	var/list/W /*: list(null|num|text) */ = trec.watches_in
	var/owner_handle = sched_handle(owner)
	for(var/i in 1 to length(W) step 3)
		if(W[i] == owner_handle && W[i + 2] == def.id)
			W[i + 1] = mask
			entity_recompute_listen(trec)
			return TRUE
	W += list(owner_handle, mask, def.id)
	var/watched_handle = sched_handle(target)
	LAZYOR(orec.watching, watched_handle)
	entity_recompute_listen(trec)
	return TRUE

/proc/entity_unwatch(datum/owner, datum/target, B) as null
	var/datum/scheduler_record/trec = target?.sched_rec
	if(!trec?.watches_in)
		return
	var/bid = B ? definition_registry().behaviour(B).id : 0
	var/list/W = trec.watches_in
	var/owner_handle = sched_handle(owner)
	var/i = 1
	var/remaining = FALSE
	while(i <= length(W))
		if(W[i] == owner_handle && (!bid || W[i + 2] == bid))
			W.Cut(i, i + 3)
			continue
		if(W[i] == owner_handle)
			remaining = TRUE
		i += 3
	if(!remaining)
		var/datum/scheduler_record/orec = owner.sched_rec
		if(orec)
			var/watched_handle = sched_handle(target)
			LAZYREMOVE(orec.watching, watched_handle)
	entity_recompute_listen(trec)

// ---------------------------------------------------------------- bulk

/// Region-scale operations: changes inside are coalesced per entity and
/// delivered once at the matching entity_bulk_end(); events marked skip_in_bulk
/// are dropped.
/proc/entity_bulk_begin() as null
	time_scheduler().bulk_depth++

/proc/entity_bulk_end() as null
	var/datum/time_scheduler/sched = time_scheduler()
	if(sched.bulk_depth <= 0)
		CRASH("entity_bulk_end() without entity_bulk_begin()")
	sched.bulk_depth--
	if(sched.bulk_depth)
		return
	var/list/pending /*: list(num|text) */ = sched.bulk_list
	sched.bulk_list = list()
	for(var/pending_handle in pending)
		var/datum/scheduler_record/rec = handle_get(pending_handle)
		if(!rec)
			continue // torn down while it waited
		var/bits = rec.bulk_bits
		rec.bulk_bits = 0
		if(!rec.torn_down)
			entity_dispatch_change(rec.owner(), bits)

// ---------------------------------------------------------------- teardown

/// Lifecycle phase 4 (links): slot unlinks, watches. Called from
/// lifecycle_clear_links(); both ends are still non-null.
/proc/entity_teardown_links(datum/E) as null
	var/datum/scheduler_record/rec = E.sched_rec
	if(!rec)
		return
	for(var/target_handle in rec.watching?.Copy())
		var/datum/target = sched_resolve(target_handle)
		if(target)
			entity_unwatch(E, target, null)
	rec.watching = null
	if(rec.watches_in)
		var/list/W = rec.watches_in
		var/self_handle = sched_handle(E)
		for(var/i in 1 to length(W) step 3)
			var/datum/watcher = sched_resolve(W[i])
			var/datum/scheduler_record/wrec = watcher?.sched_rec
			if(wrec)
				LAZYREMOVE(wrec.watching, self_handle)
		rec.watches_in = null
	scheduler_field_relay_clear(E, rec)

/// Lifecycle phase 4: every attached behaviour's on_entity_destroy(E), before the links clear.
/proc/entity_behaviours_on_destroy(datum/E) as null
	var/datum/scheduler_record/rec = E.sched_rec
	if(!rec || rec.torn_down)
		return
	for(var/datum/scheduled_behaviour/B as anything in rec.att?.Copy())
		if(rec.torn_down)
			return
		rec.sched.call_hook(rec, B, SCHED_HOOK_DESTROY)

/// Lifecycle phase 5 (teardown): contributions both ways, behaviours
/// (on_stop), deadlines, tasks. Called from lifecycle_release_records().
/proc/entity_teardown_rest(datum/E) as null
	var/datum/scheduler_record/rec = E.sched_rec
	if(!rec)
		return
	entity_teardown_links(E)
	for(var/i in length(rec.att) to 1 step -1)
		entity_stop_behaviour(rec, i)
	rec.torn_down = TRUE
	rec.deadlines = null
	timers_clear(rec)
	rec.timer_keys = null
	rec.dv = null
	E.change_listen = 0
	// The entity lets the record go; the record names its owner by handle, so there is no cycle to break. Every list that names the record (the wheel, the
	// wake, service, derived and bulk queues) holds its handle: releasing the slot ends all of those entries at once (each resolves to nothing).
	E.sched_rec = null
	rec.owner_h = null
	slot_release(rec)

// ---------------------------------------------------------------- containment and atom hooks

/// TRUE when some decl applies to `path` (atoms join on materialize).
/proc/entity_type_has_decl(path /*: path */) as num
	return definition_registry().decl_typecache[path]

/// Ledger: `thing` entered one of `holder`'s slots. The slot definition's own on_link() hook runs (a sealed occupant slot tells what reads the
/// occupant; an implant site fills the implant's part and the organ's list). The ledger is the only record of the membership.
/proc/entity_slot_entered(atom/holder, atom/movable/thing, datum/relation_definition/slot/def) as null
	if(!def)
		return
	try
		def.on_link(thing, holder)
	catch(var/exception/e)
		report_caught_exception(e, "[def.type] on_link")

/// Ledger: `thing` left one of `holder`'s slots. A thing being deleted leaves its own slot in the destroy transaction's links phase
/// (lifecycle_leave_own_slot()), so its on_unlink() runs there, while both ends are whole.
/proc/entity_slot_left(atom/holder, atom/movable/thing, datum/relation_definition/slot/def) as null
	if(!def)
		return
	try
		def.on_unlink(thing, holder)
	catch(var/exception/e)
		report_caught_exception(e, "[def.type] on_unlink")

/// Destroy transaction, links phase: whatever `E`'s slots still hold is unlinked while E is whole (a slot that keeps its contents with the
/// holder; the others spilled or deleted theirs in the contents phase). Reads the ledger as it is: no sync.
/proc/entity_slot_teardown(datum/E) as null
	if(!ismovable(E))
		return
	var/atom/movable/AM = E
	var/datum/ledger/mine = AM.containment_ledger()
	if(!mine)
		return
	for(var/atom/movable/thing as anything in mine.entry_things())
		var/list/held = mine.entries[slot_known(thing)]
		if(held)
			entity_slot_left(AM, thing, mine.def_by_id(held[LEDGER_E_SLOT]))
