/datum/robot_sprite
	var/name //: text|null
	var/module_type //: text|list(text)|null
	var/default_sprite = FALSE as num
	var/sprite_flags //: num|null

	var/sprite_icon //: /file|/icon|null
	var/sprite_icon_state //: text|null
	var/sprite_hud_icon_state as text|null

	var/has_eye_sprites = TRUE as num
	var/has_eye_light_sprites = FALSE as num
	var/has_custom_open_sprites = FALSE as num
	var/has_vore_belly_sprites = FALSE as num
	var/has_vore_belly_resting_sprites = FALSE as num
	var/has_sleeper_light_indicator = FALSE as num //Moved here because there's no reason lights should be limited to just medical borgs. Or redefined every time they ARE used.
	var/has_vore_struggle_sprite = FALSE as num
	var/has_rest_sprites = FALSE as num
	var/has_rest_eyes_sprites = FALSE as num
	var/has_rest_lights_sprites = FALSE as num
	var/list/rest_sprite_options //: list(text)
	var/has_dead_sprite = FALSE as num
	var/has_dead_sprite_overlay = FALSE as num
	var/has_extra_customization = FALSE as num
	var/has_custom_equipment_sprites = FALSE as num
	var/has_glow_sprites = FALSE as num
	var/vis_height = 32 as num
	var/pixel_x = 0 as num
	var/icon_x = 32 as num
	var/icon_y = 32 as num
	var/dogborg_sprites = FALSE as num //If we have dogborg sprites or not. Used for puppyjaws.

	var/is_whitelisted = FALSE as num
	var/whitelist_ckey as text|null
	var/whitelist_charname as text|null
	// ALLOW(instance_list): d: tested for truth (!belly_light_list), so an empty list and null behave differently
	var/list/belly_light_list = list() /* Support multiple sleepers with r/g light "sleeper". Kept: code tests it for truth, so empty and null differ. */ //: list(text = num)
	// ALLOW(instance_list): d: tested for truth (!belly_capacity_list), so an empty list and null behave differently
	var/list/belly_capacity_list = list() /* Support multiple bellies with multiple sizes, default: "sleeper" = 1. Kept, as above. */ //: list(text = num)
	var/list/sprite_decals /* Allow extra decals */ //: list(text)
	var/list/sprite_animations /* Allows to flick animations */ //: list(text)

	var/list/hat_offset = list("north" = list(0, -3), "south" = list(0, -3), "east" = list(4, -3), "west" = list(-4, -3)) /* ALLOW(instance_list): kept: interned by contents in New() (intern_list); read-only */ //: list(text = list(num)|list(text = list(num)))

/// Determines if the borg has the proper flags to show an overlay.
// Most sprites use one of a few hat offset tables; share identical ones (read-only).
/datum/robot_sprite/New()
	hat_offset = intern_list(hat_offset)
	return ..()

/datum/robot_sprite/proc/sprite_flag_check(flag_to_check as num) as num
	return (sprite_flags & flag_to_check)

