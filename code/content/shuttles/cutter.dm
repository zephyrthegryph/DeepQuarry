// A player-built deck has a permanent backing grid, independent of map landmarks.
// It docks at a generated station through the generic grid route and dock transaction
// (start_grid_flight()'s grid_route, then grid_dock): runtime/docs/flight_contract.md.
/datum/shuttle/constructed
	name = "Expedition cutter"
	var/tmp/mob/controller
	var/tmp/datum/flight_plan/transit
	var/tmp/datum/flight_plan/berth
	var/report = "Home sector" as text
	/// CUTTER_FREE, CUTTER_DOCKING, CUTTER_DOCKED or CUTTER_UNDOCKING.
	var/dock_state = CUTTER_FREE as text
	/// The station this ship is docking at, docked at or leaving, and the berth turf its origin sits on there.
	var/tmp/datum/expedition_site/dock_site
	var/tmp/turf/dock_turf
	/// Signed tiles from dock_turf to the exterior cell the ship arrives and leaves the berth by (outward from the outer port).
	var/dock_dx = 0 as num
	var/dock_dy = 0 as num
	/// Approach assists left on the current leg.
	var/dock_retries = 0 as num

/datum/shuttle/constructed/proc/navigation_changed(datum/act/A) as null
	flight_charts_changed()
	SStgui?.refresh_interface("FlightOperations")

CAPABILITIES(/datum/shuttle/constructed)
	on_change(nameof(report), ANY, then(PROC_REF(navigation_changed)))
	on_change(nameof(controller), ANY, then(PROC_REF(navigation_changed)))
	ref_one(nameof(controller))
	owns_one(nameof(transit))
	owns_one(nameof(berth))
	ref_one(nameof(dock_site), /datum/expedition_site)
	ref_one(nameof(dock_turf))

/// The connected deck fixed at launch: every backing turf the native grid assigns to this ship, from its origin.
/datum/shuttle/constructed/hull_turfs()
	var/list/deck /*: list(/turf) */ = list()
	var/turf/origin = flight_grid_origin(ship = src)
	if(!origin || flight_grid_owner(tile = origin) != src)
		return deck
	var/list/seen /*: list(/turf = num) */ = list()
	seen[origin] = TRUE
	deck += origin
	var/index = 1
	while(index <= length(deck))
		var/turf/T = deck[index++]
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(T, direction)
			if(neighbor && !seen[neighbor] && flight_grid_owner(tile = neighbor) == src)
				seen[neighbor] = TRUE
				deck += neighbor
	return deck

/// The player-built ships docking at, docked at or leaving a berth on one of `levels` (a generated station's
/// decks). Each is an occupant of that station: release_site() never retires the station under it.
/proc/grid_ships_docked_on(list/levels /*: list(num) */) as /list /*returns: list(/datum/shuttle/constructed)*/
	. = list()
	for(var/name in shuttles_shuttles())
		var/datum/shuttle/constructed/S = shuttles_shuttles()[name]
		if(istype(S) && S.dock_state != CUTTER_FREE && S.dock_site && (S.dock_site.z_level in levels))
			. += S

/datum/shuttle/constructed/proc/commission(turf/anchor) as num
	if(!anchor || flight_grid_owner(tile = anchor))
		return FALSE
	var/list/hull /*: list(/turf) */ = list(anchor)
	var/list/engines /*: list(/obj/structure/shuttle/engine/propulsion) */ = list()
	var/index = 1
	while(index <= length(hull))
		var/turf/T = hull[index++]
		if(!istype(get_area(T), /area/space) || istype(T, /turf/space) || flight_grid_owner(tile = T))
			return FALSE
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			var/obj/structure/shuttle/engine/propulsion/E = AM
			if(istype(E))
				engines += E
		for(var/direction in GLOB.cardinal)
			var/turf/neighbor = get_step(T, direction)
			if(!neighbor)
				return FALSE
			if(!istype(neighbor, /turf/space))
				hull |= neighbor
		if(length(hull) > 256)
			return FALSE
	if(!length(engines))
		return FALSE
	var/list/sections = hull
	var/dx = 0
	var/dy = 0
	var/duration = 1 SECOND
	if(!flight_grid_corridor(manual = TRUE, ship = src, anchor = anchor, hull = hull, destination = anchor, approach_x = dx, approach_y = dy, duration_ds = duration, source = anchor, sections = sections, departure_x = dx, departure_y = dy))
		return FALSE
	deck_size = length(hull)
	for(var/obj/structure/shuttle/engine/propulsion/E in engines)
		rel_add(src, nameof(drives), E)
	SSshuttles.register_shuttle(src)
	registered = TRUE
	log_world("Commissioned [name] at [COORD(anchor)] with [length(hull)] tiles and [length(engines)] drives.")
	return TRUE

