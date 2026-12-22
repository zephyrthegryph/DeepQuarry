/obj/machinery/computer/rdservercontrol
	name = "R&D Server Controller"
	desc = "Manages access to research databases and consoles."
	icon_screen = "rdcomp"
	icon_keyboard = "rd_key"
	req_access = list(ACCESS_RD)

	///Connected techweb node the server is connected to.
	var/tmp/datum/techweb/stored_research_static
	var/badmin = FALSE as num // old compatibility

/obj/machinery/computer/rdservercontrol/proc/connect_initial_server_control() as null
	if(!stored_research())
		var/datum/techweb/connected_web
		CONNECT_TO_RND_SERVER_ROUNDSTART(connected_web, src)
		set_stored_research_static(connected_web)

/obj/machinery/computer/rdservercontrol/proc/interaction_connect_techweb(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/obj/item/multitool/tool = I.get_multitool()
	if(tool)
		var/datum/target = tool.buffer()
		if(!QDELETED(target) && istype(target, /datum/techweb))
			set_stored_research_static(target)
			balloon_alert(user, "techweb connected")
	return OP_OK

/obj/machinery/computer/rdservercontrol/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	set_emagged(TRUE)
	play_sfx(src, SFX_SPARKS, 1.5)
	balloon_alert(user, "console emagged")
	return OP_OK

MSG_DEF_SELF(rdservercontrol/denied, "Access denied.")

CAPABILITIES(/obj/machinery/computer/rdservercontrol)
	extend(TAG_UI, needs(req(PROC_REF(controls_access_refusal))))
	setup(PROC_REF(connect_initial_server_control))
	interface("ServerControl")
	ui_shape(server_connected = bool(), logs = list_of(row(node_name = schema_text(), node_cost = num(), node_researcher = schema_text(), node_research_location = schema_text())), servers = list_of(row(server_name = schema_text(), server_details = schema_text(), server_disabled = bool(), server_ref = num())), consoles = list_of(row(console_name = schema_text(), console_location = schema_text(), console_locked = bool(), console_ref = num())))
	without("ui_open")
	op("lockdown_server", ui_act("lockdown_server", arg("selected_server", num())), then(PROC_REF(ui_act_lockdown_server)))
	op("lock_console", ui_act("lock_console", arg("selected_console", num())), then(PROC_REF(ui_act_lock_console)))
	op("connect_techweb", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Connect techweb"), then(PROC_REF(interaction_connect_techweb)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/rdservercontrol)))

/// /obj/machinery/computer/rdservercontrol's window data.
/obj/machinery/computer/rdservercontrol/ui_data(datum/act/eval/A)
	var/list/data = list("logs" = list(), "servers" = list(), "consoles" = list())

	data["server_connected"] = !!stored_research()

	if(stored_research())
		if(length(stored_research().research_logs)) data["logs"] += stored_research().research_logs

		for(var/obj/machinery/rnd/server/server as anything in stored_research().techweb_servers)
			data["servers"] += list(list(
				"server_name" = "[server]",
				"server_details" = server.get_status_text(),
				"server_disabled" = (server.research_disabled || !server.working) ? TRUE : FALSE,
				"server_ref" = handle_of(server),
			))

		for(var/obj/machinery/computer/rdconsole_tg/console as anything in stored_research().consoles_accessing)
			data["consoles"] += list(list(
				"console_name" = "[console]",
				"console_location" = "[get_area(console)]",
				"console_locked" = console.locked ? TRUE : FALSE,
				"console_ref" = handle_of(console),
			))

	return data

/// The window's buttons need the console's access (or an emagged console).
/obj/machinery/computer/rdservercontrol/proc/controls_access_refusal(datum/act/op/A) /*returns: path*/
	if(!allowed(A.actor) && !emagged())
		return /datum/msg/rdservercontrol/denied
	return null

/obj/machinery/computer/rdservercontrol/proc/ui_act_lockdown_server(datum/act/op/A, selected_server as num) as num
	var/mob/user = A.actor
	var/obj/machinery/rnd/server/server_selected = ui_member(selected_server, ui_source_stored_research_techweb_servers(), /obj/machinery/rnd/server)
	if(!server_selected)
		return FALSE
	server_selected.toggle_disable(user)
	return TRUE

/obj/machinery/computer/rdservercontrol/proc/ui_act_lock_console(datum/act/op/A, selected_console as num) as num
	var/obj/machinery/computer/rdconsole_tg/console_selected = ui_member(selected_console, ui_source_stored_research_consoles_accessing(), /obj/machinery/computer/rdconsole_tg)
	if(!console_selected)
		return FALSE
	console_selected.set_locked(!console_selected.locked)
	return TRUE

/// The list the window's console handles resolve in.
/obj/machinery/computer/rdservercontrol/proc/ui_source_stored_research_consoles_accessing() as /list /*returns: list(/obj/machinery/computer/rdconsole_tg)*/
	return stored_research()?.consoles_accessing

/// The list the window's server handles resolve in.
/obj/machinery/computer/rdservercontrol/proc/ui_source_stored_research_techweb_servers() as /list /*returns: list(/obj/machinery/rnd/server)*/
	return stored_research()?.techweb_servers

/// A shared definition/flyweight (never cleared).
/obj/machinery/computer/rdservercontrol/proc/stored_research() as /datum/techweb
	return stored_research_static
