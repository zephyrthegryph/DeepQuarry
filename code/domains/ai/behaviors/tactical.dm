// Tactical / movement-modifier behaviors.
//
// These behaviors take advantage of the brain's A* pathing and the
// post-attack / damage-event signal hooks to give each archetype the texture
// of its legacy AI subtype (kiting, hit-and-run, evasive juke, etc).
// All are opt-in: mobs that want them list them in their get_ai_behaviors type table.

// --- Evasive juke ----------------------------------------------------------
// Step into an adjacent random cardinal after each completed melee attack.
// Used by /datum/ai_holder/simple_mob/melee/evasive in the legacy system.
// Triggered on the damage-taken-by-attacker signal — see start().

/datum/ai_behavior/evasive_juke
	name = "juke"
	priority_class = BEHAVIOR_PRIORITY_INTERRUPT
	target_kind = TARGET_MOB
	cooldown = 0
	// Fires every fast tick once primary_threat exists; the score gating
	// keeps it from running unless we just attacked.
	eval_triggers = list(AI_TRIGGER_TARGET_CHANGED)

/datum/ai_behavior/evasive_juke/evaluate(datum/ai_brain/brain, atom/source)
	// Only relevant immediately after a melee strike.
	if(!brain.primary_target())
		return null
	if(!brain.last_attack_at || ELAPSED(brain, last_attack_at, CLOCK_WORLD) > 4)
		return null
	if(brain.last_juke_at == brain.last_attack_at)
		return null
	var/mob/living/owner = brain.get_owner()
	if(!owner || !owner.Adjacent(brain.primary_target()))
		return null
	return AI_RESULT(70, brain.primary_target())

/datum/ai_behavior/evasive_juke/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return BEHAVIOR_FAILED
	brain.last_juke_at = brain.last_attack_at
	var/turf/T = exterior_get_step(owner, pick(GLOB.alldirs))
	if(T && !T.density)
		brain.act_step(T)
	owner.face_atom(target)
	return BEHAVIOR_DONE

// --- Kiting ----------------------------------------------------------------
// After firing a ranged attack, back away if the target is too close. Mirrors
// /datum/ai_holder/simple_mob/ranged/kiting.

/datum/ai_behavior/kite_away
	name = "kite"
	priority_class = BEHAVIOR_PRIORITY_INTERRUPT
	target_kind = TARGET_MOB
	eval_triggers = list(AI_TRIGGER_TARGET_CHANGED)
	/// Tile distance below which we want to back off.
	var/kite_distance = 4 as num

/datum/ai_behavior/kite_away/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/threat = brain.primary_target()
	if(!threat)
		return null
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return null
	var/dist = exterior_dist(owner, threat)
	if(dist >= kite_distance)
		return null
	// Only kite if we have ranged ability.
	if(istype(owner, /mob/living/simple_mob))
		var/mob/living/simple_mob/SM = owner
		if(!SM.projectiletype)
			return null
	return AI_RESULT(65, threat)

/datum/ai_behavior/kite_away/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target)
		return BEHAVIOR_FAILED
	var/turf/away = get_step_away(owner, target, kite_distance)
	if(away && !away.density)
		brain.act_step(away)
	owner.face_atom(target)
	return BEHAVIOR_DONE

// --- Hit-and-run -----------------------------------------------------------
// After an attack, flee briefly if uncloaked and target isn't stunned.
// Mirrors /datum/ai_holder/simple_mob/melee/hit_and_run.

/datum/ai_behavior/hit_and_run
	name = "hit and run"
	priority_class = BEHAVIOR_PRIORITY_INTERRUPT
	target_kind = TARGET_MOB
	eval_triggers = list(AI_TRIGGER_TARGET_CHANGED)
	cooldown = 5 SECONDS

/datum/ai_behavior/hit_and_run/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/threat = brain.primary_target()
	if(!threat || !ismob(threat))
		return null
	if(!brain.last_attack_at || ELAPSED(brain, last_attack_at, CLOCK_WORLD) > 6)
		return null
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return null
	if(owner.is_cloaked())
		return null  // safe, don't flee
	if(isliving(threat))
		var/mob/living/L = threat
		if(L.incapacitated(INCAPACITATION_DISABLED))
			return null  // target is stunned; keep attacking
	return AI_RESULT(75, threat)

/datum/ai_behavior/hit_and_run/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target)
		return BEHAVIOR_FAILED
	var/turf/away = get_step_away(owner, target)
	if(away && !away.density)
		brain.act_step(away)
	return BEHAVIOR_CONTINUE

/datum/ai_behavior/hit_and_run/tick(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target)
		return BEHAVIOR_FAILED
	if(exterior_dist(owner, target) >= 5)
		return BEHAVIOR_DONE
	var/turf/away = get_step_away(owner, target)
	if(away && !away.density)
		brain.act_step(away)
	return BEHAVIOR_CONTINUE

