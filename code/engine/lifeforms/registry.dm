// registry(REGISTRY_X, key = nameof(var), by = REG_Z | REG_AREA), registry_get(), registry_all() and radio_listen(freq =, filter =)
// (doc/rewrite/final_api.html section 6 "Lifecycle forms", form 3).
//
//	CAPABILITIES(/obj/machinery/door/airlock)
//		registry(REGISTRY_AIRLOCKS, key = nameof(id_tag), by = REG_Z)
//		radio_listen(freq = nameof(frequency), filter = RADIO_AIRLOCK)
//
//	var/obj/machinery/door/airlock/A = registry_get(REGISTRY_AIRLOCKS, "engine_inner", z = T.z)
//	for(var/obj/machinery/door/airlock/door as anything in registry_all(REGISTRY_AIRLOCKS, "engine_inner"))
//
// A generalised membership(): the instance is in the registry from its init to its destruction, filed under the value of its `key` var (null:
// unkeyed), and, with `by =`, under its z-level and/or its area. A write of the key var re-files it (the var must publish its writes: TRACKED
// or a setter calling tracked_changed()); a move re-files it under its new z or area; its destruction removes it. Nothing is written by hand.
// The registry's plain member list (REGISTRY_MEMBERS(id)) holds it too, so a reader of the old form keeps working.
//
// radio_listen(freq = nameof(var), filter =) is the radio listener of the area air device (code/domains/atmos/area_air_device.dm) as a form:
// the instance listens on the frequency its var holds from init, retunes when the var is written, and stops listening when it is destroyed.
// `freq` may be a number for a fixed frequency; `filter` is a RADIO_* filter or PROC_REF(x) of the holder answering one. `via = PROC_REF(x)` hands
// the frequency to the holder's own tuner, x(frequency) (a radio machine's set_frequency(), which keeps its radio_connection and filter), at init
// when the var holds one and when the var is written; the machine's own teardown leaves the frequency.

/proc/registry(id as text, key = null as text, by = REG_GLOBAL as num, when = null, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	if(!istext(id))
		declare_report("registry(): the first argument is a REGISTRY_* id, got [id]")
		return null
	return entry_make(ENTRY_REGISTRY, "registry:[id]", list("id" = id, "key" = key, "by" = by, "when" = cond_with_proc(when, when_proc)))

/proc/radio_listen(freq as text, filter = null, via = null as text) as /datum/entry
	return entry_make(ENTRY_RADIO_LISTEN, "radio_listen", list("freq" = freq, "filter" = filter, "via" = via))

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/lifeform_index)
/// The keyed index of one registry id.
/datum/lifeform_index
	var/id //: num|text|null
	/// key -> the slots of the members, in join order ("" holds the unkeyed): slots, not the members, so the index keeps no reference.
	var/list/by_key //: list(text = list(/datum)|num)
	/// z -> key -> the members' slots.
	var/list/by_z //: list(text = list(/datum))
	/// area -> key -> the members' slots.
	var/list/by_area //: list(/area = list(/datum))
	/// member's slot -> list(key, z, area) it is filed under.
	var/alist/filed //: alist(num = list(/area|null|text))

/// The key/z/area index of registry `id`, created on first use. It is the membership store's sub-index of the registry's key
/// ("registry:<id>", relations proposal D12), so the store holds the members and their places in one place.
/proc/lifeform_index(id as text) as /datum/lifeform_index
	var/datum/lifeform_index/I = lifeform_index_peek(id)
	if(!I)
		I = new
		I.id = id
		I.by_key = list()
		I.by_z = list()
		I.by_area = list()
		I.filed = alist()
		member_subindex_set("registry:[id]", I)
	return I

/// The index of registry `id`, or null when nothing was filed in it yet.
/proc/lifeform_index_peek(id as text) as /datum/lifeform_index
	return member_subindex("registry:[id]")

/// The first member of registry `id` filed under `key` (null: the unkeyed), on z-level `z` or in area `area` when given.
/proc/registry_get(id as text, key = null as text, z = null as num, area/area = null) as /datum
	var/list/found = registry_all(id, key, z, area)
	return length(found) ? found[1] : null

