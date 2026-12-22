// after_init(delay, parts...) (doc/rewrite/final_api.html, section 3 "Time"; section 6 "Lifecycle"; section 11 entry 11).
//
//	CAPABILITIES(/obj/machinery/door_timer)
//		after_init(0, then(PROC_REF(find_cells)))                  // when the instance's init is complete: the map around it exists
//	CAPABILITIES(/obj/effect/energy_net)
//		after_init(2 SECONDS, then(PROC_REF(check_empty)))         // an after() armed when the instance initializes
//	CAPABILITIES(/obj/structure/timer_door)
//		after_init(nameof(time_til_open), then(PROC_REF(open_up)))  // the delay read per instance from a holder var
//	CAPABILITIES(/obj/effect/gateway/active)
//		after_init(PROC_REF(open_delay), then(PROC_REF(spawn_and_qdel)))  // or asked of a holder proc when it is armed
//
// It is not a separate mechanism: it is an after() on the holder (its own clock, dropped with it, paused in stasis), armed once when the
// instance's init is complete. That moment is the end of its Initialize() (the type's own code after ..() has run) for an instance made at
// runtime, and the close of the map-load frame for one the map loads: by then every atom of the load exists and has initialized, so this is the
// form that replaces LateInitialize(). A delay of 0 runs the parts at that moment; a positive delay arms the timer then.
//
// A plain datum (not an atom) has no Initialize(): its init is complete when its whole New() chain has returned (make()'s params were written
// before the first New() body ran). Only the creator sees that moment, so after_init() on a plain datum is armed by the engine's creation path,
// make(type, ...): make() arms it as new() returns. A bare `new /datum/T` of a type that declares after_init() is refused: /datum/New() reports
// it at run time (declare_report) and the `lifeforms` lint (`after_init_bare_new`) rejects a literal one at compile time.
//
// The handler is x(datum/act/timer/A): A.holder the instance, A.mapload TRUE when it was loaded with the map, A.cap the capability when the entry
// came from a capability's entries(). An enclosing when() gates it once, when it is due. A subtype inherits its parent's after_init() entries; to
// change what one does, override the handler proc (calling ..() keeps the parent's part).

/// after_init(delay, parts...): `delay` is deciseconds, nameof() a holder var read per instance when it is armed, or PROC_REF(x) of a holder
/// proc x(datum/act/timer/A) answering it then (a random wait).
/proc/after_init(delay as num|text, p1 /*: /datum/entry */, p2 /*: /datum/entry|list(/datum/entry) */, p3 /*: /datum/entry|list(/datum/entry) */, p4 /*: /datum/entry|list(/datum/entry) */) as /datum/entry
	if(!(istext(delay) && length(delay)) && (!isnum(delay) || delay < 0))
		declare_report("after_init(): the delay must be a number of deciseconds (0 or more) or nameof() a holder var, got [isnull(delay) ? "null" : "[delay]"]")
		return null
	var/list/parts = entry_flatten(list(p1, p2, p3, p4))
	if(!length(parts))
		declare_report("after_init(): no parts: give it then(PROC_REF(x))")
		return null
	return entry_make(ENTRY_AFTER_INIT, null, list("delay" = delay), parts)

/// The engine's init found after_init() entries on an atom (engine_holder_init()): it waits for its Initialize() to return (the atoms system keeps
/// it). A plain datum never comes here: make() arms it (make_build()).
/proc/after_init_note(atom/holder, mapload as num) as null
	materialization_host().after_init_wait(holder)

/// Arms every after_init() entry of `holder`'s type table: a delay of 0 runs now, a positive one is an after() from now.
/proc/after_init_arm(datum/holder, mapload as num) as null
	var/datum/type_table/T = table_of(holder)
	var/index = 0
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_AFTER_INIT))
		index++
		var/datum/entry/E = C.item
		var/delay = E.args["delay"]
		if(istext(delay))
			delay = (delay in holder.vars) ? holder.get_var_by_name(delay) : call_named(holder, delay, null) // nameof(var), or PROC_REF(x) answering it
		if(!isnum(delay) || delay <= 0)
			after_init_fire(holder, C, mapload, TRUE)
		else
			after(holder, delay, GLOBAL_PROC_REF(after_init_fire), key = "after_init:[index]", with = list(holder, C, mapload))
		if(QDELETED(holder))
			return

/// One after_init() is due: its parts run on the holder (unless an enclosing when() is false now). `direct` is a fire made at once by
/// after_init_arm(), not carried by a timer: inside another timed call (a shuttle move that makes turfs) its cost belongs to that call, so it
/// leaves the attribution slot alone; naming itself there made the whole enclosing call show up as this after_init() in PERF_PROFILE.
/proc/after_init_fire(datum/holder, datum/centry/C, mapload as num, direct = FALSE as num) as null
	if(!holder || QDELETED(holder) || !C)
		return
	if(!op_whens_hold(holder, C.whens))
		return
	var/datum/entry/E = C.item
	var/nested = direct && GLOB.km_attr_depth
	if(!nested)
		GLOB.km_attr_a = holder.type // attribution: the declared after_init(), not the timer that carried it
		GLOB.km_attr_entry = E
	// A fire made at once (delay 0, the close of the map load) is not inside a timer: it charges itself, as the settle record needs it.
	var/attr_start = GLOB.km_attr_depth ? null : TICK_USAGE
	var/datum/act/timer/T = every_context(holder, null, 0)
	T.mapload = !!mapload
	if(!isnull(C.owner))
		T.cap = table_of(holder).caps?[C.owner]
	var/depth = GLOB.act_depth
	// Inside a timer callback the timer's own bracket already charges it (timers.dm); a fire made at once charges itself.
	var/after_init_ledger = isnull(attr_start) ? null : km_ledger_enter(KM_CAT_TIMER, holder.type, E)
	try
		hook_run_parts(null, T, E.children)
	catch(var/exception/fault)
		report_caught_exception(fault, "after_init() on [holder.type]")
	if(!isnull(after_init_ledger))
		km_ledger_leave(after_init_ledger)
	GLOB.act_depth = depth
	T.release()
	if(!isnull(attr_start))
		var/call_ms = TICK_USAGE_TO_MS(attr_start)
		km_meter().attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, holder.type, E, call_ms)
		if(call_ms >= KM_SLOW_CALL_MS)
			km_slow_call(holder, E, call_ms)
		GLOB.km_attr_a = null
		GLOB.km_attr_entry = null
