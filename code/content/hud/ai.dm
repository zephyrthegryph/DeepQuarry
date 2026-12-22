/mob/living/silicon/ai/create_mob_hud(datum/hud/HUD, apply_to_client = TRUE as num)
	..()

	HUD.set_ui_style('icons/mob/screen_ai.dmi')

	var/atom/movable/screen/using

//AI core
	using = new /atom/movable/screen()
	using.name = "AI Core"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("ai_core")
	using.screen_loc = ui_ai_core
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Camera list
	using = new /atom/movable/screen()
	using.name = "Show Camera List"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("camera")
	using.screen_loc = ui_ai_camera_list
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Track
	using = new /atom/movable/screen()
	using.name = "Track With Camera"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("track")
	using.screen_loc = ui_ai_track_with_camera
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Camera light
	using = new /atom/movable/screen()
	using.name = "Toggle Camera Light"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("camera_light")
	using.screen_loc = ui_ai_camera_light
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Crew Monitoring
	using = new /atom/movable/screen()
	using.name = "Crew Monitoring"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("crew_monitor")
	using.screen_loc = ui_ai_crew_monitor
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Crew Manifest
	using = new /atom/movable/screen()
	using.name = "Show Crew Manifest"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("manifest")
	using.screen_loc = ui_ai_crew_manifest
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Alerts
	using = new /atom/movable/screen()
	using.name = "Show Alerts"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("alerts")
	using.screen_loc = ui_ai_alerts
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Announcement
	using = new /atom/movable/screen()
	using.name = "Announcement"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("announcement")
	using.screen_loc = ui_ai_announcement
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Shuttle
	using = new /atom/movable/screen()
	using.name = "Call Emergency Shuttle"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("call_shuttle")
	using.screen_loc = ui_ai_shuttle
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Laws
	using = new /atom/movable/screen()
	using.name = "State Laws"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("state_laws")
	using.screen_loc = ui_ai_state_laws
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//PDA Messenger
	using = new /atom/movable/screen()
	using.name = "PDA - Messenger"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("pda_receive")
	using.screen_loc = ui_ai_pda_log
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Take image
	using = new /atom/movable/screen()
	using.name = "Take Image"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("take_picture")
	using.screen_loc = ui_ai_take_picture
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//View images
	using = new /atom/movable/screen()
	using.name = "View Images"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("view_images")
	using.screen_loc = ui_ai_view_images
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Multicamera mode

	using = new /atom/movable/screen()
	using.name = "Multicamera Mode"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("multicam")
	using.screen_loc = ui_ai_multicam
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Add multicamera camera
	using = new /atom/movable/screen()
	using.name = "New Camera"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("new_cam")
	using.screen_loc = ui_ai_add_multicam
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

//Up and Down
	using = new /atom/movable/screen()
	using.name = "Move Up"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("up")
	using.screen_loc = ui_ai_updown
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

	using = new /atom/movable/screen()
	using.name = "Move Down"
	using.set_icon(HUD.ui_style)
	using.set_icon_state("down")
	using.screen_loc = ui_ai_updown
	using.set_layer(SCREEN_LAYER)
	rel_add(HUD, nameof(HUD.adding), using)

	if(client && apply_to_client)
		client_screen_clear(client)
		if(length(HUD.adding))
			client_screen_add(client, HUD.adding)
		if(length(HUD.other))
			client_screen_add(client, HUD.other)
		client_screen_add(client, GLOB.click_catcher)
