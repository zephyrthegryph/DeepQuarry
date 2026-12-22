MATERIAL_MIX(/obj/item/reagent_scanner, list(MAT_STEEL = 30,MAT_GLASS = 20))
/obj/item/reagent_scanner
	name = "reagent scanner"
	desc = "A hand-held reagent scanner which identifies chemical agents."
	icon = 'icons/obj/device.dmi'
	icon_state = "spectrometer"
	item_state = "analyzer"
	w_class = ITEMSIZE_SMALL

	var/details = 0 as num
	var/recent_fail = 0 as num

CAPABILITIES(/obj/item/reagent_scanner)
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_handling(cavity_implantable = FALSE))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 5))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))

/obj/item/reagent_scanner/afterattack(obj/O, mob/living/user, proximity as num)
	if(!proximity || user.stat || !istype(O))
		return
	if(!istype(user))
		return

	if(!isnull(O.reagents))
		if(!O.is_open_container() && !istype(O,/obj/machinery/reagent_refinery) && !istype(O, /obj/item/reagent_containers/pill)) // The idea is that the scanner has to touch the reagents somehow. This is done to prevent cheesing unidentified autoinjectors. Reagent refinery has ports for convenient testing!
			to_chat(user, span_warning("\The [O] is sealed, and cannot be scanned by \the [src] until unsealed."))
			return

		var/dat = ""
		if(O.reagents.reagent_list.len > 0)
			var/one_percent = O.reagents.total_volume / 100
			for (var/datum/reagent/R in O.reagents.reagent_list)
				// Contaminants are reagents: each is a line of its own. The advanced scanner prints the amount and share, the basic one the name.
				dat += "\n \t " + span_notice(details ? "[R.name] [round(R.volume, 0.1)]u: [R.volume / one_percent]%" : "[R]")
			var/mixture = O.reagents.purity_summary()
			if(mixture)
				dat += "\n \t " + span_notice("Mixture: [mixture]")
		if(dat)
			to_chat(user, span_notice("Chemicals found: [dat]"))
		else
			to_chat(user, span_notice("No active chemical agents found in [O]."))
	else
		to_chat(user, span_notice("No significant chemical agents found in [O]."))

	return

/obj/item/reagent_scanner/adv
	name = "advanced reagent scanner"
	icon_state = "adv_spectrometer"
	details = 1
