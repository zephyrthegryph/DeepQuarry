/datum/event/camera_damage/start()
	var/obj/machinery/camera/C = acquire_random_camera()
	if(!C)
		return

	var/severity_range = 0
	switch(severity)
		if(EVENT_LEVEL_MUNDANE)
			severity_range = 0
		if(EVENT_LEVEL_MODERATE)
			severity_range = 7
		if(EVENT_LEVEL_MAJOR)
			severity_range = 15

	for(var/obj/machinery/camera/cam in exterior_range(severity_range,C))
		if(is_valid_camera(cam))
			if(prob(2*severity))
				cam.take_damage(cam.max_integrity * (1 - atom_rules_of(cam).integrity_failure) + DAMAGE_PRECISION, BRUTE, MELEE)
			else
				wires_cut(cam, WIRE_MAIN_POWER1)
				if(prob(5*severity))
					wires_cut(cam, WIRE_CAM_ALARM)

/datum/event/camera_damage/proc/acquire_random_camera(remaining_attempts = 5 as num) as /obj/machinery/camera
	if(!REGISTRY_COUNT(REGISTRY_CAMERAS))
		return
	if(!remaining_attempts)
		return

	var/obj/machinery/camera/C = pick(REGISTRY_MEMBERS(REGISTRY_CAMERAS))
	if(is_valid_camera(C))
		return C
	return acquire_random_camera(remaining_attempts - 1)

/datum/event/camera_damage/proc/is_valid_camera(obj/machinery/camera/C) as num
	// Only return a functional camera, not installed in a silicon/hardsuit/circuit/etc, and that exists somewhere players have access
	var/turf/T = get_turf(C)
	return T && C.can_use() && istype(C.loc, /turf) && (T.z in using_map.player_levels)