/// The members of registry `id` filed under `key`, on `z` or in `area` when given. With no key and no place, every member. Read-only.
/proc/registry_all(id as text, key = null as text, z = null as num, area/area = null) as /list /*returns: list(/datum|null)*/
	var/datum/lifeform_index/I = lifeform_index_peek(id)
	if(!I)
		return list()
	var/k = isnull(key) ? "" : "[key]"
	if(!isnull(z) || area)
		var/list/place /*: list(/datum) */ = area ? I.by_area[area] : I.by_z["[z]"]
		if(area && !isnull(z))
			var/list/intersection /*: list(/datum) */ = list()
			for(var/group in place)
				if(!isnull(key) && k != group)
					continue
				for(var/member in place[group])
					if(I.filed[member]?[2] == "[z]")
						var/datum/live = slot_datum(member)
						if(live)
							intersection += live
			return intersection
		if(!place)
			return list()
		if(!isnull(key))
			return slot_datums(place[k])
		var/list/everyone /*: list(/datum) */ = list()
		for(var/each_key in place)
			everyone += slot_datums(place[each_key])
		return everyone
	if(isnull(key))
		var/list/all /*: list(/datum|null) */ = list()
		for(var/member_slot in I.filed)
			var/datum/live = slot_datum(member_slot)
			if(live)
				all += live
		return all
	return slot_datums(I.by_key[k])

/// Snapshot of the indexed members on the requested decks, in first-requested deck order.
/proc/registry_levels(id as text, list/levels, key = null as text) as /list /*returns: list(/datum)*/
	var/list/result /*: list(/datum) */ = list()
	var/alist/seen = alist()
	for(var/level in levels)
		if(!isnum(level) || level <= 0 || seen[level])
			continue
		seen[level] = TRUE
		result += registry_all(id, key, level)
	return result

/proc/registry_init(datum/holder, datum/lifeform_plan/P) as null
	for(var/datum/centry/C as anything in P.registries)
		var/datum/entry/E = C.item
		if((C.whens && !op_whens_hold(holder, C.whens)) || (!isnull(E.args["when"]) && !condition_holds(holder, E.args["when"])))
			continue
		registry_file(holder, E)
		if(E.args["by"] && ismovable(holder))
			var/atom/movable/AM = holder
			AM.lifeform_moves |= LIFEFORM_MOVES_REGISTRY

/// Files `holder` in the entry's registry under its current key and place.
/proc/registry_file(datum/holder, datum/entry/E) as null
	var/id = E.args["id"]
	var/datum/lifeform_index/I = lifeform_index(id)
	if(I.filed[SLOT(holder)])
		registry_unfile(holder, id)
	var/key_var = E.args["key"]
	var/key = istext(key_var) && (key_var in holder.vars) ? holder.get_var_by_name(key_var) : null
	var/k = isnull(key) ? "" : "[key]"
	var/z = null
	var/area/area = null
	var/by = E.args["by"]
	if(by && isatom(holder))
		var/turf/T = get_turf(holder)
		if(by & REG_Z)
			z = T ? "[T.z]" : null
		if(by & REG_AREA)
			area = T ? T.loc : null
	I.filed[SLOT(holder)] = list(k, z, area)
	LAZYADD(I.by_key[k], SLOT(holder))
	if(z)
		LAZYINITLIST(I.by_z[z])
		LAZYADD(I.by_z[z][k], SLOT(holder))
	if(area)
		LAZYINITLIST(I.by_area[area])
		LAZYADD(I.by_area[area][k], SLOT(holder))
	holder.registry_mirror_join(id)

/proc/registry_unfile(datum/holder, id as text) as null
	var/datum/lifeform_index/I = lifeform_index_peek(id)
	var/list/at /*: list(/area|null|text) */ = I?.filed[SLOT_KNOWN(holder)]
	if(!at)
		return
	var/member_slot = SLOT_KNOWN(holder)
	if(I.filed)
		I.filed -= member_slot
	var/k = at[1]
	LAZYREMOVE(I.by_key[k], SLOT_KNOWN(holder))
	if(at[2])
		LAZYREMOVE(I.by_z[at[2]]?[k], member_slot)
		if(!length(I.by_z[at[2]]?[k]))
			I.by_z[at[2]] -= k
			if(!length(I.by_z[at[2]]))
				I.by_z.Remove(at[2])
	if(at[3])
		LAZYREMOVE(I.by_area[at[3]]?[k], member_slot)
		if(!length(I.by_area[at[3]]?[k]))
			I.by_area[at[3]] -= k
			if(!length(I.by_area[at[3]]))
				I.by_area.Remove(at[3])
	holder.registry_mirror_leave(id)

