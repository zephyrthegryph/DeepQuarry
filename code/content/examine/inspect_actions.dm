/**
 * The Actions list of the Inspect tab (inspect_panel.dm): everything the player can do to what they inspected, the catch-all home of every op
 * without an input of its own. Each op a pick by key could reach (op_menu()) is a row: an available one is a button (it comes back as the
 * "run" Inspect-Act and runs through run_chosen_op(), ORIGIN_MENU), a refused one is greyed with the reason, a construction step the held item
 * cannot do reads "needs a <tool>" (menu(hint_tool = TRUE)), and each row names its shortcuts (the click, Alt-click, Alt + right click or
 * Ctrl-click that reaches it, its keybinding, its ability slot). Staff see the rows a requirement hid, with the requirement.
 *
 * The same rows feed the interaction popup (code/content/interactions/menu.dm) while it still exists: the data procs live here so the popup can go
 * without them.
 */

/// The actions for `user` looking at `target`: the target's ops (op_menu(): enabled ones as available, the rest as blocked with the reason), its
/// legacy verbs and the basic mob actions, the staff-only hidden rows. Split out so tests can read it. `staff`: whether the hidden rows are shown
/// (null: when the user's client has debug or admin rights, inspect_viewer_is_staff()).
/proc/inspect_actions_data(mob/user, atom/target, staff = null as num) as /list /*returns: list(list(text = json))*/
	var/obj/item/held = user.get_active_hand()
	var/list/available = list()
	var/list/blocked = list()
	var/list/hidden_rows = list()
	var/list/own_buttons /*: list(text = num) */ = list()
	if(user == target)
		for(var/datum/op_index/index as anything in op_indexes_of(user))
			for(var/key in op_index_buttons(index))
				own_buttons[key] = TRUE
	for(var/list/row as anything in op_menu(user, target, held, hidden_rows))
		if(own_buttons[row["key"]] || (!row["enabled"] && (ismob(target) || row["reason"] == reason_text(/datum/msg/op/not_available))))
			continue
		if(row["enabled"])
			available += list(list(
				"id" = row["key"],
				"name" = inspect_plain(row["label"]),
				"desc" = inspect_plain(row["desc"]),
				"category" = null,
				"keys" = list(),
			))
		else
			blocked += list(list(
				"id" = row["key"],
				"name" = inspect_plain(row["label"]),
				"desc" = inspect_plain(row["desc"]),
				"category" = null,
				"reason" = inspect_plain(row["reason"]),
			))
	// What the item does for whoever carries or wears it (an item action: a toggle, a visor, a hood) is a row too, after the ops.
	for(var/datum/action/item_action/entry as anything in inspect_item_actions(user, target))
		var/list/item_row /*: list(text = null|text) */ = list(
			"id" = inspect_item_action_id(entry),
			"name" = inspect_plain(entry.name),
			"desc" = inspect_plain(entry.ability_desc()),
			"category" = null,
		)
		var/refusal = entry.ability_refusal()
		if(refusal)
			item_row["reason"] = inspect_plain(refusal)
			blocked += list(item_row)
		else
			available += list(item_row)
	var/list/verb_names = list()
	if(inspect_lists_verbs(user, target))
		verb_names = inspect_verb_names(target)
	var/list/admin_view = null
	if(isnull(staff) ? inspect_viewer_is_staff(user) : staff)
		// The "Show hidden" view for staff: each row left out, with the requirement that left it out.
		admin_view = list()
		for(var/list/hidden_row as anything in hidden_rows)
			admin_view += list(list("id" = hidden_row["key"], "name" = hidden_row["label"], "hidden_by" = hidden_row["hidden_by"]))
	return list(
		"target" = capitalize(inspect_plain(target.name)),
		"role" = inspect_kind_of(target),
		"distance" = inspect_distance(user, target),
		"available" = available,
		"blocked" = blocked,
		"actions" = inspect_basic_actions(user, target),
		"verbs" = verb_names,
		"hidden" = admin_view,
	)

/// The prefix of the id of an Inspect row that is an item action rather than an op: the action's handle follows.
#define INSPECT_ITEM_ACTION_PREFIX "item_action:"

