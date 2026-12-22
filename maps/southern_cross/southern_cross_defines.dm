// To be filled out when more progress on the new map occurs.

// Station-only trim (2026-07-01): the planetary surface (Plains/Mountains/
// Wilderness), the empty-space and misc/derelict levels were removed — their
// procedural generation was stubbed at the hard fork and they only cost boot
// time. Kept: the 3 station decks, plus CentCom + Transit (load-bearing for the
// escape/supply/admin shuttles and arrivals). z-levels load in southern_cross.dm
// include order (dmm -1 = decks z1-3, -6 = CentCom, -7 = Transit), so CentCom and
// Transit renumbered 8/9 -> 4/5. All references go through these defines.
#define Z_LEVEL_STATION_ONE				1
#define Z_LEVEL_STATION_TWO				2
#define Z_LEVEL_STATION_THREE			3
#define Z_LEVEL_CARRIER					4
#define Z_LEVEL_CENTCOM					5
#define Z_LEVEL_TRANSIT					6

/datum/map/southern_cross
	name = "Southern Cross"
	full_name = "Southern Cross"
	path = "southern_cross"

	lobby_screens = list('html/lobby/mockingjay00.webp') // New lobby screen if possible.

	holomap_smoosh = list(list(
		Z_LEVEL_STATION_ONE,
		Z_LEVEL_STATION_TWO,
		Z_LEVEL_STATION_THREE))

	zlevel_datum_type = /datum/map_z_level/southern_cross

	station_name  = "NLS Southern Cross"
	station_short = "Southern Cross"
	dock_name     = "NCS Northern Star" // Now we're the centcom!
	boss_name     = "Central Command"
	boss_short    = "Centcom"
	company_name  = "NanoTrasen"
	company_short = "NT"
	starsys_name  = "Vir"
	use_overmap = TRUE

	shuttle_docked_message = "The scheduled shuttle to the %dock_name% has docked with the station at docks one and two. It will depart in approximately %ETD%."
	shuttle_leaving_dock = "The Crew Transfer Shuttle has left the station. Estimate %ETA% until the shuttle docks at %dock_name%."
	shuttle_called_message = "A crew transfer to %dock_name% has been scheduled. The shuttle has been called. Those leaving should proceed to docks one and two in approximately %ETA%."
	shuttle_recall_message = "The scheduled crew transfer has been cancelled."
	emergency_shuttle_docked_message = "The Emergency Shuttle has docked with the station at docks one and two. You have approximately %ETD% to board the Emergency Shuttle."
	emergency_shuttle_leaving_dock = "The Emergency Shuttle has left the station. Estimate %ETA% until the shuttle docks at %dock_name%."
	emergency_shuttle_called_message = "An emergency evacuation shuttle has been called. It will arrive at docks one and two in approximately %ETA%."
	emergency_shuttle_recall_message = "The emergency shuttle has been recalled."

	// Networks that will show up as options in the camera monitor program
	station_networks = list(
							NETWORK_CARGO,
							NETWORK_CIRCUITS,
							NETWORK_CIVILIAN,
							NETWORK_COMMAND,
							NETWORK_ENGINE,
							NETWORK_ENGINEERING,
							NETWORK_ENGINEERING_OUTPOST,
							NETWORK_FIRST_DECK,
							NETWORK_SECOND_DECK,
							NETWORK_THIRD_DECK,
							NETWORK_MAIN_OUTPOST,
							NETWORK_MEDICAL,
							NETWORK_MINE,
							NETWORK_RESEARCH,
							NETWORK_RESEARCH_OUTPOST,
							NETWORK_ROBOTS,
							NETWORK_PRISON,
							NETWORK_SECURITY,
							NETWORK_TELECOM
							)
	// Camera networks that exist, but don't show on regular camera monitors.
	secondary_networks = list(
							NETWORK_ERT,
							NETWORK_MERCENARY,
							NETWORK_THUNDER,
							NETWORK_COMMUNICATORS,
							NETWORK_ALARM_ATMOS,
							NETWORK_ALARM_POWER,
							NETWORK_ALARM_FIRE,
							NETWORK_SUPPLY
							)
	usable_email_tlds = list("freemail.nt")
	allowed_spawns = list("Arrivals Shuttle", "Cryogenic Storage", "Cyborg Storage", "The Dark")

	default_skybox_type = /datum/skybox_settings/southern_cross
	// Continuous exterior space past deck 1's map edge, opt-in (CONTINUOUS_EXTERIOR; code/world/systems/mapping_exterior.dm).
	exterior_route_type = /datum/exterior_route/southern_cross

	unit_test_exempt_areas = list(/area/ninja_dojo, /area/ninja_dojo/firstdeck, /area/ninja_dojo/arrivals_dock)
	unit_test_exempt_from_atmos = list(/area/tcomm/chamber)

	// No planet: the Sif surface z-levels were removed in the station-only trim.
	planet_datums_to_make = list()

	map_levels = list(
			Z_LEVEL_STATION_ONE,
			Z_LEVEL_STATION_TWO,
			Z_LEVEL_STATION_THREE
		)

