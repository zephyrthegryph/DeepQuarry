// Delivers an event to every program currently running on this computer
// (both the active foreground program and all background idle threads) in a
// single atomic pass.  Callers never need to know the active/idle split.
//
// event_type: one of COMPUTER_EVENT_POWERFAILURE, COMPUTER_EVENT_NETWORKFAILURE,
//             COMPUTER_EVENT_IDREMOVED (defined in code/defines/content/misc.dm).
// context:    optional extra datum passed through to the event handler; currently
//             unused but available for future expansion.
/obj/item/modular_computer/proc/broadcast_event(event_type as num, context = null) as null
	switch(event_type)
		if(COMPUTER_EVENT_POWERFAILURE)
			if(active_program())
				active_program().event_powerfailure(0)
			for(var/datum/computer_file/program/P in idle_threads)
				P.event_powerfailure(1)

		if(COMPUTER_EVENT_NETWORKFAILURE)
			if(active_program() && active_program().requires_ntnet && !get_ntnet_status(active_program().requires_ntnet_feature))
				active_program().event_networkfailure(0)
			for(var/datum/computer_file/program/P in idle_threads)
				if(P.requires_ntnet && !get_ntnet_status(P.requires_ntnet_feature))
					P.event_networkfailure(1)

		if(COMPUTER_EVENT_IDREMOVED)
			if(active_program())
				active_program().event_idremoved(0)
			for(var/datum/computer_file/program/P in idle_threads)
				P.event_idremoved(1)

/// Runs its programs while on; off, it sleeps until enable_computer().
/obj/item/modular_computer/proc/modular_computer_step(datum/act/timer/A) as num
	if(computer_broken())
		shutdown_computer()
		return 0

	// Dispatch network failure event through the unified broadcast proc.
	broadcast_event(COMPUTER_EVENT_NETWORKFAILURE)

	if(active_program())
		if(active_program().program_state != PROGRAM_STATE_KILLED)
			active_program().ntnet_status = get_ntnet_status()
			active_program().set_computer_emagged(computer_emagged)
			active_program().process_tick()
		else
			rel_clear(src, nameof(active_program))

	for(var/datum/computer_file/program/P in idle_threads)
		if(P.program_state != PROGRAM_STATE_KILLED)
			P.ntnet_status = get_ntnet_status()
			P.set_computer_emagged(computer_emagged)
			P.process_tick()
		else
			rel_remove(src, nameof(idle_threads), P)

	handle_power() // Handles all computer power interaction
	check_update_ui_need()

// Used to perform preset-specific hardware changes.
/obj/item/modular_computer/proc/install_default_hardware() as num
	return 1

// Used to install preset-specific programs
/obj/item/modular_computer/proc/install_default_programs() as num
	return 1


/// Its setup hook (setup() in the computer's CAPABILITIES): the screen overlay icon, the preset's hardware and, with a hard drive, its programs.
/obj/item/modular_computer/proc/install_presets() as null
	if(!overlay_icon)
		set_overlay_icon(icon)
	install_default_hardware()
	if(hard_drive)
		install_default_programs()

// its program is killed and hardware uninstalled.
/obj/item/modular_computer/on_destroy(force as num)
	kill_program(1)
	for(var/obj/item/computer_hardware/CH in src.get_all_components())
		uninstall_component(null, CH)
		ended_with(CH, src)
	..()

/// Why the computer can't be emagged, or null.
/obj/item/modular_computer/proc/emag_refusal(datum/act/op/A) as /datum/msg/instance
	return computer_emagged ? msg_reason("\The [src] was already emagged.") : null

/obj/item/modular_computer/proc/on_emag(datum/act/op/A) as num
	set_computer_emagged(1)
	to_chat(A.actor, "You emag \the [src]. It's screen briefly shows a \"OVERRIDE ACCEPTED: New software downloads available.\" message.")
	return OP_OK

/// The state a covered computer shows instead of its screen (null: the screen shows). A subtype answers this rather than overriding draw().
/obj/item/modular_computer/proc/draw_covered_state() as text
	return null

