/datum/reagents/proc/vore_trans_to_mob(mob/target, amount = 1 as num, type = CHEM_VORE as num, multiplier = 1 as num, copy = 0 as num, obj/belly/target_belly = null) as num // Transfer after checking into which holder...
	if(!target || !istype(target))
		return

	if(isliving(target))
		if(type == CHEM_VORE)
			if(!istype(target_belly))
				return
			var/datum/reagents/R = target_belly.reagents
			if(!R)
				target_belly.create_reagents(amount)
				R = target_belly.reagents
			return trans_to_holder(R, amount, multiplier, copy)
		if(type == CHEM_INGEST && iscarbon(target))
			var/mob/living/carbon/C = target
			var/datum/reagents/R = C.ingested
			return C.ingest(src, R, amount, multiplier, copy)

	else //Retaining this code as a backup
		var/datum/reagents/R = new /datum/reagents(amount)
		. = trans_to_holder(R, amount, multiplier, copy)
		R.touch_mob(target)

/datum/reagents/proc/vore_trans_to_con(obj/item/reagent_containers/T, amount = 1 as num, multiplier = 1 as num, copy = 0 as num) as num // Transfer after checking into which holder...
	if(!T || !istype(T))
		return

	return trans_to_holder(T.reagents, amount, multiplier, copy)
