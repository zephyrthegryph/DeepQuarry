// Hooks (doc/rewrite/final_api.html, section 10 "Hooks and events"; section 19 "E4, actions and hooks").
//
// Two forms. A BEFORE hook is an extend() of an action: needs (refuse), instead (take over), adjusts_with (modify the action in flight). An AFTER hook is
// on_notice / on_op (react to a past-tense notice) or on_change (react to a state edge, change.dm). Nothing else is a hook.
//
//	extend(/datum/act/hit/projectile, instead(when_proc(PROC_REF(mirror_ready)), chance(30), then(PROC_REF(reflect))))
//	extend(/datum/act/hit/projectile, adjusts_with(PROC_REF(soften), when_proc = PROC_REF(shield_up)))
//	on_notice(/datum/notice/fell, then(PROC_REF(on_fell)), outcome = ACT_REPLACED)
//	on_op("cover.open", then(PROC_REF(cover_opened)))
//
// A declared entry is compiled into /datum/hook records. A type's own hooks come from its compiled table (the type-level entries), indexed once
// per table and action; hooks an activation brings (a grant, while_slotted, a species, observe()) are applied by the entry engines below onto the
// holder (rx.hooks) and die with the activation by the one teardown path. Stacking decides which activations of a capability run: a hook of a
// shadowed activation is skipped.
//
// Parts inside a hook are the Do parts of section 9. E4 owns when(), chance() and then(); every other part kind is E2's and reaches act_run_part().

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/hook)
/// One compiled hook.
/datum/hook
	/// HOOK_NEEDS, HOOK_INSTEAD, HOOK_ADJUSTS or HOOK_NOTICE.
	var/kind as text|null
	/// The action type the hook extends (needs, instead, adjusts) or the notice type it listens for.
	var/target //: path|null
	/// The part entry (instead / adjusts / needs), or the on_notice entry.
	var/datum/entry/entry
	/// The entry of the declaration this came from (an extend or an on_notice), for removal.
	var/datum/entry/source_entry
	var/order = ORDER_NORMAL as num
	/// Declaration order for static hooks, attach order (past the static ones) for dynamic.
	var/serial = 0 as num
	var/datum/activation/activation
	/// The key of the capability that brought a static hook, or null.
	var/cap_key //: num|text|path|null
	/// ACT_* mask a notice hook asked for.
	var/outcomes = ACT_COMMITTED as num
	/// on_op: the op key the notice must carry.
	var/op_key //: text|path|null
	/// An observe(): the handler runs on the listener (the activation's source), with A.target the observed entity.
	var/on_listener = FALSE as num
	/// when() blocks around a static hook (the declaration sat inside them).
	var/list/whens //: list(/datum/entry)
	var/origin as text|null

GLOBAL_LIST_EMPTY(hook_tables) /* /datum/type_table -> list of /datum/hook (every kind), built on first use */ //: list(/datum/type_table = list(/datum/hook))
GLOBAL_LIST_EMPTY(act_plans) /* /datum/type_table -> (action type -> /datum/act_plan, or FALSE for none) */ //: list(/datum/type_table = list(path = /datum/act_plan|num))
GLOBAL_LIST_EMPTY(notice_plans) /* /datum/type_table -> (notice type -> list of notice hooks) */ //: list(/datum/type_table = list(path = list(/datum/hook)))
GLOBAL_VAR_INIT(hook_serial, 0) //: num|null

/// The hooks of one action on one entity: needs, instead, adjusts in order, and the notice hooks for its notice.
/datum/act_plan
	var/list/needs //: list(/datum/hook)
	var/list/instead //: list(/datum/hook)
	var/list/adjusts //: list(/datum/hook)
	var/list/notices //: list(/datum/hook)
	/// OR of what the notice hooks asked for.
	var/wanted = 0 as num

// ---- constructors ----

/// instead(parts..., order = ORDER_NORMAL): the first taker in order ends the action ACT_REPLACED. Side effects allowed; when() and chance() gate it.
/// instead(then(GLOBAL_PROC_REF(act_absorbed))): takes the action and does nothing with it. An instead() with no then takes nothing: the next hook still runs.
/proc/act_absorbed(datum/act/A) as num
	return OP_OK

/proc/instead(ENTRY_SLOTS /*: /datum/entry|list(/datum/entry) */, order /*: num */ = ORDER_NORMAL) as /datum/entry
	return entry_make(ENTRY_INSTEAD, null, list("order" = order), entry_flatten(ENTRY_SLOT_LIST))

/// adjusts_with(PROC_REF(x), when =): modifies the action in flight with code, for what a constant by/scale cannot say (a flag a listener ORs in, an amount
/// a listener splits). x(datum/act/A) runs on the hook's holder (on the listener for an observe()), may write the act's typed fields and does not take the
/// action over. An accumulator: every adjusts_with of the action runs, in order, so flags from several listeners combine.
/proc/adjusts_with(handler /*: /proc|text */, when /*: num|text|/proc|list(text|num|/proc) */ = null, when_proc = null as text) as /datum/entry
	PROC_SLOT(handler)
	PROC_SLOT(when_proc)
	return entry_make(ENTRY_ADJUSTS, null, list("with" = handler, "when" = cond_with_proc(when, when_proc)))

