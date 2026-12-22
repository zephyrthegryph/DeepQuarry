
/datum/antagonist/rogue_ai
	id = MODE_MALFUNCTION
	role_type = BE_MALF
	role_text = "Rampant AI"
	role_text_plural = "Rampant AIs"
	mob_path = /mob/living/silicon/ai
	landmark_id = "AI"
	welcome_text = "You are malfunctioning! You do not have to follow any laws."
	antag_sound = 'sound/effects/antag_notice/malf_alert.ogg'
	victory_text = "The AI has taken control of all of the station's systems."
	loss_text = "The AI has been shut down!"
	flags = ANTAG_VOTABLE | ANTAG_OVERRIDE_MOB | ANTAG_OVERRIDE_JOB | ANTAG_CHOOSE_NAME
	hard_cap = 1
	hard_cap_round = 1
	initial_spawn_req = 1
	initial_spawn_target = 1
	antaghud_indicator = "hudmalai"

/datum/antagonist/rogue_ai/New()
	..()


/datum/antagonist/rogue_ai/get_candidates()
	..()
	for(var/datum/mind/player in candidates)
		if(player.assigned_role && player.assigned_role != JOB_AI)
			remove_candidates(player)
	if(!candidates.len)
		return list()
	return candidates


// Ensures proper reset of all malfunction related things.
/datum/antagonist/rogue_ai/remove_antagonist(datum/mind/player, show_message as num, implanted as num)
	if(..(player,show_message,implanted))
		var/mob/current_mob = player.current
		if(istype(current_mob, /mob/living/silicon/ai))
			var/mob/living/silicon/ai/p = current_mob
			p.stop_malf()
		return 1
	return 0

// Malf setup things have to be here, since game tends to break when it's moved somewhere else. Don't blame me, i didn't design this system.
/datum/antagonist/rogue_ai/greet(datum/mind/player)

	// Initializes the AI's malfunction stuff.
	if(!..())
		return

	var/mob/living/silicon/ai/A = player.current
	if(!istype(A))
		log_world("## ERROR Non-AI mob designated malf AI! Report this.")
		to_chat(world, span_filter_system("##ERROR: Non-AI mob designated malf AI! Report this."))
		return

	A.setup_for_malf()
	rel_set(A, nameof(A.laws), new /datum/ai_laws/nanotrasen/malfunction)


	var/mob/living/silicon/ai/malf = player.current

	// The boot messages, at their old pace.
	after(malf, 0, GLOBAL_PROC_REF(to_chat), with = list(malf, span_notice(span_bold("SYSTEM ERROR:") + " Memory index 0x00001ca89b corrupted.")))
	after(malf, 1 SECOND, GLOBAL_PROC_REF(to_chat), with = list(malf, span_bold("running MEMCHCK")))
	after(malf, 6 SECONDS, GLOBAL_PROC_REF(to_chat), with = list(malf, span_bold("MEMCHCK") + " Corrupted sectors confirmed. Reccomended solution: Delete. Proceed? Y/N: Y"))
	// this is so CI doesn't complain about the backslash-B. Fixed at compile time (or should be).
	after(malf, 7 SECONDS, GLOBAL_PROC_REF(to_chat), with = list(malf, span_notice("Corrupted files deleted: sys\\core\\users.dat sys\\core\\laws.dat sys\\core\\\\" + "backups.dat")))
	after(malf, 9 SECONDS, GLOBAL_PROC_REF(to_chat), with = list(malf, span_notice(span_bold("CAUTION:") + " Law database not found! User database not found! Unable to restore backups. Activating failsafe AI shutd3wn52&&$#!##")))
	after(malf, 9.5 SECONDS, GLOBAL_PROC_REF(to_chat), with = list(malf, span_notice("Subroutine <b>nt_failsafe.sys</b> was terminated (#212 Routine Not Responding).")))
	after(malf, 11.5 SECONDS, GLOBAL_PROC_REF(to_chat), with = list(malf, "You are malfunctioning - you do not have to follow any laws!<br>For basic information about your abilities use command display-help<br>You may choose one special hardware piece to help you. This cannot be undone.<br>Good luck!"))


/datum/antagonist/rogue_ai/update_antag_mob(datum/mind/player, preserve_appearance)

	// Get the mob.
	if((flags & ANTAG_OVERRIDE_MOB) && (!player.current || (mob_path && !istype(player.current, mob_path))))
		var/mob/holder = player.current
		rel_set(player, nameof(player.current), new mob_path(get_turf(player.current), null, null, 1))
		player.transfer_to(player.current)
		if(holder) spent(holder)
	rel_set(player, nameof(player.original_character), player.current)
	return player.current

/datum/antagonist/rogue_ai/set_antag_name(mob/living/silicon/player)
	if(!istype(player))
		testing("rogue_ai set_antag_name called on non-silicon mob [player]!")
		return
	// Choose a name, if any.
	open_request(src, /datum/prompt/text, PROC_REF(rogue_ai_name_chosen), answerer = player, title = "Name change", question = "You are a [role_text]. Would you like to change your name to something else?", max_len = MAX_NAME_LEN, name_text = TRUE, timeout = 0)

/datum/antagonist/rogue_ai/proc/rogue_ai_name_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/living/silicon/player = A.request.answerer
	var/newname = A.answer.value
	if (newname)
		player.SetName(newname)
	if(player.mind) player.mind.set_name(player.name)

/// The /datum/antagonist/rogue_ai template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_malf() as /datum/antagonist/rogue_ai
	return SSantag?.all_antag_types[MODE_MALFUNCTION]
