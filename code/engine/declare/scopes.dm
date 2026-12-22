// Scopes of an activation (doc/rewrite/final_api.html, section 5 "Scoped activation (X1)"; section 11 "Mobs", section 6 "Order for one
// instance"). An activation's scope says what ends it besides revoke(): its source (the default), the time an item spends in a slot,
// a condition, or a relation naming a value (a species change is a relation write, and an edge of the graph). Nothing polls: a scope
// changes when the write that changes it runs.

/// The engine's work on a holder when it initializes (capability hooks, relation-scoped grants of the value a relation starts with).
/// Called from the lifecycle's init step for a type whose table has any (own_table.engine_init).
/proc/engine_holder_init(datum/holder, mapload as num) as null
	var/datum/type_table/T = table_of(holder)
	var/datum/init_plan/P = init_plan_of(holder, T) // null only while the declaration globals are still being made: the discovery below runs then
	if(P)
		engine_holder_init_planned(holder, mapload, T, P)
		return
	if(T.hook_flags & ENGINE_HOOK_SLOT_STARTS)
		slot_starts_init(holder, T) // starting contents first: on_holder_init sees them
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_CAPABILITY))
		var/datum/capability/def = C.item
		if(def.holder_hooks & HOLDER_HOOK_INIT)
			def.run_holder_hook(holder, mapload, HOLDER_HOOK_INIT)
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_REL_GRANTS))
		var/datum/entry/E = C.item
		activations_relation_changed(holder, E.args["var"], TRUE)
	if(T.hook_flags & ENGINE_HOOK_STATS)
		stat_holder_init(holder, mapload)
	if(T.hook_flags & ENGINE_HOOK_MODES)
		modes_init(holder, T)
	hooks_change_baseline(holder)
	if(T.hook_flags & ENGINE_HOOK_COND_SCOPED)
		activations_cond_init(holder, T)
	type_every_arm(holder, T)
	if(T.hook_flags & ENGINE_HOOK_LIFEFORMS)
		lifeform_init(holder, mapload) // contents, languages, starting state, derived values, registries, radio, adjacency, scopes
	if((T.hook_flags & ENGINE_HOOK_AFTER_INIT) && isatom(holder))
		after_init_note(holder, mapload) // a plain datum's is armed by make() (code/engine/actions/after_init.dm)
	if(isatom(holder))
		verb_entries_init(holder)

/// Before the base body of Initialize runs: for work the parent's init reads (a part made in nullspace).
/proc/engine_holder_preinit(datum/holder, mapload as num) as null
	var/datum/type_table/T = table_of(holder)
	if(T.hook_flags & ENGINE_HOOK_LIFEFORMS)
		lifeform_preinit(holder, mapload) // params, per_type tables, rolls: before the parent's init code reads them
	var/datum/init_plan/P = init_plan_of(holder, T)
	if(P)
		for(var/datum/capability/def as anything in P.preinit_caps)
			def.run_holder_hook(holder, mapload, HOLDER_HOOK_PREINIT)
		return
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_CAPABILITY))
		var/datum/capability/def = C.item
		if(def.holder_hooks & HOLDER_HOOK_PREINIT)
			def.run_holder_hook(holder, mapload, HOLDER_HOOK_PREINIT)

