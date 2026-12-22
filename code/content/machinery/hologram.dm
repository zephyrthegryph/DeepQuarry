/* Holograms!
 * Contains:
 *		Holopad
 *		Hologram
 *		Other stuff
 */

/*
Revised. Original based on space ninja hologram code. Which is also mine. /N
How it works:
AI clicks on holopad in camera view. View centers on holopad.
AI clicks again on the holopad to display a hologram. Hologram stays as long as AI is looking at the pad and it (the hologram) is in range of the pad.
AI can use the directional keys to move the hologram around, provided the above conditions are met and the AI in question is the holopad's master.
Only one AI may project from a holopad at any given time.
AI may cancel the hologram at any time by clicking on the holopad once more.

Possible to do for anyone motivated enough:
	Give an AI variable for different hologram icons.
	Itegrate EMP effect to disable the unit.
*/

/*
 * Holopad
 */
#define HOLOPAD_PASSIVE_POWER_USAGE 1
#define HOLOGRAM_POWER_USAGE 2
#define RANGE_BASED 4
#define AREA_BASED 6

#define IS_RANGE_BASED

/obj/machinery/hologram/holopad
	name = "\improper AI holopad"
	desc = "It's a floor-mounted device for projecting holographic images. It is activated remotely."
	icon_state = "holopad0"
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	var/power_per_hologram = 500 as num //per usage per hologram
	use_power = USE_POWER_IDLE
	var/list/mob/living/silicon/ai/masters //Lazy list of AIs that use the holopad (a relation view)
	/// The holograms this pad projects, one per master (owned; each names its AI in `master`).
	var/list/obj/effect/overlay/aiholo/holograms
	COOLDOWN_DECLARE(request_cooldown) //to prevent request spam. ~Carn
	var/holo_range = 5 as num // Change to change how far the AI can move away from the holopad before deactivating.

CAPABILITIES(/obj/machinery/hologram/holopad)
	configure(obj_rules(show_messages = 1))
	configure(uses_power(idle = 5))
	op("holopad_request_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Request AI presence"), asks(/datum/prompt/yes_no, fields = list("title" = "Request AI", "question" = "Would you like to request an AI's presence?", "timeout" = 0), when_proc = PROC_REF(holopad_human_actor)), then(PROC_REF(ai_request_answered)))
	op("holopad_request_hand", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Request AI presence"), asks(/datum/prompt/yes_no, fields = list("title" = "Request AI", "question" = "Would you like to request an AI's presence?", "timeout" = 0), when_proc = PROC_REF(holopad_human_actor)), then(PROC_REF(ai_request_answered)))
	op("holopad_project", remote(), priority(OP_PRIORITY_DEFAULT - 1), label("Project"), then(PROC_REF(holopad_silicon_use)))
	started_work(step = PROC_REF(work_step))
	ref_many(nameof(masters))
	owns_many(nameof(holograms), /obj/effect/overlay/aiholo)
	display_disconnect_op()
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/holopad)))

/obj/machinery/hologram/holopad/proc/ai_request_answered(datum/act/op/A) as null
	if(!A.answer || !A.answer.value)
		return
	var/mob/living/carbon/human/user = A.actor
	if(COOLDOWN_FINISHED(src, request_cooldown)) //don't spam the AI with requests you jerk!
		COOLDOWN_START(src, request_cooldown, 20 SECONDS)
		to_chat(user, span_notice("You request an AI's presence."))
		var/area/area = get_area(src)
		for(var/mob/living/silicon/ai/AI in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
			if(!AI.client)	continue
			to_chat(AI, span_info("Your presence is requested at <a href='byond://?src=[REF(AI)];jumptoholopad=[REF(src)]'>\the [area]</a>."))
	else
		to_chat(user, span_notice("A request for AI presence was already sent recently."))

/// Old attack_ai: the AI moves its eye here, then makes or clears its hologram. Nothing for cyborgs.
/obj/machinery/hologram/holopad/proc/holopad_silicon_use(datum/act/op/A) as num
	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living/silicon/ai))
		return OP_OK
	var/mob/living/silicon/ai/user = acting_mob
	/*There are pretty much only three ways to interact here.
	I don't need to check for client since they're clicking on an object.
	This may change in the future but for now will suffice.*/
	var/mob/observer/eye/eyeobj = user?.active_eye()
	if(eyeobj?.loc != src.loc)//Set client eye on the object if it's not already.
		eyeobj?.setLoc(get_turf(src))
	else if(!hologram_of(user))//If there is no hologram, possibly make one.
		activate_holo(user)
	else//If there is a hologram, remove it.
		clear_holo(user)
	return OP_OK

