/datum/computer_file/program/ntnetdownload
	filename = "ntndownloader"
	filedesc = "NTNet Software Download Tool"
	program_icon_state = "generic"
	program_key_state = "generic_key"
	program_menu_icon = "arrowthickstop-1-s"
	extended_desc = "This program allows downloads of software from official NT repositories"
	unsendable = TRUE
	undeletable = TRUE
	size = 4
	requires_ntnet = TRUE
	requires_ntnet_feature = NTNET_SOFTWAREDOWNLOAD
	available_on_ntnet = FALSE
	ui_header = "downloader_finished.gif"

	var/datum/computer_file/program/downloaded_file = null
	var/hacked_download = 0 as num
	///GQ of downloaded data.
	var/download_completion = 0 as num
	var/download_netspeed = 0 as num
	var/downloaderror = "" as text
	var/list/downloads_queue //: list(text)

	var/server //: /datum|null
	usage_flags = PROGRAM_ALL
	category = PROG_UTIL

CAPABILITIES(/datum/computer_file/program/ntnetdownload)
	op("PRG_reseterror", ui_act("PRG_reseterror"), then(PROC_REF(ui_act_prg_reseterror)))
	owns_one(nameof(downloaded_file), /datum/computer_file/program)
	interface("NtosNetDownloader")
	ui_shape(PC_device_theme = schema_text(), PC_batteryicon = schema_text(), PC_batterypercent = schema_text(), PC_showbatteryicon = bool(), PC_apclinkicon = nullable(schema_text()), PC_ntneticon = nullable(schema_text()), PC_programheaders = list_of(row(icon = schema_text())), PC_stationtime = schema_text(), PC_hasheader = bool(), PC_showexitprogram = bool(), downloading = bool(), error = nullable(schema_text()), downloadname = nullable(schema_text()), downloaddesc = nullable(schema_text()), downloadsize = nullable(num()), downloadspeed = nullable(num()), downloadcompletion = nullable(num()), disk_size = num(), disk_used = num(), hackedavailable = bool(), hacked_programs = list_of(row(filename = schema_text(), filedesc = schema_text(), fileinfo = schema_text(), compatibility = schema_text(), size = num(), icon = schema_text())), downloadable_programs = list_of(row(filename = schema_text(), filedesc = schema_text(), fileinfo = schema_text(), compatibility = schema_text(), size = num(), icon = schema_text())), downloads_queue = list_of(schema_text()))
	op("PRG_downloadfile", ui_act("PRG_downloadfile", arg("filename", schema_text(4096))), then(PROC_REF(ui_act_prg_downloadfile)))
	op("PRG_removequeued", ui_act("PRG_removequeued", arg("filename", schema_text(4096))), then(PROC_REF(ui_act_prg_removequeued)))

/datum/computer_file/program/ntnetdownload/kill_program()
	..()
	abort_file_download()

/datum/computer_file/program/ntnetdownload/proc/begin_file_download(filename as text) as num
	if(downloaded_file)
		return 0

	var/datum/computer_file/program/PRG = GLOB.ntnet_global.find_ntnet_file_by_name(filename)

	if(!check_file_download(filename))
		return 0

	set_ui_header("downloader_running.gif")

	if(PRG in GLOB.ntnet_global.available_station_software)
		generate_network_log("Began downloading file [PRG.filename].[PRG.filetype] from NTNet Software Repository.")
		hacked_download = 0
	else if(PRG in GLOB.ntnet_global.available_antag_software)
		generate_network_log("Began downloading file **ENCRYPTED**.[PRG.filetype] from unspecified server.")
		hacked_download = 1
	else
		generate_network_log("Began downloading file [PRG.filename].[PRG.filetype] from unspecified server.")
		hacked_download = 0

	rel_set(src, nameof(downloaded_file), PRG.clone())

/datum/computer_file/program/ntnetdownload/proc/check_file_download(filename as text) as num
	//returns 1 if file can be downloaded, returns 0 if download prohibited
	var/datum/computer_file/program/PRG = GLOB.ntnet_global.find_ntnet_file_by_name(filename)

	if(!PRG || !istype(PRG))
		return 0

	// Attempting to download antag only program, but without having emagged computer. No.
	if(PRG.available_on_syndinet && !computer_emagged)
		return 0

	if(!computer() || !computer().hard_drive || !computer().hard_drive.try_store_file(PRG))
		return 0

	return 1

/datum/computer_file/program/ntnetdownload/proc/abort_file_download() as null
	if(!downloaded_file)
		return
	generate_network_log("Aborted download of file [hacked_download ? "**ENCRYPTED**" : downloaded_file.filename].[downloaded_file.filetype].")
	rel_clear(src, nameof(downloaded_file)) // null already when store_file() took it
	set_download_completion(0)
	set_ui_header("downloader_finished.gif")