/// engine_holder_init() replayed from the type's compiled plan (init_plan.dm): the same steps in the same order, nothing discovered per instance.
/proc/engine_holder_init_planned(datum/holder, mapload as num, datum/type_table/T, datum/init_plan/P) as null
	var/flags = P.hook_flags
	// A step the type's plan has no work for is not entered, so an inert type (space) pays for neither the step nor its boot timer.
	if(flags & ENGINE_HOOK_SLOT_STARTS)
		BOOT_PHASE_BEGIN(bp_starts)
		slot_starts_init(holder, T)
		BOOT_PHASE_END(bp_starts, "engine_init: slot starts" + BOOT_KIND(holder), holder)
	if(P.init_caps)
		BOOT_PHASE_BEGIN(bp_caps)
		for(var/datum/capability/def as anything in P.init_caps)
			def.run_holder_hook(holder, mapload, HOLDER_HOOK_INIT)
		BOOT_PHASE_END(bp_caps, "engine_init: capability on_holder_init" + BOOT_KIND(holder), holder)
	if(P.rel_grant_vars)
		BOOT_PHASE_BEGIN(bp_rels)
		for(var/var_name in P.rel_grant_vars)
			activations_relation_changed(holder, var_name, TRUE)
		BOOT_PHASE_END(bp_rels, "engine_init: relation grants" + BOOT_KIND(holder), holder)
	if(flags & ENGINE_HOOK_STATS)
		BOOT_PHASE_BEGIN(bp_stats)
		stat_holder_init(holder, mapload)
		BOOT_PHASE_END(bp_stats, "engine_init: stat_holder_init" + BOOT_KIND(holder), holder)
	if(flags & ENGINE_HOOK_MODES)
		BOOT_PHASE_BEGIN(bp_modes)
		modes_init(holder, T)
		BOOT_PHASE_END(bp_modes, "engine_init: modes_init" + BOOT_KIND(holder), holder)
	if(P.change_baseline)
		BOOT_PHASE_BEGIN(bp_baseline)
		hooks_change_baseline(holder)
		BOOT_PHASE_END(bp_baseline, "engine_init: hooks_change_baseline" + BOOT_KIND(holder), holder)
	if(flags & ENGINE_HOOK_COND_SCOPED)
		BOOT_PHASE_BEGIN(bp_cond)
		activations_cond_init(holder, T)
		BOOT_PHASE_END(bp_cond, "engine_init: activations_cond_init" + BOOT_KIND(holder), holder)
	if(P.every_arm)
		BOOT_PHASE_BEGIN(bp_every)
		type_every_arm(holder, T)
		BOOT_PHASE_END(bp_every, "engine_init: type_every_arm" + BOOT_KIND(holder), holder)
	if(flags & ENGINE_HOOK_LIFEFORMS)
		BOOT_PHASE_BEGIN(bp_life)
		lifeform_init(holder, mapload)
		BOOT_PHASE_END(bp_life, "engine_init: lifeform_init" + BOOT_KIND(holder), holder)
	if((flags & ENGINE_HOOK_AFTER_INIT) && isatom(holder))
		BOOT_PHASE_BEGIN(bp_after)
		after_init_note(holder, mapload)
		BOOT_PHASE_END(bp_after, "engine_init: after_init_note" + BOOT_KIND(holder), holder)
	if(P.verb_entries)
		BOOT_PHASE_BEGIN(bp_verbs)
		verb_entries_init(holder)
		BOOT_PHASE_END(bp_verbs, "engine_init: verb_entries_init" + BOOT_KIND(holder), holder)

/// The destroy transaction: on_holder_destroy of each capability, then every activation ends (activations_teardown).
/proc/engine_holder_destroy(datum/holder) as null
	var/datum/type_table/T = type_table_store?[holder.type]
	if(!T)
		return
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_CAPABILITY))
		var/datum/capability/def = C.item
		if(def.holder_hooks & HOLDER_HOOK_DESTROY)
			def.run_holder_hook(holder, FALSE, HOLDER_HOOK_DESTROY)
	if(T.hook_flags & ENGINE_HOOK_LIFEFORMS)
		lifeform_destroy(holder)


/// Runs the capability's lifecycle hook for holder with a reused evaluation context (A.holder and A.cap set, A.mapload while the
/// map loads).
/datum/capability/proc/run_holder_hook(datum/holder, mapload as num, which as num) as null
	var/datum/act/eval/A = take(/datum/act/eval)
	A.holder = holder // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	A.cap = src
	A.mapload = mapload
	switch(which)
		if(HOLDER_HOOK_PREINIT)
			on_holder_preinit(A)
		if(HOLDER_HOOK_INIT)
			on_holder_init(A)
		if(HOLDER_HOOK_DESTROY)
			on_holder_destroy(A)
	A.release()

/datum/act/eval
	/// TRUE while the map loads (capability init hooks).
	var/mapload = FALSE as num

/datum/capability
	/// HOLDER_HOOK_* bits: which of the lifecycle hooks below this definition overrides (the lifecycle skips the capability otherwise).
	var/holder_hooks = 0 as num

/// The hooks of a capability with code of its own, all x(datum/act/A) with A.holder and A.cap set: `on_holder_preinit` runs before the
/// parent type's init code reads the holder, `on_holder_init` after the capability is initialized, `on_holder_destroy` first in the
/// destroy transaction. The order inside Initialize: on_holder_preinit, the base body (starting contents), on_holder_init, then the type's own
/// code after its ..() (doc section 6, "Order for one instance"). The datum form's legacy_holder_init(holder, mapload) is the legacy capability list's hook.
/datum/capability/proc/on_holder_preinit(datum/act/eval/A) as null
	return

