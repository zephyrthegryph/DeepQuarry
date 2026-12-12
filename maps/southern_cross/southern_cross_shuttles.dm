// Cargo shuttle.
/datum/shuttle/autodock/ferry/supply/cargo
	name = "Supply"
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

/datum/shuttle/autodock/ferry/merchant
	name = "Merchant"
	location = FERRY_LOCATION_OFFSITE
	warmup_time = 0
	shuttle_area = list(/area/shuttle/merchant/home)
	landmark_station_tag = "merchant_station"
	landmark_offsite_tag = "merchant_offsite"
	docking_controller_tag = "trade_shuttle"

/// Both ends have independent map levels. Fly the final approach in the
/// destination's frame while the closed ship remains at its source.
/// No physical turf or passenger is moved until attempt_move revalidates.
/datum/shuttle/autodock/ferry/merchant/short_jump_transfer(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination)
	if(world.params[MERCHANT_FLIGHT_PARAMETER] != "1")
		return ..()
	if(!start_location || !destination || current_location() != start_location || destination != next_location())
		abort_approach()
		return
	var/flight = load_ext("rustydream", "flight")
	var/list/hull = list()
	for(var/area/A in shuttle_area)
		for(var/turf/T in contents_of(A))
			hull += T
	var/turf/anchor = get_turf(start_location)
	var/dx = destination == landmark_station() ? MERCHANT_APPROACH_DISTANCE : -MERCHANT_APPROACH_DISTANCE
	if(!call_ext(flight)("approach", src, anchor, hull, get_turf(destination), dx, 0, MERCHANT_APPROACH_TIME))
		abort_approach()
		return
	var/list/proxies = list()
	for(var/turf/T as anything in hull)
		if(!T.icon || istype(T, /turf/space))
			continue
		var/obj/effect/merchant_section/section_sprite = make(/obj/effect/merchant_section, at = null)
		proxies += section_sprite
		section_sprite.set_icon(T.icon)
		section_sprite.set_icon_state(T.icon_state)
		call_ext(flight)("proxy", src, section_sprite, T.x - anchor.x, T.y - anchor.y, T.z - anchor.z)
	create_warning_effect(destination)
	log_world("Merchant flight approaching [destination.name] with [length(hull)] turfs, [length(proxies)] exterior sections")
	after(src, MERCHANT_APPROACH_TIME, PROC_REF(complete_approach), with = list(start_location, destination, proxies), keeps_dead = TRUE)

/// Use the standard cancellation path to redock at the source. WAIT_ARRIVE
/// would otherwise attempt a handshake with the unreachable remote port.
/datum/shuttle/autodock/ferry/merchant/proc/abort_approach()
	log_world("Merchant flight aborted, redocking at [current_location()?.name]")
	set_moving_status(SHUTTLE_WARMUP)
	cancel_launch(null)
	make_sounds(HYPERSPACE_END)

/datum/shuttle/autodock/ferry/merchant/proc/complete_approach(obj/effect/shuttle_landmark/start_location, obj/effect/shuttle_landmark/destination, list/proxies)
	var/flight = load_ext("rustydream", "flight")
	var/aligned = !QDELETED(destination) && call_ext(flight)("aligned", src, get_turf(destination), NORTH)
	call_ext(flight)("unregister", src)
	for(var/obj/effect/merchant_section/section_sprite as anything in proxies)
		qdel(section_sprite)
	if(!aligned || QDELETED(start_location) || current_location() != start_location || destination != next_location() || !attempt_move(destination))
		abort_approach()
		return
	set_moving_status(SHUTTLE_IDLE)
	on_shuttle_arrival(start_location, destination)
	make_sounds(HYPERSPACE_END)
	log_world("Merchant flight completed at [destination.name]")

/// Only projected by RustyDream. Nullspace avoids a second physical hull.
/obj/effect/merchant_section
	name = "merchant shuttle"
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	anchored = TRUE
	density = FALSE
	plane = OBJ_PLANE
	layer = OBJ_LAYER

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
#define ESCAPE_POD(NUMBER) \
/datum/shuttle/autodock/ferry/escape_pod/escape_pod##NUMBER { \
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

ESCAPE_POD(1)
ESCAPE_POD(2)
ESCAPE_POD(3)
ESCAPE_POD(4)
ESCAPE_POD(5)
ESCAPE_POD(6)
ESCAPE_POD(7)
ESCAPE_POD(8)

#undef ESCAPE_POD

// Cryostorage Escape Pod
/datum/shuttle/autodock/ferry/escape_pod/escape_pod_cryo
	name = "Cryostorage Shuttle"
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
