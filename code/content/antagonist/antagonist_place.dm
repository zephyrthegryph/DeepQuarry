/datum/antagonist/proc/get_starting_locations() as null
	if(landmark_id)
		rel_clear(src, nameof(starting_locations))
		for(var/obj/effect/landmark/L in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
			if(L.name == landmark_id)
				rel_add(src, nameof(starting_locations), get_turf(L))

/datum/antagonist/proc/announce_antagonist_spawn() as null

	if(spawn_announcement)
		if(announced)
			return
		announced = 1
		after(src, spawn_announcement_delay || 0, PROC_REF(make_spawn_announcement))
	return

/datum/antagonist/proc/make_spawn_announcement() as null
	if(spawn_announcement_sound)
		GLOB.command_announcement.Announce("[spawn_announcement]", "[spawn_announcement_title ? spawn_announcement_title : "Priority Alert"]", new_sound = spawn_announcement_sound)
	else
		GLOB.command_announcement.Announce("[spawn_announcement]", "[spawn_announcement_title ? spawn_announcement_title : "Priority Alert"]")

/datum/antagonist/proc/place_mob(mob/living/mob) as null
	if(!starting_locations || !length(starting_locations))
		return
	var/turf/T = pick_mobless_turf_if_exists(starting_locations)
	mob.forceMove(T)
