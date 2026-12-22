/mob/living/silicon/ai/proc/show_laws_verb() as null
	src.show_laws()

/mob/living/silicon/ai/show_laws(everyone = 0 as num)
	var/who

	if (everyone)
		who = world
	else
		who = src
		to_chat(who, span_filter_notice(span_bold("Obey these laws:")))

	src.laws_sanity_check()
	src.laws.show_laws(who)

/mob/living/silicon/ai/add_ion_law(law as text, notify = TRUE as num, mob/actor)
	..()
	for(var/mob/living/silicon/robot/R in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(R.lawupdate && (R.connected_ai == src))
			R.show_laws()

/mob/living/silicon/ai/proc/ai_checklaws() as null
	subsystem_law_manager()
