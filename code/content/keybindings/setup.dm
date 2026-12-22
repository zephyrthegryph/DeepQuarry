// Set a client's focus to an object and override these procs on that object to let it handle keypresses

/// Called once every server tick
/datum/proc/keyLoop(client/user) as null
	return

/// Set mob's focus. TODO: Decide if required.
/mob/proc/set_focus(datum/new_focus) as null
	if(focus == new_focus)
		return
	client?.reset_movement_keys()
	rel_set(src, nameof(focus), new_focus)

/// Turns a keys bitfield into text showing all bits set
/proc/keys2text(keys) as text
	if(!keys)
		return ""
	var/list/out /*: list(text) */ = list()
	if(keys & NORTH_KEY)
		out += "NORTH"
	if(keys & SOUTH_KEY)
		out += "SOUTH"
	if(keys & EAST_KEY)
		out += "EAST"
	if(keys & WEST_KEY)
		out += "WEST"
	if(keys & W_KEY)
		out += "W"
	if(keys & A_KEY)
		out += "A"
	if(keys & S_KEY)
		out += "S"
	if(keys & D_KEY)
		out += "D"
	if(keys & CTRL_KEY)
		out += "CTRL"
	if(keys & SHIFT_KEY)
		out += "SHIFT"
	if(keys & ALT_KEY)
		out += "ALT"
	return out.Join(" ")
