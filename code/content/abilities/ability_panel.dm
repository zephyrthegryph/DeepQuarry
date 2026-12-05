/**
 * The Abilities tab of the stat panel (the right side panel): the mob's ability list (action.dm) as buttons grouped by category, with
 * the mob's resources and the toggles that are on at the top. It replaced the action buttons of the HUD.
 *
 * One panel per client (the client owns it). The data goes to the stat panel as an "update_abilities" message
 * (tgui-panel/statpanel); its buttons come back as "Abilities-Act" messages (/client/on_stat_panel_message). Nothing polls: the
 * panel is sent when an ability is gained or lost (Grant()/Remove()), when its state changes (ability_changed(),
 * update_mob_action_buttons()), when a granted capability comes or goes (capabilities_changed()) and when a resource changes.
 * Pushes of one moment coalesce into one. A cooldown is sent as the time left; the tab counts it down on its own.
 *
 * The list's order is the player's: the saved order (/datum/preference/ability_order, by ability id) first, then the abilities not
 * yet placed by category and the order they were gained in. The tab lists only what the player can do now: an item action that
 * fails its availability check (ability_listed()) is left out until it passes again, and so is an item's ability that opts in to no hotkey: it is
 * in the item's Inspect tab (ability_in_tab()). The first ABILITY_HOTKEY_SLOTS of the abilities
 * that opt in to a hotkey (ability_bindable()) are the hotkeys of the slot keybindings (keybindings/abilities.dm); an ability that does
 * not opt in has no number key and no dedicated key. Reordering from the tab saves the order and logs it.
 */

/// How soon after a change the tab is sent; changes within it share one message.
#define ABILITY_PANEL_PUSH_DELAY (0.2 SECONDS)

/// The player's saved order of ability ids, a hidden player preference.
/datum/preference/ability_order
	category = PREFERENCE_CATEGORY_GAME_PREFERENCES
	savefile_key = "ability_order"
	savefile_identifier = PREFERENCE_PLAYER

/datum/preference/ability_order/is_valid(value)
	if(!islist(value))
		return FALSE
	for(var/id in value)
		if(!istext(id))
			return FALSE
	return TRUE

/datum/preference/ability_order/pref_deserialize(input, datum/preferences/preferences)
	var/list/cleaned = list()
	if(!islist(input))
		return cleaned
	for(var/id in input)
		if(istext(id) && length(id) && !(id in cleaned))
			cleaned += copytext(id, 1, 200)
	return cleaned

/datum/preference/ability_order/create_default_value()
	return list()

/datum/preference/ability_order/is_accessible(datum/preferences/preferences)
	. = ..()
	return FALSE

/// The categories in the order they are listed by default.
/proc/ability_category_rank(category)
	switch(category)
		if(ABILITY_CATEGORY_ITEMS)
			return 1
		if(ABILITY_CATEGORY_SPECIES)
			return 2
		if(ABILITY_CATEGORY_SPELLS)
			return 3
		if(ABILITY_CATEGORY_IMPLANTS)
			return 4
		if(ABILITY_CATEGORY_VEHICLE)
			return 5
		if(ABILITY_CATEGORY_GENERAL)
			return 7
	return 6

/// The abilities of `user` that the tab lists now, in the player's order: the saved order, then what it does not place by category and gain order.
/// An entry that is not listed (an item action the player cannot do now: ability_listed()) is left out, and so is an item's ability that has no hotkey
/// (ability_in_tab(): it is in the item's Inspect tab).
/proc/ordered_abilities(mob/user)
	if(!user)
		return list()
	var/list/listed = list()
	for(var/datum/action/entry as anything in user.actions)
		if(!QDELETED(entry) && entry.ability_in_tab() && entry.ability_listed())
			listed += entry
	return ability_order_sorted(listed, user.client?.prefs?.read_preference(/datum/preference/ability_order))

/// The abilities that can have a hotkey (ability_bindable()), in the tab's order: the first ABILITY_HOTKEY_SLOTS of them stand in the number-key slots.
/proc/bindable_abilities(mob/user)
	. = list()
	for(var/datum/action/entry as anything in ordered_abilities(user))
		if(entry.ability_bindable())
			. += entry

