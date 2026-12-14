// Cargo shuttle.
/datum/shuttle/autodock/ferry/supply/cargo
	name = "Supply"
	approach_x = -1
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 10
	shuttle_area = list(/area/shuttle/supply)
	landmark_offsite_tag = "supply_offsite"
	landmark_station_tag = "supply_station"
	docking_controller_tag = "supply_shuttle"
	shuttle_flags = SHUTTLE_FLAGS_PROCESS|SHUTTLE_FLAGS_SUPPLY

/obj/effect/shuttle_landmark/southern_cross/supply_offsite
	name = "Centcom Supply Depot"
	landmark_tag = "supply_offsite"
	base_area = /area/centcom/command
	base_turf = /turf/simulated/floor/plating

/obj/effect/shuttle_landmark/southern_cross/supply_station
	name = "Station"
	landmark_tag = "supply_station"
	docking_controller_tag = "cargo_bay"

//Admin
/obj/machinery/computer/shuttle_control/administration
	name = "shuttle control console"
	req_access = list(ACCESS_CENT_GENERAL)
	shuttle_tag = "Administration"

/datum/shuttle/autodock/ferry/administration
	name = "Administration"
	station_corridor = TRUE
	approach_y = -20 // Hull extends 13 tiles south of the landmark at y=35.
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 0
	shuttle_area = list(/area/shuttle/administration/centcom)
	landmark_offsite_tag = "admin_offsite"
	landmark_station_tag = "admin_station"
	docking_controller_tag = "admin_shuttle"

/obj/effect/shuttle_landmark/southern_cross/admin_offsite
	name = "Centcom"
	landmark_tag = "admin_offsite"
	docking_controller_tag = "admin_shuttle_bay"
	base_area = /area/centcom/command
	base_turf = /turf/simulated/floor/plating

/obj/effect/shuttle_landmark/southern_cross/admin_station
	name = "SC Dock 2-E"
	landmark_tag = "admin_station"
	docking_controller_tag = "admin_shuttle_dock_airlock"

//Transport

/obj/machinery/computer/shuttle_control/centcom
	name = "shuttle control console"
	req_access = list(ACCESS_CENT_GENERAL)
	shuttle_tag = "Centcom"

/datum/shuttle/autodock/ferry/centcom
	name = "Centcom"
	station_corridor = TRUE
	approach_x = 32 // East of Dock 3-A.
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 0
	shuttle_area = list(/area/shuttle/transport1/centcom)
	landmark_offsite_tag = "transport1_offsite"
	landmark_station_tag = "transport1_station"
	docking_controller_tag = "centcom_shuttle"

/obj/effect/shuttle_landmark/southern_cross/transport1_offsite
	name = "Centcom"
	landmark_tag = "transport1_offsite"
	docking_controller_tag = "centcom_shuttle_bay"
	base_area = /area/centcom/command
	base_turf = /turf/simulated/floor/plating

/obj/effect/shuttle_landmark/southern_cross/transport1_station
	name = "SC Dock 3-A"
	landmark_tag = "transport1_station"
	docking_controller_tag = "centcom_shuttle_dock_airlock"

//Merc

//Skipjack

//Ninja Shuttle.

//Trade Ship

/obj/machinery/computer/shuttle_control/merchant
	name = "merchant shuttle control console"
	icon_keyboard = "power_key"
	icon_screen = "shuttle"
	shuttle_tag = "Merchant"

/// A pilot can fly from the docking vestibule without gaining access to the trader's bridge.
/obj/machinery/computer/shuttle_control/merchant/berthing
	name = "Merchant docking helm"
	req_one_access = list(ACCESS_PILOT, ACCESS_TRADER)

/datum/shuttle/autodock/ferry/merchant
	name = "Merchant"
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 0
	shuttle_area = list(/area/shuttle/merchant/home)
	landmark_station_tag = "merchant_station"
	landmark_offsite_tag = "merchant_offsite"
	docking_controller_tag = "trade_shuttle"

