


// This is the NTNet datum. There can be only one NTNet datum in game at once. Modular computers read data from this.
// Built after the refresh queue (code/engine/change/refresh.dm): its constructor writes tracked vars, which queue a refresh.
GLOBAL_DATUM_INIT(ntnet_global, /datum/ntnet, new)

/datum/ntnet
	var/list/relays //: list(/obj/machinery/ntnet_relay)
	var/list/logs //: list(text)
	var/list/available_station_software //: list(/datum/computer_file/program)
	var/list/available_antag_software //: list(/datum/computer_file/program)
	var/list/available_news //: list(/datum/computer_file/data/news_article)
	var/list/chat_channels //: list(/datum/ntnet_conversation)
	var/list/fileservers //: list(/datum/computer_file/program/nttransfer)
	/// Holds all the email accounts that exists. Hopefully won't exceed 999
	var/list/email_accounts //: list(/datum/computer_file/data/email_account)
	var/list/banned_nids //: list(/client|/datum|/file|num|path|text)
	/// A list of nid - os datum pairs. An OS in this list is not necessarily connected to NTNet or visible on it.
	var/list/registered_nids //: list(text = /datum)
	/// Amount of log entries the system tries to keep in memory. Keep below 999 to prevent byond from acting weirdly. High values make displaying logs much laggier.
	var/setting_maxlogcount = 100 as num

	/// Programs requiring NTNET_SOFTWAREDOWNLOAD won't work if this is set to FALSE and public-facing device they are connecting with is wireless.
	var/setting_softwaredownload = TRUE as num
	/// Programs requiring NTNET_PEERTOPEER won't work if this is set to FALSE and public-facing device they are connecting with is wireless.
	var/setting_peertopeer = TRUE as num
	/// Programs requiring NTNET_COMMUNICATION won't work if this is set to FALSE and public-facing device they are connecting with is wireless.
	var/setting_communication = TRUE as num
	/// Programs requiring NTNET_SYSTEMCONTROL won't work if this is set to FALSE and public-facing device they are connecting with is wireless.
	var/setting_systemcontrol = TRUE as num

	/// Setting to TRUE will disable all wireless connections, independently off relays status.
	var/setting_disabled = FALSE as num

	/// Whether the IDS warning system is enabled
	var/intrusion_detection_enabled = TRUE as num
	/// Set when there is an IDS warning due to malicious (antag) software.
	var/intrusion_detection_alarm = FALSE as num

CAPABILITIES(/datum/ntnet)
	owns_many(nameof(available_antag_software))
	owns_many(nameof(available_news))
	owns_many(nameof(available_station_software))
	owns_many(nameof(email_accounts))
	ref_many(nameof(chat_channels), /datum/ntnet_conversation) // a channel deleted by its operator leaves the list
	ref_many(nameof(relays))
	ref_many(nameof(fileservers))


// If new NTNet datum is spawned, it replaces the old one.
/datum/ntnet/New()
	if(GLOB.ntnet_global && (GLOB.ntnet_global != src))
		GLOB.ntnet_global = src // There can be only one.
	if (SSatoms && SSatoms.is_initialized() > INITIALIZATION_INSSATOMS)
		for(var/obj/machinery/ntnet_relay/R in REGISTRY_MEMBERS(REGISTRY_MACHINES))
			rel_add(src, nameof(relays), R)
			R.NTNet_static = src // a registered singleton: shared
	build_software_lists()
	build_news_list()
	build_emails_list()
	add_log("NTNet logging system activated.")

/datum/ntnet/proc/add_log_with_ids_check(log_string as text, obj/item/computer_hardware/network_card/source = null) as null
	if(intrusion_detection_enabled)
		add_log(log_string, source)

// Simplified logging: Adds a log. log_string is mandatory parameter, source is optional.
/datum/ntnet/proc/add_log(log_string as text, obj/item/computer_hardware/network_card/source = null) as null
	var/log_text = "[stationtime2text()] - "
	if(source)
		log_text += "[source.get_network_tag()] - "
	else
		log_text += "*SYSTEM* - "
	log_text += log_string
	add_logs(log_text)

	if(length(logs) > setting_maxlogcount)
		// We have too many logs, remove the oldest entries until we get into the limit
		for(var/L in logs)
			if(length(logs) > setting_maxlogcount)
				remove_logs(L)
			else
				break

/datum/ntnet/proc/get_os_by_nid(NID) as /datum
	return LAZYACCESS(registered_nids, "[NID]")

/datum/ntnet/proc/unregister(NID) as null
	LAZYREMOVE(registered_nids, "[NID]")

/datum/ntnet/proc/check_banned(NID as num) as num
	if(!relays || !length(relays))
		return FALSE

	for(var/obj/machinery/ntnet_relay/R in relays)
		if(R.operable())
			return (NID in banned_nids)

	return FALSE

// Checks whether NTNet operates. If parameter is passed checks whether specific function is enabled.
/datum/ntnet/proc/check_function(specific_action = 0 as num) as num
	if(!relays || !length(relays)) // No relays found. NTNet is down
		return 0

	var/operating = 0

	// Check all relays. If we have at least one working relay, network is up.
	for(var/obj/machinery/ntnet_relay/R in relays)
		if(R.operable())
			operating = 1
			break

	if(setting_disabled)
		return 0

	if(specific_action == NTNET_SOFTWAREDOWNLOAD)
		return (operating && setting_softwaredownload)
	if(specific_action == NTNET_PEERTOPEER)
		return (operating && setting_peertopeer)
	if(specific_action == NTNET_COMMUNICATION)
		return (operating && setting_communication)
	if(specific_action == NTNET_SYSTEMCONTROL)
		return (operating && setting_systemcontrol)
	return operating

