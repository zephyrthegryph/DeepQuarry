#define GHOST_POD_TAB 0
#define GHOST_JOIN 1
#define GHOST_VORE_SPAWN 2

GLOBAL_VAR_INIT(allowed_ghost_spawns, 2) //: num|null

// Ghost spawn menu
/datum/tgui_module/ghost_spawn_menu
	name = "Ghost Spawn Menu"
	tgui_id = "GhostSpawn"
	var/active_tab = GHOST_POD_TAB as num


/datum/tgui_module/ghost_spawn_menu/tgui_close(mob/user)
	. = ..()
	if(isobserver(user))
		var/mob/observer/dead/observer = user
		observer.selecting_ghostrole = FALSE
	if(!QDELETED(src))
		spent(src, user)

/datum/tgui_module/ghost_spawn_menu/ui_opening(mob/user, datum/tgui/ui)
	..()
	if(isobserver(user))
		var/mob/observer/dead/observer = user
		observer.selecting_ghostrole = TRUE

/datum/tgui_module/ghost_spawn_menu/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["active_tab"] = active_tab
	var/list/merged_1 = ui_data_datum_tgui_module_ghost_spawn_menu(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/tgui_module/ghost_spawn_menu's window data.
/datum/tgui_module/ghost_spawn_menu/proc/ui_data_datum_tgui_module_ghost_spawn_menu(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = json)*/
	var/list/data = list()

	if(active_tab == GHOST_POD_TAB)
		data["all_ghost_pods"] = compile_pod_data()

	if(active_tab == GHOST_JOIN)
		data["all_ghost_join_options"] = compile_ghost_join_data(user)

	if(active_tab == GHOST_VORE_SPAWN)
		data["all_vore_spawns"] = compile_vorespawn_data()

	data["user_z"] = user.z
	return data

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_select_pod(datum/act/op/A, selected_pod as text) as num
	var/mob/user = A.actor
	if(istype(user, /mob/observer/dead))
		var/mob/observer/dead/observer = user
		jump_to_pod(observer, selected_pod)
	. = TRUE

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_set_tab(datum/act/op/A, val as num) as num
	var/new_tab = val
	if(isnum(new_tab))
		set_active_tab(new_tab)
	. = TRUE

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_soulcatcher_spawn(datum/act/op/A, selected_player as text) as num
	var/mob/user = A.actor
	soulcatcher_spawn(user, selected_player)
	close_ui()
	. = TRUE

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_soulcatcher_vore_spawn(datum/act/op/A, selected_player as text) as num
	var/mob/user = A.actor
	soulcatcher_vore_spawn(user, selected_player)
	close_ui()
	. = TRUE

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_bellyspawn(datum/act/op/A, selected_player as text) as num
	var/mob/user = A.actor
	vore_belly_spawn(user, selected_player)
	close_ui()
	. = TRUE

CAPABILITIES(/datum/tgui_module/ghost_spawn_menu)
	interface("GhostSpawn", state = nameof(GLOB.tgui_observer_state))
	ui_shape(active_tab = int(), user_z = int(), all_ghost_pods = nullable(list_of(row(pod_type = schema_text(), pod_name = schema_text(), z_level = int(), ref = num(), remains_active = bool()))), all_vore_spawns = nullable(map_of(schema_text(), row(player = schema_text(), soulcatcher = bool(), soulcatcher_vore = bool(), vorespawn = bool()))), all_ghost_join_options = nullable(row(mouse_data = row(disabled = bool(), bad_turf = bool(), respawn_time = schema_text(), found_vents = bool()), drone_data = row(disabled = bool(), days_to_play = nullable(num()), respawn_time = schema_text(), fabricators = map_of(schema_text(), schema_text())), vr_data = row(record_found = bool(), vr_landmarks = map_of(schema_text(), schema_text())), cyborg_banned = bool(), ghost_banned = bool(), may_respawn = bool(), special_role_respawn = schema_text(), existing_ghost_spawnpoints = bool(), remaining_ghost_roles = int())))
	op("mouse_spawn", ui_act(), then(PROC_REF(ui_act_mouse_spawn)))
	op("corgi_spawn", ui_act(), then(PROC_REF(ui_act_corgi_spawn)))
	op("lost_drone_spawn", ui_act(), then(PROC_REF(ui_act_lost_drone_spawn)))
	op("maintenance_critter", ui_act(), then(PROC_REF(ui_act_maintenance_critter)))
	op("gravekeeper_spawn", ui_act(), then(PROC_REF(ui_act_gravekeeper_spawn)))
	op("select_pod", ui_act("select_pod", arg("selected_pod", schema_text(4096))), then(PROC_REF(ui_act_select_pod)))
	op("set_tab", ui_act("set_tab", arg("val", num())), then(PROC_REF(ui_act_set_tab)))
	op("soulcatcher_spawn", ui_act("soulcatcher_spawn", arg("selected_player", schema_text(4096))), then(PROC_REF(ui_act_soulcatcher_spawn)))
	op("soulcatcher_vore_spawn", ui_act("soulcatcher_vore_spawn", arg("selected_player", schema_text(4096))), then(PROC_REF(ui_act_soulcatcher_vore_spawn)))
	op("bellyspawn", ui_act("bellyspawn", arg("selected_player", schema_text(4096))), then(PROC_REF(ui_act_bellyspawn)))
	op("drone_spawn", ui_act("drone_spawn", arg("fabricator", schema_text(4096))), then(PROC_REF(ui_act_drone_spawn)))
	op("vr_spawn", ui_act("vr_spawn", arg("landmark", schema_text(4096))), then(PROC_REF(ui_act_vr_spawn)))

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_mouse_spawn(datum/act/op/A) as num
	var/mob/observer/dead/user = A.actor
	become_mouse(user)
	return OP_OK

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_drone_spawn(datum/act/op/A, fabricator as text) as num
	var/mob/user = A.actor
	become_drone(user, fabricator)
	. = TRUE

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_vr_spawn(datum/act/op/A, landmark as text) as num
	var/mob/user = A.actor
	join_vr(user, landmark)
	. = TRUE

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_corgi_spawn(datum/act/op/A) as num
	var/mob/observer/dead/user = A.actor
	join_corgi(user)
	return OP_OK

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_lost_drone_spawn(datum/act/op/A) as num
	var/mob/observer/dead/user = A.actor
	join_lost(user)
	return OP_OK

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_maintenance_critter(datum/act/op/A) as num
	var/mob/observer/dead/user = A.actor
	join_maintrcritter(user)
	return OP_OK

/datum/tgui_module/ghost_spawn_menu/proc/ui_act_gravekeeper_spawn(datum/act/op/A) as num
	var/mob/observer/dead/user = A.actor
	join_grave(user)
	return OP_OK

/datum/tgui_module/ghost_spawn_menu/proc/compile_pod_data() as /list /*returns: list(list(text = json))*/
	var/list/compiled_pods = list()
	for(var/atom/movable/spawn_object in REGISTRY_MEMBERS(REGISTRY_GHOST_PODS))
		var/enabled = TRUE
		if(istype(spawn_object, /obj/structure/ghost_pod/manual))
			var/obj/structure/ghost_pod/manual/man = spawn_object
			if(!man.remains_active)
				enabled = FALSE
		var/type = "Other"
		if(ismouse(spawn_object))
			type = "Mouse"
		else if(ismob(spawn_object))
			type = "Mob"
		else if(isstructure(spawn_object))
			type = "Structure"
		UNTYPED_LIST_ADD(compiled_pods, list("pod_type" = type, "pod_name" = spawn_object.name, "z_level" = spawn_object.z, "ref" = handle_of(spawn_object), "remains_active" = enabled))
	return compiled_pods

/datum/tgui_module/ghost_spawn_menu/proc/compile_ghost_join_data(mob/user) as /list /*returns: list(list(text = json))*/
	var/ghost_spawn_exists = FALSE
	for(var/obj/effect/landmark/L in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(L.name == JOB_GHOSTROLES)
			ghost_spawn_exists = TRUE
			break
	var/deathtime = ELAPSED(user, timeofdeath, CLOCK_WORLD)
	var/time_diff = 15 MINUTES - deathtime
	var/timedifference_text = time_diff > 0 ? time2text(time_diff, "mm:ss") : ""
	var/list/ghost_join_data = list(
		"mouse_data" =  get_mouse_data(user),
		"drone_data" = get_drone_data(user),
		"vr_data" = get_vr_data(user),
		"ghost_banned" = jobban_isbanned(user, JOB_CYBORG),
		"cyborg_banned" = jobban_isbanned(user, JOB_GHOSTROLES),
		"may_respawn" = user.MayRespawn(),
		"special_role_respawn" = timedifference_text,
		"existing_ghost_spawnpoints" = ghost_spawn_exists,
		"remaining_ghost_roles" = GLOB.allowed_ghost_spawns
	)
	return ghost_join_data

/datum/tgui_module/ghost_spawn_menu/proc/get_mouse_data(mob/user) as /list /*returns: list(text = json)*/
	var/turf/T = get_turf(user)
	var/timedifference_mouse = world.time - user.client.time_died_as_mouse
	var/timedifference_mouse_text = ""
	if(user.client.time_died_as_mouse && timedifference_mouse <= CONFIG_GET(number/mouse_respawn_time) MINUTES)
		timedifference_mouse_text = time2text(CONFIG_GET(number/mouse_respawn_time) MINUTES - timedifference_mouse,"mm:ss")
	var/found_vents = FALSE
	for(var/obj/machinery/atmospherics/unary/vent_pump/v in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(!is_welded(v) && v.z == T.z && v.network && v.network.normal_members.len > MOUSE_VENT_NETWORK_LENGTH)
			found_vents = TRUE
			break

	return list(
				"disabled" = CONFIG_GET(flag/disable_player_mice),
				"bad_turf" = (!T || (T.z in using_map.admin_levels)),
				"respawn_time" = timedifference_mouse_text,
				"found_vents" = found_vents
			)

/datum/tgui_module/ghost_spawn_menu/proc/get_drone_data(mob/user) as /list /*returns: list(text = list(text = text)|num|text)*/
	var/time_till_play
	if(CONFIG_GET(flag/use_age_restriction_for_jobs) && isnum(user.client.player_age))
		time_till_play = max(0, 3 - user.client.player_age)
	var/deathtime = ELAPSED(user, timeofdeath, CLOCK_WORLD)
	var/time_diff = 5 MINUTES - deathtime
	var/timedifference_text = time_diff > 0 ? time2text(time_diff, "mm:ss") : ""
	var/list/all_fabricators /*: list(text = text) */ = list()
	for(var/obj/machinery/drone_fabricator/DF in REGISTRY_MEMBERS(REGISTRY_DRONE_FABRICATORS))
		if(DF.power_lost() || !DF.produce_drones)
			continue
		if(DF.drone_progress >= 100)
			all_fabricators += list("[handle_text(handle_of(DF))]" = DF.fabricator_tag)

	return list(
				"disabled" = !CONFIG_GET(flag/allow_drone_spawn),
				"days_to_play" = time_till_play,
				"respawn_time" = timedifference_text,
				"fabricators" = all_fabricators
			)

/datum/tgui_module/ghost_spawn_menu/proc/get_vr_data(mob/user) as /list /*returns: list(text = list(text = text)|num)*/
	var/datum/data/record/record_found = find_general_record("name", user.client.prefs.read_preference(/datum/preference/name/real_name))
	var/list/vr_landmarks /*: list(text = text) */ = list()
	for(var/obj/effect/landmark/virtual_reality/sloc in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		vr_landmarks += list("[handle_text(handle_of(sloc))]" = sloc.name)

	return list(
				"record_found" = !!record_found,
				"vr_landmarks" = vr_landmarks
			)

/datum/tgui_module/ghost_spawn_menu/proc/compile_vorespawn_data() as /list /*returns: list(text = list(text = num|text))*/
	var/list/compiled_spawn_data /*: list(text = list(text = num|text)) */ = list()
	for(var/mob/living/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(!player.client || player.stat)
			continue
		var/soulcatcher_active = FALSE
		var/soulcatcher_vore_active = FALSE
		var/vorespawn_active = FALSE
		if(ishuman(player))
			var/mob/living/carbon/human/H = player
			if(H.nif)
				var/datum/nifsoft/soulcatcher/SC = H.nif.imp_check(NIF_SOULCATCHER)
				if(SC)
					soulcatcher_active = TRUE
		if(player.soulgem?.flag_check(SOULGEM_ACTIVE | SOULGEM_CATCHING_GHOSTS, TRUE))
			soulcatcher_vore_active = TRUE

		if(!nature_of(player).no_vore && (get_z(player) in using_map.station_levels))
			if(ishuman(player))
				var/mob/living/carbon/human/H = player
				if(pref_allowed(H, null, PREF_LATEJOIN_PRED, PREF_ROLE_PRED))
					vorespawn_active = TRUE
			else if(issilicon(player))
				var/mob/living/silicon/S = player
				if(!isAI(S) && pref_allowed(S, null, PREF_LATEJOIN_PRED, PREF_ROLE_PRED))
					vorespawn_active = TRUE
			if(isanimal(player))
				var/mob/living/simple_mob/SM = player
				if(SM.vore_active && pref_allowed(SM, null, PREF_LATEJOIN_PRED, PREF_ROLE_PRED))
					vorespawn_active = TRUE
		compiled_spawn_data += list("[handle_text(handle_of(player))]" = list("player" = player.name, "soulcatcher" = soulcatcher_active, "soulcatcher_vore" = soulcatcher_vore_active, "vorespawn" = vorespawn_active))
	return compiled_spawn_data

#undef GHOST_POD_TAB
#undef GHOST_JOIN
#undef GHOST_VORE_SPAWN
