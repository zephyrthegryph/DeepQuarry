/obj/machinery/keycard_auth
	name = "Keycard Authentication Device"
	desc = "This device is used to trigger station functions, which require more than one ID card to authenticate."
	icon = 'icons/obj/monitors.dmi'
	icon_state = "auth_off"
	layer = ABOVE_WINDOW_LAYER
	flags = WALL_ITEM
	active = 0 //This gets set to 1 on all devices except the one where the initial request was made.
	var/event = "" as text
	var/screen = 1 as num
	var/confirmed = 0 as num //This variable is set by the device that confirms the request.
	var/confirm_delay = 20 as num //(2 seconds)
	var/tmp/obj/machinery/keycard_auth/event_source
	var/tmp/mob/event_triggered_by
	var/tmp/mob/event_confirmed_by
	//1 = select event
	//2 = authenticate
	anchored = TRUE
	use_power = USE_POWER_IDLE

MSG_DEF_SELF(keycard_auth/unpowered, "this device is not powered")

/// Old attack_ai: refuse silicons.
/obj/machinery/keycard_auth/proc/keycard_auth_silicon_refuse(datum/act/op/A) as num
	to_chat(A.actor, span_warning("A firewall prevents you from interfacing with this device!"))
	return OP_OK

/obj/machinery/keycard_auth/proc/screwdriver_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/obj/machinery/keycard_auth/proc/screwdriver_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You begin removing the faceplate from the [src]", null)

/obj/machinery/keycard_auth/proc/screwdriver_act_tool_done(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, "You remove the faceplate from the [src]")
	var/obj/structure/frame/frame = new /obj/structure/frame(loc)
	var/obj/item/circuitboard/board = board()
	rel_set(frame, nameof(frame.frame_type), frame_type_copy(board.board_type)) // the board owns its frame type; the frame takes a copy
	board.forceMove(frame)
	own_move(board, frame, nameof(frame.circuit)) // the board goes from this machine to the frame
	frame.need_circuit = FALSE
	frame.set_pixel_x(pixel_x)
	frame.set_pixel_y(pixel_y)
	frame.set_dir(dir)
	frame.set_anchored(TRUE)
	for(var/obj/C in contents_of(src))
		if(istype(C, /obj/item/circuitboard))
			C.forceMove(frame)
			continue
		C.forceMove(loc)
	rel_move(src, nameof(forensic_data), frame, nameof(frame.forensic_data)) //carry crime data over.
	frame.set_state(FRAME_WIRED)
	destroyed(src, user, "deconstructed")
	return OP_OK

/// Old attackby never called ..(): every item is swallowed by this, id cards checked for access.
/obj/machinery/keycard_auth/proc/interaction_swipe(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W,/obj/item/card/id))
		var/obj/item/card/id/ID = W
		if(ACCESS_KEYCARD_AUTH in ID.GetAccess())
			if(active == 1)
				//This is not the device that made the initial request. It is the device confirming the request.
				if(event_source())
					event_source().confirmed = 1
					rel_set(event_source(), nameof(/obj/machinery/keycard_auth::event_confirmed_by), user)
			else if(screen == 2)
				rel_set(src, nameof(event_triggered_by), user)
				broadcast_request(user) //This is the device making the initial event request. It needs to broadcast to other devices
	return OP_OK

/obj/machinery/keycard_auth/power_change()
	. = ..()
	if(power_lost())
		set_icon_state("auth_off")

// TGUI migration. attack_hand opens KeycardAuth.tsx;
// Topic event/reset actions move to tgui_act.
/// Requirement: TRUE, or why the panel can't be opened. Non-dexterous users fall through in the effect.
/obj/machinery/keycard_auth/proc/can_open_panel(mob/user, atom/target, obj/item/held) as num|text
	if(user.stat || !operable())
		return "this device is not powered"
	if(user.IsAdvancedToolUser() && work_busy(src))
		return "this device is busy"
	return TRUE