/// The key var of a registry() entry was written: the holder is re-filed under the new key.
/proc/registry_rekey(datum/holder, datum/centry/C) as null
	var/datum/entry/E = C.item
	var/datum/lifeform_index/I = lifeform_index_peek(E.args["id"])
	if(!I?.filed[SLOT_KNOWN(holder)])
		return
	registry_file(holder, E)

/// A movable filed by z or area moved: each such registry re-files it when its z or area changed.
/proc/registry_moved(atom/movable/holder) as null
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	var/turf/T = get_turf(holder)
	for(var/datum/centry/C as anything in P.registries)
		var/datum/entry/E = C.item
		var/by = E.args["by"]
		if(!by)
			continue
		var/datum/lifeform_index/I = lifeform_index_peek(E.args["id"])
		var/list/at /*: list(/area|null|text) */ = I?.filed[SLOT_KNOWN(holder)]
		if(!at)
			continue
		var/z = (by & REG_Z) && T ? "[T.z]" : null
		var/area/area = (by & REG_AREA) && T ? T.loc : null
		if(z != at[2] || area != at[3])
			registry_file(holder, E)

// ---- radio_listen ----

GLOBAL_ALIST_EMPTY(radio_listen_tuned) /* holder's slot -> the frequency it listens on now */ //: alist(num = num)
GLOBAL_ALIST_EMPTY(radio_listen_via) /* holder's slot -> TRUE when its own tuner (via =) holds the registration: its own teardown leaves the frequency */ //: alist(num = num)

/proc/radio_listen_init(datum/holder, datum/lifeform_plan/P) as null
	for(var/datum/centry/C as anything in P.radios)
		radio_listen_tune(holder, C)

/proc/radio_listen_teardown(datum/holder, datum/lifeform_plan/P) as null
	var/slot = SLOT_KNOWN(holder)
	var/old = GLOB.radio_listen_tuned[slot]
	GLOB.radio_listen_tuned?.Remove(slot)
	if(GLOB.radio_listen_via[slot])
		GLOB.radio_listen_via?.Remove(slot)
		return
	if(old)
		unregister_radio(holder, old)

/// Tunes `holder` to the frequency its declared var holds now (a retune leaves the old frequency first).
/proc/radio_listen_tune(datum/holder, datum/centry/C) as null
	var/datum/entry/E = C.item
	var/freq = E.args["freq"]
	if(istext(freq))
		freq = (freq in holder.vars) ? holder.get_var_by_name(freq) : null
	var/via = E.args["via"]
	if(via) // the holder's own tuner keeps its connection and leaves the old frequency (a radio machine's set_frequency())
		if(freq && GLOB.radio_listen_tuned[SLOT(holder)] != freq)
			GLOB.radio_listen_via[SLOT(holder)] = TRUE
			GLOB.radio_listen_tuned[SLOT(holder)] = freq
			call_named(holder, via, freq)
		return
	var/filter = E.args["filter"]
	if(istext(filter) && hascall(holder, filter))
		filter = call_named(holder, filter)
	var/old = GLOB.radio_listen_tuned[SLOT(holder)]
	if(old == freq && !isnull(old))
		return
	register_radio(holder, old, freq, filter)
	if(freq)
		GLOB.radio_listen_tuned[SLOT(holder)] = freq
	else
		var/member_slot = SLOT(holder)
		if(GLOB.radio_listen_tuned)
			GLOB.radio_listen_tuned -= member_slot

// ---- moves ----

/// What a movable's Moved() owes the lifecycle forms (LIFEFORM_MOVES_*, set at init): a movable that declares none pays one var read per move.
/atom/movable/var/tmp/lifeform_moves = 0 as num // ALLOW(base_vars): one bit field Moved() reads so a movable without a form that follows moves pays one var read

/// Called from /atom/movable/Moved() when lifeform_moves is set.
/proc/lifeform_moved(atom/movable/holder, atom/old_loc) as null
	if(holder.lifeform_moves & LIFEFORM_MOVES_REGISTRY)
		registry_moved(holder)
	if(holder.lifeform_moves & LIFEFORM_MOVES_ADJACENCY)
		adjacency_moved(holder, old_loc)

/// A downstream registry carrier may mirror membership in its own index.
/datum/proc/registry_mirror_join(id) as null
	return null

/datum/proc/registry_mirror_leave(id) as null
	return null
