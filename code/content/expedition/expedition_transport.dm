// Ship-facing expedition planning and travel integration.

GLOBAL_LIST_INIT(expedition_threat_bands, list("Low" = EXP_DIFF_LOW, "Medium" = EXP_DIFF_MED, "High" = EXP_DIFF_HIGH)) //: list(text = num)

GLOBAL_LIST_INIT(expedition_mission_types, list( //: list(path)
		/datum/expedition_mission/port/food,
		/datum/expedition_mission/port/fuel,
		/datum/expedition_mission/port/power,
		/datum/expedition_mission/port/clinic,
		/datum/expedition_mission/port/armory,
		/datum/expedition_mission/port/inn,
		/datum/expedition_mission/port/workshop,
		/datum/expedition_mission/port/foundry,
		/datum/expedition_mission/survey,
		/datum/expedition_mission/extermination,
		/datum/expedition_mission/salvage,
		/datum/expedition_mission/retrieval,
		/datum/expedition_mission/rescue,
		/datum/expedition_mission/derelict,
		/datum/expedition_mission/raid,
		/datum/expedition_mission/siege,
		/datum/expedition_mission/recon,
		/datum/expedition_mission/restore,
		/datum/expedition_mission/station_assault,
	))

/obj/effect/overmap/visitable/sector/expedition
	name = "expedition site"
	desc = "A dynamically surveyed expedition destination."
	icon_state = "sector"
	known = TRUE
	in_space = FALSE
	var/tmp/datum/expedition_site/site

/// The crew enters on the inner pad. Translate the shuttle origin so the
/// station-facing edge, preferably an airlock, meets the outer door.
/datum/expedition_site/proc/berth_origin(datum/shuttle/ship) as /turf
	var/turf/pier = port_pad("outer")
	var/turf/entry = port_pad("entry")
	if(!pier || !entry)
		return null
	var/turf/edge = get_step(pier, get_dir(entry, pier))
	if(!istype(edge, /turf/space))
		return null
	var/turf/origin = ship?.interior_origin()
	if(!origin)
		return edge
	var/turf/best
	var/best_depth = 0
	var/best_rank = 0
	for(var/turf/tile as anything in ship.hull_turfs())
		if(tile.z != origin.z)
			continue
		var/dx = tile.x - origin.x
		var/dy = tile.y - origin.y
		var/depth = dx * (edge.x - pier.x) + dy * (edge.y - pier.y)
		if(best && depth > best_depth)
			continue
		var/rank = abs(dx) + abs(dy)
		if(locate_in_list(tile, /obj/machinery/door/airlock))
			rank -= world.maxx + world.maxy
		else if(tile.density)
			rank += world.maxx + world.maxy
		if(!best || depth < best_depth || rank < best_rank)
			best = tile
			best_depth = depth
			best_rank = rank
	if(!best)
		return null
	var/turf/target = locate(edge.x + origin.x - best.x, edge.y + origin.y - best.y, edge.z)
	return istype(target, /turf/space) ? target : null

/obj/effect/shuttle_landmark/automatic/expedition
	name = "Expedition Berth"
	var/tmp/datum/expedition_site/site

/obj/effect/shuttle_landmark/automatic/expedition/shuttle_arrived(datum/shuttle/shuttle)
	. = ..()
	if(!site() || shuttle != site().assigned_shuttle())
		return
	site().status = EXP_STATUS_ACTIVE
	STAMP(site(), deployed_at, CLOCK_WORLD)
	STAMP(site(), last_occupied, CLOCK_WORLD)

/obj/machinery/computer/shuttle_control/explore
	/// Site currently assigned to this craft.
	var/tmp/datum/expedition_site/active_expedition
	COOLDOWN_DECLARE(next_expedition_plot)


/obj/machinery/computer/shuttle_control/explore/proc/expedition_data() as /list /*returns: list(text = null|num|text)*/
	if(!active_expedition() || QDELETED(active_expedition()))
		return null
	var/datum/expedition_mission/M = active_expedition().mission
	return list(
		"name" = active_expedition().name,
		"objective" = M ? M.objective_text() : "Survey the destination.",
		"progress" = M ? M.progress_text() : "-",
		"complete" = active_expedition().status == EXP_STATUS_COMPLETE,
	)

/obj/machinery/computer/shuttle_control/explore/proc/can_plot_expedition() as num
	return !active_expedition() || QDELETED(active_expedition()) || active_expedition().status == EXP_STATUS_EXPIRED

/obj/machinery/computer/shuttle_control/explore/proc/plot_expedition(mob/user, datum/shuttle/autodock/overmap/shuttle, contract, threat_band) as null
	var/datum/flight_vessel/vessel = SSflight?.vessel_for_ship(shuttle.myship())
	var/datum/expedition_site/site = SSexpedition.plot_for_vessel(user, vessel, src, contract, threat_band)
	if(site)
		rel_set(src, nameof(active_expedition), site)
		COOLDOWN_START(src, next_expedition_plot, EXP_LAUNCH_COOLDOWN)

/// The site this landing zone belongs to (a relation view).
/obj/effect/shuttle_landmark/automatic/expedition/proc/site() as /datum/expedition_site
	return site

/// The site this sector belongs to (a relation view).
/obj/effect/overmap/visitable/sector/expedition/proc/site() as /datum/expedition_site
	return site

/// The site assigned to this craft (pairs with the site's origin_console).
/obj/machinery/computer/shuttle_control/explore/proc/active_expedition() as /datum/expedition_site
	return active_expedition

// The site owns its landing waypoint and overmap sector (implicit OWN); their site vars are plain
// one-sided views. The console and the site name each other (a true two-sided pair).
CAPABILITIES(/obj/effect/overmap/visitable/sector/expedition)
	ref_one(nameof(site))
CAPABILITIES(/obj/effect/shuttle_landmark/automatic/expedition)
	ref_one(nameof(site))
