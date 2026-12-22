// Declared relations and their write verbs (doc/rewrite/final_api.html, section 6 "References and lifecycle", section 4 "Per-instance
// lists"; section 19 "E1, declarations": "relation entries (ref_*, owns_*, link, slot) and the rel_* writers over today's ownership
// store, with teardown's destroy transaction; LIST_STATE with its four dimensions; init forms").
//
// The relation entries of a CAPABILITIES list (ref_one, ref_many, owns_one, owns_many, link) are turned into the entries of today's
// ownership table (code/engine/refs/table.dm), so the destroy transaction, the reverse indexes and the teardown guard keep working
// unchanged: a declared owned var is torn down by its on_destroy, a reference is cleared when the other end dies. The write verbs
// below are the design's one set: each dispatches on the declared kind, so the caller never remembers how a var was declared.

/// Applies a declared on_destroy to the legacy policy ids.
/proc/relation_policy(on_destroy as num) as num
	switch(on_destroy)
		if(ON_DESTROY_SPILL)
			return OWN_SPILL
		if(ON_DESTROY_CONTAINED)
			return OWN_CONTAINED
		if(ON_DESTROY_PRIVATE_COPY)
			return OWN_PRIVATE_COPY
		if(ON_DESTROY_HAND_OVER)
			return OWN_HAND_OVER
	return OWN_DELETE

/// The own entries one type's compiled table declares, in declaration order: what build_own_table() reads of its CAPABILITIES block.
/proc/table_own_entries(datum/type_table/T) as /list /*returns: list(/datum/entry)*/
	if(!isnull(T.own_entries))
		return T.own_entries
	T.own_entries = table_own_entries_compute(T)
	return T.own_entries

/datum/type_table
	/// table_own_entries()'s result, made on first use: a pure function of the (immutable) table, shared by every type that shares it.
	var/list/own_entries //: list(/datum/entry)
	/// The OWNS_ONE/OWNS_MANY entries of the table, in order (table_owns_entries()), made on first use.
	var/list/owns_scan //: list(/datum/entry)
	/// table_hook_flags() once the stat definitions it reads exist (table_hook_flags_cached()), else null.
	var/hook_flags_cached as num|null

/// The uncached walk behind table_own_entries(); the equality test runs it against the cache.
/proc/table_own_entries_compute(datum/type_table/T) as /list /*returns: list(/datum/own_entry|null)*/
	. = list()
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		switch(E.kind)
			if(ENTRY_REF_ONE, ENTRY_REF_MANY)
				var/list/ref_args = E.args
				if(ref_args["weak"])
					. += _own_entry(ref_args["var"], list(OWNK_WEAK, null, null, null, E.kind == ENTRY_REF_MANY, null, null, null, ref_args["type"]), FALSE, FALSE, FALSE)
					continue
				var/by = ref_args["by"]
				var/on_deleted = ref_args["on_other_deleted"] == OTHER_DELETE_ME ? DELETE_ME : CLEAR
				. += _rel_decl(ref_args["var"], E.kind == ENTRY_REF_MANY, ref_args["type"], null, on_deleted, ref_args["on_unlink"], by, by ? ref_args["type"] : null, null, FALSE, FALSE, FALSE, ref_args["unindexed"])
				if(E.kind == ENTRY_REF_ONE && !isnull(ref_args["starts"]))
					. += _own_entry(ref_args["var"], null, FALSE, FALSE, FALSE, relation_starts(E))
				if(by)
					keyed_target_register(ref_args["type"], keyed_var_name(ref_args["target_key"]) || by)
			if(ENTRY_OWNS_ONE, ENTRY_OWNS_MANY)
				var/list/owned_args = E.args
				var/policy = relation_policy(owned_args["on_destroy"])
				var/starts = relation_starts(E)
				if(policy == OWN_PRIVATE_COPY)
					. += proto(owned_args["var"])
				else
					. += owns(owned_args["var"], policy = policy, type = owned_args["type"], starts = starts, is_list = (E.kind == ENTRY_OWNS_MANY), if_var = owned_args["only_if"], else_policy = relation_policy(owned_args["otherwise"]), successor = owned_args["successor"], successor_var = owned_args["successor_var"])

/// The OWNS_ONE/OWNS_MANY entries of `T`, in item order: what build_own_table() reads the starts_set/on_lost/early/starts_after arguments of.
/proc/table_owns_entries(datum/type_table/T) as /list /*returns: list(/datum/entry)*/
	if(!isnull(T.owns_scan))
		return T.owns_scan
	var/list/found /*: list(/datum/entry) */ = list()
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && (E.kind == ENTRY_OWNS_ONE || E.kind == ENTRY_OWNS_MANY))
			found += E
	T.owns_scan = found
	return found

