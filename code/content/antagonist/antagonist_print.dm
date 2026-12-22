/datum/antagonist/proc/print_player_summary() as num

	if(!length(current_antagonists))
		return FALSE

	var/text = "<br><br>"
	text += span_normal(span_bold("The [length(current_antagonists) == 1 ? "[role_text] was" : "[role_text_plural] were"]:"))
	for(var/datum/mind/P in current_antagonists)
		text += print_player_full(P)
		text += get_special_objective_text(P)
		if(P.ambitions)
			text += "<br>Their goals for today were...<br>"
			text += span_notice("[P.ambitions]")
		if(!length(global_objectives) && P.objectives && P.objectives.len)
			var/failed
			var/num = 1
			for(var/datum/objective/O in P.objectives)
				text += print_objective(O, num)
				if(O.check_completion())
					text += span_green(span_bold("Success!"))
					feedback_add_details(feedback_tag,"[O.type]|SUCCESS")
				else
					text += span_red("Fail.")
					feedback_add_details(feedback_tag,"[O.type]|FAIL")
					failed = TRUE
				num++
			if(failed)
				text += "<br>" + span_red(span_bold("The [role_text] has failed."))
			else
				text += "<br>" + span_green(span_bold("The [role_text] was successful!"))

	if(global_objectives && length(global_objectives))
		text += "<br>"
		text += span_normal("Their objectives were:")
		var/num = 1
		for(var/datum/objective/O in global_objectives)
			text += print_objective(O, num, TRUE)
			num++

	// Display the results.
	to_chat(world, text)

/datum/antagonist/proc/print_objective(datum/objective/O, num as num, append_success as num) as text
	var/text = "<br>" + span_bold("Objective [num]:") + " [O.explanation_text] "
	if(append_success)
		if(O.check_completion())
			text += span_green(span_bold("Success!"))
		else
			text += span_red("Fail.")
	return text

/datum/antagonist/proc/print_player_lite(datum/mind/ply) as text
	var/role = ply.assigned_role ? "\improper[ply.assigned_role]" : "\improper[ply.special_role]"
	var/text = "<br>" + span_bold("[ply.name]") + " (" + span_bold("[ply.key]") + ") as " + span_bold("\a [role]") + " ("
	if(ply.current)
		if(ply.current.stat == DEAD)
			text += "died"
		else if(isNotStationLevel(ply.current.z))
			text += "fled the station"
		else
			text += "survived"
		if(ply.current.real_name != ply.name)
			text += " as " + span_bold("[ply.current.real_name]")
	else
		text += "body destroyed"
	text += ")"

	return text

/datum/antagonist/proc/print_player_full(datum/mind/ply) as text
	var/text = print_player_lite(ply)

	var/TC_uses = FALSE
	var/uplink_true = FALSE
	var/purchases = ""
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(M.mind && M.mind.used_TC)
			TC_uses += M.mind.used_TC
			uplink_true = TRUE
			purchases += get_uplink_purchases(M.mind)
	if(uplink_true)
		text += " (used [TC_uses] TC)"
		if(purchases)
			text += "<br>[purchases]"

	return text

/proc/get_uplink_purchases(datum/mind/M) as text
	var/list/refined_log /*: list(text) */ = new()
	for(var/datum/uplink_item/UI in M.purchase_log)
		refined_log.Add("[LAZYACCESS(M.purchase_log, UI)]x[UI.log_icon()][UI.name]")
	. = english_list(refined_log, nothing_text = "")
