// Declared lookups bind real argument, registry-identity and result producers.
// Cache/evaluation consumers own their scopes; bindings never retain pooled acts.
GLOBAL_LIST_EMPTY(lookup_read_index) //: list(text = list(/datum/lookup_read_binding))
/// "[REF(producer)]" -> the index keys ("[REF(producer)]|[key]") that have readers: what a producer being destroyed (and a registry asked for its watched keys)
/// reads instead of walking the whole index, which every destroyed object used to pay for.
GLOBAL_LIST_EMPTY(lookup_read_producer_keys) //: list(text = list(text))
GLOBAL_DATUM(lookup_read_scope_frame, /datum/lookup_read_scope)

/datum/proc/generated_lookup_reads(proc_name = null as text) as /list /*returns: list(tuple(/datum, text))*/
	return list()

/datum/proc/generated_lookup_output_reads() as /list /*returns: list(/datum/derived_entry)*/
	return list()

/datum/rx_state
	var/datum/lookup_read_scope/lookup_scope

/datum/lookup_read_scope
	// Set only after a complete pass of the holder's invariant declarations.
	// Bound producers still rebind on change. Scope destruction drops the flag.
	var/static_ready = FALSE as num
	var/list/bindings //: list(/datum/lookup_read_binding)
	var/list/participants //: list(/datum)

CAPABILITIES(/datum/lookup_read_scope)
	owns_many(nameof(bindings), /datum/lookup_read_binding)
	ref_many(nameof(participants), /datum, on_other_deleted = OTHER_DELETE_ME)

/datum/lookup_read_scope/proc/ensure(datum/reader, datum/root, list/spec) as /datum/lookup_read_binding
	READS_FROM()
	var/key = "[handle_text(handle_of(reader))]|[spec["key"]]|[root ? handle_text(handle_of(root)) : "literal"]"
	var/datum/lookup_read_binding/existing = bindings?[key]
	if(existing)
		return existing
	if(OP_PURE_ACTIVE)
		CRASH("lookup [spec["key"]] was not prepared before pure evaluation")
	var/datum/lookup_read_binding/binding = new
	rel_add(src, nameof(bindings), binding, key)
	rel_add(src, nameof(participants), reader)
	if(root)
		rel_add(src, nameof(participants), root)
	binding.bind(reader, root, spec)
	return binding

/proc/lookup_static_scope(datum/holder) as /datum/lookup_read_scope
	READS_FROM()
	var/datum/rx_state/state = rx_of(holder)
	if(!state.lookup_scope)
		if(OP_PURE_ACTIVE)
			CRASH("lookup state of [holder.type] was not prepared before pure evaluation")
		var/datum/lookup_read_scope/scope = new
		rel_set(state, nameof(state.lookup_scope), scope)
	return state.lookup_scope

/// Resolve an explicit context root; never substitute holder for absent actor/target.
/proc/lookup_read_root(datum/holder, datum/act/A, root as text) as /datum
	READS_FROM()
	if(root == "holder")
		return holder
	var/datum/act/action/action = A
	var/datum/act/eval/eval = A
	var/datum/act/notice/notice = A
	switch(root)
		if("actor")
			return istype(action) ? action.actor : (istype(eval) ? eval.actor : null)
		if("target")
			return istype(action) ? action.target : (istype(notice) ? notice.target : null)
		if("held")
			return istype(action) ? action.held_provider() : null
		if("authority")
			var/datum/authority /*: /datum/authority_grant|num */ = istype(action) ? action.authority : (istype(eval) ? eval.authority : null)
			return istype(authority, /datum) ? authority : null
	if(istext(root) && findtext(root, "system:") == 1)
		return stat_system_singleton(copytext(root, 8))
	return null

