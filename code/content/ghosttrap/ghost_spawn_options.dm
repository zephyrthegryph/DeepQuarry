/datum/tgui_module/ghost_spawn_menu/proc/jump_to_pod(mob/observer/dead/user, selected_pod as text) as null
	var/atom/movable/target = ui_member(selected_pod, REGISTRY_MEMBERS(REGISTRY_GHOST_PODS), /atom/movable)
	if(!target)
		to_chat(user, span_warning("Invalid ghost pod selected!"))
		return

	var/turf/T = get_turf(target) //Turf of the destination mob

	if(T && isturf(T))	//Make sure the turf exists, then move the source to that destination.
		user.stop_following()
		user.forceMove(T)
	else
		to_chat(user, span_filter_notice("This ghost pod is not located in the game world."))

/datum/tgui_module/ghost_spawn_menu/proc/become_mouse(mob/observer/dead/user) as null
	if(CONFIG_GET(flag/disable_player_mice))
		to_chat(user, span_warning("Spawning as a mouse is currently disabled."))
		return

	if(jobban_isbanned(user, JOB_GHOSTROLES))
		to_chat(user, span_warning("You cannot become a mouse because you are banned from playing ghost roles."))
		return

	if(!user.MayRespawn(TRUE))
		return

	var/turf/T = get_turf(user)
	if(!T || (T.z in using_map.admin_levels))
		to_chat(user, span_warning("You may not spawn as a mouse on this Z-level."))
		return

	var/timedifference = world.time - user.client.time_died_as_mouse
	if(user.client.time_died_as_mouse && timedifference <= CONFIG_GET(number/mouse_respawn_time) MINUTES)
		var/timedifference_text = time2text(CONFIG_GET(number/mouse_respawn_time) MINUTES - timedifference,"mm:ss")
		to_chat(user, span_warning("You may only spawn again as a mouse more than [CONFIG_GET(number/mouse_respawn_time)] minutes after your death. You have [timedifference_text] left."))
		return

	//find a viable mouse candidate
	var/mob/living/simple_mob/animal/passive/mouse/host
	var/obj/machinery/atmospherics/unary/vent_pump/vent_found
	var/list/found_vents /*: list(/obj/machinery/atmospherics/unary/vent_pump) */ = list()
	for(var/obj/machinery/atmospherics/unary/vent_pump/v in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(!is_welded(v) && v.z == T.z && v.network && v.network.normal_members.len > MOUSE_VENT_NETWORK_LENGTH)
			found_vents.Add(v)
	if(found_vents.len)
		vent_found = pick(found_vents)
		host = new /mob/living/simple_mob/animal/passive/mouse(vent_found)
	else
		to_chat(user, span_warning("Unable to find any unwelded vents to spawn mice at."))

	if(host)
		if(CONFIG_GET(flag/uneducated_mice))
			host.set_universal_understand(0)
		announce_ghost_joinleave(user, 0, "They are now a mouse.")
		bind_player(host, user.ckey, as_ckey = TRUE)
		host.add_ventcrawl(vent_found)
		to_chat(host, span_info("You are now a mouse. Try to avoid interaction with players, and do not give hints away that you are more than a simple rodent."))

/datum/tgui_module/ghost_spawn_menu/proc/become_drone(mob/observer/dead/user, fabricator as text) as null
	if(round_game_state() < GAME_STATE_PLAYING)
		to_chat(user, span_danger("The game hasn't started yet!"), type = MESSAGE_TYPE_WARNING)
		return

	if(!CONFIG_GET(flag/allow_drone_spawn))
		to_chat(user, span_danger("That verb is not currently permitted."), type = MESSAGE_TYPE_WARNING)
		return

	if(jobban_isbanned(user, JOB_CYBORG))
		to_chat(user, span_danger("You are banned from playing synthetics and cannot spawn as a drone."), type = MESSAGE_TYPE_WARNING)
		return

	if(CONFIG_GET(flag/use_age_restriction_for_jobs) && isnum(user.client.player_age))
		var/time_till_play = max(0, 3 - user.client.player_age)
		if(time_till_play)
			to_chat(user, span_danger("You have not been playing on the server long enough to join as drone."), type = MESSAGE_TYPE_WARNING)
			return

	if(!user.MayRespawn(TRUE))
		return

	var/deathtime = ELAPSED(user, timeofdeath, CLOCK_WORLD)
	var/deathtimeminutes = round(deathtime / (1 MINUTE))
	var/pluralcheck = "minute"
	if(deathtimeminutes == 0)
		pluralcheck = ""
	else if(deathtimeminutes == 1)
		pluralcheck = " [deathtimeminutes] minute and"
	else if(deathtimeminutes > 1)
		pluralcheck = " [deathtimeminutes] minutes and"
	var/deathtimeseconds = round((deathtime - deathtimeminutes * 1 MINUTE) / 10,1)

	if (deathtime < 5 MINUTES)
		to_chat(user, "You have been dead for[pluralcheck] [deathtimeseconds] seconds.")
		to_chat(user, "You must wait 5 minutes to respawn as a drone!")
		return

	var/obj/machinery/drone_fabricator/chosen_fabricator = ui_member(fabricator, REGISTRY_MEMBERS(REGISTRY_DRONE_FABRICATORS), /obj/machinery/drone_fabricator)

	if(!chosen_fabricator)
		return
	if(chosen_fabricator.power_lost() || !chosen_fabricator.produce_drones)
		return
	if(chosen_fabricator.drone_progress < 100)
		return

	chosen_fabricator.create_drone(user.client)

/datum/tgui_module/ghost_spawn_menu/proc/join_vr(mob/observer/dead/user, landmark as text) as null
	var/S = ui_member(landmark, REGISTRY_MEMBERS(REGISTRY_LANDMARKS), /obj/effect/landmark/virtual_reality)

	user.fake_enter_vr(S)

/datum/tgui_module/ghost_spawn_menu/proc/soulcatcher_spawn(mob/observer/dead/user, selected_player as text) as null
	var/mob/living/target = ui_member(selected_player, REGISTRY_MEMBERS(REGISTRY_PLAYERS), /mob/living)
		//Didn't pick anyone or picked a null
	if(!target)
		to_chat(user, span_warning("Invalid player selected!"))
		return

	//Good choice testing and some instance-grabbing
	if(!ishuman(target))
		to_chat(user, span_warning("[target] isn't in a humanoid mob at the moment."))
		return

	var/mob/living/carbon/human/H = target

	if(H.stat || !H.client)
		to_chat(user, span_warning("[H] isn't awake/alive at the moment."))
		return

	if(!H.nif)
		to_chat(user, span_warning("[H] doesn't have a NIF installed."))
		return

	var/datum/nifsoft/soulcatcher/SC = H.nif.imp_check(NIF_SOULCATCHER)
	if(!SC)
		to_chat(user, span_warning("[H] doesn't have the Soulcatcher NIFSoft installed, or their NIF is unpowered."))
		return

	//Fine fine, we can ask.
	var/obj/item/nif/nif = H.nif
	to_chat(user, span_notice("Request sent to [H]."))

	var/req_time = world.time
	nif.notify("Transient mindstate detected, analyzing...")
	after(target, 1.5 SECONDS, TYPE_PROC_REF(/mob/living/carbon/human, nif_soulcatcher_spawn_prompt), with = list(user, req_time))

/datum/tgui_module/ghost_spawn_menu/proc/soulcatcher_vore_spawn(mob/observer/dead/user, selected_player as text) as null
	var/mob/living/target = ui_member(selected_player, REGISTRY_MEMBERS(REGISTRY_PLAYERS), /mob/living)
	if(!target)
		to_chat(user, span_warning("Invalid player selected!"))
		return

	if(!ismob(target))
		to_chat(user, span_warning("Target is no mob."))
		return

	var/mob/M = target

	var/obj/soulgem/gem = M.soulgem

	if(!gem?.flag_check(SOULGEM_ACTIVE))
		to_chat(user, span_warning("[M] has no enabled Soulcatcher."))
		return

	var/req_time = world.time
	gem.notify_holder("Transient mindstate detected, analyzing...")
	after(target, 1.5 SECONDS, TYPE_PROC_REF(/mob/living, soulcatcher_spawn_prompt), with = list(user, req_time))

/datum/tgui_module/ghost_spawn_menu/proc/vore_belly_spawn(mob/observer/dead/user, selected_player as text) as null
	var/mob/living/target = ui_member(selected_player, REGISTRY_MEMBERS(REGISTRY_PLAYERS), /mob/living)

	if(!target)
		to_chat(user, span_warning("Invalid player selected!"))
		return

	to_chat(user, span_notice("Inbelly spawn request sent to predator."))
	to_chat(target, span_notice("Incoming belly spawn request."))
	after(target, 1.5 SECONDS, TYPE_PROC_REF(/mob/living, inbelly_spawn_prompt), with = list(user.client)) // Hand reins over to them

/datum/tgui_module/ghost_spawn_menu/proc/join_corgi(mob/observer/dead/user) as null
	if(jobban_isbanned(user, JOB_GHOSTROLES))
		to_chat(user, span_danger("You are banned from playing ghost roles and cannot spawn as a corgi."), type = MESSAGE_TYPE_WARNING)
		return

	if(GLOB.allowed_ghost_spawns <= 0)
		to_chat(user, span_warning("There're no free ghost join slots."))
		return

	var/obj/effect/landmark/spawnspot = get_ghost_role_spawn()
	if(!spawnspot)
		to_chat(user, span_warning("No spawnpoint available."))
		return

	GLOB.allowed_ghost_spawns--
	announce_ghost_joinleave(user, 0, "They are now a corgi.")
	var/obj/structure/ghost_pod/manual/corgi/corg = new(get_turf(spawnspot))
	corg.create_occupant(user)

/datum/tgui_module/ghost_spawn_menu/proc/join_lost(mob/observer/dead/user) as null
	if(jobban_isbanned(user, JOB_CYBORG))
		to_chat(user, span_danger("You are banned from playing synthetics and cannot spawn as a drone."), type = MESSAGE_TYPE_WARNING)
		return

	if(GLOB.allowed_ghost_spawns <= 0)
		to_chat(user, span_warning("There're no free ghost join slots."))
		return

	var/obj/effect/landmark/spawnspot = get_ghost_role_spawn()
	if(!spawnspot)
		to_chat(user, span_warning("No spawnpoint available."))
		return

	GLOB.allowed_ghost_spawns--
	announce_ghost_joinleave(user, 0, "They are now a lost drone.")
	var/obj/structure/ghost_pod/manual/lost_drone/dogborg/lost = new(get_turf(spawnspot))
	lost.create_occupant(user)

/datum/tgui_module/ghost_spawn_menu/proc/join_maintrcritter(mob/observer/dead/user) as null
	if(jobban_isbanned(user, JOB_GHOSTROLES))
		to_chat(user, span_danger("You are banned from playing ghost roles and cannot spawn as a maint critter."), type = MESSAGE_TYPE_WARNING)
		return

	if(GLOB.allowed_ghost_spawns <= 0)
		to_chat(user, span_warning("There're no free ghost join slots."))
		return

	var/obj/effect/landmark/spawnspot = get_ghost_role_spawn()
	if(!spawnspot)
		to_chat(user, span_warning("No spawnpoint available."))
		return

	GLOB.allowed_ghost_spawns--
	announce_ghost_joinleave(user, 0, "They are now a maint critter.")
	var/obj/structure/ghost_pod/ghost_activated/unified_hole/maint_critter = new(get_turf(spawnspot))
	maint_critter.create_occupant(user)

/datum/tgui_module/ghost_spawn_menu/proc/join_grave(mob/observer/dead/user) as null
	if(jobban_isbanned(user, JOB_CYBORG))
		to_chat(user, span_danger("You are banned from playing synthetics and cannot spawn as a gravekeeper."), type = MESSAGE_TYPE_WARNING)
		return

	if(GLOB.allowed_ghost_spawns <= 0)
		to_chat(user, span_warning("There're no free ghost join slots."))
		return

	var/obj/effect/landmark/spawnspot = get_ghost_role_spawn()
	if(!spawnspot)
		to_chat(user, span_warning("No spawnpoint available."))
		return

	GLOB.allowed_ghost_spawns--
	announce_ghost_joinleave(user, 0, "They are now a gravekeeper drone.")
	var/obj/structure/ghost_pod/automatic/gravekeeper_drone/grave = new(get_turf(spawnspot))
	grave.create_occupant(user)

/datum/tgui_module/ghost_spawn_menu/proc/get_ghost_role_spawn() as /obj/effect/landmark
	var/list/possibleSpawnspots /*: list(/obj/effect/landmark) */ = list()
	for(var/obj/effect/landmark/L in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(L.name == JOB_GHOSTROLES)
			possibleSpawnspots += L
	if(possibleSpawnspots.len)
		return pick(possibleSpawnspots)
	return null
