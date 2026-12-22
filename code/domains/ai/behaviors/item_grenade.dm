// Throw-grenade behavior. Granted by /obj/item/grenade. Picks a turf with the
// most clustered hostiles, primes, throws.

/datum/ai_behavior/throw_grenade
	name = "throw grenade"
	priority_class = BEHAVIOR_PRIORITY_NORMAL
	target_kind = TARGET_TURF
	requires_held_source = TRUE
	min_range = 3
	max_range = 6

	/// How many hostiles need to be in a 1-tile radius around the candidate
	/// turf before a grenade is worth using.
	var/min_cluster_size = 2 as num

/datum/ai_behavior/throw_grenade/evaluate(datum/ai_brain/brain, atom/source)
	if(!istype(source, /obj/item/grenade))
		return null
	var/obj/item/grenade/G = source
	if(G.active)  // already primed; don't double-throw
		return null
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return null
	if(!owner.checkClickCooldown())
		return null

	// Find the turf with the densest hostile cluster.
	var/turf/best_turf
	var/best_count = 0
	for(var/mob/living/M as anything in brain.known_hostiles())
		var/turf/T = get_turf(M)
		if(!T)
			continue
		var/d = exterior_dist(owner, T)
		if(d < min_range || d > max_range)
			continue
		var/count = 0
		for(var/mob/living/N in exterior_range(1, T))
			if(N in brain.known_hostiles())
				count++
		if(count > best_count)
			best_count = count
			best_turf = T

	if(best_count < min_cluster_size || !best_turf)
		return null
	// Higher cluster size → much higher score, biased over plain ranged.
	return AI_RESULT(60 + best_count * 15, best_turf)

/datum/ai_behavior/throw_grenade/start(datum/ai_brain/brain, atom/target, atom/source)
	. = ..()
	if(. == BEHAVIOR_FAILED)
		return
	var/mob/living/owner = brain.get_owner()
	var/obj/item/grenade/G = source
	if(!owner || !istype(G) || !isturf(target))
		return BEHAVIOR_FAILED
	act_message(owner, null, others = span_warning("%U% hurls [G]!"))
	// Use the grenade's own activate/throw pipeline. Drop from hand first.
	if(!brain.perform_attack_op(owner, target, "mob_attacks.throw", G))
		return BEHAVIOR_FAILED
	return BEHAVIOR_DONE

// auto_target = TRUE: re-uses evaluate()'s cluster-finder so the player
// hurls at the densest enemy clump. Manual click-throw is still available.
TYPE_TABLE(/datum/ai_behavior/throw_grenade, get_player_verb_info, list( \
		"name" = "Throw Grenade (smart)", \
		"desc" = "Throw a held grenade at the densest enemy cluster.", \
		"category" = "Combat", \
		"auto_target" = TRUE, \
	))
