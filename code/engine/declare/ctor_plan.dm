// The construction plan of an atom type (doc/rewrite/proposals/init_plan.md, E2). Every map-loaded atom asked the same per-type questions of a
// dozen tables on its way through InitAtom(), Initialize(), lifecycle_decls_init() and caps_init(): does it have early occupants, early params,
// early setup rows, preinit work, starting occupants, declared gas, engine init work, per-instance every() work, is it on the init_from_table
// path, is it a map resolver. Those are facts of the type. The plan is their CTOR_* bits (code/defines/engine/ctor_plan.dm), one number per type,
// built once; InitAtom() fetches it once and the steps below it read it from ctor_plan_current, so an atom answers the questions from one lookup
// and skips every step it has nothing for. A plan is built only once the declaration globals exist (init_plan_of() answers); before that every
// step takes its old path. init_plan_parity compares the plan path against a recorded state of the path before plans (E7).

/// type -> its CTOR_* bits (CTOR_PLANNED always set). A real global: atoms initialize while the globals are still being made.
GLOBAL_REAL_VAR(list/ctor_plans) //: list(path = num)
/// The CTOR_* bits of the atom whose Initialize() chain InitAtom() runs (GLOB.atom_initializing's), or 0. Saved and restored around a nested init.
GLOBAL_REAL_VAR(ctor_plan_current) = 0 as num
/// Plans built (the bench reads it).
GLOBAL_REAL_VAR(ctor_plans_built) = 0 as num
/// Atoms CreateAtoms() initialized through InitAtomInert() (the plan census logs it).
GLOBAL_REAL_VAR(ctor_inert_inits) = 0 as num

/// The CTOR_* bits of A's type, or 0 while they cannot be worked out yet (the steps take their old path then).
/proc/ctor_plan_of(atom/A) as num
	var/bits = ctor_plans?[A.type]
	if(bits)
		return bits
	var/datum/type_table/T = table_of(A)
	var/datum/init_plan/IP = init_plan_of(A, T)
	if(!IP || !GLOB?.init_from_table_types)
		ctor_plan_miss(A, IP, T)
		return 0
	bits = CTOR_PLANNED
	var/datum/own_table/own = own_table_of(A)
	if(own.early_vars)
		bits |= CTOR_EARLY_STARTS
	if(own.start_vars)
		bits |= CTOR_STARTS
	if(own.engine_hooks & ENGINE_HOOK_PREINIT)
		bits |= CTOR_PREINIT
	if(own.engine_hooks & ENGINE_HOOK_INIT)
		bits |= CTOR_ENGINE_INIT
	if(T.hook_flags & ENGINE_HOOK_LIFEFORMS)
		var/datum/lifeform_plan/LP = lifeform_plan_of(A)
		if(LP.param_early)
			bits |= CTOR_PARAM_EARLY
		if(LP.setup_rows_early)
			bits |= CTOR_SETUP_EARLY
		if(IP.steps == 1 && LP.setup_rows_plain && !LP.setup_rows_params && !LP.setup_with_params && !LP.keeps_if && !LP.contains && !LP.knows && !LP.param_applies && !LP.param_drops && !LP.starts_as && !LP.derives && !LP.registries && !LP.radios && !LP.adjacencies && !LP.lives_while && !LP.rolls && isatom(A))
			bits |= CTOR_SETUP_ONLY
	if(GLOB.init_from_table_types[A.type])
		bits |= CTOR_FROM_TABLE
	if(static_built_of(static_table_of(A.type), ENTRY_MAP_RESOLVER)) // map_resolver_info_of(), the library's reader
		bits |= CTOR_RESOLVER
	var/datum/lifecycle_decls/decls = lifecycle_decls_of(A)
	if(decls && (decls.work & DECL_WORK_INIT) && decls.gas)
		bits |= CTOR_DECLS_INIT
	if(rx_type_enrols(A))
		bits |= CTOR_ENROLS
	if((bits & CTOR_FROM_TABLE) && !(bits & (CTOR_EARLY_STARTS | CTOR_PARAM_EARLY | CTOR_RESOLVER)) && (!(bits & CTOR_ENGINE_INIT) || (bits & CTOR_SETUP_ONLY)))
		bits |= CTOR_INERT
	if(!ctor_plans)
		ctor_plans = list()
	ctor_plans[A.type] = bits
	ctor_plans_built++
	return bits

