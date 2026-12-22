/obj/item/clothing/accessory/stethoscope
	name = "stethoscope"
	desc = "An outdated medical apparatus for listening to the sounds of the human body. It also makes you look like you know what you're doing."
	icon_state = "stethoscope"
	slot = ACCESSORY_SLOT_TIE

/obj/item/clothing/accessory/stethoscope/use_on_patient(mob/living/carbon/human/M, mob/living/user, stance = I_HURT as text)
	if(stance != I_HELP) //in case it is ever used as a surgery tool
		return ..()
	attack(M, user, hud_of(user)?.zone_sel?.selecting || BP_TORSO, 1, stance) //default surgery behaviour is just to scan as usual
	return 1

/obj/item/clothing/accessory/stethoscope/attack(mob/living/carbon/human/M, mob/living/user, target_zone as text, attack_modifier as num, stance = I_HURT as text)
	if(!ishuman(M) || !isliving(user) || stance != I_HELP)
		return ..(M, user, target_zone, attack_modifier, stance)
	var/zone = target_zone || BP_TORSO
	var/list/lines = M.stethoscope_observations(zone)
	if(zone == BP_TORSO && !M.is_dead() && !(M.status_flags & FAKEDEATH))
		var/obj/item/organ/selected_organ = M.organ_in(O_HEART)
		if(istype(selected_organ, /obj/item/organ/internal/heart/machine/anomalock))
			var/obj/item/organ/internal/heart/machine/anomalock/device = selected_organ
			if(device.core)
				user.electrocute_act(15, src)
				user.emote("scream")
		for(var/obj/belly/B in M.vore_organs)
			for(var/mob/living/carbon/human/H in B)
				if(H.body.measured_pulse())
					lines |= "A second heartbeat is audible."
		if(nutrition_of(M) > 900)
			lines |= "You hear bubbling in the background."
	act_message(user, src, MSG_SELF("You listen over [M]'s [parse_zone(zone)]. [jointext(lines, " ")]"), MSG_OTHERS("%U% places %T% against [M]'s [parse_zone(zone)] and listens attentively."))
	return ITEM_INTERACT_SUCCESS