/// `abilities` in the order of `saved` (a list of ability ids): the ones it names first, in its order, then the rest by category and by the
/// order they came in. An id that is not among the abilities is ignored; two abilities with one id keep the order they came in.
/proc/ability_order_sorted(list/abilities, list/saved)
	var/list/result = list()
	var/list/keys = list()
	var/index = 0
	for(var/datum/action/entry as anything in abilities)
		if(QDELETED(entry))
			continue
		index++
		var/place = saved ? saved.Find(entry.ability_id()) : 0
		// Placed abilities come first, in the saved order; the rest after them by category, then by when they were gained.
		var/key = place ? place : 10000 + ability_category_rank(entry.ability_category) * 1000 + index
		// Insert in key order; an equal key goes after the earlier one (the order they were gained in).
		var/at = length(result) + 1
		for(var/i in 1 to length(result))
			if(keys[i] > key)
				at = i
				break
		result.Insert(at, entry)
		keys.Insert(at, key)
	return result

/// The order to save when the player puts `picked` (abilities, in the new order) on the tab: their ids first, then the ids of `previous` (the order
/// saved so far) that are not among them, so an ability the player does not have now keeps its place after the ones they do.
/proc/ability_order_to_save(list/picked, list/previous)
	var/list/saved = list()
	for(var/datum/action/entry as anything in picked)
		saved |= entry.ability_id()
	for(var/id in previous)
		saved |= id
	return saved

/// The abilities of `user` that the refs of a reorder name, in that order, or null when they are not exactly the abilities `user` has now (each
/// once): a message that names too few, too many, a stranger's or a repeated one is refused.
/proc/ability_order_from_refs(mob/user, list/order)
	if(!islist(order))
		return null
	if(length(order) != length(ordered_abilities(user)))
		return null
	var/list/picked = list()
	for(var/ref in order)
		var/datum/action/entry = handle_get(ref)
		if(!istype(entry) || entry.action_owner() != user || (entry in picked))
			return null
		picked += entry
	return picked

/// The ability in hotkey slot `slot` (1 to ABILITY_HOTKEY_SLOTS) of `user`, or null: the slots are the first abilities of the list that opt in to a hotkey.
/proc/ability_in_slot(mob/user, slot)
	if(!isnum(slot) || slot < 1 || slot > ABILITY_HOTKEY_SLOTS)
		return null
	var/list/abilities = bindable_abilities(user)
	if(slot > length(abilities))
		return null
	return abilities[slot]

// ---- The mob side ----

/// The mob's abilities (what is in the list, or what any of it shows) changed: its Abilities tab is sent again shortly.
/mob/proc/abilities_changed()
	if(!client)
		return
	ability_panel_of(client).queue_push()

/// The state an ability depends on changed (an item was equipped, the mob fell, was cuffed): the tab is refreshed. Called by the items and states
/// whose abilities become usable or not.
/mob/proc/update_mob_action_buttons()
	abilities_changed()

/// The mob's stat or a status (stunned, ...) changed: an item action's availability depends on them (ability_listed()), so the tab is sent again.
/// Only a mob with a player has a tab to refresh.
/mob/proc/abilities_state_wanted(datum/act/A)
	return !!client

/mob/proc/abilities_state_changed(datum/act/A)
	log_input("Ability: [key_name(src)] state changed (stat or status): the Abilities tab is refreshed for what the player can do now.")
	abilities_changed()

/// The capabilities the mob carries changed (`def`, a grant, came or went): the abilities they bring are looked at again (op_ability.dm). A
/// definition whose ops have no button (an observe() hook, a contribution) changes no entry of the list, so the list is not walked for it.
/mob/capabilities_changed(datum/capability/def)
	if(def && !length(op_index_buttons(op_index_of_def(table_of(src), def))))
		return
	sync_op_abilities()

