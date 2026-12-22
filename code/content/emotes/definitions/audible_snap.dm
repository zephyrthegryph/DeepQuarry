/datum/decl/emote/audible/snap
	key = "snap"
	emote_message_1p = "You snap your fingers."
	emote_message_3p = "snaps USER_THEIR fingers."
	emote_message_1p_target = "You snap your fingers at TARGET."
	emote_message_3p_target = "snaps USER_THEIR fingers at TARGET."
	emote_sound = SFX_EFFECTS_FINGERSNAP

/datum/decl/emote/audible/snap/proc/can_snap(atom/user) as num
	if(ishuman(user))
		var/mob/living/carbon/human/H = user
		for(var/limb in list(BP_L_HAND, BP_R_HAND))
			var/obj/item/organ/external/L = H.get_organ(limb)
			if(istype(L) && L.is_usable() && !L.splinted)
				return TRUE
	else if(isanimal(user)) // ition Start
		var/mob/living/simple_mob/S = user
		if(S.has_hands)
			return TRUE
	else if(ispAI(user))
		return TRUE
	else // ition End
		return FALSE

/datum/decl/emote/audible/snap/do_emote(atom/user, extra_params as text)
	if(!can_snap(user))
		to_chat(user, span_warning("You need at least one working hand to snap your fingers."))
		return FALSE
	. = ..()

/datum/decl/emote/audible/snap/do_extra(mob/user)
	. = ..()
	if(has_trait(user, TRAIT_UNLUCKY) && prob(0.1) && ishuman(user)) //1 in a thousand
		var/mob/living/carbon/human/unlucky_human = user
		if(unlucky_human.has_omen() && STATE_GET(unlucky_human, omen, omen_evil)) //Also going to make sure they got the EVIL version.
			act_message(unlucky_human, null, MSG_SELF(span_danger(span_huge("OH GOD YOUR HAND"))), \
				MSG_OTHERS(span_danger("%U% snaps, their hand fading to ash!")), chat_type = MESSAGE_TYPE_WARNING)
			for(var/limb in list(BP_L_HAND, BP_R_HAND))
				var/obj/item/organ/external/L = unlucky_human.get_organ(limb)
				if(istype(L) && L.is_usable() && !L.splinted)
					L.droplimb(TRUE, DROPLIMB_BURN)
				break
