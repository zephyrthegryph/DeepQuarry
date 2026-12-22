// The allow and block lists: the characters a player keeps with their rules (the "they are on my allow / block list" condition).
// An entry names one player's character: list("ckey" = the player's ckey, "name" = the character's name when it was added). A
// character is on a list when its player's ckey is the entry's and its name is the entry's (ignoring case), so two players' characters
// of the same name never collide and a renamed character drops off. An entry from before the ckey was kept (a bare name, list("name" = X)
// after the save migration) stays on the list, shown as needing re-adding, and never matches. The ckey never leaves the server: the
// panel shows names only. Each list holds at most PREF_MAX_NAMES. Like the rules, a list is never edited in place: an edit builds a new
// list and writes it.

/// A name as a list stores it: trimmed and cut to the length cap; null when nothing is left.
/proc/pref_name_clean(name as text) as text
	if(!istext(name))
		return null
	var/clean = copytext(trim(name), 1, PREF_NAME_MAX_LENGTH + 1)
	return length(clean) ? clean : null

/// The one name a character is listed by (a body with no character name is on no list).
/proc/pref_name_of(mob/M) as text
	return pref_name_clean(M.real_name)

/// The ckey of the player a body belongs to: the connected client's, else the body's own key (a disconnected body keeps it), else its
/// mind's key while that mind is in this body (the player went elsewhere, a ghost, but the character is still theirs). Null for a body
/// no player owns.
/proc/pref_player_ckey(mob/M) as text
	if(!ismob(M))
		return null
	if(M.client)
		return M.client.ckey
	if(M.ckey)
		return M.ckey
	var/datum/mind/mind = M.mind
	if(mind?.key && mind.current == M)
		return ckey(mind.key)
	return null

/// The entries of one list (PREF_LIST_ALLOW / PREF_LIST_BLOCK), in order (a list the caller must not edit).
/proc/pref_names_of(datum/record/vore_prefs/R, which as text) as /list /*returns: list(list(text = text))*/
	return (which == PREF_LIST_ALLOW ? R.pref_allow_names : R.pref_block_names) || list()

/// Whether an entry is one from before entries held the player's ckey: kept and shown, never matched.
/proc/pref_name_entry_legacy(list/entry) as num
	return !length(entry["ckey"])

/// Whether entry `entry` names the character of the player with ckey `player` called `name`.
/proc/pref_name_entry_is(list/entry, player as text, name as text) as num
	return !pref_name_entry_legacy(entry) && entry["ckey"] == player && lowertext(entry["name"]) == lowertext(name)

/// Whether the character is on the list: its player's ckey and its name are an entry's.
/proc/pref_name_listed(datum/record/vore_prefs/R, which as text, mob/who) as num
	if(!R)
		return FALSE
	var/name = pref_name_of(who)
	var/player = pref_player_ckey(who)
	if(!name || !player)
		return FALSE
	for(var/list/entry as anything in pref_names_of(R, which))
		if(pref_name_entry_is(entry, player, name))
			return TRUE
	return FALSE

/proc/pref_names_write(datum/record/vore_prefs/R, which as text, list/names /*: list(text) */) as null
	record_write(R, which == PREF_LIST_ALLOW ? "pref_allow_names" : "pref_block_names", length(names) ? names : null)

/// A saved list, cleaned: each entry a list("ckey", "name") (a legacy entry has no ckey), no empty or repeated entry, cut to the cap.
/// A bare text entry is dropped here: the save migration (/datum/vore_preferences/patch_version()) turns an old file's names into entries.
/proc/pref_name_list_clean(list/raw) as /list /*returns: list(text)*/
	var/list/names = list()
	var/list/seen /*: list(text = num) */ = list()
	if(!islist(raw))
		return names
	for(var/list/entry in raw)
		var/name = pref_name_clean(entry["name"])
		var/player = istext(entry["ckey"]) ? ckey(entry["ckey"]) : null
		if(!name || length(names) >= PREF_MAX_NAMES)
			continue
		var/seen_key = "[player]|[lowertext(name)]"
		if(seen[seen_key])
			continue
		seen[seen_key] = TRUE
		names += list(length(player) ? list("ckey" = player, "name" = name) : list("name" = name))
	return names

/// Cleans both lists of a freshly loaded record.
/proc/pref_names_sanitize(datum/record/vore_prefs/R) as null
	pref_names_write(R, PREF_LIST_ALLOW, pref_name_list_clean(R.pref_allow_names))
	pref_names_write(R, PREF_LIST_BLOCK, pref_name_list_clean(R.pref_block_names))

/// Old saves (vore save version 4) kept bare names: each becomes a legacy entry, list("name" = X), kept and never matched.
/proc/pref_name_list_migrate(list/raw) as /list /*returns: list(text)*/
	if(!islist(raw))
		return raw
	var/list/out = list()
	for(var/entry in raw)
		out += list(istext(entry) ? list("name" = entry) : entry)
	return out

/// Adds the character `who` (its player's ckey and its name now) to a list. Returns null when done, else why not.
/proc/pref_name_add(mob/owner, which as text, mob/who) as text
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || (which != PREF_LIST_ALLOW && which != PREF_LIST_BLOCK))
		return "unknown list"
	if(!ismob(who))
		return "that character is not here"
	var/name = pref_name_of(who)
	var/player = pref_player_ckey(who)
	if(!name)
		return "they have no name"
	if(!player)
		return "no player plays them"
	var/list/names = pref_names_of(R, which).Copy()
	if(length(names) >= PREF_MAX_NAMES)
		return "the list is full"
	for(var/list/entry as anything in names)
		if(pref_name_entry_is(entry, player, name))
			return "already on the list"
	names += list(list("ckey" = player, "name" = name))
	pref_names_write(R, which, names)
	log_vore("[key_name(owner)] added [key_name(who)] as \"[name]\" to their [which] list")
	return null

/// Removes the entry at `index` (1-based).
/proc/pref_name_remove(mob/owner, which as text, index as num) as text
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || (which != PREF_LIST_ALLOW && which != PREF_LIST_BLOCK))
		return "unknown list"
	var/list/names = pref_names_of(R, which).Copy()
	if(!isnum(index) || index < 1 || index > length(names))
		return "no such name"
	names.Cut(index, index + 1)
	pref_names_write(R, which, names)
	return null

/// A list as the settings panel shows it: the names, each marked when it is a legacy entry that needs re-adding. Never the ckeys.
/proc/pref_names_wire(datum/record/vore_prefs/R, which as text) as /list /*returns: list(list(text = null|num|text))*/
	var/list/wire = list()
	for(var/list/entry as anything in pref_names_of(R, which))
		wire += list(list("name" = entry["name"], "legacy" = pref_name_entry_legacy(entry)))
	return wire
