/////Virgo Flyer/////
// The shuttle's 'shuttle' computer
/obj/machinery/computer/shuttle_control/explore/ccboat
	name = "Virgo Flyer control console"
	shuttle_tag = "Virgo Flyer"
	req_one_access = list(ACCESS_PILOT)


/datum/shuttle/autodock/overmap/ccboat
	name = "Virgo Flyer"
	current_location_tag = "cc_shuttlepad"
	docking_controller_tag = "ccboat"
	shuttle_area = list(/area/shuttle/ccboat)
	fuel_consumption = 0
	defer_initialisation = TRUE

/area/shuttle/ccboat
	icon = 'icons/turf/areas_vr.dmi'
	icon_state = "yelwhitri"
	name = "Virgo Flyer"
	requires_power = 0


// === merged from maps/ during hard-fork flatten ===

// Cargo shuttle.
/datum/shuttle/autodock/ferry/supply/cargo
	landmark_offsite_tag = "supply_offsite"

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
/obj/machinery/computer/shuttle_control/multi/administration
	name = "shuttle control console"
	req_access = list(ACCESS_CENT_GENERAL)
	shuttle_tag = "Administration Shuttle"

/datum/shuttle/autodock/multi/administration
	name = "Administration Shuttle"
	current_location_tag = "admin_offsite"
	warmup_time = 0
	shuttle_area = list(/area/shuttle/administration)
	docking_controller_tag = "admin_shuttle"
	move_direction = EAST
	destination_tags = list(
		"admin_offsite",
		"d1_aux_b",
		"d1_aux_c",
		"d2_w1_e",
		"d2_w2_e",
		"d2_w3_e"
	)

/obj/effect/shuttle_landmark/southern_cross/admin_offsite
	name = "Centcom"
	landmark_tag = "admin_offsite"
	docking_controller_tag = "admin_shuttle_bay"
	base_area = /area/centcom/command
	base_turf = /turf/open/fixed/floor

//Transport

/obj/machinery/computer/shuttle_control/multi/centcom
	name = "shuttle control console"
	req_access = list(ACCESS_CENT_GENERAL)
	shuttle_tag = "Centcom Transport Shuttle"

/datum/shuttle/autodock/multi/centcom
	name = "Centcom Transport Shuttle"
	current_location_tag = "transport1_offsite"
	warmup_time = 0
	shuttle_area = list(/area/shuttle/transport1)
	docking_controller_tag = "centcom_shuttle"
	move_direction = EAST
	destination_tags = list(
		"transport1_offsite",
		"d1_aux_d",
		"d2_w3_a",
		"d2_w3_c"
	)

/obj/effect/shuttle_landmark/southern_cross/transport1_offsite
	name = "Centcom"
	landmark_tag = "transport1_offsite"
	docking_controller_tag = "centcom_shuttle_bay"
	base_area = /area/centcom/command
	base_turf = /turf/open/fixed/floor

//Trade Ship

/obj/machinery/computer/shuttle_control/multi/merchant
	name = "merchant shuttle control console"
	icon_keyboard = "power_key"
	icon_screen = "shuttle"
	shuttle_tag = "Merchant"

// The old multi-destination Merchant shuttle was removed: southern_cross defines its
// own /datum/shuttle/autodock/ferry/merchant (same "Merchant" name), and having both
// register CRASHed at startup ("shuttle 'Merchant' already defined"). Consoles bind by
// shuttle_tag/name, so the Southern Cross ferry version serves them unchanged.

/obj/effect/shuttle_landmark/southern_cross/merchant_offsite
	name = "Trade Station"
	landmark_tag = "merchant_offsite"
	docking_controller_tag = "trade_shuttle_bay"
	base_area = /area/space
	base_turf = /turf/space

// southern_cross uses /datum/shuttle/autodock/ferry/emergency/centcom as its "Escape"
// emergency shuttle. The base /datum/shuttle/autodock/ferry/emergency/escape (code/modules/
// shuttles/shuttle_emergency.dm) shares that name + the FERRY_LOCATION_OFFSITE landmark, so
// letting it also auto-initialise CRASHes ("shuttle 'Escape' already defined" / "emergency
// shuttle already defined"). It can't just be deleted — it lives in core code and its landmark
// resolves on this map — so suppress its startup registration here (map-config layer).
/datum/shuttle/autodock/ferry/emergency/escape
	defer_initialisation = TRUE

/obj/effect/shuttle_landmark/southern_cross/escape/offsite
	name = "Centcom"
	landmark_tag = "escape_offsite"
	docking_controller_tag = "centcom_dock"
	base_area = /area/space
	base_turf = /turf/space

/datum/shuttle/autodock/ferry/arrivals/southern_cross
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

//Exploration carrier
/obj/machinery/computer/shuttle_control/exploration
	name = "Exploration Sling Control Console"
	shuttle_tag = "Exploration"

/datum/shuttle/autodock/ferry/exploration
	name = "Exploration"
	warmup_time = 10
	location = FERRY_LOCATION_STATION
	shuttle_area = list(/area/shuttle/expoutpost/station)
	landmark_offsite_tag = "sling_outpost"
	landmark_station_tag = "sling_station"
	docking_controller_tag = "exp_sling"

/obj/effect/shuttle_landmark/southern_cross/sling_station
	name = "Sling Station"
	landmark_tag = "sling_station"
	docking_controller_tag = "exp_sling_station"
	base_area = /area/space
	base_turf = /turf/simulated/floor/reinforced/airless

/obj/effect/shuttle_landmark/southern_cross/sling_outpost
	name = "Sling Carrier"
	landmark_tag = "sling_outpost"
	docking_controller_tag = "exp_sling_outpost"


//Escape Pods

/obj/effect/shuttle_landmark/southern_cross/escape/station
	name = "Station Escape Dock"
	landmark_tag = "escape_station"
	docking_controller_tag = "escape_dock"

/obj/effect/shuttle_landmark/southern_cross/escape/transit
	landmark_tag = "escape_transit"

// Escape Pods - Save me from typing this eight billion times
#define ESCAPE_POD(NUMBER) \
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
ESCAPE_POD(9)
ESCAPE_POD(10)
ESCAPE_POD(11)
ESCAPE_POD(12)
ESCAPE_POD(13)
ESCAPE_POD(14)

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


//Escape ''''Shuttle''''

