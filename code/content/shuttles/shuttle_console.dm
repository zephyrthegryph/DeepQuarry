/obj/machinery/computer/shuttle_control
	// Navigation consoles are protected scenario controls and intentionally ignore structural damage.
	resistance_flags = INDESTRUCTIBLE
	name = "shuttle control console"
	desc = "Used to control a linked shuttle."
	icon_keyboard = "atmos_key"
	icon_screen = "shuttle"

	var/shuttle_tag as text|null  // Used to coordinate data in shuttle controller.
	var/hacked = 0 as num   // Has been emagged, no access restrictions.

	var/skip_act = FALSE as num
	var/tgui_subtemplate = "ShuttleControlConsoleDefault" as text
	var/ai_control = TRUE as num

/obj/machinery/computer/shuttle_control/proc/shuttlerich_tgui_data(datum/shuttle/autodock/shuttle) as /list /*returns: list(text = json)*/
	var/shuttle_state
	switch(shuttle.moving_status)
		if(SHUTTLE_IDLE) shuttle_state = "idle"
		if(SHUTTLE_WARMUP) shuttle_state = "warmup"
		if(SHUTTLE_INTRANSIT) shuttle_state = "in_transit"

	var/shuttle_status
	switch(shuttle.process_state)
		if(IDLE_STATE)
			var/cannot_depart = shuttle.current_location().cannot_depart(shuttle)
			if (shuttle.in_use)
				shuttle_status = "Busy."
			else if(cannot_depart)
				shuttle_status = cannot_depart
			else
				shuttle_status = "Standing-by at \the [shuttle.get_location_name()]."

		if(WAIT_LAUNCH, FORCE_LAUNCH)
			shuttle_status = "Shuttle has received command and will depart shortly."
		if(WAIT_ARRIVE)
			var/datum/shuttle/autodock/ferry/manual = shuttle
			if(istype(manual) && manual.manual_flight)
				shuttle_status = "Manual flight."
			else
				shuttle_status = "Proceeding to \the [shuttle.get_destination_name()]."
		if(WAIT_FINISH)
			shuttle_status = "Arriving at destination now."

	return list(
		"shuttle_status" = shuttle_status,
		"shuttle_state" = shuttle_state,
		"has_docking" = shuttle.shuttle_docking_controller ? TRUE : FALSE,
		"docking_status" = shuttle.shuttle_docking_controller?.get_docking_status(),
		"docking_override" = shuttle.shuttle_docking_controller ? !!shuttle.shuttle_docking_controller.override_enabled : FALSE,
		"can_launch" = !!shuttle.can_launch(),
		"can_cancel" = !!shuttle.can_cancel(),
		"can_force" = !!shuttle.can_force(),
		"docking_codes" = shuttle.docking_codes,
		"subtemplate" = tgui_subtemplate,
	)

// This is a subset of the actual checks; contains those that give messages to the user.
// This enables us to give nice error messages as well as not even bother proceeding if we can't.
/obj/machinery/computer/shuttle_control/proc/can_move(datum/shuttle/autodock/shuttle, user /*: /mob */) as num
	var/cannot_depart = shuttle.current_location().cannot_depart(shuttle)
	if(cannot_depart)
		to_chat(user, span_warning("[cannot_depart]"))
		if(shuttle.debug_logging)
			log_shuttle("Shuttle [shuttle] cannot depart [shuttle.current_location()] because: [cannot_depart].")
		return FALSE
	if(!shuttle.next_location().is_valid(shuttle))
		to_chat(user, span_warning("Destination zone is invalid or obstructed."))
		if(shuttle.debug_logging)
			log_shuttle("Shuttle [shuttle] destination [shuttle.next_location()] is invalid.")
		return FALSE
	return TRUE

/obj/machinery/computer/shuttle_control/proc/controls_refusal(datum/act/op/A) /*returns: text|path*/
	return console_refusal(A.actor)

