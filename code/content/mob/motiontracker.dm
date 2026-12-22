/mob/proc/has_motiontracking() as num // USE THIS
	return STATE_GET(src, motion_track, is_motion_tracking)

// Subscribing and unsubscribingto the motion tracker subsystem
/mob/proc/motiontracker_subscribe() as null
	if(!STATE_GET(src, motion_track, is_motion_tracking))
		STATE_SET(src, motion_track, is_motion_tracking, TRUE)
		STATE_SET(src, motion_track, wants_to_see_motion_echos, TRUE)
		global.observe(SSmotiontracker, /datum/notice/movable_motiontracker, src, then(PROC_REF(handle_motion_tracking)))
		grant(src, granted_verb(/mob/proc/toggle_motion_echo_vis), src)

/mob/proc/motiontracker_unsubscribe(destroying = FALSE as num) as null
	if(STATE_GET(src, motion_track, is_motion_tracking))
		STATE_SET(src, motion_track, is_motion_tracking, FALSE)
		unobserve(SSmotiontracker, /datum/notice/movable_motiontracker, src)
		revoke(src, granted_verb(/mob/proc/toggle_motion_echo_vis), src)

/mob/living/carbon/human/motiontracker_unsubscribe(destroying = FALSE as num)
	// Block unsub if our species has vibration senses
	if(!destroying && species?.has_vibration_sense)
		return
	. = ..()

// For /datum/notice/movable_motiontracker
/mob/proc/handle_motion_tracking(datum/notice/movable_motiontracker/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	var/datum/notice/movable_motiontracker/event = A
	// The event carries the moving atom itself (emitted synchronously, never stored).
	var/atom/echo_source = event.source_
	var/turf/T = event.echo_turf_location
	if(!client || !STATE_GET(src, motion_track, wants_to_see_motion_echos) || stat || is_deaf())
		return
	if(!isatom(echo_source) || get_dist(src,echo_source) > motiontracker_max_range() || src.z != echo_source.z)
		return
	// Blind characters see all pings around them. Otherwise remove the closest, or any we can see. Pings behind walls or in the dark are always visible
	if(!is_blind() && (get_dist(src,echo_source) < motiontracker_min_range() || (T.get_lumcount() >= 0.20 && can_see(src, T, 7)) ))
		return
	var/echos = 1
	if(prob(30))
		echos = rand(1,3)
	SSmotiontracker.queue_echo(get_turf(src),T,echos,client)

/mob/proc/toggle_motion_echo_vis() as null
	set name = "Toggle Vibration Senses"
	set desc = "Toggle the visibility of pings revealed by vibration senses or motion trackers."

	STATE_SET(src, motion_track, wants_to_see_motion_echos, !STATE_GET(src, motion_track, wants_to_see_motion_echos))
	to_chat(src,"You will [STATE_GET(src, motion_track, wants_to_see_motion_echos) ? "now" : "no longer"] see echos")
