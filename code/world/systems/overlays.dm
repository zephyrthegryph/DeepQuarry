SYSTEM_DEF(overlays)
	name = "Overlay"
	init_stage = INITSTAGE_MAIN
	var/list/stats //: list(path = list(num))

/datum/system/overlays/preinit()
	stats = list()

/// Adds one timed call of an overlay proc to the per-type table the shutdown log renders.
/datum/system/overlays/proc/log_stat(entryname /*: path */, ms as num) as null
	var/list/entry = stats[entryname] || (stats[entryname] = new /list(STAT_ENTRY_LENGTH))
	entry[STAT_ENTRY_TIME] += ms
	var/incr_amount = min(1, 2**round((entry[STAT_ENTRY_COUNT] || 0)/SHORT_REAL_LIMIT))
	if(incr_amount == 1 || prob(100/incr_amount))
		entry[STAT_ENTRY_COUNT] += incr_amount

/datum/system/overlays/on_shutdown()
	WRITE_LOG("[GLOB.log_directory]-overlay.log", render_stats(stats))


/// Converts an overlay list into text for debug printing
/// Of note: overlays aren't actually mutable appearances, they're just appearances
/// Don't have access to that type tho, so this is the best you're gonna get
/proc/overlays2text(list/overlays /*: list(/mutable_appearance) */) as text
	READS_FROM() // debug text of the appearances it is handed, sampled when printed
	var/list/unique_overlays = list()
	// As anything because we're basically doing type coerrsion, rather then actually filtering for mutable apperances
	for(var/mutable_appearance/overlay as anything in overlays)
		var/key = "[overlay.icon]-[overlay.icon_state]-[overlay.dir]"
		unique_overlays[key] += 1
	var/list/output_text /*: list(text) */ = list()
	for(var/key in unique_overlays)
		output_text += "([key]) = [unique_overlays[key]]"
	return output_text.Join("\n")

/proc/iconstate2appearance(icon /*: /icon */, iconstate as text) as /appearance
	var/static/image/stringbro = new()
	stringbro.icon = icon
	stringbro.icon_state = iconstate
	return stringbro.appearance

/proc/icon2appearance(icon /*: /icon */) as /appearance
	var/static/image/iconbro = new()
	iconbro.icon = icon
	return iconbro.appearance

/// `merge_priority` puts the atom's priority overlays (the generic emissive blocker) in the list: an add does it only when the atom has no
/// overlays left (a wipe took the blocker), so the blocker is drawn once, not once more after every redraw.
/atom/proc/build_appearance_list(list/build_overlays /*: list(/image|/mutable_appearance|list(/image|/mutable_appearance)|null) */, merge_priority = TRUE as num) as /list /*returns: list(/image|/mutable_appearance|list(/image|/mutable_appearance)|null)*/
	if (!islist(build_overlays))
		build_overlays = list(build_overlays)
	if(priority_overlays && merge_priority)
		var/list/prio_overlay_temp /*: list(/image|/mutable_appearance|list(/image|/mutable_appearance)|null) */
		if(!islist(priority_overlays))
			prio_overlay_temp = list(priority_overlays)
		else
			var/list/prio /*: list(/image|/mutable_appearance) */ = priority_overlays
			prio_overlay_temp = prio.Copy()
		prio_overlay_temp |= build_overlays
		build_overlays = prio_overlay_temp
	for (var/overlay in build_overlays)
		if(!overlay)
			build_overlays -= overlay
			continue
		if (istext(overlay))
			// This is too expensive to run normally but running it during CI is a good test

			var/index = build_overlays.Find(overlay)
			build_overlays[index] = iconstate2appearance(icon, overlay)
		else if(isicon(overlay))
			var/index = build_overlays.Find(overlay)
			build_overlays[index] = icon2appearance(overlay)
	return build_overlays

