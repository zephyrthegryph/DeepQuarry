// Input layer (roadmap I1): default bindings, click tables and the router per actor.

/// Every macro the old skin.dmf "hotkeymode" and "borghotkeymode" sets defined,
/// as "profile|key|command". The default bindings must produce exactly these.
/// The intent keys kept their keys when combat mode replaced intents (I6).
/datum/unit_test/keybinding_defaults_match_old_skin
	var/static/list/old_skin_macros = list(
		"[KEYBIND_PROFILE_ROBOT]|TAB|.tab-noop",
		"[KEYBIND_PROFILE_ROBOT]|Shift|KeyDown Shift",
		"[KEYBIND_PROFILE_ROBOT]|Shift+UP|KeyUp Shift",
		"[KEYBIND_PROFILE_ROBOT]|Ctrl|KeyDown Ctrl",
		"[KEYBIND_PROFILE_ROBOT]|Ctrl+UP|KeyUp Ctrl",
		"[KEYBIND_PROFILE_ROBOT]|Alt|KeyDown Alt",
		"[KEYBIND_PROFILE_ROBOT]|Alt+UP|KeyUp Alt",
		"[KEYBIND_PROFILE_ROBOT]|NORTHEAST|.northeast",
		"[KEYBIND_PROFILE_ROBOT]|SOUTHEAST|.southeast",
		"[KEYBIND_PROFILE_ROBOT]|SOUTHWEST|.southwest",
		"[KEYBIND_PROFILE_ROBOT]|NORTHWEST|.northwest",
		"[KEYBIND_PROFILE_ROBOT]|ALT+WEST|westfaceperm",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+WEST|westface",
		"[KEYBIND_PROFILE_ROBOT]|West|KeyDown West",
		"[KEYBIND_PROFILE_ROBOT]|West+UP|KeyUp West",
		"[KEYBIND_PROFILE_ROBOT]|ALT+NORTH|northfaceperm",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+NORTH|northface",
		"[KEYBIND_PROFILE_ROBOT]|North|KeyDown North",
		"[KEYBIND_PROFILE_ROBOT]|North+UP|KeyUp North",
		"[KEYBIND_PROFILE_ROBOT]|ALT+EAST|eastfaceperm",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+EAST|eastface",
		"[KEYBIND_PROFILE_ROBOT]|East|KeyDown East",
		"[KEYBIND_PROFILE_ROBOT]|East+UP|KeyUp East",
		"[KEYBIND_PROFILE_ROBOT]|ALT+SOUTH|southfaceperm",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SOUTH|southface",
		"[KEYBIND_PROFILE_ROBOT]|South|KeyDown South",
		"[KEYBIND_PROFILE_ROBOT]|South+UP|KeyUp South",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+NORTH|shiftnorth",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+W|shiftnorth",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+SOUTH|shiftsouth",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+S|shiftsouth",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+WEST|shiftwest",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+A|shiftwest",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+EAST|shifteast",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+D|shifteast",
		"[KEYBIND_PROFILE_ROBOT]|INSERT|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|DELETE|delete-key-pressed",
		"[KEYBIND_PROFILE_ROBOT]|1|.use-ability [ABILITY_ID_ROBOT_TOGGLE_MODULE_1]",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+1|.use-ability [ABILITY_ID_ROBOT_TOGGLE_MODULE_1]",
		"[KEYBIND_PROFILE_ROBOT]|2|.use-ability [ABILITY_ID_ROBOT_TOGGLE_MODULE_2]",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+2|.use-ability [ABILITY_ID_ROBOT_TOGGLE_MODULE_2]",
		"[KEYBIND_PROFILE_ROBOT]|3|.use-ability [ABILITY_ID_ROBOT_TOGGLE_MODULE_3]",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+3|.use-ability [ABILITY_ID_ROBOT_TOGGLE_MODULE_3]",
		"[KEYBIND_PROFILE_ROBOT]|4|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+4|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|5|Me-verb",
		"[KEYBIND_PROFILE_ROBOT]|6|Subtle-verb",
		"[KEYBIND_PROFILE_ROBOT]|A|KeyDown A",
		"[KEYBIND_PROFILE_ROBOT]|A+UP|KeyUp A",
		"[KEYBIND_PROFILE_ROBOT]|D|KeyDown D",
		"[KEYBIND_PROFILE_ROBOT]|D+UP|KeyUp D",
		"[KEYBIND_PROFILE_ROBOT]|F|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+F|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|G|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+G|.combat-mode toggle",
		"[KEYBIND_PROFILE_ROBOT]|J|toggle-gun-mode",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+J|toggle-gun-mode",
		"[KEYBIND_PROFILE_ROBOT]|Q|unequip-module",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+Q|unequip-module",
		"[KEYBIND_PROFILE_ROBOT]|R|.southwest",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+R|.southwest",
		"[KEYBIND_PROFILE_ROBOT]|S|KeyDown S",
		"[KEYBIND_PROFILE_ROBOT]|S+UP|KeyUp S",
		"[KEYBIND_PROFILE_ROBOT]|T|Say-verb",
		"[KEYBIND_PROFILE_ROBOT]|W|KeyDown W",
		"[KEYBIND_PROFILE_ROBOT]|W+UP|KeyUp W",
		"[KEYBIND_PROFILE_ROBOT]|Y|Whisper-verb",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+Y|Whisper-verb",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+Z|Use-Held-Module",
		"[KEYBIND_PROFILE_ROBOT]|U|Rest",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD1|body-r-leg",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD2|body-groin",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD3|body-l-leg",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD4|body-r-arm",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD5|body-chest",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD6|body-l-arm",
		"[KEYBIND_PROFILE_ROBOT]|NUMPAD8|body-toggle-head",
		"[KEYBIND_PROFILE_ROBOT]|F1|request-help",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+F1+REP|.options",
		"[KEYBIND_PROFILE_ROBOT]|F2|.ooc-input",
		"[KEYBIND_PROFILE_ROBOT]|F3|Say-verb",
		"[KEYBIND_PROFILE_ROBOT]|F4|Me-verb",
		"[KEYBIND_PROFILE_ROBOT]|F5|asay",
		"[KEYBIND_PROFILE_ROBOT]|F6|Player-Panel-New",
		"[KEYBIND_PROFILE_ROBOT]|F7|Admin-PM",
		"[KEYBIND_PROFILE_ROBOT]|F8|Invisimin",
		"[KEYBIND_PROFILE_ROBOT]|F9|msay",
		"[KEYBIND_PROFILE_ROBOT]|F10|esay",
		"[KEYBIND_PROFILE_ROBOT]|F11|mentorsay",
		"[KEYBIND_PROFILE_ROBOT]|F12|F12",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+ADD|planeup",
		"[KEYBIND_PROFILE_ROBOT]|CTRL+SHIFT+SUBTRACT|planedown",
		"[KEYBIND_PROFILE_DEFAULT]|TAB|.tab-noop",
		"[KEYBIND_PROFILE_DEFAULT]|Shift|KeyDown Shift",
		"[KEYBIND_PROFILE_DEFAULT]|Shift+UP|KeyUp Shift",
		"[KEYBIND_PROFILE_DEFAULT]|Ctrl|KeyDown Ctrl",
		"[KEYBIND_PROFILE_DEFAULT]|Ctrl+UP|KeyUp Ctrl",
		"[KEYBIND_PROFILE_DEFAULT]|Alt|KeyDown Alt",
		"[KEYBIND_PROFILE_DEFAULT]|Alt+UP|KeyUp Alt",
		"[KEYBIND_PROFILE_DEFAULT]|NORTHEAST|.northeast",
		"[KEYBIND_PROFILE_DEFAULT]|SOUTHEAST|.southeast",
		"[KEYBIND_PROFILE_DEFAULT]|SOUTHWEST|.southwest",
		"[KEYBIND_PROFILE_DEFAULT]|NORTHWEST|.northwest",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+WEST|westfaceperm",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+WEST|westface",
		"[KEYBIND_PROFILE_DEFAULT]|West|KeyDown West",
		"[KEYBIND_PROFILE_DEFAULT]|West+UP|KeyUp West",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+NORTH|northfaceperm",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+NORTH|northface",
		"[KEYBIND_PROFILE_DEFAULT]|North|KeyDown North",
		"[KEYBIND_PROFILE_DEFAULT]|North+UP|KeyUp North",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+EAST|eastfaceperm",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+EAST|eastface",
		"[KEYBIND_PROFILE_DEFAULT]|East|KeyDown East",
		"[KEYBIND_PROFILE_DEFAULT]|East+UP|KeyUp East",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+SOUTH|southfaceperm",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SOUTH|southface",
		"[KEYBIND_PROFILE_DEFAULT]|South|KeyDown South",
		"[KEYBIND_PROFILE_DEFAULT]|South+UP|KeyUp South",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+NORTH|shiftnorth",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+W|shiftnorth",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+SOUTH|shiftsouth",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+S|shiftsouth",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+WEST|shiftwest",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+A|shiftwest",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+EAST|shifteast",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+D|shifteast",
		"[KEYBIND_PROFILE_DEFAULT]|INSERT|.combat-mode toggle",
		"[KEYBIND_PROFILE_DEFAULT]|DELETE|delete-key-pressed",
		"[KEYBIND_PROFILE_DEFAULT]|1|.combat-mode off",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+1|.combat-mode off",
		"[KEYBIND_PROFILE_DEFAULT]|2|.attack-variant disarm",
		"[KEYBIND_PROFILE_DEFAULT]|2+UP|.attack-variant-release disarm", // New in I6: the Disarm key is held.
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+2|.attack-variant disarm",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+2+UP|.attack-variant-release disarm",
		"[KEYBIND_PROFILE_DEFAULT]|3|.attack-variant grab",
		"[KEYBIND_PROFILE_DEFAULT]|3+UP|.attack-variant-release grab", // New in I6: the Grab key is held.
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+3|.attack-variant grab",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+3+UP|.attack-variant-release grab",
		"[KEYBIND_PROFILE_DEFAULT]|4|.combat-mode on",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+4|.combat-mode on",
		"[KEYBIND_PROFILE_DEFAULT]|5|Me-verb",
		"[KEYBIND_PROFILE_DEFAULT]|6|Subtle-verb",
		"[KEYBIND_PROFILE_DEFAULT]|A|KeyDown A",
		"[KEYBIND_PROFILE_DEFAULT]|A+UP|KeyUp A",
		"[KEYBIND_PROFILE_DEFAULT]|D|KeyDown D",
		"[KEYBIND_PROFILE_DEFAULT]|D+UP|KeyUp D",
		"[KEYBIND_PROFILE_DEFAULT]|E|select-right-hand",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+E|select-right-hand",
		"[KEYBIND_PROFILE_DEFAULT]|F|.combat-mode toggle",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+F|.combat-mode toggle",
		"[KEYBIND_PROFILE_DEFAULT]|G|.combat-mode toggle",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+G|.combat-mode toggle",
		"[KEYBIND_PROFILE_DEFAULT]|H|holster",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+H|holster",
		"[KEYBIND_PROFILE_DEFAULT]|J|toggle-gun-mode",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+J|toggle-gun-mode",
		"[KEYBIND_PROFILE_DEFAULT]|Q|select-left-hand",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+Q|select-left-hand",
		"[KEYBIND_PROFILE_DEFAULT]|R|.southwest",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+R|.southwest",
		"[KEYBIND_PROFILE_DEFAULT]|S|KeyDown S",
		"[KEYBIND_PROFILE_DEFAULT]|S+UP|KeyUp S",
		"[KEYBIND_PROFILE_DEFAULT]|T|Say-verb",
		"[KEYBIND_PROFILE_DEFAULT]|W|KeyDown W",
		"[KEYBIND_PROFILE_DEFAULT]|W+UP|KeyUp W",
		"[KEYBIND_PROFILE_DEFAULT]|Y|Whisper-verb",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+Y|Whisper-verb",
		"[KEYBIND_PROFILE_DEFAULT]|U|Rest",
		"[KEYBIND_PROFILE_DEFAULT]|B|Resist",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD1|body-r-leg",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD2|body-groin",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD3|body-l-leg",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD4|body-r-arm",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD5|body-chest",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD6|body-l-arm",
		"[KEYBIND_PROFILE_DEFAULT]|NUMPAD8|body-toggle-head",
		"[KEYBIND_PROFILE_DEFAULT]|F1|request-help",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+F1+REP|.options",
		"[KEYBIND_PROFILE_DEFAULT]|F2|.ooc-input",
		"[KEYBIND_PROFILE_DEFAULT]|F3|Say-verb",
		"[KEYBIND_PROFILE_DEFAULT]|F4|Me-verb",
		"[KEYBIND_PROFILE_DEFAULT]|F5|asay",
		"[KEYBIND_PROFILE_DEFAULT]|F6|Player-Panel-New",
		"[KEYBIND_PROFILE_DEFAULT]|F7|Admin-PM",
		"[KEYBIND_PROFILE_DEFAULT]|F8|Invisimin",
		"[KEYBIND_PROFILE_DEFAULT]|F9|msay",
		"[KEYBIND_PROFILE_DEFAULT]|F10|esay",
		"[KEYBIND_PROFILE_DEFAULT]|F11|mentorsay",
		"[KEYBIND_PROFILE_DEFAULT]|F12|F12",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+ADD|planeup",
		"[KEYBIND_PROFILE_DEFAULT]|CTRL+SHIFT+SUBTRACT|planedown",
		// The ability slot keys (the Abilities tab, code/content/abilities/): the plain digits are taken, so ALT+digit.
		"[KEYBIND_PROFILE_DEFAULT]|ALT+1|.use-ability-slot 1",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+2|.use-ability-slot 2",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+3|.use-ability-slot 3",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+4|.use-ability-slot 4",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+5|.use-ability-slot 5",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+6|.use-ability-slot 6",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+7|.use-ability-slot 7",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+8|.use-ability-slot 8",
		"[KEYBIND_PROFILE_DEFAULT]|ALT+9|.use-ability-slot 9",
		"[KEYBIND_PROFILE_ROBOT]|ALT+1|.use-ability-slot 1",
		"[KEYBIND_PROFILE_ROBOT]|ALT+2|.use-ability-slot 2",
		"[KEYBIND_PROFILE_ROBOT]|ALT+3|.use-ability-slot 3",
		"[KEYBIND_PROFILE_ROBOT]|ALT+4|.use-ability-slot 4",
		"[KEYBIND_PROFILE_ROBOT]|ALT+5|.use-ability-slot 5",
		"[KEYBIND_PROFILE_ROBOT]|ALT+6|.use-ability-slot 6",
		"[KEYBIND_PROFILE_ROBOT]|ALT+7|.use-ability-slot 7",
		"[KEYBIND_PROFILE_ROBOT]|ALT+8|.use-ability-slot 8",
		"[KEYBIND_PROFILE_ROBOT]|ALT+9|.use-ability-slot 9",
		// Escape (new, not in the old skin): cancels a mode, else opens the escape menu (code/content/client/escape_menu.dm).
		"[KEYBIND_PROFILE_DEFAULT]|ESCAPE|.escape-menu",
		"[KEYBIND_PROFILE_ROBOT]|ESCAPE|.escape-menu",
	)

