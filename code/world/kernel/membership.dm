/// Membership as relations (doc/rewrite/kernel.md sec 2.4).
///
/// One store holds every MEMBER relation: (key, member) with a source count and an optional role. A key is
/// a /datum/system type (a capability's `joins`) or a capability type (a work item's `members =`). It
/// replaces three hand-kept rosters:
///   - `/datum/system/members` + `member_index` (now member_list() / kernel_join() / kernel_leave() wrappers),
///   - the role index of the former capability systems (now members_of(key, role) / member_role()),
///   - the `world_services()` hand list (gone: every service is a system in the registry).
///
/// Joining twice from different sources is one membership held by two sources: it ends when the last
/// source leaves (`join(system, E, source)` of the shared interface). Join and leave are O(1): the last
/// member takes the freed slot (swap-remove).

/datum/kernel_membership
	/// key -> list of members, in join order (the list a system's member_list() returns; read only).
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/members_by_key = list() //: list(/datum|path|text = list(/datum))
	/// key -> assoc member -> index in members_by_key[key].
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/index_by_key = list() //: list(/datum|path|text = list(/datum = num))
	/// key -> assoc member -> assoc source -> TRUE (sources holding this membership).
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/sources_by_key = list() //: list(/datum|path|text = list(/datum = list(/datum|path|text = num)))
	/// key -> assoc member -> role.
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/role_by_key = list() //: list(/datum|path|text = list(/datum = text))
	/// key -> assoc role text -> list of members holding it (role-indexed keys only).
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/roles_by_key = list() //: list(/datum|path|text = list(text = list(/datum)))
	/// key -> TRUE for an ordered key (a registry's): its member list keeps join order and may be reordered in place by its owner (a sorted
	/// registry), so index_by_key[key] is a presence set there, not a position, and a leave is a list removal (relations proposal D12).
	var/list/ordered_keys //: list(path|text = num)
	/// key -> the key's place index (a registry's /datum/lifeform_index: members by registry key, z and area), when it has one.
	var/list/subindex_by_key //: list(text = /datum)
	/// member -> list of keys it belongs to, for teardown and systems_of().
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/keys_of = list() //: list(/datum = list(/datum|path|text))
	/// Only queried keys have subscribers. Values are lists of weak query handles.
	var/list/queries_by_key //: list(path|text = list(/datum/capability_query))

/// The one membership store.
/proc/kernel_membership() as /datum/kernel_membership
	var/static/datum/kernel_membership/store
	if(!store)
		store = new // made on first use, so it exists from global init on (a static initializer ran after the globals that join registries)
	return store

/// The store's member list for `key`, created (empty) if no member joined yet. The store keeps this one list for
/// the key for good, so a caller may hold it (a work item checks it for an empty sweep without a call).
/proc/member_list_for(key /*: /datum|path|text */) as /list /*returns: list(/datum)*/
	key = member_key(key)
	if(!key)
		return null
	var/datum/kernel_membership/M = kernel_membership()
	if(!M.index_by_key[key])
		M.index_by_key[key] = list()
		M.members_by_key[key] = list()
		M.sources_by_key[key] = list()
		M.role_by_key[key] = list()
	return M.members_by_key[key]

/// Adds `member` to `key` held by `source` (null: an anonymous source). Returns TRUE when the member was not
/// in `key` before, so on_join() should run. A second source on an existing member only records the source.
/// `role` (optional) indexes the member for members_of(key, role); a later join may change it.
/proc/member_join(key /*: /datum|path|text */, datum/member, source /*: /datum|path|text */ = null, role = null as text) as num
	key = member_key(key)
	var/datum/kernel_membership/M = kernel_membership()
	if(!key || !member)
		return FALSE
	var/list/index = M.index_by_key[key]
	if(!index)
		index = M.index_by_key[key] = list()
		M.members_by_key[key] = list()
		M.sources_by_key[key] = list()
		M.role_by_key[key] = list()
	var/list/sources = M.sources_by_key[key]
	var/src_key = source || member
	var/list/held = sources[member]
	var/is_new = !index[member]
	if(!held)
		held = sources[member] = list()
	held[src_key] = TRUE
	if(!isnull(role))
		member_set_role(M, key, member, role)
	if(!is_new)
		return FALSE
	var/list/members = M.members_by_key[key]
	members += member
	index[member] = M.ordered_keys?[key] ? TRUE : length(members)
	var/list/keys = M.keys_of[member]
	if(!keys)
		keys = M.keys_of[member] = list()
	keys += key
	if(M.queries_by_key?[key])
		M.query_mark(key, member, TRUE)
	return TRUE