/// The id of the Inspect row for the item action `entry`.
/proc/inspect_item_action_id(datum/action/entry) as text
	return "[INSPECT_ITEM_ACTION_PREFIX][handle_text(handle_of(entry))]"

/// The item actions `user` has from `target`, an item they hold or wear (an action is granted while the item is in a slot that gives it): what the item
/// lets its carrier toggle, in the order they were gained. They are listed in the item's Inspect tab, not the Abilities tab (ability_in_tab()).
/proc/inspect_item_actions(mob/user, atom/target) as /list /*returns: list(/datum/action/item_action)*/
	. = list()
	if(!user || !isitem(target))
		return
	for(var/datum/action/item_action/entry in user.actions)
		if(!QDELETED(entry) && entry.action_target() == target)
			. += entry

/// The item action of `user` that the Inspect row id `id` names (inspect_item_action_id()) on `target`, or null when `target` has no such action for them.
/proc/inspect_item_action_named(mob/user, atom/target, id as text) as /datum/action
	if(!istext(id) || findtext(id, INSPECT_ITEM_ACTION_PREFIX) != 1)
		return null
	var/datum/action/named = handle_get(copytext(id, length(INSPECT_ITEM_ACTION_PREFIX) + 1))
	if(named in inspect_item_actions(user, target))
		return named
	return null

/// Does `user` see the rows a requirement hid (the staff view): a client with debug or admin rights.
/proc/inspect_viewer_is_staff(mob/user) as num
	return user?.client && check_rights_for(user.client, R_DEBUG | R_ADMIN)

/// The Inspect tab's rows for `user` looking at `target`, in op_menu() order: list(id, name, desc, enabled, reason, keys) each, with the
/// shortcuts that reach each op (inspect_op_shortcuts()). `data` is inspect_actions_data()'s, when the caller has it.
/proc/inspect_action_rows(mob/user, atom/target, list/data = null) as /list /*returns: list(list(text = num|text|null|list(text)))*/
	data ||= inspect_actions_data(user, target)
	var/list/shortcuts /*: list(text = list(text)) */ = inspect_op_shortcuts(user, target)
	. = list()
	for(var/list/row as anything in data["available"])
		. += list(list("id" = row["id"], "name" = row["name"] || row["id"], "desc" = row["desc"], "enabled" = TRUE, "reason" = null, "keys" = shortcuts[row["id"]] || list()))
	for(var/list/row as anything in data["blocked"])
		. += list(list("id" = row["id"], "name" = row["name"] || row["id"], "desc" = row["desc"], "enabled" = FALSE, "reason" = row["reason"], "keys" = shortcuts[row["id"]] || list()))

/// The gestures a row's shortcut can be: what each would run on the target is asked of the resolver (the screentip's question).
GLOBAL_LIST_INIT(inspect_shortcut_gestures, list(GESTURE_CLICK, GESTURE_ALT, GESTURE_ALT_RIGHT, GESTURE_CTRL)) //: list(text)

