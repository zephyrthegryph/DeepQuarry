// Abilities that are ops (op(key, ..., menu(button = "Name", bind = "..."), ...)): a species' powers (the shadekin's phase shift), a cyborg's
// module toggles, a simple mob's special attacks. The engine keeps them as ops of the mob (a type's own, or granted with grant()); this keeps
// one entry in the mob's ability list for each, added when the mob comes to have the op and dropped when it loses it, so the Abilities tab
// shows them with the items' and the innate powers. Using the entry performs the op exactly as its keybinding does.
//
// The button ops of what the mob carries are its abilities too (op_ability_sources()): a held or worn item's (in the Items section), the seat it
// is buckled to (a vehicle's rider controls) and the exosuit it pilots (the Vehicle section). Such an entry acts for its source: it performs the
// op on the item (or vehicle) with the mob as the actor, and goes when the mob stops carrying it (sync_op_abilities() on equip, drop, buckle,
// unbuckle, entering and leaving the exosuit) or when the source is deleted.

/// An ability that is the op `op_key` of the mob it is granted to, or of the thing it acts for (action_target(): a carried item, a ridden vehicle).
/datum/action/op_ability
	ability_category = ABILITY_CATEGORY_SPECIES
	check_flags = NONE
	/// The key of the op this entry performs.
	var/op_key //: text|null

/// The mob's own entry: nothing else holds it (no target), so when the mob is deleted the entry goes with it, not only out of its list (the slot
/// table would keep it, a leak the boot gate reports). An entry for a carried item goes too: the item keeps no hold on it.
/datum/action/op_ability/owner_unlinked(mob/owner)
	..()
	if(QDELETED(owner) && !QDELETED(src))
		spent(src)

/// What has the op: the thing the entry acts for, else the mob that has the entry.
/datum/action/op_ability/proc/op_holder() as /datum
	return action_target() || action_owner()

/// The entry's place in the sync: the op key for the mob's own op, the source's handle and the key for a carried thing's.
/datum/action/op_ability/proc/sync_id() as text
	var/datum/source = action_target()
	return source ? op_ability_sync_id(source, op_key) : op_key

/proc/op_ability_sync_id(datum/source, key as text) as text
	return "[handle_text(handle_of(source))]|[key]"

/datum/action/op_ability/ability_id()
	var/datum/source = action_target()
	return source ? "[ability_category]/op/[source.type]/[op_key]" : "[ability_category]/op/[op_key]"

/// The compiled plan of the op for what has it, or null.
/datum/action/op_ability/proc/plan() as /datum/op_plan
	var/datum/holder = op_holder()
	return holder ? op_plan_for(holder, op_key, list()) : null

/// The held item the op is performed with: none for the mob's own op (as its keybinding does), the active hand's for a carried thing's (as a pick
/// of the op on that thing from the Inspect tab does).
/datum/action/op_ability/proc/held_for_use() as /obj/item
	var/mob/owner = action_owner()
	if(!owner || !action_target())
		return null
	return owner.get_active_hand()

/// The op's menu() binding (its button), or null.
/datum/action/op_ability/proc/menu_binding() as /datum/entry/part/bind
	var/datum/op_plan/plan = plan()
	for(var/datum/entry/part/bind/binding as anything in plan?.bindings)
		if(binding.bind_kind == BIND_MENU && istext(binding.args?["button"]))
			return binding
	return null

/// An op ability opts in to a hotkey with its menu(): `bind = "ability_<id>"` names its own keybinding (a row of ability_keybind_rows, which holds
/// only the abilities that make sense on a key), `hotkey = TRUE` gives it a number-key slot only (a carried item's or a vehicle's op has no
/// key of its own: the dedicated keys act on the mob). A menu with neither is on the tab but has no hotkey.
/datum/action/op_ability/ability_bindable()
	if(ability_hotkey)
		return TRUE
	var/datum/entry/part/bind/binding = menu_binding()
	if(!binding)
		return FALSE
	if(binding.args["hotkey"])
		return TRUE
	var/bind = binding.args["bind"]
	return istext(bind) && !!GLOB.keybindings[bind]

/// A carried item's op that the item's own requirements refuse now (needs(): not in the right hand, the wrong state) is not listed, as an own op
/// its requirements hide is not: the tab lists what the player can do. Read from the item's op menu (cached per pair), the same answer the Inspect tab gives.
/datum/action/op_ability/ability_listed()
	if(ability_category != ABILITY_CATEGORY_ITEMS)
		return TRUE
	var/mob/owner = action_owner()
	var/datum/source = action_target()
	if(!owner || !source)
		return TRUE
	if(!isatom(source))
		return FALSE
	for(var/list/row as anything in op_menu(owner, source, held_for_use()))
		if(row["key"] == op_key)
			return !!row["enabled"]
	return FALSE