/// Fit the contacts after the complete map is available. Both socket ends
/// face north into their station. The ship's local cable end faces south.
/obj/effect/shuttle_landmark/southern_cross/merchant_offsite/find_docking_controller(datum/act/timer/A)
	..()
	if(world.params[MERCHANT_GRID_PARAMETER] == "1")
		make(/obj/machinery/button/merchant_call/home, at = locate(x, y + 7, z))
		make(/obj/machinery/computer/shuttle_control/merchant/berthing, at = locate(x + 1, y - 3, z))
		var/obj/structure/cable/ender/berth/plug/ship = make(/obj/structure/cable/ender/berth/plug, at = locate(x, y + 1, z))
		var/obj/structure/cable/ender/berth/socket = make(/obj/structure/cable/ender/berth, at = locate(x, y + 2, z))
		socket.connect_berth(landmark_tag)
		ship.connect_berth(landmark_tag)

/obj/effect/shuttle_landmark/southern_cross/merchant_station/find_docking_controller(datum/act/timer/A)
	..()
	if(world.params[MERCHANT_GRID_PARAMETER] == "1")
		make(/obj/machinery/button/merchant_call, at = locate(x, y + 7, z))
		var/obj/structure/cable/ender/berth/socket = make(/obj/structure/cable/ender/berth, at = locate(x, y + 2, z))
		socket.connect_berth(landmark_tag)

/datum/shuttle/autodock/ferry/merchant/proc/shore_power(obj/effect/shuttle_landmark/berth)
	var/turf/hatch = get_step(interior_origin(), NORTH)
	var/obj/structure/cable/ender/berth/plug/ship = locate() in hatch
	if(ship)
		ship.connect_berth(berth?.landmark_tag)
		power_net_commit()

/datum/shuttle/autodock/ferry/merchant/grid_enabled()
	return world.params[MERCHANT_GRID_PARAMETER] == "1"

/// Trade Station owns the original mapped interior. A flight changes its exterior frame only.
/datum/shuttle/autodock/ferry/merchant/interior_origin()
	if(world.params[MERCHANT_GRID_PARAMETER] == "1")
		return get_turf(landmark_offsite())
	return ..()

/// The home berth already contains this ship. Validate its own mapped origin instead of checking
/// occupied hull cells against empty space. The native transaction still verifies ownership.
/obj/effect/shuttle_landmark/southern_cross/merchant_offsite/is_valid(datum/shuttle/shuttle)
	if(world.params[MERCHANT_GRID_PARAMETER] != "1" || !istype(shuttle, /datum/shuttle/autodock/ferry/merchant))
		return ..()
	return shuttle.current_location() != src && shuttle.interior_origin() == get_turf(src) && (get_area(src) in shuttle.shuttle_area)

/datum/shuttle/autodock/ferry/merchant/create_warning_effect(obj/effect/shuttle_landmark/destination)
	if(world.params[MERCHANT_GRID_PARAMETER] != "1")
		return ..()
	// A projection will not crush anything at the berth. Never create landing effects in the cabin.

/// Grid flight has no hyperspace transition, including cancellation.
/datum/shuttle/autodock/ferry/merchant/make_sounds(sound_type)
	if(grid_enabled())
		return
	return ..()

