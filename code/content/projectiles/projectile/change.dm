/obj/item/projectile/change
	name = "bolt of change"
	icon_state = "ice_1"
	damage = 0
	nodamage = 1

	combustion = FALSE

CAPABILITIES(/obj/item/projectile/change)
	configure(item_combat(injury_kind = INJURY_BURN))

/obj/item/projectile/change/on_hit(atom/change)
	wabbajack(change)

/obj/item/projectile/change/proc/wabbajack(mob/M) as null
	if(isliving(M) && M.stat != DEAD)
		if(M.transforming)
			return
		if(M.has_brain_worms())
			return //Borer stuff - RR

		if(isrobot(M))
			var/mob/living/silicon/robot/Robot = M
			if(Robot.mmi)
				rel_clear(Robot, nameof(Robot.mmi), OWN_DELETE)
		else
			for(var/obj/item/W in contents_of(M))
				if(istype(W, /obj/item/implant))	//TODO: Carn. give implants a dropped() or something
					spent(W, M)
					continue
				M.drop_from_inventory(W)

		var/mob/living/new_mob

		var/list/options = list("robot", "slime")
		for(var/t in GLOB.all_species)
			options += t
		if(ishuman(M))
			var/mob/living/carbon/human/H = M
			if(H.species)
				options -= H.species.name
		else if(isrobot(M))
			options -= "robot"
		else if(isslime(M))
			options -= "slime"

		var/randomize = pick(options)
		switch(randomize)
			if("robot")
				new_mob = new /mob/living/silicon/robot(M.loc)
				new_mob.set_gender(M.gender)
				new_mob.set_invisibility(INVISIBILITY_NONE)
				new_mob.set_job(JOB_CYBORG)
				var/mob/living/silicon/robot/Robot = new_mob
				rel_set(Robot, nameof(Robot.mmi), new /obj/item/mmi(new_mob))
				Robot.mmi.take_identity(M)	//Does not transfer key/client.
			if("slime")
				new_mob = new /mob/living/simple_mob/slime/xenobio(M.loc)
				new_mob.set_universal_speak(1)
			else
				var/mob/living/carbon/human/H
				if(ishuman(M))
					H = M
				else
					new_mob = new /mob/living/carbon/human(M.loc)
					H = new_mob

				if(M.gender == MALE)
					H.set_gender(MALE)
					H.name = pick(GLOB.first_names_male)
				else if(M.gender == FEMALE)
					H.set_gender(FEMALE)
					H.name = pick(GLOB.first_names_female)
				else
					H.set_gender(NEUTER)
					H.name = pick(GLOB.first_names_female|GLOB.first_names_male)

				H.name += " [pick(GLOB.last_names)]"
				H.set_real_name(H.name)

				H.set_species(randomize)
				H.set_universal_speak(1)

		if(new_mob)
			for (var/datum/spell/S in M.spell_list)
				new_mob.add_spell(new S.type)

			new_mob.set_combat_mode(TRUE)
			move_player(M, new_mob, "polymorphed by [src]")

			to_chat(new_mob, span_warning("Your form morphs into that of \a [lowertext(randomize)]."))

			replaced_by(M, new_mob)
			return
		else
			to_chat(M, span_warning("Your form morphs into that of \a [lowertext(randomize)]."))
			return