/// Engine dir points down the exhaust. Side jets forward and aft of the
/// pivot produce opposite yaw. A jet cannot spend its thrust twice.
/datum/shuttle/proc/burn(lateral as num, forward as num, turn as num) as num
	var/turf/pivot = flight_grid_origin(ship = src)
	var/side = 0
	var/ahead = 0
	var/torque = 0
	var/scale = 1 / (1 + sqrt(deck_size) / 3)
	for(var/obj/structure/shuttle/engine/propulsion/E in drives)
		if(QDELETED(E) || !E.anchored || flight_grid_owner(tile = get_turf(E)) != src)
			continue
		var/xpush = (E.dir == WEST) - (E.dir == EAST)
		var/ypush = (E.dir == SOUTH) - (E.dir == NORTH)
		var/moment = xpush * (E.y - pivot.y)
		if(turn * moment > 0)
			torque += turn * min(2, abs(moment)) * scale
		else if(lateral * xpush > 0)
			side += xpush * scale
		else if(forward * ypush > 0)
			ahead += ypush * scale
	lateral = clamp(side, -1, 1)
	forward = clamp(ahead, -1, 1)
	turn = clamp(torque, -1, 1)
	return flight_pilot(ship = src, right = lateral, forward = forward, turn = turn)

/obj/structure/shuttle/engine/propulsion/vector
	name = "vector thruster"
	desc = "Hand-turn to aim the exhaust. Mount lateral jets ahead of or behind the local helm to turn."
	dir = SOUTH

CAPABILITIES(/obj/structure/shuttle/engine/propulsion/vector)
	setup(PROC_REF(link_drive))
	op("aim_jet", hand(), label("Turn nozzle"), then(PROC_REF(aim_jet)))

/obj/structure/shuttle/engine/propulsion/vector/proc/link_drive() as null
	var/datum/shuttle/S = flight_grid_owner(tile = get_turf(src))
	if(S)
		rel_add(S, nameof(S.drives), src)

/obj/structure/shuttle/engine/propulsion/vector/proc/aim_jet(datum/act/op/A) as null
	link_drive()
	set_dir(turn(dir, -90))
	to_chat(A.actor, span_notice("Exhaust now faces [dir2text(dir)]. [flight_grid_owner(tile = get_turf(src)) ? "Linked to this hull." : "Links automatically on launch."]"))

/obj/machinery/computer/shuttle_control/cutter
	name = "local pilot console"
	desc = "Launch a detached hull built in space. Install thrusters and a galaxy navigation console first. Maximum 256 connected tiles."
	skip_act = TRUE
	use_power = USE_POWER_OFF

/obj/machinery/computer/shuttle_control/cutter/proc/craft() as /datum/shuttle/constructed
	var/datum/shuttle/constructed/S = flight_grid_owner(tile = get_turf(src))
	return istype(S) ? S : null

/obj/machinery/computer/shuttle_control/cutter/console_refusal(mob/user)
	return helm_access_failure(user)

/obj/machinery/computer/shuttle_control/cutter/helm_refusal(datum/act/op/A)
	var/datum/shuttle/constructed/S = craft()
	if(S?.controller && S.controller != A.actor && helm_access(S.controller))
		return "The helm is occupied."
	return helm_access_failure(A.actor)

