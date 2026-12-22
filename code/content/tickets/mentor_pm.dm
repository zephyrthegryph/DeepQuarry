//
// CLIENT PROCS
//

/client/verb/mentorhelp(msg as text) as null
	set hidden = TRUE // the Adminhelp window (F1) asks which help you want
	set name = "Mentorhelp"

	//handle muting and automuting
	if(prefs.muted & MUTE_ADMINHELP)
		to_chat(src, span_danger("Error: Mentor-PM: You cannot send adminhelps (Muted)."), type = MESSAGE_TYPE_WARNING)
		return
	if(handle_spam_prevention(MUTE_ADMINHELP))
		return

	// `msg as text` is raw player input and is shown to every staff member (MessageNoRecipient,
	// AddInteraction), so sanitize it once here. Replay keeps the original raw argument
	// to avoid encoding it a second time.
	// /datum/ticket/New() takes the raw text: it sanitizes its own copy and forwards the raw text to Discord.
	var/raw_msg = copytext(msg, 1, MAX_MESSAGE_LEN)
	var/clean_msg = sanitize(raw_msg)
	if(!clean_msg)
		return

	//remove out adminhelp verb temporarily to prevent spamming of admins.
	grant(verb_grant_target(src), granted_verb(/client/verb/mentorhelp, hidden = TRUE), verb_grant_target(src), lasts = 1 MINUTES) // mentorhelp cooldown

	feedback_add_details("admin_verb","Mentorhelp") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!
	if(current_ticket())
		var/input = ticket_help_question(usr, "mentorhelp", "k26", msg, length(args) > 1 ? args[2] : null, "You already have a ticket open. Is this for the same issue?", "Duplicate?", list("Yes", "No"))
		if(isnull(input))
			return
		if(!input)
			return
		if(input == "Yes")
			if(current_ticket())
				log_admin("Mentorhelp: [key_name(src)]: [clean_msg]")
				current_ticket().MessageNoRecipient(clean_msg)
				to_chat(src, span_adminnotice(span_mentor("Mentor-PM to-" + span_bold("Mentors") + ": [clean_msg]")))
				return
			else
				to_chat(src, span_warning("Ticket not found, creating new one..."))
		else
			current_ticket().AddInteraction("[usr.ckey] opened a new ticket.")
			current_ticket().Resolve(usr)

	new /datum/ticket(raw_msg, src, FALSE, 0)

//admin proc
ADMIN_VERB(cmd_mentor_ticket_panel, (R_ADMIN|R_SERVER|R_MOD|R_MENTOR), "Mentor Ticket List", "Opens the list of mentor tickets", ADMIN_CATEGORY_MISC)
	if(!user.mob || QDELETED(user.mob))
		return
	open_request(src, /datum/prompt/choice/mentor_ticket_panel_list, PROC_REF(mentor_ticket_panel_answered), answerer = user.mob)

/datum/prompt/choice/mentor_ticket_panel_list
	title = "List Choice"
	question = "Display which ticket list?"
	choices = list("Active Tickets", "Resolved Tickets")
	timeout = 0
	rights = R_ADMIN|R_SERVER|R_MOD|R_MENTOR
	recheck_on_open = TRUE

/datum/prompt/choice/mentor_ticket_panel_list/recheck_extra()
	if(QDELETED(answerer))
		return "gone"
	return admin_can(answerer?.client, 0) ? null : "no admin rights"

/proc/mentor_ticket_panel_advanced_call(mob/actor) as num
#ifdef TESTING
	return FALSE
#else
	return (GLOB.AdminProcCaller && GLOB.AdminProcCaller == actor?.client?.ckey) || (GLOB.AdminProcCallHandler && actor == GLOB.AdminProcCallHandler)
#endif

