/datum/antagonist/proc/equip(mob/living/carbon/human/player) as num

	if(!istype(player))
		return 0

	// This could use work.
	if(flags & ANTAG_CLEAR_EQUIPMENT)
		for(var/obj/item/thing in contents_of(player))
			player.drop_from_inventory(thing)
			if(thing.loc != player)
				spent(thing)
	return 1

/datum/antagonist/proc/unequip(mob/living/carbon/human/player) as num
	if(!istype(player))
		return 0
	return 1
