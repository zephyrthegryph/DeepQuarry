
/datum/ai_law
	var/law = "" as text
	var/index = 0 as num

/datum/ai_law/New(law as text, index as num)
	src.law = law
	src.index = index

/datum/ai_law/proc/get_index() as num|text
	return index

/datum/ai_law/ion/get_index()
	return ionnum()

/datum/ai_law/zero/get_index()
	return 0

/datum/ai_laws
	/// The name of the lawset
	var/name = "Unknown Laws" as text
	var/law_header = "Prime Directives" as text
	var/selectable = 0 as num
	var/datum/ai_law/zero/zeroth_law = null
	var/datum/ai_law/zero/zeroth_law_borg = null
	var/list/datum/ai_law/inherent_laws = list() // ALLOW(instance_list): d: per law set; every silicon has inherent laws
	var/list/datum/ai_law/supplied_laws = list() // ALLOW(instance_list): d: per law set, edited through the law procs; one per silicon
	var/list/datum/ai_law/ion/ion_laws = list() // ALLOW(instance_list): d: per law set, edited through the law procs; one per silicon
	/// Derived order of the laws this set owns: a relation list view, rebuilt by sort_laws().
	var/list/datum/ai_law/sorted_laws

	var/state_zeroth = 0 as num
	var/list/state_ion = list() /* ALLOW(instance_list): d: per law set, written through the internal law procs; one per silicon */ //: list(num)
	var/list/state_inherent = list() /* ALLOW(instance_list): d: per law set, written through the internal law procs; one per silicon */ //: list(num)
	var/list/state_supplied = list() /* ALLOW(instance_list): d: per law set, written through get/set_state_internal(); one per silicon */ //: list(num)

CAPABILITIES(/datum/ai_laws)
	ref_many(nameof(sorted_laws))
	owns_one(nameof(zeroth_law), /datum/ai_law/zero)
	owns_one(nameof(zeroth_law_borg), /datum/ai_law/zero)
	owns_many(nameof(inherent_laws), /datum/ai_law)
	owns_many(nameof(ion_laws), /datum/ai_law/ion)
	owns_many(nameof(supplied_laws))

/datum/ai_laws/New()
	..()
	sort_laws()

/* General ai_law functions */
/datum/ai_laws/proc/all_laws() as /list /*returns: list(/datum/ai_law)*/
	sort_laws()
	return sorted_laws || list()

/datum/ai_laws/proc/laws_to_state() as /list /*returns: list(/datum/ai_law)*/
	sort_laws()
	var/list/statements /*: list(/datum/ai_law) */ = new()
	for(var/datum/ai_law/law in sorted_laws)
		if(get_state_law(law))
			statements += law

	return statements

/// Whether the law is one all_laws() lists, read without building the sorted list: the zeroth, an ion law, a supplied law, or an inherent
/// law no supplied law at its position replaces.
/datum/ai_laws/proc/lists_law(datum/ai_law/L) as num
	if(!istype(L))
		return FALSE
	if(L == zeroth_law || (L in ion_laws) || (L in supplied_laws))
		return TRUE
	var/position = inherent_laws.Find(L)
	if(!position)
		return FALSE
	return length(supplied_laws) < position || !istype(supplied_laws[position], /datum/ai_law)

/datum/ai_laws/proc/sort_laws() as null
	if(length(sorted_laws))
		return

	for(var/ion_law in ion_laws)
		rel_add(src, nameof(sorted_laws), ion_law)

	if(zeroth_law)
		rel_add(src, nameof(sorted_laws), zeroth_law)

	var/index = 1
	for(var/datum/ai_law/inherent_law in inherent_laws)
		inherent_law.set_index(index++)
		if(length(supplied_laws) < inherent_law.index || !istype(supplied_laws[inherent_law.index], /datum/ai_law))
			rel_add(src, nameof(sorted_laws), inherent_law)

	for(var/datum/ai_law/AL in supplied_laws)
		if(istype(AL))
			rel_add(src, nameof(sorted_laws), AL)

/datum/ai_laws/proc/sync(mob/living/silicon/S, full_sync = 1 as num) as null
	// Add directly to laws to avoid log-spam
	S.sync_zeroth(zeroth_law, zeroth_law_borg)

	if(full_sync || length(ion_laws))
		S.laws.clear_ion_laws()
	if(full_sync || length(inherent_laws))
		S.laws.clear_inherent_laws()
	if(full_sync || length(supplied_laws))
		S.laws.clear_supplied_laws()

	for (var/datum/ai_law/law in ion_laws)
		S.laws.add_ion_law(law.law)
	for (var/datum/ai_law/law in inherent_laws)
		S.laws.add_inherent_law(law.law)
	for (var/datum/ai_law/law in supplied_laws)
		if(law)
			S.laws.add_supplied_law(law.index, law.law)


