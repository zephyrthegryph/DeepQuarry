// The lifecycle forms (doc/rewrite/final_api.html section 6 "Lifecycle forms"; the conversion guide's "Lifecycle forms" section).
//
// Nine declaration forms take over what Initialize() overrides, qdel(src) and `usr` did by hand. Each is an entry of a CAPABILITIES block
// (built by a constructor in this folder, interned by entry_make()) or a call the engine owns:
//
//	rolls(target, generator, when =, from =)             per-instance randomness rolled before init, seeded             rolls.dm
//	preset(target, PROC_REF(x), from =, when =)          a value computed from the instance's place or params, before init  preset.dm
//	param(var, schema, default =, required =, pos =)     a named constructor argument, set before init; make(type, at, ...)  params.dm
//	built_from(var)                                      the construction parts a make(..., parts =) hands over          params.dm
//	registry(REGISTRY_X, key =, by =)                    a keyed, re-keyed, auto-removed registry membership             registry.dm
//	radio_listen(freq =, filter =)                       a radio listener that retunes when its var changes             registry.dm
//	adjacency(KIND, dirs =, connects =, into =, when =)  a tracked neighbour relation the engine keeps (index in Rust)    adjacency.dm
//	per_type(var, PROC_REF(build))                       a lazily built read-only per-type table                        per_type.dm
//	variants(var, PROC_REF(table))                       a variant key's row of vars, applied at preinit                variants.dm
//	initial_contents(type, slot =, count =) · knows(LANGUAGE)    initial contents and languages; OWNER in starts_args           contents.dm
//	starts_as(STATE) · derives(target, PROC_REF, from =) an op's effects at creation; a tracked computed value           derives.dm
//	lives_while(scope, watches =) · on_ending(PROC_REF)  a scoped lifetime; spent()/consumed()/destroyed()/dissolved()  lifetimes.dm
//	click_on/drag_onto/hover(op) · tooltip(PROC_REF)     input with an actor bound to ops; with_actor(actor, target, PROC_REF, args)   input.dm
//	keeps_if(PROC_REF(cond), warn =, instead =)           an atom discarded at init (INITIALIZE_HINT_QDEL) unless cond holds keeps_if.dm
//
// This file is the shared part: the per-type plan (which forms a type declares, in order, resolved once), the lifecycle dispatch the declaration
// engine calls (preinit, init, destroy), and the change watch the forms that follow a var use (registry keys, radio frequencies, derives inputs,
// lives_while watches). A var a form watches must publish its writes: TRACKED(T, var), or a setter that calls tracked_changed().
//
// Order for one instance, inside the root of the Initialize() chain (section 6 "Order for one instance", steps 1a and 5a):
//	preinit:  make() arguments were applied in /atom/New(); positional constructor arguments map to param(pos =); params are checked; per_type
//	          tables are bound; rolls() roll (a map-edited or param-given value suppresses its roll)
//	init:     initial_contents() and knows() create contents; param(apply =) setters run; starts_as() runs; derives() compute; registry(), radio_listen() and adjacency() join;
//	          lives_while() arms its scope
//	destroy:  on_ending() runs, the "ended" notice goes out with its cause, then registries, radio and adjacency are left

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/lifeform_plan)
/// The forms one type declares, resolved from its compiled table once and shared by every instance of the type. Read-only after build.
/datum/lifeform_plan
	var/owner_type //: path|null
	/// centry lists, by kind, in effective order (a later entry for the same target replaced an earlier one).
	var/list/rolls //: list(/datum/centry)
	var/list/presets //: list(/datum/centry)
	var/list/params //: list(/datum/centry)
	var/list/built_from //: list(/datum/centry)
	var/list/registries //: list(/datum/centry)
	var/list/radios //: list(/datum/centry)
	var/list/adjacencies //: list(/datum/centry)
	var/list/per_types //: list(/datum/centry)
	var/list/variants //: list(/datum/centry)
	var/list/contains //: list(/datum/centry)
	var/list/knows //: list(/datum/centry)
	var/list/starts_as //: list(/datum/centry)
	var/list/derives //: list(/datum/centry)
	var/list/lives_while //: list(/datum/centry)
	var/list/on_ending //: list(/datum/centry)
	var/list/inputs //: list(/datum/centry)
	var/list/keeps_if //: list(/datum/centry)
	var/list/setups //: list(/datum/centry)
	/// Immutable plan fact: this type opts into the before-parameter-drop completion phase.
	var/setup_with_params = FALSE as num
	/// The setup() / name_prefix() hooks in declaration order, split by phase at build: lists of (handler, prefix) (handler, prefix, mapload) rows (setup_run() walks one, no entry reads).
	var/list/setup_rows_plain //: list(list(text|path|/datum|num))
	var/list/setup_rows_params //: list(list(text|path|/datum|num))
	/// The setup(early = TRUE) handlers in declaration order (setup_early() runs them in phase 0, before the Initialize() chain).
	var/list/setup_rows_early //: list(list(text|path|/datum|num))
	var/datum/centry/tooltip
	/// var name -> list of /datum/centry of the forms that follow that var (registry keys, radio frequencies, derives inputs, lives_while).
	var/list/watch //: list(text = list(/datum/centry))
	/// param pos -> var name (positional constructor arguments).
	var/list/param_pos //: list(text = text)
	/// The params declared with apply =, in order: their setters run at init.
	var/list/param_applies //: list(/datum/centry)
	/// The params declared with apply = and early = TRUE: their setters run in phase 0, before the Initialize() chain (params_early()).
	var/list/param_early //: list(/datum/centry)
	/// The params declared keep = FALSE: dropped once the setters ran.
	var/list/param_drops //: list(/datum/centry)
	/// TRUE when anything must run at preinit / init / destroy.
	var/pre = FALSE as num
	var/init = FALSE as num
	var/destroy = FALSE as num

