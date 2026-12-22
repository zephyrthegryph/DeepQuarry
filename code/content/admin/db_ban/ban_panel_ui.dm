/datum/tgui_ban_panel
	var/tmp/client/holder	//client of whoever is using this datum
	var/tmp/datum/admins/admin_datum
	var/playerckey //: text|null
	var/adminckey as text|null
	var/playerip //: text|null
	var/playercid //: text|null
	var/dbbantype //: num|null
	var/min_search = FALSE as num
	/// The last search's rows (an sql_ask() answer).
	var/list/db_records //: list(record(auto = num, data_list = list(json)))

/datum/tgui_ban_panel/New(user /*: /client|/mob */, pckey as text, datum/admins/admind)//user can either be a client or a mob due to byondcode(tm)
	if (istype(user, /client))
		var/client/user_client = user
		rel_set(src, nameof(holder), user_client) //if its a client, assign it to holder
	else
		var/mob/user_mob = user
		rel_set(src, nameof(holder), user_mob.client) //if its a mob, assign the mob's client to holder
	playerckey = pckey
	rel_set(src, nameof(admin_datum), admind)
	database_lookup()

/datum/tgui_ban_panel/tgui_close()
	rel_clear(src, nameof(holder))
	rel_clear(src, nameof(admin_datum))
	spent(src)

CAPABILITIES(/datum/tgui_ban_panel)
	ref_one(nameof(admin_datum))
	interface("BanPanel", title = "Ban Panel", rights = R_BAN)
	ui_shape(player_ckey = nullable(schema_text()), admin_ckey = nullable(schema_text()), player_ip = nullable(schema_text()), player_cid = nullable(schema_text()), bantype = nullable(int()), possible_jobs = list_of(schema_text()), database_records = nullable(list_of(row(data_list = list_of(schema_text()), auto = bool()))), min_search = bool())
	op("confirmBan", ui_act("confirmBan", arg("cid", schema_text(4096)), arg("ckey", schema_text(4096)), arg("duration", num()), arg("ip", schema_text(4096)), arg("job", schema_text(4096)), arg("reason", schema_text(4096)), arg("type", num())), needs(req(PROC_REF(req_ban_parameters))), then(PROC_REF(ui_act_confirmban)))
	op("searchBans", ui_act("searchBans", arg("aCkey", schema_text(4096)), arg("banType", num()), arg("cid", schema_text(4096)), arg("ckey", schema_text(4096)), arg("ip", schema_text(4096)), arg("minMatch", num())), then(PROC_REF(ui_act_searchbans)))
	op("banEdit", ui_act("banEdit", arg("action", schema_text(4096)), arg("banid", num())), then(PROC_REF(ui_act_banedit)))
	ref_one(nameof(holder))

/datum/tgui_ban_panel/ui_static_data(datum/act/eval/A)
	var/list/bantypes /*: list(text) */ = list("traitor","changeling","operative","revolutionary","cultist","wizard") //For legacy bans.
	for(var/antag_type in antag_all_antag_types()) // Grab other bans.
		var/datum/antagonist/antag = antag_all_antag_types()[antag_type]
		bantypes |= antag.bantype

	var/list/data = list(
						"player_ckey" = playerckey,
						"admin_ckey" = adminckey,
						"player_ip" = playerip,
						"player_cid" = playercid,
						"bantype" = dbbantype,
						"possible_jobs" = get_all_jobs() + SSjob.get_job_titles_in_department(DEPARTMENT_SYNTHETIC) + bantypes,
						"database_records" = db_records
					)
	return data


/// /datum/tgui_ban_panel's window data.
/datum/tgui_ban_panel/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = num) */ = list(
							"min_search" = min_search,
						)
	return data

/// A ban needs the fields its type requires. Null allows.
/datum/tgui_ban_panel/proc/req_ban_parameters(datum/act/op/A) as text
	var/banckey = ckey(A.args["ckey"])
	var/banreason = A.args["reason"]
	switch(A.args["type"])
		if(BANTYPE_PERMA)
			if(!banckey || !banreason)
				return "Not enough parameters (Requires ckey and reason)"
		if(BANTYPE_TEMP)
			if(!banckey || !banreason || !A.args["duration"])
				return "Not enough parameters (Requires ckey, reason and duration)"
		if(BANTYPE_JOB_PERMA)
			if(!banckey || !banreason || !A.args["job"])
				return "Not enough parameters (Requires ckey, reason and job)"
		if(BANTYPE_JOB_TEMP)
			if(!banckey || !banreason || !A.args["job"] || !A.args["duration"])
				return "Not enough parameters (Requires ckey, reason and job)"
	return null