/// then(PROC_REF(x), checks = /datum/act/y): calls x(datum/act/A). CAP_PROC(x) names a proc of the capability datum. `checks` is an op effect's declaration of the
/// world action it starts (the op engine pre-checks it; a hook ignores it).
/// `early` (an op effect only): the effect runs before the op's other effects, in declaration order among the early ones (a shock a touch takes first).
/proc/then(handler /*: /proc|text */, checks = null, early = FALSE as num) as /datum/entry
	PROC_SLOT(handler)
	if(isnull(handler))
		declare_report("then(): no handler: this part would run nothing") // a PROC_REF held in an unset var, say
		return null
	if(isnull(checks) && !early)
		// The plain then(handler) of a call made over and over (an observe() each time a light changes hands): its interned entry by handler,
		// without signing the arguments again. The same entry entry_make() interns.
		var/static/list/plain = list() // keyed by the handler: a proc name or a proc path, never a number
		var/datum/entry/known = plain[handler]
		if(!known)
			known = entry_make(ENTRY_THEN, null, list("handler" = handler, "checks" = null, "early" = FALSE))
			plain[handler] = known
		return known
	return entry_make(ENTRY_THEN, null, list("handler" = handler, "checks" = checks, "early" = early))

/// chance(p, otherwise = parts): inside an instead, takes over with probability p percent (one roll, drawn only when the hook's earlier gates held). In an
/// op the failed roll plays `otherwise` (feedback parts) and commits the op's costs.
/proc/chance(percent as num|text, list/otherwise /*: list(/datum/entry/part|null) */ = null) as /datum/entry
	return entry_make(ENTRY_CHANCE, null, list("percent" = percent), entry_flatten(otherwise))

/// on_notice(/datum/notice/x, parts..., outcome = ACT_COMMITTED): reacts when the notice is delivered. It takes parts only: a system's
/// reaction with a handler, handler(notice), is reaction_on_notice(/datum/notice/x, PROC_REF(y)) in its reactions() (reactions.dm).
/proc/on_notice(type /*: path */, ENTRY_SLOTS /*: /datum/entry|list(/datum/entry) */, outcome = ACT_COMMITTED as num, op /*: text|path */ = null) as /datum/entry
	if(!ispath(type, /datum/notice))
		// Nothing is ever delivered under anything else, so the hook would just never run.
		declare_report("on_notice(): [isnull(type) ? "null" : "[type]"] is not a /datum/notice type")
		return null
	if(isnull(p1))
		declare_report("on_notice([type]): no parts: it would never do anything")
		return null
	if(!istype(p1, /datum/entry) && !islist(p1))
		declare_report("on_notice([type]): give it parts (then(PROC_REF(x))), got [p1]; a reaction with a handler is reaction_on_notice([type], PROC_REF(x))")
		return null
	return entry_make(ENTRY_ON_NOTICE, null, list("notice" = type, "outcome" = outcome, "op" = op), entry_flatten(ENTRY_SLOT_LIST))

/// on_op("cover.open", parts..., outcome =): sugar for on_notice(/datum/notice/op_done, parts..., op = key).
/proc/on_op(op_key as text, ENTRY_SLOTS /*: /datum/entry|list(/datum/entry) */, outcome = ACT_COMMITTED as num) as /datum/entry
	return entry_make(ENTRY_ON_NOTICE, null, list("notice" = /datum/notice/op_done, "outcome" = outcome, "op" = op_key), entry_flatten(ENTRY_SLOT_LIST))

/datum/capability/hook
	var/list/hook_entries //: list(/datum/entry)
	/// observe(): the handlers run on the listener.
	var/on_listener = FALSE as num

/datum/capability/hook/entries()
	return hook_entries

/// Hook capability key -> the one shared hook capability (hook_capability_of()). A hook capability's key is the md5 of its entries'
/// signatures, so the key alone tells two of them apart: an observe() made per instance by a map load (22 k of them at boot) finds its
/// capability here instead of building a definition and walking its vars with datum_signature() (885 k calls, 23 s of the profiled boot).
GLOBAL_LIST_EMPTY(hook_caps_interned) //: list(text = /datum/capability/hook)
/// hook_capability_of() calls answered from the pool, and the ones that built a definition (the boot log prints both).
GLOBAL_VAR_INIT(hook_caps_reused, 0) //: num|null

