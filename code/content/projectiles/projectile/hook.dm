/*
 * File containing special 'hook' projectiles. Function is dictated by the launcher's intent.
 */

/obj/item/projectile/energy/hook
	name = "graviton sphere"
	icon_state = "bluespace"

	var/beam_state = "b_beam" as text

	damage = 5
	speed = 2

	var/impact_sound = SFX_EFFECTS_UNCLOAK as text
	var/crack_sound = 'sound/effects/teleport.ogg'
	fire_sound = SFX_EFFECTS_ZZZT

	var/target_distance = null as num|null	// Shamelessly stolen from arcing projectiles.
	var/launcher_intent = null as text|null	// The stance the firer pulled the trigger in (receive_firer_stance()).

	var/disarm_chance = 60 as num		// Chance for a successful disarm hit. The inverse is a throw away from the firer.

	var/static/list/help_messages = list("slaps", "pokes", "nudges", "bumps", "pinches") //: list(text)
	var/done_mob_unique = FALSE as num	// Has the projectile already done something to a mob?

	var/datum/beam/chain = null

CAPABILITIES(/obj/item/projectile/energy/hook)
	configure(item_combat(armor_penetration = 15))
	owns_one(nameof(chain), /datum/beam)

/obj/item/projectile/energy/hook/receive_firer_stance(stance as text)
	launcher_intent = stance

/obj/item/projectile/energy/hook/launch_projectile(atom/target, target_zone as text, atom/movable/user, params, angle_override as num, forced_spread = 0 as num)
	var/expected_distance = exterior_dist(target, loc)
	range = expected_distance // So the hook hits the ground if no mob is hit.
	target_distance = expected_distance
	if(firer)	// Needed to ensure later checks in impact and on hit function.
		rel_set(src, nameof(chain), firer.Beam(src,icon_state=beam_state,icon='icons/effects/beam.dmi',time=60, maxdistance=10,beam_type=/obj/effect/ebeam,beam_sleep_time=1))

	if(launcher_intent)
		switch(launcher_intent)
			if(I_HURT)
				damage *= 3
				set_sharp(TRUE)
				agony = 20
			if(I_GRAB)
				set_injury_kind(INJURY_PAIN)
			if(I_DISARM)
				if(prob(30))	// A chance for a successful hit to either knock someone down, or cause minor disorientation.
					weaken = 1
				else
					stun = 2
					eyeblur = 3
			if(I_HELP)
				silenced = 1
				set_injury_kind(INJURY_PAIN)

	..() // Does the regular launching stuff.

/obj/item/projectile/energy/hook/after_move()
	if(chain)
		var/origin_turf = handle_of(get_turf(firer))
		var/target_turf = handle_of(get_turf(src))
		if(!chain.static_beam && (origin_turf != chain.origin_oldloc || target_turf != chain.target_oldloc))
			chain.origin_oldloc = origin_turf //so we don't keep checking against their initial positions, leading to endless Reset()+Draw() calls
			chain.target_oldloc = target_turf
			chain.Reset()
			chain.Draw()
	return

/obj/item/projectile/energy/hook/on_hit(atom/target, blocked = 0 as num, def_zone = null as text)
	if(..())
		perform_intent_unique(target)


/obj/item/projectile/energy/hook/on_impact(atom/A)
	perform_intent_unique(get_turf(A))

/obj/item/projectile/energy/hook/proc/ranged_disarm(mob/living/carbon/human/H) as num
	if(istype(H))
		var/list/holding = list(H.get_active_hand() = 60, H.get_inactive_hand() = 40)

		for(var/obj/item/gun/W in holding)	// Guns are complex devices, both of a mechanical and electronic nature. A weird gravity ball or other type of object trying to pull or grab it is likely not safe.
			if(W && prob(holding[W]))
				var/list/turfs /*: list(/turf) */ = list()
				for(var/turf/T in exterior_seen())
					turfs += T
				if(turfs.len)
					var/turf/target = pick(turfs)
					visible_message(span_danger("[H]'s [W] goes off due to \the [src]!"))
					return W.afterattack(target,H)

		if(!(H.species.flags & NO_SLIP) && prob(50))
			var/armor_check = H.armor_against(INJURY_BLUNT, def_zone)
			H.apply_effect(3, WEAKEN, armor_check)
			play_sfx(src, SFX_WEAPONS_THUDSWOOSH)
			if(armor_check < 60)
				visible_message(span_danger("\The [src] has pushed [H]!"))
			else
				visible_message(span_warning("\The [src] attempted to push [H]!"))
			return

		else
			var/atom/movable/puller = firer
			if(iscarbon(puller) && H.break_all_grabs(puller))
				play_sfx(src, SFX_WEAPONS_THUDSWOOSH)
				return

			for(var/obj/item/I in holding)
				if(I)
					H.drop_from_inventory(I)
					visible_message(span_danger("\The [src] has disarmed [H]!"))
					play_sfx(src, SFX_WEAPONS_THUDSWOOSH)
					return