/// The hologram this pad projects for `user`, or null. (Replaces LAZYACCESS(masters, user): masters
/// is now a plain list of AIs, and the pad owns the holograms.)
/obj/machinery/hologram/holopad/proc/hologram_of(mob/living/silicon/ai/user) as /obj/effect/overlay/aiholo
	if(!user)
		return null
	for(var/obj/effect/overlay/aiholo/H as anything in holograms)
		if(H.master == user)
			return H
	return null

/obj/machinery/hologram/holopad/proc/activate_holo(mob/living/silicon/ai/user) as null
	var/mob/observer/eye/eyeobj = user?.active_eye()
	if(!power_lost() && eyeobj?.loc == src.loc)//If the projector has power and client eye is on it
		if(user.holo)
			to_chat(user, span_danger("ERROR:") + " Image feed in progress.", type = MESSAGE_TYPE_WARNING)
			return
		create_holo(user)//Create one.
		visible_message("A holographic image of [user] flicks to life right before your eyes!")
	else
		to_chat(user, span_danger("ERROR:") + " Unable to project hologram.", type = MESSAGE_TYPE_WARNING)
	return

/*This is the proc for special two-way communication between AI and holopad/people talking near holopad.
For the other part of the code, check silicon say.dm. Particularly robot talk.*/
/obj/machinery/hologram/holopad/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	if(M && LAZYLEN(masters))
		for(var/mob/living/silicon/ai/master in masters)
			if(hologram_of(master) && M != master)
				master.relay_speech(M, message_pieces, verb)

/obj/machinery/hologram/holopad/see_emote(mob/living/M, text as text)
	if(M)
		for(var/mob/living/silicon/ai/master in masters)
			var/rendered = span_game(span_say(span_italics("Holopad received, " + span_message("[text]"))))
			//The lack of name_used is needed, because message already contains a name.  This is needed for simple mobs to emote properly.
			master.show_message(rendered, 2)
	return

/obj/machinery/hologram/holopad/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)
	for(var/mob/living/silicon/ai/master in masters)
		var/rendered = span_game(span_say(span_italics("Holopad received, " + span_message("[msg]"))))
		master.show_message(rendered, type, chat_type = chat_type)
	return


/obj/machinery/hologram/holopad/proc/create_holo(mob/living/silicon/ai/A, turf/T = loc) as num
	var/obj/effect/overlay/aiholo/hologram = new(T) // Spawn a blank effect at the location. // to specific type for adding vars
	rel_set(hologram, nameof(hologram.master), A) // So you can reference the master AI from in the hologram procs
	hologram.set_icon(A.holo_icon)
	hologram.set_pixel_x(16 - round(A.holo_icon.Width() / 2)) // centers the hologram on the tile
	// hologram.mouse_opacity = 0//So you can't click on it. // Removal
	hologram.set_layer(FLY_LAYER)//Above all the other objects/mobs. Or the vast majority of them.
	hologram.set_anchored(TRUE) //So space wind cannot drag it.
	hologram.name = "[A.name] (Hologram)"//If someone decides to right click.

	if(!isnull(color))
		hologram.set_color(color)
	else
		hologram.set_color(A.holo_color)

	if(hologram.color)	//hologram lighting
		set_glow(hologram, GLOW(2, 1, hologram.color))
	else
		set_glow(hologram, GLOW(2, null, null))

	for(var/obj/belly/B as anything in A.vore_organs)
		B.forceMove(hologram)

	rel_add(src, nameof(holograms), hologram)
	rel_add(src, nameof(masters), A)
	set_glow(src, GLOW(2, null, null))			//pad lighting
	set_icon_state("holopad1")
	flick("holopadload", src)
	rel_set(A, nameof(A.holo), src)
	if(LAZYLEN(masters))
		work_start(src)

	// Let the AI experience area ambiences too
	var/area/ar = get_area(hologram.loc)
	ar?.play_ambience(A, initial = TRUE)
	return 1

