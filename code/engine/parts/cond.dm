// Conditions and requirements (doc/rewrite/final_api.html, section 9 "Conditions and requirements"; section 21 "Conditions, requirements and the
// one signature"; section 19 "E2, parts": "the requirement protocol (conditions, req_* constructors, reasons from MSG_DEF)").
//
// A CONDITION is a boolean with no reason: nameof(v) (a truthy var), a stat or capability key id, not()/all_of()/any_of(), a
// PROC_REF(x) whose proc takes (datum/act/A) and returns TRUE or FALSE, or a library requirement read as a boolean. It is what when() takes.
// A REQUIREMENT is a condition plus a reason: it is what needs() takes. req(PROC_REF(x)) calls a pure callback returning null to allow,
// or text/a message to refuse. Library constructors carry defaults; because = overrides the returned/default reason.
//
// Requirements and conditions never write, publish or message (purity); test builds guard that around every evaluation (op_pure_begin).

// ---- messages the engine itself gives ----

MSG_DEF_SELF(op/no_binding, "You can't do that that way.")
MSG_DEF_SELF(op/busy, "You're already busy doing something.")
MSG_DEF_SELF(op/claimed, "Someone is already working on that.")
MSG_DEF_SELF(op/stopped, "You stop what you were doing.")
MSG_DEF_SELF(op/too_many_pending, "You have too many things going on at once: finish or cancel one first.")
MSG_DEF_SELF(op/cancelled, "You stop.")
MSG_DEF_SELF(op/target_gone, "It's gone.")
MSG_DEF_SELF(op/changed, "It changed while you were deciding.")
MSG_DEF_SELF(op/not_available, "You can't do that right now.")
MSG_DEF_SELF(op/no_hands, "You can't do that without hands.")
MSG_DEF_SELF(op/unreachable, "You can't reach that from here.")
MSG_DEF_SELF(op/too_far, "You're too far away. Move closer.")
MSG_DEF_SELF(op/blocked_reach, "Something is blocking your reach.")
MSG_DEF_SELF(op/not_inside, "You need to be inside it to do that.")
MSG_DEF_SELF(op/not_visible, "You can't see that from here.")
MSG_DEF_SELF(op/failed, "That didn't work.")
MSG_DEF_SELF(op/unknown, "There is no such thing to do.")
MSG_DEF_SELF(op/bad_args, "That isn't something you can enter.")
MSG_DEF_SELF(op/topic_gate, "You cannot use that link right now.")
MSG_DEF_SELF(op/topic_token, "That link has expired.")
MSG_DEF_SELF(op/too_deep, "That is nested too deeply.")
MSG_DEF_SELF(op/no_resource, "You don't have enough for that.")
MSG_DEF_SELF(op/cooling_down, "It isn't ready yet.")
MSG_QUIET(op/answer_no, "You decide against it.") // the player cancelled or answered no on purpose: no chat line
MSG_DEF_SELF(op/timed_out, "You took too long.")
MSG_DEF_SELF(op/hopper_full, "It's full.")
MSG_DEF_SELF(op/not_a_slot, "There is nowhere to put that.")
MSG_DEF_SELF(op/wrong_actor, "That isn't something you can do.")

/// The text of a refusal reason: a /datum/msg type, or the text itself.
/proc/reason_text(reason) as text
	if(isnull(reason))
		return null
	if(istext(reason))
		return "[reason]" // the text itself, said as text so the result is plainly text
	if(istype(reason, /datum/msg))
		var/datum/msg/message = reason
		return "[message.self]"
	if(!ispath(reason, /datum/msg))
		return "[reason]"
	var/datum/msg/def = msg_def(reason)
	return "[def.self]"

// ---- evaluating conditions ----

/// A condition evaluated in an op's context. The forms are section 9's: nameof(v) (a truthy var of the holder), a stat or capability key id,
/// not/all_of/any_of, a PROC_REF(x) (x(datum/act/A) returns TRUE or FALSE; "cap:x" runs on the capability), a library requirement.
/proc/op_cond(datum/act/op/A, cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, list/walk /*: list(/datum|null) */ = null) as num
	// A one-shot walk has no consumer scope or contextual bindings. The
	// holder's static bindings are independent of the individual action row.
	if(length(walk) >= 2 && !A.pending && !GLOB.lookup_read_scope_frame && !GLOB.op_menu_read_frame && !OP_PURE_ACTIVE)
		if(walk[2] != A.holder)
			lookup_reads_prepare(A.holder, A)
			walk[2] = A.holder
	else
		lookup_reads_prepare(A.holder, A)
	var/previous_pure_depth = GLOB.op_pure_depth
	op_pure_begin()
	try
		if(GLOB.op_menu_read_frame)
			var/list/pairs = list()
			op_reads_of(A, cond, pairs)
			op_menu_record_reads(pairs)
		. = op_cond_eval(A, cond)
	catch(var/exception/fault)
		GLOB.op_pure_depth = previous_pure_depth
		throw fault
	op_pure_end()