/// Starting-reference metadata stays separate from ownership: no owner stamp or policy
/// is introduced, only the existing creation/resolution phase and dependency ordering.
/proc/table_start_entries(datum/type_table/T) as /list /*returns: list(/datum/entry)*/
	var/list/owned_entries /*: list(/datum/entry) */ = table_owns_entries(T)
	. = owned_entries.Copy()
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(istype(table_item, /datum/entry))
			var/datum/entry/E = table_item
			if(E.kind == ENTRY_REF_ONE && !isnull(E.args["starts"]))
				. += E

/// table_hook_flags(T), kept on the table once the stat definitions exist: before that stat_table_needs_init() answers from an unbuilt
/// GLOB.stat_defs, so an early answer is recomputed each time and never kept.
/proc/table_hook_flags_cached(datum/type_table/T) as num
	if(!isnull(T.hook_flags_cached))
		return T.hook_flags_cached
	var/flags = table_hook_flags(T)
	if(islist(GLOB?.stat_defs) && GLOB.stat_defs_built)
		T.hook_flags_cached = flags
	return flags

/// The starts = of an owns_* entry as the legacy table keeps it: a type, a list, a var name, or a starts spec entry (pick_one, a proc,
/// when(), with starts_args) that own_init_starts() resolves at init.
/proc/relation_starts(datum/entry/E) /*returns: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null*/
	var/starts = E.args["starts"]
	var/starts_args = E.args["starts_args"]
	if(isnull(starts))
		return null
	if(starts_args || istype(starts, /datum/entry))
		return entry_make("starts", null, list("value" = starts, "args" = starts_args))
	return starts

/// The text a starting-occupant spec adds to an own entry's interning signature: an entry spec by its own signature.
/proc/starts_signature(starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */) as text
	if(istype(starts, /datum/entry))
		var/datum/entry/E = starts
		return "entry:[E.sig]"
	return "[starts]"

/// starts = pick_one(list(/obj/item/a = 3, /obj/item/b = 1)): a random pick weighted by the values, made when the holder initializes.
/proc/pick_one(list/weighted /*: list(text|num|path)|list(path|text = num) */) as /datum/entry
	return entry_make("pick_one", null, list("weights" = weighted))

/// Resolves a starts spec entry for holder D into a type path (or a list of paths) and the constructor arguments.
/proc/starts_resolve(datum/D, datum/entry/spec, mapload = FALSE as num) as /list /*returns: tuple(path|/datum|list(path|/datum)|list(path = num)|null, path|/datum/make_args|list(json|path|/datum|/file)|null)*/
	var/value = spec
	var/list/ctor_args = null
	if(spec.kind == "starts") // owns_one()/owns_many() wrap the spec with its starts_args; a legacy owns(starts = when()/pick_one()) passes it bare
		value = spec.args["value"]
		ctor_args = spec.args["args"]
	if(istype(value, /datum/entry))
		var/datum/entry/inner = value
		switch(inner.kind)
			if("pick_one")
				value = pickweight(inner.args["weights"])
			if(ENTRY_WHEN)
				value = starts_when(D, inner)
	if(istext(value))
		value = (value in D.vars) ? D.get_var_by_name(value) : call_named(D, value, null, mapload) // a PROC_REF start takes (current, mapload), as in the text form of own_init_starts()
	return list(value, ctor_args)

/**
 * What a starts = spec makes for `holder` when it initializes: a list of new instances, empty when it makes nothing. Every form of section 6
 * "Starting contents": a type; nameof(var) of a holder var holding one (a mapper's edit wins); list(T...) or list(T = n); pick_one(list);
 * when(cond, T); PROC_REF(x), where x(datum/act/A) answers a type, an instance or a list of them. The instances are made at `loc` (null:
 * nullspace, for contents moved in through the relation write) with `starts_args` after it as the constructor's arguments. Used by slot()
 * and the capabilities built on a slot (cell_bay()); owns_one/owns_many keep own_init_starts(), which reads the same specs.
 */
/proc/starts_make(datum/holder, starts /*: path|text|/datum|list(path|text|/datum)|list(path = num)|null */, list/starts_args /*: path|/datum/make_args|list(json|path|/datum|/file)|null */, loc /*: /atom */) as /list /*returns: list(/datum)*/
	. = list()
	starts_args = starts_args_resolve(holder, starts_args) // OWNER is the holder (code/engine/lifeforms/contents.dm)
	if(istype(starts, /datum/entry))
		var/datum/entry/inner = starts
		switch(inner.kind)
			if("pick_one")
				var/list/weights = inner.args["weights"]
				starts = pickweight(weights.Copy())
			if(ENTRY_WHEN)
				starts = starts_when(holder, inner)
			if("starts")
				return starts_make(holder, inner.args["value"], inner.args["args"] || starts_args, loc)
			else
				declare_report("starts = [inner.kind](): not a starting-contents form on [holder.type]")
				return
	if(istext(starts))
		if(starts in holder.vars)
			starts = holder.get_var_by_name(starts)
		else if(hascall(holder, starts))
			starts = call_named(holder, starts, null)
		else
			declare_report("starts = \"[starts]\": [holder.type] has no such var or proc")
			return
	if(isnull(starts))
		return
	if(isdatum(starts))
		. += starts
		return
	if(islist(starts))
		var/list/many = starts
		for(var/item in many)
			var/count = (!isnum(item) && isnum(many[item])) ? many[item] : 1
			for(var/i in 1 to count)
				. += starts_make(holder, item, starts_args, loc)
		return
	if(ispath(starts))
		. += length(starts_args) ? new starts(arglist(list(loc) + starts_args)) : new starts(loc)

