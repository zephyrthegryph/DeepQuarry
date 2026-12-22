/datum/computer_file/program/revelation
	filename = "revelation"
	filedesc = "Revelation"
	program_icon_state = "hostile"
	program_key_state = "security_key"
	program_menu_icon = "home"
	extended_desc = "This virus can destroy hard drive of system it is executed on. It may be obfuscated to look like another non-malicious program. Once armed, it will destroy the system upon next execution."
	size = 13
	requires_ntnet = FALSE
	available_on_ntnet = FALSE
	available_on_syndinet = TRUE
	var/armed = 0 as num

/datum/computer_file/program/revelation/run_program(mob/living/user)
	. = ..(user)
	if(armed)
		activate()

/datum/computer_file/program/revelation/proc/activate() as null
	var/obj/item/modular_computer/target = computer()
	if(!target)
		return

	target.visible_message(span_notice("\The [target]'s screen brightly flashes and loud electrical buzzing is heard."))
	target.set_enabled(FALSE)
	target.last_power_usage = 0
	fx_sparks(target.loc, 10)

	// The hardware is destroyed, not left loose in the chassis (its slots keep their contents on a chassis teardown: ON_DESTROY_CONTAINED).
	if(target.hard_drive)
		rel_clear(target, nameof(target.hard_drive), ON_DESTROY_DELETE)

	if(target.battery_module && prob(25))
		rel_clear(target, nameof(target.battery_module), ON_DESTROY_DELETE)

	if(target.tesla_link && prob(50))
		rel_clear(target, nameof(target.tesla_link), ON_DESTROY_DELETE)

CAPABILITIES(/datum/computer_file/program/revelation)
	op("PRG_arm", ui_act(), then(PROC_REF(ui_act_prg_arm)))
	op("PRG_activate", ui_act(), then(PROC_REF(ui_act_prg_activate)))
	interface("NtosRevelation")
	ui_shape(PC_device_theme = schema_text(), PC_batteryicon = schema_text(), PC_batterypercent = schema_text(), PC_showbatteryicon = bool(), PC_apclinkicon = nullable(schema_text()), PC_ntneticon = nullable(schema_text()), PC_programheaders = list_of(row(icon = schema_text())), PC_stationtime = schema_text(), PC_hasheader = bool(), PC_showexitprogram = bool(), armed = bool())
	op("PRG_obfuscate", ui_act("PRG_obfuscate", arg("new_name", schema_text(4096))), then(PROC_REF(ui_act_prg_obfuscate)))

/datum/computer_file/program/revelation/proc/ui_act_prg_arm(datum/act/op/A) as num
	set_armed(!armed)
	return OP_OK

/datum/computer_file/program/revelation/proc/ui_act_prg_activate(datum/act/op/A) as num
	activate()
	return OP_OK

/datum/computer_file/program/revelation/proc/ui_act_prg_obfuscate(datum/act/op/A, new_name as text) as num
	var/newname = new_name
	if(!newname)
		return
	set_filedesc(newname)
	return TRUE

/datum/computer_file/program/revelation/clone()
	var/datum/computer_file/program/revelation/temp = ..()
	temp.set_armed(armed)
	return temp

/datum/computer_file/program/revelation/ui_data(datum/act/eval/A)
	var/list/data = get_header_data()
	data["armed"] = armed

	return data
