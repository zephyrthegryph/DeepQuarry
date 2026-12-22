// Light relation edges: REF views (doc/rewrite/ownership.md §4.1).
//
// A REF var holds a direct reference (reads are free). The target keeps a lazy reverse index,
// `refs_in`: the source's slot (slot_of()) -> the var name (or a list of var names) naming it. The
// index is weak (slots, not references), so source and target never form a reference cycle. When either end
// dies the framework clears its side; nothing is kept by hand.
//
// Targets that never die need no index: registry singletons (REGISTRY_TYPE) and areas. Turfs
// are indexed per z-level (ChangeTurf resets a turf's vars), and rel_drop_z() clears them when
// the z-level is released.

/// Reverse index: source slot (slot_of()) -> var name, or a list of var names.
/datum/var/tmp/list/refs_in //: list(num = text|list(text))
/// Watching sources (rel_one/rel_many(watch = ...)): source slot (slot_of()) -> how many watched views of
/// that source name us. state_changed() on this datum marks each of them changed.
/datum/var/tmp/alist/rel_watchers //: alist(num = num)

/// z (text) -> turf slot (slot_of()) -> that turf's reverse index (as refs_in). A turf keeps no index of
/// its own: ChangeTurf() resets its vars, while its ref (its position) stays.
GLOBAL_LIST_EMPTY(rel_turf_index) //: list(text = alist(num = alist(num = num|list(num))))
/// Relation var names, interned: a reverse index row keeps the small integer, not the name text. Real globals (the kernel creates its systems
/// before GLOB exists, and a system links its children), made on first use.
GLOBAL_REAL(rel_ids_by_name, /alist) //: alist(text = num)
GLOBAL_REAL(rel_names_by_id, /list) //: list(text)

/// The id of relation var `name`, made on first use.
/proc/rel_id(name as text) as num
	if(isnull(rel_ids_by_name))
		rel_ids_by_name = alist()
		rel_names_by_id = list()
	. = rel_ids_by_name[name]
	if(.)
		return
	LAZYADD(rel_names_by_id, name)
	. = length(rel_names_by_id)
	rel_ids_by_name[name] = .

/// The var names a reverse index row holds (an id, or a list of ids), as a new list.
/proc/rel_names_of(row) as /list /*returns: list(text)*/
	. = list()
	if(isnull(row))
		return
	if(islist(row))
		var/list/ids = row
		for(var/id in ids)
			. += rel_names_by_id[id]
	else
		. += rel_names_by_id[row]

/// TRUE when references to `target` need tracking.
/proc/rel_tracked(datum/target) as num
	if(!isdatum(target) || isarea(target))
		return FALSE
	return isturf(target) || !is_registered(target)

/// `target`'s reverse index (source slot -> var name or list of names), made when `create`. Rows the running init frame queued for `target`
/// are merged in first, so every reader sees the linked state.
/proc/_rel_index_of(datum/target, create = FALSE as num) as /list /*returns: alist(num = text|list(text))*/
	rel_pending_flush(target) // one alist lookup; never length(GLOB.rel_pending): an alist's length counts its keys, linear in the frame's queued targets
	if(isturf(target))
		var/turf/where = target
		var/zkey = "[where.z]"
		var/list/by_turf = GLOB.rel_turf_index[zkey]
		if(!by_turf)
			if(!create)
				return null
			by_turf = alist() // a z-level holds tens of thousands of turf keys: see below
			GLOB.rel_turf_index[zkey] = by_turf
		var/tkey = SLOT(where)
		var/list/index = by_turf[tkey]
		if(!index && create)
			index = alist()
			by_turf[tkey] = index
		return index
	var/list/index /*: list(num = list(text)|text) */ = target.refs_in
	if(!index && create)
		// An alist, like every ref-keyed index here: inserting a new key into a plain assoc list
		// is linear in its length, so a target named by thousands of sources (a pipe network's
		// members, a z-level's turfs) made boot quadratic. An alist inserts in constant time.
		index = alist()
		target.refs_in = index
	return index

/// Reverse index writes so far: load-independent, the benchmarks report it.
GLOBAL_VAR_INIT(rel_index_writes, 0) //: num|null
/// How many of those the init frame queued instead of writing at once (rel_pending), and how many targets' queued rows it merged.
GLOBAL_VAR_INIT(rel_index_batched, 0) //: num|null
GLOBAL_VAR_INIT(rel_index_merged, 0) //: num|null

/// Reverse-index rows the running init frame has queued, by target slot: target slot -> alist(source slot -> relation id, or a list of ids),
/// the shape of the index itself. Slots, not references: a row names nothing alive. A map load makes about 213 thousand links; a row
/// queued here costs one insert into the target's own pending index, and the frame merges (or installs) each target's rows once when it
/// closes or yields. Every read or write of a target's index merges that target's rows first (_rel_index_of()), and a target's teardown does
/// the same, so a link made and unmade inside the frame leaves no row and nothing reads a half-built index.
GLOBAL_ALIST_EMPTY(rel_pending) //: alist(num = alist(num = num|list(num)))

/// Adds relation id `rid` to source slot `source_ref`'s row of `index`.
/proc/_rel_row_add(list/index, source_ref as num, rid as num) as null
	var/current = index[source_ref]
	if(isnull(current))
		index[source_ref] = rid
	else if(islist(current))
		var/list/ids = current
		ids |= rid
	else if(current != rid)
		index[source_ref] = list(current, rid)

/// Queues the reverse-index row (source -> target through `rid`) on the running init frame. FALSE when no frame runs: the caller writes it.
/proc/rel_index_queue(datum/target, datum/source, rid as num) as num
	var/datum/materialization_host/host = materialization_host()
	if(!host.frame_running())
		return FALSE
	var/tkey = SLOT(target)
	if(!tkey || !SLOT(source))
		return FALSE // no slot to queue under (slot_make() reported why): the caller writes the row itself
	var/list/pending = GLOB.rel_pending[tkey]
	var/new_target = isnull(pending)
	if(new_target)
		pending = alist()
		GLOB.rel_pending[tkey] = pending
	_rel_row_add(pending, SLOT(source), rid)
	host.frame_note_index_row(new_target)
	GLOB.rel_index_batched++
	return TRUE

/// Merges the rows queued for `target` into its index (installs them as its index when it has none). A no-op when nothing is queued.
/proc/rel_pending_flush(datum/target) as null
	var/alist/queued /*: alist(num = alist(num = num|list(num))) */ = GLOB?.rel_pending // null before the globals exist (the first relation writes of world start)
	if(!queued)
		return
	var/tkey = slot_known(target)
	if(!tkey)
		return
	var/list/pending = queued[tkey]
	if(!pending)
		return
	if(GLOB.rel_pending)
		GLOB.rel_pending -= tkey
	rel_pending_merge(target, pending)