/// slot(id, starts =, starts_args =) entries: what each starts with is made in nullspace and moved into the slot through the one transfer
/// (forced: nothing a player does is being checked). A holder whose type has no ledger slot of that id keeps the thing as plain contents. Runs
/// in the engine init (step 4 of section 6's order: after on_holder_preinit, before on_holder_init).
/proc/slot_starts_init(datum/holder, datum/type_table/T) as null
	if(!isatom(holder))
		return
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_SLOT))
		var/datum/entry/E = C.item
		if(isnull(E.args["starts"]) || !op_whens_hold(holder, C.whens))
			continue
		var/slot_id = E.args["id"]
		for(var/atom/movable/thing in starts_make(holder, E.args["starts"], E.args["starts_args"], null))
			if(!move_into(holder, slot_id, thing, force = TRUE))
				thing.place_starting_occupant(holder)

/// when(cond, T) as a starts value: the type if the condition holds at init, else nothing.
/proc/starts_when(datum/D, datum/entry/when_entry) as /datum/entry
	var/cond = when_entry.args["cond"]
	if(!condition_holds(D, cond))
		return null
	return length(when_entry.children) ? when_entry.children[1] : null

/// The op context condition_holds() reuses (taken once, at its first evaluation, and never released: one in its pool's count is out for good), held
/// the way a Menu read holds its shared act (R.menu_scratch); and whether an evaluation holds it now.
GLOBAL_LIST_EMPTY(condition_shared_act) //: list(/datum|null)
GLOBAL_VAR_INIT(condition_shared_busy, FALSE) //: num|null

/// A condition of section 5 evaluated now on `holder`: nameof(v) (a truthy var), a stat or key id, not()/all_of()/any_of(), PROC_REF, a requirement.
/// One evaluator (admission.md wave 8): this is op_cond() in a pooled context whose holder is `holder`. A null condition does not hold.
PROC_SUMMARY(/proc/condition_holds) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/condition_holds(datum/holder, cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, datum/act/op/ctx = null) as num
	if(isnull(cond))
		return FALSE
	// The two leaf forms that need no context answer directly: they are the hot ones (stat and activation gates), and they run before the
	// object pools exist (a datum built while the globals initialize asks its every() gate's var).
	if(istext(cond) && (cond in holder.vars))
		return !!holder.get_var_by_name(cond)
	if(isnum(cond))
		return condition_id_holds(holder, cond)
	if(ctx) // the caller's context for this holder: it keeps and releases it, a run of gates shares one
		return op_cond(ctx, cond)
	// One context serves every evaluation that is not nested in another (a condition asking a condition takes its own): pointed at the holder,
	// asked, pointed away. Conditions read the context and never write it, as a Menu read's shared act relies on (resolve.dm).
	if(!length(GLOB.condition_shared_act))
		GLOB.condition_shared_act = list(take(/datum/act/op))
	var/datum/act/op/A = GLOB.condition_shared_act[1]
	if(GLOB.condition_shared_busy)
		A = pooled_op_context(holder)
		try
			. = op_cond(A, cond)
		catch(var/exception/fault)
			A.release()
			throw fault
		A.release()
		return
	GLOB.condition_shared_busy = TRUE
	op_context_point(A, holder)
	try
		. = op_cond(A, cond)
	catch(var/exception/fault)
		op_context_point(A, null)
		GLOB.condition_shared_busy = FALSE
		throw fault
	op_context_point(A, null)
	GLOB.condition_shared_busy = FALSE

/// A numeric condition id: a capability state key (CAPKEY_ID) or, once E3 lands, a stat id. The default reads the key on the holder.
/proc/condition_id_holds(datum/holder, id as num) as num
	if(id >= STAT_ID_BASE && id < CAPKEY_ID_BASE)
		return !!stat_value(holder, id)
	if(id > 255)
		return cap_key_get(holder, id)
	return FALSE

// A condition tree of the stat and activation layers is written with not(), all_of() and any_of() (code/engine/parts/cond.dm), the requirement
// language's own combinators: given a condition they build the ("not" | "all" | "any", ...) tree condition_holds() reads.

/// cond_config(/datum/config_entry/flag/x): the server's config flag (read when the condition is asked; config does not change in a round).
/proc/cond_config(entry_type /*: path */) as /list /*returns: list(path|text)*/
	return list("config", entry_type)

