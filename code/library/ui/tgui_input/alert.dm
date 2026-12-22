/**
 * Creates a TGUI alert window and returns the user's response.
 *
 * This proc should be used to create alerts that the caller will wait for a response from.
 * Arguments:
 * * user - The user to show the alert to.
 * * message - The content of the alert, shown in the body of the TGUI window.
 * * title - The of the alert modal, shown on the top of the TGUI window.
 * * buttons - The options that can be chosen by the user, each string is assigned a button on the UI.
 * * timeout - The timeout of the alert, after which the modal will close and qdel itself. Set to zero for no timeout.
 * * autofocus - The bool that controls if this alert should grab window focus.
 */
/proc/tgui_alert(mob/user /*: /mob|/client */, message = "" as text, title as text, list/buttons /*: list(text) */ = list("Ok"), timeout = 0 as num, autofocus = TRUE as num, ui_state /*: /datum/tgui_state */ = GLOB.tgui_always_state) as text
	if (istext(buttons))
		stack_trace("tgui_alert() received text for buttons instead of list")
		return
	if (istext(user))
		stack_trace("tgui_alert() received text for user instead of list")
		return
	if (!istype(user))
		if (istype(user, /client))
			var/client/client = user
			user = client.mob
		else
			return null

	if(isnull(user.client))
		return null

	var/datum/tgui_alert/alert = new(user, message, title, buttons, timeout, autofocus, ui_state)
	alert.tgui_interact(user)
	alert.wait()
	if (alert)
		. = alert.choice
		spent(alert, user)

/**
 * # tgui_alert
 *
 * Datum used for instantiating and using a TGUI-controlled modal that prompts the user with
 * a message and has buttons for responses.
 */
/datum/tgui_alert
	/// The title of the TGUI window
	var/title as text|null
	/// The textual body of the TGUI window
	var/message //: text|null
	/// The list of buttons (responses) provided on the TGUI window
	var/list/buttons //: list(text)
	/// The button that the user has pressed, null if no selection has been made
	var/choice as text|null
	/// The time at which the tgui_modal was created, for displaying timeout progress.
	var/start_time = 0 as num
	/// The lifespan of the tgui_modal, after which the window will close and delete itself.
	var/timeout //: num|null
	/// The bool that controls if this modal should grab window focus
	var/autofocus //: num|null
	/// Boolean field describing if the tgui_modal was closed by the user.
	var/closed as num|null
	/// The TGUI UI state that will be returned in ui_state(). Default: always_state
	var/tmp/datum/tgui_state/state_static

/datum/tgui_alert/New(mob/user, message as text, title as text, list/buttons /*: list(text) */, timeout as num, autofocus as num, datum/tgui_state/ui_state)
	src.autofocus = autofocus
	src.buttons = buttons.Copy()
	src.message = message
	src.title = title
	src.state_static = ui_state
	if (timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)

/**
 * Waits for a user's response to the tgui_modal's prompt before returning. Returns early if
 * the window was closed by the user.
 */
/datum/tgui_alert/proc/wait() as null
	while (!choice && !closed && !QDELETED(src))
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_alert)
	interface("AlertModal")
	ui_shape(autofocus = bool(), buttons = list_of(schema_text()), message = schema_text(), large_buttons = bool(), swapped_buttons = bool(), title = schema_text(), timeout = nullable(num()))
	op("choose", ui_act("choose", arg("choice", schema_text(4096))), then(PROC_REF(ui_act_choose)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))

/datum/tgui_alert/tgui_close(mob/user)
	. = ..()
	closed = TRUE

/datum/tgui_alert/tgui_state(mob/user)
	return state()

/datum/tgui_alert/ui_static_data(datum/act/eval/A)
	var/list/data = list()
	data["autofocus"] = autofocus ? TRUE : FALSE
	data["buttons"] = buttons
	data["message"] = message || ""
	data["large_buttons"] = TRUE
	data["swapped_buttons"] = TRUE
	data["title"] = title || ""
	return data

/// /datum/tgui_alert's window data.
/datum/tgui_alert/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["timeout"] = null
	if(timeout)
		data["timeout"] = CLAMP01((timeout - (world.time - start_time) - 1 SECONDS) / (timeout - 1 SECONDS))
	return data

/datum/tgui_alert/proc/ui_act_choose(datum/act/op/A, choice as text) as num
	if (!(choice in buttons))
		return
	set_choice(choice)
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_alert/proc/ui_act_cancel(datum/act/op/A) as num
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_alert/proc/set_choice(choice as text) as null
	src.choice = choice
	tracked_changed(src, nameof(choice))

/**
 * Creates an asynchronous TGUI alert window with an associated callback.
 *
 * This proc should be used to create alerts that invoke a callback with the user's chosen option.
 * Arguments:
 * * user - The user to show the alert to.
 * * message - The content of the alert, shown in the body of the TGUI window.
 * * title - The of the alert modal, shown on the top of the TGUI window.
 * * buttons - The options that can be chosen by the user, each string is assigned a button on the UI.
 * * then, owner, with - Once a choice is made, after(owner, 0, then, with = with + choice) runs (the shape of after()); a deleted owner or datum argument drops the call.
 * * timeout - The timeout of the alert, after which the modal will close and qdel itself. Disabled by default, can be set to seconds otherwise.
 */
/proc/tgui_alert_async(mob/user /*: /mob|/client */, message = "" as text, title as text, list/buttons /*: list(text) */ = list("Ok"), timeout = 0 as num, autofocus = TRUE as num, ui_state /*: /datum/tgui_state */ = GLOB.tgui_always_state, then = null as text, datum/owner = null, list/with /*: list(/datum|num|text|path|list(json)) */ = null) as null
	PROC_SLOT(then)
	if (istext(buttons))
		stack_trace("tgui_alert() received text for buttons instead of list")
		return
	if (istext(user))
		stack_trace("tgui_alert() received text for user instead of list")
		return
	if (!istype(user))
		if (istype(user, /client))
			var/client/client = user
			user = client.mob
		else
			return null

	if(isnull(user.client))
		return null

	var/datum/tgui_alert/async/alert = new(user, message, title, buttons, timeout, autofocus, ui_state, then, owner, with)
	alert.tgui_interact(user)

/**
 * # async tgui_modal
 *
 * An asynchronous version of tgui_modal to be used with callbacks instead of waiting on user responses.
 */
/datum/tgui_alert/async
	/// Run as after(then_owner, 0, then, with = then_with + choice) once a choice is made. A proc-ref slot field (New()'s slot).
	var/then //: /datum/callback|null
	var/datum/then_owner
	var/list/then_with //: list(/datum|num|text|path|list(json))

CAPABILITIES(/datum/tgui_alert/async)
	ref_one(nameof(then_owner))

/datum/tgui_alert/async/New(mob/user, message, title as text, list/buttons /*: list(text) */, timeout, autofocus, ui_state, then /*: /datum/callback|null */, datum/then_owner, list/then_with /*: list(/datum|num|text|path|list(json)) */)
	PROC_SLOT(then)
	..(user, message, title, buttons, timeout, autofocus, ui_state)
	src.then = then
	if(then_owner)
		rel_set(src, nameof(then_owner), then_owner)
	src.then_with = then_with


/datum/tgui_alert/async/set_choice(choice as text)
	. = ..()
	if(!isnull(src.choice))
		if(then)
			after(then_owner, 0, then, with = (then_with || list()) + list(src.choice))

/datum/tgui_alert/async/wait()
	return

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui_alert/proc/state() as /datum/tgui_state
	return state_static
