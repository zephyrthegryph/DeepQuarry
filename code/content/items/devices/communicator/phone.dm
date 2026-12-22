// Proc: add_communicating()
// Parameters: 1 (comm - the communicator to add to communicating)
// Description: Used when this communicator gets a new communicator to relay say/me messages to
/obj/item/communicator/proc/add_communicating(obj/item/communicator/comm) as null
	if(!comm || !istype(comm)) return

	rel_add(src, nameof(communicating), comm)
	registry_join(REGISTRY_LISTENING_OBJECTS, src)

// Proc: del_communicating()
// Parameters: 1 (comm - the communicator to remove from communicating)
// Description: Used when this communicator is being asked to stop relaying say/me messages to another
/obj/item/communicator/proc/del_communicating(obj/item/communicator/comm) as null
	if(!comm || !istype(comm)) return

	rel_remove(src, nameof(communicating), comm)

// Proc: open_connection()
// Parameters: 2 (user - the person who initiated the connecting being opened, candidate - the communicator or observer that will connect to the device)
// Description: Typechecks the candidate, then calls the correct proc for further connecting.
/obj/item/communicator/proc/open_connection(mob/user, atom/candidate) as null
	if(isobserver(candidate))
		rel_remove(src, nameof(voice_invites), candidate)
		open_connection_to_ghost(user, candidate)
	else
		if(istype(candidate, /obj/item/communicator))
			open_connection_to_communicator(user, candidate)

// Proc: open_connection_to_communicator()
// Parameters: 2 (user - the person who initiated this and will be receiving feedback information, candidate - someone else's communicator)
// Description: Adds the candidate and src to each other's communicating lists, allowing messages seen by the devices to be relayed.
/obj/item/communicator/proc/open_connection_to_communicator(mob/user, atom/candidate) as null
	if(!istype(candidate, /obj/item/communicator))
		return
	var/obj/item/communicator/comm = candidate
	rel_remove(src, nameof(voice_invites), candidate)
	rel_remove(comm, nameof(comm.voice_requests), src)

	if(user)
		comm.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] Connecting to [src]."))
		to_chat(user, span_notice("[icon2html(src,user.client)] Attempting to call [comm]."))
		after(src, 1 SECOND, PROC_REF(dial_communicator), with = list(user, comm, 1))
		return

	src.add_communicating(comm)
	comm.add_communicating(src)

/// The dial-up fluff before two communicators connect, one line per stage.
/obj/item/communicator/proc/dial_communicator(mob/user, obj/item/communicator/comm, stage) as null
	switch(stage)
		if(1)
			to_chat(user, span_notice("[icon2html(src,user.client)] Dialing internally from [station_name()], [system_name()]."))
			after(src, 2 SECONDS, PROC_REF(dial_communicator), with = list(user, comm, 2))
		if(2)
			to_chat(user, span_notice("[icon2html(src,user.client)] Connection re-routed to [comm] at [comm.exonet.address]."))
			after(src, 4 SECONDS, PROC_REF(dial_communicator), with = list(user, comm, 3))
		if(3)
			to_chat(user, span_notice("[icon2html(src,user.client)] Connection to [comm] at [comm.exonet.address] established."))
			comm.visible_message(span_notice("[icon2html(src,exterior_viewers(src))] Connection to [src] at [exonet.address] established."))
			after(src, 2 SECONDS, PROC_REF(dial_communicator), with = list(user, comm, 4))
		if(4)
			src.add_communicating(comm)
			comm.add_communicating(src)

