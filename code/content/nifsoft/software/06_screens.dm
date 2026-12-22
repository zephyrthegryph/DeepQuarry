/datum/nifsoft/crewmonitor
	name = "Crew Monitor"
	desc = "A link to the local crew monitor sensors. Useful for finding people in trouble."
	list_pos = NIF_MEDMONITOR
	access = ACCESS_MEDICAL
	cost = 625
	p_drain = 0.025
	var/datum/tgui_module/crew_monitor/nif/arscreen

CAPABILITIES(/datum/nifsoft/crewmonitor)
	owns_one(nameof(arscreen), /datum/tgui_module/crew_monitor/nif)

/datum/nifsoft/crewmonitor/New()
	..()
	rel_set(src, nameof(arscreen), new /datum/tgui_module/crew_monitor/nif(nif()))


/datum/nifsoft/crewmonitor/activate()
	if((. = ..()))
		arscreen.tgui_interact(nif().human)
		return TRUE

/datum/nifsoft/crewmonitor/deactivate(force = FALSE as num)
	if((. = ..()))
		return TRUE

/datum/nifsoft/crewmonitor/stat_text()
	return "Show Monitor"

/datum/nifsoft/alarmmonitor
	name = "Alarm Monitor"
	desc = "A link to the local alarm monitors. Useful for detecting alarms in a pinch."
	list_pos = NIF_ENGMONITOR
	access = ACCESS_ENGINE
	cost = 625
	p_drain = 0.025
	var/datum/tgui_module/alarm_monitor/engineering/nif/tgarscreen

CAPABILITIES(/datum/nifsoft/alarmmonitor)
	owns_one(nameof(tgarscreen), /datum/tgui_module/alarm_monitor/engineering/nif)

/datum/nifsoft/alarmmonitor/New()
	..()
	rel_set(src, nameof(tgarscreen), new /datum/tgui_module/alarm_monitor/engineering/nif(nif()))


/datum/nifsoft/alarmmonitor/activate()
	if((. = ..()))
		tgarscreen.tgui_interact(nif().human)
		return TRUE

/datum/nifsoft/alarmmonitor/deactivate(force = FALSE as num)
	if((. = ..()))
		return TRUE

/datum/nifsoft/alarmmonitor/stat_text()
	return "Show Monitor"
