/**
 * Accessors for /mob/var/list/mutations.
 *
 * `mutations` is a lazy list (null until the first add, then kept, empty or not: a TRACKED list) of mutation defines
 * (HULK, HUSK, XRAY, ...). Everything that reads or writes it goes through
 * these procs so a future storage change (e.g. folding mutations into
 * capabilities) only has to touch this file.
 */


/// Returns TRUE if this mob currently has the given mutation.
/mob/proc/has_mutation(mut as num) as num
	return mut && LAZYFIND(mutations, mut) ? TRUE : FALSE

/// Adds a mutation to this mob. Does not deduplicate, matching the previous
/// raw list.Add() behaviour.
/mob/proc/add_mutation(mut as num) as null
	if(!mut)
		return
	add_mutations(mut)
	tracked_changed(src, nameof(mutations)) // a list edited in place: the look and other readers follow it
	update_mutation_immunities(mut)
	PUBLISH_CHANGE(src, MOB_KEY_CONDITIONS)
	if(mut == TK)
		tk_refresh()

/// Removes every occurrence of the given mutation from this mob.
/mob/proc/remove_mutation(mut as num) as null
	if(!mut)
		return
	remove_mutations(mut)
	tracked_changed(src, nameof(mutations))
	update_mutation_immunities(mut)
	PUBLISH_CHANGE(src, MOB_KEY_CONDITIONS)
	if(mut == TK)
		tk_refresh()

/// Returns the number of mutations currently active on this mob.
/mob/proc/mutation_count() as num
	return LAZYLEN(mutations)

/// Returns a copy of the active mutations list (safe to iterate/mutate by the caller).
/// Never returns null -- returns an empty list instead.
/mob/proc/get_mutations() as /list /*returns: list(num)*/
	return mutations ? mutations.Copy() : list()
