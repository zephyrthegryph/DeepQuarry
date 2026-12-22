/datum/flight_operations_ui
	var/tmp/datum/host
	var/tmp/datum/flight_vessel/forced_vessel

/datum/flight_operations_ui/New(new_host /*: /datum */, datum/flight_vessel/new_forced_vessel = null)
	..()
	rel_set(src, nameof(host), new_host)
	rel_set(src, nameof(forced_vessel), new_forced_vessel)

/datum/flight_operations_ui/tgui_host()
	return host()

/datum/flight_operations_ui/tgui_state(mob/user)
	if(forced_vessel())
		return ADMIN_STATE(R_ADMIN | R_EVENT | R_DEBUG)
	return GLOB.tgui_default_state

CAPABILITIES(/datum/flight_operations_ui)
	ref_one(nameof(host), /datum)
	ref_one(nameof(forced_vessel), /datum/flight_vessel)
	interface("FlightOperations", title = "Flight Operations")
	ui_shape(vessel = schema_text(), vessel_destination_id = nullable(schema_text()), docked_port_id = nullable(schema_text()), server_time = num(), destinations = list_of(row(id = schema_text(), name = schema_text(), description = schema_text(), kind = enum(list("system", "surface", "station", "vessel", "orbit", "expedition")), scene_role = enum(list("celestial", "orbital", "docked")), orbit_parent_id = nullable(schema_text()), docked_port_id = nullable(schema_text()), docked_host_id = nullable(schema_text()), orbit_radius = num(), orbit_period = num(), orbit_phase = num(), orbit_inclination = num(), body_radius = num(), body_color = schema_text(), latitude = nullable(num()), longitude = nullable(num()), compatible = bool(), materialized = bool(), is_current = bool())), plan = nullable(row(id = schema_text(), destination_id = nullable(schema_text()), origin_id = nullable(schema_text()), destination = nullable(schema_text()), state = int(), state_name = schema_text(), failure = nullable(schema_text()), eta = num(), departure_at = num(), arrival_at = num(), generation_progress = num(), generation_stage = nullable(schema_text()))), contracts = list_of(row(title = schema_text(), briefing = schema_text(), base = num(), medium = num(), high = num())), expedition = nullable(row(title = schema_text(), payout = num(), phase = schema_text(), roster = schema_text(), tasks = list_of(row(text = schema_text(), progress = schema_text(), required = bool(), state = num(), bonus = num())), name = schema_text(), objective = schema_text(), progress = schema_text(), infrastructure = nullable(schema_text()), materialized = bool())))
	op("jump", ui_act("jump", arg("destination_id", schema_text(4096))), then(PROC_REF(ui_act_jump)))
	op("select_destination", ui_act("select_destination", arg("destination_id")), then(PROC_REF(ui_act_select_destination)))
	op("engage", ui_act("engage"), then(PROC_REF(ui_act_engage)))
	op("abort", ui_act("abort"), then(PROC_REF(ui_act_abort)))
	op("contract", ui_act("contract", arg("choice", schema_text(128)), arg("band", schema_text(16))), then(PROC_REF(accept_contract)))
	op("crew", ui_act("crew"), then(PROC_REF(register_crew)))
	op("abandon_expedition", ui_act("abandon_expedition"), then(PROC_REF(ui_act_abandon_expedition)))
	op("toggle_engines", ui_act("toggle_engines"), then(PROC_REF(ui_act_toggle_engines)))
	op("thrust_limit", ui_act("thrust_limit", arg("value", num())), then(PROC_REF(ui_act_thrust_limit)))

/datum/flight_operations_ui/ui_watch_data(datum/tgui/ui)
	..()
	ui.watch_data(ui.user, list(MOB_KEY_LOC))

/datum/flight_operations_ui/ui_prepare(mob/user, datum/tgui/ui)
	if(istype(host(), /obj/machinery/computer/cutter_navigation))
		var/obj/machinery/computer/cutter_navigation/N = host()
		if(!N.craft())
			to_chat(user, span_warning("Launch from the local pilot console first."))
			return FALSE
		return TRUE
	if(!resolve_vessel())
		to_chat(user, span_warning("Flight Operations cannot identify this console's vessel."))
		return FALSE
	return TRUE

