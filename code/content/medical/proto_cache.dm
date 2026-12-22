// Shared proto cache.
//
// The book builder, audit tests, and surgery registry all need to read
// instance vars off every subtype of /datum/affliction,
// and /datum/affliction_symptom — `name`, `cured_by`,
// `audiences`, etc. DM's `initial()` only reads scalars off compile-time
// defaults and can't see list literals from outside the type, so the
// idiom historically has been `var/proto = new T(); ...; qdel(proto)`.
//
// That allocates and frees once per subtype per call site, every time
// the call site fires. For the book — rendered each time a player opens
// the encyclopedia — that's ~80 allocations on every read.
//
// This file caches one instance per subtype for the lifetime of the
// world. Callers get the cached proto via proto_of(T) and must not
// mutate it. The cache is keyed by typepath so subtypes added at
// runtime (admin spawn?) work as expected.

DECLARE_SHARED_CACHE(proto_of, GLOBAL_PROC_REF(build_proto), SC_NEVER) //: list(path = /datum)

/proc/build_proto(typepath /*: path /datum */) as /datum /*returns: instance(typepath)*/
	return new typepath()

/// Return a long-lived prototype instance of the given /datum typepath.
/// Useful for reading instance-default vars (`name`, list literals,
/// etc) without paying for an alloc+free on every call. NEVER mutate
/// the returned proto — it is shared across every caller.
/proc/proto_of(typepath /*: /datum/medical_scenario|path */) as /datum /*returns: instance(typepath)*/
	if(!typepath)
		return null
	return CACHED(proto_of, typepath)
