// Delivery of reactions: change drains, operations, notices, band crossings, periodic work and observe().
// The contracts are stated in reactions.dm.

/// Calls an observe_reaction() listener's `handler` (a PROC_REF on `holder`, or a /proc path): handler(source, a). `handler` is a proc-ref slot
/// (the listener record's, filled by observe_reaction()'s slot).
PROC_SUMMARY(/proc/rx_call) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/rx_call(datum/holder, handler as text, source /*: /datum */, a) /*returns: dispatch(holder,handler)*/
	PROC_SLOT(handler)
	if(deferred_proc_is_global(handler))
		return PLANNED_CALL_GLOBAL(handler)(holder, source, a) // globals get the holder first (see reactions.dm)
	return PLANNED_CALL(holder, handler)(source, a)

/// rx_call() for an on_cross() trigger: handler(source, band, previous_band).
PROC_SUMMARY(/proc/rx_call_band) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/rx_call_band(datum/holder, handler as text, source /*: /datum */, band as num, previous as num) /*returns: dispatch(holder,handler)*/
	PROC_SLOT(handler)
	if(deferred_proc_is_global(handler))
		return PLANNED_CALL_GLOBAL(handler)(holder, source, band, previous)
	return PLANNED_CALL(holder, handler)(source, band, previous)

/// A runtime subscription made by observe().
/datum/rx_listener
	/// The slots of the observed datum and of the listener (source() and listener() read them back): a listener record keeps no reference to either end.
	var/source_slot = 0 as num
	var/datum/reaction/trigger
	var/listener_slot = 0 as num
	/// A proc-ref slot field: observe_reaction()'s slot fills it.
	var/handler as text|null

/// The observed datum, or null once it is deleted.
/datum/rx_listener/proc/source() as /datum
	return slot_datum(source_slot)

/// The listening datum, or null once it is deleted.
/datum/rx_listener/proc/listener() as /datum
	return slot_datum(listener_slot)

/// Every listener record and the type it reads is torn down with either end (rx_teardown).
/proc/rx_listener_remove(datum/rx_listener/L) as null
	var/datum/source = L.source()
	var/datum/listener = L.listener()
	var/datum/reaction/R = L.trigger
	if(source?.rx)
		if(source.rx.listeners)
			source.rx.listeners -= L
		if(!length(source.rx.listeners))
			source.rx.listeners = null
		rx_observed_adjust(source, R, -1)
		rx_ledger_remove(source, RELK_LISTENER, listener, R.sig)
		if(GLOB.rx_pending_listeners)
			GLOB.rx_pending_listeners -= L
		if(source.rx.bands && R.kind == RXN_CROSS)
			source.rx.bands?.Remove("[R.sig]")
	if(listener?.rx)
		if(listener.rx.listening)
			listener.rx.listening -= L
		if(!length(listener.rx.listening))
			listener.rx.listening = null
	L.source_slot = 0
	L.listener_slot = 0

/proc/rx_observed_adjust(datum/source, datum/reaction/R, delta as num) as null
	var/datum/rx_state/S = rx_of(source)
	if(R.kind == RXN_CHANGE || R.kind == RXN_CROSS)
		if(!S.observed)
			S.observed = list()
		for(var/key in R.reads)
			var/n = (S.observed[key] || 0) + delta
			if(n > 0)
				S.observed[key] = n
			else
				if(S.observed)
					S.observed -= key
			hop_readers_changed(key)
		if(!length(S.observed))
			S.observed = null
	else if(R.kind == RXN_NOTICE)
		if(!S.notice_types)
			S.notice_types = list()
		var/n = (S.notice_types[R.key] || 0) + delta
		if(n > 0)
			S.notice_types[R.key] = n
		else
			if(S.notice_types)
				S.notice_types -= R.key
		if(!length(S.notice_types))
			S.notice_types = null

