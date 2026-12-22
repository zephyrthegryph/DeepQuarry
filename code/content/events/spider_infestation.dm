GLOBAL_VAR_INIT(sent_spiders_to_station, 0) //: num|null

/datum/event/spider_infestation
	announceWhen	= 90
	var/spawncount = 1 as num


/datum/event/spider_infestation/setup()
	set_announceWhen(rand(announceWhen, announceWhen + 60))
	spawncount = rand(4 * severity, 10 * severity) // spiderlings only have a 50% chance to grow big and strong // old: 4/6 new: 4/10
	GLOB.sent_spiders_to_station = 0

/datum/event/spider_infestation/announce()
	GLOB.command_announcement.Announce("Unidentified lifesigns detected coming aboard [station_name()]. Secure any exterior access, including ducting and ventilation.", "Lifesign Alert", new_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS)


/datum/event/spider_infestation/start()
	var/list/vents /*: list(/obj/machinery/atmospherics/unary/vent_pump) */ = list()
	for(var/obj/machinery/atmospherics/unary/vent_pump/temp_vent in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		// Added a couple areas to the exclusion. Also made this actually work.
		var/in_area = get_area(temp_vent)
		if(istype(in_area, /area/crew_quarters/sleep) || istype(in_area, /area/hallway/secondary/entry))
			continue
		if(!is_welded(temp_vent) && temp_vent.network && (temp_vent.loc.z in using_map.station_levels))
			if(temp_vent.network.normal_members.len > 10) //Most our networks are 40. SM is 4 and toxins is 2. This needed to change to 10 from 50 in order for spawns to work.
				var/area/A = get_area(temp_vent)
				if(!(A.flag_check(AREA_FORBID_EVENTS)))
					vents += temp_vent

	while((spawncount >= 1) && vents.len)
		var/obj/vent = pick(vents)

	// adding spider EGGS to the possible spawns instead of singular spiderling spawns. All spiders now space spiders
		if(severity == 3)
			var/spawn_spiderlings = pickweight(list(
				/obj/effect/spider/spiderling/space = 95,
				/obj/effect/spider/eggcluster/space = 4,
				/obj/effect/spider/eggcluster/royal/space = 1
				))
			new spawn_spiderlings(vent.loc)
		if(severity < 3) //If the severity is less than 3, only spawn regular spiderlings
			new /obj/effect/spider/spiderling/space(vent.loc) // No nurses //Oh my JESUS CHRIST, this slipped past me. Literally no nurses. Well guess what, nurses are back.

		vents -= vent
		spawncount--
