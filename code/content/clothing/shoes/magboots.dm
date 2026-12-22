/obj/item/clothing/shoes/magboots
	desc = "Magnetic boots, often used during extravehicular activity to ensure the user remains safely attached to the vehicle. They're large enough to be worn over other footwear."
	name = "magboots"
	icon_state = "magboots0"
	flags = PHORONGUARD
	item_state_slots = list(slot_r_hand_str = "magboots", slot_l_hand_str = "magboots")
	overshoes = 1
	shoes_under_pants = -1	//These things are huge
	var/magpulse = 0 as num
	var/icon_base = "magboots" as text|null
	///The message that gets shown when we enable the magboots.
	var/mag_enable = "You enable the mag-pulse traction system." as text
	///The message that gets shown when we disable the magboots.
	var/mag_disable = "You disable the mag-pulse traction system." as text
	///If the magboots can be removed when enabled or not.
	var/unremovable_when_enabled = FALSE as num
	step_volume_mod = 1.3
	resistance_flags = FIRE_PROOF



/obj/item/clothing/shoes/magboots/action_toggle_state(actiontype /*: path */)
	return magpulse ? TRUE : FALSE

/obj/item/clothing/shoes/magboots/proc/set_slowdown() as null
	set_worn_factor(STAT_ITEM_ENCUMBRANCE, shoes? max(SHOES_SLOWDOWN, shoes.worn_factor(STAT_ITEM_ENCUMBRANCE)): SHOES_SLOWDOWN)	//So you can't put on magboots to make you walk faster.
	if (magpulse)
		set_worn_factor(STAT_ITEM_ENCUMBRANCE, worn_factor(STAT_ITEM_ENCUMBRANCE) + (3))