/obj/item/modular_computer/draw(datum/look/look)
	..()
	var/covered = draw_covered_state()
	if(covered)
		look.state(covered)
		return
	look.state(icon_state_unpowered)
	if(bsod)
		look.overlay("bsod", icon = overlay_icon)
		look.overlay(emissive_appearance(overlay_icon, "bsod"))
		return
	if(!enabled)
		if(icon_state_screensaver)
			look.overlay(icon_state_screensaver, icon = overlay_icon)
			look.overlay(emissive_appearance(overlay_icon, icon_state_screensaver))
		return
	look.glow(light_strength)
	var/datum/computer_file/program/running = active_program // the relation var itself, so rel_set/rel_clear redraw
	if(running && !QDELETED(running))
		look.watch(running)
		var/program_state = running.program_icon_state ? running.program_icon_state : icon_state_menu
		look.overlay(program_state, icon = overlay_icon)
		look.overlay(emissive_appearance(overlay_icon, program_state))
		look.overlay(running.program_key_state, when = !!running.program_key_state, icon = overlay_icon)
	else
		look.overlay(icon_state_menu, icon = overlay_icon)
		look.overlay(emissive_appearance(overlay_icon, icon_state_menu))

/obj/item/modular_computer/proc/turn_on(mob/user) as null
	if(bsod)
		return
	if(tesla_link)
		tesla_link.enabled = 1
	if(computer_broken())
		to_chat(user, user?.computer_boot_broken_text(src))
		return
	if(processor_unit && (apc_power(0) || battery_power(0))) // Battery-run and charged or non-battery but powered by APC.
		to_chat(user, user?.computer_boot_ready_text(src))
		enable_computer(user)
		play_sfx(src, SFX_MACHINES_CONSOLE_POWER_ON, volume_channel = VOLUME_CHANNEL_MACHINERY)
	else // Unpowered
		to_chat(user, user?.computer_boot_unpowered_text(src))

// Relays kill program request to currently active program. Use this to quit current program.
/obj/item/modular_computer/proc/kill_program(forced = 0 as num, mob/user) as null
	if(active_program())
		active_program().kill_program(forced)
		rel_clear(src, nameof(active_program))
	after(src, 0.1 SECONDS, PROC_REF(delayed_reopen_ui), with = list(user))

/obj/item/modular_computer/proc/delayed_reopen_ui(mob/user) as null
	// Re-open the UI on this computer. It should show the main screen now.
	// Expected from kill_program()
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!user || !istype(user))
		return
	tgui_interact(user)

// Returns 0 for No Signal, 1 for Low Signal and 2 for Good Signal. 3 is for wired connection (always-on)
/obj/item/modular_computer/proc/get_ntnet_status(specific_action = 0 as num) as num
	if(network_card)
		return network_card.get_signal(specific_action)
	else
		return 0

/obj/item/modular_computer/proc/add_log(text as text) as num
	if(!get_ntnet_status())
		return 0
	return GLOB.ntnet_global.add_log(text, network_card)

/obj/item/modular_computer/proc/shutdown_computer(loud = 1 as num) as null
	kill_program(1)
	for(var/datum/computer_file/program/P in idle_threads)
		P.kill_program(1)
		rel_remove(src, nameof(idle_threads), P)
	if(loud)
		visible_message("\The [src] shuts down.")
	set_enabled(FALSE)
	last_power_usage = 0

/obj/item/modular_computer/proc/enable_computer(mob/user = null) as null
	set_enabled(TRUE)

	// Autorun feature
	var/datum/computer_file/data/autorun = hard_drive ? hard_drive.find_file_by_name("autorun") : null
	if(istype(autorun))
		run_program(autorun.stored_data, user)

	if(user)
		tgui_interact(user)

/obj/item/modular_computer/proc/minimize_program(mob/user) as null
	if(!active_program() || !processor_unit)
		return

	rel_add(src, nameof(idle_threads), active_program())
	active_program().program_state = PROGRAM_STATE_BACKGROUND // Should close any existing UIs
	SStgui.close_uis(active_program().TM ? active_program().TM : active_program())
	rel_clear(src, nameof(active_program))
	if(istype(user))
		tgui_interact(user) // Re-open the UI on this computer. It should show the main screen now.

/obj/item/modular_computer/proc/run_program(prog as text, mob/user) as num
	var/datum/computer_file/program/P = null
	if(hard_drive)
		P = hard_drive.find_file_by_name(prog)

	if(!P || !istype(P)) // Program not found or it's not executable program.
		to_chat(user, span_danger("\The [src]'s screen shows \"I/O ERROR - Unable to run [prog]\" warning."), type = MESSAGE_TYPE_WARNING)
		return

	rel_set(P, nameof(P.computer), src)

	if(!P.is_supported_by_hardware(hardware_flag, 1, user))
		return
	if(P in idle_threads)
		P.program_state = PROGRAM_STATE_ACTIVE
		rel_set(src, nameof(active_program), P)
		rel_remove(src, nameof(idle_threads), P)
		return

	if(length(idle_threads) >= processor_unit.max_idle_programs+1)
		to_chat(user, span_notice("\The [src] displays a \"Maximal CPU load reached. Unable to run another program.\" error"))
		return

	if(P.requires_ntnet && !get_ntnet_status(P.requires_ntnet_feature)) // The program requires NTNet connection, but we are not connected to NTNet.
		to_chat(user, span_danger("\The [src]'s screen shows \"NETWORK ERROR - Unable to connect to NTNet. Please retry. If problem persists contact your system administrator.\" warning."), type = MESSAGE_TYPE_WARNING)
		return

	if(active_program())
		minimize_program(user)

	P.run_program(user)
	return 1

