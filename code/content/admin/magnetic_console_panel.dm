// Magnetic Control Console — structured TGUI.
//
// Re-opens /obj/machinery/magnetic_controller with proper TGUI hooks
// instead of the legacy admin_log_show HTML body. Per-magnet rows are
// structured; all actions dispatch through tgui_act to the existing
// Topic-handler logic.

// The upstream /obj/machinery/magnetic_controller/attack_hand is
// modified (see code/game/machinery/magnet.dm) to call tgui_interact
// directly instead of the legacy HTML body.

CAPABILITIES(/obj/machinery/magnetic_controller)
	setup(PROC_REF(link_magnets))
	configure(uses_power(idle = 45))
	on_change(proc_value(PROC_REF(emagged)), ANY, then(PROC_REF(reset_path_repeat)))
	on_change(nameof(density), ANY, then(PROC_REF(reset_path_repeat)))
	on_change(nameof(use_power), ANY, then(PROC_REF(reset_path_repeat)))
	every(PROC_REF(magnet_delay), then(PROC_REF(magnet_move_step)), when = all_of(nameof(path_moving), not(nameof(path_stopped))))
	on_change(nameof(path_moving), ANY, then(PROC_REF(reset_path_repeat)))
	started_work(step = PROC_REF(work_step), wakes_on = list(STAT_OPERABLE), unpowered = TRUE)
	interface("MagneticConsole", title = "Magnetic Control Console", state = nameof(GLOB.tgui_default_state))
	ui_shape(autolink = bool(), frequency = num(), code = num(), speed = num(), path = schema_text(), moving = bool(), magnets = list_of(row(index = int(), ref = num(), on = bool(), electricity_level = num(), magnetic_field = num())))
	without("ui_open")
	op("set_frequency", ui_act("set_frequency"), then(PROC_REF(ui_act_set_frequency)))
	op("set_code", ui_act("set_code"), then(PROC_REF(ui_act_set_code)))
	op("probe", ui_act("probe"), then(PROC_REF(ui_act_probe)))
	op("toggle_power", ui_act("toggle_power"), then(PROC_REF(ui_act_toggle_power)))
	op("elec_minus", ui_act("elec_minus"), then(PROC_REF(ui_act_elec_minus)))
	op("elec_plus", ui_act("elec_plus"), then(PROC_REF(ui_act_elec_plus)))
	op("mag_minus", ui_act("mag_minus"), then(PROC_REF(ui_act_mag_minus)))
	op("mag_plus", ui_act("mag_plus"), then(PROC_REF(ui_act_mag_plus)))
	op("speed_minus", ui_act("speed_minus"), then(PROC_REF(ui_act_speed_minus)))
	op("speed_plus", ui_act("speed_plus"), then(PROC_REF(ui_act_speed_plus)))
	op("set_path", ui_act("set_path"), needs(req(PROC_REF(path_prompt_ready), because = MSG(magnet/path_unavailable))), asks(/datum/prompt/text, step = "path", fields = list("question" = "Please define a new path!", "default" = computed(PROC_REF(path_prompt_default)), "max_len" = MAX_MESSAGE_LEN, "ask_flags" = ASK_CAPABLE, "timeout" = 0)), then(PROC_REF(ui_act_set_path)))
	op("toggle_moving", ui_act("toggle_moving"), then(PROC_REF(ui_act_toggle_moving)))
	op("open", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Use"), then(PROC_REF(interaction_open)))
	ref_one(nameof(radio_connection), /datum/radio_frequency)
	ref_many(nameof(magnets))

/obj/machinery/magnetic_controller/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["frequency"] = frequency
	data["code"] = code
	data["speed"] = speed
	data["path"] = path
	var/list/merged_1 /*: list(text = list(list(text = null|num|text))|num) */ = ui_data_obj_machinery_magnetic_controller(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/magnetic_controller's window data.
/obj/machinery/magnetic_controller/proc/ui_data_obj_machinery_magnetic_controller(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = null|num|text))|num)*/
	var/list/data /*: list(text = list(list(text = null|num|text))|num) */ = list()
	data["autolink"] = !!autolink
	data["moving"] = !!path_moving

	var/list/magnet_rows /*: list(list(text = null|num|text)) */ = list()
	var/i = 0
	for(var/obj/machinery/magnetic_module/M in magnets)
		i++
		magnet_rows += list(list(
			"index" = i,
			"ref" = handle_of(M),
			"on" = !!M.on,
			"electricity_level" = M.electricity_level,
			"magnetic_field" = M.magnetic_field,
		))
	data["magnets"] = magnet_rows
	return data

/obj/machinery/magnetic_controller/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!operable())
		return FALSE
	if(!user)
		return FALSE
	user.set_machine(src)
	add_fingerprint(user)
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_set_frequency(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_operation(user, "setfreq")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_set_code(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	// Legacy panel used the same "setfreq" handler for both.
	magnet_operation(user, "setfreq")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_probe(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_operation(user, "probe")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_toggle_power(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_radio_op(user, "togglepower")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_elec_minus(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_radio_op(user, "minuselec")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_elec_plus(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_radio_op(user, "pluselec")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_mag_minus(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_radio_op(user, "minusmag")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_mag_plus(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_radio_op(user, "plusmag")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_speed_minus(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_operation(user, "minusspeed")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_speed_plus(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_operation(user, "plusspeed")
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_set_path(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	magnet_path_entered(A)
	return TRUE

/obj/machinery/magnetic_controller/proc/ui_act_toggle_moving(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	magnet_operation(user, "togglemoving")
	return TRUE
