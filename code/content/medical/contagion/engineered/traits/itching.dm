/*
//////////////////////////////////////

Itching

	Not noticable or unnoticable.
	Resistant.
	Increases stage speed.
	Little transmittable.
	Low Level.

BONUS
	Displays an annoying message.

//////////////////////////////////////
*/

/datum/viral_trait/itching
	name = "Itching"
	desc = "The virus irritates the skin, causing itching."
	stealth = 0
	resistance = 3
	stage_speed = 3
	transmission = 1
	level = 1
	threat = 0
	symptom_delay_min = 15 SECONDS
	symptom_delay_max = 35 SECONDS

	var/scratch = FALSE as num

	threshold_descs = list(
		"Transmission 6" = "Increases frequency of itching.",
		"Stage Speed 7" = "The host will scratch itself when itchin, causing superficial damage."
	)

	prefixes = list("Irritant ")
	bodies = list("Itch")

/datum/viral_trait/itching/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.transmission >= 6)
		symptom_delay_min = 5 SECONDS
		symptom_delay_max = 10 SECONDS
	if(A.stage >= 7)
		scratch = TRUE

/datum/viral_trait/itching/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return

	var/mob/living/carbon/M = A.host
	if(M.stat >= DEAD)
		return
	var/picked_bodypart = pick(BP_HEAD, BP_TORSO, BP_R_ARM, BP_L_ARM, BP_R_LEG, BP_L_LEG)
	var/obj/item/organ/bodypart = M.get_organ(picked_bodypart)
	var/can_scratch = scratch && !M.incapacitated()
	if(bodypart && !bodypart.robotic)
		act_message(M, null, MSG_SELF(span_notice("Your [bodypart.name] itches. [can_scratch ? " You scratch it." : ""]")), \
			MSG_OTHERS("[can_scratch ? span_warning("%U% scratches their [bodypart.name].") : ""]"))
		if(can_scratch)
			M.injure(INJURY_CUT, 0.5, bodypart)