/// Actual generated keys and their consumer-owned bindings, before cached evaluation.
/proc/lookup_reads_for(datum/holder, proc_name = null as text, datum/act/A = null, datum/lookup_read_scope/scope = null, preparing = FALSE as num) as /list /*returns: list(text)*/
	READS_FROM()
	. = list()
	if(!holder || QDELING(holder))
		return
	var/datum/lookup_read_scope/own_scope = holder.rx?.lookup_scope
	var/complete = preparing && isnull(proc_name)
	var/list/definitions = holder.generated_lookup_reads(proc_name)
	for(var/list/spec as anything in definitions)
		// A read through global state (a GlobalRead) is bound only for a consumer that owns a scope (an open window, a pending op): every instance
		// of a type whose window reads a chain would otherwise bind it from its creation, window or not. A draw's chain (`static`, written by
		// tools/analyze/src/gens/reads.rs only where no link or field is written per tick) is the holder's own: it binds from the holder's attach.
		var/contextual = (spec["global"] && !spec["static"]) || (spec["root"] in list("actor", "target", "held", "authority"))
		if(contextual && !A)
			continue
		if(!contextual)
			if(preparing && own_scope?.static_ready)
				continue
			if(spec["root"] != "holder" && !spec["is_literal"])
				complete = FALSE
			if(!own_scope)
				own_scope = lookup_static_scope(holder)
		var/datum/root = lookup_read_root(holder, A, spec["root"])
		if(!spec["is_literal"] && !root)
			continue
		var/datum/lookup_read_scope/consumer = contextual ? scope : own_scope
		if(!consumer && istype(A, /datum/act/op))
			var/datum/act/op/op = A
			consumer = op.pending?.lookup_scope
		if(!consumer && A)
			consumer = GLOB.lookup_read_scope_frame
		// A one-shot click has no cached contextual result to retain. Static
		// holder/literal dependencies belong to the real holder record instead.
		if(!consumer && contextual)
			continue
		if(!consumer)
			consumer = lookup_static_scope(holder)
		// A synchronous menu prepares the holder's entire declaration table,
		// including global chains for unrelated draws and windows. Bind only
		// the keys requested by actual reads, outside the purity guard.
		var/list/frame = GLOB.op_menu_read_frame
		if(contextual && length(frame) >= 5 && consumer == frame[4] && spec["global"])
			if(preparing)
				continue
			if(OP_PURE_ACTIVE)
				if(length(frame) < 8)
					frame.len = 8
				var/list/requested = frame[8]
				if(!requested)
					requested = list()
					frame[8] = requested
				requested += list(list(holder, root, spec))
				. |= list(spec["key"])
				continue
		consumer.ensure(holder, root, spec)
		if(!preparing)
			. |= list(spec["key"])
	if(complete && own_scope && !own_scope.static_ready)
		own_scope.static_ready = TRUE

/proc/lookup_reads_prepare(datum/holder, datum/act/A = null, datum/lookup_read_scope/scope = null) as null
	READS_FROM()
	if(OP_PURE_ACTIVE)
		return // outer preparation covers transitive callback definitions
	// Without a consumer only the holder's own scope can bind anything.
	if(!scope && !GLOB.lookup_read_scope_frame && holder?.rx?.lookup_scope?.static_ready)
		if(!istype(A, /datum/act/op))
			return
		var/datum/act/op/context = A
		if(!context.pending)
			return
	// Null proc_name prepares every declaration of the holder. The roots
	// are invariant for consecutive menu rows with the same participants.
	// Keep only the last tuple in this synchronous read, never across menus.
	var/list/frame = GLOB.op_menu_read_frame
	if(!scope && length(frame) >= 5 && frame[4] == GLOB.lookup_read_scope_frame && istype(A, /datum/act/op))
		var/datum/act/op/op = A
		if(!op.pending)
			var/list/prior = LAZYACCESS(frame, 7)
			var/atom/movable/held = op.held_provider()
			if(prior && prior[1] == holder && prior[2] == op.actor && prior[3] == op.target && prior[4] == held && prior[5] == op.authority)
				return
			lookup_reads_for(holder, null, A, scope, preparing = TRUE)
			if(length(frame) < 7)
				frame.len = 7
			frame[7] = list(holder, op.actor, op.target, held, op.authority)
			return
	lookup_reads_for(holder, null, A, scope, preparing = TRUE)

