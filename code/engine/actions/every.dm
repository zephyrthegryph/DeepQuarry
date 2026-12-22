// every() of a capability (doc/rewrite/final_api.html, section 10 "Hooks and events", section 16.9; section 19 "E4").
//
//	every(1 SECOND, then(CAP_PROC(drain_energy)))      // in a capability's entries(): runs while the activation lives
//
// A capability's every() is periodic work an ACTIVATION owns. It is applied by the entry engine below when the activation attaches, runs on the
// holder's own clock (so stasis pauses it), and ends with the activation by the one teardown path: a revoked activation is dead at once, so a
// handler that revokes its own activation (the phased drain ending the shift) finishes, and nothing of it ever runs again.
//
// The handler is x(datum/act/A) with the timer context (A.holder the holder, A.cap, A.activation, A.source, A.dt the interval in deciseconds).
// A shadowed activation (a BEST or UNIQUE stack where another activation runs) keeps its clock and skips its handler, so it resumes the moment
// it wins. The system forms of every() (a /datum/system's work items, code/engine/actions/reactions.dm) keep their own shape.

/// every(interval, then(...) | parts..., when = cond, phase =, lane =, members =): one entry. `interval` is deciseconds of the holder's clock, or a PROC_REF of a holder proc
/// x(datum/act/A) answering them, asked again before every run (a flicker that waits a random while). It takes parts only: a system's kernel work
/// item (handler(dt), STEP_YIELD, budget, `after` edges) is work_every(interval, PROC_REF(x), ...) in its reactions() (reactions.dm), a different engine.
/proc/every(interval as num|text, p1 /*: /datum/entry|list(/datum/entry) */, p2 /*: /datum/entry|list(/datum/entry) */, p3 /*: /datum/entry|list(/datum/entry) */, p4 /*: /datum/entry|list(/datum/entry) */, when /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */ = null, members /*: path */ = null, phase = null as num, lane = null as num, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	if(!istype(p1, /datum/entry) && !islist(p1))
		declare_report("every(): give it parts (every(interval, then(PROC_REF(x)))), got [isnull(p1) ? "null" : "[p1]"]; a system's kernel work item is work_every(interval, PROC_REF(x), ...)")
		return null
	if(!(istext(interval) && length(interval)) && (!isnum(interval) || interval <= 0))
		declare_report("every(): the interval must be a positive number of deciseconds or a PROC_REF, got [isnull(interval) ? "null" : "[interval]"]")
		return null
	if(!isnull(phase) && !(phase in list(KERNEL_PHASE_K, KERNEL_PHASE_S, KERNEL_PHASE_N, KERNEL_PHASE_D, KERNEL_PHASE_P, KERNEL_PHASE_R, KERNEL_PHASE_G)))
		declare_report("every(): phase [phase] is not a periodic kernel phase")
		return null
	if(!isnull(lane) && !(lane in list(LANE_URGENT, LANE_SIMULATION, LANE_DERIVED, LANE_PRESENTATION, LANE_BACKGROUND, LANE_WORLD)))
		declare_report("every(): lane [lane] is not a kernel lane")
		return null
	return entry_make(ENTRY_EVERY, null, list("interval" = interval, "when" = cond_with_proc(when, when_proc), "members" = members, "phase" = phase, "lane" = lane), entry_flatten(list(p1, p2, p3, p4)))

/datum/entry_engine/every
	kind = ENTRY_EVERY

/datum/entry_engine/every/validate(datum/activation/A, datum/entry/E)
	if(E.args["members"] && A && !istype(A.holder(), /datum/system))
		return "every(members =): only a system may sweep members"
	if(!length(E.children))
		return "every() has no parts: give it then(CAP_PROC(x))"
	return null

/datum/entry_engine/every/apply(datum/activation/A, datum/entry/E, datum/centry/C)
	activation_every_arm(A, E)
	// A gate built only of published state (stats, capability keys, tracked vars) parks the every() while it is false, as a type-level one does:
	// its wake is an ENTER hook of the gate on the same activation.
	if(activation_every_parkable(A, E))
		entry_engine_for(ENTRY_ON_CHANGE).apply(A, activation_every_wake_entry(E), C)
	return TRUE

/datum/entry_engine/every/remove(datum/activation/A, datum/entry/E)
	var/datum/holder = A.holder()
	if(holder && !QDELETED(holder))
		cancel_after(holder, activation_every_key(A, E))
	if(activation_every_parkable(A, E))
		entry_engine_for(ENTRY_ON_CHANGE).remove(A, activation_every_wake_entry(E))
	LAZYREMOVE(A.every_parked, E.sig)

/// The timer key of one every() of one activation.
/proc/activation_every_key(datum/activation/A, datum/entry/E) as text
	return "every:[A.serial]:[copytext(md5(E.sig), 1, 9)]"

/// The deciseconds to the next run of an every() on `holder`: its interval, or what the holder proc the interval names answers now (never below one
/// decisecond). The proc gets a real timer context (A is the activation, null for a type-level every()), like a handler. A runtime in it is logged and
/// the every() keeps running on a one second fallback: one fault must not end the every() for the instance's life.
PROC_SUMMARY(/proc/every_interval) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/every_interval(datum/holder, datum/entry/E, datum/activation/A = null) as num
	var/interval = E.args["interval"]
	if(!istext(interval))
		return interval
	var/datum/act/timer/T = every_context(holder, A, 0)
	var/answer = 1 SECOND
	try
		answer = call_named(holder, interval, T)
	catch(var/exception/fault)
		report_caught_exception(fault, "every() interval [interval] on [holder.type]; re-armed on the fallback")
		answer = 1 SECOND
	T.release()
	return isnum(answer) ? max(1, answer) : 1

/// Does the `when =` condition `cond` of an every() on `holder` hold? A runtime in it is logged and counts as "does not hold" this run (the next run is
/// still armed by the caller).
/// every_gate_faulted() says whether the last call hit a runtime: a gate that threw keeps polling instead of parking (nothing would wake it).
GLOBAL_VAR_INIT(every_gate_faulted, FALSE) //: num|null

/proc/every_gate_holds(datum/holder, cond /*: num|text|/proc|list(text|num|/proc) */, what /*: path|text */) as num
	var/held = FALSE
	GLOB.every_gate_faulted = FALSE
	try
		held = !!change_condition(holder, cond)
	catch(var/exception/fault)
		GLOB.every_gate_faulted = TRUE
		report_caught_exception(fault, "every() gate of [what] on [holder.type]; skipped this run")
	return held

/// The pooled timer context of one every() run: holder, the activation (null for a type-level every()), its source and the interval.
/proc/every_context(datum/holder, datum/activation/A, dt as num) as /datum/act/timer
	var/datum/act/timer/T = take(/datum/act/timer)
	T.holder = holder // ALLOW(ownership): a pooled context holds its entities for one trigger and is reset on release
	T.cap = A?.def
	T.activation = A // ALLOW(ownership): a pooled context holds its entities for one trigger and is reset on release
	T.source = A ? A.source_entity() : holder // ALLOW(ownership): a pooled context holds its entities for one trigger and is reset on release
	T.dt = dt
	return T

/// Arms the next run, an interval from now on the holder's clock.
/proc/activation_every_arm(datum/activation/A, datum/entry/E) as null
	var/datum/holder = A.holder()
	if(!holder || QDELETED(holder) || A.dead)
		return
	after(holder, every_interval(holder, E, A), GLOBAL_PROC_REF(activation_every_fire), key = activation_every_key(A, E), with = list(A, E), keeps_dead = TRUE)

/// One run of an every(): the handler (unless the activation is shadowed or its when fails), then the next arming unless the handler ended the activation.
/proc/activation_every_fire(datum/activation/A, datum/entry/E, dispatched = FALSE as num) as null
	if(!A || !E || A.dead)
		return
	var/datum/holder = A.holder()
	if(!holder || QDELETED(holder))
		return
	GLOB.km_attr_a = holder.type // attribution: the declared every(), not the dispatcher
	GLOB.km_attr_entry = E
	if(!dispatched && every_dispatch_needed(E))
		every_dispatch_queue(E, GLOBAL_PROC_REF(activation_every_fire), list(A, E, TRUE))
		GLOB.timer_fire_quiet = TRUE // only queued: the run redraws through what it writes
		return
	var/gated = A.runs
	var/cond = E.args["when"]
	GLOB.every_gate_faulted = FALSE
	if(gated && !isnull(cond))
		gated = every_gate_holds(holder, cond, A.def.key)
	if(!gated)
		GLOB.timer_fire_quiet = TRUE // a skipped run changed nothing of the holder's
	if(!gated && A.runs && !GLOB.every_gate_faulted && activation_every_parkable(A, E))
		LAZYOR(A.every_parked, E.sig) // parked: no timer until its gate publishes true (activation_every_wake())
		GLOB.every_activation_parks.n++
		return
	if(gated)
		GLOB.every_activation_runs.n++
	if(gated && E.args["members"])
		every_members_start(holder, A, E)
		return
	if(gated)
		var/datum/act/timer/T = every_context(holder, A, isnum(E.args["interval"]) ? E.args["interval"] : 0)
		var/depth = GLOB.act_depth
		try
			every_run_parts(T, E)
		catch(var/exception/fault)
			report_caught_exception(fault, "every() of [A.def.key] on [holder.type]")
		GLOB.act_depth = depth
		T.release()
	if(!A.dead)
		activation_every_arm(A, E)

/// Activation every() runs (its handler ran) and parks since boot: what a test reads to see work stop while its gate is false.
GLOBAL_COUNTER(every_activation_runs)
GLOBAL_COUNTER(every_activation_parks)

/datum/activation
	/// The signatures of the every() entries of this activation parked behind their false `when =` (no timer is pending for them).
	var/list/every_parked //: list(text)

/// TRUE when the every() `E` of activation `A` can park: its `when =` is built only of state whose every write publishes (a stat, a capability
/// key, a tracked var of the holder, or a tree of those). The answer is per holder type and entry.
/proc/activation_every_parkable(datum/activation/A, datum/entry/E) as num
	var/cond = E.args["when"]
	if(isnull(cond) || !A.holder())
		return FALSE
	var/static/list/known /*: list(text = num) */ = list()
	var/id = "[A.holder().type]|[E.sig]"
	if(isnull(known[id]))
		known[id] = activation_every_cond_published(A.holder(), cond) ? TRUE : FALSE
	return known[id]

/// type_every_cond_tracked() (which takes capability keys too: key_set() publishes every change of one, capability_key_changed()).
/proc/activation_every_cond_published(datum/holder, cond /*: num|text|/proc|list(text|num|/proc) */) as num|text
	if(islist(cond))
		var/list/tree = cond
		if(length(tree) < 2)
			return FALSE
		for(var/i in 2 to length(tree))
			if(!activation_every_cond_published(holder, tree[i]))
				return FALSE
		return TRUE
	return type_every_cond_tracked(holder, cond)

/// The ENTER hook of a parkable activation every()'s gate, which wakes it. One flyweight per every() entry.
/proc/activation_every_wake_entry(datum/entry/E) as /datum/entry
	var/static/list/made /*: list(text = /datum/entry) */ = list()
	var/datum/entry/known = made[E.sig]
	if(!known)
		known = entry_make(ENTRY_ON_CHANGE, null, list("cond" = E.args["when"], "edge" = ENTER), list(then(GLOBAL_PROC_REF(activation_every_wake))))
		made[E.sig] = known
	return known

/// The gate of a parked activation every() became true: each of the activation's parked entries whose gate holds is armed an interval from now.
/proc/activation_every_wake(datum/act/A) as null
	var/datum/activation/act = A.activation
	if(!act || act.dead || !length(act.every_parked))
		return
	var/datum/holder = act.holder()
	if(!holder || QDELETED(holder))
		return
	for(var/list/pair as anything in act.applied)
		var/datum/entry/E = pair[1]
		if(E.kind != ENTRY_EVERY || !(E.sig in act.every_parked))
			continue
		if(!every_gate_holds(holder, E.args["when"], act.def.key))
			continue
		if(act.every_parked)
			act.every_parked -= E.sig
		activation_every_arm(act, E)
	if(!length(act.every_parked))
		act.every_parked = null

// ---- type-level every() ----
//
//	CAPABILITIES(/obj/machinery/x, every(5 SECONDS, then(PROC_REF(tick)), when = "on"))      // work the TYPE owns: runs while the instance lives
//
// An every() written in a type's own CAPABILITIES list (not in a capability's entries()) is armed when the instance initializes (engine_holder_init())
// and runs on the instance's own clock until it is deleted (the entity's timers die with it). Its handler is the same x(datum/act/timer/A) with the holder
// the instance, A.cap and A.activation null, A.source the instance and A.dt the interval. The `when =` argument and any enclosing when() block gate
// each run; a gated run is skipped and the next one still armed, so the work resumes the moment the gate holds again.

/datum/rx_state
	/// The type-level every() entries (by their number among the type's) parked because their `when =` is false: nothing is scheduled for them.
	var/list/every_parked //: list(num)
	/// TRUE while an every_hop_watch follows the relation hops ("host.stat") the parked gates read (GLOB.every_hop_watches).
	var/every_hop_on = FALSE as num

/// Arms the type-level every() entries of `holder`, an interval from now on its clock. One whose `when =` is false now parks instead (see below).
/proc/type_every_arm(datum/holder, datum/type_table/T) as null
	var/index = 0
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_EVERY))
		if(!isnull(C.owner))
			// A capability's: its activation arms it. A type-declared activation is lazy (a state key write makes it), so one with no state key has nothing that
			// would ever make it: it attaches here, or its every() silently never runs (the runs_on_cell drain did not).
			var/datum/capability/def = every_keyless_capability(T, C)
			if(def && !activation_find(holder, def.key, holder))
				activation_attach(holder, def, holder, null, SCOPE_TYPE, null, null)
			continue
		index++
		if(type_every_parkable(holder, C) && !type_every_gate(holder, C))
			type_every_park(holder, index)
			continue
		type_every_schedule(holder, C, index, TRUE)

