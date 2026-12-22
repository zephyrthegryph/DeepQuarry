// Allows you to monitor messages that passes the server.

/obj/machinery/computer/message_monitor
	name = "messaging monitor console"
	desc = "Used to access and maintain data on messaging servers. Allows you to view PDA and request console messages."
	icon_screen = "comm_logs"
	var/hack_icon = "error" as text
	//Server linked to.
	var/obj/machinery/message_server/linkedServer
	//Messages - Saves me time if I want to change something.
	var/static/list/noserver = list("text" = "ALERT: No server detected.", "style" = "danger") //: list(text = text)
	var/static/list/incorrectkey = list("text" = "ALERT: Incorrect decryption key!", "style" = "warning") //: list(text = text)
	var/defaultmsg = list("text" = "Welcome. Please select an option.", "style" = "info") //: list(text = text)
	var/static/list/rebootmsg = list("text" = "%$&(£: Critical %$$@ Error // !RestArting! <lOadiNg backUp iNput ouTput> - ?pLeaSe wAit!", "style" = "warning") //: list(text = text)
	//Computer properties
	var/hacking = 0 as num		// Is it being hacked into by the AI/Cyborg
	var/emag = 0 as num		// When it is emagged.
	var/auth = 0 as num // Are they authenticated?
	// Custom temp Properties
	var/customsender = "System Administrator" as text
	var/obj/item/pda/customrecepient
	var/customjob		= "Admin" as text
	var/custommessage 	= "This is a test, please ignore." as text
	var/list/temp = null //: list(text = text)

MSG_DEF_SELF(message_monitor/too_hot, "It is too hot to mess with!")

/// needs: an emagged monitor that still works is too hot to unscrew (so it cannot be reset by putting it back together).
/obj/machinery/computer/message_monitor/proc/cool_enough(datum/act/op/A) /*returns: path*/
	return (!emag || !operable()) ? null : MSG(message_monitor/too_hot)

/obj/machinery/computer/message_monitor/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	// Will create sparks and print out the console's password. You will then have to wait a while for the console to be back online.
	// It'll take more time if there's more characters in the password..
	if(!emag && operable())
		if(!isnull(linkedServer()))
			set_emag(TRUE)
			fx_sparks(src, 5, FALSE)
			var/obj/item/paper/monitorkey/MK = new/obj/item/paper/monitorkey
			MK.forceMove(loc)
			// Will help make emagging the console not so easy to get away with.
			MK.set_info(MK.info + ("<br><br>" + span_red("£%@%(*$%&(£&?*(%&£/{}")))
			after(src, 100*length(linkedServer().decryptkey), PROC_REF(UnmagConsole))
			set_temp(rebootmsg)
			return OP_OK
		else
			to_chat(user, span_notice("A no server error appears on the screen."))
	return OP_DECLINE

/// An emagged or hacked monitor shows the hack screen.
/obj/machinery/computer/message_monitor/screen_state()
	return (emag || hacking) ? hack_icon : icon_screen

/// Links the first message server when the map has one and none is set.
/obj/machinery/computer/message_monitor/proc/link_default_server(datum/act/timer/A) as null
	//Is the server isn't linked to a server, and there's a server available, default it to the first one in the list.
	if(!linkedServer())
		if(REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS) && REGISTRY_COUNT(REGISTRY_MESSAGE_SERVERS) > 0)
			rel_set(src, nameof(linkedServer), REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS)[1])