/proc/hook_capability_of(list/entries /*: list(/datum/entry) */, on_listener as num) as /datum/capability/hook
	var/list/sigs /*: list(text) */ = list()
	for(var/datum/entry/E in entries)
		sigs += E.sig
	var/selector = md5(jointext(sigs, ";") + (on_listener ? "L" : ""))
	var/key = "[CAP_HOOK]:[selector]"
	var/datum/capability/hook/known = GLOB.hook_caps_interned[key]
	if(known)
		GLOB.hook_caps_reused++
		return known
	var/datum/capability/hook/def = new
	def.cap_id = CAP_HOOK
	def.hook_entries = entries
	def.on_listener = on_listener
	def.selector = selector
	def.key = key
	GLOB.hook_caps_interned[key] = def
	return def

// ---- observe / unobserve ----

/// observe(source, /datum/notice/x, listener, parts...): `listener` hears the notice when `source` publishes it. The handlers run on the
/// listener, with A.holder the listener and A.target the source. An activation of a hook capability on `source` sourced by the listener: either
/// end dying ends it. A reaction trigger with a handler is observe_reaction() (delivery.dm).
///
/// observe(source, /datum/act/x, listener, parts...) is the runtime counterpart of extend(/datum/act/x, parts...): the listener refuses
/// (needs), takes over (instead) or modifies in flight (adjusts, adjusts_with) an action done to `source`. The parts run on the listener
/// (A.holder is the listener for the hook, A.target the source); the activation ends with unobserve(), with the listener or with the source.
///
///	observe(host, /datum/act/injure, src, instead(when_proc(PROC_REF(stasis_holds))))    // refuses: the injury never lands
///	observe(host, /datum/act/pre_emp, src, adjusts_with(PROC_REF(shield_emp)))      // writes A.protection in flight
/proc/observe(datum/source, trigger /*: path */, datum/listener, p1 /*: /datum/entry|list(/datum/entry) */, p2 /*: /datum/entry|list(/datum/entry) */, p3 /*: /datum/entry|list(/datum/entry) */, p4 /*: /datum/entry|list(/datum/entry) */, p5 /*: /datum/entry|list(/datum/entry) */, outcome /*: num */ = ACT_COMMITTED, op /*: text|path */ = null) as /datum/activation
	if(!ispath(trigger))
		// A reaction goes to observe_reaction(); anything else is a mistake (arguments out of order, a trigger that came out null): it would never fire.
		declare_report("observe(): the trigger must be a notice or act type, got [isnull(trigger) ? "null" : "[trigger]"] (source [source], listener [listener]); a reaction trigger is observe_reaction(source, trigger, listener, handler)")
		return null
	if(!source || !listener || QDELETED(source) || QDELETED(listener))
		return null
	if(!own_guard(listener, source, "an observe ([trigger])")) // the one teardown guard (code/engine/refs/guard.dm)
		return null
	// The definition an observe() of this shape grants is the same interned one every time (its entry, its hook capability): it is looked up by
	// the shape (the trigger, outcome, op and each part's signature, all text) instead of signing the entry and hashing the capability again.
	var/shape = observe_shape(trigger, outcome, op, p1, p2, p3, p4, p5)
	if(shape)
		var/datum/capability/hook/known = GLOB.hook_caps_interned[GLOB.observe_shape_caps[shape]]
		if(known)
			GLOB.observe_shapes_reused++
			return activation_attach(istype(source, /client) ? verb_grant_target(source) : source, known, listener, null, SCOPE_SOURCE, null, null)
	var/datum/capability/hook/def
	if(ispath(trigger, /datum/act/action))
		def = hook_capability_of(list(extend(trigger, p1, p2, p3, p4, p5)), TRUE)
	else
		var/datum/entry/E = entry_make(ENTRY_ON_NOTICE, null, list("notice" = trigger, "outcome" = outcome, "op" = op), entry_flatten(list(p1, p2, p3, p4, p5)))
		def = hook_capability_of(list(E), TRUE)
	if(shape)
		GLOB.observe_shape_caps[shape] = def.key
	return activation_attach(istype(source, /client) ? verb_grant_target(source) : source, def, listener, null, SCOPE_SOURCE, null, null)

/// The text naming an observe() call's definition (trigger, outcome, op, parts), or null when a part is not one interned entry (a list of parts, a
/// value) or the op is not plain text or a path: such a call is built and interned as before.
/proc/observe_shape(trigger /*: path */, outcome /*: num */, op /*: text|path */, p1 /*: /datum/entry|list(/datum/entry) */, p2 /*: /datum/entry|list(/datum/entry) */, p3 /*: /datum/entry|list(/datum/entry) */, p4 /*: /datum/entry|list(/datum/entry) */, p5 /*: /datum/entry|list(/datum/entry) */) as text
	if(!isnull(op) && !istext(op) && !ispath(op))
		return null
	. = "[trigger]|[outcome]|[op]"
	for(var/part in list(p1, p2, p3, p4, p5))
		if(isnull(part))
			. += "|"
			continue
		if(!istype(part, /datum/entry))
			return null
		var/datum/entry/E = part
		. += "|[E.sig]"