/// Merges every queued row: the init frame closing or yielding. A row whose target is gone is dropped. Returns how many targets it merged.
/proc/rel_pending_flush_all() as num
	var/list/all = GLOB.rel_pending
	if(!length(all))
		return 0
	GLOB.rel_pending = alist()
	for(var/tkey in all)
		var/datum/target = slot_datum(tkey)
		if(!isdatum(target))
			continue
		rel_pending_merge(target, all[tkey])
		. += 1

/proc/rel_pending_merge(datum/target, list/pending) as null
	GLOB.rel_index_merged++
	var/list/index = _rel_index_of(target)
	if(!index)
		_rel_index_install(target, pending)
		return
	for(var/source_ref in pending)
		var/rows = pending[source_ref]
		if(islist(rows))
			for(var/rid in rows)
				_rel_row_add(index, source_ref, rid)
		else
			_rel_row_add(index, source_ref, rows)

/// Makes `rows` (an index-shaped alist) `target`'s reverse index; it has none.
/proc/_rel_index_install(datum/target, list/rows) as null
	if(isturf(target))
		var/turf/where = target
		var/zkey = "[where.z]"
		var/list/by_turf = GLOB.rel_turf_index[zkey]
		if(!by_turf)
			by_turf = alist()
			GLOB.rel_turf_index[zkey] = by_turf
		by_turf[SLOT(where)] = rows
		return
	target.refs_in = rows

/proc/_rel_index(datum/target, datum/source, var_name as text) as null
	// A relation var some type's derived() hops over: join the dependency index (derived.dm). Before the
	// rel_tracked() check: a hop follows an area or a registry singleton as well.
	if(GLOB?.derived_link_vars?[var_name])
		derived_linked(source, var_name, target)
	if(!rel_tracked(target))
		return
	GLOB.rel_index_writes++
	var/rid = rel_id(var_name)
	if(rel_index_queue(target, source, rid))
		return
	_rel_row_add(_rel_index_of(target, TRUE), SLOT(source), rid)

/// TRUE when `source` still names `target` through one of `names` (a var name or a list of them).
/// `live_only`: a source being destroyed doesn't count (pruning); otherwise it still holds the reference.
/proc/_rel_source_names(datum/source, names, datum/target, live_only = FALSE as num) as num
	if(!isdatum(source) || (live_only && QDELETED(source)))
		return FALSE
	for(var/name in (islist(names) ? names : list(names)))
		if(!(name in source.vars))
			continue
		var/value = source.get_var_by_name(name)
		if(value == target)
			return TRUE
		if(istype(value, /alist))
			if((target in value) || !isnull(rel_keys_of(source, name, target)))
				return TRUE
		else if(islist(value) && (target in value))
			return TRUE
	return FALSE

/proc/_rel_unindex(datum/target, datum/source, var_name as text) as null
	if(!isdatum(target))
		return
	if(GLOB?.derived_link_vars?[var_name])
		derived_unlinked(source, var_name, target)
	var/list/index = _rel_index_of(target)
	if(!index)
		return
	var/source_ref = SLOT_KNOWN(source)
	if(!source_ref)
		return
	var/current = index[source_ref]
	if(isnull(current))
		return
	var/rid = rel_id(var_name)
	// Still named by the same var (a list view holding it twice is not possible: lists use |=).
	if(islist(current))
		var/list/ids = current
		ids -= rid
		if(length(ids) == 1)
			index[source_ref] = ids[1]
		else if(!length(ids))
			index -= source_ref
	else if(current == rid)
		index -= source_ref
	// An index that lost its last row stays (empty) until the target dies: asking an alist whether it is empty costs a walk of its keys, and
	// every reader treats an empty index as none.

/// TRUE when source.var_name (a relation view) names `target`, read from target's reverse index in
/// constant time instead of scanning a long list view. Every framework write keeps the index in
/// step with the view, so this answers exactly as `target in source.var_name` would.
/proc/rel_names(datum/source, var_name as text, datum/target) as num
	if(!source || !target)
		return FALSE
	if(!rel_tracked(target))
		var/value = source.get_var_by_name(var_name)
		if(istype(value, /alist))
			return (target in value) || !isnull(rel_keys_of(source, var_name, target))
		return islist(value) ? (target in value) : value == target
	var/list/entry = own_table_of(source).entries[var_name]
	if(length(entry) >= OWNE_UNINDEXED && entry[OWNE_UNINDEXED])
		return source.get_var_by_name(var_name) == target
	var/list/index = _rel_index_of(target)
	if(!index)
		return FALSE
	var/source_ref = SLOT_KNOWN(source)
	if(!source_ref)
		return FALSE
	var/names = index[source_ref]
	var/rid = rel_id(var_name)
	return islist(names) ? (rid in names) : names == rid

/// The REF entry for source.var_name (reported and null when undeclared, reported when
/// the var is another kind).
/proc/_rel_entry(datum/source, var_name as text, is_list = FALSE as num) as /list /*returns: list(text = /datum|/proc|json|path)*/
	return own_entry_of_kind(source, var_name, OWNK_REL, is_list)

// ---------------------------------------------------------------- writes

/// Points source.var_name (a single REF view) at `target`, or clears it with null. A pair view
/// sets the partner's side too; the old partner stops naming source. Returns the target.
/proc/rel_view_set(datum/source, var_name as text, datum/target, refusable = FALSE as num, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */ = null, datum/old = null) as /datum
	// Nothing changes (e.g. New() linking null into an empty view): no table needed, which also
	// keeps datums made during global init (before the shared caches exist) off the table.
	if(!entry)
		old = source.get_var_by_name(var_name)
		if(old == target)
			return target
	BOOT_PHASE_BEGIN(bp_head)
	if(target && !own_guard(source, target, "rel_set([var_name])")) // the one teardown guard (guard.dm)
		return null
	if(!entry)
		entry = _rel_entry(source, var_name)
	BOOT_PHASE_END(bp_head, "rel_view_set: guard and entry [var_name]", source)
	if(!entry)
		if(!source.set_var_by_name(var_name, target))
			declare_report("views.dm: [source.type].[var_name] refused the engine's value: it does not fit the var's declared type")
		own_field_changed(source, var_name)
		return target
	if(entry[OWNE_LIST])
		OWN_REPORT("rel_set on list view [source.type].[var_name]: use rel_add/rel_remove")
		return null
	if(!own_type_ok(source, var_name, entry, target))
		return null
	if(target && rel_pair_refuses(source, entry, old, target))
		if(!refusable)
			OWN_REPORT("rel_set([source.type].[var_name]): refused by links(conflict = REFUSE): an end already has a partner (use rel_try_set() where a refusal is an expected answer)")
		return null
	// A plain replacement publishes its completed value, not a temporary empty view.
	// Paired links and unlink callbacks keep their existing notification contract.
	var/defer_source = entry[OWNE_ARG] == RELS_PLAIN && !entry[OWNE_ON_UNLINK]
	if(old)
		BOOT_PHASE_BEGIN(bp_detach)
		_rel_detach(source, var_name, old, entry, notify_source = !defer_source)
		BOOT_PHASE_END(bp_detach, "rel_view_set: detach [var_name]", source)
	if(target)
		BOOT_PHASE_BEGIN(bp_attach)
		_rel_attach(source, var_name, target, entry)
		BOOT_PHASE_END(bp_attach, "rel_view_set: attach [var_name]", source)
	else if(old && defer_source)
		own_field_changed(source, var_name)
	return target

