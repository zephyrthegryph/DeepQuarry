// Generic Classes
/datum/action/item_action/activate

/datum/action/item_action/activate/New(Target, name as text)
	. = ..()
	src.name = name

// Specific names
/datum/action/item_action/toggle_grippers
	name = "Toggle Grippers"

/datum/action/item_action/toggle_talons
	name = "Toggle Talons"

/datum/action/item_action/toggle_goggles
	name = "Toggle Goggles"

/datum/action/item_action/toggle_shield_projector
	name = "Toggle Shield Projector"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_tesla_armor
	name = "Toggle Tesla Armor"
	ability_hotkey = TRUE

/datum/action/item_action/swap_tethered_item
	name = "Use Tethered Item"

/datum/action/item_action/toggle_flashlight
	name = "Toggle Flashlight"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_shield
	name = "Toggle Shield"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_heatsink
	name = "Toggle Heatsink"

/datum/action/item_action/command
	name = "Command"

/datum/action/item_action/toggle_jetpack
	name = "Toggle Jetpack"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_cataloguer
	name = "Toggle Cataloguer"

/datum/action/item_action/toggle_eyepatch
	name = "Toggle Eyepatch"

/datum/action/item_action/hands_free/change_scanning_pattern
	name = "Change Scanning Pattern"

/datum/action/item_action/toggle_hud
	name = "Toggle HUD"

/datum/action/item_action/toggle_mode
	name = "Toggle Mode"

/datum/action/item_action/flip_welding_goggles
	name = "Flip Welding Goggles"

/datum/action/item_action/toggle_monocle
	name = "Toggle Monocle"

/datum/action/item_action/adjust_orange_goggles
	name = "Adjust Orange Goggles"

/datum/action/item_action/ar_console_crew
	name = "AR Console (Crew Monitor)"

/datum/action/item_action/ar_console_security_alerts
	name = "AR Console (Security Alerts)"

/datum/action/item_action/ar_console_station_alerts
	name = "AR Console (Station Alerts)"

/datum/action/item_action/ar_console_all_alerts
	name = "AR Console (All Alerts)"

/datum/action/item_action/toggle_head_light
	name = "Toggle Head-light"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_visor
	name = "Toggle Visor"

/datum/action/item_action/flip_welding_mask
	name = "Flip Welding Mask"

/datum/action/item_action/adjust_breath_mask
	name = "Adjust Breath Mask"

/datum/action/item_action/toggle_feeding_port
	name = "Toggle Feeding Port"

/datum/action/item_action/halt
	name = "HALT!"
	ability_hotkey = TRUE

/datum/action/item_action/hands_free/redraw_design
	name = "Redraw Design"

/datum/action/item_action/toggle_magboots
	name = "Toggle Magboots"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_magclaws
	name = "Toggle Magclaws"
	ability_hotkey = TRUE

/datum/action/item_action/activate_jump_boots
	name = "Activate Jump Boots"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_helmet_light
	name = "Toggle Helmet Light"
	ability_hotkey = TRUE

/datum/action/item_action/hardsuit_interface
	name = "Hardsuit Interface"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_helmet
	name = "Toggle Helmet"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_knight_headgear
	name = "Toggle Knight Headgear"

/datum/action/item_action/toggle_hood
	name = "Toggle Hood"

/datum/action/item_action/adjust_cloak
	name = "Adjust Cloak"

/datum/action/item_action/adjust_poncho
	name = "Adjust Poncho"

/datum/action/item_action/pull_on_gaiter
	name = "Pull On Gaiter"

/datum/action/item_action/toggle_uv_light
	name = "Toggle UV Light"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_light
	name = "Toggle Light"
	ability_hotkey = TRUE

/datum/action/item_action/use_scope
	name = "Use Scope"
	ability_hotkey = TRUE

/datum/action/item_action/aim_down_sights
	name = "Aim Down Sights"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_gunlight
	name = "Toggle Gun-light"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_internal_generator
	name = "Toggle Internal Generator"
	ability_hotkey = TRUE

/datum/action/item_action/toggle_stock
	name = "Toggle Stock"

/datum/action/item_action/toggle_pom_pom
	name = "Toggle Pom-Pom"

/datum/action/item_action/toggle_mlembulance
	name = "Toggle Mlembulance Mode"
