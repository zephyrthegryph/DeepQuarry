/datum/affliction/contagion/lycan
	subcategory = "Parasitic"
	symptom_pool = list(
		/datum/affliction_symptom/wet_cough = 70,
		/datum/affliction_symptom/abdominal_tenderness = 60,
		/datum/affliction_symptom/internal_pressure = 40
	)
	name = "Lycancoughy"
	medical_name = "Lycanthropic Hyperemesis"
	form = "Infection"
	max_stages = 4
	spread_text = "On contact"
	spread_flags = DISEASE_SPREAD_CONTACT | DISEASE_SPREAD_BLOOD | DISEASE_SPREAD_FLUIDS
	cure_text = REAGENT_ETHANOL
	cures = list(REAGENT_ID_ETHANOL)
	agent = "Excess Snuggles"
	desc = "If left untreated subject will regurgitate... puppies."
	danger = DISEASE_HARMFUL
	var/barklimit = 10 as num
	var/static/list/puppy_types = list(/mob/living/simple_mob/animal/passive/dog/corgi/puppy)
	var/static/list/plush_types = list(/obj/item/toy/plushie/orange_fox, /obj/item/toy/plushie/corgi, /obj/item/toy/plushie/robo_corgi, /obj/item/toy/plushie/pink_fox)

/datum/affliction/contagion/lycan/stage_act()
	if(!..())
		return FALSE

	var/mob/living/carbon/human/H = host

	switch(stage)
		if(2)
			if(prob(2))
				H.emote("cough")
			if(prob(3))
				to_chat(H, span_notice("You itch."))
				H.injure(INJURY_CUT, rand(4, 6)) // scratching
		if(3)
			var/obj/item/organ/external/stomach = H.organs_by_name[pick(BP_TORSO, BP_GROIN)]

			if(prob(3))
				H.emote("cough")
				H.injure(INJURY_BLUNT, rand(0, 5), stomach)
			if(prob(3))
				to_chat(H, span_notice("You hear a faint barking."))
				H.injure(INJURY_BLUNT, rand(4, 6), stomach)
			if(prob(2))
				to_chat(H, span_notice("You crave meat."))
			if(prob(3))
				to_chat(H, span_danger("Your stomach growls!"), type = MESSAGE_TYPE_WARNING)
				H.injure(INJURY_BLUNT, rand(5, 10), stomach)
		if(4)
			var/obj/item/organ/external/stomach = H.organs_by_name[pick(BP_TORSO, BP_GROIN)]

			if(prob(5))
				H.emote("cough")
				H.injure(INJURY_BLUNT, rand(0, 5), stomach)
			if(prob(5))
				H.emote("awoo2")
				H.status_at_least(STAT_CONFUSED, rand(12, 16))
				H.injure(INJURY_BLUNT, rand(0, 5), stomach)
			if(prob(5))
				if(!barklimit)
					to_chat(H, span_danger("Your stomach growls!"), type = MESSAGE_TYPE_WARNING)
					H.injure(INJURY_BLUNT, rand(5, 10), stomach)
				else
					var/atom/hairball = pick(prob(50) ? puppy_types : plush_types)
					act_message(H, null, MSG_SELF(span_userdanger("You cough up \a [initial(hairball.name)]?!")), \
						MSG_OTHERS(span_danger("%U% coughs up \a [initial(hairball.name)]!")), chat_type = MESSAGE_TYPE_WARNING)
					H.emote("cough")
					new hairball(H.loc)
					barklimit--
					H.injure(INJURY_BLUNT, rand(10, 15), stomach)
