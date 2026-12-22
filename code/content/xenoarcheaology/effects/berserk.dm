/// Verified to work with the Artifact Harvester
/datum/artifact_effect/berserk
	name = "Berserk"
	effect_type = EFFECT_BERSERK

	effect_state = "summoning"
	effect_color = "#5f0000"

/datum/artifact_effect/berserk/proc/apply_berserk(mob/living/L) as num
	if(!isliving(L))
		return FALSE

	if(!L.is_sentient())
		return FALSE // Drons are presumably deaf to any psionic things.

	if(L.apply_body_effect(/datum/body_effect/berserk, 30 SECONDS))
		to_chat(L, span_danger("An otherworldly feeling seems to enter your mind, and it ignites your mind in fury!"), type = MESSAGE_TYPE_WARNING)
		L.injure(INJURY_NEURAL, 3) // Playing with berserking alien psychic artifacts isn't good for the mind.
		to_chat(L, span_danger("The inside of your head hurts..."), type = MESSAGE_TYPE_WARNING)
		return TRUE
	else
		if(L.has_body_effect(/datum/body_effect/berserk)) // Already angry.
			to_chat(L, span_warning("An otherworldly feeling seems to enter your mind again, and it fans your inner flame, extending your rage."))
		else // Exhausted or something.
			to_chat(L, span_warning("An otherworldly feeling seems to enter your mind, and you briefly feel an intense anger, but \
			it quickly passes."))
		return FALSE

/datum/artifact_effect/berserk/DoEffectTouch(mob/toucher)
	if(toucher && isliving(toucher))
		apply_berserk(toucher)
		return TRUE

/datum/artifact_effect/berserk/DoEffectAura()
	var/atom/holder = get_master_holder()
	if(holder)
		var/turf/T = get_turf(holder)
		for(var/mob/living/L in exterior_range(src.effectrange,T))
			if(prob(10))
				apply_berserk(L)
		return TRUE

/datum/artifact_effect/berserk/DoEffectPulse()
	var/atom/holder = get_master_holder()
	if(holder)
		var/turf/T = get_turf(holder)
		for(var/mob/living/L in exterior_range(src.effectrange,T))
			apply_berserk(L)
		return TRUE