/// The equipment-based parts of the look: the speed, shield, melee and gun sprites of the active modules.
/datum/robot_sprite/proc/look_extras(datum/look/look, mob/living/silicon/robot/ourborg) as null
	if(ourborg.resting) //Don't do ANY of the overlay code if we're resting. It just won't look right!
		return
	if(sprite_flag_check(ROBOT_HAS_SHIELD_SPEED_SPRITE))
		if(ourborg.has_active_type(/obj/item/borg/combat/shield) && ourborg.has_active_type(/obj/item/borg/combat/mobility))
			look.overlay("[sprite_icon_state]-speed_shield")
			return //Stop here. No need to add more overlays. Nothing else is compatible.

	if(sprite_flag_check(ROBOT_HAS_SPEED_SPRITE) && ourborg.has_active_type(/obj/item/borg/combat/mobility))
		look.state("[sprite_icon_state]-roll")
		return //Stop here. No need to add more overlays. Nothing else is compatible.

	if(sprite_flag_check(ROBOT_HAS_SHIELD_SPRITE))
		if(ourborg.has_active_type(/obj/item/borg/combat/shield))
			var/obj/item/borg/combat/shield/shield = locate_in_list(ourborg, /obj/item/borg/combat/shield)
			look.watch(shield)
			if(shield && shield.active)
				look.overlay("[sprite_icon_state]-shield")

	if(ourborg.activated_module_type_list(list(/obj/item/melee/robotic, /obj/item/gun/energy/robotic)))
		for(var/thing_to_check in ourborg.get_active_modules()) //We look at our active modules. Let's peep!

			//Melee Check
			if(istype(thing_to_check, /obj/item/melee/robotic))
				var/obj/item/melee/robotic/melee = thing_to_check
				if(sprite_flag_check(ROBOT_HAS_MELEE_SPRITE) && melee.weapon_flag_check(COUNTS_AS_ROBOTIC_MELEE))
					look.overlay("[sprite_icon_state]-melee")
					continue
				if(sprite_flag_check(ROBOT_HAS_DAGGER_SPRITE) && melee.weapon_flag_check(COUNTS_AS_ROBOT_DAGGER))
					look.overlay("[sprite_icon_state]-dagger")
					continue
				if(sprite_flag_check(ROBOT_HAS_BLADE_SPRITE) && melee.weapon_flag_check(COUNTS_AS_ROBOT_BLADE))
					look.overlay("[sprite_icon_state]-blade")
					continue

			//Gun Check
			if(istype(thing_to_check, /obj/item/gun/energy/robotic))
				var/obj/item/gun/energy/robotic/gun = thing_to_check
				if(sprite_flag_check(ROBOT_HAS_GUN_SPRITE) && gun.gun_flag_check(COUNTS_AS_ROBOT_GUN))
					look.overlay("[sprite_icon_state]-gun")
					continue
				if(sprite_flag_check(ROBOT_HAS_LASER_SPRITE) && gun.gun_flag_check(COUNTS_AS_ROBOT_LASER))
					look.overlay("[sprite_icon_state]-laser")
					continue
				if(sprite_flag_check(ROBOT_HAS_TASER_SPRITE) && gun.gun_flag_check(COUNTS_AS_ROBOT_TASER))
					look.overlay("[sprite_icon_state]-taser")
					continue
				if(sprite_flag_check(ROBOT_HAS_DISABLER_SPRITE) && gun.gun_flag_check(COUNTS_AS_ROBOT_DISABLER))
					look.overlay("[sprite_icon_state]-disabler")
					continue
	//These are outliers that don't fit the normal sprite flags. These should not be expanded unless absolutely neccessary.
	if(ourborg.activated_module_type_list(list(/obj/item/pickaxe)))
		for(var/thing_to_check in ourborg.get_active_modules()) //We look at our active modules. Let's peep!
			if(istype(thing_to_check, /obj/item/pickaxe))
				var/obj/item/pickaxe/melee = thing_to_check
				if(sprite_flag_check(ROBOT_HAS_MELEE_SPRITE) && melee.weapon_flag_check(COUNTS_AS_ROBOTIC_MELEE))
					look.overlay("[sprite_icon_state]-melee")
					continue

/datum/robot_sprite/proc/get_belly_overlay(mob/living/silicon/robot/ourborg, size = 1 as num, b_class as text) as text
	//Size
	if(has_sleeper_light_indicator || length(belly_light_list))
		if(length(belly_light_list))
			if(LAZYFIND(belly_light_list, b_class))
				//First, Sleeper base icon is input. Second the belly class, supposedly taken from the borg's vore_fullness_ex list.
				//The belly class should be the same as the belly sprite's name, with as many size values as you defined in the
				//vore_capacity_ex list. Finally, if the borg has a red/green light sleeper, it'll use g or r appended to the end.
				//Bellies with lights should be defined in belly_light_list
				var/sleeperColor = "g"
				if(ourborg.sleeper_red_light() || ourborg.belly_light(b_class) == 1) // Is our belly safe, or gurgling cuties?
					sleeperColor = "r"
				return "[sprite_icon_state]-[b_class]-[size]-[sleeperColor]"

			return "[sprite_icon_state]-[b_class]-[size]"
		else
			var/sleeperColor = "g"
			if(ourborg.sleeper_red_light()) // Is our belly safe, or gurgling cuties?
				sleeperColor = "r"
			return "[sprite_icon_state]-[b_class]-[size]-[sleeperColor]"
	return "[sprite_icon_state]-[b_class]-[size]"

/// The borg's resting pose, or "Default" when this sprite has no such pose.
/datum/robot_sprite/proc/valid_rest_style(mob/living/silicon/robot/ourborg) as text
	return (ourborg.rest_style in rest_sprite_options) ? ourborg.rest_style : "Default"

/datum/robot_sprite/proc/get_belly_resting_overlay(mob/living/silicon/robot/ourborg, size = 1 as num, b_class as text) as text
	switch(valid_rest_style(ourborg))
		if("Sit")
			return "[get_belly_overlay(ourborg, size, b_class)]-sit"
		if("Bellyup")
			return "[get_belly_overlay(ourborg, size, b_class)]-bellyup"
		else
			return "[get_belly_overlay(ourborg, size, b_class)]-rest"

/datum/robot_sprite/proc/get_glow_overlay(mob/living/silicon/robot/ourborg) as text
	if(!ourborg.resting)
		return "[sprite_icon_state]-glow"
	return "[get_rest_sprite(ourborg)]-glow"

/datum/robot_sprite/proc/get_eyes_overlay(mob/living/silicon/robot/ourborg) as text
	if(!(ourborg.resting && has_rest_sprites))
		return "[sprite_icon_state]-eyes"
	else if(ourborg.resting && has_rest_eyes_sprites)
		return "[get_rest_sprite(ourborg)]-eyes"
	else
		return

