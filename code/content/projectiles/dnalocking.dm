/obj/item/dnalockingchip
	name = "DNA Chip Lock"
	icon = 'icons/obj/ammo.dmi'
	icon_state = "dnalockchip"
	desc = "A state of the art technological chip that can be installed in a firearm. It allows the user to store their DNA and lock the gun's use from unwanted users."
	w_class = ITEMSIZE_TINY

	var/list/stored_dna /* list of the dna stored in the gun, used to allow users to use it or not */ //: list(text)
	var/safety_level = 0 as num			//either 0 or 1, at 0 the game buzzes and tells the user they can't use it, at 1 it self destructs after 10 seconds
	var/controller_dna = null as text|null		//The dna of the person who is the primary controller of the gun
	var/controller_lock = 0 as num			//whether or not the gun is locked by the primar controller, 0 or 1, at 1 it is locked and does not allow
	var/exploding = 0 as num

/// Requirement for the DNA lock Menu entries: replaces the verbs gun.dm added and removed with the lock.
/obj/item/gun/proc/pred_has_dna_lock_holds(datum/act/op/A) /*returns: path*/
	return (dna_lock && attached_lock) ? null : MSG(gun/no_dna_lock)

/obj/item/gun/proc/get_dna(mob/user) as num
	if(!istype(user, /mob/living))
		return FALSE
	var/mob/living/M = user
	if(!M.dna)
		return FALSE
	if(!attached_lock.controller_lock)

		if(attached_lock.stored_dna && (M.dna.unique_enzymes in attached_lock.stored_dna))
			to_chat(M, span_warning("\The [src] buzzes and displays a symbol showing the gun already contains your DNA."))
			return FALSE
		else if(ishuman(M))
			var/mob/living/carbon/human/human = user
			if(human.species.flags & NO_DNA)
				to_chat(human, span_warning("\The [src] buzzes and displays an NO DNA DETECTED symbol."))
				return FALSE
		else
			LAZYADD(attached_lock.stored_dna, M.dna.unique_enzymes)
			to_chat(M, span_notice("\The [src] pings and a needle flicks out from the grip, taking a DNA sample from you."))
			if(!attached_lock.controller_dna)
				attached_lock.controller_dna = M.dna.unique_enzymes
				to_chat(M, span_notice("\The [src] processes the dna sample and pings, acknowledging you as the primary controller."))
			return TRUE
	else
		to_chat(M, span_warning("\The [src] buzzes and displays a locked symbol. It is not allowing DNA samples at this time."))
		return FALSE

/// Old Give DNA verb.
/obj/item/gun/proc/gun_verb_give_dna(datum/act/op/A) as num
	get_dna(A.actor)
	return OP_OK

/obj/item/gun/proc/clear_dna(mob/user) as num
	var/mob/living/M = user
	if(!attached_lock.controller_lock)
		if(!authorized_user(M))
			to_chat(M, span_warning("\The [src] buzzes and displays an invalid user symbol."))
			return FALSE
		else
			LAZYREMOVE(attached_lock.stored_dna, user.dna.unique_enzymes)
			to_chat(M, span_notice("\The [src] beeps and clears the DNA it has stored."))
			if(M.dna.unique_enzymes == attached_lock.controller_dna)
				to_chat(M, span_notice("\The [src] beeps and removes you as the primary controller."))
				if(attached_lock.controller_lock)
					attached_lock.controller_lock = FALSE
			return TRUE
	else
		to_chat(M, span_warning("\The [src] buzzes and displays a locked symbol. It is not allowing DNA modifcation at this time."))
		return FALSE

/// Old Remove DNA verb.
/obj/item/gun/proc/gun_verb_remove_dna(datum/act/op/A) as num
	clear_dna(A.actor)
	return OP_OK

/obj/item/gun/proc/toggledna(mob/user) as null
	var/mob/living/M = user
	if(authorized_user(M) && user.dna.unique_enzymes == attached_lock.controller_dna)
		if(!attached_lock.controller_lock)
			attached_lock.controller_lock = TRUE
			to_chat(M, span_notice("\The [src] beeps and displays a locked symbol, informing you it will no longer allow DNA samples."))
		else
			attached_lock.controller_lock = FALSE
			to_chat(M, span_notice("\The [src] beeps and displays an unlocked symbol, informing you it will now allow DNA samples."))
	else
		to_chat(M, span_warning("\The [src] buzzes and displays an invalid user symbol."))

/// Old Toggle DNA Samples Allowance verb.
/obj/item/gun/proc/gun_verb_allow_dna(datum/act/op/A) as num
	toggledna(A.actor)
	return OP_OK

/obj/item/gun/proc/authorized_user(mob/user) as num
	if(!attached_lock.stored_dna || !length(attached_lock.stored_dna))
		return TRUE
	if(!(user.dna.unique_enzymes in attached_lock.stored_dna))
		return FALSE
	return TRUE
