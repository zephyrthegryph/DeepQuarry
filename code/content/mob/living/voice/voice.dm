//A very, very simple mob that exists inside other objects to talk and has zero influence on the world.
/mob/living/voice
	name = "unknown person"
	desc = "How are you examining me?"
	see_invisible = SEE_INVISIBLE_LIVING
	var/obj/item/communicator/comm = null
	var/item_tf = FALSE as num



// Proc: transfer_identity()
// Parameters: 1 (speaker - the mob (usually an observer) to copy information from)
// Description: Copies the mob's icons, overlays, TOD, gender, currently loaded character slot, and languages, to src.
/mob/living/voice/proc/transfer_identity(mob/speaker) as null
	if(ismob(speaker))
		set_icon(speaker.icon)
		set_icon_state(speaker.icon_state)
		overlays = speaker.overlays
		set_timeofdeath(speaker.timeofdeath)

		set_alpha(127) //Maybe we'll have hologram calls later.
		if(speaker.client && speaker.client.prefs)
			var/datum/preferences/p = speaker.client.prefs
			name = p.read_preference(/datum/preference/name/real_name)
			set_real_name(name)
			set_gender(p.read_preference(/datum/preference/choiced/gender/identifying))

			for(var/language in p.read_preference(/datum/preference/alternate_languages)) // migrated
				add_language(language)

// Proc: Login()
// Parameters: None
// Description: Adds a static overlay to the client's screen.
/mob/living/voice/Login()
	..()
	client_screen_include(client, GLOB.global_hud.whitense)
	client_screen_include(client, GLOB.global_hud.darkMask)

// Proc: ghostize()
// Parameters: None
// Description: Sets a timeofdeath variable, to fix the free respawn bug.
/mob/living/voice/ghostize()
	STAMP(src, timeofdeath, CLOCK_WORLD)
	. = ..()

/// The menu entries show only for a voice inside a communicator (one that inhabits another item cannot hang up or change its name: it is the item).
/mob/living/voice/proc/in_communicator(datum/act/op/A) /*returns: path*/
	if(!comm)
		return MSG(req_silent)
	return null

// Menu entry Hang Up: disconnects the voice mob from the communicator.
/mob/living/voice/proc/hang_up_chosen(datum/act/op/A) as num
	if(comm)
		comm.close_connection(user = src, target = src, reason = "[src] hung up")
	else
		to_chat(src, "You appear to not be inside a communicator.  This is a bug and you should report it.")
	return OP_OK

// Menu entry Change Name: allows the voice mob to change their name, assuming it is valid.
/mob/living/voice/proc/change_name_chosen(datum/act/op/A) as num
	var/new_name = sanitizeSafe(A.step_value("name"), MAX_NAME_LEN)
	if(isnull(A.step_value("name")))
		return OP_OK
	if(new_name)
		if(comm)
			comm.visible_message(span_notice("[icon2html(comm,exterior_viewers(comm))] [src.name] has left, and now you see [new_name]."))
		//Do a bit of logging in-case anyone tries to impersonate other characters for whatever reason.
		var/msg = "[src.client.key] ([src]) has changed their communicator identity's name to [new_name]."
		message_admins(msg)
		log_game(msg)
		src.name = new_name
	else
		to_chat(src, span_warning("Invalid name.  Rejected."))
	return OP_OK

/// The name the question starts from: the one in the character preferences.
/mob/living/voice/proc/voice_name_default(datum/act/op/A) as text
	return src.client?.prefs.read_preference(/datum/preference/name/real_name)

// Proc: Life()
// Parameters: None
// Description: Checks the active variable on the Exonet node, and kills the mob if it goes down or stops existing.
/mob/living/voice/life_type_pre(datum/seq_frame/life/F)
	if(src.comm)
		if(!src.comm.node || !src.comm.node.on || !src.comm.node.allow_external_communicators)
			src.comm.close_connection(user = src, target = src, reason = "Connection to telecommunications array timed out")
	..()

// Proc: say()
// Parameters: 4 (generic say() arguments)
// Description: Adds a speech bubble to the communicator device, then calls ..() to do the real work.
/mob/living/voice/say(message as text, datum/language/speaking = null, whispering = 0 as num)
	//Speech bubbles.
	if(comm)
		var/speech_bubble_test = say_test(message)
		var/speech_type = bio.custom_speech_bubble
		if(!speech_type || speech_type == "default")
			speech_type = speech_bubble_appearance()
		var/image/speech_bubble = generate_speech_bubble(comm, "[speech_type][speech_bubble_test]")
		after(src, 3 SECONDS, GLOBAL_PROC_REF(qdel), with = list(speech_bubble))

		for(var/mob/M in exterior_hearers(comm)) //simplifed since it's just a speech bubble
			M << speech_bubble
		src << speech_bubble

	..() //mob/living/say() can do the actual talking.

// Proc: speech_bubble_appearance()
// Parameters: 0
// Description: Gets the correct icon_state information for chat bubbles to work.
/mob/living/voice/speech_bubble_appearance()
	return "comm"

/mob/living/voice/say_understands(other /*: /mob */, datum/language/speaking = null)
	//These only pertain to common. Languages are handled by mob/say_understands()
	if(!speaking)
		if(iscarbon(other))
			return TRUE
		if(issilicon(other))
			return TRUE
		if(isbrain(other))
			return TRUE
	return ..()

/mob/living/voice/custom_emote(m_type = VISIBLE_MESSAGE as num, message = null as text, range = world.view as num, typed = FALSE as num)
	if(comm)
		..(m_type, message, comm.video_range, typed = typed)
	else if(item_tf)
		..(m_type, message, range, typed = typed)

// Emotes!
/mob/living/voice/get_available_emotes()
	LAZYOR(., GLOB.simple_mob_default_emotes)

CAPABILITIES(/mob/living/voice)
	configure(mob_nature(no_vore = TRUE, can_pain_emote = FALSE))
	configure(mob_kind(emote_type = 2))
	ref_one(nameof(comm))
	finds(nameof(comm), /obj/item/communicator, near = NEAR_LOC) // the communicator carrying us
	knows(LANGUAGE_GALCOM, default = TRUE)
	op("hang_up", menu(button = "Hang Up", desc = "Disconnects you from whoever you're talking to.", category = ABILITY_CATEGORY_GENERAL), label("Hang Up"), needs(req_self(), req(PROC_REF(in_communicator), fails = FAILS_HIDDEN)), then(PROC_REF(hang_up_chosen)))
	op("change_name", menu(button = "Change Name", desc = "Changes your name.", category = ABILITY_CATEGORY_GENERAL), label("Change Name"), needs(req_self(), req(PROC_REF(in_communicator), fails = FAILS_HIDDEN)), asks(/datum/prompt/text, fields = list("title" = "Communicator", "question" = "Who would you like to be now?", "default" = computed(PROC_REF(voice_name_default)), "max_len" = MAX_NAME_LEN, "encode" = FALSE, "name_text" = TRUE, "timeout" = 0), step = "name"), then(PROC_REF(change_name_chosen)))
