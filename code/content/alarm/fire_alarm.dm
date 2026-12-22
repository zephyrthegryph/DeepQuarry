LIFECYCLE_KEEP_UNLESS_FORCED(/datum/alarm_handler/fire)
/datum/alarm_handler/fire
	category = "Fire Alarms"

/datum/alarm_handler/fire/on_alarm_change(datum/alarm/alarm, was_raised as num)
	var/atom/source_atom = alarm.origin()
	if(istype(source_atom, /area))
		var/area/A = source_atom
		if(was_raised)
			A.fire_alert()
		else
			A.fire_reset()
	// Alarm for AR glasses uses
	/*var/atom/source = length(alarm.sources_assoc) ? LAZYACCESS(alarm.sources_assoc, 1) : alarm.alarm_area()
	broadcast_engineering_hud_message("Alarm in [alarm.origin] [was_raised ? "raised!" : "cleared."]", source)*/
	..()