PROC_SUMMARY(/proc/op_cond_eval) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/op_cond_eval(datum/act/op/A, cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) as num
	if(isnull(cond))
		return TRUE
	if(islist(cond))
		var/list/L = cond
		switch(L[1])
			if("not")
				return !op_cond(A, L[2])
			if("all")
				for(var/i in 2 to length(L))
					if(!op_cond(A, L[i]))
						return FALSE
				return TRUE
			if("any")
				for(var/i in 2 to length(L))
					if(op_cond(A, L[i]))
						return TRUE
				return FALSE
			if("config") // cond_config(): the server's config flag (constant in a round)
				return !!global.config?.Get(L[2])
			if(COND_PROC) // proc_value() / when_proc =: the holder's proc answers
				return !!op_call_list(A, L[2], null)
		return FALSE
	if(istype(cond, /datum/simulation_condition))
		return FALSE // Simulation trees are evaluated by their rule consumer, not opaque op conditions.
	if(istype(cond, /datum/entry))
		var/datum/entry/simulation_entry = cond
		if(simulation_entry.kind == SIM_ENTRY_KIND)
			return FALSE
	if(istype(cond, /datum/entry/part/req))
		return op_req_holds(A, cond)
	if(isnum(cond))
		return condition_id_holds(A.holder, cond)
	if(istext(cond)) // a var of the holder: a proc condition is proc_value() / when_proc =
		var/datum/holder = A.holder
		if(holder && op_type_has_var(holder, cond))
			return !!holder.get_var_by_name(cond)
		CRASH("condition \"[cond]\" is no var of [holder?.type]: a proc condition is when_proc = PROC_REF(x) or proc_value(PROC_REF(x))")
	return !!cond

/// type -> var name -> TRUE: the vars an instance of the type has (every instance of a type has the same names).
GLOBAL_LIST_EMPTY(op_type_var_names) //: list(path = list(text = num))

/// Has `holder` a var called `name`? Asked of its type once (`name in vars` walks the whole var list: hundreds on a mob, for every condition).
/proc/op_type_has_var(datum/holder, name as text) as num
	var/list/names /*: list(text = num) */ = GLOB.op_type_var_names[holder.type]
	if(isnull(names))
		names = list()
		for(var/var_name in holder.vars)
			names[var_name] = TRUE
		GLOB.op_type_var_names[holder.type] = names
	return names[name]

/// The order a row's when() conditions are tested in: cheapest first (a var or a stat before a proc, a requirement or a tree). They are pure and
/// all must hold, so the order changes only the cost. Worked out once per plan.
/proc/op_conds_cheapest_first(datum/op_plan/P) as /list /*returns: list(/datum/entry)*/
	if(isnull(P.conds_ordered))
		var/list/cheap /*: list(/datum/entry/part/req) */ = null
		var/list/calls = null
		var/list/rest /*: list(/datum/entry/part/req) */ = null
		for(var/cond in P.conds)
			if(isnum(cond) || istext(cond))
				LAZYADD(cheap, list(cond))
			else if(islist(cond) && length(cond) && cond[1] == COND_PROC)
				LAZYADD(calls, list(cond))
			else
				LAZYADD(rest, list(cond))
		// Appending a null bucket would add a synthetic condition. A plan
		// containing only proc predicates needs no extra dispatches.
		P.holder_cond_count = length(cheap)
		var/list/ordered = cheap || list()
		if(calls)
			ordered += calls
		if(rest)
			ordered += rest
		P.conds_ordered = ordered
	return P.conds_ordered

/// Runs a handler: a proc name on the holder (PROC_REF), or "cap:name" on the capability datum (A.cap). `extra` arguments follow the context.
/proc/op_call(datum/act/op/A, handler as text, ...) /*returns: json|path|/datum|/client*/
	return op_call_list(A, handler, length(args) > 2 ? args.Copy(3) : null)

/// op_call() with the extra arguments as a list.
PROC_SUMMARY(/proc/op_call_list) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/op_call_list(datum/act/op/A, handler as text, list/extra) /*returns: json|path|/datum|/client*/
	if(isnull(handler))
		return null
	var/list/call_args = list(A) // ALLOW(handlers): the engine builds the argument list of a call it is making: A is passed on, not kept
	if(length(extra))
		call_args += extra
	// A library form's handler is a global proc taking the act (GLOBAL_PROC_REF, a /proc path): A.holder is its holder.
	if(!istext(handler))
		if(!IS_GLOBAL_PROC_REF(handler) || QDELETED(A.holder))
			return null
		return call(handler)(arglist(call_args))
	if(copytext(handler, 1, 5) == "cap:")
		var/datum/capability/def = A.cap
		if(!def)
			stack_trace("op handler [handler] names a capability proc, but the entry belongs to no capability")
			return null
		return call_named_list(def, copytext(handler, 5), call_args)
	var/datum/holder = A.holder
	if(!holder || QDELETED(holder))
		return null
	return call_named_list(holder, handler, call_args)

// ---- requirements ----

/// A requirement: a condition plus a reason. `holds(A)` is its boolean view.
/datum/entry/part/req
	part_name = "req"
	stages = PART_STAGE_REQUIRE
	/// The reason when the entry names none.
	var/default_reason = /datum/msg/req_failed //: path
	/// Whether the answer depends on who acts. The actorless contract (admission.md D2i): a part that does holds when there is no actor (a system
	/// mover: a conveyor, Bumped, Cross), while the parts that read the holder or the candidate still answer.
	var/reads_actor = FALSE as num
	/// FAILS_GREYED or FAILS_HIDDEN: what a failure means for the Menu. A requirement about who the actor is or what kind of thing the target is hides
	/// the row (it can never be chosen from here); a requirement about state greys it with the reason. A site overrides it with `fails =`.
	var/fails = FAILS_GREYED as num

/// The `fails` this requirement declares at its site (`fails =` on the constructor), else the kind's default.
/datum/entry/part/req/proc/fails_as() as num
	var/declared = src.args ? src.args["fails"] : null
	return isnull(declared) ? fails : declared

