//You can set duration to 0 to have the items last forever

/datum/spell/targeted/equip_item
	name = "equipment spell"

	var/list/equipped_summons /* assoc list of text ids and paths to spawn */ //: list(text = path)

	var/list/summoned_items /* list of items we summoned and will dispose when the spell runs out */ //: list(/obj/item)

	var/delete_old = 1 as num //if the item previously in the slot is deleted - otherwise, it's dropped

CAPABILITIES(/datum/spell/targeted/equip_item)
	owns_many(nameof(summoned_items))

/datum/spell/targeted/equip_item/cast(list/targets /*: list(/atom) */, mob/user)
	..()
	for(var/mob/living/L in targets)
		for(var/slot_id in equipped_summons)
			var/to_create = LAZYACCESS(equipped_summons, slot_id)
			var/obj/item/new_item = summon_item(to_create)
			var/obj/item/old_item = L.get_equipped_item(slot_id)
			L.equip_to_slot(new_item, slot_id)
			if(old_item)
				L.remove_from_mob(old_item)
				if(delete_old)
					spent(old_item, user)
				else
					old_item.forceMove(L.loc)

			if(duration)
				rel_add(src, nameof(summoned_items), new_item) // the spell made it and disposes of it when the spell runs out

	if(duration)
		after(src, duration, PROC_REF(unsummon_items))

/datum/spell/targeted/equip_item/proc/unsummon_items() as null
	for(var/obj/item/to_remove in summoned_items)
		if(istype(to_remove.loc, /mob))
			var/mob/M = to_remove.loc
			consume(to_remove, M)

/datum/spell/targeted/equip_item/proc/summon_item(newtype /*: path /obj/item */) as /obj/item
	return new newtype