/obj/item/modular_computer/proc/update_uis() as null
	if(active_program())
		SStgui.update_uis(active_program())
		if(active_program().TM)
			SStgui.update_uis(active_program().TM)
	else
		SStgui.update_uis(src)

/// TRUE if anyone is actually viewing this computer's tgui — the UI is hosted on
/// the active program (and its TM), or on the computer itself when idle.
/obj/item/modular_computer/proc/has_open_ui() as num
	if(active_program())
		if(LAZYLEN(active_program().open_tguis))
			return TRUE
		if(active_program().TM && LAZYLEN(active_program().TM.open_tguis))
			return TRUE
		return FALSE
	return LAZYLEN(open_tguis)

/obj/item/modular_computer/proc/check_update_ui_need() as null
	// Nobody's looking — don't build stationtime strings / header-icon lists every
	// 2s for a computer with no open tgui window. update_uis() is itself a no-op
	// without an open UI, so the only thing this proc accomplished for unviewed
	// computers was wasted allocation.
	if(!has_open_ui())
		return
	var/ui_update_needed = 0
	if(battery_module)
		var/batery_percent = battery_module.battery.percent()
		if(last_battery_percent != batery_percent) //Let's update UI on percent change
			ui_update_needed = 1
			last_battery_percent = batery_percent

	if(stationtime2text() != last_world_time)
		last_world_time = stationtime2text()
		ui_update_needed = 1

	if(length(idle_threads))
		var/list/current_header_icons /*: list(path = text) */ = list()
		for(var/datum/computer_file/program/P in idle_threads)
			if(!P.ui_header)
				continue
			current_header_icons[P.type] = P.ui_header
		if(!last_header_icons)
			last_header_icons = current_header_icons

		else if(!listequal(last_header_icons, current_header_icons))
			last_header_icons = current_header_icons
			ui_update_needed = 1
		else
			for(var/x in last_header_icons|current_header_icons)
				if(last_header_icons[x]!=current_header_icons[x])
					last_header_icons = current_header_icons
					ui_update_needed = 1
					break

	if(ui_update_needed)
		update_uis()

// Used by camera monitor program
/obj/item/modular_computer/proc/set_autorun(program as text) as null
	if(!hard_drive)
		return
	var/datum/computer_file/data/autorun = hard_drive.find_file_by_name("autorun")
	if(!istype(autorun))
		autorun = new/datum/computer_file/data()
		autorun.set_filename("autorun")
		hard_drive.store_file(autorun)
	if(autorun.stored_data == program)
		autorun.set_stored_data(null)
	else
		autorun.set_stored_data(program)

/obj/item/modular_computer/proc/find_file_by_uid(uid as num) as /datum/computer_file
	if(hard_drive)
		. = hard_drive.find_file_by_uid(uid)
	if(portable_drive && !.)
		. = portable_drive.find_file_by_uid(uid)

/// Actor-owned activation narration; these are output values, not authorization.
/mob/proc/computer_boot_broken_text(obj/item/modular_computer/computer) as text
	return "You press the power button, but the computer fails to boot up, displaying variety of errors before shutting down again."

/mob/living/silicon/computer_boot_broken_text(obj/item/modular_computer/computer)
	return "You send an activation signal to \the [computer], but it responds with an error code. It must be damaged."

/mob/proc/computer_boot_ready_text(obj/item/modular_computer/computer) as text
	return "You press the power button and start up \the [computer]"

/mob/living/silicon/computer_boot_ready_text(obj/item/modular_computer/computer)
	return "You send an activation signal to \the [computer], turning it on"

/mob/proc/computer_boot_unpowered_text(obj/item/modular_computer/computer) as text
	return "You press the power button but \the [computer] does not respond"

/mob/living/silicon/computer_boot_unpowered_text(obj/item/modular_computer/computer)
	return "You send an activation signal to \the [computer] but it does not respond"