/datum/admin_verb/cmd_mentor_ticket_panel/proc/mentor_ticket_panel_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/client/user = context.request.answerer?.client
	if(!user)
		return
	if(mentor_ticket_panel_advanced_call(context.request.answerer))
		message_admins("PERMISSION ELEVATION: [key_name_admin(user)] attempted to dynamically invoke admin verb '[src.type]'.")
		return
	if(!admin_can(user, permissions))
		admin_log_denial(user, "verb:[src.type]", permissions)
		to_chat(user, span_adminnotice("You lack the permissions to do this."))
		return
	if(debug_only)
		log_admin("DEBUG VERB: [key_name(user)] invoked '[name]' ([src.type])")
	METRICS_EVENT(METRICS_EVENT_ADMIN_VERB, category, "[src.type]", user.ckey, name, null)
	var/browse_to
	switch(context.request.value)
		if("Active Tickets")
			browse_to = AHELP_ACTIVE
		if("Resolved Tickets")
			browse_to = AHELP_RESOLVED
		else
			return
	GLOB.tickets.BrowseTickets(browse_to, user.mob)

/proc/message_mentors(msg as text) as null
	msg = span_mentor_channel(span_prefix("Mentor: ") + span_message("[msg]"))

	for(var/client/C in GLOB.admins)
		to_chat(C, msg)

//
// CLIENT PROCS
//

/client/verb/requesthelp() as null
	set name = "Request help"
	set hidden = 1

	var/mhelp = ticket_help_question(usr, "requesthelp", "k72", null, length(args) ? args[1] : null, "Select the help you need.", "Request for Help", list("Adminhelp", "Mentorhelp", "Request Spice"))
	if(isnull(mhelp))
		return
	if(!mhelp)
		return
	if(mhelp == "Request Spice")
		adminspice()
		return

	// encode = FALSE: mentorhelp()/adminhelp() sanitize their own argument, so encoding here would double-encode it.
	var/msg = ticket_help_question(usr, "requesthelp", "k76", null, length(args) ? args[1] : null, "Input your request for help.", "Request for Help ([mhelp])", is_text = TRUE)
	if(isnull(msg))
		return
	if(!msg)
		return

	if (mhelp == "Mentorhelp")
		mentorhelp(msg)
		return

	adminhelp(msg)

/client/verb/adminhelp(msg as text) as null
	set hidden = TRUE // Request help (F1, the Menu page) asks for it
	set name = "Adminhelp"

	//handle muting and automuting
	if(prefs.muted & MUTE_ADMINHELP)
		to_chat(src, span_danger("Error: Admin-PM: You cannot send adminhelps (Muted)."), type = MESSAGE_TYPE_WARNING)
		return
	if(handle_spam_prevention(MUTE_ADMINHELP))
		return

	// Same contract as mentorhelp: clean_msg is the staff-facing text, raw_msg goes to the ticket. Never reassign `msg` (see mentorhelp).
	var/raw_msg = copytext(msg, 1, MAX_MESSAGE_LEN)
	var/clean_msg = sanitize(raw_msg)
	if(!clean_msg)
		return

	//remove out adminhelp verb temporarily to prevent spamming of admins.
	grant(verb_grant_target(src), granted_verb(/client/verb/adminhelp, hidden = TRUE), verb_grant_target(src), lasts = 2 MINUTES) // adminhelp cooldown

	feedback_add_details("admin_verb","Adminhelp") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!
	if(current_ticket())
		var/input = ticket_help_question(usr, "adminhelp", "k107", msg, length(args) > 1 ? args[2] : null, "You already have a ticket open. Is this for the same issue?", "Duplicate?", list("Yes", "No"))
		if(isnull(input))
			return
		if(!input)
			return
		if(input == "Yes")
			if(current_ticket())
				current_ticket().MessageNoRecipient(clean_msg)
				to_chat(src, span_adminnotice("PM to-" + span_bold("Admins") + ": [clean_msg]"))
				return
			else
				to_chat(src, span_warning("Ticket not found, creating new one..."))
		else if(current_ticket())
			current_ticket().AddInteraction("[key_name_admin(usr)] opened a new ticket.")
			current_ticket().Close(usr)

	new /datum/ticket(raw_msg, src, FALSE, 1)