/// The capability that owns the every() `C`, when it declares no state key (nothing but arming would ever make its type-level activation); else null.
/proc/every_keyless_capability(datum/type_table/T, datum/centry/C) as /datum/capability
	var/datum/capability/def = T.caps?[C.owner]
	if(!def)
		return null
	if(!GLOB.cap_keys_built)
		cap_keys_build()
	return length(GLOB.cap_key_defs["[def.cap_id]"]) ? null : def

/// The first delay of a type-level every() of `interval`, spread: map load arms a type's instances on one tick and an exact interval would make them all
/// run on one tick for the rest of the round (the burst ticks of an idle station). Intervals under TYPE_EVERY_PHASE_MIN are left alone. The phase
/// comes from a golden-ratio sequence (an even spread, no random stream used); the run after the first keeps the interval, so the offset stays.
/proc/type_every_phase(interval as num) as num
	if(interval < TYPE_EVERY_PHASE_MIN)
		return interval
	var/static/phase = 0
	phase += 0.6180339887
	phase -= round(phase)
	return max(1 TICKS, round(interval * (TYPE_EVERY_PHASE_FLOOR + (1 - TYPE_EVERY_PHASE_FLOOR) * phase), 1 TICKS))

/proc/type_every_schedule(datum/holder, datum/centry/C, index as num, phased = FALSE as num) as null
	var/datum/entry/E = C.item
	var/delay = every_interval(holder, E)
	if(phased)
		delay = type_every_phase(delay)
	after(holder, delay, GLOBAL_PROC_REF(type_every_fire), key = "every:type:[index]", with = list(holder, C, index), keeps_dead = TRUE)

