// /program/ files are executable programs that do things.
/datum/computer_file/program
	filename = "UnknownProgram"				// File name. FILE NAME MUST BE UNIQUE IF YOU WANT THE PROGRAM TO BE DOWNLOADABLE FROM NTNET!
	filetype = "PRG"

	var/required_access = null				/* List of required accesses to run/download the program. */ //: num|null
	var/requires_access_to_run = 1 as num			// Whether the program checks for required_access when run.
	var/requires_access_to_download = 1 as num		// Whether the program checks for required_access when downloading.

	// TGUIModule
	var/datum/tgui_module/TM = null			// If the program uses TGUIModule, put it here and it will be automagically opened. Otherwise implement tgui_interact.
	var/tguimodule_path = null /* Path to tguimodule, make sure to set this if implementing new program. */ //: path|null
	var/program_state = PROGRAM_STATE_KILLED as num// PROGRAM_STATE_KILLED or PROGRAM_STATE_BACKGROUND or PROGRAM_STATE_ACTIVE - specifies whether this program is running.
	var/tmp/obj/item/modular_computer/computer	// Device that runs this program.

	var/filedesc = "Unknown Program" as text		// User-friendly name of this program.
	var/extended_desc = "N/A" as text				// Short description of this program's function.
	/// Category that this program belongs to.
	var/category = PROG_MISC as text
	var/usage_flags = PROGRAM_ALL as num			// Bitflags (PROGRAM_CONSOLE, PROGRAM_LAPTOP, PROGRAM_TABLET combination) or PROGRAM_ALL

	var/program_icon_state = null			/* Program-specific screen icon state */ //: text|null
	var/program_key_state = "standby_key" as text	// Program-specific keyboard icon state
	var/program_menu_icon = "newwin" as text		// Icon to use for program's link in main menu
	var/ui_header = null as text|null					// Example: "something.gif" - a header image that will be rendered in computer's UI when this program is running at background. Images are taken from /nano/images/status_icons. Be careful not to use too large images!

	var/requires_ntnet = 0 as num					// Set to 1 for program to require nonstop NTNet connection to run. If NTNet connection is lost program crashes.
	var/requires_ntnet_feature = 0 as num			// Optional, if above is set to 1 checks for specific function of NTNet (currently NTNET_SOFTWAREDOWNLOAD, NTNET_PEERTOPEER, NTNET_SYSTEMCONTROL and NTNET_COMMUNICATION)
	var/network_destination = null as text|null			// Optional string that describes what NTNet server/system this program connects to. Used in default logging.

	var/ntnet_status = 1 as num					// NTNet status, updated every tick by computer running this program. Don't use this for checks if NTNet works, computers do that. Use this for calculations, etc.
	var/available_on_ntnet = 1 as num				// Whether the program can be downloaded from NTNet. Set to 0 to disable.
	var/available_on_syndinet = 0 as num			// Whether the program can be downloaded from SyndiNet (accessible via emagging the computer). Set to 1 to enable.

	// Misc
	var/computer_emagged = 0 as num				// Set to 1 if computer that's running us was emagged. Computer updates this every Process() tick
	var/ntnet_speed = 0 as num						// GQ/s - current network connectivity transfer rate
	/// Name of the tgui interface

CAPABILITIES(/datum/computer_file/program)
	owns_one(nameof(TM), /datum/tgui_module)
	ref_one(nameof(computer), /obj/item/modular_computer)
	op("PC_exit", ui_act("PC_exit"), then(PROC_REF(ui_act_pc_exit)))
	op("PC_shutdown", ui_act("PC_shutdown"), then(PROC_REF(ui_act_pc_shutdown)))
	op("PC_minimize", ui_act("PC_minimize"), then(PROC_REF(ui_act_pc_minimize)))

/datum/computer_file/program/New(obj/item/modular_computer/comp = null)
	..()
	if(comp && istype(comp))
		rel_set(src, nameof(computer), comp)

/datum/computer_file/program/tgui_host()
	return computer().tgui_host()


/datum/computer_file/program/clone()
	var/datum/computer_file/program/temp = ..()
	temp.set_required_access(required_access)
	temp.set_filedesc(filedesc)
	temp.set_program_icon_state(program_icon_state)
	temp.requires_ntnet = requires_ntnet
	temp.requires_ntnet_feature = requires_ntnet_feature
	temp.usage_flags = usage_flags
	return temp

// Attempts to create a log in global ntnet datum. Returns 1 on success, 0 on fail.
/datum/computer_file/program/proc/generate_network_log(text as text) as num
	if(computer())
		return computer().add_log(text)
	return 0

/datum/computer_file/program/proc/is_supported_by_hardware(hardware_flag = 0 as num, loud = 0 as num, mob/user = null) as num
	if(!(hardware_flag & usage_flags))
		if(loud && computer() && user)
			to_chat(user, span_warning("\The [computer()] flashes: \"Hardware Error - Incompatible software\"."))
		return 0
	return 1

/datum/computer_file/program/proc/get_signal(specific_action = 0 as num) as num
	if(computer())
		return computer().get_ntnet_status(specific_action)
	return 0

// Called by Process() on device that runs us, once every tick.
/datum/computer_file/program/proc/process_tick() as num
	update_netspeed()
	return 1

/datum/computer_file/program/proc/update_netspeed() as null
	ntnet_speed = 0
	switch(ntnet_status)
		if(1)
			ntnet_speed = NTNETSPEED_LOWSIGNAL
		if(2)
			ntnet_speed = NTNETSPEED_HIGHSIGNAL
		if(3)
			ntnet_speed = NTNETSPEED_ETHERNET

