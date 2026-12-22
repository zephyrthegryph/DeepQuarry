// The escape menu: what the Escape key opens when the player is not in a mode Escape cancels. One shared window object. It holds
// navigation and session actions only (Resume, Game options, Character setup, Hotkeys, Wiki, Admin help, then the ways out of the round, Ghost and
// OOC Escape, and Disconnect): every game setting is in the Game options window, so nothing lives here twice. Disconnect asks first. Ghost and OOC
// Escape are verbs of a living mob, so only a living mob's menu has them; they leave the round or a belly, and the verbs keep their own rules. A ghost's
// menu has Quit round instead, the ghost verb Quit This Round (it asks first, and frees the job).
//
// What Escape cancels first, in order (mob/proc/escape_cancel_mode()): aiming at someone, gun aim mode, throw mode,
// an admin's spawn-panel placement mode. A focused tgui window or the chat input row never sends Escape to the macro at all: tgui keeps the
// key (hotkeys.ts) and closes its own popups, and the chat row hands focus back to the map (ChatInput.tsx).

GLOBAL_DATUM(escape_menu, /datum/escape_menu)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/escape_menu)

/datum/escape_menu

CAPABILITIES(/datum/escape_menu)
	interface("EscapeMenu", title = "Menu", state = nameof(GLOB.tgui_always_state))
	ui_shape(sections = list_of(row(name = schema_text(), buttons = list_of(row(id = schema_text(), label = schema_text(), icon = schema_text())))))
	op("open", ui_act("open", arg("id", schema_text(64))), then(PROC_REF(ui_act_open)))
	op("resume", ui_act("resume"), then(PROC_REF(ui_act_resume)))
	op("disconnect", ui_act("disconnect"), asks(/datum/prompt/choice, fields = list("question" = "Disconnect from the server?", "title" = "Disconnect", "choices" = list("Disconnect", "Stay"), "buttons" = TRUE, "timeout" = 0), step = "confirm"), then(PROC_REF(ui_act_disconnect)))

/**
 * The menu's buttons, in order: id -> row. A row's "command" is a verb command the client runs (as the stat panel's Menu page runs it, so
 * the verb sees its own usr). Every button closes the menu so the window it opens is in front. escape_menu_targets_exist holds every
 * target to a verb that exists.
 */
GLOBAL_LIST_INIT(escape_menu_targets, list( //: list(text = list(text = num|text)|list(text = text))
	"game_options" = list("section" = "Game", "label" = "Game options", "icon" = "gear", "command" = "game-options"),
	"character_setup" = list("section" = "Game", "label" = "Character setup", "icon" = "user", "command" = "character-setup"),
	"hotkeys" = list("section" = "Game", "label" = "Hotkeys", "icon" = "keyboard", "command" = "keybindings"),
	"wiki" = list("section" = "Help", "label" = "Wiki", "icon" = "book", "command" = "station-wiki"),
	"admin_help" = list("section" = "Help", "label" = "Admin help", "icon" = "circle-question", "command" = "request-help"),
	"ghost" = list("section" = "Session", "label" = "Ghost", "icon" = "ghost", "command" = "ghost", "living" = TRUE),
	"ooc_escape" = list("section" = "Session", "label" = "OOC Escape", "icon" = "door-open", "command" = "ooc-escape", "living" = TRUE),
	"quit_round" = list("section" = "Session", "label" = "Quit round", "icon" = "door-closed", "command" = "quit-this-round", "ghost" = TRUE),
	"leave_to_lobby" = list("section" = "Session", "label" = "Leave to lobby", "icon" = "arrow-right-from-bracket", "command" = "return-to-menu", "dead" = TRUE),
))

/datum/escape_menu/ui_static_data(datum/act/eval/A)
	return list("sections" = escape_menu_sections(A.actor))

/// Does the button `row` of GLOB.escape_menu_targets belong in `user`'s menu? A "living" button (Ghost, OOC Escape) is for a living mob only; a "ghost"
/// button (Quit round) is for a ghost only; a "dead" button (Leave to lobby) is for a dead mob, a ghost included, not one already in the lobby.
/proc/escape_menu_row_offered(list/row /*: list(text = json) */, mob/user) as num
	if(row["living"] && !isliving(user))
		return FALSE
	if(row["dead"] && (user.stat != DEAD || isnewplayer(user)))
		return FALSE // Leave to lobby is the verb Return to Menu: only the dead (a ghost is dead) can use it
	return !row["ghost"] || isobserver(user)

