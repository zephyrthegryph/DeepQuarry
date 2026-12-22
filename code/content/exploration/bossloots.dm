//Acid Rain Boss
/obj/item/melee/jellyfishwhip
	name = "dettached jellyfish tendril"
	desc = "The detatched limb of a titan jellyfish."
	flags = NOCONDUCT | NOBLOODY
	w_class = ITEMSIZE_SMALL
	icon = 'icons/obj/weapons.dmi'
	icon_state = "whip"
	item_state = "chain"

CAPABILITIES(/obj/item/melee/jellyfishwhip)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_combat(sharp = FALSE, edge = FALSE, force = 28, armor_penetration = 50))

/obj/item/melee/jellyfishwhip/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text, attack_modifier as num, stance = I_HURT as text)
	if(stance == I_HURT) //Healy mode
		. = ..()
		target.injure(INJURY_BURN, 10, hit_zone, src)
		user.mend(TREAT_BURN_CARE, 7)
		user.mend(TREAT_TISSUE_REPAIR, 7)
	else if(stance == I_DISARM) //DoT mode
		. = ..()
		target.lingering_poison(1, 2 SECONDS, user)
	else if(stance == I_GRAB) //weaken mode
		. = ..()
		target.apply_body_effect(/datum/body_effect/hivebot_weaken, 20)

/obj/item/cell/slime/jellyfish/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This 'cell' holds a max charge of 10k and self recharges over time.") + additional_information)

/obj/item/cell/slime/jellyfish //Less max charge then slime but faster recharge
	name = "Jellyfish Cell Core"
	desc = "An energezied core of a toxic jellyfish titan."
	maxcharge = 10000
	charge_amount = 1000

//Reworking an old weapon into Tyr melee loot. Old Weapon was the Midnight Blade
//E sword has 30 damage, 50 AP, and 65% projectile block
//Midnightblade has less AP, and less projectile block chance
//In exchange it has special charatisics on melee hits, and higher melee block
/obj/item/melee/energy/tyr_sabre/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Grab attacks weaken the target's healing, Disarm attacks weaken the target's melee potential, \
	and combat-mode attacks have a 2% chance to deal guaranteed massive damage.") + additional_information)

/obj/item/melee/energy/tyr_sabre
	name = "tyrian energy blade"
	desc = "A forgien blade made via techniques of ages old. Gains a diffrent effect base off your stance."
	active_force = 30
	active_armourpen = 30
	projectile_parry_chance = 20
	defend_chance = 20
	lcolor = null
	colorable = FALSE

	icon = 'icons/mob/tribal_gear.dmi'
	icon_state = "sabre"
	item_state = "sabre"

	item_icons = list(
		slot_l_hand_str = 'icons/obj/guns/precursor/lefthand.dmi',
		slot_r_hand_str = 'icons/obj/guns/precursor/righthand.dmi',
		)

CAPABILITIES(/obj/item/melee/energy/tyr_sabre)
	configure(item_worn(slots = SLOT_BELT | SLOT_BACK))

/obj/item/melee/energy/tyr_sabre/apply_hit_effect(mob/living/target, mob/living/user, hit_zone as text, attack_modifier as num, stance = I_HURT as text)
	if(stance == I_GRAB) //Anti-Heal mode
		. = ..()
		if(active)
			target.apply_body_effect(/datum/body_effect/grievous_wounds, 20)
	else if(stance == I_DISARM) //weaken mode
		. = ..()
		if(active)
			target.apply_body_effect(/datum/body_effect/berserk_exhaustion, 3)
	else if(stance == I_HURT) //Tiny Chance to crit
		. = ..()
		if(active && prob(2))
			target.injure(INJURY_CUT, 50, hit_zone, src)
			play_sfx(src, SFX_WEAPONS_BLADE1)

//Mining tool
/obj/item/personal_shield_generator/belt/magnetbelt
	name = "magnet generator belt"
	desc = "A belt that will pull in minerals torwards you."
	generator_hit_cost = 0
	generator_active_cost = 0
	damage_cost = 0
	modifier_type = /datum/body_effect/shield_projection/magnet

/obj/item/personal_shield_generator/belt/fossiltank
	name = "expirmental magnet generator belt"
	desc = "A belt that will pull in minerals torwards you whilst bolstering your defense."
	modifier_type = /datum/body_effect/shield_projection/magnet/defense

//props meant to be scanned/deconstructed by science, obtained via exploration
/obj/item/prop/deconstructable
	name = "strange device"
	desc = "An advanced bit of technolgy, potentially useable by science."
	icon = 'icons/obj/weather_ruins.dmi'
	icon_state = "gigapower_core"
	w_class = ITEMSIZE_SMALL

/obj/item/prop/deconstructable/gigacell
	name = "giga power assembly"

/obj/item/cell/device/weapon/recharge/cult
	name = "occult cell"
	desc = "An alien technology that produces energy seemingly out of nowhere, perhaps from another realm?"
	icon = 'icons/obj/wizard.dmi'
	icon_state = "soulstone2"
	charge = 300
	maxcharge = 300
	charge_amount = 300
	charge_delay = 5