// Builds lists that contain downloadable software.
/datum/ntnet/proc/build_software_lists() as null
	rel_take_all(src, nameof(available_station_software))
	rel_take_all(src, nameof(available_antag_software))
	for(var/F /*: path /datum/computer_file/program */ in typesof(/datum/computer_file/program))
		var/datum/computer_file/program/proto /*: path /datum/computer_file/program */ = F
		// An unset program (no filename), a non-executable filetype, or one listed nowhere is never made: nothing would own it.
		if(initial(proto.filename) == "UnknownProgram" || initial(proto.filetype) != "PRG")
			continue
		if(!initial(proto.available_on_ntnet) && !initial(proto.available_on_syndinet))
			continue
		var/datum/computer_file/program/prog = new F
		// Check whether the program should be available for station/antag download, if yes, add it to lists.
		if(prog.available_on_ntnet)
			rel_add(src, nameof(available_station_software), prog)
		if(prog.available_on_syndinet)
			rel_add(src, nameof(available_antag_software), prog)

// Builds lists that contain downloadable software.
/datum/ntnet/proc/build_news_list() as null
	rel_take_all(src, nameof(available_news))
	for(var/F /*: path /datum/computer_file/data/news_article/ */ in typesof(/datum/computer_file/data/news_article/))
		var/datum/computer_file/data/news_article/proto /*: path /datum/computer_file/data/news_article */ = F
		// An article with no file to load (the base type, a grouping type) has no data: it is never made, nothing would own it.
		if(!initial(proto.server_file_path))
			continue
		var/datum/computer_file/data/news_article/news = new F(1)
		if(news.stored_data)
			rel_add(src, nameof(available_news), news)

// Generates service email list. Currently only used by broadcaster service
/datum/ntnet/proc/build_emails_list() as null
	for(var/F /*: path /datum/computer_file/data/email_account/service */ in subtypesof(/datum/computer_file/data/email_account/service))
		rel_add(src, nameof(email_accounts), new F(TRUE))

// Attempts to find a downloadable file according to filename var
/datum/ntnet/proc/find_ntnet_file_by_name(filename as text) as /datum/computer_file/program
	for(var/datum/computer_file/program/P in available_station_software)
		if(filename == P.filename)
			return P
	for(var/datum/computer_file/program/P in available_antag_software)
		if(filename == P.filename)
			return P

// Resets the IDS alarm
/datum/ntnet/proc/resetIDS() as null
	set_intrusion_detection_alarm(0)
	add_log("-!- INTRUSION DETECTION ALARM RESET BY SYSTEM OPERATOR -!-")

/datum/ntnet/proc/toggleIDS() as null
	resetIDS()
	set_intrusion_detection_enabled(!intrusion_detection_enabled)
	add_log("Configuration Updated. Intrusion Detection [intrusion_detection_enabled ? "enabled" : "disabled"].")

// Removes all logs
/datum/ntnet/proc/purge_logs() as null
	set_logs(list())
	add_log("-!- LOGS DELETED BY SYSTEM OPERATOR -!-")

// Updates maximal amount of stored logs. Use this instead of setting the number, it performs required checks.
/datum/ntnet/proc/update_max_log_count(lognumber as num) as num
	if(!lognumber)
		return 0
	// Trim the value if necessary
	lognumber = between(MIN_NTNET_LOGS, lognumber, MAX_NTNET_LOGS)
	set_setting_maxlogcount(lognumber)
	add_log("Configuration Updated. Now keeping [setting_maxlogcount] logs in system memory.")

/datum/ntnet/proc/toggle_function(function as num) as null
	if(!function)
		return
	function = text2num(function)
	switch(function)
		if(NTNET_SOFTWAREDOWNLOAD)
			set_setting_softwaredownload(!setting_softwaredownload)
			add_log("Configuration Updated. Wireless network firewall now [setting_softwaredownload ? "allows" : "disallows"] connection to software repositories.")
		if(NTNET_PEERTOPEER)
			set_setting_peertopeer(!setting_peertopeer)
			add_log("Configuration Updated. Wireless network firewall now [setting_peertopeer ? "allows" : "disallows"] peer to peer network traffic.")
		if(NTNET_COMMUNICATION)
			set_setting_communication(!setting_communication)
			add_log("Configuration Updated. Wireless network firewall now [setting_communication ? "allows" : "disallows"] instant messaging and similar communication services.")
		if(NTNET_SYSTEMCONTROL)
			set_setting_systemcontrol(!setting_systemcontrol)
			add_log("Configuration Updated. Wireless network firewall now [setting_systemcontrol ? "allows" : "disallows"] remote control of station's systems.")

/datum/ntnet/proc/does_email_exist(login as text) as num
	for(var/datum/computer_file/data/email_account/A in GLOB.ntnet_global.email_accounts)
		if(A.login == login)
			return 1
	return 0

/datum/ntnet/proc/get_chat_channel_by_id(id as num|text) as /datum/ntnet_conversation
	for(var/datum/ntnet_conversation/chan in chat_channels)
		if(chan.id == id)
			return chan
