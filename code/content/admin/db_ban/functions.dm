
//Either pass the mob you wish to ban in the 'banned_mob' attribute, or the banckey, banip and bancid variables. If both are passed, the mob takes priority! If a mob is not passed, banckey is the minimum that needs to be passed! banip and bancid are optional.
/// `unseen_ok`: the admin already confirmed banning a ckey the server hasn't seen.
/// The player lookup is a read on the I/O lane (sql_ask()); the ban is saved in its callback, which checks the rights again.
/datum/admins/proc/DB_ban_record(bantype as num, mob/banned_mob, duration = -1 as num, reason as text, job = "" as text, rounds = 0 as num, banckey = null as text, banip = null as text, bancid = null as text, unseen_ok = FALSE as num, mob/actor) as null
	// Take the target's identifiers now: the answer arrives later, after the caller may have
	// kicked them.
	if(ismob(banned_mob))
		banckey = banned_mob.ckey
		if(banned_mob.client)
			bancid = banned_mob.client.computer_id
			banip = banned_mob.client.address
		if(IsGuestKey(banned_mob.key))
			unseen_ok = TRUE
		banned_mob = null

	if(!admin_require(actor?.client, R_MOD, "check_rights in [callee?.proc]", FALSE) && !admin_require(actor?.client, R_BAN, "check_rights in [callee?.proc]"))	return

	if(!SSdbcore.IsConnected())
		return

	var/bantype_pass = 0
	switch(bantype)
		if(BANTYPE_PERMA)
			duration = -1
			bantype_pass = 1
		if(BANTYPE_TEMP)
			bantype_pass = 1
		if(BANTYPE_JOB_PERMA)
			duration = -1
			bantype_pass = 1
		if(BANTYPE_JOB_TEMP)
			bantype_pass = 1
	if( !bantype_pass ) return
	if( !istext(reason) ) return
	if( !isnum(duration) ) return

	var/ckey
	var/computerid
	var/ip

	if(banckey)
		ckey = ckey(banckey)
		computerid = bancid
		ip = banip

	sql_ask(src, "SELECT id FROM erro_player WHERE ckey = :ckey", list("ckey" = ckey), PROC_REF(ban_record_player_checked), bantype, duration, reason, job, rounds, ckey, ip, computerid, unseen_ok, actor?.ckey)

