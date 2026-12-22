/mob/proc/get_available_emotes() as /list /*returns: list(path)*/
	return GLOB.default_mob_emotes.Copy()

/mob/proc/can_emote(emote_type) as num
	return (stat == CONSCIOUS)

#define EMOTE_REFRESH_SPAM_COOLDOWN (5 SECONDS)
/mob/living/can_emote(emote_type)
	return (..() && !(has_status(STAT_MUTED) && emote_type == AUDIBLE_MESSAGE))

/// The question for the text of a custom emote: what emote() was called with.
/datum/prompt/text/emote_message
	timeout = 0
	var/act //: text|null
	var/m_type //: num|text|null

/// The question whether a custom emote is audible: what emote() was called with.
/datum/prompt/choice/emote_audible
	timeout = 0
	var/act //: text|null
	var/message //: text|null

/// The text typed for a custom emote: emote() runs again with it (its checks are made again), reflecting too long messages.
/mob/proc/emote_message_answered(datum/act/request/A) as null
	var/datum/prompt/text/emote_message/asked = A.answer
	if(!asked || isnull(asked.value))
		return
	var/message = sanitize_or_reflect(asked.value, src) // Reflect too long messages, within reason
	if(!message)
		return
	emote(asked.act, asked.m_type, message, typed = TRUE)

/// Whether the custom emote is audible: emote() runs again with the type (its checks are made again).
/mob/proc/emote_audible_answered(datum/act/request/A) as null
	var/datum/prompt/choice/emote_audible/asked = A.answer
	if(!asked || isnull(asked.value))
		return
	emote(asked.act, asked.value == "Yes" ? AUDIBLE_MESSAGE : VISIBLE_MESSAGE, asked.message, typed = TRUE)

/// `typed`: the player typed this emote (a say or me entry, or the answer to its prompt), as against the game making the mob emote.
/mob/proc/emote(act as text, m_type as num, message as text, typed = FALSE as num) as num
	set waitfor = FALSE // ALLOW(scheduler): waits on a prompt (custom emote tgui_input_text/tgui_alert)
	// s-s-snowflake
	if(src.stat == DEAD && act != "deathgasp")
		return
	if(is_paralyzed())
		return

	if(typed) //client-called emote
		if (client && (client.prefs.muted & MUTE_IC))
			to_chat(src, span_warning("You cannot send IC messages (muted)."))
			return

		if(!COOLDOWN_FINISHED(cooldowns_view(src), next_emote))
			to_chat(src, span_warning("You cannot use another emote yet."))
			return
		if(mob_rules_of(src).forced_psay)
			pme(message)
			return
		if(STATE_GET(src, connection, autowhisper))
			return me_verb_subtle(message)

		if(act == "help")
			if(COOLDOWN_FINISHED(cooldowns_view(src), next_emote_refresh))
				var/list/usable_emotes /*: list(text = /datum/decl/emote) */ = list()
				STATE_SET(src, cooldowns, next_emote_refresh, world.time + (EMOTE_REFRESH_SPAM_COOLDOWN))
				for(var/emote in get_available_emotes())
					var/datum/decl/emote/emote_datum = GLOB.decls_repository.get_decl(emote)
					if(emote_datum.mob_can_use(src))
						usable_emotes[emote_datum.key] = emote_datum
				STATE_SET(src, mob_misc, last_emote_summary, english_list(sortAssoc(usable_emotes)))
			to_chat(src,span_bold("Usable emotes:") + " [STATE_GET(src, mob_misc, last_emote_summary)].")
			return

		if(!can_emote(m_type))
			to_chat(src, span_warning("You cannot currently [m_type == AUDIBLE_MESSAGE ? "audibly" : "visually"] emote!"))
			return

		if(act == "me")
			return custom_emote(m_type, message, typed = typed)

		if(act == "custom")
			if(!message)
				open_request(src, /datum/prompt/text/emote_message, PROC_REF(emote_message_answered), answerer = src, question = "Choose an emote to display.", encode = FALSE, act = act, m_type = m_type)
				return
			if (!m_type)
				open_request(src, /datum/prompt/choice/emote_audible, PROC_REF(emote_audible_answered), answerer = src, question = "Is this an audible emote?", title = "Emote", choices = list("Yes", "No"), buttons = TRUE, act = act, message = message)
				return
			return custom_emote(m_type, message, typed = typed)

	var/full_act = act
	var/splitpoint = findtext(act, " ")
	if(splitpoint > 0)
		var/tempstr = act
		act = copytext(tempstr,1,splitpoint)
		message = copytext(tempstr,splitpoint+1,0)

	// NIF soulcatcher shortcuts
	if(act == "nsay")
		return nsay(message)

	if(act == "nme")
		return nme(message)

	var/datum/decl/emote/use_emote = get_emote_by_key(act)
	// Emotes the game makes a mob do (symptoms, reagents, reflexes) aren't typed
	// by the player: a phrase that isn't a registered key is shown as a custom
	// emote in the third person, and one the mob can't use is skipped silently.
	var/involuntary = !typed
	if(!istype(use_emote))
		if(involuntary)
			automatic_custom_emote(VISIBLE_MESSAGE, third_person_phrase(full_act), check_stat = TRUE)
			return
		to_chat(src, span_warning("Unknown emote '[act]'. Type " + span_bold("say *help") + " for a list of usable emotes. ([act] [message])")) // Add full message in the event you used * instead of ! or something like that
		return

	if(!use_emote.mob_can_use(src))
		if(involuntary)
			return
		to_chat(src, span_warning("You cannot use the emote '[act]'. Type <b>say *help</b> for a list of usable emotes."))
		return

	if(m_type != use_emote.message_type && use_emote.conscious && stat != CONSCIOUS)
		return

	STATE_SET(src, cooldowns, next_emote, world.time + (use_emote.emote_delay))
	if(use_emote.message_type == AUDIBLE_MESSAGE && is_muzzled())
		var/muffle_message = use_emote.emote_message_muffled || "makes a muffled sound."
		audible_message(span_bold("\The [src]") + " [muffle_message]", runemessage = "[muffle_message]")
		return

	use_emote.do_emote(src, message)
	for (var/obj/item/implant/I in contents_of(src))
		if (I.implanted)
			// Preserve the initiating classification across emote effect callbacks.
			I.trigger(act, src, involuntary ? null : src)

