/datum/event/horde_infestation
	announceWhen	= 30
	endWhen		= 200
	var/spawncount = 1 as num
	var/list/vents //: list(/obj/machinery/atmospherics/unary/vent_pump)
	var/spiders = FALSE as num
	var/metroids = FALSE as num
	var/list/alive_metroids //: list(/mob/living)

CAPABILITIES(/datum/event/horde_infestation)
	owns_many(nameof(alive_metroids))
	ref_many(nameof(vents))

/datum/event/horde_infestation/setup()
	set_announceWhen(rand(announceWhen, announceWhen + 60))

	for(var/obj/machinery/atmospherics/unary/vent_pump/temp_vent in REGISTRY_MEMBERS(REGISTRY_MACHINES)) //Gathering together all possible areas to spawn mobs.
		// Added a couple areas to the exclusion.
		var/area/in_area = get_area(temp_vent)
		if(in_area.flag_check(AREA_FORBID_EVENTS))
			continue
		if(!is_welded(temp_vent) && temp_vent.network && (temp_vent.loc.z in using_map.station_levels)) //No spawns on welded vents
			if(temp_vent.network.normal_members.len > 10) //Most our networks are 40. SM is 4 and toxins is 2. This needed to change in order to spawn.
				rel_add(src, nameof(vents), temp_vent)

	if(prob(50)) //50/50 chance on spiders or metroids.
		log_game("Hord event, spiders selected.")
		spawncount = rand(4 * severity, 10 * severity)
		GLOB.sent_spiders_to_station = 0
		spiders = TRUE

	else
		log_game("Horde event, metroids selected.")
		spawncount = rand(2 * severity, 4 * severity)
		metroids = TRUE


/datum/event/horde_infestation/announce()
	if(spiders) //Horrible way of doing this
		GLOB.command_announcement.Announce("Unidentified lifesigns detected coming aboard [station_name()]. Secure any exterior access, including ducting and ventilation.", "Lifesign Alert", new_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS)
	if(metroids) //Horrible way of doing this
		GLOB.command_announcement.Announce("High-energy lifeforms detected coming aboard [station_name()]. All crew members, stay alert, and listen to security instructions.", "Lifesign Alert", new_sound = 'sound/misc/alarm1.ogg')

/datum/event/horde_infestation/start()
	if(spiders)
		for(var/obj/machinery/atmospherics/unary/vent_pump/temp_vent in REGISTRY_MEMBERS(REGISTRY_MACHINES))
			// Added a couple areas to the exclusion. Also made this actually work.
			var/area/in_area = get_area(temp_vent)
			if(in_area.flag_check(AREA_FORBID_EVENTS))
				continue
			if(!is_welded(temp_vent) && temp_vent.network && (temp_vent.loc.z in using_map.station_levels))
				if(temp_vent.network.normal_members.len > 10) //Most our networks are 40. SM is 4 and toxins is 2. This needed to change to 10 from 50 in order for spawns to work.
					var/area/A = get_area(temp_vent)
					if(!(A.flag_check(AREA_FORBID_EVENTS)))
						rel_add(src, nameof(vents), temp_vent)

		while((spawncount >= 1) && length(vents))
			var/obj/vent = DEFAULTPICK(vents, null)
		// adding spider EGGS to the possible spawns instead of singular spiderling spawns.
			var/spawn_spiderlings = pickweight(list(
				/obj/effect/spider/spiderling/space = 95,
				/obj/effect/spider/eggcluster/space = 4,
				/obj/effect/spider/eggcluster/royal/space = 1
				))
			new spawn_spiderlings(vent.loc) // No nurses //Oh my JESUS CHRIST, this slipped past me. Literally no nurses. Well guess what, nurses are back.
			rel_remove(src, nameof(vents), vent)
			spawncount--
	if(metroids)
		while((spawncount >= 1) && length(vents))
			var/obj/vent = DEFAULTPICK(vents, null)
			var/spawn_metroids = pickweight(list(
				/mob/living/simple_mob/metroid/juvenile/baby = 60,
				/mob/living/simple_mob/metroid/juvenile/super = 30,
				/mob/living/simple_mob/metroid/juvenile/alpha = 10,
				/mob/living/simple_mob/metroid/juvenile/gamma = 3,
				/mob/living/simple_mob/metroid/juvenile/zeta = 2,
				/mob/living/simple_mob/metroid/juvenile/omega = 1,
				))
			rel_add(src, nameof(alive_metroids), new spawn_metroids(get_turf(vent)))
			rel_remove(src, nameof(vents), vent)
			spawncount--
		rel_clear(src, nameof(vents))

/datum/event/horde_infestation/end()
	if(spiders)
		return
	if(metroids)
		var/list/area_names /*: list(text) */ = list()
		for(var/metroids in alive_metroids)
			var/mob/living/M = metroids
			if(!M || M.stat == DEAD)
				continue
			var/area/metroid_area = get_area(M)
			if(!metroid_area) //Huh, really?
				if(!get_turf(M)) //No turf either?
					spent(M) //Must have been nullspaced
				continue
			area_names |= metroid_area.name
		if(area_names.len)
			var/english_list = english_list(area_names)
			GLOB.command_announcement.Announce("Sensors have narrowed down remaining lifeforms to the following areas: [english_list]", "Lifesign Alert") //No sound intentionally.
