/datum/technomancer/spell/resurrect
	name = "Resurrect"
	desc = "This function injects various regenetive medical compounds and nanomachines, in an effort to restart the body, \
	however this must be done soon after they die, as this will have no effect on people who have died long ago.  It also doesn't \
	resolve whatever caused them to die originally."
	cost = 100
	obj_path = /obj/item/spell/resurrect
	ability_icon_state = "tech_resurrect"
	category = SUPPORT_SPELLS

/obj/item/spell/resurrect
	name = "resurrect"
	icon_state = "radiance"
	desc = "Perhaps this can save a trip to cloning?"
	cast_methods = CAST_MELEE
	aspect = ASPECT_BIOMED

/obj/item/spell/resurrect/on_melee_cast(atom/hit_atom, mob/living/user, def_zone as text)
	if(isliving(hit_atom))
		var/mob/living/L = hit_atom
		if(L == user)
			to_chat(user, span_warning("Clever as you may seem, this won't work on yourself while alive."))
			return 0
		if(L.stat != DEAD)
			to_chat(user, span_warning("\The [L] isn't dead!"))
			return 0
		if(pay_energy(5000))
			if(L.timeofdeath && ELAPSED(L, timeofdeath, CLOCK_WORLD) > 30 MINUTES)
				to_chat(user, span_danger("\The [L]'s been dead for too long, even this function cannot replace cloning at this point."), type = MESSAGE_TYPE_WARNING)
				return 0
			to_chat(user, span_notice("You stab \the [L] with a hidden integrated hypo, attempting to bring them back..."))
			if(isanimal(L))
				var/mob/living/simple_mob/SM = L
				SM.fully_heal()
				SM.injure(INJURY_BLUNT, SM.get_endurance() * 2 / 3, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT) // back at a third of its strength
				SM.return_from_death("technomancer resurrection", src, REVIVE_IGNORE_WINDOW)
				adjust_instability(15)
			else if(ishuman(L))
				var/mob/living/carbon/human/H = L

				if(!H.client && H.mind) //Don't force the dead person to come back if they don't want to.
					for(var/mob/observer/dead/ghost in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
						if(ghost.mind == H.mind)
							ghost.notify_revive("The Technomancer [user.real_name] is trying to revive you. \
							Re-enter your body if you want to be revived!", 'sound/effects/genetics.ogg', source = user)
							break

				H.mend(TREAT_TISSUE_REPAIR, 40)
				H.mend(TREAT_BURN_CARE, 40)
				after(src, 10 SECONDS, PROC_REF(resurrect_finish), with = list(H, user))

/obj/item/spell/resurrect/proc/resurrect_finish(mob/living/carbon/human/H, mob/living/user) as null
	//Note that if whatever killed them in the first place wasn't fixed, they're likely to die again.
	if(!QDELETED(H) && H.client && H.return_from_death("technomancer resurrection", src, REVIVE_IGNORE_WINDOW) == TRUE)
		visible_message(span_danger("\The [H]'s eyes open!"), chat_type = MESSAGE_TYPE_INFO)
		to_chat(user, span_notice("It's alive!"))
		adjust_instability(50)
		log_and_message_admins("has resurrected [H].", user)
	else
		to_chat(user, span_warning("The body of \the [H] doesn't seem to respond, perhaps you could try again?"))
		adjust_instability(10)