// --- Pack flee (on dying / outmatched) -------------------------------------
// Pack predators retreat when overmatched or near death. Mirrors
// /datum/ai_holder/simple_mob/melee/pack_mob's flee_when_dying / outmatched.

/datum/ai_behavior/pack_retreat
	name = "pack retreat"
	priority_class = BEHAVIOR_PRIORITY_INTERRUPT
	target_kind = TARGET_MOB
	eval_triggers = list(AI_TRIGGER_LOW_HEALTH, AI_TRIGGER_DAMAGE_TAKEN)
	cooldown = 3 SECONDS

/datum/ai_behavior/pack_retreat/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/owner = brain.get_owner()
	var/mob/threat = brain.primary_target()
	if(!owner || !threat)
		return null
	// A packmate sounded the retreat (an order in force on the pack): the whole pack falls back.
	if(brain.intent_from_others(/datum/ai_intent/retreat))
		return AI_RESULT(110, threat)
	var/dying = owner.vitality() < 0.3
	// "Outmatched" — we have no nearby faction allies and the target is robust.
	var/no_backup = !length(brain.known_friendlies())
	var/outmatched = FALSE
	if(no_backup && isliving(threat))
		var/mob/living/threat_living = threat
		// Absolute toughness remaining: wellness scaled by endurance.
		outmatched = threat_living.vitality() * threat_living.get_endurance() > owner.vitality() * owner.get_endurance()
	if(!dying && !outmatched)
		return null
	return AI_RESULT(120, threat)  // overrides plain flee_low_hp

/datum/ai_behavior/pack_retreat/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	// Falling back is the pack's: the order goes on the pack so every member hears it (and it ends with this member or after eight seconds).
	if(brain.pack && !brain.intent_from_others(/datum/ai_intent/retreat))
		intend(brain.pack, /datum/ai_intent/retreat, target, brain.holder, 8 SECONDS)

/datum/ai_behavior/pack_retreat/tick(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target)
		return BEHAVIOR_FAILED
	if(exterior_dist(owner, target) >= 10)
		return BEHAVIOR_DONE
	var/turf/away = get_step_away(owner, target)
	if(away && !away.density)
		brain.act_step(away)
	return BEHAVIOR_CONTINUE

// --- Return home -----------------------------------------------------------
// Guard-mob walks back to its spawn turf when idle and far from it. Mirrors
// /datum/ai_holder.returns_home semantics.

/datum/ai_behavior/return_home
	name = "return home"
	priority_class = BEHAVIOR_PRIORITY_IDLE
	target_kind = TARGET_TURF
	no_threat_required = TRUE
	/// How far from home triggers a return.
	var/return_threshold = 5 as num

/datum/ai_behavior/return_home/evaluate(datum/ai_brain/brain, atom/source)
	if(brain.primary_target())
		return null  // in combat, don't run home
	var/mob/living/owner = brain.get_owner()
	var/turf/home = brain.home_turf()
	if(!owner || !home || isnull(exterior_deck_dist(owner, home))) // one level, or one exterior route deck across a page seam
		return null
	// Use brain.max_home_distance as override when set; defaults to return_threshold.
	var/threshold = brain.max_home_distance || return_threshold
	if(exterior_dist(owner, home) < threshold)
		return null
	return AI_RESULT(8, home)

/datum/ai_behavior/return_home/tick(datum/ai_brain/brain, atom/target, atom/source)
	if(!target || !brain.holder)
		return BEHAVIOR_FAILED
	if(brain.smart_step_toward(target, 0))
		if(exterior_dist(brain.holder, target) == 0)
			return BEHAVIOR_DONE
		return BEHAVIOR_CONTINUE
	return BEHAVIOR_CONTINUE

// --- Follow leader ---------------------------------------------------------
// Cooperative AI follows the brain.leader handle when not in combat. Used
// for /datum/ai_holder/simple_mob/passive pets and pack-mob fledglings.

/datum/ai_behavior/follow_leader
	name = "follow leader"
	priority_class = BEHAVIOR_PRIORITY_IDLE
	target_kind = TARGET_MOB
	no_threat_required = TRUE
	var/follow_distance = 2 as num

/datum/ai_behavior/follow_leader/evaluate(datum/ai_brain/brain, atom/source)
	if(brain.primary_target())
		return null
	var/mob/leader = brain.get_leader()
	if(!leader)
		return null
	var/mob/living/owner = brain.get_owner()
	if(!owner || isnull(exterior_deck_dist(owner, leader))) // one level, or one exterior route deck across a page seam
		return null
	if(exterior_dist(owner, leader) <= follow_distance)
		return null
	return AI_RESULT(15, leader)

/datum/ai_behavior/follow_leader/tick(datum/ai_brain/brain, atom/target, atom/source)
	if(!target || !brain.holder)
		return BEHAVIOR_FAILED
	if(exterior_dist(brain.holder, target) <= follow_distance)
		return BEHAVIOR_DONE
	brain.smart_step_toward(target, follow_distance)
	return BEHAVIOR_CONTINUE