/atom/proc/cut_overlays(priority) as null
	STAT_START_STOPWATCH
	if(priority)
		set_priority_overlays(null)
	overlays = null
	if(!priority && priority_overlays) // a wipe keeps the generic blocker: it is drawn once, here, and adds no longer bring it back
		var/list/kept /*: list(/image|/mutable_appearance|list(/image|/mutable_appearance)|null) */ = islist(priority_overlays) ? priority_overlays : list(priority_overlays)
		overlays += build_appearance_list(kept.Copy(), FALSE)
	STAT_STOP_STOPWATCH
	SSoverlays.log_stat(type, STAT_TIME)

/atom/proc/cut_overlay(list/remove_overlays, priority as num) as null
	if(!overlays)
		return
	STAT_START_STOPWATCH
	if(priority)
		if(islist(priority_overlays))
			set_priority_overlays(priority_overlays - remove_overlays)
		else if(priority_overlays && (islist(remove_overlays) ? (priority_overlays in remove_overlays) : priority_overlays == remove_overlays))
			set_priority_overlays(null)
	if(islist(remove_overlays))
		remove_overlays = remove_overlays.Copy() //May not be ideal to copy, but as build_appearance_list modifies lists in place which breaks certain things
	overlays -= build_appearance_list(remove_overlays, FALSE) // cutting a layer never takes the generic blocker with it
	STAT_STOP_STOPWATCH
	SSoverlays.log_stat(type, STAT_TIME)

/atom/proc/add_overlay(list/add_overlays, priority as num) as null
	if(!overlays)
		return
	STAT_START_STOPWATCH
	if(islist(add_overlays))
		if(priority)
			// A lone priority overlay (every movable's emissive blocker) is stored bare
			// rather than in a one-entry list; build_appearance_list() accepts either.
			if(!priority_overlays)
				// Copied: callers pass shared lists (cached overlay sets), and this one is appended to later.
				set_priority_overlays(length(add_overlays) == 1 ? add_overlays[1] : add_overlays.Copy())
			else if(islist(priority_overlays))
				set_priority_overlays(priority_overlays + add_overlays)
			else
				set_priority_overlays(list(priority_overlays) + add_overlays)
		add_overlays = add_overlays.Copy() //May not be ideal to copy, but as build_appearance_list modifies lists in place which breaks certain things
	overlays += build_appearance_list(add_overlays, !length(overlays)) //May not be ideal to copy, but as build_appearance_list modifies lists in place which breaks certain things
	VALIDATE_OVERLAY_LIMIT(src)
	STAT_STOP_STOPWATCH
	SSoverlays.log_stat(type, STAT_TIME)

/atom/proc/copy_overlays(atom/other, cut_old as num) as null //copies overlays from another atom
	if(!other)
		if(cut_old)
			cut_overlays()
		return

	STAT_START_STOPWATCH
	var/list/cached_other = other.overlays.Copy()
	if(cut_old)
		if(cached_other)
			overlays = cached_other
		else
			overlays = null
		VALIDATE_OVERLAY_LIMIT(src)
		STAT_STOP_STOPWATCH
		SSoverlays.log_stat(type, STAT_TIME)
	else if(cached_other)
		overlays += cached_other
		VALIDATE_OVERLAY_LIMIT(src)
		STAT_STOP_STOPWATCH
		SSoverlays.log_stat(type, STAT_TIME)

/// Replaces our overlays with a list another atom's overlays were copied into (`copy_overlays()` for an atom that no longer exists).
/atom/proc/restore_overlays(list/snapshot) as null
	overlays = snapshot ? snapshot.Copy() : null
	VALIDATE_OVERLAY_LIMIT(src)

//TODO: Better solution for these?
/image/proc/add_overlay(x) as null
	overlays |= x

/image/proc/cut_overlay(x) as null
	overlays -= x

/image/proc/cut_overlays(x) as null
	overlays.Cut()