/// TRUE when the type-level every() `C` is held by its own `when =` alone (no enclosing when() block) and that condition is built only of tracked vars of the
/// holder (nameof(var), not/all_of/any_of of those): every write of such a var publishes, so the every() PARKS while the condition is false (no timer
/// runs at all) and wakes when it publishes true (doc section 3, section 7). Any other gate (a block, a proc, a stat, a relation hop: something a write might not
/// announce) keeps the polling form: the timer runs and a gated run is skipped.
/proc/type_every_parkable(datum/holder, datum/centry/C) as num
	var/datum/entry/E = C.item
	var/cond = E.args["when"]
	if(isnull(cond) || length(C.whens))
		return FALSE
	var/static/list/known /*: list(text = num) */ = list()
	var/id = "[holder.type]|[E.sig]"
	if(isnull(known[id]))
		known[id] = type_every_cond_tracked(holder, cond) ? TRUE : FALSE
	return known[id]

/// Is `cond` a tracked var, a proc whose generated reads are all of the holder's own tracked vars, or a declared relation var (ref_one/ref_many/owns/link: rel_set() and the framework's clears publish its key) of `holder`, or a stat id (STAT_RELEVANCE), or a not/all_of/any_of tree of them?
/proc/type_every_cond_tracked(datum/holder, cond /*: num|text|/proc|list(text|num|/proc) */) as num|text
	if(islist(cond))
		var/list/tree = cond
		if(length(tree) < 2)
			return FALSE
		for(var/i in 2 to length(tree))
			if(!type_every_cond_tracked(holder, tree[i]))
				return FALSE
		return TRUE
	if(isnum(cond))
		// A stat: every write of it publishes to a reader (the wake hook is one). A capability key (OCCUPANT_POD_OCCUPIED): key_set() publishes
		// every change of one (capability_key_changed()), so an empty sleeper's every() parks instead of polling every two seconds.
		return cond >= STAT_ID_BASE
	if(!istext(cond))
		return FALSE
	if(cond in holder.vars)
		return hascall(holder, "__setter_[cond]") || rel_kind(holder, cond)
	// A gate proc of the holder: it parks on the generated reads of its body (the reads lint, sem/reads unknown_read, rejects an untracked read).
	// A read through a relation hop ("host.stat") is followed by the every_hop_watch (the first hop is a declared relation of the holder).
	var/list/reads = stat_generated_reads(holder, cond)
	if(!length(reads))
		return FALSE
	for(var/read in reads)
		if(findtext(read, ":"))
			return FALSE
		var/dot = findtext(read, ".")
		if(dot && !rel_kind(holder, copytext(read, 1, dot)))
			return FALSE
	return TRUE

