// Dependency capture for the native operation menu cache.
// Store handles and generations, never retain entities through cache rows.
/proc/op_menu_record_reads(list/pairs)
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
			// A read's rows share most of what they read: one already recorded in this read is not recorded again (its generation is the one it
			// had at the read's first row, which is what the cached rows were made under).
			var/id = istext(key) ? "[SHARED_CACHE_UID(D)]|[key]" : "[SHARED_CACHE_UID(D)]"
			if(deps[id])
				continue
			var/datum/rx_state/S = rx_of(D)
			if(istext(key))
				// Per key: the row is stale only when this key of D is published again (state_changed() bumps a watched key).
				if(!S.menu_keys)
					S.menu_keys = list()
				if(isnull(S.menu_keys[key]))
					S.menu_keys[key] = 0
				deps[id] = list(handle_of(D), S.menu_keys[key], key)
			else
				deps[id] = list(handle_of(D), S.act_gen)
		frame = frame[1]
/// E's `key` changed: a cached Menu row that read it (op_menu_record_reads()) is stale. A var write (state_changed()) and a stat with no var
/// (stat_recompute()) both call it.
/proc/op_menu_key_changed(datum/E, key)
	var/datum/rx_state/menu_state = E.rx
	if(menu_state?.menu_keys && !isnull(menu_state.menu_keys[key]))
		menu_state.menu_keys[key]++

/proc/op_menu_dependencies_valid(list/dependencies)
	for(var/id in dependencies)
		var/list/record = dependencies[id]
		if(length(record) < 2 || !record[1])
			return FALSE
		var/datum/D = handle_get(record[1])
		if(!D || QDELETED(D))
			return FALSE
		var/datum/rx_state/S = rx_of(D)
		if(length(record) >= 3)
			if(S.menu_keys?[record[3]] != record[2])
				return FALSE
		else if(S.act_gen != record[2])
			return FALSE
	return TRUE

/// A Menu row whose decision depends on its holder's whole state beyond its recorded reads (a path through spaces, a state-worded label): the
/// holder's act generation is a dependency of the read.
/proc/op_menu_record_holder(datum/D)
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
		deps["[SHARED_CACHE_UID(D)]"] = list(handle_of(D), S.act_gen)
		frame = frame[1]