/// The lifeform plan of D's type (built on first use).
/proc/lifeform_plan_of(datum/D) as /datum/lifeform_plan
	if(!lifeform_plans)
		lifeform_plans = list()
	var/datum/lifeform_plan/P = lifeform_plans[D.type]
	if(P)
		return P
	P = lifeform_plan_build(table_of(D), D)
	lifeform_plans[D.type] = P
	return P

/// type -> its /datum/lifeform_plan, built on first use. A real global (not GLOB): plans are built while the globals are still being made.
GLOBAL_REAL_VAR(list/lifeform_plans) //: list(path = /datum/lifeform_plan)

/// The kinds each plan list collects (kind -> the plan's list var). A target-keyed kind keeps the last entry per target (a subtype re-declares
/// to change it). A static, not a GLOB list: tables are built while the globals are still being made.
/proc/lifeform_kinds() as /list /*returns: list(text = text)*/
	var/static/list/kinds /*: list(text = text) */ = list( // ALLOW(sys_static_getter): the declaration tables are built while the globals are still being made
		ENTRY_ROLLS = "rolls", ENTRY_PRESET = "presets", ENTRY_PARAM = "params", ENTRY_BUILT_FROM = "built_from", ENTRY_REGISTRY = "registries",
		ENTRY_RADIO_LISTEN = "radios", ENTRY_ADJACENCY = "adjacencies", ENTRY_PER_TYPE = "per_types", ENTRY_VARIANTS = "variants", ENTRY_CONTAINS = "contains",
		ENTRY_KNOWS = "knows", ENTRY_STARTS_AS = "starts_as", ENTRY_DERIVES = "derives", ENTRY_LIVES_WHILE = "lives_while",
		ENTRY_ON_ENDING = "on_ending", ENTRY_INPUT = "inputs", ENTRY_KEEPS_IF = "keeps_if", ENTRY_SETUP = "setups")
	return kinds

/proc/lifeform_plan_build(datum/type_table/T, datum/D) as /datum/lifeform_plan
	var/datum/lifeform_plan/P = new
	P.owner_type = T.owner_type
	// One entry per key: the table already replaced an earlier declaration of a key in place (table_add_item()).
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		if(E.kind == ENTRY_TOOLTIP)
			P.tooltip = C // ALLOW(ownership): a per-type plan names a compiled entry of its own table, never freed
			continue
		var/list_name = lifeform_kinds()[E.kind]
		if(!list_name)
			continue
		var/list/into = P.get_var_by_name(list_name)
		if(!into)
			into = list()
			if(!P.set_var_by_name(list_name, into))
				declare_report("forms.dm: [P.type].[list_name] refused the engine's value: it does not fit the var's declared type")
		into += C
	lifeform_plan_finish(P, D)
	return P

