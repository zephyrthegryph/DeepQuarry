// LINDA atmospherics rewrite (commit 6fdac16ef1). gas_mixture var accesses (e.g. mix.total_moles) converted to proc calls (mix.total_moles()) for the LINDA engine API. Bulk rewrite by tools/verdigris/linda_rewrite_fluff_atmos.py.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

//This shuttle traverses a "web" of route_datums to have a wider range of places to go and make flying feel like movement is actually occuring.
/datum/shuttle/autodock/web_shuttle
	shuttle_flags = SHUTTLE_FLAGS_ZERO_G
	var/visible_name = null as text|null // The pretty name shown to people in announcements, since the regular name var is used internally for other things.
	var/cloaked = FALSE as num
	var/can_cloak = FALSE as num
	var/cooldown = 0 as num
	COOLDOWN_DECLARE(drive_cooldown)	//the drive is charging until cooldown after we last moved
	var/datum/shuttle_web_master/web_master = null
	var/web_master_type = null //: path|null
	var/flight_time_modifier = 1.0 as num
	var/autopilot = FALSE as num
	var/can_autopilot = FALSE as num
	var/autopilot_delay = 60 as num // How many ticks to not do anything when not following an autopath. Should equal two minutes.
	var/autopilot_first_delay = null as num|null // If your want your shuttle to stay for a different amount of time for the first time, set this.
	var/can_rename = TRUE as num // Lets the pilot rename the shuttle. Only available once.
	category = /datum/shuttle/autodock/web_shuttle
	/// Relation list: the registered pilot helmets.
	var/list/obj/item/clothing/head/pilot/helmets

CAPABILITIES(/datum/shuttle/autodock/web_shuttle)
	ref_many(nameof(helmets))
	owns_one(nameof(web_master), /datum/shuttle_web_master)

/datum/shuttle/autodock/web_shuttle/New()
	rel_set(src, nameof(web_master), new web_master_type(src))
	build_destinations()
	if(autopilot)
		set_shuttle_flags(shuttle_flags | SHUTTLE_FLAGS_PROCESS)
		set_process_state(DO_AUTOPILOT)
		if(autopilot_first_delay)
			autopilot_delay = autopilot_first_delay
	if(!visible_name)
		visible_name = name
	..()

/datum/shuttle/autodock/web_shuttle/current_dock_target()
	// TODO - Probably don't even need to override this right?  Debug testing code below will check!
	. = web_master?.get_current_destination()?.my_landmark()?.docking_controller()?.id_tag
	if (. != ..())
		WARNING("Web shuttle [src] had current_dock_target()=[.] but autodock.current_dock_target() = [..()]")

/datum/shuttle/autodock/web_shuttle/perform_shuttle_move()
	..()
	COOLDOWN_START(src, drive_cooldown, cooldown)

/datum/shuttle/autodock/web_shuttle/short_jump()
	. = ..()
	update_helmets()

/datum/shuttle/autodock/web_shuttle/long_jump()
	. = ..()
	update_helmets()

/datum/shuttle/autodock/web_shuttle/on_shuttle_departure()
	. = ..()
	web_master.on_shuttle_departure()
	update_helmets()

/datum/shuttle/autodock/web_shuttle/on_shuttle_arrival()
	. = ..()
	set_active_docking_controller(current_location().docking_controller())
	update_docking_target(current_location())
	web_master.on_shuttle_arrival()
	update_helmets()

/datum/shuttle/autodock/web_shuttle/proc/build_destinations() as null
	return

/datum/shuttle/autodock/web_shuttle/shuttle_step()
	update_helmets()

	if(moving_status == SHUTTLE_IDLE)
		if(web_master.autopath()) // We're currently flying a path.
			autopilot_say("Continuing route.")
			web_master.process_autopath()

		else // Otherwise we are about to start one or just finished one.
			if(autopilot_delay > 0) // Wait for awhile so people can get on and off.
				if(active_docking_controller() && shuttle_docking_controller) // Dock to the destination if possible.
					var/docking_status = shuttle_docking_controller.get_docking_status()
					if(docking_status == "undocked")
						dock()
						autopilot_say("Docking.")
						return
					else if(docking_status == "docking")
						return // Give it a few more ticks to finish docking.

				if(autopilot_delay % 10 == 0) // Every ten ticks.
					var/seconds_left = autopilot_delay * 2
					if(seconds_left >= 60) // A minute
						var/minutes_left = FLOOR(seconds_left / 60, 1)
						seconds_left = seconds_left % 60
						autopilot_say("Departing in [minutes_left] minute\s[seconds_left ? ", [seconds_left] seconds":""].")
					else
						autopilot_say("Departing in [seconds_left] seconds.")
				autopilot_delay--

			else // Time to go.
				if(active_docking_controller() && shuttle_docking_controller) // Undock if possible.
					var/docking_status = shuttle_docking_controller.get_docking_status()
					if(docking_status == "docked")
						undock()
						autopilot_say("Undocking.")
						return
					else if(docking_status == "undocking")
						return // Give it a few more ticks to finish undocking.

				autopilot_delay = initial(autopilot_delay)
				autopilot_say("Taking off.")
				web_master.process_autopath()

