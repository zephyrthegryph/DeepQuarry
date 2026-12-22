// CULT NET
//
// The datum containing all the chunks.

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/visualnet/cult)
/datum/visualnet/cult
	chunk_type = /datum/chunk/cult

/datum/visualnet/cult/proc/provides_vision(mob/living/L) as num
	return L.provides_cult_vision()

/mob/living/proc/provides_cult_vision() as num
	return 1

/mob/living/silicon/provides_cult_vision()
	return 0
