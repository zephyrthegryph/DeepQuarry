/**
 * # The ability list
 *
 * Every mob has one ordered list of abilities (`/mob::actions`), shown as the Abilities tab of the stat panel (ability_panel.dm).
 * An entry is a /datum/action: an item's toggle (flashlight, jetpack, internals), an innate power (a mecha's controls, a xenomorph's
 * spit), an ability op the mob was granted (shadekin phase shift, a cyborg's module toggles: op_ability.dm). A source adds an entry with
 * Grant() when the mob gains the ability and takes it away with Remove() when it is lost; the panel is told at once, nothing polls.
 *
 * What an entry tells the panel: its name, description, icon, category (which source it is), cost, cooldown, whether it is a toggle that is
 * on, the progress of a channel in progress, and whether it can be used now with the reason when it cannot. A subtype overrides the
 * ability_*() procs it has something to say about; state that changes while the entry stays (a toggle flips, a cooldown starts) tells the
 * panel with ability_changed().
 */
/datum/action
	/// The name of the action
	var/name = "Generic Action" as text
	/// The description of what the action does, shown when the player hovers its button
	var/desc //: text|null
	/// The datum the action is attached to (action_target()): if it is deleted, the action is as well. Set in New() via link_to().
	/// PLEASE set a target if you're making an action.
	var/datum/acts_for
	/// Who currently owns the action (action_owner()), and most often who is using it when it is triggered. It can be the same as the
	/// target but is not ALWAYS the same: Grant() and Remove() set and unset it, and the owner being deleted removes the action from them.
	var/mob/granted_to
	/// Flags that will determine of the owner / user of the action can... use the action
	var/check_flags = NONE as num
	/// Which source the ability is: ABILITY_CATEGORY_*. It groups the entry in the Abilities tab.
	var/ability_category = ABILITY_CATEGORY_ITEMS as text

	/// Whether the player may bind a hotkey to this ability: only an ability that opts in has one of the number-key slots
	/// (ability_bindable(), ability_in_slot()). Off by default: a passive, one-off or silly ability gets no key.
	var/ability_hotkey = FALSE as num

	/// This is the file for the icon that appears on the button (null: the target's own appearance)
	var/button_icon = 'icons/mob/actions.dmi'
	/// This is the icon state for the icon that appears on the button
	var/button_icon_state = "default" as text|null

CAPABILITIES(/datum/action)
	ref_one(nameof(acts_for), /datum, on_other_deleted = OTHER_DELETE_ME)
	ref_one(nameof(granted_to), /mob, on_unlink = PROC_REF(owner_unlinked))

/// The datum this action acts for, or null.
/datum/action/proc/action_target() as /datum
	return acts_for

/// The mob this action is granted to, or null.
/datum/action/proc/action_owner() as /mob
	return granted_to

/// The owner link went: when the owner is the one being deleted, the action leaves it.
/datum/action/proc/owner_unlinked(mob/owner) as null
	if(QDELETED(src) || QDELETED(owner))
		Remove(owner)

/// The action leaves its owner when it is deleted.
/datum/action/on_destroy(force as num)
	if(granted_to)
		Remove(granted_to)
	..()

/datum/action/New(Target /*: /datum */)
	link_to(Target)

/// Links the passed target to our action (the action_for relation: its deletion deletes us)
/datum/action/proc/link_to(Target /*: /datum */) as null
	if(Target)
		rel_set(src, nameof(acts_for), Target)

/// From /datum/action/Grant(): (datum/action)
ACTION(mob_granted_action, datum/action/action, FIXED, notice = /datum/notice/mob_granted_action)

/// Grants the action to the passed mob, making it the owner: it joins the mob's ability list.
/datum/action/proc/Grant(mob/grant_to) as null
	if(!grant_to)
		Remove(action_owner())
		return
	var/mob/owner = action_owner()
	if(owner)
		if(owner == grant_to)
			return
		Remove(owner)

	PUBLISH(grant_to, mob_granted_action, action = src)
	rel_set(src, nameof(granted_to), grant_to)
	rel_add(grant_to, nameof(/mob::actions), src)
	if(grant_to.client)
		log_input("Ability: [key_name(grant_to)] gained [ability_id()] ([ability_category]).")
	grant_to.abilities_changed()

/// From /datum/action/Remove(): (datum/action)
ACTION(mob_removed_action, datum/action/action, FIXED, notice = /datum/notice/mob_removed_action)

