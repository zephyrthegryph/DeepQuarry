#define TANK_DISPENSER_CAPACITY 10

/obj/structure/dispenser
	name = "tank storage unit"
	desc = "A simple yet bulky storage device for gas tanks. Has room for up to ten oxygen tanks, and ten phoron tanks."
	icon = 'icons/obj/objects_vr.dmi'
	icon_state = "dispenser"
	density = TRUE
	anchored = TRUE
	w_class = ITEMSIZE_HUGE
	var/oxygentanks = TANK_DISPENSER_CAPACITY as num
	var/phorontanks = TANK_DISPENSER_CAPACITY as num


/obj/structure/dispenser/oxygen
	phorontanks = 0

/obj/structure/dispenser/phoron
	oxygentanks = 0


/obj/structure/dispenser/proc/appearance_oxygen() as num
	return oxygentanks >= 1 ? min(oxygentanks, 4) : 0

/obj/structure/dispenser/proc/appearance_phoron() as num
	return phorontanks >= 1 ? min(phorontanks, 5) : 0

/// The look (the draw sweep: from its layers).
/obj/structure/dispenser/draw(datum/look/look)
	..()
	switch("[appearance_oxygen()]")
		if("1")
			look.overlay("oxygen-1")
		if("2")
			look.overlay("oxygen-2")
		if("3")
			look.overlay("oxygen-3")
		if("4")
			look.overlay("oxygen-4")
	switch("[appearance_phoron()]")
		if("1")
			look.overlay("phoron-1")
		if("2")
			look.overlay("phoron-2")
		if("3")
			look.overlay("phoron-3")
		if("4")
			look.overlay("phoron-4")
		if("5")
			look.overlay("phoron-5")

MSG_DEF_SELF(dispenser/wrenched, "You wrench %T% into place.")
MSG_DEF_SELF(dispenser/unwrenched, "You lean down and unwrench %T%.")

CAPABILITIES(/obj/structure/dispenser)
	silicon_hand(adjacent = TRUE)
	interface("TankDispenser", state = nameof(GLOB.tgui_physical_state))
	ui_shape(oxygen = int(), phoron = int())
	op("phoron", ui_act("phoron"), then(PROC_REF(ui_act_phoron)))
	op("oxygen", ui_act("oxygen"), then(PROC_REF(ui_act_oxygen)))
	anchor(attached = MSG(dispenser/wrenched), detached = MSG(dispenser/unwrenched))
	op("store", item(/obj/item), stance(I_HELP, I_DISARM, I_GRAB), label("Use"), then(PROC_REF(interaction_item)))
	op("store_harm", item(/obj/item), stance(I_HURT), label("Use"), then(PROC_REF(interaction_item_harm)))
	initial_contents(/obj/item/tank/oxygen, count = nameof(oxygentanks))
	initial_contents(/obj/item/tank/phoron, count = nameof(phorontanks))

/obj/structure/dispenser/ui_data(datum/act/eval/A)
	return list("oxygen" = oxygentanks, "phoron" = phorontanks)

/// Old attackby: store a tank; anything else does not fit.
/obj/structure/dispenser/proc/interaction_item(datum/act/op/A) as num
	return tank_offered(A, FALSE)

/// Combat mode: tanks still go in; anything else is refused without a word.
/obj/structure/dispenser/proc/interaction_item_harm(datum/act/op/A) as num
	return tank_offered(A, TRUE)

/obj/structure/dispenser/proc/tank_offered(datum/act/op/A, harm as num) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/full
	if(istype(I, /obj/item/tank/oxygen) || istype(I, /obj/item/tank/air) || istype(I, /obj/item/tank/anesthetic))
		if(oxygentanks < TANK_DISPENSER_CAPACITY)
			set_oxygentanks(oxygentanks + 1)
		else
			full = TRUE
	else if(istype(I, /obj/item/tank/phoron))
		if(phorontanks < TANK_DISPENSER_CAPACITY)
			set_phorontanks(phorontanks + 1)
		else
			full = TRUE
	else if(!harm)
		to_chat(user, span_notice("[I] does not fit into [src]."))
		return OP_OK
	else
		return OP_OK

	if(full)
		to_chat(user, span_notice("[src] can't hold any more of [I]."))
		return OP_OK

	if(!user.unEquip(I, target = src))
		return OP_OK
	to_chat(user, span_notice("You put [I] in [src]."))
	return OP_OK

#undef TANK_DISPENSER_CAPACITY

/obj/structure/dispenser/proc/ui_act_phoron(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tank/phoron/tank = locate_within(src, /obj/item/tank/phoron)
	if(tank && Adjacent(user))
		user.put_in_hands(tank)
		set_phorontanks(phorontanks - 1)
	. = TRUE
	play_sfx(src, SFX_ITEMS_DROP_GASCAN)

/obj/structure/dispenser/proc/ui_act_oxygen(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tank/tank = null
	for(var/obj/item/tank/T in contents_of(src))
		if(istype(T, /obj/item/tank/oxygen) || istype(T, /obj/item/tank/air) || istype(T, /obj/item/tank/anesthetic))
			tank = T
			break
	if(tank && Adjacent(user))
		user.put_in_hands(tank)
		set_oxygentanks(oxygentanks - 1)
	. = TRUE
	play_sfx(src, SFX_ITEMS_DROP_GASCAN)
