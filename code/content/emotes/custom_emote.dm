
/// This is the custom_emote that you'll want to use if you want the mob to be able to input their emote.
/// `typed`: the player typed this emote (a say or me entry, or the answer to its prompt), as against the game making the mob emote.
/mob/proc/custom_emote(m_type = VISIBLE_MESSAGE as num, message as text, range = world.view as num, check_stat = TRUE as num, typed = FALSE as num) as num

	if((check_stat && (src && stat)) || is_paralyzed() || (!kind_of(src).use_me && typed))
		to_chat(src, "You are unable to emote.")
		return

	var/input
	if(!message)
		open_request(src, /datum/prompt/text/custom_emote, PROC_REF(custom_emote_answered), answerer = src, question = "Choose an emote to display.", m_type = m_type, range = range, check_stat = check_stat)
		return
	input = message
	process_normal_emote(m_type, input, input, range)

/// The question for a custom emote typed by its mob: what the emote was called with.
/datum/prompt/text/custom_emote
	timeout = 0
	var/m_type //: num|text|null
	var/range //: num|null
	var/check_stat //: num|null

/// The emote the mob typed: custom_emote() runs again with it (its checks are made again).
/mob/proc/custom_emote_answered(datum/act/request/A) as null
	var/datum/prompt/text/custom_emote/asked = A.answer
	if(!asked || isnull(asked.value))
		return
	custom_emote(asked.m_type, asked.value, asked.range, asked.check_stat, typed = TRUE)

/// This is the custom_emote that you'll want to use if you're forcing something to custom emote with no input from the mob.
/// By default, we have a visible message, our range is world.view, and we do NOT check the stat.
/mob/proc/automatic_custom_emote(m_type = VISIBLE_MESSAGE as num, message as text, range = world.view as num, check_stat = FALSE as num) as null
	if(check_stat && (src && stat) || is_paralyzed())
		return
	var/input = message
	process_automatic_emote(m_type, message, input, range)

//The actual meat and potatoes of the emote processing.
/mob/proc/process_normal_emote(m_type = VISIBLE_MESSAGE as num, message as text, input /*: text */, range = world.view as num) as null
	var/list/formatted /*: list(text = null|text) */
	var/runemessage
	if(input)
		formatted = format_emote(src, src, message)
		if(!islist(formatted))
			return
		message = formatted["pretext"] + formatted["nametext"] + formatted["subtext"]
		runemessage = formatted["subtext"]
		// This is just personal preference (but I'm objectively right) that custom emotes shouldn't have periods at the end in runechat
		runemessage = replacetext(runemessage,".","",length(runemessage),length(runemessage)+1)
	else
		return

	log_the_emote(src, m_type, message, input, range, runemessage)

/mob/proc/process_automatic_emote(m_type = VISIBLE_MESSAGE as num, message as text, input /*: text */, range = world.view as num) as null
	var/list/formatted /*: list(text = null|text) */
	var/runemessage
	if(input)
		formatted = format_emote(src, src, message)
		if(!islist(formatted))
			return
		message = formatted["pretext"] + formatted["nametext"] + formatted["subtext"]
		runemessage = formatted["subtext"]
		// This is just personal preference (but I'm objectively right) that custom emotes shouldn't have periods at the end in runechat
		runemessage = replacetext(runemessage,".","",length(runemessage),length(runemessage)+1)
	else
		return

	build_the_emote(m_type, message, input, range, runemessage)

/proc/log_the_emote(mob/source, m_type as num, message as text, input /*: text */, range as num, runemessage /*: text */) as null
	source.log_message(message, LOG_EMOTE) //Log before we add junk
	source.build_the_emote(m_type, message, input, range, runemessage)

