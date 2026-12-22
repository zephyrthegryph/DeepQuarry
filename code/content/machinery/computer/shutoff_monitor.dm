/obj/machinery/computer/shutoff_monitor
	name = "automated shutoff valve monitor"
	desc = "Console used to remotely monitor shutoff valves on the station."
	icon_keyboard = "power_key"
	icon_screen = "power_monitor"
	var/datum/tgui_module/shutoff_monitor/monitor

CAPABILITIES(/obj/machinery/computer/shutoff_monitor)
	configure(light_glow(color = "#a97faa"))
	owns_one(nameof(monitor), /datum/tgui_module/shutoff_monitor, starts = /datum/tgui_module/shutoff_monitor)
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_use)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/shutoff_monitor)))


/obj/machinery/computer/shutoff_monitor/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	monitor.tgui_interact(user)
	return TRUE

/obj/machinery/computer/shutoff_monitor/draw(datum/look/look)
	..()
	if(operable())
		look.overlay("ai-fixer-empty")