/datum/map/southern_cross/perform_map_generation()
	// Station-only port: the original procedural planet surface (cave/plains/
	// wilderness submap seeding + ore/tunnel random maps) depended on the
	// /datum/map_template/surface/* templates and /area/surface/* areas that the
	// hard fork removed. Those are intentionally not generated here, so the
	// surface z-levels stay empty. Revive that subsystem to restore the planet.
	var/datum/map_template/southern_cross_carrier_sling/sling = new()
	var/turf/origin = locate(167, 144, Z_LEVEL_STATION_ONE)
	var/loaded = sling.load(origin)
	spent(sling)
	if(!loaded)
		log_world("Southern Cross: failed to restore the carrier sling north of Dock 2.")
	return loaded

/datum/map_template/southern_cross_carrier_sling
	name = "Southern Cross carrier sling"
	mappath = "maps/southern_cross/southern_cross-sling.dmm"
	annihilate = TRUE

/// Southern Cross's exterior route (doc/rewrite/proposals/continuous_space.md step 2): deck 1's map edge continues into pages of 49 cells
/// (5 x 5 slots on a 255 level), at most two backing levels. The fixed destination is the existing Salvage workplace (an authored
/// salvage room, maps/expedition/workplaces/Salvage.dmm, loaded as is), about 125 cells west of the deck's west edge, three pages out.
/datum/exterior_route/southern_cross
	anchor_z = Z_LEVEL_STATION_ONE
	page_size = 49
	backing_budget = 2
	platform_mappath = "maps/expedition/workplaces/Salvage.dmm"
	platform_name = "Southern Cross salvage platform"
	platform_x = -126
	platform_y = 119
	disk_root = "data/persistent/exterior/" // saved pages outlive the route and the world (mapping_exterior_disk.dm)

/// The Exploration Carrier (z4) sits in the station's exterior space north of deck 1, one page clear of its north edge (continuous_space.md
/// step 6, decided 2026-12-21: the carrier sling is moored north of Dock 2), so its edges are seams onto the route's pages instead of overmap
/// transit.
/datum/exterior_route/southern_cross/authored_placements()
	return list(list(Z_LEVEL_CARRIER, 1, 0, world.maxy - 2 + page_size, "Exploration Carrier"))

// Skybox Settings
/datum/skybox_settings/southern_cross
	icon_state = "dyable"
	random_color = TRUE

// For making the 6-in-1 holomap, we calculate some offsets
#define SOUTHERN_CROSS_MAP_SIZE 160 // Width and height of compiled in Southern Cross z levels.
#define SOUTHERN_CROSS_HOLOMAP_CENTER_GUTTER 40 // 40px central gutter between columns
#define SOUTHERN_CROSS_HOLOMAP_MARGIN_X ((HOLOMAP_ICON_SIZE - (2*SOUTHERN_CROSS_MAP_SIZE) - SOUTHERN_CROSS_HOLOMAP_CENTER_GUTTER) / 2) // 100
#define SOUTHERN_CROSS_HOLOMAP_MARGIN_Y ((HOLOMAP_ICON_SIZE - (3*SOUTHERN_CROSS_MAP_SIZE)) / 2) // 60

/datum/map_z_level/southern_cross/station
	flags = MAP_LEVEL_STATION|MAP_LEVEL_CONTACT|MAP_LEVEL_PLAYER|MAP_LEVEL_CONSOLES
	holomap_legend_x = 220
	holomap_legend_y = 160

