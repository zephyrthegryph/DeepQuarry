/*
 * Contents:
 *		Welding mask
 *		Cakehat
 *		Ushanka
 *		Pumpkin head
 *		Kitty ears
 *		Holiday hats
 *		Crown of Wrath
 *		Warning cone
 */

/*
 * Welding mask
 */
MATERIAL_MIX(/obj/item/clothing/head/welding, list(MAT_STEEL = 3000, MAT_GLASS = 1000))
/obj/item/clothing/head/welding
	name = "welding helmet"
	desc = "A head-mounted face cover designed to protect the wearer completely from space-arc eye."
	icon_state = "welding"
	item_state_slots = list(slot_r_hand_str = "welding", slot_l_hand_str = "welding")
	var/up = 0 as num
	w_class = ITEMSIZE_NORMAL
	var/base_state as text|null
	flash_protection = FLASH_PROTECTION_MAJOR
	tint = TINT_HEAVY
	special_handling = TRUE
	resistance_flags = FIRE_PROOF

CAPABILITIES(/obj/item/clothing/head/welding)
	configure(atom_rules(armor_spec = "melee=10"))
	configure(item_rules(actions_types = list(/datum/action/item_action/flip_welding_mask)))
	configure(item_worn(hides = (HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE), covers = HEAD|FACE|EYES))
	configure(item_protection(siemens = 0.9))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HELM, pickup = SFX_ITEMS_PICKUP_HELM))
	op("welding_mask_flip_self", in_hand(), label("Flip"), then(PROC_REF(welding_mask_flip_self)))
	op("head_welding_toggle_verb", inputs(hand(), menu(button = "Adjust welding mask")), answers(INTENT_TOGGLE), priority(OP_PRIORITY_DEFAULT - 4), label("Adjust welding mask"), when(carried()), then(PROC_REF(head_welding_toggle_verb_op)))

/// The head_welding_toggle_verb op: the verb's effect, as the old resolver ran it.
/obj/item/clothing/head/welding/proc/head_welding_toggle_verb_op(datum/act/op/A) as num
	head_welding_toggle_verb(A.actor, A.held)
	return OP_OK

/// Old attack_self.
/obj/item/clothing/head/welding/proc/welding_mask_flip_self(datum/act/op/A) as null
	var/mob/user = A.actor
	head_welding_toggle_verb(user)

/// Old verb "Adjust welding mask".
/obj/item/clothing/head/welding/proc/head_welding_toggle_verb(mob/user, obj/item/held) as null
	if(!base_state)
		base_state = icon_state

	if(user.canmove && !user.stat && !user.restrained())
		if(src.up)
			src.up = !src.up
			set_body_parts_covered(worn_of(src).covers | ((EYES|FACE)))
			set_flags_inv(worn_of(src).hides | ((HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE)))
			set_icon_state(base_state)
			flash_protection = FLASH_PROTECTION_MAJOR
			tint = initial(tint)
			to_chat(user, "You flip the [src] down to protect your eyes.")
		else
			src.up = !src.up
			set_body_parts_covered(worn_of(src).covers & (~(EYES|FACE)))
			set_flags_inv(worn_of(src).hides & (~(HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE)))
			set_icon_state("[base_state]up")
			flash_protection = FLASH_PROTECTION_NONE
			tint = TINT_NONE
			to_chat(user, "You push the [src] up out of your face.")
		user.update_mob_action_buttons()

/obj/item/clothing/head/welding/demon
	name = "demonic welding helmet"
	desc = "A painted welding helmet, this one has a demonic face on it."
	icon_state = "demonwelding"
	item_state_slots = list(
		slot_l_hand_str = "demonwelding",
		slot_r_hand_str = "demonwelding",
		)

/obj/item/clothing/head/welding/knight
	name = "knightly welding helmet"
	desc = "A painted welding helmet, this one looks like a knights helmet."
	icon_state = "knightwelding"
	item_state_slots = list(
		slot_l_hand_str = "knightwelding",
		slot_r_hand_str = "knightwelding",
		)