/// DB_ban_record()'s player lookup answered: a ckey the server has not seen is confirmed first, then the ban is written. The admin comes
/// as a ckey (a mob would be a weak argument, and a ban must not vanish because the admin's mob was deleted meanwhile): the client is found
/// again and its rights checked again; an admin who has gone still gets the ban written, attributed to the ckey, and it is logged.
/datum/admins/proc/ban_record_player_checked(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, bantype as num, duration as num, reason as text, job as text, rounds as num, ckey as text, ip as text, computerid as text, unseen_ok as num, actor_ckey as text) as null
	var/client/actor_client = GLOB.directory[actor_ckey]
	var/mob/actor = actor_client?.mob
	if(actor_client)
		if(!admin_require(actor_client, R_MOD, "check_rights in [callee?.proc]", FALSE) && !admin_require(actor_client, R_BAN, "check_rights in [callee?.proc]"))	return
	else
		log_admin("Ban of [ckey] by [actor_ckey]: the admin is no longer connected; the ban is written anyway, attributed to them.")
	var/actor_label = actor_client ? key_name_admin(actor_client) : "[actor_ckey] (disconnected)"

	if(!SSdbcore.IsConnected())
		return

	var/serverip = "[world.internet_address]:[world.port]"
	var/bantype_str
	switch(bantype)
		if(BANTYPE_PERMA)
			bantype_str = "PERMABAN"
		if(BANTYPE_TEMP)
			bantype_str = "TEMPBAN"
		if(BANTYPE_JOB_PERMA)
			bantype_str = "JOB_PERMABAN"
		if(BANTYPE_JOB_TEMP)
			bantype_str = "JOB_TEMPBAN"

	var/list/player_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "ban: player lookup for [ckey]")
	var/validckey = 0
	if(length(player_rows))
		validckey = 1
	if(!validckey && !unseen_ok)
		// The answer records the ban again from the start.
		if(!actor || QDELETED(actor))
			log_admin("Ban of [ckey] by [actor_ckey] was not recorded: the ckey is unseen and the admin is gone, so it can't be confirmed.")
			return
		open_request(src, /datum/prompt/choice/unseen_ban, PROC_REF(unseen_ban_confirmed), answerer = actor, ban_args = list(bantype, null, duration, reason, job, rounds, ckey, ip, computerid))
		return

	var/a_ckey
	var/a_computerid
	var/a_ip

	if(src.owner() && istype(src.owner(), /client))
		a_ckey = src.owner():ckey
		a_computerid = src.owner():computer_id
		a_ip = src.owner():address
	else
		a_ckey = actor_ckey

	var/who
	for(var/client/C in GLOB.clients)
		if(!who)
			who = "[C]"
		else
			who += ", [C]"

	var/adminwho
	for(var/client/C in GLOB.admins)
		if(!adminwho)
			adminwho = "[C]"
		else
			adminwho += ", [C]"

	reason = sql_sanitize_text(reason)

	var/ban_duration_val = (duration) ? duration : 0
	var/ban_rounds_val = (rounds) ? rounds : 0
	var/ban_interval = (duration > 0) ? duration : 0
	var/sql = "INSERT INTO erro_ban (`id`,`bantime`,`serverip`,`bantype`,`reason`,`job`,`duration`,`rounds`,`expiration_time`,`ckey`,`computerid`,`ip`,`a_ckey`,`a_computerid`,`a_ip`,`who`,`adminwho`,`edits`,`unbanned`,`unbanned_datetime`,`unbanned_ckey`,`unbanned_computerid`,`unbanned_ip`) VALUES (null, Now(), :serverip, :bantype_str, :reason, :job, :ban_duration_val, :ban_rounds_val, Now() + INTERVAL :ban_interval MINUTE, :ckey, :computerid, :ip, :a_ckey, :a_computerid, :a_ip, :who, :adminwho, '', null, null, null, null, null)"
	sql_write(sql, list("serverip" = serverip, "bantype_str" = bantype_str, "reason" = reason, "job" = job, "ban_duration_val" = ban_duration_val, "ban_rounds_val" = ban_rounds_val, "ban_interval" = ban_interval, "ckey" = ckey, "computerid" = computerid, "ip" = ip, "a_ckey" = a_ckey, "a_computerid" = a_computerid, "a_ip" = a_ip, "who" = who, "adminwho" = adminwho))
	to_chat(actor, span_filter_adminlog("[span_blue("Ban saved to database.")]"))
	message_admins("[actor_label] has added a [bantype_str] for [ckey] [(job)?"([job])":""] [(duration > 0)?"([duration] minutes)":""] with the reason: \"[reason]\" to the ban database.")


/datum/admins/proc/DB_ban_unban(ckey as text, bantype as num, job = "" as text, mob/actor) as null
	if(!admin_require(actor?.client, R_BAN, "check_rights in [callee?.proc]"))
		return

	var/bantype_str
	if(bantype)
		var/bantype_pass = 0
		switch(bantype)
			if(BANTYPE_PERMA)
				bantype_str = "PERMABAN"
				bantype_pass = 1
			if(BANTYPE_TEMP)
				bantype_str = "TEMPBAN"
				bantype_pass = 1
			if(BANTYPE_JOB_PERMA)
				bantype_str = "JOB_PERMABAN"
				bantype_pass = 1
			if(BANTYPE_JOB_TEMP)
				bantype_str = "JOB_TEMPBAN"
				bantype_pass = 1
			if(BANTYPE_ANY_FULLBAN)
				bantype_str = "ANY"
				bantype_pass = 1
		if(!bantype_pass)
			return

	var/bantype_sql
	if(bantype_str == "ANY")
		bantype_sql = "(bantype = 'PERMABAN' OR (bantype = 'TEMPBAN' AND expiration_time > Now() ) )"
	else
		bantype_sql = "bantype = :bantype_str"

	var/sql = "SELECT id FROM erro_ban WHERE ckey = :ckey AND [bantype_sql] AND (unbanned is null OR unbanned = false)"
	var/list/sql_params /*: list(text = text) */ = list("ckey" = ckey, "bantype_str" = bantype_str)
	if(job)
		sql += " AND job = :job"
		sql_params["job"] = job

	if(!SSdbcore.IsConnected())
		return

	sql_ask(src, sql, sql_params, PROC_REF(ban_unban_found), actor?.ckey)