/// proc_value(PROC_REF(x)): a value a proc of the holder answers, where text would be read as a var. As a condition (x(datum/act/A) returns TRUE
/// or FALSE; CAP_PROC(x) runs on the capability) it is the proc leaf of not()/all_of()/any_of()/on_change() and what a constructor's
/// `when_proc =` carries; in a value table (reagents(add = list(ID = proc_value(PROC_REF(x))))) x() answers the value. Text is always a var.
/proc/proc_value(handler as text) as /list /*returns: list(text)*/
	PROC_SLOT(handler)
	return list(COND_PROC, handler)

/// The handler of a proc_value() leaf, or null for any other value.
/proc/proc_value_handler(value /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc)|path|null */) as text|null
	if(islist(value))
		var/list/L = value
		if(length(L) == 2 && L[1] == COND_PROC)
			return L[2]
	return null

/// A constructor's `when` (a var, an id, a tree) and `when_proc` (a proc) as the one condition it keeps: either alone, or all_of() both.
/proc/cond_with_proc(cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, handler as text) /*returns: param(cond)|list(text|/proc|/datum/entry|num|list(json|/datum/entry|/proc))*/
	PROC_SLOT(handler)
	if(isnull(handler))
		return cond
	if(isnull(cond))
		return list(COND_PROC, handler)
	return list("all", cond, list(COND_PROC, handler))

/// cond_published(key, ...): the condition of an on_change(..., ANY, ...) that is an event, not a value: it runs after any of the keys was published
/// (a PUBLISH_CHANGE(E, key) fact, or a var's name) and compares nothing (change.dm). Not a condition anything asks: condition_holds() is FALSE for it.
/proc/cond_published(... /*: text|num|path|/proc|/datum */) as /list /*returns: list(text|num|path|/proc|/datum)*/
	return list(COND_PUBLISHED) + args

// ---- link: a pair declared once for both types ----

/// Statics, not GLOB lists: tables are built while the globals are still being made (a global datum's New()), so what a build reads
/// must not depend on the global init order.
/// signature -> the link entry
/proc/link_decls_cache() as /list /*returns: list(text = /datum/entry)*/
	var/static/list/cache = list() // ALLOW(cache,sys_static_getter): a mutable static, not a GLOB list, because the declaration tables are built while the globals are still being made
	return cache

/// target type -> the id var holders key on
/proc/keyed_targets_cache() as /list /*returns: list(path = text)*/
	var/static/list/cache = list() // ALLOW(cache,sys_static_getter): a mutable static, not a GLOB list, because the declaration tables are built while the globals are still being made
	return cache

/// Registers a paired relation. Both ends become declarations of their types' ownership tables: tables already built are patched,
/// tables built later read link_decls_cache().
/proc/link_register(datum/entry/E) as null
	if(link_decls_cache()[E.sig])
		return
	link_decls_cache()[E.sig] = E
	if(E.args["hot"] || E.args["sparse"])
		return // an engine hot-path pair (direct lists, no index, nothing published; the engine owns both sides), or a sparse one (link_state.dm): no vars to patch in
	var/list/cache /*: list(path = /datum/own_table) */ = _scs_own_table
	for(var/type_key in cache)
		var/datum/own_table/T = cache[type_key]
		if(istype(T))
			link_patch_table(T, E)

/// Adds `E`'s ends to an ownership table when its owner type is (a subtype of) an end's type.
/proc/link_patch_table(datum/own_table/T, datum/entry/E) as null
	if(E.args["sparse"])
		return // its ends are keys in the holders' engine records (link_state.dm), not vars of a table
	for(var/end in list("a", "b"))
		var/end_type = E.args["[end]_type"]
		if(!ispath(T.owner_type, end_type))
			continue
		var/other = end == "a" ? "b" : "a"
		var/var_name = E.args["[end]_var"]
		var/back = E.args["[other]_var"]
		var/list/existing = T.entries[var_name]
		if(existing)
			// The same link patched again (a table built before a late link) is fine; another entry on the var is a declaration error: a var is one kind of
			// relation, and the pair would silently not be maintained at this end (doc/rewrite/proposals/relations.md D3).
			if(existing[OWNE_KIND] == OWNK_REL && existing[OWNE_PARTNER] == back && (existing[OWNE_ARG] == RELS_PAIR || existing[OWNE_ARG] == RELS_SYMMETRIC))
				continue
			// A plain reference (an ancestor's ref_one/ref_many) that a subtype's links() makes one end of a pair is refined, not contradicted:
			// the pair entry replaces it, so the partner end is maintained (a skip left it stale; a report broke every such subtype).
			if(existing[OWNE_KIND] == OWNK_REL && existing[OWNE_ARG] == RELS_PLAIN && !existing[OWNE_EXTRA] && !!existing[OWNE_LIST] == !!E.args["[end]_many"])
				existing = null
		if(existing)
			OWN_REPORT("[T.owner_type].[var_name] is an end of links([E.args["a_type"]]::[E.args["a_var"]], [E.args["b_type"]]::[E.args["b_var"]]) and is also declared [own_kind_name(existing[OWNE_KIND])]: one declaration per var")
			continue
		var/is_list = !!E.args["[end]_many"]
		var/shape = RELS_PAIR
		if(is_list && E.args["a_type"] == E.args["b_type"] && E.args["a_var"] == E.args["b_var"])
			shape = RELS_SYMMETRIC
		var/on_deleted = E.args["[end]_on_other_deleted"] == OTHER_DELETE_ME ? DELETE_ME : CLEAR
		var/list/entry = list(OWNK_REL, shape, back, null, is_list, null, on_deleted, E.args["[end]_on_unlink"], E.args["[other]_type"])
		if(E.args["conflict"] == REFUSE && shape == RELS_PAIR)
			entry.len = OWNE_CONFLICT
			entry[OWNE_CONFLICT] = TRUE
		T.entries[var_name] = entry
		LAZYOR(T.ref_vars, var_name)
		T.empty = FALSE