/obj/item/clothing/head/welding/fancy
	name = "fancy welding helmet"
	desc = "A painted welding helmet, the black and gold make this one look very fancy."
	icon_state = "fancywelding"
	item_state_slots = list(
		slot_l_hand_str = "fancywelding",
		slot_r_hand_str = "fancywelding",
		)

/obj/item/clothing/head/welding/engie
	name = "engineering welding helmet"
	desc = "A painted welding helmet, this one has been painted the engineering colours."
	icon_state = "engiewelding"
	item_state_slots = list(
		slot_l_hand_str = "engiewelding",
		slot_r_hand_str = "engiewelding",
		)

//Replikant Welding mask

/obj/item/clothing/head/welding/arar
	name = "replikant welding helmet"
	desc = "A protective welding mask designed for repair-technician biosynthetic crew, the visor slits are particularly difficult to see out of."
	icon_state = "ararwelding"
	item_state_slots = list(
		SLOT_ID_LEFT_HAND = "ararwelding",
		SLOT_ID_RIGHT_HAND = "ararwelding",
		)

/*
 * Cakehat
 */
/obj/item/clothing/head/cakehat
	name = "cake-hat"
	desc = "It's tasty looking!"
	icon_state = "cake0"
	special_handling = TRUE

/obj/item/clothing/head/cakehat/var/onfire = FALSE as num

/obj/item/clothing/head/cakehat/proc/cakehat_step(datum/act/timer/A) as null
	var/turf/location = src.loc
	if(istype(location, /mob/))
		var/mob/living/carbon/human/M = location
		if(ishuman(M) && (M.item_is_in_hands(src) || M.get_equipped_item(SLOT_ID_HEAD) == src))
			location = M.loc

	if (istype(location, /turf))
		location.hotspot_expose(700, 1)

CAPABILITIES(/obj/item/clothing/head/cakehat)
	configure(item_worn(covers = HEAD))
	op("cakehat_light_self", in_hand(), label("Light"), then(PROC_REF(cakehat_light_self)))
	every(2 SECONDS, then(PROC_REF(cakehat_step)), when = nameof(onfire))

/// Old attack_self.
/obj/item/clothing/head/cakehat/proc/cakehat_light_self(datum/act/op/A) as null
	set_onfire(!onfire)
	if (onfire)
		set_force(3)
		set_injury_kind(INJURY_BURN)
		set_icon_state("cake1")
	else
		set_force(null)
		set_injury_kind(INJURY_BLUNT)
		set_icon_state("cake0")
	return

/*
 * Ushanka
 */
/obj/item/clothing/head/ushanka
	name = "ushanka"
	desc = "Perfect for those cold winter nights."
	icon_state = "ushankadown"
	special_handling = TRUE

CAPABILITIES(/obj/item/clothing/head/ushanka)
	configure(item_worn(hides = HIDEEARS))
	op("flaps", in_hand(), label("Toggle ear flaps"), then(PROC_REF(ushanka_flaps_self)))

/// Old attack_self.
/obj/item/clothing/head/ushanka/proc/ushanka_flaps_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(src.icon_state == initial(icon_state))
		set_icon_state("[icon_state]up")
		to_chat(user, "You raise the ear flaps on the ushanka.")
	else
		set_icon_state(initial(icon_state))
		to_chat(user, "You lower the ear flaps on the ushanka.")
	return OP_OK


/obj/item/clothing/head/ushanka/black
	icon_state = "blkushankadown"

/obj/item/clothing/head/ushanka/soviet
	name = "soviet ushanka"
	desc = "Perfect for winter in Siberia, da?"
	icon_state = "sovushankadown"

/obj/item/clothing/head/ushanka/hedberg
	name = "\improper Hedberg-Hammarstrom fur hat"
	desc = "An Hedberg-Hammarstrom private security ushanka."
	icon_state = "hedbergushankadown"