/// rel_set(holder, var_name, target) for every holder of `holders`, one target: a pipeline taking its pipes, each pipe's `parent`. What it writes and
/// announces is what the per-holder calls would (each holder's var, its reverse-index row and watch, the partner list and its rows, the relation
/// hooks), with the partner side done once: its membership read once as a set instead of a scan or an index lookup per holder, the new members
/// appended in one step and the partner var announced once. A holder this fast form does not cover (an owned or weak var, a list view, a
/// links(conflict = REFUSE) end, a partner that is not a plain list, an undeclared view) takes rel_set() itself. Returns how many holders now name `target`.
/proc/rel_set_many(list/holders /*: list(/obj/machinery/atmospherics/pipe) */, var_name as text, datum/target) as num
	. = 0
	if(!isdatum(target) || QDELETED(target))
		for(var/datum/H as anything in holders)
			rel_set(H, var_name, target)
		return
	var/list/fast /*: list(/datum) */ = list() // the holders the fast form takes, in order
	var/list/entries = list() // parallel: each one's declaration
	var/datum/common_old
	var/can_transfer = length(holders) >= 4
	var/list/pentry
	var/partner_var /*: text|null */
	// own_table_of and list_state_of resolve by holder type. Long runs
	// of the same type (a pipe line) share one declaration lookup. The
	// live target, type guard and ownership guard are still per holder.
	var/datum/previous
	var/list/entry
	var/eligible
	for(var/datum/H as anything in holders)
		if(!isdatum(H) || QDELETED(H))
			continue
		var/datum/current_target = H.get_var_by_name(var_name)
		if(current_target == target)
			.++
			continue
		if(!previous || previous.type != H.type)
			previous = H
			entry = own_table_of(H).entries[var_name]
			eligible = entry && entry[OWNE_KIND] == OWNK_REL && !list_state_of(H, var_name) && !entry[OWNE_LIST] && !(length(entry) >= OWNE_CONFLICT && entry[OWNE_CONFLICT]) && entry[OWNE_PARTNER] && entry[OWNE_ARG] != RELS_PLAIN
		var/ok = eligible
		if(ok)
			if(isnull(partner_var))
				partner_var = entry[OWNE_PARTNER]
				pentry = (partner_var in target.vars) ? own_table_of(target).entries[partner_var] : null
			ok = entry[OWNE_PARTNER] == partner_var && pentry && pentry[OWNE_KIND] == OWNK_REL && pentry[OWNE_LIST] && !istype(target.get_var_by_name(partner_var), /alist) && own_type_ok(H, var_name, entry, target) && own_guard(H, target, "rel_set_many([var_name])")
		if(!ok)
			if(rel_set(H, var_name, target) == target)
				.++
			continue
		if(can_transfer)
			if(!length(fast))
				common_old = current_target
			if(!current_target || common_old != current_target || current_target.type != target.type || entry[OWNE_ON_UNLINK] || entry[OWNE_WATCH] || (length(entry) >= OWNE_UNINDEXED && entry[OWNE_UNINDEXED]))
				can_transfer = FALSE
		fast += H
		entries += list(entry)
	if(!length(fast))
		return
	GLOB.rel_set_many_holders += length(fast)
	// A split transfers many links out of the same roster. Filter that
	// roster once in order, keeping its identity. Hooks and watches need
	// the ordinary per-link intermediate states, so never batch them.
	var/transferred = FALSE
	if(can_transfer && !QDELETED(common_old) && !pentry[OWNE_ON_UNLINK] && !pentry[OWNE_WATCH])
		var/list/old_members = common_old.get_var_by_name(partner_var)
		if(islist(old_members) && !istype(old_members, /alist))
			var/alist/leaving /*: alist(/datum = num) */ = alist()
			for(var/datum/H as anything in fast)
				leaving[H] = TRUE
			var/list/retained /*: list(/datum) */ = list()
			for(var/datum/member as anything in old_members)
				if(!leaving[member])
					retained += member
			if(length(old_members) - length(retained) == length(fast))
				old_members.Cut()
				old_members += retained
				// One lookup for the old roster. Only remove unambiguous
				// single-id rows here. Shared rows and derived hops still
				// take the complete unlink path.
				var/list/old_index = _rel_index_of(common_old)
				var/source_id = rel_id(var_name)
				var/derived_source = GLOB.derived_link_vars?[var_name]
				var/list/simple_slots /*: list(null|num) */ = list()
				for(var/datum/H as anything in fast)
					var/hslot = SLOT_KNOWN(H)
					if(!derived_source && hslot && old_index?[hslot] == source_id)
						simple_slots += hslot
					else
						_rel_unindex(common_old, H, var_name)
					_rel_unindex(H, common_old, partner_var)
				if(length(simple_slots))
					old_index -= simple_slots
				own_field_changed(common_old, partner_var)
				transferred = TRUE
	var/list/TL = target.get_var_by_name(partner_var)
	var/first = 1
	if(!REL_LISTLIKE(TL))
		// The partner has no list yet: the first holder links the ordinary way, which makes it.
		var/datum/H1 = fast[1]
		var/datum/old1 = transferred ? null : H1.get_var_by_name(var_name)
		if(old1)
			_rel_detach(H1, var_name, old1, entries[1], notify_source = TRUE)
		_rel_attach(H1, var_name, target, entries[1])
		TL = target.get_var_by_name(partner_var)
		first = 2
	// 1. Each holder leaves its old target and names the new one (its write announced, its reverse row and watch), as rel_view_set() does; the
	// partner side waits for the batch.
	for(var/i in first to length(fast))
		var/datum/H = fast[i]
		var/datum/old = transferred ? null : H.get_var_by_name(var_name)
		if(old)
			_rel_detach(H, var_name, old, entries[i], notify_source = TRUE)
		_rel_attach(H, var_name, target, entries[i], with_partner = FALSE)
	// 2. The partner list takes the holders it does not hold yet, in one append (its membership read once as a set), each with its reverse row.
	if(first <= length(fast))
		var/alist/present = alist()
		for(var/existing_member in TL)
			present[existing_member] = TRUE
		var/list/joining /*: list(/datum) */ = list()
		for(var/i in first to length(fast))
			var/datum/H = fast[i]
			if(!present[H])
				present[H] = TRUE
				joining += H
		TL += joining // absent (checked above)
		for(var/datum/H as anything in joining)
			_rel_index(H, target, partner_var)
			if(pentry[OWNE_WATCH])
				_rel_watch(H, target)
		// 3. The partner var announced once for the batch (its readers run once per drain either way).
		if(length(joining))
			own_field_changed(target, partner_var)
	for(var/datum/H as anything in fast)
		activations_relation_changed(H, var_name)
	. += length(fast)

