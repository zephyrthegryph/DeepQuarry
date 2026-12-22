// This is a set of datums instantiated by SSpersistence.
// They basically just handle loading, processing and saving specific forms
// of persistent data like graffiti and round to round filth.

/// A definition made once by its system at world setup and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/persistent)
/datum/persistent
	var/name = null as text|null
	var/filename as text|null
	var/entries_expire_at as num|null						// Set in rounds, this controls when the item is finally removed permanently regardless if cleaned or not.
	var/entries_decay_at as num|null						// Set in rounds. This controls when item messages start getting scrambled.
	var/entry_decay_weight = 0.5 as num
	var/has_admin_data as num|null

/datum/persistent/New()
	SetFilename()
	..()

/datum/persistent/proc/SetFilename() as null
	if(name)
		filename = "data/persistent/[lowertext(using_map.name)]-[lowertext(name)].json"
	if(!isnull(entries_decay_at) && !isnull(entries_expire_at))
		entries_decay_at = round(entries_expire_at * entries_decay_at)

/// Reads the saved tokens from the file and applies them to the world (called once by SSpersistence).
/datum/persistent/proc/load_saved() as null
	if(fexists(filename))
		var/list/tokens /*: json */ = json_decode(file2text(filename))
		for(var/list/token in tokens)
			if(!CheckTokenSanity(token))
				tokens -= token
		ProcessAndApplyTokens(tokens)

/datum/persistent/proc/GetValidTurf(turf/T, list/token /*: list(text = json) */) as /turf
	if(T && CheckTurfContents(T, token))
		return T

/datum/persistent/proc/CheckTurfContents(turf/T, list/token /*: list(text = json) */) as num
	return TRUE

/datum/persistent/proc/CheckTokenSanity(list/token /*: list(text = json) */) as num
	return ( \
		!isnull(token["x"]) && \
		!isnull(token["y"]) && \
		!isnull(token["z"]) && \
		!isnull(token["age"]) && \
		token["age"] <= entries_expire_at \
	)

// Restores saved data to world
/datum/persistent/proc/CreateEntryInstance(turf/creating, list/token /*: list(text = json) */) as /atom
	return

/datum/persistent/proc/ProcessAndApplyTokens(list/tokens) as /turf

	// If it's old enough we start to trim down any textual information and scramble strings.
	for(var/list/token in tokens)
		if(token["message"] && !isnull(entries_decay_at) && !isnull(entry_decay_weight))
			var/_n =       token["age"]
			var/_message = token["message"]
			if(_n >= entries_decay_at)
				var/decayed_message = ""
				for(var/i = 1 to length(_message))
					var/char = copytext(_message, i, i + 1)
					if(prob(round(_n * entry_decay_weight)))
						if(prob(99))
							decayed_message += pick(".",",","-","'","\\","/","\"",":",";")
					else
						decayed_message += char
				_message = decayed_message
			if(length(_message))
				token["message"] = _message
			else
				return

		var/_z = token["z"]
		if(_z in using_map.persist_levels)
			. = GetValidTurf(locate(token["x"], token["y"], _z), token)
			if(.)
				CreateEntryInstance(., token)

/datum/persistent/proc/IsValidEntry(atom/entry) as num
	if(!istype(entry))
		return FALSE
	if(GetEntryAge(entry) >= entries_expire_at)
		return FALSE
	var/turf/T = get_turf(entry)
	if(!T || !(T.z in using_map.persist_levels) )
		return FALSE
	var/area/A = get_area(T)
	if(!A || (A.flag_check(AREA_FLAG_IS_NOT_PERSISTENT)))
		return FALSE
	return TRUE

/datum/persistent/proc/GetEntryAge(atom/entry) as num
	return 0

/datum/persistent/proc/CompileEntry(atom/entry) as /list /*returns: list(text = json)*/
	var/turf/T = get_turf(entry)
	return list(
		"x" = T.x,
		"y" = T.y,
		"z" = T.z,
		"age" = GetEntryAge(entry)
	)

/datum/persistent/proc/Shutdown() as null
	if(fexists(filename))
		fdel(filename)

	var/list/to_store = list()
	for(var/thing in slot_datums(persistence_tracking_values()[type]))
		if(!IsValidEntry(thing))
			continue
		to_store[++to_store.len] = CompileEntry(thing)

	if(to_store.len)
		to_file(file(filename), json_encode(to_store))

/datum/persistent/proc/RemoveValue(atom/value) as null
	spent(value)

/datum/persistent/proc/GetAdminSummary(mob/user, can_modify as num) as /list /*returns: list(text)*/
	var/list/my_tracks /*: list(/datum) */ = slot_datums(persistence_tracking_values()[type])
	if(!length(my_tracks))
		return

	. = list("<tr><td colspan = 4><b>[capitalize(name)]</b></td></tr>")
	. += "<tr><td colspan = 4><hr></td></tr>"

	for(var/thing in my_tracks)
		var/data = GetAdminDataStringFor(thing, can_modify, user)
		if(!isnull(data))
			. += "<tr>[GetAdminDataStringFor(thing, can_modify, user)]</tr>"
	. += "<tr><td colspan = 4><hr></td></tr>"


/datum/persistent/proc/GetAdminDataStringFor(thing, can_modify as num, mob/user) as text
	if(can_modify)
		. = "<td colspan = 3>[thing]</td><td><a href='byond://?src=[REF(src)];[HrefToken(user)];caller=[REF(user)];remove_entry=[REF(thing)]'>Destroy</a></td>"
	else
		. = "<td colspan = 4>[thing]</td>"