/*
 * Pumpkin head
 */
/obj/item/clothing/head/pumpkinhead
	name = "carved pumpkin"
	desc = "A jack o' lantern! Believed to ward off evil spirits."
	icon_state = "hardhat0_pumpkin"//Could stand to be renamed
	light_overlay = "jackolantern"
	w_class = ITEMSIZE_NORMAL

CAPABILITIES(/obj/item/clothing/head/pumpkinhead)
	configure(light_glow(range = 2))
	configure(item_worn(hides = HIDEMASK|HIDEEARS|HIDEEYES|HIDEFACE|BLOCKHAIR, covers = HEAD|FACE|EYES))
	configure(item_sounds(drop = SFX_ITEMS_DROP_HERB, pickup = SFX_ITEMS_PICKUP_HERB))

/*
 * Kitty ears
 */
/obj/item/clothing/head/kitty
	name = "kitty ears"
	desc = "A pair of kitty ears. Meow!"
	icon_state = "kitty"
	item_icons = null

CAPABILITIES(/obj/item/clothing/head/kitty)
	configure(item_worn(covers = 0))
	configure(item_protection(siemens = 1.5))

/obj/item/clothing/head/richard
	name = "chicken mask"
	desc = "You can hear the distant sounds of rhythmic electronica."
	icon_state = "richard"
	item_state_slots = list(slot_r_hand_str = "chickenhead", slot_l_hand_str = "chickenhead")

CAPABILITIES(/obj/item/clothing/head/richard)
	configure(item_worn(covers = HEAD|FACE, hides = BLOCKHAIR))

/obj/item/clothing/head/santa
	name = "santa hat"
	desc = "It's a festive christmas hat, in red!"
	icon_state = "santahatnorm"
	item_state_slots = list(slot_r_hand_str = "santahat", slot_l_hand_str = "santahat")

CAPABILITIES(/obj/item/clothing/head/santa)
	configure(item_worn(covers = 0))

/obj/item/clothing/head/santa/green
	name = "green santa hat"
	desc = "It's a festive christmas hat, in green!"
	icon_state = "santahatgreen"
	item_state_slots = list(slot_r_hand_str = "santahatgreen", slot_l_hand_str = "santahatgreen")

CAPABILITIES(/obj/item/clothing/head/santa/green)
	configure(item_worn(covers = 0))

/*
 * Xenoarch/Surface Loot Hats
 */

// Triggers an effect when the wearer is 'in grave danger'.
// Causes brainloss when it happens.
/obj/item/clothing/head/psy_crown
	name = DEVELOPER_WARNING_NAME
	desc = "A crown-of-thorns with a missing gem."
	var/tension_threshold = 125 as num
	var/cooldown = null as num|null // world.time of when this was last triggered.
	var/cooldown_duration = 3 MINUTES as num // How long the cooldown should be.
	var/flavor_equip = null as text|null // Message displayed to someone who puts this on their head. Drones don't get a message.
	var/flavor_unequip = null as text|null // Ditto, but for taking it off.
	var/flavor_drop = null as text|null // Ditto, but for dropping it.
	var/flavor_activate = null as text|null // Ditto, for but activating.
	var/brainloss_cost = 3 as num // Whenever it activates, inflict this much brainloss on the wearer, as its not good for the mind to wear things that manipulate it.

/// Put on a sentient wearer's head (and not yet dropped): it watches the wearer's tension.
/obj/item/clothing/head/psy_crown/var/crown_worn = FALSE as num
CAPABILITIES(/obj/item/clothing/head/psy_crown)
	every(2 SECONDS, then(PROC_REF(psy_crown_step)), when = nameof(crown_worn))

/obj/item/clothing/head/psy_crown/proc/activate_ability(mob/living/wearer) as null
	COOLDOWN_START(src, cooldown, cooldown_duration)
	if(flavor_activate)
		to_chat(wearer, flavor_activate, type = MESSAGE_TYPE_WARNING)
	to_chat(wearer, span_danger("The inside of your head hurts..."), type = MESSAGE_TYPE_WARNING)
	wearer.injure(INJURY_NEURAL, brainloss_cost, null, src)