/// Could a failure of this requirement or anything it combines hide the row? A cheap superset used to skip the hidden-first pass for the
/// ordinary state requirements.
/datum/entry/part/req/proc/can_hide() as num
	if(fails_as() == FAILS_HIDDEN)
		return TRUE
	for(var/child in children)
		if(istype(child, /datum/entry/part/req))
			var/datum/entry/part/req/R = child
			if(R.can_hide())
				return TRUE
	return FALSE

/// This requirement has just failed in A's context: does the failure hide the row (FAILS_HIDDEN) rather than grey it? A declared `fails =`
/// wins; combinators derive it from the branch that failed (derived_hides()).
/datum/entry/part/req/proc/hides_when_failed(datum/act/op/A) as num
	var/declared = src.args ? src.args["fails"] : null
	if(!isnull(declared))
		return declared == FAILS_HIDDEN
	return derived_hides(A)

/datum/entry/part/req/proc/derived_hides(datum/act/op/A) as num
	return fails_as() == FAILS_HIDDEN

/// The part name the admin "Show hidden" view gives for the requirement that hid a row: this one, or the branch of a combination that failed.
/datum/entry/part/req/proc/hidden_by_name(datum/act/op/A) as text
	return part_name

/// The requirement R with `fails` declared at its site (null keeps the kind's default). Parts are interned, so this makes the part that carries it.
/proc/req_fails_wrap(datum/entry/part/req/R, fails as num) as /datum/entry/part
	if(isnull(fails) || isnull(R))
		return R
	if(fails != FAILS_HIDDEN && fails != FAILS_GREYED)
		CRASH("fails = must be FAILS_HIDDEN or FAILS_GREYED, got [fails]")
	var/list/merged = R.args ? R.args.Copy() : list()
	merged["fails"] = fails
	return part_make(R.type, merged, R.children ? R.children.Copy() : null)

/// with_fails(r, fails): the requirement r (a combination such as all_of()/any_of(), whose constructors take no named argument) with `fails` declared.
/proc/with_fails(datum/entry/part/req/inner, fails as num) as /datum/entry/part
	if(!istype(inner))
		CRASH("with_fails(): [inner] is not a requirement")
	return req_fails_wrap(inner, fails)

/// The boolean view: the requirement as a condition.
/datum/entry/part/req/proc/holds(datum/act/op/A) as num
	return TRUE

/// Stage hooks retain their boolean shape; check() is the null-or-reason view.
/datum/entry/part/req/require(datum/act/op/A)
	return holds(A)

/datum/entry/part/req/proc/check(datum/act/op/A) /*returns: msg|/datum/msg|null*/
	return holds(A) ? null : refusal(A)

/datum/entry/part/req/reason(datum/act/op/A)
	return refusal(A)

/// A declared override wins, including empty text, which means a silent refusal.
/datum/entry/part/req/proc/refusal(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/because = src.args ? src.args["because"] : null
	if(!isnull(because))
		return req_reason_value(A, because, default_reason)
	return default_reason

/// Resolve a literal refusal or a dynamic because callback without treating literal text as a proc name.
/proc/req_reason_value(datum/act/op/A, value, fallback /*: path */ = /datum/msg/req_failed) /*returns: text|path|/datum/msg*/
	if(istext(value))
		var/callback = FALSE
		if(copytext(value, 1, 5) == "cap:")
			callback = A.cap && hascall(A.cap, copytext(value, 5))
		else
			callback = A.holder && hascall(A.holder, value)
		if(callback)
			value = op_call(A, value)
	return req_refusal_value(value, fallback)

/// Empty text is a refusal, not a falsey successful evaluation. Invalid callback results fail closed.
/proc/req_refusal_value(value, fallback /*: path|text */ = /datum/msg/req_failed) /*returns: text|path|/datum/msg*/
	READS_FROM() // Pure normalization of the supplied refusal value.
	if(istext(value))
		return length(value) ? value : /datum/msg/req_silent
	if(ispath(value, /datum/msg) || istype(value, /datum/msg))
		return value
	return fallback

/// The (entity, key) reads of the requirement, as list(datum, key) rows: what a waiting op subscribes to. Default: none.
/datum/entry/part/req/proc/read_keys(datum/act/op/A) as /list /*returns: list(tuple(/datum, text))*/
	return list()

/// The id a subtype can relax this requirement by: extend("cover.open", drop = "x").
/datum/entry/part/req/proc/req_id() as num|text
	return src.args ? src.args["id"] : null

/// The datum a requirement examines: ON_TARGET (default), ON_HOLDER, ON_ACTOR, ON_HELD.
/proc/op_subject(datum/act/op/A, on as num) as /datum
	switch(on)
		if(ON_HOLDER)
			return A.holder
		if(ON_ACTOR)
			return A.actor
		if(ON_HELD)
			return A.held_provider()
	return A.target

/// req(T, of = ON_HELD): the participant is of type T. A callback returns null to allow, or a refusal reason.
/// silent = TRUE refuses without telling the actor anything (a guard the old code refused with a bare return FALSE): the reason is the empty message.
/// Silence is only the missing chat message; whether the Menu hides the row is `fails`, which a silent req() defaults to FAILS_HIDDEN (a guard that says nothing
/// has no reason to show greyed) and `fails = FAILS_GREYED` overrides.
/proc/req(what /*: text|path|list(path) */, of = ON_HELD as num, because /*: text|path */ = null, id = null as text, silent = FALSE as num, fails = null as num) as /datum/entry/part
	if(silent && isnull(because))
		because = /datum/msg/req_silent
	if(silent && isnull(fails))
		fails = FAILS_HIDDEN // a guard that says nothing has no reason to show in the Menu either
	return req_fails_wrap(part_make(/datum/entry/part/req/generic, list("what" = what, "of" = of, "because" = because, "id" = id)), fails)

/datum/entry/part/req/generic
	part_name = "req"

/// A type match (req(/obj/item/x)) is about which thing it is, not what state it is in: FAILS_HIDDEN; a callback is a state: FAILS_GREYED.
/datum/entry/part/req/generic/fails_as()
	var/declared = src.args["fails"]
	if(!isnull(declared))
		return declared
	var/what = src.args["what"]
	return (ispath(what) || islist(what)) ? FAILS_HIDDEN : FAILS_GREYED

/datum/entry/part/req/generic/holds(datum/act/op/A)
	var/what = src.args["what"]
	if(ispath(what))
		var/datum/D = op_subject(A, src.args["of"])
		return !isnull(D) && istype(D, what)
	if(islist(what))
		var/datum/D2 = op_subject(A, src.args["of"])
		for(var/path in what)
			if(istype(D2, path))
				return TRUE
		return FALSE
	return isnull(op_call(A, what))

/datum/entry/part/req/generic/read_keys(datum/act/op/A)
	. = list()
	var/what = src.args["what"]
	if(istext(what) && copytext(what, 1, 5) != "cap:")
		if(istype(A, /datum/act/admission_query))
			return op_query_read_pairs(A, what)
		for(var/key in change_read_keys(A.holder, what, A))
			. += list(list(A.holder, key))

/datum/entry/part/req/generic/refusal(datum/act/op/A)
	if(!isnull(src.args["because"]))
		return ..()
	var/what = src.args["what"]
	if(ispath(what) || islist(what))
		return /datum/msg/req_wrong_item
	return req_refusal_value(op_call(A, what), default_reason)

/// A test of a key's value: a tracked var (nameof(v)), a stat id or a capability key id, read on the holder (of = ON_TARGET for the target).
/datum/entry/part/req/is
	part_name = "req_is"

/// req_is(KEY, value = TRUE, because =): the key's value is `value` (a boolean key is truthy or not).
/proc/req_is(key as num|text, value = TRUE as num, because /*: text|path */ = null, of = ON_HOLDER as num, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/is, list("key" = key, "value" = value, "because" = because, "of" = of, "id" = id)), fails)

