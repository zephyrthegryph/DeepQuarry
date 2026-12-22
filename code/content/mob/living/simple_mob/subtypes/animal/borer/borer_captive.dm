// Straight move from the old location, with the paths corrected.

/mob/living/captive_brain
	name = "host brain"
	real_name = "host brain"

CAPABILITIES(/mob/living/captive_brain)
	configure(mob_rules(universal_understand = 1))

/mob/living/captive_brain/say(message as text, datum/language/speaking = null, whispering = 0 as num)

	if(client)
		if(client.prefs.muted & MUTE_IC)
			to_chat(src, span_red("You cannot speak in IC (muted)."))
			return

	if(istype(loc, /mob/living/simple_mob/animal/borer))

		message = sanitize(message)
		if (!message)
			return
		log_talk(message, LOG_SAY)
		if (stat == 2)
			return say_dead(message)

		var/mob/living/simple_mob/animal/borer/B = loc
		to_chat(src, "You whisper silently, \"[message]\"")
		to_chat(B?.borer_host(), "The captive mind of [src] whispers, \"[message]\"")

		for (var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			if (isnewplayer(M))
				continue
			else if(M.stat == DEAD && M.client)
				to_chat(M, "The captive mind of [src] whispers, \"[message]\"")

/mob/living/captive_brain/me_verb(message as text)
	to_chat(src, span_danger("You cannot emote as a captive mind."), type = MESSAGE_TYPE_WARNING)
	return

/mob/living/captive_brain/emote(message, typed = FALSE as num)
	to_chat(src, span_danger("You cannot emote as a captive mind."), type = MESSAGE_TYPE_WARNING)
	return

/mob/living/captive_brain/process_resist()
	//Resisting control by an alien mind.
	if(istype(loc, /mob/living/simple_mob/animal/borer))
		var/mob/living/simple_mob/animal/borer/B = loc
		var/mob/living/carbon/human/host = B?.borer_host()
		to_chat(src, span_danger("You begin doggedly resisting the parasite's control (this will take approximately sixty seconds)."), type = MESSAGE_TYPE_WARNING)
		to_chat(host, span_danger("You feel the captive mind of [src] begin to resist your control."), type = MESSAGE_TYPE_WARNING)
		after(src, (rand(20,25) + (host ? host.injury_load(INJURY_CATEGORY_NEURAL)/10 : 0)) SECONDS, PROC_REF(break_control_of_borer))
		return
	. = ..()

/mob/living/captive_brain/proc/break_control_of_borer() as null
	var/mob/living/simple_mob/animal/borer/B = loc
	if(!B || !B.controlling)
		return
	var/mob/living/carbon/human/host = B?.borer_host()
	to_chat(src, span_danger("With an immense exertion of will, you regain control of your body!"), type = MESSAGE_TYPE_WARNING)
	to_chat(host, span_danger("You feel control of the host brain ripped from your grasp, and retract your probosci before the wild neural impulses can damage you."), type = MESSAGE_TYPE_WARNING)
	host?.injure(INJURY_NEURAL, rand(0.1,0.5), source = B)
	B.detatch()
