// Implant chair — structured TGUI.

/obj/machinery/implantchair/proc/interaction_open_ui_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	tgui_interact(user)
	return TRUE

/// /obj/machinery/implantchair's window data.
/obj/machinery/implantchair/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = null|num|text) */ = list()
	var/mob/living/carbon/occupant = slot_item_real(OCCUPANT_SLOT_IMPLANT_CHAIR)
	data["has_occupant"] = !!occupant
	if(occupant)
		data["occupant_name"] = "[occupant]"
		var/health_text = "[round(occupant.vitality() * 100, 0.1)]%"
		data["health_text"] = health_text
		data["dead"] = occupant.stat == DEAD
		data["damaged"] = occupant.is_critical()
	data["implants_left"] = implant_list ? implant_list.len : 0
	data["ready"] = !!ready
	return data

/obj/machinery/implantchair/proc/ui_act_implant(datum/act/op/A) as num
	var/mob/user = A.actor
	start_implant(user)
	return TRUE

/obj/machinery/implantchair/proc/ui_act_replenish(datum/act/op/A) as num
	var/mob/user = A.actor
	start_replenish(user)
	return TRUE
