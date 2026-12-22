/datum/computer_file/program/access_decrypter
	filename = "nt_accrypt"
	filedesc = "NTNet Access Decrypter"
	program_icon_state = "hostile"
	program_key_state = "security_key"
	program_menu_icon = "unlocked"
	extended_desc = "This highly advanced script can very slowly decrypt operational codes used in almost any network. These codes can be downloaded to an ID card to expand the available access. The system administrator will probably notice this."
	size = 34
	requires_ntnet = TRUE
	available_on_ntnet = FALSE
	available_on_syndinet = TRUE

	var/message = "" as text
	var/running = FALSE as num
	var/progress = 0 as num
	var/target_progress = 300 as num
	var/tmp/datum/access/target_access_static
	var/static/list/restricted_access_codes = list(ACCESS_CHANGE_IDS, ACCESS_NETWORK) /* access codes that are not hackable due to balance reasons */ //: list(num)

/datum/computer_file/program/access_decrypter/kill_program(forced as num)
	reset()
	..(forced)

/datum/computer_file/program/access_decrypter/proc/reset() as null
	set_running(FALSE)
	set_message("")
	set_progress(0)

/datum/computer_file/program/access_decrypter/process_tick()
	. = ..()
	if(!running)
		return
	var/obj/item/computer_hardware/processor_unit/CPU = computer().processor_unit
	var/obj/item/computer_hardware/card_slot/RFID = computer().card_slot
	if(!istype(CPU) || !CPU.check_functionality() || !istype(RFID) || !RFID.check_functionality())
		set_message("A fatal hardware error has been detected.")
		return
	if(!istype(RFID.stored_card(), /obj/item/card/id))
		set_message("RFID card has been removed from the device. Operation aborted.")
		return

	set_progress(progress + CPU.max_idle_programs)
	if(progress >= target_progress)
		reset()
		RFID.stored_card().include_access(target_access().id)
		if(GLOB.ntnet_global.intrusion_detection_enabled)
			GLOB.ntnet_global.add_log("IDS WARNING - Unauthorised access to primary keycode database from device: [computer().network_card.get_network_tag()]  - downloaded access codes for: [target_access().desc].")
			GLOB.ntnet_global.set_intrusion_detection_alarm(1)
		set_message("Successfully decrypted and saved operational key codes. Downloaded access codes for: [target_access().desc]")
		target_access_static = null

CAPABILITIES(/datum/computer_file/program/access_decrypter)
	op("PRG_reset", ui_act(), then(PROC_REF(ui_act_prg_reset)))
	interface("NtosAccessDecrypter")
	ui_shape(PC_device_theme = schema_text(), PC_batteryicon = schema_text(), PC_batterypercent = schema_text(), PC_showbatteryicon = bool(), PC_apclinkicon = nullable(schema_text()), PC_ntneticon = nullable(schema_text()), PC_programheaders = list_of(row(icon = schema_text())), PC_stationtime = schema_text(), PC_hasheader = bool(), PC_showexitprogram = bool(), message = nullable(schema_text()), running = bool(), rate = num(), factor = num(), regions = list_of(row(name = schema_text(), accesses = list_of(row(desc = schema_text(), ref = int(), allowed = bool())))))
	op("PRG_execute", ui_act("PRG_execute", arg("access_target", schema_text(4096)), arg("allowed", num())), then(PROC_REF(ui_act_prg_execute)))

/datum/computer_file/program/access_decrypter/proc/ui_act_prg_reset(datum/act/op/A) as num
	reset()
	return OP_OK

/datum/computer_file/program/access_decrypter/proc/ui_act_prg_execute(datum/act/op/A, access_target_arg as text, allowed as num) as num
	if(running)
		return TRUE
	if(allowed)
		return TRUE
	var/obj/item/computer_hardware/processor_unit/CPU = computer().processor_unit
	var/obj/item/computer_hardware/card_slot/RFID = computer().card_slot
	if(!istype(CPU) || !CPU.check_functionality() || !istype(RFID) || !RFID.check_functionality())
		set_message("A fatal hardware error has been detected.")
		return
	if(!istype(RFID.stored_card(), /obj/item/card/id))
		set_message("RFID card is not present in the device. Operation aborted.")
		return
	set_running(TRUE)
	target_access_static = SSaccess.get_access_by_id("[access_target_arg]")
	if(!target_access())
		set_message("Invalid access target. Operation aborted.")
		set_running(FALSE)
		return
	if(GLOB.ntnet_global.intrusion_detection_enabled)
		GLOB.ntnet_global.add_log("IDS WARNING - Unauthorised access attempt to primary keycode database from device: [computer().network_card.get_network_tag()]")
		GLOB.ntnet_global.set_intrusion_detection_alarm(TRUE)
	return TRUE

/datum/computer_file/program/access_decrypter/ui_data(datum/act/eval/A)
	var/list/data = get_header_data()

	var/list/regions = list()
	data["message"] = null
	data["running"] = running
	data["rate"] = 0
	data["factor"] = 0
	if(!GLOB.ntnet_global)
		data["regions"] = regions
		return data
	if(message)
		data["message"] = message
	else if(running)
		data["rate"] = computer().processor_unit.max_idle_programs
		data["factor"] = (progress / target_progress)
	else if(computer()?.card_slot?.stored_card())
		var/obj/item/card/id/id_card = computer().card_slot.stored_card()
		for(var/i = 1; i <= 7; i++)
			var/list/accesses = list()
			for(var/access in SSaccess.get_region_accesses(i))
				if(SSaccess.get_access_desc(access) && !(access in restricted_access_codes))
					accesses.Add(list(list(
						"desc" = replacetext(SSaccess.get_access_desc(access), " ", "&nbsp;"),
						"ref" = access,
						"allowed" = (access in id_card.GetAccess()) ? 1 : 0
					)))

			regions.Add(list(list(
				"name" = SSaccess.get_region_accesses_name(i),
				"accesses" = accesses
			)))
	data["regions"] = regions

	return data

/// A shared (registered) definition/flyweight: never cleared.
/datum/computer_file/program/access_decrypter/proc/target_access() as /datum/access
	return target_access_static
