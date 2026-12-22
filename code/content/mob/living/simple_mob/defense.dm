// Hit by a projectile.
/mob/living/simple_mob/bullet_act(obj/item/projectile/P)
	//Projectiles with bonus SA damage
	if(!P.nodamage && P.mob_bonus_damage && !mind) //If the projectile is NOT a nodamage projectile, we HAVE A BONUS damage, AND the mob is not player controlled (it has no mind), we do bonus damage
		P.damage += P.mob_bonus_damage

	. = ..()


// When someone clicks us with an empty hand
/mob/living/simple_mob/unarmed_touch(mob/living/L, stance = I_HELP as text)
	if(reaction_sound)
		playsound(src, reaction_sound, 50, 1)
	..()

	switch(stance)
		if(I_HELP)
			if(stat != DEAD)
				if(hud_of(L)?.zone_sel?.selecting == BP_GROIN)
					if(L.vore_bellyrub(src))
						return
				act_message(L, src, null, MSG_OTHERS(span_notice("%U% [response_help] %T%.")))

		if(I_DISARM)
			act_message(L, src, null, MSG_OTHERS(span_notice("%U% [response_disarm] %T%.")))
			L.do_attack_animation(src)
			//TODO: Push the mob away or something

		if(I_GRAB)
			if (L == src)
				return
			if (!(status_flags & CANPUSH))
				return
			if(!incapacitated(INCAPACITATION_ALL) && prob(grab_resist))
				act_message(L, src, null, MSG_OTHERS(span_warning("%U% tries to grab %T% but fails!")))
				return

			var/obj/item/grab/G = new /obj/item/grab(L, src)

			L.put_in_active_hand(G)

			// new /obj/item/grab(L, src) already ran Initialize(mapload, src),
			// which established the grabbing relation (grabbed_by/affecting).
			G.synch()
			note_assailant(L)

			act_message(L, src, null, MSG_OTHERS(span_warning("%U% has grabbed %T% passively!")))
			L.do_attack_animation(src)

		if(I_HURT)
			if(ishuman(L))
				var/mob/living/carbon/human/attacker = L //We are a human!
				var/datum/unarmed_attack/attack = attacker.get_unarmed_attack(src, BP_TORSO) //What attack are we using? Also, just default to attacking the chest.
				var/rand_damage = rand(1, 5) //Like normal human attacks, let's randomize the damage...
				var/real_damage = rand_damage //Let's go ahead and start calculating our damage.
				var/hit_kind = attack.injury_kind //What the unarmed attack inflicts.
				real_damage += attack.get_unarmed_damage(attacker) //Add the damage that their special attack has. Some have 0. Some have 15.
				if(attacker.get_equipped_item(SLOT_ID_GLOVES) && attack.is_punch)
					if(istype(attacker.get_equipped_item(SLOT_ID_GLOVES), /obj/item/clothing/gloves))
						var/obj/item/clothing/gloves/G = attacker.get_equipped_item(SLOT_ID_GLOVES)
						real_damage += G.punch_force
						hit_kind = G.punch_injury_kind || hit_kind
					else if(istype(attacker.get_equipped_item(SLOT_ID_GLOVES), /obj/item/clothing/accessory))
						var/obj/item/clothing/accessory/G = attacker.get_equipped_item(SLOT_ID_GLOVES)
						real_damage += G.punch_force
						hit_kind = G.punch_injury_kind || hit_kind
					if(attacker.has_mutation(HULK))
						real_damage *= 2
				if(real_damage <= damage_threshold)
					act_message(L, src, null, MSG_OTHERS(span_warning("%U% uselessly hits %T%!")))
					L.do_attack_animation(src)
					return
				injure(hit_kind, real_damage, null, L, flags = INJURE_ARMORED)
				act_message(L, src, null, MSG_OTHERS(span_warning("%U% [pick(attack.attack_verb)] %T%!")))
				L.do_attack_animation(src)
				return
			injure(INJURY_BLUNT, harm_intent_damage, null, L, flags = INJURE_ARMORED)
			act_message(L, src, null, MSG_OTHERS(span_warning("%U% [response_harm] %T%!")))
			L.do_attack_animation(src)

	return