/// Uses `entry` for this mob as from the tab (`via` = "tab") or a hotkey ("slot 3"): the entry's refusal is told to the player, the use is logged.
/mob/proc/use_ability_entry(datum/action/entry, via)
	if(!entry || QDELETED(entry) || entry.action_owner() != src)
		log_input("Input: [key_name(src)] tried to use an ability they do not have ([via]).")
		return FALSE
	if(!checkClickCooldown())
		return FALSE
	setClickCooldown(0.1 SECONDS)
	var/why = entry.ability_refusal()
	if(why)
		to_chat(src, span_warning("[entry.name]: [why]."))
		log_input("Input: [key_name(src)] could not use ability [entry.ability_id()] ([via]): [why].")
		return FALSE
	log_input("Input: [key_name(src)] used ability [entry.ability_id()] ([via]).")
	return entry.Trigger() ? TRUE : FALSE

/// Uses the ability in hotkey slot `slot` of this mob's list. FALSE when the slot is empty.
/mob/proc/use_ability_slot(slot)
	var/datum/action/entry = ability_in_slot(src, slot)
	if(!entry)
		log_input("Input: [key_name(src)] pressed ability slot [slot] with nothing in it.")
		return FALSE
	return use_ability_entry(entry, "slot [slot]")

/// The resources shown at the top of the tab: rows of list("name", "value", "max", "color") ("max" null for a number with no bar). A species, a
/// state or a mob type adds its own.
/mob/proc/ability_resources()
	return list()

/mob/living/ability_resources()
	. = ..()
	if(shadekin)
		. += list(shadekin.ability_resource())

/// The shadekin's energy as a resource row.
/datum/shadekin/proc/ability_resource()
	return list("name" = "Energy", "value" = round(shadekin_get_energy()), "max" = round(shadekin_get_max_energy()), "color" = "#9b6bff")

/// The shadekin's energy changed: the tab shows it (the push coalesces and waits a moment, so a steady gain is not a message per tick).
/datum/shadekin/proc/energy_changed(datum/act/A)
	owner?.abilities_changed()

// ---- The client's panel ----

/client/var/tmp/datum/ability_panel/ability_panel

/// The client's ability panel, made when it is first needed.
/proc/ability_panel_of(client/player)
	RETURN_TYPE(/datum/ability_panel)
	if(!player.ability_panel)
		rel_set(player, nameof(/client::ability_panel), new /datum/ability_panel(player))
	return player.ability_panel

/datum/ability_panel
	/// The client using the panel: a one-sided back view (the client owns the panel).
	var/client/owner

/datum/ability_panel/New(client/owner)
	rel_set(src, nameof(owner), owner)

CAPABILITIES(/datum/ability_panel)
	ref_one(nameof(owner))

/// The client using the panel.
/datum/ability_panel/proc/owner() as /client
	return owner

/// Sends the panel a moment from now; a push already waiting covers this one.
/datum/ability_panel/proc/queue_push()
	if(after_pending(src, "ability_push"))
		return
	after(src, ABILITY_PANEL_PUSH_DELAY, PROC_REF(push), key = "ability_push")

/// Sends the panel's data to the client's stat panel.
/datum/ability_panel/proc/push()
	var/client/player = owner()
	if(!player?.stat_panel?.is_ready())
		log_input("Input: Abilities tab data for [player ? key_name(player) : "nobody"] not sent (stat panel not ready).")
		return
	// The own ops a requirement hid or showed since the last push (sync_op_abilities()): the list is what the player can use now. A change
	// queues one more push, which finds nothing to change.
	var/mob/viewer = player.mob
	if(viewer)
		viewer.sync_op_abilities(null, viewer.op_own_shown_keys())
	// A push whose data is what the tab shows (a resource moved less than its shown rounding) is dropped by the window.
	player.stat_panel.send_message("update_abilities", payload(player.mob), same_key = "update_abilities")

/// The panel's data: the entries in order, with the resources, for `user`.
/datum/ability_panel/proc/payload(mob/user)
	return ability_panel_data(user)