/obj/machinery/computer/shuttle_control/cutter/helm_flight_refusal(datum/act/op/A)
	var/datum/shuttle/constructed/S = craft()
	if(!S)
		return "Launch the hull first."
	switch(A.arg("command"))
		if("dock")
			return S.lock_refusal()
		if("return")
			return S.unlock_refusal()
	return null

/obj/machinery/computer/shuttle_control/cutter/helm_launch_refusal(datum/act/op/A)
	return craft() ? "Already in flight." : null

/obj/machinery/computer/shuttle_control/cutter/helm_launch(datum/act/op/A)
	var/datum/shuttle/constructed/S = new("Cutter [REF(src)]")
	if(!S.commission(get_turf(src)))
		qdel(S, TRUE)
		to_chat(A.actor, span_warning("Build on a detached deck in space with at least one thruster and at most 256 tiles."))
		return FALSE
	return TRUE

/obj/machinery/computer/shuttle_control/cutter/helm_axes(datum/act/op/A, lateral as num, forward as num, turn as num)
	var/datum/shuttle/constructed/S = craft()
	if(lateral || forward || turn)
		rel_set(S, nameof(S.controller), A.actor)
	else
		rel_clear(S, nameof(S.controller))
	return S.burn(lateral, forward, turn)

/obj/machinery/computer/shuttle_control/cutter/helm_control(datum/act/op/A, command as text)
	var/datum/shuttle/constructed/S = craft()
	switch(command)
		if("up", "down")
			if(S.transit || S.dock_state != CUTTER_FREE)
				return FALSE
			return change_deck(A.actor, S, command)
		if("dock")
			return S.lock_to_mate()
		if("return")
			return S.unlock_from_parent("pilot released the lock")
	return flight_dampen(ship = S)

/obj/machinery/computer/shuttle_control/cutter/ui_data_obj_machinery_computer_shuttle_control(mob/user, datum/tgui/ui, datum/tgui_state/state)
	var/datum/shuttle/constructed/S = craft()
	var/turf/anchor = S ? flight_grid_origin(ship = S) : get_turf(src)
	var/list/hull = list()
	var/list/points = list()
	return list("subtemplate" = "Cutter", "shuttle_state" = S ? "in_transit" : "idle", "can_launch" = !S,
		"helm" = list("manual" = !!S, "occupied" = !!(S?.controller && S.controller != user && helm_access(S.controller)),
		"origin" = "Commission detached hull", "destination" = S?.report || "Home sector", "reversible" = FALSE,
		"chart" = S ? flight_chart(ship = S, anchor = anchor, hull = hull, points = points) : null))

/obj/machinery/computer/cutter_navigation
	name = "galaxy navigation console"
	desc = "Select an expedition station to jump. Stop with the local helm first."
	icon_screen = "shuttle"
	use_power = USE_POWER_OFF
	var/datum/flight_operations_ui/navigation

CAPABILITIES(/obj/machinery/computer/cutter_navigation)
	owns_one(nameof(navigation))
	op("navigate", hand(), label("Plot jump"), needs(req_access()), then(PROC_REF(use_chart)))

/obj/machinery/computer/cutter_navigation/proc/use_chart(datum/act/op/A) as num
	tgui_interact(A.actor)
	return OP_OK

/obj/machinery/computer/cutter_navigation/ui_redirect(mob/user)
	if(!navigation)
		rel_set(src, nameof(navigation), new /datum/flight_operations_ui(src))
	return navigation

/obj/machinery/computer/cutter_navigation/proc/craft() as /datum/shuttle/constructed
	var/datum/shuttle/constructed/S = flight_grid_owner(tile = get_turf(src))
	return istype(S) ? S : null