/// The console's guard on every button, and on the answer to a question one of them asked: null while the shuttle is linked, else the
/// reason (text the user is told, or a silent refusal). A requirement: it prints nothing; a late answer prints it with console_late_refusal().
/obj/machinery/computer/shuttle_control/proc/console_refusal(mob/user) /*returns: text|path*/
	var/datum/shuttle/autodock/shuttle = shuttles_shuttles()[shuttle_tag]
	if(!istype(shuttle))
		return "Unable to establish link with the shuttle."
	return null

/// The guard re-run on a question's answer, which no requirement covers: tells the user why the console refused, and returns the refusal.
/obj/machinery/computer/shuttle_control/proc/console_late_refusal(mob/user) /*returns: text|path*/
	add_fingerprint(user)
	. = console_refusal(user)
	if(istext(.))
		to_chat(user, span_warning(.))

/obj/machinery/computer/shuttle_control/proc/controls_touched(datum/act/op/A) as null
	add_fingerprint(A.actor)

/// A console whose subtype brings its own buttons (skip_act: the web shuttles) leaves the plain move/force/cancel/codes buttons dead.
/// This used to sit in the shared guard, which refused every button of such a console, its own included.
/obj/machinery/computer/shuttle_control/proc/plain_buttons_refusal(datum/act/op/A) /*returns: path*/
	return skip_act ? /datum/msg/req_silent : null