/datum/robot_sprite/proc/get_eye_light_overlay(mob/living/silicon/robot/ourborg) as text
	if(!(ourborg.resting && has_rest_sprites))
		return "[sprite_icon_state]-lights"
	else if(ourborg.resting && has_rest_lights_sprites)
		return "[get_rest_sprite(ourborg)]-lights"
	else
		return

// This can not use the get_rest_sprite function as it could use belly overlays as decals
/datum/robot_sprite/proc/get_robotdecal_overlay(mob/living/silicon/robot/ourborg, type) as text
	if(LAZYLEN(sprite_decals))
		if(!ourborg.resting)
			return "[sprite_icon_state]-[type]"
		switch(valid_rest_style(ourborg))
			if("Sit")
				return "[sprite_icon_state]-[type]-sit"
			if("Bellyup")
				return "[sprite_icon_state]-[type]-bellyup"
			else
				return "[sprite_icon_state]-[type]-rest"


/datum/robot_sprite/proc/get_rest_sprite(mob/living/silicon/robot/ourborg) as text
	switch(valid_rest_style(ourborg))
		if("Sit")
			return "[sprite_icon_state]-sit"
		if("Bellyup")
			return "[sprite_icon_state]-bellyup"
		else
			return "[sprite_icon_state]-rest"

/datum/robot_sprite/proc/get_dead_sprite(mob/living/silicon/robot/ourborg) as text
	return "[sprite_icon_state]-wreck"

/datum/robot_sprite/proc/get_dead_sprite_overlay(mob/living/silicon/robot/ourborg) as text
	return "wreck-overlay"

/datum/robot_sprite/proc/get_open_sprite(mob/living/silicon/robot/ourborg) as text
	if(!ourborg.opened)
		return
	if(ourborg.wiresexposed)
		. = "openpanel_w"
	else if(ourborg.cell)
		. = "openpanel_c"
	else
		. = "openpanel_nc"

	if(has_custom_open_sprites)
		. = "[sprite_icon_state]-[.]"

	return

/datum/robot_sprite/proc/handle_extra_customization(mob/living/silicon/robot/ourborg) as num
	return

/datum/robot_sprite/proc/do_equipment_glamour(obj/item/robot_module/module) as null
	if(!dogborg_sprites)
		var/obj/item/melee/robotic/jaws/small/small_jaws = locate_in_list(module.modules, /obj/item/melee/robotic/jaws/small)
		if(small_jaws)
			small_jaws.name = "self defense knife"
			small_jaws.set_icon('icons/obj/tools_robot.dmi')
			small_jaws.set_icon_state("knife_cyborg")
			small_jaws.set_hitsound('sound/weapons/slash.ogg')
			small_jaws.desc = "A sharp knife used for defending crew against hostile threats. Not effective for non-defense use. If emagged, can be upgraded to a claymore."
			small_jaws.set_attack_verb(list("sliced", "slashed", "jabbed", "stabbed"))
		var/obj/item/melee/robotic/jaws/big/big_jaws = locate_in_list(module.modules, /obj/item/melee/robotic/jaws/big)
		if(big_jaws)
			big_jaws.name = "claymore"
			big_jaws.desc = "Now this is a knife!"
			big_jaws.set_icon('icons/obj/tools_robot.dmi')
			big_jaws.set_icon_state("claymore_cyborg")
			big_jaws.set_hitsound('sound/weapons/slice.ogg')
			big_jaws.set_attack_verb(list("sliced", "slashed", "jabbed", "stabbed"))
	return

// Dogborgs and not-dogborgs that use dogborg stuff. Oh no.
// Not really necessary to be used by any specific sprite actually, even newly added dogborgs.
// Mostly a combination of all features dogborgs had prior to conversion to datums for convinience of conversion itself.

/datum/robot_sprite/dogborg
	has_vore_belly_sprites = TRUE
	has_rest_sprites = TRUE
	rest_sprite_options = list("Default", "Sit", "Bellyup")
	has_dead_sprite = TRUE
	has_dead_sprite_overlay = TRUE
	has_custom_equipment_sprites = TRUE
	pixel_x = -16
	icon_x = 64
	icon_y = 32
	dogborg_sprites = TRUE

/datum/robot_sprite/dogborg/tall
	has_dead_sprite_overlay = FALSE
	has_custom_equipment_sprites = FALSE
	vis_height = 64
	icon_x = 64
	icon_y = 64
	dogborg_sprites = FALSE

// Default module sprite

/datum/robot_sprite/default
	name = DEFAULT_ROBOT_SPRITE_NAME
	module_type = "Default"
	sprite_icon = 'icons/mob/robot/default.dmi'
	sprite_icon_state = "default"
	default_sprite = TRUE

// new definition for raptors
/datum/robot_sprite/dogborg/raptor
	has_dead_sprite_overlay = FALSE
	vis_height = 45
	icon_x = 64
	icon_y = 64
