/obj/item/clothing/suit/storage
	name = DEVELOPER_WARNING_NAME
	var/obj/item/storage/internal/pockets // owned: the internal storage object that holds the pockets' contents

CAPABILITIES(/obj/item/clothing/suit/storage)
	owns_one(nameof(pockets), starts = /obj/item/storage/internal, starts_set = list("grid_w" = 2, "grid_h" = 1))
	op("suit_pockets_hand", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Suit pockets hand"), then(PROC_REF(suit_pockets_hand)))
	op("suit_pockets_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Suit pockets item"), then(PROC_REF(suit_pockets_item)))


/// Old attack_hand: the pockets get the touch first.
/obj/item/clothing/suit/storage/proc/suit_pockets_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if (pockets.handle_attack_hand(user))
		return OP_DECLINE
	return OP_OK

/obj/item/clothing/suit/storage/mousedrop_input(datum/act/input/A)
	if(pockets.handle_mousedrop(A.actor, A.over))
		return ..(A)

/// Old attackby: the clothing's own item use (the old ..()), then the pockets.
/obj/item/clothing/suit/storage/proc/suit_pockets_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	clothing_accessory_item(A)
	pockets.attackby(W, user)
	return OP_PASS

//Jackets with buttons, used for labcoats, IA jackets, First Responder jackets, and brown jackets.
/obj/item/clothing/suit/storage/toggle
	name = DEVELOPER_WARNING_NAME
	var/open = 0 as num	//0 is closed, 1 is open, -1 means it won't be able to toggle

CAPABILITIES(/obj/item/clothing/suit/storage/toggle)
	configure(item_worn(hides = HIDEHOLSTER))
	op("toggle_toggle_verb", inputs(hand(), menu(button = "Toggle Coat Buttons")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Toggle Coat Buttons"), when(carried()), then(PROC_REF(toggle_toggle_verb)))

/// Old verb "Toggle Coat Buttons".
/obj/item/clothing/suit/storage/toggle/proc/toggle_toggle_verb(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained())
		return 0

	if(open == 1) //Will check whether icon state is currently set to the "open" or "closed" state and switch it around with a message to the user
		open = 0
		set_icon_state(initial(icon_state))
		set_flags_inv(HIDETIE|HIDEHOLSTER)
		to_chat(user, "You button up the coat.")
	else if(open == 0)
		open = 1
		set_icon_state("[icon_state]_open")
		set_flags_inv(HIDEHOLSTER)
		to_chat(user, "You unbutton the coat.")
	else //in case some goofy admin switches icon states around without switching the icon_open or icon_closed
		to_chat(user, "You attempt to button-up the velcro on your [src], before promptly realising how silly you are.")
		return

/obj/item/clothing/suit/storage/hooded/toggle
	name = DEVELOPER_WARNING_NAME
	var/open = 0 as num	//0 is closed, 1 is open, -1 means it won't be able to toggle


CAPABILITIES(/obj/item/clothing/suit/storage/hooded/toggle)
	configure(item_worn(hides = HIDEHOLSTER))
	op("hooded_toggle_toggle_verb", inputs(hand(), menu(button = "Toggle Coat Buttons")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Toggle Coat Buttons"), when(carried()), then(PROC_REF(hooded_toggle_toggle_verb)))

/// Old verb "Toggle Coat Buttons".
/obj/item/clothing/suit/storage/hooded/toggle/proc/hooded_toggle_toggle_verb(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained())
		return 0

	if(open == 1) //Will check whether icon state is currently set to the "open" or "closed" state and switch it around with a message to the user
		set_open(0)
		set_flags_inv(HIDETIE|HIDEHOLSTER)
		to_chat(user, "You button up the coat.")
	else if(open == 0)
		set_open(1)
		set_flags_inv(HIDEHOLSTER)
		to_chat(user, "You unbutton the coat.")
	else //in case some goofy admin switches icon states around without switching the icon_open or icon_closed
		to_chat(user, "You attempt to button-up the velcro on your [src], before promptly realising how silly you are.")
		return
	if(istype(hood,/obj/item/clothing/head/hood/toggleable)) //checks if a hood (which you should use) is attached
		var/obj/item/clothing/head/hood/toggleable/T = hood
		T.set_open(open) //copy the jacket's open state to the hood

/obj/item/clothing/suit/storage/hooded/toggle/look_parts(datum/look/look)
	..()
	look.state("[toggleicon][open ? "_open" : ""][hood_up ? "_t" : ""]")

//New Vest 4 pocket storage and badge toggles, until suit accessories are a thing.
/obj/item/clothing/suit/storage/vest
	var/icon_badge as text|null
	var/icon_nobadge as text|null

CAPABILITIES(/obj/item/clothing/suit/storage/vest)
	configure(atom_rules(armor_spec = "melee=40;bullet=30;laser=30;energy=10;bomb=10"))
	suit_storage(list(POCKET_GENERIC, POCKET_EMERGENCY, POCKET_SECURITY))
	configure(item_worn(covers = CHEST, flags = THICKMATERIAL))
	configure(item_protection(cold_parts = CHEST, min_cold = ARMOR_MIN_COLD_PROTECTION_TEMPERATURE, heat_parts = CHEST, max_heat = ARMOR_MAX_HEAT_PROTECTION_TEMPERATURE, siemens = 0.6))
	op("vest_toggle_verb", inputs(hand(), menu(button = "Adjust Badge")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust Badge"), when(carried()), then(PROC_REF(vest_toggle_verb)))

/// Old verb "Adjust Badge".
/obj/item/clothing/suit/storage/vest/proc/vest_toggle_verb(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.canmove || user.stat || user.restrained())
		return 0

	if(icon_state == icon_badge)
		set_icon_state(icon_nobadge)
		to_chat(user, "You conceal \the [src]'s badge.")
	else if(icon_state == icon_nobadge)
		set_icon_state(icon_badge)
		to_chat(user, "You reveal \the [src]'s badge.")
	else
		to_chat(user, "\The [src] does not have a badge.")
		return

/obj/item/clothing/suit/storage/tailcoat
	name = "victorian tailcoat"
	desc = "A fancy victorian tailcoat."
	icon_state = "tailcoat"

/obj/item/clothing/suit/storage/victcoat
	name = "ladies black victorian coat"
	desc = "A fancy victorian coat."
	icon_state = "ladiesvictoriancoat"

/obj/item/clothing/suit/storage/victcoat/red
	name = "ladies red victorian coat"
	icon_state = "ladiesredvictoriancoat"

CAPABILITIES(/obj/item/clothing/suit/storage/vest/heavy)
	configure(atom_rules(armor_spec = "melee=50;bullet=40;laser=40;energy=25;bomb=25"))
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 0.5)))
	owns_one(nameof(pockets), starts = /obj/item/storage/internal, starts_set = list("grid_w" = 2, "grid_h" = 2)) // four pockets