/obj/machinery/computer/shuttle_control/proc/ui_act_move(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/shuttle/autodock/shuttle = shuttles_shuttles()[shuttle_tag]
	if(can_move(shuttle, user))
		shuttle.launch(src, user)
	return TRUE

/obj/machinery/computer/shuttle_control/proc/ui_act_force(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/shuttle/autodock/shuttle = shuttles_shuttles()[shuttle_tag]
	if(can_move(shuttle, user))
		shuttle.force_launch(src, user)
	return TRUE

/obj/machinery/computer/shuttle_control/proc/ui_act_cancel(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/shuttle/autodock/shuttle = shuttles_shuttles()[shuttle_tag]
	shuttle.cancel_launch(src, user)
	return TRUE

/obj/machinery/computer/shuttle_control/proc/ui_act_set_codes(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	shuttle_codes_stage(ui, user, FALSE)

/obj/machinery/computer/shuttle_control/proc/shuttle_codes_stage(datum/tgui/ui, mob/actor, answered as num, newcode as text) as null
	var/datum/shuttle/autodock/shuttle = shuttles_shuttles()[shuttle_tag]
	if(!answered)
		open_request(ui, /datum/prompt/text/shuttle_docking_codes, TYPE_PROC_REF(/datum/tgui, shuttle_codes_entered), answerer = actor, default = shuttle.docking_codes, captured = list())
		return
	if(newcode)
		shuttle.set_docking_codes(uppertext(newcode))
	SStgui.update_uis(src)

/datum/tgui/proc/shuttle_codes_entered(datum/act/request/A) as null
	if(!A.answer || isnull(A.answer.value))
		return
	var/obj/machinery/computer/shuttle_control/console = src_object()
	// The original virtual guard fingerprints and reports failures; it is an effect.
	var/refusal = console.console_late_refusal(user)
	A.request.late_refusal = refusal ? "the console action is unavailable" : null
	if(request_recheck(A.request))
		return
	console.shuttle_codes_stage(src, A.request.answerer, TRUE, A.answer.value)

/datum/prompt/text/shuttle_docking_codes
	question = "Input new docking codes"
	title = "Docking codes"
	max_len = MAX_NAME_LEN
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/text/shuttle_docking_codes/normalize(given as text)
	return istext(given) ? strip_name_tokens(given) : null

/datum/prompt/text/shuttle_docking_codes/recheck_extra()
	var/datum/tgui/original_ui = owner
	if(!istype(original_ui) || QDELETED(original_ui) || QDELETED(answerer))
		return "gone"
	var/obj/machinery/computer/shuttle_control/console = original_ui.src_object()
	if(!istype(console) || QDELETED(console))
		return "gone"
	if(original_ui.status != STATUS_INTERACTIVE)
		return "the original window is not interactive"
	return late_refusal

/obj/machinery/computer/shuttle_control/proc/helm_access(mob/pilot) as num
	return !helm_access_failure(pilot)

/// Keep the admission check and the reason recorded on losing the helm identical.
/obj/machinery/computer/shuttle_control/proc/helm_access_failure(mob/pilot) as text
	if(!isliving(pilot) || !pilot.client)
		return "pilot absent or disconnected"
	if(pilot.incapacitated())
		return "pilot incapacitated"
	if(!operable())
		return "console inoperable"
	if(!Adjacent(pilot))
		return "pilot left the console"
	if(!allowed(pilot))
		return "pilot lost access"
	return null

/obj/machinery/computer/shuttle_control/proc/helm_refusal(datum/act/op/A) as text
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[shuttle_tag]
	if(!istype(F) || !F.grid_enabled() || !(get_area(src) in F.shuttle_area) || !helm_access(A.actor))
		return "Only a pilot at the onboard controls can take the helm."
	if(F.in_use && F.in_use != src)
		return "A different console controls this flight."
	if(F.manual_flight && F.helm_pilot && F.helm_pilot != A.actor && helm_access(F.helm_pilot))
		return "The helm is occupied."
	return null

/obj/machinery/computer/shuttle_control/proc/helm_launch_refusal(datum/act/op/A) as text
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[shuttle_tag]
	return istype(F) && F.can_launch() ? null : "The ferry cannot launch."

/obj/machinery/computer/shuttle_control/proc/helm_flight_refusal(datum/act/op/A) as text
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[shuttle_tag]
	if(!istype(F) || F.in_use != src || F.moving_status != SHUTTLE_INTRANSIT || !F.manual_flight)
		return "Wait for departure."
	return null

/obj/machinery/computer/shuttle_control/proc/helm_launch(datum/act/op/A) as num
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[shuttle_tag]
	F.launch(src, A.actor)
	if(F.in_use == src)
		rel_set(F, nameof(F.helm_pilot), A.actor)
		F.manual_flight = TRUE
	return TRUE

/obj/machinery/computer/shuttle_control/proc/helm_control(datum/act/op/A, command as text) as num
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[shuttle_tag]
	if(command == "up" || command == "down")
		return change_deck(A.actor, F, command)
	return F.helm_command(A.actor, command)

/obj/machinery/computer/shuttle_control/proc/helm_axes(datum/act/op/A, lateral as num, forward as num, turn as num) as num
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[shuttle_tag]
	return F.helm_command(A.actor, "pilot", lateral, forward, turn)

CAPABILITIES(/obj/machinery/computer/shuttle_control)
	interface("ShuttleControl")
	ui_shape(helm = nullable(row(manual = bool(), occupied = bool(), chart = nullable(schema_text()), origin = schema_text(), destination = schema_text(), reversible = bool())), shuttle_status = nullable(schema_text()), shuttle_state = nullable(schema_text()), has_docking = bool(), docking_status = nullable(schema_text()), docking_override = bool(), can_launch = bool(), can_cancel = bool(), can_force = bool(), docking_codes = nullable(schema_text()), subtemplate = schema_text(), destination_name = schema_text(), can_pick = bool(), can_cloak = bool(), cloaked = bool(), legit = bool(), fuel_usage = num(), remaining_fuel = num(), fuel_span = schema_text(), can_plot_expedition = bool(), expedition = nullable(row(name = schema_text(), objective = schema_text(), progress = schema_text(), complete = bool())), shuttle_location = schema_text(), future_location = nullable(schema_text()), routes = list_of(row(name = schema_text(), index = int(), travel_time = schema_text())), skip_docking = bool(), is_moving = bool(), is_in_transit = bool(), travel_progress = num(), time_left = num(), can_autopilot = bool(), autopilot = bool(), can_rename = bool(), doors = map_of(schema_text(), row(bolted = bool(), open = bool())), sensors = map_of(schema_text(), row(reading = bool(), pressure = nullable(schema_text()), n2 = nullable(schema_text()), o2 = nullable(schema_text()), co2 = nullable(schema_text()), plasma = nullable(schema_text()), methane = nullable(schema_text()), other = nullable(schema_text()), temp = nullable(schema_text()))))
	extend("ui_open", needs(req_access(), req(PROC_REF(controls_refusal))))
	extend(TAG_UI, needs(req_access(), req(PROC_REF(controls_refusal))))
	extend(TAG_UI, then(PROC_REF(controls_touched), early = TRUE))
	op("helm_launch", ui_act("helm_launch"), needs(req(PROC_REF(helm_refusal)), req(PROC_REF(helm_launch_refusal))), then(PROC_REF(helm_launch)))
	op("helm_axes", ui_act("helm_axes", arg("lateral", int(-1, 1)), arg("forward", int(-1, 1)), arg("turn", int(-1, 1))), needs(req(PROC_REF(helm_refusal)), req(PROC_REF(helm_flight_refusal))), then(PROC_REF(helm_axes)))
	op("helm_control", ui_act("helm_control", arg("command", enum(list("brake", "dock", "return", "up", "down")))), needs(req(PROC_REF(helm_refusal)), req(PROC_REF(helm_flight_refusal))), then(PROC_REF(helm_control)))
	op("move", ui_act("move"), needs(req(PROC_REF(plain_buttons_refusal))), then(PROC_REF(ui_act_move)))
	op("force", ui_act("force"), needs(req(PROC_REF(plain_buttons_refusal))), then(PROC_REF(ui_act_force)))
	op("cancel", ui_act("cancel"), needs(req(PROC_REF(plain_buttons_refusal))), then(PROC_REF(ui_act_cancel)))
	op("set_codes", ui_act("set_codes"), needs(req(PROC_REF(plain_buttons_refusal))), then(PROC_REF(ui_act_set_codes)))
	extend(/datum/act/hit/projectile, instead(then(PROC_REF(shuttle_console_ricochet))))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)
	configure(machine_rules(circuit_type = TRAIT_NONE))

/obj/machinery/computer/shuttle_control/ui_title(mob/user)
	return "[shuttle_tag] Shuttle Control"

/// Rust calls once for the complete changed pose set. Adjacent ships share
/// a chart, so an observer at a stationary helm also needs this invalidation.
/proc/flight_charts_changed() as null
	SStgui?.refresh_interface("ShuttleControl")

/obj/machinery/computer/shuttle_control/ui_watch_data(datum/tgui/ui)
	..()
	var/datum/shuttle/S = shuttles_shuttles()[shuttle_tag]
	if(S)
		ui.watch_data(S, list(nameof(S.process_state), nameof(S.moving_status), nameof(S.shuttle_flags)))

// We delegate populating data to another proc to make it easier for overriding types to add their data.
/obj/machinery/computer/shuttle_control/ui_data(datum/act/eval/A)
	var/list/data = list()
	var/list/merged_1 = ui_data_obj_machinery_computer_shuttle_control(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/computer/shuttle_control's window data.
/obj/machinery/computer/shuttle_control/proc/ui_data_obj_machinery_computer_shuttle_control(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	var/datum/shuttle/autodock/shuttle = shuttles_shuttles()[shuttle_tag]
	if(!istype(shuttle))
		return // console_refusal() already says the link is missing

	var/list/data = shuttlerich_tgui_data(shuttle)
	var/datum/shuttle/autodock/ferry/F = shuttle
	if(istype(F) && F.grid_enabled() && (get_area(src) in F.shuttle_area))
		var/list/points /*: list(/turf|text) */ = list()
		for(var/tag in shuttles_registered_shuttle_landmarks())
			var/obj/effect/shuttle_landmark/L = handle_get(shuttles_registered_shuttle_landmarks()[tag])
			if(L && L.name && get_turf(L))
				points += get_turf(L)
				points += L.name
		data["helm"] = list(
			"manual" = F.manual_flight,
			"occupied" = !!(F.helm_pilot && F.helm_pilot != user && helm_access(F.helm_pilot)),
			"chart" = flight_chart(ship = F, anchor = F.interior_origin(), hull = F.shuttle_area, points = points),
			"origin" = F.get_location_name(),
			"destination" = F.get_destination_name(),
			"reversible" = !!flight_grid_free_active(ship = F),
		)
	return data

// Call to set the linked shuttle tag; override to add behaviour to shuttle tag changes
/obj/machinery/computer/shuttle_control/proc/set_shuttle_tag(new_shuttle_tag as text) as num
	if(shuttle_tag == new_shuttle_tag)
		return FALSE
	shuttle_tag = new_shuttle_tag
	tracked_changed(src, nameof(shuttle_tag))
	return TRUE

SETTER(/obj/machinery/computer/shuttle_control, shuttle_tag)

/obj/machinery/computer/shuttle_control/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	if (!hacked)
		set_req_access(list())
		set_req_one_access(list())
		hacked = 1
		to_chat(user, "You short out the console's ID checking system. It's now available to everyone!")
		return OP_OK
	return OP_DECLINE


/// Rounds ricochet off the console harmlessly.
/obj/machinery/computer/shuttle_control/proc/shuttle_console_ricochet(datum/act/hit/projectile/A) as num
	var/datum/damage_packet/packet = A.packet
	visible_message("\The [packet.source] ricochets off \the [src]!")
	return OP_OK

/obj/item/paper/dockingcodes
	name = "Docking Codes"
	var/codes_from_z = null /* So you can put codes from the station other places to give to antags or whatever */ //: num|null

/obj/item/paper/dockingcodes/proc/populate_info() as null
	var/dockingcodes = null
	var/turf/T = get_turf(src)
	var/our_z
	if(T)
		our_z = T.z
	var/z_to_check = codes_from_z ? codes_from_z : our_z
	if(using_map.use_overmap)
		var/obj/effect/overmap/visitable/location = get_overmap_sector(z_to_check)
		if(location && location.docking_codes)
			dockingcodes = location.docking_codes

	if(!dockingcodes)
		set_info("<center><h2>Daily Docking Codes</h2></center><br>The docking security system is down for maintenance. Please exercise caution when shuttles dock and depart.")
	else
		set_info("<center><h2>Daily Docking Codes</h2></center><br>The docking codes for this shift are '[dockingcodes]'.<br>These codes are secret, as they will allow hostile shuttles to dock with impunity if discovered.<br>")
	info_links = info
	set_icon_state("paper_words")

/// Call only to the berth the button serves. The onboard console owns piloting.
/obj/machinery/button/merchant_call
	name = "Merchant ferry call button"
	desc = "Requests the Merchant ferry at this berth. Wait for both sets of doors to open."
	var/berth_tag = "merchant_station" as text

/obj/machinery/button/merchant_call/home
	berth_tag = "merchant_offsite"

CAPABILITIES(/obj/machinery/button/merchant_call)
	extend("button_press", needs(req_adjacent(), req_capable(), req(PROC_REF(call_refusal))))

/obj/machinery/button/merchant_call/proc/call_refusal(datum/act/op/A) as text
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()["Merchant"]
	if(!F || !F.grid_enabled() || !operable() || !allowed(A.actor))
		return "The ferry call circuit is unavailable."
	if(F.current_location()?.landmark_tag == berth_tag)
		return "The Merchant is already here."
	if(F.next_location()?.landmark_tag != berth_tag || !F.can_launch())
		return "The Merchant is busy or its berth is obstructed."
	return null

/obj/machinery/button/merchant_call/interaction_press(datum/act/op/A)
	..()
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()["Merchant"]
	F.launch(src, A.actor)
	to_chat(A.actor, span_notice("Merchant requested. Wait until the docking doors open."))
	return OP_OK

/obj/machinery/computer/shuttle_control/proc/change_deck(mob/pilot, datum/shuttle/ship, command as text) as num
	if(flight_grid_deck(ship = ship, direction = command == "up" ? UP : DOWN))
		flight_charts_changed()
		return TRUE
	to_chat(pilot, span_warning("Cannot change deck. Brake to a stop, detach and check the entire hull has clear space on a connected deck."))
	return FALSE
