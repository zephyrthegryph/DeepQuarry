/**
 * Ensure a list of atoms/reagents exists inside this atom
 *
 * Goes throught he list of passed in parts, if they're reagents, adds them to our reagent holder
 * creating the reagent holder if it exists.
 *
 * If the part is a moveable atom and the  previous location of the item was a mob/living,
 * it calls the inventory handler transferItemToLoc for that mob/living and transfers the part
 * to this atom
 *
 * Otherwise it simply forceMoves the atom into this atom
 */
/atom/proc/CheckParts(list/parts_list, datum/xform/R) as null
	if(LAZYLEN(parts_list))
		if(istype(parts_list["reagents"], /datum/reagents))
			var/datum/reagents/RG = parts_list["reagents"]
			if(istype(reagents))
				RG.trans_to_holder(reagents, RG.total_volume)
			else
				rel_set(src, nameof(reagents), RG)
				rel_set(RG, nameof(RG.my_atom), src)
			reagents.conditional_update()

		for(var/atom/movable/M as anything in parts_list["items"])
			if(isliving(M.loc))
				var/mob/living/L = M.loc
				L.unEquip(M, target = src)
			else
				M.forceMove(src)
			PUBLISH(M, atom_used_in_craft, result_ = src)

		var/list/stored_parts = parts_list["reagents"]
		if(LAZYLEN(stored_parts))
			stored_parts.Cut()
		stored_parts = parts_list["items"]
		if(LAZYLEN(stored_parts))
			stored_parts.Cut()
		parts_list.Cut()

/obj/machinery/CheckParts(list/parts_list)
	..()
	RefreshParts()