/datum/capability/proc/on_holder_init(datum/act/eval/A) as null
	return

/datum/capability/proc/on_holder_destroy(datum/act/eval/A) as null
	return

// ---- relation scope: species_capabilities() ----

/// The entry kinds of a relation-granted value's own list that work on the holder (relation_scope_capabilities()).
GLOBAL_LIST_INIT(relation_scope_kinds, list(ENTRY_PROVIDES, "contributes", ENTRY_EXTEND, ENTRY_ON_NOTICE, ENTRY_ON_CHANGE, "every")) //: list(text)

/**
 * holder.var_name (a relation) was written. The grants it drives, rel_grants(nameof(var)) entries of the holder's table, are re-made:
 * what the old value granted ends, then each capability the new value's own CAPABILITIES list declares is granted, sourced by the new
 * value and scoped to the relation. A species change is therefore a relation write, and everything the old species gave goes in the
 * same step.
 */
/proc/activations_relation_changed(datum/holder, var_name as text, init = FALSE as num) as null
	if(!holder || (QDELETED(holder) && !init))
		return
	var/datum/type_table/T = type_table_store?[holder.type]
	if(!T)
		if(!init)
			return
		T = table_of(holder)
	if(!T.rel_grant_vars || !(var_name in T.rel_grant_vars))
		return
	var/datum/rx_state/rx = rx_of(holder)
	// End the grants the previous value made.
	for(var/datum/activation/A as anything in rx.activations?.Copy())
		if(A.scope == SCOPE_RELATION && A.scope_data == var_name)
			activation_end(A)
	var/datum/value = holder.get_var_by_name(var_name)
	if(!isdatum(value) || QDELETED(value))
		return
	for(var/datum/capability/def as anything in relation_scope_capabilities(value))
		activation_attach(holder, def, value, null, SCOPE_RELATION, var_name, null)
	log_world("GRANTS: [holder.type] now gets what [value.type] declares through [var_name]")

/// What a value granted through a relation (a species) brings its holder: each capability its own CAPABILITIES list names, and every other entry
/// that works on a holder (a provider such as hands(), a contribution, a hook, an every()) together in one capability of triggers only, so the
/// relation scopes them like any grant and one teardown path ends them. An entry inside a when() keeps its condition. Built once per value type.
/proc/relation_scope_capabilities(datum/value) as /list /*returns: list(/datum/capability)*/
	var/static/list/known = list()
	var/list/cached = known[value.type]
	if(!isnull(cached))
		return cached
	var/datum/type_table/value_table = table_of(value)
	. = list()
	var/list/loose /*: list(/datum/entry) */ = list()
	for(var/datum/centry/C as anything in value_table.items)
		if(istype(C.item, /datum/capability))
			if(isnull(C.owner))
				. += C.item
			continue
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		if(!isnull(C.owner) || !(E.kind in GLOB.relation_scope_kinds))
			continue
		var/datum/entry/wrapped = E
		for(var/i in length(C.whens) to 1 step -1)
			var/datum/entry/W = C.whens[i]
			wrapped = entry_make(ENTRY_WHEN, null, W.args, list(wrapped))
		loose += wrapped
	if(length(loose))
		. += hook_capability_of(loose, FALSE)
	known[value.type] = .

// ---- slot scope: while_slotted() ----