/datum/map_z_level/southern_cross/station/station_one
	z = Z_LEVEL_STATION_ONE
	name = "Deck 1"
	base_turf = /turf/space
	transit_chance = 6
	holomap_offset_x = SOUTHERN_CROSS_HOLOMAP_MARGIN_X - 40
	holomap_offset_y = SOUTHERN_CROSS_HOLOMAP_MARGIN_Y + SOUTHERN_CROSS_MAP_SIZE*0

/datum/map_z_level/southern_cross/station/station_two
	z = Z_LEVEL_STATION_TWO
	name = "Deck 2"
	base_turf = /turf/simulated/open
	transit_chance = 6
	holomap_offset_x = SOUTHERN_CROSS_HOLOMAP_MARGIN_X - 40
	holomap_offset_y = SOUTHERN_CROSS_HOLOMAP_MARGIN_Y + SOUTHERN_CROSS_MAP_SIZE*1

/datum/map_z_level/southern_cross/station/station_three
	z = Z_LEVEL_STATION_THREE
	name = "Deck 3"
	base_turf = /turf/simulated/open
	transit_chance = 6
	holomap_offset_x = HOLOMAP_ICON_SIZE - SOUTHERN_CROSS_HOLOMAP_MARGIN_X - SOUTHERN_CROSS_MAP_SIZE - 40
	holomap_offset_y = SOUTHERN_CROSS_HOLOMAP_MARGIN_Y + SOUTHERN_CROSS_MAP_SIZE*1

/datum/map_z_level/southern_cross/centcom
	z = Z_LEVEL_CENTCOM
	name = "Centcom"
	flags = MAP_LEVEL_ADMIN|MAP_LEVEL_CONTACT

/datum/map_z_level/southern_cross/carrier
	z = Z_LEVEL_CARRIER
	name = "Exploration Carrier"
	flags = MAP_LEVEL_CONTACT|MAP_LEVEL_PLAYER|MAP_LEVEL_CONSOLES
	base_turf = /turf/space

/datum/map_z_level/southern_cross/transit
	z = Z_LEVEL_TRANSIT
	name = "Transit"
	flags = MAP_LEVEL_ADMIN|MAP_LEVEL_SEALED|MAP_LEVEL_PLAYER|MAP_LEVEL_CONTACT

// Surface-level teleporters (mine/wild) and the Sif planet datum removed with the
// planetary z-levels in the station-only trim.

/obj/effect/map_effect/portal/master/side_a/plains_to_caves
	portal_id = "plains_caves-normal"

/obj/effect/map_effect/portal/master/side_b/caves_to_plains
	portal_id = "plains_caves-normal"

/obj/effect/map_effect/portal/master/side_a/plains_to_caves/river
	portal_id = "plains_caves-river"

/obj/effect/map_effect/portal/master/side_b/caves_to_plains/river
	portal_id = "plains_caves-river"


/obj/effect/map_effect/portal/master/side_a/caves_to_wilderness
	portal_id = "caves_wilderness-normal"

/obj/effect/map_effect/portal/master/side_b/wilderness_to_caves
	portal_id = "caves_wilderness-normal"

/obj/effect/map_effect/portal/master/side_a/caves_to_wilderness/river
	portal_id = "caves_wilderness-river"

/obj/effect/map_effect/portal/master/side_b/wilderness_to_caves/river
	portal_id = "caves_wilderness-river"

//Suit Storage Units

/obj/machinery/suit_cycler/exploration
	name = "Explorer suit cycler"
	model_text = "Exploration"
	req_one_access = list(ACCESS_PILOT,ACCESS_EXPLORER)

/obj/machinery/suit_cycler/pilot
	name = "Pilot suit cycler"
	model_text = "Pilot"
	req_access = null
	req_one_access = list(ACCESS_PILOT,ACCESS_EXPLORER)

/datum/map/southern_cross/get_map_info()
	. = list()
	. +=  "The NLS [full_name] is a small waystation in orbit of the frozen garden world of Sif, jewel of the Vir system.<br>"
	. +=  "Humanity stands on the precipice of a technological singularity, and the vast majority of the Solar Confederate Government would rather it move firmly away from the edge. <br>"
	. +=  "Though Vir is typically peaceful, the system has seen its fair share of conflict in the face of technological extremists, rogue drone intelligence, and worse.<br>"
	. +=  "As an employee of NanoTrasen, operators of the Southern Cross and one of the galaxy's largest research corporations, you're probably just here to do a job."
	return jointext(., "<br>")