/// The stat panel's message for this panel (a button in the Abilities tab): `action` and its arguments.
/datum/ability_panel/proc/act(action, list/params)
	var/mob/user = owner()?.mob
	if(!user)
		log_input("Input: Abilities tab action '[action]' from [owner() ? key_name(owner()) : "nobody"] who has no mob.")
		return FALSE
	return user.ability_tab_message(action, params)

/// A message of this mob's Abilities tab: `action` ("use": the ability whose handle is `params["ref"]`; "reorder": the refs of the new order) and its
/// parameters, as the page sent them (decoded JSON: a handle is text).
/mob/proc/ability_tab_message(action, list/params)
	if(!islist(params))
		log_input("Input: [key_name(src)] sent an Abilities tab action '[action]' with no parameters.")
		return FALSE
	switch(action)
		if("use")
			var/datum/action/entry = handle_get(params["ref"])
			if(!entry)
				log_input("Input: [key_name(src)] pressed an ability of the tab that is gone (ref [params["ref"]]).")
			return use_ability_entry(entry, "tab")
		if("reorder")
			return client ? ability_panel_of(client).act_reorder(src, params["order"]) : FALSE
	log_input("Input: [key_name(src)] sent unknown Abilities tab action '[action]'.")
	return FALSE

/// The tab dropped an ability into a new place: `order` is the refs of every ability in the new order. It must be exactly the mob's abilities.
/// The order is saved by ability id (kept after the abilities the player does not have now) and logged.
/datum/ability_panel/proc/act_reorder(mob/user, list/order)
	var/list/picked = ability_order_from_refs(user, order)
	if(!picked)
		log_input("Input: [key_name(user)] sent an ability order that is not their abilities.")
		return FALSE
	var/datum/preferences/prefs = user.client?.prefs
	if(!prefs)
		return FALSE
	var/list/saved = ability_order_to_save(picked, prefs.read_preference(/datum/preference/ability_order))
	prefs.write_preference_by_type(/datum/preference/ability_order, saved)
	log_input("Input: [key_name(user)] reordered their abilities: [jointext(ability_ids_of(picked), ", ")].")
	queue_push()
	return TRUE

/// The ability ids of a list of abilities, in its order.
/proc/ability_ids_of(list/abilities)
	. = list()
	for(var/datum/action/entry as anything in abilities)
		. += entry.ability_id()

/// What the tab shows for `user`: "abilities" (the listed entries in the player's order), "resources" and "slots".
/proc/ability_panel_data(mob/user)
	var/list/entries = list()
	var/list/abilities = ordered_abilities(user)
	// The op entries' refusals come from the mob's op menu: read once for the push, not once per entry.
	var/list/menu_rows = null
	for(var/datum/action/op_ability/op_entry in abilities)
		menu_rows = op_menu(user, user, null)
		break
	// The hotkey slots go to the first abilities that opt in to a hotkey, not to whatever stands first.
	var/slot = 0
	for(var/datum/action/entry as anything in abilities)
		var/entry_slot = null
		if(entry.ability_bindable())
			slot++
			if(slot <= ABILITY_HOTKEY_SLOTS)
				entry_slot = slot
		entries += list(ability_entry_data(entry, entry_slot, menu_rows))
	return list("abilities" = entries, "resources" = user ? user.ability_resources() : list(), "slots" = ABILITY_HOTKEY_SLOTS)

/// One entry's data: the fields the tab shows (no picture: the tab is text). `slot` is its hotkey slot, null when it has none.
/proc/ability_entry_data(datum/action/entry, slot, list/menu_rows = null)
	var/toggled = entry.ability_toggled()
	return list(
		"ref" = handle_text(handle_of(entry)), // as text: a handle past a million does not survive a number in json
		"id" = entry.ability_id(),
		"name" = entry.name,
		"desc" = entry.ability_desc(),
		"category" = entry.ability_category,
		"cost" = entry.ability_cost(),
		"cooldown" = entry.ability_cooldown_left(),
		"toggled" = isnull(toggled) ? null : (toggled ? TRUE : FALSE),
		"channel" = entry.ability_channel(),
		"refusal" = entry.ability_refusal(menu_rows),
		"slot" = slot,
	)