/obj/machinery/hologram/holopad/proc/clear_holo(mob/living/silicon/ai/user) as num
	if(user.holo == src)
		rel_clear(user, nameof(user.holo))
	var/obj/effect/overlay/aiholo/old_holo = hologram_of(user)
	if(old_holo)
		rel_remove(src, nameof(holograms), old_holo)//Get rid of user's hologram
	rel_remove(src, nameof(masters), user) //Discard AI from the list of those who use holopad
	if(!LAZYLEN(masters))//If no users left
		set_glow(src, GLOW(0, null, null))			//pad lighting (hologram lighting will be handled automatically since its owner was deleted)
		set_icon_state("holopad0")
	return 1

/obj/machinery/hologram/holopad/proc/work_step(datum/act/timer/A) as num
	for (var/mob/living/silicon/ai/master in masters)
		var/active_ai = (master && !master.stat && master.client && master?.active_eye())//If there is an AI attached, it's not incapacitated, it has a client, and the client eye is centered on the projector.
		if((power_lost()) || !active_ai)
			clear_holo(master)
			continue

		use_power(power_per_hologram)
	if(!LAZYLEN(masters))
		return PROCESS_KILL

/obj/machinery/hologram/holopad/proc/move_hologram(mob/living/silicon/ai/user) as num
	if(hologram_of(user))
		var/obj/effect/overlay/aiholo/H = hologram_of(user)
		var/mob/observer/eye/eyeobj = user?.active_eye()
		walk_towards(H, eyeobj)
		//Hologram left the screen (got stuck on a wall or something)
		if(exterior_dist(H, eyeobj) > world.view)
			clear_holo(user)
		#ifdef IS_RANGE_BASED
		if((exterior_dist(H, src) > holo_range))
			clear_holo(user)
		#else
		var/area/holopad_area = get_area(src)
		var/area/hologram_area = get_area(H)

		if(!(hologram_area in holopad_area))
			clear_holo(user)
		#endif

	return 1

/*
 * Hologram
 */

/obj/machinery/hologram
	icon = 'icons/obj/stationobjs.dmi'
	anchored = TRUE
	use_power = USE_POWER_IDLE

CAPABILITIES(/obj/machinery/hologram)
	configure(uses_power(idle = 5, active = 100))

//Destruction procs.
// its AI masters' holograms are cleared.
/obj/machinery/hologram/holopad/on_destroy(force as num)
	for (var/mob/living/silicon/ai/master in masters)
		clear_holo(master)
	..()

/*
 * Other Stuff: Is this even used?
 */
/obj/machinery/hologram/projector
	name = "hologram projector"
	desc = "It makes a hologram appear...with magnets or something..."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "hologram0"

#undef RANGE_BASED
#undef AREA_BASED
#undef HOLOPAD_PASSIVE_POWER_USAGE
#undef HOLOGRAM_POWER_USAGE
#undef IS_RANGE_BASED


/obj/machinery/hologram/holopad/proc/holopad_human_actor(datum/act/op/A) as num
	return istype(A.actor, /mob/living/carbon/human)
