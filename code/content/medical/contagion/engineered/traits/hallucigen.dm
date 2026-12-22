/*
//////////////////////////////////////

Hallucigen

	Very noticable.
	Lowers resistance considerably.
	Decreases stage speed.
	Reduced transmittable.
	Critical Level.

Bonus
	Makes the affected mob be hallucinated for short periods of time.

//////////////////////////////////////
*/

/datum/viral_trait/hallucigen
	name = "Hallucigen"
	desc = "The virus stimulates the brain, causing occasional hallucinations."
	stealth = 1
	resistance = -1
	stage_speed = 1
	transmission = 1
	level = 3
	threat = 1
	base_message_chance = 25
	symptom_delay_min = 10 SECONDS
	symptom_delay_max = 70 SECONDS

	prefixes = list("Narcotic ", "Narco", "Psycho-")
	suffixes = list(" Psychosis")

	threshold_descs = list(
		"Stage Speed 7" = "Increases the amount of hallucinations."
	)

/datum/viral_trait/hallucigen/severityset(datum/affliction/contagion/engineered/A)
	. = ..()
	if(A.stage_rate >= 7)
		threat += 1

/datum/viral_trait/hallucigen/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.stage_rate >= 7)
		power = 2

/datum/viral_trait/hallucigen/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	var/mob/living/carbon/M = A.host
	if(M.stat == DEAD)
		return
	if(A.stage >= 5)
		M.status_adjust(STAT_HALLUCINATING, (25 * power))
