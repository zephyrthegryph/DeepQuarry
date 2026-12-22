/obj/item/toy/plushie/customizable
	name = "You shouldn't be seeing this..."
	desc = "Allan, please add details!"
	icon = 'icons/obj/customizable_toys/durg.dmi'
	icon_state = "blankdurg"
	pokephrase = "Squeaky!"

	var/fabric_color = "#FFFFFF" as text
	var/list/possible_overlays //: list(text = text)
	var/list/added_overlays //: list(text = list(text = num|text))


/obj/item/toy/plushie/customizable/draw(datum/look/look)
	..()
	look.overlay(look_appearance(icon, look.state_so_far(src), color = fabric_color))
	if(added_overlays)
		for(var/key, value in added_overlays)
			look.overlay(look_appearance(icon, key, color = value["color"], alpha = value["alpha"]))

/// /obj/item/toy/plushie/customizable's window data.
/obj/item/toy/plushie/customizable/ui_data(datum/act/eval/A)
	var/list/possible_overlay_data = list()
	if(possible_overlays)
		for(var/overlay_state,name in possible_overlays)
			UNTYPED_LIST_ADD(possible_overlay_data, list(
				"name" = name,
				"icon_state" = overlay_state
			))

	var/list/our_overlays = list()
	if(added_overlays)
		for(var/overlay_state,overlay in added_overlays)
			UNTYPED_LIST_ADD(our_overlays, list(
				"icon_state" = overlay_state,
				"name" = possible_overlays[overlay_state],
				"color" = overlay["color"],
				"alpha" = overlay["alpha"]
			))

	var/list/data = list(
		"base_color" = fabric_color,
		"name" = name,
		"icon" = icon,
		// From the shared portrait cache (drawn off the tick; null until it lands, then the window draws again: preview_landed).
		"preview" = portrait_request(src, dir, src, PROC_REF(preview_landed))?.b64,
		"possible_overlays" = possible_overlay_data,
		"overlays" = our_overlays
	)
	return data

/// A plushie colour: its base or one added overlay, asked by the window's op (the window re-checks who may still use it).
/datum/prompt/color/plushie
	question = "Choose a color:"
	timeout = 0

/// The overlay a colour button names is on the plushie: only then is its colour asked.
/obj/item/toy/plushie/customizable/proc/overlay_added(datum/act/op/A) as num
	return !!LAZYACCESS(added_overlays, A.args["icon_state"])

/obj/item/toy/plushie/customizable/proc/overlay_color_title(datum/act/op/A) as text
	return LAZYACCESS(possible_overlays, A.args["icon_state"])

/obj/item/toy/plushie/customizable/proc/plushie_base_color(datum/act/op/A) as text
	return fabric_color

/obj/item/toy/plushie/customizable/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	if(!added_overlays)
		set_added_overlays(list())
	return TRUE

/obj/item/toy/plushie/customizable/proc/ui_act_add_overlay(datum/act/op/A, new_overlay_arg as text) as num
	if(!ui_gate(A))
		return FALSE
	if(!possible_overlays)
		return FALSE
	var/new_overlay = new_overlay_arg
	if(!(new_overlay in possible_overlays))
		return FALSE
	. = TRUE
	set_added_overlays_at(new_overlay, list(color = "#FFFFFF", alpha = 255))

/obj/item/toy/plushie/customizable/proc/ui_act_remove_overlay(datum/act/op/A, removed_overlay_arg as text) as num
	if(!ui_gate(A))
		return FALSE
	if(!added_overlays)
		return FALSE
	var/removed_overlay = removed_overlay_arg
	if(!(removed_overlay in added_overlays))
		return FALSE
	. = TRUE
	remove_added_overlays(removed_overlay)

/obj/item/toy/plushie/customizable/proc/ui_act_change_overlay_color(datum/act/op/A, icon_state as text) as num
	if(!ui_gate(A))
		return FALSE
	if(!possible_overlays)
		return FALSE
	var/selected_icon_state = icon_state
	if(!(selected_icon_state in possible_overlays))
		return FALSE
	. = TRUE
	var/list/target = added_overlays[selected_icon_state]
	if(!target)
		return FALSE
	target["color"] = A.step_value("color")
	tracked_changed(src, nameof(added_overlays))

/obj/item/toy/plushie/customizable/proc/ui_act_move_overlay_up(datum/act/op/A, icon as text) as num
	if(!ui_gate(A))
		return FALSE
	var/target = icon
	var/idx = added_overlays.Find(target)
	if(!idx)
		return FALSE
	. = TRUE
	if (idx < added_overlays.len)
		swap_added_overlays(idx, idx + 1)

/obj/item/toy/plushie/customizable/proc/ui_act_move_overlay_down(datum/act/op/A, icon as text) as num
	if(!ui_gate(A))
		return FALSE
	var/target = icon
	var/idx = added_overlays.Find(target)
	if(!idx)
		return FALSE
	. = TRUE
	if (idx > 1)
		swap_added_overlays(idx, idx - 1)