/// The var name a target_key names: the plain name, or the var of nameof(/type::var) (the holder type has no such var of its own).
/proc/keyed_var_name(key /*: text|null */) /*returns: param(key)|text*/
	if(!istext(key))
		return key
	var/at = findtext(key, "::")
	return at ? copytext(key, at + 2) : key

/// Remembers that instances of `type` are found by keyed relations through var `id_var` (ref_one(by =)).
/proc/keyed_target_register(type /*: path */, id_var as text) as null
	keyed_targets_cache()[type] = id_var

/// The keyed targets every CAPABILITIES list declares (generated: declared_keyed_targets()), read once. A target type is keyed whichever side builds its
/// table first (a door placed on the map before its button), so a table asks this list, not only the holders' tables built so far. A static, not a
/// global: tables are built while the globals are still being made.
/proc/keyed_targets_declared() as /list /*returns: list(path = text)*/
	var/static/list/declared // ALLOW(sys_static_getter): the generated keyed-target table, read once on the first table build, which can come during global init
	if(isnull(declared))
		declared = declared_keyed_targets()
	return declared

/// The link ends and keyed-target declaration that apply to D's type: what build_own_table() adds after the type's own entries.
/proc/link_entries_for(datum/own_decls/decl, datum/D, datum/own_table/T) as null
	var/list/declared = keyed_targets_declared()
	for(var/target_type in declared)
		if(istype(D, target_type) && !decl.keyed_key)
			decl.keyed_key = declared[target_type]
	// Most links name neither end's type for a given owner: two path tests skip them before link_patch_table() builds its per-end keys.
	var/owner_type = T.owner_type
	var/list/links = link_decls_cache()
	for(var/sig in links)
		var/datum/entry/link = links[sig]
		var/list/ends = link.args
		if(ispath(owner_type, ends["a_type"]) || ispath(owner_type, ends["b_type"]))
			link_patch_table(T, link)
	for(var/target_type in keyed_targets_cache())
		if(istype(D, target_type) && !decl.keyed_key)
			decl.keyed_key = keyed_targets_cache()[target_type]

// ---- the write verbs: one set, dispatching on the declared kind ----

/// The declared kind of holder.var_name (OWNK_*), or 0 when undeclared.
/proc/rel_kind(datum/E, var_name as text) as num|text
	var/list/entry = own_table_of(E).entries[var_name]
	return entry ? entry[OWNE_KIND] : 0

/// Shadowing only reads the ordinary declaration. It never runs a second write or callback. The two hit counters count only while engine_counting is on (relation_write_plan_parity reads them): a global write per relation write otherwise.
GLOBAL_VAR_INIT(rel_write_specialize, TRUE) //: num|null
GLOBAL_VAR_INIT(rel_write_shadow, FALSE) //: num|null
GLOBAL_VAR_INIT(rel_write_compared, 0) //: num|null
GLOBAL_VAR_INIT(rel_write_mismatches, 0) //: num|null
GLOBAL_VAR_INIT(rel_write_plain_hits, 0) //: num|null
GLOBAL_VAR_INIT(rel_write_owned_hits, 0) //: num|null

/proc/rel_write_compare(datum/E, var_name as text, selected /*: num */) as null
	var/list/row = own_table_of(E).entries[var_name]
	var/expected = null
	if(row && !row[OWNE_LIST] && (var_name in E.vars))
		switch(rel_kind(E, var_name))
			if(OWNK_OWN)
				expected = OWNK_OWN
			if(OWNK_REL)
				if(GLOB.list_states_built && !list_state_of(E, var_name) && row[OWNE_ARG] == RELS_PLAIN && !row[OWNE_PARTNER] && !row[OWNE_EXTRA] && !row[OWNE_WATCH])
					expected = OWNK_REL
	GLOB.rel_write_compared++
	if(selected == expected)
		return
	GLOB.rel_write_mismatches++
	log_world("REL_WRITE_SHADOW [E.type].[var_name] selected [selected] expected [expected]")