/**
 * `listener` reacts to `trigger` (a reaction made by reaction_on_change / reaction_on_notice / before_op / after_op /
 * on_cross) on `source`, calling `handler` on the listener: handler(source, ...) with the trigger's own
 * arguments after the source. Stored as a LISTENER relation on the source; both ends drop it when either
 * dies. Returns the record (the same one if it already exists). observe() is the notice and act form; this is the reaction form.
 */
/proc/observe_reaction(datum/source, datum/reaction/trigger, datum/listener, handler as text) as /datum/rx_listener
	PROC_SLOT(handler)
	if(!istype(trigger))
		declare_report("observe_reaction(): the trigger must be a reaction, got [isnull(trigger) ? "null" : "[trigger]"] (source [source], listener [listener]); arguments are observe_reaction(source, trigger, listener, handler)")
		return null
	if(!source || !listener || QDELING(source) || QDELING(listener))
		return null
	for(var/datum/rx_listener/known as anything in source.rx?.listeners)
		if(known.listener_slot == SLOT(listener) && known.trigger.sig == trigger.sig && known.handler == handler)
			return known
	var/datum/rx_listener/L = new
	L.source_slot = SLOT(source)
	// Flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	L.trigger = trigger
	L.listener_slot = SLOT(listener)
	L.handler = handler
	var/datum/rx_state/S = rx_of(source)
	if(!S.listeners)
		S.listeners = list()
	// ALLOW(ownership): flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	S.listeners += L
	var/datum/rx_state/LS = rx_of(listener)
	if(!LS.listening)
		LS.listening = list()
	// ALLOW(ownership): flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	LS.listening += L
	rx_observed_adjust(source, trigger, 1)
	rx_ledger_add(source, RELK_LISTENER, listener, trigger.sig)
	return L

/// Removes the observations matching `trigger` (null: any trigger) and `listener` (null: any listener) on
/// `source`. Returns how many were removed.
/proc/unobserve_reaction(datum/source, datum/reaction/trigger, datum/listener) as num
	. = 0
	for(var/datum/rx_listener/L as anything in source?.rx?.listeners?.Copy())
		if(listener && L.listener_slot != SLOT_KNOWN(listener))
			continue
		if(trigger && L.trigger.sig != trigger.sig)
			continue
		rx_listener_remove(L)
		.++

// ---------------------------------------------------------------- change reactions

/// (holder's handle (handle_of) -> (reaction or listener -> list of keys)) waiting for the drain.
GLOBAL_ALIST(rx_pending) /* null while nothing is queued: test the var, never length() (an alist's length counts its keys) */ //: alist(num|text = list(/datum/reaction|/datum/rx_listener = list(text)))
/// Listener records with pending work (for cleanup on removal).
GLOBAL_LIST_EMPTY(rx_pending_listeners) //: list(/datum/rx_listener)
GLOBAL_VAR_INIT(rx_draining, FALSE) //: num|null

/proc/rx_pend(datum/E, target /*: /datum/reaction|/datum/rx_listener */, key as text) as null
	var/handle = handle_of(E)
	var/list/per = ALAZYACCESS(GLOB.rx_pending, handle)
	if(!per)
		per = list()
		ALAZYSET(GLOB.rx_pending, handle, per)
	var/list/keys = per[target]
	if(!keys)
		keys = list()
		per[target] = keys
		if(istype(target, /datum/rx_listener))
			LAZYADD(GLOB.rx_pending_listeners, target)
	keys |= key

/**
 * Runs the change handlers queued by publish_change(): each handler once per holder however many of its
 * reads changed, with the list of those keys. Handlers that change more state queue the next pass; a loop
 * that keeps re-queueing for one holder and reaction is reported and quarantined for that drain (RX_DRAIN_PASSES deliveries); the rest drain on. Called at the start of every
 * refresh drain, and by tests.
 */