/// Does the `when =` of the every() `C` hold on the holder now?
/proc/type_every_gate(datum/holder, datum/centry/C) as num
	var/datum/entry/E = C.item
	var/cond = E.args["when"]
	if(!op_whens_hold(holder, C.whens))
		return FALSE
	return isnull(cond) || !!change_condition(holder, cond)

/// Parks the every() number `index` of `holder`: nothing is scheduled until type_every_wake() finds its condition true.
/proc/type_every_park(datum/holder, index as num) as null
	var/datum/rx_state/S = rx_of(holder)
	LAZYOR(S.every_parked, index)
	every_hop_ensure(holder)

/// TRUE while a type-level every() of `holder` has a run scheduled (it is armed, not parked behind its `when =`): the readable state that
/// replaces the old periodic-lane query.
/proc/every_running(datum/holder) as num
	var/index = 0
	for(var/datum/centry/C as anything in compiled_entries(table_of(holder), ENTRY_EVERY))
		if(!isnull(C.owner))
			continue
		index++
		if(after_pending(holder, "every:type:[index]"))
			return TRUE
	return FALSE

/// The wake of every parked every(): the synthesized on_change hook of an every() with `when =` runs this when the condition becomes true. Each parked
/// every() whose condition holds now is armed an interval from now.
/proc/type_every_wake(datum/act/A) as null
	type_every_wake_holder(A.holder)