/datum/flight_operations_ui/proc/resolve_ship() as /obj/effect/overmap/visitable/ship
	if(istype(host(), /obj/machinery/computer/ship))
		var/obj/machinery/computer/ship/console = host()
		if(!console.linked())
			console.sync_linked()
		return console.linked()
	if(istype(host(), /obj/machinery/computer/shuttle_control/explore))
		var/obj/machinery/computer/shuttle_control/explore/console = host()
		var/datum/shuttle/autodock/overmap/shuttle = shuttles_shuttles()[console.shuttle_tag]
		return shuttle?.myship()
	return null

/datum/flight_operations_ui/proc/resolve_vessel() as /datum/flight_vessel
	if(istype(host(), /obj/machinery/computer/cutter_navigation))
		return null
	if(forced_vessel())
		return forced_vessel()
	var/obj/effect/overmap/visitable/ship/ship = resolve_ship()
	return SSflight?.vessel_for_ship(ship) || SSflight?.register_vessel(ship)

/datum/flight_operations_ui/proc/serialize_destinations(datum/flight_vessel/viewing_vessel, datum/shuttle/constructed/cutter = null) as /list /*returns: list(list(text = null|num|text))*/
	var/list/destination_data /*: list(list(text = null|num|text)) */ = list()
	var/obj/effect/overmap/visitable/ship/viewing_ship = viewing_vessel?.ship()
	for(var/id in SSflight.destinations)
		var/datum/flight_destination/destination = SSflight.destinations[id]
		if(!destination?.discovered || (destination.kind != FLIGHT_DEST_SYSTEM && !destination.is_available()))
			continue
		var/list/render_data /*: list(text = null|num|text) */ = list(
			"id" = destination.id,
			"name" = destination.name,
			"description" = destination.description,
			"kind" = destination.kind,
			"scene_role" = "orbital",
			"orbit_parent_id" = destination.orbit_parent_id,
			"docked_port_id" = null,
			"docked_host_id" = null,
			"orbit_radius" = destination.orbit_radius,
			"orbit_period" = destination.orbit_period,
			"orbit_phase" = destination.orbit_phase,
			"orbit_inclination" = destination.orbit_inclination,
			"body_radius" = destination.body_radius,
			"body_color" = destination.body_color,
			"latitude" = destination.surface_latitude,
			"longitude" = destination.surface_longitude,
			"compatible" = cutter ? !!(destination.expedition() && (!destination.expedition().contract_ship || destination.expedition().contract_ship == cutter) && !destination.expedition().assigned_shuttle() && !destination.expedition().assigned_flight_vessel() && !cutter.transit) : !destination.expedition()?.contract_ship && (!destination.expedition()?.assigned_flight_vessel() || destination.expedition()?.assigned_flight_vessel() == viewing_vessel) && viewing_vessel.has_capabilities(destination.required_capabilities),
			"materialized" = !destination.expedition() || destination.expedition().z_level > 0,
			"is_current" = cutter ? cutter.berth?.destination() == destination : destination.target() == viewing_ship,
		)
		if(destination.kind == FLIGHT_DEST_VESSEL)
			var/datum/flight_vessel/render_vessel = SSflight.vessel_for_ship(destination.target())
			var/is_carrier = istype(render_vessel?.ship(), /obj/effect/overmap/visitable/ship/exploration_carrier)
			var/datum/flight_port/render_port = is_carrier ? null : SSflight.ports[render_vessel?.docked_port_id]
			render_data["scene_role"] = render_port ? "docked" : "orbital"
			render_data["docked_port_id"] = render_port?.id
			render_data["docked_host_id"] = render_port?.host_destination_id
		if(destination.expedition())
			// Stations are selectable in the orbital scene even before survey.
			render_data["kind"] = FLIGHT_DEST_STATION
			render_data["orbit_radius"] = 7 + (length(destination_data) % 3)
			render_data["orbit_phase"] = length(destination_data) * 137.5
			render_data["orbit_period"] = 45 MINUTES
		destination_data += list(render_data)
	if(cutter)
		destination_data += list(list("id" = "cutter-home", "name" = "Launch sector", "kind" = FLIGHT_DEST_STATION,
			"description" = "Return to the construction berth.", "scene_role" = "orbital", "body_color" = "#75dbff",
			"body_radius" = 1, "orbit_parent_id" = "system-vir", "orbit_radius" = 10, "orbit_phase" = 0, "orbit_period" = 2 HOURS, "orbit_inclination" = 0,
			"is_current" = !cutter.berth, "compatible" = !cutter.transit, "materialized" = TRUE))
	return destination_data