/// `item` was put into `holder`'s slot `slot_id` (the ledger's note_enter() and reslot() call this for every real slot move). The while_slotted
/// entries of the item's type (ON_HOLDER) are granted to the holder with the item as source, and those of the holder's type (ON_CONTENTS) to the
/// item with the holder as source, both for exactly the item's time in the slot and bound to it. A type with no while_slotted entry costs two
/// flag reads.
///
/// A while_slotted entry inside when(cond, ...) applies only while the condition holds on the side that declares it (the holder for ON_CONTENTS,
/// the item for ON_HOLDER): a stasis bed's when(STAT_OPERABLE, while_slotted(SLOT_X, ..., on = ON_CONTENTS)) holds its occupant only while the
/// bed works. The condition's reads, and the var a contribution inside reads (contributes(STAT_X, nameof(v)): v is a var of the declaring side),
/// are watched by on_change hooks that table_slot_gates() adds to the declaring type, and activations_slot_regate() re-applies the scope when one
/// changes.
/proc/activations_slot_enter(datum/item, datum/holder, slot_id as text) as null
	if(QDELETED(item) || QDELETED(holder))
		return
	var/datum/type_table/item_table = table_of(item)
	if(item_table.has_slotted)
		for(var/datum/centry/C as anything in compiled_entries(item_table, ENTRY_WHILE_SLOTTED))
			var/datum/entry/E = C.item
			if(E.args["on"] != ON_HOLDER || !slot_matches(E.args["slot"], slot_id, holder))
				continue
			slot_scope_apply(holder, item, slot_id, C)
	var/datum/type_table/holder_table = table_of(holder)
	if(holder_table.has_slotted)
		for(var/datum/centry/C as anything in compiled_entries(holder_table, ENTRY_WHILE_SLOTTED))
			var/datum/entry/E = C.item
			if(E.args["on"] != ON_CONTENTS || !slot_matches(E.args["slot"], slot_id, holder))
				continue
			slot_scope_apply(item, holder, slot_id, C)

/// Attaches what one while_slotted entry (centry C, declared by `source`'s type) gives `target`, when its when() conditions hold on `source`.
/proc/slot_scope_apply(datum/target, datum/source, slot_id as text, datum/centry/C) as null
	if(length(C.whens) && !op_whens_hold(source, C.whens))
		return
	for(var/datum/capability/child as anything in slot_scope_capabilities(C.item))
		activation_attach(target, child, source, null, SCOPE_SLOT, slot_id, null)

/// Ends what one while_slotted entry (centry C, declared by `source`'s type) gave `target` in `slot_id`.
/proc/slot_scope_end(datum/target, datum/source, slot_id as text, datum/centry/C) as null
	if(!target.rx?.activations)
		return
	var/list/defs /*: list(/datum/capability|/datum/capability/hook|null) */ = slot_scope_capabilities(C.item)
	for(var/datum/activation/A as anything in target.rx.activations.Copy())
		if(!A.dead && A.scope == SCOPE_SLOT && A.scope_data == slot_id && A.source == source && (A.def in defs))
			activation_end(A)

/// A watched input of a gated or reading while_slotted entry of `declarer`'s type state_changed (the on_change hooks of table_slot_gates()): each such
/// entry's scope is re-applied to what it covers now, so the condition and the read value are the current ones. Ending and re-attaching inside
/// one trigger leaves a stat that did not move where it was.
/proc/activations_slot_regate(datum/declarer) as null
	if(!isatom(declarer) || QDELETED(declarer))
		return
	var/atom/movable/side = declarer
	var/datum/type_table/T = table_of(side)
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_WHILE_SLOTTED))
		if(!slot_scope_watched(C))
			continue
		var/datum/entry/E = C.item
		if(E.args["on"] == ON_CONTENTS)
			var/datum/ledger/L = side.containment_ledger()
			for(var/slot_id in L?.slots)
				if(!slot_matches(E.args["slot"], slot_id, side))
					continue
				for(var/atom/movable/inside as anything in L.slots[slot_id])
					slot_scope_end(inside, side, slot_id, C)
					slot_scope_apply(inside, side, slot_id, C)
			continue
		var/atom/container = istype(side) ? side.loc : null
		var/datum/ledger/outer = container?.containment_ledger()
		var/list/entry = outer?.entries[side]
		if(!entry || !slot_matches(E.args["slot"], entry[LEDGER_E_SLOT], container))
			continue
		slot_scope_end(container, side, entry[LEDGER_E_SLOT], C)
		slot_scope_apply(container, side, entry[LEDGER_E_SLOT], C)

/// The on_change handler table_slot_gates() gives a declaring type: A.holder's watched slot scopes are re-applied.
/proc/activations_slot_regate_hook(datum/act/A) as null
	activations_slot_regate(A.holder)

/// The inputs a while_slotted entry is re-applied on: its when() conditions, and the vars of the declaring side its contributions read. Empty for
/// an entry that never changes while the item stays (the common case).
/proc/slot_scope_inputs(datum/centry/C, datum/type_table/T = null) as /list /*returns: list(text)*/
	. = list()
	for(var/datum/entry/W as anything in C.whens)
		. += list(W.args["cond"])
		if(T)
			. |= slot_scope_stat_reads(T, W.args["cond"])
	var/datum/entry/E = C.item
	for(var/datum/entry/child in E.children)
		if(child.kind == "contributes" && istext(child.args["value"]) && length(child.args["value"]))
			. += child.args["value"]

