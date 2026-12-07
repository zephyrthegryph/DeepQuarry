// The allow and block lists: character names a player keeps with their rules (the "they are on my allow / block list" condition).
// A name is the character's name as the game shows it; matching ignores case. Each list holds at most PREF_MAX_NAMES. Like the rules,
// a list is never edited in place: an edit builds a new list and writes it.

/// A name as a list stores it: trimmed and cut to the length cap; null when nothing is left.
/proc/pref_name_clean(name)
	if(!istext(name))
		return null
	var/clean = copytext(trim(name), 1, PREF_NAME_MAX_LENGTH + 1)
	return length(clean) ? clean : null

/// The one name a character is listed by (a body with no character name is on no list).
/proc/pref_name_of(mob/M)
	return pref_name_clean(M.real_name)

/// The names of one list (PREF_LIST_ALLOW / PREF_LIST_BLOCK), in order (a list the caller must not edit).
/proc/pref_names_of(datum/record/vore_prefs/R, which)
	return (which == PREF_LIST_ALLOW ? R.pref_allow_names : R.pref_block_names) || list()

/// Whether the character is on the list.
/proc/pref_name_listed(datum/record/vore_prefs/R, which, mob/who)
	if(!R)
		return FALSE
	var/name = pref_name_of(who)
	if(!name)
		return FALSE
	for(var/entry in pref_names_of(R, which))
		if(lowertext(entry) == lowertext(name))
			return TRUE
	return FALSE

/proc/pref_names_write(datum/record/vore_prefs/R, which, list/names)
	record_write(R, which == PREF_LIST_ALLOW ? "pref_allow_names" : "pref_block_names", length(names) ? names : null)

/// A saved or sent list of names, cleaned: no empty or repeated name, cut to the cap.
/proc/pref_name_list_clean(list/raw)
	var/list/names = list()
	var/list/seen = list()
	if(!islist(raw))
		return names
	for(var/entry in raw)
		var/name = pref_name_clean(entry)
		if(!name || seen[lowertext(name)] || length(names) >= PREF_MAX_NAMES)
			continue
		seen[lowertext(name)] = TRUE
		names += name
	return names

/// Cleans both lists of a freshly loaded record.
/proc/pref_names_sanitize(datum/record/vore_prefs/R)
	pref_names_write(R, PREF_LIST_ALLOW, pref_name_list_clean(R.pref_allow_names))
	pref_names_write(R, PREF_LIST_BLOCK, pref_name_list_clean(R.pref_block_names))

/// Adds a character's name to a list. Returns null when done, else why not.
/proc/pref_name_add(mob/owner, which, name)
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || (which != PREF_LIST_ALLOW && which != PREF_LIST_BLOCK))
		return "unknown list"
	var/clean = pref_name_clean(name)
	if(!clean)
		return "not a name"
	var/list/names = pref_names_of(R, which).Copy()
	if(length(names) >= PREF_MAX_NAMES)
		return "the list is full"
	for(var/entry in names)
		if(lowertext(entry) == lowertext(clean))
			return "already on the list"
	names += clean
	pref_names_write(R, which, names)
	return null

/// Removes the name at `index` (1-based).
/proc/pref_name_remove(mob/owner, which, index)
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || (which != PREF_LIST_ALLOW && which != PREF_LIST_BLOCK))
		return "unknown list"
	var/list/names = pref_names_of(R, which).Copy()
	if(!isnum(index) || index < 1 || index > length(names))
		return "no such name"
	names.Cut(index, index + 1)
	pref_names_write(R, which, names)
	return null
