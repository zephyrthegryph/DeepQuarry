/**
 * Creates a TGUI color picker window and returns the user's response.
 *
 * This proc should be used to create a color picker that the caller will wait for a response from.
 * Arguments:
 * * user - The user to show the picker to.
 * * title - The of the picker modal, shown on the top of the TGUI window.
 * * timeout - The timeout of the picker, after which the modal will close and qdel itself. Set to zero for no timeout.
 * * autofocus - The bool that controls if this picker should grab window focus.
 */
/proc/tgui_color_picker(mob/user, message, title, default = "#000000" as text, timeout = 0 as num, autofocus = TRUE as num, ui_state = GLOB.tgui_always_state) as text
	if (!istype(user))
		if (istype(user, /client))
			var/client/client = user
			user = client.mob
		else
			return null

	if(isnull(user.client))
		return null

	// Client does NOT have tgui_input on: Returns regular input
	var/datum/tgui_color_picker/picker = new(user, message, title, default, timeout, autofocus, ui_state)
	picker.tgui_interact(user)
	picker.wait()
	if (picker)
		. = picker.choice
		spent(picker, user)

/**
 * # tgui_color_picker
 *
 * Datum used for instantiating and using a TGUI-controlled color picker.
 */
/datum/tgui_color_picker
	/// The title of the TGUI window
	var/title as text|null
	/// The message to show the user
	var/message //: text|null
	/// The default choice, used if there is an existing value
	var/default //: text|null
	/// The color the user selected, null if no selection has been made
	var/choice as text|null
	/// The time at which the tgui_color_picker was created, for displaying timeout progress.
	var/start_time = 0 as num
	/// The lifespan of the tgui_color_picker, after which the window will close and delete itself.
	var/timeout //: num|null
	/// The bool that controls if this modal should grab window focus
	var/autofocus //: num|null
	/// Boolean field describing if the tgui_color_picker was closed by the user.
	var/closed as num|null
	/// The user's presets
	var/preset_colors as text|null
	/// The TGUI UI state that will be returned in ui_state(). Default: always_state
	var/tmp/datum/tgui_state/state_static

/datum/tgui_color_picker/New(mob/user, message as text, title as text, default /*: text|null */, timeout as num, autofocus as num, datum/tgui_state/ui_state)
	src.autofocus = autofocus
	src.title = title
	src.default = default
	src.message = message
	src.state_static = ui_state
	if (timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)
	if(user)
		src.preset_colors = text_or_null(user.read_preference(/datum/preference/text/preset_colors))

/**
 * Waits for a user's response to the tgui_color_picker's prompt before returning. Returns early if
 * the window was closed by the user.
 */
/datum/tgui_color_picker/proc/wait() as null
	while (!choice && !closed && !QDELETED(src))
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_color_picker)
	interface("ColorPickerModal")
	ui_shape(autofocus = bool(), large_buttons = bool(), swapped_buttons = bool(), title = schema_text(), default_color = schema_text(), message = schema_text(), presets = nullable(schema_text()), timeout = nullable(num()))
	op("submit", ui_act("submit", arg("entry", schema_text(4096))), then(PROC_REF(ui_act_submit)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))
	op("preset", ui_act("preset", arg("color", schema_text(4096)), arg("index", num())), then(PROC_REF(ui_act_preset)))

/datum/tgui_color_picker/tgui_close(mob/user)
	if(user)
		user.write_preference_directly(/datum/preference/text/preset_colors, preset_colors)
	. = ..()
	closed = TRUE

/datum/tgui_color_picker/tgui_state(mob/user)
	return state()

/datum/tgui_color_picker/ui_static_data(datum/act/eval/A)
	. = list()
	.["autofocus"] = autofocus ? TRUE : FALSE
	.["large_buttons"] = TRUE
	.["swapped_buttons"] = FALSE
	.["title"] = title || ""
	.["default_color"] = default || ""
	.["message"] = message || ""

/datum/tgui_color_picker/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["presets"] = preset_colors
	var/list/merged_1 /*: list(text = null|num) */ = ui_data_datum_tgui_color_picker(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/tgui_color_picker's window data.
/datum/tgui_color_picker/proc/ui_data_datum_tgui_color_picker(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = null|num)*/
	. = list()
	.["timeout"] = null
	if(timeout)
		.["timeout"] = max(0, timeout - (world.time - start_time))

/datum/tgui_color_picker/proc/ui_act_submit(datum/act/op/A, entry as text) as num
	var/raw_data = lowertext(entry)
	var/hex = sanitize_hexcolor(raw_data)
	if (!hex)
		return
	set_choice(hex)
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_color_picker/proc/ui_act_cancel(datum/act/op/A) as num
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_color_picker/proc/ui_act_preset(datum/act/op/A, color as text, index_arg as num) as num
	var/raw_data = lowertext(color)
	var/index = index_arg
	var/list/entries /*: list(null|text) */ = splittext(preset_colors, ";")
	while(LAZYLEN(entries) < 20)
		entries += "#FFFFFF"
	if(LAZYLEN(entries) > 20)
		entries.Cut(21)
	var/hex = sanitize_hexcolor(raw_data)
	if (!hex || !isnum(index) || entries[index] == hex)
		return
	entries[index] = hex
	set_preset_colors(entries.Join(";"))
	return TRUE

/datum/tgui_color_picker/proc/set_choice(choice as text) as null
	src.choice = choice
	tracked_changed(src, nameof(choice))

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui_color_picker/proc/state() as /datum/tgui_state
	return state_static
