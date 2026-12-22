// The motion tracker system's API (code/game/objects/items/devices/scanners/motiontracker_service.dm declares the system).
//
//   SSmotiontracker.ping(source, hear_chance)                 anything loud enough to echo: raises movable_motiontracker for every listener
//   SSmotiontracker.queue_echo(root_turf, at_turf, count, client)   a listener queues an echo to draw for one client

/// From /datum/controller/subsystem/motion_tracker/notice() (source_atom,/turf/echo_turf_location)
ACTION(movable_motiontracker, atom/movable/source_, turf/echo_turf_location, FIXED, notice = /datum/notice/movable_motiontracker)

// We get this from anything in the world that would cause a motion tracker ping
// From sounds to motions, to mob attacks. This then sends a signal to anyone listening.
/datum/system/motiontracker/proc/ping(atom/source, hear_chance = 30 as num) as null
	if(hide_all) // No pings, admins turned us off
		return
	var/turf/T = get_turf(source)
	if(!isturf(T)) // ONLY call from turfs
		return
	if(!prob(hear_chance))
		return
	if(hear_chance <= 40)
		T = get_step(T,pick(GLOB.cardinal))
		if(!T) // incase...
			return
	// Echo time, we have a turf
	if(queued_echo_turfs[handle_of(T)]) // Already echoing
		return
	all_pings_round++
	PUBLISH(src, movable_motiontracker, source_ = source, echo_turf_location = T)

// We get this back from anything that handles the signal, and queues up a turf to draw the echo on
// The logic is in the SIGNAL HANDLER for if it does anything at all with the signal instead of assuming
// everything wants effects drawn, for example the motion tracker item just flicks() and doesn't call this.
/datum/system/motiontracker/proc/queue_echo(turf/Rt,turf/At,echo_count = 1 as num,client /*: /client|text */) as null
	if(!Rt || !At || !client)
		return
	var/rfe = handle_of(At)
	if(!queued_echo_turfs[rfe]) // We only care about the final turf, not the root turf for duping
		queued_echo_turfs[rfe] = list(At, Rt, echo_count, list(client))
		all_echos_round++
	else
		var/list/data = queued_echo_turfs[rfe]
		data[4] += list(client)

/// Flips the global hide-and-seek mode (motion echoes hidden or shown); returns the new state.
/datum/system/motiontracker/proc/toggle_hide_all() as num
	hide_all = !hide_all
	return hide_all