/mob/proc/build_the_emote(m_type as num, message as text, input, range as num, runemessage) as null
	if(client)
		message = span_emote(span_bold("[src]") + " [input]")
		if(absorbed && isbelly(loc))
			var/obj/belly/B = loc
			if(B.absorbedrename_enabled)
				var/formatted_name = B.absorbedrename_name
				formatted_name = replacetext(formatted_name,"%pred", B.owner)
				formatted_name = replacetext(formatted_name,"%belly", B.get_belly_name())
				formatted_name = replacetext(formatted_name,"%prey", name)
				message = span_emote(span_bold("[formatted_name]") + " [input]")
	else
		message = span_npc_emote(span_bold("[src]") + " [input]")

	if(message)
		send_the_emote(m_type, message, input, range, runemessage)

/mob/proc/send_the_emote(m_type as num, message as text, input, range as num, runemessage) as null

	message = encode_html_emphasis(message)
	var/turf/T = get_turf(src)

	if(!T) return

	if(client)
		switch(STATE_GET(src, mob_misc, emote_sound_mode))
			if(EMOTE_SOUND_NO_FREQ)
				playsound(T, SFX_TALKSOUNDS_EMOTE, 75, TRUE, falloff = 1 , is_global = TRUE, frequency = 0, ignore_walls = TRUE, volume_channel = VOLUME_CHANNEL_VOICE)
			if(EMOTE_SOUND_VOICE_FREQ)
				playsound(T, SFX_TALKSOUNDS_EMOTE, 75, TRUE, falloff = 1 , is_global = TRUE, frequency = STATE_GET(src, mob_misc, voice_freq), ignore_walls = TRUE, volume_channel = VOLUME_CHANNEL_VOICE)
			if(EMOTE_SOUND_VOICE_LIST)
				playsound(T, pick(STATE_GET(src, mob_misc, voice_sounds_list)), 75, TRUE, falloff = 1 , is_global = TRUE, frequency = STATE_GET(src, mob_misc, voice_freq), ignore_walls = TRUE, volume_channel = VOLUME_CHANNEL_VOICE)

	var/list/in_range = get_mobs_and_objs_in_view_fast(T,range,2,remote_ghosts = client ? TRUE : FALSE)
	var/list/m_viewers = in_range["mobs"]
	var/list/o_viewers = in_range["objs"]

	for(var/obj/o in contents)
		o_viewers |= o

	for(var/mob/M as anything in m_viewers)
		if(M)
			var/final_message = message
			if(isobserver(M))
				final_message = span_emote(span_bold("[src]") + " ([ghost_follow_link(src, M)]) [input]")
			if(client && M && !(get_z(src) == get_z(M)))
				final_message = span_multizsay("[final_message]")
			// If you are in the same tile, right next to, or being held by a person doing an emote, you should be able to see it while blind
			if(m_type != AUDIBLE_MESSAGE && (Adjacent(M) || (istype(loc, /obj/item/holder) && loc.loc == M)))
				M.show_message(final_message)
			else
				M.show_message(final_message, m_type)
			M.create_chat_message(src, "[runemessage]", FALSE, list("emote"), (m_type == AUDIBLE_MESSAGE))

	for(var/obj/O as anything in o_viewers)
		if(O)
			var/final_message = message
			if(client && O && !(get_z(src) == get_z(O)))
				final_message = span_multizsay("[final_message]")
			O.see_emote(src, final_message, m_type)

/// Conjugates the leading verb of a bare phrase to the third person singular:
/// "shudder" to "shudders", "wince at their arm" to "winces at their arm",
/// "wipe their brow" to "wipes their brow", "clutch" to "clutches", "cry" to "cries".
/proc/third_person_phrase(phrase as text) as text
	var/split = findtext(phrase, " ")
	var/verb_word = split ? copytext(phrase, 1, split) : phrase
	var/rest = split ? copytext(phrase, split) : ""
	var/last = copytext(verb_word, -1)
	var/last_two = copytext(verb_word, -2)
	if(last == "s" || last == "x" || last == "z" || last_two == "sh" || last_two == "ch")
		verb_word += "es"
	else if(last == "y" && !findtext("aeiou", copytext(verb_word, -2, -1)))
		verb_word = copytext(verb_word, 1, -1) + "ies"
	else
		verb_word += "s"
	return verb_word + rest