/// DB_ban_unban()'s lookup answered: exactly one matching ban is lifted. The admin is a ckey like in ban_record_player_checked(): a gone
/// admin does not lose the unban, it is attributed to the ckey and logged.
/datum/admins/proc/ban_unban_found(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, actor_ckey as text) as null
	var/client/actor_client = GLOB.directory[actor_ckey]
	var/mob/actor = actor_client?.mob
	if(actor_client)
		if(!admin_require(actor_client, R_BAN, "check_rights in [callee?.proc]"))
			return
	else
		log_admin("Unban lookup by [actor_ckey]: the admin is no longer connected; the unban goes ahead, attributed to them.")

	var/ban_id
	var/ban_number = 0 //failsafe

	var/list/ban_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "ban: unban lookup")
	for(var/list/ban_row as anything in ban_rows)
		ban_id = ban_row[1]
		ban_number++;
	if(ban_number == 0)
		to_chat(actor, span_filter_adminlog("[span_red("Database update failed due to no bans fitting the search criteria. If this is not a legacy ban you should contact the database admin.")]"))
		return

	if(ban_number > 1)
		to_chat(actor, span_filter_adminlog("[span_red("Database update failed due to multiple bans fitting the search criteria. Note down the ckey, job and current time and contact the database admin.")]"))
		return

	if(istext(ban_id))
		ban_id = text2num(ban_id)
	if(!isnum(ban_id))
		to_chat(actor, span_filter_adminlog("[span_red("Database update failed due to a ban ID mismatch. Contact the database admin.")]"))
		return

	ban_unban_by_id_lookup(ban_id, actor_ckey)

/datum/prompt/choice/unseen_ban
	title = "Confirm Badmin"
	question = "This ckey hasn't been seen, are you sure?"
	choices = list("Yes", "No")
	buttons = TRUE
	timeout = 0
	recheck_on_open = TRUE
	rights = R_MOD|R_BAN
	var/list/ban_args //: list(text = json|path|/datum)

/datum/prompt/choice/unseen_ban/recheck_extra()
	return admin_can(answerer?.client, 0) ? null : "no admin rights"

/datum/admins/proc/unseen_ban_confirmed(datum/act/request/A) as null
	if(!A.answer || A.answer.value != "Yes")
		return
	var/mob/admin = A.request.answerer
	var/datum/prompt/choice/unseen_ban/ask = A.request
	var/list/ban_args = ask.ban_args
	var/mob/banned_mob = ask.subject
	if(banned_mob && !QDELETED(banned_mob))
		ban_args[2] = banned_mob
	call(src, PROC_REF(DB_ban_record))(arglist(ban_args + list(TRUE, admin)))

/datum/admins/proc/DB_ban_edit(client/user, banid = null as num, param = null as num|text, value = null as text) as null
	if(!user || owner() != user || user.holder != src || !admin_require(user, R_BAN, "ban.edit")) // ALLOW(check_grep): identity check that the caller holds this very admin datum
		return

	if(!isnum(banid) || !istext(param))
		to_chat(user, "Cancelled")
		return

	sql_ask(src, "SELECT ckey, duration, reason FROM erro_ban WHERE id = :banid", list("banid" = banid), PROC_REF(ban_edit_row_loaded), user.ckey, banid, param, value)