/proc/type_every_wake_holder(datum/holder) as null
	if(!holder || QDELETED(holder))
		return
	var/datum/rx_state/S = holder.rx
	if(!length(S?.every_parked))
		return
	var/index = 0
	for(var/datum/centry/C as anything in compiled_entries(table_of(holder), ENTRY_EVERY))
		if(!isnull(C.owner))
			continue
		index++
		if(!(index in S.every_parked) || !type_every_gate(holder, C))
			continue
		if(S.every_parked)
			S.every_parked -= index
		type_every_schedule(holder, C, index)
	if(!length(S.every_parked))
		S.every_parked = null

/// The change hook that wakes a parked every(): ENTER of its `when =`, running type_every_wake(). Built once per every() entry (hooks.dm asks for it).
/proc/type_every_wake_entry(datum/entry/E) as /datum/entry
	var/static/list/made /*: list(text = /datum/entry) */ = list()
	var/datum/entry/known = made[E.sig]
	if(!known)
		known = entry_make(ENTRY_ON_CHANGE, null, list("cond" = E.args["when"], "edge" = ENTER), list(then(GLOBAL_PROC_REF(type_every_wake))))
		made[E.sig] = known
	return known

/// One run of a type-level every(): the handler unless the gate fails, then the next arming. A parkable every() whose gate fails parks instead of re-arming.
/proc/type_every_fire(datum/holder, datum/centry/C, index as num, dispatched = FALSE as num) as null
	if(!holder || QDELETED(holder) || !C)
		return
	var/datum/entry/E = C.item
	GLOB.km_attr_a = holder.type // attribution: the declared every(), not the dispatcher
	GLOB.km_attr_entry = E
	if(!dispatched && every_dispatch_needed(E))
		every_dispatch_queue(E, GLOBAL_PROC_REF(type_every_fire), list(holder, C, index, TRUE))
		GLOB.timer_fire_quiet = TRUE // only queued: the run redraws through what it writes
		return
	var/gated = FALSE
	try
		gated = op_whens_hold(holder, C.whens)
	catch(var/exception/when_fault)
		report_caught_exception(when_fault, "every() when() block on [holder.type]; skipped this run")
	GLOB.every_gate_faulted = FALSE
	var/cond = E.args["when"]
	if(gated && !isnull(cond))
		gated = every_gate_holds(holder, cond, "type every()")
	if(!gated)
		GLOB.timer_fire_quiet = TRUE // a skipped (or parked) run changed nothing of the holder's
	if(!gated && !GLOB.every_gate_faulted && type_every_parkable(holder, C))
		type_every_park(holder, index)
		return
	if(gated && E.args["members"])
		every_members_start(holder, null, E, C, index)
		return
	if(gated)
		var/datum/act/timer/T = every_context(holder, null, isnum(E.args["interval"]) ? E.args["interval"] : 0)
		var/depth = GLOB.act_depth
		try
			every_run_parts(T, E)
		catch(var/exception/fault)
			report_caught_exception(fault, "type every() on [holder.type]")
		GLOB.act_depth = depth
		T.release()
	if(!QDELETED(holder))
		type_every_schedule(holder, C, index)

