/mob/living/carbon/human/GetAltName()
	var/datum/act/name_alt/alt = ACT_ATTEMPT(src, name_alt)
	if(ACT_REFUSED_BY(alt))
		return ACT_REPLY(alt)
	act_cancel(alt)

	if(absorbed && isbelly(loc))
		var/obj/belly/B = loc
		if(B.absorbedrename_enabled)
			return "" // Don't use alt name if under absorbed rename.
	if(name != GetVoice())
		return " (as [get_id_name("Unknown")])"

	return ..()

/mob/living/carbon/human/proc/forcesay(list/append /*: list(text) */) as null
	if(stat == CONSCIOUS && client)
		// The typed text is read from the client (a round trip): DX-exec answers forcesay_text().
		dx_winget(src, client, "input", "text", PROC_REF(forcesay_text), append)

/// dx_winget() callback for forcesay(): blurts out what was being typed, if still conscious.
/mob/living/carbon/human/proc/forcesay_text(temp as text, list/append) as null
	if(stat == CONSCIOUS)
		if(client)
			var/virgin = 1	//has the text been modified yet?
			if(findtextEx(temp, "Say \"", 1, 7) && length(temp) > 5)	//case sensitive means

				temp = replacetext(temp, ";", "")	//general radio

				if(findtext(trim_left(temp), ":", 6, 7))	//dept radio
					temp = copytext(trim_left(temp), 8)
					virgin = 0

				if(virgin)
					temp = copytext(trim_left(temp), 6)	//normal speech
					virgin = 0

				while(findtext(trim_left(temp), ":", 1, 2))	//dept radio again (necessary)
					temp = copytext(trim_left(temp), 3)

				if(findtext(temp, "*", 1, 2))	//emotes
					return
				temp = copytext(trim_left(temp), 1, rand(5,8))

				var/trimmed = trim_left(temp)
				if(length(trimmed))
					if(append)
						temp += pick(append)

					say(temp)
				winset(client, "input", "text=[null]")

/mob/living/carbon/human/speech_bubble_appearance()
	var/sounds_synth = FALSE
	var/datum/robolimb/robo = robolimb_model() //Will get torso manufacturer
	if(robo)
		sounds_synth = looksSynthetic() //Based on lifelike robolimb vars

	// Not lifelike and got manufacturer
	if(sounds_synth)
		return robo.speech_bubble_appearance || "synthetic"

	// Not lifelike synth, might have synth voice box
	if(!robo)
		var/obj/item/organ/internal/V = organ_in(O_VOICE)
		if(V?.is_robotic())
			return "synthetic"

	// Species might have custom one
	if(species.speech_bubble_appearance)
		return species.speech_bubble_appearance

	// NORMIE
	return ..()

/mob/living/carbon/human/say_understands(mob/other, datum/language/speaking = null)
	if(has_brain_worms()) //Brain worms translate everything. Even mice and alien speak.
		return TRUE

	if(species.can_understand(other))
		return TRUE

	//These only pertain to common. Languages are handled by mob/say_understands()
	if(!speaking)
		if(istype(other, /mob/living/carbon/alien/diona))
			if(other.languages.len >= 2) //They've sucked down some blood and can speak common now.
				return TRUE
		if(issilicon(other))
			return TRUE
		if(isbrain(other))
			return TRUE
		if(isslime(other))
			return TRUE

	return ..()

/mob/living/carbon/human/GetVoice()
	// A hook on the mob may speak for it (shadekin phase hiding): the voice it answers replaces the rest. Nothing is allocated when nothing hooks it.
	var/datum/act/name_voice/voice = ACT_ATTEMPT(src, name_voice)
	if(ACT_REFUSED_BY(voice))
		return ACT_REPLY(voice)
	act_cancel(voice)

	// Normal voice determination logic
	var/voice_sub
	if(istype(get_rig(),/obj/item/rig))
		var/obj/item/rig/rig = get_rig()
		// todo: fix this shit
		if(rig.speech && rig.speech.voice_holder && rig.speech.voice_holder.active && rig.speech.voice_holder.voice)
			voice_sub = rig.speech.voice_holder.voice
	if(!voice_sub)	// If the rig has a voice changer, then we use that. Otherwise, use this
		for(var/obj/item/gear in list(get_equipped_item(SLOT_ID_MASK),get_equipped_item(SLOT_ID_SUIT),get_equipped_item(SLOT_ID_HEAD)))
			if(!gear)
				continue
			var/obj/item/voice_changer/changer = locate_in_list(gear, /obj/item/voice_changer)
			if(changer && changer.active)
				if(changer.voice)
					voice_sub = changer.voice
				else
					voice_sub = get_id_name()
	if(voice_sub)
		return voice_sub
	var/datum/changeling/comp = is_changeling(src)
	if(comp && comp.mimicing)
		return comp.mimicing
	var/special = GetSpecialVoice()
	if(special)
		return special
	if(absorbed && isbelly(loc)) // If absorbed in a belly, check and apply absorbed rename if applicable.
		var/obj/belly/B = loc
		if(B.absorbedrename_enabled)
			var/formatted_name = B.absorbedrename_name
			formatted_name = replacetext(formatted_name,"%pred", B.owner)
			formatted_name = replacetext(formatted_name,"%belly", B.get_belly_name())
			formatted_name = replacetext(formatted_name,"%prey", name)
			return formatted_name
	return real_name


/mob/living/carbon/human/proc/SetSpecialVoice(new_voice) as null
	if(new_voice)
		STATE_SET(src, human_misc, special_voice, new_voice)
	return

