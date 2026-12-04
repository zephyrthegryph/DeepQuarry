/datum/affliction/contagion/food_poisoning
	category = "Abdominal"
	subcategory = "Bacterial"
	presentation = PRESENT_SURFACE | PRESENT_INTERNAL | PRESENT_LAB
	symptom_pool = list(
		/datum/affliction_symptom/nausea = 90,
		/datum/affliction_symptom/abdominal_tenderness = 70,
		/datum/affliction_symptom/fatigue = 40
	)
	max_symptoms = 3
	factors = alist(STAT_TEMPERATURE = 0.8)
	name = "Food Poisoning"
	medical_name = "Gastroenteritis"
	max_stages = 3
	stage_prob = 5
	spread_text = "Non-Contagious"
	spread_flags = DISEASE_SPREAD_NON_CONTAGIOUS
	cure_text = "Sleep, fluids (" + REAGENT_IRONSALINE + "), " + REAGENT_SPACEACILLIN + " or " + REAGENT_ANTITOXIN
	agent = REAGENT_SALMONELLA
	cures = list(REAGENT_ID_IRONSALINE, REAGENT_ID_SPACEACILLIN, REAGENT_ID_ANTITOXIN)
	virus_modifiers = NONE // Does NOT need all the cures
	cure_chance = 10
	desc = "Nausea, sickness, and vomiting."
	danger = DISEASE_MINOR

/datum/affliction/contagion/food_poisoning/stage_act()
	if(!..())
		return FALSE
	if(host.stat == UNCONSCIOUS && prob(33))
		to_chat(host, span_notice("You feel better."))
		cure()
		return
	switch(stage)
		if(1)
			if(prob(5))
				to_chat(host, span_danger("Your stomach feels weird."), type = MESSAGE_TYPE_WARNING)
			if(prob(5))
				to_chat(host, span_danger("You feel queasy."), type = MESSAGE_TYPE_WARNING)
		if(2)
			if(host.stat == UNCONSCIOUS && prob(40))
				to_chat(host, span_notice("You feel better."))
				cure()
				return
			if(prob(1) && prob(10))
				to_chat(host, span_notice("You feel better."))
			if(prob(10))
				host.emote("groan")
			if(prob(5))
				to_chat(host, span_danger("Your stomach aches."), type = MESSAGE_TYPE_WARNING)
			if(prob(5))
				to_chat(host, span_danger("You feel nauseous"), type = MESSAGE_TYPE_WARNING)
		if(3)
			if(host.stat == UNCONSCIOUS && prob(25))
				to_chat(host, span_notice("You feel better."))
				cure()
				return
			if(prob(1) && prob(10))
				to_chat(host, span_notice("You feel better."))
				cure()
				return
			if(prob(10))
				host.emote("moan")
			if(prob(10))
				host.emote("groan")
			if(prob(1))
				to_chat(host, span_danger("Your stomach hurts."), type = MESSAGE_TYPE_WARNING)
			if(prob(1))
				to_chat(host, span_danger("You feel sick."), type = MESSAGE_TYPE_WARNING)
			if(prob(5))
				if(nutrition_of(host) > 10)
					host.emote("vomit")
				else
					to_chat(host, span_danger("Your stomach lurches painfully"), type = MESSAGE_TYPE_WARNING)
					act_message(host, null, others = span_danger("%U% gags and retches!"), chat_type = MESSAGE_TYPE_WARNING)
					host.status_at_least(STAT_STUNNED, rand(4, 8))
					host.status_at_least(STAT_WEAKENED, rand(4, 8))
