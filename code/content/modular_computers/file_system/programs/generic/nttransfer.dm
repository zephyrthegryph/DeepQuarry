
/datum/computer_file/program/nttransfer
	filename = "nttransfer"
	filedesc = "NTNet P2P Transfer Client"
	extended_desc = "This program allows for simple file transfer via direct peer to peer connection."
	program_icon_state = "comm_logs"
	program_key_state = "generic_key"
	program_menu_icon = "transferthick-e-w"
	size = 7
	requires_ntnet = TRUE
	requires_ntnet_feature = NTNET_PEERTOPEER
	network_destination = "other device via P2P tunnel"
	available_on_ntnet = TRUE
	category = PROG_UTIL

	var/error = "" as text										// Error screen
	var/server_password = "" as text							// Optional password to download the file.
	var/tmp/datum/computer_file/provided_file	// File which is provided to clients.
	var/datum/computer_file/downloaded_file = null		// File which is being downloaded
	var/list/connected_clients /* List of connected clients. */ //: list(/datum/computer_file/program)
	var/tmp/datum/computer_file/program/nttransfer/remote	// Client var, specifies who are we downloading from.
	var/download_completion = 0 as num							// Download progress in GQ
	var/actual_netspeed = 0 as num								// Displayed in the UI, this is the actual transfer speed.
	var/upload_menu = FALSE as num								// Whether we show the program list and upload menu

/datum/computer_file/program/nttransfer/process_tick()
	..()
	// Server mode
	if(provided_file())
		for(var/datum/computer_file/program/nttransfer/C in connected_clients)
			// Transfer speed is limited by device which uses slower connectivity.
			// We can have multiple clients downloading at same time, but let's assume we use some sort of multicast transfer
			// so they can all run on same speed.
			C.set_actual_netspeed(min(C.ntnet_speed, ntnet_speed))
			C.set_download_completion(C.download_completion + C.actual_netspeed)
			if(C.download_completion >= provided_file().size)
				C.finish_download()
	else if(downloaded_file) // Client mode
		if(!remote())
			crash_download("Connection to remote server lost")

/datum/computer_file/program/nttransfer/kill_program(forced = 0 as num)
	if(downloaded_file) // Client mode, clean up variables for next use
		finalize_download()

	if(provided_file()) // Server mode, disconnect all clients
		for(var/datum/computer_file/program/nttransfer/P in connected_clients)
			P.crash_download("Connection terminated by remote server")
		own_clear(src, nameof(downloaded_file), OWN_DELETE)
		if(GLOB.ntnet_global)
			rel_remove(GLOB.ntnet_global, nameof(/datum/ntnet::fileservers), src)
	..(forced)

// Finishes download and attempts to store the file on HDD
/datum/computer_file/program/nttransfer/proc/finish_download() as null
	if(!computer() || !computer().hard_drive || !computer().hard_drive.store_file(downloaded_file))
		set_error("I/O Error:  Unable to save file. Check your hard drive and try again.")
	finalize_download()

//  Crashes the download and displays specific error message
/datum/computer_file/program/nttransfer/proc/crash_download(message as text) as null
	set_error(message ? message : "An unknown error has occurred during download")
	finalize_download()

// Cleans up variables for next use
/datum/computer_file/program/nttransfer/proc/finalize_download() as null
	if(remote())
		rel_remove(remote(), nameof(/datum/computer_file/data/email_account::connected_clients), src)
	own_clear(src, nameof(downloaded_file), OWN_DELETE) // null when finish_download() stored it
	rel_clear(src, nameof(remote))
	set_download_completion(0)

CAPABILITIES(/datum/computer_file/program/nttransfer)
	interface("NtosNetTransfer")
	ui_shape(PC_device_theme = schema_text(), PC_batteryicon = schema_text(), PC_batterypercent = schema_text(), PC_showbatteryicon = bool(), PC_apclinkicon = nullable(schema_text()), PC_ntneticon = nullable(schema_text()), PC_programheaders = list_of(row(icon = schema_text())), PC_stationtime = schema_text(), PC_hasheader = bool(), PC_showexitprogram = bool(), error = schema_text(), downloading = bool(), download_size = nullable(num()), download_progress = nullable(num()), download_netspeed = nullable(num()), download_name = nullable(schema_text()), uploading = bool(), upload_clients = int(0), upload_haspassword = bool(), upload_filename = nullable(schema_text()), upload_filelist = list_of(row(uid = num(), filename = schema_text(), size = num())), servers = list_of(row(uid = num(), filename = schema_text(), size = num(), haspassword = bool())))
	op("PRG_downloadfile", ui_act("PRG_downloadfile", arg("uid", schema_ref(/datum/computer_file/program/nttransfer))), asks(/datum/prompt/text, fields = list("question" = "Code 401 Unauthorized. Please enter password:", "title" = "Password required", "timeout" = 0), step = "password", when_proc = PROC_REF(download_needs_password)), then(PROC_REF(ui_act_prg_downloadfile)))
	op("PRG_reset", ui_act("PRG_reset"), then(PROC_REF(ui_act_prg_reset)))
	op("PRG_setpassword", ui_act("PRG_setpassword"), asks(/datum/prompt/text, fields = list("question" = "Enter new server password. Leave blank to cancel, input 'none' to disable password.", "title" = "Server security", "default" = "none", "timeout" = 0), step = "password"), then(PROC_REF(ui_act_prg_setpassword)))
	op("PRG_uploadfile", ui_act("PRG_uploadfile", arg("uid", num())), then(PROC_REF(ui_act_prg_uploadfile)))
	op("PRG_uploadmenu", ui_act("PRG_uploadmenu"), then(PROC_REF(ui_act_prg_uploadmenu)))
	ref_one(nameof(downloaded_file))
	ref_one(nameof(remote))
	ref_one(nameof(provided_file))