/datum/tgui_ban_panel/proc/ui_act_confirmban(datum/act/op/A, cid as text, ckey_arg as text, duration as num, ip as text, job as text, reason as text, type as num) as num
	var/mob/user = A.actor

	var/bantype = type
	var/banip = ip
	var/banduration = duration
	var/banckey = ckey(ckey_arg)
	var/bancid = cid
	var/banjob = job
	var/banreason = reason

	switch(bantype)
		if(BANTYPE_PERMA)
			banduration = null
			banjob = null
		if(BANTYPE_TEMP)
			banjob = null
		if(BANTYPE_JOB_PERMA)
			banduration = null

	var/mob/playermob

	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(M.ckey == banckey)
			playermob = M
			break

	banreason = "(MANUAL BAN) " + banreason

	if(!playermob)
		if(banip)
			banreason = "[banreason] (CUSTOM IP)"
		if(bancid)
			banreason = "[banreason] (CUSTOM CID)"
	else
		message_admins("Ban process: A mob matching [playermob.ckey] was found at location [playermob.x], [playermob.y], [playermob.z]. Custom ip and computer id fields replaced with the ip and computer id from the located mob")
	notes_add(banckey, banreason, user)

	admin_datum().DB_ban_record(bantype, playermob, banduration, banreason, banjob, null, banckey, banip, bancid, FALSE, user)
	if((bantype == BANTYPE_PERMA || bantype == BANTYPE_TEMP) && playermob?.client)
		spent(playermob.client)

	return TRUE

/datum/tgui_ban_panel/proc/ui_act_searchbans(datum/act/op/A, aCkey as text, banType as num, cid as text, ckey_arg as text, ip as text, minMatch as num) as num
	set_playerckey(ckey(ckey_arg))
	set_adminckey(ckey(aCkey))
	set_playerip(ip)
	set_playercid(cid)
	set_dbbantype(banType)
	set_min_search(minMatch)
	database_lookup()
	return TRUE

/datum/tgui_ban_panel/proc/ui_act_banedit(datum/act/op/A, action_arg as text, banid_arg as num) as num
	var/mob/user = A.actor
	var/banedit = action_arg
	var/banid = banid_arg
	if(!banedit || !banid)
		return FALSE

	admin_datum().DB_ban_edit(user.client, banid, banedit)
	return TRUE

/// Starts the ban search for the current filters; the rows arrive in sql_rows_arrived().
/datum/tgui_ban_panel/proc/database_lookup() as null
	set_db_records(null)
	if(!adminckey && !playerckey && !playerip && !playercid && !dbbantype)
		return

	var/adminsearch
	var/playersearch
	var/ipsearch
	var/cidsearch
	var/list/search_params /*: list(text = text) */ = list()
	if(min_search)
		if(adminckey && length(adminckey) >= 3)
			adminsearch = "AND a_ckey LIKE :adminckey "
			search_params["adminckey"] = "[adminckey]%"
		if(playerckey && length(playerckey) >= 3)
			playersearch = "AND ckey LIKE :playerckey "
			search_params["playerckey"] = "[playerckey]%"
		if(playerip && length(playerip) >= 3)
			ipsearch  = "AND ip LIKE :playerip "
			search_params["playerip"] = "[playerip]%"
		if(playercid && length(playercid) >= 7)
			cidsearch  = "AND computerid LIKE :playercid "
			search_params["playercid"] = "[playercid]%"
	else
		if(adminckey)
			adminsearch = "AND a_ckey = :adminckey "
			search_params["adminckey"] = adminckey
		if(playerckey)
			playersearch = "AND ckey = :playerckey "
			search_params["playerckey"] = playerckey
		if(playerip)
			ipsearch  = "AND ip = :playerip "
			search_params["playerip"] = playerip
		if(playercid)
			cidsearch  = "AND computerid = :playercid "
			search_params["playercid"] = playercid

	var/bantypesearch
	if(dbbantype)
		bantypesearch = "AND bantype = "

		switch(dbbantype)
			if(BANTYPE_TEMP)
				bantypesearch += "'TEMPBAN' "
			if(BANTYPE_JOB_PERMA)
				bantypesearch += "'JOB_PERMABAN' "
			if(BANTYPE_JOB_TEMP)
				bantypesearch += "'JOB_TEMPBAN' "
			else
				bantypesearch += "'PERMABAN' "


	sql_view(src, "bans", "SELECT id, bantime, bantype, reason, job, duration, expiration_time, ckey, a_ckey, unbanned, unbanned_ckey, unbanned_datetime, edits, ip, computerid FROM erro_ban WHERE 1 [playersearch] [adminsearch] [ipsearch] [cidsearch] [bantypesearch] ORDER BY bantime DESC LIMIT 100", search_params, PROC_REF(sql_rows_arrived))

/datum/tgui_ban_panel/proc/sql_rows_arrived(list/result /*: record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null) */, error as text, key as text) as null
	var/list/rows /*: list(list(num|text|list(num)|null)) */ = sql_view_rows(result, error, key, src)
	if(!holder() || !check_rights_for(holder(), R_BAN))
		return
	var/list/all_bans = list()
	var/now = time2text(world.realtime, "YYYY-MM-DD hh:mm:ss") // MUST BE the same format as SQL gives us the dates in, and MUST be least to most specific (i.e. year, month, day not day, month, year)
	for(var/list/row as anything in rows)
		UNTYPED_LIST_ADD(all_bans, list("auto" = ((row[3] in list("TEMPBAN", "JOB_TEMPBAN")) && now > row[7]), "data_list" = row))
	set_db_records(all_bans)

/// The admin_datum this refers to (a relation view: null once that is deleted).
/datum/tgui_ban_panel/proc/admin_datum() as /datum/admins
	return admin_datum

/// Client of whoever is using this datum (a relation view: null once that is deleted).
/datum/tgui_ban_panel/proc/holder() as /client
	return holder