/// observe_notices(source, listener, list(/datum/notice/a = then(...), /datum/notice/b = then(...))): `listener` hears each notice of `source` with
/// its parts, through ONE grant (one activation) instead of one observe() per notice: for a listener that always takes and drops the same set of
/// notices together (a light following whoever carries it). unobserve(source, any of the notices, listener) ends all of them at once, as the one
/// activation they share ends. Returns the activation, or null.
/proc/observe_notices(datum/source, datum/listener, list/notices /*: list(path = /datum/entry|null) */, outcome /*: num */ = ACT_COMMITTED) as /datum/activation
	if(!source || !listener || QDELETED(source) || QDELETED(listener) || !length(notices))
		return null
	if(!own_guard(listener, source, "an observe_notices()"))
		return null
	var/shape = "notices|[outcome]"
	for(var/notice in notices)
		var/datum/entry/part = notices[notice]
		if(!ispath(notice, /datum/notice) || !istype(part))
			declare_report("observe_notices(): each entry is a notice type and one part, got [notice] = [part]")
			return null
		shape += "|[notice]=[part.sig]"
	var/datum/capability/hook/def = GLOB.hook_caps_interned[GLOB.observe_shape_caps[shape]]
	if(def)
		GLOB.observe_shapes_reused++
	else
		var/list/entries /*: list(/datum/entry|null) */ = list()
		for(var/notice in notices)
			entries += entry_make(ENTRY_ON_NOTICE, null, list("notice" = notice, "outcome" = outcome, "op" = null), list(notices[notice]))
		def = hook_capability_of(entries, TRUE)
		GLOB.observe_shape_caps[shape] = def.key
	return activation_attach(istype(source, /client) ? verb_grant_target(source) : source, def, listener, null, SCOPE_SOURCE, null, null)

/// observe() shape -> the key of the hook capability it grants (hook_caps_interned), and the calls it answered from it (the boot log, the benches).
GLOBAL_LIST_EMPTY(observe_shape_caps) //: list(text = path|text)
GLOBAL_VAR_INIT(observe_shapes_reused, 0) //: num|null

/// Ends what observe(source, notice, listener) made. TRUE when there was one. The legacy form takes a reaction.
/proc/unobserve(datum/source, trigger /*: path */, datum/listener) as num
	if(!isnull(trigger) && !ispath(trigger))
		declare_report("unobserve(): the trigger must be a notice or act type, got [trigger]; a reaction trigger is unobserve_reaction(source, trigger, listener)")
		return 0
	. = 0
	for(var/datum/activation/A as anything in source?.rx?.activations?.Copy())
		if(A.dead || A.def.cap_id != CAP_HOOK || (listener && A.source != listener))
			continue
		var/datum/capability/hook/def = A.def
		if(!def.on_listener)
			continue
		var/matched = isnull(trigger)
		for(var/datum/entry/E in def.hook_entries)
			if(E.kind == ENTRY_ON_NOTICE && E.args["notice"] == trigger)
				matched = TRUE
			else if(E.kind == ENTRY_EXTEND && E.args["target"] == trigger)
				matched = TRUE
		if(matched)
			activation_end(A)
			.++

/// The observe() hooks on `source`: trigger (a notice or an action type) -> how many listeners observe it.
/proc/observer_counts(datum/source) as /list /*returns: list(text = num)*/
	. = list()
	for(var/datum/activation/A as anything in source?.rx?.activations)
		if(A.dead || A.def.cap_id != CAP_HOOK)
			continue
		var/datum/capability/hook/def = A.def
		if(!def.on_listener)
			continue
		for(var/datum/entry/E in def.hook_entries)
			var/trigger = E.kind == ENTRY_ON_NOTICE ? E.args["notice"] : E.args["target"]
			.[trigger] = (.[trigger] || 0) + 1

/// How many listeners observe `trigger` (a notice or an action type) on `source`.
/proc/observer_count(datum/source, trigger /*: path */) as num
	var/list/counts = observer_counts(source)
	return counts[trigger] || 0

/// Ends every observe() the listener made, on anything (a state that leaves its mob, a view that is torn down). The count ended.
/proc/unobserve_all(datum/listener) as num
	. = 0
	for(var/datum/activation/A as anything in listener?.rx?.sourced?.Copy())
		if(A.dead || A.def.cap_id != CAP_HOOK)
			continue
		var/datum/capability/hook/def = A.def
		if(!def.on_listener)
			continue
		activation_end(A)
		.++

// ---- compiling entries into hooks ----