/datum/shuttle/constructed/proc/plot(destination_id as text) as num
	if(transit)
		return FALSE
	if(destination_id == "cutter-home")
		if(dock_state != CUTTER_DOCKED)
			return FALSE
		var/refusal = leave_station("pilot plotted the launch sector")
		if(refusal)
			set_report(refusal)
			return FALSE
		return TRUE
	if(dock_state != CUTTER_FREE)
		set_report("Undock first.")
		return FALSE
	var/datum/flight_destination/D = SSflight.destination_by_id(destination_id)
	var/datum/expedition_site/site = D?.expedition()
	if(!site || (site.contract_ship && site.contract_ship != src) || !D.discovered || !D.is_available() || D == berth?.destination() || site.assigned_shuttle() || site.assigned_flight_vessel())
		return FALSE
	if(!site.z_level && length(D.active_plans))
		set_report("Another survey is underway.")
		return FALSE
	var/datum/flight_plan/P = new(null, null, D)
	rel_set(src, nameof(transit), P)
	set_report("Surveying [D.name]")
	if(!SSexpedition.materialize_site(site, P))
		rel_clear(src, nameof(transit))
		return FALSE
	after(src, 2 SECONDS, PROC_REF(arrive))
	return TRUE

/datum/shuttle/constructed/proc/arrive() as null
	if(!transit)
		return
	var/datum/flight_destination/D = transit.destination()
	if(!D || !D.is_available() || transit.generation_state == FLIGHT_GENERATION_FAILED)
		set_report("Survey failed.")
		log_world("CUTTER_DOCK: [name] survey of [D?.name || "a lost destination"] failed ([transit.generation_stage])")
		rel_clear(src, nameof(transit))
		return
	if(transit.generation_state != FLIGHT_GENERATION_READY)
		after(src, 1 SECOND, PROC_REF(arrive))
		return
	var/refusal = begin_docking(D.expedition())
	if(refusal)
		set_report(refusal)
		log_world("CUTTER_DOCK: [name] docking at [D.name] refused: [refusal]")
		rel_clear(src, nameof(transit))
		return
	set_report("Docking at [D.name]")

/// Why this hull cannot berth at `site`, or null. The berth is the station's port (berth_origin()): the
/// hull's edge, an airlock first, meets the outer door, and the whole footprint there must be clear as the
/// native sweep judges it. The lane out of it must be clear for at least one step (berth_lane()).
/datum/shuttle/constructed/proc/berth_refusal(datum/expedition_site/site, list/hull /*: list(/turf) */) as text
	var/turf/target = site?.berth_origin(src)
	if(!target || !site.port_pad("entry"))
		return "No berth at this station."
	var/turf/blocker = grid_footprint_blocker(target, hull, 0, 0, 0)
	if(blocker)
		return "Berth obstructed at [blocker.x],[blocker.y]."
	if(!berth_lane(site, hull))
		return "No clear approach to the berth."
	return null

/// The direction a ship leaves `site`'s port by: from the entry pad out through the outer door.
/datum/shuttle/constructed/proc/berth_outward(datum/expedition_site/site) as num
	return get_dir(site.port_pad("entry"), site.port_pad("outer"))

/// How many tiles (up to CUTTER_APPROACH_TILES) the hull can move straight out of `site`'s berth
/// with every step clear: the approach lane it arrives and leaves by. 0 when there is none.
/datum/shuttle/constructed/proc/berth_lane(datum/expedition_site/site, list/hull /*: list(/turf) */) as num
	var/turf/target = site.berth_origin(src)
	var/outward = berth_outward(site)
	if(!target || !(outward in GLOB.cardinal))
		return 0
	var/reach = 0
	while(reach < CUTTER_APPROACH_TILES)
		var/turf/lane_turf = get_ranged_target_turf(target, outward, reach + 1)
		if(!lane_turf || get_dist(lane_turf, target) != reach + 1 || grid_footprint_blocker(lane_turf, hull, 0, 0, 0))
			break
		reach++
	return reach