/datum/unit_test/keybinding_defaults_match_old_skin/Run()
	var/list/actual = list()
	for(var/profile in KEYBIND_PROFILES)
		for(var/list/macro as anything in keybinding_macros(profile, null))
			var/entry = "[profile]|[macro[1]]|[macro[2]]"
			TEST_ASSERT(!(entry in actual), "duplicate default macro [entry]")
			actual += entry
	for(var/entry in old_skin_macros)
		TEST_ASSERT(entry in actual, "the old skin macro [entry] has no default binding")
	for(var/entry in actual)
		TEST_ASSERT(entry in old_skin_macros, "default binding [entry] was not in the old skin")
	TEST_ASSERT_EQUAL(length(actual), length(old_skin_macros), "default macro count should match the old skin")

/datum/unit_test/pixel_shift_redraw/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.look_effect_tail_offsets(0, 0, null)
	H.shiftnorth()
	H.shifteast()
	H.look_effect_tail_offsets(-3, 2, null)
	H.look_effect_tail_offsets(-3, 2, null)
	TEST_ASSERT_EQUAL(H.pixel_x, -2, "a redraw preserves horizontal shift once")
	TEST_ASSERT_EQUAL(H.pixel_y, 3, "a redraw preserves vertical shift once")

/// Player overrides replace a binding's keys in one profile only, and an empty list unbinds.
/datum/unit_test/keybinding_overrides

