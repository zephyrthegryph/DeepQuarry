// Fluffball port — restores the skittish "flee everything, tail-pounce when
// cornered" behavior from the deleted
// /datum/ai_holder/simple_mob/hostile/fluffball.
//
// Legacy flavor, faithfully reconstructed:
//   * Anxious prey-animal: not an on-sight aggressor. It flees from any nearby
//     creature (vision_range was a tight 3). It does NOT flee from anyone who
//     just gave it food (the gift-friend list) — that survives as a personal
//     FRIENDLY entry set in the mob's attackby (already in fluffball.dm), and
//     friendlies aren't in the brain's visible_hostiles, so they never trigger
//     a flee.
//   * When a fleer gets cornered (adjacent), it whirls and tail-pounces, which
//     swallows edible prey. The mob's own PounceTarget override handles the
//     eat; this port just calls it when adjacent, mirroring flee_from_target().
//   * People CARRYING food are ignored (the legacy find_target skipped targets
//     holding a food item). Reproduced in the flee behavior's candidate filter.
//
// Net effect: a fluffball runs away from you, and if you trap it against a
// wall it tail-whips/eats you, unless you're holding food — then it's calm.

/mob/living/simple_mob/vore/fluffball
	// Not an on-sight predator; it reacts to proximity by fleeing, not chasing.
	ai_attack_on_sight = FALSE

TYPE_TABLE(/mob/living/simple_mob/vore/fluffball, get_ai_behaviors, list( \
	/datum/ai_behavior/fluffball_flee_pounce, \
	/datum/ai_behavior/retaliate_to_attacker, \
	/datum/ai_behavior/idle_wander, \
	/datum/ai_behavior/idle_speak, \
))

// ---------------------------------------------------------------------------
// Flee + corner-pounce.
//
// The brain's visible_hostiles only contains mobs it's disposed to engage. A
// passive fluffball has no on-sight hostiles, so we scan view() directly for
// any nearby creature to be scared of, the way the legacy holder did. We skip
// food-carriers (calming) and gift-friends (FRIENDLY personal entries).
// ---------------------------------------------------------------------------

/datum/ai_behavior/fluffball_flee_pounce
	name = "skittish flee"
	priority_class = BEHAVIOR_PRIORITY_INTERRUPT
	target_kind = TARGET_MOB
	no_threat_required = TRUE
	/// How close another creature has to be to spook the fluffball.
	var/spook_range = 3 as num
	/// How far it tries to flee.
	var/flee_distance = 5 as num

/datum/ai_behavior/fluffball_flee_pounce/applicable_to(mob/living/owner)
	return istype(owner, /mob/living/simple_mob/vore/fluffball)

/// Find the nearest creature the fluffball should flee from. Skips food-carriers
/// and anyone it's friendly toward (gift-givers, faction-mates).
/datum/ai_behavior/fluffball_flee_pounce/proc/find_scary(datum/ai_brain/brain) as /mob/living
	var/mob/living/controlled_mob = brain.holder
	if(!istype(controlled_mob, /mob/living/simple_mob/vore/fluffball))
		return null
	var/mob/living/simple_mob/vore/fluffball/F = controlled_mob
	var/mob/living/best = null
	var/best_dist = INFINITY
	for(var/mob/living/L in exterior_seen(spook_range, F))
		if(L == F || L.stat >= DEAD)
			continue
		// Calm around food-bearers — they might feed it.
		if(ishuman(L))
			var/mob/living/carbon/human/H = L
			if(istype(H.get_active_hand(), /obj/item/reagent_containers/food) || istype(H.get_inactive_hand(), /obj/item/reagent_containers/food))
				continue
		// Friendly toward us (gift-giver / faction-mate)? Not scary.
		if(brain.disposition_to(L) >= DISPOSITION_FRIENDLY)
			continue
		var/d = exterior_dist(F, L)
		if(d < best_dist)
			best_dist = d
			best = L
	return best

/datum/ai_behavior/fluffball_flee_pounce/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/scary = find_scary(brain)
	if(!scary)
		return null
	return AI_RESULT(80, scary)

/datum/ai_behavior/fluffball_flee_pounce/start(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/owner = brain.get_owner()
	if(!owner || !target)
		return BEHAVIOR_FAILED
	owner.face_atom(target)
	return BEHAVIOR_CONTINUE

/datum/ai_behavior/fluffball_flee_pounce/tick(datum/ai_brain/brain, atom/target, atom/source)
	var/mob/living/simple_mob/vore/fluffball/F = brain.holder
	if(!istype(F) || QDELETED(target) || !isliving(target))
		return BEHAVIOR_FAILED
	var/mob/living/prey = target
	// Re-check that this creature is still worth fearing; otherwise calm down.
	if(prey.stat >= DEAD || exterior_dist(F, prey) > F.ai_brain?.vision_range)
		return BEHAVIOR_DONE
	// Cornered: whirl and tail-pounce. The mob's PounceTarget override eats
	// edible prey and applies the weaken; otherwise it just bops them.
	if(exterior_dist(F, prey) <= 1)
		if(F.will_eat(prey) && F.CanPounceTarget(prey))
			F.face_atom(prey)
			F.PounceTarget(prey)
			return BEHAVIOR_CONTINUE
	// Otherwise keep running.
	brain.act_step_away(prey, flee_distance)
	F.face_atom(prey)
	return BEHAVIOR_CONTINUE
