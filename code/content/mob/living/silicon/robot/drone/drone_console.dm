/obj/machinery/computer/drone_control
	name = "Maintenance Drone Control"
	desc = "Used to monitor the station's drone population and the assembler that services them."
	icon_keyboard = "power_key"
	icon_screen = "generic"
	req_access = list(ACCESS_ENGINE_EQUIP)

	//Used when pinging drones.
	var/drone_call_area = "Engineering" as text
	//Used to enable or disable drone fabrication.
	var/obj/machinery/drone_fabricator/dronefab

/// An open window closes when its user loses the credential (the same providers as the op).
/obj/machinery/computer/drone_control/tgui_status(mob/user)
	if(!access_allowed(src, user, user?.get_active_hand()))
		return STATUS_CLOSE
	return ..()

CAPABILITIES(/obj/machinery/computer/drone_control)
	ref_one(nameof(dronefab), /obj/machinery/drone_fabricator)
	interface("DroneConsole")
	ui_shape(drones = list_of(row(name = schema_text(), active = bool(), charge = num(), maxCharge = num(), loc = schema_text(), ref = num())), fabricator = bool(), fabPower = bool(), areas = list_of(schema_text()), selected_area = schema_text())
	// An empty hand (or a silicon's interface) opens the console for a credential that fits its req_access, so a refused click says why.
	extend("ui_open", needs(req_access()), then(PROC_REF(console_fingerprinted)))
	op("set_dcall_area", ui_act("set_dcall_area", arg("area", schema_text(4096))), then(PROC_REF(ui_act_set_dcall_area)))
	op("ping", ui_act("ping"), then(PROC_REF(ui_act_ping)))
	op("resync", ui_act("resync", arg("ref", schema_text(32))), then(PROC_REF(ui_act_resync)))
	op("shutdown", ui_act("shutdown", arg("ref", schema_text(32))), then(PROC_REF(ui_act_shutdown)))
	op("search_fab", ui_act("search_fab"), then(PROC_REF(ui_act_search_fab)))
	op("toggle_fab", ui_act("toggle_fab"), then(PROC_REF(ui_act_toggle_fab)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/drone_control)))

/obj/machinery/computer/drone_control/proc/console_fingerprinted(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return OP_OK

/obj/machinery/computer/drone_control/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["fabricator"] = !!dronefab
	var/list/merged_1 = ui_data_obj_machinery_computer_drone_control(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// The drones the window lists: those on the levels this console reaches that are not foreign.
/obj/machinery/computer/drone_control/proc/listed_drones() as /list /*returns: list(/mob/living/silicon/robot/drone)*/
	var/list/listed /*: list(/mob/living/silicon/robot/drone) */ = list()
	for(var/mob/living/silicon/robot/drone/D in REGISTRY_MEMBERS(REGISTRY_MOBS))
		// multiz lol
		if(!(D.z in using_map.get_map_levels(z, TRUE, 0)))
			continue
		if(D.foreign_droid)
			continue
		listed += D
	return listed

/// /obj/machinery/computer/drone_control's window data.
/obj/machinery/computer/drone_control/proc/ui_data_obj_machinery_computer_drone_control(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = null|num|text))|list(text)|num|text)*/
	var/list/data = list()

	var/list/drones /*: list(list(text = null|num|text)) */ = list()
	for(var/mob/living/silicon/robot/drone/D in listed_drones())
		drones.Add(list(list(
			"name" = D.real_name,
			"active" = D.stat != DEAD,
			"charge" = D.cell?.charge || 0,
			"maxCharge" = D.cell?.maxcharge || 0,
			"loc" = "[get_area(D)]",
			"ref" = handle_of(D),
		)))
	data["drones"] = drones

	data["fabPower"] = !!dronefab?.produce_drones

	var/list/areas /*: list(text) */ = list()
	for(var/area in GLOB.tagger_locations)
		areas += area
	data["areas"] = areas
	data["selected_area"] = "[drone_call_area]"

	return data

/obj/machinery/computer/drone_control/proc/ui_act_set_dcall_area(datum/act/op/A, area as text) as null
	var/t_area = area
	if(!t_area || !(t_area in GLOB.tagger_locations))
		return

	set_drone_call_area(t_area)

/obj/machinery/computer/drone_control/proc/ui_act_ping(datum/act/op/A) as null
	for(var/mob/living/silicon/robot/drone/D in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(D.stat == CONSCIOUS)
			to_chat(D, "-- Maintenance drone presence requested in: [drone_call_area].")

/obj/machinery/computer/drone_control/proc/ui_act_resync(datum/act/op/A, ref as text) as null
	var/mob/living/silicon/robot/drone/D = ui_member(ref, listed_drones(), /mob/living/silicon/robot/drone)

	if(D && D.stat != DEAD)
		D.law_resync()

/obj/machinery/computer/drone_control/proc/ui_act_shutdown(datum/act/op/A, ref as text) as null
	var/mob/user = A.actor
	var/mob/living/silicon/robot/drone/D = ui_member(ref, listed_drones(), /mob/living/silicon/robot/drone)

	if(D && D.stat != DEAD)
		message_admins("[key_name_admin(user)] issued kill order for drone [key_name_admin(D)] from control console.")
		log_game("[key_name(user)] issued kill order for [key_name(src)] from control console.")
		D.shut_down()

/obj/machinery/computer/drone_control/proc/ui_act_search_fab(datum/act/op/A) as null
	var/mob/user = A.actor
	if(dronefab)
		return

	for(var/obj/machinery/drone_fabricator/fab in exterior_oview(3,src))
		if(fab.power_lost())
			continue

		rel_set(src, nameof(/obj/machinery/computer/drone_control::dronefab), fab)
		return

	to_chat(user, span_danger("Unable to locate drone fabricator."), type = MESSAGE_TYPE_WARNING)

/obj/machinery/computer/drone_control/proc/ui_act_toggle_fab(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!dronefab)
		return

	if(exterior_dist(src,dronefab) > 3)
		rel_clear(src, nameof(/obj/machinery/computer/drone_control::dronefab))
		to_chat(user, span_danger("Unable to locate drone fabricator."), type = MESSAGE_TYPE_WARNING)
		return

	dronefab.produce_drones = !dronefab.produce_drones

