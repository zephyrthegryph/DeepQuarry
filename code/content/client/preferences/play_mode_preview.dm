// Chassis and pAI share the directional appearance pipeline with dressed bodies.
/datum/preferences/proc/resolve_robot_sprite() as /datum/robot_sprite
	var/preferred_module = read_preference(/datum/preference/text/human/robot_module)
	if(!preferred_module || !(preferred_module in GLOB.robot_modules))
		return GLOB.default_robot_sprite
	var/list/module_sprites /*: list(/datum/robot_sprite) */ = SSrobot_sprites?.cyborg_sprites_by_module?[preferred_module]
	if(!length(module_sprites))
		return GLOB.default_robot_sprite
	var/preferred_chassis = read_preference(/datum/preference/text/human/robot_chassis)
	if(preferred_chassis)
		for(var/datum/robot_sprite/RS as anything in module_sprites)
			if(RS.name == preferred_chassis)
				return RS
	return module_sprites[1]

/datum/preferences/proc/update_robot_preview(south_only = FALSE as num) as null
	var/datum/robot_sprite/sprite = resolve_robot_sprite()
	if(!sprite || !sprite.sprite_icon || !sprite.sprite_icon_state)
		clear_character_previews()
		return
	queue_subject_preview(image(icon = sprite.sprite_icon, icon_state = sprite.sprite_icon_state), south_only)

/datum/preferences/proc/update_pai_preview(south_only = FALSE as num) as null
	queue_subject_preview(image(icon = 'icons/mob/pai.dmi', icon_state = "pai-repairbot"), south_only)

/// Lazy-init holder for the default cyborg sprite singleton (lookup happens
/// post-SSrobot_sprites init). Stored on GLOB rather than via a static-on-proc
/// so the species_picker.dm getter can share it.
GLOBAL_DATUM_INIT(default_robot_sprite, /datum/robot_sprite/default, new)
