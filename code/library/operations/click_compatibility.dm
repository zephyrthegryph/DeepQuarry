/datum/input_event/click/publish_compatibility_click()
	PUBLISH(target, click, location = location, control = control, params = params, user = actor)

/mob/op_compatibility_click(atom/target, params as text)
	return ClickOn(target, params)

/mob/op_click_params(params as text)
	return interaction_set_click_params(src, params)

/// Click parameters of the click each actor is inside (an item's swing, a drag), so an effect can place precisely: interaction_click_params().
/// handle_of(actor) -> params: a handle, so an actor deleted inside its click leaves nothing holding it.
GLOBAL_ALIST_EMPTY(interaction_entry_click_params) //: alist(num|text = text)

/// Sets `actor`'s click parameters (null clears them); returns the previous value to restore.
/proc/interaction_set_click_params(mob/actor, params as text) as text
	if(!actor)
		return null
	var/actor_h = handle_of(actor) || entity_handle_of(actor)
	if(!actor_h)
		return null
	. = GLOB.interaction_entry_click_params[actor_h]
	if(params)
		GLOB.interaction_entry_click_params[actor_h] = params
	else
		if(GLOB.interaction_entry_click_params)
			GLOB.interaction_entry_click_params -= actor_h

/// The click parameters of the click `actor` is inside, or null.
/proc/interaction_click_params(mob/actor) as text
	return actor ? GLOB.interaction_entry_click_params[entity_handle_of(actor)] : null