/// Holders rel_set_many() took on its fast form (the rest went through rel_set()).
GLOBAL_VAR_INIT(rel_set_many_holders, 0) //: num|null

/// Adds `target` to source.var_name (a list REF view). A symmetric or pair view adds the other side.
/proc/rel_view_add(datum/source, var_name as text, datum/target, key /*: num|text|path|/datum */ = null, refusable = FALSE as num, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */ = null) as /datum
	if(!entry)
		entry = _rel_entry(source, var_name, TRUE)
	if(!entry)
		return null
	if(!target)
		if(!isnull(key) && entry[OWNE_LIST]) // rel_add(.., null, key): empties that key of a keyed many
			var/alist/KL = source.get_var_by_name(var_name)
			if(istype(KL, /alist))
				_rel_map_drop_key(source, var_name, KL, key, entry)
		return null
	if(!entry[OWNE_LIST])
		OWN_REPORT("rel_add on single view [source.type].[var_name]: use rel_set")
		return null
	if(!own_type_ok(source, var_name, entry, target))
		return null
	if(!own_guard(source, target, "rel_add([var_name])")) // the one teardown guard (guard.dm)
		return null
	var/list/L = source.get_var_by_name(var_name)
	// A key on a null or alist var is a keyed many (an alist map). On a plain list the key means nothing here: the member joins the list.
	if(!isnull(key) && (isnull(L) || istype(L, /alist)))
		return _rel_map_put(source, var_name, target, key, entry)
	if(REL_LISTLIKE(L) && rel_list_holds(L, source, var_name, target))
		return target
	if(rel_pair_refuses(source, entry, null, target))
		if(!refusable)
			OWN_REPORT("rel_add([source.type].[var_name]): refused by links(conflict = REFUSE): the target already has a partner (use rel_try_add() where a refusal is an expected answer)")
		return null
	_rel_attach(source, var_name, target, entry)
	return target

/// rel_set() for a write whose refusal by links(conflict = REFUSE) is an expected answer: null, silently. The plain rel_set() reports a refusal
/// (a test failure), so a refusal nobody expected is never a silent null. doc/rewrite/proposals/relations.md D3.
/proc/rel_try_set(datum/E, var_name as text, datum/value) as /datum
	var/datum/old = E.get_var_by_name(var_name)
	if(old == value)
		return value
	var/list/entry = own_table_of(E).entries[var_name]
	if(entry?[OWNE_KIND] != OWNK_REL)
		return rel_set(E, var_name, value)
	. = rel_view_set(E, var_name, value, TRUE, entry, old)
	activations_relation_changed(E, var_name)

/// rel_add() whose refusal by links(conflict = REFUSE) is an expected answer (see rel_try_set()).
/proc/rel_try_add(datum/E, var_name as text, datum/value, key /*: num|text|path|/datum */ = null) as /datum
	if(rel_kind(E, var_name) != OWNK_REL)
		return rel_add(E, var_name, value, key)
	return rel_view_add(E, var_name, value, key, refusable = TRUE)

/// TRUE when `entry` is a links(conflict = REFUSE) end and linking source to target would replace a partner: source's own single end already
/// names `old` (another datum), or target's single end names another holder. The write is refused (the caller returns null) and nothing changes,
/// as a sparse REFUSE pair does (link_make(), link_state.dm). doc/rewrite/proposals/relations.md D3.
/proc/rel_pair_refuses(datum/source, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */, datum/old, datum/target) as num
	if(length(entry) < OWNE_CONFLICT || !entry[OWNE_CONFLICT])
		return FALSE
	if(old && old != target)
		return TRUE
	var/partner_var /*: text|null */ = entry[OWNE_PARTNER]
	if(!isdatum(target) || !(partner_var in target.vars))
		return FALSE
	var/theirs = target.get_var_by_name(partner_var)
	return isdatum(theirs) && theirs != source

/// Removes `target` from source.var_name (list view), or clears a single view naming it.
/proc/rel_view_remove(datum/source, var_name as text, datum/target) as num
	if(!target)
		return FALSE
	var/value = source.get_var_by_name(var_name)
	if(istype(value, /alist))
		if(!(target in value) && isnull(rel_keys_of(source, var_name, target)))
			return FALSE
	else if(islist(value) ? !rel_list_holds(value, source, var_name, target) : value != target)
		return FALSE
	// Learn the shape from the value (a remove before any add must not fix a list view as single).
	var/list/entry = _rel_entry(source, var_name, REL_LISTLIKE(value))
	if(!entry)
		return FALSE
	_rel_detach(source, var_name, target, entry)
	return TRUE

/// Links source.var_name to `target`: points a rel_one() view at it (unlinking the old one) or adds
/// it to a rel_many() view. A two-sided view (back =) writes the other side too: never write both.
/// Returns the target, or null when refused.
/proc/rel_link(datum/source, var_name as text, datum/target) as /datum
	var/list/entry = own_table_of(source).entries[var_name]
	if(entry ? entry[OWNE_LIST] : REL_LISTLIKE(source.get_var_by_name(var_name)))
		return rel_add(source, var_name, target)
	return rel_set(source, var_name, target)

/// Unlinks `target` from source.var_name (both sides of a two-sided view), or every target when
/// `target` is null. Returns TRUE when something was unlinked.
/proc/rel_unlink(datum/source, var_name as text, datum/target = null) as num
	if(isnull(target))
		if(isnull(source.get_var_by_name(var_name)))
			return FALSE
		rel_clear(source, var_name)
		return TRUE
	return rel_remove(source, var_name, target)

/// Empties source.var_name: every target unlinked (partners too).
/proc/rel_view_clear(datum/source, var_name as text) as null
	var/list/entry = own_table_of(source).entries[var_name]
	var/value = source.get_var_by_name(var_name)
	if(isnull(value))
		return
	if(!entry)
		if(REL_LISTLIKE(value)) // emptied in place, not nulled: `L.len` readers keep working
			var/list/E = value
			E.Cut()
			rel_keys_clear(source, var_name)
		else
			source.set_var_by_name(var_name, null)
		own_field_changed(source, var_name)
		return
	if(REL_LISTLIKE(value))
		var/list/L = value
		var/list/members = istype(L, /alist) ? rel_list_members(L) : L.Copy()
		// Emptied in one cut, then every member unlinked without touching the list again (one removal per member would scan it each time) and one publish.
		// The list stays (emptied), not nulled: `L.len` readers keep working.
		L.Cut()
		rel_keys_clear(source, var_name)
		for(var/datum/target as anything in members)
			_rel_detach(source, var_name, target, entry, FALSE)
		if(length(members))
			own_field_changed(source, var_name)
	else
		_rel_detach(source, var_name, value, entry)