/// DB_ban_edit()'s ban lookup answered: the edit is applied, or the missing value is asked for.
/datum/admins/proc/ban_edit_row_loaded(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, user_ckey /*: text */, banid as num, param as num|text, value as text) as null
	var/client/user = GLOB.directory[user_ckey]
	if(!user || !admin_require(user, R_BAN, "ban.edit"))
		return

	var/list/edit_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "ban: edit lookup for ban [banid]")

	var/eckey = user.ckey	//Editing admin ckey
	var/pckey				//(banned) Player ckey
	var/duration			//Old duration
	var/reason				//Old reason

	if(length(edit_rows))
		var/list/edit_row /*: list(list(num)|null|num|text) */ = edit_rows[1]
		pckey = edit_row[1]
		duration = edit_row[2]
		reason = edit_row[3]
	else
		to_chat(user, span_filter_adminlog("Invalid ban id. Contact the database admin"))
		return

	reason = sql_sanitize_text(reason)
	switch(param)
		if("reason")
			if(!value)
				if(!user.mob || QDELETED(user.mob))
					return
				open_request(src, /datum/prompt/text/ban_edit_reason, PROC_REF(ban_edit_value_entered), answerer = user.mob, question = "Insert the new reason for [pckey]'s ban", default = "[reason]", banid = banid, param = param)
				return
			value = sql_sanitize_text(value)
			if(!value)
				to_chat(user, "Cancelled")
				return

			sql_write("UPDATE erro_ban SET reason = :value, edits = CONCAT(edits, CONCAT('- ', :eckey, ' changed ban reason from <cite><b>\"', :old_reason, '\"</b></cite> to <cite><b>\"', :value, '\"</b></cite><BR>')) WHERE id = :banid", list("value" = value, "eckey" = eckey, "old_reason" = reason, "banid" = banid))
			message_admins("[key_name_admin(user)] has edited a ban for [pckey]'s reason from [reason] to [value]")
			return
		if("duration")
			if(!value)
				if(!user.mob || QDELETED(user.mob))
					return
				open_request(src, /datum/prompt/number/ban_edit_duration, PROC_REF(ban_edit_value_entered), answerer = user.mob, question = "Insert the new duration (in minutes) for [pckey]'s ban", default = text2num(duration), banid = banid, param = param)
				return
			if(!isnum(value) || !value)
				to_chat(user, "Cancelled")
				return

			sql_write("UPDATE erro_ban SET duration = :value, edits = CONCAT(edits, CONCAT('- ', :eckey, ' changed ban duration from ', :old_duration, ' to ', :value, '<br>')), expiration_time = DATE_ADD(bantime, INTERVAL :value MINUTE) WHERE id = :banid", list("value" = value, "eckey" = eckey, "old_duration" = duration, "banid" = banid))
			message_admins("[key_name_admin(user)] has edited a ban for [pckey]'s duration from [duration] to [value]")
			return
		if("unban")
			if(value == "Yes")
				DB_ban_unban_by_id(banid, user.mob)
				return
			if(!value)
				if(!user.mob || QDELETED(user.mob))
					return
				open_request(src, /datum/prompt/choice/ban_edit_unban, PROC_REF(ban_edit_value_entered), answerer = user.mob, question = "Unban [pckey]?", banid = banid, param = param)
				return
	to_chat(user, span_filter_adminlog("Cancelled"))
	return

/// The value asked for re-enters DB_ban_edit(), which re-reads the ban.
/datum/prompt/text/ban_edit_reason
	title = "New Reason"
	max_len = MAX_MESSAGE_LEN
	timeout = 0
	recheck_on_open = TRUE
	rights = R_BAN
	var/banid //: num|null
	var/param //: num|text|null

/datum/prompt/number/ban_edit_duration
	title = "New Duration"
	timeout = 0
	recheck_on_open = TRUE
	rights = R_BAN
	var/banid //: num|null
	var/param //: num|text|null

/datum/prompt/choice/ban_edit_unban
	title = "Unban?"
	choices = list("Yes", "No")
	buttons = TRUE
	timeout = 0
	recheck_on_open = TRUE
	rights = R_BAN
	var/banid //: num|null
	var/param //: num|text|null

/datum/admins/proc/ban_edit_value_entered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/datum/request/ask = context.request
	var/mob/admin = ask.answerer
	if(!admin.client)
		return
	var/value
	var/banid
	var/param
	if(istype(ask, /datum/prompt/text/ban_edit_reason))
		var/datum/prompt/text/ban_edit_reason/reason_ask = ask
		value = reason_ask.value
		banid = reason_ask.banid
		param = reason_ask.param
	else if(istype(ask, /datum/prompt/number/ban_edit_duration))
		var/datum/prompt/number/ban_edit_duration/duration_ask = ask
		value = duration_ask.value
		banid = duration_ask.banid
		param = duration_ask.param
	else
		var/datum/prompt/choice/ban_edit_unban/unban_ask = ask
		value = unban_ask.value
		banid = unban_ask.banid
		param = unban_ask.param
	DB_ban_edit(admin.client, banid, param, value)