/obj/item/clothing/head/psy_crown/equipped(mob/living/carbon/human/user)
	..()
	if(istype(user) && user.get_equipped_item(SLOT_ID_HEAD) == src && user.is_sentient())
		set_crown_worn(TRUE)
		if(flavor_equip)
			to_chat(user, flavor_equip)

/obj/item/clothing/head/psy_crown/dropped(mob/living/carbon/human/user, equipping as num, slot as text)
	if(equipping || loc == user)
		return ..()
	..()
	set_crown_worn(FALSE)
	if(user.is_sentient())
		if(loc == user) // Still inhand.
			if(flavor_unequip)
				to_chat(user, flavor_unequip)
				return
		if(flavor_drop)
			to_chat(user, flavor_drop)

/obj/item/clothing/head/psy_crown/proc/psy_crown_step(datum/act/timer/A) as null
	if(isliving(loc))
		var/mob/living/L = loc
		if(COOLDOWN_FINISHED(src, cooldown) && L.is_sentient() && L.get_tension() >= tension_threshold)
			activate_ability(L)

/obj/item/clothing/head/psy_crown/wrath/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This has a chance to cause the wearer to become extremely angry when in extreme danger.") + additional_information)

/obj/item/clothing/head/psy_crown/wrath
	name = "red crown"
	desc = "A crown-of-thorns set with a red gemstone that seems to glow unnaturally. It feels rather disturbing to touch."
	icon_state = "wrathcrown"
	flavor_equip = span_warning("You feel a bit angrier after putting on this crown.")
	flavor_unequip = span_notice("You feel calmer after removing the crown.")
	flavor_drop = span_notice("You feel much calmer after letting go of the crown.")
	flavor_activate = span_danger("An otherworldly feeling seems to enter your mind, and it ignites your mind in fury!")

/obj/item/clothing/head/psy_crown/wrath/activate_ability(mob/living/wearer)
	..()
	wearer.apply_body_effect(/datum/body_effect/berserk, 30 SECONDS)

/obj/item/clothing/head/psy_crown/gluttony/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This has a chance to cause the wearer to become extremely durable, but hungry when in extreme danger.") + additional_information)

/obj/item/clothing/head/psy_crown/gluttony
	name = "green crown"
	desc = "A crown-of-thorns set with a green gemstone that seems to glow unnaturally. It feels rather disturbing to touch."
	icon_state = "gluttonycrown"
	flavor_equip = span_warning("You feel a bit hungrier after putting on this crown.")
	flavor_unequip = span_notice("You feel sated after removing the crown.")
	flavor_drop = span_notice("You feel much more sated after letting go of the crown.")
	flavor_activate = span_danger("An otherworldly feeling seems to enter your mind, and it drives your mind into gluttony!")

/obj/item/clothing/head/psy_crown/gluttony/activate_ability(mob/living/wearer)
	..()
	wearer.apply_body_effect(/datum/body_effect/gluttonyregeneration, 45 SECONDS)

/obj/item/clothing/head/cone
	name = "warning cone"
	desc = "This cone is trying to warn you of something!"
	icon_state = "cone"
	item_state = "cone"
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/clothing/head/cone)
	configure(atom_rules(armor_spec = "melee=5"))
	configure(movable_motion(throw_range = 5, throw_speed = 2))
	configure(item_worn(covers = HEAD))
	configure(item_thrown(force = 3))
	configure(item_combat(force = 1, attack_verbs = list("warned", "cautioned", "smashed")))
	configure(item_sounds(drop = SFX_ITEMS_DROP_SHOES))

/obj/item/clothing/head/cone
	sprite_sheets = list(
		SPECIES_TESHARI = 'icons/inventory/head/mob_teshari.dmi'
		)
