/mob/living/silicon/robot/create_mob_hud(datum/hud/HUD, apply_to_client = TRUE as num)
	..()

	// Don't care about your prefs! Our icon is more important
	if(HUD.ui_style == 'icons/mob/screen/minimalist.dmi')
		HUD.set_ui_style('icons/mob/screen1_robot_minimalist.dmi')
	else
		HUD.set_ui_style('icons/mob/screen1_robot.dmi')

	// HUD.adding / HUD.other own their screen elements; named vars pointing at listed elements
	// (inv1-3, move_intent, autowhisper_display, throw_icon, pullin; the last two owned by
	// HUD.extra_screens) are relations back. The mob-owned singles (healths, hands) and
	// HUD.combat_mode_button go on screen explicitly below.

	var/atom/movable/screen/using
	var/atom/movable/screen/robot_inventory

//Radio
	using = new /atom/movable/screen()
	using.name = "radio"
	using.set_dir(SOUTHWEST)
	using.set_icon(HUD.ui_style)
	using.set_color(HUD.ui_color)
	using.set_alpha(HUD.ui_alpha)
	using.set_icon_state("radio")
	using.screen_loc = ui_borg_radio
	using.set_layer(HUD_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Module select

	using = new /atom/movable/screen()
	using.name = "module1"
	using.set_dir(SOUTHWEST)
	using.set_icon(HUD.ui_style)
	using.set_color(HUD.ui_color)
	using.set_alpha(HUD.ui_alpha)
	using.set_icon_state("inv1")
	using.screen_loc = ui_inv1
	using.set_layer(HUD_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)
	rel_set(src, nameof(inv1), using)

	using = new /atom/movable/screen()
	using.name = "module2"
	using.set_dir(SOUTHWEST)
	using.set_icon(HUD.ui_style)
	using.set_color(HUD.ui_color)
	using.set_alpha(HUD.ui_alpha)
	using.set_icon_state("inv2")
	using.screen_loc = ui_inv2
	using.set_layer(HUD_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)
	rel_set(src, nameof(inv2), using)

	using = new /atom/movable/screen()
	using.name = "module3"
	using.set_dir(SOUTHWEST)
	using.set_icon(HUD.ui_style)
	using.set_color(HUD.ui_color)
	using.set_alpha(HUD.ui_alpha)
	using.set_icon_state("inv3")
	using.screen_loc = ui_inv3
	using.set_layer(HUD_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)
	rel_set(src, nameof(inv3), using)

//End of module select

//Combat mode (it replaced the intent selector)
	using = HUD.make_combat_mode_button(src, "help", "harm")
	using.set_dir(SOUTHWEST)
	using.set_icon(HUD.ui_style)
	using.set_alpha(HUD.ui_alpha)
	using.set_layer(HUD_LAYER)

	//Move intent (walk/run)
	using = new /atom/movable/screen()
	using.name = "mov_intent"
	using.set_icon(HUD.ui_style)
	using.set_icon_state((m_intent == I_RUN ? "running" : "walking"))
	using.screen_loc = ui_movi
	using.set_color(HUD.ui_color)
	using.set_alpha(HUD.ui_alpha)
	rel_add(HUD, nameof(HUD.adding), using)
	rel_set(HUD, nameof(HUD.move_intent), using)

//Health
	rel_set(hud_used, nameof(/datum/hud::healths), new /atom/movable/screen())
	hud_used?.healths?.icon = HUD.ui_style
	hud_used?.healths?.icon_state = "health0"
	hud_used?.healths?.alpha = HUD.ui_alpha
	hud_used?.healths?.name = "health"
	hud_used?.healths?.screen_loc = ui_borg_health

	rel_set(hud_used, nameof(/datum/hud::autowhisper_display), rel_add(HUD, nameof(HUD.other), new /atom/movable/screen()))
	hud_used?.autowhisper_display?.icon = 'icons/mob/screen/minimalist.dmi'
	hud_used?.autowhisper_display?.icon_state = "autowhisper"
	hud_used?.autowhisper_display?.name = "autowhisper"
	hud_used?.autowhisper_display?.screen_loc = ui_borg_under_health

	var/atom/movable/screen/aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("aw-select")
	aw.name = "autowhisper mode"
	aw.screen_loc = ui_borg_under_health
	rel_add(HUD, nameof(HUD.other), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("lang")
	aw.name = "check known languages"
	aw.screen_loc = ui_borg_under_health
	rel_add(HUD, nameof(HUD.other), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("pose")
	aw.name = "set pose"
	aw.screen_loc = ui_borg_under_health
	rel_add(HUD, nameof(HUD.other), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("up")
	aw.name = "move upwards"
	aw.screen_loc = ui_borg_under_health
	rel_add(HUD, nameof(HUD.other), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("down")
	aw.name = "move downwards"
	aw.screen_loc = ui_borg_under_health
	rel_add(HUD, nameof(HUD.other), aw)

//Installed Module
	rel_set(hud_used, nameof(/datum/hud::hands), new /atom/movable/screen())
	hud_used?.hands?.icon = HUD.ui_style
	hud_used?.hands?.icon_state = "nomod"
	hud_used?.hands?.alpha = HUD.ui_alpha
	hud_used?.hands?.name = "module"
	hud_used?.hands?.screen_loc = ui_borg_module

//Module Panel
	using = new /atom/movable/screen()
	using.name = "panel"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("panel")
	using.set_alpha(HUD.ui_alpha)
	using.screen_loc = ui_borg_panel
	using.set_layer(HUD_LAYER-0.01)
	rel_add(HUD, nameof(HUD.adding), using)

//Store
	rel_set(hud_used, nameof(/datum/hud::throw_icon), rel_add(HUD, nameof(HUD.extra_screens), new /atom/movable/screen()))
	hud_used?.throw_icon?.icon = HUD.ui_style
	hud_used?.throw_icon?.icon_state = "store"
	hud_used?.throw_icon?.alpha = HUD.ui_alpha
	hud_used?.throw_icon?.color = HUD.ui_color
	hud_used?.throw_icon?.name = "store"
	hud_used?.throw_icon?.screen_loc = ui_borg_store

//Inventory
	robot_inventory = new /atom/movable/screen()
	robot_inventory.name = "inventory"
	robot_inventory.set_icon(HUD.ui_style)
	robot_inventory.set_icon_state("inventory")
	robot_inventory.set_alpha(HUD.ui_alpha)
	robot_inventory.set_color(HUD.ui_color)
	robot_inventory.screen_loc = ui_borg_inventory
	rel_add(HUD, nameof(HUD.other), robot_inventory)

	rel_set(hud_used, nameof(/datum/hud::pullin), rel_add(HUD, nameof(HUD.extra_screens), new /atom/movable/screen()))
	hud_used?.pullin?.icon = HUD.ui_style
	hud_used?.pullin?.icon_state = "pull0"
	hud_used?.pullin?.alpha = HUD.ui_alpha
	hud_used?.pullin?.color = HUD.ui_color
	hud_used?.pullin?.name = "pull"
	hud_used?.pullin?.screen_loc = ui_borg_pull

	rel_set(hud_used, nameof(/datum/hud::zone_sel), new /atom/movable/screen/zone_sel())
	hud_used?.zone_sel?.icon = HUD.ui_style
	hud_used?.zone_sel?.alpha = HUD.ui_alpha

	//Handle the gun settings buttons
	rel_set(hud_used, nameof(/datum/hud::gun_setting_icon), new /atom/movable/screen/gun/mode(null))
	hud_used?.gun_setting_icon?.icon = HUD.ui_style
	hud_used?.gun_setting_icon?.alpha = HUD.ui_alpha
	rel_set(hud_used, nameof(/datum/hud::item_use_icon), new /atom/movable/screen/gun/item(null))
	hud_used?.item_use_icon?.icon = HUD.ui_style
	hud_used?.item_use_icon?.alpha = HUD.ui_alpha
	rel_set(hud_used, nameof(/datum/hud::gun_move_icon), new /atom/movable/screen/gun/move(null))
	hud_used?.gun_move_icon?.icon = HUD.ui_style
	hud_used?.gun_move_icon?.alpha = HUD.ui_alpha
	rel_set(hud_used, nameof(/datum/hud::radio_use_icon), new /atom/movable/screen/gun/radio(null))
	hud_used?.radio_use_icon?.icon = HUD.ui_style
	hud_used?.radio_use_icon?.alpha = HUD.ui_alpha

	if(client && apply_to_client)
		client_screen_clear(client)
		client_screen_add(client, list( hud_used?.throw_icon, hud_used?.zone_sel, hud_used?.hands, hud_used?.healths, hud_used?.pullin, robot_inventory, hud_used?.gun_setting_icon))
		if(HUD.combat_mode_button)
			client_screen_add(client, HUD.combat_mode_button)
		if(length(HUD.adding))
			client_screen_add(client, HUD.adding)
		if(length(HUD.other))
			client_screen_add(client, HUD.other)
		client_screen_add(client, GLOB.click_catcher)
		if(vtec_active)
			using = new /atom/movable/screen()
			using.name = "control_vtec"
			using.set_icon(HUD.ui_style)
			using.screen_loc = ui_vtec_control
			using.set_color(HUD.ui_color)
			using.set_alpha(HUD.ui_alpha)
			if(speed == 0)
				using.set_icon_state("speed_0")
			else if(speed == -0.5)
				using.set_icon_state("speed_1")
			else if(speed == -1)
				using.set_icon_state("speed_2")
			rel_set(HUD, nameof(HUD.control_vtec), using)
			set_m_intent(I_RUN)
			HUD.move_intent.set_icon_state("running")
			client_screen_add(client, HUD.control_vtec)

/datum/hud/proc/toggle_vtec_control() as null
	if(!isrobot(mymob()))
		return

	var/mob/living/silicon/robot/R = mymob()
	if(!control_vtec)
		var/atom/movable/screen/using = new /atom/movable/screen()
		using.name = "control_vtec"
		using.set_icon(ui_style)
		using.screen_loc = ui_vtec_control
		using.set_color(ui_color)
		using.set_alpha(ui_alpha)
		rel_set(src, nameof(control_vtec), using)
	if(R.vtec_active)
		if(R.speed == 0)
			control_vtec.icon_state = "speed_0"
		else if(R.speed == -0.5)
			control_vtec.icon_state = "speed_1"
		else if(R.speed == -1)
			control_vtec.icon_state = "speed_2"
		R.set_m_intent(I_RUN)
		R.hud_used.move_intent.set_icon_state("running")
		client_screen_add(R.client, control_vtec)
	else
		client_screen_remove(R.client, control_vtec)
		R.speed = 0

/datum/hud/proc/toggle_show_robot_modules() as null
	if(!isrobot(mymob()))
		return

	var/mob/living/silicon/robot/r = mymob()

	r.shown_robot_modules = !r.shown_robot_modules
	update_robot_modules_display()


/datum/hud/proc/update_robot_modules_display(reset = FALSE as num) as null
	if(!isrobot(mymob()))
		return

	var/mob/living/silicon/robot/r = mymob()

	if(r.shown_robot_modules && !reset)
		//Modules display is shown
		//r.client.screen += robot_inventory	//"store" icon

		if(!r.module)
			to_chat(r, span_danger("No module selected"), type = MESSAGE_TYPE_WARNING)
			return

		if(!r.module.modules)
			to_chat(r, span_danger("Selected module has no modules to select"), type = MESSAGE_TYPE_WARNING)
			return

		if(!r.robot_modules_background)
			return

		var/display_rows = -round(-(r.module.modules.len) / 8)
		r.robot_modules_background.screen_loc = "CENTER-4:16,SOUTH+1:7 to CENTER+3:16,SOUTH+[display_rows]:7"
		if(r.client)
			client_screen_add(r.client, r.robot_modules_background)

		var/x = -4	//Start at CENTER-4,SOUTH+1
		var/y = 1

		//Unfortunately adding the emag module to the list of modules has to be here. This is because a borg can
		//be emagged before they actually select a module. - or some situation can cause them to get a new module
		// - or some situation might cause them to get de-emagged or something.
		if(r.emagged || r.emag_items)
			for(var/obj/O in r.module.emag)
				if(!(O in r.module.modules))
					r.module.modules.Add(O)
		else
			for(var/obj/O in r.module.emag)
				if(O in r.module.modules)
					r.module.modules.Remove(O)

		for(var/atom/movable/A in r.module.modules)
			if(r.client && !r.module_slot_of(A) )
				//Module is not currently active
				client_screen_add(r.client, A)
				if(x < 0)
					A.screen_loc = "CENTER[x]:16,SOUTH+[y]:7"
				else
					A.screen_loc = "CENTER+[x]:16,SOUTH+[y]:7"
				A.hud_layerise()

				x++
				if(x == 4)
					x = -4
					y++

	else
		//Modules display is hidden
		//r.client.screen -= robot_inventory	//"store" icon
		for(var/atom/A in r.module?.modules)
			if(r.client && !r.module_slot_of(A) )
				//Module is not currently active
				client_screen_remove(r.client, A)
		r.shown_robot_modules = 0
		if(r.client)
			client_screen_remove(r.client, r.robot_modules_background)

/mob/living/silicon/robot/update_hud()
	if(modtype)
		hud_used?.hands?.icon_state = get_hud_module_icon()
	..()

/mob/living/silicon/robot/proc/get_hud_module_icon() as text
	if(sprite_datum && sprite_datum.sprite_hud_icon_state)
		return sprite_datum.sprite_hud_icon_state
	if(modtype)
		return lowertext(modtype)
	return "nomod"