/proc/rx_drain() as null
	if(GLOB.rx_draining || !(GLOB.rx_pending || length(GLOB.rx_cross_jobs)))
		return
	GLOB.rx_draining = TRUE
	try
		rx_drain_run()
	catch(var/exception/e)
		report_caught_exception(e, "rx_drain")
	// the latch is released whatever the run did: a runtime must never leave every later change undelivered
	GLOB.rx_draining = FALSE

/// The body of rx_drain(), run behind its latch (see there).
/proc/rx_drain_run() as null
	var/datum/km_attr/attr = km_meter().attr
	while(length(GLOB.rx_cross_jobs))
		var/list/job /*: list(/datum/reaction|/datum/rx_listener|null|num|text) */ = GLOB.rx_cross_jobs[1]
		GLOB.rx_cross_jobs.Cut(1, 2)
		var/datum/crossing = handle_get(job[1])
		if(crossing) // a holder deleted before the drain gets no crossing (rx_deliver_cross ignored it anyway)
			try
				rx_deliver_cross(crossing, job[2], job[3], job[4], job[5])
			catch(var/exception/ce)
				report_caught_exception(ce, "rx_drain cross: [crossing.type]")
	// (holder -> (reaction or listener -> deliveries this drain)): a pair delivered more than RX_DRAIN_PASSES times is
	// looping (its handler keeps changing what it reads) and is quarantined; every other pair keeps draining.
	var/list/deliveries = list()
	var/list/quarantined = list()
	while(GLOB.rx_pending)
		var/alist/batch = GLOB.rx_pending
		GLOB.rx_pending = null
		GLOB.rx_pending_listeners = list()
		for(var/handle in batch)
			var/datum/E = handle_get(handle)
			if(QDELETED(E))
				continue
			var/list/per = batch[handle]
			var/list/counts = deliveries[E]
			if(!counts)
				counts = list()
				deliveries[E] = counts
			for(var/target in per)
				var/count = (counts[target] || 0) + 1
				counts[target] = count
				if(count > RX_DRAIN_PASSES)
					if(!quarantined[target] || !(E in quarantined[target]))
						LAZYADD(quarantined[target], E)
						rx_drain_report_loop(E, target)
					continue
				var/list/keys = per[target]
				try
					if(istype(target, /datum/reaction))
						var/datum/reaction/R = target
						// at_most: inside its window the keys are held for one delivery when it ends.
						if(R.at_most && !rx_at_most_admit(E, R, keys))
							continue
						var/attr_start = TICK_USAGE
						var/reaction_ledger = km_ledger_enter(KM_CAT_REACTION, E.type, R.handler)
						rx_call_reaction(E, R, keys)
						km_ledger_leave(reaction_ledger)
						attr.note(KA_KIND_REACTION, KM_SYS_APPEARANCE, E.type, R.handler, TICK_USAGE_TO_MS(attr_start))
					else
						var/datum/rx_listener/L = target
						if(L.source_slot && L.listener_slot && !QDELETED(L.listener()))
							var/attr_start = TICK_USAGE
							var/observer_ledger = km_ledger_enter(KM_CAT_REACTION, L.listener().type, L.handler)
							rx_call(L.listener(), L.handler, E, keys)
							km_ledger_leave(observer_ledger)
							attr.note(KA_KIND_REACTION, KM_SYS_APPEARANCE, L.listener().type, L.handler, TICK_USAGE_TO_MS(attr_start))
				catch(var/exception/e)
					report_caught_exception(e, "rx_drain: [E.type]")

/// A change reaction of `E` kept re-queueing itself past RX_DRAIN_PASSES deliveries in one drain: names the pair (the rest
/// of the drain carries on without it).
/proc/rx_drain_report_loop(datum/E, target) as null
	var/handler = istype(target, /datum/reaction) ? "[target:handler]" : "observer [target:handler]"
	var/message = "rx_drain: [E.type] [handler] still queued after [RX_DRAIN_PASSES] deliveries in one drain (a handler keeps changing what it reads?): quarantined for this drain, other holders carry on"
	if(GLOB.rx_drain_loop_expected)
		log_runtime(message)
	else
		stack_trace(message)

