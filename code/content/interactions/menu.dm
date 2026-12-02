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
	return interaction_menu_data(user, target) + placement

/// The Menu's contents for `user` looking at `target`: the target's ops (op_menu(): enabled ones as available, the rest
/// as blocked with the reason), its legacy verbs and the basic mob actions. Split out so tests can read it.
/proc/interaction_menu_data(mob/user, atom/target)
	var/obj/item/held = user.get_active_hand()
	var/list/available = list()
	var/list/blocked = list()
	var/list/hidden_rows = list()
	for(var/list/row as anything in op_menu(user, target, held, hidden_rows))
		if(row["enabled"])
			available += list(list(
				"id" = row["key"],
				"name" = interaction_menu_plain(row["label"]),
				"desc" = interaction_menu_plain(row["desc"]),
				"category" = null,
				"keys" = list(),
			))
		else
			blocked += list(list(
				"id" = row["key"],
				"name" = interaction_menu_plain(row["label"]),
				"desc" = interaction_menu_plain(row["desc"]),
				"category" = null,
				"reason" = interaction_menu_plain(row["reason"]),
			))
	var/list/verb_names = list()
	// Legacy verbs are the target's own context verbs, so only those a player would pick from a popup are listed: in reach (choosing
	// one is refused out of reach, ui_act_verb()), and not on the user's own
	// body, whose verbs are the verb panel's and the keys' (a self menu of every mob verb is noise next to its ops).
	if(interaction_menu_can_reach(user, target) && !interaction_menu_is_self(user, target))
		verb_names = interaction_menu_verb_names(target)
	var/list/admin_view = null
	if(user.client && check_rights_for(user.client, R_DEBUG | R_ADMIN))
		// The "Show hidden" view for staff: each row left out, with the requirement that left it out.
		admin_view = list()
		for(var/list/hidden_row as anything in hidden_rows)
			admin_view += list(list("id" = hidden_row["key"], "name" = hidden_row["label"], "hidden_by" = hidden_row["hidden_by"]))
	return list(
		"target" = capitalize(interaction_menu_plain(target.name)),
		"role" = interaction_menu_role(target),
		"distance" = interaction_menu_distance(user, target),
		"available" = available,
		"blocked" = blocked,
		"actions" = interaction_menu_actions(user, target),
		"verbs" = verb_names,
		"hidden" = admin_view,
	)

/// Text for the menu: tags stripped and entities decoded, since the page draws it as plain text (a refusal or description
/// written with markup would otherwise show its tags). Null when nothing is left.
/proc/interaction_menu_plain(text)
	if(!istext(text))
		return null
	var/plain = trim(html_decode(strip_html_properly(text)))
	return length(plain) ? plain : null

/// Is `target` the user's own body (the mob itself, or the mob its client controls)?
/proc/interaction_menu_is_self(mob/user, atom/target)
	return target == user || (user.client && target == user.client.mob)

/// The "ROLE" half of the menu's subtitle: a mob's assigned role, else what kind of thing the target is.
/proc/interaction_menu_role(atom/target)
	if(ismob(target))
		var/mob/M = target
		return M.mind?.assigned_role || (isliving(M) ? "Living" : "Mob")
	if(isobj(target))
		return "Object"
	if(isturf(target))
		return "Turf"
	return "Thing"

/// The "DISTANCE" half of the menu's subtitle: SELF, ADJACENT or the tile count.
/proc/interaction_menu_distance(mob/user, atom/target)
	if(target == user)
		return "SELF"
	if(user.Adjacent(target))
		return "ADJACENT"
	var/dist = get_dist(user, target)
	return "[dist] TILE[dist == 1 ? "" : "S"]"

/// The mob actions the native popup offered for any target, as list(id, name).
/proc/interaction_menu_actions(mob/user, atom/target)
	. = list(list("id" = INPUT_ACTION_INSPECT, "name" = "Examine"))
	if(ismovable(target) && target != user && isliving(user))
		. += list(list("id" = INPUT_ACTION_PULL, "name" = "Pull"))
	if(target != user && isliving(user))
		. += list(list("id" = INPUT_ACTION_POINT, "name" = "Point at"))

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
	for(var/list/entry as anything in interaction_menu_actions(user, target))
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
	if(!interaction_menu_can_reach(user, target))
		to_chat(user, span_warning("You are too far from \the [target]."))
		return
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

/// Runs the op `key` of `target` chosen in the Menu (ORIGIN_MENU), with what the user holds. TRUE when it ran or started.
/proc/run_chosen_op(mob/user, atom/target, key)
	if(!user || !target || !istext(key))
		return FALSE
	var/datum/op_result/result = perform_op(user, target, key, user.get_active_hand(), ORIGIN_MENU)
	return result && result.outcome != ACT_REFUSED

/// Whether a legacy verb on `target` can be run from the Menu: the popup offered verbs on things in reach.
/proc/interaction_menu_can_reach(mob/user, atom/target)
	if(target == user || get(target, /mob) == user)
		return TRUE
	return user.Adjacent(target)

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

/// shape -> the sorted verb names (interaction_menu_verb_names()).
GLOBAL_LIST_EMPTY(interaction_menu_verb_shapes)

/// The sorted names of `target`'s pickable context verbs (not hidden, named, not a "." command), kept per (type, the exact verb set): a target
/// granted or stripped any verb has another key. Joining the verbs is one pass; filtering and sorting them is what the key saves. A copy is returned.
/proc/interaction_menu_verb_names(atom/target)
	var/list/by_shape = GLOB.interaction_menu_verb_shapes
	// The whole verb set, in order, is the key: two targets share a list only when they carry the same verbs.
	var/shape = "[target.type]|[jointext(target.verbs, ",")]"
	var/list/names = by_shape[shape]
	if(isnull(names))
		names = list()
		for(var/procpath/target_verb as anything in target.verbs)
			if(!target_verb || target_verb.hidden || !istext(target_verb.name) || copytext(target_verb.name, 1, 2) == ".")
				continue
			names += target_verb.name
		sortTim(names, GLOBAL_PROC_REF(cmp_text_asc))
		if(length(by_shape) > 512)
			by_shape.Cut()
		by_shape[shape] = names
	return names.Copy()
