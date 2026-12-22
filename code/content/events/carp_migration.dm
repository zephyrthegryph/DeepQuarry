/datum/event/carp_migration
	startWhen		= 0		// Start immediately
	announceWhen	= 45	// Adjusted by setup
	endWhen			= 75	// Adjusted by setup
	var/carp_cap	= 10 as num
	var/list/spawned_carp //: list(/mob/living/simple_mob)

CAPABILITIES(/datum/event/carp_migration)
	owns_many(nameof(spawned_carp))

/datum/event/carp_migration/setup()
	if(prob(50))
		log_game("carp migration: event setup prob() failed, killing")
		kill()
		return
	set_announceWhen(rand(30, 60)) // 1 to 2 minutes
	set_endWhen(endWhen + severity * 25)
	carp_cap = 2 + 3 ** severity // No more than this many at once regardless of waves. (5, 11, 29)

/datum/event/carp_migration/start()
	if(affecting_z)
		affecting_z -= using_map.sealed_levels // Space levels only please!
	..()

/datum/event/carp_migration/announce()
	var/announcement = ""
	if(severity == EVENT_LEVEL_MAJOR)
		announcement = "Massive migration of unknown biological entities has been detected near [location_name()], please stand-by."
	else
		announcement = "Unknown biological [length(spawned_carp) == 1 ? "entity has" : "entities have"] been detected near [location_name()], please stand-by."
	GLOB.command_announcement.Announce(announcement, "Lifesign Alert")

/datum/event/carp_migration/tick()
	if(activeFor % 5 != 0)
		return // Only process every 10 seconds.
	if(count_spawned_carps() < carp_cap)
		spawn_fish(rand(3, 3 + severity * 2) - 1, 1, severity + 2)

/datum/event/carp_migration/proc/spawn_fish(num_groups as num, group_size_min as num, group_size_max as num, dir as num) as null
	if(isnull(dir))
		dir = pick(GLOB.cardinal)

	// Check if any landmarks exist!
	var/list/spawn_locations /*: list(/atom) */ = list()
	for(var/obj/effect/landmark/C in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(C.name == "carpspawn" && (C.z in affecting_z))
			spawn_locations.Add(C.loc)
	if(spawn_locations.len) // Okay we've got landmarks, lets use those!
		shuffle_inplace(spawn_locations)
		num_groups = min(num_groups, spawn_locations.len)
		for (var/i = 1, i <= num_groups, i++)
			var/group_size = rand(group_size_min, group_size_max)
			for (var/j = 0, j < group_size, j++)
				spawn_one_carp(spawn_locations[i])
		return

	// Okay we did *not* have any landmarks, so lets do our best!
	var/i = 1
	while (i <= num_groups)
		if(!affecting_z.len)
			return
		var/Z = pick(affecting_z)
		var/group_size = rand(group_size_min, group_size_max)
		var/turf/map_center = locate(round(world.maxx/2), round(world.maxy/2), Z)
		var/turf/group_center = pick_random_edge_turf(dir, Z, TRANSITIONEDGE + 2)
		var/list/turfs /*: list(/turf|null) */ = getcircle(group_center, 2)
		for (var/j = 0, j < group_size, j++)
			var/mob/living/simple_mob/animal/M = spawn_one_carp(turfs[(i % turfs.len) + 1])
			// Ray trace towards middle of the map to find where they can stop just outside of structure/ship.
			var/turf/target
			for(var/turf/T in getline(get_turf(M), map_center))
				if(!T.is_space())
					break;
				target = T
			M.ai_brain?.give_destination(target)
		i++

// Spawn a single carp at given location.
/datum/event/carp_migration/proc/spawn_one_carp(loc /*: /atom */) as /mob/living/simple_mob/animal
	var/mob/living/simple_mob/animal/carp_to_spawn = new /mob/living/simple_mob/animal/space/carp/event(loc)
	observe(carp_to_spawn, /datum/notice/qdeleting, src, then(PROC_REF(on_carp_destruction)))
	rel_add(src, nameof(spawned_carp), carp_to_spawn)
	return carp_to_spawn

// Counts living carp spawned by this event.
/datum/event/carp_migration/proc/count_spawned_carps() as num
	. = 0
	for(var/mob/living/simple_mob/animal/M as anything in spawned_carp)
		if(!QDELETED(M) && M.stat != DEAD)
			. += 1

// If carp is bomphed, remove it from the list.
/datum/event/carp_migration/proc/on_carp_destruction(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/mob/carp_to_remove = A.target
	own_take_member(src, nameof(spawned_carp), carp_to_remove)
	unobserve(carp_to_remove, /datum/notice/qdeleting, src)

/datum/event/carp_migration/end()
	. = ..()
	// Clean up carp that died in space for some reason.
	for(var/mob/living/simple_mob/SM in spawned_carp)
		if(SM.stat == DEAD)
			var/turf/T = get_turf(SM)
			if(istype(T, /turf/space))
				if(prob(75))
					spent(SM)

// Overmap version
/datum/event/carp_migration/overmap/announce()
	return
