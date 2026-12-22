/mob/living/silicon/robot/handle_message_mode(message_mode as text, message as text, verb as text, speaking /*: /datum/language|list(/obj/item/radio) */, used_radios /*: list(/obj/item/radio) */)
	..()
	if(message_mode)
		if(!is_component_functioning(ROBOT_SLOT_RADIO))
			to_chat(src, span_warning("Your radio isn't functional at this time."))
			return 0
		if(message_mode == "general")
			message_mode = null
		return radio.talk_into(src,message,message_mode,verb,speaking)

/mob/living/silicon/speech_bubble_appearance()
	return "synthetic"

/mob/living/silicon/ai/handle_message_mode(message_mode as text, message as text, verb as text, speaking /*: /datum/language|list(/obj/item/radio) */, used_radios /*: list(/obj/item/radio) */)
	..()
	if(message_mode == "department")
		return holopad_talk(message, verb, speaking)
	else if(message_mode)
		if (aiRadio.disabledAi || aiRestorePowerRoutine || stat)
			to_chat(src, span_danger("System Error - Transceiver Disabled."), type = MESSAGE_TYPE_WARNING)
			return 0
		if(message_mode == "general")
			message_mode = null
		return aiRadio.talk_into(src,message,message_mode,verb,speaking)

/mob/living/silicon/pai/handle_message_mode(message_mode as text, message as text, verb as text, speaking /*: /datum/language|list(/obj/item/radio) */, used_radios /*: list(/obj/item/radio) */)
	..()
	if(message_mode)
		if(message_mode == "general")
			message_mode = null
		return radio.talk_into(src,message,message_mode,verb,speaking)

/mob/living/silicon/say_quote(text as text)
	var/ending = copytext(text, length(text))

	if (ending == "?")
		return speak_query
	else if (ending == "!")
		return speak_exclamation

	return speak_statement

#define IS_AI 1
#define IS_ROBOT 2
#define IS_PAI 3

/mob/living/silicon/say_understands(other /*: /mob */, datum/language/speaking = null)
	//These only pertain to common. Languages are handled by mob/say_understands()
	if(!speaking)
		if(iscarbon(other))
			return TRUE
		if(issilicon(other))
			return TRUE
		if(isbrain(other))
			return TRUE
	return ..()

//For holopads only. Usable by AI.
/mob/living/silicon/ai/proc/holopad_talk(list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text) as num
	log_talk("(HPAD) [multilingual_to_message(message_pieces)]", LOG_SAY)

	var/obj/machinery/hologram/holopad/T = src.holo
	if(T && LAZYACCESS(T.masters, src))//If there is a hologram and its master is the user.
		var/list/listeners = get_mobs_and_objs_in_view_fast(get_turf(T), world.view)
		var/list/listening = listeners["mobs"]
		var/list/listening_obj = listeners["objs"]
		for(var/mob/M in listening)
			M.hear_holopad_talk(message_pieces, verb, src)
		for(var/obj/O in listening_obj)
			if(O == T) //Don't recieve your own speech
				continue
			O.hear_talk(src, message_pieces, verb)
		/*Radios "filter out" this conversation channel so we don't need to account for them.
		This is another way of saying that we won't bother dealing with them.*/
		var/list/combined = combine_message(message_pieces, verb, src)
		to_chat(src, span_game(span_say(span_italics("Holopad transmitted, [span_name(real_name)] [combined["formatted"]]"))))
	else
		to_chat(src, span_filter_notice("No holopad connected."))
		return 0
	return 1

/mob/living/silicon/ai/proc/holopad_emote(message as text) as num //This is called when the AI uses the 'me' verb while using a holopad.
	message = trim(message)

	if(!message)
		return

	var/obj/machinery/hologram/holopad/T = src.holo
	if(T && LAZYACCESS(T.masters, src))
		var/rendered = span_game(span_say(span_name(name) + " " + span_message(message)))
		to_chat(src, span_game(span_say(span_italics("Holopad action relayed, [span_name(real_name)] [span_message(message)]"))))
		var/obj/effect/overlay/aiholo/hologram = LAZYACCESS(T.masters, src) // for people in the hologram to hear the messages

		var/list/in_range = get_mobs_and_objs_in_view_fast(get_turf(hologram), world.view, 2) //Emotes are displayed from the hologram, not the pad
		var/list/m_viewers = in_range["mobs"]
		var/list/o_viewers = in_range["objs"]

		for(var/mob/M in m_viewers)
			if(M)
				M.show_message(rendered, 2)

		for(var/obj/O in o_viewers)
			if(O == T)
				continue
			if(O)
				O.see_emote(src, message)

		log_message("(HPAD) [message]", LOG_EMOTE)

	else //This shouldn't occur, but better safe then sorry.
		to_chat(src, span_filter_notice("No holopad connected."))
		return 0
	return 1

/mob/living/silicon/ai/emote(act as text, m_type as num, message as text, typed = FALSE as num)
	var/obj/machinery/hologram/holopad/T = holo
	if(T && LAZYACCESS(T.masters, src)) //Is the AI using a holopad?
		. = holopad_emote(message)
	else //Emote normally, then.
		. = ..()

#undef IS_AI
#undef IS_ROBOT
#undef IS_PAI