/// Depart west, cross the deck boundary and enter the second west lane under one reservation.
/datum/shuttle/autodock/ferry/merchant/short_jump_transfer(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	var/resident = world.params[MERCHANT_GRID_PARAMETER] == "1"
	if(!resident && world.params[MERCHANT_FLIGHT_PARAMETER] != "1")
		return ..()
	if(!start_location || !destination || current_location() != start_location || destination != next_location())
		abort_approach()
		return
	var/flight = load_ext("rustydream", "flight")
	var/list/hull = list()
	var/list/sections = list()
	for(var/area/A in shuttle_area)
		for(var/turf/T in contents_of(A))
			hull += T
			if(resident && T.icon && !istype(T, /turf/space))
				sections += T
	var/turf/anchor = interior_origin()
	// Give each automatic leg a full approach interval for acceleration and braking.
	var/duration = resident && !manual_flight ? 2 * MERCHANT_APPROACH_TIME : MERCHANT_APPROACH_TIME
	var/dx = -MERCHANT_APPROACH_DISTANCE // East of Dock 1-E is the Administration berth.
	if(resident)
		// Only the two outer hatch cells touch the berth. The two inner doors are wholly onboard.
		var/turf/west = get_step(anchor, NORTH)
		var/turf/east = get_step(west, EAST)
		if(!west || !east || !check_undocked() || !destination.is_valid(src) || !destination.docking_controller() || !shuttle_docking_controller)
			log_world("Merchant departure refused at [start_location] undocked=[check_undocked()] destination_valid=[destination.is_valid(src)] hatches=[!!west && !!east]")
			abort_approach()
			return
		var/launch_mode = manual_flight ? "grid_free" : "grid_route"
		if(!call_ext(flight)(launch_mode, src, anchor, hull, get_turf(destination), dx, 0, duration, list(west, NORTH, east, NORTH), sections, dx, 0))
			abort_approach()
			return
		shore_power(null)
		COOLDOWN_RESET(src, assist_arrival)
	else if(!call_ext(flight)("approach", src, anchor, hull, get_turf(destination), dx, 0, MERCHANT_APPROACH_TIME))
		abort_approach()
		return
	// A resident flight projects the backing turfs directly. Only the old
	// nonresident route creates temporary objects that need deletion.
	var/list/proxies = resident ? list() : project_sections(anchor, hull, FALSE)
	create_warning_effect(destination)
	log_world("Merchant flight approaching [destination.name] with [length(hull)] turfs, [resident ? length(sections) : length(proxies)] exterior sections")
	after(src, manual_flight ? (1 SECOND) : duration, PROC_REF(complete_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, proxies), keeps_dead = TRUE)

/// Return through the original airlock without consuming the far reservation.
/datum/shuttle/autodock/ferry/merchant/engage_local_dock()
	var/flight = load_ext("rustydream", "flight")
	var/duration = 2 SECONDS
	while(duration <= 10 MINUTES)
		if(call_ext(flight)("grid_return", src, duration))
			COOLDOWN_START(src, assist_arrival, duration)
			release_helm()
			log_world("[name] returning to [current_location()] in [duration / (1 SECOND)] seconds")
			return TRUE
		duration *= 2
	return FALSE

/// Use the standard cancellation path to redock at the source. WAIT_ARRIVE
/// would otherwise attempt a handshake with the unreachable remote port.
/datum/shuttle/autodock/ferry/merchant/proc/abort_approach()
	log_world("Merchant flight aborted, redocking at [current_location()?.name]")
	recover_departure()
	make_sounds(HYPERSPACE_END)

/datum/shuttle/autodock/ferry/merchant/proc/complete_approach(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, list/proxies)
	if(moving_status != SHUTTLE_INTRANSIT)
		return
	var/flight = load_ext("rustydream", "flight")
	if(grid_enabled() && !QDELETED(destination) && !QDELETED(start_location))
		var/remaining = helm_wait()
		if(remaining)
			after(src, remaining, PROC_REF(complete_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, proxies), keeps_dead = TRUE)
			return
	release_helm()
	if(grid_enabled() && !QDELETED(start_location) && current_location() == start_location && call_ext(flight)("grid_redock", src, get_turf(start_location)))
		shore_power(start_location)
		recover_departure()
		log_world("[name] redocked at [start_location] after manual flight")
		return
	var/aligned = !QDELETED(destination) && call_ext(flight)("aligned", src, get_turf(destination), NORTH)
	var/valid = aligned && !QDELETED(start_location) && current_location() == start_location && destination == next_location()
	var/committed = FALSE
	if(world.params[MERCHANT_GRID_PARAMETER] == "1")
		committed = valid && attempt_move(destination)
		if(!committed)
			// A blocked free flight stays at the collision pose. Never snap
			// its occupants back to a potentially distant departure berth.
			if(call_ext(flight)("grid_free_active", src))
				// A failed approach must leave a usable helm for the next pilot.
				manual_flight = TRUE
				after(src, 1 SECOND, PROC_REF(complete_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, proxies), keeps_dead = TRUE)
				return
			if(!call_ext(flight)("grid_abort", src))
				log_world("Merchant grid could not restore its reserved berth, keeping the hull isolated")
				after(src, 1 SECOND, PROC_REF(complete_approach), key = SHUTTLE_ROUTE_TIMER, with = list(start_location, destination, proxies), keeps_dead = TRUE)
				return
			shore_power(start_location)
	else
		call_ext(flight)("unregister", src)
		committed = valid && attempt_move(destination)
	for(var/obj/effect/shuttle_section/section_sprite as anything in proxies)
		qdel(section_sprite)
	if(!committed)
		abort_approach()
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)
	log_world("Merchant flight completed at [destination.name]")

