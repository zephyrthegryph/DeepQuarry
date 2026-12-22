/// Window for tgui_input_checkboxes
/datum/tgui_checkbox_input
	/// Title of the window
	var/title as text|null
	/// Message to display
	var/message //: text|null
	/// List of items to display
	var/list/items //: list(text)
	/// List of selected items
	var/list/choices //: list(text)
	/// Time when the input was created
	var/start_time = 0 as num
	/// Timeout for the input
	var/timeout //: num|null
	/// Whether the input was closed
	var/closed as num|null
	/// Minimum number of checkboxes that must be checked
	var/min_checked //: num|null
	/// Maximum number of checkboxes that can be checked
	var/max_checked //: num|null
	/// The TGUI UI state that will be returned in ui_state(). Default: always_state
	var/tmp/datum/tgui_state/state_static

/datum/tgui_checkbox_input/New(mob/user, message as text, title as text, list/items /*: list(text) */, min_checked as num, max_checked as num, timeout as num, datum/tgui_state/ui_state)
	src.title = title
	src.message = message
	src.items = items.Copy()
	src.min_checked = min_checked
	src.max_checked = max_checked
	src.state_static = ui_state

	if (timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)

/datum/tgui_checkbox_input/proc/wait() as null
	while (!closed && !QDELETED(src))
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_checkbox_input)
	interface("CheckboxInput")
	ui_shape(items = list_of(schema_text()), min_checked = int(), max_checked = int(), large_buttons = bool(), message = schema_text(), swapped_buttons = bool(), title = schema_text(), timeout = nullable(num()))
	op("submit", ui_act("submit", arg("entry")), then(PROC_REF(ui_act_submit)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))

/datum/tgui_checkbox_input/tgui_close(mob/user)
	. = ..()
	closed = TRUE

/datum/tgui_checkbox_input/tgui_state(mob/user)
	return state()

/// /datum/tgui_checkbox_input's window data.
/datum/tgui_checkbox_input/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num) */ = list()
	data["timeout"] = null

	if(timeout)
		data["timeout"] = CLAMP01((timeout - (world.time - start_time) - 1 SECONDS) / (timeout - 1 SECONDS))

	return data

/datum/tgui_checkbox_input/ui_static_data(datum/act/eval/A)
	var/list/data = list()

	data["items"] = items
	data["min_checked"] = min_checked
	data["max_checked"] = max_checked
	data["large_buttons"] = TRUE
	data["message"] = message || ""
	data["swapped_buttons"] = TRUE
	data["title"] = title || ""

	return data

/datum/tgui_checkbox_input/proc/ui_act_submit(datum/act/op/A, entry) as num
	if(!isnull(entry) && !islist(entry))
		return FALSE
	var/list/selections = entry
	if(length(selections) >= min_checked && length(selections) <= max_checked)
		var/list/valid_selections = list()
		for(var/raw_entry in selections)
			if(raw_entry in items)
				valid_selections += raw_entry
		set_choices(valid_selections)
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_checkbox_input/proc/ui_act_cancel(datum/act/op/A) as num
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_checkbox_input/proc/set_choices(list/selections) as null
	src.choices = selections.Copy()
	tracked_changed(src, nameof(choices))

/// A shared (registered) definition/flyweight: never cleared.
/datum/tgui_checkbox_input/proc/state() as /datum/tgui_state
	return state_static
