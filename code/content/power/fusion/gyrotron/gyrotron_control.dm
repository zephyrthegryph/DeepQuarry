/obj/machinery/computer/gyrotron_control
	name = "gyrotron control console"
	desc = "Used to control the R-UST stability beams."

	icon_keyboard = "generic_key"
	icon_screen = "mass_driver"

	var/id_tag as text|null
	var/scan_range = 25 as num
	var/datum/tgui_module/gyrotron_control/monitor

// Its window is its monitor's (a hand on a working console opens it); a multitool sets the ident tag the monitor looks for.
CAPABILITIES(/obj/machinery/computer/gyrotron_control)
	setup(PROC_REF(prepare_gyrotron_monitor))
	configure(light_glow(color = COLOR_BLUE))
	op("use", hand(), when(req_empty_hand()), label("Use"), wait(0), needs(req_operable()), then(PROC_REF(open_monitor)))
	op("set_tag", tool(TOOL_MULTITOOL), label("Set ident tag"), wait(0),
		asks(/datum/prompt/text, fields = list("title" = "Gyrotron Control", "question" = "Enter a new ident tag.", "max_len" = MAX_NAME_LEN)),
		then(PROC_REF(tag_entered)))
	owns_one(nameof(monitor), starts = /datum/tgui_module/gyrotron_control)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/gyrotron_control)))

/// Declared setup: prepare gyrotron monitor, after the complete parent chain.
/obj/machinery/computer/gyrotron_control/proc/prepare_gyrotron_monitor() as null
	monitor.gyro_tag = id_tag
	monitor.scan_range = scan_range


/obj/machinery/computer/gyrotron_control/proc/open_monitor(datum/act/op/A) as num
	monitor.tgui_interact(A.actor)
	return OP_OK

/obj/machinery/computer/gyrotron_control/proc/tag_entered(datum/act/op/A) as num
	var/datum/request/answer = A.answer
	var/new_ident = sanitize_text(answer?.value)
	if(new_ident && A.actor?.Adjacent(src))
		monitor.gyro_tag = new_ident
	return OP_OK