/// Set by a test that provokes the loop on purpose.
GLOBAL_VAR_INIT(rx_drain_loop_expected, FALSE) //: num|null

/**
 * on_change(at_most =): TRUE when `R` may deliver to `E` now (its window since the last delivery is over), and then
 * `keys` also carries what was held. Otherwise the keys are held and one keyed timer delivers them, together, when
 * the window ends. Time is the scheduler's (world time; a test scheduler's injected time).
 */
/proc/rx_at_most_admit(datum/E, datum/reaction/R, list/keys /*: list(text) */) as num
	var/datum/rx_state/S = rx_of(E)
	var/now = time_scheduler().now()
	var/sig = R.sig
	var/last = S.at_most_last?[sig]
	if(!isnull(last) && now < last + R.at_most)
		var/list/held /*: list(/datum|num|path|text) */ = S.at_most_held?[sig]
		if(!held)
			held = list()
			LAZYSET(S.at_most_held, sig, held)
		held |= keys
		var/timer_key = "at_most:[sig]"
		if(!after_pending(E, timer_key))
			// World time (a stasis pause must not hold a presentation refresh back); the holder is found by ref when
			// it fires, so the timer keeps nothing alive.
			after(E, last + R.at_most - now, TYPE_PROC_REF(/datum, rx_at_most_release), key = timer_key, clock = CLOCK_WORLD, with = list(sig))
		return FALSE
	LAZYSET(S.at_most_last, sig, now)
	var/list/held /*: list(/datum|num|path|text) */ = S.at_most_held?[sig]
	if(held)
		// The window ended before its timer ran: this delivery takes what it held.
		keys |= held
		if(S.at_most_held)
			S.at_most_held -= sig
		if(!length(S.at_most_held))
			S.at_most_held = null
		cancel_after(E, "at_most:[sig]")
	return TRUE

/// An at_most window ended: what it held is queued for the next drain (the window is open again).
/datum/proc/rx_at_most_release(sig) as null
	if(QDELETED(src))
		return
	var/datum/rx_state/S = rx
	var/list/held = S?.at_most_held?[sig]
	if(!held)
		return
	if(S.at_most_held)
		S.at_most_held -= sig
	if(!length(S.at_most_held))
		S.at_most_held = null
	if(S.at_most_last)
		S.at_most_last -= sig
	var/datum/rx_table/T = rx_table_of(src)
	var/datum/reaction/R = T?.at_most_by_sig?[sig]
	if(!R)
		return
	for(var/key in held)
		rx_pend(src, R, key)

// ---------------------------------------------------------------- band crossings

/// The band of `value` among ascending `bands`: 0 below the first threshold, n at or above the n-th.
/proc/rx_band_of(value, list/bands /*: list(num) */) as num
	. = 0
	if(!isnum(value))
		return
	for(var/threshold in bands)
		if(value >= threshold)
			.++
		else
			break

/// Re-evaluates an on_cross read of `E` (a static reaction, or the observer `L`'s) after it changed.
/proc/rx_cross_check(datum/E, datum/reaction/R, datum/rx_listener/L) as null
	var/key = R.key
	if(!(key in E.vars))
		return
	var/band = rx_band_of(E.get_var_by_name(key), R.bands)
	rx_crossed(E, R, band, L)

/**
 * `E`'s read of the on_cross reaction `R` is now in `band` (the Rust frame's CROSSED lands here too, with
 * the band the native watch reports). Delivers handler(band, previous) when the band differs from the last
 * one seen; urgent crossings are requested from the kernel (work.dm), others run at the next drain.
 */
