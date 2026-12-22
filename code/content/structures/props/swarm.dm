/obj/structure/cult/pylon/swarm
	name = "Swarm Construct"
	desc = "A small pod."
	icon = 'icons/mob/swarmbot.dmi'
	icon_state = "pod"

	shatter_message = "The energetic field shatters!"
	impact_sound = SFX_EFFECTS_GLASSHIT
	shatter_sound = SFX_EFFECTS_PHASEIN

	var/list/active_beams //: list(/datum/beam)

CAPABILITIES(/obj/structure/cult/pylon/swarm)
	configure(light_glow(color = "#00B2B2"))
	owns_many(nameof(active_beams))

/obj/structure/cult/pylon/swarm/CanPass(atom/movable/mover, turf/target)
	if(isliving(mover))
		var/mob/living/L = mover
		if(mob_rules_of(L).faction == FACTION_SWARMER)
			return TRUE
	else if(istype(mover, /obj/item/projectile))
		var/obj/item/projectile/P = mover
		if(ismob(P.firer) && mob_rules_of(P.firer).faction == FACTION_SWARMER)
			return TRUE
	return ..()

/obj/structure/cult/pylon/swarm/pylonhit(damage as num)
	if(!isbroken)
		if(prob(1 + damage * 3))
			visible_message(span_danger("[shatter_message]"))
			playsound(src,shatter_sound, 75, 1)
			set_isbroken(TRUE)
			set_density(FALSE)
			set_icon_state("[initial(icon_state)]-broken")
			set_glow(src, GLOW(0, null, null))

/obj/structure/cult/pylon/swarm/attackpylon(mob/user as mob, damage as num)
	if(!isbroken)
		if(prob(1 + damage * 3))
			act_message(user, src, MSG_SELF(span_warning("You hit %T%, and its crystal breaks apart!")), \
				MSG_OTHERS(span_danger("%U% smashed %T%!")), \
				MSG_BLIND("You hear a tinkle of crystalline shards."))
			user.do_attack_animation(src)
			playsound(src,shatter_sound, 75, 1)
			set_isbroken(TRUE)
			set_density(FALSE)
			set_icon_state("[initial(icon_state)]-broken")
			set_glow(src, GLOW(0, null, null))
		else
			to_chat(user, "You hit \the [src]!")
			playsound(src,impact_sound, 75, 1)
	else
		if(prob(damage * 2))
			to_chat(user, "You pulverize what was left of \the [src]!")
			consume(src, user)
		else
			to_chat(user, "You hit \the [src]!")
		playsound(src,impact_sound, 75, 1)

/obj/structure/cult/pylon/swarm/pylon_unique()
	. = ..()

	return .

/obj/structure/cult/pylon/swarm/zp_well
	name = "Zero Point Well"
	desc = "Infinite cosmic power, itty bitty usability."

	icon_state = "trap"


	activation_cooldown = 0	// These things run constantly.

/obj/structure/cult/pylon/swarm/zp_well/pylon_unique()
	. = ..()

	for(var/mob/living/silicon/robot/drone/swarm/S in exterior_seen(3, src))
		var/has_beam = FALSE
		for(var/datum/beam/B in active_beams)
			if(B.target() == S)
				has_beam = TRUE
				break

		if(!has_beam)
			rel_add(src, nameof(active_beams), Beam(S,icon='icons/effects/beam.dmi',icon_state="holo_beam",time=3 SECONDS,maxdistance=3,beam_type = /obj/effect/ebeam,beam_sleep_time=2))

		if(S.cell)
			S.cell.give(rand(30, 120))

		. = TRUE

	return .

/obj/structure/cult/pylon/swarm/defender
	name = "Zero Point Wall"
	desc = "Infinite cosmic power, itty bitty passability."

	icon_state = "barricade"


/obj/structure/cult/pylon/swarm/defender/pylonhit(damage as num)
	if(!isbroken)
		if(prob(1 + damage * 3) && damage >= 25)
			visible_message(span_danger("[shatter_message]"))
			playsound(src,shatter_sound, 75, 1)
			set_isbroken(TRUE)
			set_density(FALSE)
			set_icon_state("[initial(icon_state)]-broken")
			set_glow(src, GLOW(0, null, null))

/obj/structure/cult/pylon/swarm/defender/attackpylon(mob/user as mob, damage as num)
	if(!isbroken)
		if(prob(1 + damage * 2) && damage >= 15)
			act_message(user, src, MSG_SELF(span_warning("You hit %T%, and its crystal breaks apart!")), \
				MSG_OTHERS(span_danger("%U% smashed %T%!")), \
				MSG_BLIND("You hear a tinkle of crystalline shards."))
			user.do_attack_animation(src)
			playsound(src,shatter_sound, 75, 1)
			set_isbroken(TRUE)
			set_density(FALSE)
			set_icon_state("[initial(icon_state)]-broken")
			set_glow(src, GLOW(0, null, null))
		else
			to_chat(user, "You hit \the [src]!")
			playsound(src,impact_sound, 75, 1)
	else
		if(prob(damage * 3))
			to_chat(user, "You pulverize what was left of \the [src]!")
			consume(src, user)
		else
			to_chat(user, "You hit \the [src]!")
		playsound(src,impact_sound, 75, 1)