/// A memberless run still uses the same immediate hook protocol.
/proc/every_run_parts(datum/act/timer/T, datum/entry/E) as num
	return hook_run_parts(null, T, E.children)

/// One snapshot per interval, weakly naming its members. The next interval is
/// armed only when this sweep closes: yielding cannot build a periodic backlog.
/proc/every_members_start(datum/holder, datum/activation/A, datum/entry/E, datum/centry/C = null, index = null as num) as null
	if(!istype(holder, /datum/system))
		CRASH("every(members =): [holder.type] is not a system")
	var/list/snapshot /*: list(null|num|text) */ = list()
	for(var/datum/member as anything in members_of(E.args["members"]))
		var/handle = handle_of(member)
		if(handle)
			snapshot += handle
	every_members_queue(holder, A, E, C, index, snapshot, 1)

/// Capture the five entity/context parameters, then append the already-weak
/// snapshot without repeatedly scanning it through capture_args().
/proc/every_members_queue(datum/holder, datum/activation/A, datum/entry/E, datum/centry/C, index as num, list/snapshot /*: list(null|num|text) */, cursor as num) as null
	var/list/captured = capture_args(list(holder, A, E, C, index), TRUE)
	if(!captured)
		return
	var/list/arguments = captured[1]
	arguments += list(snapshot, cursor)
	var/datum/system/S = holder
	every_dispatch_captured(E, GLOBAL_PROC_REF(every_members_fire), captured, S.phase)

