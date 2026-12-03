/**
 * The Menu action (doc/rewrite/interactions.md §7): a context popup listing the
 * target's ops: what the player can do, and what they can't and why. It replaces
 * BYOND's native right-click verb popup, so it also lists the target's legacy
 * verbs and the basic mob actions the popup used to offer (examine, pull, point).
 *
 * Like the native popup it opens at the cursor: it renders in the map's own
 * BROWSER element (INTERACTION_MENU_CONTROL, a mapwindow child like the hover
 * tooltip, created by winset on first use), which InteractionMenu.tsx sizes to its rows and places at the
 * clicked pixel. It is never a separate window. The ui stays open on that element
 * and is hidden rather than closed (a dedicated element's tgui window is reused,
 * as the tooltip's is); picking a row, Escape, the close button or the next click
 * on the map hides it.
 */
#define INTERACTION_MENU_CONTROL "mapwindow.interaction_menu"

/datum/interaction_menu
	/// The client using the menu: a one-sided back view (the client owns the menu).
	var/client/owner
	/// What the menu lists interactions for: a relation view.
	var/atom/target
	/// The map element the menu renders in (owned).
	var/datum/tgui_window/menu_window
	/// Is the popup showing?
	var/visible = FALSE
	/// The click params of the click that opened it: the cursor position it opens at.
	var/cursor_params = ""
	/// Bumped on every open, so the page re-places itself even on the same target.
	var/revision = 0

/datum/interaction_menu/New(client/owner)
	rel_set(src, nameof(owner), owner)
	// The element is made here, the first time this player opens the menu, not shipped in the skin: a skin element
	// in the map pane is laid out with the lobby's title screen too.
	// A control made at runtime outlives a world reboot in a client that stays connected (DreamSeeker reconnects with the skin it had): the
	// one made last round, with last round's page and geometry still in it, is removed first, so every connection builds the menu
	// on a fresh element.
	winset(owner, "interaction_menu", "parent=none")
	log_input("Input: [key_name(owner)] made the interaction menu element ([INTERACTION_MENU_CONTROL]), removing any left from an earlier round.")
	winset(owner, "interaction_menu", list2params(list("parent" = "mapwindow", "type" = "browser", "pos" = "0,0", "size" = "8x8", "anchor1" = "none", "anchor2" = "none", "is-visible" = "false", "inner-background-color" = "#00000000")))
	rel_set(src, nameof(menu_window), new /datum/tgui_window(owner, INTERACTION_MENU_CONTROL))

/client/var/tmp/datum/interaction_menu/interaction_menu

/// Opens the Menu for `target` at the cursor of the click `params` (none: the top left of the map). Returns TRUE if it opened.
/proc/open_interaction_menu(mob/user, atom/target, params)
	if(!user?.client || !target)
		return FALSE
	var/client/player = user.client
	if(!player.interaction_menu)
		rel_set(player, nameof(/client::interaction_menu), new /datum/interaction_menu(player))
	var/datum/interaction_menu/menu = player.interaction_menu
	rel_set(menu, nameof(/datum/interaction_menu::target), target)
	menu.set_visible(TRUE)
	menu.set_cursor_params(istext(params) ? params : "")
	menu.set_revision(menu.revision + 1)
	var/list/view_size = getviewsize(player.view || world.view)
	log_input("Input: [key_name(user)] opened the interaction menu on [target] ([target.type]) params=\"[menu.cursor_params]\" view=[view_size[1]]x[view_size[2]] icon_size=[world.icon_size] self=[target == user ? "yes" : "no"].")
	menu.tgui_interact(user)
	return TRUE

/datum/interaction_menu/proc/target()
	return QDELETED(target) ? null : target

/// Hides the popup (the page stays loaded for the next open).
/datum/interaction_menu/proc/hide()
	set_visible(FALSE)
	if(owner())
		// The popup took keyboard focus (for Escape); hand it back to the map, where the key macros live.
		winset(owner(), null, list2params(list("[INTERACTION_MENU_CONTROL].is-visible" = "false", "mapwindow.map.focus" = "true")))
	SStgui.update_uis(src)

/// Renders in the map's menu element, not a pooled popup window.
/datum/interaction_menu/ui_window(mob/user)
	return menu_window

// Our window (owned) is closed client-side whenever it leaves us.
/datum/interaction_menu/on_owned_release(var_name, datum/child)
	if(var_name == "menu_window")
		var/datum/tgui_window/window = child
		window.close()
	return ..()