/// req_stage(KEY, value): the key is exactly `value` (a stage of stages(), code/library/structures/stages.dm). req_is() reads TRUE and FALSE as
/// truthiness, so req_is(state, 1) also holds at 2; a stage compares exactly, and two req_stage() of one key with different values exclude each other
/// (op_cond_leaf_negates()), so the steps of one stage machine never clash.
/proc/req_stage(key as text, value as num, because /*: text|path */ = /datum/msg/req_wrong_state, of = ON_HOLDER as num, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/is/exact, list("key" = key, "value" = value, "because" = because, "of" = of, "id" = id)), fails)

/datum/entry/part/req/is/exact
	part_name = "req_stage"

/datum/entry/part/req/is/exact/holds(datum/act/op/A)
	return op_key_value(op_subject(A, src.args["of"]), src.args["key"]) == src.args["value"]

/// The current value of a key on an entity: a var name, a stat id or a capability key id.
/proc/op_key_value(datum/D, key as num|text) /*returns: field(D, key)|num|text|path|list(text = num)|null*/
	if(isnull(D))
		return null
	if(istext(key))
		return (key in D.vars) ? D.get_var_by_name(key) : null
	if(isnum(key))
		if(key >= STAT_ID_BASE && key < CAPKEY_ID_BASE)
			return stat_value(D, key)
		if(key > 255)
			return cap_key_get(D, key)
	return null

/datum/entry/part/req/is/holds(datum/act/op/A)
	var/datum/D = op_subject(A, src.args["of"])
	var/current = op_key_value(D, src.args["key"])
	var/wanted = src.args["value"]
	if(wanted == TRUE || wanted == FALSE)
		return !!current == !!wanted
	return current == wanted

/datum/entry/part/req/is/read_keys(datum/act/op/A)
	. = list()
	var/datum/D = op_subject(A, src.args["of"])
	if(D)
		for(var/key in change_read_keys(D, src.args["key"]))
			. += list(list(D, key))

/datum/entry/part/req/is/refusal(datum/act/op/A)
	if(src.args["because"])
		return ..()
	// A capability key's declared reason, for the test the capability usually makes.
	var/key = src.args["key"]
	if(isnum(key) && key > 255 && src.args["value"] == TRUE)
		return cap_key_reason(key) || /datum/msg/req_wrong_state
	return /datum/msg/req_wrong_state

/// req_at_least(KEY, n, because =): the key's number is at least n.
/proc/req_at_least(key as text, n as num, because /*: text|path */ = null, of = ON_HOLDER as num, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/at_least, list("key" = key, "n" = n, "because" = because, "of" = of, "id" = id)), fails)

/datum/entry/part/req/at_least
	part_name = "req_at_least"

/datum/entry/part/req/at_least/holds(datum/act/op/A)
	var/current = op_key_value(op_subject(A, src.args["of"]), src.args["key"])
	return isnum(current) && current >= src.args["n"]

/datum/entry/part/req/at_least/read_keys(datum/act/op/A)
	. = list()
	var/datum/D = op_subject(A, src.args["of"])
	if(D)
		for(var/key in change_read_keys(D, src.args["key"]))
			. += list(list(D, key))

/datum/entry/part/req/at_least/refusal(datum/act/op/A)
	if(src.args["because"])
		return ..()
	return /datum/msg/req_wrong_state

/// carried(): the item is held, worn or in a container the actor carries (wider than in_hand()).
/proc/carried(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/carried), fails)