/datum/unit_test/keybinding_overrides/Run()
	var/datum/keybinding/say = GLOB.keybindings["say"]
	var/list/overrides = sanitize_keybinding_overrides(list(
		KEYBIND_PROFILE_DEFAULT = list("say" = list("k", "ctrl+k", "bad key!", "K"), "no_such_binding" = list("L")),
		"no_such_profile" = list("say" = list("M")),
	))
	TEST_ASSERT_EQUAL(jointext(keybinding_keys(say, KEYBIND_PROFILE_DEFAULT, overrides), ","), "K,CTRL+K", "overrides are sanitised, uppercased and deduplicated")
	TEST_ASSERT_EQUAL(jointext(keybinding_keys(say, KEYBIND_PROFILE_ROBOT, overrides), ","), "T,F3", "an override in one profile leaves the other on its defaults")
	TEST_ASSERT(!("no_such_profile" in overrides), "unknown profiles are dropped")
	var/list/default_overrides = overrides[KEYBIND_PROFILE_DEFAULT]
	TEST_ASSERT(!("no_such_binding" in default_overrides), "unknown binding ids are dropped")
	overrides = list(KEYBIND_PROFILE_DEFAULT = list("say" = list()))
	TEST_ASSERT_EQUAL(length(keybinding_keys(say, KEYBIND_PROFILE_DEFAULT, overrides)), 0, "an empty override unbinds")
	TEST_ASSERT(!keybinding_profile_uses_hover(KEYBIND_PROFILE_DEFAULT, null), "no default binding needs hover tracking")
	overrides = list(KEYBIND_PROFILE_DEFAULT = list("category_[INTERACTION_CAT_TOGGLE]" = list("V")))
	TEST_ASSERT(keybinding_profile_uses_hover(KEYBIND_PROFILE_DEFAULT, overrides), "a bound category key turns hover tracking on")
	TEST_ASSERT_NULL(sanitize_keybind_key("W+UP"), "release macros are generated, not bound")