/obj/item/toy/plushie/customizable/proc/ui_act_change_base_color(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	. = TRUE
	set_fabric_color(text_or_null(A.step_value("color")))

/obj/item/toy/plushie/customizable/proc/ui_act_set_overlay_alpha(datum/act/op/A, alpha as num, icon_state as text) as num
	if(!ui_gate(A))
		return FALSE
	var/target = added_overlays[icon_state]
	if(!target)
		return FALSE
	. = TRUE
	var/new_alpha = alpha
	target["alpha"] = new_alpha
	tracked_changed(src, nameof(added_overlays))

/obj/item/toy/plushie/customizable/proc/ui_act_import_config(datum/act/op/A, config) as num
	if(!ui_gate(A))
		return FALSE
	if(!isnull(config) && !islist(config))
		return FALSE
	. = TRUE
	var/our_data = config
	set_fabric_color(sanitize_hexcolor(our_data["base_color"]))
	var/new_name = sanitize_name(our_data["name"])
	if(new_name)
		set_new_name(new_name)
	clear_added_overlays()
	if(!possible_overlays)
		return
	for(var/overlay in our_data["overlays"])
		if(possible_overlays.Find(overlay["icon_state"]))
			var/new_color = sanitize_hexcolor(overlay["color"])
			var/new_alpha = CLAMP(text2num(overlay["alpha"]), 0, 255)
			set_added_overlays_at(overlay["icon_state"], list(color = new_color, alpha = new_alpha))

CAPABILITIES(/obj/item/toy/plushie/customizable)
	op("clear", ui_act(), then(PROC_REF(ui_act_clear)))
	interface("PlushieEditor", state = nameof(GLOB.tgui_conscious_state))
	ui_shape(base_color = schema_text(), name = schema_text(), icon = schema_text(), preview = nullable(schema_text()), possible_overlays = list_of(row(name = schema_text(), icon_state = schema_text())), overlays = list_of(row(icon_state = schema_text(), name = schema_text(), color = schema_text(), alpha = num())))
	without("ui_open")
	op("add_overlay", ui_act("add_overlay", arg("new_overlay", schema_text(4096))), then(PROC_REF(ui_act_add_overlay)))
	op("remove_overlay", ui_act("remove_overlay", arg("removed_overlay", schema_text(4096))), then(PROC_REF(ui_act_remove_overlay)))
	op("change_overlay_color", ui_act("change_overlay_color", arg("icon_state", schema_text(4096))),
		asks(/datum/prompt/color/plushie, fields = list("title" = computed(PROC_REF(overlay_color_title)), "default" = computed(PROC_REF(plushie_base_color))), step = "color", when_proc = PROC_REF(overlay_added)),
		then(PROC_REF(ui_act_change_overlay_color)))
	op("move_overlay_up", ui_act("move_overlay_up", arg("icon", schema_text(4096))), then(PROC_REF(ui_act_move_overlay_up)))
	op("move_overlay_down", ui_act("move_overlay_down", arg("icon", schema_text(4096))), then(PROC_REF(ui_act_move_overlay_down)))
	op("change_base_color", ui_act("change_base_color"),
		asks(/datum/prompt/color/plushie, fields = list("title" = "Plushie base color", "default" = computed(PROC_REF(plushie_base_color))), step = "color"),
		then(PROC_REF(ui_act_change_base_color)))
	op("set_overlay_alpha", ui_act("set_overlay_alpha", arg("alpha", num()), arg("icon_state", schema_text(4096))), then(PROC_REF(ui_act_set_overlay_alpha)))
	op("import_config", ui_act("import_config", arg("config")), then(PROC_REF(ui_act_import_config)))
	op("rename", ui_act("rename", arg("name", schema_text(4096))), then(PROC_REF(ui_act_rename)))
	op("alt", hand(), ungated(), gesture(GESTURE_ALT), label("Alternate use"), then(PROC_REF(interaction_alt)))

/obj/item/toy/plushie/customizable/proc/ui_act_clear(datum/act/op/A) as num
	add_fingerprint(A.actor)
	if(!added_overlays)
		set_added_overlays(list())
	clear_added_overlays()
	set_fabric_color("#FFFFFF")
	return OP_OK

/obj/item/toy/plushie/customizable/proc/ui_act_rename(datum/act/op/A, name as text) as num
	if(!ui_gate(A))
		return FALSE
	return set_new_name(name)

/obj/item/toy/plushie/customizable/proc/set_new_name(new_name as text) as num
	var/sane_name = sanitize_name(new_name)
	if(!sane_name)
		return FALSE
	name = sane_name
	adjusted_name = sane_name
	return TRUE

/// Old click_alt.
/obj/item/toy/plushie/customizable/proc/interaction_alt(datum/act/op/A) as num
	var/mob/user = A.actor
	tgui_interact(user)
	return TRUE

/obj/item/toy/plushie/customizable/dragon
	name = "custom dragon plushie"
	desc = "A customizable, modular plushie in the shape of a dragon. How cute!"
	pokephrase = "Gawr!"
	possible_overlays = list(
		"durg_underbelly" = "Underbelly",
		"durg_fur" = "Fur",
		"durg_spines" = "Spines",
		"classic_w_1" = "Wings, Western, L",
		"classic_w_2" = "Wings, Western, R",
		"classic_w_misc" = "Wings, Western, Underside",
		"fairy_w_1" = "Wings, Fairy, L",
		"fairy_w_2" = "Wings, Fairy, R",
		"fairy_w_misc" = "Wings, Fairy, L Extra",
		"angular_w_1" = "Wings, Angular, L",
		"angular_w_2" = "Wings, Angular, R",
		"angular_w_misc" = "Wings, Angular, L Extra",
		"double_h_1" = "Horns, Double, L",
		"double_h_2" = "Horns, Double, R",
		"classic_h_1" = "Horns, Classic, L",
		"classic_h_2" = "Horns, Classic, R",
		"thick_h_1" = "Horns, Thick, L",
		"thick_h_2" = "Horns, Thick, R"
	)

/// The plushie's new picture landed: the editor shows it.
/obj/item/toy/plushie/customizable/proc/preview_landed(datum/portrait/P) as null
	SStgui.update_uis(src)