/datum/entry/part/req/carried
	part_name = "carried"

/datum/entry/part/req/carried/holds(datum/act/op/A)
	var/datum/act_target = A.target
	if(!istype(act_target, /atom/movable))
		return FALSE
	var/atom/movable/AM = act_target
	if(!A.actor)
		return FALSE
	for(var/atom/up = AM.loc; up; up = up.loc)
		if(up == A.actor)
			return TRUE
		if(isturf(up))
			return FALSE
	return FALSE

/// req_capable(ignoring = ...): the actor can act now (no stun, restraint, absorption).
/proc/req_capable(ignoring = 0 as num, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/capable, list("ignoring" = ignoring)), fails)

/// Non-living actors have no living action-state gate. Living providers supply it.
/datum/proc/operation_actor_capable(ignoring as num) as num
	return TRUE

/// Authority is provided by the client role implementation.
/client/proc/operation_rights(required) as num
	return FALSE

/datum/entry/part/req/capable
	part_name = "req_capable"
	reads_actor = TRUE
	default_reason = /datum/msg/req_not_capable

/datum/entry/part/req/capable/read_keys(datum/act/op/A)
	. = list()
	if(A.actor)
		for(var/key in change_read_keys(A.actor, STAT_CAN_ACT))
			. += list(list(A.actor, key))

/datum/entry/part/req/capable/holds(datum/act/op/A)
	return !A.actor || A.actor.operation_actor_capable(src.args["ignoring"])

/proc/req_conscious(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/conscious), fails)

/datum/entry/part/req/conscious
	part_name = "req_conscious"
	reads_actor = TRUE
	default_reason = /datum/msg/req_not_capable

/datum/entry/part/req/conscious/read_keys(datum/act/op/A)
	return A.actor ? list(list(A.actor, "stat")) : list()

/datum/entry/part/req/conscious/holds(datum/act/op/A)
	var/mob/M = A.actor
	return !istype(M) || M.stat == CONSCIOUS

/proc/req_alive(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/alive), fails)

/datum/entry/part/req/alive
	part_name = "req_alive"
	reads_actor = TRUE
	default_reason = /datum/msg/req_not_capable

/datum/entry/part/req/alive/read_keys(datum/act/op/A)
	return A.actor ? list(list(A.actor, "stat")) : list()

/datum/entry/part/req/alive/holds(datum/act/op/A)
	var/mob/M = A.actor
	return !istype(M) || M.stat != DEAD

/// req_self(): the actor is the holder itself (a window or a link only its own mob uses).
/proc/req_self(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/self), fails)

/datum/entry/part/req/self
	part_name = "req_self"
	fails = FAILS_HIDDEN // who you are, not what state things are in
	reads_actor = TRUE
	default_reason = /datum/msg/req_silent

/datum/entry/part/req/self/read_keys(datum/act/op/A)
	return list()

/datum/entry/part/req/self/holds(datum/act/op/A)
	return !A.actor || A.actor == A.holder

/// req_actor_kind(types, because =, not = FALSE): the actor is one of the given kinds (a type or a list of types: /mob/living/silicon, /mob/observer).
/// With not = TRUE it refuses those kinds instead ("a cyborg can't do this"). In a when() it picks the op by who is acting; in needs() it
/// refuses everyone else with `because` (default: "That isn't something you can do."). The actor is the clicking mob, so it is never read from a var.
/proc/req_actor_kind(types /*: path|list(path) */, because /*: text|path */ = null, not = FALSE as num, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/actor_kind, list("types" = types, "because" = because, "not" = not, "id" = id)), fails)

/datum/entry/part/req/actor_kind
	part_name = "req_actor_kind"
	fails = FAILS_HIDDEN // who you are, not what state things are in
	default_reason = /datum/msg/op/wrong_actor

/datum/entry/part/req/actor_kind/holds(datum/act/op/A)
	var/datum/D = A.actor
	var/types = src.args["types"]
	var/match = FALSE
	if(!isnull(D))
		if(islist(types))
			for(var/path in types)
				if(istype(D, path))
					match = TRUE
					break
		else
			match = istype(D, types)
	return src.args["not"] ? !match : match

/// req_mutation(M, of = ON_ACTOR, because =): the participant (the actor by default) is a mob with mutation M (HULK, TK, ...): a hulk's smash,
/// a telekinetic's reach. In a when() it picks the op only for such an actor; in needs() it refuses everyone else. It reads the mob's conditions
/// key (MOB_KEY_CONDITIONS, published by add_mutation()/remove_mutation()), so a waiting op re-checks when the mutation comes or goes.
/proc/req_mutation(mutation as num, of = ON_ACTOR as num, because /*: text|path */ = null, id /*: text|num */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/mutation, list("mutation" = mutation, "of" = of, "because" = because, "id" = id)), fails)

/datum/entry/part/req/mutation
	part_name = "req_mutation"
	fails = FAILS_HIDDEN // who you are, not what state things are in
	default_reason = /datum/msg/req_failed

/datum/entry/part/req/mutation/read_keys(datum/act/op/A)
	var/datum/D = op_subject(A, src.args["of"])
	return D ? list(list(D, MOB_KEY_CONDITIONS)) : list()


/// req_adjacent(): the actor is next to the target.
/proc/req_adjacent(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/adjacent), fails)

/datum/entry/part/req/adjacent
	part_name = "req_adjacent"
	reads_actor = TRUE
	default_reason = /datum/msg/op/unreachable

/datum/entry/part/req/adjacent/read_keys(datum/act/op/A)
	. = list()
	if(A.actor)
		. += list(list(A.actor, OP_KEEP_MOVED))
	if(A.target)
		. += list(list(A.target, OP_KEEP_MOVED))

