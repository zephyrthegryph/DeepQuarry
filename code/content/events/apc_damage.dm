/datum/event/apc_damage
	var/apcSelectionRange	= 25 as num

/datum/event/apc_damage/start()
	var/obj/machinery/power/apc/A = acquire_random_apc()

	var/severity_range = 0
	switch(severity)
		if(EVENT_LEVEL_MUNDANE)
			severity_range = 0
		if(EVENT_LEVEL_MODERATE)
			severity_range = 7
		if(EVENT_LEVEL_MAJOR)
			severity_range = 15

	for(var/obj/machinery/power/apc/apc in exterior_range(severity_range,A))
		if(is_valid_apc(apc))	//This event "****s up" the "id authenticator" on APCs, emagging and unlocking them.
			key_set(apc, EMAG_EMAGGED, TRUE) //It used to just blue screen the APC and make it so it had to be hacked to unlock,
			key_set(apc, LOCK_LOCKED, FALSE) //but most people ignored it. Now it has an actual effect on the round and opens

/datum/event/apc_damage/proc/acquire_random_apc() as /obj/machinery/power/apc
	var/list/possibleEpicentres /*: list(/obj/effect/landmark) */ = list()
	var/list/apcs /*: list(/obj/machinery/power/apc) */ = list()

	for(var/obj/effect/landmark/newEpicentre in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(newEpicentre.name == "lightsout")
			possibleEpicentres += newEpicentre

	if(!possibleEpicentres.len)
		return

	var/epicentre = pick(possibleEpicentres)
	for(var/obj/machinery/power/apc/apc in exterior_range(apcSelectionRange,epicentre))
		if(is_valid_apc(apc))
			apcs += apc
			// Greatly increase the chance for APCs in maintenance areas to be selected
			var/area/A = get_area(apc)
			if(istype(A,/area/maintenance))
				apcs += apc
				apcs += apc

	if(!apcs.len)
		return

	return pick(apcs)

/datum/event/apc_damage/proc/is_valid_apc(obj/machinery/power/apc/apc) as num
	var/turf/T = get_turf(apc)
	return !apc.is_critical && !is_emagged(apc) && T && (T.z in using_map.player_levels)