/// Puts `member` under `role` in `key`, moving it out of its old role list.
/proc/member_set_role(datum/kernel_membership/M, key /*: /datum|path|text */, datum/member, role as text) as null
	var/list/role_of /*: list(/datum = text) */ = M.role_by_key[key]
	role = "[role]"
	var/old = role_of[member]
	if(!isnull(old) && old == role)
		return
	var/list/role_lists = M.roles_by_key[key]
	if(!role_lists)
		role_lists = M.roles_by_key[key] = list()
	if(!isnull(old))
		var/list/old_list = role_lists[old]
		old_list -= member
	var/list/new_list = role_lists[role]
	if(!new_list)
		new_list = role_lists[role] = list()
	new_list += member
	role_of[member] = role

/// Removes `source`'s hold on `member` in `key` (null: the anonymous source; `all`: every source). Returns TRUE
/// when the member left `key` (its last source went), so on_leave() should run.
/proc/member_leave(key /*: /datum|path|text */, datum/member, source /*: /datum|path|text */ = null, all = FALSE as num) as num
	key = member_key(key)
	var/datum/kernel_membership/M = kernel_membership()
	var/list/index = M.index_by_key[key]
	var/at = index?[member]
	if(!at)
		return FALSE
	var/list/sources = M.sources_by_key[key]
	var/list/held = sources[member]
	if(!all)
		held -= (source || member)
		if(length(held))
			return FALSE
	var/list/members = M.members_by_key[key]
	if(M.ordered_keys?[key])
		members -= member // join order kept (a registry's list)
	else
		var/last = length(members)
		var/datum/moved = members[last]
		members[at] = moved
		index[moved] = at
		members.len = last - 1
	index -= member
	sources -= member
	member_forget(M, key, member)
	return TRUE

/// What a member's leaving `key` drops once its slot and sources are gone: its role, its `keys_of` entry, and the work
/// items' per-member state (member_left). Shared by member_leave() and member_leave_many() so they cannot diverge.
/proc/member_forget(datum/kernel_membership/M, key /*: /datum|path|text */, datum/member) as null
	if(M.queries_by_key?[key])
		M.query_mark(key, member, FALSE)
	var/list/role_of /*: list(/datum = text) */ = M.role_by_key[key]
	var/role = role_of?[member]
	if(!isnull(role))
		var/list/role_list = M.roles_by_key[key][role]
		role_list -= member
		role_of -= member
	var/list/keys /*: list(/datum|path|text) */ = M.keys_of[member]
	if(keys)
		keys -= key
		if(!length(keys))
			M.keys_of -= member
	kernel().member_left(key, member)

/// Teardown of a destroyed datum's memberships (rx_teardown): it leaves every key it belongs to and, when it is
/// itself a key (a datum used as a system), every member leaves it. Costs one lookup for a datum with neither.
/proc/member_teardown(datum/D) as null
	var/datum/kernel_membership/M = kernel_membership()
	if(M.keys_of[D])
		for(var/key in member_keys(D))
			if(M.ordered_keys?[key])
				continue // a registry key: the registry's own leave (leave_registries(), on dematerialize) unfiles its sub-indexes too
			leave(key, D, all = TRUE)
	if(M.members_by_key[D])
		for(var/datum/member as anything in members_of(D).Copy())
			leave(D, member, all = TRUE)

/// True when `member` is in `key`.
/proc/member_is(key /*: /datum|path|text */, datum/member) as num
	key = member_key(key)
	var/datum/kernel_membership/M = kernel_membership()
	return !!M.index_by_key[key]?[member]