// Proc: open_connection_to_ghost()
// Parameters: 2 (user - the person who initiated this, candidate - the ghost that will be turned into a voice mob)
// Description: Pulls the candidate ghost from deadchat, makes a new voice mob, transfers their identity, then their client.
/obj/item/communicator/proc/open_connection_to_ghost(mob/user, mob/candidate) as null
	if(!isobserver(candidate))
		return
	//Handle moving the ghost into the new shell.
	announce_ghost_joinleave(candidate, 0, "They are occupying a personal communications device now.")
	rel_remove(src, nameof(voice_requests), candidate)
	rel_remove(src, nameof(voice_invites), candidate)
	var/mob/living/voice/new_voice = new /mob/living/voice(src) 	//Make the voice mob the ghost is going to be.
	new_voice.transfer_identity(candidate) 	//Now make the voice mob load from the ghost's active character in preferences.
	//Do some simple logging since this is a tad risky as a concept.
	var/msg = "[candidate && candidate.client ? "[candidate.client.key]" : "*no key*"] ([candidate]) has entered [src], triggered by \
	[user && user.client ? "[user.client.key]" : "*no key*"] ([user ? "[user]" : "*null*"]) at [x],[y],[z].  They have joined as [new_voice.name]."
	message_admins(msg)
	log_game(msg)
	rel_set(new_voice, nameof(new_voice.mind), candidate.mind) //Transfer the mind, if any.
	bind_player(new_voice, candidate.ckey, as_ckey = TRUE)			//Finally, bring the client over.
	rel_add(src, nameof(voice_mobs), new_voice)
	registry_join(REGISTRY_LISTENING_OBJECTS, src)

	var/atom/movable/screen/blackness = new() 	//Makes a black screen, so the candidate can't see what's going on before actually 'connecting' to the communicator.
	blackness.screen_loc = ui_entire_screen
	blackness.set_icon('icons/effects/effects.dmi')
	blackness.set_icon_state("1")
	blackness.mouse_opacity = 2			//Can't see anything!
	client_screen_add(new_voice.client, blackness)


	//Now for some connection fluff.
	if(user)
		to_chat(user, span_notice("[icon2html(src,user.client)] Connecting to [candidate]."))
	to_chat(new_voice, span_notice("[icon2html(src,new_voice.client)] Attempting to call [src]."))
	after(src, 1 SECOND, PROC_REF(dial_ghost), with = list(user, new_voice, blackness, candidate ? "[candidate]" : "someone", 1), keeps_dead = TRUE)

/// The ghost's dial-up: a black screen while the fluff plays, then the call opens.
/obj/item/communicator/proc/dial_ghost(mob/user, mob/living/voice/new_voice, atom/movable/screen/blackness, candidate_name, stage) as null
	switch(stage)
		if(1)
			to_chat(new_voice, span_notice("[icon2html(src,new_voice.client)] Dialing to [station_name()], Kara Subsystem, [system_name()]."))
			after(src, 2 SECONDS, PROC_REF(dial_ghost), with = list(user, new_voice, blackness, candidate_name, 2), keeps_dead = TRUE)
		if(2)
			to_chat(new_voice, span_notice("[icon2html(src,new_voice.client)] Connecting to [station_name()] telecommunications array."))
			after(src, 4 SECONDS, PROC_REF(dial_ghost), with = list(user, new_voice, blackness, candidate_name, 3), keeps_dead = TRUE)
		if(3)
			to_chat(new_voice, span_notice("[icon2html(src,new_voice.client)] Connection to [station_name()] telecommunications array established.  Redirecting signal to [src]."))
			after(src, 2 SECONDS, PROC_REF(dial_ghost), with = list(user, new_voice, blackness, candidate_name, 4), keeps_dead = TRUE)
		if(4)
			//We're connected, no need to hide everything.
			client_screen_remove(new_voice.client, blackness)
			spent(blackness, user)

			to_chat(new_voice, span_notice("[icon2html(src,new_voice.client)] Connection to [src] established."))
			to_chat(new_voice, span_infoplain(span_bold("To talk to the person on the other end of the call, just talk normally.")))
			to_chat(new_voice, span_infoplain(span_bold("If you want to end the call, use the 'Hang Up' verb.  The other person can also hang up at any time.")))
			to_chat(new_voice, span_infoplain(span_bold("Remember, your character does not know anything you've learned from observing!")))
			if(new_voice.mind)
				new_voice.mind.set_assigned_role(JOB_DISEMBODIED_VOICE)
			if(user)
				to_chat(user, span_notice("[icon2html(src,new_voice.client)] Your communicator is now connected to [candidate_name]'s communicator."))

