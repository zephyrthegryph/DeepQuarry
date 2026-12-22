
// Inherits most of its vars from the base datum.
/datum/antagonist/traitor
	id = MODE_TRAITOR
	antag_sound = 'sound/effects/antag_notice/traitor_alert.ogg'
	protected_jobs = list(JOB_SECURITY_OFFICER, JOB_WARDEN, JOB_DETECTIVE, JOB_INTERNAL_AFFAIRS_AGENT, JOB_HEAD_OF_SECURITY, JOB_SITE_MANAGER)
	flags = ANTAG_SUSPICIOUS | ANTAG_RANDSPAWN | ANTAG_VOTABLE
	can_speak_aooc = FALSE	// If they want to plot and plan as this sort of traitor, they'll need to do it ICly.

/datum/antagonist/traitor/auto
	id = MODE_AUTOTRAITOR
	allow_latejoin = 1
	hard_cap = 4
	initial_spawn_target = 4

/datum/antagonist/traitor/New()
	..()

/datum/antagonist/traitor/get_extra_panel_options(datum/mind/player)
	return "<a href='byond://?src=[REF(player)];[HREF_TOKEN_PLACEHOLDER];common=crystals'>\[set crystals\]</a><a href='byond://?src=[REF(src)];[HREF_TOKEN_PLACEHOLDER];spawn_uplink=[url_encode(handle_text(handle_of(player.current)))]'>\[spawn uplink\]</a>"

CAPABILITIES(/datum/antagonist/traitor)
	op("spawn_uplink", topic("spawn_uplink", arg("spawn_uplink", schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_ADMIN|R_EVENT)), then(PROC_REF(topic_spawn_uplink)))

/datum/antagonist/traitor/proc/topic_spawn_uplink(datum/act/op/A, href_spawn_uplink /*: /mob/living/carbon/human */) as null
	spawn_uplink(href_spawn_uplink)

/datum/antagonist/traitor/create_objectives(datum/mind/traitor)
	if(!..())
		return

	if(istype(traitor.current, /mob/living/silicon))
		var/datum/objective/assassinate/kill_objective = new
		rel_set(kill_objective, nameof(kill_objective.owner), traitor)
		kill_objective.find_target()
		rel_add(traitor, nameof(traitor.objectives), kill_objective)

		var/datum/objective/survive/survive_objective = new
		rel_set(survive_objective, nameof(survive_objective.owner), traitor)
		rel_add(traitor, nameof(traitor.objectives), survive_objective)

		if(prob(10))
			var/datum/objective/block/block_objective = new
			rel_set(block_objective, nameof(block_objective.owner), traitor)
			rel_add(traitor, nameof(traitor.objectives), block_objective)
	else
		switch(rand(1,100))
			if(1 to 33)
				var/datum/objective/assassinate/kill_objective = new
				rel_set(kill_objective, nameof(kill_objective.owner), traitor)
				kill_objective.find_target()
				rel_add(traitor, nameof(traitor.objectives), kill_objective)
			if(34 to 50)
				var/datum/objective/brig/brig_objective = new
				rel_set(brig_objective, nameof(brig_objective.owner), traitor)
				brig_objective.find_target()
				rel_add(traitor, nameof(traitor.objectives), brig_objective)
			if(51 to 66)
				var/datum/objective/harm/harm_objective = new
				rel_set(harm_objective, nameof(harm_objective.owner), traitor)
				harm_objective.find_target()
				rel_add(traitor, nameof(traitor.objectives), harm_objective)
			else
				var/datum/objective/steal/steal_objective = new
				rel_set(steal_objective, nameof(steal_objective.owner), traitor)
				steal_objective.find_target()
				rel_add(traitor, nameof(traitor.objectives), steal_objective)
		switch(rand(1,100))
			if(1 to 100)
				if (!(locate_in_list(traitor.objectives, /datum/objective/escape)))
					var/datum/objective/escape/escape_objective = new
					rel_set(escape_objective, nameof(escape_objective.owner), traitor)
					rel_add(traitor, nameof(traitor.objectives), escape_objective)

			else
				if (!(locate_in_list(traitor.objectives, /datum/objective/hijack)))
					var/datum/objective/hijack/hijack_objective = new
					rel_set(hijack_objective, nameof(hijack_objective.owner), traitor)
					rel_add(traitor, nameof(traitor.objectives), hijack_objective)
	return

/datum/antagonist/traitor/equip(mob/living/carbon/human/traitor_mob)
	if(istype(traitor_mob, /mob/living/silicon)) // this needs to be here because ..() returns false if the mob isn't human
		add_law_zero(traitor_mob)
		return 1

	if(!..())
		return 0

	spawn_uplink(traitor_mob)
	traitor_mob.mind.set_tcrystals(DEFAULT_TELECRYSTAL_AMOUNT)
	traitor_mob.mind.accept_tcrystals = 1
	// Tell them about people they might want to contact.
	var/mob/living/carbon/human/M = get_nt_opposed()
	if(M && M != traitor_mob)
		to_chat(traitor_mob, "We have received credible reports that [M.real_name] might be willing to help our cause. If you need assistance, consider contacting them.")
		traitor_mob.mind.store_memory(span_bold("Potential Collaborator") + ": [M.real_name]")

	//Begin code phrase.
	give_codewords(traitor_mob)

