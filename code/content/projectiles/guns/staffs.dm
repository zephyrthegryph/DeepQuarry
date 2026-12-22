/obj/item/gun/magic/firestaff/vrwizard
	name = "hardlight staff"
	desc = "A magical staff brimming with energy."
	icon = 'icons/obj/wizard.dmi'
	icon_state = "staffoffire"
	item_state = "staff"
	fire_sound = SFX_WEAPONS_EMITTER
	w_class = ITEMSIZE_HUGE
	checks_antimagic = FALSE
	max_charges = 10
	charges = 0
	recharge_rate = 2
	charge_tick = 0
	can_charge = TRUE

	projectile_type = /obj/item/projectile/energy/homing_bolt/wizard

/obj/item/gun/magic/firestaff/vrwizard/fire/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("It will burn the target along with reducing their bleeding.") + additional_information)

/obj/item/gun/magic/firestaff/vrwizard/fire
	projectile_type = /obj/item/projectile/energy/homing_bolt/wizard/fire
	color = "#FF0000"

/obj/item/gun/magic/firestaff/vrwizard/lighting/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("It will lightly burn targets and open them up to energy based attacks.") + additional_information)

/obj/item/gun/magic/firestaff/vrwizard/lighting
	projectile_type = /obj/item/projectile/energy/homing_bolt/wizard/lighting
	color = "#C1F20B"

/obj/item/gun/magic/firestaff/vrwizard/poison/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("It will heavily poison targets.") + additional_information)

/obj/item/gun/magic/firestaff/vrwizard/poison
	projectile_type = /obj/item/projectile/energy/homing_bolt/wizard/poison
	color = "#003300"

/obj/item/gun/magic/firestaff/vrwizard/frost/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("It will slow down and minorly poison targets.") + additional_information)

/obj/item/gun/magic/firestaff/vrwizard/frost
	projectile_type = /obj/item/projectile/energy/homing_bolt/wizard/frost
	color = "#00CCFF"

/obj/item/gun/magic/firestaff/vrwizard/nuclear/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("A high powered staff that burns through energy quickly but unleashes high energy bolts.") + additional_information)

/obj/item/gun/magic/firestaff/vrwizard/nuclear
	projectile_type = /obj/item/projectile/energy/nuclearblast
	color = "#660066"