/mob/living/carbon/human/proc/UnsetSpecialVoice() as null
	STATE_SET(src, human_misc, special_voice, "")
	return

/mob/living/carbon/human/proc/GetSpecialVoice() as text
	return STATE_GET(src, human_misc, special_voice)

/mob/living/carbon/human/handle_speech_problems(list/message_data)
	if(has_status(STAT_MUTED) || (sdisabilities & MUTE) || is_paralyzed())
		// MUTE shouldn't suppress noise language (audible say emotes), consistent with * emotes bypassing mute in say().
		if((sdisabilities & MUTE) && !has_status(STAT_MUTED) && !is_paralyzed())
			var/list/pieces = message_data[1]
			if(islist(pieces) && LAZYLEN(pieces))
				var/datum/multilingual_say_piece/first = pieces[1]
				if(istype(first) && first.speaking == GLOB.all_languages["Noise"])
					return ..()
		message_data[1] = ""
		return 1

	if(istype(get_equipped_item(SLOT_ID_MASK), /obj/item/clothing/mask))
		var/obj/item/clothing/mask/M = get_equipped_item(SLOT_ID_MASK)
		if(M.voicechange) //only horsemasks do this.
			message_data[1] = pick(M.say_messages)
			message_data[2] = pick(M.say_verbs)
			if(istype(M, /obj/item/clothing/mask/horsehead) && prob(0.5))
				message_data[2] = "HIIII EVERYPONY"
			return 1

	if(src.penalty_scale < 1 || (status_units(STAT_JITTERY) >= 100 && !has_status(STAT_STUTTERING))) // motor mouth, check for stuttering so anxiety doesn't do hyperzine text
		// Despite trying to url/html decode these, byond is just being bad and I dunno.
		var/static/regex/speedboost_initial = new (@"&[a-z]{2,5};|&#\d{2};","g")
		// Not herestring because bad vs code syntax highlight panics at apostrophe
		var/static/regex/speedboost_main = new ("\[ ',!?.;\]","g")
		for(var/datum/multilingual_say_piece/S in message_data[1])
			S.message = speedboost_initial.Replace(S.message, "")
			S.message = speedboost_main.Replace(S.message, "")
		return 1

	. = ..(message_data)

/mob/living/carbon/human/handle_message_mode(message_mode as text, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text, used_radios /*: list(/obj/item/radio) */)
	switch(message_mode)
		if("intercom")
			if(!restrained())
				for(var/obj/item/radio/intercom/I in exterior_seen(1))
					I.talk_into(src, message_pieces, null, verb)
					I.add_fingerprint(src)
					used_radios += I
		if("headset")
			var/obj/item/radio/R = null
			if(isradio(get_equipped_item(SLOT_ID_EAR_L)))
				R = get_equipped_item(SLOT_ID_EAR_L)
				if(R.talk_into(src, message_pieces, null, verb))
					used_radios += R
					return

			if(isradio(get_equipped_item(SLOT_ID_EAR_R)))
				R = get_equipped_item(SLOT_ID_EAR_R)
				if(R.talk_into(src, message_pieces, null, verb))
					used_radios += R
					return
		if("right ear")
			var/obj/item/radio/R = null
			if(isradio(get_equipped_item(SLOT_ID_EAR_R)))
				R = get_equipped_item(SLOT_ID_EAR_R)
			if(isradio(get_equipped_item(SLOT_ID_HAND_R)))
				R = get_equipped_item(SLOT_ID_HAND_R)
			if(istype(R))
				if(R.talk_into(src, message_pieces, null, verb))
					used_radios += R
		if("left ear")
			var/obj/item/radio/R = null
			if(isradio(get_equipped_item(SLOT_ID_EAR_L)))
				R = get_equipped_item(SLOT_ID_EAR_L)
			if(isradio(get_equipped_item(SLOT_ID_HAND_L)))
				R = get_equipped_item(SLOT_ID_HAND_L)
			if(istype(R))
				if(R.talk_into(src, message_pieces, null, verb))
					used_radios += R
		else
			if(message_mode)
				if(isradio(get_equipped_item(SLOT_ID_EAR_L)))
					if(get_equipped_item(SLOT_ID_EAR_L).talk_into(src, message_pieces, message_mode, verb))
						used_radios += get_equipped_item(SLOT_ID_EAR_L)
						return

				if(isradio(get_equipped_item(SLOT_ID_EAR_R)))
					if(get_equipped_item(SLOT_ID_EAR_R).talk_into(src, message_pieces, message_mode, verb))
						used_radios += get_equipped_item(SLOT_ID_EAR_R)

/mob/living/carbon/human/handle_speech_sound()
	var/list/returns[2]
	if(STATE_GET(src, human_misc, speech_sound_enabled) && species.speech_sounds && species.speech_sounds.len && prob(species.speech_chance)) // Sanity Check // add ability to disable speech sounds with a verb
		returns[1] = sound(pick(species.speech_sounds))
		returns[2] = 50
	return returns

/mob/living/carbon/human/binarycheck()
	. = FALSE
	var/obj/item/radio/headset/R = null
	if(istype(get_equipped_item(SLOT_ID_EAR_L), /obj/item/radio/headset))
		R = get_equipped_item(SLOT_ID_EAR_L)
		if(R.translate_binary)
			. = TRUE

	if(istype(get_equipped_item(SLOT_ID_EAR_R), /obj/item/radio/headset))
		R = get_equipped_item(SLOT_ID_EAR_R)
		if(R.translate_binary)
			. = TRUE