// When somoene clicks us with an item in hand
/mob/living/simple_mob/hit_with_item(obj/item/O, mob/user, attack_modifier = 1 as num, stance = I_HURT as text)
	if(reaction_sound)
		playsound(src, reaction_sound, 50, 1)
	if(istype(O, /obj/item/stack/medical))
		if(stat != DEAD)
			// This could be done better.
			var/obj/item/stack/medical/MED = O
			if(is_injured())
				if(MED.use(1))
					mend(TREAT_TISSUE_REPAIR, MED.heal_brute)
					act_message(user, src, null, MSG_OTHERS(span_infoplain(span_bold("%U%") + " applies the [MED] on %T%.")))
		else
			to_chat(user, span_notice("\The [src] is dead, medical items won't bring [p_them()] back to life.")) // the gender lookup is somewhat overkill, but it functions identically to the obsolete gender macros and future-proofs this code
	if(can_butcher(user, O))	//if the animal can be butchered, do so and return. It's likely to be gibbed.
		harvest(user, O)
		return

	if(stance == I_HELP && harvest_tool && istype(O, harvest_tool) && stat != DEAD)
		if(COOLDOWN_FINISHED(src, harvest_ready_cooldown))
			livestock_harvest(O, user)
			return
		else
			to_chat(user, span_notice("\The [src] can't be [harvest_verb] so soon."))
			return

	if(can_tame(O, user))
		to_chat(user, span_notice("You offer \the [src] \the [O]."))
		if(tame_prob(O, user))
			to_chat(user, span_notice("\The [src] appears to accept \the [O], seemingly calmed."))
			do_tame(O,user)
		else
			fail_tame(O, user)
		return

	return ..()


// Handles the actual harming by a melee weapon.
/mob/living/simple_mob/hit_with_weapon(obj/item/O, mob/living/user, effective_force as num, hit_zone as text)
	effective_force = combat_of(O).force

	//Animals can't be stunned(?)
	if(combat_of(O).injury_kind == INJURY_PAIN)
		effective_force = 0
	if(supernatural && istype(O,/obj/item/nullrod))
		effective_force *= 2
		set_purge(3)
	if(combat_of(O).force <= resistance)
		to_chat(user,span_danger("This weapon is ineffective, it does no damage."), type = MESSAGE_TYPE_WARNING)
		return 2 //???

	. = ..()


// Exploding.
/// A blast on a simple mob (the explosion hit hook): the severity ladder below.
/mob/living/simple_mob/proc/simple_mob_blast(datum/act/hit/explosion/A) as num
	var/started = TICK_USAGE
	simple_mob_blast_ladder(blast_severity(A.packet.severity))
	KM_SLOW_INNER(started, "simple mob blast [type]")
	return OP_OK

/// A blast on a type that ignores blasts: an empty instead() takes nothing, so the next hook (simple_mob_blast) would still run.
/mob/living/simple_mob/proc/blast_shrugged(datum/act/hit/explosion/A) as num
	return OP_OK

/// The severity a blast lands at before the mob's explosion shift: a type that turns blasts aside makes it less severe.
/mob/living/simple_mob/proc/blast_severity(severity as num) as num
	return severity

/mob/living/simple_mob/proc/simple_mob_blast_ladder(severity as num) as null
	if(is_incorporeal()) // Can't explode shadekin in phase
		return

	if(!blinded)
		flash_eyes()

	var/explosion_shift = src.explosion_shift
	if(explosion_shift)
		severity = CLAMP(severity + explosion_shift, 1, 4)

	severity = round(severity)

	if(severity > 3)
		return

	var/bombdam = 500
	switch (severity)
		if (1.0)
			bombdam = 500
		if (2.0)
			bombdam = 60
		if (3.0)
			bombdam = 30

	injure(INJURY_BLUNT, bombdam * (100 - armor_against(ARMOR_BLAST)) / 100)

	if(bombdam > get_endurance())
		var/started = TICK_USAGE
		gib()
		KM_SLOW_INNER(started, "disintegrate [type]")

// Cold stuff.
/mob/living/simple_mob/get_cold_protection()
	. = cold_resist
	. = 1 - . // Invert from 1 = immunity to 0 = immunity.

	// Body factors stack multiplicatively.
	. *= src.cold_exposure

	// Code that calls this expects 1 = immunity so we need to invert again.
	. = 1 - .
	. = min(., 1.0)

/mob/living/simple_mob/get_heat_protection()
	. = heat_resist
	. = 1 - . // Invert from 1 = immunity to 0 = immunity.

	// Body factors stack multiplicatively.
	. *= src.heat_exposure

	// Code that calls this expects 1 = immunity so we need to invert again.
	. = 1 - .
	. = min(., 1.0)