/// Links source.var_name -> target: writes the view, indexes it, and sets the partner side.
/proc/_rel_attach(datum/source, var_name as text, datum/target, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */, with_partner = TRUE as num) as null
	BOOT_PHASE_COUNT("rel_attach: [source.type].[var_name]")
	if(entry[OWNE_LIST])
		var/list/L = source.get_var_by_name(var_name)
		if(!REL_LISTLIKE(L))
			L = list()
			if(!source.set_var_by_name(var_name, L))
				declare_report("views.dm: [source.type].[var_name] refused the engine's value: it does not fit the var's declared type")
		// rel_add() (the only list caller) already found `target` absent: append, don't rescan.
		if(istype(L, /alist))
			L[target] = TRUE
		else
			L += target
		BOOT_PHASE_BEGIN(bp_src)
		own_field_changed(source, var_name) // a member added is a write: what draws or reads the list follows
		BOOT_PHASE_END(bp_src, "rel_attach: own_field_changed(source) [source.type]/[var_name]", null)
	else
		if(!source.set_var_by_name(var_name, target))
			declare_report("views.dm: [source.type].[var_name] refused the engine's value: it does not fit the var's declared type")
		BOOT_PHASE_BEGIN(bp_src1)
		own_field_changed(source, var_name)
		BOOT_PHASE_END(bp_src1, "rel_attach: own_field_changed(source) [source.type]/[var_name]", null)
	BOOT_PHASE_BEGIN(bp_idx)
	if(length(entry) >= OWNE_UNINDEXED && entry[OWNE_UNINDEXED])
		if(GLOB?.derived_link_vars?[var_name])
			derived_linked(source, var_name, target)
	else
		_rel_index(target, source, var_name)
	BOOT_PHASE_END(bp_idx, "rel_attach: _rel_index(target) [target.type]/[var_name]", null)
	if(entry[OWNE_WATCH])
		_rel_watch(target, source)
	if(!with_partner)
		return // rel_set_many(): the partner side is written once for the batch
	var/partner_var /*: text|null */ = entry[OWNE_PARTNER]
	if(!partner_var || entry[OWNE_ARG] == RELS_PLAIN || !isdatum(target))
		return
	if(!(partner_var in target.vars))
		OWN_REPORT("[source.type].[var_name]: partner [target.type] has no var '[partner_var]'")
		return
	var/list/pentry = own_table_of(target).entries[partner_var]
	if(!pentry || pentry[OWNE_KIND] != OWNK_REL)
		OWN_REPORT("[source.type].[var_name]: partner var [target.type].[partner_var] is not declared rel_one/rel_many(back =)")
		return
	var/theirs = target.get_var_by_name(partner_var)
	if(pentry[OWNE_LIST])
		if(REL_LISTLIKE(theirs) && rel_list_holds(theirs, target, partner_var, source))
			return
		var/list/TL = theirs
		if(!REL_LISTLIKE(TL))
			TL = list()
			if(!target.set_var_by_name(partner_var, TL))
				declare_report("views.dm: [target.type].[partner_var] refused the engine's value: it does not fit the var's declared type")
		if(istype(TL, /alist))
			TL[source] = TRUE
		else
			TL += source // absent (checked above): a pipeline's thousands of members stay linear
		BOOT_PHASE_BEGIN(bp_part)
		own_field_changed(target, partner_var)
		BOOT_PHASE_END(bp_part, "rel_attach: own_field_changed(partner) [target.type]/[partner_var]", null)
		BOOT_PHASE_BEGIN(bp_pidx)
		_rel_index(source, target, partner_var)
		BOOT_PHASE_END(bp_pidx, "rel_attach: _rel_index(partner) [source.type]/[partner_var]", null)
		if(pentry[OWNE_WATCH])
			_rel_watch(source, target)
		return
	if(theirs == source)
		return
	if(theirs) // exclusive: the partner's old partner loses it
		_rel_detach(target, partner_var, theirs, pentry)
	if(!target.set_var_by_name(partner_var, source))
		declare_report("views.dm: [target.type].[partner_var] refused the engine's value: it does not fit the var's declared type")
	own_field_changed(target, partner_var)
	_rel_index(source, target, partner_var)
	if(pentry[OWNE_WATCH])
		_rel_watch(source, target)

/// Unlinks source.var_name -> target, and the partner side when it names source.
/proc/_rel_detach(datum/source, var_name as text, datum/target, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */, notify_source = TRUE as num) as null
	var/value = source.get_var_by_name(var_name)
	if(istype(value, /alist))
		rel_alist_remove(value, source, var_name, target)
		if(notify_source)
			own_field_changed(source, var_name)
	else if(islist(value))
		var/list/L = value
		L -= target
		if(notify_source)
			own_field_changed(source, var_name)
	else if(value == target)
		source.set_var_by_name(var_name, null)
		if(notify_source)
			own_field_changed(source, var_name)
	if(length(entry) >= OWNE_UNINDEXED && entry[OWNE_UNINDEXED])
		if(GLOB?.derived_link_vars?[var_name])
			derived_unlinked(source, var_name, target)
	else
		_rel_unindex(target, source, var_name)
	if(entry?[OWNE_WATCH])
		_rel_unwatch(target, source)
	_rel_unlinked(source, target, entry)
	var/partner_var = entry?[OWNE_PARTNER]
	if(!partner_var || entry[OWNE_ARG] == RELS_PLAIN || !isdatum(target) || !(partner_var in target.vars))
		return
	var/theirs = target.get_var_by_name(partner_var)
	var/unlinked = FALSE
	if(REL_LISTLIKE(theirs))
		var/list/TL = theirs
		if(!istype(TL, /alist) && length(TL) > 256)
			// A large plain roster has unique members. Removal itself answers
			// membership, avoiding a second reverse lookup for every pipe.
			var/before = length(TL)
			TL -= source
			unlinked = length(TL) != before
		else if(rel_list_holds(TL, target, partner_var, source))
			if(istype(TL, /alist))
				rel_alist_remove(TL, target, partner_var, source)
			else
				TL -= source
			unlinked = TRUE
		if(unlinked)
			own_field_changed(target, partner_var)
			_rel_unindex(source, target, partner_var)
	else if(theirs == source)
		target.set_var_by_name(partner_var, null)
		own_field_changed(target, partner_var)
		_rel_unindex(source, target, partner_var)
		unlinked = TRUE
	if(!unlinked)
		return
	var/list/pentry = own_table_of(target).entries[partner_var]
	if(pentry?[OWNE_WATCH])
		_rel_unwatch(source, target)
	_rel_unlinked(target, source, pentry)