/mob/living/silicon/proc/sync_zeroth(datum/ai_law/zeroth_law, datum/ai_law/zeroth_law_borg) as null
	if (!is_malf_or_traitor(src))
		if(zeroth_law_borg)
			laws.set_zeroth_law(zeroth_law_borg.law)
		else if(zeroth_law)
			laws.set_zeroth_law(zeroth_law.law)

/mob/living/silicon/ai/sync_zeroth(datum/ai_law/zeroth_law, datum/ai_law/zeroth_law_borg)
	if(zeroth_law)
		laws.set_zeroth_law(zeroth_law.law, zeroth_law_borg ? zeroth_law_borg.law : null)

/****************
*	Add Laws	*
****************/
/datum/ai_laws/proc/set_zeroth_law(law as text, law_borg = null as text) as null
	if(!law)
		return

	rel_set(src, nameof(zeroth_law), new /datum/ai_law/zero(law))
	if(law_borg) //Making it possible for slaved borgs to see a different law 0 than their AI. --NEO
		rel_set(src, nameof(zeroth_law_borg), new /datum/ai_law/zero(law_borg))
	else
		rel_clear(src, nameof(zeroth_law_borg))
	rel_clear(src, nameof(sorted_laws))

/datum/ai_laws/proc/add_ion_law(law as text) as null
	if(!law)
		return

	for(var/datum/ai_law/AL in ion_laws)
		if(AL.law == law)
			return

	var/new_law = new/datum/ai_law/ion(law)
	rel_add(src, nameof(ion_laws), new_law)
	if(state_ion.len < length(ion_laws))
		state_ion += 1

	rel_clear(src, nameof(sorted_laws))

/datum/ai_laws/proc/add_inherent_law(law as text) as null
	if(!law)
		return

	for(var/datum/ai_law/AL in inherent_laws)
		if(AL.law == law)
			return

	var/new_law = new/datum/ai_law/inherent(law)
	rel_add(src, nameof(inherent_laws), new_law)
	if(state_inherent.len < length(inherent_laws))
		state_inherent += 1

	rel_clear(src, nameof(sorted_laws))

/datum/ai_laws/proc/add_supplied_law(number as num, law as text) as null
	if(!law)
		return

	if(length(supplied_laws) >= number)
		var/datum/ai_law/existing_law = supplied_laws[number]
		if(existing_law && existing_law.law == law)
			return

	if(length(supplied_laws) >= number && supplied_laws[number])
		delete_law(supplied_laws[number])

	if(!islist(supplied_laws))
		supplied_laws = list() // ALLOW(ownership): an empty owned list, padded below
	while (length(src.supplied_laws) < number)
		supplied_laws.Add("") // ALLOW(ownership): empty law slots (not entities); rel_add() would dedup them
		if(state_supplied.len < length(supplied_laws))
			state_supplied += 1

	var/new_law = new/datum/ai_law/supplied(law, number)
	rel_add(src, nameof(supplied_laws), new_law, number)
	if(state_supplied.len < length(supplied_laws))
		state_supplied += 1

	rel_clear(src, nameof(sorted_laws))

/****************
*	Remove Laws	*
*****************/
/datum/ai_laws/proc/delete_law(datum/ai_law/law) as null
	if(istype(law))
		law.delete_law(src)

/datum/ai_law/proc/delete_law(datum/ai_laws/laws) as null

/datum/ai_law/zero/delete_law(datum/ai_laws/laws)
	laws.clear_zeroth_laws()

/datum/ai_law/ion/delete_law(datum/ai_laws/laws)
	laws.internal_delete_law("ion_laws", laws.state_ion, src)

/datum/ai_law/inherent/delete_law(datum/ai_laws/laws)
	laws.internal_delete_law("inherent_laws", laws.state_inherent, src)

/datum/ai_law/supplied/delete_law(datum/ai_laws/laws)
	var/index = laws.supplied_laws.Find(src)
	if(index)
		rel_add(laws, nameof(laws.supplied_laws), "", index)
		laws.state_supplied[index] = 1