/datum/shuttle/autodock/web_shuttle/proc/update_helmets() as null
	for(var/obj/item/clothing/head/pilot/H as anything in helmets?.Copy())
		if(!H.shuttle_comp() || !(get_area(H) in shuttle_area))
			rel_clear(H, nameof(H.shuttle_comp))
			H.audible_message(span_warning("\The [H] pings as it loses it's connection with the ship."), runemessage = "ping")
			H.update_hud("discon")
			rel_remove(src, nameof(helmets), H)
		else
			H.update_hud(moving_status)

/datum/shuttle/autodock/web_shuttle/proc/adjust_autopilot(on as num) as null
	if(on)
		if(autopilot)
			return
		autopilot = TRUE
		set_shuttle_flags(shuttle_flags | SHUTTLE_FLAGS_PROCESS)
		SSshuttles.start_processing_shuttle(src)
		autopilot_delay = initial(autopilot_delay)
		if(process_state == IDLE_STATE)
			set_process_state(DO_AUTOPILOT)
	else
		if(!autopilot)
			return
		autopilot = FALSE
		set_shuttle_flags(shuttle_flags & ~SHUTTLE_FLAGS_PROCESS)
		SSshuttles.stop_processing_shuttle(src)
		if (process_state == DO_AUTOPILOT)
			set_process_state(initial(process_state))

/datum/shuttle/autodock/web_shuttle/proc/autopilot_say(message as text) as null // Makes the autopilot 'talk' to the passengers.
	var/padded_message = span_game(span_say(span_name("shuttle autopilot") + " states, \"[message]\""))
	message_passengers(padded_message)

/datum/shuttle/autodock/web_shuttle/proc/rename_shuttle(mob/user) as null
	return rename_shuttle_stage(user, null, FALSE)

/datum/shuttle/autodock/web_shuttle/proc/rename_shuttle_stage(mob/user, response, response_ready as num) as null
	if(!can_rename)
		to_chat(user, span_warning("You can't rename this vessel."))
		return
	if(!response_ready)
		open_request(src, /datum/prompt/text/web_shuttle_name, PROC_REF(rename_shuttle_answered), answerer = user, default = visible_name)
		return
	var/new_name = response
	if(isnull(new_name))
		return
	var/sanitized_name = sanitizeName(new_name, MAX_NAME_LEN, TRUE)
	if(sanitized_name)
		// can_rename = FALSE // Removal
		to_chat(user, span_notice("You've renamed the vessel to '[sanitized_name]'."))
		message_admins("[key_name_admin(user)] renamed shuttle '[visible_name]' to '[sanitized_name]'.")
		visible_name = sanitized_name
	else
		to_chat(user, span_warning("The name you supplied was invalid. Try another name."))

/obj/machinery/computer/shuttle_control/web
	name = "flight computer"
	icon_state = "flightcomp_center"
	icon_keyboard = "flight_center_key"
	icon_screen = "flight_center"
	var/list/my_doors /* Should be list("id_tag" = "Pretty Door Name", ...) (config; stays as mapped) */ //: list(text = text)
	var/list/my_sensors /* Should be list("id_tag" = "Pretty Sensor Name", ...) (config; stays as mapped) */ //: list(text = text)
	/// Relation lists: the doors and sensors found for my_doors / my_sensors at Initialize().
	var/list/obj/machinery/door/airlock/linked_doors
	var/list/obj/machinery/shuttle_sensor/linked_sensors
	tgui_subtemplate = "ShuttleControlConsoleWeb"
	skip_act = TRUE