/// The vars the type's own contributions to the stats in `cond` read (contributes(..., reads = list(...)), a var value): a stat a legacy bit feeds is
/// recomputed when it is read, not when the bit changes, so the gate also watches the bits (a machine's STAT_OPERABLE reads `stat`).
/proc/slot_scope_stat_reads(datum/type_table/T, cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) as /list /*returns: list(text)*/
	. = list()
	if(islist(cond))
		var/list/tree = cond
		for(var/i in 2 to length(tree))
			. |= slot_scope_stat_reads(T, tree[i])
		return
	if(!isnum(cond) || !stat_def_of(cond))
		return
	for(var/datum/centry/C as anything in compiled_entries(T, "contributes"))
		var/datum/entry/E = C.item
		if(E.args["stat"] != cond)
			continue
		for(var/read in E.args["reads"])
			if(istext(read) && !findtext(read, "."))
				. |= read

/proc/slot_scope_watched(datum/centry/C) as num
	return length(slot_scope_inputs(C)) > 0

/// The while_slotted entries of a compiled table that are gated or read a var get one on_change hook per input on the declaring type, so a change
/// of the condition or of the value re-applies the scope (activations_slot_regate()). Each hook is added once: a subtype's table, copied from its
/// parent's, already carries its parent's.
/proc/table_slot_gates(datum/type_table/T) as null
	var/list/have = null
	for(var/datum/centry/C as anything in T.items)
		if(istext(C.eff_key) && findtext(C.eff_key, "slot_gate:") == 1)
			LAZYSET(have, C.eff_key, TRUE)
	for(var/datum/centry/C as anything in T.items.Copy())
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		if(E.kind != ENTRY_WHILE_SLOTTED)
			continue
		var/list/inputs = slot_scope_inputs(C, T)
		for(var/i in 1 to length(inputs))
			var/gate_key = "slot_gate:[E.sig]:[i]"
			if(LAZYACCESS(have, gate_key))
				continue
			LAZYSET(have, gate_key, TRUE)
			table_add_item(T, on_change(inputs[i], ANY, then(GLOBAL_PROC_REF(activations_slot_regate_hook))), C.origin, null, null, gate_key)

/// `item` left `holder`'s slot `slot_id`, however it left: everything the slot scoped goes at once.
/proc/activations_slot_exit(datum/item, datum/holder, slot_id as text) as null
	// Only what a while_slotted entry could have made is looked for: a type that declares none holds none.
	if(holder.rx?.activations && table_of(item).has_slotted)
		for(var/datum/activation/A as anything in holder.rx.activations.Copy())
			if(A.scope == SCOPE_SLOT && A.scope_data == slot_id && A.source == item)
				activation_end(A)
	if(item.rx?.activations && table_of(holder).has_slotted)
		for(var/datum/activation/A as anything in item.rx.activations.Copy())
			if(A.scope == SCOPE_SLOT && A.scope_data == slot_id && A.source == holder)
				activation_end(A)

/// Does a while_slotted entry's slot id cover the slot an item went into? An entry may name a family of slots (a list of ids), or SLOT_ANY_WORN
/// (any slot of the holder that is worn equipment) or SLOT_ANY_HELD (any hand).
/proc/slot_matches(entry_slot as text, slot_id as text, atom/holder) as num
	if(islist(entry_slot))
		return slot_id in entry_slot
	if(entry_slot == SLOT_ANY_WORN || entry_slot == SLOT_ANY_HELD || entry_slot == SLOT_ANY_CARRIED)
		var/datum/relation_definition/slot/def = holder?.containment_ledger()?.def_by_id(slot_id)
		if(!def)
			return FALSE
		if(entry_slot == SLOT_ANY_HELD)
			return def.is_hand_provider_slot()
		if(entry_slot == SLOT_ANY_CARRIED)
			return def.is_carried_provider_slot()
		return def.is_worn_provider_slot()
	return entry_slot == slot_id

