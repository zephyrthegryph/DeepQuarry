/obj/machinery/doppler_array
	anchored = TRUE
	name = "tachyon-doppler array"
	density = TRUE
	desc = "A highly precise directional sensor array which measures the release of quants from decaying tachyons. The doppler shifting of the mirror-image formed by these quants can reveal the size, location and temporal affects of energetic disturbances within a large radius ahead of the array."
	dir = NORTH

	icon_state = "doppler"

	var/list/detected_explosions //: list(list(text = null|num|text))

/// Its ordnance experiment handler, once it is made (setup()).
/obj/machinery/doppler_array/proc/attach_experiment_handler() as null
	//Explosive analysis
	var/static/list/explosive_events /*: list(path = /datum/entry|null) */ = list(
		/datum/notice/machinery_explosion_detected = then(TYPE_PROC_REF(/datum/experiment_handler, try_run_ordinance_experiment)),
	)
	new /datum/experiment_handler(src, \
		config_mode = EXPERIMENT_CONFIG_ALTCLICK, \
		allowed_experiments = list(/datum/experiment/ordnance),\
		config_flags = EXPERIMENT_CONFIG_ALWAYS_ACTIVE|EXPERIMENT_CONFIG_SILENT_FAIL,\
		experiment_events = explosive_events, \
	)

/obj/machinery/doppler_array/proc/listen_for_explosions() as null
	observe(WORLD_NOTICE_BUS, /datum/notice/world_explosion, src, then(PROC_REF(sense_explosion)))
	add_trait(src, TRAIT_ALT_CLICK_BLOCKER, ROUNDSTART_TRAIT)

MSG_DEF_SELF(doppler/needs_parts, "needs a rapid part exchange device")

CAPABILITIES(/obj/machinery/doppler_array)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/doppler_array), maintenance_flags = MACHINE_MAINT_STANDARD))
	setup(PROC_REF(attach_experiment_handler))
	setup(PROC_REF(listen_for_explosions))
	interface("DopplerArray")
	ui_shape(explosions = list_of(row(index = int(), time = schema_text(), x = int(), y = int(), z = int(), devastation_range = num(), heavy_impact_range = num(), light_impact_range = num(), seconds_taken = num())))
	op("part_replacement_impl", inputs(item(/obj/item/storage/part_replacer), menu()), needs(req(/obj/item/storage/part_replacer, because = MSG(doppler/needs_parts)), req_adjacent(), req_capable()), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), then(PROC_REF(interaction_part_replacement_impl)))

/obj/machinery/doppler_array/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))) */ = list()
	data["explosions"] = length(detected_explosions) ? detected_explosions : null
	return data

/obj/machinery/doppler_array/proc/sense_explosion(datum/notice/world_explosion/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/turf/epicenter = A.epicenter
	var/devastation_range = A.devastation_range
	var/heavy_impact_range = A.heavy_impact_range
	var/light_impact_range = A.light_impact_range
	var/seconds_taken = A.took

	if(power_lost())
		return

	var/x0 = epicenter.x
	var/y0 = epicenter.y
	var/z0 = epicenter.z
	if(!(z0 in GetConnectedZlevels(z)))
		return
	var/turf/our_turf = get_turf(src)
	if(our_turf.Distance(epicenter) > 100)
		return
	atom_say("Explosive disturbance detected - Epicenter at: grid ([x0],[y0],[z0]). Epicenter radius: [devastation_range]. Outer radius: [heavy_impact_range]. Shockwave radius: [light_impact_range]. Temporal displacement of tachyons: [seconds_taken] seconds.")
	PUBLISH(src, machinery_explosion_detected, epicenter = epicenter, devastation_range = devastation_range, heavy_impact_range = heavy_impact_range, light_impact_range = light_impact_range, seconds_taken = seconds_taken)
	LAZYINITLIST(detected_explosions); add_detected_explosions(list(
		list(
			"index" = length(detected_explosions),
			"time" = stationtime2text(),
			"x" = x0,
			"y" = y0,
			"z" = z0,
			"devastation_range" = devastation_range,
			"heavy_impact_range" = heavy_impact_range,
			"light_impact_range" = light_impact_range,
			"seconds_taken" = seconds_taken,
		)
	))
	SStgui.update_uis(src)

/obj/machinery/doppler_array/power_change()
	. = ..()
	if(!power_lost())
		set_icon_state(initial(icon_state))
	else
		set_icon_state("[initial(icon_state)]_off")

/obj/machinery/doppler_array/proc/interaction_part_replacement_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	add_fingerprint(user)
	if(default_part_replacement(user, held))
		return OP_OK
	return OP_DECLINE