/// Stores `value` (or null). Accepts ref_one, owns_one, a single link end and a registry-typed var.
/proc/rel_set(datum/E, var_name as text, datum/value) as /datum
	// Nothing changes (a New() linking null into an empty view): no table needed, which also keeps datums made during global init off it.
	var/datum/old = E.get_var_by_name(var_name)
	if(old == value)
		return value
	BOOT_PHASE_BEGIN(bp_kind)
	// Dispatch and validation read the same immutable entry. Pass that lookup and
	// the current value through to the writer before any callbacks can run.
	var/datum/own_table/T = own_table_of(E)
	var/list/entry = T.entries[var_name]
	var/kind = entry ? entry[OWNE_KIND] : 0
	BOOT_PHASE_END(bp_kind, "rel_set: rel_kind [var_name]", E)
	if(GLOB?.rel_write_shadow)
		rel_write_compare(E, var_name, T.write_paths?[var_name])
	else if(GLOB?.rel_write_specialize && !GLOB.own_field_memo_off)
		var/path = T.write_paths?[var_name]
		if(path == OWNK_REL && isnull(old) && isdatum(value))
			// Empty, unpaired reference: no previous edge, conflict or list state.
			// _rel_attach keeps field delivery, reverse indexes and derived links.
			if(engine_counting) GLOB.rel_write_plain_hits++
			if(own_guard(E, value, "rel_set([var_name])") && own_type_ok(E, var_name, entry, value))
				_rel_attach(E, var_name, value, entry)
				. = value
			activations_relation_changed(E, var_name)
			return .
		if(path == OWNK_OWN && (!isatom(E) || !ismovable(value)))
			if(engine_counting) GLOB.rel_write_owned_hits++
			return _own_set(E, var_name, value, null, entry, old, TRUE)
	switch(kind)
		if(OWNK_OWN)
			return _own_set(E, var_name, value, null, entry, old)
		if(OWNK_PROTO)
			return proto_set(E, var_name, value)
		if(OWNK_WEAK)
			return weak_set(E, var_name, value)
	BOOT_PHASE_BEGIN(bp_ls)
	var/list_state = list_state_of(E, var_name)
	BOOT_PHASE_END(bp_ls, "rel_set: list_state_of [var_name]", E)
	if(list_state)
		return list_state_set(E, var_name, value, list_state)
	BOOT_PHASE_BEGIN(bp_view)
	. = rel_view_set(E, var_name, value, FALSE, kind == OWNK_REL ? entry : null, old)
	BOOT_PHASE_END(bp_view, "rel_set: rel_view_set [var_name]", E)
	BOOT_PHASE_BEGIN(bp_act)
	activations_relation_changed(E, var_name)
	BOOT_PHASE_END(bp_act, "rel_set: activations [var_name]", E)

/// Adds one member. `key` puts it under a key in a keyed many (owns_many or ref_many): a text key in a plain list, or a number or text in an alist
/// (a number is an index in a plain list, so a numeric key makes an alist). A null `value` with a key empties that key. A member may sit under
/// several keys; rel_remove() takes it from all of them. The var is a plain list (ordered), an alist set (`var/alist/x = alist()`, membership and
/// removal in constant time) or an alist map (keyed): see code/engine/refs/members.dm.
/proc/rel_add(datum/E, var_name as text, datum/value, key /*: num|text|path|/datum|null */ = null) as /datum
	// Reuse the checked declaration through admission. Unknown kinds still
	// reach the ordinary view validator for the original diagnostics.
	var/list/entry = own_table_of(E).entries[var_name]
	var/kind = entry ? entry[OWNE_KIND] : 0
	switch(kind)
		if(OWNK_OWN)
			return isnull(key) ? _own_add(E, var_name, value, null, entry) : _own_put(E, var_name, key, value)
		if(OWNK_WEAK)
			return weak_add(E, var_name, value)
	var/list_state = list_state_of(E, var_name)
	if(list_state)
		return list_state_add(E, var_name, value, key, list_state)
	return rel_view_add(E, var_name, value, key, FALSE, kind == OWNK_REL ? entry : null)

/// Drops one member; an owned member is disposed of by on_destroy (rel_take keeps it).
/proc/rel_remove(datum/E, var_name as text, datum/value) as num
	switch(rel_kind(E, var_name))
		if(OWNK_OWN)
			return own_remove(E, var_name, value)
		if(OWNK_WEAK)
			return weak_remove(E, var_name, value)
	var/list_state = list_state_of(E, var_name)
	if(list_state)
		return list_state_remove(E, var_name, value, list_state)
	return rel_view_remove(E, var_name, value)