/// A link of holder's view (declared by `entry`) to `other` just went: runs the view's on_unlink
/// hook (rel_one/rel_many(on_unlink = PROC_REF(x))) as holder.x(other). A holder being destroyed
/// is not told: its own teardown releases everything.
/proc/_rel_unlinked(datum/holder, datum/other, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */) as null
	var/hook = entry?[OWNE_ON_UNLINK]
	if(!hook || QDELETED(holder))
		return
	call_named(holder, hook, other)

/// `watcher` has a watched view naming `target`: state_changed(target) now marks `watcher` too.
/proc/_rel_watch(datum/target, datum/watcher) as null
	if(!isdatum(target) || !isdatum(watcher))
		return
	var/key = SLOT(watcher)
	if(!target.rel_watchers)
		target.rel_watchers = alist()
	target.rel_watchers[key] = (target.rel_watchers[key] || 0) + 1

/// One watched view of `watcher` stopped naming `target`.
/proc/_rel_unwatch(datum/target, datum/watcher) as null
	if(!isdatum(target) || !isdatum(watcher) || !target.rel_watchers)
		return
	var/key = SLOT_KNOWN(watcher)
	var/count = target.rel_watchers[key]
	if(count > 1)
		target.rel_watchers[key] = count - 1
	else
		if(target.rel_watchers)
			target.rel_watchers -= key
		UNSETEMPTY(target.rel_watchers)

/// `watcher` reads `target` in an output (look.watch()): state_changed(target) marks `watcher` too, until rel_unobserve() takes it back. One call,
/// one count, like a watched view; the caller pairs them (the look's subscription follows the draw).
/proc/rel_observe(datum/target, datum/watcher) as null
	_rel_watch(target, watcher)

/proc/rel_unobserve(datum/target, datum/watcher) as null
	_rel_unwatch(target, watcher)

/// state_changed() raised on `target`: marks every live source that watches it through a relation view.
/proc/rel_notify_watchers(datum/target) as null
	for(var/key in target.rel_watchers)
		var/datum/watcher = slot_datum(key)
		if(isdatum(watcher) && !QDELING(watcher))
			state_changed(watcher)

// ---------------------------------------------------------------- reads

/// Every live target of source.var_name as a list (a shared empty list when none; never write it).
/proc/rel_targets(datum/source, var_name as text) as /list /*returns: list(/datum)*/
	var/static/list/empty = list()
	var/value = source.get_var_by_name(var_name)
	if(istype(value, /alist))
		return rel_list_members(value)
	if(islist(value))
		return value
	return isnull(value) ? empty : list(value)

/// Every source whose REF var names `target`, as a list of list(source, var name).
/proc/rel_sources(datum/target) as /list /*returns: list(list(/datum|text))*/
	. = list()
	var/list/index = target ? _rel_index_of(target) : null
	for(var/source_ref in index)
		var/datum/S = slot_datum(source_ref)
		if(!isdatum(S))
			continue
		for(var/name in rel_names_of(index[source_ref]))
			. += list(list(S, name))

/// Every source whose var `var_name` names `target`, as a list: the reverse index read for one var (a one-ended link needs no var on the
/// target's type). Empty when none; a fresh list.
/proc/rel_sources_via(datum/target, var_name as text) as /list /*returns: list(/datum)*/
	READS_FROM(target)
	. = list()
	var/list/index = target ? _rel_index_of(target) : null
	// The row's name ids are compared first: a target many sources name (a human: its organs, its body, what it wears) resolves only the
	// sources that name it through `var_name`, with no (source, name) pair built per row.
	for(var/source_ref in index)
		var/row = index[source_ref]
		var/named = FALSE
		if(islist(row))
			for(var/id in row)
				if(rel_names_by_id[id] == var_name)
					named = TRUE
					break
		else
			named = !isnull(row) && rel_names_by_id[row] == var_name
		if(!named)
			continue
		var/datum/S = slot_datum(source_ref)
		if(isdatum(S))
			. += S

/// How many references to `target` relation views hold (one per single view, one per list view
/// holding it). 
/proc/rel_incoming_refs(datum/target) as num
	. = 0
	var/list/index = target ? _rel_index_of(target) : null
	for(var/source_ref in index)
		var/datum/S = slot_datum(source_ref)
		// Only live entries count (an index may hold an entry whose source stopped naming the target).
		for(var/name in rel_names_of(index[source_ref]))
			if(_rel_source_names(S, name, target))
				.++

// ---------------------------------------------------------------- lifecycle

/// Drops the reverse-index and watcher rows of `target` whose source slot is in `gone` (slot -> TRUE): sources that left
/// without a teardown (the runtime's bulk retirement of a level, code/content/expedition/api.dm region_retire_accepted()), whose
/// slots are about to be freed and reused. Returns the rows dropped.
/proc/rel_drop_source_rows(datum/target, alist/gone /*: alist(num = num) */) as num
	. = 0
	if(!isdatum(target) || !length(gone))
		return
	var/list/index = _rel_index_of(target)
	for(var/source_ref in index?.Copy())
		if(gone[source_ref])
			index -= source_ref
			.++
	var/alist/watchers = target.rel_watchers
	for(var/source_ref in watchers?.Copy())
		if(gone[source_ref])
			watchers -= source_ref
			.++

/// Phase 4: `D` is dying. Every view naming it is cleared (sources), then every view it holds
/// stops being indexed on its targets, and its partners stop naming it.
/proc/rel_teardown(datum/D) as null
	rel_pending_flush(D) // rows the init frame queued for D are views to clear too
	var/list/doomed /*: list(/datum) */
	D.rel_watchers = null // its watchers' views are cleared below with the rest of the index
	// D is a target no hop can follow any more (its sources are cleared below).
	if(D.handle_slot && GLOB?.derived_watch?[D.handle_slot])
		GLOB.derived_watch?.Remove(D.handle_slot)
	var/list/index /*: list(num = list(text)|text) */ = D.refs_in
	if(index)
		D.refs_in = null
		for(var/source_ref in index)
			var/datum/S = slot_datum(source_ref)
			if(!isdatum(S) || S == D)
				continue
			for(var/name in rel_names_of(index[source_ref]))
				if(!(name in S.vars))
					continue
				var/value = S.get_var_by_name(name)
				var/dropped = FALSE
				if(value == D)
					S.set_var_by_name(name, null)
					own_field_changed(S, name)
					dropped = TRUE
				else if(istype(value, /alist))
					if((D in value) || !isnull(rel_keys_of(S, name, D)))
						rel_alist_remove(value, S, name, D)
						own_field_changed(S, name)
						dropped = TRUE
				else if(islist(value))
					var/list/L = value
					if(D in L)
						L -= D
						own_field_changed(S, name)
						dropped = TRUE
				if(!dropped)
					continue
				var/list/sentry = own_table_of(S).entries[name]
				if(!sentry)
					continue
				_rel_unlinked(S, D, sentry)
				if(!QDELETED(S))
					PUBLISH(S, borrow_ended, name, D.type) // the borrower hears that its target was deleted, before a DELETE_ME takes it too
				if(sentry[OWNE_OTHER_DELETED] == DELETE_ME && !QDELETED(S))
					LAZYOR(doomed, S)
	// other_deleted = DELETE_ME: the holders go with D, once every view naming D is cleared.
	for(var/datum/S as anything in doomed)
		if(!QDELETED(S))
			ended_with(S, D)
	var/datum/own_table/T = own_table_of(D)
	for(var/var_name in T.ref_vars)
		var/value = D.get_var_by_name(var_name)
		if(isnull(value))
			continue
		var/list/entry = T.entries[var_name]
		if(REL_LISTLIKE(value))
			var/list/L = value
			var/list/members = istype(L, /alist) ? rel_list_members(L) : L.Copy()
			// The list is emptied in one cut (an alist keeps a reference to its object keys even when freed) and required lists keep their identity. Each member is unlinked
			// without scanning or publishing the list it is leaving, with one publish at the end.
			L.Cut()
			if(!D.requires_list_by_name(var_name))
				D.set_var_by_name(var_name, null)
			rel_keys_clear(D, var_name)
			for(var/datum/target as anything in members)
				_rel_detach(D, var_name, target, entry, FALSE)
			own_field_changed(D, var_name)
		else
			_rel_detach(D, var_name, value, entry)

