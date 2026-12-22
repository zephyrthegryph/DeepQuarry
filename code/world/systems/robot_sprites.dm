SYSTEM_DEF(robot_sprites)
	name = "Robot Sprites"
	init_stage = INITSTAGE_MAIN
	needs = list(
		/datum/system/garbage
	)
	var/list/all_cyborg_sprites = list() //: list(/datum/robot_sprite)
	var/list/cyborg_sprites_by_module = list() //: list(text = list(/datum/robot_sprite))
	var/list/whitelisted_sprites_by_module = list() //: list(text = list(/datum/robot_sprite))
	var/list/all_test_sprites = list() //: list(/datum/robot_sprite)

/datum/system/robot_sprites/initialize()
	initialize_borg_sprites()
	load_test_sprites()

/datum/system/robot_sprites/proc/initialize_borg_sprites() as null

	var/list/all_paths /*: list(path) */ = typesof(/datum/robot_sprite)

	//Let's sort this a little
	var/list/dogborg_paths /*: list(path) */ = typesof(/datum/robot_sprite/dogborg)
	var/list/tallborg_paths /*: list(path) */ = typesof(/datum/robot_sprite/dogborg/tall)
	all_paths -= dogborg_paths
	dogborg_paths -= tallborg_paths
	all_paths |= dogborg_paths
	all_paths |= tallborg_paths


	for(var/spath in all_paths)
		var/datum/robot_sprite/RS = new spath()

		if(!RS.name || !RS.module_type)			// We're a technical kinda datum
			spent(RS)
			continue

		all_cyborg_sprites |= RS

		if(islist(RS.module_type))
			for(var/M in RS.module_type)
				if(RS.is_whitelisted)
					if(!(M in whitelisted_sprites_by_module))
						whitelisted_sprites_by_module += M
						whitelisted_sprites_by_module[M] = list()
					whitelisted_sprites_by_module[M] |= RS
				else
					if(!(M in cyborg_sprites_by_module))
						cyborg_sprites_by_module += M
						cyborg_sprites_by_module[M] = list()
					cyborg_sprites_by_module[M] |= RS
		else
			if(RS.is_whitelisted)
				if(!(RS.module_type in whitelisted_sprites_by_module))
					whitelisted_sprites_by_module += RS.module_type
					whitelisted_sprites_by_module[RS.module_type] = list()
				whitelisted_sprites_by_module[RS.module_type] |= RS
			else
				if(!(RS.module_type in cyborg_sprites_by_module))
					cyborg_sprites_by_module += RS.module_type
					cyborg_sprites_by_module[RS.module_type] = list()
				cyborg_sprites_by_module[RS.module_type] |= RS

/datum/system/robot_sprites/proc/get_module_sprites(module /*: /obj/item/robot_module|text */, mob/living/silicon/robot/wlcheck) as /list /*returns: list(/datum/robot_sprite)*/
	. = list()

	if(!module || !(module in cyborg_sprites_by_module))
		return

	if(wlcheck && istype(wlcheck))
		. |= get_whitelisted_sprites(wlcheck.ckey, wlcheck.sprite_name, module)

	. |= cyborg_sprites_by_module[module]

	return

/datum/system/robot_sprites/proc/get_module_sprites_len(module /*: /obj/item/robot_module|text */, mob/living/silicon/robot/wlcheck) as num
	if(!module || (!(module in cyborg_sprites_by_module) && !(module in whitelisted_sprites_by_module)))
		return 0

	var/list/sprite_list /*: list(/datum/robot_sprite) */ = cyborg_sprites_by_module[module]

	if(wlcheck && istype(wlcheck))
		sprite_list |= get_whitelisted_sprites(wlcheck.ckey, wlcheck.sprite_name, module)

	if(!islist(sprite_list))
		return 0

	return length(sprite_list)

/datum/system/robot_sprites/proc/get_default_module_sprite(module as text) as /datum/robot_sprite

	var/list/module_sprites /*: list(/datum/robot_sprite) */ = get_module_sprites(module)

	if(!module_sprites || !length(module_sprites))
		return

	var/chosen_sprite
	for(var/datum/robot_sprite/sprite in module_sprites)
		if(sprite.default_sprite)
			chosen_sprite = sprite
			break
	if(!chosen_sprite)
		chosen_sprite = module_sprites[1]

	return chosen_sprite

/datum/system/robot_sprites/proc/get_whitelisted_sprites(ckey as text, spritename as text, module /*: /obj/item/robot_module|text */) as /list /*returns: list(/datum/robot_sprite)*/
	. = list()

	ckey = null

	if(!ckey || !spritename || !module || !(module in whitelisted_sprites_by_module))
		return

	for(var/datum/robot_sprite/RS in whitelisted_sprites_by_module[module])
		if(RS.whitelist_ckey == ckey) //If we're trusting people to be a custom borg, does the whitelist_charname really matter? Leaving untouched for downstream, but really.
			. |= RS

	return

