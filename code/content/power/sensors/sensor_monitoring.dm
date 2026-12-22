// POWERNET SENSOR MONITORING CONSOLE
// Connects to powernet sensors and loads data from them. Shows this data to the user.
// Newly supports NanoUI.

/obj/machinery/computer/power_monitor
	name = "Power Monitoring Console"
	desc = "Computer designed to remotely monitor power levels around the station"
	icon_keyboard = "power_key"
	icon_screen = "power_monitor"

	//computer stuff
	density = TRUE
	anchored = TRUE
	var/alerting = 0 as num
	use_power = USE_POWER_IDLE
	var/datum/tgui_module/power_monitor/power_monitor

/// Rechecks its sensors for alerts: a grid's warning turned on or off (power_monitors_recheck()), or its sensor list was rebuilt. The screen follows
/// (screen_state()). It used to ask every sensor every machine service interval (7 consoles, 0.9 ms a second on an idle station).
/obj/machinery/computer/power_monitor/proc/recheck_alerting() as null
	set_alerting(check_warnings())

/// A grid's warning changed: every power monitor rechecks its sensors.
/proc/power_monitors_recheck() as null
	for(var/obj/machinery/computer/power_monitor/PM as anything in REGISTRY_MEMBERS(REGISTRY_POWER_MONITORS))
		if(!QDELETED(PM))
			PM.recheck_alerting()
// On creation automatically connects to active sensors. This is delayed to ensure sensors already exist.
// The power monitoring console: its window is its monitor module's (an empty hand on a working console), and it watches its sensors for alerts
// (recheck_alerting(), on a grid's warning edge).
REGISTRY_MEMBERSHIP(/obj/machinery/computer/power_monitor, REGISTRY_POWER_MONITORS)

CAPABILITIES(/obj/machinery/computer/power_monitor)
	configure(light_glow(color = "#ffcc33"))
	configure(uses_power(idle = 300, active = 300))
	owns_one(nameof(power_monitor), starts = /datum/tgui_module/power_monitor)
	op("use", hand(), label("Use"), ungated(), wait(0), when(req_empty_hand()), needs(req_operable()), then(PROC_REF(used)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/powermonitor)))


/// A hand opens its monitor.
/obj/machinery/computer/power_monitor/proc/used(datum/act/op/A) as num
	add_fingerprint(A.actor)
	tgui_interact(A.actor)
	return OP_OK

/obj/machinery/computer/power_monitor/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

// Uses dark magic to operate the NanoUI of this computer.
/obj/machinery/computer/power_monitor/ui_redirect(mob/user)
	return power_monitor

// Verifies if any warnings were registered by connected sensors.
/obj/machinery/computer/power_monitor/proc/check_warnings() as num
	for(var/obj/machinery/power/sensor/S in LAZYCOPY(power_monitor?.grid_sensors))
		if(S.check_grid_warning())
			return 1
	return 0

