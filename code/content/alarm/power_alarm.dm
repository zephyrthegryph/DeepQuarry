LIFECYCLE_KEEP_UNLESS_FORCED(/datum/alarm_handler/power)
/datum/alarm_handler/power
	category = "Power Alarms"

/datum/alarm_handler/power/on_alarm_change(datum/alarm/alarm, was_raised as num)
	var/atom/source_atom = alarm.origin()
	if(istype(source_atom, /area))
		var/area/A = source_atom
		A.power_alert(was_raised)
	..()

/area/proc/power_alert(alarming as num) as null
