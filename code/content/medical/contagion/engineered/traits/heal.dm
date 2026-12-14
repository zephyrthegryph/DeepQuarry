/datum/viral_trait/heal
	name = "Basic Healing (does nothing)"
	stealth = 0
	resistance = 0
	stage_speed = 0
	transmission = 0
	level = -1
	base_message_chance = 20
	symptom_delay_min = 1
	symptom_delay_max = 1
	var/passive_message = "" as text
	threshold_descs = list(
		"Stealth 4" = "Healing will no longer be visible to onlookers."
	)

/datum/viral_trait/heal/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return FALSE
	return TRUE

/datum/viral_trait/heal/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	var/mob/living/M = A.host
	switch(A.stage)
		if(4, 5)
			var/effectiveness = CanHeal(A)
			if(!effectiveness)
				if(passive_message && prob(2) && passive_message_condition(M))
					to_chat(M, passive_message)
				return
			else
				Heal(M, A, effectiveness)
	return

/datum/viral_trait/heal/proc/CanHeal(datum/affliction/contagion/engineered/A)
	return power

/datum/viral_trait/heal/proc/Heal(mob/living/M, datum/affliction/contagion/engineered/A, actual_power = 1)
	return TRUE

/datum/viral_trait/heal/proc/passive_message_condition(mob/living/M)
	return TRUE

/datum/viral_trait/heal/chem
	name = "Toxolysis"
	desc = "The virus rapidly breaks down any foreign chemicals in the bloodstream."
	stealth = 0
	resistance = -2
	stage_speed = 2
	transmission = -2
	level = 6
	power = 2
	var/food_conversion = FALSE as num

	threshold_descs = list(
		"Resistance 7" = "Increases chem removal speed.",
		"Stage Speed 6" = "Consumed chemicals nourish the host."
	)

	prefixes = list("Toxo")

/datum/viral_trait/heal/chem/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.stage >= 6)
		food_conversion = TRUE
	if(A.resistance >= 7)
		power = 4

/datum/viral_trait/heal/chem/Heal(mob/living/carbon/human/H, datum/affliction/contagion/engineered/A, actual_power)
	for(var/datum/reagent/R in H.bloodstr.reagent_list)
		H.reagents.remove_reagent(R.type, actual_power)
		if(food_conversion)
			H.adjust_nutrition(2)
		if(prob(2) && H.stat != DEAD)
			to_chat(H, span_notice("You feel a mild warmth as your blood purifies itself."))


/datum/viral_trait/growth
	name = "Pituitary Disruption"
	desc = "Causes uncontrolled growth in the subject."
	stealth = -3
	resistance = -2
	stage_speed = 1
	transmission = -2
	level = 8
	threat = 1
	symptom_delay_min = 10 SECONDS
	symptom_delay_max = 20 SECONDS

	var/current_size = 1 as num
	var/tetsuo = FALSE as num
	var/bruteheal = FALSE as num

	var/tmp/datum/mind/ownermind

	threshold_descs = list(
		"Stage Speed 6" = "The disease heals brute damage at a fast rate, but causes expulsion of benign tumors.",
		"Stage Speed 12" = "The disease heals brute damage incredibly fast, but deteriorates cell health and causes tumors to become more advanced. The disease will also regenerate lost limbs."
	)

	prefixes = list("Blood ", "Meat ", "Flesh ")
	bodies = list("Giant")

/datum/viral_trait/growth/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.stage_rate >= 6)
		bruteheal = TRUE
		if(A.stage_rate >= 12)
			tetsuo = TRUE
			power = 3

	var/mob/living/carbon/human/H = A.host
	rel_set(src, nameof(ownermind), H.mind)

/datum/viral_trait/growth/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	var/mob/living/carbon/human/H = A.host
	switch(A.stage)
		if(4, 5)
			if(prob(5) && bruteheal)
				if(H.stat != DEAD)
					to_chat(H, span_userdanger("You retch, and a splatter of gore escapes your gullet!"))
					H.do_vomit(lost_nutrition = 0, blood = TRUE, stun = FALSE)
					// Spitting tumors go here! IF they get up-ported.
				if(tetsuo)
					var/list/missing = H.get_missing_limbs()
					if(prob(35) && H.mind && ishuman(H) && H.stat != DEAD)
						new /obj/effect/decal/cleanable/blood/gibs(H.loc)
					if(missing.len)
						for(var/Z in missing)
							if(H.regenerate_limb(Z, TRUE))
								play_sfx(H, SFX_EFFECTS_BLOBATTACK, volume = 50)
								act_message(H, null, MSG_SELF(span_userdanger("You limbs regrow, making a loud, crunchy sound and giving you great pain!")), \
									MSG_OTHERS(span_warning("%U%'s missing limbs reform, making a loud, grotesque sound!")))
								H.emote("scream")
								if(Z == BP_HEAD)
									if(isliving(ownermind().current))
										var/mob/living/owner = ownermind().current
										if(owner.stat != DEAD)
											rel_clear(src, nameof(ownermind))
											break
									ownermind().transfer_to(H)
									H.grab_ghost()
								break
			if(bruteheal)
				H.mend(TREAT_TISSUE_REPAIR, 2 * power)
				if(prob(33) && tetsuo)
					H.injure(INJURY_CELLULAR, 1)
		else
			if(prob(base_message_chance) && H.stat != DEAD)
				to_chat(H, span_notice(pick("You feel bloated.", "The station seems small.", "You are the strongest.")))
	return