/// Remove the passed mob from being owner of our action: it leaves the mob's ability list.
/datum/action/proc/Remove(mob/remove_from) as null
	SHOULD_CALL_PARENT(TRUE)

	if(remove_from)
		rel_remove(remove_from, nameof(/mob::actions), src)

	// While the owner relation is being torn down (either end deleted) the edge is already gone.
	var/mob/owner = action_owner() || remove_from
	if(owner)
		PUBLISH(owner, mob_removed_action, action = src)
		rel_set(src, nameof(granted_to), null)
		if(owner.client)
			log_input("Ability: [key_name(owner)] lost [ability_id()] ([ability_category]).")
		owner.abilities_changed()

/// Actually triggers the effects of the action.
/// Called when the ability is used from the Abilities tab or its hotkey, for example.
/datum/action/proc/Trigger(trigger_flags /*: num */) as num
	if(!IsAvailable())
		return FALSE
	return TRUE

/// Whether our action is currently available to use or not
/datum/action/proc/IsAvailable() as num
	var/mob/owner = action_owner()
	if(!owner)
		return FALSE
	if(check_flags & AB_CHECK_RESTRAINED)
		if(owner.restrained())
			return FALSE
	if(check_flags & AB_CHECK_STUNNED)
		if(owner.has_status(STAT_STUNNED))
			return FALSE
	if(check_flags & AB_CHECK_LYING)
		if(owner.lying)
			return FALSE
	if(check_flags & AB_CHECK_CONSCIOUS)
		if(owner.stat)
			return FALSE
	return TRUE

/// The state of the ability changed (a toggle flipped, a cooldown began, its icon changed): the owner's Abilities tab is told.
/datum/action/proc/ability_changed() as null
	var/mob/owner = action_owner()
	owner?.abilities_changed()

// ---- What the Abilities tab shows ----

/// The id that names this ability in a player's saved order and in the hotkey log: the same ability gets the same id every round.
/// Two entries with one id (two flashlights) keep the order they were gained in.
/datum/action/proc/ability_id() as text
	var/datum/target = action_target()
	return target ? "[ability_category]/[type]/[target.type]" : "[ability_category]/[type]"

/// The hover text: the action's description, or its name.
/datum/action/proc/ability_desc() as text
	return desc || name

/// The cost to use it as short text ("40 energy"), or null.
/datum/action/proc/ability_cost() as text
	return null

/// Deciseconds until it can be used again, 0 when it is ready.
/datum/action/proc/ability_cooldown_left() as num
	return 0

/// Null when it is not a toggle, else whether it is on.
/datum/action/proc/ability_toggled() as num
	return null

/// Progress (0 to 1) of what the ability is doing now when it is a channel in progress, or null.
/datum/action/proc/ability_channel() as null
	return null

/// Null when the ability can be used now, else why not (shown greyed on hover). `menu_rows`: the owner's op_menu() rows when the caller has
/// them already (an op's entry reads its refusal there).
/datum/action/proc/ability_refusal(list/menu_rows /*: list(record(key = text, label = text, enabled = num, reason = text|null, id = text, name = text, desc = text|null)) */) as text
	var/mob/owner = action_owner()
	if(!owner)
		return "nobody has this ability"
	if(ability_cooldown_left() > 0)
		return "recharging"
	if(IsAvailable())
		return null
	if((check_flags & AB_CHECK_CONSCIOUS) && owner.stat)
		return "you are not conscious"
	if((check_flags & AB_CHECK_STUNNED) && owner.has_status(STAT_STUNNED))
		return "you are stunned"
	if((check_flags & AB_CHECK_RESTRAINED) && owner.restrained())
		return "you are restrained"
	if((check_flags & AB_CHECK_LYING) && owner.lying)
		return "you cannot do that lying down"
	return "not available now"

/// Whether the Abilities tab lists this entry now. An entry that is not listed is not shown, not numbered, and does not count in the player's
/// order or hotkey slots, until it is listed again (ability_changed() and update_mob_action_buttons() refresh the tab when that may have changed).
/datum/action/proc/ability_listed() as num
	return TRUE

/// Whether the Abilities tab shows this entry (and so numbers it, orders it and gives it a hotkey slot): an ability that belongs to an item (an item action,
/// a carried item's button op) is in the item's Inspect tab (inspect_actions.dm) and in the tab only when it opts in to a hotkey (ability_bindable(): the
/// ones a player uses often), so the slot number it holds is seen. Every other ability, a mob's own, is in the tab.
/datum/action/proc/ability_in_tab() as num
	return TRUE

/// Whether this ability can have a hotkey: it opts in with `ability_hotkey` (an op: a menu(bind =) with a keybinding row, or menu(hotkey = TRUE)).
/datum/action/proc/ability_bindable() as num
	return ability_hotkey