/// The members of `key`, in join order. The store's own list: read it, never write it. With `role`, the members
/// holding that role instead.
/proc/members_of(key /*: /datum|path|text */, role = null as text) as /list /*returns: list(/datum)*/
	key = member_key(key)
	var/datum/kernel_membership/M = kernel_membership()
	if(isnull(role))
		return M.members_by_key[key] || list()
	var/list/by_role /*: list(text = list(/datum)) */ = M.roles_by_key[key]
	return by_role?["[role]"] || list()

/// How many members `key` has.
/proc/members_total(key /*: /datum|path|text */) as num
	key = member_key(key)
	var/datum/kernel_membership/M = kernel_membership()
	return length(M.members_by_key[key])

/// The role `member` holds in `key`, or null.
/proc/member_role(key /*: /datum|path|text */, datum/member) as text
	key = member_key(key)
	var/datum/kernel_membership/M = kernel_membership()
	return M.role_by_key[key]?[member]

/// Every key `member` belongs to (a copy).
/proc/member_keys(datum/member) as /list /*returns: list(/datum|path|text)*/
	var/datum/kernel_membership/M = kernel_membership()
	var/list/keys /*: list(/datum|path|text) */ = M.keys_of[member]
	return keys ? keys.Copy() : list()

/// Removes `member` from every key it is in (a destroyed datum). Returns the keys it left.
/proc/member_purge(datum/member) as /list /*returns: list(/datum|path|text)*/
	. = member_keys(member)
	for(var/key in .)
		member_leave(key, member, all = TRUE)
	return .

/// Makes `key` an ordered key whose member list is `members` (a registry's own list, which REGISTRY_MEMBERS() hands out): the store adopts the
/// list object so every holder of it keeps seeing the live members. Any members already in it are indexed. Idempotent.
/proc/member_adopt_ordered(key /*: path|text */, list/members /*: list(/datum) */) as /list /*returns: list(/datum)*/
	var/datum/kernel_membership/M = kernel_membership()
	if(M.ordered_keys?[key])
		return M.members_by_key[key]
	LAZYSET(M.ordered_keys, key, TRUE)
	M.members_by_key[key] = members
	var/list/index = M.index_by_key[key] = list()
	var/list/sources = M.sources_by_key[key] = list()
	M.role_by_key[key] = list()
	for(var/datum/member as anything in members)
		index[member] = TRUE
		var/list/held = sources[member] = list()
		held[member] = TRUE
		var/list/keys = M.keys_of[member]
		if(!keys)
			keys = M.keys_of[member] = list()
		keys |= key
		if(M.queries_by_key?[key])
			M.query_mark(key, member, TRUE)
	return members

/// Every member of `leaving` leaves ordered key `key` in one pass (a batched destroy): one list subtraction, not one per member.
/proc/member_leave_many(key /*: path|text */, list/leaving /*: list(/datum) */) as null
	var/datum/kernel_membership/M = kernel_membership()
	var/list/index /*: list(/datum = num) */ = M.index_by_key[key]
	if(!index || !length(leaving))
		return
	var/list/gone /*: list(/datum) */ = list()
	for(var/datum/member as anything in leaving)
		if(index[member])
			gone += member
	if(!length(gone))
		return
	var/list/members /*: list(/datum) */ = M.members_by_key[key]
	members -= gone
	index -= gone
	var/list/sources /*: list(/datum = list(/datum|path|text = num)) */ = M.sources_by_key[key]
	sources -= gone
	for(var/datum/member as anything in gone)
		member_forget(M, key, member)

/// The place index the store keeps for `key` (a registry's key/z/area index), or null.
/proc/member_subindex(key as text) as /datum
	var/datum/kernel_membership/M = kernel_membership()
	return M.subindex_by_key?[key]

/// Gives `key` its place index.
/proc/member_subindex_set(key as text, datum/index) as null
	var/datum/kernel_membership/M = kernel_membership()
	LAZYSET(M.subindex_by_key, key, index)

/// System and registry queries. One seed pass, then each subscription consumes its own
/// net membership changes. No state on the holder, no polling and no query callbacks
/// inside a grant or teardown. The owner disposes the subscription with qdel().
GLOBAL_VAR_INIT(capability_query_count, 0) //: num|null

