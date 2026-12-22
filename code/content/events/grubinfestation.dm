/datum/event/grub_infestation
	announceWhen	= 90
	endWhen			= 200
	var/spawncount = 1 as num
	var/list/vents //: list(/obj/machinery)
	var/give_positions = 0 as num

/datum/event/grub_infestation/setup()
	set_announceWhen(rand(announceWhen, announceWhen + 60))

	spawncount = rand(2 * severity, 6 * severity)

	for(var/obj/machinery/atmospherics/unary/vent_pump/temp_vent in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		var/area/A = get_area(temp_vent)
		if(A.flag_check(AREA_FORBID_EVENTS))
			continue
		if(!is_welded(temp_vent) && temp_vent.network && (temp_vent.loc.z in using_map.station_levels))
			if(temp_vent.network.normal_members.len > 10) //Most our networks are 40. SM is 4 and toxins is 2. This needed to change in order to spawn.
				rel_add(src, nameof(vents), temp_vent)

/datum/event/grub_infestation/announce()
	GLOB.command_announcement.Announce("Solargrubs detected coming aboard [station_name()]. Please clear them out before this starts to affect productivity. All crew efforts are appreciated and encouraged.", "Lifesign Alert", new_sound = ANNOUNCER_MSG_UNIDENTIFIED_LIFESIGNS)

/datum/event/grub_infestation/start()
	while((spawncount >= 1) && length(vents))
		var/obj/vent = DEFAULTPICK(vents, null)
		var/mob/living/simple_mob/animal/solargrub_larva/larva = new(get_turf(vent))
		larva.tracked = TRUE
		rel_remove(src, nameof(vents), vent)
		spawncount--
	rel_clear(src, nameof(vents))

/datum/event/grub_infestation/end()
	var/list/area_names /*: list(text) */ = list()
	for(var/mob/living/G as anything in REGISTRY_MEMBERS(REGISTRY_SOLARGRUBS))
		if(!G || G.stat == DEAD)
			continue
		if(istype(G, /mob/living/simple_mob/animal/solargrub_larva))
			var/mob/living/simple_mob/animal/solargrub_larva/L = G
			if(!(L.tracked))
				continue
		if(istype(G, /mob/living/simple_mob/vore/solargrub))
			var/mob/living/simple_mob/vore/solargrub/S = G
			if(!(S.tracked))
				continue
		var/area/grub_area = get_area(G)
		if(!grub_area) //Huh, really?
			if(!get_turf(G)) //No turf either?
				spent(G) //Must have been nullspaced
			continue
		area_names |= grub_area.name
	if(area_names.len)
		var/english_list = english_list(area_names)
		GLOB.command_announcement.Announce("Sensors have narrowed down remaining active solargrubs to the following areas: [english_list]", "Lifesign Alert")

CAPABILITIES(/datum/event/grub_infestation)
	ref_many(nameof(vents))