// Proc: close_connection()
// Parameters: 3 (user - the user who initiated the disconnect, target - the mob or device being disconnected, reason - string shown when disconnected)
// Description: Deletes specific voice_mobs or disconnects communicators, and shows a message to everyone when doing so.  If target is null, all communicators
//				and voice mobs are removed.
/obj/item/communicator/proc/close_connection(mob/user, atom/target, reason as text) as null
	if(length(voice_mobs) == 0 && length(communicating) == 0)
		return

	for(var/mob/living/voice/voice in voice_mobs?.Copy()) //Handle ghost-callers
		if(target && voice != target) //If no target is inputted, it deletes all of them.
			continue
		to_chat(voice, span_danger("[icon2html(src,voice.client)] [reason]."), type = MESSAGE_TYPE_WARNING)
		visible_message(span_danger("[icon2html(src,exterior_viewers(src))] [reason]."), chat_type = MESSAGE_TYPE_WARNING)
		rel_remove(src, nameof(voice_mobs), voice)

	for(var/obj/item/communicator/comm in communicating) //Now we handle real communicators.
		if(target && comm != target)
			continue
		src.del_communicating(comm)
		comm.del_communicating(src)
		comm.visible_message(span_danger("[icon2html(src,exterior_viewers(src))] [reason]."), chat_type = MESSAGE_TYPE_WARNING)
		visible_message(span_danger("[icon2html(src,exterior_viewers(src))] [reason]."), chat_type = MESSAGE_TYPE_WARNING)
		if(comm.camera && video_source == comm.camera) //We hung up on the person on video
			end_video()
		if(camera && comm.video_source == camera) //We hung up on them while they were watching us
			comm.end_video()

	if(length(voice_mobs) == 0 && length(communicating) == 0)
		registry_leave(REGISTRY_LISTENING_OBJECTS, src)

// Proc: request()
// Parameters: 1 (candidate - the ghost or communicator wanting to call the device)
// Description: Response to a communicator or observer trying to call the device.  Adds them to the list of requesters
/obj/item/communicator/proc/request(atom/candidate) as null
	if(candidate in voice_requests)
		return
	var/who = null
	if(isobserver(candidate))
		who = candidate.name
	else if(istype(candidate, /obj/item/communicator))
		var/obj/item/communicator/comm = candidate
		who = comm.owner
		rel_add(comm, nameof(comm.voice_invites), src)

	if(!who)
		return

	rel_add(src, nameof(voice_requests), candidate)

	if(ringer)
		play_sfx(src, SFX_MACHINES_TWOBEEP)
		for (var/mob/O in exterior_hearers(2, loc))
			O.show_message(text("[icon2html(src,O.client)] *beep*"))

	set_alert_called(1)

	//Search for holder of the device.
	var/mob/living/L = null
	if(loc && isliving(loc))
		L = loc

	if(L)
		to_chat(L, span_notice("[icon2html(src,L.client)] Communications request from [who]."))

// Proc: del_request()
// Parameters: 1 (candidate - the ghost or communicator to be declined)
// Description: Declines a request and cleans up both ends
/obj/item/communicator/proc/del_request(atom/candidate) as null
	if(!(candidate in voice_requests))
		return

	if(isobserver(candidate))
		to_chat(candidate, span_warning("Your communicator call request was declined."))
	else if(istype(candidate, /obj/item/communicator))
		var/obj/item/communicator/comm = candidate
		rel_remove(comm, nameof(comm.voice_invites), src)

	rel_remove(src, nameof(voice_requests), candidate)

	//Search for holder of our device.
	var/mob/living/us = null
	if(loc && isliving(loc))
		us = loc

	if(us)
		to_chat(us, span_notice("[icon2html(src,us.client)] Declined request."))

