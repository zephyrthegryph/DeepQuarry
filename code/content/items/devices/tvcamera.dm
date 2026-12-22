/obj/item/tvcamera
	name = "press camera drone"
	desc = "A Ward-Takahashi EyeBuddy media streaming hovercam. Weapon of choice for war correspondents and reality show cameramen."
	icon = 'icons/obj/device.dmi'
	icon_state = "camcorder"
	item_state = "camcorder"
	w_class = ITEMSIZE_LARGE
	var/channel = "NCS Northern Star News Feed" as text
	var/obj/machinery/camera/network/thunder/camera
	var/obj/item/radio/radio
	var/showing_name as text|null
	/// The camera streams: what the drone shows (its camera's status, which publishes nothing, mirrored here when it is toggled).
	var/streaming = FALSE as num

/// Relation view: the atom being broadcast; the feed follows it while set.
/obj/item/tvcamera/var/atom/showing
CAPABILITIES(/obj/item/tvcamera)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	ref_one(nameof(showing))
	every(2 SECONDS, then(PROC_REF(tvcamera_step)), when = nameof(showing))
	owns_one(nameof(camera), starts = /obj/machinery/camera/network/thunder, starts_set = list("c_tag" = holder_var(nameof(channel)), "status" = FALSE))
	owns_one(nameof(radio), starts = /obj/item/radio, starts_set = list("listening" = FALSE, "frequency" = ENT_FREQ, "icon" = holder_var(nameof(icon)), "icon_state" = holder_var(nameof(icon_state))))
	op("toggle_video", ui_act(), then(PROC_REF(ui_act_toggle_video)))
	op("toggle_audio", ui_act(), then(PROC_REF(ui_act_toggle_audio)))
	op("self", in_hand(), then(PROC_REF(interaction_self)))
	interface("EyeBuddy", title = "Eye Buddy", state = nameof(GLOB.tgui_default_state))
	ui_shape(channel = schema_text(), video_on = bool(), audio_on = bool(), showing_name = nullable(schema_text()), frequency = schema_text())
	op("set_channel", ui_act("set_channel"), then(PROC_REF(ui_act_set_channel)))

DECLARE_REGISTRY(/obj/item/tvcamera, REGISTRY_LISTENING_OBJECTS)

/obj/item/tvcamera/examine()
	. = ..()
	. += "Video feed is [camera.status ? "on" : "off"]"
	. += "Audio feed is [radio.broadcasting ? "on" : "off"]"


/obj/item/tvcamera/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	radio.hear_talk(M, message_pieces, verb)
	. = ..()


/obj/item/tvcamera/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	user.set_machine(src)
	show_ui(user)
	return OP_OK

// show_ui body moved to code/modules/tvcamera_panel.dm (structured TGUI).

/obj/item/tvcamera/proc/channel_named(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/user = A.request.answerer
	var/nc = text_or_null(A.answer.value)
	if(nc)
		set_channel(nc)
		camera.c_tag = channel
		to_chat(user, span_notice("New channel name - '[channel]' is set"))


/obj/item/tvcamera/proc/show_tvs(atom/thing) as null
	if(showing)
		hide_tvs()

	rel_set(src, nameof(showing), thing)
	set_showing_name("[thing]")
	for(var/obj/machinery/computer/security/telescreen/entertainment/ES as anything in REGISTRY_MEMBERS(REGISTRY_ENTERTAINMENT_SCREENS))
		ES.show_thing(thing, src)

/obj/item/tvcamera/on_destroy(force as num)
	if(streaming || showing)
		hide_tvs()
	return ..()

/obj/item/tvcamera/proc/hide_tvs() as null
	for(var/obj/machinery/computer/security/telescreen/entertainment/ES as anything in REGISTRY_MEMBERS(REGISTRY_ENTERTAINMENT_SCREENS))
		ES.maybe_stop_showing(src)
	rel_clear(src, nameof(showing))
	set_showing_name(null)

/obj/item/tvcamera/Moved(atom/old_loc, direction as num, forced = FALSE as num, movetime as num)
	. = ..()
	if(camera?.status && loc != old_loc)
		show_tvs(loc)

/obj/item/tvcamera/afterattack(atom/target, mob/user, proximity_flag as num, click_parameters as text)
	. = ..()
	if(!camera)
		return
	if(camera.status && !isturf(target))
		show_tvs(target)
		act_message(user, src, MSG_SELF(span_info("You aim %T% at [target].")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " aims %T% at [target].")))
		if(user.check_current_machine(src))
			show_ui(user) // refresh the UI