//admin proc
/datum/admin_ticket_panel_review
	var/tmp/mob/actor
	var/client_ckey //: text|null

CAPABILITIES(/datum/admin_ticket_panel_review)
	ref_one(nameof(actor), /mob)

/datum/admin_ticket_panel_review/proc/answered(datum/act/request/context) as null
	if(context.answer)
		apply_choice(context.request.value)
	retire()

/datum/admin_ticket_panel_review/proc/apply_choice(choice) as null
	var/client/requester = GLOB.directory[client_ckey]
	if(!requester || QDELETED(actor))
		return
	if(!admin_require(requester, R_ADMIN|R_MOD|R_DEBUG|R_EVENT, "ticket.panel"))
		return
	var/browse_to
	switch(choice)
		if("Active Tickets")
			browse_to = AHELP_ACTIVE
		if("Closed Tickets")
			browse_to = AHELP_CLOSED
		if("Resolved Tickets")
			browse_to = AHELP_RESOLVED
		else
			return

	GLOB.tickets.BrowseTickets(browse_to, requester.mob)


/datum/admin_ticket_panel_review/proc/retire() as null
	spent(src)

/datum/prompt/choice/admin_ticket_panel_list
	title = "List Choice"
	question = "Display which ticket list?"
	choices = list("Active Tickets", "Closed Tickets", "Resolved Tickets")
	timeout = 0

/datum/prompt/choice/admin_ticket_panel_list/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/admin_ticket_panel_review/review = owner
	if(QDELETED(review.actor) || !GLOB.directory[review.client_ckey])
		return "The original administrator is no longer available."

/datum/ticket/proc/send2adminchatwebhook() as null
	if(!CONFIG_GET(string/chat_webhook_url))
		return

	var/list/adm = get_admin_counts()
	var/list/afkmins = adm["afk"]
	var/list/allmins = adm["total"]

	var/query_string = "type=adminhelp"
	query_string += "&key=[url_encode(CONFIG_GET(string/chat_webhook_key))]"
	query_string += "&from=[url_encode(key_name(initiator()))]"
	query_string += "&msg=[url_encode(html_decode(name))]"
	query_string += "&admin_number=[allmins.len]"
	query_string += "&admin_number_afk=[afkmins.len]"
	http_get_async("[CONFIG_GET(string/chat_webhook_url)]?[query_string]")

/client/verb/adminspice() as null
	set hidden = TRUE // a choice of the Adminhelp window (F1)
	set name = "Request Spice"
	set desc = "Request admins to spice round up for you"

	//handle muting and automuting
	if(prefs.muted & MUTE_ADMINHELP)
		to_chat(src, span_danger("Error: You cannot request spice (muted from adminhelps)."), type = MESSAGE_TYPE_WARNING)
		return

	open_request(src, /datum/prompt/choice/adminspice, PROC_REF(adminspice_answered), answerer = mob)

/datum/prompt/choice/adminspice
	title = "Spicy!"
	question = "Are you sure you want to request the admins spice things up for you? You accept the consequences if you do."
	choices = list("Yes", "No")
	buttons = TRUE
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/choice/adminspice/recheck_extra()
	if(QDELETED(owner) || QDELETED(answerer))
		return "gone"
	var/client/user = owner
	if(user.prefs.muted & MUTE_ADMINHELP)
		return "muted"

/client/proc/adminspice_answered(datum/act/request/context) as null
	if(!context.answer)
		if(!isnull(context.request.value) && context.request.last_error == "muted")
			to_chat(src, span_danger("Error: You cannot request spice (muted from adminhelps)."), type = MESSAGE_TYPE_WARNING)
		return
	if(context.answer.value == "Yes")
		message_admins("[ADMIN_FULLMONTY(src)] has requested the round be spiced up a little.")
		to_chat(src, span_notice("You have requested some more spice in your round."))
	else
		to_chat(src, span_notice("Spice request cancelled."))
		return

	//if they requested spice, then remove spice verb temporarily to prevent spamming
	grant(verb_grant_target(src), granted_verb(/client/verb/adminspice, hidden = TRUE), verb_grant_target(src), lasts = 10 MINUTES) // spice request cooldown

