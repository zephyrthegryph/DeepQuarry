/datum/tgui_module/shutoff_monitor
	name = "Shutoff Valve Monitoring"

CAPABILITIES(/datum/tgui_module/shutoff_monitor)
	interface("ShutoffMonitor")
	ui_shape(valves = list_of(row(name = schema_text(), enabled = bool(), open = bool(), x = int(), y = int(), z = int(), ref = num())))
	op("toggle_enable", ui_act("toggle_enable", arg("valve", schema_text(32))), then(PROC_REF(ui_act_toggle_enable)))
	op("toggle_open", ui_act("toggle_open", arg("valve", schema_text(32))), then(PROC_REF(ui_act_toggle_open)))

/datum/tgui_module/shutoff_monitor/proc/ui_act_toggle_enable(datum/act/op/A, valve as text) as num
	var/obj/machinery/atmospherics/valve/shutoff/S = ui_member(valve, REGISTRY_MEMBERS(REGISTRY_SHUTOFF_VALVES), /obj/machinery/atmospherics/valve/shutoff)
	if(!S)
		return FALSE
	S.set_close_on_leaks(!S.close_on_leaks)
	return TRUE

/datum/tgui_module/shutoff_monitor/proc/ui_act_toggle_open(datum/act/op/A, valve as text) as num
	var/obj/machinery/atmospherics/valve/shutoff/S = ui_member(valve, REGISTRY_MEMBERS(REGISTRY_SHUTOFF_VALVES), /obj/machinery/atmospherics/valve/shutoff)
	if(!S)
		return FALSE
	if(S.open)
		S.close()
	else
		S.open()
	return TRUE

/datum/tgui_module/shutoff_monitor/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))) */ = list()
	var/list/valves /*: list(list(text = null|num|text)) */ = list()

	for(var/obj/machinery/atmospherics/valve/shutoff/S in REGISTRY_MEMBERS(REGISTRY_SHUTOFF_VALVES))
		valves.Add(list(list(
			"name" = S.name,
			"enabled" = S.close_on_leaks,
			"open" = S.open,
			"x" = S.x,
			"y" = S.y,
			"z" = S.z,
			"ref" = handle_of(S)
		)))

	data["valves"] = valves
	return data

/datum/tgui_module/shutoff_monitor/ntos
	ntos = TRUE
