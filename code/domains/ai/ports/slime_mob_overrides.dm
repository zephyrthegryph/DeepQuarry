// Slime mob proc overrides that route to slime_state instead of ai_holder.
//
// Replaces the bodies of the upstream slime mob procs that reached into the
// legacy ai_holder. After the legacy AI is deleted, ai_holder is gone, so
// these procs must read/write slime_state directly.

/mob/living/simple_mob/slime/xenobio/adjust_discipline(amount as num, silent as num)
	if(amount > 0)
		to_chat(src, span_warning("You've been disciplined!"))
	if(slime_state)
		slime_state.adjust_discipline(amount, silent)

/mob/living/simple_mob/slime/xenobio/is_justified_to_discipline()
	if(victim)
		if(ishuman(victim))
			var/mob/living/carbon/human/H = victim
			if(istype(H.species, /datum/species/monkey))
				return FALSE
		return TRUE
	if(slime_state)
		return slime_state.is_justified_to_discipline()
	return FALSE

/mob/living/simple_mob/slime/xenobio/proc/enrage() as null
	if(harmless)
		return
	if(slime_state)
		slime_state.enrage()

/mob/living/simple_mob/slime/xenobio/proc/relax() as null
	if(harmless)
		return
	if(slime_state)
		slime_state.relax()

/mob/living/simple_mob/slime/xenobio/proc/pacify() as null
	set_harmless(TRUE)
	if(slime_state)
		slime_state.pacify()
	set_faction(FACTION_NEUTRAL)
	set_melee_damage_upper(0)
	set_melee_damage_lower(0)
	update_mood()

/mob/living/simple_mob/slime/xenobio/proc/inherit_information(mob/living/simple_mob/slime/xenobio/predecessor) as null
	if(!predecessor || !predecessor.slime_state || !slime_state)
		return
	slime_state.discipline = max(predecessor.slime_state.discipline - 1, 0)
	slime_state.obedience = max(predecessor.slime_state.obedience - 1, 0)
	slime_state.resentment = max(predecessor.slime_state.resentment - 1, 0)
	slime_state.rabid = predecessor.slime_state.rabid

/mob/living/simple_mob/slime/xenobio/examine(mob/user)
	. = ..()
	if(slime_state)
		if(slime_state.rabid)
			. += "It seems very, very angry and upset."
		else if(slime_state.obedience >= 5)
			. += "It looks rather obedient."
		else if(slime_state.discipline)
			. += "It has been subjugated by force, at least for now."

/mob/living/simple_mob/slime/xenobio/update_mood()
	var/new_mood = mood
	var/pacified = FALSE
	var/obedient = 0
	if(incapacitated(INCAPACITATION_DISABLED))
		new_mood = "sad"
		pacified = TRUE
	else if(harmless)
		new_mood = ":33"
		pacified = TRUE
	else if(slime_state)
		if(slime_state.rabid)
			new_mood = "angry"
		else if(ai_brain?.primary_target())
			new_mood = "mischevous"
		else if(slime_state.discipline)
			new_mood = "pout"
			pacified = TRUE
		else
			new_mood = ":3"
			pacified = TRUE
		obedient = slime_state.obedience
	else
		new_mood = ":3"
		pacified = TRUE
	if(obedient < 5)
		pacified = FALSE
	set_mood(new_mood)
	if(!client)
		if(mob_rules_of(src).faction != FACTION_SLIME)
			update_allowed_vore_types(TRUE)
		else if(mood == "angry")
			update_allowed_vore_types(FALSE, harmless)
		else
			update_allowed_vore_types(pacified, harmless)

// Feral slime — also needs to know about discipline (just in case the AI is
// somehow checking it). Feral slimes don't have slime_state; they only need
// the discipline=0 path so existing checks work.

/mob/living/simple_mob/slime/feral

CAPABILITIES(/mob/living/simple_mob/slime/feral)
	configure(living_rules(use_modern_ai = TRUE))

// Feral slimes inherit hostile defaults; brain handles combat. No discipline
// system on them — they always fight. The legacy feral.dm Initialize hooks
// already set up faction etc.