//
// MENTOR PROCS
//

/client/proc/cmd_mhelp_reply(whom /*: /client */) as null
	if(prefs.muted & MUTE_ADMINHELP)
		to_chat(src, span_admin_pm_warning("Error: Mentor-PM: You are unable to use admin PM-s (muted)."))
		return
	var/client/C
	if(istext(whom))
		C = GLOB.directory[whom]
	else if(isclient(whom))
		C = whom
	if(!C)
		if(admin_can(src, 0))
			to_chat(src, span_admin_pm_warning("Error: Mentor-PM: Client not found."))
		return

	var/datum/ticket/T = C.current_ticket()

	if(T)
		message_mentors(span_mentor_channel("[src] has started replying to [C]'s mentor help."))
	// encode = FALSE: cmd_mentor_pm() sanitizes the raw answer before it reaches any other client or the ticket log.
	var/question_title = "Private message to [C]"
	var/whom_is_client = isclient(whom)
	var/original_whom = whom_is_client ? C.ckey : whom
	var/datum/request/resumed = length(args) > 1 ? args[2] : null
	var/msg
	if(istype(resumed, /datum/prompt/text/mentor_reply) && resumed.owner == src && resumed.outcome == REQ_ANSWERED && !resumed.is_open() && !QDELETED(resumed) && resumed.handler == PROC_REF(mentor_reply_entered) && resumed.captured["whom_is_client"] == whom_is_client && resumed.captured["original_whom"] == original_whom)
		msg = resumed.value
	else
		open_request(src, /datum/prompt/text/mentor_reply, PROC_REF(mentor_reply_entered), answerer = mob, question = "Message:", title = question_title, captured = list("whom_is_client" = whom_is_client, "original_whom" = original_whom))
		return
	if(isnull(msg))
		return
	if (!msg)
		message_mentors(span_mentor_channel("[src] has cancelled their reply to [C]'s mentor help."))
		return
	cmd_mentor_pm(whom, msg, T)

/// The original client's public reply entry rereads the current recipient's ticket on every answer.
/client/proc/mentor_reply_entered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/whom = A.answer.captured["original_whom"]
	if(A.answer.captured["whom_is_client"])
		whom = GLOB.directory[whom]
		if(!whom)
			return
	world.push_usr(A.request.answerer, new /datum/callback(src, PROC_REF(cmd_mhelp_reply)), whom, A.answer)

/// The message of a Mentor-PM typed after the verb was used without one. The recipient and the ticket ride along weakly.
/datum/prompt/text/mentor_pm_message
	timeout = 0
	multiline = TRUE
	encode = FALSE
	max_len = MAX_TGUI_INPUT
	recheck_on_open = TRUE

/datum/prompt/text/mentor_pm_message/normalize(given as text)
	return given

/datum/prompt/text/mentor_pm_message/refusal(given as text)
	return null

/datum/prompt/text/mentor_pm_message/recheck_extra()
	if(!owner || QDELETED(owner) || !answerer || QDELETED(answerer))
		return "gone"
	if(captured["whom_is_client"] && !GLOB.directory[captured["original_whom"]])
		return "gone"
	return null

/// The Mentor-PM message was typed: send it as the verb would have with the message given.
/client/proc/mentor_pm_entered(datum/act/request/A) as null
	if(!A.answer || !A.answer.value)
		return
	var/whom = A.answer.captured["original_whom"]
	if(A.answer.captured["whom_is_client"])
		whom = GLOB.directory[whom]
		if(!whom)
			return
	var/datum/ticket/T = A.answer.captured["ticket"] ? handle_get(A.answer.captured["ticket"]) : null
	world.push_usr(A.request.answerer, new /datum/callback(src, PROC_REF(cmd_mentor_pm)), whom, A.answer.value, T)

/datum/prompt/text/mentor_reply
	timeout = 0
	multiline = TRUE
	encode = FALSE
	max_len = MAX_TGUI_INPUT
	recheck_on_open = TRUE

