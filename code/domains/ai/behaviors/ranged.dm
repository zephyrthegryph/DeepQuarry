// Ranged combat behaviors.

// --- Basic ranged attack (mob's innate projectile) --------------------------
// Mirrors the existing simple_mob shoot_target() path. Used when the mob has
// a projectiletype set on itself (not a held gun).

/datum/ai_behavior/ranged_attack
	name = "ranged attack"
	priority_class = BEHAVIOR_PRIORITY_NORMAL
	target_kind = TARGET_MOB
	min_range = 2
	max_range = 7

/datum/ai_behavior/ranged_attack/applicable_to(mob/living/owner)
	if(!istype(owner, /mob/living/simple_mob))
		return FALSE
	var/mob/living/simple_mob/SM = owner
	return SM.projectiletype != null

/datum/ai_behavior/ranged_attack/evaluate(datum/ai_brain/brain, atom/source)
	var/mob/living/owner = brain.get_owner()
	var/mob/threat = brain.primary_target()
	if(!owner || !threat)
		return null
	var/dist = exterior_dist(owner, threat)
	if(dist < min_range || dist > max_range)
		return null
	if(!owner.checkClickCooldown())
		return null
	// Slightly under melee at adjacency; ties or wins at 3+ tiles.
	var/score = 30 + min(dist * 4, 30)
	return AI_RESULT(score, threat)

/datum/ai_behavior/ranged_attack/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	if(. == BEHAVIOR_FAILED)
		return
	var/mob/living/controlled_mob = brain.get_owner()
	if(!istype(controlled_mob, /mob/living/simple_mob))
		return BEHAVIOR_FAILED
	var/mob/living/simple_mob/SM = controlled_mob
	if(!brain.perform_attack_op(SM, target, "mob_attacks.shoot"))
		return BEHAVIOR_FAILED
	STAMP(brain, last_attack_at, CLOCK_WORLD)
	return BEHAVIOR_DONE

// --- Aimed shot (granted by held guns) --------------------------------------
// Item-granted behavior. The gun owns its own cooldown and ammo state; the
// behavior is a stateless adapter that asks the gun if it can fire and tells
// it to.

/datum/ai_behavior/aimed_shot
	name = "aimed shot"
	priority_class = BEHAVIOR_PRIORITY_NORMAL
	target_kind = TARGET_MOB
	requires_held_source = TRUE
	min_range = 2
	max_range = 7

/datum/ai_behavior/aimed_shot/evaluate(datum/ai_brain/brain, atom/source)
	if(!istype(source, /obj/item/gun))
		return null
	var/obj/item/gun/G = source
	var/mob/living/owner = brain.get_owner()
	var/mob/threat = brain.primary_target()
	if(!owner || !threat)
		return null
	if(!owner.checkClickCooldown())
		return null
	if(!COOLDOWN_FINISHED(G, next_fire_time))
		return null
	// Gun-side ammo check via existing special_check (most guns subclass this).
	if(!G.special_check(owner))
		return null
	var/dist = exterior_dist(owner, threat)
	if(dist < min_range || dist > max_range)
		return null
	// Score higher than innate ranged_attack — held guns are the better tool.
	var/score = 55 + min(dist * 3, 20)
	return AI_RESULT(score, threat)

/datum/ai_behavior/aimed_shot/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	if(. == BEHAVIOR_FAILED)
		return
	var/mob/living/owner = brain.get_owner()
	var/obj/item/gun/G = source
	if(!owner || !istype(G))
		return BEHAVIOR_FAILED
	brain.perform_attack_op(owner, target, "mob_attacks.fire", G)
	STAMP(brain, last_attack_at, CLOCK_WORLD)
	return BEHAVIOR_DONE
