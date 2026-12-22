// Handles and weak arguments (the time engine: doc/rewrite/framework_gaps.md C1).
//
// A handle names a datum without keeping it alive: handle_of(D) -> a number, handle_get(h) -> D or null (code/engine/refs/slots.dm: a slot table
// with a generation per slot, the same model as the Rust core's handles). A deleted datum's slot is freed and its generation bumped, so a stale
// handle never resolves to whatever reuses the slot. Every deferred record in the engine (timers and their keyed and real-time forms, I/O
// callbacks, timed actions) holds its datum arguments as handles, never as references: a record can outlive what it names without keeping it
// alive.
//
// A handle is one whole number, so it is a window payload value, a Topic href part or a key of an alist (never of a plain list: a number would index it).
// handle_get() also reads the text of one number (a href parameter).
//
// A turf has no slot to take: its handle is the text of its position, led by a scramble so the strings hash well, and, once its z-level has
// been released and reused, that level's generation. Resolving one reads a cached packed position (handle_turf_pos), parsing the key only the
// first time. A client's is "@ckey#connection".

/// A datum whose collection without qdel() is the signal it exists to give (a stack canary: BYOND frees it when the stack that held it ends). A
/// handle to one resolves null once it is gone and files no HANDLE TARGET COLLECTED report; every other type's handle does.
/datum/handle_sentinel

/// A turf's plain handle (its key, the z-level never released) -> its position packed as x + 512 * (y + 512 * z), read by handle_get().
/// A position too big to pack exactly (x or y over 511, z over 63) is parsed each time instead (counted in handle_turf_pos_uncached).
GLOBAL_ALIST_EMPTY(handle_turf_pos) //: alist(text = num)
/// Per z-level: the handles handle_turf_pos holds for that level, so a release drops exactly those (handle_turf_release_level()) and
/// visits nothing else. Detached (null) by the release; a released level's plain handles never resolve, so it is never refilled.
GLOBAL_LIST_EMPTY(handle_turf_pos_keys) //: list(list(text)|null)
/// Per z-level: that level's turf key texts, keyed by HANDLE_TURF_XY(x, y), each made once. A position at or past HANDLE_TURF_XY_SPAN is
/// not cached (counted in handle_turf_key_uncached). A key text names a position only, so a release keeps it.
GLOBAL_LIST_EMPTY(handle_turf_texts) //: list(alist(num = text)|null)

// Counters, always on (handle_metrics() reads them; the metrics service samples them, relation_drop_z() logs them).
/// Turf key texts cached by handle_turf_key_at().
GLOBAL_VAR_INIT(handle_turf_texts_cached, 0) //: num
/// handle_turf_key_at() calls for a position outside the cache's span, whose text is made each time.
GLOBAL_VAR_INIT(handle_turf_key_uncached, 0) //: num
/// The highest x, y and z a turf key text was cached for: the range the forward cache spans.
GLOBAL_VAR_INIT(handle_turf_max_x, 0) //: num
GLOBAL_VAR_INIT(handle_turf_max_y, 0) //: num
GLOBAL_VAR_INIT(handle_turf_max_z, 0) //: num
/// Plain turf handles handle_turf_pos holds now.
GLOBAL_VAR_INIT(handle_turf_pos_live, 0) //: num
/// Plain turf handle resolutions whose position handle_turf_pos cannot pack, so the key is parsed each time.
GLOBAL_VAR_INIT(handle_turf_pos_uncached, 0) //: num

/// The last connection number a client handle took (handle_of() of a client).
GLOBAL_VAR_INIT(client_handle_gen, 0) //: num

/// This connection's number in its handle, 0 until handle_of() is first called on it: a reconnect is a new /client with a new number.
/client/var/tmp/handle_gen = 0 as num

/// A turf's key text: "<scramble>t<x>:<y>:<z>", the scramble first so BYOND's string table spreads the keys of neighbouring turfs.
/proc/handle_turf_key(turf/T) as text
	return handle_turf_key_at(T.x, T.y, T.z)

