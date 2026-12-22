// Robot module selection
/datum/tgui_module/robot_ui_module
	name = "Robot Module Configurator"
	var/selected_module //: text|null
	var/new_name as text|null
	var/datum/robot_sprite/sprite_datum

CAPABILITIES(/datum/tgui_module/robot_ui_module)
	interface("RobotChoose", state = nameof(GLOB.tgui_self_state))
	ui_shape(possible_modules = list_of(schema_text()), whitelisted_modules = list_of(schema_text()), mind_name = schema_text(), theme = nullable(schema_text()), currentName = schema_text(), isDefaultName = bool(), selected_module = nullable(schema_text()), possible_sprites = list_of(row(sprite = schema_text(), belly = bool(), type = enum(list("def", "wide", "tall")))), sprite_datum = nullable(schema_text()), sprite_datum_class = nullable(schema_text()), sprite_datum_size = nullable(schema_text()))
	op("pick_module", ui_act("pick_module", arg("value", schema_text(4096))), then(PROC_REF(ui_act_pick_module)))
	op("pick_icon", ui_act("pick_icon", arg("value", schema_text(4096))), then(PROC_REF(ui_act_pick_icon)))
	op("rename", ui_act("rename", arg("value", schema_text(4096))), then(PROC_REF(ui_act_rename)))
	op("confirm", ui_act("confirm"), then(PROC_REF(ui_act_confirm)))

/datum/tgui_module/robot_ui_module/tgui_close(mob/user)
	. = ..()
	if(isrobot(user))
		var/mob/living/silicon/robot/R = user
		R.selecting_module = FALSE
	if(!QDELETED(src))
		spent(src, user)

/datum/tgui_module/robot_ui_module/ui_opening(mob/user, datum/tgui/ui)
	..()
	if(isrobot(user))
		var/mob/living/silicon/robot/R = user
		R.selecting_module = TRUE

/datum/tgui_module/robot_ui_module/ui_assets(mob/user)
	var/list/our_assets /*: list(/datum/asset/spritesheet_batched/robot_icons) */ = list()
	for(var/entry in GLOB.robot_sprite_sheets)
		our_assets += GLOB.robot_sprite_sheets[entry]
	return our_assets

/// The crisis notice goes to the robot when the picker opens (an output says nothing).
/datum/tgui_module/robot_ui_module/ui_opened(mob/user, datum/tgui/ui)
	. = ..()
	var/mob/living/silicon/robot/R = host()
	if(!istype(R) || R.module || LAZYLEN(R.restrict_modules_to))
		return
	var/red = R.shell ? GLOB.security_level == SEC_LEVEL_RED : GLOB.security_level >= SEC_LEVEL_RED
	if(R.crisis || red || R.crisis_override)
		to_chat(R, span_red("Crisis mode active. Combat module available."))

/datum/tgui_module/robot_ui_module/ui_static_data(datum/act/eval/A)
	var/list/data = ..()

	var/mob/living/silicon/robot/R = host()

	var/list/modules /*: list(text) */ = list()
	var/list/whitelisted /*: list(text) */ = list()
	if(R.module)
		modules = list(R.modtype)
	else
		if(LAZYLEN(R.restrict_modules_to))
			modules += R.restrict_modules_to
		else if(R.shell)
			modules += GLOB.shell_module_types
			// crisis mode for shells
			if(R.crisis || GLOB.security_level == SEC_LEVEL_RED || R.crisis_override)
				modules |= GLOB.emergency_module_types
		else
			modules += GLOB.robot_module_types
			if(R.crisis || GLOB.security_level >= SEC_LEVEL_RED || R.crisis_override)
				modules |= GLOB.emergency_module_types
			for(var/module_name in GLOB.whitelisted_module_types)
				if(is_borg_whitelisted(R, module_name))
					if(!(module_name in modules))
						modules += module_name
						whitelisted += module_name
	data["possible_modules"] = modules
	data["whitelisted_modules"] = whitelisted
	data["mind_name"] = R.mind ? R.mind.name : R.real_name
	data["theme"] = R.get_ui_theme()

	return data

/datum/tgui_module/robot_ui_module/ui_data(datum/act/eval/A)
	var/list/data = list()

	var/mob/living/silicon/robot/R = host()

	data["currentName"] = new_name ? new_name : R.name
	data["isDefaultName"] = !new_name
	data["selected_module"] = null
	data["possible_sprites"] = list()
	data["sprite_datum"] = null
	data["sprite_datum_class"] = null
	data["sprite_datum_size"] = null

	// A robot with a module shows it before anything is picked.
	var/shown_module = selected_module || (R.module ? R.modtype : null)
	if(shown_module)
		data["selected_module"] = shown_module
		if(!SSrobot_sprites)
			log_world("robot_ui_module: robot sprites are not initialized yet, but [R] has a module selected")
			return data

		var/list/module_sprites /*: list(/datum/robot_sprite) */ = SSrobot_sprites.get_module_sprites(shown_module, R)
		if(!module_sprites || !module_sprites.len)
			log_world("robot_ui_module: module [shown_module] has no sprite options for [R]")
			return data
		var/list/available_sprites = list()
		for(var/datum/robot_sprite/S in module_sprites)
			var/model_type = "def"
			if(istype(S, /datum/robot_sprite/dogborg))
				model_type = "wide"
			if(istype(S, /datum/robot_sprite/dogborg/tall))
				model_type = "tall"
			UNTYPED_LIST_ADD(available_sprites, list("sprite" = S.name, "belly" = S.has_vore_belly_sprites, "type" = model_type))

		data["possible_sprites"] = available_sprites
		if(sprite_datum)
			// The window compares the picked sprite by name against the listed options.
			data["sprite_datum"] = sprite_datum.name
			var/datum/asset/spritesheet_batched/robot_icons/spritesheet = GLOB.robot_sprite_sheets[shown_module]
			data["sprite_datum_class"] = sanitize_css_class_name("[sprite_datum.type]")
			data["sprite_datum_size"] = spritesheet.icon_size_id(data["sprite_datum_class"] + "S") // just get the south icon's size, the rest will be the same

	return data