#undef EMOTE_REFRESH_SPAM_COOLDOWN

/proc/format_emote(mob/source, emoter /*: /mob */ = null, message = null as text) as /list /*returns: list(text = null|text)*/
	var/pretext
	var/subtext
	var/nametext
	var/end_char
	var/start_char
	var/name_anchor

	if(!message || !emoter)
		return

	message = html_decode(message)

	name_anchor = findtext(message, "*")
	if(name_anchor > 0) // User supplied emote with visible_emote token (default ^)
		pretext = copytext(message, 1, name_anchor)
		subtext = copytext(message, name_anchor + 1, length(message) + 1)
	else
		// No token. Just the emote as usual.
		subtext = message

	// Oh shit, we got this far! Let's see... did the user attempt to use more than one token?
	if(findtext(subtext, "*"))
		// abort abort!
		to_chat(emoter, span_warning("You may use only one \"["*"]\" symbol in your emote."))
		to_chat(emoter, span_warning(message))
		return

	if(pretext)
		// Add a space at the end if we didn't already supply one.
		end_char = copytext(pretext, length(pretext), length(pretext) + 1)
		if(end_char != " ")
			pretext += " "

	// Grab the last character of the emote message.
	end_char = copytext(subtext, length(subtext), length(subtext) + 1)
	if(!(end_char in list(".", "?", "!", "\"", "-", "~"))) // gotta include ~ for all you fucking weebs
		// No punctuation supplied. Tack a period on the end.
		subtext += "."

	// Add a space to the subtext, unless it begins with an apostrophe or comma.
	if(subtext != ".")
		// First, let's get rid of any existing space, to account for sloppy emoters ("X, ^ , Y")
		subtext = trim_left(subtext)
		start_char = copytext(subtext, 1, 2)
		if(start_char != "," && start_char != "'")
			subtext = " " + subtext

	pretext = capitalize(html_encode(pretext))
	nametext = html_encode(nametext)
	subtext = html_encode(subtext)
	// Store the player's name in a nice bold, naturalement
	nametext = span_bold("[emoter]")
	return list("pretext" = pretext, "nametext" = nametext, "subtext" = subtext)

// Specific mob type exceptions below.
/mob/living/silicon/ai/emote(act as text, type, message as text, typed = FALSE as num)
	var/obj/machinery/hologram/holopad/T = src.holo
	if(T && LAZYACCESS(T.masters, src)) //Is the AI using a holopad?
		src.holopad_emote(message)
	else //Emote normally, then.
		..()
