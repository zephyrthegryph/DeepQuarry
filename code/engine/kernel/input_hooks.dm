// The inbox schedules input; downstream implementations perform gameplay dispatch.
/client/proc/input_topic(hsrc, href, list/href_list /*: list(text = text) */) as num
	return

/mob/proc/input_say(message as text) as num
	return

/// The mob's player did something (any input the inbox takes, a step): a mob marked away comes back (/mob/living).
/mob/proc/input_activity() as null
	return

/mob/proc/input_point(atom/target) as num
	return

/client/proc/input_key_loop() as null
	return

/// A double click on `target` (the actor is src).
/mob/proc/input_double_click(atom/target, params as text) as null
	return

/// The mouse wheel over `target`.
/mob/proc/input_wheel(atom/target, delta_x /*: num */, delta_y /*: num */, params as text) as null
	return

/// The mouse entering `target`.
/mob/proc/input_hover(atom/target, params as text) as null
	return

/// Release the hover only if it still belongs to this target.
/mob/proc/input_hover_exit(atom/target) as null
	return

/// A press on `target` that declares a tooltip.
/mob/proc/input_pressed(atom/target, params as text) as null
	return

/// The client's mouse: INPUT_MOUSE_DOWN / UP on `target`, INPUT_MOUSE_DRAG from `target` over `over`.
/mob/proc/input_client_mouse(kind as text, atom/target, atom/over, params as text) as null
	return

/// world.Reboot() as `actor` (null: asked server-side). Returns TRUE when the native reboot goes on.
/world/proc/input_reboot(mob/actor, reason as text, fast_track) as num
	return TRUE

/// A link that reached this datum's own Topic(), answered as `user` (null: a server-side call). TRUE when an op took it.
/datum/proc/input_topic_dispatch(mob/user, list/href_list /*: list(text = text) */) as num
	return null

/// A client's inbox refused an input (over its hard cap or its rate limit), the first of a burst: staff are told, with the ckey (`kind` is the event's key,
/// `why` what it ran into). The engine has logged it already.
/world/proc/input_flood_report(mob/actor, kind, why) as null
	return

/// A click the client sent, before it goes on to the clicked atom: TRUE lets it go on, FALSE ends it (a click over the client's limits).
/client/proc/input_click_allowed(atom/object, atom/location, control as text, params as text) as num
	return TRUE

/// A drag-and-drop the client sent: TRUE when something took it before the dragged atom's MouseDrop() (the build mode's map drag).
/client/proc/input_map_drop(start_object /*: /atom */, end_object /*: /atom */, start_location /*: /atom */, end_location /*: /atom */, start_control as text, end_control as text, params as text) as num
	return FALSE

/// Pointer motion is presentation-only. Never queue it as a new interaction.
/client/proc/input_cursor(atom/target, params as text, leaving = FALSE as num) as null
	return