/// What a click produces with an adapter's click table: "use", "none", or the mob proc the old ladder called.
/datum/unit_test/proc/click_result(datum/input_adapter/adapter, params as text, right_click_binding as text) as text
	var/action = GLOB.input_router.classify(params2list(params), TYPE_TABLE_GET(adapter, adapter_click_table), right_click_binding)
	if(action == INPUT_ACTION_USE)
		return "use"
	return adapter.handler_for(action) || "none"

/// Checks rows of list(params, right-click binding, expected result) against an adapter.
/datum/unit_test/proc/check_click_rows(datum/input_adapter/adapter, list/rows /*: list(list(text)) */) as null
	for(var/list/row as anything in rows)
		var/result = click_result(adapter, row[1], row[2])
		TEST_ASSERT_EQUAL(result, row[3], "[adapter.name] click '[row[1]]' with right-click bound to [row[2]]")

/// The standard table maps each modifier combination to the proc the old
/// ladders in click.dm, observer.dm and cyborg.dm called.
/datum/unit_test/input_standard_click_table

/datum/unit_test/input_standard_click_table/Run()
	var/list/rows = list(
		list("left=1", INPUT_ACTION_NONE, "use"),
		list("left=1;shift=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_inspect)),
		list("right=1;shift=1", INPUT_ACTION_ALTERNATE, TYPE_PROC_REF(/mob, action_inspect)),
		list("middle=1;shift=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_point)),
		list("middle=1;shift=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_point)),
		list("left=1;shift=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_quick)),
		list("left=1;shift=1;ctrl=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_quick)),
		list("left=1;shift=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_loot)),
		list("middle=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_tag)),
		list("middle=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_swap_hands)),
		list("middle=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_swap_hands)),
		list("right=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_alternate_secondary)),
		list("left=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_alternate)),
		list("left=1;alt=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_alternate)),
		list("left=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_pull)),
		list("xbutton1=1", INPUT_ACTION_NONE, "none"),
		list("xbutton2=1;shift=1", INPUT_ACTION_NONE, "none"),
		// A plain right click follows the player's binding: nothing (the default, since the popup went) or the Alternate action.
		list("right=1", INPUT_ACTION_NONE, "none"),
		list("right=1", INPUT_ACTION_ALTERNATE, TYPE_PROC_REF(/mob, action_alternate)),
		list("right=1;ctrl=1", INPUT_ACTION_ALTERNATE, TYPE_PROC_REF(/mob, action_pull)),
	)
	for(var/adapter_type in list(/datum/input_adapter/hands, /datum/input_adapter/ghost, /datum/input_adapter/robot))
		check_click_rows(GLOB.input_adapters[adapter_type], rows)

/// The AI's table reproduces the old AI ladder in ai.dm, which read fewer modifiers.
/datum/unit_test/input_ai_click_table

/datum/unit_test/input_ai_click_table/Run()
	check_click_rows(INPUT_ADAPTER(ai), list(
		list("left=1", INPUT_ACTION_NONE, "use"),
		list("left=1;shift=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_quick)),
		list("middle=1;shift=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_swap_hands)),
		list("middle=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_swap_hands)),
		list("left=1;shift=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_inspect)),
		list("left=1;shift=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_inspect)),
		list("right=1;alt=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_alternate)),
		list("left=1;alt=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_alternate)),
		list("left=1;ctrl=1", INPUT_ACTION_NONE, TYPE_PROC_REF(/mob, action_pull)),
		list("xbutton1=1", INPUT_ACTION_NONE, "use"),
		list("right=1", INPUT_ACTION_ALTERNATE, TYPE_PROC_REF(/mob, action_alternate)),
	))

/// Records which actor-kind interaction the router reached (named after the handler it replaced).
/obj/fixture_input_probe
	var/last_handler //: text|null
	var/mob/last_user

/obj/fixture_input_probe/proc/note(handler as text, mob/user) as null
	last_handler = handler
	rel_set(src, nameof(last_user), user)

/// Each kind of Use the router can reach, declared as ops that record which one ran.
CAPABILITIES(/obj/fixture_input_probe)
	op("probe_hand", hand(), ungated(), then(PROC_REF(probe_hand)))
	op("probe_ghost", observer(), then(PROC_REF(probe_ghost)))
	op("probe_remote", remote(), then(PROC_REF(probe_ai)))
	op("probe_tk", tk(), then(PROC_REF(probe_tk)))
	op("probe_alt", inputs(hand(), remote(), observer()), gesture(GESTURE_ALT), then(PROC_REF(probe_alt)))
	op("probe_drag", item(/obj/item), gesture(GESTURE_DRAG), then(PROC_REF(probe_drag)))
	ref_one(nameof(last_user))

/obj/fixture_input_probe/proc/probe_hand(datum/act/op/A) as num
	note("attack_hand", A.actor)
	return OP_OK

/obj/fixture_input_probe/proc/probe_ghost(datum/act/op/A) as num
	note("attack_ghost", A.actor)
	return OP_OK

/obj/fixture_input_probe/proc/probe_ai(datum/act/op/A) as num
	note("attack_ai", A.actor)
	return OP_OK

/obj/fixture_input_probe/proc/probe_tk(datum/act/op/A) as num
	note("attack_tk", A.actor)
	return OP_OK

/obj/fixture_input_probe/proc/probe_alt(datum/act/op/A) as num
	note("click_alt", A.actor)
	return OP_OK

/obj/fixture_input_probe/proc/probe_drag(datum/act/op/A) as num
	note("drag", A.actor)
	return OP_OK

/obj/item/fixture_input_probe_item
	var/mob/self_used_by

CAPABILITIES(/obj/item/fixture_input_probe_item)
	op("probe_self", in_hand(), then(PROC_REF(probe_self)))
	ref_one(nameof(self_used_by))

/obj/item/fixture_input_probe_item/proc/probe_self(datum/act/op/A) as num
	rel_set(src, nameof(self_used_by), A.actor)
	return OP_OK

/// Clicks through the router as a mob; returns the handler the probe saw for that mob.
/datum/unit_test/proc/route(mob/user, obj/fixture_input_probe/probe, params as text) as text
	probe.last_handler = null
	rel_clear(probe, nameof(probe.last_user))
	STATE_SET(user, cooldowns, next_click, 0)
	input_submit(new /datum/input_event/click(user, probe, null, null, params))
	return probe.last_user == user ? probe.last_handler : null

/// Each mob kind gets its adapter, and Use and Alternate reach today's handlers.
/datum/unit_test/input_router_per_actor

/datum/unit_test/input_router_per_actor/Run()
	var/turf/T = test_floor()
	var/obj/fixture_input_probe/probe = allocate(/obj/fixture_input_probe, T)

	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT_EQUAL(H.input_adapter(), INPUT_ADAPTER(hands), "humans use the hands adapter")
	TEST_ASSERT_EQUAL(H.keybind_profile(), KEYBIND_PROFILE_DEFAULT, "humans get the default keybinding profile")
	TEST_ASSERT_EQUAL(route(H, probe, "left=1"), "attack_hand", "a human's Use with an empty hand reaches attack_hand")
	TEST_ASSERT_EQUAL(route(H, probe, "left=1;alt=1"), "click_alt", "a human's Alternate reaches click_alt")

	var/mob/living/silicon/robot/R = allocate(/mob/living/silicon/robot, T)
	TEST_ASSERT_EQUAL(R.input_adapter(), INPUT_ADAPTER(robot), "cyborgs use the robot adapter")
	TEST_ASSERT_EQUAL(R.keybind_profile(), KEYBIND_PROFILE_ROBOT, "cyborgs get the robot keybinding profile")
	TEST_ASSERT(route(R, probe, "left=1") in list("attack_hand", "attack_ai"), "a cyborg's Use with no module reaches the hand op or the remote op its interface provides")
	TEST_ASSERT_EQUAL(route(R, probe, "left=1;alt=1"), "click_alt", "a cyborg's Alternate reaches click_alt")

	var/mob/observer/dead/ghost = allocate(/mob/observer/dead, T)
	TEST_ASSERT_EQUAL(ghost.input_adapter(), INPUT_ADAPTER(ghost), "ghosts use the ghost adapter")
	TEST_ASSERT_EQUAL(route(ghost, probe, "left=1"), "attack_ghost", "a ghost's Use reaches attack_ghost")
	TEST_ASSERT_EQUAL(route(ghost, probe, "left=1;alt=1"), "click_alt", "a ghost's Alternate reaches click_alt")

	// safety = TRUE: without a brain an AI's Initialize() spawns an empty core and qdels itself.
	var/mob/living/silicon/ai/AI = allocate(/mob/living/silicon/ai, T, null, null, null, TRUE)
	AI.forceMove(T) // a new AI starts in nullspace, where it sees nothing
	TEST_ASSERT_EQUAL(AI.input_adapter(), INPUT_ADAPTER(ai), "the AI uses the AI adapter")
	TEST_ASSERT_EQUAL(route(AI, probe, "left=1"), "attack_ai", "the AI's Use reaches attack_ai")
	TEST_ASSERT_EQUAL(route(AI, probe, "left=1;alt=1"), "click_alt", "the AI's Alternate reaches click_alt")
	AI.control_disabled = TRUE
	TEST_ASSERT_NULL(route(AI, probe, "left=1"), "an AI with control disabled does nothing")

/// Telekinesis, Self-use and Drag.
/datum/unit_test/input_router_capabilities

/datum/unit_test/input_router_capabilities/Run()
	var/turf/T = test_floor()
	var/obj/fixture_input_probe/probe = allocate(/obj/fixture_input_probe, T)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)

	var/turf/away = locate(T.x + 3, T.y, T.z)
	TEST_ASSERT_NOTNULL(away, "a turf three tiles away")
	var/obj/fixture_input_probe/far = allocate(/obj/fixture_input_probe, away)
	H.add_mutation(TK)
	TEST_ASSERT_EQUAL(route(H, far, "left=1"), "attack_tk", "a telekinetic actor's Use on what no hand reaches runs the tk op")
	H.remove_mutation(TK)

	var/obj/item/fixture_input_probe_item/item = allocate(/obj/item/fixture_input_probe_item, T)
	TEST_ASSERT(H.put_in_active_hand(item), "the human should hold the probe item")
	STATE_SET(H, cooldowns, next_click, 0)
	input_submit(new /datum/input_event/click(H, item, null, null, "left=1"))
	TEST_ASSERT_EQUAL(item.self_used_by, H, "clicking the held item is Self-use, which runs attack_self")

	H.drop_from_inventory(item, T)
	probe.last_handler = null
	GLOB.input_router.route_drag(H, item, probe)
	TEST_ASSERT_EQUAL(probe.last_handler, "drag", "dragging onto an atom runs its drag op")

/// apply_keybindings() creates each macro by naming it as winset()'s control with a parent: the null-control
/// "id.parent=" form only edits controls that exist, so it never made the macros and every key beeped.
/datum/unit_test/keybinding_winset_creates_macros

/datum/unit_test/keybinding_winset_creates_macros/Run()
	var/list/macros = keybinding_macros(KEYBIND_PROFILE_DEFAULT, null)
	TEST_ASSERT(length(macros) > 50, "the default profile has its macros")
	var/list/skin = CACHED(keybinding_skin, KEYBIND_PROFILE_DEFAULT)
	var/list/prepared = skin["calls"]
	TEST_ASSERT_EQUAL(json_encode(prepared), json_encode(keybinding_winset_calls(macros, 0)), "the prepared first login preserves the exact ordered controls and commands")
	TEST_ASSERT_EQUAL(skin["hover"], keybinding_profile_uses_hover(KEYBIND_PROFILE_DEFAULT, null), "the prepared profile preserves hover tracking")
	var/list/calls = keybinding_winset_calls(macros, length(macros) + 2)
	TEST_ASSERT_EQUAL(length(calls), length(macros) + 3, "two detaches, one call per macro and the window settings")
	var/list/created = list()
	var/list/detached = list()
	var/list/window
	for(var/list/call_args as anything in calls)
		var/list/params = params2list(call_args[2])
		if(isnull(call_args[1]))
			window = params
			continue
		TEST_ASSERT(findtext(call_args[1], KEYBIND_MACRO_PREFIX) == 1, "macro call [call_args[1]] names its own element")
		TEST_ASSERT(!findtext(call_args[2], "[call_args[1]]."), "macro call [call_args[1]] sets its own params, not dotted ones")
		if(params["parent"] == "none")
			detached += call_args[1]
			continue
		TEST_ASSERT_EQUAL(params["parent"], KEYBIND_MACRO_SET, "[call_args[1]] goes into the skin's macro set")
		created["[params["name"]]"] = params["command"]
	TEST_ASSERT_EQUAL(jointext(detached, ","), "[KEYBIND_MACRO_PREFIX][length(macros) + 1],[KEYBIND_MACRO_PREFIX][length(macros) + 2]", "elements past the new count are detached")
	TEST_ASSERT_EQUAL(created["W"], "KeyDown W", "W moves")
	TEST_ASSERT_EQUAL(created["W+UP"], "KeyUp W", "releasing W stops")
	TEST_ASSERT_EQUAL(created["Q"], "select-left-hand", "Q selects the left hand")
	TEST_ASSERT_NULL(created["X"], "X no longer swaps hands")
	TEST_ASSERT_NULL(created["Z"], "Z no longer uses the held item")
	TEST_ASSERT_EQUAL(created["T"], "Say-verb", "T says")
	TEST_ASSERT_EQUAL(length(created), length(macros), "every macro is created")
	TEST_ASSERT_NOTNULL(window, "the window settings are written")
	TEST_ASSERT_EQUAL(window["mainwindow.macro"], KEYBIND_MACRO_SET, "the main window uses the macro set")
	TEST_ASSERT_EQUAL(window["mapwindow.map.focus"], "true", "the map takes keyboard focus")

/// `set hidden` is not readable at runtime (procpath.hidden is null), so the panel lists a verb by its category: the
/// verbs kept off the panel and run by name (the Menu page, hotkeys, UI buttons) carry no category, and a categorised verb is listed.
/datum/unit_test/hidden_categorised_verb_not_listed

/datum/proc/test_listed_verb() as null
	set name = "Test Listed"
	set category = VERB_CAT_OOC_DEBUG

/datum/proc/test_hidden_verb() as null
	set name = "Test Hidden"
	set hidden = TRUE

/datum/unit_test/hidden_categorised_verb_not_listed/Run()
	TEST_ASSERT(verb_panel_listed(/datum/proc/test_listed_verb), "a categorised verb is listed")
	TEST_ASSERT(!verb_panel_listed(/datum/proc/test_hidden_verb), "a hidden verb is not listed")
	// Verbs earlier cleanups hid; the Menu page and hotkeys run them by name.
	var/list/hidden_by_cleanup = list(
		/client/verb/character_setup, /client/verb/game_options, /client/verb/open_keybindings, /client/verb/open_station_wiki,
		/client/verb/show_active_playtime, /client/verb/requesthelp,
		/mob/verb/me_verb_subtle_custom, /mob/verb/psay, /mob/verb/pme, /mob/living/verb/player_narrate,
		/client/verb/toggle_fullscreen, /client/verb/adminhelp,
		/client/verb/who, /client/verb/vote, /mob/verb/check_round_info, /mob/verb/abandon_mob, /mob/verb/observe, /mob/verb/cancel_camera,
		/client/verb/set_incorporeal_speed, /client/verb/ooc, /client/verb/looc,
	)
	for(var/path in hidden_by_cleanup)
		TEST_ASSERT(!verb_panel_listed(path), "[path] must not be listed in the verb panel")

/// The BYOND client commands that are built in (no verb of ours behind them).
GLOBAL_LIST_INIT(builtin_client_commands, list(".northeast", ".northwest", ".southeast", ".southwest", ".options", ".screenshot", ".reconnect", ".quit", ".winset", ".output", ".configure"))

/// Every verb (and proc granted as a verb: it carries a category) a client or a mob type declares, by path. text2path() cannot name a `verb` or `proc` branch, so each type that declares verbs is listed here; a type missing from it makes the test report a dead command it should not, which is the cue to add it.
/datum/unit_test/proc/command_verb_paths() as /list
	return typesof(/client/verb) + typesof(/client/proc) \
		+ typesof(/mob/verb) + typesof(/mob/proc) \
		+ typesof(/mob/living/verb) + typesof(/mob/living/proc) \
		+ typesof(/mob/living/carbon/brain/verb) + typesof(/mob/living/carbon/brain/caught_soul/verb) \
		+ typesof(/mob/living/carbon/human/verb) + typesof(/mob/living/carbon/human/proc) \
		+ typesof(/mob/living/silicon/proc) + typesof(/mob/living/silicon/robot/verb) \
		+ typesof(/mob/living/silicon/ai/verb) + typesof(/mob/living/silicon/ai/proc) \
		+ typesof(/mob/living/simple_mob/proc) \
		+ typesof(/mob/observer/dead/verb)

/// Every verb name a command can reach, normalized the way BYOND matches a typed command (lowercase, spaces as hyphens), and the admin verbs.
/datum/unit_test/proc/command_verb_names() as /list
	var/list/names = list()
	for(var/verb_path in command_verb_paths())
		var/procpath/P = verb_path
		if(!istext(P.name) || !length(P.name))
			continue
		names[normalize_command(P.name)] = TRUE
	for(var/admin_verb in SSadmin_verbs.admin_verbs_by_type)
		var/datum/admin_verb/singleton = SSadmin_verbs.admin_verbs_by_type[admin_verb]
		names[normalize_command(singleton.name)] = TRUE
	return names

/proc/normalize_command(name as text) as text
	return replacetext(lowertext(name), " ", "-")

/// Whether `command` (a verb name and its arguments, as a key, macro or button sends it) names a verb that exists or a BYOND built-in; null when it does, else the reason.
/datum/unit_test/proc/command_problem(command as text, list/names /*: list(text) */) as text
	if(!istext(command) || !length(command))
		return null
	var/list/words = splittext(command, " ")
	var/head = words[1]
	if(head in GLOB.builtin_client_commands)
		return null
	if(head == ".winset" || head == ".output")
		return null
	if(!names[normalize_command(head)])
		return "names [head], which is not a verb"
	return null

/// Every command a default keybinding sends (key down and key up), and every command the stat panel menu sends, names a verb that exists. The Z key once named a verb that had been removed, and silently did nothing.
/datum/unit_test/keybinding_commands_resolve

/datum/unit_test/keybinding_commands_resolve/Run()
	var/list/names = command_verb_names()
	TEST_ASSERT(length(names) > 100, "the verb table was built ([length(names)] names)")
	var/list/failures = list()
	for(var/list/row as anything in keybinding_definitions())
		for(var/index in 4 to 5)
			var/problem = command_problem(row[index], names)
			if(problem)
				failures += "the [row[1]] binding's [index == 4 ? "command" : "release command"] [problem]"
	var/menu_text = file2text("tgui/packages/tgui-panel/statpanel/menu.ts")
	TEST_ASSERT(menu_text, "the stat panel menu source is readable")
	var/list/commands = list()
	var/pos = findtext(menu_text, "command: '")
	while(pos)
		var/start = pos + length("command: '")
		var/stop = findtext(menu_text, "'", start)
		commands += copytext(menu_text, start, stop)
		pos = findtext(menu_text, "command: '", stop)
	TEST_ASSERT(length(commands) > 10, "the stat panel menu commands were read ([length(commands)])")
	for(var/command in commands)
		var/problem = command_problem(command, names)
		if(problem)
			failures += "the stat panel menu command [command] [problem]"
	TEST_ASSERT(!length(failures), "dead commands: [jointext(failures, "; ")]")

/// Every speech hotkey (the say popup is gone) is a binding whose command focuses the chat input row in its channel, and every channel the
/// row offers is one a hotkey can open.
/datum/unit_test/speech_hotkeys_focus_chat_input

/datum/unit_test/speech_hotkeys_focus_chat_input/Run()
	var/list/expected = list(
		"say" = "Say-verb",
		"emote" = "Me-verb",
		"subtle" = "Subtle-verb",
		"whisper" = "Whisper-verb",
		"ooc" = ".ooc-input",
		"looc" = ".looc-input",
		"radio" = ".radio-input",
	)
	var/list/rows = list()
	for(var/list/row as anything in keybinding_definitions())
		rows[row[1]] = row[4]
	for(var/id in expected)
		TEST_ASSERT_EQUAL(rows[id], expected[id], "the [id] hotkey sends its speech command")
	for(var/channel in list(SAY_CHANNEL, RADIO_CHANNEL, ME_CHANNEL, WHIS_CHANNEL, SUBTLE_CHANNEL, OOC_CHANNEL, LOOC_CHANNEL))
		TEST_ASSERT(channel in GLOB.chat_input_channels, "[channel] can be focused in the chat input row")
	TEST_ASSERT(!(ADMIN_CHANNEL in GLOB.chat_input_channels), "the admin channel is not a chat input channel")
	var/datum/preferences/test_stub/P = new()
	var/list/save = list("TGUI_SAY" = 1, "TGUI_SAY_LIGHT_MODE" = 0, "tgui_say_height" = 1, "tgui_say_width" = 360, "tgui_say_emotes" = 1, "CHAT_INLINE_INPUT" = 1, "TGUI_SAY_PREVIEW" = 1)
	save["client_fps"] = 30
	P.drop_retired_player_keys(save)
	TEST_ASSERT_EQUAL(length(save), 1, "an old save's say popup keys are dropped")
	TEST_ASSERT(save["client_fps"] == 30, "a live setting is kept")

/// The chat input row shows only the channels the speaker can use now, from the server: the lobby has OOC only; a body speaks, emotes,
/// whispers and uses LOOC; Radio needs a headset.
/datum/unit_test/chat_input_channels_follow_the_mob

/datum/unit_test/chat_input_channels_follow_the_mob/Run()
	var/mob/new_player/lobby = allocate(/mob/new_player)
	TEST_ASSERT_EQUAL(jointext(lobby.chat_input_channels(), ","), OOC_CHANNEL, "the lobby has OOC only")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/list/channels = H.chat_input_channels()
	for(var/channel in list(SAY_CHANNEL, ME_CHANNEL, WHIS_CHANNEL, SUBTLE_CHANNEL, OOC_CHANNEL, LOOC_CHANNEL))
		TEST_ASSERT(channel in channels, "a living body has [channel]")
	TEST_ASSERT_EQUAL(!!(RADIO_CHANNEL in channels), !!length(H.chat_radio_sets()), "Radio shows exactly when the body has a radio")
	for(var/channel in channels)
		TEST_ASSERT(channel in GLOB.chat_input_channels, "[channel] is a channel the row knows")

/datum/unit_test/facing_lock_switches_immediately/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	H.set_face_dir(NORTH)
	H.set_face_dir(WEST)
	TEST_ASSERT_EQUAL(H.dir, WEST, "switching a lock west turns immediately")
	H.set_dir(EAST)
	TEST_ASSERT_EQUAL(H.dir, WEST, "movement preserves a locked direction")
	H.set_face_dir(SOUTH)
	TEST_ASSERT_EQUAL(H.dir, SOUTH, "one south press replaces a west lock")
	H.set_face_dir(SOUTH)
	H.set_dir(EAST)
	TEST_ASSERT_EQUAL(H.dir, EAST, "repeating south releases the lock")
	H.set_face_dir()
	H.set_dir(WEST)
	TEST_ASSERT_EQUAL(H.dir, EAST, "Face Direction locks the current orientation")
	H.set_face_dir()
	H.set_dir(WEST)
	TEST_ASSERT_EQUAL(H.dir, WEST, "Face Direction releases the current orientation")

/datum/unit_test/manual_turn_during_movement/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	H.set_face_dir(WEST)
	H.setMoveCooldown(1 SECOND)
	var/deadline = STATE_PEEK(H, cooldowns, next_move)
	TEST_ASSERT(H.facedir(WEST), "a matching turn is accepted during movement")
	H.set_dir(EAST)
	TEST_ASSERT_EQUAL(H.dir, WEST, "a matching manual turn preserves the lock")
	H.set_anchored(TRUE)
	TEST_ASSERT(!H.facedir(SOUTH), "canface still blocks turning while anchored")
	TEST_ASSERT_EQUAL(STATE_GET(H, mob_misc, facing_dir), WEST, "rejection leaves the lock intact")
	H.set_anchored(FALSE)
	TEST_ASSERT(H.facedir(SOUTH), "a conflicting manual turn takes effect on the first press")
	TEST_ASSERT_EQUAL(H.dir, SOUTH, "the manual turn overrides the previous lock")
	TEST_ASSERT(!H.checkMoveCooldown(), "manual turning cannot enable an early step")
	TEST_ASSERT_EQUAL(STATE_PEEK(H, cooldowns, next_move), deadline, "turns preserve the active movement deadline")
	H.set_dir(EAST)
	TEST_ASSERT_EQUAL(H.dir, EAST, "the next step is free to turn")

/datum/unit_test/free_turn_in_space/Run()
	var/turf/start = test_floor()
	var/start_type = start.type
	var/turf/space/void_tile = start.ChangeTurf(/turf/space)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, void_tile)
	STATE_SET(H, mob_misc, inertia_dir, EAST)
	var/deadline = STATE_PEEK(H, cooldowns, next_move)
	var/turned = H.facedir(NORTH)
	var/new_deadline = STATE_PEEK(H, cooldowns, next_move)
	var/inertia = STATE_GET(H, mob_misc, inertia_dir)
	var/facing = H.dir
	void_tile.ChangeTurf(start_type)
	TEST_ASSERT(turned && facing == NORTH, "a free turn changes facing")
	TEST_ASSERT_EQUAL(inertia, EAST, "turning leaves momentum alone")
	TEST_ASSERT_EQUAL(new_deadline, deadline, "turning in space costs no movement time")
