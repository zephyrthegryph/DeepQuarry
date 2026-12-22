/**
 * Clicks into the op engine (doc/rewrite/interactions.md §7). The input adapters' Use and Alternate, the
 * tool_act path and the category keys come here: the op engine (code/engine/parts/resolve.dm) resolves the
 * click among the target's, the held item's and the actor's ops. What no op answers falls back to the
 * caller's legacy handlers.
 */

/**
 * Runs the op a click reaches. Returns INTERACTION_TRY_RAN when an op ran or started, INTERACTION_TRY_BLOCKED
 * when the op the click reached refused (the actor was told why), or null when no op answers: the caller then
 * falls back to the legacy handlers. `quality` limits it to ops of that tool quality (the tool_act path);
 * `no_tool` to ops needing no tool (the generic path).
 */
/proc/try_interaction(mob/actor, atom/target, obj/item/held, action as text, quality as text, no_tool = FALSE as num) as text
	if(!actor || !target)
		return null
	return try_engine(actor, target, held, action, quality, no_tool)

/// A call's click through the op engine (op_resolve_click()): INTERACTION_TRY_RAN when an op ran or started, INTERACTION_TRY_BLOCKED when the winner refused,
/// null when no op took it (or the inbox resolved this click already).
/proc/try_engine(mob/actor, atom/target, obj/item/held, action as text, quality as text, no_tool as num) as text
	if(GLOB.op_click_resolved[handle_of(actor)])
		return null
	var/gesture = gesture_of_action(action, quality)
	if(isnull(gesture) || !(op_has_ops(target) || op_has_ops(held) || op_has_click_ops(actor)))
		return null
	var/datum/op_result/result = op_resolve_click(actor, target, held, gesture, ORIGIN_CLICK, FALSE, TRUE, quality, no_tool)
	if(!result)
		return null
	return result.outcome == ACT_REFUSED ? INTERACTION_TRY_BLOCKED : INTERACTION_TRY_RAN

/// The gesture an input action (INPUT_ACTION_USE / INPUT_ACTION_ALTERNATE, with or without a tool quality:
/// the secondary click of a tool) stands for; null for actions that are not gestures.
/proc/gesture_of_action(action as text, quality as text) as text
	switch(action)
		if(INPUT_ACTION_USE)
			return GESTURE_CLICK
		if(INPUT_ACTION_ALTERNATE)
			return quality ? GESTURE_RIGHT : GESTURE_ALT
		if(INPUT_ACTION_ALTERNATE_SECONDARY)
			return GESTURE_ALT_RIGHT
	return null

/// The tool_act path: the base *_act procs end here, so subtype overrides that call ..() reach it.
/// `secondary` (right-click tool use) resolves the quality's secondary click instead of its plain one.
/atom/proc/interaction_tool_act(mob/user, obj/item/tool, quality as text, secondary = FALSE as num) as num
	switch(try_interaction(user, src, tool, secondary ? INPUT_ACTION_ALTERNATE : INPUT_ACTION_USE, quality))
		if(INTERACTION_TRY_RAN)
			return ITEM_INTERACT_SUCCESS
		if(INTERACTION_TRY_BLOCKED)
			return ITEM_INTERACT_BLOCKING
	return NONE

/// The gesture a category key stands for: the toggle, open and eject keys are the three intents of an Alt-click (GESTURE_KEY_*); the other
/// categories have none.
/proc/gesture_of_category(category as text) as text
	switch(category)
		if(INTERACTION_CAT_TOGGLE)
			return GESTURE_KEY_TOGGLE
		if(INTERACTION_CAT_OPEN)
			return GESTURE_KEY_OPEN
		if(INTERACTION_CAT_EJECT)
			return GESTURE_KEY_EJECT
	return null

/**
 * A category key on `target`: the toggle, open and eject keys run the op an Alt-click would for that one intent (INTENT_TOGGLE, INTENT_OPEN,
 * INTENT_EJECT), with what the actor holds. TRUE when an op ran or started, or refused (the actor was told why). A category no op answers, or
 * a target with nothing of it, tells the player there is nothing of that category there and returns FALSE.
 */
/proc/try_interaction_category(mob/actor, atom/target, category as text) as num
	if(!actor || !target)
		return FALSE
	var/gesture = gesture_of_category(category)
	var/obj/held = actor.held_for_ops()
	if(gesture && (op_has_ops(target) || op_has_ops(held)))
		var/datum/op_result/result = op_resolve_click(actor, target, held, gesture, ORIGIN_CLICK, TRUE)
		if(result)
			log_input("Input: [key_name(actor)]'s [category] key on [target] ([target.type]) ran [result.key || "an op"] ([result.outcome == ACT_REFUSED ? "refused" : "ran"]).")
			return TRUE
	log_input("Input: [key_name(actor)]'s [category] key on [target] ([target.type]) reached no op.")
	to_chat(actor, span_notice("There is nothing to [category] on \the [target]."))
	return FALSE

/**
 * Reach for a physical route: adjacent; or a silicon the target lets use it remotely (its silicon_hand() op).
 */
/proc/interaction_reach(mob/actor, atom/target, obj/item/held) as num
	if(!actor || !target)
		return FALSE
	if(actor.Adjacent(target))
		return TRUE
	if(issilicon(actor) && op_plan_for(target, "silicon_hand"))
		return TRUE
	return FALSE

/// Requirement clause: the actor is alive, conscious and not incapacitated (the old verbs' usr checks).
/proc/actor_may_act(mob/actor, atom/target, obj/item/held) as num
	READS_FROM(actor)
	if(!isliving(actor))
		return FALSE
	return !actor.incapacitated()

/// Called on the target after a player (or program) changed it through its window. Types whose scheduled work depends on
/// their settings wake here (a machine's step, a refinery line).
/atom/proc/interaction_ran(mob/actor) as null
	return

/// Where afterattack() used to be called from a click.
/proc/after_click(obj/item/holder, atom/target, mob/user, proximity_flag as num, click_parameters as text, stance = I_HURT as text) as null
	holder.afterattack(target, user, proximity_flag, click_parameters, stance)
