/// Modified to work with the Artifact Harvester
/datum/artifact_effect/animate_anomaly
	name = "Animation"
	effect_type = EFFECT_ANIMATE
	var/tmp/mob/living/target

	effect_state = "pulsing"
	effect_color = "#00c3ff"

/datum/artifact_effect/animate_anomaly/ToggleActivate(reveal_toggle = 1 as num)
	..()
	find_target()

/datum/artifact_effect/animate_anomaly/New()
	..()
	effectrange = max(3, effectrange)

/datum/artifact_effect/animate_anomaly/proc/find_target(obj/item/anodevice/utilizer) as null
	var/atom/masterholder = get_master_holder()
	if(utilizer) //We are in an artifact utilizer! Just run from whoever touched us last!
		masterholder = utilizer
		rel_set(src, nameof(target), utilizer.last_user_touched())
		return

	if(!target() || !exterior_deck_within(target(), masterholder, effectrange))
		var/mob/living/ClosestMob = null
		for(var/mob/living/L in exterior_range(effectrange, get_turf(masterholder)))
			if(!L.mind)
				continue
			if(!ClosestMob)
				ClosestMob = L
				continue
			if(!L.stat)
				if(exterior_dist(masterholder, L) < exterior_dist(masterholder, ClosestMob))
					ClosestMob = L

		rel_set(src, nameof(target), ClosestMob)

/datum/artifact_effect/animate_anomaly/DoEffectTouch(mob/living/user)
	var/atom/holder = get_master_holder()
	var/obj/O = holder
	var/turf/T = get_step_away(O, user)
	if(!user) //Sanity.
		return
	/// This controls the NORMAL functionality!
	if(target() && istype(T) && isturf(O.loc))
		O.Move(T)
		act_message(user, O, others = span_alien("\The [holder] lurches away from %U%"))

	/// This does the 'we are in an artifact utilizer' functionality
	if(istype(holder, /obj/item/anobattery) && istype(O.loc, /obj/item/anodevice))
		var/obj/item/anodevice/utilizer = O.loc
		user = utilizer.last_user_touched() || user
		T = get_step_away(utilizer, user)
		if(istype(utilizer.loc, /turf))
			utilizer.Move(T)
			act_message(user, utilizer, others = span_alien("\The [holder] lurches away from %U%"))
		else if(istype(utilizer.loc, /mob)) //It's in your hands and running away!
			user = utilizer.loc // the carrier, who may not be the last to touch it
			user.drop_from_inventory(utilizer, user.loc)
			act_message(user, utilizer, others = span_alien("\The [holder] squirms out of %U%'s hand!"))
			T = get_step_away(utilizer, user)
			utilizer.Move(T)

/datum/artifact_effect/animate_anomaly/DoEffectAura()
	var/atom/holder = get_master_holder()
	var/obj/O = holder
	var/mob/user
	if(istype(holder, /obj/item/anobattery) && istype(O.loc, /obj/item/anodevice))
		var/obj/item/anodevice/utilizer = O.loc
		O = O.loc //Yes, this seems weird, but it's needed for below.
		user = utilizer.last_user_touched()
		if(istype(utilizer.loc, /mob)) //It's in your hands and running away!
			user = utilizer.loc
			user.drop_from_inventory(utilizer, user.loc)
			act_message(utilizer, user, others = span_alien("%U% squirms out of %T%'s hand!"))
		find_target(utilizer)
	else
		find_target()

	if(!target() || !istype(O))
		return

	O.set_dir(get_dir(O, target()))

	if(!target() || !istype(O))
		return

	O.set_dir(get_dir(O, target()))

	if(isturf(O.loc))
		if(exterior_dist(O.loc, target().loc) > 1)
			O.Move(get_step_to(O, target()))
			O.visible_message(span_alien("\The [O] lurches toward [target()]"))



/datum/artifact_effect/animate_anomaly/DoEffectPulse()
	DoEffectAura()

/// Accessor for the target var.
/datum/artifact_effect/animate_anomaly/proc/target() as /mob/living
	return target

CAPABILITIES(/datum/artifact_effect/animate_anomaly)
	ref_one(nameof(target))
