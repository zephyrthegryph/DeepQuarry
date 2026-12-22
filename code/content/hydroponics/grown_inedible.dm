// **********************
// Other harvested materials from plants (that are not food)
// **********************

/obj/item/grown // Grown weapons
	name = "grown_weapon"
	icon = 'icons/obj/weapons.dmi'
	var/plantname //: text|null
	var/potency = 1 as num //: num


CAPABILITIES(/obj/item/grown)
	setup(PROC_REF(item_grown_setup))
	reagents(50, contents_proc = PROC_REF(seed_contents))
	param(nameof(planttype_at_make), pos = 1)

/// The plant an inedible harvest is made from (its constructor param).
/obj/item/grown/var/planttype_at_make //: text|null

/obj/item/grown/proc/item_grown_setup() as null
	//Handle some post-spawn var stuff.
	if(planttype_at_make)
		plantname = planttype_at_make
		var/datum/seed/S = SSplants.seeds[plantname]
		if(!S || !S.chems)
			return

		potency = num_or_null(S.get_trait(TRAIT_POTENCY))

/// The plant's chemicals at its potency (reagents(contents_from =)), or null for a harvest made from no plant.
/obj/item/grown/proc/seed_contents() as /list /*returns: list(text = num)*/
	var/datum/seed/S = planttype_at_make ? SSplants.seeds[planttype_at_make] : null
	if(!S || !S.chems)
		return
	var/plant_potency = S.get_trait(TRAIT_POTENCY)
	. = list()
	for(var/rid in S.chems)
		var/list/reagent_data /*: list(num) */ = S.chems[rid]
		var/rtotal = reagent_data[1]
		if(reagent_data.len > 1 && plant_potency > 0)
			rtotal += round(plant_potency/reagent_data[2])
		.[rid] = max(1, rtotal)

/obj/item/corncob
	name = "corn cob"
	desc = "A reminder of meals gone by."
	icon = 'icons/obj/trash.dmi'
	icon_state = "corncob"
	flags = NOCONDUCT
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/corncob)
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_thrown(force = 0))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))

/// Old attackby.
/obj/item/corncob/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/surgical/circular_saw) || istype(W, /obj/item/material/knife/machete/hatchet) || istype(W, /obj/item/material/knife))
		to_chat(user, span_notice("You use [W] to fashion a pipe out of the corn cob!"))
		replace_with(src, /obj/item/clothing/mask/smokable/pipe/cobpipe)
		return OP_PASS
	return OP_PASS

/obj/item/bananapeel
	name = "banana peel"
	desc = "A peel from a banana."
	icon = 'icons/obj/items.dmi'
	icon_state = "banana_peel"
	flags = NOCONDUCT
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/bananapeel)
	configure(movable_motion(throw_range = 20, throw_speed = 4))
	configure(item_thrown(force = 0))