/// Dock at `site`'s berth through the generic grid route. The jump drive brings the stopped hull to its home
/// pose, the native frame attaches it there, and the route reserves the station berth, detaches and flies the
/// corridor (departure, level crossing, final approach); finish_leg() docks it. Returns null, or a refusal.
/datum/shuttle/constructed/proc/begin_docking(datum/expedition_site/site) as text
	if(!SHUTTLE_GRIDS_ENABLED)
		return "No native grid."
	if(dock_state != CUTTER_FREE)
		return "Undock first."
	// An assembly never docks as a whole: a mounted ship leaves it first, a ship others are locked to waits.
	if(length(assembly_mates()) && !unlock_from_parent("docking at [site?.name]"))
		return "Release the lock first."
	if(length(assembly_mates()))
		return "Release the ships locked to this one first."
	var/turf/anchor = flight_grid_origin(ship = src)
	var/list/hull /*: list(/turf) */ = hull_turfs()
	if(!anchor || !length(hull))
		return "Launch the hull first."
	var/refusal = berth_refusal(site, hull)
	if(refusal)
		return refusal
	var/turf/target = site.berth_origin(src)
	var/outward = berth_outward(site)
	var/reach = berth_lane(site, hull)
	var/lane_x = ((outward & EAST) ? reach : 0) - ((outward & WEST) ? reach : 0)
	var/lane_y = ((outward & NORTH) ? reach : 0) - ((outward & SOUTH) ? reach : 0)
	// Home is open space with a gap around the hull (commission()): leave it south, as a north-facing berth does.
	if(grid_footprint_blocker(anchor, hull, 0, -1, 1))
		return "Clear the home lane."
	if(!flight_grid_jump(ship = src, destination = anchor))
		return "Stop completely and clear the home berth."
	if(!flight_grid_abort(ship = src))
		return "The home berth refused the hull."
	var/list/sections /*: list(/turf) */ = list()
	for(var/turf/T as anything in hull)
		if(T.icon && !istype(T, /turf/space))
			sections += T
	if(!flight_grid_corridor(manual = FALSE, ship = src, anchor = anchor, hull = hull, destination = target, approach_x = lane_x, approach_y = lane_y, duration_ds = CUTTER_DOCK_TIME, source = anchor, sections = sections, departure_x = 0, departure_y = -1))
		release_at_home()
		return "The berth is reserved or blocked."
	power_net_commit() // the departure sealed every face of the hull
	dock_state = CUTTER_DOCKING
	rel_set(src, nameof(dock_site), site)
	rel_set(src, nameof(dock_turf), target)
	dock_dx = lane_x
	dock_dy = lane_y
	dock_retries = CUTTER_DOCK_RETRIES
	log_world("CUTTER_DOCK: [name] routing [length(hull)] tiles from [COORD(anchor)] to [site.name] berth [COORD(target)] by lane ([dock_dx], [dock_dy])")
	after(src, CUTTER_DOCK_TIME, PROC_REF(finish_leg), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE)
	return null

/// Leave the station berth by the lane the ship arrived by and fly the generic route home, keeping the
/// station's lease until the hull is home. Returns null (leaving, or already leaving), or a refusal.
/datum/shuttle/constructed/proc/leave_station(reason as text) as text
	if(dock_state == CUTTER_UNDOCKING)
		return null
	if(dock_state != CUTTER_DOCKED || !dock_turf)
		return "Not docked."
	if(!SHUTTLE_GRIDS_ENABLED)
		log_world("CUTTER_DOCK: [name] undocking from [dock_site?.name] refused ([reason]): no native grid")
		return "No native grid."
	var/turf/anchor = flight_grid_origin(ship = src)
	var/list/hull /*: list(/turf) */ = hull_turfs()
	if(!anchor || !length(hull))
		return "Launch the hull first."
	var/list/sections /*: list(/turf) */ = list()
	for(var/turf/T as anything in hull)
		if(T.icon && !istype(T, /turf/space))
			sections += T
	if(!flight_grid_corridor(manual = FALSE, ship = src, anchor = anchor, hull = hull, destination = anchor, approach_x = 0, approach_y = -1, duration_ds = CUTTER_DOCK_TIME, source = dock_turf, sections = sections, departure_x = dock_dx, departure_y = dock_dy))
		log_world("CUTTER_DOCK: [name] undocking from [dock_site?.name] refused ([reason]): the native frame kept the berth")
		return "The home berth is blocked."
	power_net_commit() // the departure split this berth's faces
	dock_state = CUTTER_UNDOCKING
	dock_retries = CUTTER_DOCK_RETRIES
	set_report("Undocking")
	log_world("CUTTER_DOCK: [name] undocking from [dock_site?.name] berth [COORD(dock_turf)] ([reason])")
	after(src, CUTTER_DOCK_TIME, PROC_REF(finish_leg), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE)
	return null

