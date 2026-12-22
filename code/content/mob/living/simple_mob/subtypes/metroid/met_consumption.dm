// Handles hunger, starvation, growth, and eatting humans.

/mob/living/simple_mob/metroid/juvenile/adjust_nutrition(input as num, heal = 1 as num)
	..(input)

	if(input > 0)
		// Gain around one level per 50 nutrition.
		if(prob(input * 2))
			power_charge = min(power_charge + 1, 10)
			if(power_charge == 10)
				mend(TREAT_ANTITOXIN, 10)

		// Heal 1 point of damage per 5 nutrition coming in.
		if(heal)
			var/heal_amount = input * 0.2
			mend(TREAT_TISSUE_REPAIR, heal_amount)
			mend(TREAT_BURN_CARE, heal_amount)
			mend(TREAT_ANTITOXIN, heal_amount)
			mend(TREAT_OXYGENATION, heal_amount)
			mend(TREAT_GENETIC_REPAIR, heal_amount)


/mob/living/simple_mob/metroid/juvenile/proc/handle_consumption() as null
	if(victim && !stat)
		if(istype(victim) && consume(victim, 20))
			if(prob(25))
				to_chat(src, span_notice("You continue absorbing \the [victim]."))

		else
			var/list/feedback /*: list(text) */ = list(
				"This subject is incompatable",
				"This subject does not have a life energy",
				"This subject is empty",
				"I am not satisfied",
				"I can not feed from this subject",
				"I do not feel nourished",
				"This subject is not food"
				)
			to_chat(src, span_warning("[pick(feedback)]..."))
			stop_consumption()


	else
		stop_consumption()

/mob/living/simple_mob/metroid/juvenile/proc/start_consuming(mob/living/L) as null
	if(!is_juvenile)
		return
	var/refusal = consume_refusal(L)
	if(refusal)
		to_chat(src, refusal)
		return
	if(!Adjacent(L))
		return

	step_towards(src, L) // Get on top of them to feed.
	if(loc != L.loc)
		return

	if(L.buckle_mob(src, authority = GLOB.authority_forced))
		rel_set(src, nameof(victim), L)
		set_consuming(TRUE)
		ai_busy_begin() // Don't want the AI to interfere with eatting.
		play_sfx(src, SFX_METROID_METROIDATTACH)
		victim.visible_message(
			span_danger("\The [src] latches onto \the [victim]!"),
			span_critical("\The [src] latches onto you!")
			)

/mob/living/simple_mob/metroid/juvenile/proc/stop_consumption(mob/living/L) as null
	if(!victim)
		return
	play_sfx(src, SFX_METROID_METROIDDETACH)
	victim.unbuckle_mob()
	victim.visible_message(
		span_notice("\The [src] slides off of [victim]!"),
		span_notice("\The [src] slides off of you!")
		)
	rel_clear(src, nameof(victim))
	set_consuming(FALSE)
	after(src, 3 SECONDS, PROC_REF(ai_brain_resume)) // Resume normal operations.

/// Why this mob cannot feed on L now, or null when it can. Silent: the AI asks it every attack and consume() every bite; start_consuming() tells the player.
/mob/living/simple_mob/metroid/juvenile/proc/consume_refusal(mob/living/L) as text
	if(!L || !istype(L))
		return "This subject is incomparable..."
	if(harmless)
		return "I am pacified... I cannot eat..."
	if(kind_of(L).mob_class & MOB_CLASS_SLIME)
		return "I cannot feed on other slimes..."
	if(HAS_SYNTHETIC_BIOLOGY(L))
		return "This subject is not biological..."
	if(L.injury_armor(INJURY_TOXIN, null) >= 75)
		return "I cannot reach this subject's biological matter..."
	if(!Adjacent(L))
		return "This subject is too far away..."
	var/datum/affliction/dissolution = L.find_affliction(/datum/affliction/venom/slime_dissolution)
	if(dissolution && dissolution.severity >= AFFLICTION_SEVERITY_TERMINAL)
		return "This subject does not have an edible life energy..."
	// TODO: Reassess this consumption logic.
	if(istype(L, /mob/living/carbon/human))
		var/mob/living/carbon/human/H = L
		if(H.species.flags & NO_DNA)
			return "This subject's life energy is beyond my reach..."
	// ition end
	if(L.has_buckled_mobs())
		for(var/A in L?.buckled_mob_list())
			if(istype(A, /mob/living/simple_mob/slime/xenobio))
				if(A != src)
					return "\The [A] is already feeding on this subject..."
	return null

// This does the actual damage, as well as give nutrition and heals.
// Assuming no bio armor, calling consume(10) will result in;
// 6 cellular (slime dissolution) injury to victim
// 4 toxin injury to victim.
// 25 nutrition for the slime.
// 2 points of damage healed on the slime (as a result of the nutrition).
// 50% of giving +1 charge to the slime (same as above).
/mob/living/simple_mob/metroid/juvenile/proc/consume(mob/living/victim, amount as num) as num
	if(!consume_refusal(victim))
		var/armor_modifier = abs((victim.injury_armor(INJURY_TOXIN, null) / 100) - 1)
		var/damage_done = amount * armor_modifier
		if(damage_done > 0)
			play_sfx(src, SFX_METROID_METROIDATTACK)
			var/absorbed = victim.injure(INJURY_CELLULAR, damage_done * 0.6, source = src, affliction = /datum/affliction/venom/slime_dissolution)
			absorbed += victim.injure(INJURY_TOXIN, damage_done * 0.4, source = src)
			adjust_nutrition(absorbed * 5)
			Beam(victim, icon_state = "slime_consume", time = 8)
			to_chat(src, span_notice("You absorb some biomaterial from \the [victim]."))
			to_chat(victim, span_danger("\The [src] consumes some of your flesh!"))
			return TRUE
	return FALSE