/// Whether `D` has a var named `name`: the declared vars of a type, which no run changes.
/proc/datum_has_var(datum/D, name as text) as num
	READS_FROM() // the vars a type declares are fixed when the world compiles
	return name in D.vars

/// Works out what runs when, the watched vars and the positional params; validates against the first instance.
/proc/lifeform_plan_finish(datum/lifeform_plan/P, datum/D) as null
	P.pre = !!(P.rolls || P.presets || P.params || P.per_types || P.built_from || P.variants)
	P.destroy = !!(P.registries || P.radios || P.adjacencies || P.on_ending || P.lives_while || P.derives)
	for(var/datum/centry/C as anything in P.setups)
		var/datum/entry/E = C.item
		var/list/row = list(E.args["handler"], E.args["prefix"], E.args["mapload"])
		if(E.args["early"])
			if(!isatom(D))
				declare_report("[C.origin]: setup([E.args["handler"]], early = TRUE) on [D.type]: only an atom has a phase 0 before its Initialize() chain")
			else if(!hascall(D, E.args["handler"]))
				declare_report("[C.origin]: setup([E.args["handler"]], early = TRUE) on [D.type]: no such proc")
			else
				LAZYADD(P.setup_rows_early, E.args["handler"])
		else if(E.args["with_params"])
			P.setup_with_params = TRUE
			LAZYADD(P.setup_rows_params, list(row))
		else
			LAZYADD(P.setup_rows_plain, list(row))
	for(var/datum/centry/C as anything in P.params)
		var/datum/entry/E = C.item
		if(!datum_has_var(D, E.args["var"]))
			declare_report("[C.origin]: param(\"[E.args["var"]]\") on [D.type]: no such var")
		if(isnum(E.args["pos"]))
			LAZYSET(P.param_pos, "[E.args["pos"]]", E.args["var"])
		if(E.args["apply"])
			if(!hascall(D, E.args["apply"]))
				declare_report("[C.origin]: param(\"[E.args["var"]]\", apply = [E.args["apply"]]) on [D.type]: no such proc")
			else if(E.args["early"])
				if(!isatom(D))
					declare_report("[C.origin]: param(\"[E.args["var"]]\", early = TRUE) on [D.type]: only an atom has a phase 0 before its Initialize() chain")
				else
					LAZYADD(P.param_early, C) // ALLOW(ownership): a per-type plan indexes compiled entries of its own table, never freed
			else
				LAZYADD(P.param_applies, C) // ALLOW(ownership): a per-type plan indexes compiled entries of its own table, never freed
		if(E.args["keep"] == FALSE)
			LAZYADD(P.param_drops, C) // ALLOW(ownership): a per-type plan indexes compiled entries of its own table, never freed
	for(var/datum/centry/C as anything in P.keeps_if)
		var/datum/entry/E = C.item
		if(E.args["instead"] && !hascall(D, E.args["instead"]))
			declare_report("[C.origin]: keeps_if(instead = [E.args["instead"]]) on [D.type]: no such proc")
	P.init = !!(P.setup_rows_plain || P.setup_rows_params || P.keeps_if || P.contains || P.knows || P.param_applies || P.param_drops || P.starts_as || P.derives || P.registries || P.radios || P.adjacencies || P.lives_while)
	for(var/kind_list in list(P.registries, P.radios, P.derives, P.lives_while, P.adjacencies))
		for(var/datum/centry/C as anything in kind_list)
			var/datum/entry/E = C.item
			for(var/var_name in lifeform_watched_vars(E))
				if(!datum_has_var(D, var_name))
					declare_report("[C.origin]: [E.kind]() on [D.type] watches '[var_name]', which it doesn't have")
					continue
				LAZYINITLIST(P.watch)
				LAZYADD(P.watch[var_name], C) // ALLOW(ownership): a per-type plan indexes compiled entries of its own table, never freed

/// The vars an entry follows: its changes re-key, retune, recompute or re-check the scope.
/proc/lifeform_watched_vars(datum/entry/E) as /list /*returns: list(text)*/
	. = list()
	switch(E.kind)
		if(ENTRY_REGISTRY)
			if(istext(E.args["key"]))
				. += E.args["key"]
		if(ENTRY_RADIO_LISTEN)
			if(istext(E.args["freq"]))
				. += E.args["freq"]
		if(ENTRY_ADJACENCY)
			if(istext(E.args["when"]))
				. += E.args["when"]
		if(ENTRY_DERIVES, ENTRY_LIVES_WHILE)
			for(var/read in E.args["from"])
				if(istext(read))
					. += read