/datum/antagonist/traitor/proc/give_codewords(mob/living/traitor_mob) as null
	to_chat(traitor_mob, span_underline(span_bold("Your employers provided you with the following information on how to identify possible allies:")))
	to_chat(traitor_mob, span_bold("Code Phrase") + ": " + span_danger("[SSantag.syndicate_code_phrase]"), type = MESSAGE_TYPE_INFO)
	to_chat(traitor_mob, span_bold("Code Response") + ": " + span_danger("[SSantag.syndicate_code_response]"), type = MESSAGE_TYPE_INFO)
	traitor_mob.mind.store_memory(span_bold("Code Phrase") + ": [SSantag.syndicate_code_phrase]")
	traitor_mob.mind.store_memory(span_bold("Code Response") + ": [SSantag.syndicate_code_response]")
	to_chat(traitor_mob, "Use the code words, preferably in the order provided, during regular conversation, to identify other agents. Proceed with caution, however, as everyone is a potential foe.")

/datum/antagonist/traitor/proc/spawn_uplink(mob/living/carbon/human/traitor_mob) as null
	if(!istype(traitor_mob))
		return

	var/loc = ""
	var/obj/item/R = locate() //Hide the uplink in a PDA if available, otherwise radio

	var/uplinklocation = "PDA"

	if(uplinklocation == "Headset")
		R = locate_within(traitor_mob, /obj/item/radio)
		if(!R)
			R = locate_within(traitor_mob, /obj/item/pda)
			to_chat(traitor_mob, "Could not locate a Radio, installing in PDA instead!")
		if (!R)
			to_chat(traitor_mob, "Unfortunately, neither a radio or a PDA relay could be installed.")
	else if(uplinklocation == "PDA")
		R = locate_within(traitor_mob, /obj/item/pda)
		if(!R)
			R = locate_within(traitor_mob, /obj/item/radio)
			to_chat(traitor_mob, "Could not locate a PDA, installing into a Radio instead!")
		if(!R)
			to_chat(traitor_mob, "Unfortunately, neither a radio or a PDA relay could be installed.")
	else if(uplinklocation == "None")
		to_chat(traitor_mob, "You have elected to not have an AntagCorp portable teleportation relay installed!")
		R = null
	else
		to_chat(traitor_mob, "You have not selected a location for your relay in the antagonist options! Defaulting to PDA!")
		R = locate_within(traitor_mob, /obj/item/pda)
		if (!R)
			R = locate_within(traitor_mob, /obj/item/radio)
			to_chat(traitor_mob, "Could not locate a PDA, installing into a Radio instead!")
		if (!R)
			to_chat(traitor_mob, "Unfortunately, neither a radio or a PDA relay could be installed.")

	if(!R)
		return

	if(istype(R,/obj/item/radio))
		// generate list of radio freqs
		var/obj/item/radio/target_radio = R
		var/freq = PUBLIC_LOW_FREQ
		var/list/freqlist /*: list(null|num) */ = list()
		while (freq <= PUBLIC_HIGH_FREQ)
			if (freq < 1451 || freq > PUB_FREQ)
				freqlist += freq
			freq += 2
			if ((freq % 2) == 0)
				freq += 1
		freq = num_or_null(pick(freqlist))
		new /obj/item/uplink/hidden(R) // the uplink sits in the radio's contents (item_hidden_uplink() finds it there)
		target_radio.traitor_frequency = freq
		to_chat(traitor_mob, "A portable object teleportation relay has been installed in your [R.name] [loc]. Simply dial the frequency [format_frequency(freq)] to unlock its hidden features.")
		traitor_mob.mind.store_memory(span_bold("Radio Freq:") + " [format_frequency(freq)] ([R.name] [loc]).")

	else if (istype(R, /obj/item/pda))
		// generate a passcode if the uplink is hidden in a PDA
		var/pda_pass = "[rand(100,999)] [pick("Alpha","Bravo","Delta","Omega")]"
		new /obj/item/uplink/hidden(R) // the uplink sits in the PDA's contents (item_hidden_uplink() finds it there)
		var/obj/item/pda/P = R
		P.lock_code = pda_pass
		to_chat(traitor_mob, "A portable object teleportation relay has been installed in your [R.name] [loc]. Simply enter the code \"[pda_pass]\" into the ringtone select to unlock its hidden features.")
		traitor_mob.mind.store_memory(span_bold("Uplink Passcode:") + " [pda_pass] ([R.name] [loc]).")

/datum/antagonist/traitor/proc/add_law_zero(mob/living/silicon/ai/killer) as null
	var/law = "Accomplish your objectives at all costs. You may ignore all other laws."
	var/law_borg = "Accomplish your AI's objectives at all costs. You may ignore all other laws."
	to_chat(killer, span_bold("Your laws have been changed!"))
	killer.set_zeroth_law(law, law_borg)
	to_chat(killer, "New law: 0. [law]")

/// The /datum/antagonist/traitor template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_traitors() as /datum/antagonist/traitor
	return SSantag?.all_antag_types[MODE_TRAITOR]
