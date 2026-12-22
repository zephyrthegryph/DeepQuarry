/*!
 * Copyright (c) 2022 Aleksej Komarov
 * SPDX-License-Identifier: MIT
 */

// The soft ping system (was SSping): every 4 s it pings each ready tgui chat panel.
SYSTEM_DEF(ping)
	name = "Ping"
	periodic_runlevels = RUNLEVEL_LOBBY | RUNLEVELS_DEFAULT
	var/list/currentrun = list() //: list(/client)
	/// TRUE while a ping pass that ran out of budget waits to resume.
	VAR_PRIVATE/ping_resuming = FALSE as num

/datum/system/ping/stat_entry(msg as text)
	return "[..()]P:[length(GLOB.clients)]"

/datum/system/ping/reactions()
	. = ..()
	. += work_every(4 SECONDS, PROC_REF(ping_clients), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/datum/system/ping/proc/ping_clients(dt as num) as num
	// Prepare the new batch of clients
	if (!ping_resuming)
		src.currentrun = GLOB.clients.Copy()
	ping_resuming = FALSE

	// De-reference the list for sanic speeds
	var/list/currentrun /*: list(/client) */ = src.currentrun

	while (length(currentrun))
		var/client/client = currentrun[length(currentrun)]
		currentrun.len--

		if (client?.tgui_panel?.is_ready())
			// Send a soft ping
			client.tgui_panel.window.send_message("ping/soft", list(
				// Slightly less than the subsystem timer (somewhat arbitrary)
				// to prevent incoming pings from resetting the afk state
				"afk" = client.is_afk(3.5 SECONDS),
			))

		if(KERNEL_OVER_BUDGET)
			ping_resuming = TRUE
			return STEP_YIELD
	return STEP_DONE