/// ENGINE_HOOK_* bits the forms of a compiled table ask of the lifecycle (table_hook_flags()). PREINIT and INIT are per phase: PREINIT only for a
/// form lifeform_preinit() runs (the kinds of lifeform_plan_finish()'s P.pre), INIT only for one lifeform_init() runs (P.init), so an atom whose type
/// declares only setup(early = TRUE), an input or a tooltip never enters engine_holder_preinit()/engine_holder_init() for nothing (507 k preinit
/// entries at a full-map boot, about 100 k with work). The bits are a superset of the plan's (a subtype's re-declared entry may replace a parent's),
/// never a subset. LIFEFORMS and DESTROY stay on for any form: phase 0 (InitAtom()), the change watch and the ending announcement read them.
/proc/lifeform_hook_flags(datum/type_table/T) as num
	. = 0
	var/list/kinds /*: list(text = text) */ = lifeform_kinds()
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		var/kind = E.kind
		if(!kinds[kind] && kind != ENTRY_TOOLTIP)
			continue
		. |= ENGINE_HOOK_LIFEFORMS | ENGINE_HOOK_DESTROY
		switch(kind)
			if(ENTRY_ROLLS, ENTRY_PRESET, ENTRY_PER_TYPE, ENTRY_VARIANTS, ENTRY_BUILT_FROM)
				. |= ENGINE_HOOK_PREINIT
			if(ENTRY_PARAM)
				. |= ENGINE_HOOK_PREINIT | ENGINE_HOOK_INIT // checked and defaulted at preinit; apply = setters and keep = FALSE drops run at init
			if(ENTRY_SETUP)
				if(!E.args?["early"])
					. |= ENGINE_HOOK_INIT // setup(early = TRUE) runs in phase 0 (setup_early()), the others are noted by lifeform_init()
			if(ENTRY_KEEPS_IF, ENTRY_CONTAINS, ENTRY_KNOWS, ENTRY_STARTS_AS, ENTRY_DERIVES, ENTRY_REGISTRY, ENTRY_RADIO_LISTEN, ENTRY_ADJACENCY, ENTRY_LIVES_WHILE)
				. |= ENGINE_HOOK_INIT

// ---- the lifecycle dispatch (engine_holder_preinit/init/destroy, code/engine/declare/scopes.dm) ----

/// Before the type's init code reads the instance: positional params, param checks, per_type tables, rolls.
/proc/lifeform_preinit(datum/holder, mapload as num) as null
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	if(!P.pre)
		return
	if(P.params || P.built_from)
		if(param_early_done?[holder])
			param_early_done?.Remove(holder) // phase 0 already checked and defaulted them (params_early())
		else
			params_preinit(holder, P, mapload)
	if(P.per_types)
		per_type_bind(holder, P)
	if(P.variants)
		variant_apply(holder) // before the rolls: a roll of a var the row sets still wins, as it did after the old apply_variant()
	if(P.presets)
		presets_run(holder, P, mapload)
	if(P.rolls)
		rolls_run(holder, P, mapload)

/// After the capabilities initialized: contents, languages, starting state, derived values, registries, radio, adjacency, scopes.
/proc/lifeform_init(datum/holder, mapload as num) as null
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	if(!P.init)
		return
	if(P.keeps_if)
		keeps_if_init(holder, P)
		if(init_discard_pending?[holder])
			return // a failed keeps_if() discards it: no starting contents, registries, radio or adjacency for an atom about to go
	if((P.setup_rows_plain || P.setup_rows_params) && isatom(holder))
		setup_note(holder, P)
	if(P.contains)
		roll_creator_push(holder) // what it creates rolls from its stream
		contains_init(holder, P)
		roll_creator_pop(holder)
	else if(P.rolls)
		if(GLOB.roll_rollers)
			GLOB.roll_rollers -= holder // its own rolls are done
	if(P.knows)
		knows_init(holder, P)
	if(P.param_applies || P.param_drops)
		params_apply(holder, P)
		if(QDELETED(holder))
			return
	if(P.starts_as)
		starts_as_init(holder, P)
	if(P.derives)
		derives_init(holder, P)
	if(P.registries)
		registry_init(holder, P)
	if(P.radios)
		radio_listen_init(holder, P)
	if(P.adjacencies)
		adjacency_init(holder, P)
	if(P.lives_while)
		lives_while_init(holder, P)

