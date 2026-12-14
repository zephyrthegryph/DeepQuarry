
/*
//////////////////////////////////////
Narcolepsy
	Noticeable.
	Lowers resistance
	Decreases stage speed tremendously.
	Decreases transmittablity tremendously.

Bonus
	Causes weakness and sleep.

//////////////////////////////////////
*/

/datum/viral_trait/narcolepsy
	name = "Narcolepsy"
	desc = "The virus causes a hormone imbalance, making the host sleepy and narcoleptic."
	stealth = 1
	resistance = -1
	stage_speed = -2
	transmission = -2
	symptom_delay_min = 15 SECONDS
	symptom_delay_max = 30 SECONDS
	level = 3
	threat = 2

	var/weakens = FALSE as num

	var/sleep_level = 0 as num
	var/sleepy_ticks = 0 as num

	prefixes = list("Lazy ", "Yawning ")
	bodies = list("Sleep")

	threshold_descs = list(
		"Trasmission 7" = "Also relaxes the muscles, weakning and slowing the host.",
		"Resistance 10" = "Causes narcolepsy more often, increasing the chance of the host falling asleep."
	)

/datum/viral_trait/narcolepsy/severityset(datum/affliction/contagion/engineered/A)
	. = ..()
	if(A.resistance >= 10)
		threat += 1

/datum/viral_trait/narcolepsy/Start(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	if(A.transmission >= 7)
		weakens = TRUE
	if(A.resistance >= 10)
		symptom_delay_min = 5 SECONDS
		symptom_delay_max = 20 SECONDS

/datum/viral_trait/narcolepsy/Activate(datum/affliction/contagion/engineered/A)
	if(!..())
		return
	var/mob/living/M = A.host
	if(M.stat == DEAD)
		return

	switch(sleep_level)
		if(10 to 19)
			M.status_adjust(STAT_DROWSY, 1)
		if(20 to INFINITY)
			M.status_adjust(STAT_SLEEPING, 30)
			sleep_level = 0
			sleepy_ticks = 0

	if(sleepy_ticks && A.stage >= 5)
		sleep_level++
		sleepy_ticks--
	else
		sleep_level = 0

	switch(A.stage)
		if(1)
			if(prob(base_message_chance))
				to_chat(M, span_warning("You feel tired."))
		if(2)
			if(prob(10))
				to_chat(M, span_warning("You feel very tired."))
				sleepy_ticks += rand(10, 14)
				if(weakens)
					M.status_adjust(STAT_WEAKENED, 10)
		if(3)
			if(prob(15))
				to_chat(M, "You try to focus on staying awake.")
				sleepy_ticks += rand(10, 14)
				if(weakens)
					M.status_adjust(STAT_WEAKENED, 15)
		if(4)
			if(prob(20))
				to_chat(M, "You nod off for a moment.")
				sleepy_ticks += rand(10, 14)
				if(weakens)
					M.status_adjust(STAT_WEAKENED, 20)
		if(5)
			if(prob(25))
				to_chat(M, span_warning("[pick("So tired...","You feel very sleepy.","You have a hard time keeping your eyes open.","You try to stay awake.")]"))
				M.status_at_least(STAT_DROWSY, 2)
				sleepy_ticks += rand(10, 14)
				if(weakens)
					M.status_adjust(STAT_WEAKENED, 30)