/proc/rx_crossed(datum/E, datum/reaction/R, band as num, datum/rx_listener/L) as null
	var/datum/rx_state/S = rx_of(E)
	var/bands_key = "[R.sig]"
	if(!S.bands)
		S.bands = list()
	var/previous = S.bands[bands_key]
	if(isnull(previous))
		S.bands[bands_key] = band // the first sight is a baseline, not a crossing
		return
	if(previous == band)
		return
	S.bands[bands_key] = band
	if(R.urgent)
		// A static urgent reaction is a work item: kernel_urgent() dedups it per holder and the kernel's U phase runs it.
		if(L || !rx_request_cross(E, R, band, previous))
			rx_deliver_cross(E, R, band, previous, L)
	else
		var/list/queued_row /*: list(/datum/reaction|/datum/rx_listener|null|num|text) */ = list(handle_of(E), R, band, previous, L)
		LAZYADD(GLOB.rx_cross_jobs, list(queued_row))

/// Non-urgent crossings waiting for the drain, in the order they happened (never coalesced): (holder handle, reaction, band, previous, listener).
GLOBAL_LIST_EMPTY(rx_cross_jobs) //: list(list(/datum/reaction|/datum/rx_listener|null|num|text))

/proc/rx_deliver_cross(datum/E, datum/reaction/R, band as num, previous as num, datum/rx_listener/L) as null
	if(QDELETED(E))
		return
	if(L)
		if(L.source_slot && L.listener_slot && !QDELETED(L.listener()))
			rx_call_band(L.listener(), L.handler, E, band, previous)
		return
	var/started = TICK_USAGE
	rx_call_reaction_band(E, R, band, previous)
	R.work?.account(TICK_USAGE_TO_MS(started))

// ---------------------------------------------------------------- operations

/// The reactions of `list_a` and (typed) `list_b` that match an op of `key` on capability `cap_type`.
/proc/rx_op_matches(list/keyed /*: list(text = list(/datum/reaction)) */, list/typed /*: list(/datum/reaction) */, key as text, cap_type /*: path */) as /list /*returns: list(/datum/reaction)*/
	. = list()
	if(key && keyed[key])
		. += keyed[key]
	if(cap_type)
		for(var/datum/reaction/R as anything in typed)
			if(ispath(cap_type, R.key))
				. += R

/**
 * Before an operation commits: runs the holder's before_op reactions for `key` (and for `cap_type` and its
 * ancestors), then observers'. Returns the first non-null return (a reason), which vetoes; null lets it
 * proceed. `ctx` is the operation context handed to each handler.
 */
/proc/rx_before_op(datum/D, key as text, cap_type /*: path */, ctx /*: /datum/guard_ctx */) /*returns: msg|/datum/msg|num|null*/
	var/datum/rx_table/T = rx_table_of(D)
	if(T)
		for(var/datum/reaction/R as anything in rx_op_matches(T.before_keyed, T.before_typed, key, cap_type))
			var/veto = rx_call_reaction(D, R, ctx)
			if(!isnull(veto))
				return veto
	for(var/datum/rx_listener/L as anything in D.rx?.listeners?.Copy())
		var/datum/reaction/R = L.trigger
		if(R.kind == RXN_BEFORE_OP && rx_op_listener_matches(R, key, cap_type) && L.listener() && !QDELETED(L.listener()))
			var/veto = rx_call(L.listener(), L.handler, D, ctx)
			if(!isnull(veto))
				return veto
	return null

/// After an operation committed: runs the holder's after_op reactions, then observers'.
/proc/rx_after_op(datum/D, key as text, cap_type /*: path */, ctx as text) as null
	var/datum/rx_table/T = rx_table_of(D)
	if(T)
		for(var/datum/reaction/R as anything in rx_op_matches(T.after_keyed, T.after_typed, key, cap_type))
			rx_call_reaction(D, R, ctx)
	for(var/datum/rx_listener/L as anything in D.rx?.listeners?.Copy())
		var/datum/reaction/R = L.trigger
		if(R.kind == RXN_AFTER_OP && rx_op_listener_matches(R, key, cap_type) && L.listener() && !QDELETED(L.listener()))
			rx_call(L.listener(), L.handler, D, ctx)

