// Shared capability definition fields and declaration hooks.

/datum/capability
	/// Identity for without(): defaults to the type. Two entries with one key cannot coexist.
	var/key //: path|text|null

/datum/capability/proc/owned() as /list /*returns: list(/datum/entry)*/
	return list()

/proc/cap_intern(datum/capability/C) as /datum/capability
	var/signature = datum_signature(C)
	var/datum/capability/known = GLOB.caps_interned[signature] || declare_tables_interned(signature, "caps")
	if(known)
		return known
	GLOB.caps_interned[signature] = C
	return C

/// signature -> the one shared capability with those settings.
GLOBAL_LIST_EMPTY(caps_interned) //: list(text = /datum/capability)


/datum/capability/New()
	..()
	if(isnull(key))
		key = type

/proc/capability_list_without(list/L, key /*: path|text */) as /list /*returns: list(/datum/capability)*/
	. = list()
	for(var/entry in L)
		var/datum/capability/C = entry
		if(istype(C) && (C.key == key || (ispath(key) && istype(C, key))))
			continue
		. += entry

/proc/capability_instance_data(atom/A, datum/capability/C) as /datum
	var/datum/D = capability_data(A)?[C.key]
	if(D || !C.data_type)
		return D
	D = new C.data_type
	LAZYSET(capability_runtime(A).data, C.key, D)
	return D

/datum/capability
	/// The datum type cap_data() creates per instance, or null for bit-only state.
	var/data_type //: path|null