/// The hooks one declared entry makes (an extend's parts, an on_notice), for activation A (null for a type-level entry).
/proc/hooks_from_entry(datum/entry/E, datum/centry/C, datum/activation/A) as /list /*returns: list(/datum/hook|null)*/
	. = list()
	var/serial = A ? (1000000 + A.serial * 1000 + ++GLOB.hook_serial % 1000) : ++GLOB.hook_serial
	if(E.kind == ENTRY_EXTEND)
		var/target = E.args["target"]
		if(!ispath(target, /datum/act))
			return // an op key or a capability id: E2's
		for(var/datum/entry/part in E.children)
			var/kind
			if(istype(part, /datum/entry/part/needs))
				// needs(req...) of the part engine (extend(/datum/act/insert, needs(...))): its requirements refuse the action
				var/datum/hook/needs_hook = hook_make(HOOK_NEEDS, target, part, E, C, A, serial)
				needs_hook.order = ORDER_NORMAL
				. += needs_hook
				continue
			switch(part.kind)
				if(ENTRY_INSTEAD)
					kind = HOOK_INSTEAD
				if(ENTRY_ADJUSTS)
					kind = HOOK_ADJUSTS
				if(ENTRY_NEEDS)
					kind = HOOK_NEEDS
				else
					continue
			var/datum/hook/H = hook_make(kind, target, part, E, C, A, serial)
			H.order = num_or_null(part.args?["order"]) || ORDER_NORMAL
			. += H
		return
	if(E.kind == ENTRY_ON_CHANGE)
		. += hook_make(HOOK_CHANGE, null, E, E, C, A, serial)
		return
	if(E.kind == ENTRY_VERB)
		// A type-level verb_entry with a when = re-evaluates when its condition changes (verbs.dm).
		if(!A && !isnull(E.args["when"]) && !E.args["login"] && !E.args["hidden"])
			var/datum/entry/verb_hook = verb_entry_hook_entry(E)
			. += hook_make(HOOK_CHANGE, null, verb_hook, verb_hook, C, A, serial)
		return
	if(E.kind == ENTRY_MODES)
		// A type-level modes(var): a write of the var is picked up at the drain and the mode follows it (modes.dm).
		if(!A)
			var/datum/entry/watch = modes_watch_entry(E)
			. += hook_make(HOOK_CHANGE, null, watch, watch, C, A, serial)
		return
	if(E.kind == ENTRY_EVERY)
		// A type-level every() held by its own when = parks while the condition is false; this hook wakes it (every.dm).
		if(!A && !isnull(E.args["when"]) && !length(C.whens))
			var/datum/entry/wake = type_every_wake_entry(E)
			. += hook_make(HOOK_CHANGE, null, wake, wake, C, A, serial)
		return
	if(E.kind == ENTRY_ON_NOTICE)
		var/datum/hook/H = hook_make(HOOK_NOTICE, E.args["notice"], E, E, C, A, serial)
		H.outcomes = num_or_null(E.args["outcome"]) || ACT_COMMITTED
		H.op_key = E.args["op"]
		. += H

/proc/hook_make(kind as text, target /*: path */, datum/entry/entry, datum/entry/source_entry, datum/centry/C, datum/activation/A, serial as num) as /datum/hook
	var/datum/hook/H = new
	H.kind = kind
	H.target = target
	H.entry = entry // ALLOW(ownership): an interned flyweight entry, never written
	H.source_entry = source_entry // ALLOW(ownership): an interned flyweight entry, never written
	H.serial = serial
	H.activation = A // ALLOW(ownership): an engine record the one teardown path drops
	if(C)
		H.cap_key = C.owner
		H.origin = C.origin
		if(!A)
			H.whens = C.whens
	if(A)
		var/datum/capability/hook/hook_def = A.def
		if(istype(hook_def))
			H.on_listener = hook_def.on_listener
	return H

/// Every type-level hook of a compiled table, in declaration order.
/proc/hook_table_of(datum/type_table/T) as /list /*returns: list(/datum/hook|null)*/
	var/list/known /*: list(/datum/hook) */ = GLOB.hook_tables[T]
	if(!isnull(known))
		return known
	var/list/hooks /*: list(/datum/hook|null) */ = list()
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		if((E.kind != ENTRY_EXTEND && E.kind != ENTRY_ON_NOTICE && E.kind != ENTRY_ON_CHANGE && E.kind != ENTRY_EVERY && E.kind != ENTRY_VERB && E.kind != ENTRY_MODES))
			continue
		hooks += hooks_from_entry(E, C, null)
	GLOB.hook_tables[T] = hooks
	return hooks

/// The notice type an action's notice is, or null for a type that is no action.
/proc/act_notice_type(act_type /*: path */) /*returns: path*/
	. = GLOB.action_notice_types[act_type]
#if defined(UNIT_TESTS)
	if(!.)
		. = GLOB.action_notice_types_tests[act_type]
#endif

/// Does hook H apply to action type `act_type`?
/proc/hook_applies(datum/hook/H, act_type /*: path */) as num
	if(H.kind == HOOK_NOTICE)
		var/notice_type = act_notice_type(act_type)
		return notice_type && ispath(notice_type, H.target)
	return ispath(act_type, H.target)