/// One member per queued continuation. The kernel work store yields between
/// continuations, retaining this snapshot and cursor until the budget returns.
/proc/every_members_fire(datum/holder, datum/activation/A, datum/entry/E, datum/centry/C, index as num, list/snapshot, cursor as num) as null
	if(!holder || QDELETED(holder) || !E || (!A && !C) || A?.dead)
		return
	var/gated = FALSE
	try
		gated = A ? A.runs : type_every_gate(holder, C)
	catch(var/exception/gate_fault)
		report_caught_exception(gate_fault, "every() member sweep gate on [holder.type]")
	if(A && gated && !isnull(E.args["when"]))
		gated = every_gate_holds(holder, E.args["when"], A.def.key)
	if(!gated)
		if(C && type_every_parkable(holder, C))
			type_every_park(holder, index)
		else if(A)
			activation_every_arm(A, E)
		else
			type_every_schedule(holder, C, index)
		return
	if(cursor <= length(snapshot))
		var/datum/member = handle_get(snapshot[cursor])
		if(member && !QDELETED(member) && member_is(E.args["members"], member))
			var/datum/act/timer/T = every_context(holder, A, isnum(E.args["interval"]) ? E.args["interval"] : 0)
			T.set_member_target(member)
			var/depth = GLOB.act_depth
			try
				hook_run_parts(null, T, E.children)
			catch(var/exception/fault)
				report_caught_exception(fault, "every() member sweep on [holder.type]")
			GLOB.act_depth = depth
			T.set_member_target(null)
			T.release()
		if(QDELETED(holder) || A?.dead)
			return
		every_members_queue(holder, A, E, C, index, snapshot, cursor + 1)
		return
	if(A)
		activation_every_arm(A, E)
	else
		type_every_schedule(holder, C, index)

// ---- hop gates: a parked every() whose gate reads through a relation ("host.stat") ----
//
// The wake hook of a parked every() subscribes to the gate's own tracked vars. A read through a relation hop belongs to another entity, so one
// /datum/every_hop_watch per holder subscribes to (holder, relation) and (relation target, remote var) for every hop the holder's gates read, through the
// same dynamic-reader count and watch index (GLOB.op_watchers, op_reads_changed()) a waiting op uses. When the relation retargets it publishes, the watch
// re-subscribes to the new target, and every parked every() whose gate now holds is woken.

GLOBAL_LIST_EMPTY(every_hop_watches) //: list(text = /datum/every_hop_watch)

/datum/every_hop_watch
	/// The holder (a relation view: cleared if it dies).
	var/datum/holder
	/// The dotted gate reads ("host.stat") of the holder's type-level every() entries.
	var/list/keys //: list(text)
	/// The (datum, key) rows subscribed now.
	var/list/rows //: list(list(/datum|text))

/// The dotted generated reads of the gates of `holder`'s type-level every() entries.
/proc/every_hop_keys(datum/holder) as /list /*returns: list(text)*/
	var/list/found = list()
	for(var/datum/centry/C as anything in compiled_entries(table_of(holder), ENTRY_EVERY))
		if(!isnull(C.owner))
			continue
		var/datum/entry/E = C.item
		every_hop_collect(holder, E.args["when"], found)
	return found

