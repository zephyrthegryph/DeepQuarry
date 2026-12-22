/obj/machinery/computer/crew
	name = "crew monitoring computer"
	desc = "Used to monitor active health sensors built into most of the crew's uniforms."
	icon_keyboard = "med_key"
	icon_screen = "crew"
	use_power = USE_POWER_IDLE
	var/datum/tgui_module/crew_monitor/crew_monitor

CAPABILITIES(/obj/machinery/computer/crew)
	configure(light_glow(color = "#315ab4"))
	configure(uses_power(idle = 250, active = 500))
	owns_one(nameof(crew_monitor), /datum/tgui_module/crew_monitor, starts = /datum/tgui_module/crew_monitor)
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Use"), then(PROC_REF(interaction_use)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/crew)))


/obj/machinery/computer/crew/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	if(!operable())
		return TRUE
	tgui_interact(user)
	return TRUE

/obj/machinery/computer/crew/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

/obj/machinery/computer/crew/ui_redirect(mob/user)
	return crew_monitor

/obj/machinery/computer/crew/interact(mob/user)
	crew_monitor.tgui_interact(user)