/datum/viral_trait/heal/metabolism
	name = "Metabolic Boost"
	desc = "The virus causes the host's metabolism to accelerate rapidly, making them process chemicals twice as fast, but also causing increased hunger."
	stealth = -1
	resistance = -2
	stage_speed = 2
	transmission = 1
	level = 6
	var/triple_metabolism = FALSE as num
	var/reduced_hunger = FALSE as num

	threshold_descs = list(
		"Stealth 3" = "Reduces hunger rate.",
		"Stage Speed 10" = "Chemical metabolization is tripled instead of doubled."
	)

	prefixes = list("Metabolic ", "Junkie's ", "Chemical ")
	bodies = list("Hunger")

/datum/viral_trait/heal/metabolism/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.stage_rate >= 10)
		triple_metabolism = TRUE
	if(A.stealth >= 3)
		reduced_hunger = TRUE

/datum/viral_trait/heal/metabolism/Heal(mob/living/carbon/human/H, datum/affliction/contagion/engineered/A, actual_power)
	if(!istype(H))
		return
	if(H.ingested)
		H.ingested.metabolize()
	if(triple_metabolism)
		H.ingested.metabolize()
	var/lost_nutrition = 9 - (reduced_hunger * 5)
	H.adjust_nutrition(-lost_nutrition * 0.1)
	if(prob(2) && H.stat != DEAD)
		to_chat(H, span_notice("You feel an odd gurgle in your stomach, as if it was working much faster than normal."))
	return TRUE

/datum/viral_trait/heal/oxygen
	name = "Oxygenation"
	desc = "The virus causes the host's body to produce oxygen, allowing self-respiration."
	stealth = 1
	resistance = -3
	stage_speed = -3
	transmission = -4
	level = 8
	base_message_chance = 5
	symptom_delay_min = 5 SECONDS
	symptom_delay_max = 20 SECONDS
	var/regenerate_blood = FALSE as num

	threshold_descs = list(
		"Resistance 8" = "Additionally regenerates lost blood."
	)

/datum/viral_trait/heal/oxygen/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.resistance >= 8)
		regenerate_blood = TRUE

/datum/viral_trait/heal/oxygen/Heal(mob/living/carbon/human/H, datum/affliction/contagion/engineered/A, actual_power)
	if(!istype(H))
		return
	H.mend(TREAT_OXYGENATION, 3 * power)
	if(regenerate_blood && H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) < H.blood_capacity())
		H.apply_body_effect(/datum/body_effect/blood_regeneration, 3 SECONDS)

/datum/viral_trait/heal/water
	name = "Tissue Hydration"
	desc = "The virus uses excess water inside and outside the body to repair damaged tissue cells. More effective when using holy water and against burns."
	stealth = 0
	resistance = -1
	stage_speed = 0
	transmission = 1
	level = 6
	passive_message = span_notice("Your skin feels oddly dry...")
	threshold_descs = list(
		"Resistance 5" = "Water is consumed at a much slower rate.",
		"Stage Speed 7" = "Increases healing speed."
	)

	var/absorption_coeff = 1 as num

	prefixes = list("Hydro", "Moist ")
	bodies = list("Water")

/datum/viral_trait/heal/water/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.stage_rate >= 7)
		power = 2
	if(A.resistance >= 5)
		absorption_coeff = 0.25

/datum/viral_trait/heal/water/CanHeal(datum/affliction/contagion/engineered/A, actual_power)

	var/mob/living/carbon/human/H = A.host

	if(fire_stacks_of(H) < 0)
		H.adjust_fire_stacks(min(absorption_coeff, -fire_stacks_of(H)))
		. += power
	if(H.ingested.has_reagent(REAGENT_ID_HOLYWATER))
		H.ingested.remove_reagent(REAGENT_ID_HOLYWATER, 0.5 * absorption_coeff)
		. += power * 1.25
	else if(H.ingested.has_reagent(REAGENT_ID_WATER))
		H.ingested.remove_reagent(REAGENT_ID_WATER, 0.5 * absorption_coeff)
		. += power * 0.75

/datum/viral_trait/heal/water/Heal(mob/living/carbon/human/H, datum/affliction/contagion/engineered/A, actual_power)
	if(!istype(H))
		return

	var/heal_amt = 2 * actual_power

	var/list/zone_list = BP_ALL

	if(!zone_list.len)
		return

	if(prob(5))
		to_chat(H, span_notice("You feel yourself absorbing the water around you to soothe your damaged skin."))

	for(var/bodypart in zone_list)
		H.mend(TREAT_BURN_CARE, heal_amt / zone_list.len, bodypart) // organic tag: robotic limbs are unaffected

	return TRUE

/*
//////////////////////////////////////

	DNA Restoration

	Not well hidden.
	Lowers resistance minorly.
	Does not affect stage speed.
	Decreases transmittablity greatly.
	Very high level.

Bonus
	Heals clone damage, treats radiation.

//////////////////////////////////////

/datum/viral_trait/heal/dna
	name = "Deoxyribonucleic Acid Restoration"
	stealth = -1
	resistance = -1
	stage_speed = 0
	transmission = -3
	level = 5
	threat = 0

/datum/viral_trait/heal/dna/Heal(mob/living/carbon/M, datum/affliction/contagion/engineered/A)
	var/amt_healed = max(0, (sqrtor0(20+A.stage_rate*(3+rand())))-(sqrtor0(16+A.stealth*rand())))
	M.mend(TREAT_NEURAL_REPAIR, amt_healed)
	M.purge_radiation(3)
	return TRUE
*/

/// The mind to put back in its body: a relation view, null once it is deleted.
/datum/viral_trait/growth/proc/ownermind() as /datum/mind
	return ownermind

CAPABILITIES(/datum/viral_trait/growth)
	ref_one(nameof(ownermind))
