// Pai chassis selection
/datum/tgui_module/pai_chassis
	name = "PAI Chassis Configurator"
	var/selected_chassis //: text|null
	var/selected_color as text|null

CAPABILITIES(/datum/tgui_module/pai_chassis)
	interface("PaiChoose", state = nameof(GLOB.tgui_self_state))
	ui_shape(pai_chassises = list_of(row(sprite = schema_text(), belly = int(), type = enum(list("def", "big")))), pai_color = schema_text(), pai_chassis = nullable(schema_text()), selected_chassis = nullable(schema_text()), sprite_datum_class = nullable(schema_text()), sprite_datum_size = nullable(schema_text()))
	op("pick_icon", ui_act("pick_icon", arg("value", schema_text(4096))), then(PROC_REF(ui_act_pick_icon)))
	op("confirm", ui_act("confirm"), then(PROC_REF(ui_act_confirm)))
	op("change_color", ui_act("change_color", arg("color", schema_text(4096))), then(PROC_REF(ui_act_change_color)))

/datum/tgui_module/pai_chassis/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/spritesheet_batched/pai_icons),
	)

/datum/tgui_module/pai_chassis/ui_static_data(datum/act/eval/A)
	var/list/data = ..()
	var/list/available_sprites = list()
	var/mob/living/silicon/pai/pai_host = host()
	for(var/key, value in SSpai.get_chassis_list())
		var/datum/pai_sprite/current_sprite = value
		var/model_type = "def"
		if(istype(current_sprite, /datum/pai_sprite/large))
			model_type = "big"
		if(current_sprite.emagged && (!pai_host.card.emagged || !pai_host.card.has_emag_toolkit))
			continue
		UNTYPED_LIST_ADD(available_sprites, list("sprite" = current_sprite.name, "belly" = current_sprite.belly_states, "type" = model_type))
	data["pai_chassises"] = available_sprites

	return data

/datum/tgui_module/pai_chassis/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|text) */ = list()

	var/mob/living/silicon/pai/pai_host = host()
	data["pai_color"] = selected_color ? selected_color : pai_host.eye_color
	data["pai_chassis"] = null
	data["selected_chassis"] = selected_chassis
	data["sprite_datum_class"] = null
	data["sprite_datum_size"] = null

	var/datum/pai_sprite/sprite_datum = SSpai.chassis_data(selected_chassis || pai_host.chassis_name)
	if(sprite_datum)
		var/datum/asset/spritesheet_batched/pai_icons/spritesheet = get_asset_datum(/datum/asset/spritesheet_batched/pai_icons)
		data["pai_chassis"] = sprite_datum.name
		data["sprite_datum_class"] = sanitize_css_class_name("[sprite_datum.type]")
		data["sprite_datum_size"] = spritesheet.icon_size_id(data["sprite_datum_class"] + "S") // just get the south icon's size, the rest will be the same

	return data

/datum/tgui_module/pai_chassis/proc/ui_act_pick_icon(datum/act/op/A, value as text) as num
	var/new_chassis = value
	if(new_chassis && (new_chassis in SSpai.get_chassis_list()))
		set_selected_chassis(new_chassis)
	return TRUE

/datum/tgui_module/pai_chassis/proc/ui_act_confirm(datum/act/op/A) as num
	if(!selected_chassis)
		return FALSE
	var/mob/living/silicon/pai/pai_host = host()
	if(selected_color)
		pai_host.set_eye_color(selected_color)
	pai_host.change_chassis(selected_chassis)
	return TRUE

/datum/tgui_module/pai_chassis/proc/ui_act_change_color(datum/act/op/A, color as text) as num
	var/new_color = sanitize_hexcolor(color)
	if(!new_color)
		return FALSE
	set_selected_color(new_color)
	return TRUE
