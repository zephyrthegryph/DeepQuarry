/datum/tgui_module/atmos_control
	name = "Atmospherics Control"
	/// A private access-check object (owned: built in New).
	var/obj/access
	var/emagged = 0 as num
	/// The window it is open in, while it is.
	var/datum/tgui/ui_ref
	/// Alarms this console is limited to (weak: the machines own themselves); empty means every alarm.
	var/list/selected_alarm_ids //: list(text)
	var/list/monitored_alarms //: list(/obj/machinery)
	/// The panel of the alarm last opened from it (/datum/air_alarm_remote).
	var/datum/air_alarm_remote/remote_panel

CAPABILITIES(/datum/tgui_module/atmos_control)
	ref_one(nameof(ui_ref), /datum/tgui)
	owns_one(nameof(access), /obj)
	owns_one(nameof(remote_panel), /datum/air_alarm_remote)
	interface("AtmosControl")
	ui_shape(alarms = list_of(row(name = schema_text(), ref = schema_text(), danger = int(), x = int(), y = int(), z = int())), map_levels = list_of(int()))
	op("alarm", ui_act("alarm", arg("alarm", schema_text(32))), then(PROC_REF(ui_act_alarm)))
	op("setZLevel", ui_act("setZLevel", arg("mapZLevel", num())), then(PROC_REF(ui_act_setzlevel)))
	ref_many(nameof(monitored_alarms))

/datum/tgui_module/atmos_control/New(atmos_computer, list/req_access, list/req_one_access, list/monitored_alarm_ids)
	..()
	rel_set(src, nameof(access), new /obj())
	access.req_access = req_access
	access.req_one_access = req_one_access

	if(length(monitored_alarm_ids))
		selected_alarm_ids = monitored_alarm_ids.Copy()

/// Share the same scope and filter between presentation and action resolution.
/// A configured list with no matches must never widen to all alarms.
/datum/tgui_module/atmos_control/proc/alarm_sources(list/levels) as /list /*returns: list(/obj/machinery/alarm)*/
	var/list/result /*: list(/obj/machinery/alarm) */ = list()
	for(var/obj/machinery/alarm/alarm in registry_levels(REGISTRY_AIR_ALARMS, levels))
		if(length(selected_alarm_ids))
			if(!(alarm.alarm_id in selected_alarm_ids))
				continue
		else if(length(monitored_alarms))
			if(!(alarm in monitored_alarms))
				continue
		else if(alarm.alarms_hidden)
			continue
		result += alarm
	return result

/// The alarm button: the alarm's window opens as this console's panel of it (its buttons go to the alarm, past its lock for whoever the console
/// lets in).
/datum/tgui_module/atmos_control/proc/ui_act_alarm(datum/act/op/A, alarm as text) as num
	var/obj/machinery/alarm/panel_alarm = ui_member(alarm, alarm_sources(using_map.get_visible_map_levels(get_z(A.actor))), /obj/machinery/alarm)
	if(!panel_alarm)
		return OP_OK
	rel_set(src, nameof(remote_panel), new /datum/air_alarm_remote(src, panel_alarm))
	remote_panel.tgui_interact(A.actor, parent_ui = SStgui.get_open_ui(A.actor, src))
	return OP_OK

/datum/tgui_module/atmos_control/proc/ui_act_setzlevel(datum/act/op/A, mapZLevel as num) as num
	var/datum/tgui/ui = SStgui.get_open_ui(A.actor, src)
	ui?.set_map_z_level(mapZLevel)
	return TRUE

/datum/tgui_module/atmos_control/ui_assets(mob/user)
	. = ..()
	. += get_asset_datum(/datum/asset/simple/holo_nanomap)

/datum/tgui_module/atmos_control/ui_opening(mob/user, datum/tgui/ui)
	..()
	rel_set(src, nameof(ui_ref), ui)

/datum/tgui_module/atmos_control/ui_watch_data(datum/tgui/ui)
	..()
	ui.watch_data(ui.user, list(MOB_KEY_LOC))

/datum/tgui_module/atmos_control/ui_data(datum/act/eval/A)
	var/list/map_levels /*: list(num) */ = using_map.get_visible_map_levels(get_z(A.actor))
	var/list/data = list("map_levels" = map_levels)
	var/alarms[0]
	for(var/obj/machinery/alarm/alarm in alarm_sources(map_levels))
		alarms[++alarms.len] = list(
			"name" = sanitize(alarm.name),
			"ref"= handle_of(alarm),
			"danger" = max(alarm.danger_level, alarm.alarm_area?.atmosalm),
			"x" = alarm.x,
			"y" = alarm.y,
			"z" = alarm.z)
	data["alarms"] = alarms
	return data

/datum/tgui_module/atmos_control/tgui_close()
	. = ..()
	rel_clear(src, nameof(ui_ref))

/datum/tgui_module/atmos_control/ntos
	ntos = TRUE

/datum/tgui_module/atmos_control/robot
CAPABILITIES(/datum/tgui_module/atmos_control/robot)
	interface("AtmosControl", state = nameof(GLOB.tgui_self_state))