/datum/computer_file/program/ntnetdownload/proc/complete_file_download() as null
	if(!downloaded_file)
		return
	generate_network_log("Completed download of file [hacked_download ? "**ENCRYPTED**" : downloaded_file.filename].[downloaded_file.filetype].")
	if(!computer() || !computer().hard_drive || !computer().hard_drive.store_file(downloaded_file))
		// The download failed
		set_downloaderror("I/O ERROR - Unable to save file. Check whether you have enough free space on your hard drive and whether your hard drive is properly connected. If the issue persists contact your system administrator for assistance.")
	rel_clear(src, nameof(downloaded_file)) // null already when store_file() took it
	set_download_completion(0)
	set_ui_header("downloader_finished.gif")

/datum/computer_file/program/ntnetdownload/process_tick()
	if(!downloaded_file)
		return
	if(download_completion >= downloaded_file.size)
		complete_file_download()
		if(length(downloads_queue) > 0)
			begin_file_download(LAZYACCESS(downloads_queue, 1))
			remove_downloads_queue(LAZYACCESS(downloads_queue, 1))

	// Download speed according to connectivity state. NTNet server is assumed to be on unlimited speed so we're limited by our local connectivity
	set_download_netspeed(0)
	// Speed defines are found in misc.dm
	switch(ntnet_status)
		if(1)
			set_download_netspeed(NTNETSPEED_LOWSIGNAL)
		if(2)
			set_download_netspeed(NTNETSPEED_HIGHSIGNAL)
		if(3)
			set_download_netspeed(NTNETSPEED_ETHERNET)
	set_download_completion(download_completion + download_netspeed)

/datum/computer_file/program/ntnetdownload/proc/ui_act_prg_downloadfile(datum/act/op/A, filename as text) as num
	if(!downloaded_file)
		begin_file_download(filename)
	else if(check_file_download(filename) && !LAZYFIND(downloads_queue, filename) && downloaded_file.filename != filename)
		add_downloads_queue(filename)
	return TRUE

/datum/computer_file/program/ntnetdownload/proc/ui_act_prg_removequeued(datum/act/op/A, filename as text) as num
	remove_downloads_queue(filename)
	return TRUE

/datum/computer_file/program/ntnetdownload/proc/ui_act_prg_reseterror(datum/act/op/A) as num
	if(downloaderror)
		set_download_completion(0)
		set_download_netspeed(0)
		rel_clear(src, nameof(/datum/computer_file/program/ntnetdownload::downloaded_file)) // null already when store_file() took it
		set_downloaderror("")
	return OP_OK

/datum/computer_file/program/ntnetdownload/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = get_header_data()

	data["downloading"] = !!downloaded_file
	data["error"] = downloaderror ? downloaderror : null
	data["downloadname"] = null
	data["downloaddesc"] = null
	data["downloadsize"] = null
	data["downloadspeed"] = null
	data["downloadcompletion"] = null
	data["disk_size"] = 0
	data["disk_used"] = 0
	data["hackedavailable"] = FALSE
	data["hacked_programs"] = list()
	data["downloadable_programs"] = list()
	data["downloads_queue"] = list()

	var/obj/item/modular_computer/PC = computer()
	if(!istype(PC) || !PC.hard_drive)
		return data

	if(downloaded_file) // Download running. Wait please..
		data["downloadname"] = downloaded_file.filename
		data["downloaddesc"] = downloaded_file.filedesc
		data["downloadsize"] = downloaded_file.size
		data["downloadspeed"] = download_netspeed
		data["downloadcompletion"] = round(download_completion, 0.1)

	data["disk_size"] = PC.hard_drive.max_capacity
	data["disk_used"] = PC.hard_drive.used_capacity
	var/list/all_entries /*: list(list(text = null|num|text)) */ = list()
	for(var/datum/computer_file/program/P in GLOB.ntnet_global.available_station_software)
		// Only those programs our user can run will show in the list.
		// Pass the card inserted in the laptop's slot so slotted IDs are respected.
		if(!P.can_run(user, 0, null, PC.card_slot?.stored_card()) && P.requires_access_to_download || PC.hard_drive.find_file_by_name(P.filename))
			continue
		all_entries.Add(list(list(
			"filename" = P.filename,
			"filedesc" = P.filedesc,
			"fileinfo" = P.extended_desc,
			"compatibility" = check_compatibility(P),
			"size" = P.size,
			"icon" = P.program_menu_icon
		)))
	if(computer_emagged) // If we are running on emagged computer we have access to some "bonus" software
		var/list/hacked_programs /*: list(list(text = null|num|text)) */ = list()
		for(var/datum/computer_file/program/P in GLOB.ntnet_global.available_antag_software)
			if(PC.hard_drive.find_file_by_name(P.filename))
				continue
			data["hackedavailable"] = TRUE
			hacked_programs.Add(list(list(
				"filename" = P.filename,
				"filedesc" = P.filedesc,
				"fileinfo" = P.extended_desc,
				"compatibility" = check_compatibility(P),
				"size" = P.size,
				"icon" = P.program_menu_icon
			)))
		data["hacked_programs"] = hacked_programs

	data["downloadable_programs"] = all_entries
	data["downloads_queue"] = (downloads_queue || list())

	return data

/datum/computer_file/program/ntnetdownload/proc/check_compatibility(datum/computer_file/program/P) as text
	var/hardflag = computer().hardware_flag

	if(P && P.is_supported_by_hardware(hardflag,0))
		return "Compatible"
	return "Incompatible!"