// Proc: see_emote()
// Parameters: 2 (M - the mob the emote originated from, text - the emote's contents)
// Description: Relays the emote to all linked communicators.
/obj/item/communicator/see_emote(mob/living/M, text as text)

	for(var/obj/item/communicator/comm in communicating)
		var/turf/T = get_turf(comm)
		if(!T) return
		// for commlinks
		var/list/mobs_to_relay
		if(istype(comm,/obj/item/communicator/commlink))
			var/obj/item/communicator/commlink/CL = comm
			mobs_to_relay = list(CL.nif.human)
		else
			var/list/in_range = get_mobs_and_objs_in_view_fast(T,world.view,0) //Range of 3 since it's a tiny video display
			mobs_to_relay = in_range["mobs"]
		var/rendered = "[icon2html(src,mobs_to_relay)] " + span_message("[text]")
		for(var/mob/mob in mobs_to_relay) //We can't use visible_message(), or else we will get an infinite loop if two communicators hear each other.
			var/dst = exterior_dist(get_turf(mob),get_turf(comm))
			if(dst <= video_range)
				mob.show_message(rendered)
			else
				to_chat(mob, "You can barely see some movement on \the [src]'s display.")

	..()

// Proc: hear_talk()
// Parameters: 3 (M - the mob the speech originated from,
//                list/message_pieces - what is being said w/ baked languages,
//                verb - the word used to describe how text is being said)
// Description: Relays the speech to all linked communicators.
/obj/item/communicator/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	for(var/obj/item/communicator/comm in communicating)
		var/turf/T = get_turf(comm)
		if(!T) return
		// for commlinks
		var/list/mobs_to_relay
		if(istype(comm,/obj/item/communicator/commlink))
			var/obj/item/communicator/commlink/CL = comm
			mobs_to_relay = list(CL.nif.human)
		else
			var/list/in_range = get_mobs_and_objs_in_view_fast(T,world.view,0) //Range of 3 since it's a tiny video display
			mobs_to_relay = in_range["mobs"]

		for(var/mob/mob in mobs_to_relay)
			var/list/combined = mob.combine_message(message_pieces, verb, M)
			var/message = combined["formatted"]
			var/name_used = M.GetVoice()
			var/rendered = null
			rendered = span_game(span_say("[icon2html(src,mobs_to_relay)] [span_name(name_used)] [message]"))
			mob.show_message(rendered, 2)

// Proc: show_message()
// Parameters: 4 (msg - the message, type - number to determine if message is visible or audible, alt - unknown, alt_type - unknown)
// Description: Relays the message to all linked communicators.
/obj/item/communicator/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)

	for(var/obj/item/communicator/comm in communicating)
		var/turf/T = get_turf(comm)
		if(!T) return
		var/list/in_range = get_mobs_and_objs_in_view_fast(T,world.view,0)
		var/list/mobs_to_relay = in_range["mobs"]
		var/rendered = "[icon2html(src, mobs_to_relay)] " + span_message("[msg]")
		for(var/mob/mob in mobs_to_relay)
			mob.show_message(rendered, chat_type = chat_type)
	..()

// Verb: join_as_voice()
// Parameters: None
// Description: Allows ghosts to call communicators, if they meet all the requirements.
/mob/observer/dead/proc/join_as_voice() as null
	if(ticker_current_state() < GAME_STATE_PLAYING)
		to_chat(src, span_danger("The game hasn't started yet!"), type = MESSAGE_TYPE_WARNING)
		return

	if (!src.stat)
		return

	var/prefs_name = src.client.prefs.read_preference(/datum/preference/name/real_name)
	open_request(src, /datum/prompt/choice/join_as_voice, PROC_REF(join_as_voice_confirmed), answerer = src, question = "Would you like to talk as [prefs_name], over a communicator? This will reset your respawn timer, if someone answers.", prefs_name = prefs_name)

/datum/prompt/choice/join_as_voice
	title = "Join as Voice?"
	timeout = 0
	buttons = TRUE
	choices = list("Yes", "No")
	var/prefs_name //: text|null

/mob/observer/dead/proc/join_as_voice_confirmed(datum/act/request/A) as null
	if(!A.answer || A.answer.value != "Yes")
		return
	return join_as_voice_apply(A)