CAPABILITIES(/obj/machinery/computer/message_monitor)
	configure(light_glow(color = "#00b000"))
	ref_one(nameof(linkedServer), /obj/machinery/message_server)
	extend("disconnect", needs(req(PROC_REF(cool_enough))))
	after_init(0, then(PROC_REF(link_default_server)))
	interface("MessageMonitor")
	ui_shape(customsender = schema_text(), customjob = schema_text(), custommessage = schema_text(), temp = nullable(row(text = schema_text(), style = schema_text())), customrecepient = schema_text(), hacking = bool(), emag = bool(), auth = bool(), linkedServer = nullable(row(active = bool(), broke = bool(), pda_msgs = list_of(row(ref = int(), sender = schema_text(), recipient = schema_text(), message = schema_text())), rc_msgs = list_of(row(ref = int(), sender = schema_text(), recipient = schema_text(), message = schema_text(), stamp = schema_text(), id_auth = schema_text())), spamFilter = list_of(row(index = int(), token = schema_text())))), possibleRecipients = map_of(schema_text(), int()), isMalfAI = bool())
	op("cleartemp", ui_act("cleartemp"), then(PROC_REF(ui_act_cleartemp)))
	op("auth", ui_act("auth", arg("key", schema_text(4096))), then(PROC_REF(ui_act_auth)))
	op("deauth", ui_act("deauth"), then(PROC_REF(ui_act_deauth)))
	op("find", ui_act("find"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/choice, fields = list("title" = "Select a server.", "question" = "Please select a server.", "choices" = computed(PROC_REF(server_prompt_choices)), "timeout" = 0), when_proc = PROC_REF(multiple_servers)), then(PROC_REF(ui_act_find)))
	op("hack", ui_act("hack"), needs(req_actor_kind(list(/mob/living/silicon/ai, /mob/living/silicon/robot), because = /datum/msg/req_silent)), then(PROC_REF(ui_act_hack)))
	op("active", ui_act("active"), then(PROC_REF(ui_act_active)))
	op("del_pda", ui_act("del_pda"), then(PROC_REF(ui_act_del_pda)))
	op("del_rc", ui_act("del_rc"), then(PROC_REF(ui_act_del_rc)))
	op("pass", ui_act("pass"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/text, fields = list("question" = "Please enter the current decryption key.", "timeout" = 0), step = "current_key", when_proc = PROC_REF(key_action_ready)), asks(/datum/prompt/text, fields = list("question" = "Please enter the new key (3 - 16 characters max):", "max_len" = 16, "timeout" = 0), step = "new_key", when_proc = PROC_REF(current_key_matches)), then(PROC_REF(ui_act_pass)))
	op("delete", ui_act("delete", arg("id"), arg("type", schema_text(4096))), then(PROC_REF(ui_act_delete)))
	op("set_sender", ui_act("set_sender", arg("val", schema_text(4096))), then(PROC_REF(ui_act_set_sender)))
	op("set_sender_job", ui_act("set_sender_job", arg("val", schema_text(4096))), then(PROC_REF(ui_act_set_sender_job)))
	op("set_recipient", ui_act("set_recipient", arg("val")), then(PROC_REF(ui_act_set_recipient)))
	op("set_message", ui_act("set_message", arg("val", schema_text(4096))), then(PROC_REF(ui_act_set_message)))
	op("send_message", ui_act("send_message"), then(PROC_REF(ui_act_send_message)))
	op("addtoken", ui_act("addtoken"), needs(req_adjacent(), req_capable()), asks(/datum/prompt/text, fields = list("title" = "Token creation", "question" = "Enter text you want to be filtered out", "timeout" = 0), when_proc = PROC_REF(key_action_ready)), then(PROC_REF(ui_act_addtoken)))
	op("deltoken", ui_act("deltoken", arg("deltoken", num())), then(PROC_REF(ui_act_deltoken)))
	op("open_ui_impl", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Use"), then(PROC_REF(interaction_open_ui_impl)))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)
	ref_one(nameof(customrecepient), /obj/item/pda)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/message_monitor)))

/obj/machinery/computer/message_monitor/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	data["customsender"] = customsender
	data["customjob"] = customjob
	data["custommessage"] = custommessage
	data["temp"] = temp

	data["customrecepient"] = "[customrecepient()]"

	data["hacking"] = !!hacking
	data["emag"] = !!emag
	data["auth"] = !!auth
	data["linkedServer"] = null
	data["possibleRecipients"] = list()
	if(linkedServer() && auth)
		var/list/server_data /*: list(text = list(list(text = null|num|text))|list(list(text = num|text))|num) */ = list()
		server_data["active"] = !!linkedServer().active
		server_data["broke"] = !!(linkedServer().power_lost() || linkedServer().broken_now())

		var/list/pda_msgs /*: list(list(text = null|num|text)) */ = list()
		for(var/datum/data_pda_msg/pda in linkedServer().pda_msgs)
			pda_msgs.Add(list(list(
				"ref" = handle_of(pda),
				"sender" = pda.sender,
				"recipient" = pda.recipient,
				"message" = pda.message,
			)))
		server_data["pda_msgs"] = pda_msgs

		var/list/rc_msgs /*: list(list(text = null|num|text)) */ = list()
		for(var/datum/data_rc_msg/rc in linkedServer().rc_msgs)
			rc_msgs.Add(list(list(
				"ref" = handle_of(rc),
				"sender" = rc.send_dpt,
				"recipient" = rc.rec_dpt,
				"message" = rc.message,
				"stamp" = rc.stamp,
				"id_auth" = rc.id_auth,
			)))
		server_data["rc_msgs"] = rc_msgs

		var/spamIndex = 0
		var/list/spamfilter /*: list(list(text = num|text)) */ = list()
		for(var/token in linkedServer().spamfilter)
			spamIndex++
			spamfilter.Add(list(list(
				"index" = spamIndex,
				"token" = token,
			)))
		server_data["spamFilter"] = spamfilter
		data["linkedServer"] = server_data

		//Get out list of viable PDAs
		var/list/obj/item/pda/sendPDAs = list()
		for(var/obj/item/pda/P in REGISTRY_MEMBERS(REGISTRY_PDAS))
			if(!P.owner || P.hidden)
				continue
			var/datum/data/pda/app/messenger/M = P.find_program(/datum/data/pda/app/messenger)
			if(!M || M.toff)
				continue
			sendPDAs["[P.name]"] = handle_of(P)
		data["possibleRecipients"] = sendPDAs
	var/datum/mind/user_mind = user.mind
	var/mob/living/original = user_mind?.original_character
	data["isMalfAI"] = !!((A.authority & AUTH_REMOTE_ACCESS) && user_mind?.special_role && original && original == user)

	return data

