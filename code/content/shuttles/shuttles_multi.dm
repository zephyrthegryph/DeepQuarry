//This is a holder for things like the Skipjack and Nuke shuttle.
// Formerly /datum/shuttle/multi_shuttle
/datum/shuttle/autodock/multi
	var/list/destination_tags //: list(text)
	var/list/destinations_cache //: list(/obj/effect/shuttle_landmark)
	var/last_cache_rebuild_time = 0 as num
	category = /datum/shuttle/autodock/multi

	var/cloaked = FALSE as num
	var/can_cloak = FALSE as num

	var/cooldown = 20 as num
	var/last_move = 0 as num //the time at which we last moved

	var/announcer //: text|null
	var/arrival_message //: text|null
	var/departure_message //: text|null

	var/obj/effect/shuttle_landmark/start_location
	var/obj/effect/shuttle_landmark/last_location
	var/legit = FALSE as num

/datum/shuttle/autodock/multi/New()
	..()
	rel_set(src, nameof(start_location), current_location())
	rel_set(src, nameof(last_location), current_location())

/datum/shuttle/autodock/multi/proc/set_destination(destination_key, mob/user) as null
	if(moving_status != SHUTTLE_IDLE)
		return
	var/list/destinations /*: list(text = /obj/effect/shuttle_landmark) */ = get_destinations()
	rel_set(src, nameof(next_location), destinations[destination_key])
	if(!next_location())
		WARNING("Shuttle [src] set to destination we can't find: [destination_key]")

/// Name -> landmark, built fresh from the destinations_cache relation list (a deleted landmark leaves it).
/datum/shuttle/autodock/multi/proc/get_destinations() as /list /*returns: list(text = /obj/effect/shuttle_landmark)*/
	if (last_cache_rebuild_time < SSshuttles.landmark_registration_time())
		build_destinations_cache()
	var/list/by_name /*: list(text = /obj/effect/shuttle_landmark) */ = list()
	for(var/obj/effect/shuttle_landmark/landmark as anything in destinations_cache)
		by_name["[landmark.name]"] = landmark
	return by_name

/datum/shuttle/autodock/multi/proc/build_destinations_cache() as null
	STAMP(src, last_cache_rebuild_time, CLOCK_WORLD)
	rel_clear(src, nameof(destinations_cache))
	for(var/destination_tag in destination_tags)
		var/obj/effect/shuttle_landmark/landmark = SSshuttles.get_landmark(destination_tag)
		if (istype(landmark))
			rel_add(src, nameof(destinations_cache), landmark)

/datum/shuttle/autodock/multi/perform_shuttle_move()
	..()
	STAMP(src, last_move, CLOCK_WORLD)

/datum/shuttle/autodock/multi/proc/announce_departure() as null
	if(cloaked || isnull(departure_message))
		return
	GLOB.command_announcement.Announce(departure_message, (announcer ? announcer : "[using_map.boss_name]"))

/datum/shuttle/autodock/multi/proc/announce_arrival() as null
	if(cloaked || isnull(arrival_message))
		return
	GLOB.command_announcement.Announce(arrival_message, (announcer ? announcer : "[using_map.boss_name]"))

CAPABILITIES(/datum/shuttle/autodock/multi)
	ref_one(nameof(start_location), /obj/effect/shuttle_landmark)
	ref_one(nameof(last_location), /obj/effect/shuttle_landmark)
	ref_many(nameof(destinations_cache))
