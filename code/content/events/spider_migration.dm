/datum/event/spider_migration
	announceWhen	= 50
	endWhen 		= 900

	var/list/spawned_spider //: list(/mob/living/simple_mob)

CAPABILITIES(/datum/event/spider_migration)
	owns_many(nameof(spawned_spider))

/datum/event/spider_migration/setup()
	set_announceWhen(rand(40, 60))
	set_endWhen(rand(600,1200))

/datum/event/spider_migration/announce()
	var/announcement = ""
	if(severity == EVENT_LEVEL_MAJOR)
		announcement = "Massive migration of unknown biological entities has been detected near [station_name()], please stand-by." // Restore original message.
	else
		announcement = "Unknown biological [length(spawned_spider) == 1 ? "entity has" : "entities have"] been detected near [station_name()], please stand-by." // Restore original message.
	GLOB.command_announcement.Announce(announcement, "Lifesign Alert", new_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS)

/datum/event/spider_migration/start()
	if(severity == EVENT_LEVEL_MAJOR)
		spawn_spider(REGISTRY_COUNT(REGISTRY_LANDMARKS))
	else if(severity == EVENT_LEVEL_MODERATE)
		spawn_spider(rand(4, 6)) 			//12 to 30 spider, in small groups
	else
		spawn_spider(rand(1, 3), 1, 2)	//1 to 6 spider, alone or in pairs

/datum/event/spider_migration/proc/spawn_spider(num_groups as num, group_size_min=3 as num, group_size_max=5 as num) as null
	var/list/spawn_locations = list()

	for(var/obj/effect/landmark/C in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(C.name == "carpspawn")
			spawn_locations.Add(C.loc)
	spawn_locations = shuffle(spawn_locations)
	num_groups = min(num_groups, spawn_locations.len)

	var/i = 1
	while (i <= num_groups)
		var/group_size = rand(group_size_min, group_size_max)
		for (var/j = 1, j <= group_size, j++)
			rel_add(src, nameof(spawned_spider), new /mob/living/simple_mob/animal/giant_spider/frost/event(spawn_locations[i]))
		i++

/datum/event/spider_migration/end()
	for(var/mob/living/simple_mob/SM in spawned_spider)
		if(!SM.stat)
			var/turf/T = get_turf(SM)
			if(istype(T, /turf/space))
				if(prob(75))
					spent(SM)