/datum/prompt/text/mentor_reply/normalize(given as text)
	return given

/datum/prompt/text/mentor_reply/refusal(given as text)
	return null

/datum/prompt/text/mentor_reply/recheck_extra()
	if(!owner || QDELETED(owner) || !answerer || QDELETED(answerer))
		return "gone"
	if(captured["whom_is_client"] && !GLOB.directory[captured["original_whom"]])
		return "gone"
	return null

/client/proc/cmd_mentor_pm(whom /*: /client */, msg as text, datum/ticket/T) as null
	set name = "Mentor-PM"
	set hidden = 1

	if(prefs.muted & MUTE_ADMINHELP)
		to_chat(src, span_mentor_warning("Error: Mentor-PM: You are unable to use mentor PM-s (muted)."))
		return

	//Not a mentor and no open ticket
	if(!holder && !current_ticket())
		to_chat(src, span_mentor_warning("You can no longer reply to this ticket, please open another one by using the Mentorhelp verb if need be."))
		if(!holder)
			msg = trim(sanitize(copytext(msg,1,MAX_MESSAGE_LEN)))
		to_chat(src, span_mentor_notice("Message: [msg]"))
		return

	var/client/recipient

	if(istext(whom))
		recipient = GLOB.directory[whom]

	else if(istype(whom,/client))
		recipient = whom

	//get message text, limit it's length.and clean/escape html
	if(!msg)
		// encode = FALSE: the raw answer is sanitized below, before any branch shows it to another client.
		var/whom_is_client = isclient(whom)
		var/original_whom = whom
		if(whom_is_client)
			var/client/whom_client = whom
			original_whom = whom_client.ckey
		open_request(src, /datum/prompt/text/mentor_pm_message, PROC_REF(mentor_pm_entered), answerer = mob, question = "Message:", title = "Mentor-PM to [whom]", multiline = TRUE, encode = FALSE, max_len = MAX_TGUI_INPUT, name_text = ((MAX_TGUI_INPUT) <= MAX_NAME_LEN), captured = list("whom_is_client" = whom_is_client, "original_whom" = original_whom, "ticket" = T ? handle_of(T) : null))
		return

	// Sanitize before any branch below shows the text to a staff client or writes it to a ticket log
	// (MessageNoRecipient, AddInteraction). The prompts above are encode = FALSE and several callers pass raw text.
	msg = trim(sanitize(copytext(msg,1,MAX_MESSAGE_LEN)))
	if(!msg)
		return

	if(!recipient)
		if(!current_ticket())
			to_chat(src, span_mentor_warning("Error: Mentor-PM: Client not found."))
			to_chat(src, msg)
			return
		log_admin("Mentorhelp: [key_name(src)]: [msg]")
		current_ticket().MessageNoRecipient(msg)
		return

	//Has mentor powers but the recipient no longer has an open ticket
	if(admin_can(src, 0) && !recipient.current_ticket())
		to_chat(src, span_mentor_warning("You can no longer reply to this ticket."))
		to_chat(src, span_mentor_notice("Message: [msg]"))
		return

	if (src.handle_spam_prevention(MUTE_ADMINHELP))
		return

	var/interaction_message = span_mentor_notice("Mentor-PM from-" + span_bold("[src]") + " to-" + span_bold("[recipient]") + ": [msg]")

	if (recipient.current_ticket() && !admin_can(recipient, 0) && recipient.current_ticket().level == 0)
		recipient.current_ticket().AddInteraction(interaction_message)
	if (src.current_ticket() && !admin_can(src, 0) && src.current_ticket().level == 0)
		src.current_ticket().AddInteraction(interaction_message)

	// It's a little fucky if they're both mentors, but while admins may need to adminhelp I don't really see any reason a mentor would have to mentorhelp since you can literally just ask any other mentors online
	if (admin_can(recipient, 0) && admin_can(src, 0))
		if (recipient.current_ticket() && recipient != src && recipient.current_ticket().level == 0)
			recipient.current_ticket().AddInteraction(interaction_message)
		if (src.current_ticket() && src.current_ticket().level == 0)
			src.current_ticket().AddInteraction(interaction_message)

	to_chat(recipient, span_mentor(span_italics("Mentor-PM from-" + span_bold("<a href='byond://?mentorhelp_msg=[url_encode(handle_text(handle_of(src)))]'>[src]</a>") + ": [msg]")))
	to_chat(src, span_mentor(span_italics("Mentor-PM to-" + span_bold("[recipient]") + ": [msg]")))

	log_admin("[key_name(src)]->[key_name(recipient)]: [msg]")

	if(recipient.prefs?.read_preference(/datum/preference/toggle/play_mentorhelp_ping))
		recipient << 'sound/effects/mentorhelp.mp3'

	for(var/client/C in GLOB.admins)
		if (C != recipient && C != src)
			to_chat(C, interaction_message)

