/**
 * Creates a TGUI input list window and returns the user's response.
 *
 * This proc should be used to create alerts that the caller will wait for a response from.
 * Arguments:
 * * user - The user to show the input box to.
 * * message - The content of the input box, shown in the body of the TGUI window.
 * * title - The title of the input box, shown on the top of the TGUI window.
 * * items - The options that can be chosen by the user, each string is assigned a button on the UI.
 * * default - If an option is already preselected on the UI. Current values, etc.
 * * timeout - The timeout of the input box, after which the menu will close and qdel itself. Set to zero for no timeout.
 */
/proc/tgui_input_list(mob/user, message as text, title = "Select" as text, list/items, default, timeout = 0 as num, ui_state = GLOB.tgui_always_state) as text
	if(!length(items))
		return null
	if (!istype(user))
		if (istype(user, /client))
			var/client/client = user
			user = client.mob
		else
			return null

	if(isnull(user.client))
		return null

	var/datum/tgui_list_input/input = new(user, message, title, items, default, timeout, ui_state)
	if(input.invalid)
		spent(input, user)
		return
	input.tgui_interact(user)
	input.wait()
	if (input)
		. = input.choice
		spent(input, user)

/**
 * # tgui_list_input
 *
 * Datum used for instantiating and using a TGUI-controlled list input that prompts the user with
 * a message and shows a list of selectable options
 */
/datum/tgui_list_input
	/// The title of the TGUI window
	var/title as text|null
	/// The textual body of the TGUI window
	var/message //: text|null
	/// The list of items (responses) provided on the TGUI window
	var/list/items //: list(text|null)
	/// Buttons (strings specifically) mapped to the actual value (e.g. a mob or a verb)
	var/list/items_map //: list(text = json|path|/datum|/client)
	/// The button that the user has pressed, null if no selection has been made
	var/choice as text|null
	/// The default button to be selected
	var/default //: json|path|/datum|/client|null
	/// The time at which the tgui_list_input was created, for displaying timeout progress.
	var/start_time = 0 as num
	/// The lifespan of the tgui_list_input, after which the window will close and delete itself.
	var/timeout //: num|null
	/// Boolean field describing if the tgui_list_input was closed by the user.
	var/closed as num|null
	/// The TGUI UI state that will be returned in ui_state(). Default: always_state
	var/tmp/datum/tgui_state/state_static
	/// Whether the tgui list input is invalid or not (i.e. due to all list entries being null)
	var/invalid = FALSE as num

/datum/tgui_list_input/New(mob/user, message as text, title as text, list/items /*: list(text|null) */, default /*: json|path|/datum|/client|null */, timeout as num, datum/tgui_state/ui_state)
	src.title = title
	src.message = message
	src.items = list()
	src.items_map = list()
	src.default = default
	src.state_static = ui_state
	var/list/repeat_items = list()
	// Gets rid of illegal characters
	var/static/regex/whitelistedWords = regex(@{"([^\u0020-\u8000]+)"})
	for(var/i in items)
		if(!i)
			continue
		var/string_key = whitelistedWords.Replace("[i]", "")
		//avoids duplicated keys E.g: when areas have the same name
		string_key = avoid_assoc_duplicate_keys(string_key, repeat_items)
		LAZYADD(src.items, string_key)
		src.items_map[string_key] = i

	if(length(src.items) == 0)
		invalid = TRUE
	if (timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)

/**
 * Waits for a user's response to the tgui_list_input's prompt before returning. Returns early if
 * the window was closed by the user.
 */
/datum/tgui_list_input/proc/wait() as null
	while (!choice && !closed)
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_list_input)
	interface("ListInputModal")
	ui_shape(init_value = schema_text(), items = list_of(schema_text()), large_buttons = bool(), message = schema_text(), swapped_buttons = bool(), title = schema_text(), timeout = nullable(num()))
	op("submit", ui_act("submit", arg("entry")), then(PROC_REF(ui_act_submit)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))

/datum/tgui_list_input/tgui_close(mob/user)
	. = ..()
	closed = TRUE

/datum/tgui_list_input/tgui_state(mob/user)
	return state()

/datum/tgui_list_input/ui_static_data(datum/act/eval/A)
	var/list/data = list()
	data["init_value"] = "[default || items[1]]"
	data["items"] = items
	data["large_buttons"] = TRUE
	data["message"] = message || ""
	data["swapped_buttons"] = TRUE
	data["title"] = title || ""
	return data

/// /datum/tgui_list_input's window data.
/datum/tgui_list_input/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["timeout"] = null
	if(timeout)
		data["timeout"] = clamp((timeout - (world.time - start_time) - 1 SECONDS) / (timeout - 1 SECONDS), 0, 1)
	return data

/datum/tgui_list_input/proc/ui_act_submit(datum/act/op/A, entry) as num
	if (!(entry in items))
		return
	set_choice(items_map[entry])
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_list_input/proc/ui_act_cancel(datum/act/op/A) as num
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_list_input/proc/set_choice(choice as text) as null
	src.choice = choice
	tracked_changed(src, nameof(choice))

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui_list_input/proc/state() as /datum/tgui_state
	return state_static