// This is mostly for sprite testing, don't use it in active productions!
/datum/system/robot_sprites/proc/load_test_sprites() as null
	var/list/test_sprites /*: list(text = /icon) */ = list()
	// file name must be robot_xxy.dmi -> testborg_64x32
	var/path = "icons/mob/robot/testdir/"
	for(var/f in flist(path))
		if(!findtext(f, regex(".dmi")))
			continue
		test_sprites += list("[f]" = file("[path][f]"))
	for(var/sprite in test_sprites)
		var/datum/robot_sprite/RS = new()
		all_test_sprites += RS
		RS.set_sprite_flags(0)
		RS.set_rest_sprite_options(list())
		RS.set_sprite_icon(test_sprites[sprite])
		var/splitted = splittext(sprite, "_")
		RS.set_name(splitted[1])
		RS.set_sprite_icon_state(splitted[1])
		splitted = splittext(splitted[2], "x")
		RS.pixel_x = (32 - text2num(splitted[1])) / 2
		RS.icon_x = text2num(splitted[1])
		RS.icon_y = text2num(splitted[2])
		RS.vis_height = text2num(splitted[2])
		var/list/icon_states = icon_states_fast(RS.sprite_icon)
		for(var/icon in icon_states)
			// testing whitelist functionality ckey-...
			if(findtext(icon, regex("ckey-")))
				var/list/owner /*: list(text) */ = splittext(icon, "-")
				RS.whitelist_ckey = owner[2]
				RS.is_whitelisted = TRUE
				continue
			// testing module types slots modules-...
			if(findtext(icon, regex("modules-")))
				var/list/jobs /*: list(text) */ = splittext(icon, "-")
				jobs -= "modules"
				RS.module_type = jobs
				continue
			// special overlays that also can be used as decals, as some names have - in them, seperated by _
			if(findtext(icon, regex("^decals")))
				var/list/decals /*: list(text) */ = splittext(icon, "_")
				decals -= "decals"
				RS.include_sprite_decals(decals)
				continue
			// special overlays that also can be used as animations, as some names have - in them, seperated by _
			if(findtext(icon, regex("^animations")))
				var/list/animations /*: list(text) */ = splittext(icon, "_")
				animations -= "animations"
				LAZYOR(RS.sprite_animations, animations)
				continue
			// Check for all the possible overlays
			if(findtext(icon, regex("-roll")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_SPEED_SPRITE)
				continue
			if(findtext(icon, regex("-shield")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_SHIELD_SPRITE)
				continue
			if(findtext(icon, regex("-speed_shield")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_SHIELD_SPEED_SPRITE)
				continue
			if(findtext(icon, regex("-melee",)))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_MELEE_SPRITE)
				continue
			if(findtext(icon, regex("-dagger")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_DAGGER_SPRITE)
				continue
			if(findtext(icon, regex("-blade")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_BLADE_SPRITE)
				continue
			if(findtext(icon, regex("-gun")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_GUN_SPRITE)
				continue
			if(findtext(icon, regex("-laser")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_LASER_SPRITE)
				continue
			if(findtext(icon, regex("-taser")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_TASER_SPRITE)
				continue
			if(findtext(icon, regex("-disabler")))
				RS.set_sprite_flags(RS.sprite_flags | ROBOT_HAS_DISABLER_SPRITE)
				continue
			if(findtext(icon, regex("-rest-eyes")))
				RS.set_has_rest_eyes_sprites(TRUE)
				continue
			if(findtext(icon, regex("-eyes")))
				RS.set_has_eye_sprites(TRUE)
				continue
			if(findtext(icon, regex("-rest-lights")))
				RS.set_has_rest_lights_sprites(TRUE)
				continue
			if(findtext(icon, regex("-lights")))
				RS.set_has_eye_light_sprites(TRUE)
				continue
			if(findtext(icon, regex("-decals")))
				RS.include_sprite_decals(list("decals"))
				continue
			if(findtext(icon, regex("-struggle")))
				RS.has_vore_struggle_sprite = TRUE
				continue
			if(findtext(icon, regex("-openpanel_w")))
				RS.set_has_custom_open_sprites(TRUE)
				continue
			if(findtext(icon, regex("-glow")))
				RS.set_has_glow_sprites(TRUE)
				continue
			if(findtext(icon, regex("-\\d-rest")))
				RS.set_has_vore_belly_resting_sprites(TRUE)
				continue
			if(findtext(icon, regex("-\\d-sit")))
				RS.set_has_vore_belly_resting_sprites(TRUE)
				continue
			if(findtext(icon, regex("-\\d-bellyup")))
				RS.set_has_vore_belly_resting_sprites(TRUE)
				continue
			if(findtext(icon, regex("-\\d-\[a-z\]$")))
				var/list/belly /*: list(text) */ = splittext(icon, "-")
				var/capacity = text2num(belly[3])
				if(!RS.belly_light_list)
					RS.set_belly_light_list(list())
				if(isnum(capacity))
					if(!LAZYACCESS(RS.belly_light_list, belly[2]))
						RS.set_belly_light_list_at(belly[2], capacity)
					else if(LAZYACCESS(RS.belly_light_list, belly[2]) < capacity)
						RS.set_belly_light_list_at(belly[2], capacity)
				continue
			if(findtext(icon, regex("-\\d$")))
				var/list/belly /*: list(text) */ = splittext(icon, "-")
				var/capacity = text2num(belly[3])
				if(!RS.belly_capacity_list)
					RS.belly_capacity_list = list()
				if(isnum(capacity))
					if(!LAZYACCESS(RS.belly_capacity_list, belly[2]))
						LAZYSET(RS.belly_capacity_list, belly[2], capacity)
					else if(LAZYACCESS(RS.belly_capacity_list, belly[2]) < capacity)
						LAZYSET(RS.belly_capacity_list, belly[2], capacity)
				continue
			if(findtext(icon, regex("-sit")))
				RS.set_has_rest_sprites(TRUE)
				RS.include_rest_sprite_options(list("Sit"))
				continue
			if(findtext(icon, regex("-rest")))
				RS.set_has_rest_sprites(TRUE)
				RS.include_rest_sprite_options(list("Default"))
				continue
			if(findtext(icon, regex("-bellyup")))
				RS.set_has_rest_sprites(TRUE)
				RS.include_rest_sprite_options(list("Bellyup"))
				continue
			if(findtext(icon, regex("-wreck")))
				RS.set_has_dead_sprite(TRUE)
				continue
			if(findtext(icon, regex("wreck-overlay")))
				RS.set_has_dead_sprite_overlay(TRUE)
				continue
		// We want to test it, so just give it all if there were non defined in the dmi
		if(!RS.module_type)
			RS.module_type = list("Standard", "Engineering", "Surgeon", "Crisis", "Miner", "Janitor", "Service", "Clerical", "Security", "Research")
		// Apply it to the possible modules, there will be no preview icon in the module selection as those datums are not ran through icon forge
		if(islist(RS.module_type))
			for(var/M in RS.module_type)
				if(RS.is_whitelisted)
					if(!(M in whitelisted_sprites_by_module))
						whitelisted_sprites_by_module += M
						whitelisted_sprites_by_module[M] = list()
					whitelisted_sprites_by_module[M] |= RS
				else
					if(!(M in cyborg_sprites_by_module))
						cyborg_sprites_by_module += M
						cyborg_sprites_by_module[M] = list()
					cyborg_sprites_by_module[M] |= RS
		else
			if(RS.is_whitelisted)
				if(!(RS.module_type in whitelisted_sprites_by_module))
					whitelisted_sprites_by_module += RS.module_type
					whitelisted_sprites_by_module[RS.module_type] = list()
				whitelisted_sprites_by_module[RS.module_type] |= RS
			else
				if(!(RS.module_type in cyborg_sprites_by_module))
					cyborg_sprites_by_module += RS.module_type
					cyborg_sprites_by_module[RS.module_type] = list()
				cyborg_sprites_by_module[RS.module_type] |= RS

/datum/system/robot_sprites/proc/clear_test_sprites() as null
	// Clears all our test sprites, allows spriters to reload the dmis after edits ingame
	for(var/datum/robot_sprite/RS in all_test_sprites)
		if(islist(RS.module_type))
			for(var/M in RS.module_type)
				if(RS.is_whitelisted)
					if(M in whitelisted_sprites_by_module)
						whitelisted_sprites_by_module[M] -= RS
				else
					if(M in cyborg_sprites_by_module)
						cyborg_sprites_by_module[M] -= RS
		else
			if(RS.is_whitelisted)
				if(RS.module_type in whitelisted_sprites_by_module)
					whitelisted_sprites_by_module[RS.module_type] -= RS
			else
				if(RS.module_type in cyborg_sprites_by_module)
					cyborg_sprites_by_module[RS.module_type] -= RS
		all_test_sprites -= RS
		spent(RS)

/datum/system/robot_sprites/proc/reload_test_sprites() as null
	clear_test_sprites()
	load_test_sprites()
