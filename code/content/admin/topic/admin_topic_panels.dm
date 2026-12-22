// Admin panel href actions: tickets, permissions, round control, notes and misc panels.
// The owner + href-token gate is extend(TAG_TOPIC, needs(...)) in CAPABILITIES(/datum/admins) (topic_owner_only(), code/modules/admin/topic.dm).


/datum/admins/proc/topic_ticket(datum/act/op/A, href_ticket /*: /datum/ticket */, href_ticket_action as text) as null
	var/mob/user = A.actor
	var/datum/ticket/T = href_ticket
	T.Action(href_ticket_action, user)

/datum/admins/proc/topic_tickets(datum/act/op/A, href_tickets as num) as null
	var/mob/user = A.actor
	GLOB.tickets.BrowseTickets(href_tickets, user)

/datum/admins/proc/topic_editrightsbrowser(datum/act/op/A) as null
	edit_admin_permissions(PERMISSIONS_PAGE_PERMISSIONS)

/datum/admins/proc/topic_editrightsbrowserranks(datum/act/op/A, href_editrightsaddrank as text, href_editrightsremoverank as text, href_editrightseditrank as text) as null
	var/mob/user = A.actor
	if(href_editrightsaddrank)
		add_rank(user = user)
	else if(href_editrightsremoverank)
		remove_rank(href_editrightsremoverank, user = user)
	else if(href_editrightseditrank)
		change_rank(href_editrightseditrank, user = user)
	edit_admin_permissions(PERMISSIONS_PAGE_RANKS)

/datum/admins/proc/topic_editrightsbrowserlogging(datum/act/op/A, href_editrightslogtarget as text, href_editrightslogactor as text, href_editrightslogoperation as text, href_editrightslogpage as text) as null
	edit_admin_permissions(PERMISSIONS_PAGE_LOGGING, href_editrightslogtarget, href_editrightslogactor, href_editrightslogoperation, href_editrightslogpage)

/datum/admins/proc/topic_editrightsbrowserhousekeep(datum/act/op/A, href_editrightschange as text, href_editrightsremove as text, href_editrightsremoverank as text) as null
	var/mob/user = A.actor
	if(href_editrightschange)
		permission_housekeeping_stage(user, href_editrightschange, FALSE)
	else if(href_editrightsremove)
		permission_housekeeping_stage(user, href_editrightsremove, TRUE)
	else if(href_editrightsremoverank)
		remove_rank(href_editrightsremoverank, user = user)
	edit_admin_permissions(PERMISSIONS_PAGE_HOUSEKEEPING)

/datum/admins/proc/topic_editrights(datum/act/op/A, href_editrights as text, href_key as text) as null
	var/mob/user = A.actor
	edit_rights_topic(href_editrights, href_key, user = user)

/datum/admins/proc/topic_call_shuttle(datum/act/op/A, href_call_shuttle as text) as null
	var/mob/user = A.actor
	if(ticker_mode().name == "blob")
		tgui_alert_async(user, "You can't call the shuttle during blob!")
		return

	switch(href_call_shuttle)
		if("1")
			if(!SSticker || !SSemergency_shuttle.location())
				return
			if(SSemergency_shuttle.can_call())
				SSemergency_shuttle.call_evac()
				log_admin("[key_name(user)] called the Emergency Shuttle")
				message_admins(span_blue("[key_name_admin(user)] called the Emergency Shuttle to the station."), 1)

		if("2")
			if(!SSticker || !SSemergency_shuttle.location())
				return
			if(SSemergency_shuttle.can_call())
				SSemergency_shuttle.call_evac()
				log_admin("[key_name(user)] called the Emergency Shuttle")
				message_admins(span_blue("[key_name_admin(user)] called the Emergency Shuttle to the station."), 1)

			else if(SSemergency_shuttle.can_recall())
				SSemergency_shuttle.recall()
				log_admin("[key_name(user)] sent the Emergency Shuttle back")
				message_admins(span_blue("[key_name_admin(user)] sent the Emergency Shuttle back."), 1)

/// What the shuttle is counting down to: "launch", "arrive", or null while it is neither.
/datum/admins/proc/shuttle_countdown_kind() as text
	if(emergency_shuttle_wait_for_launch())
		return "launch"
	if(read_once(SSemergency_shuttle.has_arrival_countdown()))
		return "arrive"
	return null

/// when: the shuttle is counting down to launch.
/datum/admins/proc/shuttle_is_launching(datum/act/op/A) as num
	return shuttle_countdown_kind() == "launch"

/// when: the shuttle is in transit with an arrival time.
/datum/admins/proc/shuttle_is_arriving(datum/act/op/A) as num
	return shuttle_countdown_kind() == "arrive"

/datum/admins/proc/shuttle_launch_default(datum/act/op/A) as num
	return SSemergency_shuttle.estimate_launch_time()

/datum/admins/proc/shuttle_arrival_default(datum/act/op/A) as num
	return SSemergency_shuttle.estimate_arrival_time()

/datum/admins/proc/topic_edit_shuttle_time(datum/act/op/A) as null
	var/mob/user = A.actor
	var/kind = shuttle_countdown_kind()
	if(kind == "launch")
		var/new_time_left = A.step_value("launch")
		if(isnull(new_time_left))
			return

		SSemergency_shuttle.edit_launch_countdown(new_time_left)

		log_admin("[key_name(user)] edited the Emergency Shuttle's launch time to [new_time_left]")
		message_admins(span_blue("[key_name_admin(user)] edited the Emergency Shuttle's launch time to [new_time_left SECONDS]"), 1)
	else if(kind == "arrive")
		var/new_time_left = A.step_value("arrive")
		if(isnull(new_time_left))
			return
		SSemergency_shuttle.edit_arrival_countdown(new_time_left)

		log_admin("[key_name(user)] edited the Emergency Shuttle's arrival time to [new_time_left]")
		message_admins(span_blue("[key_name_admin(user)] edited the Emergency Shuttle's arrival time to [new_time_left SECONDS]"), 1)
	else
		tgui_alert_async(user, "The shuttle is neither counting down to launch nor is it in transit. Please try again when it is.")