/// There is no physical move on this route, even if a launch is forced. The native claim and
/// edge transaction must succeed before publishing the DM location or starting a port handshake.
/datum/shuttle/autodock/ferry/merchant/attempt_move(obj/effect/shuttle_landmark/destination, interim = FALSE)
	if(world.params[MERCHANT_GRID_PARAMETER] != "1")
		return ..()
	var/obj/effect/shuttle_landmark/source = current_location()
	if(interim || moving_status != SHUTTLE_INTRANSIT || !source || !destination || destination != next_location() || !check_undocked())
		return FALSE
	if(!destination.is_valid(src) || source.cannot_depart(src) || !destination.docking_controller() || !shuttle_docking_controller)
		return FALSE
	var/flight = load_ext("rustydream", "flight")
	var/start = TICK_USAGE_REAL
	if(!call_ext(flight)("grid_dock", src, get_turf(destination), NORTH))
		return FALSE
	PUBLISH(src, observer_shuttle_pre_move, old_location = source, destination = destination)
	source.shuttle_departed(src)
	force_undock()
	rel_set(src, nameof(current_location), destination)
	set_location(destination == landmark_station() ? FERRY_LOCATION_STATION : FERRY_LOCATION_OFFSITE)
	shore_power(destination)
	destination.shuttle_arrived(src)
	PUBLISH(src, observer_shuttle_moved, old_location = source, destination = destination)
	log_world("Merchant grid committed at [destination.name] in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - start), 0.1)] ms")
	return TRUE

/obj/effect/shuttle_landmark/southern_cross/merchant_offsite
	name = "Trade Station"
	landmark_tag = "merchant_offsite"
	docking_controller_tag = "trade_shuttle_bay"
	base_area = /area/space
	base_turf = /turf/space

/obj/effect/shuttle_landmark/southern_cross/merchant_station
	name = "SC Dock 1-E"
	landmark_tag = "merchant_station"
	docking_controller_tag = "trade_shuttle_dock_airlock"

// Arrivals Shuttle
/datum/shuttle/autodock/ferry/arrivals/southern_cross
	name = "Arrivals"
	through_corridor = TRUE
	approach_y = -6 // A seventh step south overlaps the Administration berth.
	location = FERRY_LOCATION_OFFSITE
	shuttle_area = list(/area/shuttle/arrival/pre_game)
	landmark_offsite_tag = "arrivals_offsite"
	landmark_station_tag = "arrivals_station"
	docking_controller_tag = "arrivals_shuttle"

/obj/effect/shuttle_landmark/southern_cross/arrivals_offsite
	name = "Transit to Station"
	landmark_tag = "arrivals_offsite"
	base_area = /area/space
	base_turf = /turf/space

