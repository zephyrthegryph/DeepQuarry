// Modern-AI port for /mob/living/simple_mob/animal/sif/kururak — Sivian
// pack-hunting felinids whose aggression is driven by a pack "instinct" /
// "ace" hierarchy.
//
// Legacy AI: /datum/ai_holder/simple_mob/intentional/kururak
//   hostile = FALSE, retaliate = TRUE, cooperative = TRUE, can_flee = TRUE,
//   flee_when_dying = TRUE.
//
//   handle_special_strategical(): recomputed the pack hierarchy every strategic
//     tick — the kururak with the highest `instinct` gets the /datum/body_effect/ace
//     buff (via pack_gauge()/detect_instinct()), everyone else follows the ace,
//     and ONLY an ace becomes hostile (hunts on sight). Non-aces stay passive
//     and only retaliate.
//   pre_special_attack(): chose the stance — GRAB if adjacent (rending strike),
//     DISARM if the target is a flashable carbon/silicon (tail flash), else HURT.
//   do_special_attack(): I_DISARM -> tail_flash, I_GRAB -> rending_strike. Gated
//     by should_special_attack() == has the ace buff.
//   post_melee_attack(): an ace calls for pack help after landing a melee hit.
//
// The helper procs (tail_flash, rending_strike, detect_instinct, pack_gauge,
// do_special_attack, should_special_attack) all still live on the kururak mob
// and are reused verbatim.

/mob/living/simple_mob/animal/sif/kururak

TYPE_TABLE(/mob/living/simple_mob/animal/sif/kururak, get_ai_behaviors, list( \
	/datum/ai_behavior/kururak_pack_instinct, \
	/datum/ai_behavior/kururak_special, \
	/datum/ai_behavior/kururak_pack_rally, \
	/datum/ai_behavior/melee_attack, \
	/datum/ai_behavior/maul_unconscious, \
	/datum/ai_behavior/approach_threat, \
	/datum/ai_behavior/retaliate_to_attacker, \
	/datum/ai_behavior/follow_leader, \
	/datum/ai_behavior/flee_low_hp, \
	/datum/ai_behavior/idle_wander, \
	/datum/ai_behavior/idle_speak, \
))

// ---------------------------------------------------------------------------
// Pack instinct — the strategic hierarchy tick. Background-priority (runs even
// with no threat) and slow-cooldowned so it just keeps the ace/follow state
// fresh. Mirrors legacy handle_special_strategical().
// ---------------------------------------------------------------------------

/datum/ai_behavior/kururak_pack_instinct
	name = "assess pack instinct"
	priority_class = BEHAVIOR_PRIORITY_BACKGROUND
	target_kind = TARGET_NONE
	no_threat_required = TRUE
	cooldown = 4 SECONDS

/datum/ai_behavior/kururak_pack_instinct/applicable_to(mob/living/owner)
	return istype(owner, /mob/living/simple_mob/animal/sif/kururak)

/datum/ai_behavior/kururak_pack_instinct/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/controlled_mob = brain.holder
	if(!istype(controlled_mob, /mob/living/simple_mob/animal/sif/kururak))
		return null
	var/mob/living/simple_mob/animal/sif/kururak/K = controlled_mob
	// Always worth a tiny score so it cycles in when nothing else is running.
	return AI_RESULT(1, K)

/datum/ai_behavior/kururak_pack_instinct/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/controlled_mob = brain.holder
	if(!istype(controlled_mob, /mob/living/simple_mob/animal/sif/kururak))
		return BEHAVIOR_FAILED
	var/mob/living/simple_mob/animal/sif/kururak/K = controlled_mob
	// Recompute the ace buff (highest instinct in range gets it).
	var/mob/living/simple_mob/animal/sif/kururak/highest = K.detect_instinct()
	if(highest == K)
		K.apply_body_effect(/datum/body_effect/ace, 60 SECONDS)
	else
		K.remove_body_effect(/datum/body_effect/ace)

	var/has_ace = K.has_body_effect(/datum/body_effect/ace)
	brain.set_alpha(has_ace) // the ace is the pack's alpha: +30 authority at the leader election
	if(K.obey_pack_rule)
		if(has_ace)
			// The pack leader never follows another kururak.
			brain.set_leader(null)
		else if(highest && highest != K)
			brain.set_leader(highest)

	// Only an ace hunts on sight; everyone else stays passive (retaliate-only).
	K.ai_attack_on_sight = has_ace
	return BEHAVIOR_DONE

