/**
 * Creates a TGUI window with a text input. Returns the user's response.
 *
 * This proc should be used to create windows for text entry that the caller will wait for a response from.
 *
 * Arguments:
 * * user - The user to show the text input to.
 * * message - The content of the text input, shown in the body of the TGUI window.
 * * title - The title of the text input modal, shown on the top of the TGUI window.
 * * default - The default (or current) value, shown as a placeholder.
 * * max_length - Specifies a max length for input. MAX_MESSAGE_LEN is default (4096)
 * * multiline -  Bool that determines if the input box is much larger. Good for large messages, laws, etc.
 * * encode - Toggling this determines if input is filtered via html_encode. Setting this to FALSE gives raw input.
 * * timeout - The timeout of the textbox, after which the modal will close and qdel itself. Set to zero for no timeout.
 */
/// A name-length answer is a name: strip its % (strip_name_tokens()).
/proc/tgui_text_name_filter(text as text, max_length as num) as text
	if(max_length && max_length <= MAX_NAME_LEN)
		return strip_name_tokens(text)
	return text

/proc/tgui_input_text(mob/user, message = "" as text, title = "Text Input" as text, default, max_length = MAX_TGUI_INPUT as num, multiline = FALSE as num, encode = TRUE as num, timeout = 0 as num, prevent_enter = FALSE as num, ui_state = GLOB.tgui_always_state) as text // 130k limit due to chunking limit... if we need longer that needs fixing
	if (!istype(user))
		if (istype(user, /client))
			var/client/client = user
			user = client.mob
		else
			return null

	if(isnull(user.client))
		return null

	// Client does NOT have tgui_input on: Returns regular input
	var/datum/tgui_input_text/text_input = new(user, message, title, default, max_length, multiline, encode, timeout, ui_state)
	text_input.tgui_interact(user)
	text_input.wait()
	if (text_input)
		. = text_input.entry
		spent(text_input, user)

/**
 * tgui_input_text
 *
 * Datum used for instantiating and using a TGUI-controlled text input that prompts the user with
 * a message and has an input for text entry.
 */
/datum/tgui_input_text
	/// Boolean field describing if the tgui_input_text was closed by the user.
	var/closed as num|null
	/// The default (or current) value, shown as a default.
	var/default //: text|null
	/// Whether the input should be stripped using html_encode
	var/encode //: num|null
	/// The entry that the user has return_typed in.
	var/entry as text|null
	/// The maximum length for text entry
	var/max_length //: num|null
	/// The prompt's body, if any, of the TGUI window.
	var/message //: text|null
	/// Multiline input for larger input boxes.
	var/multiline //: num|null
	/// The time at which the text input was created, for displaying timeout progress.
	var/start_time = 0 as num
	/// The lifespan of the text input, after which the window will close and delete itself.
	var/timeout //: num|null
	/// The title of the TGUI window
	var/title as text|null
	/// The TGUI UI state that will be returned in ui_state(). Default: always_state
	var/tmp/datum/tgui_state/state_static

/datum/tgui_input_text/New(mob/user, message as text, title as text, default /*: text|null */, max_length as num, multiline as num, encode as num, timeout as num, datum/tgui_state/ui_state)
	src.default = default
	src.encode = encode
	src.max_length = max_length
	src.message = message
	src.multiline = multiline
	src.title = title
	src.state_static = ui_state
	if (timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)

/**
 * Waits for a user's response to the tgui_text_input's prompt before returning. Returns early if
 * the window was closed by the user.
 */
/datum/tgui_input_text/proc/wait() as null
	while (!entry && !closed && !QDELETED(src))
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_input_text)
	interface("TextInputModal")
	ui_shape(large_buttons = bool(), max_length = nullable(num()), message = schema_text(), multiline = bool(), placeholder = schema_text(), swapped_buttons = bool(), title = schema_text(), spellcheck = bool(), timeout = nullable(num()))
	op("submit", ui_act("submit", arg("entry", schema_text(4096))), then(PROC_REF(ui_act_submit)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))

/datum/tgui_input_text/tgui_close(mob/user)
	. = ..()
	closed = TRUE

/datum/tgui_input_text/tgui_state(mob/user)
	return state()

/datum/tgui_input_text/ui_static_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data /*: list(text = null|num|text) */ = list()
	data["large_buttons"] = TRUE
	data["max_length"] = max_length || null
	data["message"] = message || ""
	data["multiline"] = multiline ? TRUE : FALSE
	data["placeholder"] = default || "" // Default is a reserved keyword
	data["swapped_buttons"] = TRUE
	data["title"] = title || ""
	data["spellcheck"] = user.read_preference(/datum/preference/toggle/tgui_use_spellcheck)
	return data

/// /datum/tgui_input_text's window data.
/datum/tgui_input_text/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["timeout"] = null
	if(timeout)
		data["timeout"] = clamp((timeout - (world.time - start_time) - 1 SECONDS) / (timeout - 1 SECONDS), 0, 1)
	return data

/datum/tgui_input_text/proc/ui_act_submit(datum/act/op/A, entry as text) as num
	var/mob/user = A.actor
	if(max_length)
		if(length(entry) > max_length)
			CRASH("[user] typed a text string longer than the max length")
		if(encode && (length(html_encode(entry)) > max_length))
			to_chat(user, span_notice("Your message was clipped due to special character usage."))
	set_entry(entry)
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_input_text/proc/ui_act_cancel(datum/act/op/A) as num
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/**
 * Sets the return value for the tgui text proc.
 * If html encoding is enabled, the text will be encoded.
 * This can sometimes result in a string that is longer than the max length.
 * If the string is longer than the max length, it will be clipped.
 */
/datum/tgui_input_text/proc/set_entry(entry as text) as null
	if(!isnull(entry))
		var/converted_entry = encode ? html_encode(entry) : entry
		if(max_length && max_length <= MAX_NAME_LEN)
			converted_entry = strip_name_tokens(converted_entry)
		src.entry = trim(converted_entry, PREVENT_CHARACTER_TRIM_LOSS(max_length))
		tracked_changed(src, nameof(entry))

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui_input_text/proc/state() as /datum/tgui_state
	return state_static
