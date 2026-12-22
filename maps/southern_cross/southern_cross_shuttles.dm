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

/// Fit the berth fixtures after the complete map is available. The Merchant flies the
/// generic grid route like every ship; its shore plug and sockets are ordinary berth
/// cable ends that the dock transaction pairs across a docked face. Both socket ends
/// face north into their station. The ship's local cable end faces south.
/obj/effect/shuttle_landmark/southern_cross/merchant_offsite/find_docking_controller(datum/act/timer/A)
	..()
	if(SHUTTLE_GRIDS_ENABLED)
		make(/obj/machinery/button/merchant_call/home, at = locate(x, y + 7, z))
		make(/obj/machinery/computer/shuttle_control/merchant/berthing, at = locate(x + 1, y - 3, z))
		make(/obj/structure/cable/ender/berth/plug, at = locate(x, y + 1, z))
		make(/obj/structure/cable/ender/berth, at = locate(x, y + 2, z))

/obj/effect/shuttle_landmark/southern_cross/merchant_station/find_docking_controller(datum/act/timer/A)
	..()
	if(SHUTTLE_GRIDS_ENABLED)
		make(/obj/machinery/button/merchant_call, at = locate(x, y + 7, z))
		make(/obj/structure/cable/ender/berth, at = locate(x, y + 2, z))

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
// LAUNCH is the station lane in tiles (0: the bay has no clear lane, so the pod leaves by its transit corridor alone, as Large Escape Pod 2).
#define ESCAPE_POD(NUMBER, DX, DY, LAUNCH) \
/datum/shuttle/autodock/ferry/escape_pod/escape_pod##NUMBER { \
	approach_x = (DX) * (LAUNCH); \
	approach_y = (DY) * (LAUNCH); \
	transit_x = (DX) * 6; \
	transit_y = (DY) * 6; \
	name = "Escape Pod " + #NUMBER; \
	location = FERRY_LOCATION_STATION; \
	warmup_time = 0; \
	shuttle_area = list(/area/shuttle/escape_pod##NUMBER/station); \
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

ESCAPE_POD(1, 0, 1, 32)
ESCAPE_POD(2, 0, 1, 32)
ESCAPE_POD(3, -1, 0, 32)
ESCAPE_POD(4, -1, 0, 32)
ESCAPE_POD(5, 1, 0, 32)
ESCAPE_POD(6, 1, 0, 32)
// Pods 7 and 8 launch from deck 3 onto its roof: the reinforced roof plating fills every direction out of the bay (the clearance
// sweep, shuttle_grid_berth_clearance), so like Large Escape Pod 2 they fly no station lane and leave by their transit corridor.
ESCAPE_POD(7, -1, 0, 0)
ESCAPE_POD(8, 1, 0, 0)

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
