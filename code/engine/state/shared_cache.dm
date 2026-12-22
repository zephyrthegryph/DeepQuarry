// Shared keyed caches: the miss path, invalidation, interning, LRU bounds, stats and the
// test-build mutation guard (doc/rewrite/caching.md; macros in code/defines/engine/shared_cache.dm).
//
// Global-init order is unspecified, so nothing here has an initializer that could run after
// a cache registered itself: the registry and the policy maps are created lazily.

/// Every declared cache, in declaration (global init) order.
SHARED_CACHE_GLOBAL(list/shared_cache_registry) //: list(/datum/shared_cache)
/// Notice type (subtypes flattened) -> list of caches it clears. Null until a cache with an
/// SC_ON_NOTICE policy builds its first entry.
SHARED_CACHE_GLOBAL(list/shared_cache_notice_types) //: list(text = list(/datum/shared_cache))
/// Counter behind SHARED_CACHE_UID(): ids are never reused, so a key built from one can never
/// name a different (recycled) datum.
SHARED_CACHE_GLOBAL(shared_cache_uid_counter = 0) //: num

/// A stable identity for datums with no registry id (SHARED_CACHE_UID()). Set on first use.
/datum/var/tmp/shared_cache_uid as text|null

/proc/shared_cache_assign_uid(datum/D) as text
	D.shared_cache_uid = "#[++shared_cache_uid_counter]"
	return D.shared_cache_uid

/datum/shared_cache
	/// The declared name (the store is the global `_scs_<name>`).
	var/name as text|null
	/// Proc path called on a miss: a proc-ref slot field, set only from New()'s slot (the proc_slots lint), so no guard. Null for a cache
	/// its owner fills itself through recall() and keep() (type_lists): such a cache has no CACHED() lookup.
	var/builder //: /proc|null
	/// The SC_* policy list (null: SC_NEVER).
	var/list/policy //: list(text|num|/proc)
	/// 0: unbounded. Otherwise the young generation holds at most max_entries / 2 entries
	/// before it becomes the old one (approximate LRU: a hit in the old generation promotes).
	var/max_entries = 0 as num
	var/flags = 0 as num
	/// The store (the same list as the global `_scs_<name>`; resolved on first use).
	var/list/store //: list(text|num|path|/datum = json|path|/datum|/file|/icon|/proc)
	/// Previous generation (bounded caches only).
	var/list/old //: list(text|num|path|/datum = json|path|/datum|/file|/icon|/proc)
	/// key -> list(value) for built values that are falsy (the fast path cannot hold them).
	var/list/falsy //: list(text|num|path|/datum = list(json|path|/datum))
	/// Misses, builds and evictions, counted only while engine_counting is on (a release boot leaves them at 0: the counters are shared
	/// writes, and a hit on a falsy value passes recall() on every lookup). The boot report and the profiler panel read them.
	var/misses = 0 as num
	var/builds = 0 as num
	var/evictions = 0 as num
	var/invalidations = 0 as num
	/// Hits counted by the test-build guarded path (the release path counts in `_sch_<name>`).
	var/guard_lookups = 0 as num
	/// Policy hooks registered (done on the first build, when GLOB exists).
	var/active = FALSE as num
	/// SC_INTERN caches: signature -> the one shared list with that content. Dropped with the
	/// entries (invalidate(), and a bounded cache's generation turn), so it stays bounded too.
	var/list/interned //: list(text = list(json|path|/datum))

/datum/shared_cache/New(name as text, build_proc /*: /proc */, list/policy /*: list(text|num|/proc) */, max_entries as num, flags as num)
	PROC_SLOT(build_proc)
	src.name = name
	builder = build_proc
	src.policy = policy
	src.max_entries = max_entries
	src.flags = flags
	if(!shared_cache_registry)
		shared_cache_registry = list()
	shared_cache_registry += src

/datum/shared_cache/proc/resolve_store() as /list /*returns: list(text|num|path|/datum = json|path|/datum|/file|/icon|/proc)*/
	var/list/shared_store = global_var_by_name("_scs_[name]")
	store = shared_store
	if(!islist(store))
		// The store global is declared `= list()` beside this cache (DECLARE_SHARED_CACHE_EX), so it is a list once the globals are
		// set up; before that the cache works on a private list (the global's initializer would replace a list bound into it).
		declare_report("shared cache [name]: its store global _scs_[name] is not set up yet; using a private list")
		store = list()
	return store

/// Registers the invalidation policy (lazy: nothing needs invalidating before the first build).
/datum/shared_cache/proc/activate() as null
	active = TRUE
	if(!length(policy))
		return
	switch(policy[1])
		if("notice")
			if(!shared_cache_notice_types)
				shared_cache_notice_types = list()
			for(var/path in typesof(policy[2]))
				LAZYADD(shared_cache_notice_types[path], src)

