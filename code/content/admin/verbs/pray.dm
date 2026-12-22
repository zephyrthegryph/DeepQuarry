/// Praying is an ability of every mob (the General section of the Abilities tab): it asks for the prayer, sends it to the staff who handle
/// prayers and tells the player it was received. It opts in to no hotkey.
CAPABILITIES_PART(/mob, pray)
	op("pray", menu(button = "Pray", desc = "Send a prayer to the staff.", category = ABILITY_CATEGORY_GENERAL), label("Pray"), needs(req_self()), asks(/datum/prompt/text, fields = list("question" = "Prayers are sent to staff but do not open tickets or go to Discord. If you have a technical difficulty or an event/spice idea/hook - please ahelp instead. Thank you!", "title" = "Pray", "max_len" = MAX_MESSAGE_LEN, "name_text" = FALSE, "timeout" = 0), step = "prayer"), then(PROC_REF(pray_op)))

/mob/proc/pray_op(datum/act/op/A) as num
	var/raw_msg = A.step_value("prayer")
	if(!raw_msg)
		log_input("Pray: [key_name(src)] closed the prayer prompt without a prayer.")
		return OP_FAILED
	return send_prayer(raw_msg)

/// Sends `raw_msg` to the admins who handle prayers (unless the player is muted from praying) and logs it. Returns OP_OK or OP_REFUSED.
/mob/proc/send_prayer(raw_msg as text) as num
	if(client)
		client.handle_spam_prevention(MUTE_PRAY)
		if(client.prefs.muted & MUTE_PRAY)
			to_chat(src, span_red("You cannot pray (muted)."))
			log_input("Pray: [key_name(src)] tried to pray while muted.")
			return OP_REFUSED

	var/icon/cross = icon('icons/obj/storage.dmi',"bible")
	var/msg = span_filter_pray(span_blue("[icon2html(cross, GLOB.admins)] <b>" + span_purple("PRAY: ") + "[key_name(src, 1)] [ADMIN_QUE(src)] [ADMIN_PP(src)] [ADMIN_VV(src)] [ADMIN_SM(src)] ([admin_jump_link(src, src)]) [ADMIN_CA(src)] [ADMIN_SC(src)] [ADMIN_SMITE(src)]:</b> [raw_msg]"))

	for(var/client/C in GLOB.admins)
		if(!check_rights_for(C, R_ADMIN|R_EVENT))
			continue
		to_chat(C, msg, type = MESSAGE_TYPE_PRAYER, confidential = TRUE)
		C << 'sound/effects/ding.ogg'
	to_chat(src, "Your prayers have been received by the gods.", type = MESSAGE_TYPE_INFO, confidential = TRUE)

	feedback_add_details("admin_verb","PR") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!
	log_prayer("[src.key]/([src.name]): [raw_msg]")
	return OP_OK

/proc/CentCom_announce(msg, mob/Sender, iamessage) as null
	msg = span_blue(span_bold(span_orange("[uppertext(using_map.boss_short)]M[iamessage ? " IA" : ""]:") + "[key_name(Sender, 1)] [ADMIN_PP(Sender)] [ADMIN_VV(Sender)] [ADMIN_SM(Sender)] ([admin_jump_link(Sender)]) [ADMIN_CA(Sender)] [ADMIN_BSA(Sender)] [ADMIN_CENTCOM_REPLY(Sender)]:") + " [msg]")
	for(var/client/C in GLOB.admins) // GLOB admins
		if(!check_rights_for(C, R_ADMIN|R_EVENT))
			continue
		to_chat(C, msg, type = MESSAGE_TYPE_ADMINPM, confidential = TRUE)
		C << 'sound/machines/signal.ogg'

/proc/Syndicate_announce(msg, mob/Sender) as null
	msg = span_blue(span_bold(span_crimson("ILLEGAL:") + "[key_name(Sender, 1)] [ADMIN_PP(Sender)] [ADMIN_VV(Sender)] [ADMIN_SM(Sender)] ([admin_jump_link(Sender)]) [ADMIN_CA(Sender)] [ADMIN_BSA(Sender)] [ADMIN_SYNDICATE_REPLY(Sender)]:") + " [msg]")
	for(var/client/C in GLOB.admins) // GLOB admins
		if(!check_rights_for(C, R_ADMIN|R_EVENT))
			continue
		to_chat(C, msg, type = MESSAGE_TYPE_ADMINPM, confidential = TRUE)
		C << 'sound/machines/signal.ogg'