CAPABILITIES(/obj/item/clothing/shoes/magboots)
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_magboots)))
	configure(item_handling(center_x = 17, center_y = 12, preserve = 1))
	fits_anyone()
	extend(/datum/act/equip, needs(req_overshoe_clearance()))
	configure(item_combat(force = 3))
	configure(item_sounds(drop = SFX_ITEMS_DROP_METALBOOTS, pickup = SFX_ITEMS_PICKUP_TOOLBOX))
	op("magboots_toggle_self", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Toggle"), then(PROC_REF(magboots_toggle_self)))

/// Old attack_self: toggle the magnetic grip, after the shoes' own self-use (the old ..()).
/obj/item/clothing/shoes/magboots/proc/magboots_toggle_self(datum/act/op/A) as null
	var/mob/user = A.actor
	shoes_shake_out_self(A)
	if(magpulse)
		set_item_flags(worn_of(src).flags & (~NOSLIP))
		magpulse = FALSE
		set_slowdown()
		set_force(3)
		if(icon_base) set_icon_state("[icon_base]0")
		to_chat(user, mag_disable)
		if(unremovable_when_enabled)
			set_canremove(TRUE)
	else
		//Checks to ensure if they're unremovable we're actually wearing them when we turn them on.
		if(unremovable_when_enabled)
			if(!ishuman(user))
				return
			var/mob/living/carbon/human/H = user
			if(H.get_equipped_item(SLOT_ID_SHOES) != src)
				to_chat(user, "You will have to put on the [src] before you can do that.")
				return
			set_canremove(FALSE)

		set_item_flags(worn_of(src).flags | (NOSLIP))
		magpulse = TRUE
		set_slowdown()
		set_force(5)
		if(icon_base) set_icon_state("[icon_base]1")
		play_sfx(src, SFX_EFFECTS_MAGNETCLAMP, 0.2, vary = FALSE)
		to_chat(user, mag_enable)
	user.update_mob_action_buttons()



/// Magboots go on over shoes, but not over other overshoes.
/obj/item/clothing/shoes/magboots/proc/overshoe_clearance(datum/act/op/A) as text
	var/mob/living/carbon/human/H = A.wearer
	if(!istype(H) || !istype(H.get_equipped_item(SLOT_ID_SHOES), /obj/item/clothing/shoes))
		return null
	var/obj/item/clothing/shoes/worn = H.get_equipped_item(SLOT_ID_SHOES)
	return worn.overshoes ? "\the [worn] are in the way" : null

/obj/item/clothing/shoes/magboots/equipped(mob/user, slot as text)

	var/mob/living/carbon/human/H = user
	if(slot && slot != SLOT_ID_SHOES)
		return ..()
	set_slowdown()
	rel_set(src, nameof(wearer), H)
	..()

/obj/item/clothing/shoes/magboots/dropped(mob/user, equipping as num, slot as text)
	..()
	rel_clear(src, nameof(wearer))

	var/mob/living/carbon/human/H = user
	if(!ishuman(H))
		return

	//Equipping shoes. If you put it so you can put your shoes somewhere BUT your shoe slot, make sure this shit works.
	if(equipping && (slot == SLOT_ID_SHOES))
		if(H.get_equipped_item(SLOT_ID_SHOES) && H.get_equipped_item(SLOT_ID_SHOES) != src)
			rel_set(src, nameof(shoes), H.get_equipped_item(SLOT_ID_SHOES))
			H.unEquip(shoes, TRUE, src)
			to_chat(user, "You slip \the [src] on over \the [shoes].")
		return

	if(shoes)
		if(!H.equip_to_slot_if_possible(shoes, SLOT_ID_SHOES, FALSE, TRUE, TRUE))
			shoes.forceMove(get_turf(src))
		rel_take(src, nameof(shoes))

/obj/item/clothing/shoes/magboots/examine(mob/user)
	. = ..()
	. += "Its mag-pulse traction system appears to be [worn_of(src).flags & NOSLIP ? "enabled" : "disabled"]."

/obj/item/clothing/shoes/magboots/vox

	desc = "A pair of heavy, jagged armoured foot pieces, seemingly suitable for a velociraptor."
	name = "vox magclaws"
	item_state = "boots-vox"
	icon_state = "boots-vox"
	icon_base = null
	mag_enable = "You dig your claws deeply into the flooring, bracing yourself."
	mag_disable = "You relax your deathgrip on the flooring."
	unremovable_when_enabled = TRUE
	flags = PHORONGUARD




/obj/item/clothing/shoes/magboots/vox/set_slowdown()
	return //voxboots suffer no slowdown penalties!

//In case they somehow come off while enabled.
/obj/item/clothing/shoes/magboots/vox/dropped(mob/user, equipping as num, slot as text)
	..()
	if(magpulse)
		act_message(user, src, MSG_SELF("%T% go limp as they are removed from your feet."), \
			MSG_OTHERS("%T% go limp as they are removed from %U%'s feet."))
		set_item_flags(worn_of(src).flags & (~NOSLIP))
		magpulse = FALSE
		set_canremove(TRUE)

/obj/item/clothing/shoes/magboots/vox/examine(mob/user)
	. = ..()
	if(magpulse)
		. += "It would be hard to take these off without relaxing your grip first." // Theoretically this message should only be seen by the wearer when the claws are equipped.

CAPABILITIES(/obj/item/clothing/shoes/magboots/vox)
	configure(atom_rules(armor_spec = "melee=40;bullet=10;laser=10;energy=20;bomb=20;bio=10;rad=20"))
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_magclaws)))
	fits_as(FIT_VOX)

/proc/req_overshoe_clearance(fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/acceptance_leaf/overshoe_clearance, list()), fails)


/datum/entry/part/req/acceptance_leaf/overshoe_clearance/acceptance_reason(datum/act/op/A)
	var/obj/item/clothing/shoes/magboots/I = A.holder // the equip act runs on the item (admission.md wave 8)
	return I.overshoe_clearance(A)


/datum/entry/part/req/acceptance_leaf/overshoe_clearance/read_keys(datum/act/op/A)
	. = list()
	var/mob/wearing_mob = A.wearer
	if(!istype(wearing_mob, /mob/living/carbon/human))
		return
	var/mob/living/carbon/human/H = wearing_mob
	. += list(list(H, SLOT_OCCUPANCY_KEY))
	var/obj/item/clothing/shoes/worn = H.get_equipped_item(SLOT_ID_SHOES)
	if(istype(worn))
		. += list(list(worn, nameof(worn.overshoes)))
