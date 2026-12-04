// The escape menu: what the Escape key opens when the player is not in a mode Escape cancels. One shared window object (like the station
// wiki); every button opens a window or runs a command that already exists (the Game Preferences window, the keybinding editor, the volume
// mixer, the stat panel's display controls, the station wiki), so no setting lives here twice. Resume closes it, Disconnect asks first.
//
// What Escape cancels first, in order (mob/proc/escape_cancel_mode()): the interaction menu, aiming at someone, gun aim mode, throw mode,
// an admin's spawn-panel placement mode. A focused tgui window or the chat input row never sends Escape to the macro at all: tgui keeps the
// key (hotkeys.ts) and closes its own popups, and the chat row hands focus back to the map (ChatInput.tsx).

GLOBAL_DATUM(escape_menu, /datum/escape_menu)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/escape_menu)

/datum/escape_menu

CAPABILITIES(/datum/escape_menu)
	interface("EscapeMenu", title = "Menu", state = nameof(GLOB.tgui_always_state))
	ui_shape(sections = list_of(row(name = schema_text(), buttons = list_of(row(id = schema_text(), label = schema_text(), icon = schema_text(), tooltip = schema_text())))), keys = list_of(schema_text()))
	op("open", ui_act("open", arg("id", schema_text(64))), then(PROC_REF(ui_act_open)))
	op("resume", ui_act("resume"), then(PROC_REF(ui_act_resume)))
	op("disconnect", ui_act("disconnect"), asks(/datum/prompt/choice, fields = list("question" = "Disconnect from the server?", "title" = "Disconnect", "choices" = list("Disconnect", "Stay"), "buttons" = TRUE, "timeout" = 0), step = "confirm"), then(PROC_REF(ui_act_disconnect)))

/**
 * The menu's buttons, in order: id -> row. A row's "command" is a verb command the client runs (as the stat panel's Menu page runs it, so
 * the verb sees its own usr); its "proc" a /client proc called on the player's client. "stay" keeps the menu open after the press (a
 * toggle); every other button closes it so the window it opens is in front. dq_escape_menu_targets_exist holds every target to a verb or
 * proc that exists.
 */
GLOBAL_LIST_INIT(escape_menu_targets, list(
	"game_options" = list("section" = "Game", "label" = "Game options", "icon" = "gear", "tooltip" = "Every game preference: chat, UI, sound, ghost and gameplay settings.", "command" = "game-options"),
	"character_setup" = list("section" = "Game", "label" = "Character setup", "icon" = "user", "tooltip" = "Your characters, their looks and loadouts.", "command" = "character-setup"),
	"keybindings" = list("section" = "Controls", "label" = "Keybindings", "icon" = "keyboard", "tooltip" = "Rebind every key, the right-click action and the ability keys.", "proc" = TYPE_PROC_REF(/client, open_keybind_editor)),
	"hotkeys" = list("section" = "Controls", "label" = "List my keys in chat", "icon" = "list", "tooltip" = "Prints your current keybindings to the chat.", "command" = "hotkeys-help", "stay" = TRUE),
	"display" = list("section" = "Visual options", "label" = "Icon size, scaling and fullscreen", "icon" = "display", "tooltip" = "Opens the side panel's Game page: icon size, scaling mode, text mode and fullscreen.", "proc" = TYPE_PROC_REF(/client, open_display_options)),
	"fit_viewport" = list("section" = "Visual options", "label" = "Fit viewport", "icon" = "expand", "tooltip" = "Fits the map's width to the viewport.", "command" = "fit-viewport", "stay" = TRUE),
	"fullscreen" = list("section" = "Visual options", "label" = "Toggle fullscreen", "icon" = "window-maximize", "tooltip" = "Borderless fullscreen on or off (also in Game options).", "command" = "toggle-fullscreen", "stay" = TRUE),
	"graphics" = list("section" = "Visual options", "label" = "FPS, UI scale and ambient occlusion", "icon" = "sliders", "tooltip" = "These are in the Game options window, under Gameplay and UI.", "command" = "game-options"),
	"volume" = list("section" = "Sound", "label" = "Volume mixer", "icon" = "volume-high", "tooltip" = "Volume of each sound channel. The sound toggles are in Game options.", "proc" = TYPE_PROC_REF(/client, open_volume_panel)),
	"wiki" = list("section" = "Help", "label" = "Station wiki", "icon" = "book", "tooltip" = "Every department's reference, guides and lore.", "command" = "station-wiki"),
	"help" = list("section" = "Help", "label" = "Request help", "icon" = "circle-question", "tooltip" = "Ask the staff or a mentor for help.", "command" = "request-help"),
))

/datum/escape_menu/ui_static_data(datum/act/eval/A)
	return list("sections" = escape_menu_sections())

