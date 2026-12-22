//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:31

/obj/machinery/computer/prisoner
	name = "prisoner management console"
	desc = "Used to keep those sneaky prisoners in line, if they have an implant."
	icon_keyboard = "security_key"
	icon_screen = "explosive"
	req_access = list(ACCESS_ARMORY)
	var/id = 0.0 as num
	var/temp = null //: num|text|null
	var/status = 0 as num
	var/timeleft = 60 as num
	var/stop = 0.0 as num
	var/screen = 0 as num // 0 - No Access Denied, 1 - Access allowed

CAPABILITIES(/obj/machinery/computer/prisoner)
	configure(light_glow(color = "#a91515"))
	interface("PrisonerManagement")
	ui_shape(locked = bool(), chemImplants = list_of(row(host = schema_text(), units = num(), ref = int())), trackImplants = list_of(row(host = schema_text(), ref = int(), id = schema_text(), loc = schema_text())))
	op("inject", ui_act("inject", arg("imp", int()), arg("val", num())), then(PROC_REF(ui_act_inject)))
	op("lock", ui_act("lock"), then(PROC_REF(ui_act_lock)))
	op("warn", ui_act("warn", arg("imp", int())), asks(/datum/prompt/text, fields = list("title" = "Enter your message here!", "question" = "Message:")), then(PROC_REF(ui_act_warn)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/prisoner)))

/obj/machinery/computer/prisoner/ui_data(datum/act/eval/A)
	var/list/chemImplants /*: list(list(text = null|num|text)) */ = list()
	var/list/trackImplants /*: list(list(text = null|num|text)) */ = list()
	if(screen)
		for(var/obj/item/implant/chem/C in REGISTRY_MEMBERS(REGISTRY_CHEM_IMPLANTS))
			var/turf/T = get_turf(C)
			if(!T)
				continue
			if(!C.implanted)
				continue
			chemImplants.Add(list(list(
				"host" = "[C.imp_in()]",
				"units" = C.reagents.total_volume,
				"ref" = handle_of(C)
			)))
		for(var/obj/item/implant/tracking/track in REGISTRY_MEMBERS(REGISTRY_TRACKING_IMPLANTS))
			var/turf/T = get_turf(track)
			if(!T)
				continue
			if(!track.implanted)
				continue
			var/loc_display = "Unknown"
			var/mob/living/L = track.imp_in()
			if((get_z(L) in using_map.station_levels) && !istype(L.loc, /turf/space))
				loc_display = T.loc
			if(track.malfunction)
				loc_display = pick(GLOB.teleportlocs)
			if(is_vore_jammed(track))
				loc_display = "E4R@4"
			trackImplants.Add(list(list(
				"host" = "[L]",
				"ref" = handle_of(track),
				"id" = "[track.id]",
				"loc" = "[loc_display]",
			)))

	return list("locked" = !screen, "chemImplants" = chemImplants, "trackImplants" = trackImplants)

/// The implants the window lists as chemical ones: none while the console is locked.
/obj/machinery/computer/prisoner/proc/listed_chem_implants() as /list /*returns: list(/obj/item/implant/chem)*/
	var/list/listed /*: list(/obj/item/implant/chem) */ = list()
	if(!screen)
		return listed
	for(var/obj/item/implant/chem/C in REGISTRY_MEMBERS(REGISTRY_CHEM_IMPLANTS))
		if(get_turf(C) && C.implanted)
			listed += C
	return listed

/// The implants the window lists as tracking ones: none while the console is locked.
/obj/machinery/computer/prisoner/proc/listed_tracking_implants() as /list /*returns: list(/obj/item/implant/tracking)*/
	var/list/listed /*: list(/obj/item/implant/tracking) */ = list()
	if(!screen)
		return listed
	for(var/obj/item/implant/tracking/track in REGISTRY_MEMBERS(REGISTRY_TRACKING_IMPLANTS))
		if(get_turf(track) && track.implanted)
			listed += track
	return listed

/obj/machinery/computer/prisoner/proc/ui_act_inject(datum/act/op/A, imp as num, val as num) as num
	var/obj/item/implant/I = ui_member(imp, listed_chem_implants(), /obj/item/implant/chem)
	if(I)
		I.activate(clamp(val, 0, 10))
	. = TRUE
	add_fingerprint(A.actor)

/obj/machinery/computer/prisoner/proc/ui_act_lock(datum/act/op/A) as num
	if(allowed(A.actor))
		set_screen(!screen)
	else
		to_chat(A.actor, "Unauthorized Access.")
	. = TRUE
	add_fingerprint(A.actor)

/obj/machinery/computer/prisoner/proc/ui_act_warn(datum/act/op/A, imp as num) as num
	add_fingerprint(A.actor)
	var/datum/request/R = A.answer
	var/message = R?.value
	if(!message)
		return OP_OK
	var/obj/item/implant/I = ui_member(imp, listed_tracking_implants(), /obj/item/implant/tracking)
	if(I && I.imp_in())
		to_chat(I.imp_in(), span_notice("You hear a voice in your head saying: '[message]'"))
	return OP_OK