/// Requirement: the panel can be opened.
/obj/machinery/keycard_auth/proc/can_open_panel_holds(datum/act/op/A) /*returns: text|path|/datum/msg*/
	var/answer = can_open_panel(A.actor, src, A.held)
	if(!istext(answer) && answer)
		return null
	return req_refusal_value(answer, /datum/msg/req_failed)

/// Why can_open_panel_holds refuses: the check's own text.
/// Requirement: the device is powered.
/obj/machinery/keycard_auth/proc/swipe_powered(datum/act/op/A) /*returns: path*/
	return (operable()) ? null : MSG(keycard_auth/unpowered)

/obj/machinery/keycard_auth/proc/interaction_open_ui_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user.IsAdvancedToolUser())
		return OP_DECLINE
	tgui_interact(user)
	return OP_OK

MSG_DEF_SELF(keycard_auth/busy, "This device is busy.")
MSG_DEF_SELF(keycard_auth/no_power, "This device is without power.")

CAPABILITIES(/obj/machinery/keycard_auth)
	extend(TAG_UI, needs(req(PROC_REF(controls_refusal))))
	configure(uses_power(idle = 2, active = 6, channel = ENVIRON))
	interface("KeycardAuth", title = "Keycard Authentication")
	ui_shape(screen = int(1, 2), event = schema_text(), ert_admin_only = int(0, 1))
	without("ui_open")
	op("triggerevent", ui_act("triggerevent", arg("event", schema_text(4096))), then(PROC_REF(ui_act_triggerevent)))
	op("reset", ui_act("reset"), then(PROC_REF(ui_act_reset)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), starts(PROC_REF(screwdriver_started)), begins(PROC_REF(screwdriver_begins)), wait(1 SECOND), then(PROC_REF(screwdriver_act_tool_done)))
	op("keycard_auth_silicon_refuse", remote(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(keycard_auth_silicon_refuse)))
	op("keycard_auth_swipe", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 2), label("Swipe"), needs(req(PROC_REF(swipe_powered))), then(PROC_REF(interaction_swipe)))
	op("keycard_auth_open_ui", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 3), label("Use"), needs(req(PROC_REF(can_open_panel_holds))), then(PROC_REF(interaction_open_ui_impl)))
	ref_one(nameof(event_confirmed_by))
	ref_one(nameof(event_source))
	ref_one(nameof(event_triggered_by))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/keycard_auth)))

