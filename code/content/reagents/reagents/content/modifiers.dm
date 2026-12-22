/*
 * Modifier-applying chemicals.
 */

/datum/reagent/modapplying
	name = REAGENT_BERSERKMED
	id = REAGENT_ID_BERSERKMED
	description = "A liquid that is capable of causing a prolonged state of heightened aggression and durability."
	taste_description = "metal"
	reagent_state = LIQUID
	dermal_absorption = 0.2
	color = "#ff5555"
	metabolism = REM
	scannable = SCANNABLE_SECRETIVE

	var/modifier_to_add = /datum/body_effect/berserk //: path
	var/modifier_duration = 3 SECONDS as num	// How long, per unit dose, will this last?
										// 2 SECONDS is the resolution of life code, and the modifier will expire before chemical processing tries to re-add it

	supply_conversion_value = REFINERYEXPORT_VALUE_MASSINDUSTRY
	industrial_use = REFINERYEXPORT_REASON_WEAPONS

/datum/reagent/modapplying/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	if(inert_for(M))
		return
	M.apply_body_effect(modifier_to_add, modifier_duration, suppress_output = TRUE)

/datum/reagent/modapplying/cryofluid
	name = REAGENT_CRYOSLURRY
	id = REAGENT_ID_CRYOSLURRY
	description = "An incredibly strange liquid that rapidly absorbs thermal energy from materials it contacts."
	taste_description = "siberian hellscape"
	color = "#4CDBDB"
	metabolism = REM * 0.5

	modifier_to_add = /datum/body_effect/cryogelled
	modifier_duration = 3 SECONDS

	supply_conversion_value = REFINERYEXPORT_VALUE_MASSINDUSTRY
	industrial_use = REFINERYEXPORT_REASON_CLONEDRUG

/datum/reagent/modapplying/cryofluid/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	..(M, alien, removed)
	M.adjust_bodytemperature(-(removed * 20))

/datum/reagent/modapplying/cryofluid/affect_ingest(mob/living/carbon/M, alien as num, removed as num)
	affect_blood(M, alien, removed * 2.5)

/datum/reagent/modapplying/cryofluid/affect_touch(mob/living/carbon/M, alien as num, removed as num)
	affect_blood(M, alien, removed * 0.6)

/datum/reagent/modapplying/cryofluid/touch_mob(mob/M, amount as num)
	..()
	if(isliving(M))
		var/mob/living/L = M
		for(var/I = 1 to rand(1, round(amount + 1)))
			L.apply_body_effect(modifier_to_add, amount * rand(modifier_duration / 2, modifier_duration * 2))
	return

/datum/reagent/modapplying/cryofluid/touch_turf(turf/T, amount as num)
	..()
	if(istype(T, /turf/simulated/floor/water) && prob(amount))
		T.visible_message(span_danger("\The [T] crackles loudly as the cryogenic fluid causes it to boil away, leaving behind a hard layer of ice."), chat_type = MESSAGE_TYPE_WARNING)
		T.ChangeTurf(/turf/simulated/floor/outdoors/ice, 1, 1, TRUE)
	else
		if(istype(T, /turf/simulated))
			var/turf/simulated/S = T
			S.freeze_floor()
	return