/datum/entry/part/req/adjacent/holds(datum/act/op/A)
	var/atom/T = A.target
	return !istype(T) || !A.actor || A.actor.Adjacent(T)

/// req_on_origin(origins, req = null): with one argument tests the origin of the input; with two, req applies only for those origins.
/proc/req_on_origin(origins as num, datum/entry/part/req/then_req = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/on_origin, list("origins" = origins), then_req ? list(then_req) : null), fails)

/datum/entry/part/req/on_origin
	part_name = "req_on_origin"
	fails = FAILS_HIDDEN // who you are, not what state things are in

/datum/entry/part/req/on_origin/holds(datum/act/op/A)
	var/origins = src.args["origins"]
	if(!length(children))
		return !!(A.origin & origins)
	if(!(A.origin & origins))
		return TRUE
	var/datum/entry/part/req/R = children[1]
	return R.holds(A)

/datum/entry/part/req/on_origin/derived_hides(datum/act/op/A)
	if(length(children))
		var/datum/entry/part/req/R = children[1]
		return R.hides_when_failed(A)
	return fails == FAILS_HIDDEN

/datum/entry/part/req/on_origin/can_hide()
	if(length(children))
		var/datum/entry/part/req/R = children[1]
		return R.can_hide()
	return ..()

/datum/entry/part/req/on_origin/refusal(datum/act/op/A)
	if(length(children))
		var/datum/entry/part/req/R = children[1]
		return R.refusal(A)
	return /datum/msg/op/no_binding

/// req_on_authority(authorities, req = null): the authority of the input.
/proc/req_on_authority(authorities as num, datum/entry/part/req/then_req = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/on_authority, list("authorities" = authorities), then_req ? list(then_req) : null), fails)

/datum/entry/part/req/on_authority
	part_name = "req_on_authority"
	fails = FAILS_HIDDEN // who you are, not what state things are in

/datum/entry/part/req/on_authority/holds(datum/act/op/A)
	var/auth = src.args["authorities"]
	if(!length(children))
		return !!(A.authority & auth)
	if(!(A.authority & auth))
		return TRUE
	var/datum/entry/part/req/R = children[1]
	return R.holds(A)

/datum/entry/part/req/on_authority/derived_hides(datum/act/op/A)
	if(length(children))
		var/datum/entry/part/req/R = children[1]
		return R.hides_when_failed(A)
	return fails == FAILS_HIDDEN

/datum/entry/part/req/on_authority/can_hide()
	if(length(children))
		var/datum/entry/part/req/R = children[1]
		return R.can_hide()
	return ..()

/datum/entry/part/req/on_authority/refusal(datum/act/op/A)
	if(length(children))
		var/datum/entry/part/req/R = children[1]
		return R.refusal(A)
	return /datum/msg/op/no_binding

/// req_rights(R_X): the actor has the admin right (an admin authority datum satisfies it).
/proc/req_rights(rights as num, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/rights, list("rights" = rights)), fails)

/datum/entry/part/req/rights
	part_name = "req_rights"
	fails = FAILS_HIDDEN // who you are, not what state things are in
	default_reason = /datum/msg/req_no_rights

/datum/entry/part/req/rights/holds(datum/act/op/A)
	if(A.authority & AUTH_ADMIN)
		return TRUE
	return !!A.actor?.client?.operation_rights(src.args["rights"])

/// req_topic_token(): the href that reached the op carries the actor's current admin token (`admin_token`). A forged, missing or stale token refuses
/// the op with MSG(op/topic_token); the refusal is also reported to the admins (op_topic_refused()), as an exploit attempt. The token is checked by the
/// holder's op_topic_token_ok(), so the engine knows nothing of who owns one. Not consumed: a panel's links stay valid until its holder rotates the token.
/proc/req_topic_token(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/topic_token, list()), fails)

/datum/entry/part/req/topic_token
	part_name = "req_topic_token"
	default_reason = /datum/msg/op/topic_token

/datum/entry/part/req/topic_token/holds(datum/act/op/A)
	var/list/href = A.topic_href()
	if(!length(href) || !A.holder || !A.actor)
		return FALSE
	return !!A.holder.op_topic_token_ok(A.actor, href["admin_token"])

/// req_topic_ok(): the holder says the clicking mob may use its links at all (op_topic_actor_ok(): the viewer's own client, the carrier of a PDA).
/// Closed unless the holder's type overrides it. Refused with MSG(op/topic_gate), or the reason the entry names.
/proc/req_topic_ok(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/topic_ok, list("because" = because)), fails)

/datum/entry/part/req/topic_ok
	part_name = "req_topic_ok"
	default_reason = /datum/msg/op/topic_gate

/datum/entry/part/req/topic_ok/holds(datum/act/op/A)
	return !!(A.holder && A.actor && A.holder.op_topic_actor_ok(A.actor))

/// req_full(nameof(rel)) / req_empty(nameof(rel)): a relation or list var is full (non-empty) or empty.
/proc/req_full(var_name as text, because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/rel_state, list("var" = var_name, "want_full" = TRUE, "because" = because)), fails)

/proc/req_empty(var_name as text, because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/rel_state, list("var" = var_name, "want_full" = FALSE, "because" = because)), fails)

/datum/entry/part/req/rel_state
	part_name = "req_rel"
	default_reason = /datum/msg/req_wrong_state

/datum/entry/part/req/rel_state/read_keys(datum/act/op/A)
	return A.holder ? list(list(A.holder, src.args["var"])) : list()

