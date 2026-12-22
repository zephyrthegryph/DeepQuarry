/datum/prompt/number/circuit_numberpad
	var/original_client_ckey //: text|null

/datum/prompt/number/circuit_numberpad/present(mob/user)
	var/datum/tgui_input_number/prompt/box = new(user, question, title || "Number Input", default, isnull(max_value) ? INFINITY : max_value, isnull(min_value) ? 0 : min_value, timeout, !isnull(step), GLOB.tgui_always_state)
	rel_set(box, nameof(box.prompt), src)
	box.tgui_interact(user)
	return box

/datum/prompt/text/circuit_textpad
	var/original_client_ckey //: text|null