/obj/item/projectile/energy/hook/proc/perform_intent_unique(atom/target) as num
	playsound(src, impact_sound, 40, 1)
	var/success = FALSE
	if(istype(target,/turf))
		if(launcher_intent)
			if(launcher_intent != I_HELP && !done_mob_unique)
				var/list/possible_mobs /*: list(/mob/living) */ = list()
				for(var/mob/living/possible_mob in contents_of(target))
					possible_mobs += possible_mob
				var/target_mob = length(possible_mobs) ? pick(possible_mobs) : null

				if(!target_mob)
					return

				if(Bump(target_mob))	//If we hit a turf, try to force an interaction with a mob on the turf.
					done_mob_unique = TRUE
				success = TRUE
			else if(firer)
				var/obj/T

				if((original()?.loc == target) && istype(original(), /obj))
					T = original()

				var/list/possible_targets /*: list(/obj/item|/obj/structure) */ = list()
				for(var/obj/item/I in contents_of(target))
					if(!I.anchored)
						possible_targets += I
				for(var/obj/structure/S in contents_of(target))
					if(!S.anchored)
						possible_targets += S

				if(!T)
					if(!possible_targets || !possible_targets.len)
						return
					T = pick(possible_targets)

				after(target, 0.2 SECONDS, GLOBAL_PROC_REF(playsound), with = list(target, crack_sound, 40, 1))
				visible_message(span_notice("\The [T] is snatched by \the [src]!"))
				T.throw_at(get_turf(firer), 7, 1, src)
				success = TRUE
	else if(isliving(target) && !done_mob_unique)
		var/mob/living/L = target
		if(launcher_intent)
			switch(launcher_intent)
				if(I_HELP)
					var/message = pick(help_messages)
					if(message == "slaps")
						after(src, 0.1 SECONDS, GLOBAL_PROC_REF(playsound), with = list(src, 'sound/effects/snap.ogg', 50, 1))
					visible_message(span_notice("\The [src] [message] [target]."))
					done_mob_unique = TRUE
					success = TRUE
				if(I_HURT)
					if(prob(10) && ishuman(L))
						to_chat(L, span_warning("\The [src] rips at your hands!"))
						ranged_disarm(L)
					success = TRUE
					done_mob_unique = TRUE
				if(I_DISARM)
					if(prob(disarm_chance) && ishuman(L))
						ranged_disarm(L)
					else
						act_message(src, L, others = span_danger("%U% sends %T% stumbling backwards."))
						L.throw_at(get_turf(get_step(L,get_dir(firer,L))), 1, 1, src)
					done_mob_unique = TRUE
					success = TRUE
				if(I_GRAB)
					var/turf/STurf = get_turf(L)
					after(STurf, 0.2 SECONDS, GLOBAL_PROC_REF(playsound), with = list(STurf, crack_sound, 60, 1))
					act_message(src, L, others = span_critical("%U% rips %T% towards \the [firer]!"))
					L.throw_at(get_turf(get_step(firer,get_dir(firer,L))), 6, 1, src)
					done_mob_unique = TRUE
					success = TRUE
	else if(istype(target, /obj/structure))
		var/obj/structure/S = target
		if(!S.anchored)
			S.throw_at(get_turf(get_step(firer,get_dir(firer,S))), 4, 1, src)
			success = TRUE
	return success

/*
 * Hook subtypes.
 */

/obj/item/projectile/energy/hook/ring
	name = "green orb"
	icon_state = "green_laser"
	beam_state = "n_beam"
	damage = 3

