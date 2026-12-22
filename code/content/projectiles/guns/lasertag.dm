/*
 * Handles lasertag attacks. Anything can call this.
 * Target can be a mob or a lasertag vest on the ground.
 * Attacker can be null (if vest_override is set) or a human mob
 * tag_damage is how much damage is dealt to the vest (defaults to 1 if no value given)
 * vest_override allows attacking without wearing a vest (defaults to FALSE)
 * required_vest is a list of what vests are required to have on to do damage
 * allowed_suits are what vests the attack is able to deal damage to. Must be a LIST. If not passed, we assume all suits are valid targets.
 * returns TRUE if damage was (theoretically) dealt. FALSE if not.
 *
*/
/proc/handle_lasertag_attack(target /*: /atom|/mob|/mob/living */, atom/movable/attacker, tag_damage as num, vest_override as num, required_vest /*: path */, list/allowed_suits) as num
	//So, attacker should ALWAYS be true, but there's a problem. The code doesn't actually set 'thrower' which we used for thrown laser knives.
	//Instead of this PR getting massively out of scope and refactoring throwing code, we're just going to have thrown knives do vest override.
	// The attacker is whoever fired (a projectile's firer: a turret too); only a human wears a vest.
	var/mob/living/carbon/human/wearer = null
	if(ishuman(attacker))
		wearer = attacker
	if(vest_override || (wearer && (!required_vest || istype(wearer.get_equipped_item(SLOT_ID_SUIT), required_vest))))
		if(ishuman(target))
			var/mob/living/carbon/human/human_target = target
			if(!allowed_suits) //Wasn't fed a suit. Let's just affect everything.
				allowed_suits = list(/obj/item/clothing/suit/lasertag)
			if(is_type_in_list(human_target.get_equipped_item(SLOT_ID_SUIT), allowed_suits))
				var/obj/item/clothing/suit/lasertag/laser_suit = human_target.get_equipped_item(SLOT_ID_SUIT)
				laser_suit.handle_hit(tag_damage)
				return TRUE
		//We allow allow demonstrations of shooting it while it's on the ground.
		else if(is_type_in_list(target, allowed_suits))
			var/obj/item/clothing/suit/lasertag/laser_suit = target
			laser_suit.handle_hit(tag_damage)
			return TRUE
	if(attacker)
		to_chat(attacker, span_warning("You need to be wearing your laser tag vest to use this!"))
	return FALSE

/obj/item/gun/energy/lasertag
	name = "omni laser tag gun"
	desc = "A laser tag gun that works on all vests!"
	icon = 'icons/obj/gun_toy.dmi'
	item_state = "omnitag"
	item_state = "retro"
	projectile_type = /obj/item/projectile/beam/lasertag/omni
	cell_type = /obj/item/cell/device/weapon/recharge
	battery_lock = 1
	var/required_vest = /obj/item/clothing/suit/lasertag/omni //: path
	///Allows firing without a vest.
	var/vest_override = FALSE as num

/obj/item/gun/energy/lasertag/special_check(mob/living/carbon/human/M)
	if(ishuman(M) && !vest_override)
		if(!istype(M.get_equipped_item(SLOT_ID_SUIT), required_vest))
			to_chat(M, span_warning("You need to be wearing your laser tag vest!"))
			return FALSE
		var/obj/item/clothing/suit/lasertag/tag_vest = M.get_equipped_item(SLOT_ID_SUIT)
		if(tag_vest.lasertag_health <= 0)
			to_chat(M, span_warning("You're out of health!"))
			return FALSE
	return ..()

/obj/item/gun/energy/lasertag/blue
	icon_state = "bluetag"
	item_state = "bluetag"
	projectile_type = /obj/item/projectile/beam/lasertag/blue
	required_vest = /obj/item/clothing/suit/lasertag/bluetag
	fire_delay = 10

/obj/item/gun/energy/lasertag/blue/sub
	name = "Brigader Sidearm"
	desc = "A laser tag replica of the standard issue weapon for the Spacer Union Brigade from the hit series Spacer Trail (Blue Team)."
	icon_state = "bluetwo"
	item_state = "retro"

/obj/item/gun/energy/lasertag/red
	icon_state = "redtag"
	item_state = "redtag"
	projectile_type = /obj/item/projectile/beam/lasertag/red
	required_vest = /obj/item/clothing/suit/lasertag/redtag
	fire_delay = 10

/obj/item/gun/energy/lasertag/red/dom
	name = "Mu'tu'bi sidearm"
	desc = "A laser tag replica of the Mu'tu'bi sidearm from the hit series Spacer Trail (Red Team)."
	icon_state = "redtwo"
	item_state = "retro"