/datum/capability_query
	/// A normalized system type or registry name. Instance keys use capability_delta().
	var/key //: path|text
	var/list/required //: list(text)
	var/list/excluded //: list(text)
	var/list/running //: list(/datum)
	var/token //: num|text|null
	var/alist/current //: alist(num|text = num)
	/// Only matching members need a handle. Both datum-keyed maps drop a member
	/// synchronously on leave, even if an ordered registry drains a batch late.
	var/alist/matched //: alist(/datum = num|text)
	var/alist/pending //: alist(/datum = num)
	var/alist/departed //: alist(num|text = num)

/proc/capability_query(key /*: path */, list/required, list/excluded, list/running) as /datum/capability_query
	key = member_key(key)
	if(!ispath(key) && !istext(key))
		CRASH("capability_query requires a system, type or registry name")
	var/datum/capability_query/Q = new
	Q.key = key
	Q.required = required?.Copy()
	Q.excluded = excluded?.Copy()
	Q.running = running?.Copy()
	Q.token = handle_of(Q)
	if(!Q.token)
		spent(Q)
		CRASH("capability_query: no handle for subscription")
	Q.current = alist()
	Q.matched = alist()
	Q.pending = alist()
	Q.departed = alist()
	var/datum/kernel_membership/M = kernel_membership()
	var/list/subscribers /*: list(/datum/capability_query|num|text) */ = M.queries_by_key?[key]
	if(!subscribers)
		subscribers = list()
		LAZYSET(M.queries_by_key, key, subscribers)
	subscribers += Q.token
	GLOB.capability_query_count++
	for(var/datum/member as anything in M.members_by_key[key])
		Q.pending[member] = TRUE
	return Q

/datum/capability_query/on_destroy(force as num)
	if(token)
		var/datum/kernel_membership/M = kernel_membership()
		var/list/subscribers /*: list(/datum/capability_query) */ = M.queries_by_key[key]
		subscribers -= token
		if(!length(subscribers))
			LAZYREMOVE(M.queries_by_key, key)
		GLOB.capability_query_count--
		token = null
		matched = null
		pending = null
		departed = null
		current = null
	..()

/proc/member_capabilities_changed(datum/member) as null
	var/datum/kernel_membership/M = kernel_membership()
	for(var/key in M.keys_of[member])
		if(M.queries_by_key?[key])
			M.query_mark(key, member, TRUE)

/datum/kernel_membership/proc/query_mark(key /*: /datum|path|text */, datum/member, present as num) as null
	for(var/token in queries_by_key[key])
		var/datum/capability_query/Q = handle_get(token)
		if(!Q)
			continue
		if(present)
			Q.pending[member] = TRUE
		else
			var/alist/dirty /*: alist(/datum = num) */ = Q.pending
			dirty -= member
			var/h = Q.matched[member]
			if(h)
				var/alist/previous_matches /*: alist(/datum = num|text) */ = Q.matched
				previous_matches -= member
				Q.departed[h] = TRUE

/// Same output as capability_delta, with a live read-only current index and the
/// number of candidates visited this time. Multiple writes collapse to a final state.
/datum/capability_query/proc/delta() as /list /*returns: record(current = alist(num|text = num), entered = list(num|text), changed = list(num|text), exited = list(num|text), checked = num)*/
	var/list/entered = list()
	var/list/changed = list()
	var/list/exited = list()
	var/alist/matches = matched
	var/alist/removed = departed
	var/alist/versions = current
	var/checked = 0
	for(var/datum/member as anything in pending)
		checked++
		var/h = matches[member]
		if(!capability_matches(member, required, excluded, running))
			if(h)
				matches -= member
				removed[h] = TRUE
			continue
		if(!h)
			h = handle_of(member)
			if(!h)
				continue
			matches[member] = h
			removed -= h // leave and rejoin before the next read
		var/previous = versions[h]
		var/version = member.rx?.capability_generation || 0
		versions[h] = version
		if(isnull(previous))
			entered += h
		else if(previous != version)
			changed += h
	for(var/h in departed)
		versions -= h
		exited += h
	if(checked)
		pending = alist()
	if(length(exited))
		departed = alist()
	return list("current" = current, "entered" = entered, "changed" = changed, "exited" = exited, "checked" = checked)