/mob/observer/dead/proc/join_as_voice_apply(datum/act/request/A) as null
	var/datum/prompt/choice/join_as_voice/ask = A.answer
	var/prefs_name = ask.prefs_name

	if(CONFIG_GET(flag/antag_hud_restricted) && has_enabled_antagHUD == 1)
		to_chat(src, span_danger("You have used the antagHUD and cannot respawn or use communicators!"), type = MESSAGE_TYPE_WARNING)
		return

	for(var/mob/living/L in REGISTRY_MEMBERS(REGISTRY_MOBS)) //Simple check so you don't have dead people calling.
		if(prefs_name == L.real_name)
			to_chat(src, span_danger("Your identity is already present in the game world.  Please load in a different character first."), type = MESSAGE_TYPE_WARNING)
			return

	var/obj/machinery/exonet_node/E = get_exonet_node()
	if(!E || !E.on || !E.allow_external_communicators)
		to_chat(src, span_danger("The Exonet node at telecommunications is down at the moment, or is actively blocking you, \
		so your call can't go through."), type = MESSAGE_TYPE_WARNING)
		return

	var/list/choices /*: list(/obj/item/communicator) */ = list()
	for(var/obj/item/communicator/comm in REGISTRY_MEMBERS(REGISTRY_COMMUNICATORS))
		if(!comm.network_visibility || !comm.exonet || !comm.exonet.address)
			continue
		choices.Add(comm)

	if(!choices.len)
		to_chat(src, span_danger("There are no available communicators, sorry."), type = MESSAGE_TYPE_WARNING)
		return

	open_request(src, /datum/prompt/choice, PROC_REF(voice_request_target_chosen), answerer = src, title = "Recipient Choice", question = "Send a voice request to whom?", choices = choices, timeout = 0)

/mob/observer/dead/proc/voice_request_target_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/obj/item/communicator/chosen_communicator = A.answer.value
	var/mob/observer/dead/O = src
	if(O.exonet && chosen_communicator.exonet)
		O.exonet.send_message(chosen_communicator.exonet.address, "voice")

		to_chat(src, "A communications request has been sent to [chosen_communicator].  Now you need to wait until someone answers.")

// Proc: connect_video()
// Parameters: user - the mob doing the viewing of video, comm - the communicator at the far end
// Description: Sets up a videocall and puts the first view into it using watch_video, and updates the icon
/obj/item/communicator/proc/connect_video(mob/user,obj/item/communicator/comm) as null
	if((!user) || (!comm) || user.stat) return //KO or dead, or already in a video

	if(video_source) //Already in a video
		to_chat(user, span_danger("You are already connected to a video call!"), type = MESSAGE_TYPE_WARNING)
		return

	if(user.blinded) //User is blinded
		to_chat(user, span_danger("You cannot see well enough to do that!"), type = MESSAGE_TYPE_WARNING)
		return

	if(!(src in comm.communicating) || !comm.camera) //You called someone with a broken communicator or one that's fake or yourself or something
		to_chat(user, span_danger("[icon2html(src, user.client)]ERROR: Video failed. Either bandwidth is too low, or the other communicator is malfunctioning."), type = MESSAGE_TYPE_WARNING)
		return

	to_chat(user, span_notice("[icon2html(src, user.client)] Attempting to start video over existing call."))
	after(src, 3 SECONDS, PROC_REF(connect_video_done), with = list(user, comm))

/obj/item/communicator/proc/connect_video_done(mob/user, obj/item/communicator/comm) as null
	if(video_source || !(src in comm.communicating) || !comm.camera)
		return
	to_chat(user, span_notice("[icon2html(src, user.client)] Please wait..."))

	rel_set(src, nameof(video_source), comm.camera)
	comm.visible_message(span_danger("[icon2html(src,exterior_viewers(src))] New video connection from [comm]."), chat_type = MESSAGE_TYPE_INFO)
	update_active_camera_screen()
	observe(video_source, /datum/notice/movable_attempted_move, src, then(PROC_REF(update_active_camera_screen)))
	add_recursive_move(video_source)

// Proc: end_video()
// Parameters: reason - the text reason to print for why it ended
// Description: Ends the video call by clearing video_source
/obj/item/communicator/proc/end_video(reason as text) as null
	unobserve(video_source, /datum/notice/movable_attempted_move, src)
	show_static()
	rel_clear(src, nameof(video_source))

	if(reason)
		visible_message(reason)