/datum/entry/part/req/rel_state/holds(datum/act/op/A)
	var/datum/D = A.holder
	var/value = (D && (src.args["var"] in D.vars)) ? D.get_var_by_name(src.args["var"]) : null
	var/full = islist(value) ? length(value) > 0 : !isnull(value)
	return full == src.args["want_full"]

/// not(x, because =): the negation. Of a requirement, a requirement (req_not); of a condition of the stat and activation layers (a var name,
/// a stat or key id, a condition tree), a condition tree, which has no reason to give (admission.md D1: one set of combinators).
/proc/not(cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, because /*: path */ = null) /*returns: list(text|num|/proc|/datum/entry/part|nested(text|num|/proc|/datum/entry/part|null))|/datum/entry/part*/
	if(istype(cond, /datum/entry/part/req))
		return req_not(cond, because)
	if(!isnull(because))
		CRASH("not(): because = is a requirement's reason; [cond] is a condition")
	return list("not", cond)

/// True when `x` is a condition of the stat and activation layers rather than a requirement part: a var name, a PROC_REF, a stat or key id, or a
/// condition tree (a list whose head is its text operator), or a simulation property condition (cond_measure(), an entry that is not a requirement).
/// all_of() and any_of() build a condition tree when any argument is one.
/proc/op_is_condition_form(x) as num
	if(isnull(x) || istype(x, /datum/entry/part/req))
		return FALSE
	if(islist(x))
		var/list/L = x
		if(!length(L))
			return FALSE
		if(istext(L[1]))
			return TRUE
		for(var/item in L)
			if(op_is_condition_form(item))
				return TRUE
		return FALSE
	return TRUE

/// A pooled op context for one evaluation outside an op: `holder`, `target` and `actor` set; the caller releases it (A.release()).
/proc/pooled_op_context(datum/holder, datum/target = null, mob/actor = null) as /datum/act/op
	var/datum/act/op/A = take(/datum/act/op)
	op_context_point(A, holder, target, actor)
	return A

/// Points an op context at `holder`, `target` and `actor` (null, null, null clears it): a pooled one at its take, the one condition_holds() reuses at
/// each evaluation.
/proc/op_context_point(datum/act/op/A, datum/holder, datum/target = null, mob/actor = null) as null
	A.holder = holder // ALLOW(ownership): a pooled context holds its entities for one evaluation and is reset on release
	A.target = target
	A.actor = actor

/// requirement_reason(R, holder, candidate, actor): why requirement R refuses `candidate` for `holder` now, or null (admission.md D2g). The candidate may
/// be anything a slot or an install takes: an atom, a datum (NIF software, a matter synth) or a type path (a shop asking "would this install" before it
/// charges). Pure: evaluated under the purity guard on a pooled op context (holder, target = candidate, actor).
/proc/requirement_reason(datum/entry/part/req/R, datum/holder, candidate, mob/actor = null) /*returns: text|path|/datum/msg|null*/
	if(!istype(R))
		CRASH("requirement_reason(): [R] is not a requirement")
	var/datum/act/op/A = pooled_op_context(holder, candidate, actor)
	try
		. = op_req_check(A, R)
	catch(var/exception/fault)
		A.release()
		throw fault
	A.release()

/// with_reason(r, because): the requirement r, refused with `because` instead of its own reason. A variadic proc cannot take a named argument it
/// does not declare (BYOND: "bad arg name"), so any_of()/all_of() have no because =; wrap them: with_reason(any_of(a, b), MSG(x)).
/proc/with_reason(datum/entry/part/req/inner, because /*: path */, fails = null as num) as /datum/entry/part
	if(!istype(inner))
		CRASH("with_reason(): [inner] is not a requirement")
	return req_fails_wrap(part_make(/datum/entry/part/req/with_reason, list("because" = because), list(inner)), fails)

/datum/entry/part/req/with_reason
	part_name = "with_reason"