/datum/admins/proc/DB_ban_unban_by_id(id as num, mob/actor) as null
	if(!admin_require(actor?.client, R_BAN, "check_rights in [callee?.proc]"))	return

	ban_unban_by_id_lookup(id, actor.ckey)

/// Reads the ban `id` for the unban; the admin is carried as a ckey.
/datum/admins/proc/ban_unban_by_id_lookup(id as num, actor_ckey as text) as null
	if(!SSdbcore.IsConnected())
		return

	sql_ask(src, "SELECT ckey FROM erro_ban WHERE id = :id", list("id" = id), PROC_REF(ban_unban_id_found), id, actor_ckey)

/// DB_ban_unban_by_id()'s lookup answered: the one ban with that id is lifted.
/datum/admins/proc/ban_unban_id_found(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, id as num, actor_ckey as text) as null
	var/client/actor_client = GLOB.directory[actor_ckey]
	var/mob/actor = actor_client?.mob
	if(actor_client)
		if(!admin_require(actor_client, R_BAN, "check_rights in [callee?.proc]"))	return
	else
		log_admin("Unban of ban [id] by [actor_ckey]: the admin is no longer connected; the unban goes ahead, attributed to them.")

	var/ban_number = 0 //failsafe

	var/pckey
	var/list/unban_rows /*: list(list(num|text|list(num)|null)) */ = sql_answer_rows(result, error, "ban: unban lookup for ban [id]")
	for(var/list/unban_row as anything in unban_rows)
		pckey = unban_row[1]
		ban_number++;
	if(ban_number == 0)
		to_chat(actor, span_filter_adminlog("[span_red("Database update failed due to a ban id not being present in the database.")]"))
		return

	if(ban_number > 1)
		to_chat(actor, span_filter_adminlog("[span_red("Database update failed due to multiple bans having the same ID. Contact the database admin.")]"))
		return

	var/unban_ckey = actor_ckey
	var/unban_computerid
	var/unban_ip
	if(src.owner() && istype(src.owner(), /client))
		unban_ckey = src.owner():ckey
		unban_computerid = src.owner():computer_id
		unban_ip = src.owner():address
	message_admins("[actor_client ? key_name_admin(actor_client) : "[actor_ckey] (disconnected)"] has lifted [pckey]'s ban.")

	sql_write("UPDATE erro_ban SET unbanned = 1, unbanned_datetime = Now(), unbanned_ckey = :unban_ckey, unbanned_computerid = :unban_computerid, unbanned_ip = :unban_ip WHERE id = :id", list("unban_ckey" = unban_ckey, "unban_computerid" = unban_computerid, "unban_ip" = unban_ip, "id" = id))


/client/proc/DB_ban_panel() as null
	set category = VERB_CAT_ADMIN_MODERATION
	set name = "Banning Panel"
	set desc = "Edit admin permissions"

	if(!holder)
		return

	holder.DB_ban_panel(src)


/datum/admins/proc/DB_ban_panel(client/user, playerckey = null as text) as null
	if(!user)
		return

	if(owner() != user || user.holder != src || !admin_require(user, R_BAN, "ban.panel")) // ALLOW(check_grep): identity check that the caller holds this very admin datum
		return

	if(!SSdbcore.IsConnected())
		to_chat(user, span_filter_adminlog("[span_red("Failed to establish database connection")]"))
		return

	var/datum/tgui_ban_panel/tgui = new(user, playerckey, src)
	tgui.tgui_interact(user.mob)

/datum/prompt/text/ban_edit_reason/recheck_extra()
	return admin_can(answerer?.client, 0) ? null : "no admin rights"

/datum/prompt/number/ban_edit_duration/recheck_extra()
	return admin_can(answerer?.client, 0) ? null : "no admin rights"

/datum/prompt/choice/ban_edit_unban/recheck_extra()
	return admin_can(answerer?.client, 0) ? null : "no admin rights"

/datum/prompt/text/ban_edit_reason/normalize(given as text)
	return istext(given) ? given : null