/// The static plan of an action type on a table: a /datum/act_plan, or FALSE when the table hooks nothing of it.
/proc/act_plan_static(datum/type_table/T, act_type /*: path */) /*returns: num|/datum/act_plan*/
	var/list/for_table /*: list(path = /datum/act_plan|num) */ = GLOB.act_plans[T]
	if(isnull(for_table))
		for_table = list()
		GLOB.act_plans[T] = for_table
	var/known = for_table[act_type]
	if(!isnull(known))
		return known
	var/datum/act_plan/P
	for(var/datum/hook/H as anything in hook_table_of(T))
		if(!hook_applies(H, act_type))
			continue
		if(!P)
			P = new
		hook_plan_add(P, H)
	if(P)
		P.needs = hooks_sorted(P.needs)
		P.instead = hooks_sorted(P.instead)
		P.adjusts = hooks_sorted(P.adjusts)
		P.notices = hooks_sorted(P.notices)
	for_table[act_type] = P || FALSE
	return P || FALSE

/proc/hook_plan_add(datum/act_plan/P, datum/hook/H) as null
	switch(H.kind)
		if(HOOK_NEEDS)
			LAZYADD(P.needs, H) // ALLOW(ownership): an engine record the one teardown path drops
		if(HOOK_INSTEAD)
			LAZYADD(P.instead, H) // ALLOW(ownership): an engine record the one teardown path drops
		if(HOOK_ADJUSTS)
			LAZYADD(P.adjusts, H) // ALLOW(ownership): an engine record the one teardown path drops
		if(HOOK_NOTICE)
			LAZYADD(P.notices, H) // ALLOW(ownership): an engine record the one teardown path drops
			P.wanted |= H.outcomes

/// TRUE when anything hooks `act_type` on holder, or listens for its notice for any outcome (so ACT_ATTEMPT must build a real act).
/proc/act_wanted(datum/holder, act_type /*: path */) as num
	if(!islist(GLOB?.act_plans) || QDELETED(holder))
		return FALSE
	var/datum/type_table/T = table_of(holder)
	if(act_plan_static(T, act_type))
		return TRUE
	for(var/datum/hook/H as anything in holder.rx?.hooks)
		if(hook_applies(H, act_type))
			return TRUE
	var/notice_type = act_notice_type(act_type)
	return notice_type && notice_wanted(holder, notice_type, ACT_ANY)

/// The hooks that apply to `act_type` on holder now: the static plan's and the live activations', each list in order. A hook of a shadowed or
/// dead activation is left out; a static hook of a capability that has activations on the holder is represented by them.
/proc/act_plan_for(datum/holder, act_type /*: path */, needs_only = FALSE as num) as /datum/act_plan
	var/datum/type_table/T = table_of(holder)
	var/static_plan = act_plan_static(T, act_type)
	// Callers borrow a read-only plan. Without instance hooks or capability
	// shadowing, the sorted table plan already is the complete snapshot.
	if(!length(holder.rx?.hooks) && (!static_plan || !length(holder.rx?.activations)))
		return static_plan || null
	var/datum/act_plan/P
	if(static_plan)
		P = new
		var/datum/act_plan/S = static_plan
		for(var/list/L in (needs_only ? list(S.needs) : list(S.needs, S.instead, S.adjusts, S.notices)))
			for(var/datum/hook/H as anything in L)
				if(H.cap_key && hook_cap_represented(holder, H.cap_key))
					continue
				hook_plan_add(P, H)
	for(var/datum/hook/H as anything in holder.rx?.hooks)
		if(needs_only && H.kind != HOOK_NEEDS)
			continue
		if(H.activation && (H.activation.dead || !H.activation.runs))
			continue
		if(hook_applies(H, act_type))
			if(!P)
				P = new
			hook_plan_add(P, H)
	if(!P)
		return null
	P.needs = hooks_sorted(P.needs)
	if(needs_only)
		return P
	P.instead = hooks_sorted(P.instead)
	P.adjusts = hooks_sorted(P.adjusts)
	P.notices = hooks_sorted(P.notices)
	return P

/// TRUE when holder has a live activation of the capability `cap_key` (the static hooks it brought are then those of the activation).
/proc/hook_cap_represented(datum/holder, cap_key /*: num|path|text */) as num
	for(var/datum/activation/A as anything in holder.rx?.activations)
		if(!A.dead && A.def.key == cap_key)
			return TRUE
	return FALSE

/// `hooks` ordered by order, then declaration (serial). A stable insertion sort: the lists are a handful long.
/proc/hooks_sorted(list/hooks /*: list(/datum/hook) */) as /list /*returns: list(/datum/hook)*/
	if(length(hooks) < 2)
		return hooks
	var/list/out /*: list(/datum/hook) */ = list()
	for(var/datum/hook/H as anything in hooks)
		var/at = length(out) + 1
		for(var/i in length(out) to 1 step -1)
			var/datum/hook/other = out[i]
			if(other.order < H.order || (other.order == H.order && other.serial <= H.serial))
				break
			at = i
		out.Insert(at, H)
	return out

// ---- running parts ----