/// A carried item's button op is in the item's Inspect tab; in the Abilities tab only when it opts in to a hotkey. A mob's own op, a seat's or an exosuit's
/// controls are in the tab.
/datum/action/op_ability/ability_in_tab()
	if(ability_category == ABILITY_CATEGORY_ITEMS)
		return ability_bindable()
	return TRUE

/datum/action/op_ability/ability_desc()
	var/datum/op_plan/plan = plan()
	return (plan ? op_menu_desc(plan) : null) || name

/// What the op costs, as "50 energy" text, or null.
/datum/action/op_ability/ability_cost()
	var/datum/op_plan/plan = plan()
	if(!plan || !length(plan.costs))
		return null
	var/list/parts /*: list(text) */ = list()
	for(var/res_id in plan.cost_order)
		var/amount = plan.costs[res_id]
		var/datum/resource/resource = resource_of(res_id)
		if(!amount || !resource)
			continue
		parts += "[amount] [resource.name]"
	return length(parts) ? jointext(parts, ", ") : null

/datum/action/op_ability/ability_cooldown_left()
	var/mob/owner = action_owner()
	var/ends = owner?.rx?.op_cooldowns?[op_key]
	return isnum(ends) ? max(0, ends - op_now()) : 0

/// The op's own requirements say whether it can be used and why not (the same answer as the Inspect tab gives).
/// `menu_rows`: the owner's op_menu() rows of its own ops when the caller already has them (a push of the Abilities tab reads the menu once for all
/// its entries, not once per entry: each read evaluates every op's requirements). A carried thing's entry reads that thing's menu (cached per pair).
/datum/action/op_ability/ability_refusal(list/menu_rows /*: list(record(key = text, label = text, enabled = num, reason = text|null, id = text, name = text, desc = text|null)) */)
	var/mob/owner = action_owner()
	if(!owner)
		return "nobody has this ability"
	if(ability_cooldown_left() > 0)
		return "recharging"
	var/datum/source = action_target()
	var/list/rows
	if(source)
		rows = isatom(source) ? op_menu(owner, source, held_for_use()) : list()
	else
		rows = islist(menu_rows) ? menu_rows : op_menu(owner, owner, null)
	for(var/list/row as anything in rows)
		if(row["key"] == op_key)
			return row["enabled"] ? null : (row["reason"] || "not available now")
	return "not available now"

/datum/action/op_ability/Trigger(trigger_flags /*: num */)
	var/mob/owner = action_owner()
	var/datum/holder = op_holder()
	if(!owner || !holder)
		return FALSE
	var/datum/op_result/result = perform_op(owner, holder, op_key, held_for_use(), ORIGIN_HOTKEY)
	if(holder != owner)
		log_input("Ability: [key_name(owner)] used [op_key] of [holder] ([holder.type]): [result ? (isnull(result.outcome) ? "started" : result.outcome) : "no result"].")
	// An op that still waits (a channel, a prompt) comes back with no outcome yet: it was started.
	return result && (isnull(result.outcome) || (result.outcome & ACT_COMMITTED))

/// The things whose button ops this mob has as abilities, each -> the section its entries go in (null: the op's own menu(category =), else the
/// species' section): the mob itself, what it holds and wears, and the seat it is buckled to. `leaving` is an item on its way out (dropped() runs
/// before it has left the slot): it is not one. A subtype adds what else it carries (an exosuit's pilot: mecha_actions.dm).
/mob/proc/op_ability_sources(obj/item/leaving = null) as /list /*returns: list(/atom/movable = text|null)*/
	. = list()
	.[src] = null
	for(var/obj/item/I as anything in get_equipped_items())
		if(I != leaving && !QDELETED(I))
			.[I] = ABILITY_CATEGORY_ITEMS
	var/atom/movable/seat = buckled_to()
	if(seat && !QDELETED(seat))
		.[seat] = ABILITY_CATEGORY_VEHICLE

/// Is the button op `key` of a carried thing `source` one of its holder's abilities? Not when the op's when() names a var of `source` that is false:
/// such a var says whether this one has the feature at all (an exosuit's when(nameof(defence_mode_possible)), a suit's when(nameof(recolourable))).
/// It is read when the list is synced (equip, drop, buckle, the pilot seat), so it is for a var that does not change while the thing is carried; the
/// op's other conditions and requirements are asked when the button is shown and used.
/proc/op_button_offered(datum/source, datum/op_index/index, key) as num
	var/datum/op_plan/plan = index.by_key[key]
	for(var/cond in plan?.conds)
		if(istext(cond) && (cond in source.vars) && !op_key_value(source, cond))
			return FALSE
	return TRUE

/// Does `D` have any op with a button (its own type's or a grant's)? An item with none changes nobody's ability list when it is equipped or dropped.
/proc/op_has_buttons(datum/D) as num
	for(var/datum/op_index/index as anything in op_indexes_of(D))
		if(length(op_index_buttons(index)))
			return TRUE
	return FALSE

