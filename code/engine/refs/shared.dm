// Shared (doc/rewrite/ownership.md §2): immortal registry singletons and DEFs.
//
// REGISTRY_TYPE(path, getter) (getter: a global proc's bare name) replaces the fiat the static type list list: membership is proven at
// runtime by the getter, which returns the registered instance D stands for. The registry
// declarations themselves live next to each registry (grep REGISTRY_TYPE); the ones for types
// with no better home are in registry_types.dm.

/// REGISTRY_TYPE(PATH, GETTER): the registered instance this datum stands for (its registry's getter, called directly), or null for a
/// type that is no registry's.
/datum/proc/registry_instance() as /datum
	return null

/// TRUE when `D` is the registered instance of its registry: shared, immortal, never tracked.
/proc/is_registered(datum/D) as num
	if(!isdatum(D))
		return FALSE
	var/datum/registered = D.registry_instance()
	return !isnull(registered) && registered == D

/// Points holder.var_name at a registered instance (or null). Asserts registration.
/proc/shared_set(datum/holder, var_name as text, datum/value) as /datum
	if(!isnull(value) && !own_guard(holder, value, "shared_set([var_name])")) // the one teardown guard (guard.dm)
		return null
	if(!isnull(value) && !is_registered(value))
		OWN_REPORT("[holder.type].[var_name] is SHARED but [value.type] is not a registered instance (own it, or make the var PROTO)")
	if(!holder.set_var_by_name(var_name, value))
		declare_report("shared.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")
	own_field_changed(holder, var_name)
	return value

// ---------------------------------------------------------------- DEF freeze (test builds)

/// D's vars as name -> stable text digest (lists by content, datums by type and ref).
/proc/def_freeze_digest(datum/D) as /list /*returns: list(text = text)*/
	. = list()
	for(var/name in D.vars)
		if(name in list("vars", "gc_destroyed", "sched_rec", "change_listen", "handle_slot", "refs_in", "datum_flags", "tag", "own_holder_ref", "own_slot", "cached_ref"))
			continue
		var/value = D.get_var_by_name(name)
		if(!issaved(value) && !islist(value))
			continue
		.[name] = md5(def_freeze_value(value, 2))

/proc/def_freeze_value(value, depth as num) as text
	if(islist(value))
		if(depth <= 0)
			return "list([length(value)])"
		var/list/L = value
		var/list/out /*: list(null|text) */ = list()
		for(var/key in L)
			out += isnum(key) ? def_freeze_value(key, depth - 1) : "[def_freeze_value(key, depth - 1)]:[def_freeze_value(L[key], depth - 1)]"
		return "([jointext(out, ",")])"
	if(isdatum(value))
		var/datum/V = value
		return "[V.type]@[ref(V)]"
	return "[value]"

/// The enumerable registries' instance lists, for the DEF freeze: each a list (or assoc) of registered instances whose vars must not change
/// after boot. The engine knows none; the library's registries answer (code/library/ownership/registry_types.dm).
/datum/controller/global_vars/proc/registry_enumerations() as /list /*returns: list(list(/datum))*/
	return list()

/// Every registered instance of every enumerable registry (GLOB.registry_enumerations()).
/proc/def_freeze_instances() as /list /*returns: list(/datum)*/
	. = list()
	for(var/list/instances as anything in GLOB.registry_enumerations())
		for(var/key in instances)
			var/datum/D = isdatum(key) ? key : instances[key]
			if(isdatum(D))
				. |= D
