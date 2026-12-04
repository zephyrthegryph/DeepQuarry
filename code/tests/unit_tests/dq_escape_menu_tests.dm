// The Escape key and the escape menu (code/content/client/escape_menu.dm).

/// Escape cancels the mode the player is in and opens nothing; with no mode active it opens the escape menu. The key itself is a default
/// binding, rebindable like any other.
/datum/unit_test/dq_escape_key_cancels_mode_else_opens_menu

/datum/unit_test/dq_escape_key_cancels_mode_else_opens_menu/Run()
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

/// Every escape menu button names a target that exists: a verb command a client can run, or a /client proc. The window's sections carry
/// every button, and only those.
/datum/unit_test/dq_escape_menu_targets_exist

/datum/unit_test/dq_escape_menu_targets_exist/Run()
	var/list/names = dq_command_verb_names()
	var/list/client_procs = list()
	for(var/path in typesof(/client/proc))
		client_procs["[path]"] = TRUE
	var/list/rows = GLOB.escape_menu_targets
	TEST_ASSERT(length(rows) >= 8, "the menu has its buttons ([length(rows)])")
	var/list/sections_seen = list()
	for(var/id in rows)
		var/list/row = rows[id]
		sections_seen |= row["section"]
		var/command = row["command"]
		var/proc_name = row["proc"]
		TEST_ASSERT(!!command != !!proc_name, "[id] names exactly one target")
		if(command)
			var/problem = dq_command_problem(command, names)
			TEST_ASSERT(!problem, "[id]: the command [command] [problem]")
		else
			TEST_ASSERT(client_procs["/client/proc/[proc_name]"], "[id]: /client/proc/[proc_name] exists")
	for(var/section in list("Game", "Controls", "Visual options", "Sound", "Help"))
		TEST_ASSERT(section in sections_seen, "the menu has a [section] section")
	var/list/shown = list()
	for(var/list/section as anything in escape_menu_sections())
		for(var/list/button as anything in section["buttons"])
			TEST_ASSERT(rows[button["id"]], "the window's button [button["id"]] is a menu target")
			shown += button["id"]
	TEST_ASSERT_EQUAL(length(shown), length(rows), "the window shows every button once")
