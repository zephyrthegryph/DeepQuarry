// checks for when items are consumed by trash/ore eater
/obj/item/proc/on_trash_eaten(mob/living/user) as num
	SHOULD_CALL_PARENT(TRUE)

	if(is_type_in_list(src, GLOB.item_vore_blacklist) && !living_rules_of(user).adminbus_trash) //If someone has adminbus, they can eat whatever they want.
		to_chat(user, span_warning("You are not allowed to eat this."))
		return FALSE
	if(!STATE_PEEK(src, item_misc, trash_eatable)) //OOC pref. This /IS/ respected, even if adminbus_trash is enabled
		to_chat(user, span_warning("You can't eat that so casually!"))
		return FALSE
	if(item_hidden_uplink(src))
		to_chat(user, span_warning("You really should not be eating this."))
		message_admins("[key_name(user)] has attempted to ingest an uplink item. ([user ? ADMIN_JMP(user) : "null"])")
		return FALSE

	return TRUE

/// Override this for post-swallow messages. Returns true if trash eating messages are allowed
/obj/proc/after_trash_eaten(mob/living/user) as num
	SHOULD_CALL_PARENT(TRUE)
	return TRUE

/obj/item/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of garbage. Delicious."))

// PAI
/obj/item/paicard/on_trash_eaten(mob/living/user)
	if(!..())
		return FALSE
	var/mob/living/silicon/pai/pocketpal = pai
	if(pocketpal && !pref_allowed(pocketpal, user, PREF_DEVOUR, PREF_ROLE_PREY))
		to_chat(user, span_warning(PREF_REFUSAL))
		return FALSE
	return TRUE

/obj/item/paicard/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the sweet flavor of digital friendship."))
	if(pai && pai.client && isbelly(loc))
		var/obj/belly/B = loc
		to_chat(pai, span_boldnotice("[B.desc]"))

// Book
/obj/item/book/on_trash_eaten(mob/living/user)
	if(!..())
		return FALSE
	if(carved)
		to_chat(user, span_warning("\The [src] is not worth eating without the filling."))
		return FALSE
	return TRUE

/obj/item/book/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the dry flavor of knowledge."))

// PDA
/// The ten-second threat is over: down it goes.
/obj/item/proc/threat_eaten(datum/act/op/A) as num
	var/mob/living/user = A.actor
	act_message(user, src, others = span_warning("%U% successfully makes %T% disappear!"))
	user.swallow_trash(src)
	return OP_OK

/obj/item/pda/proc/eat_risk_confirmed(datum/act/request/A) as null
	if(!A.answer || !A.answer.value)
		return
	var/mob/living/user = A.request.answerer
	perform_op(user, src, "threaten_eat", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)