/image/proc/copy_overlays(atom/other, cut_old) as null
	if(!other)
		if(cut_old)
			cut_overlays()
		return

	var/list/cached_other = other.overlays.Copy()
	if(cached_other)
		if(cut_old || !length(overlays))
			overlays = cached_other
		else
			overlays |= cached_other
	else if(cut_old)
		cut_overlays()

// Debug procs

/image
	/// List of overlay "keys" (info about the appearance) -> mutable versions of static appearances
	/// Drawn from the overlays list
	var/list/realized_overlays //: list(text = /mutable_appearance)
	/// List of underlay "keys" (info about the appearance) -> mutable versions of static appearances
	/// Drawn from the underlays list
	var/list/realized_underlays //: list(text = /mutable_appearance)

/// Takes the image's existing overlays, and makes them mutable so they can be properly vv'd in the realized_overlays list
/image/proc/realize_overlays() as null
	realized_overlays = realize_appearance_queue(overlays)
	realized_underlays = realize_appearance_queue(underlays)

/// Takes a list of appearnces, makes them mutable so they can be properly vv'd and inspected
/proc/realize_appearance_queue(list/appearances) as /list /*returns: list(text = /mutable_appearance)*/
	var/list/real_appearances /*: list(text = /mutable_appearance) */ = list()
	var/list/queue = appearances.Copy()
	var/queue_index = 0
	while(queue_index < length(queue))
		queue_index++
		// If it's not a command, we assert that it's an appearance
		var/mutable_appearance/appearance = queue[queue_index]
		if(!appearance) // Who fucking adds nulls to their sublists god you people are the worst
			continue

		var/mutable_appearance/new_appearance = new /mutable_appearance()
		new_appearance.appearance = appearance
		var/key = "[appearance.icon]-[appearance.icon_state]-[appearance.plane]-[appearance.layer]-[appearance.dir]-[appearance.color]"
		var/tmp_key = key
		var/appearance_indx = 1
		while(real_appearances[tmp_key])
			tmp_key = "[key]-[appearance_indx]"
			appearance_indx++

		real_appearances[tmp_key] = new_appearance
		var/add_index = queue_index
		// Now check its children
		for(var/mutable_appearance/child_appearance as anything in appearance.overlays)
			add_index++
			queue.Insert(add_index, child_appearance)
		for(var/mutable_appearance/child_appearance as anything in appearance.underlays)
			add_index++
			queue.Insert(add_index, child_appearance)
	return real_appearances

/// Takes two appearances as args, prints out, logs, and returns a text representation of their differences
/// Including suboverlays
/proc/diff_appearances(mutable_appearance/first, mutable_appearance/second, iter = 0 as num) as num
	var/list/diffs /*: list(text) */ = list()
	var/diff_found = FALSE
	for(var/name in first.vars)
		var/firstv = first.get_var_by_name(name)
		var/secondv = second.get_var_by_name(name)
		if(firstv ~= secondv)
			continue
		if((islist(firstv) || islist(secondv)) && length(firstv) == 0 && length(secondv) == 0)
			continue
		if(name == "vars") // Go away
			continue
		if(name == "overlays")
			first.realize_overlays()
			second.realize_overlays()
			var/overlays_differ = FALSE
			// realized_overlays is keyed (appearance key -> mutable copy): compare the copies in order, not the keys
			for(var/i in 1 to min(length(first.realized_overlays), length(second.realized_overlays)))
				if(diff_appearances(first.realized_overlays[first.realized_overlays[i]], second.realized_overlays[second.realized_overlays[i]], iter + 1))
					overlays_differ = TRUE

			if(!overlays_differ)
				continue

		diff_found = TRUE
		diffs += "Diffs detected at [name]: First ([firstv]), Second ([secondv])"

	var/text = "Depth of: [iter]\n\t[diffs.Join("\n\t")]"
	message_admins(text)
	log_world(text)
	return diff_found

//Legacy, does basically nothing
/atom/proc/ImmediateOverlayUpdate() as null
	if (gc_destroyed)
		if (length(overlays))
			overlays.Cut()
		return