/proc/every_hop_collect(datum/holder, cond /*: num|text|/proc|list(text|num|/proc) */, list/found) as null
	if(islist(cond))
		var/list/tree = cond
		for(var/i in 2 to length(tree))
			every_hop_collect(holder, tree[i], found)
		return
	if(!istext(cond) || (cond in holder.vars))
		return
	for(var/read in stat_generated_reads(holder, cond))
		if(findtext(read, ".") && !findtext(read, ":"))
			found |= read

/// Makes sure `holder` has its watch when a gate of it reads through a hop.
/proc/every_hop_ensure(datum/holder) as null
	var/datum/rx_state/S = rx_of(holder)
	if(S.every_hop_on)
		return
	var/list/keys = every_hop_keys(holder)
	if(!length(keys))
		return
	var/datum/every_hop_watch/W = new
	rel_set(W, nameof(W.holder), holder)
	W.keys = keys
	S.every_hop_on = TRUE
	GLOB.every_hop_watches["[REF(holder)]"] = W
	W.subscribe(holder)

/// (Re)subscribes to every hop read along the holder's current relations.
/datum/every_hop_watch/proc/subscribe(datum/holder) as null
	unsubscribe()
	var/list/wanted /*: list(list(/datum|text)) */ = list()
	for(var/key in keys)
		var/list/segments /*: list(text) */ = splittext(key, ".")
		var/datum/at = holder
		for(var/i in 1 to length(segments))
			if(!isdatum(at) || QDELETED(at))
				break
			wanted[++wanted.len] = list(at, segments[i])
			if(i == length(segments))
				break
			at = hop_step(at, segments[i])
	rows = wanted
	for(var/list/pair as anything in rows)
		var/datum/watched = pair[1]
		rx_watch_adjust(watched, pair[2], 1)
		var/index = "[REF(watched)]|[pair[2]]"
		var/list/on = GLOB.op_watchers[index]
		if(!on)
			on = list()
			GLOB.op_watchers[index] = on
		on |= src

/datum/every_hop_watch/proc/unsubscribe() as null
	for(var/list/pair as anything in rows)
		var/datum/watched = pair[1]
		if(!QDELETED(watched))
			rx_watch_adjust(watched, pair[2], -1)
		var/index = "[REF(watched)]|[pair[2]]"
		var/list/on = GLOB.op_watchers[index]
		if(!on)
			continue
		on -= src
		if(!length(on))
			if(GLOB.op_watchers)
				GLOB.op_watchers -= index
	rows = null

/// A hop read was published: follow the relation to its new target, then wake what now holds.
/datum/every_hop_watch/proc/reads_changed() as null
	if(!holder || QDELETED(holder))
		unsubscribe()
		return
	subscribe(holder)
	type_every_wake_holder(holder)

/// The holder is going: the watch lets go of everything.
/proc/every_hop_forget(datum/holder) as null
	var/datum/every_hop_watch/W = GLOB.every_hop_watches["[REF(holder)]"]
	if(!W)
		return
	var/member_key = "[REF(holder)]"
	if(GLOB.every_hop_watches)
		GLOB.every_hop_watches -= member_key
	W.unsubscribe()
	spent(W)

/// `holder` left what its every() entries worked on, and something arms them again if it ever returns (lifecycle_decls_init()): its type-level every() entries stop, parked
/// or scheduled, and it leaves the watch index. A datum that is kept (a contagion taken out of a body, not deleted) would otherwise stay watched, and alive, for good.
/proc/type_every_stop(datum/holder) as null
	var/datum/rx_state/S = holder.rx
	if(!S)
		return
	var/index = 0
	for(var/datum/centry/C as anything in compiled_entries(table_of(holder), ENTRY_EVERY))
		if(isnull(C.owner))
			index++
			cancel_after(holder, "every:type:[index]")
	S.every_parked = null
	if(S.every_hop_on)
		every_hop_forget(holder)
		S.every_hop_on = FALSE

CAPABILITIES(/datum/every_hop_watch)
	ref_one(nameof(holder))