/// /datum/flight_operations_ui's window data.
/datum/flight_operations_ui/ui_data(datum/act/eval/A)
	var/datum/flight_vessel/vessel = resolve_vessel()
	var/obj/effect/overmap/visitable/ship/ship = vessel?.ship()
	var/list/data = list(
		"vessel" = vessel?.name || "Unlinked vessel",
		"vessel_destination_id" = SSflight?.destination_for_target(ship)?.id,
		"docked_port_id" = vessel?.docked_port_id,
		"destinations" = list(),
		"plan" = null,
		"expedition" = null,
		"contracts" = list(),
		"server_time" = TIME_NOW(CLOCK_WORLD),
	)
	if(istype(host(), /obj/machinery/computer/cutter_navigation))
		var/obj/machinery/computer/cutter_navigation/N = host()
		var/datum/shuttle/constructed/S = N.craft()
		if(S)
			data["vessel"] = "[S.name] · [S.report]"
			data["vessel_destination_id"] = S.berth?.destination()?.id || "cutter-home"
			data["destinations"] = serialize_destinations(null, S)
			contract_data(data, S.assignment, !S.transit && !S.berth)
		return data
	if(!vessel)
		return data
	data["destinations"] = serialize_destinations(vessel)
	var/datum/flight_plan/plan = vessel.active_plan
	if(plan)
		data["plan"] = list(
			"id" = plan.id,
			"destination_id" = plan.destination()?.id,
			"origin_id" = plan.origin()?.id || vessel.orbit_parent_id,
			"destination" = plan.destination()?.name,
			"state" = plan.state,
			"state_name" = plan.state_name(),
			"failure" = plan.failure_reason,
			"eta" = max(0, plan.estimated_arrival_at - world.time),
			"departure_at" = plan.departure_at,
			"arrival_at" = plan.estimated_arrival_at,
			"generation_progress" = plan.generation_progress,
			"generation_stage" = plan.generation_stage,
		)
	contract_data(data, vessel.active_expedition(), !vessel.active_plan && !SSexpedition.plot_refusal(vessel))
	return data

/datum/flight_operations_ui/proc/contract_data(list/data, datum/expedition_site/active_expedition, available as num) as null
	if(!active_expedition && available)
		data["contracts"] = SSexpedition.contract_board()
	if(active_expedition && !QDELETED(active_expedition))
		var/datum/expedition_mission/M = active_expedition.mission
		data["expedition"] = list(
			"title" = M?.name || "Visit",
			"payout" = M?.reward_cash || 0,
			"phase" = M?.state == EXP_MISSION_FAILED ? "Failed" : active_expedition.rewarded ? "Complete" : active_expedition.deployed_at ? "Deployed" : active_expedition.z_level ? "Ready for arrival" : "Planned",
			"roster" = length(active_expedition.participants) ? english_list(active_expedition.participants) : "Unregistered",
			"tasks" = M?.objective_rows() || list(),
			"name" = active_expedition.name,
			"objective" = active_expedition.mission?.objective_text() || "Reach the surveyed site.",
			"progress" = active_expedition.mission?.progress_text() || "Awaiting departure",
			"infrastructure" = active_expedition.generated_station_status_text(),
			"materialized" = active_expedition.z_level > 0,
		)

/datum/flight_operations_ui/proc/navigation_craft() as /datum/shuttle/constructed
	var/obj/machinery/computer/cutter_navigation/N = host()
	return istype(N) ? N.craft() : null

/datum/flight_operations_ui/proc/crew_access(mob/user) as num
	var/obj/machinery/computer/N = host()
	return istype(N) && isliving(user) && N.Adjacent(user) && !user.incapacitated() && N.operable() && N.allowed(user)