/obj/machinery/computer/message_monitor/proc/interaction_open_ui_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!operable())
		return TRUE
	if(!istype(user))
		return TRUE
	tgui_interact(user)
	return TRUE

/obj/machinery/computer/message_monitor/proc/BruteForce(mob/user as mob) as null
	if(isnull(linkedServer()))
		to_chat(user, span_warning("Could not complete brute-force: Linked Server Disconnected!"))
	else
		var/currentKey = linkedServer().decryptkey
		to_chat(user, span_warning("Brute-force completed! The key is '[currentKey]'."))
	set_hacking(0)

/obj/machinery/computer/message_monitor/proc/UnmagConsole() as null
	set_emag(FALSE)

/obj/machinery/computer/message_monitor/proc/ResetMessage() as null
	set_customsender("System Administrator")
	rel_clear(src, nameof(customrecepient))
	set_custommessage("This is a test, please ignore.")
	set_customjob("Admin")

/obj/machinery/computer/message_monitor/proc/ui_act_cleartemp(datum/act/op/A) as num
	set_temp(null)
	. = TRUE
//Authenticate

/obj/machinery/computer/message_monitor/proc/ui_act_auth(datum/act/op/A, key as text) as num
	var/dkey = key
	if(dkey && dkey != "")
		if(linkedServer() && linkedServer().decryptkey == dkey)
			set_auth(TRUE)
		else
			set_temp(incorrectkey)
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_deauth(datum/act/op/A) as num
	set_auth(FALSE)
	. = TRUE
//Find a server

/obj/machinery/computer/message_monitor/proc/ui_act_find(datum/act/op/A) as num
	if(A.answer)
		server_selected(A)
		return OP_OK
	if(REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS) && REGISTRY_COUNT(REGISTRY_MESSAGE_SERVERS) > 1)
		server_selected(A)
	else if(REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS) && REGISTRY_COUNT(REGISTRY_MESSAGE_SERVERS) > 0)
		rel_set(src, nameof(/obj/machinery/computer/message_monitor::linkedServer), REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS)[1])
		show_temp("NOTICE: Only Single Server Detected - Server selected.", "average")
	else
		set_temp(noserver)
//Hack the Console to get the password

/obj/machinery/computer/message_monitor/proc/ui_act_hack(datum/act/op/A) as null
	var/mob/living/original = A.actor.mind.original_character
	if((A.actor.mind.special_role && (original && original == A.actor)))
		set_hacking(1)
		//Time it takes to bruteforce is dependant on the password length.
		after(src, 100*length(linkedServer().decryptkey), PROC_REF(brute_force_done), with = list(A.actor))

//Turn the server on/off.

/obj/machinery/computer/message_monitor/proc/ui_act_active(datum/act/op/A) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	linkedServer().set_active(!linkedServer().active)
	. = TRUE
//Clears the logs - KEY REQUIRED

/obj/machinery/computer/message_monitor/proc/ui_act_del_pda(datum/act/op/A) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	own_clear(linkedServer(), nameof(/obj/machinery/message_server::pda_msgs), OWN_DELETE)
	show_temp("NOTICE: Logs cleared.", "average")
	. = TRUE