/obj/item/tvcamera/proc/tvcamera_step(datum/act/timer/timer) as null
	var/atom/A = showing
	if(!A || QDELETED(A) || get_dist(get_turf(src), get_turf(A)) > 0)
		show_tvs(loc)
		update_feed()

/// The look: lit while it streams; the hand or belt that carries it watches its look and redraws with it.
/obj/item/tvcamera/draw(datum/look/look)
	..()
	look.state(streaming ? "camcorder_on" : "camcorder")
	look.held_state(streaming ? "camcorder_on" : "camcorder")

/obj/item/tvcamera/proc/update_feed() as null
	if(camera.status)
		PUBLISH(camera, movable_attempted_move, old_loc = null, new_loc = null)

// Bodycam
// Security Bodycam

/obj/item/clothing/accessory/bodycam
	name = "Body Camera"
	desc = "A small body camera for security personnel. It can be attached to your uniform! Use in hand to configure."
	icon_state = "eshield"
	item_state = "eshield"
	w_class = ITEMSIZE_COST_TINY
	appearance_flags = RESET_COLOR
	icon = 'icons/obj/weapons.dmi'
	var/channel = "Default Bodycamera Feed" as text
	var/obj/machinery/camera/network/bodycamera/bcamera
	var/obj/item/radio/bradio
	var/showing_name as text|null
	special_handling = TRUE

/// Relation view: the atom being broadcast; the feed follows it while set.
/obj/item/clothing/accessory/bodycam/var/atom/showing

CAPABILITIES(/obj/item/clothing/accessory/bodycam)
	configure(item_worn(slots = ACCESSORY_SLOT_DECOR))
	every(2 SECONDS, then(PROC_REF(bodycam_step)), when = nameof(showing))
	owns_one(nameof(bcamera), starts = /obj/machinery/camera/network/bodycamera, starts_set = list("c_tag" = holder_var(nameof(channel)), "status" = FALSE))
	owns_one(nameof(bradio), starts = /obj/item/radio, starts_set = list("listening" = FALSE, "frequency" = BDCM_FREQ, "icon" = holder_var(nameof(icon)), "icon_state" = holder_var(nameof(icon_state))))
	op("toggle_video", ui_act(), then(PROC_REF(ui_act_toggle_video)))
	op("toggle_audio", ui_act(), then(PROC_REF(ui_act_toggle_audio)))
	interface("EyeBuddy", title = "Eye Buddy", state = nameof(GLOB.tgui_default_state))
	ui_shape(channel = schema_text(), video_on = bool(), audio_on = bool(), showing_name = nullable(schema_text()), frequency = schema_text())
	op("set_channel", ui_act("set_channel"), then(PROC_REF(ui_act_set_channel)))
	ref_one(nameof(showing), /atom)

DECLARE_REGISTRY(/obj/item/clothing/accessory/bodycam, REGISTRY_LISTENING_OBJECTS)

/obj/item/clothing/accessory/bodycam/examine()
	. = ..()
	. += "Video feed is [bcamera.status ? "on" : "off"]"
	. += "Audio feed is [bradio.broadcasting ? "on" : "off"]"


/obj/item/clothing/accessory/bodycam/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	bradio.hear_talk(M, message_pieces, verb)
	. = ..()