/// Calls handler (a PROC_REF text on the holder, CAP_PROC text on the capability, or a /proc path) with the context.
PROC_SUMMARY(/proc/hook_call) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/hook_call(datum/hook/H, handler /*: /proc|text */, datum/act/A) /*returns: json|path|/datum|/client*/
	var/depth = GLOB.act_depth
	var/chain_len = length(GLOB.act_chain)
	GLOB.act_depth++
	. = null
	try
		// A GLOBAL_PROC_REF is a /proc path, which ispath() does not count as a path: tested as "not text", or it fell through to
		// call(holder, /proc/x)(A), whose runtime no try above it catches (the fault escaped act_resolve() and left the act checked out).
		// handler is then()'s or adjusts_with()'s proc-ref slot: a PROC_REF(), GLOBAL_PROC_REF() or CAP_PROC() literal (the proc_slots lint), so
		// no guard: runtime/crates/type-infer bounds each branch by the callable names on the holder's or the capability's class.
		if(!istext(handler))
			. = PLANNED_CALL_GLOBAL(handler)(A)
		else if(copytext(handler, 1, 5) == "cap:")
			. = PLANNED_CALL(A.cap, copytext(handler, 5))(A)
		else
			var/datum/run_on = A.holder
			. = PLANNED_CALL(run_on, handler)(A)
	catch(var/exception/fault)
		act_unwind(depth, chain_len, "hook_call [handler]", fault)
		throw fault
	GLOB.act_depth--

/// A gate (a when() part or adjusts when =) of hook H for the act: a var name, a proc of the holder x(datum/act/A) that answers TRUE, a
/// condition id or a condition tree. The context is the action's own typed act, so the gate reads its fields.
PROC_SUMMARY(/proc/hook_gate) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/hook_gate(datum/hook/H, datum/act/A, cond) as num
	if(islist(cond) && length(cond) && cond[1] == COND_PROC) // proc_value() / when_proc =
		return !!hook_call_plain(A.holder, cond[2], A)
	return condition_holds(A.holder, cond)

/proc/hook_call_plain(datum/run_on, handler /*: /proc|text */, datum/act/A) /*returns: call(run_on,handler)*/
	var/depth = GLOB.act_depth
	var/chain_len = length(GLOB.act_chain)
	GLOB.act_depth++
	try
		. = op_pure_call(run_on, handler, A)
	catch(var/exception/fault)
		act_unwind(depth, chain_len, "hook_call_plain [handler]", fault)
		throw fault
	GLOB.act_depth--

/// Runs the parts of a hook that gate and act, in order. Returns TRUE when every gate held (the hook took over). `A` is the context.
/proc/hook_run_parts(datum/hook/H, datum/act/A, list/parts /*: list(/datum/entry) */) as num
	for(var/datum/entry/part as anything in parts)
		switch(part.kind)
			if(ENTRY_WHEN)
				if(!hook_gate(H, A, part.args["cond"]))
					return FALSE
				// when(cond, req_x(...)): requirements written beside the condition gate the hook too, asked in the action's context (an op's
				// origin, its actor): extend(/datum/act/op, instead(when(STAT_X, req_on_origin(ORIGIN_CLICK)), ...)).
				for(var/datum/entry/part/req/R in part.children)
					if(!istype(A, /datum/act/op) || !op_req_holds(A, R))
						return FALSE
			if(ENTRY_CHANCE)
				if(!TEST_ROLL(part.args["percent"]))
					return FALSE
			if(ENTRY_COALESCE)
				// coalesce(interval): the parts after it run once per window, from a timer (coalesce.dm); this trigger only opens or joins the window.
				coalesce_trigger(H, A, part)
				return FALSE
			if(ENTRY_GO)
				// go(/datum/capability/x): sets the mode of the holder (modes.dm). A go() that ends the state running this very entry ends the entry.
				modes_go(A, part)
				if(A.activation?.dead)
					return TRUE
			if(ENTRY_THEN)
				var/reply = hook_call(H, part.args["handler"], A)
				if(reply == HOOK_DECLINE)
					return FALSE
				if(!isnull(reply) && istype(A, /datum/act/action))
					var/datum/act/action/taken = A
					taken.reply = reply
			else
				act_run_part(A, H, part)
	return TRUE

/// A part kind E2 owns (sets, toggles, holds, releases, grants, fixes, says, plays, ...) inside an instead or an on_notice: the op engine's effect
/// and feedback parts, run on the action's context (the fields they read, holder, target, actor and held, are on every act).
/proc/act_run_part(datum/act/A, datum/hook/H, datum/entry/part) as null
	if(istype(part, /datum/entry/part/effect))
		var/datum/entry/part/effect/F = part
		hook_effect_report(A, F)
		return
	if(istype(part, /datum/entry/part/says))
		var/datum/entry/part/says/S = part
		S.feedback(A)
		return
	if(istype(part, /datum/entry/part/plays))
		var/datum/entry/part/plays/P = part
		P.feedback(A)
		return
	declare_report("hook on [A.holder?.type]: part [part.kind] cannot run in a hook (an effect, says() or plays() can)")