/obj/item/pda/on_trash_eaten(mob/living/user)
	if(!..())
		return FALSE
	if(owner)
		var/watching = FALSE
		for(var/mob/living/carbon/human/H in exterior_seen(user))
			if(H.real_name == owner && H.client)
				watching = TRUE
				break
		if(!watching)
			return FALSE
		else
			act_message(user, src, others = span_warning("%U% is threatening to make %T% disappear!"))
			if(id)
				open_request(src, /datum/prompt/yes_no, PROC_REF(eat_risk_confirmed), answerer = user, title = "Confirmation", question = "The PDA you're holding contains a vulnerable ID card. Will you risk it?", yes_text = "Definitely", no_text = "Cancel", ask_flags = ASK_CARRIED | ASK_CAPABLE, timeout = 0)
				return FALSE
			perform_op(user, src, "threaten_eat", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
			return FALSE
	return TRUE

/obj/item/pda/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the sweet flavor of delicious technology."))

// ID

/obj/item/card/id/on_trash_eaten(mob/living/user)
	if(!..())
		return FALSE
	if(registered_name)
		var/watching = FALSE
		for(var/mob/living/carbon/human/H in exterior_seen(user))
			if(H.real_name == registered_name && H.client)
				watching = TRUE
				break
		if(!watching)
			return FALSE
		else
			act_message(user, src, others = span_warning("%U% is threatening to make %T% disappear!"))
			perform_op(user, src, "threaten_eat", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
			return FALSE
	return TRUE

/obj/item/card/id/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the delicious flavour of a person's whole identity."))

// Shoes
/obj/item/clothing/shoes/on_trash_eaten(mob/living/user)
	if(!..())
		return FALSE
	if(holding)
		to_chat(user, span_warning("There's something inside!"))
		return FALSE
	return TRUE

// Capture crystal
/obj/item/capture_crystal/on_trash_eaten(mob/living/user)
	if(!..())
		return FALSE
	if(!bound_mob)
		to_chat(user, span_warning("That doesn't seem like a good idea."))
		return FALSE
	if(!pref_allowed(bound_mob, user, PREF_DEVOUR, PREF_ROLE_PREY))
		to_chat(user, span_warning(PREF_REFUSAL))
		return FALSE
	return TRUE

/obj/item/capture_crystal/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	if(bound_mob && (bound_mob in contents))
		if(isbelly(loc))
			to_chat(user, span_notice("You can taste the the power of command."))

// Most trash has no special check, so the rest of these are just after_trash_eaten()
/obj/item/flashlight/flare/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of spicy cardboard."))

/obj/item/flame/match/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of spicy cardboard."))

/obj/item/storage/box/matches/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of spicy cardboard."))

/obj/item/flashlight/glowstick/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You found out the glowy juice only tastes like regret."))

/obj/item/trash/cigbutt/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of bitter ash. Classy."))

/obj/item/clothing/mask/smokable/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	if(lit)
		to_chat(user, span_notice("You can taste the flavor of burning ash. Spicy!"))
	else
		to_chat(user, span_notice("You can taste the flavor of aromatic rolling paper and funny looks."))

/obj/item/paper/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the dry flavor of bureaucracy."))

/obj/item/dice/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the bitter flavor of cheating."))

/obj/item/roulette_ball/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the bitter flavor of cheating."))

/obj/item/lipstick/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of couture and style. Toddler at the make-up bag style."))

/obj/item/soap/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the bitter flavor of verbal purification."))

/obj/item/spacecash/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of wealth and reckless waste."))

/obj/item/storage/wallet/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of wealth and reckless waste."))

/obj/item/broken_bottle/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of pain. This can't possibly be healthy for your guts."))

/obj/item/material/shard/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the flavor of pain. This can't possibly be healthy for your guts."))

/obj/item/light/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	if(status == LIGHT_BROKEN)
		to_chat(user, span_notice("You can taste the flavor of pain. This can't possibly be healthy for your guts."))
	else
		to_chat(user, span_notice("You can taste the flavor of really bad ideas."))

/obj/item/bikehorn/tinytether/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You feel a rush of power swallowing such a large, err, tiny structure."))

/obj/item/mmi/digital/posibrain/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the sweet flavor of digital friendship. Or maybe it is something else."))

/obj/item/aicard/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the sweet flavor of digital friendship. Or maybe it is something else."))

/obj/item/reagent_containers/food/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	if(!reagents?.total_volume)
		to_chat(user, span_notice("You can taste the flavor of garbage and leftovers. Delicious?"))
	else
		to_chat(user, span_notice("You can taste the flavor of gluttonous waste of food."))

/obj/item/clothing/accessory/collar/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the submissiveness in the wearer of [src]!"))


/obj/item/starcaster_news/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the dry flavor of digital garbage, oh wait its just the news."))

/obj/item/newspaper/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	to_chat(user, span_notice("You can taste the dry flavor of garbage, oh wait its just the news."))

/obj/item/cell/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% sates their electric appetite with a %T%!"))
	to_chat(user, span_notice("You can taste the spicy flavor of electrolytes, yum."))

/obj/item/walkpod/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% sates their musical appetite with a %T%!"))
	to_chat(user, span_notice("You can taste the jazzy flavor of music."))

/obj/item/mail/junkmail/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% devours %T%!"))
	to_chat(user, span_notice("You can taste the flavor of the galactic postal service."))

/obj/item/gun/energy/sizegun/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% devours %T%!"))
	to_chat(user, span_notice("You didn't read the warning label, did you?"))

/obj/item/slow_sizegun/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% devours %T%!"))
	to_chat(user, span_notice("You taste the flavor of sunday driver bluespace."))

/obj/item/laser_pointer/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% devours %T%!"))
	to_chat(user, span_notice("You taste the flavor of a laser."))

/obj/item/canvas/after_trash_eaten(mob/living/user)
	if(!..(user))
		return
	act_message(user, src, others = span_warning("%U% devours %T%!"))
	to_chat(user, span_notice("You taste the flavor of priceless artwork."))