/// Empties the var: owned values are disposed of by on_destroy, links are unlinked on both sides. `policy` (an OWN_* constant) overrides what the
/// declaration says for this one call, on an owned var (an explicit delete over a CONTAINED / SPILL / KEEP declaration).
/proc/rel_clear(datum/E, var_name as text, policy = null as num) as null
	switch(rel_kind(E, var_name))
		if(OWNK_OWN)
			return own_clear(E, var_name, policy)
		if(OWNK_WEAK)
			return weak_clear(E, var_name)
	var/list_state = list_state_of(E, var_name)
	if(list_state)
		return list_state_clear(E, var_name, list_state)
	. = rel_view_clear(E, var_name)
	activations_relation_changed(E, var_name)

/// Is the var a list by declaration (an owns_many / list-typed var) or by what it holds now?
/proc/rel_is_list_shaped(datum/E, var_name as text) as num
	var/list/entry = own_table_of(E).entries[var_name]
	if(entry && entry[OWNE_LIST])
		return TRUE
	return REL_LISTLIKE(E.get_var_by_name(var_name)) || !isnull(list_state_of(E, var_name))

/// Detaches one value without disposing of it and returns it unowned. On a many, `member` picks one and `key` one keyed member. A many with neither
/// (a null member or key included: DM cannot tell "omitted" from "passed null") detaches NOTHING and returns null: taking everything is
/// rel_take_all(), never an accident of a null argument. A one-shape var is taken whole.
/proc/rel_take(datum/E, var_name as text, member /*: /datum|null */ = null, key = null as num|text) as /datum
	if(!isnull(member))
		return own_take_member(E, var_name, member)
	if(!isnull(key))
		return own_take_member(E, var_name, key)
	if(rel_is_list_shaped(E, var_name))
		log_world("REL: rel_take([E.type], [var_name]) with no member or key on a list var took nothing (use rel_take_all() to take every member)")
		return null
	return own_take(E, var_name)

/// Detaches every member of a many (or the one value of a one-shape var) without disposing of them and returns them as a fresh list, always: empty when
/// the var holds nothing, whether it is declared eager or lazy.
/proc/rel_take_all(datum/E, var_name as text) as /list /*returns: list(/datum)*/
	if(!rel_is_list_shaped(E, var_name))
		var/taken = own_take(E, var_name)
		return isnull(taken) ? list() : list(taken)
	var/list/taken_all = own_take_all(E, var_name)
	return islist(taken_all) ? taken_all : list()

/// Re-owns a value in one write, so it is never destroyed or orphaned on the way.
/proc/rel_move(datum/old_holder, var_a as text, datum/new_holder, var_b as text, member /*: /datum|/client|text|null */ = null, key /*: path|text|null */ = null) as /datum
	return own_transfer(old_holder, var_a, new_holder, var_b, member, key)

/// The holder's private copy of an owns_one(copy_on_write = TRUE) var, made on the first call.
/proc/rel_private(datum/E, var_name as text) as /datum
	return proto_private(E, var_name)

/// Whether the holder has a private copy of a copy-on-write var.
/proc/rel_is_private(datum/E, var_name as text) as num
	return proto_is_private(E, var_name)

// ---- LIST_STATE: a per-instance list declared with four independent policies ----
// LIST_STATE(T, var, alloc = ALLOC_LAZY | ALLOC_EAGER, kind = KIND_LIST | KIND_SET | KIND_MAP, owns = OWNS_NONE | OWNS_ROWS,
//            row = /datum/record/x, empty_differs = TRUE)
// A shared starting list is not a LIST_STATE policy: it is per_type(nameof(v), PROC_REF(build), copy_on_write = TRUE) (code/engine/lifeforms/per_type.dm).



/datum/list_state_decl/proc/spec() as /list /*returns: tuple(path, text, record(row = path|null, * = num|null))*/
	return null

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/list_state)
/// One declared list's policies.
/datum/list_state
	var/owner_type //: path|null
	var/var_name //: text|null
	var/alloc = ALLOC_LAZY as num
	var/kind = KIND_LIST as num
	var/owns = OWNS_NONE as num
	var/row //: path|null
	var/empty_differs = FALSE as num

GLOBAL_LIST_EMPTY(list_states) /* "[type]|[var]" -> /datum/list_state; built on first use */ //: list(text = /datum/list_state)
GLOBAL_VAR_INIT(list_states_built, FALSE) //: num|null

/proc/list_states_build() as null
	GLOB.list_states_built = TRUE
	for(var/decl_type /*: path /datum/list_state_decl */ in subtypesof(/datum/list_state_decl))
		var/datum/list_state_decl/D = new decl_type
		var/list/row = D.spec()
		if(!length(row))
			continue
		var/list/opts = row[3]
		var/datum/list_state/S = new
		S.owner_type = row[1]
		S.var_name = row[2]
		S.alloc = num_or_null(opts["alloc"]) || ALLOC_LAZY
		S.kind = num_or_null(opts["kind"]) || KIND_LIST
		S.owns = num_or_null(opts["owns"]) || OWNS_NONE
		S.row = opts["row"]
		S.empty_differs = !!opts["empty_differs"]
		if(S.owns == OWNS_ROWS && !S.row)
			declare_report("LIST_STATE([S.owner_type], [S.var_name]): owns = OWNS_ROWS needs row = /datum/record/x")
		if(S.empty_differs && S.alloc != ALLOC_LAZY)
			declare_report("LIST_STATE([S.owner_type], [S.var_name]): empty_differs applies to alloc = ALLOC_LAZY only")
		GLOB.list_states["[S.owner_type]|[S.var_name]"] = S

