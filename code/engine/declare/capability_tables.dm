// Generic capability declaration caches and table interning.

/// Runtime capability records are keyed by stable scalar IDs, never by their owners.
/// A holder's final lifecycle cleanup removes the entry after capability teardown.
GLOBAL_LIST(capability_runtime_records) //: list(text = /datum/capability_runtime)

/datum/capability_runtime
	var/bits = 0 as num
	var/list/data //: list(path|text = /datum)
	var/list/extras //: list(/datum/capability)

/proc/capability_runtime(atom/holder) as /datum/capability_runtime
	RETURN_TYPE(/datum/capability_runtime)
	var/key = SHARED_CACHE_UID(holder)
	var/datum/capability_runtime/runtime = GLOB.capability_runtime_records?[key]
	if(!runtime)
		runtime = new
		LAZYSET(GLOB.capability_runtime_records, key, runtime)
	return runtime

/proc/capability_runtime_peek(atom/holder) as /datum/capability_runtime
	return holder?.shared_cache_uid ? GLOB.capability_runtime_records?[holder.shared_cache_uid] : null

READS_AS(/proc/capability_bits, OP_KEY_CAP_STATE)
/proc/capability_bits(atom/holder) as num
	READS_FROM(holder) // the accessor retains the holder's capability-state dependency key
	var/datum/capability_runtime/runtime = capability_runtime_peek(holder)
	return runtime ? runtime.bits : 0

READS_AS(/proc/capability_data, OP_KEY_CAP_DATA)
/proc/capability_data(atom/holder) as /list /*returns: list(path|text = /datum)*/
	READS_FROM() // preserve the original holder field dependency through the UID store
	var/datum/capability_runtime/runtime = capability_runtime_peek(holder)
	return runtime?.data

READS_AS(/proc/capability_extras, OP_KEY_CAP_EXTRAS)
/proc/capability_extras(atom/holder) as /list /*returns: list(/datum/capability)*/
	READS_FROM() // preserve the original holder field dependency through the UID store
	var/datum/capability_runtime/runtime = capability_runtime_peek(holder)
	return runtime?.extras

/// The record keyed `uid` (a holder's shared_cache_uid) ends: engine_forget_keys(), code/engine/refs/forget.dm, after the holder's normal or
/// aborted destruction has finished, or after a bulk retirement took the holder without one (`holder` is then null).
/proc/capability_runtime_forget_uid(uid, datum/holder = null) as null
	if(!uid)
		return
	var/datum/capability_runtime/runtime = GLOB.capability_runtime_records?[uid]
	LAZYREMOVE(GLOB.capability_runtime_records, uid)
	if(!runtime)
		return
	// Normal caps_destroy already ended and cleared these values. If destruction aborted
	// before that phase, finish each remaining datum independently, including its owned children.
	var/list/data = runtime.data
	runtime.data = null
	runtime.extras = null // interned capability definitions are shared, never owned by this record
	for(var/key in data)
		var/datum/value = data[key]
		if(!isdatum(value))
			continue
		try
			ended_with(value, holder)
		catch(var/exception/data_error)
			report_caught_exception(data_error, "ending capability data of [holder ? holder.type : "a retired holder"]")
	ended_with(runtime, holder)

/atom/proc/capability_declarations() as /list /*returns: list(/datum/capability)*/
	return list()

/proc/caps_build(atom/A) as /list /*returns: list(/datum/capability)*/
	return A.capability_declarations()

/// The cached capability list of A's type. Shared: never write into it.
/proc/caps_of(atom/A) as /list /*returns: list(/datum/capability)*/
	return type_list(A, GLOBAL_PROC_REF(caps_build), GLOBAL_PROC_REF(caps_intern_list))

/// Interns every capability of a freshly built list: identical constructor calls anywhere in the tree
/// (a type and each subtype that calls ..(), or two types with the same settings) share ONE datum, so
/// its built entries and their compiled predicates are shared too (the flyweight, review 2 H2).
/proc/caps_intern_list(list/built) as /list /*returns: list(/datum/capability)*/
	. = list()
	var/list/at_key /*: list(text = num) */ = list()
	for(var/entry in built)
		if(!istype(entry, /datum/capability))
			. += entry
			continue
		var/datum/capability/C = cap_intern(entry)
		// One capability per key: a later entry with the same key replaces the earlier one in its
		// position (a bundle's plain panel is replaced by maintenance_hatch()'s gated one).
		var/slot = at_key["[C.key]"]
		if(slot)
			.[slot] = C
			continue
		. += C
		at_key["[C.key]"] = length(.)

/proc/capability_lookup(atom/A, key /*: num|path|text */) as /datum/capability
	for(var/datum/capability/C as anything in caps_all(A))
		if(C.key == key || (ispath(key) && istype(C, key)))
			return C
	return null

/// The type's capabilities plus this instance's extras. Shared when there are no extras.
/proc/caps_all(atom/A) as /list /*returns: list(/datum/capability)*/
	var/list/type_caps = caps_of(A)
	return capability_extras(A) ? type_caps + capability_extras(A) : type_caps
