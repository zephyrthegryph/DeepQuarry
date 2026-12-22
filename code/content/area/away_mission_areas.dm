/area
	name = "\improper Unknown Location"
	icon_state = "away"
	var/list/valid_spawn_turfs //: list(/turf)
	var/list/valid_mobs //: list(list(path = num))
	var/list/valid_flora //: list(path = num)
	var/mobcountmax = 0 as num
	var/floracountmax = 0 as num
	var/semirandom = FALSE as num
	var/semirandom_groups = 0 as num
	var/semirandom_group_min = 0 as num
	var/semirandom_group_max = 10 as num
	var/mob_intent = "default" as text	//"default" uses default settings, use "hostile", "retaliate", or "passive" respectively
	var/ghostjoin = FALSE as num		//If true, enables ghost join on semirandom spawned mobs

/area/proc/EvalValidSpawnTurfs() as null
	//Adds turfs to the valid)turfs list, used for spawning.
	if(mobcountmax || floracountmax || semirandom)
		for(var/turf/simulated/floor/F in area_contents_of_type(src, /turf/simulated/floor))
			rel_add(src, nameof(valid_spawn_turfs), F)
		for(var/turf/open/fixed/floor/F in area_contents_of_type(src, /turf/open/fixed/floor))
			rel_add(src, nameof(valid_spawn_turfs), F)

/// Places the random mobs and flora once the area's turfs exist.
/area/area_after_init(datum/act/A)
	..()
	EvalValidSpawnTurfs()

	if(!length(valid_spawn_turfs) && (mobcountmax || floracountmax))
		log_and_message_admins("Error! [src] does not have any turfs!", null)
		return TRUE

	//Handles random mob placement for mobcountmax, as defined/randomized in initialize of each individual area.
	if(mobcountmax || semirandom)
		spawn_mob_on_turf()

	//Handles random flora placement for floracountmax, as defined/randomized in initialize of each individual area.
	if(floracountmax)
		spawn_flora_on_turf()

/area/proc/spawn_mob_on_turf() as num
	if(!length(valid_mobs))
		log_mapping("[src] does not have a set valid mobs list!")
		return TRUE

	var/mob/M
	var/turf/Turf
	if(semirandom)
		for(var/groupscount = 1 to semirandom_groups)
			var/ourgroup = pickweight(valid_mobs || list())
			var/goodnum = rand(semirandom_group_min, semirandom_group_max)
			for(var/mobscount = 1 to goodnum)
				if(!length(valid_spawn_turfs))
					break
				M = pickweight(ourgroup)
				Turf = DEFAULTPICK(valid_spawn_turfs, null)
				rel_remove(src, nameof(valid_spawn_turfs), Turf)
				var/mob/ourmob = new M(Turf)
				adjust_mob(ourmob)
	else
		for(var/mobscount = 1 to mobcountmax)
			if(!length(valid_spawn_turfs))
				break
			M = pickweight(valid_mobs || list())
			Turf = DEFAULTPICK(valid_spawn_turfs, null)
			rel_remove(src, nameof(valid_spawn_turfs), Turf)
			var/mob/ourmob = new M(Turf)
			adjust_mob(ourmob)

/area/proc/adjust_mob(mob/living/simple_mob/M) as null
	if(!isanimal(M))
		log_admin("[src] spawned [M.type], which is not a simplemob, FIXIT")
		return
	var/datum/ai_brain/brain = M.ai_brain
	if(ghostjoin)
		M.set_ghostjoin(TRUE)
	if(!brain)
		return
	switch(mob_intent)
		if("default")
			return
		if("hostile")
			brain.set_attack_on_sight(TRUE)
		if("retaliate")
			brain.set_attack_on_sight(FALSE)  // brain auto-retaliates on damage
		if("passive")
			brain.set_attack_on_sight(FALSE)
/area/proc/spawn_flora_on_turf() as num
	if(!length(valid_flora))
		log_mapping("[src] does not have a set valid flora list!")
		return TRUE

	var/obj/F
	var/turf/Turf
	for(var/floracount = 1 to floracountmax)
		if(!length(valid_spawn_turfs))
			break
		F = DEFAULTPICK(valid_flora, null)
		Turf = DEFAULTPICK(valid_spawn_turfs, null)
		rel_remove(src, nameof(valid_spawn_turfs), Turf)
		new F(Turf)