/// op key -> the shortcuts that reach that op on `target` for `user` now, as short text ("Click", "Alt-click", "Alt+right-click", a bound key):
/// the op each gesture would run (with what the user holds), the toggle/open/eject key that reaches it, the op's own keybinding
/// (menu(bind =)) and the hotkey of the ability slot it stands in.
/proc/inspect_op_shortcuts(mob/user, atom/target) as /list /*returns: list(text = list(text))*/
	. = list()
	if(!user || !target)
		return
	var/obj/held = user.held_for_ops()
	var/authority = actor_authority(user)
	var/client/player = user.client
	var/profile = user.keybind_profile()
	var/list/overrides /*: list(text = list(text = list(text))) */ = player?.keybinding_overrides()
	var/list/gestures = GLOB.inspect_shortcut_gestures.Copy()
	// A category key the player bound reaches the op of its one intent.
	var/list/category_keys = list()
	for(var/category in list(INTERACTION_CAT_TOGGLE, INTERACTION_CAT_OPEN, INTERACTION_CAT_EJECT))
		var/datum/keybinding/binding = GLOB.keybindings[INTERACTION_CATEGORY_BINDING(category)]
		var/list/keys = binding ? keybinding_keys(binding, profile, overrides) : null
		if(length(keys))
			var/gesture = gesture_of_category(category)
			gestures += gesture
			category_keys[gesture] = keys
	for(var/gesture in gestures)
		var/datum/op_resolution/R = op_click_resolution(user, target, held, ORIGIN_CLICK, authority, gesture) || op_resolve(user, target, held, ORIGIN_CLICK, authority, gesture, null)
		var/datum/op_cand/winner = op_resolution_winner(R)
		if(!winner)
			continue
		var/list/labels = category_keys[gesture] || list(op_gesture_label(gesture))
		for(var/label in labels)
			LAZYADDASSOCLIST(., winner.oplan.key, label)
	// The op's own keybinding: menu(bind = "keybinding id").
	for(var/datum/op_index/index as anything in op_indexes_of(target))
		for(var/datum/op_plan/plan as anything in index.ordered)
			for(var/datum/entry/part/bind/B as anything in plan.bindings)
				if(B.bind_kind != BIND_MENU || !istext(B.args?["bind"]))
					continue
				var/datum/keybinding/binding = GLOB.keybindings[B.args["bind"]]
				for(var/key in (binding ? keybinding_keys(binding, profile, overrides) : list()))
					LAZYADDASSOCLIST(., plan.key, key)
	// The ability slot an entry for the op on this target stands in (the first ABILITY_HOTKEY_SLOTS of the abilities that opt in to a hotkey).
	var/slot = 0
	for(var/datum/action/entry as anything in bindable_abilities(user))
		slot++
		if(slot > ABILITY_HOTKEY_SLOTS)
			break
		// The row the entry stands for: an op of the target, or one of the target's item actions.
		var/row_key = null
		if(istype(entry, /datum/action/op_ability))
			var/datum/action/op_ability/op_entry = entry
			if(op_entry.op_holder() == target)
				row_key = op_entry.op_key
		else if(istype(entry, /datum/action/item_action) && entry.action_target() == target)
			row_key = inspect_item_action_id(entry)
		if(!row_key)
			continue
		var/datum/keybinding/binding = GLOB.keybindings[ABILITY_SLOT_KEYBIND(slot)]
		for(var/key in (binding ? keybinding_keys(binding, profile, overrides) : list()))
			LAZYADDASSOCLIST(., row_key, key)

/// The ops a type lists in the body section of its Inspect tab rather than among the actions (a human's pulse and joint and wound care), and which
/// body chip state each one is a button on (null: a button of the section, on no chip). A type with a body overrides it.
/atom/proc/inspect_body_op_keys() as /list /*returns: list(text = null|text)*/
	return null

/// A human's body ops: op key -> the chip state it is a button on, or null.
TYPE_TABLE_DECLARE(/mob/living/carbon/human, inspect_body_ops, list( \
	"examine_part" = null, \
	"palpate_part" = null, \
	"check_reflex" = null, \
	"listen_part" = null, \
	"test_response" = null, \
	"check_forehead" = null, \
	"check_pupils" = null, \
	"listen_chest" = null, \
	"check_pulse" = null, \
	"loosen_tourniquet_pick" = null, \
	"relocate_joint_menu" = "DISLOCATED", \
	"yank_out_object" = "EMBEDDED", \
))

/mob/living/carbon/human/inspect_body_op_keys()
	return TYPE_TABLE_GET(src, inspect_body_ops)

/// Text for the actions: tags stripped and entities decoded, since the page draws it as plain text (a refusal or description written with markup
/// would otherwise show its tags). Null when nothing is left.
/proc/inspect_plain(text as text) as text
	if(!istext(text))
		return null
	var/plain = trim(html_decode(strip_html_properly(text)))
	return length(plain) ? plain : null

/// Is `target` the user's own body (the mob itself, or the mob its client controls)?
/proc/inspect_is_self(mob/user, atom/target) as num
	return target == user || (user.client && target == user.client.mob)