/// The key text of the turf at x, y, z (handle_turf_key()), cached per z-level under HANDLE_TURF_XY(x, y): exact for every level count and
/// every x and y below HANDLE_TURF_XY_SPAN. Past the span the text is made each time (counted), never filed under a key another position shares.
/proc/handle_turf_key_at(x as num, y as num, z as num) as text
	if(x < 1 || y < 1 || z < 1 || x >= HANDLE_TURF_XY_SPAN || y >= HANDLE_TURF_XY_SPAN)
		GLOB.handle_turf_key_uncached++
		return "[(x * 31 + y * 7 + z) % 997]t[x]:[y]:[z]"
	var/list/levels /*: list(alist(num = text)|null) */ = GLOB.handle_turf_texts
	var/alist/texts = z <= length(levels) ? levels[z] : null
	var/xy = HANDLE_TURF_XY(x, y)
	if(texts)
		. = texts[xy]
		if(.)
			return
	else
		if(length(levels) < z)
			levels.len = z
		texts = alist()
		levels[z] = texts
	. = "[(x * 31 + y * 7 + z) % 997]t[x]:[y]:[z]"
	texts[xy] = .
	GLOB.handle_turf_texts_cached++
	if(x > GLOB.handle_turf_max_x)
		GLOB.handle_turf_max_x = x
	if(y > GLOB.handle_turf_max_y)
		GLOB.handle_turf_max_y = y
	if(z > GLOB.handle_turf_max_z)
		GLOB.handle_turf_max_z = z

/// The turf a handle_turf_key() names, or null.
/proc/handle_turf_locate(key as text) as /turf
	var/turf_at = findtext(key, "t")
	if(!turf_at)
		return null
	var/x_end = findtext(key, ":", turf_at + 1)
	var/y_end = findtext(key, ":", x_end + 1)
	return locate(text2num(copytext(key, turf_at + 1, x_end)), text2num(copytext(key, x_end + 1, y_end)), text2num(copytext(key, y_end + 1)))

/// The handle of a turf or a client, which have no slot to take: text. A turf's is its key (handle_turf_key()), with "#<generation>" once its
/// z-level has been released and reused: turfs are never deleted and a turf's position survives ChangeTurf() (which resets the turf's vars).
/// A client's is "@ckey#connection", resolved through GLOB.directory and null for any other connection of that ckey.
/proc/handle_keyed_of(datum/D) as text
	READS_FROM() // a handle is the datum's stable id: the slot table it reads is identity bookkeeping, not state a draw or condition depends on
	if(isturf(D))
		var/turf/T = D
		var/key = "[handle_turf_key(T)]" // said as text, so the result is plainly text to the untyped lint
		var/gen = relation_turf_generation(T) // the level's, and on a split level (backing slots) its slot's too
		return gen ? "[key]#[gen]" : key
	if(isclient(D))
		var/client/C = D
		// A client is its ckey and its connection: "@ckey#n". It reads null while that player is disconnected and never names the client of a
		// later connection (relations proposal D10); a need that survives a reconnect keeps the ckey or the persistent_client.
		if(!C.handle_gen)
			C.handle_gen = ++GLOB.client_handle_gen
		return "@[C.ckey]#[C.handle_gen]"
	return null

/// The handle `D` already has, even while `D` is being deleted (until phase 5 releases it), or null
/// if it never had one. Never allocates. For taking a dying datum out of a handle-keyed list.
/proc/entity_handle_of(datum/D) as num|text
	READS_FROM() // the same identity bookkeeping as handle_of()
	if(isturf(D) || isclient(D))
		return handle_keyed_of(D)
	if(!isdatum(D))
		return null
	var/id = D.handle_slot
	if(!id || id > length(handle_gens))
		return null
	return id + SLOT_SPAN * handle_gens[id]

/// TRUE if handle `h` names `D`, even while `D` is being deleted (until phase 5
/// releases its slot). A handle accessor (`owner()` = handle_get(owner_handle))
/// reads null once its target is QDELETED, so `owner() == src` is FALSE inside
/// src's own teardown: compare with entity_handle_is(owner_handle, src) there.
/proc/entity_handle_is(h as num, datum/D) as num
	if(!h || !D)
		return FALSE
	return h == entity_handle_of(D)

