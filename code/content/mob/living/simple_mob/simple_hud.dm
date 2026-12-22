/mob/living/simple_mob/create_mob_hud(datum/hud/HUD)
	..()

	var/ui_style = 'icons/mob/screen1_animal.dmi'
	if(ui_icons)
		ui_style = ui_icons

	var/ui_color = "#ffffff"
	var/ui_alpha = 255

	var/list/slot_info = list()


	var/list/hud_elements /*: list(/atom/movable/screen|/atom/movable/screen/lleill|/atom/movable/screen/shadekin|/atom/movable/screen/xenochimera/danger_level|/atom/movable/screen/zone_sel) */ = list()
	var/atom/movable/screen/using
	var/atom/movable/screen/inventory/inv_box

	var/has_hidden_gear
	if(LAZYLEN(hud_gears))
		for(var/gear_slot in hud_gears)
			inv_box = new /atom/movable/screen/inventory()
			inv_box.set_icon(ui_style)
			inv_box.set_color(ui_color)
			inv_box.set_alpha(ui_alpha)

			var/list/slot_data =  hud_gears[gear_slot]
			inv_box.name =        gear_slot
			inv_box.screen_loc =  slot_data["loc"]
			inv_box.slot_id =     slot_data["slot"]
			inv_box.set_icon_state(slot_data["state"])
			slot_info["[inv_box.slot_id]"] = inv_box.screen_loc

			if(slot_data["dir"])
				inv_box.set_dir(slot_data["dir"])

			if(slot_data["toggle"])
				rel_add(HUD, nameof(HUD.other), inv_box)
				has_hidden_gear = 1
			else
				rel_add(HUD, nameof(HUD.adding), inv_box)

	if(has_hidden_gear)
		using = new /atom/movable/screen()
		using.name = "toggle"
		using.set_icon(ui_style)
		using.set_icon_state("other")
		using.screen_loc = ui_inventory
		using.hud_layerise()
		using.set_color(ui_color)
		using.set_alpha(ui_alpha)
		rel_add(HUD, nameof(HUD.adding), using)

	// The combat mode button (it replaced the intent selector).
	using = HUD.make_combat_mode_button(src)
	using.set_icon(ui_style)
	using.set_color(ui_color)
	using.set_alpha(ui_alpha)
	rel_add(HUD, nameof(HUD.adding), using)
	hud_elements |= using

	//Move intent (walk/run)
	using = new /atom/movable/screen()
	using.name = "mov_intent"
	using.set_icon(ui_style)
	using.set_icon_state((m_intent == I_RUN ? "running" : "walking"))
	using.screen_loc = ui_movi
	using.set_color(ui_color)
	using.set_alpha(ui_alpha)
	rel_add(HUD, nameof(HUD.adding), using)
	rel_set(HUD, nameof(HUD.move_intent), using)

	//Resist button
	using = new /atom/movable/screen()
	using.name = "resist"
	using.set_icon(ui_style)
	using.set_icon_state("act_resist")
	using.screen_loc = ui_pull_resist
	using.set_color(ui_color)
	using.set_alpha(ui_alpha)
	rel_add(HUD, nameof(HUD.hotkeybuttons), using)

	//Pull button
	rel_set(hud_used, nameof(/datum/hud::pullin), rel_add(HUD, nameof(HUD.extra_screens), new /atom/movable/screen()))
	hud_used?.pullin?.icon = ui_style
	hud_used?.pullin?.icon_state = "pull0"
	hud_used?.pullin?.name = "pull"
	hud_used?.pullin?.screen_loc = ui_pull_resist
	hud_elements |= hud_used?.pullin

	//Health status
	rel_set(hud_used, nameof(/datum/hud::healths), new /atom/movable/screen())
	hud_used?.healths?.icon = ui_style
	hud_used?.healths?.icon_state = "health0"
	hud_used?.healths?.name = "health"
	hud_used?.healths?.screen_loc = ui_health
	hud_elements |= hud_used?.healths

	rel_set(hud_used, nameof(/datum/hud::autowhisper_display), rel_add(HUD, nameof(HUD.extra_screens), new /atom/movable/screen()))
	hud_used?.autowhisper_display?.icon = 'icons/mob/screen/minimalist.dmi'
	hud_used?.autowhisper_display?.icon_state = "autowhisper"
	hud_used?.autowhisper_display?.name = "autowhisper"
	hud_used?.autowhisper_display?.screen_loc = "EAST-1:28,CENTER-2:13"
	hud_elements |= hud_used?.autowhisper_display

	var/atom/movable/screen/aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("aw-select")
	aw.name = "autowhisper mode"
	aw.screen_loc = "EAST-1:28,CENTER-2:13"
	hud_elements |= aw
	rel_add(HUD, nameof(HUD.extra_screens), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("lang")
	aw.name = "check known languages"
	aw.screen_loc = ui_under_health
	hud_elements |= aw
	rel_add(HUD, nameof(HUD.extra_screens), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("up")
	aw.name = "move upwards"
	aw.screen_loc = ui_under_health
	hud_elements |= aw
	rel_add(HUD, nameof(HUD.extra_screens), aw)

	aw = new /atom/movable/screen()
	aw.set_icon('icons/mob/screen/minimalist.dmi')
	aw.set_icon_state("down")
	aw.name = "move downwards"
	aw.screen_loc = ui_under_health
	hud_elements |= aw
	rel_add(HUD, nameof(HUD.extra_screens), aw)

	rel_set(hud_used, nameof(/datum/hud::pain), new /atom/movable/screen( null ))

	rel_set(hud_used, nameof(/datum/hud::zone_sel), new /atom/movable/screen/zone_sel( null ))
	hud_used?.zone_sel?.icon = ui_style
	hud_used?.zone_sel?.color = ui_color
	hud_used?.zone_sel?.alpha = ui_alpha
	hud_elements |= hud_used?.zone_sel

	//Component hud elements. Made in /mob/living/create_mob_hud
	hud_elements |= hud_used?.shadekin_display
	hud_elements |= hud_used?.xenochimera_danger_display
	hud_elements |= hud_used?.lleill_display

	//Hand things
	if(has_hands)
		//Drop button
		using = new /atom/movable/screen()
		using.name = "drop"
		using.set_icon(ui_style)
		using.set_icon_state("act_drop")
		using.screen_loc = ui_drop_throw
		using.set_color(ui_color)
		using.set_alpha(ui_alpha)
		rel_add(HUD, nameof(HUD.hotkeybuttons), using)

		//Equip detail
		using = new /atom/movable/screen()
		using.name = "equip"
		using.set_icon(ui_style)
		using.set_icon_state("act_equip")
		using.screen_loc = ui_equip
		using.set_color(ui_color)
		using.set_alpha(ui_alpha)
		rel_add(HUD, nameof(HUD.adding), using)

		//Hand slots themselves
		inv_box = new /atom/movable/screen/inventory/hand()
		rel_set(inv_box, nameof(inv_box.hud), HUD)
		inv_box.name = "r_hand"
		inv_box.set_icon(ui_style)
		inv_box.set_icon_state("r_hand_inactive")
		if(!hand)	//This being 0 or null means the right hand is in use
			inv_box.set_icon_state("r_hand_active")
		inv_box.screen_loc = ui_rhand
		inv_box.slot_id = SLOT_ID_HAND_R
		inv_box.set_color(ui_color)
		inv_box.set_alpha(ui_alpha)
		rel_set(HUD, nameof(HUD.r_hand_hud_object), inv_box)
		rel_add(HUD, nameof(HUD.adding), inv_box)
		slot_info["[SLOT_ID_HAND_R]"] = inv_box.screen_loc

		inv_box = new /atom/movable/screen/inventory/hand()
		rel_set(inv_box, nameof(inv_box.hud), HUD)
		inv_box.name = "l_hand"
		inv_box.set_icon(ui_style)
		inv_box.set_icon_state("l_hand_inactive")
		if(hand)	//This being 1 means the left hand is in use
			inv_box.set_icon_state("l_hand_active")
		inv_box.screen_loc = ui_lhand
		inv_box.slot_id = SLOT_ID_HAND_L
		inv_box.set_color(ui_color)
		inv_box.set_alpha(ui_alpha)
		rel_set(HUD, nameof(HUD.l_hand_hud_object), inv_box)
		rel_add(HUD, nameof(HUD.adding), inv_box)
		slot_info["[SLOT_ID_HAND_L]"] = inv_box.screen_loc

		//Swaphand titlebar
		using = new /atom/movable/screen/inventory()
		using.name = "hand"
		using.set_icon(ui_style)
		using.set_icon_state("hand1")
		using.screen_loc = ui_swaphand1
		using.set_color(ui_color)
		using.set_alpha(ui_alpha)
		rel_add(HUD, nameof(HUD.adding), using)

		using = new /atom/movable/screen/inventory()
		using.name = "hand"
		using.set_icon(ui_style)
		using.set_icon_state("hand2")
		using.screen_loc = ui_swaphand2
		using.set_color(ui_color)
		using.set_alpha(ui_alpha)
		rel_add(HUD, nameof(HUD.adding), using)

		//Throw button
		rel_set(hud_used, nameof(/datum/hud::throw_icon), rel_add(HUD, nameof(HUD.extra_screens), new /atom/movable/screen()))
		hud_used?.throw_icon?.icon = ui_style
		hud_used?.throw_icon?.icon_state = "act_throw_off"
		hud_used?.throw_icon?.name = "throw"
		hud_used?.throw_icon?.screen_loc = ui_drop_throw
		hud_used?.throw_icon?.color = ui_color
		hud_used?.throw_icon?.alpha = ui_alpha
		hud_elements |= hud_used?.throw_icon

	extra_huds(HUD, HUD.ui_style, hud_elements)

	if(client)
		client_screen_clear(client)
		client_screen_add(client, hud_elements)
		client_screen_add(client, HUD.adding)
		client_screen_add(client, HUD.hotkeybuttons)
		client_screen_add(client, GLOB.click_catcher)