/// The LIST_STATE declaration of E's var (the nearest ancestor type that declares it), or null. Cached per (type, var).
/proc/list_state_of(datum/E, var_name as text) as /datum/list_state
	if(!islist(GLOB?.list_states) || !islist(GLOB.list_state_cache))
		return null
	if(!GLOB.list_states_built)
		list_states_build()
	if(!length(GLOB.list_states))
		return null
	var/list/by_var /*: list(text = /datum/list_state) */ = GLOB.list_state_cache[E.type]
	if(isnull(by_var))
		by_var = list()
		GLOB.list_state_cache[E.type] = by_var
	if(var_name in by_var)
		return by_var[var_name]
	var/datum/list_state/found = null
	var/best = 0
	for(var/key in GLOB.list_states)
		var/datum/list_state/S = GLOB.list_states[key]
		if(S.var_name == var_name && istype(E, S.owner_type))
			var/depth = length(splittext("[S.owner_type]", "/"))
			if(depth > best)
				best = depth
				found = S
	by_var[var_name] = found
	return found

GLOBAL_LIST_EMPTY(list_state_cache) /* type -> list(var -> /datum/list_state or null) // ALLOW(cache): the declaration engine's per-type lookup memo, not a shared cache of values */ //: list(path = list(text = /datum/list_state))

/// The list to write into: allocated on first use.
/proc/list_state_writable(datum/E, var_name as text, datum/list_state/S) as /list /*returns: nested(num|text|path|/datum|/client|/file|/icon|null)*/
	var/list/L = E.get_var_by_name(var_name)
	if(isnull(L))
		L = list()
		if(!E.set_var_by_name(var_name, L))
			declare_report("relations.dm: [E.type].[var_name] refused the engine's value: it does not fit the var's declared type")
	return L

/// A write finished on a LIST_STATE var: a lazy list that emptied goes back to null (unless empty_differs), and the change publishes.
/proc/list_state_written(datum/E, var_name as text, datum/list_state/S) as null
	var/list/L = E.get_var_by_name(var_name)
	if(S.alloc == ALLOC_LAZY && !S.empty_differs && islist(L) && !length(L))
		E.set_var_by_name(var_name, null)
	own_field_changed(E, var_name)
	engine_key_changed(E, var_name)

/proc/list_state_add(datum/E, var_name as text, datum/value, key /*: num|text|path|/datum|null */, datum/list_state/S) /*returns: param(value)*/
	var/list/L = list_state_writable(E, var_name, S)
	if(S.owns == OWNS_ROWS && isdatum(value))
		own_stamp(value, E, var_name)
	switch(S.kind)
		if(KIND_SET)
			if(value in L)
				return value
			L += list(value)
		if(KIND_MAP)
			if(isnull(key))
				declare_report("rel_add([E.type].[var_name]): a map needs key =")
				return null
			L[key] = value
		else
			L += list(value)
	list_state_written(E, var_name, S)
	return value

/proc/list_state_remove(datum/E, var_name as text, datum/value, datum/list_state/S) as num
	var/list/L = E.get_var_by_name(var_name)
	if(!islist(L))
		return FALSE
	if(!(value in L))
		return FALSE
	L = list_state_writable(E, var_name, S)
	L -= value
	if(S.owns == OWNS_ROWS && isdatum(value))
		own_unstamp(value)
		qdel(value) // ALLOW(lifecycle): an owned row is disposed of by the list that owned it
	list_state_written(E, var_name, S)
	return TRUE

/proc/list_state_clear(datum/E, var_name as text, datum/list_state/S) as null
	var/list/L = E.get_var_by_name(var_name)
	if(!islist(L))
		return
	if(S.owns == OWNS_ROWS)
		for(var/key in L)
			var/datum/row = isdatum(key) ? key : L[key]
			if(isdatum(row))
				own_unstamp(row)
				qdel(row) // ALLOW(lifecycle): an owned row is disposed of by the list that owned it
	L.Cut()
	list_state_written(E, var_name, S)

/proc/list_state_set(datum/E, var_name as text, value, datum/list_state/S) /*returns: param(value)*/
	if(!islist(value) && !isnull(value))
		declare_report("rel_set([E.type].[var_name]): a LIST_STATE var takes a list or null")
		return null
	if(!E.set_var_by_name(var_name, value))
		declare_report("relations.dm: [E.type].[var_name] refused the engine's value: it does not fit the var's declared type")
	list_state_written(E, var_name, S)
	return value