// Note - Searching own area for doors/sensors is fine for legacy web shuttles as they are single-area.
//        However if this code is copied to future multi-area shuttles, should search in all shuttle areas
/obj/machinery/computer/shuttle_control/web/proc/bind_mapped_doors_and_sensors() as null
	var/area/my_area = get_area(src)
	if(my_doors)
		var/list/find_doors /*: list(text = text) */ = my_doors.Copy()
		for(var/obj/machinery/door/airlock/A in area_contents_of_type(my_area, /obj/machinery/door/airlock))
			if(A.id_tag in find_doors)
				rel_add(src, nameof(linked_doors), A)
				find_doors -= A.id_tag
		for(var/lost in find_doors)
			log_shuttle("[my_area] shuttle computer couldn't find [lost] door!")

	if(my_sensors)
		var/list/find_sensors /*: list(text = text) */ = my_sensors.Copy()
		for(var/obj/machinery/shuttle_sensor/S in area_contents_of_type(my_area, /obj/machinery/shuttle_sensor))
			if(S.id_tag in find_sensors)
				rel_add(src, nameof(linked_sensors), S)
				find_sensors -= S.id_tag
		for(var/lost in find_sensors)
			log_shuttle("[my_area] shuttle computer couldn't find [lost] sensor!")

/obj/machinery/computer/shuttle_control/web/proc/has_shuttle(mob/actor, atom/target, obj/item/held) as /datum/shuttle
	return read_once(shuttles_shuttles()[shuttle_tag])

/// Requirement: answers null to allow or a reason.
/obj/machinery/computer/shuttle_control/web/proc/has_shuttle_holds(datum/act/op/A) /*returns: path*/
	var/answer = has_shuttle(A.actor, src, A.held)
	return (!istext(answer) && !!answer) ? null : /datum/msg/req_failed

