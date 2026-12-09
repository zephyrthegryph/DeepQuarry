/datum/event2/meta/carp_migration
	name = "carp migration"
	event_class = "carp"
	departments = list(DEPARTMENT_SECURITY, DEPARTMENT_EVERYONE)
	chaos = 30
	chaotic_threshold = EVENT_CHAOS_THRESHOLD_MEDIUM_IMPACT
	event_type = /datum/event2/event/mob_spawning/carp_migration

/datum/event2/meta/carp_migration/get_weight()
	return 10 + (GLOB.metric.count_people_in_department(DEPARTMENT_SECURITY) * 20) + (GLOB.metric.count_all_space_mobs() * 40)


/datum/event2/event/mob_spawning/carp_migration
	announce_delay_lower_bound = 1 MINUTE
	announce_delay_upper_bound = 2 MINUTES
	length_lower_bound = 30 SECONDS
	length_upper_bound = 1 MINUTE
	var/carp_cap = 30 as num // No more than this many (living) carp can exist from this event.
	var/carp_smallest_group = 3 as num
	var/carp_largest_group = 5 as num
	var/carp_wave_cooldown = 10 SECONDS as num

	COOLDOWN_DECLARE(carp_wave_cooldown_until) // Last world.time we spawned a carp wave.

/datum/event2/event/mob_spawning/carp_migration/announce()
	var/announcement = "Unknown biological entities been detected near \the [location_name()], please stand-by."
	GLOB.command_announcement.Announce(announcement, "Lifesign Alert", new_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS)

/datum/event2/event/mob_spawning/carp_migration/event_tick()
	if(!COOLDOWN_FINISHED(src, carp_wave_cooldown_until))
		return
	COOLDOWN_START(src, carp_wave_cooldown_until, carp_wave_cooldown)

	if(count_spawned_mobs() < carp_cap)
		spawn_mobs_in_space(
			mob_type = /mob/living/simple_mob/animal/space/carp/event,
			number_of_groups = rand(1, 4),
			min_size_of_group = carp_smallest_group,
			max_size_of_group = carp_largest_group
		)

/datum/event2/event/mob_spawning/carp_migration/end()
	// Clean up carp that died in space for some reason.
	for(var/mob/living/simple_mob/SM in spawned_mobs)
		if(SM.stat == DEAD)
			var/turf/T = get_turf(SM)
			if(istype(T, /turf/space))
				if(prob(75))
					spent(SM)
