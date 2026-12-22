// Special Operations Shuttle console — structured TGUI.

/// The console requires its actor to have access, preserving the original refusal.
/obj/machinery/computer/specops_shuttle/proc/lets_in_holds(datum/act/op/A) as text
	return allowed(A.actor) ? null : "access denied"

/obj/machinery/computer/specops_shuttle/proc/interaction_open_ui_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	tgui_interact(user)
	return OP_OK

CAPABILITIES(/obj/machinery/computer/specops_shuttle)
	configure(light_glow(color = "#00ffff"))
	emag(needs(req(PROC_REF(emag_refusal))), powered = FALSE, repeatable = TRUE)
	interface("SpecopsShuttle", title = "Special Operations Shuttle", state = nameof(GLOB.tgui_default_state))
	ui_shape(status_message = nullable(schema_text()), state = nullable(enum(list("moving", "at_station", "at_dock"))), timeleft = nullable(num()), destination = nullable(schema_text())) // the state keys are absent while a status message shows
	without("ui_open")
	op("send_to_dock", ui_act("send_to_dock"), then(PROC_REF(ui_act_send_to_dock)))
	op("send_to_station", ui_act("send_to_station"), then(PROC_REF(ui_act_send_to_station)))
	op("open_ui_impl", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), needs(req(PROC_REF(lets_in_holds))), then(PROC_REF(interaction_open_ui_impl)))

/// /obj/machinery/computer/specops_shuttle's window data.
/obj/machinery/computer/specops_shuttle/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num|text) */ = list()
	if(temp)
		data["status_message"] = temp
		return data
	if(GLOB.specops_shuttle_moving_to_station || GLOB.specops_shuttle_moving_to_centcom)
		data["state"] = "moving"
		data["timeleft"] = GLOB.specops_shuttle_timeleft
		data["destination"] = station_name()
	else if(GLOB.specops_shuttle_at_station)
		data["state"] = "at_station"
	else
		data["state"] = "at_dock"
		data["destination"] = station_name()
	return data

/obj/machinery/computer/specops_shuttle/proc/ui_act_send_to_dock(datum/act/op/A) as num
	var/mob/user = A.actor
	specops_send_to_dock(user)
	return TRUE

/obj/machinery/computer/specops_shuttle/proc/ui_act_send_to_station(datum/act/op/A) as num
	var/mob/user = A.actor
	specops_send_to_station(user)
	return TRUE
