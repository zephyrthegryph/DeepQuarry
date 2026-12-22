/datum/tgui_module/power_monitor
	name = "Power monitor"
	var/list/grid_sensors //: list(/obj/machinery/power/sensor)
	var/active_sensor = null as text|null	//name_tag of the currently selected sensor

/datum/tgui_module/power_monitor/New()
	. = ..()
	refresh_sensors()

CAPABILITIES(/datum/tgui_module/power_monitor)
	interface("PowerMonitor")
	ui_shape(all_sensors = list_of(row(name = schema_text(), alarm = bool())), focus = nullable(row(name = schema_text(), stored = int(), history = row(supply = list_of(num()), demand = list_of(num())), interval = num(), attached = bool(), areas = list_of(list_of(any)))))
	op("clear", ui_act("clear"), then(PROC_REF(ui_act_clear)))
	op("refresh", ui_act("refresh"), then(PROC_REF(ui_act_refresh)))
	op("setsensor", ui_act("setsensor", arg("id", schema_text(4096))), then(PROC_REF(ui_act_setsensor)))
	ref_many(nameof(grid_sensors))

/datum/tgui_module/power_monitor/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	var/list/sensors /*: list(list(text = null|num|text)) */ = list()
	// Focus: If it remains null if no sensor is selected and UI will display sensor list, otherwise it will display sensor reading.
	var/obj/machinery/power/sensor/focus = null

	var/z = get_z(user)
	var/list/map_levels = using_map.get_map_levels(z)

	// Build list of data from sensor readings.
	for(var/obj/machinery/power/sensor/S in LAZYCOPY(grid_sensors))
		if(!(S.z in map_levels))
			continue
		sensors.Add(list(list(
			"name" = S.name_tag,
			"alarm" = S.check_grid_warning()
		)))
		if(S.name_tag == active_sensor)
			focus = S

	data["all_sensors"] = sensors
	if(focus)
		data["focus"] = focus.monitor_data(user)
	else
		data["focus"] = null

	return data

/datum/tgui_module/power_monitor/proc/ui_act_clear(datum/act/op/A) as num
	set_active_sensor(null)
	return OP_OK

/datum/tgui_module/power_monitor/proc/ui_act_refresh(datum/act/op/A) as num
	refresh_sensors()
	return OP_OK

/datum/tgui_module/power_monitor/proc/ui_act_setsensor(datum/act/op/A, id as text) as num
	set_active_sensor(id)
	. = TRUE

/datum/tgui_module/power_monitor/proc/has_alarm() as num
	for(var/obj/machinery/power/sensor/S in LAZYCOPY(grid_sensors))
		if(S.check_grid_warning())
			return TRUE
	return FALSE

/datum/tgui_module/power_monitor/proc/refresh_sensors() as null
	rel_clear(src, nameof(grid_sensors))

	// Handle ultranested programs
	var/turf/T = get_turf(tgui_host())

	var/list/levels = list()
	if(!T) // Safety check
		return
	if(T)
		levels += using_map.get_map_levels(T.z, FALSE)
	for(var/obj/machinery/power/sensor/S in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(QDELETED(S))
			continue
		if(T && (S.loc.z == T.z) || (S.loc.z in levels) || (S.long_range)) // Consoles have range on their Z-Level. Sensors with long_range var will work between Z levels.
			if(S.name_tag == "#UNKN#") // Default name. Shouldn't happen!
				WARNING("Powernet sensor with unset ID Tag! [S.x]X [S.y]Y [S.z]Z")
			else
				rel_add(src, nameof(grid_sensors), S)
	var/datum/ui_host = tgui_host()
	if(istype(ui_host, /obj/machinery/computer/power_monitor))
		var/obj/machinery/computer/power_monitor/console = ui_host
		console.recheck_alerting()

/datum/tgui_module/power_monitor/ntos
	ntos = TRUE

// Subtype for self_state
/datum/tgui_module/power_monitor/robot
CAPABILITIES(/datum/tgui_module/power_monitor/robot)
	interface("PowerMonitor", state = nameof(GLOB.tgui_self_state))

/// Sensors on the grid, rebuilt by refresh_sensors().