/// The datum slot `id` names, or null when it was deleted or freed. A slot whose datum BYOND collected without qdel() is freed and
/// reported (a handle is not a reference: when it was the only thing naming its target, BYOND freed the target at once -- that var owns what it
/// names).
/proc/slot_resolve(id as num) as /datum
	READS_FROM() // the slot lookup behind handle_get(): identity bookkeeping, not reactive state
	var/datum/D = slot_datum(id)
	if(!D)
		if(!slot_taken(id))
			return null
		// A committed bulk retirement nulls the table before DM can drop
		// reverse rows. Keep these slots reserved until engine_forget_slot().
		if(world.params["rustydream-region-retire"] == "1")
			var/retire = RUNTIME_API("region_retire")
			if(RUSTG_CALL(retire)("pending_slot", id))
				return null
		var/list/types /*: list(path) */ = handle_types
		var/target_type = id <= length(types) ? types[id] : null
		if(!ispath(target_type, /datum/handle_sentinel))
			entity_handle_collected_report(target_type)
		slot_free(id)
		return null
	if(QDELETED(D))
		return null
	return D

/// The handles that are not slot texts: a turf's (its key, then "#generation" once its z-level was released), a client's ("@ckey") and the older
/// "[0x...]" turf ref. Anything else (a stale slot text, junk) names nothing.
/proc/resolve_handle_keyed(h as text) as /datum
	READS_FROM() // the keyed form of handle_get(): identity bookkeeping, not reactive state
	switch(text2ascii(h))
		if(91) // "[": a turf's ref and its z-level's generation
			var/ref_hash = findtext(h, "#")
			var/turf/ref_turf = locate(ref_hash ? copytext(h, 1, ref_hash) : h)
			if(!isturf(ref_turf))
				return null
			if(ref_hash && text2num(copytext(h, ref_hash + 1)) != relation_turf_generation(ref_turf))
				return null
			return ref_turf
		if(64) // "@ckey#n": a client's ckey and connection
			var/at = findtext(h, "#")
			if(!at)
				return null
			var/client/C = GLOB.directory[copytext(h, 2, at)]
			return (C && C.handle_gen == text2num(copytext(h, at + 1))) ? C : null
	var/packed = GLOB.handle_turf_pos[h]
	if(packed)
		// A plain turf handle seen before: the position is a number. A released z-level (generation moved on) stops it resolving.
		var/z = packed >> 18
		if(relation_z_generation(z))
			return null
		return locate(packed & 511, (packed >> 9) & 511, z)
	var/hash = findtext(h, "#")
	var/key = hash ? copytext(h, 1, hash) : h
	var/turf/T = handle_turf_locate(key)
	if(!isturf(T))
		return null
	// A released and recycled z-level bumps its generation: an old turf handle stops
	// resolving instead of naming a turf of whatever site reuses the level.
	var/gen = hash ? text2num(copytext(h, hash + 1)) : 0
	if(gen != relation_turf_generation(T))
		return null
	if(!hash)
		handle_turf_pos_cache(h, T)
	return T

/// Files plain turf handle `h` (seen for the first time, its level never released) under T's packed position, and indexes it under T's level so
/// a release drops it. A position the 512 packing cannot hold exactly (x or y over 511, z over 63) is not cached: it is parsed each time (counted).
/proc/handle_turf_pos_cache(h as text, turf/T) as null
	var/z = T.z
	if(T.x > 511 || T.y > 511 || z > 63)
		GLOB.handle_turf_pos_uncached++
		return
	GLOB.handle_turf_pos[h] = T.x + 512 * (T.y + 512 * z)
	var/list/levels /*: list(list(text)|null) */ = GLOB.handle_turf_pos_keys
	if(length(levels) < z)
		levels.len = z
	var/list/keys /*: list(text) */ = levels[z]
	if(!keys)
		keys = list()
		levels[z] = keys
	keys += h
	GLOB.handle_turf_pos_live++