/// The mob's ability list may now miss or have extra entries for `source` (an item equipped or dropped, a seat taken or left): it is synced when
/// `source` has button ops. `leaving`: `source` is on its way out.
/mob/proc/op_abilities_source_changed(datum/source, leaving = FALSE as num) as null
	if(!source || !op_has_buttons(source))
		return
	log_input("Ability: [key_name(src)] [leaving ? "lost" : "gained"] the button ops of [source] ([source.type]).")
	sync_op_abilities(leaving ? source : null)

/// The active hand changed: a carried thing's entry is used with what is in it, so its refusal is shown again.
/mob/proc/op_abilities_hand_changed() as null
	for(var/datum/action/op_ability/entry in actions)
		if(entry.action_target())
			abilities_changed()
			return

/// Makes the mob's ability list match the ops with a button that it and what it carries have now: an entry for each, none for an op it lost.
/// `leaving`: a source on its way out (op_ability_sources()).
///
/// A player's own op that its requirements hide from them now (a changeling's evolution menu on someone who is not one, the hardsuit
/// interface outside a suit: FAILS_HIDDEN, when()) is no entry: the tab lists what they could use or what is refused with a reason, as the
/// Inspect tab's Actions list does. `own_shown` is that answer (op_own_shown_keys(): the mob's own op menu), and only the tab's push reads it
/// (/datum/ability_panel/push(), every push), so an op that comes into view joins the list then. Any other sync of a player's mob (an equip, a
/// grant) leaves their own entries as they are and asks for a push: it may run inside a draw or a requirement, where reading the whole menu
/// is not allowed. A mob with no player keeps every button op: nobody sees its tab, and reading the menu of every mob that equips a thing
/// would cost more than the entries.
/mob/proc/sync_op_abilities(datum/leaving = null, list/own_shown /*: list(text = num) */ = null) as null
	var/list/wanted = list()
	var/list/sources = op_ability_sources(leaving)
	// A staged player's body has no client yet. Creating every possible own
	// action here would grant hidden buttons only to revoke them at login.
	// Only the lobby-owned body qualifies. Keep item and seat grants live.
	var/own_deferred = client && isnull(own_shown)
	if(!client && !loc && !mind && isnull(own_shown) && own_holder_ref)
		var/mob/new_player/lobby = owner_of(src)
		own_deferred = istype(lobby) && lobby.join_body == src
	for(var/datum/source as anything in sources)
		if(source == leaving || (source == src && own_deferred))
			continue
		var/section = sources[source]
		// Read from each index's interned button table: a capability change (every equip and drop) walks the activations, not every op of the mob.
		for(var/datum/op_index/index as anything in op_indexes_of(source))
			var/list/buttons = op_index_buttons(index)
			for(var/key in buttons)
				var/id = source == src ? key : op_ability_sync_id(source, key)
				if(wanted[id] || (source != src && !op_button_offered(source, index, key)))
					continue
				if(source == src && own_shown && !own_shown[key])
					continue
				var/list/button = buttons[key]
				// Own keys already identify the source and op. Reuse the immutable
				// button pair across equips instead of rebuilding the mob's whole menu.
				wanted[id] = source == src ? button : list(source, key, button[1], section || button[2] || ABILITY_CATEGORY_SPECIES)
	var/changed = FALSE
	var/pending = length(wanted)
	for(var/datum/action/op_ability/entry in actions?.Copy())
		if(own_deferred && !entry.action_target())
			continue
		var/id = entry.sync_id()
		if(!wanted[id])
			entry.Remove(src)
			spent(entry)
			changed = TRUE
		else
			// Keep the ordered list intact. Removing each matched key shifts the tail.
			wanted[id] = null
			pending--
	if(pending)
		changed = TRUE
	if(own_deferred)
		abilities_changed()
	if(changed && client)
		log_input("Ability: [key_name(src)] ability list synced[own_deferred ? " (own ops wait for the tab's push)" : ""]: [pending] added.")
	if(!pending)
		return
	for(var/id in wanted)
		var/list/row = wanted[id]
		if(!row)
			continue
		if(length(row) == 2) // Expand an interned button only on first grant.
			row = list(src, id, row[1], sources[src] || row[2] || ABILITY_CATEGORY_SPECIES)
		var/datum/source = row[1]
		var/datum/action/op_ability/entry = new(source == src ? null : source)
		entry.name = text_or_null(row[3])
		entry.op_key = row[2]
		entry.ability_category = text_or_null(row[4])
		if(source != src)
			entry.button_icon_state = null // the button shows the thing it is for
		entry.Grant(src)

/// The keys of the mob's own ops its op menu lists for it now (usable, or refused with a reason): key -> TRUE. An op a requirement hides is not one.
/mob/proc/op_own_shown_keys(list/menu_rows /*: list(record(key = text, label = text, enabled = num, reason = text|null, id = text, name = text, desc = text|null)) */ = null) as /list /*returns: list(text = num)*/
	. = list()
	if(isnull(menu_rows))
		menu_rows = op_menu(src, src, null)
	for(var/list/row as anything in menu_rows)
		.[row["key"]] = TRUE