/// Builds and stores the value for `key`. Extra arguments go to the builder instead of the key.
PROC_SUMMARY(/datum/shared_cache/proc/miss) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/datum/shared_cache/proc/miss(key /*: text|num|path|/datum */, ... /*: num|text|path|/datum|/file|/icon|/image|list(json|path|/datum|/image) */) /*returns: json|path|/datum|/file|/icon|/proc*/
	if(!builder)
		CRASH("shared cache [name]: declared without a builder (filled by its owner through recall() and keep()), so it has no CACHED() lookup")
	var/list/known = recall(key)
	if(known)
		return known[1]
	BOOT_PHASE_BEGIN(bp_build)
	var/value = (length(args) > 1) ? PLANNED_CALL_GLOBAL(builder)(arglist(args.Copy(2))) : PLANNED_CALL_GLOBAL(builder)(key)
	BOOT_PHASE_END(bp_build, "shared_cache build: [name]", null)
	return keep(key, value)

/// A miss's first half: counts the miss (while engine_counting is on) and answers what the cache holds without building (a falsy value, the old generation's):
/// list(value), or null when the value must be built and handed to keep(). A caller that builds the value itself (type_list(), whose
/// builder is a proc-ref slot that a miss's arglist() would hide) calls recall() and keep() in place of miss().
/datum/shared_cache/proc/recall(key /*: text|num|path|/datum */) as /list /*returns: list(json|path|/datum)*/
	if(!store)
		resolve_store()
	if(engine_counting)
		misses++
	var/list/boxed = falsy?[key]
	if(boxed)
		return boxed
	if(old)
		var/aged = old[key]
		if(aged)
			if(old)
				old -= key
			put(key, aged)
			return list(aged)
	if(!active)
		activate()
	return null

/// A miss's second half: stores the value built for `key` (a falsy one boxed, an SC_INTERN list interned) and returns what is stored.
/datum/shared_cache/proc/keep(key /*: text|num|path|/datum */, value /*: json|path|/datum|/file|/icon|/proc */) /*returns: param(value)|nested(num|text|path|/datum|/client|/file|/icon|/proc|null)*/
	if(engine_counting)
		builds++
	if(!value)
		LAZYSET(falsy, key, list(value))
		return value
	if((flags & SC_INTERN) && islist(value))
		value = intern(value)
	put(key, value)
	return value

/datum/shared_cache/proc/put(key /*: text|num|path|/datum */, value /*: json|path|/datum|/file|/icon|/proc */) as null
	if(max_entries && length(store) >= max(1, round(max_entries / 2)))
		if(engine_counting)
			evictions += length(old)
		old = store.Copy()
		store.Cut()
		// Interned lists still in use stay alive in their holders; the pool only forgets them.
		if(length(interned) > max_entries)
			interned = null
	store[key] = value
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	if(islist(value))
		LAZYSET(snapshots, key, shared_cache_snapshot(value))
#endif

/// Integer-keyed miss (SC_INT_KEYS): the store is a flat list grown to fit.
/datum/shared_cache/proc/miss_int(index as num) /*returns: json|path|/datum|/file|/icon|/proc*/
	if(!store)
		resolve_store()
	if(!isnum(index) || index < 1 || index != round(index))
		CRASH("shared cache [name]: CACHED_INT key must be a positive integer, got [index]")
	if(!builder)
		CRASH("shared cache [name]: declared without a builder (filled by its owner through recall() and keep()), so it has no CACHED_INT() lookup")
	if(engine_counting)
		misses++
	if(index <= length(store) && !isnull(store[index]))
		return store[index]
	if(!active)
		activate()
	var/value = PLANNED_CALL_GLOBAL(builder)(index)
	if(engine_counting)
		builds++
	if(index > length(store))
		store.len = index
	if((flags & SC_INTERN) && islist(value))
		value = intern(value)
	store[index] = value
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	if(islist(value))
		LAZYSET(snapshots, "[index]", shared_cache_snapshot(value))
#endif
	return value

/// Drops every entry (a version bump). The store list is kept, so the fast path needs no rebind.
/datum/shared_cache/proc/invalidate() as null
	if(!store)
		resolve_store()
	invalidations++
	store.Cut()
	old = null
	falsy = null
	interned = null
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	snapshots = null
#endif

/datum/shared_cache/proc/entry_count() as num
	return length(store) + length(old) + length(falsy)

/// Hits, or null when this build doesn't count them (release without -DSHARED_CACHE_STATS).
/datum/shared_cache/proc/hits() as num
#if defined(SHARED_CACHE_STATS) || defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	var/lookups = global_var_by_name("_sch_[name]") + guard_lookups
	return max(lookups - misses, 0)
#else
	return null
#endif

