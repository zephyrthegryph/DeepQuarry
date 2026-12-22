//When an AI is activated, it can choose from a list of non-slaved borgs to have as a slave.
/proc/free_borg_choices() as /list /*returns: list(text = /mob/living/silicon/robot)*/
	var/list/borgs /*: list(text = /mob/living/silicon/robot) */ = list()
	for (var/mob/living/silicon/robot/A in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if (A.stat == 2 || A.connected_ai || A.scrambledcodes || istype(A,/mob/living/silicon/robot/drone))
			continue
		var/name = "[A.real_name] ([A.modtype] [A.braintype])"
		borgs[name] = A
	return borgs

//When a borg is activated, it can choose which AI it wants to be slaved to
/proc/active_ais() as /list /*returns: list(/mob/living/silicon/ai)*/
	. = list()
	for(var/mob/living/silicon/ai/A in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
		if(A.stat == DEAD)
			continue
		if(A.control_disabled == 1)
			continue
		. += A
	return .

//Find an active ai with the least borgs. VERBOSE PROCNAME HUH!
/proc/select_active_ai_with_fewest_borgs() as /mob/living/silicon/ai
	var/mob/living/silicon/ai/selected
	var/list/active /*: list(/mob/living/silicon/ai) */ = active_ais()
	for(var/mob/living/silicon/ai/A in active)
		if(!selected || (selected.connected_robots.len > A.connected_robots.len))
			selected = A

	return selected
