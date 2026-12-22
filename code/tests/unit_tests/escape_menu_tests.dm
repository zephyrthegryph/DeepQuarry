// The Escape key and the escape menu (code/content/client/escape_menu.dm).

/// Escape cancels the mode the player is in and opens nothing; with no mode active it opens the escape menu. The key itself is a default
/// binding, rebindable like any other.
/datum/unit_test/escape_key_cancels_mode_else_opens_menu

/datum/unit_test/escape_key_cancels_mode_else_opens_menu/Run()
	var/datum/keybinding/binding = GLOB.keybindings[ESCAPE_MENU_BINDING]
	TEST_ASSERT_NOTNULL(binding, "the escape menu is a keybinding row")
	TEST_ASSERT_EQUAL(binding.command, ".escape-menu", "the row runs the escape verb")
	for(var/profile in KEYBIND_PROFILES)
		TEST_ASSERT("ESCAPE" in keybinding_keys(binding, profile, null), "Escape is the default key in the [profile] profile")
	var/list/overrides = sanitize_keybinding_overrides(list(KEYBIND_PROFILE_DEFAULT = list(ESCAPE_MENU_BINDING = list("F10"))))
	TEST_ASSERT_EQUAL(jointext(keybinding_keys(binding, KEYBIND_PROFILE_DEFAULT, overrides), ","), "F10", "a player can rebind it")

	var/had_menu = !!GLOB.escape_menu
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	TEST_ASSERT_EQUAL(H.escape_pressed(), ESCAPE_MENU_OPENED, "with nothing to cancel, Escape opens the escape menu")

	H.throw_mode_on()
	TEST_ASSERT_EQUAL(H.escape_pressed(), ESCAPE_CANCELLED, "in throw mode, Escape cancels it instead of opening the menu")
	TEST_ASSERT(!STATE_GET(H, mob_misc, in_throw_mode), "throw mode is off after Escape")

	H.toggle_gun_mode()
	TEST_ASSERT(H.aiming?.active, "gun aim mode is on")
	TEST_ASSERT_EQUAL(H.escape_pressed(), ESCAPE_CANCELLED, "in gun aim mode, Escape cancels it instead of opening the menu")
	TEST_ASSERT(!H.aiming?.active, "gun aim mode is off after Escape")

	TEST_ASSERT_EQUAL(H.escape_pressed(), ESCAPE_MENU_OPENED, "with the modes cancelled, the next Escape opens the menu")

	// The shared window object is made on the first press; one this test made goes again, so no later test sees it.
	if(!had_menu && GLOB.escape_menu)
		var/datum/escape_menu/made = GLOB.escape_menu
		rel_clear(GLOB, nameof(GLOB.escape_menu))
		qdel(made, TRUE)

/// The escape menu holds navigation and the way out of the round: every button names a verb command that exists, no setting or duplicate of the side
/// panel is in it (those are in the Game options window), and the window's sections carry every button, and only those.
/datum/unit_test/escape_menu_targets_exist

/datum/unit_test/escape_menu_targets_exist/Run()
	var/list/names = command_verb_names()
	var/list/rows = GLOB.escape_menu_targets
	TEST_ASSERT_EQUAL(jointext(escape_row_ids(rows), ","), "game_options,character_setup,hotkeys,wiki,admin_help,ghost,ooc_escape,quit_round,leave_to_lobby", "the menu holds Game options, Character setup, Hotkeys, Wiki, Admin help, Ghost, OOC Escape and (a ghost's) Quit round and (a dead mob's) Leave to lobby in that order (Resume and Disconnect are the window's own)")
	for(var/id in rows)
		var/list/row = rows[id]
		var/command = row["command"]
		var/problem = command_problem(command, names)
		TEST_ASSERT(!problem, "[id]: the command [command] [problem]")
		TEST_ASSERT(command in list("game-options", "character-setup", "keybindings", "station-wiki", "request-help", "ghost", "ooc-escape", "quit-this-round", "return-to-menu"), "[id]: [command] is navigation or a way out of the round, not a setting or a duplicate of the side panel")
	var/list/shown = list()
	for(var/list/section as anything in escape_menu_sections())
		for(var/list/button as anything in section["buttons"])
			TEST_ASSERT(rows[button["id"]], "the window's button [button["id"]] is a menu target")
			shown += button["id"]
	TEST_ASSERT_EQUAL(length(shown), length(rows), "the window shows every button once")

/// Ghost and OOC Escape are in the escape menu for a living mob (they are verbs of a living mob) and not in the menu of one that is not, and the Status
/// tab's quick row that held them is gone.
/datum/unit_test/escape_menu_ghost_and_ooc_escape

/datum/unit_test/escape_menu_ghost_and_ooc_escape/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/mob/bystander = allocate(/mob, run_loc_floor_bottom_left)
	var/list/living_ids = escape_menu_button_ids(escape_menu_sections(H))
	TEST_ASSERT("ghost" in living_ids, "a living mob's menu has Ghost")
	TEST_ASSERT("ooc_escape" in living_ids, "a living mob's menu has OOC Escape")
	TEST_ASSERT_EQUAL(living_ids[length(living_ids)], "ooc_escape", "they come last, just above Disconnect")
	TEST_ASSERT(!("quit_round" in living_ids), "a living mob's menu has no Quit round")
	var/list/other_ids = escape_menu_button_ids(escape_menu_sections(bystander))
	TEST_ASSERT(!("ghost" in other_ids), "a mob that is not living has no Ghost button")
	TEST_ASSERT(!("ooc_escape" in other_ids), "and no OOC Escape button")
	TEST_ASSERT("wiki" in other_ids, "the navigation buttons are for everyone")
	var/list/names = command_verb_names()
	TEST_ASSERT(names["ghost"], "the ghost command exists")
	TEST_ASSERT(names["ooc-escape"], "the ooc-escape command exists")
	TEST_ASSERT(!verb_panel_listed(/mob/living/verb/ghost), "Ghost is not in a verb tab: the escape menu runs it by name")
	TEST_ASSERT(!verb_panel_listed(/mob/living/proc/escapeOOC), "nor is OOC Escape")

/datum/unit_test/proc/escape_menu_button_ids(list/sections) as /list
	var/list/ids = list()
	for(var/list/section as anything in sections)
		for(var/list/button as anything in section["buttons"])
			ids += button["id"]
	return ids

/datum/unit_test/proc/escape_row_ids(list/rows) as /list
	var/list/keys = list()
	for(var/id in rows)
		keys += id
	return keys

/// Game options opens the volume mixer and the keybinding editor through its open_tool op (the escape menu no longer does).
/datum/unit_test/game_options_open_tool_names

/datum/unit_test/game_options_open_tool_names/Run()
	TEST_ASSERT(/client/proc/open_volume_panel in typesof(/client/proc), "the volume mixer opens from a client proc")
	TEST_ASSERT(/client/proc/open_keybind_editor in typesof(/client/proc), "the keybinding editor opens from a client proc")
	TEST_ASSERT(/datum/preferences/proc/ui_act_open_tool in typesof(/datum/preferences/proc), "the Game options window has its open_tool handler")
