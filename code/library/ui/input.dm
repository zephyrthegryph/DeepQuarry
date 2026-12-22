// The engine queues window input; the presentation library supplies tgui dispatch.
/datum/tgui/input_window_action(action as text, list/payload /*: list(text = json) */, datum/state)
	return on_act_message(action, payload, state)

/// Queued input and delayed completions belong to one user and one acquisition.
/datum/tgui/proc/current_command(list/receipt /*: list(text = json) */) as num
	var/datum/tgui_window/shell = window()
	return !closing && shell && shell.locked_by() == src && user && shell.client()?.mob == user && handle_get(receipt["actor"]) == user && shell.generation == receipt["generation"] && shell.document_id == receipt["document"]

/datum/tgui/input_window_result(list/receipt, outcome as num)
	if(!current_command(receipt))
		return
	var/datum/tgui_window/shell = window()
	var/result = "refused"
	if(isnull(outcome))
		result = "waiting"
	else if(outcome == ACT_COMMITTED || outcome == ACT_REPLACED)
		result = "committed"
	else if(outcome == ACT_DECLINED)
		result = "cancelled"
	shell.send_message("command/result", list("generation" = shell.generation, "request" = receipt["request"], "state" = result, "revision" = shell.snapshot_revision))