/datum/lookup_read_binding
	var/reader_ref //: num|text|null
	var/root_ref //: num|text|null
	var/list/spec //: list(text|num|path)
	var/list/watching //: list(list(null|num|text))
	var/rebinding = FALSE as num

/datum/lookup_read_binding/proc/bind(datum/reader, datum/root, list/definition) as null
	READS_FROM()
	reader_ref = handle_of(reader)
	root_ref = root ? handle_of(root) : null
	spec = definition
	rebind()

/datum/lookup_read_binding/proc/add_read(datum/producer, key as text) as null
	READS_FROM()
	if(!producer || QDELING(producer) || !istext(key))
		return
	var/index_key = "[REF(producer)]|[key]"
	var/list/readers /*: list(/datum/lookup_read_binding) */ = GLOB.lookup_read_index[index_key]
	if(!readers)
		readers = list()
		GLOB.lookup_read_index[index_key] = readers
		var/producer_ref = "[REF(producer)]"
		var/list/producer_keys /*: list(text) */ = GLOB.lookup_read_producer_keys[producer_ref]
		if(!producer_keys)
			producer_keys = list()
			GLOB.lookup_read_producer_keys[producer_ref] = producer_keys
		producer_keys += index_key
	if(src in readers)
		return
	readers += src
	rx_watch_adjust(producer, key, 1)
	var/list/queued_row /*: list(null|num|text) */ = list(handle_of(producer), key, index_key)
	LAZYADD(watching, list(queued_row))

/datum/lookup_read_binding/proc/unbind() as null
	READS_FROM()
	for(var/list/read as anything in watching)
		var/datum/producer = handle_get(read[1])
		if(producer?.rx)
			rx_watch_adjust(producer, read[2], -1)
		var/list/readers = GLOB.lookup_read_index[read[3]]
		readers -= src
		if(!length(readers))
			if(GLOB.lookup_read_index)
				GLOB.lookup_read_index -= read[3]
			var/producer_ref = copytext(read[3], 1, findtext(read[3], "|"))
			var/list/producer_keys /*: list(text) */ = GLOB.lookup_read_producer_keys[producer_ref]
			producer_keys -= read[3]
			if(!length(producer_keys))
				if(GLOB.lookup_read_producer_keys)
					GLOB.lookup_read_producer_keys -= producer_ref
	watching = null

/datum/lookup_read_binding/proc/rebind() as null
	READS_FROM()
	if(rebinding)
		return
	rebinding = TRUE
	unbind()
	var/datum/reader = handle_get(reader_ref)
	if(!reader || QDELING(reader))
		rebinding = FALSE
		return
	if(spec["global"])
		rebind_global()
		rebinding = FALSE
		return
	var/argument = spec["literal"]
	var/resolved = TRUE
	if(!spec["is_literal"])
		var/datum/walk = handle_get(root_ref)
		var/list/path = spec["path"]
		argument = walk
		for(var/name in path)
			if(!walk || QDELING(walk))
				resolved = FALSE
				break // a missing/deleted relation target is followed through its prior live hop
			if(!(name in walk.vars))
				rebinding = FALSE
				CRASH("lookup [spec["key"]] requires actual field [walk.type].[name]; virtual/getter arguments need a typed read descriptor")
			add_read(walk, name)
			argument = walk.get_var_by_name(name)
			walk = isdatum(argument) ? argument : null
	if(!resolved)
		rebinding = FALSE
		return // do not watch an invented null registry identity for an absent relation path
	var/datum/registry = lookup_binding_call(spec["registry"])
	if(registry && !QDELING(registry))
		add_read(registry, lookup_binding_call(spec["identity_key"], argument))
	var/datum/selected = lookup_binding_call(spec["lookup"], argument)
	if(selected && !QDELING(selected))
		add_read(selected, spec["field"])
	rebinding = FALSE