/// The capabilities a while_slotted entry applies: each capability child as it is, and every other entry (a hook, a contribution) together in one
/// capability of triggers only (hook_capability()), so the slot scopes them like any grant and one teardown path ends them.
/proc/slot_scope_capabilities(datum/entry/E) as /list /*returns: list(/datum/capability|/datum/capability/hook|null)*/
	. = list()
	var/list/loose /*: list(/datum/entry) */ = list()
	for(var/child in E.children)
		if(istype(child, /datum/capability))
			. += child
		else
			loose += child
	if(length(loose))
		. += hook_capability_of(loose, FALSE)

/// Slot families expose provider scopes without importing a gameplay body model.
/datum/relation_definition/slot/proc/is_hand_provider_slot() as num
	return FALSE

/datum/relation_definition/slot/proc/is_carried_provider_slot() as num
	return FALSE

/datum/relation_definition/slot/proc/is_worn_provider_slot() as num
	return FALSE

// ---- compiled pool resets of the hot evaluation contexts (code/engine/state/pool.dm, pool_reset_direct()) ----
// Every capability hook, condition and notice takes and releases one of these (387 k at a full-map boot); the generic reset wrote each field through
// D.vars by name. /datum/act's own fields are in code/host/acts/context.dm; a field added there and not here fails the test build's check.

/datum/act/eval/pool_reset_direct()
	if(type != /datum/act/eval)
		return FALSE // a subtype (every /datum/notice) adds fields of its own: the generic reset covers them
	holder = null // ALLOW(ownership): a pooled context drops the entity it held for one trigger as it is released
	cap = null
	activation = null // ALLOW(ownership): a pooled context drops the entity it held for one trigger as it is released
	source = null // ALLOW(ownership): a pooled context holds its entities for one trigger and is reset on release
	dt = initial(dt)
	actor = null // ALLOW(ownership): a pooled context drops the entity it held for one trigger as it is released
	observer = FALSE
	output_window_id = null
	output_full = FALSE
	authority = initial(authority)
	mapload = FALSE
	return TRUE

/datum/act/notice/pool_reset_direct()
	if(type != /datum/act/notice)
		return FALSE // a subtype (every /datum/notice) adds fields of its own: the generic reset covers them
	holder = null // ALLOW(ownership): a pooled context drops the entity it held for one trigger as it is released
	cap = null
	activation = null // ALLOW(ownership): a pooled context drops the entity it held for one trigger as it is released
	source = null // ALLOW(ownership): a pooled context holds its entities for one trigger and is reset on release
	target = null // ALLOW(ownership): a pooled context drops the entity it held for one trigger as it is released
	outcome = initial(outcome)
	refusal = initial(refusal)
	return TRUE

/// Exact type only. Action.release() has already detached held and dragged.
/// Subtypes still use their own complete field plan. The pool checks these
/// defaults against that plan in unit builds.
/// For borrowed entities retain the pool plan writer, reading the field directly.
/datum/act/op/pool_reset_direct()
	if(type != /datum/act/op)
		return FALSE
	if(!isnull(holder))
		set_var_by_name(nameof(holder), null)
	cap = null
	if(!isnull(activation))
		set_var_by_name(nameof(activation), null)
	if(!isnull(source))
		set_var_by_name(nameof(source), null)
	target = null
	actor = null
	origin = null
	provider = null
	authority = null
	rolled = TRUE
	outcome = null
	reason = null
	reply = null
	src.args = null
	if(!isnull(wearer))
		set_var_by_name(nameof(wearer), null)
	if(!isnull(mover))
		set_var_by_name(nameof(mover), null)
	if(!isnull(destination))
		set_var_by_name(nameof(destination), null)
	slot_id = null
	requirement_channel = null
	query_options = null
	set_key(null)
	if(!isnull(target_atom))
		set_var_by_name(nameof(target_atom), null)
	if(!isnull(request))
		set_var_by_name(nameof(request), null)
	if(!isnull(answer))
		set_var_by_name(nameof(answer), null)
	captured_values = null
	laps_done = 0
	held_name = null
	target_name = null
	actor_name = null
	if(!isnull(oplan))
		set_var_by_name(nameof(oplan), null)
	if(!isnull(binding))
		set_var_by_name(nameof(binding), null)
	if(!isnull(result))
		set_var_by_name(nameof(result), null)
	reservations = null
	log_lines = null
	if(!isnull(pending))
		set_var_by_name(nameof(pending), null)
	ordered_args = null
	started = 0
	passed = 0
	step_answers = null
	return TRUE
