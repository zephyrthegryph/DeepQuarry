// Per-type lists (doc/rewrite/dx_conventions.md §2). Defines: code/defines/engine/type_list.dm.

/**
 * The list D's type returns from the well-known proc `proc_ref` (PROC_REF(interactions), ...),
 * built once per (type, proc) by calling it on the first instance that asks, and shared: never
 * write into it. Nested lists stay as the proc returned them; a null result is an empty list.
 */
/proc/type_list(datum/D, proc_ref /*: /proc|text */, post /*: /proc */) as /list /*returns: list(/datum|path|text|num)*/
	PROC_SLOT(post)
	PROC_SLOT(proc_ref)
	var/key = "[D.type]|[proc_ref]"
	// The cache's store read directly (CACHED_KEY()'s fast path); a miss builds here, not through the cache's builder, so proc_ref and
	// post reach build_type_list() as slots (a miss's arglist() would hide them from the analysis).
	var/list/result = _scs_type_lists[key]
	if(!result)
		var/list/known = SHARED_CACHE(type_lists).recall(key)
		result = known ? known[1] : SHARED_CACHE(type_lists).keep(key, build_type_list(D, proc_ref, post))
#if (defined(UNIT_TESTS) && !defined(BENCHMARK)) || defined(SPACEMAN_DMM)
	else
		SHARED_CACHE(type_lists).guard_lookups++
		SHARED_CACHE(type_lists).verify(key, result) // a test build checks every hit against the snapshot, as CACHED_KEY() does
#endif
#if defined(UNIT_TESTS) && !defined(BENCHMARK)
	type_list_purity_check(D, proc_ref, result, post)
#endif
	return result

/// Builds a type_lists entry (type_list() calls it on a miss). `post` (a global proc ref, optional) maps the built list once, before it
/// is cached (capabilities are interned through it). Both are proc-ref slots: no guard.
PROC_SUMMARY(/proc/build_type_list) // per-type declaration data, the same for every instance (type_list_purity_check() holds it): no entity state
/proc/build_type_list(datum/D, proc_ref /*: /proc|text */, post /*: /proc */) as /list /*returns: nested(text|num|path|/datum|/file|/icon|/proc|null)*/
	PROC_SLOT(post)
	PROC_SLOT(proc_ref)
	var/result
	try
		// A type proc is called on the instance; a global builder takes it (caps_build(A)). The receiver branch comes first: the slot row
		// is made from it, and the global branch's argument joins it (gens/callable_procs.rs).
		if(!IS_GLOBAL_PROC_REF(proc_ref))
			result = PLANNED_CALL(D, proc_ref)()
		else
			result = PLANNED_CALL_GLOBAL(proc_ref)(D)
	catch(var/exception/e)
		// Surface it and don't cache an empty list: the next instance tries again (and fails loudly).
		throw EXCEPTION("type_list: [D.type].[proc_ref] failed while building: [e] ([e.file]:[e.line])")
	if(isnull(result))
		result = list()
	else if(!islist(result))
		stack_trace("type_list: [D.type].[proc_ref] returned [result], not a list")
		result = list(result)
	if(post)
		result = PLANNED_CALL_GLOBAL(post)(result)
	return result

/// The names of the vars of D's type that count toward its signature (saved vars, not "vars" or "tag"), built once per type: whether a
/// var is saved depends on the type alone, so the per-var issaved() test need not run again for every datum signed.
/proc/signature_vars_of(datum/D) as /list /*returns: list(text)*/
	var/static/list/by_type = list()
	var/list/names = by_type[D.type]
	if(names)
		return names
	names = list()
	for(var/name in D.vars)
		if(name == "vars" || name == "tag" || !D.saved_var_by_name(name))
			continue
		names += name
	by_type[D.type] = names
	return names

/**
 * A stable text signature of a value, for interning shared declaration data: numbers, text, paths,
 * lists (keys and values) and non-atom datums (their type and every saved var that differs from its
 * initial value; tmp vars are caches and don't count). Atoms are keyed by a never-reused uid.
 */
/proc/datum_signature(value, depth = 0 as num) as text
	if(isnull(value))
		return "~"
	if(isnum(value))
		return "n[value]"
	if(istext(value))
		return "t[length(value)]:[value]"
	if(ispath(value))
		return "p[value]"
	if(depth > 8)
		return "?"
	if(islist(value))
		var/list/L = value
		var/list/parts /*: list(null|text) */ = list()
		for(var/i in 1 to length(L))
			var/k = L[i]
			var/entry = isnum(k) ? "n[k]" : datum_signature(k, depth + 1)
			if(!isnum(k) && !isnull(k) && !isnull(L[k]))
				var/lv = L[k]
				entry += isnum(lv) ? "=n[lv]" : "=" + datum_signature(lv, depth + 1)
			parts += entry
		return "\[[jointext(parts, ",")]]"
	if(isatom(value))
		var/atom/A = value
		return "a[SHARED_CACHE_UID(A)]"
	if(isdatum(value))
		var/datum/D = value
		var/list/parts /*: list(null|text) */ = list()
		for(var/name in signature_vars_of(D))
			var/v = D.get_var_by_name(name)
			if(v == D.initial_var_by_name(name))
				continue
			parts += isnum(v) ? "[name]:n[v]" : "[name]:[datum_signature(v, depth + 1)]"
		return "d[D.type]{[jointext(parts, ";")]}"
	return "x[value]"

DECLARE_SHARED_CACHE(type_lists, null, SC_NEVER) /* no builder: type_list() builds its own misses (build_type_list()) */ //: list(text = list(path))

/// "[type]|[proc]" -> the first instance's ref, until a second instance has been compared (then TRUE).
GLOBAL_LIST_EMPTY(type_list_purity) //: list(text = text)
/// Impurity reports this round (the fixture test reads it).
GLOBAL_LIST_EMPTY(type_list_impure) //: list(text)
/// Set by the fixture test around a deliberate impurity: record it without a runtime.
GLOBAL_VAR_INIT(type_list_expect_impure, FALSE) //: num|null

/// Structural equality for per-type list results: lists element by element (keys and values),
/// datums by type and by every non-tmp var that differs from its initial value, anything else by ==.
/proc/type_list_same(a, b, depth as num) as num
	if(a == b)
		return TRUE
	if(depth > 8)
		return TRUE // deep enough: constructors return shallow data
	if(islist(a) && islist(b))
		var/list/la = a
		var/list/lb = b
		if(length(la) != length(lb))
			return FALSE
		for(var/i in 1 to length(la))
			var/ka = la[i]
			var/kb = lb[i]
			if(!type_list_same(ka, kb, depth + 1))
				return FALSE
			if(!isnum(ka) && !isnull(ka) && !type_list_same(la[ka], lb[kb], depth + 1))
				return FALSE
		return TRUE
	if(isdatum(a) && isdatum(b) && !isatom(a) && !isatom(b))
		var/datum/da = a
		var/datum/db = b
		if(da.type != db.type)
			return FALSE
		for(var/name in da.vars)
			if(name == "vars" || name == "tag")
				continue
			if(!da.saved_var_by_name(name))
				continue // tmp vars are caches filled on use (a capability's built_entries), not declared data
			var/va = da.get_var_by_name(name)
			if(va == da.initial_var_by_name(name) && db.get_var_by_name(name) == db.initial_var_by_name(name))
				continue
			if(!type_list_same(va, db.get_var_by_name(name), depth + 1))
				return FALSE
		return TRUE
	return FALSE
