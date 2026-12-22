// Declarative lifecycle: the per-type declaration table and the code that runs it
// (doc/rewrite/declarative_lifecycle.md, macros in code/defines/engine/lifecycle_decl.dm).
//
// A type's DECLARE_* lines each override declare_lifecycle() and add one entry on top of the
// parent's. lifecycle_decls_of() builds the table once per type (the first instance asks) in the
// `lifecycle_decls` shared cache (doc/rewrite/caching.md), so every lookup after the first is one
// list read. Built appearances live in the `decl_appearance` shared cache and binder singletons in
// `decl_binders`: the declaration runtime keeps no private cache. Nothing here allocates per
// instance except what the declarations create.
//
// Order (also in the define file's header and the doc, keep all three in step):
//   init:          starting occupants (owns_one / owns_many with starts =),
//                  gas, appearance
//   materialize:   registries, service members, binds
//   dematerialize: service leave, bind release
//   destroy:       phase 1 bind release; phase 4 children (their relation kind);
//                  phase 6 destroy effects

/// DECLARE_* plumbing. Every override adds to `decls` after calling ..().
/datum/proc/declare_lifecycle(datum/lifecycle_decls/decls) as null
	SHOULD_CALL_PARENT(TRUE)
	SHOULD_NOT_SLEEP(TRUE)
	return

/// The declaration table for D's type, or null when the type declares nothing.
/// Hot (every update_icon() asks), so a type with no declarations caches its table too (with
/// work = 0) rather than FALSE: a falsy entry would miss the cache's fast path.
/proc/lifecycle_decls_of(datum/D) as /datum/lifecycle_decls
	var/datum/lifecycle_decls/decls = CACHED_KEY(lifecycle_decls, D.type, D)
	return decls.work ? decls : null

/// Builder for lifecycle_decls: D is the first instance of its type to ask (finish() validates
/// the declarations against it). Keyed by type; a per-type table never goes stale.
/proc/build_lifecycle_decls(datum/D) as /datum/lifecycle_decls
	var/datum/lifecycle_decls/decls = new /datum/lifecycle_decls(D.type)
	D.declare_lifecycle(decls)
	decls.finish(D)
	if(!decls.work)
		// Only the flag is read for a type with nothing to do: drop what it declared.
		return decls.emptied()
	return decls

DECLARE_SHARED_CACHE(lifecycle_decls, GLOBAL_PROC_REF(build_lifecycle_decls), SC_NEVER) //: list(path = /datum/lifecycle_decls)

/// One type's declarations. Read-only after finish().
/datum/lifecycle_decls
	var/owner_type //: path|null
	/// DECL_WORK_* bits: which lifecycle points have anything to do.
	var/work = 0 as num

	/// list(var, volume, temperature, list(gas = kPa)), or null.
	var/list/gas //: tuple(text, num|text, num, list(text = num))
	/// Registry ids declared with DECLARE_REGISTRY that are conditional (joined at materialize).
	var/list/registries //: list(text)
	/// list of list(service GLOB name, join proc, leave proc).
	var/list/services //: list(tuple(text, text|null, text|null))
	/// /datum/decl_binder types.
	var/list/binders //: list(path)

/datum/lifecycle_decls/New(owner_type /*: path */)
	src.owner_type = owner_type

/// A table with no work: every declaration list dropped (finish() found nothing to run).
/datum/lifecycle_decls/proc/emptied() as /datum/lifecycle_decls
	gas = null
	registries = null
	services = null
	binders = null
	return src

/datum/lifecycle_decls/proc/set_gas(var_name as text, volume as num|text, temperature as num, list/gases /*: list(text = num) */) as null
	gas = list(var_name, volume, temperature, gases)


/datum/lifecycle_decls/proc/add_registry(id as text) as null
	LAZYOR(registries, id)

/datum/lifecycle_decls/proc/add_service(service as text, join /*: text|null */, leave /*: text|null */) as null
	LAZYADD(services, list(list(service, join, leave)))

/datum/lifecycle_decls/proc/add_binder(binder /*: path */) as null
	LAZYOR(binders, binder)