/// A read through a chain rooted at global state (`GLOB.news_network.wanted_issue().backup_author`, written by `analyze gen reads` from the
/// reader's own body: tools/analyze/src/sem/reads.rs GlobalRead). Walks the chain from the global var, watching each var link, what each call link
/// reads on its receiver and, on every datum the chain ends at, the field: a change of any of them republishes the read's key on the reader and
/// walks the chain again (a new wanted issue, a channel added).
/datum/lookup_read_binding/proc/rebind_global() as null
	READS_FROM()
	var/list/at = list(global_var_by_name(spec["global"]))
	for(var/list/step as anything in spec["chain"])
		var/name = step[1]
		var/list/next = list()
		for(var/datum/D as anything in at)
			if(!istype(D) || QDELING(D))
				continue
			var/value
			if(step[2])
				for(var/watched in step[4])
					add_read(D, watched)
				if(!hascall(D, name))
					CRASH("global read [spec["key"]]: [D.type] has no proc [name]()")
				value = lookup_chain_call(D, name) // the generated direct call (reads.dm)
			else
				if(!(name in D.vars))
					CRASH("global read [spec["key"]]: [D.type] has no var [name]")
				add_read(D, name)
				value = D.get_var_by_name(name)
			if(step[3])
				if(islist(value))
					var/list/members = value
					for(var/item in members)
						if(isdatum(item))
							next += item
						else if(istext(item) && isdatum(members[item]))
							next += members[item] // a keyed relation list: key -> member
			else if(isdatum(value))
				next += value
		at = next
		if(!length(at))
			return // the chain ends short (no wanted issue): its links are watched, so a new one rebinds
	for(var/datum/D as anything in at)
		if(!QDELING(D) && (spec["field"] in D.vars))
			add_read(D, spec["field"])

/datum/lookup_read_binding/proc/changed() as null
	READS_FROM()
	var/datum/reader = handle_get(reader_ref)
	if(!reader || QDELING(reader))
		unbind()
		return
	rebind()
	tracked_changed(reader, spec["key"])

/datum/lookup_read_binding/lifecycle_unbind()
	unbind()
	. = ..()

/proc/lookup_reads_published(datum/producer, key as text) as null
	READS_FROM()
	var/list/readers /*: list(/datum/lookup_read_binding) */ = GLOB.lookup_read_index["[REF(producer)]|[key]"]
	for(var/datum/lookup_read_binding/binding as anything in readers?.Copy())
		binding.changed()

/proc/lookup_reads_source_gone(datum/producer) as null
	READS_FROM()
	var/list/all_bindings /*: list(/datum/lookup_read_binding) */
	for(var/key in GLOB.lookup_read_producer_keys?["[REF(producer)]"]) // null before the globals exist: objects are destroyed during early boot
		for(var/datum/lookup_read_binding/binding as anything in GLOB.lookup_read_index[key])
			LAZYOR(all_bindings, binding)
	for(var/datum/lookup_read_binding/binding as anything in all_bindings)
		binding.changed()

/proc/op_menu_cache_clear() as null
	READS_FROM()
	for(var/key in GLOB.op_menu_cache)
		var/list/entry = GLOB.op_menu_cache[key]
		var/datum/lookup_read_scope/scope = length(entry) >= 4 ? entry[4] : null
		if(scope && !QDELETED(scope))
			lifeform_end(scope, END_SCOPE)
	GLOB.op_menu_cache.Cut()

/proc/lookup_read_declared(datum/holder, key) as num
	READS_FROM()
	for(var/list/spec as anything in holder.generated_lookup_reads())
		if(spec["key"] == key)
			return TRUE
	return FALSE

/// Exact keys with live bound-read consumers on this registry. This is framework
/// demand metadata for a system's write step, not a requirement's state dependency.
/proc/lookup_registry_watched_keys(datum/registry) as /list /*returns: list(text)*/
	READS_FROM()
	. = list()
	if(!registry || QDELING(registry))
		return
	var/prefix = "[REF(registry)]|"
	for(var/index_key in GLOB.lookup_read_producer_keys?["[REF(registry)]"])
		if(length(GLOB.lookup_read_index[index_key]))
			. |= list(copytext(index_key, length(prefix) + 1))