// Electricity
/mob/living/simple_mob/electrocute_act(shock_damage as num, obj/source, siemens_coeff = 1.0 as num, def_zone = null as text, stun = 1 as num)
	shock_damage *= siemens_coeff
	if(shock_damage < 1)
		return 0

	receive_shock(shock_damage * (100 - resistance) / 100, source)
	play_sfx(src, SFX_SPARKS, extrarange = -1)

	fx_sparks(loc, 5)

/mob/living/simple_mob/get_shock_protection()
	. = shock_resist
	. = 1 - . // Invert from 1 = immunity to 0 = immunity.

	// Body factors stack multiplicatively.
	. *= src.siemens

	// Code that calls this expects 1 = immunity so we need to invert again.
	. = 1 - .
	. = min(., 1.0)

// Shot with taser/stunvolver
/mob/living/simple_mob/stun_effect_act(stun_amount as num, agony_amount as num, def_zone as text, atom/used_weapon = null, electric = FALSE as num)
	if(taser_kill)
		var/stunDam = 0
		var/agonyDam = 0

		if(stun_amount)
			stunDam += stun_amount * 0.5
			injure(INJURY_ELECTRIC, stunDam, null, used_weapon, flags = INJURE_ARMORED)

		if(agony_amount)
			agonyDam += agony_amount * 0.5
			injure(INJURY_ELECTRIC, agonyDam, null, used_weapon, flags = INJURE_ARMORED) // Simple bodies ignore pain; taser_kill mobs take it as a real electrical injury.


// Electromagnetism
/mob/living/simple_mob/proc/synthetic_emp_surge(datum/act/A) as null
	if(!(biology & BIOLOGY_SYNTHETIC))
		return
	var/datum/notice/hit/emp/N = A
	var/severity = N.packet.severity
	var/endurance_scale = get_endurance()
	// Scaled to endurance: weak mobs always take two direct EMP hits to kill; stronger ones may take more.
	var/static/list/cap_by_severity /*: list(num) */ = list(60, 30, 15, 7)
	var/static/list/share_by_severity /*: list(num) */ = list(0.5, 0.25, 0.125, 0.0625)
	var/band = round(severity)
	if(band >= 1 && band <= length(cap_by_severity))
		deal_damage(DAMAGE_IONIC, min(cap_by_severity[band], endurance_scale * share_by_severity[band]), flags = DAMAGE_PACKET_UNARMORED)

// Water
/mob/living/simple_mob/get_water_protection()
	return water_resist

// "Poison" (aka what reagents would do if we wanted to deal with those).
/mob/living/simple_mob/get_poison_protection()
	return poison_resist

// Lightning
/mob/living/simple_mob/lightning_act()
	..()
	// If a non-player simple_mob was struck, inflict huge damage.
	// If the damage is fatal, it is turned to ash.
	if(!client)
		inflict_shock_damage(200) // Mobs that are very beefy or resistant to shock may survive getting struck.
		if(stat == DEAD)
			act_message(src, null, null, MSG_OTHERS(span_critical("%U% disintegrates into ash!")))
			ash()
			return // No point deafening something that wont exist.

// Lava
/mob/living/simple_mob/lava_act()
	..()
	// Similar to lightning, the mob is turned to ash if the lava tick was fatal and it isn't a player.
	// Unlike lightning, we don't add an additional damage spike (since lava already hurts a lot).
	if(!client)
		if(stat == DEAD)
			act_message(src, null, null, MSG_OTHERS(span_critical("%U% flashes into ash as the lava consumes them!")))
			ash()

// Injections.
/mob/living/simple_mob/inject_refusal(mob/user, target_zone as text, ignore_thickness as num, method = INJECT_METHOD_NEEDLE as num)
	if(ignore_thickness || !thick_armor)
		return null
	return "\The [src]'s hide is too thick to inject."

/mob/living/simple_mob
	/// Played whenever the mob is touched, hit with an item or struck by something thrown (the horrors' shrieks).
	var/reaction_sound as text|null

/// A thrown thing is the generic hit: the sound is for this entry alone.
/mob/living/simple_mob/proc/thrown_reaction_sound(datum/act/A) as null
	var/datum/notice/hit/N = A
	if(N.packet?.entry == DAMAGE_ENTRY_THROWN)
		play_reaction_sound(A)

/mob/living/simple_mob/proc/play_reaction_sound(datum/act/A) as null
	if(reaction_sound)
		playsound(src, reaction_sound, 50, 1)