/// Validates the declarations against the first instance and works out the work bits.
/// A bad declaration is reported and dropped here, once per type, never mid-lifecycle.
/datum/lifecycle_decls/proc/finish(datum/D) as null
	if(gas && !(gas[1] in D.vars))
		stack_trace("DECLARE_GAS([owner_type], \"[gas[1]]\"): no such var; dropped")
		gas = null
	validate_registries()
	if(gas)
		work |= DECL_WORK_INIT
	if(registries || services || binders)
		work |= DECL_WORK_MATERIALIZE
	if(binders)
		work |= DECL_WORK_UNBIND

/// A declared value that may be a var name: the instance's value for a string.
/proc/lifecycle_decl_value(datum/D, value as num|text) /*returns: field(D, value)|num|text*/
	if(istext(value))
		return D.get_var_by_name(value)
	return value


/datum/lifecycle_decls/proc/validate_registries() as null
	return

/**
 * Makes D's starting occupants (owns_one() / owns_many() with `starts =`): for each declared var, the var itself wins (a path in it, a map edit, is made; an
 * instance in it makes nothing), else the declared spec is made (a var name reads the instance's var, so
 * `starts = nameof(cell_type)` follows a map or subtype override). A list var takes a list of paths or
 * list(path = count). Children are created with `new type(D)` and adopted through rel_set() / rel_add().
 */
/proc/own_init_starts(datum/D, datum/own_table/T, mapload = FALSE as num, early_pass = FALSE as num) as null
	if(!T)
		T = own_table_of(D)
	var/list/starts /*: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null) */ = T.start_vars
	if(!starts)
		return
	var/list/early /*: list(text = num) */ = T.early_vars
	for(var/var_name in starts)
		if(!!early?[var_name] != !!early_pass)
			continue // the early occupants are built before the Initialize() chain (InitAtom()), the others at its root
		var/current = D.get_var_by_name(var_name)
		var/default = starts[var_name]
		var/list/start_args = null
		if(istype(default, /datum/entry)) // pick_one(), when(), a proc, or starts_args = (code/engine/declare/relations.dm)
			var/list/resolved = starts_resolve(D, default, mapload)
			default = resolved[1]
			start_args = starts_args_resolve(D, resolved[2]) // OWNER is the holder (code/engine/lifeforms/contents.dm)
		else if(istext(default))
			if(default in D.vars)
				default = D.get_var_by_name(default) // a var holding the type
			else
				// A PROC_REF decides everything: it is called with the var's current value (and whether the holder is map-loaded) and returns
				// what the var starts with (a type, a list of types, instances it made, or key = instance for an associative owns_many), which
				// replaces that value.
				own_start_from_proc(D, var_name, call_named(D, default, current, mapload))
				continue
		if(islist(current) || (isnull(current) && islist(default)))
			var/list/spec = islist(current) ? current : default
			// Detach the spec before adoption, even if the field must always be a list.
			D.set_var_by_name(var_name, D.requires_list_by_name(var_name) ? list() : null)
			for(var/datum/child as anything in lifecycle_decl_child_list(D, spec, start_args))
				lifecycle_decl_adopt_child(D, var_name, child, TRUE)
			continue
		if(isdatum(current))
			continue
		var/path = ispath(current) ? current : default
		if(ispath(path))
			D.set_var_by_name(var_name, null)
			lifecycle_decl_adopt_child(D, var_name, starts_construct(path, D, start_args), FALSE)
	if(T.start_sets)
		for(var/var_name in T.start_sets)
			if(!!early?[var_name] != !!early_pass)
				continue
			own_apply_starts_set(D, var_name, T.start_sets[var_name])

/// owns_*(starts_set = list(var = value)): each occupant of D.var_name gets each value, through its set_<var>() when it has one.
/// starts_set = list(var = holder_var(nameof(x))): the occupant takes the holder's x when it is configured (a camera's tag from its drone's
/// channel), where a constant would not do.
/proc/holder_var(var_name as text) as /datum/entry
	return entry_make("holder_var", null, list("var" = var_name))