/obj/machinery/computer/shuttle_control/web/proc/interaction_register_helmet(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/clothing/head/pilot/H = A.held
	var/datum/shuttle/autodock/web_shuttle/shuttle = shuttles_shuttles()[shuttle_tag]
	rel_set(H, nameof(H.shuttle_comp), src)
	rel_add(shuttle, nameof(shuttle.helmets), H)
	to_chat(user, span_notice("You register the helmet with the ship's console."))
	shuttle.update_helmets()
	return TRUE

/obj/machinery/computer/shuttle_control/web/ui_data(datum/act/eval/A)
	var/list/data = list()
	var/list/merged_1 = ui_data_obj_machinery_computer_shuttle_control_web(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/computer/shuttle_control/web's window data.
/obj/machinery/computer/shuttle_control/web/proc/ui_data_obj_machinery_computer_shuttle_control_web(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	var/list/data = list()

	var/list/routes[0]
	var/datum/shuttle/autodock/web_shuttle/shuttle = shuttles_shuttles()[shuttle_tag]
	if(!istype(shuttle))
		return // console_refusal() already logs the missing link

	var/list/R = shuttle.web_master.get_available_routes()
	for(var/i = 1 to length(R))
		var/datum/shuttle_route/route = R[i]
		var/travel_time = null
		var/travel_modifier = shuttle.flight_time_modifier
		if(route.travel_time == 0)
			travel_time = "Instant"
		else if( (route.travel_time * travel_modifier) >= 1 MINUTE)
			travel_time = "[ (route.travel_time * travel_modifier) / (1 MINUTE)] minute\s"
		else
			travel_time = "[ (route.travel_time * travel_modifier) / (1 SECOND)] second\s"
		routes.Add(list(list("name" = html_encode(capitalize(route.display_route(shuttle.web_master.current_destination()) )), "index" = i, "travel_time" = travel_time)))

	var/shuttle_location = shuttle.web_master.current_destination().name // Destination related, not loc.
	var/future_location = null
	if(shuttle.web_master.future_destination())
		future_location = shuttle.web_master.future_destination().name

	var/shuttle_state
	switch(shuttle.moving_status)
		if(SHUTTLE_IDLE)
			shuttle_state = "idle"
		if(SHUTTLE_WARMUP)
			shuttle_state = "warmup"
		if(SHUTTLE_INTRANSIT)
			shuttle_state = "in_transit"

	// For the progress bar.
	var/elapsed_time = world.time - shuttle.depart_time
	var/total_time = shuttle.arrive_time - shuttle.depart_time
	var/percent_finished = 0

	if(total_time) // Need to check or we might divide by zero.
		percent_finished = (elapsed_time / total_time) * 100

	var/list/doors = list()
	for(var/obj/machinery/door/airlock/A as anything in linked_doors)
		doors[my_doors[A.id_tag]] = list("bolted" = is_bolted(A), "open" = !A.density)

	var/list/sensors /*: list(text = list(text = null|num|text)) */ = list()
	for(var/obj/machinery/shuttle_sensor/S as anything in linked_sensors)
		sensors[my_sensors[S.id_tag]] = S.air_list()

	data = list(
		"shuttle_location" = shuttle_location,
		"future_location" = future_location,
		"shuttle_state" = shuttle_state,
		"routes" = routes,
		"has_docking" = shuttle.shuttle_docking_controller ? TRUE : FALSE,
		"skip_docking" = !!shuttle.skip_docking_checks(),
		"is_moving" = shuttle.moving_status != SHUTTLE_IDLE,
		"docking_status" = shuttle.shuttle_docking_controller? shuttle.shuttle_docking_controller.get_docking_status() : null,
		"docking_override" = shuttle.shuttle_docking_controller ? !!shuttle.shuttle_docking_controller.override_enabled : FALSE,
		"is_in_transit" = shuttle.has_arrive_time(),
		"travel_progress" = between(0, percent_finished, 100),
		"time_left" = round( (total_time - elapsed_time) / 10),
		"can_cloak" = shuttle.can_cloak ? 1 : 0,
		"cloaked" = shuttle.cloaked ? 1 : 0,
		"can_autopilot" = shuttle.can_autopilot ? 1 : 0,
		"autopilot" = shuttle.autopilot ? 1 : 0,
		"can_rename" = shuttle.can_rename ? 1 : 0,
		"doors" = doors,
		"sensors" = sensors,
		"subtemplate" = tgui_subtemplate,
	)

	return data

/obj/machinery/computer/shuttle_control/web/console_refusal(mob/user)
	. = ..()
	if(.)
		return
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]
	if(!istype(WS))
		// a requirement is read on every check: the misconfiguration goes to the shuttle log, not to every admin each time
		log_shuttle("ERROR: Shuttle computer ([src]) ([shuttle_tag]) could not find their shuttle in the shuttles list.")
		return /datum/msg/req_silent
	if(WS.moving_status != SHUTTLE_IDLE)
		return "[WS.visible_name] is busy moving."

/obj/machinery/computer/shuttle_control/web/proc/ui_act_rename_command(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]
	WS.rename_shuttle(user)

/obj/machinery/computer/shuttle_control/web/proc/ui_act_dock_command(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]
	if(WS.autopilot)
		to_chat(user, span_warning("The autopilot must be disabled before you can control the vessel manually."))
		return
	WS.dock()

/obj/machinery/computer/shuttle_control/web/proc/ui_act_undock_command(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]
	if(WS.autopilot)
		to_chat(user, span_warning("The autopilot must be disabled before you can control the vessel manually."))
		return
	WS.undock()

/obj/machinery/computer/shuttle_control/web/proc/ui_act_toggle_cloaking(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]
	if(!WS.can_cloak)
		return
	assign_cloaked(WS, !get_cloaked(WS))
	if(get_cloaked(WS))
		to_chat(user, span_danger("Ship stealth systems have been activated. The station will not be warned of our arrival."), type = MESSAGE_TYPE_INFO)
	else
		to_chat(user, span_danger("Ship stealth systems have been deactivated. The station will be warned of our arrival."), type = MESSAGE_TYPE_INFO)

/obj/machinery/computer/shuttle_control/web/proc/ui_act_toggle_autopilot(datum/act/op/A) as null
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]
	WS.adjust_autopilot(!WS.autopilot)

/obj/machinery/computer/shuttle_control/web/proc/ui_act_traverse(datum/act/op/A, traverse as num) as num
	var/mob/user = A.actor
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[shuttle_tag]

	var/index = traverse
	var/datum/shuttle_route/new_route = LAZYACCESS(WS.web_master.current_destination().routes, index)
	if(!istype(new_route))
		message_admins("ERROR: Shuttle computer was asked to traverse a nonexistant route.")
		return

	if(A.step_value("k398") == "Cancel" || A.step_value("k402") == "Cancel")
		return TRUE

	var/datum/shuttle_destination/target_destination = new_route.get_other_side(WS.web_master.current_destination())
	if(!istype(target_destination))
		message_admins("ERROR: Shuttle computer was asked to travel to a nonexistant destination.")
		return

	rel_set(WS, nameof(/datum/shuttle/autodock::next_location), target_destination.my_landmark())
	if(!can_move(WS, user))
		return

	rel_set(WS.web_master, nameof(/datum/shuttle_web_master::future_destination), target_destination)
	to_chat(user, span_notice("[WS.visible_name] flight computer received command."))
	WS.web_master.reset_autopath() // Deviating from the path will almost certainly confuse the autopilot, so lets just reset its memory.

	var/travel_time = new_route.travel_time * WS.flight_time_modifier
	// TODO - Leshana - Change this to use proccess stuff of autodock!
	if(new_route.interim && new_route.travel_time)
		WS.long_jump(target_destination.my_landmark(), new_route.interim, travel_time / 10)
	else
		WS.short_jump(target_destination.my_landmark())

/// The vessel cannot be driven by hand while the autopilot flies it or the engines charge (the questions of the traverse button are not asked of a refused one).
/obj/machinery/computer/shuttle_control/web/proc/traverse_ready(datum/act/op/A) as text
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[read_once(shuttle_tag)]
	if(!istype(WS))
		return null // the button's gate says the link is missing
	if(WS.autopilot)
		return span_warning("The autopilot must be disabled before you can control the vessel manually.")
	if(COOLDOWN_TIMELEFT(WS, drive_cooldown) > 0)
		return span_red("The ship's drive is inoperable while the engines are charging.")
	return null

/// The shuttle is docked: the pilot is told so and may force the launch.
/obj/machinery/computer/shuttle_control/web/proc/traverse_docked(datum/act/op/A) as num
	var/datum/shuttle/autodock/web_shuttle/WS = shuttles_shuttles()[read_once(shuttle_tag)]
	return istype(WS) && !(WS.skip_docking_checks() || WS.check_undocked())

/// A forced launch is asked to be sure about.
/obj/machinery/computer/shuttle_control/web/proc/traverse_force_asked(datum/act/op/A) as num
	return A.step_value("k398") == "Force Launch"

// Props, for now.
/obj/structure/flight_left
	name = "flight computer meters"
	desc = "You hope the pilot knows what this does."
	icon = 'icons/obj/flight_computer.dmi'
	icon_state = "left"
	density = TRUE
	anchored = TRUE

/obj/structure/flight_right
	name = "flight computer panel"
	desc = "Probably shouldn't open it."
	icon = 'icons/obj/flight_computer.dmi'
	icon_state = "right"
	density = TRUE
	anchored = TRUE

//An object for creating a shuttle destination to dynamically loaded maps
/obj/shuttle_connector
	name = "shuttle connector"
	var/shuttle_name					/* Text name of the shuttle to connect to */ //: text|null
	var/list/destinations /* Make sure this STARTS with a destination that builds a route to one that always exists as an anchor. */ //: list(path /datum/shuttle_destination)

/obj/shuttle_connector/proc/observe_shuttle_routes() as null
	observe(SSshuttles, /datum/notice/observer_shuttle_added, src, then(PROC_REF(setup_routes)))

// This is called whenever a shuttle is initialized.  If its our shuttle, do our thing!
/obj/shuttle_connector/proc/setup_routes(datum/notice/observer_shuttle_added/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/new_shuttle = A.shuttle
	var/datum/shuttle/autodock/web_shuttle/ES = shuttles_shuttles()[shuttle_name]
	if(ES != new_shuttle)
		return // Its not our shuttle! Ignore!
	if(destinations && istype(ES))
		var/datum/shuttle_web_master/WM = ES.web_master

		for(var/new_dest in destinations)
			var/datum/shuttle_destination/D = new new_dest(WM)
			rel_add(WM, nameof(WM.destinations), D)

			for(var/type_to_link in D.routes_to_make)
				var/travel_delay = LAZYACCESS(D.routes_to_make, type_to_link)
				D.link_destinations(WM.get_destination_by_type(type_to_link), D.preferred_interim_tag, travel_delay)
	else
		WARNING("[log_info_line()]'s shuttle [global.log_info_line(ES)] initialized but destinations:[destinations]")

	spent(src)

//A sensor for detecting air outside shuttles! Handy, that.
/obj/machinery/shuttle_sensor
	desc = "Reads the air outside a shuttle's door."
	name = "environment sensor"
	icon = 'icons/obj/airlock_machines.dmi'
	icon_state = "airlock_sensor_standby"
	var/id_tag as text|null

// Its periodic work: work_step() while it is started (code/library/machine/started_work.dm).
CAPABILITIES(/obj/machinery/shuttle_sensor)
	started_work(step = PROC_REF(work_step))

/obj/machinery/shuttle_sensor/proc/work_step(datum/act/timer/A) as num
	return PROCESS_KILL //nty

/obj/machinery/shuttle_sensor/proc/air_list() as /list /*returns: list(text = null|num|text)*/
	. = list("reading" = FALSE, "pressure" = null, GAS_N2 = null, GAS_O2 = null, GAS_CO2 = null, GAS_PHORON = null, GAS_CH4 = null, "other" = null, "temp" = null)
	var/turf/T = get_step(src,dir)

	if(isnull(T))
		return

	var/list/aircontents /*: list(text = num|text) */
	var/datum/gas_mixture/environment = T.return_air()
	var/pressure = environment.return_pressure()
	var/total_moles = environment.total_moles()

	if(total_moles)
		var/o2_level = LINDA_GAS_AMT(environment, GAS_O2)/total_moles
		var/n2_level = LINDA_GAS_AMT(environment, GAS_N2)/total_moles
		var/co2_level = LINDA_GAS_AMT(environment, GAS_CO2)/total_moles
		var/phoron_level = LINDA_GAS_AMT(environment, GAS_PHORON)/total_moles
		var/methane_level = LINDA_GAS_AMT(environment, GAS_CH4)/total_moles
		var/unknown_level =  1-(o2_level+n2_level+co2_level+phoron_level+methane_level)
		aircontents = list(\
			"pressure" = "[round(pressure, 0.1)]",\
			GAS_N2 = "[round(n2_level*100, 0.1)]",\
			GAS_O2 = "[round(o2_level*100, 0.1)]",\
			GAS_CO2 = "[round(co2_level*100, 0.1)]",\
			GAS_PHORON = "[round(phoron_level*100, 0.01)]",\
			GAS_CH4 = "[round(methane_level*100, 0.01)]",\
			"other" = "[round(unknown_level, 0.01)]",\
			"temp" = "[round(environment.return_temperature()-T0C, 0.1)]",\
			"reading" = TRUE\
			)

	if(aircontents)
		return aircontents

CAPABILITIES(/obj/machinery/computer/shuttle_control/web)
	setup(PROC_REF(bind_mapped_doors_and_sensors))
	ref_many(nameof(linked_doors))
	ref_many(nameof(linked_sensors))
	op("rename_command", ui_act("rename_command"), then(PROC_REF(ui_act_rename_command)))
	op("dock_command", ui_act("dock_command"), then(PROC_REF(ui_act_dock_command)))
	op("undock_command", ui_act("undock_command"), then(PROC_REF(ui_act_undock_command)))
	op("toggle_cloaking", ui_act("toggle_cloaking"), then(PROC_REF(ui_act_toggle_cloaking)))
	op("toggle_autopilot", ui_act("toggle_autopilot"), then(PROC_REF(ui_act_toggle_autopilot)))
	op("traverse", ui_act("traverse", arg("traverse", num())), needs(req(PROC_REF(traverse_ready))),
		asks(/datum/prompt/choice, fields = list("question" = "The shuttle is currently docked! Please undock before continuing.", "title" = "Error", "choices" = list("Cancel","Force Launch"), "buttons" = TRUE, "timeout" = 0), step = "k398", when_proc = PROC_REF(traverse_docked)),
		asks(/datum/prompt/choice, fields = list("question" = "Forcing a shuttle launch while docked may result in severe injury, death and/or damage to property. Are you sure you wish to continue?", "title" = "Force Launch", "choices" = list("Force Launch", "Cancel"), "buttons" = TRUE, "timeout" = 0), step = "k402", when_proc = PROC_REF(traverse_force_asked)),
		then(PROC_REF(ui_act_traverse)))
	op("register_helmet", item(/obj/item/clothing/head/pilot), priority(OP_PRIORITY_DEFAULT - 1), label("Register helmet"), when(req(PROC_REF(has_shuttle_holds))), then(PROC_REF(interaction_register_helmet)))

/datum/prompt/text/web_shuttle_name
	title = "Rename Shuttle"
	question = "Please enter a new name for this vessel. Note that you can only set its name once, so choose wisely."
	timeout = 0

/datum/shuttle/autodock/web_shuttle/proc/rename_shuttle_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = rename_shuttle_apply(A)
	SStgui.update_uis(src)

/datum/shuttle/autodock/web_shuttle/proc/rename_shuttle_apply(datum/act/request/A) as null
	return rename_shuttle_stage(A.request.answerer, A.request.value, TRUE)

CAPABILITIES(/obj/shuttle_connector)
	setup(PROC_REF(observe_shuttle_routes))