//Clears the request console logs - KEY REQUIRED

/obj/machinery/computer/message_monitor/proc/ui_act_del_rc(datum/act/op/A) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	own_clear(linkedServer(), nameof(/obj/machinery/message_server::rc_msgs), OWN_DELETE)
	show_temp("NOTICE: Logs cleared.", "average")
	. = TRUE
//Change the password - KEY REQUIRED

/obj/machinery/computer/message_monitor/proc/ui_act_pass(datum/act/op/A) as num
	if(A.answer)
		current_key_entered(A)
		return OP_OK
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	current_key_entered(A)
	. = TRUE
//Delete the log.

/obj/machinery/computer/message_monitor/proc/ui_act_delete(datum/act/op/A, id as text, kind) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	if(kind == "pda")
		var/datum/log_entry = ui_member(id, linkedServer().pda_msgs, /datum/data_pda_msg)
		if(log_entry)
			own_remove(linkedServer(), nameof(/obj/machinery/message_server::pda_msgs), log_entry)
	else
		var/datum/log_entry = ui_member(id, linkedServer().rc_msgs, /datum/data_rc_msg)
		if(log_entry)
			own_remove(linkedServer(), nameof(/obj/machinery/message_server::rc_msgs), log_entry)
	show_temp("NOTICE: Log Deleted!", "average")
	. = TRUE
//Fake messaging selection - KEY REQUIRED

/obj/machinery/computer/message_monitor/proc/ui_act_set_sender(datum/act/op/A, val as text) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	set_customsender(sanitize(val))
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_set_sender_job(datum/act/op/A, val as text) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	set_customjob(sanitize(val))
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_set_recipient(datum/act/op/A, val as num|text) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	var/obj/item/pda/P = ui_member(val, REGISTRY_MEMBERS(REGISTRY_PDAS), /obj/item/pda)
	if(!istype(P) || !P.owner || P.hidden)
		return FALSE

	var/datum/data/pda/app/messenger/M = P.find_program(/datum/data/pda/app/messenger)
	if(!M || M.toff)
		return FALSE
	rel_set(src, nameof(/obj/machinery/computer/message_monitor::customrecepient), P)
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_set_message(datum/act/op/A, val as text) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	set_custommessage(sanitize(val))
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_send_message(datum/act/op/A) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	if(isnull(customsender) || customsender == "")
		set_customsender("UNKNOWN")

	if(isnull(customrecepient()))
		show_temp("NOTICE: No recepient selected!", "average")
		return TRUE

	if(isnull(custommessage) || custommessage == "")
		show_temp("NOTICE: No message entered!", "average")
		return TRUE

	var/obj/item/pda/PDARec = null
	for(var/obj/item/pda/P in REGISTRY_MEMBERS(REGISTRY_PDAS))
		if(!P.owner || P.hidden)
			continue
		var/datum/data/pda/app/messenger/M = P.find_program(/datum/data/pda/app/messenger)
		if(!M || M.toff)
			continue
		if(P.owner == customsender)
			PDARec = P
	//Sender isn't faking as someone who exists
	if(isnull(PDARec))
		linkedServer().send_pda_message("[customrecepient().owner]", "[customsender]","[custommessage]")
		var/datum/data/pda/app/messenger/M = customrecepient().find_program(/datum/data/pda/app/messenger)
		if(M)
			M.receive_message(list("sent" = 0, "owner" = customsender, "job" = customjob, "message" = custommessage), null)
	//Sender is faking as someone who exists
	else
		linkedServer().send_pda_message("[customrecepient().owner]", "[PDARec.owner]","[custommessage]")

		var/datum/data/pda/app/messenger/M = customrecepient().find_program(/datum/data/pda/app/messenger)
		if(M)
			M.receive_message(list("sent" = 0, "owner" = "[PDARec.owner]", "job" = "[customjob]", "message" = "[custommessage]", "target" = handle_of(PDARec)), handle_of(PDARec))
	//Finally..
	ResetMessage()
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_addtoken(datum/act/op/A) as num
	if(A.answer)
		token_entered(A)
		return OP_OK
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	token_entered(A)
	. = TRUE

/obj/machinery/computer/message_monitor/proc/ui_act_deltoken(datum/act/op/A, deltoken as num) as num
	if(!auth)
		return
	if(!linkedServer() || (linkedServer().power_lost() || linkedServer().broken_now()))
		set_temp(noserver)
		return TRUE
	var/tokennum = deltoken
	linkedServer().spamfilter.Cut(tokennum, tokennum + 1)
	. = TRUE

