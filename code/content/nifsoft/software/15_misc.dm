/datum/nifsoft/apc_recharge
	name = "APC Connector"
	desc = "A small attachment that allows synthmorphs to recharge themselves from APCs."
	list_pos = NIF_APCCHARGE
	cost = 625
	wear = 2
	applies_to = NIF_SYNTHETIC
	tick_flags = NIF_ACTIVETICK
	var/tmp/obj/machinery/power/apc/apc
	other_flags = (NIF_O_APCCHARGE)

/datum/nifsoft/apc_recharge/activate()
	if((. = ..()))
		var/mob/living/carbon/human/H = nif().human
		rel_set(src, nameof(apc), locate_within(get_step(H,H.dir), /obj/machinery/power/apc))
		if(!apc())
			rel_set(src, nameof(apc), locate_within(get_step(H,0), /obj/machinery/power/apc))
		if(!apc())
			nif().notify("You must be facing an APC to connect to.",TRUE)
			after(src, 0, PROC_REF(deactivate))
			return FALSE

		act_message(H, null, MSG_SELF(span_notice("Thin snakelike tendrils grow from you and connect to \the [apc()].")), \
			MSG_OTHERS(span_warning("Thin snakelike tendrils grow from %U% and connect to \the [apc()].")))

/datum/nifsoft/apc_recharge/deactivate(force = FALSE as num)
	if((. = ..()))
		rel_clear(src, nameof(apc))

/datum/nifsoft/apc_recharge/life()
	if((. = ..()))
		var/mob/living/carbon/human/H = nif().human
		if(apc() && (exterior_dist(H,apc()) <= 1) && nutrition_of(H) < 440) // 440 vs 450, life() happens before we get here so it'll never be EXACTLY 450
			H.set_nutrition(min(nutrition_of(H)+10, 450))
			apc().drain_power(7000/450*10) //This is from the large rechargers. No idea what the math is.
			return TRUE
		else
			nif().notify("APC charging has ended.")
			act_message(H, null, MSG_SELF(span_notice("The APC connector tendrils return to your body.")), \
				MSG_OTHERS(span_warning("%U%'s snakelike tendrils whip back into their body from \the [apc()].")))
			deactivate()
			return FALSE

/datum/nifsoft/pressure
	name = "Pressure Seals"
	desc = "Creates pressure seals around important synthetic components to protect them from vacuum. Almost impossible on organics."
	list_pos = NIF_PRESSURE
	cost = 875
	a_drain = 0.5
	wear = 3
	applies_to = NIF_SYNTHETIC
	other_flags = (NIF_O_PRESSURESEAL)

/datum/nifsoft/heatsinks
	name = "Heat Sinks"
	desc = "Advanced heat sinks for internal heat storage of heat on a synth until able to vent it in atmosphere."
	list_pos = NIF_HEATSINK
	cost = 725
	a_drain = 0.25
	wear = 3
	var/used = 0 as num
	tick_flags = NIF_ALWAYSTICK
	applies_to = NIF_SYNTHETIC
	other_flags = (NIF_O_HEATSINKS)

/datum/nifsoft/heatsinks/activate()
	if((. = ..()))
		if(used >= 1500)
			nif().notify("Heat sinks not safe to operate again yet! Max 75% on activation.",TRUE)
			after(src, 0, PROC_REF(deactivate))
			return FALSE

/datum/nifsoft/heatsinks/stat_text()
	return "[active ? "Active" : "Disabled"] (Stored Heat: [FLOOR((used/20), 1)]%)"

/datum/nifsoft/heatsinks/life()
	if((. = ..()))
		//Not being used, all clean.
		if(!active && !used)
			return TRUE

		//Being used, and running out.
		else if(active)
			set_used(used + 1)
			if(used == 2000)
				nif().notify("Heat sinks overloaded! Shutting down!",TRUE)
				deactivate()

		//Being cleaned, and finishing empty.
		else
			set_used(used - 1)
			if(used == 0)
				nif().notify("Heat sinks re-chilled.")

/datum/nifsoft/compliance
	name = "Compliance Module"
	desc = "A system that allows one to apply 'laws' to sapient life. Extremely illegal, of course."
	list_pos = NIF_COMPLIANCE
	cost = 8200
	wear = 1
	illegal = TRUE
	vended = FALSE
	access = 999 //Prevents anyone from buying it without an emag.
	var/laws = "Be nice to people!" as text

/datum/nifsoft/compliance/New(newloc,newlaws as text)
	laws = newlaws //Sanitize before this (the disk does)
	..(newloc)

/datum/nifsoft/compliance/activate()
	if((. = ..()))
		to_chat(nif().human,span_danger("You are compelled to follow these rules:") + "\n" + span_notify("[laws]"), type = MESSAGE_TYPE_WARNING)

/datum/nifsoft/compliance/install()
	if((. = ..()))
		to_chat(nif().human,span_danger("You feel suddenly compelled to follow these rules:") + "\n" + span_notify("[laws]"), type = MESSAGE_TYPE_WARNING)

/datum/nifsoft/compliance/uninstall()
	nif().notify("ERROR! Unable to comply!",TRUE)
	return FALSE //NOPE.