/// A needs hook's verdict: null to let the action go on, else the refusal reason. The hook's children are requirements (the part engine's
/// req_* constructors), asked in the action's own context.
/proc/act_needs_refusal(datum/act/A, datum/hook/H) /*returns: text|path|/datum/msg|null*/
	if(istype(A, /datum/act/insert) || istype(A, /datum/act/remove))
		var/datum/act/action/F = A
		return op_transfer_action_requirement(F, H)
	for(var/child in H.entry.children)
		if(istype(child, /datum/entry/part/req))
			if(!op_req_holds(A, child))
				return op_req_refusal(A, child)
	return null

// ---- the entry engines ----

/// An activation's extend() entries: act hooks onto the holder; other targets (an op key, a capability) are the op engine's.
/datum/entry_engine/hook_extend
	kind = ENTRY_EXTEND

/datum/entry_engine/hook_extend/apply(datum/activation/A, datum/entry/E, datum/centry/C)
	return hooks_attach(A, E, C)

/datum/entry_engine/hook_extend/remove(datum/activation/A, datum/entry/E)
	hooks_detach(A, E)

/datum/entry_engine/hook_notice
	kind = ENTRY_ON_NOTICE

/datum/entry_engine/hook_notice/apply(datum/activation/A, datum/entry/E, datum/centry/C)
	return hooks_attach(A, E, C)

/datum/entry_engine/hook_notice/remove(datum/activation/A, datum/entry/E)
	hooks_detach(A, E)

/// Registers the hooks of `E` on the activation's holder. TRUE when it made any.
/proc/hooks_attach(datum/activation/A, datum/entry/E, datum/centry/C) as num
	var/list/made /*: list(/datum/hook|null) */ = hooks_from_entry(E, C, A)
	if(!length(made))
		return FALSE
	var/datum/rx_state/rx = rx_of(A.holder())
	for(var/datum/hook/H as anything in made)
		LAZYADD(rx.hooks, H) // ALLOW(ownership): an engine record the one teardown path drops
	rx.set_hooks_generation(rx.hooks_generation + 1)
	return TRUE

/proc/hooks_detach(datum/activation/A, datum/entry/E) as null
	var/datum/holder = A.holder()
	if(!holder?.rx?.hooks)
		return
	for(var/datum/hook/H as anything in holder.rx.hooks.Copy())
		if(H.activation == A && H.source_entry == E)
			if(holder.rx.hooks)
				holder.rx.hooks -= H
			holder.rx.set_hooks_generation(holder.rx.hooks_generation + 1)
			coalesce_cancel(holder, H)
			H.activation = null // ALLOW(ownership): an engine record the one teardown path drops
	if(!length(holder.rx.hooks))
		holder.rx.hooks = null

/datum/rx_state/proc/set_hooks_generation(value as num) as num
	if(TRACKED_UNCHANGED(hooks_generation, value))
		return FALSE
	hooks_generation = value
	if(rx_counter_unread(src, nameof(hooks_generation)))
		return TRUE // nothing watches it: no pending operation, observer or static reader (the memo keys read the number itself)
	tracked_changed(src, nameof(hooks_generation))
	return TRUE
SETTER(/datum/rx_state, hooks_generation)

/// TRUE when a write of counter `key` of rx state S has nobody to tell: no reader rx_readers() knows (a reaction of the type, a lifecycle form, an
/// on_change hook; S has no rx of its own, so no operation waits on it and nothing observes it), no stat takes it as an input and no draw hops
/// over it. The memo keys that read the number itself need no publish. Spares the full state_changed() of every grant (4 per observe/unobserve).
/proc/rx_counter_unread(datum/rx_state/S, key as text) as num
	if(S.rx || GLOB.state_batch_depth || GLOB.census_on || GLOB.published_write_census || IS_LOOKUP_READ_KEY(key) || !GLOB.draw_hop_vars_built)
		return FALSE // the draw-hop table is built on its first ask (state_changed()): until then the full path decides
	if(GLOB.draw_hop_vars[key] || rx_readers(S, key))
		return FALSE
	// A stat that takes the counter as an input still recomputes (stat_inputs_changed(), as state_changed() would); nothing else is told.
	if(GLOB.stat_input_keys && GLOB.stat_input_keys[key] && key != GLOB.stat_writing)
		stat_inputs_changed(S, key)
	GLOB.rx_counter_writes_spared++
	return TRUE

/// Counter writes rx_counter_unread() spared a publish.
GLOBAL_VAR_INIT(rx_counter_writes_spared, 0) //: num|null

/datum/rx_state
	var/hooks_generation = 0 as num
	/// The /datum/hook records the live activations of this datum brought (the type's own are in its compiled table).
	var/list/hooks //: list(/datum/hook)

/// Ends every reaction observation the listener made (observe_reaction(source, reaction_on_change(...), listener, handler), a notice reaction), on anything.
/// The count ended. unobserve_all() ends the hook activations of the other form.
/proc/unobserve_reactions(datum/listener) as num
	. = 0
	for(var/datum/rx_listener/L as anything in listener?.rx?.listening?.Copy())
		rx_listener_remove(L)
		.++
