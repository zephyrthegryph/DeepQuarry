// Ability keybinds. One row per ability op is generated into keybinding_definitions() (keybinding_defaults.dm); every row's command names this
// one verb with the op's key (the ABILITY_ID_* defines), mirroring the ".input-category" pattern in hover.dm. The verb only starts the op: the
// grant, the requirements and the cost are the op's.

/// The ability bindings: id, name, op key. Only an ability that opts in to a hotkey has a row (the combat, spell and toggle abilities a player uses often); a
/// passive, one-off or silly op has none, and its menu() carries no bind. A player's saved key for a row that is gone is dropped on load (sanitize_keybinding_overrides()).
/// Whether one is usable right now (grant, state, cost) is checked when the key is pressed, by the op itself.
/// It is declared here, in a file the build includes before keybinding.dm: GLOB.keybindings (keybinding.dm) is built from keybinding_definitions()
/// while the global initializers run, in the order they are declared, so a table declared after it is still null then. Declared in
/// keybinding_defaults.dm, the rows were never registered.
GLOBAL_LIST_INIT(ability_keybind_rows, list( //: list(list(text))
	list("shadekin_phase_shift", "Phase shift", ABILITY_ID_SHADEKIN_PHASE_SHIFT),
	list("shadekin_dark_respite", "Dark respite", ABILITY_ID_SHADEKIN_DARK_RESPITE),
	list("shadekin_regenerate_other", "Regenerate other", ABILITY_ID_SHADEKIN_REGENERATE_OTHER),
	list("shadekin_dark_maw", "Dark maw", ABILITY_ID_SHADEKIN_DARK_MAW),
	list("shadekin_dark_tunneling", "Dark tunneling", ABILITY_ID_SHADEKIN_DARK_TUNNELING),
	list("robot_toggle_lights", "Toggle lights", ABILITY_ID_ROBOT_TOGGLE_LIGHTS),
	list("robot_sensor_mode", "Toggle sensor augmentation", ABILITY_ID_ROBOT_SENSOR_MODE),
	list("robot_toggle_vtec", "Toggle VTEC", ABILITY_ID_ROBOT_TOGGLE_VTEC),
	list("robot_toggle_module_1", "Module 1", ABILITY_ID_ROBOT_TOGGLE_MODULE_1),
	list("robot_toggle_module_2", "Module 2", ABILITY_ID_ROBOT_TOGGLE_MODULE_2),
	list("robot_toggle_module_3", "Module 3", ABILITY_ID_ROBOT_TOGGLE_MODULE_3),
	// A mob's own powers and settings (menu(button =, bind = "ability_<op key>")): the id and the op key are the op's key, one row for every type
	// with an op of that key (several mobs' "berserk").
	list("auto_attack", "Auto Attack (4)", "auto_attack"),
	list("expand_blob_power", "Expand/Attack Blob (4)", "expand_blob_power"),
	list("auto_node", "Auto Node Blob (100)", "auto_node"),
	list("create_node", "Create Node Blob (100)", "create_node"),
	list("auto_factory", "Auto Factory Blob (60)", "auto_factory"),
	list("create_factory", "Create Factory Blob (60)", "create_factory"),
	list("auto_resource", "Auto Resource Blob (40)", "auto_resource"),
	list("create_resource", "Create Resource Blob (40)", "create_resource"),
	list("create_shield_power", "Create Shield Blob (15)", "create_shield_power"),
	list("transport_core", "Jump to Core", "transport_core"),
	list("alt_mode", "Robot Activate Held Object", "alt_mode"),
	list("bond_brain", "Assume Control", "bond_brain"),
	list("release_host", "Release Host", "release_host"),
	list("knockout_victim", "Knockout Victim", "knockout_victim"),
	list("infest_host", "Infest", "infest_host"),
	list("secrete_chemicals", "Secrete Chemicals", "secrete_chemicals"),
	list("do_strike", "Rending Strike", "do_strike"),
	list("rally_pack", "Rally Pack", "rally_pack"),
	list("do_flash", "Tail Blind", "do_flash"),
	list("medicate_host", "Produce Chemicals (50)", "medicate_host"),
	list("inject_victim", "Incapacitate Potential Host", "inject_victim"),
	list("berserk", "Berserk", "berserk"),
	list("fire_quill", "Fire Quill", "fire_quill"),
	list("toggle_defense_mode", "Toggle Defense Mode", "toggle_defense_mode"),
	list("demon_bite", "Mindbreaker Bite", "demon_bite"),
	list("blood_burst", "Blood Burst", "blood_burst"),
	list("demonic_phase_shift", "Phase Shift", "demonic_phase_shift"),
	list("blood_crawl", "Bloodcrawl", "blood_crawl"),
	list("pull_punches", "Pull Punches", "pull_punches"),
	list("combat_move", "Use Combat Move", "combat_move"),
))

/client/verb/use_ability(id as text) as null
	set name = ".use-ability"
	set hidden = TRUE
	set instant = FALSE

	// Any mob: a blob's or a ghost's own powers are abilities too. The op's requirements decide (req_self() on every one of them).
	if(!mob)
		return
	perform_op(mob, mob, id, null, ORIGIN_HOTKEY)

/// The hotkey of list slot `slot`: uses the ability that stands in that place of the Abilities tab (its refusal is told to the player). A key
/// pressed for an empty slot does nothing.
/client/verb/use_ability_slot(slot as num) as null
	set name = ".use-ability-slot"
	set hidden = TRUE
	set instant = FALSE

	mob?.use_ability_slot(slot)