/// A leg's end: dock at its berth (the station's, or home), retry the approach with the assist, or give the
/// leg up, which puts the hull back on the berth it left.
/datum/shuttle/constructed/proc/finish_leg() as null
	if(dock_state != CUTTER_DOCKING && dock_state != CUTTER_UNDOCKING)
		return
	if(flight_grid_flying(ship = src))
		after(src, 0.2 SECONDS, PROC_REF(finish_leg), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE)
		return
	var/docking = dock_state == CUTTER_DOCKING
	var/turf/target = docking ? dock_turf : flight_grid_origin(ship = src)
	if(target && flight_aligned(ship = src, destination = target, direction = NORTH) && flight_grid_dock(ship = src, destination = target, direction = NORTH))
		power_net_commit() // the dock transaction paired this berth's faces: air, power and pipes
		if(docking)
			docked()
		else
			arrived_home()
		return
	if(target && dock_retries > 0 && resume_grid_flight())
		dock_retries--
		log_world("CUTTER_DOCK: [name] not aligned with [COORD(target)], approach assist ([dock_retries] left)")
		after(src, SHUTTLE_APPROACH_TIME, PROC_REF(finish_leg), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE)
		return
	if(!flight_grid_abort(ship = src))
		log_world("CUTTER_DOCK: [name] could not restore the berth it left, holding the hull isolated")
		after(src, 1 SECOND, PROC_REF(finish_leg), key = SHUTTLE_ROUTE_TIMER, keeps_dead = TRUE)
		return
	power_net_commit() // the abort put the hull back on the berth it left
	if(docking)
		log_world("CUTTER_DOCK: [name] docking at [dock_site?.name] refused at [COORD(target)], back at home")
		release_at_home()
		dock_state = CUTTER_FREE
		set_report("Docking refused. Retry at a clear port.")
		rel_clear(src, nameof(dock_site))
		rel_clear(src, nameof(dock_turf))
		rel_clear(src, nameof(transit))
		return
	log_world("CUTTER_DOCK: [name] return home refused, docked again at [dock_site?.name]")
	dock_state = CUTTER_DOCKED
	set_report("Return refused. Clear the launch sector.")

/datum/shuttle/constructed/proc/docked() as null
	dock_state = CUTTER_DOCKED
	set_report(transit?.destination()?.name || dock_site?.name || "Docked")
	if(transit)
		transit.state = FLIGHT_PLAN_ARRIVED
		rel_clear(src, nameof(berth))
		own_move(transit, src, nameof(berth)) // the station keeps its travel lease while the ship is there
	log_world("CUTTER_DOCK: [name] docked at [dock_site?.name] berth [COORD(dock_turf)]")

/datum/shuttle/constructed/proc/arrived_home() as null
	log_world("CUTTER_DOCK: [name] undocked from [dock_site?.name], home at [COORD(flight_grid_origin(ship = src))]")
	release_at_home()
	dock_state = CUTTER_FREE
	set_report("Home sector")
	rel_clear(src, nameof(dock_site))
	rel_clear(src, nameof(dock_turf))
	rel_clear(src, nameof(berth)) // the station's travel lease ends with the stay

