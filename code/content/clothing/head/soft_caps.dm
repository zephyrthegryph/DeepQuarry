/obj/item/clothing/head/soft
	name = "cargo cap"
	desc = "It's a peaked cap in a tasteless yellow color."
	icon_state = "cargosoft"
	item_state_slots = list(slot_r_hand_str = "cargosoft", slot_l_hand_str = "cargosoft")
	var/flipped = 0 as num
	special_handling = TRUE

/obj/item/clothing/head/soft/dropped(mob/user, equipping as num, slot as text)
	if(equipping)
		return ..()
	set_icon_state(initial(icon_state))
	set_flipped(FALSE)
	..()


CAPABILITIES(/obj/item/clothing/head/soft)
	configure(item_worn(covers = 0))
	configure(item_protection(siemens = 0.9))
	op("flip", in_hand(), label("Flip"), then(PROC_REF(soft_cap_flip_self)))

/// Old attack_self.
/obj/item/clothing/head/soft/proc/soft_cap_flip_self(datum/act/op/A) as num
	var/mob/user = A.actor
	set_flipped(!flipped)
	if(flipped)
		set_icon_state("[icon_state]_flipped")
		to_chat(user, "You flip the hat backwards.")
	else
		set_icon_state(initial(icon_state))
		to_chat(user, "You flip the hat back in normal position.")
	return OP_OK


/obj/item/clothing/head/soft/red
	name = "red cap"
	desc = "It's a baseball hat in a tasteless red color."
	icon_state = "redsoft"
	item_state_slots = list(slot_r_hand_str = "redsoft", slot_l_hand_str = "redsoft")

/obj/item/clothing/head/soft/blue
	name = "blue cap"
	desc = "It's a peaked cap in a tasteless blue color."
	icon_state = "bluesoft"
	item_state_slots = list(slot_r_hand_str = "bluesoft", slot_l_hand_str = "bluesoft")

/obj/item/clothing/head/soft/green
	name = "green cap"
	desc = "It's a peaked cap in a tasteless green color."
	icon_state = "greensoft"
	item_state_slots = list(slot_r_hand_str = "greensoft", slot_l_hand_str = "greensoft")

/obj/item/clothing/head/soft/yellow
	name = "yellow cap"
	desc = "It's a peaked cap in a tasteless yellow color."
	icon_state = "yellowsoft"
	item_state_slots = list(slot_r_hand_str = "yellowsoft", slot_l_hand_str = "yellowsoft")

/obj/item/clothing/head/soft/grey
	name = "grey cap"
	desc = "It's a peaked cap in a tasteful grey color."
	icon_state = "greysoft"
	item_state_slots = list(slot_r_hand_str = "greysoft", slot_l_hand_str = "greysoft")

/obj/item/clothing/head/soft/orange
	name = "orange cap"
	desc = "It's a peaked cap in a tasteless orange color."
	icon_state = "orangesoft"
	item_state_slots = list(slot_r_hand_str = "orangesoft", slot_l_hand_str = "orangesoft")

/obj/item/clothing/head/soft/mime
	name = "white cap"
	desc = "It's a peaked cap in a tasteless white color."
	icon_state = "mimesoft"
	item_state_slots = list(slot_r_hand_str = "mimesoft", slot_l_hand_str = "mimesoft")

/obj/item/clothing/head/soft/purple
	name = "purple cap"
	desc = "It's a peaked cap in a tasteless purple color."
	icon_state = "purplesoft"
	item_state_slots = list(slot_r_hand_str = "purplesoft", slot_l_hand_str = "purplesoft")

/obj/item/clothing/head/soft/rainbow
	name = "rainbow cap"
	desc = "It's a peaked cap in a bright rainbow of colors."
	icon_state = "rainbowsoft"
	item_state_slots = list(slot_r_hand_str = "rainbowsoft", slot_l_hand_str = "rainbowsoft")

/obj/item/clothing/head/soft/sec
	name = "security cap"
	desc = "It's a field cap in tasteful red color."
	icon_state = "secsoft"
	item_state_slots = list(slot_r_hand_str = "secsoft", slot_l_hand_str = "secsoft")

/obj/item/clothing/head/soft/sec/corp
	name = "corporate security cap"
	desc = "It's field cap in corporate colors."
	icon_state = "corpsoft"
	item_state_slots = list(slot_r_hand_str = "corpsoft", slot_l_hand_str = "corpsoft")

/obj/item/clothing/head/soft/black
	name = "black cap"
	desc = "It's a peaked cap in a tasteful black color."
	icon_state = "blacksoft"
	item_state_slots = list(slot_r_hand_str = "blacksoft", slot_l_hand_str = "blacksoft")

/obj/item/clothing/head/soft/mbill
	name = "shipping cap"
	desc = "It's a ballcap bearing the colors of Major Bill's Shipping."
	icon_state = "mbillsoft"
	item_state_slots = list(slot_r_hand_str = "redsoft", slot_l_hand_str = "redsoft")

CAPABILITIES(/obj/item/clothing/head/soft/mbill)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/information/organization/major_bills)))

/obj/item/clothing/head/soft/med
	name = "medical cap"
	desc = "It's a field cap in white, with a blue cross on the front."
	icon_state = "medsoft"
	item_state_slots = list(slot_r_hand_str = "mimesoft", slot_l_hand_str = "mimesoft")

/obj/item/clothing/head/soft/paramed
	name = "paramedic's cap"
	desc = "It's a field cap in dark blue, with a white cross on the front."
	icon_state = "emtsoft"
	item_state_slots = list(slot_r_hand_str = "bluesoft", slot_l_hand_str = "bluesoft")
