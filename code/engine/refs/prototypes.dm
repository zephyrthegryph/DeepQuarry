// Proto (doc/rewrite/ownership.md §3): copy-on-write. A PROTO var holds a registered prototype
// (shared, never deleted) or a private copy stamped with the holder as its owner. Mutating
// code asks for proto_private() first; teardown deletes private copies only.

/// A private copy of this prototype, unowned (proto_private() stamps it). Types with cheaper or
/// domain-specific copies override it; the default clones the owned subtree (entity_clone()).
/datum/proc/proto_copy() as /datum
	return entity_clone(src)

/// TRUE when holder.var_name holds a private copy the holder owns.
/proc/proto_is_private(datum/holder, var_name as text) as num
	var/datum/value = holder.get_var_by_name(var_name)
	return isdatum(value) && value.own_holder_ref == SLOT(holder) && value.own_slot == var_name

/// holder.var_name as a private copy the holder may mutate: made (and owned) on first call.
/proc/proto_private(datum/holder, var_name as text) as /datum
	var/datum/value = holder.get_var_by_name(var_name)
	if(!isdatum(value) || proto_is_private(holder, var_name))
		return value
	if(!own_guard(holder, null, "proto_private([var_name])")) // the one teardown guard (guard.dm)
		return value
	var/datum/copy = value.proto_copy()
	if(!isdatum(copy))
		OWN_REPORT("[value.type]/proto_copy() returned [copy]")
		return value
	own_stamp(copy, holder, var_name)
	if(!holder.set_var_by_name(var_name, copy))
		declare_report("prototypes.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")
	own_field_changed(holder, var_name)
	return copy

/// Points holder.var_name at a prototype (a registered instance) or adopts an unowned private
/// value. The private copy it replaces is deleted.
/proc/proto_set(datum/holder, var_name as text, datum/value) as /datum
	var/datum/old = holder.get_var_by_name(var_name)
	if(old == value)
		return value
	if(!isnull(value) && !own_guard(holder, value, "proto_set([var_name])")) // the one teardown guard (guard.dm)
		return null
	var/old_private = proto_is_private(holder, var_name)
	if(isdatum(value) && !is_registered(value))
		if(!own_stamp(value, holder, var_name))
			return null
	if(!holder.set_var_by_name(var_name, value))
		declare_report("prototypes.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")
	own_field_changed(holder, var_name)
	activations_relation_changed(holder, var_name) // a species change re-makes what the species grants (rel_grants)
	if(old_private)
		own_unstamp(old)
		if(!QDELETED(old))
			spent(old)
	return value

/// proto_set() that hands the replaced private copy back, detached and unowned, instead of
/// deleting it: for a caller that still reads the old copy (a species change reading the old
/// species' components). The caller deletes it when done. Null when the old value was shared.
/proc/proto_replace(datum/holder, var_name as text, datum/value) as /datum
	var/datum/old = holder.get_var_by_name(var_name)
	if(old == value)
		return null
	var/old_private = proto_is_private(holder, var_name)
	if(isdatum(value) && !is_registered(value))
		if(!own_stamp(value, holder, var_name))
			return null
	if(!holder.set_var_by_name(var_name, value))
		declare_report("prototypes.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")
	own_field_changed(holder, var_name)
	activations_relation_changed(holder, var_name) // a species change re-makes what the species grants (rel_grants)
	if(!old_private)
		return null
	own_unstamp(old)
	return old

/// Teardown: a private copy is deleted, a prototype is just let go.
/proc/proto_teardown(datum/holder, var_name as text) as null
	var/datum/value = holder.get_var_by_name(var_name)
	if(isnull(value))
		return
	var/private = proto_is_private(holder, var_name)
	holder.set_var_by_name(var_name, null)
	own_field_changed(holder, var_name)
	if(private)
		own_unstamp(value)
		if(!QDELETED(value))
			ended_with(value, holder)
