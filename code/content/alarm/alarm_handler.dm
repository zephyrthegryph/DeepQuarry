#define ALARM_RAISED 1
#define ALARM_CLEARED 0

/datum/alarm_handler
	var/category = "" as text
	/// Every active alarm (owned), kept sorted. alarm_for() finds one by origin.
	var/list/datum/alarm/alarms
	var/list/listeners /* handle_text() of each object interested in alarm changes -> its /datum/alarm_listener. */ //: list(text = /datum)

CAPABILITIES(/datum/alarm_handler)
	owns_many(nameof(alarms))
	owns_many(nameof(listeners), /datum/alarm_listener)
	every(2 SECONDS, then(PROC_REF(expire_step)), when = nameof(expiring))

/// TRUE while any alarm is up (a raised alarm sets it); with none left it parks.
/datum/alarm_handler/var/tmp/expiring = FALSE as num

/// FALSE while a raised alarm has not been put in name order yet. Sorting is paid by the reader that needs the order (visible_alarms()), not by
/// every raise: a brownout raises one alarm per APC (hundreds), and each used to sort and rewrite the whole list (about 40 ms an APC at 300 alarms).
/datum/alarm_handler/var/tmp/alarms_in_order = TRUE as num

/// Expires alarms every 2 s while any is up (a raised alarm starts it); with none left it parks.
/datum/alarm_handler/proc/expire_step(datum/act/tick) as null
	for(var/datum/alarm/A in alarms)
		A.alarm_tick()
		check_alarm_cleared(A)
	if(!length(alarms))
		set_expiring(FALSE)


/datum/alarm_handler/proc/triggerAlarm(atom/origin, atom/source, duration = 0 as num, severity = 1 as num, hidden = 0 as num) as num
	var/new_alarm
	//Proper origin and source mandatory
	if(!(origin && source))
		return
	origin = origin.get_alarm_origin()

	new_alarm = 0
	//see if there is already an alarm of this origin
	var/datum/alarm/existing = alarm_for(origin)
	if(existing)
		existing.set_source_data(source, duration, severity, hidden)
	else
		existing = new/datum/alarm(origin, source, duration, severity, hidden)
		new_alarm = 1
		rel_add(src, nameof(alarms), existing)

	set_expiring(TRUE)
	if(new_alarm)
		alarms_in_order = FALSE
		on_alarm_change(existing, ALARM_RAISED)

	return new_alarm

/datum/alarm_handler/proc/clearAlarm(atom/origin, source) as num
	//Proper origin and source mandatory
	if(!(origin && source))
		return
	origin = origin.get_alarm_origin()

	var/datum/alarm/existing = alarm_for(origin)
	if(existing)
		existing.clear(source)
		return check_alarm_cleared(existing)

/// The active alarm raised for `origin`, or null.
/datum/alarm_handler/proc/alarm_for(atom/origin) as /datum/alarm
	for(var/datum/alarm/alarm as anything in alarms)
		if(alarm.origin == origin)
			return alarm
	return null

/// An atom being destroyed stops sourcing alarms and leaves the cached camera lists. (An
/// alarm's `origin` is a relation view: it clears by itself.)
/datum/alarm_handler/proc/release_atom(atom/departing) as null
	if(!departing)
		return
	var/list/datum/alarm/check_alarms = alarms?.Copy()
	for(var/datum/alarm/alarm as anything in check_alarms)
		alarm.clear(departing)
		if(alarm.cameras)
			alarm.cameras -= departing
		check_alarm_cleared(alarm)

/datum/alarm_handler/proc/major_alarms(z as num) as /list /*returns: list(/datum/alarm)*/
	return visible_alarms(z)

/datum/alarm_handler/proc/has_major_alarms(z as num) as num
	if(!LAZYLEN(alarms))
		return 0

	return LAZYLEN(major_alarms(z))

/datum/alarm_handler/proc/minor_alarms(z as num) as /list /*returns: list(/datum/alarm)*/
	return visible_alarms(z)

/datum/alarm_handler/proc/check_alarm_cleared(datum/alarm/alarm) as num
	if ((alarm.end_time && ELAPSED(alarm, end_time, CLOCK_WORLD) > 0) || !length(alarm.sources))
		on_alarm_change(alarm, ALARM_CLEARED)
		rel_remove(src, nameof(alarms), alarm) // destroys it
		return 1
	return 0

/datum/alarm_handler/proc/on_alarm_change(datum/alarm/alarm, was_raised as num) as null
	for(var/obj/machinery/camera/C in alarm.cameras())
		if(was_raised && !alarm.hidden)
			C.add_network(category)
		else
			C.remove_network(category)
	notify_listeners(alarm, was_raised)

#undef ALARM_RAISED
#undef ALARM_CLEARED

/datum/alarm_handler/proc/get_alarm_severity_for_origin(atom/origin) as num
	if(!origin)
		return

	origin = origin.get_alarm_origin()
	var/datum/alarm/existing = alarm_for(origin)
	if(!existing)
		return

	return existing.max_severity()

/atom/proc/get_alarm_origin() as /atom
	return src

/turf/get_alarm_origin()
	return get_area(src)

/datum/alarm_handler/proc/register_alarm(object /*: /mob/living/silicon|/obj/machinery/computer/atmos_alert|/obj/machinery/computer/station_alert */, procName /*: /proc|text */) as null
	PROC_SLOT(procName)
	var/h = handle_of(object)
	if(!h)
		return
	rel_add(src, nameof(listeners), new /datum/alarm_listener(h, procName), handle_text(h))

/datum/alarm_handler/proc/unregister_alarm(object /*: /mob/living/silicon|/obj/machinery/computer/atmos_alert|/obj/machinery/computer/station_alert */) as null
	var/h = handle_of(object)
	if(h)
		rel_remove(src, nameof(listeners), listeners?[handle_text(h)])

/datum/alarm_handler/proc/notify_listeners(alarm /*: /datum/alarm */, was_raised as num) as null
	for(var/key in listeners?.Copy())
		var/datum/alarm_listener/row = listeners[key]
		var/datum/listener = handle_get(row.listener_h)
		if(listener && !QDELETED(listener))
			PLANNED_CALL(listener, row.proc_name)(src, alarm, was_raised)

/// One alarm listener (register_alarm()): the object's handle (handle_of()) and its proc (`proc_name`, a proc-ref slot field).
/datum/alarm_listener
	var/listener_h //: num|text|null
	var/proc_name //: text|null

/datum/alarm_listener/New(listener_h as num|text, proc_name as text)
	PROC_SLOT(proc_name)
	src.listener_h = listener_h
	src.proc_name = proc_name

/datum/alarm_handler/proc/visible_alarms(z as num) as /list /*returns: list(/datum/alarm)*/
	if(!LAZYLEN(alarms))
		return list()

	if(!alarms_in_order)
		alarms_in_order = TRUE
		if(length(alarms) > 1)
			rel_set(src, nameof(alarms), dd_sortedObjectList(alarms))
	var/list/map_levels = using_map.get_map_levels(z)

	var/list/visible_alarms /*: list(/datum/alarm) */ = new()
	for(var/datum/alarm/A in alarms)
		if(A.hidden || (z && !(A.origin()?.z in map_levels)))
			continue
		visible_alarms.Add(A)
	return visible_alarms

