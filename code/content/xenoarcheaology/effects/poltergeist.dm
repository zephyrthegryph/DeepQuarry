/// Verified to work with the Artifact Harvester
/datum/artifact_effect/poltergeist
	name = "Poltergeist"
	effect_type = EFFECT_POLTERGEIST

	effect_state = "shield2"
	effect_color = "#a824c9"

/datum/artifact_effect/poltergeist/proc/throw_at_mob(mob/living/target, damage = 20 as num) as null
	var/list/valid_targets /*: list(/obj) */ = list()

	for(var/obj/O in exterior_oview(world.view, target))
		if(!O.anchored && isturf(O.loc))
			valid_targets |= O

	if(valid_targets.len)
		var/obj/obj_to_throw = pick(valid_targets)
		obj_to_throw.visible_message(span_alien("\The [obj_to_throw] levitates, before hurtling toward [target]!"))
		obj_to_throw.throw_at(target, world.view, min(40, damage * GetAnomalySusceptibility(target)))

/datum/artifact_effect/poltergeist/DoEffectTouch(mob/user)
	throw_at_mob(user, rand(10, 30))

/datum/artifact_effect/poltergeist/DoEffectAura()
	var/atom/holder = get_master_holder()
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc //We are inside of an artifact harvester. Make that the holder.
	var/mob/living/target = null
	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		if(L.stat || !L.mind)
			continue

		if(target && exterior_dist(get_turf(holder), L) > exterior_dist(get_turf(holder), target))
			continue

		target = L

	if(target)
		throw_at_mob(target, rand(15, 30))

/datum/artifact_effect/poltergeist/DoEffectPulse()
	var/atom/holder = get_master_holder()
	var/mob/living/target = null
	if(istype(holder, /obj/item/anobattery))
		holder = holder.loc //We are inside of an artifact harvester. Make that the holder.
	for(var/mob/living/L in exterior_oview(effectrange, get_turf(holder)))
		if(L.stat || !L.mind)
			continue

		if(target && exterior_dist(get_turf(holder), L) > exterior_dist(get_turf(holder), target))
			continue

		target = L

	if(target)
		throw_at_mob(target, chargelevelmax)
