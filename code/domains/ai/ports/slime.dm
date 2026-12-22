// Modern-AI port for xenobio + feral slimes.
//
// Combat AI lives entirely on the brain. Discipline / voice-command / grudge
// state lives on /datum/slime_state (slime_state.dm). The legacy
// /datum/ai_holder/simple_mob/xenobio_slime is gone.
//
// The xenobio code (discipline.dm, xenobio.dm, slime potions, slime scanner)
// reads slime_state directly via the slime mob's proxy procs.

/mob/living/simple_mob/slime

CAPABILITIES(/mob/living/simple_mob/slime/xenobio)
	op("reproduce", menu(button = "Reproduce", desc = "Split into new slimes, once you are big and fed enough."), label("Reproduce"), needs(req_self(), req(PROC_REF(reproduce_ready))), then(PROC_REF(reproduce_op)))
	op("evolve", menu(button = "Evolve", desc = "Grow into an adult slime."), label("Evolve"), needs(req_self(), req(PROC_REF(evolve_ready))), then(PROC_REF(evolve_op)))
	configure(living_rules(max_nutrition = 1000))
	ref_one(nameof(victim), /mob/living)
	ref_one(nameof(predecessor), /mob/living/simple_mob/slime/xenobio)
	on_change(nameof(is_adult), ANY, then(PROC_REF(sync_slime_sprites)))
	on_change(nameof(consuming), ANY, then(PROC_REF(sync_slime_sprites)))
	owns_one(nameof(slime_state), /datum/slime_state, starts = /datum/slime_state)
	param(nameof(predecessor), pos = 1, apply = PROC_REF(inherit_made), keep = FALSE)
	op("wrestle_off", hand(), ungated(), when(req_empty_hand()), stance(I_HELP, I_DISARM, I_HURT), priority(OP_PRIORITY_PART), label("Wrestle it off"), when_proc(PROC_REF(eating_someone)), then(PROC_REF(xenoslime_wrestle_off)))
	// every slime of a colour shares its mutation table; each is numbered and named for it
	per_type(nameof(slime_mutation), TYPE_PROC_REF(/datum, per_type_own))
	rolls(nameof(number), range_of(1, 1000))
	rolls(nameof(name), PROC_REF(roll_slime_name), from = list(nameof(number)), when = not(nameof(harmless)))
	rolls(nameof(real_name), PROC_REF(roll_real_name), from = list(nameof(name)), when = not(nameof(harmless)))


/mob/living/simple_mob/slime/hear_say(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb = "says" as text, italics = 0 as num, mob/speaker = null, sound/speech_sound, sound_vol as num)
	. = ..()
	if(istype(src, /mob/living/simple_mob/slime/xenobio))
		var/mob/living/simple_mob/slime/xenobio/X = src
		if(X.slime_state)
			X.slime_state.on_hear_say(speaker, multilingual_to_message(message_pieces))

TYPE_TABLE(/mob/living/simple_mob/slime, get_ai_behaviors, list( \
	/datum/ai_behavior/slime_evolve_reproduce, \
	/datum/ai_behavior/approach_threat, \
	/datum/ai_behavior/slime_smart_attack, \
	/datum/ai_behavior/ranged_attack, \
	/datum/ai_behavior/retaliate_to_attacker, \
	/datum/ai_behavior/idle_wander, \
))

TYPE_TABLE(/mob/living/simple_mob/slime, get_ai_target_selectors, list( \
		/datum/target_selector/slime_prefer_food, \
		/datum/target_selector/closest, \
	))

// ---------------------------------------------------------------------------
// Slime-aware target selector.
// ---------------------------------------------------------------------------

/datum/target_selector/slime_prefer_food

