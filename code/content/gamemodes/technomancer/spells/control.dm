/datum/technomancer/spell/control
	name = "Control"
	desc = "This function allows you to exert control over simple-minded entities to an extent, such as spiders and carp.  \
	Controlled entities will not be hostile towards you, and you may direct them to move to specific areas or to attack specific \
	targets.  This function will have no effect on entities of higher intelligence, such as humans and similar alien species, as it's \
	not true mind control, but merely pheromone synthesis for living animals, and electronic hacking for simple robots.  The green web \
	around the entity is merely a hologram used to allow the user to know if the creature is safe or not."
	cost = 100
	obj_path = /obj/item/spell/control
	ability_icon_state = "tech_control"
	category = UTILITY_SPELLS

/obj/item/spell/control
	name = "control"
	icon_state = "control"
	desc = "Now you can command your own army!"
	cast_methods = CAST_RANGED|CAST_USE
	aspect = ASPECT_BIOMED //Not sure if this should be something else.
	var/list/controlled_mobs //: list(/mob/living)
	var/allowed_mob_classes = MOB_CLASS_ANIMAL|MOB_CLASS_SYNTHETIC as num

//This unfortunately is gonna be rather messy due to the various mobtypes involved.
/obj/item/spell/control/proc/select(mob/living/L) as num
	if(!(kind_of(L).mob_class & allowed_mob_classes))
		return FALSE

	if(!(L.ai_brain != null))
		return FALSE

	var/datum/ai_brain/brain = L.ai_brain
	brain.set_attack_on_sight(FALSE)
	brain.wander = FALSE
	brain.forget_everything()

	if(isanimal(L))
		var/mob/living/simple_mob/SM = L
		rel_add(SM, nameof(SM.friends), src.owner_ref())
	brain.ally_by_effect(src, owner_ref()) // the spell is the source: the standing goes with it

	L.add_attached_overlays(look_image('icons/obj/spells.dmi', "controlled"))
	rel_add(src, nameof(controlled_mobs), L)

/obj/item/spell/control/proc/deselect(mob/living/L) as num
	if(!(L in controlled_mobs))
		return FALSE

	if(L.ai_brain)
		var/datum/ai_brain/brain = L.ai_brain
		// Restore defaults so the mob resumes normal behaviour after release.
		brain.set_attack_on_sight(initial(brain.hostile))
		brain.wander = initial(brain.wander)
		brain.forget_everything()

	if(isanimal(L))
		var/mob/living/simple_mob/SM = L
		rel_remove(SM, nameof(SM.friends), owner_ref())
	unstanding(L, owner_ref(), src)

	L.remove_attached_overlays(look_image('icons/obj/spells.dmi', "controlled"))
	rel_remove(src, nameof(controlled_mobs), L)

/obj/item/spell/control/proc/move_all(turf/T) as null
	for(var/mob/living/L in controlled_mobs)
		if(!L.ai_brain || L.stat)
			deselect(L)
			continue
		L.ai_brain.give_destination(T)

/obj/item/spell/control/proc/attack_all(mob/target) as null
	for(var/mob/living/L in controlled_mobs)
		if(!L.ai_brain || L.stat)
			deselect(L)
			continue
		L.ai_brain.give_target(target, TRUE)

// controlled mobs are released.
/obj/item/spell/control/on_destroy(force as num)
	for(var/mob/living/L in controlled_mobs)
		deselect(L)
	..()

/obj/item/spell/control/on_use_cast(mob/living/user)
	if(length(controlled_mobs) != 0)
		open_request(src, /datum/prompt/choice/technomancer_carried, PROC_REF(release_control_answered), answerer = user, subject = src, title = "Release Control?", question = "Would you like to release control of the entities you are controlling? They won't be friendly to you anymore if you do this, so be careful.", choices = list("No", "Yes"), buttons = TRUE)

/obj/item/spell/control/proc/release_control_answered(datum/act/request/A) as null
	if(!A.answer || A.answer.value != "Yes")
		return
	return release_control_answered_apply(A)

/obj/item/spell/control/proc/release_control_answered_apply(datum/act/request/A) as null
	var/datum/request/ask = A.answer
	for(var/mob/living/L in controlled_mobs)
		deselect(L)
	to_chat(ask.answerer, span_notice("You've released control of all entities you had in control."))

/obj/item/spell/control/on_ranged_cast(atom/hit_atom, mob/living/user)
	if(isliving(hit_atom))
		var/mob/living/L = hit_atom
		if(L == user && !length(controlled_mobs))
			to_chat(user, span_warning("This function doesn't work on higher-intelligence entities, however since you're \
			trying to use it on yourself, perhaps you're an exception?  Regardless, nothing happens."))
			return 0

		if(kind_of(L).mob_class & allowed_mob_classes)
			if(!(L in controlled_mobs)) //Selecting
				if(L.client)
					to_chat(user, span_danger("\The [L] seems to resist you!"), type = MESSAGE_TYPE_WARNING)
					return 0
				if(!(L.ai_brain != null))
					to_chat(user, span_warning("\The [L] seems too dim for this to work on them."))
					return FALSE
				if(pay_energy(500))
					select(L)
					to_chat(user, span_notice("\The [L] is now under your (limited) control."))
			else //Deselect them
				deselect(L)
				to_chat(user, span_notice("You free \the [L] from your grasp."))

		else //Let's attack
			if(!length(controlled_mobs))
				to_chat(user, span_warning("You have no entities under your control to command."))
				return 0
			if(pay_energy(25 * length(controlled_mobs)))
				attack_all(L)
				add_attack_logs(user,L,"Commanded their army of [length(controlled_mobs)]")
				to_chat(user, span_notice("You command your [length(controlled_mobs) > 1 ? "entities" : "[LAZYACCESS(controlled_mobs, 1)]"] to \
				attack \the [L]."))
				//This is to stop someone from controlling beepsky and getting him to stun someone 5 times a second.
				user.setClickCooldown(8)
				adjust_instability(length(controlled_mobs))

	else if(isturf(hit_atom))
		var/turf/T = hit_atom
		if(!length(controlled_mobs))
			to_chat(user, span_warning("You have no entities under your control to command."))
			return 0
		if(pay_energy(10 * length(controlled_mobs)))
			move_all(T)
			adjust_instability(length(controlled_mobs))
			to_chat(user, span_notice("You command your [length(controlled_mobs) > 1 ? "entities" : "[LAZYACCESS(controlled_mobs, 1)]"] to move \
			towards \the [T]."))

CAPABILITIES(/obj/item/spell/control)
	ref_many(nameof(controlled_mobs))

/mob/living/carbon/human/proc/technomancer_control() as null
	place_spell_in_hand(/obj/item/spell/control)