// ---------------------------------------------------------------------------
// Special attack — tail flash (disarm) or rending strike (grab). Picks the
// intent the way legacy pre_special_attack() did, then routes through the
// mob's own special_attack_target -> do_special_attack pipeline.
// ---------------------------------------------------------------------------

/datum/ai_behavior/kururak_special
	name = "kururak special strike"
	priority_class = BEHAVIOR_PRIORITY_OVERRIDE
	target_kind = TARGET_MOB

/datum/ai_behavior/kururak_special/applicable_to(mob/living/owner)
	return istype(owner, /mob/living/simple_mob/animal/sif/kururak)

/datum/ai_behavior/kururak_special/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/simple_mob/animal/sif/kururak/K = brain.holder
	var/mob/threat = brain.primary_target()
	if(!istype(K) || !threat)
		return null
	// can_special_attack covers range + special_attack_cooldown;
	// should_special_attack requires the ace buff (only the leader specials).
	if(!K.can_special_attack(threat) || !K.should_special_attack(threat))
		return null
	return AI_RESULT(70, threat)

/datum/ai_behavior/kururak_special/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/simple_mob/animal/sif/kururak/K = brain.holder
	if(!istype(K) || !isliving(target))
		return BEHAVIOR_FAILED
	var/mob/living/L = target
	// Intent selection, faithful to legacy pre_special_attack():
	//   GRAB (rending strike) if adjacent — armor-ignoring agonizing wound.
	//   DISARM (tail flash) if the victim has unprotected eyes / is a borg.
	//   else HURT.
	var/stance = I_HURT
	if(K.Adjacent(L))
		stance = I_GRAB
	if(iscarbon(L))
		var/mob/living/carbon/C = L
		if(!C.eyecheck() && stance != I_GRAB)
			stance = I_DISARM
	if(issilicon(L) && stance != I_GRAB)
		stance = I_DISARM
	brain.perform_attack_op(K, L, "mob_attacks.special", null, stance)
	STAMP(brain, last_attack_at, CLOCK_WORLD)
	return BEHAVIOR_DONE

// ---------------------------------------------------------------------------
// Pack rally — an ace calls for help after melee, like legacy
// post_melee_attack() -> request_help(). Triggered by landing a hit on a
// threat; cheap re-use of the generic call_for_help mechanics but gated on the
// ace buff so only the leader rallies.
// ---------------------------------------------------------------------------

/datum/ai_behavior/kururak_pack_rally
	name = "rally the pack"
	priority_class = BEHAVIOR_PRIORITY_NORMAL
	target_kind = TARGET_MOB
	cooldown = 15 SECONDS

/datum/ai_behavior/kururak_pack_rally/applicable_to(mob/living/owner)
	return istype(owner, /mob/living/simple_mob/animal/sif/kururak)

/datum/ai_behavior/kururak_pack_rally/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/simple_mob/animal/sif/kururak/K = brain.holder
	var/mob/threat = brain.primary_target()
	if(!istype(K) || !threat)
		return null
	if(!K.has_body_effect(/datum/body_effect/ace))
		return null
	if(!length(brain.known_friendlies()))
		return null
	// Only worth rallying once we're actually in a fight (recently swung).
	if(ELAPSED(brain, last_attack_at, CLOCK_WORLD) > 5 SECONDS)
		return null
	return AI_RESULT(48, threat)

/datum/ai_behavior/kururak_pack_rally/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/simple_mob/animal/sif/kururak/K = brain.holder
	if(!istype(K) || !isliving(target))
		return BEHAVIOR_FAILED
	act_message(K, null, others = span_warning("%U% yowls, calling the pack!"))
	for(var/mob/living/ally as anything in brain.known_friendlies())
		if(!ally.ai_brain)
			continue
		ally.ai_brain.add_personal(target, DISPOSITION_HOSTILE, 60 SECONDS, "pack rally")
	return BEHAVIOR_DONE