/// The window's sections for `user`, in order: list(name, buttons), each button list(id, label, icon). `user` null: every button (a test reads them).
/proc/escape_menu_sections(mob/user = null) as /list /*returns: list(list(text = json))*/
	var/list/sections = list()
	var/list/section_index = list()
	var/list/rows /*: list(text = list(text = num|text)|list(text = text)) */ = GLOB.escape_menu_targets
	for(var/id in rows)
		var/list/row = rows[id]
		if(user && !escape_menu_row_offered(row, user))
			continue
		var/section = row["section"]
		if(!section_index[section])
			sections += list(list("name" = section, "buttons" = list()))
			section_index[section] = length(sections)
		var/list/entry = sections[section_index[section]]
		var/list/buttons = entry["buttons"]
		buttons += list(list("id" = id, "label" = row["label"], "icon" = row["icon"]))
	return sections

/datum/escape_menu/proc/ui_act_open(datum/act/op/A, id as text) as num
	var/mob/user = A.actor
	var/client/player = user?.client
	var/list/rows /*: list(text = list(text = num|text)|list(text = text)) */ = GLOB.escape_menu_targets
	var/list/row = rows[id]
	if(!row || !player || !escape_menu_row_offered(row, user))
		log_input("Escape menu: [key_name(user)] pressed [id], refused ([!row ? "no such button" : (!player ? "no client" : "not offered to this mob")]).")
		return OP_REFUSED
	log_input("Escape menu: [key_name(user)] opened [id] ([row["command"]]).")
	SStgui.close_user_uis(user, src)
	winset(player, null, list2params(list("command" = row["command"])))
	return OP_OK

/datum/escape_menu/proc/ui_act_resume(datum/act/op/A) as num
	log_input("Escape menu: [key_name(A.actor)] resumed.")
	SStgui.close_user_uis(A.actor, src)
	return OP_OK

/datum/escape_menu/proc/ui_act_disconnect(datum/act/op/A) as num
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
/proc/escape_menu_toggle(mob/user) as text
	if(!GLOB.escape_menu)
		rel_set(GLOB, nameof(GLOB.escape_menu), new /datum/escape_menu)
	var/datum/tgui/menu = SStgui.get_open_ui(user, GLOB.escape_menu)
	if(menu)
		var/datum/tgui_window/shell = menu.window()
		// A repeated press while the native shell is transparent is still an
		// attempt to open it. Allow recovery if the browser never answers.
		if(shell?.native_shell && !shell.visible)
			var/pending_ds = ELAPSED(menu, opened_at, CLOCK_WORLD)
			log_tgui_lifecycle(user, "Escape pressed before reveal after [pending_ds] ds, generation [shell.generation].", window = shell)
			if(pending_ds < 2 SECONDS)
				return ESCAPE_MENU_OPENED
			SStgui.close_user_uis(user, GLOB.escape_menu)
			GLOB.escape_menu.tgui_interact(user)
			return ESCAPE_MENU_OPENED
		SStgui.close_user_uis(user, GLOB.escape_menu)
		log_input("Escape: [key_name(user)] closed the escape menu.")
		return ESCAPE_MENU_CLOSED
	GLOB.escape_menu.tgui_interact(user)
	log_input("Escape: [key_name(user)] opened the escape menu[user?.client ? "" : " (no client: no window)"].")
	return ESCAPE_MENU_OPENED

/// The Escape key (the escape_menu keybinding): cancels the mode the player is in, else opens or closes the escape menu.
/client/verb/escape_key() as null
	set name = ".escape-menu"
	set hidden = TRUE
	mob?.escape_pressed()

/// What one Escape press does for this mob: ESCAPE_CANCELLED, ESCAPE_MENU_OPENED or ESCAPE_MENU_CLOSED.
/mob/proc/escape_pressed() as text
	var/obj/grid = cell_grid_top(src)
	if(grid)
		cell_grid_close(grid, src)
		return ESCAPE_CANCELLED
	var/cancelled = escape_cancel_mode()
	if(cancelled)
		log_input("Escape: [key_name(src)] cancelled [cancelled].")
		return ESCAPE_CANCELLED
	return escape_menu_toggle(src)

/// Leaves the first mode Escape cancels and names it, or returns null when the player is in none.
/mob/proc/escape_cancel_mode() as text
	if(client?.admin_cancel_target())
		return "staff targeting"
	if(STATE_GET(src, mob_misc, in_throw_mode))
		throw_mode_off()
		return "throw mode"
	var/datum/spawnpanel/panel = client?.click_intercept()
	if(istype(panel) && panel.escape_cancel(src))
		return "the spawn panel's placement mode"
	return null

/mob/living/escape_cancel_mode()
	if(aiming?.aiming_at)
		stop_aiming()
		return "aiming"
	if(aiming?.active)
		aiming.toggle_active(FALSE)
		return "gun aim mode"
	return ..()