/// z-level release: every relation view naming a turf on `z` is cleared. Returns how many.
/proc/rel_drop_z(z as num) as num
	rel_pending_flush_all() // a turf of the level may be named by rows the init frame has queued
	var/zkey = "[z]"
	var/list/by_turf = GLOB.rel_turf_index[zkey]
	if(!by_turf)
		return 0
	if(GLOB.rel_turf_index)
		GLOB.rel_turf_index -= zkey
	. = 0
	for(var/turf_ref in by_turf)
		var/turf/T = slot_datum(turf_ref)
		if(!isturf(T))
			continue
		. += rel_drop_turf_views(T, by_turf[turf_ref])

/// The views of one turf's reverse index row cleared (rel_drop_z(), rel_drop_turfs_in()). Returns how many.
/proc/rel_drop_turf_views(turf/T, list/index /*: alist(num = num|list(num)) */) as num
	. = 0
	for(var/source_ref in index)
		var/datum/S = slot_datum(source_ref)
		if(!isdatum(S))
			continue
		for(var/name in rel_names_of(index[source_ref]))
			if(!(name in S.vars))
				continue
			var/value = S.get_var_by_name(name)
			if(value == T)
				S.set_var_by_name(name, null)
				own_field_changed(S, name)
				.++
			else if(islist(value))
				var/list/views = value
				if(T in views)
					views -= T
					own_field_changed(S, name)
					.++

/// A backing slot's release (relation_drop_slot()): every relation view naming a turf of level `z` inside the rectangle x1..x2, y1..y2 is
/// cleared and those turfs' rows leave the level's index. Visits only the level's indexed turfs, never the rectangle. Returns how many views.
/proc/rel_drop_turfs_in(z as num, x1 as num, y1 as num, x2 as num, y2 as num) as num
	rel_pending_flush_all() // a turf of the slot may be named by rows the init frame has queued
	var/list/by_turf = GLOB.rel_turf_index["[z]"]
	if(!by_turf)
		return 0
	. = 0
	var/list/dropped /*: list(num) */ = list()
	for(var/turf_ref in by_turf)
		var/turf/T = slot_datum(turf_ref)
		if(!isturf(T) || T.x < x1 || T.x > x2 || T.y < y1 || T.y > y2)
			continue
		dropped += turf_ref
		. += rel_drop_turf_views(T, by_turf[turf_ref])
	for(var/turf_ref in dropped)
		by_turf -= turf_ref

// ---------------------------------------------------------------- replace_with identity

/// The type family a replace_with() successor must belong to for `original`'s identity (handle
/// slot and relation views) to follow it: the original's type cut to its first three path
/// elements (/obj/machinery/door, /obj/item/clothing, /mob/living/carbon). A registry or holder
/// view naming an airlock means "this airlock" as a machine; the door_assembly or steel stack it
/// is torn down into is not one, and would answer procs the holder calls on it with runtimes.
/proc/rel_forward_family(datum/original) /*returns: path*/
	var/list/parts /*: list(text) */ = splittext("[original.type]", "/")
	if(length(parts) > 4)
		parts.Cut(5)
	return text2type(jointext(parts, "/"))

/// TRUE when `successor` is the same kind of thing as `original` (rel_forward_family()).
/proc/rel_forward_compatible(datum/original, datum/successor) as num
	var/family = rel_forward_family(original)
	return !family || istype(successor, family)

/// replace_with(): `successor` takes over `original`'s identity before the original is destroyed.
/// Identity follows only a successor of the same family (rel_forward_compatible()):
/// - its handle slot (old handles resolve to the successor), unless the successor has its own;
/// - every relation view naming the original re-links to the successor;
/// otherwise the original's handle and views end with it, as in any destroy. Always:
/// - its FORWARD_STATE vars: an owned value moves, a relation view re-links, a value is copied.
/proc/rel_forward_identity(datum/original, datum/successor) as null
	if(!original || !successor || original == successor)
		return
	if(!rel_forward_compatible(original, successor))
		if(GLOB.lifecycle_trace_depth)
			log_world("LIFECYCLE_TRACE: [original.type] [ref(original)] replace_with: successor [successor.type] is outside family [rel_forward_family(original)]; handle and views end with the original")
		rel_forward_state(original, successor)
		return
	slot_rebind(original, successor) // old handles resolve to the successor, unless it has its own slot
	for(var/list/pair as anything in rel_sources(original))
		var/datum/S = pair[1]
		var/name = pair[2]
		if(S == original || S == successor || QDELETED(S))
			continue
		var/list/entry = own_table_of(S).entries[name]
		if(!entry)
			continue
		if(entry[OWNE_LIST])
			var/list/keys = rel_keys_list(S, name, original) // a keyed many keeps the successor under the original's keys
			rel_remove(S, name, original)
			if(length(keys))
				for(var/key in keys)
					rel_add(S, name, successor, key)
			else
				rel_add(S, name, successor)
		else if(S.get_var_by_name(name) == original)
			rel_set(S, name, successor)
	rel_forward_state(original, successor)