/obj/machinery/keycard_auth/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["screen"] = screen
	data["event"] = event
	var/list/merged_1 /*: list(text = num) */ = ui_data_obj_machinery_keycard_auth(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/keycard_auth's window data.
/obj/machinery/keycard_auth/proc/ui_data_obj_machinery_keycard_auth(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = num)*/
	var/list/data /*: list(text = num) */ = list()
	data["ert_admin_only"] = CONFIG_GET(flag/ert_admin_call_only) ? 1 : 0
	return data

/// The window's buttons refuse while the device is busy or unpowered, or the user is not conscious.
/obj/machinery/keycard_auth/proc/controls_refusal(datum/act/op/A) /*returns: path*/
	if(work_busy(src))
		return /datum/msg/keycard_auth/busy
	if(A.actor?.stat || !operable())
		return /datum/msg/keycard_auth/no_power
	return null

/obj/machinery/keycard_auth/proc/ui_act_triggerevent(datum/act/op/A, event_arg as text) as num
	var/mob/user = A.actor
	set_event(event_arg)
	set_screen(2)
	add_fingerprint(user)
	return TRUE

/obj/machinery/keycard_auth/proc/ui_act_reset(datum/act/op/A) as num
	var/mob/user = A.actor
	reset()
	add_fingerprint(user)
	return TRUE

/obj/machinery/keycard_auth/proc/reset() as null
	set_active(0)
	set_event("")
	set_screen(1)
	confirmed = 0
	rel_clear(src, nameof(event_source))
	set_icon_state("auth_off")
	rel_clear(src, nameof(event_triggered_by))
	rel_clear(src, nameof(event_confirmed_by))

/obj/machinery/keycard_auth/proc/broadcast_request(mob/user) as null
	set_icon_state("auth_on")
	for(var/obj/machinery/keycard_auth/KA in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(KA == src) continue
		KA.reset()
		KA.receive_request(src)

	after(src, confirm_delay, PROC_REF(request_window_closed), with = list(user))

/// The confirmation window is over: fire the event if someone confirmed it.
/obj/machinery/keycard_auth/proc/request_window_closed(mob/user) as null
	if(confirmed)
		confirmed = 0
		trigger_event(user)
		log_game("[key_name(event_triggered_by())] triggered and [key_name(event_confirmed_by())] confirmed event [event]")
		message_admins("[key_name(event_triggered_by())] triggered and [key_name(event_confirmed_by())] confirmed event [event]", 1)
	reset()

/obj/machinery/keycard_auth/proc/receive_request(obj/machinery/keycard_auth/source) as null
	if(!operable())
		return
	rel_set(src, nameof(event_source), source)
	// Busy for the confirmation window: a hold claims the device and closes the window when it ends.
	release_busy(src, PROC_REF(receive_window_closed))
	set_active(1)
	set_icon_state("auth_on")
	hold_busy(src, confirm_delay, PROC_REF(receive_window_closed))

/obj/machinery/keycard_auth/proc/receive_window_closed() as null
	rel_clear(src, nameof(event_source))
	set_icon_state("auth_off")
	set_active(0)

/obj/machinery/keycard_auth/proc/trigger_event(mob/user) as null
	switch(event)
		if("Red alert")
			set_security_level(SEC_LEVEL_RED)
			feedback_inc("alert_keycard_auth_red",1)
		if("Grant Emergency Maintenance Access")
			make_maint_all_access()
			feedback_inc("alert_keycard_auth_maintGrant",1)
		if("Revoke Emergency Maintenance Access")
			revoke_maint_all_access()
			feedback_inc("alert_keycard_auth_maintRevoke",1)
		if("Emergency Response Team")
			if(is_ert_blocked())
				to_chat(user, span_red("All emergency response teams are dispatched and can not be called at this time."))
				return

			trigger_armed_response_team(1)
			feedback_inc("alert_keycard_auth_ert",1)

/obj/machinery/keycard_auth/proc/is_ert_blocked() as num
	if(CONFIG_GET(flag/ert_admin_call_only)) return 1
	return ticker_mode() && ticker_mode().ert_disabled

GLOBAL_VAR_INIT(maint_all_access, FALSE) //: num|null

/proc/make_maint_all_access() as null
	GLOB.maint_all_access = TRUE
	to_chat(world, span_alert(span_red(span_huge("Attention!"))))
	to_chat(world, span_alert(span_red("The maintenance access requirement has been revoked on all airlocks.")))

/proc/revoke_maint_all_access() as null
	GLOB.maint_all_access = FALSE
	to_chat(world, span_alert(span_red(span_huge("Attention!"))))
	to_chat(world, span_alert(span_red("The maintenance access requirement has been readded on all maintenance airlocks.")))

/obj/machinery/door/airlock/allowed(mob/M)
	if(GLOB.maint_all_access && src.check_access_list(list(ACCESS_MAINT_TUNNELS)))
		return 1
	return ..(M)

/// The event_triggered_by (a relation view).
/obj/machinery/keycard_auth/proc/event_triggered_by() as /mob
	return event_triggered_by

/// The event_confirmed_by (a relation view).
/obj/machinery/keycard_auth/proc/event_confirmed_by() as /mob
	return event_confirmed_by

/// The event_source (a relation view).
/obj/machinery/keycard_auth/proc/event_source() as /obj/machinery/keycard_auth
	return event_source