/// The "ROLE" half of the subtitle: a mob's assigned role, else what kind of thing the target is.
/proc/inspect_kind_of(atom/target) as text
	if(ismob(target))
		var/mob/M = target
		return M.mind?.assigned_role || (isliving(M) ? "Living" : "Mob")
	if(isobj(target))
		return "Object"
	if(isturf(target))
		return "Turf"
	return "Thing"

/// The "DISTANCE" half of the subtitle: SELF, ADJACENT or the tile count.
/proc/inspect_distance(mob/user, atom/target) as text
	if(target == user)
		return "SELF"
	if(user.Adjacent(target))
		return "ADJACENT"
	var/dist = exterior_dist(user, target)
	return "[dist] TILE[dist == 1 ? "" : "S"]"

/// The mob actions the native popup offered for any target, as list(id, name).
/proc/inspect_basic_actions(mob/user, atom/target) as /list /*returns: list(list(text = text))*/
	. = list(list("id" = INPUT_ACTION_INSPECT, "name" = "Examine"))
	if(ismovable(target) && target != user && isliving(user) && !user.lying && isturf(user.loc) && isturf(target.loc) && inspect_can_reach(user, target) && inspect_pull_possible(user, target))
		. += list(list("id" = INPUT_ACTION_PULL, "name" = "Pull"))
	if(target != user && isliving(user))
		. += list(list("id" = INPUT_ACTION_POINT, "name" = "Point at"))

/// Match pull admission without changing grabs while inspecting.
/proc/inspect_pull_possible(mob/user, atom/movable/thing) as num
	if(thing.anchored || !movement_of(user).pull_size || user.pulling_target() == thing)
		return FALSE
	if(isobj(thing))
		var/obj/O = thing
		return O.w_class <= movement_of(user).pull_size
	if(ismob(thing))
		var/mob/M = thing
		if(movement_of(M).no_pull_when_living && M.stat != DEAD)
			return FALSE
		var/mode = movement_of(user).pull_mobs
		return mode && (mode == MOB_PULL_LARGER || user.get_effective_size(FALSE) > M.get_effective_size(TRUE) || (mode != MOB_PULL_SMALLER && user.get_effective_size(FALSE) == M.get_effective_size(TRUE)))
	return TRUE

/// Runs the op `key` of `target` picked by key (the Inspect tab's actions, the popup; ORIGIN_MENU), with what the user holds. TRUE when it ran or started.
/proc/run_chosen_op(mob/user, atom/target, key as text) as num
	if(!user || !target || !istext(key))
		return FALSE
	var/datum/op_result/result = perform_op(user, target, key, user.get_active_hand(), ORIGIN_MENU)
	log_input("Input: [key_name(user)] chose [key] on [target] ([target.type]): [result ? (isnull(result.outcome) ? "started" : result.outcome) : "no result"].")
	return result && result.outcome != ACT_REFUSED

/// Whether the target's legacy verbs are listed for `user` (and one of them may be run from the list). Only a thing's own context verbs are: in
/// reach (choosing one is refused out of reach), and never a mob's. A mob's verbs are its own commands (say, resist, the verb panel's), not
/// something to do to it, and running one as the target ran it as that mob; what one does to another mob is an op of the mob, listed among
/// the actions (an animal's digestion toggle, a swoopie's settings).
/proc/inspect_lists_verbs(mob/user, atom/target) as num
	if(!user || !target || ismob(target))
		return FALSE
	return inspect_can_reach(user, target) && !inspect_is_self(user, target)

/// Whether a legacy verb on `target` can be run from the list: the popup offered verbs on things in reach.
/proc/inspect_can_reach(mob/user, atom/target) as num
	if(target == user || get(target, /mob) == user)
		return TRUE
	return user.Adjacent(target)

/// shape -> the sorted verb names (inspect_verb_names()).
GLOBAL_LIST_EMPTY(inspect_verb_shapes) //: list(text = list(text))

/// The sorted names of `target`'s pickable context verbs (not hidden, named, not a "." command), kept per (type, the exact verb set): a target
/// granted or stripped any verb has another key. Joining the verbs is one pass; filtering and sorting them is what the key saves. A copy is returned.
/proc/inspect_verb_names(atom/target) as /list /*returns: list(text)*/
	var/list/by_shape = GLOB.inspect_verb_shapes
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