/// replace_with(): carries `original`'s forward-annotated vars (own/rel/..., forward = TRUE) to
/// `successor` (rel_forward_identity()).
/proc/rel_forward_state(datum/original, datum/successor) as null
	for(var/name in own_table_of(original).forward_vars)
		if(!(name in successor.vars))
			continue
		var/value = original.get_var_by_name(name)
		var/list/entry = own_table_of(original).entries[name]
		switch(entry?[OWNE_KIND])
			if(OWNK_OWN)
				for(var/datum/child as anything in own_values(original, name))
					own_move(child, successor, name)
			if(OWNK_REL)
				var/list/targets = rel_targets(original, name)
				for(var/datum/target as anything in targets.Copy())
					if(REL_LISTLIKE(successor.get_var_by_name(name)) || entry[OWNE_LIST])
						var/list/keys = rel_keys_list(original, name, target)
						if(length(keys))
							for(var/key in keys)
								rel_add(successor, name, target, key)
						else
							rel_add(successor, name, target)
					else
						rel_set(successor, name, target)
			else
				if(islist(value))
					var/list/L = value
					value = L.Copy()
				if(!successor.set_var_by_name(name, value))
					declare_report("views.dm: [successor.type].[name] refused the engine's value: it does not fit the var's declared type")
				own_field_changed(successor, name)

// ---------------------------------------------------------------- keyed auto-linking

/// Target type path (text) -> key value (text) -> list of target slots (slot_of()).
GLOBAL_LIST_EMPTY(rel_key_targets) //: list(text = list(text = list(num)))
/// Target type path (text) -> key value (text) -> flat list (source slot, var name).
GLOBAL_LIST_EMPTY(rel_key_waiters) //: list(text = list(text = list(num|text)))

/// On materialize: index src as a keyed target, and link src's keyed views.
/proc/rel_keyed_materialize(datum/D) as null
	var/key_var = own_table_of(D).keyed_key
	if(key_var && !isnull(D.get_var_by_name(key_var)))
		var/key = "[D.get_var_by_name(key_var)]"
		for(var/path in rel_keyed_type_chain(D.type))
			var/list/by_key = GLOB.rel_key_targets[path]
			if(!by_key)
				by_key = list()
				GLOB.rel_key_targets[path] = by_key
			var/list/refs = by_key[key]
			if(!refs)
				refs = list()
				by_key[key] = refs
			refs |= SLOT(D)
			var/list/waiting = GLOB.rel_key_waiters[path]?[key]
			for(var/i in 1 to length(waiting) step 2)
				var/datum/S = slot_datum(waiting[i])
				if(isdatum(S) && !QDELETED(S))
					rel_keyed_link(S, waiting[i + 1], D)
	var/datum/own_table/T = own_table_of(D)
	for(var/var_name in T.keyed_vars)
		var/list/entry = T.entries[var_name]
		var/list/spec = entry[OWNE_EXTRA]
		var/our_key = D.get_var_by_name(spec[2])
		if(isnull(our_key))
			continue
		var/key = "[our_key]"
		var/path = "[spec[1]]"
		var/list/waiters_by_key = GLOB.rel_key_waiters[path]
		if(!waiters_by_key)
			waiters_by_key = list()
			GLOB.rel_key_waiters[path] = waiters_by_key
		var/list/waiting = waiters_by_key[key]
		if(!waiting)
			waiting = list()
			waiters_by_key[key] = waiting
		waiting += list(SLOT(D), var_name)
		for(var/target_ref in GLOB.rel_key_targets[path]?[key])
			var/datum/target = slot_datum(target_ref)
			if(isdatum(target) && !QDELETED(target))
				rel_keyed_link(D, var_name, target)

/proc/rel_keyed_link(datum/S, var_name as text, datum/target) as null
	var/list/entry = own_table_of(S).entries[var_name]
	if(!entry)
		return
	if(entry[OWNE_LIST])
		rel_add(S, var_name, target)
	else if(isnull(S.get_var_by_name(var_name)))
		rel_set(S, var_name, target)

/// On dematerialize: leave the keyed indexes (views naming D clear when it dies; a view to a
/// dematerialized target is cleared here too, since it left the world).
/proc/rel_keyed_dematerialize(datum/D) as null
	var/key_var = own_table_of(D).keyed_key
	if(key_var && !isnull(D.get_var_by_name(key_var)))
		var/key = "[D.get_var_by_name(key_var)]"
		for(var/path in rel_keyed_type_chain(D.type))
			var/list/refs = GLOB.rel_key_targets[path]?[key]
			refs?.Remove(SLOT_KNOWN(D))
	var/datum/own_table/T = own_table_of(D)
	for(var/var_name in T.keyed_vars)
		var/list/entry = T.entries[var_name]
		var/list/spec = entry[OWNE_EXTRA]
		var/our_key = D.get_var_by_name(spec[2])
		if(isnull(our_key))
			continue
		var/list/waiting = GLOB.rel_key_waiters["[spec[1]]"]?["[our_key]"]
		if(!waiting)
			continue
		var/self_ref = SLOT_KNOWN(D)
		for(var/i = length(waiting) - 1, i >= 1, i -= 2)
			if(waiting[i] == self_ref && waiting[i + 1] == var_name)
				waiting.Cut(i, i + 2)

/// "/obj/machinery/door/blast" -> its path and every ancestor path, as text (cached per type).
/proc/rel_keyed_type_chain(path /*: path */) as /list /*returns: list(path)*/
	var/static/list/chains = list()
	var/list/chain = chains[path]
	if(chain)
		return chain
	chain = list()
	var/current = path
	while(current && current != /datum)
		chain += "[current]"
		current = type_parent_of(current)
	chains[path] = chain
	return chain

/// An id can change at runtime (multitool, construction prompts): set it through keyed_set_id() so
/// the old keyed links drop and the new ones form.
/// Sets D's id var `key_var` to `new_value` and re-links every keyed relation that matches on it,
/// whether D is a keyed source keyed by that var or a keyed target indexed by it.
/proc/keyed_set_id(datum/D, key_var as text, new_value as num|text) as null
	if(!D || D.get_var_by_name(key_var) == new_value)
		return
	var/materialized = isatom(D) && !QDELETED(D)
	if(materialized)
		rel_keyed_dematerialize(D)
	// As a target: sources linked to D through their keyed views drop it.
	if(own_table_of(D).keyed_key == key_var)
		for(var/list/pair as anything in rel_sources(D))
			var/datum/source = pair[1]
			var/list/entry = own_table_of(source).entries[pair[2]]
			if(entry && entry[OWNE_EXTRA])
				rel_remove(source, pair[2], D)
	// As a source: its views keyed by this var drop their targets.
	var/datum/own_table/T = own_table_of(D)
	for(var/var_name in T.keyed_vars)
		var/list/spec = T.entries[var_name][OWNE_EXTRA]
		if(spec[2] == key_var)
			rel_clear(D, var_name)
	if(!D.set_var_by_name(key_var, new_value))
		declare_report("views.dm: [D.type].[key_var] refused the engine's value: it does not fit the var's declared type")
	own_field_changed(D, key_var)
	if(materialized)
		rel_keyed_materialize(D)