/obj/effect/shuttle_landmark/southern_cross/arrivals_station
	name = "SC Dock 2-C/D"
	landmark_tag = "arrivals_station"
	docking_controller_tag = "arrivals_dock"

//Escape Pods

/datum/shuttle/autodock/ferry/emergency/centcom
	name = "Escape"
	approach_y = -1 // A second step south overlaps the Merchant lane.
	transit_y = -32
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 10
	shuttle_area = list(/area/shuttle/escape/centcom)
	landmark_offsite_tag = "escape_offsite"
	landmark_station_tag = "escape_station"
	landmark_transition_tag = "escape_transit";
	docking_controller_tag = "escape_shuttle"
	move_time = SHUTTLE_TRANSIT_DURATION_RETURN

/obj/effect/shuttle_landmark/southern_cross/escape/offsite
	name = "Centcom"
	landmark_tag = "escape_offsite"
	docking_controller_tag = "centcom_dock"
	base_area = /area/space
	base_turf = /turf/space

/obj/effect/shuttle_landmark/southern_cross/escape/station
	name = "Station Escape Dock"
	landmark_tag = "escape_station"
	docking_controller_tag = "escape_dock"

/obj/effect/shuttle_landmark/southern_cross/escape/transit
	landmark_tag = "escape_transit"

// Escape Pods - Save me from typing this eight billion times
#define ESCAPE_POD(NUMBER, DX, DY) \
/datum/shuttle/autodock/ferry/escape_pod/escape_pod##NUMBER { \
	approach_x = (DX) * 32; \
	approach_y = (DY) * 32; \
	transit_x = (DX) * 6; \
	transit_y = (DY) * 6; \
	name = "Escape Pod " + #NUMBER; \
	location = FERRY_LOCATION_STATION; \
	warmup_time = 0; \
	shuttle_area = /area/shuttle/escape_pod##NUMBER/station; \
	docking_controller_tag = "escape_pod_" + #NUMBER; \
	landmark_station_tag = "escape_pod_"+ #NUMBER +"_station"; \
	landmark_offsite_tag = "escape_pod_"+ #NUMBER +"_offsite"; \
	landmark_transition_tag = "escape_pod_"+ #NUMBER +"_transit"; \
	move_time = SHUTTLE_TRANSIT_DURATION_RETURN; \
} \
/obj/effect/shuttle_landmark/southern_cross/escape_pod##NUMBER/station { \
	name = "Station"; \
	landmark_tag = "escape_pod_"+ #NUMBER +"_station"; \
	docking_controller_tag = "escape_pod_"+ #NUMBER +"_berth"; \
	base_area = /area/space; \
	base_turf = /turf/simulated/floor/airless; \
} \
/obj/effect/shuttle_landmark/southern_cross/escape_pod##NUMBER/offsite { \
	name = "Recovery"; \
	landmark_tag = "escape_pod_"+ #NUMBER +"_offsite"; \
	docking_controller_tag = "escape_pod_"+ #NUMBER +"_recovery"; \
} \
/obj/effect/shuttle_landmark/southern_cross/escape_pod##NUMBER/transit { \
	landmark_tag = "escape_pod_"+ #NUMBER +"_transit"; \
	flags = SLANDMARK_FLAG_AUTOSET; \
}

ESCAPE_POD(1, 0, 1)
ESCAPE_POD(2, 0, 1)
ESCAPE_POD(3, -1, 0)
ESCAPE_POD(4, -1, 0)
ESCAPE_POD(5, 1, 0)
ESCAPE_POD(6, 1, 0)
ESCAPE_POD(7, -1, 0)
ESCAPE_POD(8, 1, 0)

#undef ESCAPE_POD

// Cryostorage Escape Pod
/datum/shuttle/autodock/ferry/escape_pod/escape_pod_cryo
	name = "Cryostorage Shuttle"
	approach_x = -32
	transit_x = -6
	location = FERRY_LOCATION_STATION
	warmup_time = 0
	shuttle_area = list(/area/shuttle/cryo/station)
	landmark_station_tag = "cryostorage_station"
	landmark_offsite_tag = "cryostorage_offsite"
	landmark_transition_tag = "cryostorage_transit"
	docking_controller_tag = "cryostorage_shuttle"
	move_time = SHUTTLE_TRANSIT_DURATION_RETURN

