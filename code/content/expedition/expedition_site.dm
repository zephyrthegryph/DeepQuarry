// A single generated expedition site, one per dynamically-allocated z-level.
// Holds the site's identity, its bound mission, the crew deployed to it, and the
// lifecycle bookkeeping the controller uses to recycle the z-level once the crew
// has left.
/datum/expedition_site
	/// Human-readable designation, e.g. "Site Theta-3".
	var/name = "Expedition Site" as text
	/// The z-level this site occupies.
	var/z_level = 0 as num
	var/deck_number = 1 as num
	/// Configured ports stay available even when the last ship leaves.
	var/resident_port = FALSE as num
	var/list/deck_levels //: list(num)
	/// Difficulty band the site was rolled at.
	var/difficulty = EXP_DIFF_LOW as num
	/// Size band (EXP_SIZE_*) — scales POI/loot count and building footprints.
	var/size = EXP_SIZE_SMALL as num
	/// EXP_STATUS_* lifecycle status.
	var/status = EXP_STATUS_GENERATING as num
	/// A safe, walkable turf crews arrive on.
	var/tmp/turf/landing
	/// Cached walkable floors, for content placement and respawns.
	var/list/floors //: list(/turf)
	/// The mission bound to this site (may be null for a raw debug site).
	var/datum/expedition_mission/mission
	/// Reproducible planner input and realized station geometry for this site.
	var/generation_seed as num|null
	var/datum/generated_station_spec/station_spec
	var/datum/generated_station_materialization/station_materialization
	/// The enemy faction (EXP_FACTION_*) guarding this site — themes every hostile spawn.
	var/faction = EXP_FACTION_FAUNA as num
	/// Mobs that have deployed here (for reward payout).
	var/datum/shuttle/constructed/contract_ship
	var/list/participants //: list(/mob/living)
	/// The short-jump craft assigned to this expedition.
	var/tmp/datum/shuttle/autodock/overmap/assigned_shuttle
	/// Authoritative vessel assignment; survives console replacement or deletion.
	var/tmp/datum/flight_vessel/assigned_flight_vessel
	/// The craft's control console, used as the physical payout point.
	var/tmp/obj/machinery/computer/shuttle_control/explore/origin_console
	var/tmp/turf/payout_turf
	/// Overmap destination and landing waypoint owned by this site (implicit OWN).
	var/obj/effect/overmap/visitable/sector/expedition/overmap_sector
	var/obj/effect/shuttle_landmark/automatic/expedition/landing_waypoint
	/// Stable destination registry key used before and after physical generation.
	var/flight_destination_id as text|null
	/// Planet destination that owns this surface site.
	var/parent_destination_id as text|null
	/// world.time at generation, and the last time a player was aboard.
	var/generated_at = 0 as num
	var/last_occupied = 0 as num
	/// world.time of the most recent deploy; guards against release during the
	/// bluespace-travel window (0 until the first deploy).
	var/deployed_at = 0 as num
	/// Set once the mission's on_complete() has fired, so it only pays out once.
	var/rewarded = FALSE as num

CAPABILITIES(/datum/expedition_site)
	links(/datum/expedition_site::origin_console, /obj/machinery/computer/shuttle_control/explore::active_expedition)
	owns_one(nameof(overmap_sector), /obj/effect/overmap/visitable/sector/expedition)
	owns_one(nameof(landing_waypoint), /obj/effect/shuttle_landmark/automatic/expedition)
	owns_one(nameof(mission), /datum/expedition_mission)
	owns_one(nameof(station_defense), /datum/generated_station_defense_runtime)
	owns_one(nameof(station_director), /datum/generated_station_director)
	owns_one(nameof(station_materialization), /datum/generated_station_materialization)
	owns_one(nameof(station_simulation), /datum/generated_station_simulation)
	owns_one(nameof(station_spec), /datum/generated_station_spec)
	owns_one(nameof(station_utilities), /datum/generated_station_utility_topology)
	owns_many(nameof(station_controls))
	ref_one(nameof(contract_ship), /datum/shuttle/constructed)
	ref_many(nameof(participants), /mob/living)
	ref_one(nameof(assigned_shuttle), /datum/shuttle/autodock/overmap)
	ref_one(nameof(assigned_flight_vessel), /datum/flight_vessel)
	ref_one(nameof(landing))
	ref_one(nameof(payout_turf))

/datum/expedition_site/New(_z_level as num, _difficulty = EXP_DIFF_LOW as num, turf/_landing)
	z_level = _z_level
	difficulty = _difficulty
	rel_set(src, nameof(landing), _landing)
	STAMP(src, generated_at, CLOCK_WORLD)
	STAMP(src, last_occupied, CLOCK_WORLD)
	rel_clear(src, nameof(participants))


// A random walkable floor on this site (prefers the cached list, falls back to
// a fresh scan if the cache is stale/empty). Biome-agnostic.
/datum/expedition_site/proc/contains_level(level as num) as num
	return level == z_level || (level in deck_levels)

/datum/expedition_site/proc/random_floor() as /turf
	if(deck_number == 1 && length(deck_levels) > 1)
		var/datum/expedition_site/other = SSexpedition.site_on_level(pick(deck_levels))
		if(other && other != src)
			return other.random_floor()
	if(length(floors))
		var/turf/T = pick(floors)
		if(expedition_is_walkable(T) && T.z == z_level)
			return T
	// Rebuild the cache.
	floors = list()
	for(var/turf/T in block(locate(1, 1, z_level), locate(world.maxx, world.maxy, z_level)))
		if(expedition_is_walkable(T))
			LAZYADD(floors, T)
	if(length(floors))
		return pick(floors)
	return null

/datum/expedition_site/proc/has_active_assignment() as num
	if(contract_ship?.assignment == src)
		return TRUE
	if(assigned_flight_vessel() && !QDELETED(assigned_flight_vessel()) && assigned_flight_vessel().active_expedition() == src)
		return TRUE
	return origin_console() && !QDELETED(origin_console()) && origin_console().active_expedition() == src

/datum/expedition_site/proc/has_travel_lease() as num
	var/datum/flight_destination/destination = SSflight?.destinations[flight_destination_id]
	return LAZYLEN(destination?.active_plans)

/// The landing (a relation view: null once it is gone).
/datum/expedition_site/proc/landing() as /turf
	return landing

/// The assigned_flight_vessel (a relation view: null once it is gone).
/datum/expedition_site/proc/assigned_flight_vessel() as /datum/flight_vessel
	return assigned_flight_vessel

/// The payout_turf (a relation view: null once it is gone).
/datum/expedition_site/proc/payout_turf() as /turf
	return payout_turf

/// The origin_console (a relation view: null once it is gone).
/datum/expedition_site/proc/origin_console() as /obj/machinery/computer/shuttle_control/explore
	return origin_console

/// The site's overmap sector (owned).
/datum/expedition_site/proc/overmap_sector() as /obj/effect/overmap/visitable/sector/expedition
	return overmap_sector

/// The assigned_shuttle (a relation view: null once it is gone).
/datum/expedition_site/proc/assigned_shuttle() as /datum/shuttle/autodock/overmap
	return assigned_shuttle


/datum/shuttle/constructed
	var/datum/expedition_site/assignment

CAPABILITIES_PART(/datum/shuttle/constructed, constructed_expedition)
	ref_one(nameof(assignment), /datum/expedition_site)