/// The message servers by the name the question lists them under (a repeated name gets its number).
/obj/machinery/computer/message_monitor/proc/server_choices() as /list /*returns: list(text = /obj/machinery/message_server)*/
	var/list/choices /*: list(text = /obj/machinery/message_server) */ = list()
	for(var/obj/machinery/message_server/server in REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS))
		var/label = "[server.name]"
		if(label in choices)
			label = "[label] #[length(choices) + 1]"
		choices[label] = server
	return choices

/obj/machinery/computer/message_monitor/proc/server_selected(datum/act/op/A) as null
	if(!A.answer)
		return
	var/obj/machinery/message_server/server = server_choices()[A.answer.value]
	if(!server)
		return
	rel_set(src, nameof(linkedServer), server)
	show_temp("NOTICE: Server selected.", "alert")

/obj/machinery/computer/message_monitor/proc/current_key_entered(datum/act/op/A) as null
	if(!A.answer)
		return
	var/dkey = trim(A.step_value("current_key"))
	if(!dkey || !linkedServer())
		return
	if(linkedServer().decryptkey != dkey)
		set_temp(incorrectkey)
		return
	if(!isnull(A.step_value("new_key")))
		new_key_entered(A)

/obj/machinery/computer/message_monitor/proc/new_key_entered(datum/act/op/A) as null
	if(!A.answer)
		return
	var/newkey = trim(A.step_value("new_key"))
	if(!linkedServer())
		return
	if(length(newkey) <= 3)
		show_temp("NOTICE: Decryption key too short!", "average")
	else if(length(newkey) > 16)
		show_temp("NOTICE: Decryption key too long!", "average")
	else if(newkey && newkey != "")
		linkedServer().set_decryptkey(newkey)
	show_temp("NOTICE: Decryption key set.", "average")

/obj/machinery/computer/message_monitor/proc/token_entered(datum/act/op/A) as null
	if(A.answer && linkedServer())
		linkedServer().add_spamfilter(A.answer.value)

/obj/machinery/computer/message_monitor/proc/show_temp(text = "" as text, style = "info" as text, update_now = FALSE as num) as null
	set_temp(list(text = text, style = style))
	if(update_now)
		SStgui.update_uis(src)

/obj/item/paper/monitorkey
	desc = "A note holding the key code for the station's message monitor."
	name = "Monitor Decryption Key"

CAPABILITIES(/obj/item/paper/monitorkey)
	after_init(0, then(PROC_REF(write_daily_key)))

/// Writes the message servers' key, once they all exist.
/obj/item/paper/monitorkey/proc/write_daily_key(datum/act/timer/A) as null
	for(var/obj/machinery/message_server/server in REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS))
		if(!isnull(server.decryptkey))
			set_info("<center><h2>Daily Key Reset</h2></center><br>The new message monitor key is '[server.decryptkey]'.<br>Please keep this a secret and away from the clown.<br>If necessary, change the password to a more secure one.")
			info_links = info
			set_icon_state("paper_words")
			break

/obj/machinery/computer/message_monitor/proc/brute_force_done(mob/user) as null
	if(linkedServer() && user)
		BruteForce(user)

/// linkedServer (a relation view: it reads null once the target is deleted).
/obj/machinery/computer/message_monitor/proc/linkedServer() as /obj/machinery/message_server
	return linkedServer

/// The custom recipient PDA (a relation view).
/obj/machinery/computer/message_monitor/proc/customrecepient() as /obj/item/pda
	return customrecepient

/obj/machinery/computer/message_monitor/proc/multiple_servers(datum/act/op/A) as num
	return read_once(REGISTRY_COUNT(REGISTRY_MESSAGE_SERVERS)) > 1

/obj/machinery/computer/message_monitor/proc/server_prompt_choices(datum/act/op/A) as /list /*returns: list(text = /obj/machinery/message_server)*/
	return read_once(server_choices())

/obj/machinery/computer/message_monitor/proc/key_action_ready(datum/act/op/A) as num
	var/obj/machinery/message_server/server = linkedServer()
	return read_once(auth) && server && !server.power_lost() && !server.broken_now()

/obj/machinery/computer/message_monitor/proc/current_key_matches(datum/act/op/A) as num|text
	var/key = trim(A.step_value("current_key"))
	var/obj/machinery/message_server/server = linkedServer()
	return key && server && read_once(server.decryptkey) == key