/// Public help verbs replay their current prefix with only their original scalar argument and answers.
/client/proc/ticket_help_question(mob/actor, entry as text, step as text, original_msg as text, datum/request/resumed, question as text, title as text, list/choices /*: list(text) */, is_text = FALSE as num) as text
	var/list/answers = list()
	if((istype(resumed, /datum/prompt/choice/ticket_help_verb) || istype(resumed, /datum/prompt/text/ticket_help_verb)) && resumed.owner == src && resumed.answerer == actor && resumed.outcome == REQ_ANSWERED && !resumed.is_open() && !QDELETED(resumed) && resumed.handler == PROC_REF(ticket_help_answered) && resumed.captured["entry"] == entry && resumed.captured["original_msg"] == original_msg)
		var/list/previous = resumed.captured["answers"]
		answers = previous.Copy()
		answers[resumed.captured["step"]] = resumed.value
	if(!isnull(answers[step]))
		return answers[step]
	var/list/captured = list("entry" = entry, "step" = step, "original_msg" = original_msg, "answers" = answers)
	if(is_text)
		open_request(src, /datum/prompt/text/ticket_help_verb, PROC_REF(ticket_help_answered), answerer = mob, question = question, title = title, captured = captured)
	else
		open_request(src, /datum/prompt/choice/ticket_help_verb, PROC_REF(ticket_help_answered), answerer = mob, question = question, title = title, choices = choices, captured = captured)
	return null

/client/proc/ticket_help_answered(datum/act/request/A) as num
	if(!A.answer)
		return
	SStgui.update_uis(src)
	switch(A.answer.captured["entry"])
		if("mentorhelp")
			return world.push_usr(A.request.answerer, new /datum/callback(src, VERB_REF(mentorhelp)), A.answer.captured["original_msg"], A.answer)
		if("adminhelp")
			return world.push_usr(A.request.answerer, new /datum/callback(src, VERB_REF(adminhelp)), A.answer.captured["original_msg"], A.answer)
		if("requesthelp")
			return world.push_usr(A.request.answerer, new /datum/callback(src, VERB_REF(requesthelp)), A.answer)

/datum/prompt/choice/ticket_help_verb
	timeout = 0
	buttons = TRUE
	recheck_on_open = TRUE

/datum/prompt/choice/ticket_help_verb/normalize(given as text)
	return given

/datum/prompt/choice/ticket_help_verb/refusal(given as text)
	return null

/datum/prompt/choice/ticket_help_verb/recheck_extra()
	return !owner || QDELETED(owner) || !answerer || QDELETED(answerer) ? "gone" : null

/datum/prompt/text/ticket_help_verb
	timeout = 0
	multiline = TRUE
	encode = FALSE
	max_len = MAX_TGUI_INPUT
	recheck_on_open = TRUE

/datum/prompt/text/ticket_help_verb/normalize(given as text)
	return given

/datum/prompt/text/ticket_help_verb/refusal(given as text)
	return null

/datum/prompt/text/ticket_help_verb/recheck_extra()
	return !owner || QDELETED(owner) || !answerer || QDELETED(answerer) ? "gone" : null