/proc/own_apply_starts_set(datum/D, var_name as text, list/settings /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */) as null
	var/value = D.get_var_by_name(var_name)
	var/list/children = islist(value) ? value : list(value)
	for(var/datum/child as anything in children)
		if(!isdatum(child))
			continue
		for(var/key in settings)
			var/setting = settings[key]
			if(istype(setting, /datum/entry))
				var/datum/entry/E = setting
				if(E.kind == "holder_var")
					setting = D.get_var_by_name(E.args["var"])
			if(hascall(child, "set_[key]"))
				call(child, "set_[key]")(setting)
			else if(key in child.vars)
				if(!child.set_var_by_name(key, setting))
					declare_report("lifecycle.dm: [child.type].[key] refused the engine's value: it does not fit the var's declared type")
			else
				OWN_REPORT("[D.type].[var_name]: starts_set names '[key]', which [child.type] doesn't have")

/// One starting occupant of `path` for holder D: `new path(D, start_args...)`, or, when start_args begins with NO_LOC, `new path(rest...)`.
/proc/starts_construct(path /*: path /datum */, datum/D, list/start_args /*: list(json|path|/datum|/file)|null */) as /datum
	if(length(start_args) && start_args[1] == NO_LOC)
		var/list/rest = start_args.Copy(2)
		return length(rest) ? new path(arglist(rest)) : new path
	return length(start_args) ? new path(arglist(list(D) + start_args)) : new path(D)

/// Adopts what a starts = PROC_REF returned: one value (a type or an instance) for a one var; for a many var a list of types and instances,
/// or an associative list of key = instance, adopted under the keys.
/proc/own_start_from_proc(datum/D, var_name as text, result /*: path|/datum|list(path|/datum)|list(path = num)|list(text|path|/datum = /datum)|null */) as null
	D.set_var_by_name(var_name, D.requires_list_by_name(var_name) ? list() : null)
	if(isnull(result))
		return
	if(!islist(result))
		var/datum/child = ispath(result) ? new result(D) : result
		if(isdatum(child))
			lifecycle_decl_adopt_child(D, var_name, child, FALSE)
		return
	for(var/entry in result)
		var/value = result[entry]
		if(isdatum(value)) // key = instance
			lifecycle_decl_adopt_child(D, var_name, value, TRUE, entry)
			continue
		if(isdatum(entry))
			lifecycle_decl_adopt_child(D, var_name, entry, TRUE)
		else if(ispath(entry))
			// A count constructs the group before adopting any member.
			if(isnum(value) && value > 1)
				for(var/datum/child as anything in lifecycle_decl_child_list(D, list((entry) = value)))
					lifecycle_decl_adopt_child(D, var_name, child, TRUE)
			else
				lifecycle_decl_adopt_child(D, var_name, starts_construct(entry, D, null), TRUE)

/// A list of children from `spec`: paths become new instances (a `path = count` entry makes
/// count of them), instances already in it are kept.
/proc/lifecycle_decl_child_list(datum/D, list/spec /*: list(path|/datum)|list(path = num) */, list/start_args /*: list(json|path|/datum|/file)|null */ = null) as /list /*returns: list(/datum|null)*/
	var/list/made /*: list(/datum|null) */ = list()
	for(var/entry in spec)
		if(ispath(entry))
			var/count = spec[entry]
			if(!isnum(count) || count < 1)
				count = 1
			for(var/i in 1 to count)
				made += starts_construct(entry, D, start_args)
		else if(isdatum(entry))
			made += entry
	return made

/// Adopts a starting occupant through the declared write verbs (the var is declared owns_one / owns_many; a movable child in contents
/// may be CONTAINED), then wires the child's back relation when its type names one (default_child_backref()). `key` adopts it under
/// that key in an associative owns_many.
/proc/lifecycle_decl_adopt_child(datum/D, var_name as text, datum/child, as_list as num, key /*: num|text|path|/datum|null */ = null) as null
	if(QDELETED(child))
		return // a keeps_if()/setup constructor that ended cannot become a starting target
	if(as_list)
		rel_add(D, var_name, child, key)
	else
		rel_set(D, var_name, child)
	var/back = child.default_child_backref()
	if(back)
		rel_set(child, back, D)

/// The var (a REF) on a default child that names the holder that made it, or null.
/datum/proc/default_child_backref() as text
	return null
