// /datum/slime_state — discipline + voice-command + grudges state for xenobio
// slimes. Replaces the equivalent fields/procs on the deleted
// /datum/ai_holder/simple_mob/xenobio_slime.
//
// Lives on the slime mob (var/datum/slime_state/slime_state). The brain reads
// from it; the xenobio system reads from it. Voice commands (on_hear_say) are
// dispatched here.

/mob/living/simple_mob/slime/xenobio
	var/datum/slime_state/slime_state = null

/datum/slime_state
	var/tmp/mob/living/simple_mob/slime/xenobio/holder
	var/rabid = FALSE as num
	var/discipline = 0 as num
	var/resentment = 0 as num
	var/obedience = 0 as num
	var/always_stun = FALSE as num
	/// Discipline decays by at most one step per discipline_decay_time.
	COOLDOWN_DECLARE(discipline_decay_cooldown)
	var/discipline_decay_time = 5 SECONDS as num
	var/list/grudges = null /* lazylist of /mob/living/carbon/human */ //: list(/mob/living/carbon/human)

CAPABILITIES(/datum/slime_state)
	ref_one(nameof(holder), /mob/living/simple_mob/slime/xenobio)

/datum/slime_state/New(mob/living/simple_mob/slime/xenobio/owner)
	if(!owner)
		stack_trace("slime_state instantiated with no owner")
		spent(src)
		return
	rel_set(src, nameof(holder), owner)
	..()

// ---------------------------------------------------------------------------
// Discipline math (formerly /datum/ai_holder/simple_mob/xenobio_slime).
// ---------------------------------------------------------------------------

/datum/slime_state/proc/is_justified_to_discipline() as num
	if(!holder() || holder().stat >= UNCONSCIOUS || holder().incapacitated(INCAPACITATION_DISABLED))
		return FALSE
	if(rabid)
		return TRUE
	if(holder().ai_brain?.primary_target())
		var/mob/threat = holder().ai_brain.primary_target()
		if(ishuman(threat))
			var/mob/living/carbon/human/H = threat
			if(istype(H.species, /datum/species/monkey))
				return FALSE  // monkeys are food
		return TRUE
	return FALSE

/datum/slime_state/proc/adjust_discipline(amount as num, silent as num) as null
	if(amount > 0)
		if(rabid)
			return
		if(holder().untamable)
			holder().say("Grrr...")
			holder().apply_body_effect(/datum/body_effect/berserk, 30 SECONDS)
			enrage()
		var/justified = is_justified_to_discipline()
		if(holder().ai_brain)
			holder().ai_brain.lose_target()
		if(justified)
			obedience++
			if(!silent)
				holder().say(pick("Fine...", "Okay...", "Sorry...", "I yield...", "Mercy..."))
		else
			if(prob(resentment * 20))
				enrage()
				holder().say(pick("Evil...", "Kill...", "Tyrant..."))
			else
				if(!silent)
					holder().say(pick("Why...?", "I don't understand...?", "Cruel...", "Stop...", "Nooo..."))
			resentment++
	discipline = between(0, discipline + amount, 10)
	holder().update_mood()

/datum/slime_state/proc/enrage() as null
	if(holder().harmless)
		return
	rabid = TRUE
	holder().update_mood()
	holder().visible_message(span_danger("\The [holder()] enrages!"))

/datum/slime_state/proc/relax() as null
	if(holder().harmless)
		return
	if(rabid)
		rabid = FALSE
		holder().update_mood()
		holder().visible_message(span_danger("\The [holder()] calms down."))

/datum/slime_state/proc/pacify() as null
	if(holder().ai_brain)
		holder().ai_brain.lose_target()
		holder().ai_brain.set_attack_on_sight(FALSE)
	rabid = FALSE
	holder().set_use_stance(I_HELP)

// ---------------------------------------------------------------------------
// Command logic — returns SLIME_COMMAND_* code or FALSE.
// ---------------------------------------------------------------------------

/datum/slime_state/proc/can_command(mob/living/commander) as num
	if(rabid)
		return FALSE
	if(!holder().ai_brain?.get_hostile())
		return SLIME_COMMAND_OBEY
	if(holder().IIsAlly(commander))
		return SLIME_COMMAND_FACTION
	if(discipline > resentment && obedience >= 5)
		return SLIME_COMMAND_OBEY
	return FALSE

// ---------------------------------------------------------------------------
// Decay tick — called from the slime evolve/reproduce behavior on slow tick.
// ---------------------------------------------------------------------------

/datum/slime_state/proc/discipline_decay() as null
	if(discipline > 0 && COOLDOWN_FINISHED(src, discipline_decay_cooldown))
		if(!prob(75 + (obedience * 5)))
			adjust_discipline(-1)
			COOLDOWN_START(src, discipline_decay_cooldown, discipline_decay_time)

// ---------------------------------------------------------------------------
// Voice command handler — bound via hear_say re-open.
// ---------------------------------------------------------------------------

/datum/slime_state/proc/on_hear_say(mob/living/speaker, message as text) as null
	if(!speaker || !speaker.client)
		return
	if(!(findtext(message, num2text(holder().number)) || findtext(message, holder().name) || findtext(message, "slimes")))
		return

	if(findtext(message, "hello") || findtext(message, "hi") || findtext(message, "greetings"))
		delayed_say(holder(), pick("Hello...", "Hi..."), speaker)

	if(findtext(message, "follow") || findtext(message, "come with me"))
		if(!can_command(speaker))
			delayed_say(holder(), pick("No...", "I won't follow..."), speaker)
			return
		delayed_say(holder(), "Yes... I follow \the [speaker]...", speaker)
		holder().ai_brain?.set_follow(speaker)

	if(findtext(message, "squish"))
		if(!can_command(speaker))
			delayed_say(holder(), "No...", speaker)
			return
		after(holder(), rand(1 SECOND, 2 SECONDS), GLOBAL_PROC_REF(slime_obeys_squish), with = list(holder()))

	if(findtext(message, "stop") || findtext(message, "halt") || findtext(message, "cease"))
		if(holder().victim)
			if(!can_command(speaker) || !is_justified_to_discipline())
				delayed_say(holder(), "No...", speaker)
				return
			delayed_say(holder(), "Fine...", speaker)
			adjust_discipline(1, TRUE)
			holder().stop_consumption()
		if(holder().ai_brain?.primary_target())
			if(!can_command(speaker) || !is_justified_to_discipline())
				delayed_say(holder(), "No...", speaker)
				return
			delayed_say(holder(), "Fine...", speaker)
			adjust_discipline(1, TRUE)
			holder().ai_brain.lose_target()
		var/mob/leader = holder().ai_brain?.get_leader()
		if(leader)
			if(can_command(speaker) || leader == speaker)
				delayed_say(holder(), "Yes... I'll stop...", speaker)
				holder().ai_brain.lose_follow()
			else
				delayed_say(holder(), "No... I'll keep following \the [leader]...", speaker)

/proc/delayed_say(mob/living/speaker, message as text, mob/listener) as null
	after(speaker, rand(0.5 SECONDS, 1.5 SECONDS), TYPE_PROC_REF(/mob, say), with = list(message))

/proc/slime_obeys_squish(mob/living/simple_mob/slime/holder) as null
	if(QDELETED(holder) || holder.stat >= UNCONSCIOUS)
		return
	holder.squish()


/// the holder this refers to (a relation view: null once it is deleted).
/datum/slime_state/proc/holder() as /mob/living/simple_mob/slime/xenobio
	return holder
