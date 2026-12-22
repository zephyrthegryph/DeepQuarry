/datum/tgui_bitfield_input
	var/title as text|null
	// Map of flag name → flag value (the bit constant).
	var/list/bitflags //: list(text = num)
	// Mask of which flags the user is allowed to toggle. Read-only flags
	// are still displayed but their checkbox is disabled.
	var/allowed_edit_field //: num|null
	// Bitfield being edited.
	var/bitset //: num|null
	// Bitfield as it was when the window opened, for the "Cancel" path.
	var/initial_value //: num|null
	var/start_time = 0 as num
	var/timeout //: num|null
	var/submitted = FALSE as num
	var/closed = FALSE as num

/datum/tgui_bitfield_input/New(mob/user, title as text, list/bitflags /*: list(text = num) */, current_value as num, allowed_edit_field as num, timeout as num)
	src.title = title
	src.bitflags = bitflags
	src.bitset = current_value
	src.initial_value = current_value
	src.allowed_edit_field = allowed_edit_field
	if(timeout)
		src.timeout = timeout
		STAMP(src, start_time, CLOCK_WORLD)
		expire(timeout)

/datum/tgui_bitfield_input/proc/wait() as null
	while(!submitted && !closed && !QDELETED(src))
		stoplag(1) // ALLOW(scheduler): tgui_input is the blocking prompt API itself: it waits on the player by design

CAPABILITIES(/datum/tgui_bitfield_input)
	interface("BitfieldInput", state = nameof(GLOB.tgui_always_state))
	ui_shape(title = schema_text(), flags = list_of(row(name = schema_text(), bit = int(), checked = bool(), editable = bool())))
	op("toggle", ui_act("toggle", arg("bit", num())), then(PROC_REF(ui_act_toggle)))
	op("submit", ui_act("submit"), then(PROC_REF(ui_act_submit)))
	op("cancel", ui_act("cancel"), then(PROC_REF(ui_act_cancel)))

/datum/tgui_bitfield_input/ui_title(mob/user)
	return title

/datum/tgui_bitfield_input/tgui_close(mob/user)
	. = ..()
	closed = TRUE

/// /datum/tgui_bitfield_input's window data.
/datum/tgui_bitfield_input/ui_data(datum/act/eval/A)
	var/list/flags /*: list(list(text = num|text)) */ = list()
	for(var/name in bitflags)
		var/bit = bitflags[name]
		flags += list(list(
			"name" = name,
			"bit" = bit,
			"checked" = (bitset & bit) ? TRUE : FALSE,
			"editable" = (allowed_edit_field & bit) ? TRUE : FALSE,
		))
	return list(
		"title" = title || "",
		"flags" = flags,
	)

/datum/tgui_bitfield_input/proc/ui_act_toggle(datum/act/op/A, bit_arg as num) as num
	var/bit = bit_arg
	if(!isnum(bit))
		return
	if(!(allowed_edit_field & bit))
		return
	if(bitset & bit)
		set_bitset(bitset & (~bit))
	else
		set_bitset(bitset | bit)
	return TRUE

/datum/tgui_bitfield_input/proc/ui_act_submit(datum/act/op/A) as num
	submitted = TRUE
	SStgui.close_uis(src)
	return TRUE

/datum/tgui_bitfield_input/proc/ui_act_cancel(datum/act/op/A) as num
	set_bitset(initial_value)
	submitted = FALSE
	closed = TRUE
	SStgui.close_uis(src)
	return TRUE