/// Free flight at the home berth again, as commission() left the hull: a manual route to its own origin.
/datum/shuttle/constructed/proc/release_at_home() as num
	var/turf/anchor = flight_grid_origin(ship = src)
	var/list/hull /*: list(/turf) */ = hull_turfs()
	var/list/sections /*: list(/turf) */ = hull
	if(anchor && flight_grid_corridor(manual = TRUE, ship = src, anchor = anchor, hull = hull, destination = anchor, approach_x = 0, approach_y = 0, duration_ds = 1 SECOND, source = anchor, sections = sections, departure_x = 0, departure_y = 0))
		return TRUE
	log_world("CUTTER_DOCK: [name] could not resume free flight at [COORD(anchor)]")
	return FALSE

// Rigid assemblies (runtime/docs/flight_contract.md, "Rigid assemblies"): two free ships whose hull faces meet
// lock into one body at the helm's Dock command (grid_lock) and part at its Return command (grid_unlock). The
// ship whose helm locks is the child, mounted on the ship it touches. A member never docks at a station alone.

/// The other player-built ships locked into this ship's assembly (its root's members), not counting this one.
/datum/shuttle/constructed/proc/assembly_mates() as /list /*returns: list(/datum/shuttle/constructed)*/
	. = list()
	if(!SHUTTLE_GRIDS_ENABLED)
		return
	var/datum/shuttle/root = flight_grid_root(ship = src)
	if(!root)
		return
	for(var/name in shuttles_shuttles())
		var/datum/shuttle/constructed/S = shuttles_shuttles()[name]
		if(istype(S) && S != src && flight_grid_root(ship = S) == root)
			. += S

/// One hull face of this ship that meets a face of another free ship, in each deck's own axes, or null: a list of
/// (parent, own tile, own direction, parent tile, parent direction). Poses are the runtime's state rows; it
/// judges the exact mate (reach, angle, closing speed) and may still refuse.
/datum/shuttle/constructed/proc/mate_face() as /list
	if(!SHUTTLE_GRIDS_ENABLED)
		return null
	var/list/own_pose = flight_state(ship = src)
	var/turf/own_origin = flight_grid_origin(ship = src)
	if(!length(own_pose) || !own_origin)
		return null
	var/own_x = text2num(own_pose[1]) + own_pose[4]
	var/own_y = text2num(own_pose[2]) + own_pose[5]
	var/own_z = text2num(own_pose[3])
	var/own_cos = cos(TODEGREES(own_pose[6]))
	var/own_sin = sin(TODEGREES(own_pose[6]))
	var/list/hull /*: list(/turf) */ = hull_turfs()
	for(var/name in shuttles_shuttles())
		var/datum/shuttle/constructed/P = shuttles_shuttles()[name]
		if(!istype(P) || P == src || P.dock_state != CUTTER_FREE || flight_grid_root(ship = P) == flight_grid_root(ship = src))
			continue
		var/list/pose = flight_state(ship = P)
		var/turf/origin = flight_grid_origin(ship = P)
		if(!length(pose) || !origin || text2num(pose[3]) != own_z)
			continue
		var/px = text2num(pose[1]) + pose[4]
		var/py = text2num(pose[2]) + pose[5]
		if(abs(px - own_x) > 40 || abs(py - own_y) > 40)
			continue
		// Into P's deck: flight.rs rotate() by minus its angle.
		var/mate_cos = cos(TODEGREES(pose[6]))
		var/mate_sin = -sin(TODEGREES(pose[6]))
		var/list/mate_hull /*: list(/turf) */ = P.hull_turfs()
		for(var/turf/T as anything in hull)
			for(var/direction in GLOB.cardinal)
				if(get_step(T, direction) in hull)
					continue
				// The cell beyond this face in world space (flight.rs rotate(): x*cos + y*sin, y*cos - x*sin), then in P's deck.
				var/lx = T.x - own_origin.x + ((direction & EAST) ? 1 : 0) - ((direction & WEST) ? 1 : 0)
				var/ly = T.y - own_origin.y + ((direction & NORTH) ? 1 : 0) - ((direction & SOUTH) ? 1 : 0)
				var/wx = own_x + lx * own_cos + ly * own_sin - px
				var/wy = own_y + ly * own_cos - lx * own_sin - py
				var/mx = round(wx * mate_cos + wy * mate_sin, 1)
				var/my = round(wy * mate_cos - wx * mate_sin, 1)
				var/turf/peer = locate(origin.x + mx, origin.y + my, origin.z)
				if(!(peer in mate_hull))
					continue
				// The peer's face points back at this tile: this face's world normal, reversed, in P's deck axes.
				var/nx = ((direction & EAST) ? 1 : 0) - ((direction & WEST) ? 1 : 0)
				var/ny = ((direction & NORTH) ? 1 : 0) - ((direction & SOUTH) ? 1 : 0)
				var/wnx = -(nx * own_cos + ny * own_sin)
				var/wny = -(ny * own_cos - nx * own_sin)
				var/fx = round(wnx * mate_cos + wny * mate_sin, 1)
				var/fy = round(wny * mate_cos - wnx * mate_sin, 1)
				var/peer_dir = (fx > 0 ? EAST : 0) | (fx < 0 ? WEST : 0) | (fy > 0 ? NORTH : 0) | (fy < 0 ? SOUTH : 0)
				if(peer_dir in GLOB.cardinal)
					return list(P, T, direction, peer, peer_dir)
	return null