// Check if the user can run program. Only humans can operate computer. Automatically called in run_program()
// User has to wear their ID or have it inhand for ID Scan to work.
// Can also be called manually, with optional parameter being access_to_check to scan the user's ID.
// explicit_card can be passed by callers that already have a card reference (e.g. the laptop's inserted card).
/datum/computer_file/program/proc/can_run(mob/living/user, loud = 0 as num, access_to_check as num, obj/item/card/id/explicit_card) as num
	// Defaults to required_access
	if(!access_to_check)
		access_to_check = required_access
	if(!access_to_check) // No required_access, allow it.
		return 1

	// Admin override - allows operation of any computer as aghosted admin, as if you had any required access.
	if(isobserver(user) && check_rights_for(user.client, R_ADMIN|R_EVENT|R_DEBUG))
		return 1

	if(!istype(user))
		return 0

	// Resolve the card to check: caller-supplied card first, then the user's worn/held ID,
	// then fall back to whatever is inserted in the computer's card slot.
	var/obj/item/card/id/I = explicit_card || user.GetIdCard() || computer()?.card_slot?.stored_card()
	if(!I)
		if(loud)
			to_chat(user, span_notice("\The [computer()] flashes an \"RFID Error - Unable to scan ID\" warning."))
		return 0

	if(access_to_check in I.GetAccess())
		return 1
	else if(loud)
		to_chat(user, span_notice("\The [computer()] flashes an \"Access Denied\" warning."))

// This attempts to retrieve header data for NanoUIs. If implementing completely new device of different type than existing ones
// always include the device here in this proc. This proc basically relays the request to whatever is running the program.
/datum/computer_file/program/proc/get_header_data() as /list /*returns: list(text = list(list(text = text))|null|num|text)*/
	if(computer())
		return computer().get_header_data()
	return list()

// This is performed on program startup. May be overriden to add extra logic. Remember to include ..() call. Return 1 on success, 0 on failure.
// When implementing new program based device, use this to run the program.
/datum/computer_file/program/proc/run_program(mob/living/user) as num
	if(can_run(user, 1) || !requires_access_to_run)
		rel_set(computer(), nameof(/obj/item/modular_computer::active_program), src)
		if(tguimodule_path)
			rel_set(src, nameof(TM), new tguimodule_path(src))
			// Prefer the card inserted into the computer's card slot for access checks;
			// fall back to the user's own access if no card is slotted.
			var/obj/item/card/id/auth_card = computer()?.card_slot?.stored_card()
			TM.using_access = auth_card ? auth_card.GetAccess() : user.GetAccess()
		if(requires_ntnet && network_destination)
			generate_network_log("Connection opened to [network_destination].")
		program_state = PROGRAM_STATE_ACTIVE
		return 1
	return 0

// Use this proc to kill the program. Designed to be implemented by each program if it requires on-quit logic, such as the NTNRC client.
/datum/computer_file/program/proc/kill_program(forced = 0 as num) as num
	program_state = PROGRAM_STATE_KILLED
	if(network_destination)
		generate_network_log("Connection to [network_destination] closed.")
	if(TM)
		SStgui.close_uis(TM)
	rel_clear(src, nameof(TM))
	return 1

/datum/computer_file/program/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/simple/headers)
	)

/// An inactive program shows its computer; a program wrapping a tgui module shows the module.
/datum/computer_file/program/ui_redirect(mob/user)
	if(program_state != PROGRAM_STATE_ACTIVE)
		return computer()
	if(istype(TM))
		return TM
	return null

/datum/computer_file/program/ui_title(mob/user)
	return filedesc

// CONVENTIONS, READ THIS WHEN CREATING NEW PROGRAM AND OVERRIDING THIS PROC:
// Topic calls are automagically forwarded from NanoModule this program contains.
// Calls beginning with "PRG_" are reserved for programs handling.
// Calls beginning with "PC_" are reserved for computer handling (by whatever runs the program)
// ALWAYS INCLUDE PARENT CALL ..() OR DIE IN FIRE.
// A program's links are the computer's links.
/datum/computer_file/program/topic_forward()
	return computer()

// CONVENTIONS, READ THIS WHEN CREATING NEW PROGRAM AND OVERRIDING THIS PROC:
// Topic calls are automagically forwarded from NanoModule this program contains.
// Calls beginning with "PRG_" are reserved for programs handling.
// Calls beginning with "PC_" are reserved for computer handling (by whatever runs the program)
// ALWAYS INCLUDE PARENT CALL ..() OR DIE IN FIRE.
/// The answer to a question one of the program's buttons asked still counts: the window the program shows is still open and interactive for the one who answers.
/datum/computer_file/program/proc/request_usable(datum/request/R) as num
	return window_request_usable(src, R)

/datum/computer_file/program/proc/ui_act_pc_exit(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!(computer()))
		return
	computer().kill_program(FALSE, user)
	SStgui.get_open_ui(user, src)?.close()
	return 1

/datum/computer_file/program/proc/ui_act_pc_shutdown(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!(computer()))
		return
	computer().shutdown_computer()
	SStgui.get_open_ui(user, src)?.close()
	return 1

/datum/computer_file/program/proc/ui_act_pc_minimize(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!(computer()))
		return
	if(!computer().active_program())
		return

	rel_add(computer(), nameof(/obj/item/modular_computer::idle_threads), computer().active_program())
	program_state = PROGRAM_STATE_BACKGROUND // Should close any existing UIs

	rel_clear(computer(), nameof(/obj/item/modular_computer::active_program))
	SStgui.get_open_ui(user, src)?.close()

	if(istype(user))
		computer().tgui_interact(user) // Re-open the UI on this computer. It should show the main screen now.

/// Device that runs this program. (a relation view: null once that is deleted).
/datum/computer_file/program/proc/computer() as /obj/item/modular_computer
	return computer
