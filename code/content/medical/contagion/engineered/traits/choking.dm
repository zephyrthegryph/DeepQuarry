/*
//////////////////////////////////////

Choking

	Very very noticable.
	Lowers resistance.
	Decreases stage speed.
	Decreases transmittablity tremendously.
	Moderate Level.

Bonus
	Inflicts spikes of asphyxiation

//////////////////////////////////////
*/

/datum/viral_trait/choking
	name = "Acute Respiratory Distress Syndrome"
	desc = "The virus causes shrinking of the host's lungs, causing severe asphyxiation."
	stealth = -2
	resistance = 0
	stage_speed = -1
	transmission = -2
	level = 9
	threat = 5
	naturally_occuring = FALSE
	base_message_chance = 15
	symptom_delay_min = 10 SECONDS
	symptom_delay_max = 30 SECONDS

	var/paralysis = FALSE as num

	threshold_descs = list(
		"Transmission 8" = "Doubles the damage caused by the symptom."
	)

	bodies = list("Lung")
	suffixes = list(" Tuberculosis")

/datum/viral_trait/choking/severityset(datum/affliction/contagion/engineered/A)
	. = ..()
	if(A.transmission >= 8)
		threat += 1

/datum/viral_trait/choking/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return

	if(A.transmission >= 8)
		power = 2

/datum/viral_trait/choking/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return

	var/mob/living/M = A.host
	if(!M.needs_to_breathe() || M.stat == DEAD)
		return

	switch(A.stage)
		if(3, 4)
			to_chat(M, span_warning(pick("Your windpipe feels thin.", "Your lungs feel small.")))
			Choke_stage_3_4(M, A)
			M.emote("gasp")
		if(5)
			to_chat(M, span_userdanger(pick("Your lungs hurt!", "It hurts to breathe!")))
			Choke(M, A)
			M.emote("gasp")
	return

/// The windpipe narrows for a while: an airway restriction.
/datum/viral_trait/choking/proc/Choke_stage_3_4(mob/living/M, datum/affliction/contagion/engineered/A)
	M.body?.add_restriction(A, STAT_AIRWAY, 0.5 / power, rand(5, 10) SECONDS)
	return TRUE

/// The lungs shrink: breathing restriction on top of the narrowed airway.
/datum/viral_trait/choking/proc/Choke(mob/living/M, datum/affliction/contagion/engineered/A)
	M.body?.add_restriction(A, STAT_AIRWAY, 0.5 / power, rand(5, 10) SECONDS)
	M.body?.add_restriction(src, STAT_LUNG_MECHANICS, 0.6 / power, rand(4, 8) SECONDS)
	return TRUE