/datum/admins/proc/topic_delay_round_end(datum/act/op/A) as null
	var/mob/user = A.actor
	SSticker.toggle_round_end_delay()
	log_admin("[key_name(user)] [ticker_delay_end() ? "delayed the round end" : "has made the round end normally"].")
	message_admins(span_blue("[key_name(user)] [ticker_delay_end() ? "delayed the round end" : "has made the round end normally"]."), 1)

MSG_DEF_SELF(admin_topic/round_started, "The game has already started.")

/datum/admins/proc/round_not_started(datum/act/op/A) /*returns: path*/
	return (!(SSticker && ticker_mode())) ? null : MSG(admin_topic/round_started)

/// The game modes an admin can pick before the round starts: label -> mode.
/datum/admins/proc/c_mode_choices() as /list /*returns: list(text = text)*/
	var/list/label_to_mode /*: list(text = text) */ = list()
	for(var/mode in config.modes)
		label_to_mode["[config.mode_names[mode]]"] = mode
	return label_to_mode

/datum/admins/proc/c_mode_labels(datum/act/op/A) as /list /*returns: list(text)*/
	return assoc_to_keys(c_mode_choices())

/datum/admins/proc/c_mode_question(datum/act/op/A) as text
	return "What mode do you wish to play? (current: [GLOB.master_mode])"

/datum/admins/proc/topic_c_mode(datum/act/op/A) as null
	var/mob/user = A.actor
	var/pick = A.step_value("mode")
	if(!pick)
		return
	var/picked_mode = c_mode_choices()[pick]
	if(picked_mode)
		admin_set_master_mode(user, picked_mode)

/datum/admins/proc/topic_c_mode2(datum/act/op/A, href_c_mode2 as text) as null
	var/mob/user = A.actor
	admin_set_master_mode(user, href_c_mode2)

/// Sets the round's game mode before it starts.
/datum/admins/proc/admin_set_master_mode(mob/user, mode) as null
	if(!check_rights_for(user?.client, R_ADMIN|R_SERVER|R_EVENT) || !mode)
		return
	if(SSticker && ticker_mode())
		tgui_alert_async(user, "The game has already started.")
		return
	GLOB.master_mode = mode
	log_admin("[key_name(user)] set the mode as [config.mode_names[GLOB.master_mode]].")
	message_admins(span_blue("[key_name_admin(user)] set the mode as [config.mode_names[GLOB.master_mode]]."))
	to_chat(world, span_world(span_blue("The mode is now: [config.mode_names[GLOB.master_mode]]")))
	Game() // updates the main game menu
	world.save_mode(GLOB.master_mode)

/datum/admins/proc/topic_check_antagonist(datum/act/op/A) as null
	var/mob/user = A.actor
	check_antagonists(user.client)

/datum/admins/proc/topic_viewruntime(datum/act/op/A, href_viewruntime /*: /datum/error_viewer */, href_viewruntime_backto /*: /datum/error_viewer */, href_viewruntime_linear as text) as null
	var/datum/error_viewer/error_viewer = href_viewruntime
	error_viewer.show_to(owner(), href_viewruntime_backto, href_viewruntime_linear)

/datum/admins/proc/topic_adminchecklaws(datum/act/op/A) as null
	var/mob/user = A.actor
	output_ai_laws(user)

/datum/admins/proc/topic_spawn_panel(datum/act/op/A) as null
	var/mob/user = A.actor
	SSadmin_verbs.dynamic_invoke_verb(user, /datum/admin_verb/spawn_panel)

/datum/admins/proc/topic_populate_inactive_customitems(datum/act/op/A) as null
	populate_inactive_customitems_list(owner())

// GLOB.vsc was a ZAS atmos-tuning settings holder; removed in LINDA
// migration since LINDA tuning is compile-time in auxmos. Stub admin response.
/datum/admins/proc/topic_vsc(datum/act/op/A) as null
	var/mob/user = A.actor
	to_chat(user, span_warning("Atmos config (GLOB.vsc) is a ZAS feature; under LINDA, tuning lives at the auxmos crate level."))

/datum/admins/proc/topic_notes(datum/act/op/op_act, href_notes as text, href_ckey as text, href_mob /*: /mob */, href_index as num) as null
	var/mob/user = op_act.actor
	var/ckey = href_ckey
	if(!ckey)
		var/mob/M = href_mob
		if(M)
			ckey = M.ckey

	switch(href_notes)
		if("show")
			var/datum/tgui_module/player_notes_info/A = new(src)
			A.set_key(ckey)
			A.tgui_interact(user)
		if("list")
			PlayerNotesPage(user, href_index)

/datum/prompt/choice/admin_round_mode_topic
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/choice/admin_round_mode_topic/recheck_extra()
	if(!owner || QDELETED(owner) || !answerer || QDELETED(answerer))
		return "gone"
	return null

/datum/prompt/choice/admin_round_mode_topic/normalize(given as text)
	return istext(given) ? given : null

/datum/prompt/choice/admin_round_mode_topic/refusal(given as text)
	return null
