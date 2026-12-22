/obj/item/clothing/head/woodcirclet
	name = "wood circlet"
	desc = "A small wood circlet for making a flower crown."
	icon_state = "woodcirclet"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/head/woodcirclet)
	configure(item_worn(covers = 0))
	op("circlet_add_flower", item(/obj/item/reagent_containers/food/snacks/grown), label("Add flower"), then(PROC_REF(circlet_add_flower)))

/// Old attackby: weave a flower into a crown.
/obj/item/clothing/head/woodcirclet/proc/circlet_add_flower(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	var/obj/item/complete
	if(istype(W, /obj/item/reagent_containers/food/snacks/grown))
		var/obj/item/reagent_containers/food/snacks/grown/G = W
		if(!G.seed())
			return OP_DECLINE
		if(G.seed().kitchen_tag == PLANT_POPPIES)
			to_chat(user, "You attach the poppy to the circlet and create a beautiful flower crown.")
			complete = new /obj/item/clothing/head/poppy_crown(get_turf(user))
		else if(G.seed().kitchen_tag == PLANT_SUNFLOWERS)
			to_chat(user, "You attach the sunflower to the circlet and create a beautiful flower crown.")
			complete = new /obj/item/clothing/head/sunflower_crown(get_turf(user))
		else if(G.seed().kitchen_tag == PLANT_LAVENDER)
			to_chat(user, "You attach the lavender to the circlet and create a beautiful flower crown.")
			complete = new /obj/item/clothing/head/lavender_crown(get_turf(user))
		else if(G.seed().kitchen_tag == PLANT_ROSE)
			to_chat(user, "You attach the rose to the circlet and create a beautiful flower crown.")
			complete = new /obj/item/clothing/head/rose_crown(get_turf(user))
		if(!complete)
			return OP_DECLINE
		user.drop_from_inventory(W)
		user.drop_from_inventory(src)
		consume(W, user)
		consume(src, user)
		user.put_in_hands(complete)
		return TRUE
	return OP_DECLINE

//Flower crowns

/obj/item/clothing/head/sunflower_crown
	name = "sunflower crown"
	desc = "A flower crown weaved with sunflowers."
	icon_state = "sunflower_crown"

CAPABILITIES(/obj/item/clothing/head/sunflower_crown)
	configure(item_worn(covers = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HERB, pickup = SFX_ITEMS_PICKUP_HERB))

/obj/item/clothing/head/lavender_crown
	name = "lavender crown"
	desc = "A flower crown weaved with lavender."
	icon_state = "lavender_crown"

CAPABILITIES(/obj/item/clothing/head/lavender_crown)
	configure(item_worn(covers = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HERB, pickup = SFX_ITEMS_PICKUP_HERB))

/obj/item/clothing/head/poppy_crown
	name = "poppy crown"
	desc = "A flower crown weaved with poppies."
	icon_state = "poppy_crown"

CAPABILITIES(/obj/item/clothing/head/poppy_crown)
	configure(item_worn(covers = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HERB, pickup = SFX_ITEMS_PICKUP_HERB))

/obj/item/clothing/head/rose_crown
	name = "rose crown"
	desc = "A flower crown weaved with roses."
	icon_state = "poppy_crown"

CAPABILITIES(/obj/item/clothing/head/rose_crown)
	configure(item_worn(covers = 0))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HERB, pickup = SFX_ITEMS_PICKUP_HERB))
