/*
//////////////////////////////////////

Bluespace Sneezing

	Very Noticable.
	Resistant
	Doesn't increase stage speed.
	Little transmittable.
	Low Level.

Bonus
	Forces a spread type of AIRBORNE
	with extra range AND teleports the mob

//////////////////////////////////////
*/

/datum/viral_trait/bsneeze
	name = "Bluespace Sneezing"
	desc = "The virus condenses bluespace particles in the host's nasal cavity, teleporting the host on sneeze."
	stealth = -2
	resistance = 3
	stage_speed = 0
	transmission = 1
	symptom_delay_min = 20 SECONDS
	symptom_delay_max = 30 SECONDS
	level = 4
	threat = 3

	prefixes = list("Nasal ", "Displacing ")
	bodies = list("Cold", "Bluespace")

/datum/viral_trait/bsneeze/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	var/mob/living/M = A.host
	switch(A.stage)
		if(1, 2, 3)
			if(!supress_warning)
				M.emote("sniff")
		else
			SneezeTeleport(A, A.host)

/datum/viral_trait/bsneeze/proc/SneezeTeleport(datum/affliction/contagion/engineered/A, mob/living/mob) as num
	var/list/destination /*: list(/obj/belly|/turf|null) */ = list()
	var/place

	for(var/mob/living/carbon/human/B in exterior_range(A.stage, mob))
		if(can_spontaneous_vore(B, mob))
			destination += vore_selected_of(B)

	for(var/turf/T in exterior_range(A.stage, mob))
		if(istype(T, /turf/space)) // No danger, this is just a fun/vore symptom
			continue
		destination += T

	if(isemptylist(destination))
		to_chat(mob, span_warning("You go to sneeze, but can't."))
		return FALSE

	place = safepick(destination)

	var/mob/living/unlucky = locate_in_list(place, /mob/living)

	if(unlucky)
		if(can_spontaneous_vore(unlucky, mob))
			place = vore_selected_of(unlucky)
		else if(can_spontaneous_vore(mob, unlucky))
			vore_selected_of(mob).nom_atom(unlucky)

	mob.emote("sneeze")
	do_teleport(mob, place)
	return TRUE
