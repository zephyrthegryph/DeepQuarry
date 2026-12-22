/obj/machinery/computer/atmos_alert
	name = "atmospheric alert computer"
	desc = "Used to access the station's atmospheric sensors."
	icon_keyboard = "atmos_key"
	icon_screen = "alert:0"

/// The console listens to the station's atmosphere alarms once it is placed.
/obj/machinery/computer/atmos_alert/proc/listen_alarms(datum/act/timer/A) as null
	GLOB.atmosphere_alarm.register_alarm(src, TYPE_PROC_REF(/obj/machinery/computer/atmos_alert, alarms_changed))

/// Phase 2: leaves the atmosphere alarm's listeners.
/obj/machinery/computer/atmos_alert/lifecycle_dematerialize()
	. = ..()
	GLOB.atmosphere_alarm.unregister_alarm(src)

/obj/machinery/computer/atmos_alert/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num)
	return proximity_flag

CAPABILITIES(/obj/machinery/computer/atmos_alert)
	configure(light_glow(color = "#e6ffff"))
	after_init(0, then(PROC_REF(listen_alarms)))
	interface("AtmosAlertConsole")
	ui_shape(priority_alarms = list_of(row(name = schema_text(), ref = num())), minor_alarms = list_of(row(name = schema_text(), ref = num())))
	op("clear", ui_act("clear", arg("ref", schema_ref(/datum/alarm))), then(PROC_REF(ui_act_clear)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/atmos_alert)))

/obj/machinery/computer/atmos_alert/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))) */ = list()
	var/list/major_alarms /*: list(list(text = null|num|text)) */ = list()
	var/list/minor_alarms /*: list(list(text = null|num|text)) */ = list()

	for(var/datum/alarm/alarm in GLOB.atmosphere_alarm.major_alarms(get_z(src)))
		major_alarms[++major_alarms.len] = list("name" = sanitize(alarm.alarm_name()), "ref" = handle_of(alarm))

	for(var/datum/alarm/alarm in GLOB.atmosphere_alarm.minor_alarms(get_z(src)))
		minor_alarms[++minor_alarms.len] = list("name" = sanitize(alarm.alarm_name()), "ref" = handle_of(alarm))

	data["priority_alarms"] = major_alarms
	data["minor_alarms"] = minor_alarms

	return data

/// The station's atmosphere alarms changed: the screen shows the worst level, and the console sounds it (again ten seconds later for an alarm).
/obj/machinery/computer/atmos_alert/proc/alarms_changed() as null
	if(!operable())
		return
	var/level = length(GLOB.atmosphere_alarm.major_alarms()) ? 2 : (length(GLOB.atmosphere_alarm.minor_alarms()) ? 1 : 0)
	set_icon_screen(level ? "alert:[level]" : initial(icon_screen))
	switch(level)
		if(2)
			play_sfx(src, SFX_EFFECTS_COMP_ALERT_MAJOR)
			after(src, 10 SECONDS, GLOBAL_PROC_REF(play_sfx), key = "alert_repeat", with = list(src, SFX_EFFECTS_COMP_ALERT_MAJOR))
		if(1)
			play_sfx(src, SFX_EFFECTS_COMP_ALERT_MINOR)
			after(src, 10 SECONDS, GLOBAL_PROC_REF(play_sfx), key = "alert_repeat", with = list(src, SFX_EFFECTS_COMP_ALERT_MINOR))
		else
			play_sfx(src, SFX_EFFECTS_COMP_ALERT_CLEAR)

/// The alarms the window lists: the major and the minor ones this console's level shows.
/obj/machinery/computer/atmos_alert/proc/listed_alarms() as /list /*returns: list(/datum/alarm)*/
	var/list/listed /*: list(/datum/alarm) */ = list()
	listed += GLOB.atmosphere_alarm.major_alarms(get_z(src))
	listed += GLOB.atmosphere_alarm.minor_alarms(get_z(src))
	return listed

/obj/machinery/computer/atmos_alert/proc/ui_act_clear(datum/act/op/A, datum/alarm/alarm) as num
	if(istype(alarm) && (alarm in listed_alarms()))
		for(var/datum/alarm_source/alarm_source in alarm.sources)
			var/obj/machinery/alarm/air_alarm = alarm_source.source
			if(istype(air_alarm))
				// I have to leave a note here:
				// Once upon a time, this called air_alarm.Topic() with a custom topic state
				// in order to perform three lines of code. In other words, pure insanity.
				// Whyyyyyyyyyyyyyyyyyyyyyyy.
				air_alarm.atmos_reset()
	. = TRUE