/// Rough bytes: 24 per entry plus the contents of up to 64 sampled values, scaled.
/datum/shared_cache/proc/approx_bytes() as num
	if(!store)
		resolve_store()
	var/n = entry_count()
	if(!n)
		return 0
	var/sampled = 0
	var/sample_bytes = 0
	for(var/key in store)
		if(sampled >= 64)
			break
		var/value = (flags & SC_INT_KEYS) ? key : store[key]
		sampled++
		sample_bytes += shared_cache_value_bytes(value)
	var/per = sampled ? sample_bytes / sampled : 0
	return round(n * (24 + per))

/proc/shared_cache_value_bytes(value /*: json|path|/datum|/file|/icon|/proc */) as num
	if(islist(value))
		var/list/L = value
		return 16 + length(L) * 24
	if(istext(value))
		return length(value) + 16
	if(isicon(value))
		return 512
	if(isdatum(value) || istype(value, /image) || istype(value, /mutable_appearance))
		return 64
	return 8

/// The interned instance of list L in this cache: an earlier built list with the same content,
/// or L itself. Nested lists are interned first and then compared by identity.
/datum/shared_cache/proc/intern(list/L /*: list(nested(num|text|path|/datum|/file|/image|/icon|null)) */) as /list /*returns: nested(num|text|path|/datum|/file|/image|/icon|null)*/
	var/list/parts /*: list(text) */ = list()
	for(var/i in 1 to length(L))
		var/k = L[i]
		var/v = null
		if(!isnum(k) && !islist(k))
			v = L[k]
		if(islist(k))
			var/list/interned_key = intern(k)
			if(interned_key != k)
				L[i] = interned_key
			k = interned_key
		if(islist(v))
			v = intern(v)
			L[k] = v
		parts += "[shared_cache_intern_part(k)]=[shared_cache_intern_part(v)]"
	var/sig = jointext(parts, ";")
	var/list/existing = interned?[sig]
	if(existing)
		return existing
	LAZYSET(interned, sig, L)
	return L

/// One element's part of an intern signature. Values are compared by content where that is
/// safe (primitives, paths, files, plain images) and by identity otherwise; the pool holds what
/// it interned, so an identity can't be recycled while it is in the pool.
/proc/shared_cache_intern_part(x /*: nested(num|text|path|/datum|/file|/image|/icon|null) */) as text
	if(isnull(x))
		return "n"
	if(isnum(x))
		return "#[x]"
	if(istext(x))
		return "t[x]"
	if(ispath(x))
		return "p[x]"
	if(isfile(x))
		return "f[x]"
	if(istype(x, /image))
		var/image/I = x
		if(!length(I.overlays) && !length(I.underlays) && !islist(I.color) && !length(I.filters) && (isnull(I.icon) || isfile(I.icon)))
			var/matrix/M = I.transform // reads back as a matrix even when unset
			var/transform_part = M ? "[M.a],[M.b],[M.c],[M.d],[M.e],[M.f]" : ""
			return "i[I.icon]:[I.icon_state]:[I.dir]:[I.layer]:[I.plane]:[I.color]:[I.alpha]:[I.pixel_x]:[I.pixel_y]:[I.pixel_w]:[I.pixel_z]:[I.blend_mode]:[I.appearance_flags]:[I.invisibility]:[transform_part]"
	return "r[ref(x)]"

/// A registered singleton key (a fetched /datum/decl, a material in the registry): stable for
/// the life of the world.
/proc/shared_cache_stable_datum(datum/D) as num
	return D && D.shared_cache_stable_identity()

/datum/proc/shared_cache_stable_identity() as num
	return FALSE

// ---- hooks (called from wants/emit/dispatch_change) ----

/// The world notice `notice_type` is about to be published: every cache whose SC_ON_NOTICE names it (or a parent) clears.
/proc/shared_cache_notice(notice_type /*: path */) as null
	if(!shared_cache_notice_types)
		return
	for(var/datum/shared_cache/C as anything in shared_cache_notice_types[notice_type])
		C.invalidate()

/// Rows for the scheduler profiler panel.
/proc/shared_cache_stats() as /list /*returns: list(list(text = json))*/
	. = list()
	for(var/datum/shared_cache/C as anything in shared_cache_registry)
		var/hits = C.hits()
		var/lookups = isnull(hits) ? 0 : hits + C.misses
		var/policy_text = "never"
		if(length(C.policy))
			policy_text = C.policy[1] == "explicit" ? "explicit" : "[C.policy[1]] [C.policy[2]]"
		. += list(list(
			"name" = C.name,
			"hits" = hits,
			"misses" = C.misses,
			"hit_rate" = lookups ? round(hits * 100 / lookups, 0.1) : 0,
			"entries" = C.entry_count(),
			"max_entries" = C.max_entries,
			"evictions" = C.evictions,
			"invalidations" = C.invalidations,
			"kb" = round(C.approx_bytes() / 1024, 0.1),
			"policy" = policy_text,
		))