/// The window's sections, in order: list(name, buttons), each button list(id, label, icon, tooltip).
/proc/escape_menu_sections()
	var/list/sections = list()
	var/list/section_index = list()
	var/list/rows = GLOB.escape_menu_targets
	for(var/id in rows)
		var/list/row = rows[id]
		var/section = row["section"]
		if(!section_index[section])
			sections += list(list("name" = section, "buttons" = list()))
			section_index[section] = length(sections)
		var/list/entry = sections[section_index[section]]
		var/list/buttons = entry["buttons"]
		buttons += list(list("id" = id, "label" = row["label"], "icon" = row["icon"], "tooltip" = row["tooltip"]))
	return sections

/// /datum/escape_menu's window data: the keys that open it, for the hint under Resume.
/datum/escape_menu/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/client/player = user?.client
	var/profile = user?.keybind_profile() || KEYBIND_PROFILE_DEFAULT
	var/datum/keybinding/binding = GLOB.keybindings[ESCAPE_MENU_BINDING]
	return list("keys" = binding ? keybinding_keys(binding, profile, player?.keybinding_overrides()) : list())

/datum/escape_menu/proc/ui_act_open(datum/act/op/A, id)
	var/mob/user = A.actor
	var/client/player = user?.client
	var/list/rows = GLOB.escape_menu_targets
	var/list/row = rows[id]
	if(!row || !player)
		log_input("Escape menu: [key_name(user)] pressed [id], refused ([row ? "no client" : "no such button"]).")
		return OP_REFUSED
	log_input("Escape menu: [key_name(user)] opened [id] ([row["command"] || row["proc"]]).")
	if(!row["stay"])
		SStgui.close_user_uis(user, src)
	if(row["command"])
		winset(player, null, list2params(list("command" = row["command"])))
	else
		call(player, row["proc"])()
	return OP_OK

/datum/escape_menu/proc/ui_act_resume(datum/act/op/A)
	log_input("Escape menu: [key_name(A.actor)] resumed.")
	SStgui.close_user_uis(A.actor, src)
	return OP_OK

/datum/escape_menu/proc/ui_act_disconnect(datum/act/op/A)
	var/mob/user = A.actor
	if(A.step_value("confirm") != "Disconnect")
		log_input("Escape menu: [key_name(user)] chose not to disconnect.")
		return FALSE
	var/client/player = user?.client
	if(!player)
		return OP_REFUSED
	log_input("Escape menu: [key_name(user)] disconnected.")
	winset(player, null, list2params(list("command" = ".quit")))
	return OP_OK

/// Opens the escape menu for `user`, or closes it when it is open. Returns ESCAPE_MENU_OPENED or ESCAPE_MENU_CLOSED.
/proc/escape_menu_toggle(mob/user)
	if(!GLOB.escape_menu)
		rel_set(GLOB, nameof(GLOB.escape_menu), new /datum/escape_menu)
	if(SStgui.get_open_ui(user, GLOB.escape_menu))
		SStgui.close_user_uis(user, GLOB.escape_menu)
		log_input("Escape: [key_name(user)] closed the escape menu.")
		return ESCAPE_MENU_CLOSED
	GLOB.escape_menu.tgui_interact(user)
	log_input("Escape: [key_name(user)] opened the escape menu[user?.client ? "" : " (no client: no window)"].")
	return ESCAPE_MENU_OPENED

/// The Escape key (the escape_menu keybinding): cancels the mode the player is in, else opens or closes the escape menu.
/client/verb/escape_key()
	set name = ".escape-menu"
	set hidden = TRUE
	mob?.escape_pressed()

/// What one Escape press does for this mob: ESCAPE_CANCELLED, ESCAPE_MENU_OPENED or ESCAPE_MENU_CLOSED.
/mob/proc/escape_pressed()
	var/cancelled = escape_cancel_mode()
	if(cancelled)
		log_input("Escape: [key_name(src)] cancelled [cancelled].")
		return ESCAPE_CANCELLED
	return escape_menu_toggle(src)

/// Leaves the first mode Escape cancels and names it, or returns null when the player is in none.
/mob/proc/escape_cancel_mode()
	var/datum/interaction_menu/menu = client?.interaction_menu
	if(menu?.visible)
		menu.hide()
		return "the interaction menu"
	if(STATE_GET(src, mob_misc, in_throw_mode))
		throw_mode_off()
		return "throw mode"
	var/datum/spawnpanel/panel = client?.click_intercept()
	if(istype(panel) && panel.escape_cancel(src))
		return "the spawn panel's placement mode"
	return null

/mob/living/escape_cancel_mode()
	var/datum/interaction_menu/menu = client?.interaction_menu
	if(menu?.visible)
		return ..()
	if(aiming?.aiming_at)
		stop_aiming()
		return "aiming"
	if(aiming?.active)
		aiming.toggle_active(FALSE)
		return "gun aim mode"
	return ..()

/// The Escape menu's display button: shows the stat panel's Game page, where the icon size, scaling, text mode and fullscreen controls are.
/client/proc/open_display_options()
	stat_panel?.send_message("show_view", list("view" = "Game"))
	log_input("Escape menu: showed [key]'s side panel Game page (display controls).")