/obj/item/clothing/accessory/bodycam/proc/configure_bodycam(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	show_bodycam_ui(user)
	return OP_OK

// show_bodycam_ui body moved to code/modules/tvcamera_panel.dm (structured TGUI).

/obj/item/clothing/accessory/bodycam/proc/channel_named(datum/act/request/A) as null
	if(!A.answer)
		return
	var/mob/user = A.request.answerer
	var/nc = sanitize(A.answer.value, MAX_NAME_LEN)
	if(nc)
		set_channel(nc)
		bcamera.c_tag = channel
		to_chat(user, span_notice("New channel name - '[channel]' is set"))


/obj/item/clothing/accessory/bodycam/proc/show_bodycamera_tvs(atom/thing) as null
	if(showing)
		hide_bodycamera_tvs(showing)

	rel_set(src, nameof(showing), thing)
	set_showing_name("[thing]")
	for(var/obj/machinery/computer/security/telescreen/bodycamera/ES as anything in REGISTRY_MEMBERS(REGISTRY_BODYCAMERA_SCREENS))
		ES.show_thing(thing, src)

/obj/item/clothing/accessory/bodycam/proc/hide_bodycamera_tvs() as null
	if(!showing)
		return
	for(var/obj/machinery/computer/security/telescreen/bodycamera/ES as anything in REGISTRY_MEMBERS(REGISTRY_BODYCAMERA_SCREENS))
		ES.maybe_stop_showing(showing)
	rel_clear(src, nameof(showing))
	set_showing_name(null)

/obj/item/clothing/accessory/bodycam/Moved(atom/old_loc, direction as num, forced = FALSE as num, movetime as num)
	. = ..()
	if(bcamera.status && loc != old_loc)
		show_bodycamera_tvs(loc)

/obj/item/clothing/accessory/bodycam/proc/bodycam_step(datum/act/timer/timer) as null
	var/atom/A = showing
	if(!A || QDELETED(A))
		show_bodycamera_tvs(loc)

	if(get_dist(get_turf(src), get_turf(A)) > 0) // No realtime updates
		update_feed()

/obj/item/clothing/accessory/bodycam/proc/update_feed() as null
	if(bcamera.status)
		PUBLISH(bcamera, movable_attempted_move, old_loc = null, new_loc = null)

/obj/item/clothing/accessory/bodycam/draw(datum/look/look)
	..()

//Assembly by roboticist

/// An infrared sensor turns the head into a TV camera assembly.
/obj/item/robot_parts/head/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/assembly/S = A.held
	var/obj/item/TVAssembly/TV = new(user)
	consume(S, user)
	user.put_in_hands(TV)
	to_chat(user, span_notice("You add the infrared sensor to the robot head."))
	consume(src, user)
	return OP_OK

/obj/item/TVAssembly
	name = "\improper TV Camera Assembly"
	desc = "A robotic head with an infrared sensor inside."
	icon = 'icons/obj/robot_parts.dmi'
	icon_state = "head"
	item_state = "head"
	var/buildstep = 0 as num
	w_class = ITEMSIZE_LARGE


CAPABILITIES(/obj/item/TVAssembly)
	// the old attackby: the construction steps (a camera module or tape recorder must be free to take)
	op("build", item(/obj/item), label("Build"), needs(req(PROC_REF(can_insert_device))), then(PROC_REF(interaction_item)))

/// Requirement: a matching construction ingredient can be taken from where it is.
/obj/item/TVAssembly/proc/can_insert_device(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/obj/item/held = A.held
	if((buildstep == 0 && istype(held, /obj/item/robot_parts/robot_component/camera)) || (buildstep == 1 && istype(held, /obj/item/taperecorder)))
		return A.actor.release_refusal(held, A.actor)
	return null

/// Old attackby: a construction step machine. Faithfully preserved, including that a
/// successful buildstep 0/1 match still falls through to ..() afterward (no early return there).
/obj/item/TVAssembly/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	switch(buildstep)
		if(0)
			if(istype(W, /obj/item/robot_parts/robot_component/camera))
				var/obj/item/robot_parts/robot_component/camera/CA = W
				if(!consume(CA, user))
					return OP_DECLINE
				to_chat(user, span_notice("You add the camera module to [src]"))
				desc = "This TV camera assembly has a camera module."
				set_buildstep(buildstep + 1)
		if(1)
			if(istype(W, /obj/item/taperecorder))
				var/obj/item/taperecorder/T = W
				if(!consume(T, user))
					return OP_DECLINE
				set_buildstep(buildstep + 1)
				to_chat(user, span_notice("You add the tape recorder to [src]"))
		if(2)
			if(istype(W, /obj/item/stack/cable_coil))
				var/obj/item/stack/cable_coil/C = W
				if(C.get_amount() < 6)
					to_chat(user, span_notice("You need six cable coils to wire the devices."))
					return OP_DECLINE
				C.use(6)
				set_buildstep(buildstep + 1)
				to_chat(user, span_notice("You wire the assembly"))
				desc = "This TV camera assembly has wires sticking out"
				return OP_OK
		if(3)
			if(W.has_tool_quality(TOOL_WIRECUTTER))
				to_chat(user, span_notice(" You trim the wires."))
				set_buildstep(buildstep + 1)
				desc = "This TV camera assembly needs casing."
				return OP_OK
		if(4)
			if(istype(W, /obj/item/stack/material/steel))
				var/obj/item/stack/material/steel/S = W
				set_buildstep(buildstep + 1)
				S.use(1)
				to_chat(user, span_notice("You encase the assembly in a Ward-Takeshi casing."))
				var/turf/T = get_turf(src)
				new /obj/item/tvcamera(T)
				consume(src, user)
				return OP_OK

	return OP_DECLINE

/obj/item/tvcamera/proc/camera_set_channel(mob/user) as null
	open_request(src, /datum/prompt/text, PROC_REF(channel_named), answerer = user, title = "Select new channel name", question = "Channel name", default = channel, max_len = MAX_NAME_LEN, usable_state = "physical", name_text = TRUE, timeout = 0)

/obj/item/tvcamera/proc/camera_toggle_video(mob/user) as null
	camera.set_status(!camera.status)
	set_streaming(camera.status)
	if(camera.status)
		to_chat(user,span_notice("Video streaming activated. Broadcasting on channel '[channel]'"))
		show_tvs(loc)
	else
		to_chat(user,span_notice("Video streaming deactivated."))
		hide_tvs()

/obj/item/tvcamera/proc/camera_toggle_audio(mob/user) as null
	radio.ToggleBroadcast()
	if(radio.broadcasting)
		to_chat(user,span_notice("Audio streaming activated. Broadcasting on frequency [format_frequency(radio.frequency)]."))
	else
		to_chat(user,span_notice("Audio streaming deactivated."))

/obj/item/clothing/accessory/bodycam/proc/camera_set_channel(mob/user) as null
	open_request(src, /datum/prompt/text, PROC_REF(channel_named), answerer = user, title = "Select new channel name", question = "Channel name", default = channel, max_len = MAX_NAME_LEN, usable_state = "physical", name_text = TRUE, timeout = 0)

/obj/item/clothing/accessory/bodycam/proc/camera_toggle_video(mob/user) as null
	bcamera.set_status(!bcamera.status)
	var/turf/here = get_turf(user)
	if(bcamera.status)
		to_chat(user,span_notice("Video streaming activated. Broadcasting on channel '[channel]'"))
		if(here)
			act_message(user, here, others = span_notice("%U% turns on their body camera."))
		show_bodycamera_tvs(loc)
	else
		to_chat(user,span_notice("Video streaming deactivated."))
		if(here)
			act_message(user, here, others = span_warning("%U% turns off their body camera!"))
		hide_bodycamera_tvs()
		for(var/obj/machinery/computer/security/telescreen/bodycamera/ES as anything in REGISTRY_MEMBERS(REGISTRY_BODYCAMERA_SCREENS))
			ES.stop_showing()

/obj/item/clothing/accessory/bodycam/proc/camera_toggle_audio(mob/user) as null
	bradio.ToggleBroadcast()
	if(bradio.broadcasting)
		to_chat(user,span_notice("Audio streaming activated. Broadcasting on frequency [format_frequency(bradio.frequency)]."))
	else
		to_chat(user,span_notice("Audio streaming deactivated."))