/proc/rx_op_listener_matches(datum/reaction/R, key as text, cap_type /*: path|null */) as num
	if(ispath(R.key))
		return !!cap_type && ispath(cap_type, R.key)
	return R.key == key

// ---------------------------------------------------------------- notices

/**
 * An occurrence: something that happened once and must be heard in order (a door opened, a shot hit), as
 * opposed to a state that is. Pooled (code/engine/state/pool.dm): notice_take() takes a released one, and it is
 * released after its delivery, so handlers must not keep it. Fields go back to their initial values on release;
 * subtypes name their fields and override fill() (and reset() for what a field cannot express).
 */
/datum/notice
	/// The arguments PUBLISH passed (the default fill()). A notice is an act context (code/engine/actions/notices.dm), whose `source` is the
	/// publisher for the legacy handlers and the activation's source for the hooks.
	var/list/data //: nested(text|num|path|/datum|/client|/file|/icon|null)
	/// A read-back notice (a request the handlers answer): the sender reads, after PUBLISH returns, what the handlers wrote into it (examine
	/// lines, a shield's scaled amount, post-change callbacks). Delivery is synchronous, so the sender always reads the answers; the flag is what the
	/// read_back lint looks for on every notice a handler writes into.
	var/read_back = FALSE as num

/// Sets the notice up from PUBLISH's arguments.
/datum/notice/proc/fill(...) as null
	data = args.Copy()

/// TRUE when a static reaction of E's type, or an observer of E, wants notices of `type`.
/proc/rx_wants_notice(datum/E, type /*: path */) as num
	var/list/dynamic /*: list(path = num) */ = E.rx?.notice_types
	if(dynamic)
		for(var/wanted in dynamic)
			if(ispath(type, wanted))
				return TRUE
	var/datum/rx_table/T /*: /datum/rx_table|num */ = GLOB.rx_tables?[E.type]
	if(isnull(T))
		T = rx_table_build(E)
	if(!T || !length(T.notices))
		return FALSE
	var/cached = T.notice_cache[type]
	if(isnull(cached))
		cached = FALSE
		for(var/datum/reaction/R as anything in T.notices)
			if(ispath(type, R.key))
				cached = TRUE
				break
		T.notice_cache[type] = cached
	return cached

/// The legacy half of a delivery: E's on_notice() reactions and observers, without releasing N.
/proc/rx_deliver_notice_to(datum/E, datum/notice/N) as null
	if(!QDELETED(E))
		var/datum/rx_table/T = rx_table_of(E)
		if(T)
			for(var/datum/reaction/R as anything in T.notices)
				if(!istype(N, R.key))
					continue
				var/started = TICK_USAGE
				MOVE_COST_BEGIN(reaction_started)
				var/faulted = FALSE
				try
					rx_call_reaction(E, R, N)
				catch(var/exception/e)
					faulted = TRUE
					report_caught_exception(e, "notice [N.type] handler [R.handler] on [E.type]")
				move_cost_listener(reaction_started, "reaction", N.type, R.handler, E)
				R.work?.account(TICK_USAGE_TO_MS(started), faulted) // per-reaction cost; delivery stays synchronous and in order
		for(var/datum/rx_listener/L as anything in E.rx?.listeners?.Copy())
			var/datum/reaction/R = L.trigger
			if(R.kind != RXN_NOTICE || !istype(N, R.key) || !L.listener() || QDELETED(L.listener()))
				continue
			MOVE_COST_BEGIN(observer_started)
			try
				rx_call(L.listener(), L.handler, E, N)
			catch(var/exception/e2)
				report_caught_exception(e2, "notice [N.type] observer [L.handler] on [L.listener().type]")
			move_cost_listener(observer_started, "observer", N.type, L.handler, L.listener())