CAPABILITIES(/datum/interaction_menu)
	ref_one(nameof(target))
	owns_one(nameof(menu_window), /datum/tgui_window)
	interface("InteractionMenu", state = nameof(GLOB.tgui_always_state), pinned = TRUE)
	ui_shape(visible = bool(), control = schema_text(), cursor_params = schema_text(), view_w = int(), view_h = int(), tile_size = int(), revision = int(), target = nullable(schema_text()), role = nullable(schema_text()), distance = nullable(schema_text()), available = nullable(list_of(row(id = schema_text(), name = nullable(schema_text()), desc = nullable(schema_text()), category = nullable(schema_text()), keys = list_of(schema_text())))), blocked = nullable(list_of(row(id = schema_text(), name = nullable(schema_text()), desc = nullable(schema_text()), category = nullable(schema_text()), reason = nullable(schema_text())))), actions = nullable(list_of(row(id = schema_text(), name = schema_text()))), verbs = nullable(list_of(schema_text())), hidden = nullable(list_of(row(id = schema_text(), name = schema_text(), hidden_by = schema_text())))) // everything after target is sent only while a target is set
	op("run", ui_act("run", arg("id", schema_text(4096))), then(PROC_REF(ui_act_run)))
	op("action", ui_act("action", arg("id", schema_text(4096))), then(PROC_REF(ui_act_action)))
	op("verb", ui_act("verb", arg("name", schema_text(4096))), then(PROC_REF(ui_act_verb)))
	op("close", ui_act("close"), then(PROC_REF(ui_act_close)))
	op("placed", ui_act("placed", arg("report", schema_text(4096))), then(PROC_REF(ui_act_placed)))
	ref_one(nameof(owner))

/// /datum/interaction_menu's window data.
/datum/interaction_menu/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/atom/target = target()
	var/list/view_size = getviewsize(owner()?.view || world.view)
	var/list/placement = list(
		"visible" = visible && target ? TRUE : FALSE,
		"control" = INTERACTION_MENU_CONTROL,
		"cursor_params" = cursor_params,
		"view_w" = view_size[1],
		"view_h" = view_size[2],
		"tile_size" = isnum(world.icon_size) ? world.icon_size : 32,
		"revision" = revision,
	)
	if(!target)
		placement["target"] = null
		return placement
	return inspect_actions_data(user, target) + placement

/datum/interaction_menu/proc/ui_gate(datum/act/op/A)
	var/mob/user = A.actor
	var/atom/target = target()
	if(!user || !target)
		return FALSE
	return TRUE

/datum/interaction_menu/proc/ui_act_run(datum/act/op/A, id)
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/atom/target = target()
	hide()
	run_chosen_op(user, target, id)
	return TRUE

/datum/interaction_menu/proc/ui_act_action(datum/act/op/A, id)
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/atom/target = target()
	var/action_id = id
	var/valid = FALSE
	for(var/list/entry as anything in inspect_basic_actions(user, target))
		if(entry["id"] == action_id)
			valid = TRUE
			break
	if(!valid)
		return
	hide()
	var/datum/input_adapter/adapter = user.input_adapter()
	var/handler = adapter.handler_for(action_id)
	if(handler)
		call(user, handler)(target, "")
	return TRUE

/datum/interaction_menu/proc/ui_act_verb(datum/act/op/A, name)
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/atom/target = target()
	var/verb_name = name
	if(!inspect_can_reach(user, target))
		to_chat(user, span_warning("You are too far from \the [target]."))
		return
	if(!inspect_lists_verbs(user, target))
		log_input("Input: [key_name(user)] asked for the verb [verb_name] on [target] ([target.type]), whose verbs are not listed.")
		return FALSE
	for(var/procpath/target_verb as anything in target.verbs)
		if(target_verb?.name != verb_name || target_verb.hidden)
			continue
		hide()
		log_input("Input: [key_name(user)] used the verb [verb_name] on [target] ([target.type]) from the interaction menu.")
		call(target, target_verb)()
		return TRUE

/datum/interaction_menu/proc/ui_act_close(datum/act/op/A)
	hide()
	return TRUE

/// The page reports where it put the popup (the map size, the parsed cursor and the final position), so a misplaced menu can be read off the log.
/datum/interaction_menu/proc/ui_act_placed(datum/act/op/A, report)
	log_input("Input: [owner() ? key_name(owner()) : "nobody"] interaction menu placed: [report]")
	return TRUE

/// The Menu key: opens the Menu on the hovered atom, or the tile in front of the player.
/client/verb/input_menu()
	set name = ".input-menu"
	set hidden = TRUE
	set instant = FALSE

	if(!mob)
		return
	var/atom/target = hovered_atom() || get_step(mob, mob.dir)
	if(target)
		open_interaction_menu(mob, target)

/// The client using the menu.
/datum/interaction_menu/proc/owner() as /client
	return owner

#undef INTERACTION_MENU_CONTROL