/datum/flight_operations_ui/proc/accept_contract(datum/act/op/A, choice as text, band as text) as num
	if(!crew_access(A.actor))
		return FALSE
	var/datum/flight_vessel/V = resolve_vessel()
	if(V?.active_plan)
		return FALSE
	var/atom/console = host()
	return !!SSexpedition.plot_for_vessel(A.actor, V, console, choice, band, navigation_craft())

/datum/flight_operations_ui/proc/register_crew(datum/act/op/A) as num
	if(!crew_access(A.actor))
		return FALSE
	var/datum/expedition_site/S = navigation_craft()?.assignment || resolve_vessel()?.active_expedition()
	if(!S || S.rewarded || S.mission?.state != EXP_MISSION_ACTIVE || (A.actor in S.participants))
		return FALSE
	rel_add(S, nameof(S.participants), A.actor)
	return TRUE

/datum/flight_operations_ui/proc/ui_gate(datum/act/op/A) as num
	var/datum/flight_vessel/vessel = resolve_vessel()
	if(!vessel)
		return FALSE
	return TRUE

/datum/flight_operations_ui/proc/ui_act_jump(datum/act/op/A, destination_id as text) as num
	var/mob/user = A.actor
	if(istype(host(), /obj/machinery/computer/cutter_navigation))
		var/obj/machinery/computer/cutter_navigation/N = host()
		if(!isliving(user) || !N.Adjacent(user) || user.incapacitated() || !N.operable() || !N.allowed(user))
			return FALSE
		var/datum/shuttle/constructed/S = N.craft()
		if(!S?.plot(destination_id))
			to_chat(user, span_warning("Jump unavailable. [S?.report]"))
		return TRUE
	if(!ui_gate(A))
		return FALSE
	var/datum/flight_vessel/vessel = resolve_vessel()
	if(vessel.active_plan)
		if(vessel.active_plan.state != FLIGHT_PLAN_DRAFT)
			return FALSE
		SSflight.plans -= vessel.active_plan.id
		own_clear(vessel, nameof(/datum/flight_vessel::active_plan), OWN_DELETE)
	var/datum/flight_plan/jump_plan = SSflight.create_plan(vessel, destination_id)
	if(!jump_plan || !jump_plan.start())
		to_chat(user, span_warning("The jump could not be initiated."))
		return TRUE
	to_chat(user, span_notice("Jump sequence engaged for [jump_plan.destination().name]."))
	return TRUE