/obj/effect/shuttle_landmark/southern_cross/cryostorage_station
	name = "Station Cryostorage Dock"
	landmark_tag = "cryostorage_station"
	docking_controller_tag = "cryostorage_shuttle_berth"
	base_area = /area/space
	base_turf = /turf/simulated/floor/airless

/obj/effect/shuttle_landmark/southern_cross/cryostorage_offsite
	name = "Recovery"
	landmark_tag = "cryostorage_offsite"
	docking_controller_tag = "cryostorage_shuttle_recovery"

/obj/effect/shuttle_landmark/southern_cross/cryostorage_transit
	landmark_tag = "cryostorage_transit"
	flags = SLANDMARK_FLAG_AUTOSET

// Large Escape Pod 1
/datum/shuttle/autodock/ferry/escape_pod/large_escape_pod1
	name = "Large Escape Pod 1"
	approach_x = 8
	transit_x = 12
	location = FERRY_LOCATION_STATION
	warmup_time = 0
	shuttle_area = list(/area/shuttle/large_escape_pod1/station)
	landmark_station_tag = "large_escape_pod1_station"
	landmark_offsite_tag = "large_escape_pod1_offsite"
	landmark_transition_tag = "large_escape_pod1_transit"
	docking_controller_tag = "large_escape_pod_1"
	move_time = SHUTTLE_TRANSIT_DURATION_RETURN

/obj/effect/shuttle_landmark/southern_cross/large_escape_pod1/station
	name = "Station"
	landmark_tag = "large_escape_pod1_station"
	docking_controller_tag = "large_escape_pod_1_berth"
	base_area = /area/maintenance/firstdeck/centralstarboard
	base_turf = /turf/simulated/floor/airless

/obj/effect/shuttle_landmark/southern_cross/large_escape_pod1/offsite
	name = "Recovery"
	landmark_tag = "large_escape_pod1_offsite"
	docking_controller_tag = "large_escape_pod_1_recovery"

/obj/effect/shuttle_landmark/southern_cross/large_escape_pod1/transit
	landmark_tag = "large_escape_pod1_transit"
	flags = SLANDMARK_FLAG_AUTOSET

// Large Escape Pod 2
/datum/shuttle/autodock/ferry/escape_pod/large_escape_pod2
	name = "Large Escape Pod 2"
	transit_x = -8
	location = FERRY_LOCATION_STATION
	warmup_time = 0
	shuttle_area = list(/area/shuttle/large_escape_pod2/station)
	landmark_station_tag = "large_escape_pod2_station"
	landmark_offsite_tag = "large_escape_pod2_offsite"
	landmark_transition_tag = "large_escape_pod2_transit"
	docking_controller_tag = "large_escape_pod_2"
	move_time = SHUTTLE_TRANSIT_DURATION_RETURN

/obj/effect/shuttle_landmark/southern_cross/large_escape_pod2/station
	name = "Station"
	landmark_tag = "large_escape_pod2_station"
	docking_controller_tag = "large_escape_pod_2_berth"
	base_area = /area/maintenance/firstdeck/centralport
	base_turf = /turf/simulated/floor/airless

/obj/effect/shuttle_landmark/southern_cross/large_escape_pod2/offsite
	name = "Recovery"
	landmark_tag = "large_escape_pod2_offsite"
	docking_controller_tag = "large_escape_pod_2_recovery"

/obj/effect/shuttle_landmark/southern_cross/large_escape_pod2/transit
	landmark_tag = "large_escape_pod2_transit"
	flags = SLANDMARK_FLAG_AUTOSET

// Destination datums

// Mercenary Shuttle

// Ninja shuttle

// Heist shuttle