/// Why ctor_plan_of() answered 0 (no plan): reason -> calls, and reason -> type -> calls. The boot census InitAtom()'s callers log at the end of a map load
/// (ctor_plan_census_report()): an atom that gets no plan takes every step's old path.
GLOBAL_REAL_VAR(list/ctor_plan_misses) //: list(text = num)
GLOBAL_REAL_VAR(list/ctor_plan_miss_types) //: list(text = list(text = num))

/proc/ctor_plan_miss(atom/A, datum/init_plan/IP, datum/type_table/T) as null
	var/reason
	if(!IP)
		reason = (T == table_empty()) ? "empty type table" : "init plan: declaration globals not made (change_index_by_type, verb_entry_sets)"
	else if(!GLOB)
		reason = "GLOB not made"
	else
		reason = "GLOB.init_from_table_types not made"
	if(!ctor_plan_misses)
		ctor_plan_misses = list()
		ctor_plan_miss_types = list()
	ctor_plan_misses[reason] += 1
	var/list/by_type = ctor_plan_miss_types[reason]
	if(!by_type)
		by_type = list()
		ctor_plan_miss_types[reason] = by_type
	by_type[A.type] += 1

/// Logs the plan census: plans built, the atoms that got none and why (the five types each reason hit most).
/proc/ctor_plan_census_report(label as text) as null
	var/missed = 0
	for(var/reason in ctor_plan_misses)
		missed += ctor_plan_misses[reason]
	log_world("CTOR PLAN census ([label]): [ctor_plans_built] plans built, [length(ctor_plans)] types planned; [missed] ctor_plan_of() answers without a plan; [ctor_inert_inits] atoms took the inert path (InitAtomInert())")
	for(var/reason in ctor_plan_misses)
		var/list/by_type /*: list(text = num) */ = ctor_plan_miss_types[reason]
		var/list/top /*: list(text) */ = list()
		for(var/type in by_type)
			top += "[type]=[by_type[type]]"
		if(length(top) > 8)
			top.Cut(9)
		log_world("CTOR PLAN census ([label]): [ctor_plan_misses[reason]] without a plan: [reason] ([length(by_type)] types; first: [jointext(top, ", ")])")

/// type -> atoms of it the boot's world scan initialized (CreateAtoms() counts them by run of the same type). The census names the types the load is made of.
GLOBAL_REAL_VAR(list/ctor_plan_scanned) //: list(path = num)

/proc/ctor_plan_census_scanned(type /*: path */, count as num) as null
	if(!ctor_plan_scanned)
		ctor_plan_scanned = list()
	ctor_plan_scanned[type] += count

/// The CTOR_* bits of a plan by name.
/proc/ctor_plan_bits_text(bits /*: num */) as text
	var/static/list/names /*: list(text = num) */ = list("early_starts" = CTOR_EARLY_STARTS, "param_early" = CTOR_PARAM_EARLY, "setup_early" = CTOR_SETUP_EARLY, "from_table" = CTOR_FROM_TABLE,
		"resolver" = CTOR_RESOLVER, "preinit" = CTOR_PREINIT, "starts" = CTOR_STARTS, "decls_init" = CTOR_DECLS_INIT, "engine_init" = CTOR_ENGINE_INIT,
		"enrols" = CTOR_ENROLS, "setup_only" = CTOR_SETUP_ONLY, "materialize_known" = CTOR_MATERIALIZE_KNOWN, "materialize_work" = CTOR_MATERIALIZE_WORK, "inert" = CTOR_INERT)
	if(!bits)
		return "no plan"
	var/list/held /*: list(text) */ = list()
	for(var/name in names)
		if(bits & names[name])
			held += name
	return length(held) ? jointext(held, "+") : "planned, no work"

/// Logs the atoms the world scan initialized by type, the most numerous first: count, the type's plan bits and its derive flags (type_derive_flags()).
/proc/ctor_plan_census_scanned_report(label as text, limit = 15 as num) as null
	var/list/left /*: list(path = num) */ = ctor_plan_scanned?.Copy()
	var/total = 0
	for(var/type in left)
		total += left[type]
	var/list/rows /*: list(text) */ = list()
	while(length(rows) < limit && length(left))
		var/best
		for(var/type in left)
			if(isnull(best) || left[type] > left[best])
				best = type
		rows += "[best] x[left[best]] ([ctor_plan_bits_text(ctor_plans?[best])]; derives [GLOB.type_derives_cache[best] || 0])"
		left -= best
	log_world("CTOR PLAN census ([label]): the world scan initialized [total] atoms of [length(ctor_plan_scanned)] types; the most numerous: [jointext(rows, "; ")]")