/// First in the destroy transaction: the ending's hooks and notice, then what the forms joined is left.
/proc/lifeform_destroy(datum/holder) as null
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	ending_announce(holder, P)
	if(!P.destroy)
		return
	if(P.lives_while)
		lives_while_teardown(holder)
	if(P.radios)
		radio_listen_teardown(holder, P)
	if(P.adjacencies)
		adjacency_teardown(holder, P)
	if(P.derives)
		LAZYREMOVE(GLOB.derives_running, holder)

// ---- the change watch ----

/// TRUE when a form of E's type follows `key` (rx_readers() asks, so state_changed() publishes the write). Asked only for a key the reader plan
/// says some form may follow (PLAN_READ_LIFEFORM, code/engine/change/plan.dm).
/proc/lifeform_watching(datum/E, key as text) as num
	var/datum/type_table/T = type_table_store?[E.type]
	if(!T || !(T.hook_flags & ENGINE_HOOK_LIFEFORMS))
		return FALSE
	var/datum/lifeform_plan/P = lifeform_plan_of(E)
	return !!P.watch?[key]

/// `key` of E was written: each form that follows it reacts now (a re-key, a retune, a recompute, a scope check). Synchronous: the reaction is
/// part of the write, so a registry lookup on the next line sees the new key.
/proc/lifeform_published(datum/E, key as text) as null
	if(QDELING(E) || param_writing)
		return
	var/datum/type_table/T = type_table_store?[E.type]
	if(!T || !(T.hook_flags & ENGINE_HOOK_LIFEFORMS))
		return
	var/datum/lifeform_plan/P = lifeform_plan_of(E)
	for(var/datum/centry/C as anything in P.watch?[key])
		var/datum/entry/F = C.item
		switch(F.kind)
			if(ENTRY_REGISTRY)
				registry_rekey(E, C)
			if(ENTRY_RADIO_LISTEN)
				radio_listen_tune(E, C)
			if(ENTRY_DERIVES)
				derives_compute(E, C)
			if(ENTRY_LIVES_WHILE)
				lives_while_check(E, C)
			if(ENTRY_ADJACENCY)
				adjacency_when_changed(E, C)

// ---- plain datums ----

/// A non-atom datum whose type declares a lifecycle form runs it from New(): /datum/New() calls this when the generated flag
/// `lifeform_declared` is set (analyze gen declare sets it for a non-atom CAPABILITIES block that names a form or an owns_* with starts =).
/datum/var/tmp/lifeform_declared = FALSE as num

/proc/lifeform_datum_new(datum/D) as null
	var/datum/make_args/made
	if(length(GLOB?.make_pending))
		made = make_pending_for(D) // a make() of this type: its params, before anything else
	lifecycle_initialize(D) // preinit (rolls, params) and owns_one/owns_many starts =
	var/datum/type_table/T = table_of(D)
	if((T.hook_flags & ENGINE_HOOK_AFTER_INIT) && !made)
		// after_init() on a plain datum: its init is complete when the whole New() chain has returned, which only the creator sees. make()
		// arms it then (make_build()); a bare new() never would, so it is refused here (and by the lifeforms lint where the type is literal).
		declare_report("new [D.type]: the type declares after_init(), which a plain datum runs only when made with make([D.type]) (code/engine/actions/after_init.dm)")
	if(T.hook_flags & ENGINE_HOOK_STATS)
		stat_holder_init(D, FALSE) // a factors() entry's table lands on the entity its relation names once that relation is set
	if(T.hook_flags & ENGINE_HOOK_MODES)
		modes_init(D, T) // a plain datum with modes() starts in the state its var names, as an atom does when it initializes
	if(T.hook_flags & ENGINE_HOOK_LIFEFORMS)
		lifeform_init(D, FALSE)
		if(param_drop_pending?[D])
			params_drop(D)
	hooks_change_baseline(D) // the baseline of an on_change hook, and of the wake hook of an every() below
	type_every_arm(D, T) // Plain-datum repeat timers are owned by the datum and leave with it.

/// Legacy declaration policy is outside the lifecycle kernel.
/proc/lifecycle_initialize(datum/D, mapload = FALSE as num) as null
	return D.initialize_compatibility(mapload)

/datum/proc/initialize_compatibility(mapload as num) as null
	return