/datum/nifsoft/compliance/stat_text()
	return "Show Laws"

/datum/nifsoft/sizechange
	name = "Mass Alteration"
	desc = "A system that allows one to change their size, through drastic mass rearrangement. Causes significant wear when installed."
	list_pos = NIF_SIZECHANGE
	cost = 300
	wear = 0.5

/datum/nifsoft/sizechange
	var/tmp/datum/prompt/number/size_prompt

CAPABILITIES(/datum/nifsoft/sizechange)
	ref_one(nameof(size_prompt), /datum/prompt/number)

/datum/nifsoft/sizechange/activate()
	if((. = ..()))
		var/obj/item/nif/implant = nif()
		var/datum/prompt/number/ask
		if(implant?.human && !QDELETED(implant.human))
			ask = open_request(src, /datum/prompt/number, PROC_REF(size_chosen), answerer = implant.human, timeout = 0, step = 1, question = "Put the desired size (25-200%), or (1-600%) in dormitory areas.", title = "Set Size", default = 200, max_value = 600, min_value = 1, subject = implant)
		rel_set(src, nameof(size_prompt), ask)
		// This is a pulse: the answer can outlive its original implanted owner.
		after(src, 0, PROC_REF(deactivate))

/datum/nifsoft/sizechange/proc/size_chosen(datum/act/request/A) as null
	var/datum/request/ask = A.request
	if(ask != size_prompt)
		return
	rel_clear(src, nameof(size_prompt))
	var/obj/item/nif/implant = nif()
	var/mob/living/carbon/human/human = implant?.human
	if(!human || ask.subject != implant || ask.answerer != human || human.nif != implant || implant.stat != NIF_WORKING || !A.answer)
		return
	var/new_size = ask.value
	if(!human.size_range_check(new_size))
		if(new_size)
			to_chat(human, span_notice("The safety features of the NIF Program prevent you from choosing this size."))
		return
	if(human.resize(new_size / 100, uncapped = human.has_large_resize_bounds(), ignore_prefs = TRUE))
		to_chat(human, span_notice("You set the size to [new_size]%"))
		act_message(human, null, MSG_SELF(span_notice("Swirling streams of nanites wrap around you as you change size!")), MSG_OTHERS(span_warning("Swirling grey mist envelops [MSG_LITERAL("[human]")] as they change size!")))

/datum/nifsoft/sizechange/deactivate(force = FALSE as num)
	if((. = ..()))
		return TRUE

/datum/nifsoft/sizechange/stat_text()
	return "Change Size"

/datum/nifsoft/worldbend
	name = "World Bender"
	desc = "Alters your perception of various objects in the world. Only has one setting for now: displaying all your crewmates as farm animals."
	list_pos = NIF_WORLDBEND
	cost = 100
	a_drain = 0.01

/datum/nifsoft/worldbend/activate()
	if((. = ..()))
		var/list/justme /*: list(/mob/living/carbon/human) */ = list(nif().human)
		for(var/human in REGISTRY_MEMBERS(REGISTRY_HUMANS))
			if(human == nif().human)
				continue
			var/mob/living/carbon/human/H = human
			H.display_alt_appearance("animals", justme)
			registry_join(REGISTRY_ALT_FARMANIMALS, nif().human)

/datum/nifsoft/worldbend/deactivate(force = FALSE as num)
	if((. = ..()))
		var/list/justme /*: list(/mob/living/carbon/human) */ = list(nif().human)
		for(var/human in REGISTRY_MEMBERS(REGISTRY_HUMANS))
			if(human == nif().human)
				continue
			var/mob/living/carbon/human/H = human
			H.hide_alt_appearance("animals", justme)
			registry_leave(REGISTRY_ALT_FARMANIMALS, nif().human)

/datum/nifsoft/malware
	name = "Cool Kidz Toolbar"
	desc = "Best toolbar in business since 2098."
	list_pos = NIF_MALWARE
	cost = 1987
	wear = 0
	illegal = TRUE
	vended = FALSE
	tick_flags = NIF_ALWAYSTICK
	var/last_ads = 0 as num
	can_uninstall = FALSE

/datum/nifsoft/malware/activate()
	if((. = ..()))
		to_chat(nif().human,span_danger("Runtime error in 15_misc.dm, line 191."), type = MESSAGE_TYPE_DEBUG)

/datum/nifsoft/malware/install()
	if((. = ..()))
		STAMP(src, last_ads, CLOCK_WORLD)

/datum/nifsoft/malware/life()
	if((. = ..()))
		if(nif().human.client && ELAPSED(src, last_ads, CLOCK_WORLD) > rand(10 MINUTES, 15 MINUTES) && prob(1))
			STAMP(src, last_ads, CLOCK_WORLD)
			nif().human.client.create_fake_ad_popup_multiple(/atom/movable/screen/popup/default, 5)

/// LC-refs: the apc this refers to -- a relation view: null once it is deleted.
/datum/nifsoft/apc_recharge/proc/apc() as /obj/machinery/power/apc
	return apc

CAPABILITIES(/datum/nifsoft/apc_recharge)
	ref_one(nameof(apc))