/obj/item/gun/energy/lasertag/omni
	icon_state = "omnitag"
	item_state = "omnitag"
	projectile_type = /obj/item/projectile/beam/lasertag/omni

//The lasertag knives also go here because whatever, go my bullshit explanation.

/obj/item/lasertagknife
	name = "universal laser tag dagger"
	desc = "Rubber knife with a glowing fancy edge. It has no team allegiance!"
	icon = 'icons/obj/weapons.dmi'
	icon_state = "tagknifeomni"
	item_icons = list(slot_l_hand_str = 'icons/mob/items/lefthand_melee.dmi',slot_r_hand_str = 'icons/mob/items/righthand_melee.dmi',)
	item_state_slots = list(slot_r_hand_str = "tagknifeomni", slot_l_hand_str = "tagknifeomni")
	item_state = null
	w_class = ITEMSIZE_SMALL
	///The vest we have to wear to use the knife.
	var/required_vest = /obj/item/clothing/suit/lasertag/omni //: path
	///If we need a vest on ourselves to use it or not.
	var/vest_override = FALSE as num
	///How much damage it does to the lasertag vest. Generally for oneshots.
	var/tag_damage = 5 as num
	///What vests we are allowed to hit with the knife.

CAPABILITIES(/obj/item/lasertagknife)
	configure(item_combat(attack_speed = 1.2 SECONDS, attack_verbs = list("patted", "tapped")))
	configure(item_sounds(hit = TRAIT_NONE, drop = SFX_ITEMS_DROP_KNIFE, pickup = SFX_ITEMS_PICKUP_KNIFE))

TYPE_TABLE_DECLARE(/obj/item/lasertagknife, lasertag_knife_allowed_suits, list(/obj/item/clothing/suit/lasertag/bluetag, /obj/item/clothing/suit/lasertag/redtag, /obj/item/clothing/suit/lasertag/omni))

/obj/item/lasertagknife/blue
	name = "blue laser tag dagger"
	desc = "Rubber knife with a blue glowing fancy edge!"
	icon_state = "tagknifeblue"
	item_state_slots = list(slot_r_hand_str = "tagknifeblue", slot_l_hand_str = "tagknifeblue")
	required_vest = /obj/item/clothing/suit/lasertag/bluetag

TYPE_TABLE(/obj/item/lasertagknife/blue, lasertag_knife_allowed_suits, list(/obj/item/clothing/suit/lasertag/redtag, /obj/item/clothing/suit/lasertag/omni))

/obj/item/lasertagknife/red
	name = "red laser tag dagger"
	desc = "Rubber knife with a red glowing fancy edge!"
	icon_state = "tagknifered"
	item_state_slots = list(slot_r_hand_str = "tagknifered", slot_l_hand_str = "tagknifered")
	required_vest = /obj/item/clothing/suit/lasertag/redtag

TYPE_TABLE(/obj/item/lasertagknife/red, lasertag_knife_allowed_suits, list(/obj/item/clothing/suit/lasertag/bluetag, /obj/item/clothing/suit/lasertag/omni))

//We have to do this if(user) check all over the place because for some reason someone broke thrower code. Thanks.
/obj/item/lasertagknife/attack(mob/living/target, mob/living/user, target_zone as text, attack_modifier as num)
	if(user)
		user.setClickCooldown(user.get_attack_speed(src))
		user.do_attack_animation(target)
	var/success = handle_lasertag_attack(target, user, tag_damage, vest_override, required_vest, TYPE_TABLE_GET(src, lasertag_knife_allowed_suits))

	if(success)
		act_message(target, user, others = span_danger("%U% has been zapped with [src] by %T%!"))
		play_sfx(src, SFX_WEAPONS_EGLOVES)
	else
		act_message(target, user, others = span_danger("%U% has been harmlessly bonked with [src] by %T%!"))
		play_sfx(src, SFX_WEAPONS_PUNCHMISS, 3, extrarange = 0)
	return ITEM_INTERACT_SUCCESS

///go my hack
/obj/item/lasertagknife/throw_impact(atom/hit_atom, datum/thrownthing/throwingdatum)
	if(ismob(hit_atom))
		//So, attacker should ALWAYS be true, but there's a problem. The code doesn't actually set 'thrower' which we used for thrown laser knives.
		//Instead of this PR getting massively out of scope and refactoring throwing code, we're just going to have thrown knives do vest override.
		return handle_lasertag_attack(hit_atom, throwingdatum?.get_thrower(), tag_damage, TRUE, required_vest, TYPE_TABLE_GET(src, lasertag_knife_allowed_suits))
	..()
