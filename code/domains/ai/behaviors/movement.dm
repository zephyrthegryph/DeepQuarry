// Movement behaviors. None of these deal damage; they reposition the mob.

// --- Approach ----------------------------------------------------------------
// Walk toward primary_threat until adjacent. Always available when there's a
// threat we can't yet attack. Scored low so any attack behavior preempts it.

/datum/ai_behavior/approach_threat
	name = "approach"
	priority_class = BEHAVIOR_PRIORITY_NORMAL
	target_kind = TARGET_MOB
	eval_triggers = list(AI_TRIGGER_TARGET_CHANGED)
	cooldown = 0

/datum/ai_behavior/approach_threat/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/threat = brain.primary_target()
	if(!threat)
		return null
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return null
	if(owner.Adjacent(threat))
		return null  // already in range; let melee_attack pick instead
	return AI_RESULT(10, threat)

/datum/ai_behavior/approach_threat/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	return BEHAVIOR_CONTINUE

/datum/ai_behavior/approach_threat/tick(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target || QDELETED(target))
		return BEHAVIOR_FAILED
	if(owner.Adjacent(target))
		brain.clear_path()
		return BEHAVIOR_DONE
	// Smart A* step; falls back gracefully when pathing fails.
	if(!brain.smart_step_toward(target))
		// One direct step as a backup so we don't stall in open space.
		brain.act_step(target)
	return BEHAVIOR_CONTINUE

// --- Idle wander -------------------------------------------------------------

/datum/ai_behavior/idle_wander
	name = "wander"
	priority_class = BEHAVIOR_PRIORITY_IDLE
	target_kind = TARGET_NONE
	no_threat_required = TRUE
	instant = TRUE

/datum/ai_behavior/idle_wander/evaluate(datum/ai_brain/brain, atom/source)
	if(brain.primary_target())
		return null  // not idle if there's a threat
	if(!brain.wander)
		return null  // honor the legacy wander toggle
	return AI_RESULT(1, brain.holder)

/// One wander step now and then, done in the run that picked it: a brain with nothing to do needs no tick of its own for it.
/datum/ai_behavior/idle_wander/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return BEHAVIOR_FAILED
	if(prob(35))
		var/turf/T = exterior_get_step(owner, pick(GLOB.cardinal))
		if(T && !T.density)
			brain.act_step(T)
	return BEHAVIOR_DONE

// --- Flee at low HP ---------------------------------------------------------
// Runs away from primary_threat. Engages on low HP or when called via signal.

/datum/ai_behavior/flee_low_hp
	name = "flee"
	priority_class = BEHAVIOR_PRIORITY_INTERRUPT
	target_kind = TARGET_MOB
	eval_triggers = list(AI_TRIGGER_LOW_HEALTH, AI_TRIGGER_DAMAGE_TAKEN)
	cooldown = 3 SECONDS

/datum/ai_behavior/flee_low_hp/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return null
	var/hp_frac = owner.vitality()
	if(hp_frac > LOW_HP_THRESHOLD)
		return null
	var/mob/threat = brain.primary_target()
	if(!threat)
		return null
	// Score grows as HP drops. At 0% HP and a NEMESIS attacker, this is decisive.
	var/score = (LOW_HP_THRESHOLD - hp_frac) * 200
	return AI_RESULT(score, threat)

/datum/ai_behavior/flee_low_hp/tick(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target)
		return BEHAVIOR_FAILED
	if(exterior_dist(owner, target) >= 8)
		return BEHAVIOR_DONE  // far enough
	var/turf/away = get_step_away(owner, target)
	if(away && !away.density)
		brain.act_step(away)
	return BEHAVIOR_CONTINUE