/datum/target_selector/slime_prefer_food/select(datum/ai_brain/brain, list/candidates /*: list(/mob/living) */)
	if(!length(candidates))
		return null
	var/datum/slime_state/state = null
	if(istype(brain.holder, /mob/living/simple_mob/slime/xenobio))
		var/mob/living/simple_mob/slime/xenobio/X = brain.holder
		state = X.slime_state
	// First pass: any monkey is preferred food.
	for(var/mob/living/M as anything in candidates)
		if(!ishuman(M))
			continue
		var/mob/living/carbon/human/H = M
		if(istype(H.species, /datum/species/monkey))
			return H
	// Second pass: filter out prometheans the slime has no grudge against.
	var/list/filtered /*: list(/mob/living) */ = list()
	for(var/mob/living/M as anything in candidates)
		if(ishuman(M))
			var/mob/living/carbon/human/H = M
			if(H.species?.is_slime_bodied && state && !(H in state.grudges))
				continue
		filtered += M
	if(!length(filtered))
		return null
	var/datum/target_selector/closest_selector = get_selector(/datum/target_selector/closest)
	return closest_selector.select(brain, filtered)

// ---------------------------------------------------------------------------
// Smart attack — intent switching based on target state.
// ---------------------------------------------------------------------------

/datum/ai_behavior/slime_smart_attack
	name = "slime smart attack"
	priority_class = BEHAVIOR_PRIORITY_NORMAL
	target_kind = TARGET_MOB
	min_range = 0
	max_range = 1

/datum/ai_behavior/slime_smart_attack/applicable_to(mob/living/owner)
	return istype(owner, /mob/living/simple_mob/slime)

/datum/ai_behavior/slime_smart_attack/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/simple_mob/slime/SM = brain.holder
	var/mob/threat = brain.primary_target()
	if(!SM || !threat || !SM.Adjacent(threat))
		return null
	if(!SM.checkClickCooldown())
		return null
	// Disciplined non-rabid slimes refuse to attack.
	if(istype(SM, /mob/living/simple_mob/slime/xenobio))
		var/mob/living/simple_mob/slime/xenobio/X = SM
		if(X.slime_state && X.slime_state.discipline && !X.slime_state.rabid)
			SM.set_use_stance(I_HELP)
			return null
	return AI_RESULT(45, threat)

/datum/ai_behavior/slime_smart_attack/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/controlled_mob = brain.holder
	if(!istype(controlled_mob, /mob/living/simple_mob/slime))
		return BEHAVIOR_FAILED
	var/mob/living/simple_mob/slime/SM = controlled_mob
	if(istype(SM, /mob/living/simple_mob/slime/xenobio) && isliving(target))
		var/mob/living/L = target
		var/mob/living/simple_mob/slime/xenobio/my_slime = SM
		var/always_stun = my_slime.slime_state && my_slime.slime_state.always_stun
		if((!L.lying && prob(30 + (my_slime.power_charge * 7))) || (!L.lying && always_stun))
			my_slime.set_use_stance(I_DISARM)
		else if(!my_slime.consume_refusal(L) && L.lying)
			my_slime.set_use_stance(I_GRAB)
		else
			my_slime.set_use_stance(I_HURT)
	brain.perform_attack_op(SM, target, "mob_attacks.melee")
	STAMP(brain, last_attack_at, CLOCK_WORLD)
	return BEHAVIOR_DONE

// ---------------------------------------------------------------------------
// Evolve / reproduce — also ticks discipline decay so the slime calms over time.
// ---------------------------------------------------------------------------

/datum/ai_behavior/slime_evolve_reproduce
	name = "slime evolve / reproduce"
	priority_class = BEHAVIOR_PRIORITY_BACKGROUND
	target_kind = TARGET_NONE
	no_threat_required = TRUE

/datum/ai_behavior/slime_evolve_reproduce/applicable_to(mob/living/owner)
	return istype(owner, /mob/living/simple_mob/slime/xenobio)

/datum/ai_behavior/slime_evolve_reproduce/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/controlled_mob = brain.holder
	if(!istype(controlled_mob, /mob/living/simple_mob/slime/xenobio))
		return null
	var/mob/living/simple_mob/slime/xenobio/my_slime = controlled_mob
	// Tick discipline decay every slow evaluate (~2s).
	if(my_slime.slime_state)
		my_slime.slime_state.discipline_decay()
	if(my_slime.amount_grown < 10)
		return null
	return AI_RESULT(2, my_slime)

/datum/ai_behavior/slime_evolve_reproduce/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/simple_mob/slime/xenobio/my_slime = brain.holder
	if(my_slime.is_adult)
		my_slime.reproduce()
	else
		my_slime.evolve()
	return BEHAVIOR_DONE