/datum/tgui_module/robot_ui_module/proc/ui_act_pick_module(datum/act/op/A, value as text) as num
	var/mob/living/silicon/robot/R = host()
	if(R.module)
		return FALSE
	var/new_module = value
	if(!(new_module in GLOB.robot_modules))
		return FALSE
	if(!is_borg_whitelisted(R, new_module))
		return FALSE
	// What ui_data() used to say when it found a module it could not draw, said when the module is picked.
	if(!SSrobot_sprites)
		to_chat(R, span_warning("Robot Sprites have not been initialized yet. How are you choosing a sprite? Harass a coder."))
		return FALSE
	var/list/pickable_sprites /*: list(/datum/robot_sprite) */ = SSrobot_sprites.get_module_sprites(new_module, R)
	if(!length(pickable_sprites))
		to_chat(R, span_warning("Your module appears to have no sprite options. Harass a coder."))
		return FALSE
	set_selected_module(new_module)
	if(sprite_datum)
		var/new_datum
		var/list/module_sprites /*: list(/datum/robot_sprite) */ = SSrobot_sprites.get_module_sprites(selected_module, R)
		for(var/datum/robot_sprite/S in module_sprites)
			if(S.name == sprite_datum.name)
				new_datum = S
				break
		set_sprite_datum(new_datum)
	return TRUE

/datum/tgui_module/robot_ui_module/proc/ui_act_pick_icon(datum/act/op/A, value as text) as num
	var/mob/living/silicon/robot/R = host()
	var/sprite = value
	if(!sprite)
		return FALSE
	var/list/module_sprites /*: list(/datum/robot_sprite) */ = SSrobot_sprites.get_module_sprites(selected_module, R)
	for(var/datum/robot_sprite/S in module_sprites)
		if(S.name == sprite)
			set_sprite_datum(S)
			break
	return TRUE

/datum/tgui_module/robot_ui_module/proc/ui_act_rename(datum/act/op/A, value as text) as num
	var/mob/living/silicon/robot/R = host()
	var/name = value
	if(name)
		set_new_name(sanitizeSafe(name, MAX_NAME_LEN))
		R.set_sprite_name(new_name)
	return TRUE

/datum/tgui_module/robot_ui_module/proc/ui_act_confirm(datum/act/op/A) as num
	var/mob/living/silicon/robot/R = host()
	if(!sprite_datum || !selected_module)
		return TRUE
	R.apply_name(new_name)
	R.apply_module(sprite_datum, selected_module)
	R.update_multibelly()
	R.transform_module()
	close_ui()
	return TRUE

/mob/living/silicon/robot/proc/apply_name(new_name as text) as null
	if(!custom_name)
		if (new_name)
			set_custom_name(new_name)
			set_sprite_name(new_name)

/mob/living/silicon/robot/proc/apply_module(datum/robot_sprite/new_datum, new_module as text) as null
	icon_selected = TRUE
	var/module_type /*: path /obj/item/robot_module */ = GLOB.robot_modules[new_module]
	if(modtype != new_module || !module)
		rel_clear(src, nameof(module))
		set_modtype(new_module)
		rel_set(src, nameof(module), new module_type(src))
		feedback_inc("cyborg_[lowertext(new_module)]",1)
	updatename()
	hud_used.update_robot_modules_display()
	notify_ai(ROBOT_NOTIFICATION_NEW_MODULE, module.name)
	robotact?.update_static_data_for_all_viewers()
	proto_set(src, nameof(sprite_datum), new_datum)
	if(!istype(src,/mob/living/silicon/robot/drone))
		set_sprite_type(sprite_datum.name)

/mob/living/silicon/robot/proc/transform_module() as null
	resize(size_multiplier, animate = FALSE) //Gets the size down to a normal size.
	transform_with_anim()
	var/tempheight = vis_height
	// This is bad but I dunno other way to 'reset' our resize offset based on vis_height changes other than resizing to normal and back.
	if(tempheight != vis_height)
		var/tempsize = size_multiplier
		resize(1)
		resize(tempsize)
	if(hud_used?.hands)
		update_hud()
	sprite_datum.do_equipment_glamour(module)
	to_chat(src, span_filter_notice("Your icon has been set. You now require a module reset to change it."))
