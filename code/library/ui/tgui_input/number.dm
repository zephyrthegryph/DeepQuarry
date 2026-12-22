/**
 * Creates a TGUI window with a number input. Returns the user's response as num | null.
 *
 * This proc should be used to create windows for number entry that the caller will wait for a response from.
 * If tgui fancy chat is turned off: Will return a normal input. If a max or min value is specified, will
 * validate the input inside the UI and ui_act.
 *
 * Arguments:
 * * user - The user to show the number input to.
 * * message - The content of the number input, shown in the body of the TGUI window.
 * * title - The title of the number input modal, shown on the top of the TGUI window.
 * * default - The default (or current) value, shown as a placeholder. Users can press refresh with this.
 * * max_value - Specifies a maximum value. If none is set, any number can be entered. Pressing "max" defaults to 1000.
 * * min_value - Specifies a minimum value. Often 0.
 * * timeout - The timeout of the number input, after which the modal will close and qdel itself. Set to zero for no timeout.
 * * round_value - whether the inputted number is rounded down into an integer.
 */
/proc/tgui_input_number(mob/user, message as text, title = "Number Input" as text, default = 0 as num, max_value /*: num */ = INFINITY, min_value = 0 as num, timeout = 0 as num, round_value = TRUE as num, ui_state = GLOB.tgui_always_state) as num
	if (!istype(user))
		if (istype(user, /client))
			var/client/client = user
			user = client.mob
		else
			return null

	if (isnull(user.client))
		return null

	// Client does NOT have tgui_input on: Returns regular input
	var/datum/tgui_input_number/number_input = new(user, message, title, default, max_value, min_value, timeout, round_value, ui_state)
	number_input.tgui_interact(user)
	number_input.wait()
	if (number_input)
		. = number_input.entry
		spent(number_input, user)

/**
 * # tgui_input_number
 *
 * Datum used for instantiating and using a TGUI-controlled number input that prompts the user with
 * a message and has an input for number entry.
 */
/datum/tgui_input_number
	/// Boolean field describing if the tgui_input_number was closed by the user.
	var/closed as num|null
	/// The default (or current) value, shown as a default. Users can press reset with this.
	var/default //: num|null
	/// The entry that the user has return_typed in.
	var/entry as num|null
	/// The maximum value that can be entered.
	var/max_value //: num|null
	/// The prompt's body, if any, of the TGUI window.
	var/message //: text|null
	/// The minimum value that can be entered.
	var/min_value //: num|null
	/// Whether the submitted number is rounded down into an integer.
	var/round_value //: num|null
	/// The time at which the number input was created, for displaying timeout progress.
	var/start_time = 0 as num
	/// The lifespan of the number input, after which the window will close and delete itself.
	var/timeout //: num|null
	/// The title of the TGUI window
	var/title as text|null
	/// The TGUI UI state that will be returned in ui_state(). Default: always_state
	var/tmp/datum/tgui_state/state_static

/datum/tgui_input_number/New(mob/user, message as text, title as text, default /*: num|null */, max_value as num, min_value as num, timeout as num, round_value as num, datum/tgui_state/ui_state)
	src.default = default
	src.max_value = max_value
	src.message = message
	src.min_value = min_value
	src.title = title
	src.round_value = round_value
	src.state_static = ui_state
	if (timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)
	/// Checks for empty numbers - bank accounts, etc.
	if(max_value == 0)
		src.min_value = 0
		if(default)
			src.default = 0
	/// Sanity check
	if(default < min_value)
		src.default = min_value
	if(default > max_value)
		CRASH("Default value is greater than max value.")

/**
 * Waits for a user's response to the tgui_input_number's prompt before returning. Returns early if
 * the window was closed by the user.
 */
/datum/tgui_input_number/proc/wait() as null
	while (!entry && !closed && !QDELETED(src))
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_input_number)
	interface("NumberInputModal")
	ui_shape(init_value = num(), large_buttons = bool(), max_value = num(), message = schema_text(), min_value = num(), swapped_buttons = bool(), title = schema_text(), round_value = bool(), timeout = nullable(num()))
	op("submit", ui_act("submit", arg("entry", num())), then(PROC_REF(ui_act_submit)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))

/datum/tgui_input_number/tgui_close(mob/user)
	. = ..()
	closed = TRUE

/datum/tgui_input_number/tgui_state(mob/user)
	return state()

/datum/tgui_input_number/ui_static_data(datum/act/eval/A)
	var/list/data /*: list(text = num|text) */ = list()
	data["init_value"] = default // Default is a reserved keyword
	data["large_buttons"] = TRUE
	data["max_value"] = max_value
	data["message"] = message || ""
	data["min_value"] = min_value
	data["swapped_buttons"] = TRUE
	data["title"] = title || ""
	data["round_value"] = round_value ? TRUE : FALSE
	return data

/// /datum/tgui_input_number's window data.
/datum/tgui_input_number/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["timeout"] = null
	if(timeout)
		data["timeout"] = CLAMP01((timeout - (world.time - start_time) - 1 SECONDS) / (timeout - 1 SECONDS))
	return data

/datum/tgui_input_number/proc/ui_act_submit(datum/act/op/A, entry as num) as num
	var/mob/user = A.actor
	if(!isnum(entry))
		CRASH("A non number was input into tgui input number by [user]")
	var/choice = round_value ? round(entry) : entry
	if(choice > max_value)
		CRASH("A number greater than the max value was input into tgui input number by [user]")
	if(choice < min_value)
		CRASH("A number less than the min value was input into tgui input number by [user]")
	set_entry(choice)
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_input_number/proc/ui_act_cancel(datum/act/op/A) as num
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_input_number/proc/set_entry(entry as num) as null
	src.entry = entry
	tracked_changed(src, nameof(entry))

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui_input_number/proc/state() as /datum/tgui_state
	return state_static
