// Dependency capture for the native operation menu cache.
// Store handles and generations, never retain entities through cache rows.
/proc/op_menu_record_reads(list/pairs) as null
	if(!length(pairs))
		return
	var/list/frame = GLOB.op_menu_read_frame
	while(frame)
		if(length(frame) < 3)
			frame.len = 3
		if(!frame[3])
			frame[3] = list()
		var/list/deps = frame[3]
		for(var/list/pair as anything in pairs)
			if(length(pair) != 2)
				continue
			var/datum/D = pair[1]
			if(!D || QDELETED(D))
				frame[2] = TRUE
				continue
			var/key = pair[2]
			// One validation record per entity, even when many distinct keys
			// were read. Slot 2 is optional, independent of the exact keys.
			var/id = "[SHARED_CACHE_UID(D)]"
			var/list/record = deps[id]
			if(!record)
				record = list(handle_of(D), null, list())
				deps[id] = record
			if(!istext(key))
				if(isnull(record[2]))
					record[2] = rx_of(D).act_gen
				continue
			var/list/keys = record[3]
			if(!isnull(keys[key]))
				continue
			var/datum/rx_state/S = rx_of(D)
			if(!S.menu_keys)
				S.menu_keys = list()
			if(isnull(S.menu_keys[key]))
				S.menu_keys[key] = 0
			keys[key] = S.menu_keys[key]
		frame = frame[1]
/// E's `key` changed: a cached Menu row that read it (op_menu_record_reads()) is stale. A var write (state_changed()) and a stat with no var
/// (stat_recompute()) both call it.
/proc/op_menu_key_changed(datum/E, key as text) as null
	var/datum/rx_state/menu_state = E.rx
	if(menu_state?.menu_keys && !isnull(menu_state.menu_keys[key]))
		menu_state.menu_keys[key]++

/proc/op_menu_dependencies_valid(list/dependencies /*: list(text = tuple(num|text, num|null, list(text = num))) */) as num
	for(var/id in dependencies)
		var/list/record = dependencies[id]
		if(length(record) < 3 || !record[1])
			return FALSE
		var/datum/D = handle_get(record[1])
		if(!D || QDELETED(D))
			return FALSE
		var/datum/rx_state/S = rx_of(D)
		if(!isnull(record[2]) && S.act_gen != record[2])
			return FALSE
		var/list/keys = record[3]
		for(var/key in keys)
			if(S.menu_keys?[key] != keys[key])
				return FALSE
	return TRUE

/// A Menu row whose decision depends on its holder's whole state beyond its recorded reads (a path through spaces, a state-worded label): the
/// holder's act generation is a dependency of the read.
/proc/op_menu_record_holder(datum/D) as null
	if(!D || QDELETED(D))
		return
	var/list/frame = GLOB.op_menu_read_frame
	var/datum/rx_state/S = rx_of(D)
	while(frame)
		if(length(frame) < 3)
			frame.len = 3
		if(!frame[3])
			frame[3] = list()
		var/list/deps = frame[3]
		var/id = "[SHARED_CACHE_UID(D)]"
		var/list/record = deps[id]
		if(!record)
			deps[id] = list(handle_of(D), S.act_gen, list())
		else if(isnull(record[2]))
			record[2] = S.act_gen
		frame = frame[1]