/datum/entry/part/req/with_reason/read_keys(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return R.read_keys(A)

/datum/entry/part/req/with_reason/hidden_by_name(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return R.hidden_by_name(A)

/datum/entry/part/req/with_reason/derived_hides(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return R.hides_when_failed(A)

/datum/entry/part/req/with_reason/can_hide()
	var/datum/entry/part/req/R = children[1]
	return R.can_hide()

/datum/entry/part/req/with_reason/holds(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return R.holds(A)

/// req_not(r, because =): the negation of a requirement.
/proc/req_not(datum/entry/part/req/inner, because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/negation, list("because" = because), list(inner)), fails)

/datum/entry/part/req/negation
	part_name = "not"

/datum/entry/part/req/negation/read_keys(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return R.read_keys(A)

/datum/entry/part/req/negation/derived_hides(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return R.hides_when_failed(A) // the negation fails when the inner one holds: hidden when the inner is an identity test

/datum/entry/part/req/negation/can_hide()
	var/datum/entry/part/req/R = children[1]
	return R.can_hide()

/datum/entry/part/req/negation/holds(datum/act/op/A)
	var/datum/entry/part/req/R = children[1]
	return !R.holds(A)

/// all_of(r...): every requirement holds; the first failing one's reason is reported. With a condition among them, a condition tree.
/proc/all_of(... /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) /*returns: list(text|num|/proc|/datum/entry/part|nested(text|num|/proc|/datum/entry/part|null))|/datum/entry/part*/
	for(var/arg in args)
		if(op_is_condition_form(arg))
			return list("all") + args
	return part_make(/datum/entry/part/req/all, null, entry_flatten(args))

/datum/entry/part/req/all
	part_name = "all_of"

/datum/entry/part/req/all/read_keys(datum/act/op/A)
	. = list()
	for(var/datum/entry/part/req/R as anything in children)
		. += R.read_keys(A)

/datum/entry/part/req/all/holds(datum/act/op/A)
	for(var/datum/entry/part/req/R as anything in children)
		if(!R.holds(A))
			return FALSE
	return TRUE

/datum/entry/part/req/all/hidden_by_name(datum/act/op/A)
	for(var/datum/entry/part/req/R as anything in children)
		if(!R.holds(A))
			return R.hidden_by_name(A)
	return part_name

/// Hidden when the first failing branch (the one whose reason is reported) is hidden.
/datum/entry/part/req/all/derived_hides(datum/act/op/A)
	for(var/datum/entry/part/req/R as anything in children)
		if(!R.holds(A))
			return R.hides_when_failed(A)
	return FALSE

/datum/entry/part/req/all/refusal(datum/act/op/A)
	for(var/datum/entry/part/req/R as anything in children)
		if(!R.holds(A))
			return R.refusal(A)
	return default_reason

/// any_of(r...): at least one holds; the reasons are joined ("needs a wrench or a welder"). With a condition among them, a condition tree.
/proc/any_of(... /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) /*returns: list(text|num|/proc|/datum/entry/part|nested(text|num|/proc|/datum/entry/part|null))|/datum/entry/part*/
	for(var/arg in args)
		if(op_is_condition_form(arg))
			return list("any") + args
	return part_make(/datum/entry/part/req/any, null, entry_flatten(args))

/datum/entry/part/req/any
	part_name = "any_of"

/datum/entry/part/req/any/read_keys(datum/act/op/A)
	. = list()
	for(var/datum/entry/part/req/R as anything in children)
		. += R.read_keys(A)

/datum/entry/part/req/any/holds(datum/act/op/A)
	for(var/datum/entry/part/req/R as anything in children)
		if(R.holds(A))
			return TRUE
	return FALSE

/// Hidden only when every branch that failed is hidden: one greyed branch might open, so the row stays listed.
/datum/entry/part/req/any/derived_hides(datum/act/op/A)
	for(var/datum/entry/part/req/R as anything in children)
		if(R.holds(A))
			return FALSE
		if(!R.hides_when_failed(A))
			return FALSE
	return length(children) > 0

/datum/entry/part/req/any/refusal(datum/act/op/A)
	var/list/texts /*: list(null|text) */ = list()
	var/has_silent_refusal = FALSE
	for(var/datum/entry/part/req/R as anything in children)
		var/raw_reason = R.refusal(A)
		var/why = reason_text(raw_reason)
		if(!isnull(raw_reason) && istext(why) && !length(why))
			has_silent_refusal = TRUE
		if(why && !(why in texts))
			texts += why
	if(length(texts))
		return jointext(texts, " or ")
	return has_silent_refusal ? /datum/msg/req_silent : default_reason

/// Does anything of `holder` listen for `notice_type`? (an op that only publishes a notice is offered only where a hook hears it.)
/proc/op_notice_wanted(datum/D, notice_type /*: path */) as num
	return notice_wanted(D, notice_type)

/// A requirement as a boolean in an op's context.
/proc/op_req_holds(datum/act/op/A, requirement /*: /datum/entry/part/req */) as num
	lookup_reads_prepare(A.holder, A)
	op_pure_begin()
	. = op_req_holds_eval(A, requirement)
	op_pure_end()

/proc/op_req_holds_eval(datum/act/op/A, requirement /*: /datum/entry/part/req */) as num
	if(istype(requirement, /datum/entry/part/req))
		var/datum/entry/part/req/R = requirement
		return R.holds(A)
	return !!requirement

/// The /datum/msg type (or text) a failed requirement reports.
/proc/op_req_refusal(datum/act/op/A, requirement /*: /datum/entry/part/req */) /*returns: text|path|/datum/msg*/
	lookup_reads_prepare(A.holder, A)
	op_pure_begin()
	. = op_req_refusal_eval(A, requirement)
	op_pure_end()

/proc/op_req_refusal_eval(datum/act/op/A, requirement /*: /datum/entry/part/req */) /*returns: text|path|/datum/msg*/
	if(istype(requirement, /datum/entry/part/req))
		var/datum/entry/part/req/R = requirement
		return R.refusal(A)
	return /datum/msg/req_failed

/// The id a requirement may be relaxed by (extend(key, drop = "id")).
/proc/op_req_id(requirement /*: /datum/entry/part/req */) as num|text
	if(istype(requirement, /datum/entry/part/req))
		var/datum/entry/part/req/R = requirement
		return R.req_id()
	return null

/mob/proc/op_has_mutation(mutation) as num
	return FALSE
/datum/entry/part/req/mutation/holds(datum/act/op/A)
	var/mob/M = op_subject(A, src.args["of"])
	return istype(M) && M.op_has_mutation(src.args["mutation"])

/// Sample admission state without subscribing to it. Immediate requirements sample on each
/// input, and menus containing a sample are rebuilt on each read. For a question which
/// waits, only sample state effectively fixed while it is open; mutable waiting conditions
/// need TRACKED state or an accessor with READS_AS so they can be rechecked when changed.
/proc/read_once(value) /*returns: param(value)*/
	READS_FROM() // by design: nothing inside the call subscribes (sem/reads mutes its argument)
	// The menu is an admission read too. A non-subscribing input cannot use its generation cache.
	// Mark enclosing menu reads: a requirement may inspect another menu transitively.
	var/list/frame = GLOB.op_menu_read_frame
	while(frame)
		frame[2] = TRUE
		frame = frame[1]
	return value