/// Deletes `law` from this set's owned law list `var_name`, shifting its state flags down.
/datum/ai_laws/proc/internal_delete_law(var_name as text, list/state /*: list(num) */, datum/ai_law/law) as null
	var/list/laws = get_var_by_name(var_name)
	var/index = laws?.Find(law)
	if(index)
		own_remove(src, var_name, law)
		for(index, index < state.len, index++)
			state[index] = state[index+1]
	rel_clear(src, nameof(sorted_laws))

/****************
*	Clear Laws	*
****************/
/datum/ai_laws/proc/clear_zeroth_laws() as null
	rel_clear(src, nameof(zeroth_law))
	rel_clear(src, nameof(zeroth_law_borg))

/datum/ai_laws/proc/clear_ion_laws() as null
	rel_clear(src, nameof(ion_laws))
	rel_clear(src, nameof(sorted_laws))

/datum/ai_laws/proc/clear_inherent_laws() as null
	rel_clear(src, nameof(inherent_laws))
	rel_clear(src, nameof(sorted_laws))

/datum/ai_laws/proc/clear_supplied_laws() as null
	rel_clear(src, nameof(supplied_laws))
	rel_clear(src, nameof(sorted_laws))

/datum/ai_laws/proc/get_formatted_laws() as text
	sort_laws()
	var/list/law_block /*: list(text) */ = list()
	for(var/datum/ai_law/law in sorted_laws)
		if(law == zeroth_law_borg)
			continue
		if(law == zeroth_law)
			law_block += span_info(span_red("[law.get_index()]. [law.law]"))
		else
			law_block += span_infoplain("[law.get_index()]. [law.law]")
	return examine_block(law_block.Join("\n"))

/datum/ai_laws/proc/show_laws(who) as null
	sort_laws()
	for(var/datum/ai_law/law in sorted_laws)
		if(law == zeroth_law_borg)
			continue
		if(law == zeroth_law)
			to_chat(who, span_info(span_red("[law.get_index()]. [law.law]")))
		else
			to_chat(who, span_infoplain("[law.get_index()]. [law.law]"))

/********************
*	Stating Laws	*
********************/
/********
*	Get	*
********/
/datum/ai_laws/proc/get_state_law(datum/ai_law/law) as num
	return law.get_state_law(src)

/datum/ai_law/proc/get_state_law(datum/ai_laws/laws) as num

/datum/ai_law/zero/get_state_law(datum/ai_laws/laws)
	if(src == laws.zeroth_law)
		return laws.state_zeroth

/datum/ai_law/ion/get_state_law(datum/ai_laws/laws)
	return laws.get_state_internal(laws.ion_laws, laws.state_ion, src)

/datum/ai_law/inherent/get_state_law(datum/ai_laws/laws)
	return laws.get_state_internal(laws.inherent_laws, laws.state_inherent, src)

/datum/ai_law/supplied/get_state_law(datum/ai_laws/laws)
	return laws.get_state_internal(laws.supplied_laws, laws.state_supplied, src)

/datum/ai_laws/proc/get_state_internal(list/datum/ai_law/laws, list/state /*: list(num) */, datum/ai_law/law) as num
	var/index = laws.Find(law)
	if(index)
		return state[index]
	return 0

/********
*	Set	*
********/
/datum/ai_laws/proc/set_state_law(datum/ai_law/law, state as num) as null
	law.set_state_law(src, state)

/datum/ai_law/proc/set_state_law(datum/ai_law/law, state as num) as null

/datum/ai_law/zero/set_state_law(datum/ai_laws/laws, state as num)
	if(src == laws.zeroth_law)
		laws.state_zeroth = state

/datum/ai_law/ion/set_state_law(datum/ai_laws/laws, state as num)
	laws.set_state_law_internal(laws.ion_laws, laws.state_ion, src, state)

/datum/ai_law/inherent/set_state_law(datum/ai_laws/laws, state as num)
	laws.set_state_law_internal(laws.inherent_laws, laws.state_inherent, src, state)

/datum/ai_law/supplied/set_state_law(datum/ai_laws/laws, state as num)
	laws.set_state_law_internal(laws.supplied_laws, laws.state_supplied, src, state)

/datum/ai_laws/proc/set_state_law_internal(list/datum/ai_law/laws, list/state /*: list(num) */, list/datum/ai_law/law, do_state as num) as null
	var/index = laws.Find(law)
	if(index)
		state[index] = do_state