/datum/flight_operations_ui/proc/ui_act_select_destination(datum/act/op/A, destination_id as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/datum/flight_vessel/vessel = resolve_vessel()
	if(vessel.active_plan)
		if(vessel.active_plan.state != FLIGHT_PLAN_DRAFT)
			return FALSE
		SSflight.plans -= vessel.active_plan.id
		own_clear(vessel, nameof(/datum/flight_vessel::active_plan), OWN_DELETE)
	var/datum/flight_plan/plan = SSflight.create_plan(vessel, destination_id)
	if(!plan)
		to_chat(user, span_warning("The selected destination cannot be added to this vessel's flight plan."))
	return TRUE

/datum/flight_operations_ui/proc/ui_act_engage(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/datum/flight_vessel/vessel = resolve_vessel()
	if(!vessel.active_plan?.start())
		to_chat(user, span_warning("The flight plan could not be engaged."))
	return TRUE

/datum/flight_operations_ui/proc/ui_act_abort(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	var/datum/flight_vessel/vessel = resolve_vessel()
	vessel.active_plan?.request_abort()
	return TRUE

/datum/flight_operations_ui/proc/ui_act_abandon_expedition(datum/act/op/A) as num
	if(!crew_access(A.actor))
		return FALSE
	return SSexpedition.abandon_assignment(A.actor, resolve_vessel(), navigation_craft())

/datum/flight_operations_ui/proc/ui_act_toggle_engines(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	var/datum/flight_vessel/vessel = resolve_vessel()
	if(!vessel.ship())
		return FALSE
	vessel.ship().engines_state = !vessel.ship().engines_state
	for(var/datum/ship_engine/engine in vessel.ship().engines)
		if(vessel.ship().engines_state == !engine.is_on())
			engine.toggle()
	return TRUE

/datum/flight_operations_ui/proc/ui_act_thrust_limit(datum/act/op/A, value as num) as num
	if(!ui_gate(A))
		return FALSE
	var/datum/flight_vessel/vessel = resolve_vessel()
	if(!vessel.ship())
		return FALSE
	vessel.ship().thrust_limit = clamp(value / 100, 0, 1)
	for(var/datum/ship_engine/engine in vessel.ship().engines)
		engine.set_thrust_limit(vessel.ship().thrust_limit)
	return TRUE

/obj/machinery/computer/ship
	desc = "A ship console."
	var/datum/flight_operations_ui/flight_operations_ui

CAPABILITIES(/obj/machinery/computer/ship)
	ref_many(nameof(viewers))
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)
	owns_one(nameof(flight_operations_ui), /datum/flight_operations_ui)
	// The buttons every ship console's window has (code/content/overmap/ships/computers/ship.dm).
	extend(TAG_UI, needs(req(PROC_REF(controls_refusal))))
	op("sync", ui_act("sync"), then(PROC_REF(ui_act_sync)))
	op("close", ui_act("close"), then(PROC_REF(ui_act_close)))
	op("topic_sync", topic("sync"), then(PROC_REF(topic_sync)))
	op("ship_silicon_use", remote(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), needs(req_is(nameof(ai_control), TRUE, because = MSG(ship/ai_denied))), then(PROC_REF(ship_silicon_use)))
	op("ship_ghost_view", observer(), priority(OP_PRIORITY_DEFAULT - 1), label("View"), then(PROC_REF(ship_ghost_view)))
	op("ship_console_use", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), needs(req(PROC_REF(ship_access_holds)), any_of(req_actor_kind(/mob/living/silicon, not = TRUE, because = MSG(ship/access_denied)), req_is(nameof(ai_control), TRUE, because = MSG(ship/access_denied)))), then(PROC_REF(interaction_use)))
	ref_one(nameof(linked))

/// Helm and navigation consoles show the Flight Operations UI.
/obj/machinery/computer/ship/proc/flight_operations() as /datum/flight_operations_ui
	if(!flight_operations_ui)
		rel_set(src, nameof(flight_operations_ui), new /datum/flight_operations_ui(src))
	return flight_operations_ui

/obj/machinery/computer/ship/helm/ui_redirect(mob/user)
	return flight_operations()

/obj/machinery/computer/ship/navigation/ui_redirect(mob/user)
	return flight_operations()

/obj/machinery/computer/shuttle_control/explore
	var/datum/flight_operations_ui/flight_operations_ui

CAPABILITIES(/obj/machinery/computer/shuttle_control/explore)
	owns_one(nameof(flight_operations_ui), /datum/flight_operations_ui)
	op("plot_expedition", ui_act("plot_expedition"), needs(req(PROC_REF(plot_refusal)), req(PROC_REF(plot_can_interact), silent = TRUE)),
		asks(/datum/prompt/choice, fields = list("question" = "Select an expedition contract", "title" = "Flight Operations", "choices" = computed(PROC_REF(plot_contract_choices)), "timeout" = 0), step = "k105"),
		asks(/datum/prompt/choice, fields = list("question" = "Select a threat band", "title" = "Flight Operations", "choices" = computed(PROC_REF(plot_band_choices)), "timeout" = 0), step = "k109"),
		then(PROC_REF(ui_act_plot_expedition)))
	op("pick", ui_act("pick"), then(PROC_REF(ui_act_pick)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/shuttle_console/explore))

/obj/machinery/computer/shuttle_control/explore/ui_redirect(mob/user)
	if(!flight_operations_ui)
		rel_set(src, nameof(flight_operations_ui), new /datum/flight_operations_ui(src))
	return flight_operations_ui



/// Accessor for the host var.
/datum/flight_operations_ui/proc/host() as /datum
	return host

/// Accessor for the forced_vessel var.
/datum/flight_operations_ui/proc/forced_vessel() as /datum/flight_vessel
	return forced_vessel
