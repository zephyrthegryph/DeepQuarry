// Social / signalling behaviors. No damage; communicate intent or pull aggro.

// --- Threaten ---------------------------------------------------------------
// Pre-combat verbal warning. Lets players react before the mob commits to
// engaging. Fires once at the start of combat.

/datum/ai_behavior/threaten
	name = "threaten"
	priority_class = DQ_BEHAVIOR_PRIORITY_NORMAL
	target_kind = DQ_TARGET_MOB
	eval_triggers = list(DQAI_TRIGGER_TARGET_CHANGED)
	cooldown = 20 SECONDS

	var/static/list/threats = list(
		"snarls at",
		"bares its teeth at",
		"hisses at",
		"locks eyes with",
		"growls low at",
	)

/datum/ai_behavior/threaten/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/owner = brain.get_owner()
	var/mob/threat = brain.primary_target()
	if(!owner || !threat)
		return null
	// Only when fresh — high score for one tick after target change, then nothing.
	var/dist = get_dist(owner, threat)
	if(dist > brain.vision_range)
		return null
	// A warning is for someone the mob means to fight: a mob that is not hostile to them (a pet, a docile animal) never warns them,
	// and a mob only warns what it sees itself (a packmate's sighting or a target held through the lose-target grace does not count).
	if(brain.disposition_to(threat) > DQ_DISPOSITION_HOSTILE)
		brain.trace("threaten suppressed: not hostile to [threat]")
		return null
	if(!(threat in view(brain.vision_range, owner)))
		brain.trace("threaten suppressed: cannot see [threat]")
		return null
	return DQAI_RESULT(45, threat)

/datum/ai_behavior/threaten/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	if(. == DQ_BEHAVIOR_FAILED)
		return
	var/mob/living/owner = brain.get_owner()
	brain.trace("threaten fired at [target]")
	act_message(owner, target, others = span_warning("%U% [pick(threats)] %T%!"))
	return DQ_BEHAVIOR_DONE

// --- Call for help ----------------------------------------------------------
// Broadcasts an ally-distress signal so faction-mates in range converge.

/datum/ai_behavior/call_for_help
	name = "call for help"
	priority_class = DQ_BEHAVIOR_PRIORITY_NORMAL
	target_kind = DQ_TARGET_MOB
	eval_triggers = list(DQAI_TRIGGER_DAMAGE_TAKEN)
	cooldown = 30 SECONDS

/datum/ai_behavior/call_for_help/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/threat = brain.primary_target()
	if(!threat)
		return null
	// Only worth calling if there are allies nearby.
	if(!length(brain.known_friendlies()))
		return null
	return DQAI_RESULT(50, threat)

/datum/ai_behavior/call_for_help/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	if(. == DQ_BEHAVIOR_FAILED)
		return
	var/mob/living/owner = brain.get_owner()
	brain.perform_attack_op(owner, owner, "mob_attacks.alarm")
	// The pack rallies as one: every packmate takes the attacker as a grudge and the order is on record.
	brain.pack?.rally(target, owner, 60 SECONDS)
	// Allies seen who are not in the pack: forward the attacker so they upgrade them to HOSTILE.
	for(var/mob/living/ally as anything in brain.known_friendlies())
		if(!ally.ai_brain || ally.ai_brain.pack == brain.pack)
			continue
		ally.ai_brain.add_personal(target, DQ_DISPOSITION_HOSTILE, 60 SECONDS, "ally distress")
	return DQ_BEHAVIOR_DONE
