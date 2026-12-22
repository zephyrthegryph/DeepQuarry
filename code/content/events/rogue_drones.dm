/datum/event/rogue_drone
	endWhen = 1000
	var/list/drones_list //: list(/mob/living/simple_mob)

CAPABILITIES(/datum/event/rogue_drone)
	owns_many(nameof(drones_list))

/datum/event/rogue_drone/start()
	//spawn them at the same place as carp
	var/list/possible_spawns /*: list(/obj/effect/landmark) */ = list()
	for(var/obj/effect/landmark/C in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(C.name == "carpspawn")
			possible_spawns.Add(C)

	//25% chance for this to be a false alarm
	var/num
	if(prob(25))
		num = 0
	else
		num = rand(2,6)
	if(!length(possible_spawns))
		return
	for(var/i=0, i<num, i++)
		var/mob/living/simple_mob/mechanical/combat_drone/event/D = new(get_turf(pick(possible_spawns)))
		rel_add(src, nameof(drones_list), D)

/datum/event/rogue_drone/announce()
	var/msg
	var/rng = rand(1,5)
	switch(rng)
		if(1)
			msg = "A combat drone wing operating in close orbit above Sif has failed to return from a anti-piracy sweep.  If any are sighted, \
			approach with caution."
		if(2)
			msg = "Contact has been lost with a combat drone wing in Sif orbit.  If any are sighted in the area, approach with \
			caution."
		if(3)
			msg = "Unidentified hackers have targeted a combat drone wing deployed around Sif. If any are sighted in the area, approach with caution."
		if(4)
			msg = "A passing derelict ship's drone defense systems have just activated. If any are sighted in the area, use caution." // Restored original message.
		if(5)
			msg = "We're detecting a swarm of small objects approaching your [using_map.facility_type].  Most likely a bunch of drones.  Please exercise caution if you see any."
	GLOB.command_announcement.Announce(msg, "Rogue drone alert", new_sound = ANNOUNCER_MSG_DRONEPOD)

/datum/event/rogue_drone/end()
	var/num_recovered = 0
	for(var/mob/living/simple_mob/mechanical/combat_drone/D in drones_list)
		fx_sparks(D.loc, 3, FALSE)
		D.z = using_map.admin_levels[1]
		D.set_loot_list(list())

		spent(D)
		num_recovered++

	if(num_recovered > length(drones_list) * 0.75)
		GLOB.command_announcement.Announce("The drones that were malfunctioning have been recovered safely.", "Rogue drone alert")
	else
		GLOB.command_announcement.Announce("We're disappointed at the loss of the drones, but the survivors have been recovered.", "Rogue drone alert")