/// Why this ship cannot lock to a ship it touches now, or null.
/datum/shuttle/constructed/proc/lock_refusal() as text
	if(!SHUTTLE_GRIDS_ENABLED)
		return "No native grid."
	if(dock_state != CUTTER_FREE)
		return "Undock from the station first."
	if(flight_grid_root(ship = src) != src)
		return "Already locked."
	if(!mate_face())
		return "No ship alongside."
	return null

/// Why this ship cannot release its lock, or null.
/datum/shuttle/constructed/proc/unlock_refusal() as text
	if(!SHUTTLE_GRIDS_ENABLED)
		return "No native grid."
	var/datum/shuttle/root = flight_grid_root(ship = src)
	if(!root || root == src)
		return "Not locked."
	return null

/// Lock this ship onto the free ship its hull touches (the helm's Dock). TRUE when the runtime locked it.
/datum/shuttle/constructed/proc/lock_to_mate() as num
	var/list/face = mate_face()
	if(!face)
		log_world("CUTTER_LOCK: [name] lock refused: no ship alongside")
		return FALSE
	var/datum/shuttle/constructed/P = face[1]
	var/turf/tile = face[2]
	var/dir = face[3]
	var/turf/peer = face[4]
	var/peer_dir = face[5]
	if(!flight_grid_lock(ship = src, parent = P, tile = tile, direction = dir, peer = peer, peer_direction = peer_dir))
		log_world("CUTTER_LOCK: [name] lock to [P.name] refused by the native frame at [COORD(tile)] [dir2text(dir)] / [COORD(peer)] [dir2text(peer_dir)] (pose, speed or overlap)")
		set_report("Lock refused. Match speed and heading.")
		return FALSE
	power_net_commit() // the lock paired the meeting faces of both decks
	set_report("Locked to [P.name]")
	log_world("CUTTER_LOCK: [name] locked to [P.name] at [COORD(tile)] [dir2text(dir)] / [COORD(peer)] [dir2text(peer_dir)]")
	return TRUE

/// Release this ship from the assembly it is mounted in (the helm's Return, or before it docks). TRUE when it is free.
/datum/shuttle/constructed/proc/unlock_from_parent(reason as text) as num
	if(!SHUTTLE_GRIDS_ENABLED)
		return TRUE
	var/datum/shuttle/root = flight_grid_root(ship = src)
	if(!root || root == src)
		return TRUE
	if(!flight_grid_unlock(ship = src))
		log_world("CUTTER_LOCK: [name] unlock from [root.name] refused ([reason]): the assembly is guided")
		set_report("Release refused.")
		return FALSE
	power_net_commit() // the unlock resealed the faces that met
	set_report("Released from [root.name]")
	log_world("CUTTER_LOCK: [name] released from [root.name] ([reason])")
	return TRUE