/// A z-level's release, the handle half (relation_drop_z()): drops the cached positions of the level's plain turf handles, which stop resolving
/// once its generation moved on, and detaches the level's index. Visits only the handles cached for the level. Returns how many it dropped.
/proc/handle_turf_release_level(z as num) as num
	var/list/levels /*: list(list(text)|null) */ = GLOB.handle_turf_pos_keys
	if(z < 1 || z > length(levels))
		return 0
	var/list/keys /*: list(text) */ = levels[z]
	levels[z] = null
	if(!keys)
		return 0
	var/alist/pos = GLOB.handle_turf_pos
	if(pos)
		for(var/key in keys)
			pos -= key
	. = length(keys)
	GLOB.handle_turf_pos_live -= .

/// The handle tables' counters, for the metrics service and the release log: the turf key caches (entries, range, lookups they could not
/// cache) and the datum slot table's churn (live, free, retired; made, reused, freed since boot), and the z-level releases (count, entries visited,
/// time). Cheap: counters and list lengths only, no scan.
/proc/handle_metrics() as /list /*returns: list(text = num)*/
	var/total = length(handle_gens)
	var/free = length(handle_free)
	var/retired = slot_retired_total
	return list(
		"turf_texts_cached" = GLOB.handle_turf_texts_cached,
		"turf_key_uncached" = GLOB.handle_turf_key_uncached,
		"turf_max_x" = GLOB.handle_turf_max_x,
		"turf_max_y" = GLOB.handle_turf_max_y,
		"turf_max_z" = GLOB.handle_turf_max_z,
		"turf_pos_live" = GLOB.handle_turf_pos_live,
		"turf_pos_uncached" = GLOB.handle_turf_pos_uncached,
		"slots_total" = total,
		"slots_live" = total - free - retired,
		"slots_free" = free,
		"slots_retired" = retired,
		"slots_made" = slot_made_total,
		"slots_reused" = slot_reused_total,
		"slots_freed" = slot_freed_total,
		"z_releases" = GLOB.z_releases,
		"z_release_refused" = GLOB.z_release_refused,
		"z_release_visited_total" = GLOB.z_release_visited_total,
		"z_release_ms_total" = GLOB.z_release_ms_total,
		"z_release_last_visited" = GLOB.z_release_last_visited,
		"z_release_last_ms" = GLOB.z_release_last_ms
	)

/// A handle's target was freed by BYOND without going through qdel() (a
/// qdel'd datum releases its slot in phase 5, so it never gets here): the var
/// holding the handle was its only owner. Reported once per type, with a stack
/// trace naming the reader; a runtime, so a test run fails.
/proc/entity_handle_collected_report(target_type /*: path */) as null
	lifecycle_report("HANDLE TARGET COLLECTED WITHOUT QDEL: a handle to [target_type || "an unknown type"] outlived its target, which was freed without qdel() -- the var holding it must be an owns_one()/owns_many() or ref_one()/ref_many() relation, not a handle (see the stack for the reader)")

/// TRUE if `h` is shaped like a handle: a whole number, or the text of a turf's or a client's. Says nothing about whether it still resolves.
/proc/is_entity_handle(h as num|text) as num
	var/static/regex/shape = regex(@"^(\d+t\d+:\d+:\d+(#\d+)?|\[0x[0-9a-fA-F]+\](#\d+)?|@\w+)$")
	if(isnum(h))
		return h > 0 && h == round(h)
	return istext(h) && shape.Find(h)

/// qdel()s whatever handle `h` names, if it still exists (QDEL_IN's deferred form).
/proc/qdel_handle(h as num|text) as null
	var/datum/D = handle_get(h)
	if(D)
		spent(D)

// ---------------------------------------------------------------- weak arguments
//
// Every deferred record in the scheduler (timers and their keyed/real-time forms, I/O
// callbacks, timed actions) holds its datum arguments as handles, never as
// references: a record can outlive what it names without keeping it alive (a
// strong ref in a pending timer was a hard delete). capture_args() converts
// at record time, resolve_captured() at fire time; a deleted argument drops
// the call with a log_qdel() line. Synchronous paths never capture.
//
// Captured deeply: every datum anywhere in the arguments -- an argument, a list member, an assoc
// value, at any depth -- becomes a handle marker, list(CAPTURED_MARK, handle), in a copy of the
// list that held it. A datum used as an assoc *key* can't be re-keyed without losing its value,
// so capture refuses it (reported): pass the pair as a value instead. A list holding no datum is
// kept as is (not copied).