/datum/computer_file/program/nttransfer/ui_data(datum/act/eval/A)
	var/list/data = get_header_data()
	data["error"] = error

	data["downloading"] = !!downloaded_file
	data["download_size"] = null
	data["download_progress"] = null
	data["download_netspeed"] = null
	data["download_name"] = null
	if(downloaded_file)
		data["download_size"] = downloaded_file.size
		data["download_progress"] = download_completion
		data["download_netspeed"] = actual_netspeed
		data["download_name"] = "[downloaded_file.filename].[downloaded_file.filetype]"

	data["uploading"] = !!provided_file()
	data["upload_clients"] = 0
	data["upload_haspassword"] = FALSE
	data["upload_filename"] = null
	if(provided_file())
		data["upload_clients"] = length(connected_clients)
		data["upload_haspassword"] = server_password ? TRUE : FALSE
		data["upload_filename"] = "[provided_file().filename].[provided_file().filetype]"

	data["upload_filelist"] = list()
	if(upload_menu && computer()?.hard_drive)
		var/list/all_files /*: list(list(text = num|text)) */ = list()
		for(var/datum/computer_file/F in computer().hard_drive.stored_files)
			all_files.Add(list(list(
			"uid" = F.uid,
			"filename" = "[F.filename].[F.filetype]",
			"size" = F.size
			)))
		data["upload_filelist"] = all_files

	data["servers"] = list()
	if(GLOB.ntnet_global && !(downloaded_file || provided_file() || upload_menu))
		var/list/all_servers /*: list(list(text = null|num|text)) */ = list()
		for(var/datum/computer_file/program/nttransfer/P in GLOB.ntnet_global.fileservers)
			if(!P.provided_file())
				continue
			all_servers.Add(list(list(
				"uid" = handle_of(P), // the server's handle: a download names it back (relations.md D9a)
				"filename" = "[P.provided_file().filename].[P.provided_file().filetype]",
				"size" = P.provided_file().size,
				"haspassword" = P.server_password ? TRUE : FALSE
			)))
		data["servers"] = all_servers

	return data

/// The file server a download link names.
/datum/computer_file/program/nttransfer/proc/server_with_uid(datum/computer_file/program/nttransfer/server) as /datum/computer_file/program/nttransfer
	return (server in read_once(GLOB.ntnet_global.fileservers)) ? server : null

/// The server named offers a file behind a password: the password is asked.
/datum/computer_file/program/nttransfer/proc/download_needs_password(datum/act/op/A) as text
	var/datum/computer_file/program/nttransfer/P = server_with_uid(A.args["uid"])
	if(!P)
		P = remote()
	return P && P.provided_file() && P.server_password

/datum/computer_file/program/nttransfer/proc/ui_act_prg_downloadfile(datum/act/op/A, uid /*: /datum/computer_file/program/nttransfer */) as num
	var/datum/computer_file/program/nttransfer/P = server_with_uid(uid)
	if(P)
		rel_set(src, nameof(/datum/computer_file/program/nttransfer::remote), P)
	if(!remote() || !remote().provided_file())
		return
	if(remote().server_password)
		var/entered = A.step_value("password")
		if(!isnull(entered))
			if(entered != remote().server_password)
				set_error("Incorrect Password")
			else
				start_download()
		SStgui.update_uis(src)
		return
	start_download()
	return TRUE

/datum/computer_file/program/nttransfer/proc/start_download() as null
	rel_set(src, nameof(src.downloaded_file), remote().provided_file().clone())
	rel_add(remote(), nameof(/datum/computer_file/data/email_account::connected_clients), src)

/datum/computer_file/program/nttransfer/proc/ui_act_prg_reset(datum/act/op/A) as num
	set_error("")
	set_upload_menu(0)
	finalize_download()
	if(src in GLOB.ntnet_global.fileservers)
		rel_remove(GLOB.ntnet_global, nameof(/datum/ntnet::fileservers), src)
	for(var/datum/computer_file/program/nttransfer/T in connected_clients)
		T.crash_download("Remote server has forcibly closed the connection")
	rel_clear(src, nameof(/datum/computer_file/program/nttransfer::provided_file))
	return TRUE

/datum/computer_file/program/nttransfer/proc/ui_act_prg_setpassword(datum/act/op/A) as null
	var/pass = text_or_null(A.step_value("password"))
	if(pass)
		set_server_password(pass == "none" ? "" : pass)
	SStgui.update_uis(src)

/datum/computer_file/program/nttransfer/proc/ui_act_prg_uploadfile(datum/act/op/A, uid as num) as num
	for(var/datum/computer_file/F in computer().hard_drive.stored_files)
		if(F.uid == uid)
			if(F.unsendable)
				set_error("I/O Error: File locked.")
				return
			rel_set(src, nameof(/datum/computer_file/program/nttransfer::provided_file), F)
			rel_add(GLOB.ntnet_global, nameof(/datum/ntnet::fileservers), src)
			return TRUE
	set_error("I/O Error: Unable to locate file on hard drive.")
	return TRUE

/datum/computer_file/program/nttransfer/proc/ui_act_prg_uploadmenu(datum/act/op/A) as num
	set_upload_menu(1)
	return TRUE

/// File which is provided to clients. (a relation view: null once that is deleted).
/datum/computer_file/program/nttransfer/proc/provided_file() as /datum/computer_file
	return provided_file

/// Client var, specifies who are we downloading from. (a relation view: null once that is deleted).
/datum/computer_file/program/nttransfer/proc/remote() as /datum/computer_file/program/nttransfer
	return remote
