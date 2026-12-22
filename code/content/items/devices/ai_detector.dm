#define PROXIMITY_OFF_CAMERANET		"_no_camera"
#define PROXIMITY_NONE				""
#define PROXIMITY_NEAR				"_yellow"
#define PROXIMITY_ON_SCREEN			"_red"
#define PROXIMITY_TRACKING			"_tracking"
#define PROXIMITY_TRACKING_FAIL		"_tracking_fail"

// This is another syndie-multitool, except this one detects when the AI and/or Security is peeping on the holder.

/obj/item/multitool/ai_detector
	var/range_alert = 7 as num			// Will turn red if the AI can observe its holder.
	var/range_warning = 14 as num		// Will turn yellow if the AI's eye is near the holder.
	var/detect_state = PROXIMITY_NONE as text

/// TRUE while it is carried by a mob: the slow sensing step runs only then.
/obj/item/multitool/ai_detector/var/tmp/sensing = FALSE as num

CAPABILITIES(/obj/item/multitool/ai_detector)
	configure(atom_rules(description_antag = "Functions as a normal multitool with one added benefit.<br>\
	This will change colors and make sounds (that only you can hear) during various events.<br>\
	BLUE: You are outside of camera range.<br>\
	GREEN: You are inside of camera range.<br>\
	RED: You are currently being watched by the AI.<br>\
	FLASHING RED AND ORANGE: You are currently being TRACKED by the AI.<br>\
	FLASHING ORANGE AND BLUE: The AI has attempted to track you but has failed to do so due to being outside camera range."))
	every(2 SECONDS, then(PROC_REF(sense_step)), when = nameof(sensing))
	derives(nameof(range_alert), PROC_REF(view_range))
	derives(nameof(range_warning), PROC_REF(near_range))

/// It turns red within the AI's view (derives(), at init: world.view hardly ever changes, but why not be futureproof anyways?).
/obj/item/multitool/ai_detector/proc/view_range() as num|text
	return world.view

/// And yellow within twice that, when the AI's eye is near.
/obj/item/multitool/ai_detector/proc/near_range() as num
	return world.view * 2

/obj/item/multitool/ai_detector/proc/sense_step(datum/act/A) as null
	if(!ismob(loc))
		set_sensing(FALSE)
		return
	var/old_detect_state = detect_state
	var/new_detect_state = detect_ai()
	set_detect_state(new_detect_state)
	update_warning(old_detect_state, new_detect_state)

// This also detects security using cameras.
/obj/item/multitool/ai_detector/proc/detect_ai() as text
	var/mob/living/carrier = isliving(loc) ? loc : null

	// First, let's check if any AIs are actively tracking them.
	for(var/mob/living/silicon/ai/AI in REGISTRY_MEMBERS(REGISTRY_SILICONS))
		if(carrier && AI.cameraFollow == carrier)
			if(!carrier.tracking_status()) // Successful tracking returns a 0, so we need to invert it.
				return PROXIMITY_TRACKING
			else
				return PROXIMITY_TRACKING_FAIL

	// If there's no turf then cameras won't do anything anyways.
	var/turf/T = get_turf(src)
	if(!T)
		return PROXIMITY_OFF_CAMERANET

	// Now for the somewhat harder AI GLOB.cameranet checks.

	// Check if we are even on the GLOB.cameranet.
	if(!GLOB.cameranet.checkVis(T))
		return PROXIMITY_OFF_CAMERANET

	var/datum/chunk/chunk = GLOB.cameranet.getChunk(T.x, T.y, T.z)
	if(!chunk)
		return PROXIMITY_OFF_CAMERANET

	// Check if the AI eye is able to see us, or if it's almost able to.
	if(length(chunk.seenby))
		for(var/mob/observer/eye/aiEye/A in chunk.seenby)
			var/turf/detect_turf = get_turf(A)
			if(exterior_dist(T, detect_turf) <= range_alert)
				return PROXIMITY_ON_SCREEN
			if(exterior_dist(T, detect_turf) <= range_warning)
				return PROXIMITY_NEAR

	// If we reach this point, AI or sec isn't near us.
	return PROXIMITY_NONE

/obj/item/multitool/ai_detector/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][detect_state]")

/obj/item/multitool/ai_detector/proc/update_warning(old_state as text, new_state as text) as null
	var/mob/living/carrier = isliving(loc) ? loc : null

	// Now to warn our holder, if the state changes.
	if(!carrier)
		return

	if(new_state != old_state)
		switch(new_state)
			if(PROXIMITY_OFF_CAMERANET)
				to_chat(carrier, span_notice("[icon2html(src, carrier.client)] Now outside of camera network."))
				carrier << 'sound/machines/defib_failed.ogg'
			if(PROXIMITY_NONE)
				to_chat(carrier, span_notice("[icon2html(src, carrier.client)] Now within camera network, AI and cameras unfocused."))
				carrier << 'sound/machines/defib_safetyOff.ogg'
			if(PROXIMITY_NEAR)
				to_chat(carrier, span_warning("[icon2html(src, carrier.client)] Warning: AI focus at nearby location."))
				carrier << 'sound/machines/defib_SafetyOn.ogg'
			if(PROXIMITY_ON_SCREEN)
				to_chat(carrier, span_danger(span_large("[icon2html(src, carrier.client)] Alert: AI or camera focused at current location!")), type = MESSAGE_TYPE_WARNING)
				carrier <<'sound/machines/defib_ready.ogg'
			if(PROXIMITY_TRACKING)
				to_chat(carrier, span_danger(span_large("[icon2html(src, carrier.client)] Danger: AI is actively tracking you!")), type = MESSAGE_TYPE_WARNING)
				carrier << 'sound/machines/defib_success.ogg'
			if(PROXIMITY_TRACKING_FAIL)
				to_chat(carrier, span_danger(span_large("[icon2html(src, carrier.client)] Danger: AI is attempting to actively track you, but you are outside of the camera network!")), type = MESSAGE_TYPE_WARNING)
				carrier <<'sound/machines/defib_ready.ogg'

#undef PROXIMITY_OFF_CAMERANET
#undef PROXIMITY_NONE
#undef PROXIMITY_NEAR
#undef PROXIMITY_ON_SCREEN
#undef PROXIMITY_TRACKING
#undef PROXIMITY_TRACKING_FAIL

/// Senses while carried (picking it up starts it); set down, it sleeps.
/obj/item/multitool/ai_detector/equipped(mob/user, slot as text)
	. = ..()
	set_sensing(TRUE)