#define CAPTURED_MARK "\[om-handle]"
#define CAPTURE_MAX_DEPTH 8

/// Captures `call_args`' datums as handles, deeply. Returns list(captured, positions): positions
/// are the argument indexes holding a handle or a list with handles in it. Null when an argument
/// is already deleted or can't be captured (a datum assoc key).
/proc/capture_args(list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */, nulls_for_gone = FALSE as num) as /list /*returns: tuple(list(json|path|/datum|/client|/proc|/icon|/file)|null, list(num)|null)*/
	var/list/captured = call_args ? call_args.Copy() : null
	var/list/positions /*: list(num) */ = null
	for(var/i in 1 to length(captured))
		var/list/result = capture_value(captured[i], 0, nulls_for_gone)
		if(!result)
			return null
		if(result[2])
			captured[i] = result[1]
			LAZYADD(positions, i)
	return list(captured, positions)

/// list(captured value, changed) for one value, or null when it can't be captured.
/proc/capture_value(value, depth as num, nulls_for_gone = FALSE as num) as /list /*returns: tuple(json|path|/datum|/client|/proc|/icon|/file, num)*/
	if(isdatum(value))
		var/h = handle_of(value)
		if(isnull(h))
			if(nulls_for_gone)
				return list(null, FALSE) // already deleted: passed as null, like one deleted later
			return null
		return list(list(CAPTURED_MARK, h), TRUE)
	if(!islist(value))
		return list(value, FALSE)
	if(depth >= CAPTURE_MAX_DEPTH)
		OWN_REPORT("capture_args: an argument nests lists deeper than [CAPTURE_MAX_DEPTH]")
		return null
	var/list/L = value
	var/list/copy = null
	for(var/j in 1 to length(L))
		var/key = L[j]
		if(isdatum(key) && !isnull(L[key]))
			var/datum/K = key
			OWN_REPORT("capture_args: a deferred call's argument uses [K.type] as an assoc key; pass it as a value")
			return null
		var/list/key_result = capture_value(key, depth + 1, nulls_for_gone)
		if(!key_result)
			return null
		var/assoc = (istext(key) || isdatum(key)) ? L[key] : null
		var/list/value_result = isnull(assoc) ? null : capture_value(assoc, depth + 1, nulls_for_gone)
		if(!isnull(assoc) && !value_result)
			return null
		if(key_result[2] || value_result?[2])
			if(!copy)
				copy = L.Copy()
			if(key_result[2])
				copy[j] = key_result[1]
			else if(value_result?[2])
				copy[key] = value_result[1]
	if(copy)
		return list(copy, TRUE)
	return list(L, FALSE)

/// Resolves captured handles in place. FALSE if any is gone (or, with `nulls_for_gone`, passes
/// null for it instead: cleanup that must still run). The record keeps its own copy.
/proc/resolve_captured(list/captured, list/positions, nulls_for_gone = FALSE as num) as num
	for(var/i in positions)
		var/list/result = resolve_captured_value(captured[i], nulls_for_gone)
		if(!result)
			return FALSE
		captured[i] = result[1]
	return TRUE

/// list(resolved value) for one captured value, or null when a handle no longer resolves.
/proc/resolve_captured_value(value, nulls_for_gone as num) as /list /*returns: list(json|path|/datum|/client|/file|/icon|/proc)*/
	if(!islist(value))
		return list(value)
	var/list/L = value
	if(length(L) == 2 && L[1] == CAPTURED_MARK)
		var/datum/D = handle_get(L[2])
		if(!D)
			if(!nulls_for_gone)
				return null
			GLOB.handle_resolve_nulled++
		return list(D)
	var/list/out = L.Copy()
	for(var/j in 1 to length(out))
		var/key = out[j]
		var/assoc = istext(key) ? out[key] : null
		if(islist(key))
			var/list/key_result = resolve_captured_value(key, nulls_for_gone)
			if(!key_result)
				return null
			out[j] = key_result[1]
		else if(islist(assoc))
			var/list/value_result = resolve_captured_value(assoc, nulls_for_gone)
			if(!value_result)
				return null
			out[key] = value_result[1]
	return list(out)
