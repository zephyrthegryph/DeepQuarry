// LINDA atmospherics rewrite (commit 6fdac16ef1). gas_mixture var accesses (e.g. mix.total_moles) converted to proc calls (mix.total_moles()) for the LINDA engine API. Bulk rewrite by tools/verdigris/linda_rewrite_fluff_atmos.py.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:32

/*
	Hello, friends, this is Doohl from sexylands. You may be wondering what this
	monstrous code file is. Sit down, boys and girls, while I tell you the tale.

	The machines defined in this file were designed to be compatible with any radio
	signals, provided they use subspace transmission. Currently they are only used for
	headsets, but they can eventually be outfitted for real COMPUTER networks. This
	is just a skeleton, ladies and gentlemen.

	Look at radio.dm for the prequel to this code.
*/

/obj/machinery/telecomms
	icon = 'icons/obj/stationobjs.dmi'
	var/list/links /* list of machines this machine is linked to */ //: list(/obj/machinery/telecomms)
	var/traffic = 0 as num // value increases as traffic increases
	var/netspeed = 5 as num // how much traffic to lose per tick (50 gigabytes/second * netspeed)
	var/list/autolinkers /* list of text/number values to link with */ //: list(text)
	var/id = "NULL" as text // identification string
	var/network = "NULL" as text // the network of the machinery

	var/list/freq_listening /* list of frequencies to tune into: if none, will listen to all */ //: list(/client|/datum|/file|null|num|path|text)
	/// Copies of signals this machine is holding until a delayed handler runs (defer_signal()); it ends each one when the handler is done.
	var/list/datum/signal/held_signals

	var/machinetype = 0 as num // just a hacky way of preventing alike machines from pairing
	var/toggled = TRUE as num 	// switched on (it runs while switched on and working: STAT running)
	max_integrity = 100
	var/produces_heat = 1 as num	//whether the machine will produce heat when on.
	/// Dissipates its idle heat a few kelvin above the room.
	var/delay = 10 as num // how many machine frames between its thermal steps, less one
	var/long_range_link = 0 as num	// Can you link it across Z levels or on the otherside of the map? (Relay & Hub)
	var/hide = 0 as num				// Is it a hidden machine?
	var/listening_level = 0 as num	// 0 = auto set in New() - this is the z level that the machine is listening to.

	var/datum/looping_sound/tcomms/soundloop

	/// The range of a ranged machine (the receiver, the broadcaster): the name of its window option, or FALSE.
	var/ranged = null as text
	var/overmap_range = 0 as num
	var/overmap_range_min = 0 as num
	var/overmap_range_max = 5 as num

/// Whether the node passes signals: switched on and working.
STAT(/obj/machinery/telecomms, running, ALL)


// A telecommunications node (doc/rewrite/final_api.html, sections 5, 6, 16.13). It runs while switched on and working (STAT running); running,
// it hums, heats its room with its traffic and lets its traffic decay a little every thermal step; stopped, it is silent, cold and drawn off.
// Links are symmetric membership: linking A to B lists each in the other's links, and a dying machine leaves every partner's list (the
// framework clears both sides). A pulse knocks it out for a while (emp_disable()).
CAPABILITIES(/obj/machinery/telecomms)
	configure(machine_rules(heat_output = 1, maintenance_flags = MACHINE_MAINT_STANDARD, heat_dissipation = 200))
	configure(movable_motion(unacidable = TRUE))
	after_init(0, then(PROC_REF(autolink)))
	links(/obj/machinery/telecomms::links, /obj/machinery/telecomms::links, a_many = TRUE, b_many = TRUE)
	owns_many(nameof(held_signals), /datum/signal)
	owns_one(nameof(soundloop), /datum/looping_sound/tcomms, starts = pick_one(list(/datum/looping_sound/tcomms = 50, /datum/looping_sound/tcomms/two = 30, /datum/looping_sound/tcomms/three = 9, /datum/looping_sound/tcomms/four = 36))) // most hum the first midloop, the rest one of three others
	contributes(STAT_RUNNING, nameof(toggled))
	contributes(STAT_RUNNING, STAT_OPERABLE)
	on_change(STAT_RUNNING, ANY, then(PROC_REF(running_changed)))
	emp_disable(PROC_REF(emp_outage))
	every(PROC_REF(thermal_interval), then(PROC_REF(thermal_step)), when = STAT_RUNNING)
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(emp_state_changed)))
	section(window, "The multitool window and what a multitool and nanopaste do (machine_interactions.dm)")
	interface("TelecommsMultitoolMenu", input = tool(TOOL_MULTITOOL))
	ui_shape(temp = nullable(row(color = schema_text(), text = schema_text())), on = bool(), id = nullable(schema_text()), network = nullable(schema_text()), autolinkers = bool(), shadowlink = bool(), options = row(use_listening_level = bool(), use_broadcasting = bool(), use_receiving = bool(), listening_level = bool(), broadcasting = bool(), receiving = bool(), use_change_freq = bool(), change_freq = nullable(num()), use_broadcast_range = bool(), use_receive_range = bool(), range = nullable(num()), minRange = nullable(num()), maxRange = nullable(num())), linked = list_of(row(ref = num(), name = schema_text(), id = schema_text(), index = int())), filter = list_of(row(name = schema_text(), freq = int())), multitool = bool(), multitool_buffer = nullable(row(name = schema_text(), id = schema_text())))
	extend(TAG_UI, needs(req_tcomms_multitool()))
	extend("ui_open", needs(req_tcomms_multitool()))
	extend(TAG_UI, then(PROC_REF(ui_fingerprint), early = TRUE))
	op("toggle", ui_act("toggle"), toggles(nameof(toggled)), then(PROC_REF(toggle_reported)))
	op("id", ui_act("id"), asks(/datum/prompt/text, fields = list("question" = "Specify the new ID for this machine", "default" = nameof(id))), then(PROC_REF(id_entered)))
	op("network", ui_act("network"), asks(/datum/prompt/text, fields = list("question" = "Specify the new network for this machine. This will break all current links.", "default" = nameof(network), "max_len" = TCOMMS_NETWORK_MAX_LEN)), then(PROC_REF(network_entered)))
	op("freq", ui_act("freq"), asks(/datum/prompt/number, fields = list("question" = "Specify a new frequency to filter (GHz). Decimals assigned automatically.", "max_value" = 9999)), then(PROC_REF(filter_frequency_entered)))
	op("delete", ui_act("delete", arg("delete", num())), then(PROC_REF(ui_act_delete)))
	op("unlink", ui_act("unlink", arg("unlink", num())), needs(req(PROC_REF(link_index_valid))), then(PROC_REF(ui_act_unlink)))
	op("link", ui_act("link"), needs(req(PROC_REF(buffer_linkable))), then(PROC_REF(ui_act_link)))
	op("buffer", ui_act("buffer"), then(PROC_REF(ui_act_buffer)))
	op("flush", ui_act("flush"), then(PROC_REF(ui_act_flush)))
	op("cleartemp", ui_act("cleartemp"), then(PROC_REF(ui_act_cleartemp)))
	op("range", ui_act("range", arg("range", num())), when(nameof(ranged)), then(PROC_REF(ui_act_range)))
	op("repair", stack(/obj/item/stack/nanopaste, 1), needs(req(PROC_REF(damaged))), says(MSG(tcomms/repaired)), then(PROC_REF(nanopaste_repair)))
	default_parts()

/obj/machinery/telecomms/proc/relay_information(datum/signal/signal, filter /*: path */, copysig as num, amount = 20 as num) as num
	// relay signal to all linked machinery that are of type [filter]. If signal has been sent [amount] times, stop sending

	if(!running)
		return
	var/send_count = 0

	signal.data["slow"] += rand(0, round(100 - (100 * get_integrity() / max_integrity)))

	/*
	// Edit by Atlantis: Commented out as emergency fix due to causing extreme delays in communications.
	// Apply some lag based on traffic rates
	var/netlag = round(traffic / 50)
	if(netlag > signal.data["slow"])
		signal.data["slow"] = netlag
	*/
// Loop through all linked machines and send the signal or copy.
	for(var/obj/machinery/telecomms/machine in links)
		if(filter && !istype(machine, filter))
			continue
		if(!machine.running)
			continue
		if(amount && send_count >= amount)
			break
		if(machine.loc.z != listening_level)
			if(long_range_link == 0 && machine.long_range_link == 0)
				continue
		// If we're sending a copy, be sure to create the copy for EACH machine and paste the data
		var/datum/signal/copy
		if(copysig)
			copy = new
			copy.transmission_method = TRANSMISSION_SUBSPACE
			copy.frequency = signal.frequency
			copy.data = signal.data.Copy()

			// Keep the "original" signal constant
			if(!signal.data["original"])
				copy.data["original"] = signal // ALLOW(ownership): signal payload data, transient message dict
			else
				copy.data["original"] = signal.data["original"]

		send_count++
		if(machine.is_freq_listening(signal))
			machine.traffic++

		if(copysig && copy)
			machine.receive_information(copy, src)
			signal_release(copy) // the machine read it; one that defers keeps a copy of its own (defer_signal())
		else
			machine.receive_information(signal, src)

	if(send_count > 0 && is_freq_listening(signal))
		traffic++

	return send_count

/// Runs `handler` on a copy of `signal` after `delay`. The signal in delivery ends when its delivery returns, so the machine keeps a copy it owns
/// (dropped with the machine) and ends it when the handler is done.
/obj/machinery/telecomms/proc/defer_signal(datum/signal/signal, delay as num, handler as text) as null
	PROC_SLOT(handler)
	var/datum/signal/held = signal.duplicate()
	held.data?.Remove("original") // the original ends with its delivery
	signal_keep(src, nameof(held_signals), held)
	after(src, delay, PROC_REF(run_deferred_signal), with = list(held, handler))

/obj/machinery/telecomms/proc/run_deferred_signal(datum/signal/held, handler /*: /proc|text */) as null
	PROC_SLOT(handler)
	PLANNED_CALL(src, handler)(held)
	spent(held)

/obj/machinery/telecomms/proc/relay_direct_information(datum/signal/signal, obj/machinery/telecomms/machine) as null
	// send signal directly to a machine
	machine.receive_information(signal, src)

/obj/machinery/telecomms/proc/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from) as null
	// receive information from linked machinery
	return

/obj/machinery/telecomms/proc/receive_information_delayed(datum/signal/signal, obj/machinery/telecomms/machine_from) as null
	// The second half of receive_information(), called after the slowness delay from its first half.
	PROTECTED_PROC(TRUE)
	return

/obj/machinery/telecomms/proc/is_freq_listening(datum/signal/signal) as num
	// return 1 if found, 0 if not found
	if(!signal)
		return 0
	if((signal.frequency in freq_listening) || (!length(freq_listening)))
		return 1
	else
		return 0

REGISTRY_MEMBERSHIP(/obj/machinery/telecomms, REGISTRY_TELECOMMS)

/// Sets its listening level and links the machines it names, once they all exist.
/obj/machinery/telecomms/proc/autolink(datum/act/timer/A) as null
	//Set the listening_level if there's none.
	if(!listening_level)
		//Defaults to our Z level!
		var/turf/position = get_turf(src)
		set_listening_level(position.z)

	if(length(autolinkers))
		// Links nearby machines
		if(!long_range_link)
			for(var/obj/machinery/telecomms/T in exterior_orange(TCOMMS_AUTOLINK_RANGE, src))
				add_link(T)
		else
			for(var/obj/machinery/telecomms/T in REGISTRY_MEMBERS(REGISTRY_TELECOMMS))
				add_link(T)
	if(running)
		soundloop?.start()



// Used in auto linking
/obj/machinery/telecomms/proc/add_link(obj/machinery/telecomms/T) as null
	var/pos_z = get_z(src)
	var/tpos_z = get_z(T)
	if((pos_z == tpos_z) || (src.long_range_link && T.long_range_link))
		for(var/x in autolinkers)
			if(LAZYFIND(T.autolinkers, x))
				if(src != T)
					rel_add(src, nameof(links), T)

/// Drawn running, or off.
/obj/machinery/telecomms/draw(datum/look/look)
	..()
	look.state(running ? initial(icon_state) : "[initial(icon_state)]_off")

/// Started or stopped: the hum, the heat it gives off and its look follow.
/obj/machinery/telecomms/proc/running_changed(datum/act/A) as null
	if(running)
		soundloop?.start()
	else
		soundloop?.stop()
	update_heat_output()

/// How long between thermal steps: `delay` + 1 machine frames.
/obj/machinery/telecomms/proc/thermal_interval(datum/act/A) as num
	return (initial(delay) + 1) * MACHINE_SERVICE_INTERVAL

/// One thermal step of a running node: its traffic decays by its net speed, and its heat follows.
/obj/machinery/telecomms/proc/thermal_step(datum/act/timer/A) as null
	if(traffic > 0)
		traffic = max(traffic - netspeed, 0)
	update_heat_output()

/// emp_disable()'s outage: 300 s over the severity, and weaker pulses only sometimes knock a telecomms machine out.
/obj/machinery/telecomms/proc/emp_outage(severity as num) as num
	if(!prob(100 / max(severity, 1)))
		return 0
	return 300 SECONDS / max(severity, 1)

/// A pulse knocked it out: the pulse sound.
/obj/machinery/telecomms/proc/emp_state_changed(datum/act/A) as null
	if(emp_disabled(src))
		play_sfx(src, SFX_MACHINES_TCOMMS_TCOMMS_PULSE)

/// Telecomms heat: idle_power_usage while on, 30% with no traffic. It goes
/// through the machine's heat body (heat_objects.dm); overheating is the
/// overheating rule at the telecomms heat limit (temperature_thresholds.dm).
/obj/machinery/telecomms/current_heat_output()
	if(!produces_heat || !running || !use_power)
		return 0
	return traffic > 0 ? power_of(src).idle : power_of(src).idle * 0.3

/*
	The receiver idles and receives messages from subspace-compatible radio equipment;
	primarily headsets. They then just relay this information to all linked devices,
	which can would probably be network hubs.

	Link to Processor Units in case receiver can't send to bus units.
*/

/obj/machinery/telecomms/receiver
	name = "Subspace Receiver"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "broadcast receiver"
	desc = "This machine has a dish-like shape and green lights. It is designed to detect and process subspace radio activity."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 1
	produces_heat = 0

	// Bluespace radios that transmit to this receiver are BS_TX_RADIOS(src).

/obj/machinery/telecomms/receiver/receive_signal(datum/signal/signal)
	if(!running) // has to be on to receive messages
		return
	if(!signal)
		return
	if(!check_receive_level(signal))
		return

	if(signal.transmission_method == TRANSMISSION_SUBSPACE)

		if(is_freq_listening(signal)) // detect subspace signals

			//Remove the level and then start adding levels that it is being broadcasted in.
			signal.data["level"] = list()

			var/can_send = relay_information(signal, /obj/machinery/telecomms/hub) // ideally relay the copied information to relays
			if(!can_send)
				relay_information(signal, /obj/machinery/telecomms/bus) // Send it to a bus instead, if it's linked to one

/obj/machinery/telecomms/receiver/proc/check_receive_level(datum/signal/signal) as num
	// If it's a direct message from a bluespace radio, we eat it and convert it into a subspace signal locally
	if(signal.transmission_method == TRANSMISSION_BLUESPACE)
		var/obj/item/radio/R = signal.data["radio"]

		//Who're you?
		if(!R || R?.bs_tx_target() != src)
			signal.data["reject"] = 1
			return 0

		//We'll resend this for you
		signal.data["level"] = z
		signal.transmission_method = TRANSMISSION_SUBSPACE
		return 1

	//Where can we hear?
	var/list/listening_levels = using_map.get_map_levels(listening_level, TRUE, overmap_range)

	// We couldn't 'hear' it, maybe a relay linked to our hub can 'hear' it
	if(!(signal.data["level"] in listening_levels))
		for(var/obj/machinery/telecomms/hub/H in links)
			var/list/relayed_levels /*: list(num) */ = list()
			for(var/obj/machinery/telecomms/relay/R in H.links)
				if(R.can_receive(signal))
					relayed_levels |= R.listening_level
			if(signal.data["level"] in relayed_levels)
				return 1
		return 0
	return 1

/*
	The HUB idles until it receives information. It then passes on that information
	depending on where it came from.

	This is the heart of the Telecommunications Network, sending information where it
	is needed. It mainly receives information from long-distance Relays and then sends
	that information to be processed. Afterwards it gets the uncompressed information
	from Servers/Buses and sends that back to the relay, to then be broadcasted.
*/

/obj/machinery/telecomms/hub
	name = "Telecommunication Hub"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "hub"
	desc = "A mighty piece of hardware used to send/receive massive amounts of data."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 7
	long_range_link = 1
	netspeed = 40

CAPABILITIES(/obj/machinery/telecomms/hub)
	configure(uses_power(idle = 1600))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/hub))

/obj/machinery/telecomms/hub/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from)
	if(is_freq_listening(signal))
		if(istype(machine_from, /obj/machinery/telecomms/receiver))
			//If the signal is compressed, send it to the bus.
			relay_information(signal, /obj/machinery/telecomms/bus, 1) // ideally relay the copied information to bus units
		else
			// Get a list of relays that we're linked to, then send the signal to their levels.
			relay_information(signal, /obj/machinery/telecomms/relay, 1)
			relay_information(signal, /obj/machinery/telecomms/broadcaster, 1) // Send it to a broadcaster.

/*
	The relay idles until it receives information. It then passes on that information
	depending on where it came from.

	The relay is needed in order to send information pass Z levels. It must be linked
	with a HUB, the only other machine that can send/receive pass Z levels.
*/

/obj/machinery/telecomms/relay
	name = "Telecommunication Relay"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "relay"
	desc = "A mighty piece of hardware used to send massive amounts of data far away."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 8
	produces_heat = 0
	netspeed = 5
	long_range_link = 1
	var/broadcasting = 1 as num
	var/receiving = 1 as num

/obj/machinery/telecomms/relay/forceMove(atom/destination, direction as num, movetime as num)
	. = ..(destination, direction, movetime)
	set_listening_level(z)

/obj/machinery/telecomms/relay/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from)

	// Add our level and send it back
	if(can_send(signal))
		signal.data["level"] |= using_map.get_map_levels(listening_level)

// Checks to see if it can send/receive.

/obj/machinery/telecomms/relay/proc/can(datum/signal/signal) as num
	if(!running)
		return 0
	if(!is_freq_listening(signal))
		return 0
	return 1

/obj/machinery/telecomms/relay/proc/can_send(datum/signal/signal) as num
	if(!can(signal))
		return 0
	return broadcasting

/obj/machinery/telecomms/relay/proc/can_receive(datum/signal/signal) as num
	if(!can(signal))
		return 0
	return receiving

/*
	The bus mainframe idles and waits for hubs to relay them signals. They act
	as junctions for the network.

	They transfer uncompressed subspace packets to processor units, and then take
	the processed packet to a server for logging.

	Link to a subspace hub if it can't send to a server.
*/

/obj/machinery/telecomms/bus
	name = "Bus Mainframe"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "bus"
	desc = "A mighty piece of hardware used to send massive amounts of data quickly."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 2
	netspeed = 40
	var/change_frequency = ZERO_FREQ as num

/obj/machinery/telecomms/bus/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from)

	if(is_freq_listening(signal))

		if(change_frequency)
			signal.frequency = change_frequency

		if(!istype(machine_from, /obj/machinery/telecomms/processor) && machine_from != src) // Signal must be ready (stupid assuming machine), let's send it
			// send to one linked processor unit
			var/send_to_processor = relay_information(signal, /obj/machinery/telecomms/processor)

			if(send_to_processor)
				return
			// failed to send to a processor, relay information anyway
			signal.data["slow"] += rand(1, 5) // slow the signal down only slightly
			src.receive_information(signal, src)

		// Try sending it!
		var/static/list/try_send /*: list(path) */ = list(/obj/machinery/telecomms/server, /obj/machinery/telecomms/hub, /obj/machinery/telecomms/broadcaster, /obj/machinery/telecomms/bus)
		var/i = 0
		for(var/send in try_send)
			if(i)
				signal.data["slow"] += rand(0, 1) // slow the signal down only slightly
			i++
			var/can_send = relay_information(signal, send)
			if(can_send)
				break

/*
	The processor is a very simple machine that decompresses subspace signals and
	transfers them back to the original bus. It is essential in producing audible
	data.

	Link to servers if bus is not present
*/

/obj/machinery/telecomms/processor
	name = "Processor Unit"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "processor"
	desc = "This machine is used to process large quantities of information."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 3
	delay = 5
	var/process_mode = 1 as num // 1 = Uncompress Signals, 0 = Compress Signals

CAPABILITIES(/obj/machinery/telecomms/processor)
	configure(uses_power(idle = 600))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/processor))

/obj/machinery/telecomms/processor/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from)

	if(is_freq_listening(signal))

		if(process_mode)
			signal.data["compression"] = 0 // uncompress subspace signal
		else
			signal.data["compression"] = 100 // even more compressed signal

		if(istype(machine_from, /obj/machinery/telecomms/bus))
			relay_direct_information(signal, machine_from) // send the signal back to the machine
		else // no bus detected - send the signal to servers instead
			signal.data["slow"] += rand(5, 10) // slow the signal down
			relay_information(signal, /obj/machinery/telecomms/server)

/*
	The server logs all traffic and signal data. Once it records the signal, it sends
	it to the subspace broadcaster.

	Store a maximum of 100 logs and then deletes them.
*/

/obj/machinery/telecomms/server
	name = "Telecommunication Server"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "comm_server"
	desc = "A machine used to store data and network statistics."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 4
	var/list/log_entries //: list(/datum/comm_log_entry)
	var/list/stored_names //: list(text)
	var/totaltraffic = 0 as num // gigabytes (if > 1024, divide by 1024 -> terrabytes)

	// ALLOW(instance_list): d: telecomms server state
	var/list/memory = list() /* stored memory */ //: list(text = json|path|/datum)
	var/rawcode = "" as text	// the code to compile (raw text)
	var/datum/TCS_Compiler/Compiler	// the compiler that compiles and runs the code
	var/autoruncode = 0 as num		// 1 if the code is set to run every time a signal is picked up

	var/encryption = "null" as text // encryption key: ie "password"
	var/salt = "null" as text		// encryption salt: ie "123comsat"
							// would add up to md5("password123comsat")
	var/obj/item/radio/headset/server_radio = null
	/// The radio a script's broadcast() speaks through when it names no source (an intercom).
	var/obj/item/radio/script_radio = null


CAPABILITIES(/obj/machinery/telecomms/server)
	configure(uses_power(idle = 300))
	owns_one(nameof(Compiler), /datum/TCS_Compiler, starts = PROC_REF(make_compiler))
	owns_one(nameof(server_radio), /obj/item/radio/headset, starts = /obj/item/radio/headset)
	owns_one(nameof(script_radio), /obj/item/radio, starts = /obj/item/radio)
	owns_many(nameof(log_entries))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/server))

/// The server's script compiler, held by it.
/obj/machinery/telecomms/server/proc/make_compiler(datum/act/A) as /datum/TCS_Compiler
	var/datum/TCS_Compiler/C = new
	rel_set(C, nameof(C.Holder), src)
	return C

/obj/machinery/telecomms/server/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from)

	if(signal.data["message"])

		if(is_freq_listening(signal))

			if(traffic > 0)
				totaltraffic += traffic // add current traffic to total traffic

			//Is this a test signal? Bypass logging
			if(signal.data["type"] != SIGNAL_TEST)

				// If signal has a message and appropriate frequency

				update_logs()

				var/datum/comm_log_entry/log = new
				var/mob/M = signal.data["mob"]

				// Copy the signal.data entries we want
				LAZYSET(log.parameters, "mobtype", signal.data["mobtype"])
				log.parameters["job"] = signal.data["job"]
				log.parameters["key"] = signal.data["key"]
				log.parameters["vmessage"] = multilingual_to_message(signal.data["message"])
				log.parameters["vname"] = signal.data["vname"]
				log.parameters["message"] = multilingual_to_message(signal.data["message"])
				log.parameters["name"] = signal.data["name"]
				log.parameters["realname"] = signal.data["realname"]
				log.parameters["timecode"] = worldtime2stationtime(world.time)

				var/race = "unknown"
				if(ishuman(M))
					var/mob/living/carbon/human/H = M
					race = "[H.species.name]"
					log.parameters["intelligible"] = 1
				else if(isbrain(M))
					race = "Brain"
					log.parameters["intelligible"] = 1
				else if(M?.isMonkey())
					race = "Monkey"
				else if(issilicon(M))
					race = "Artificial Life"
					log.parameters["intelligible"] = 1
				else if(isslime(M))
					race = "Slime"
				else if(isanimal(M))
					race = "Domestic Animal"

				log.parameters["race"] = race

				if(!isnewplayer(M) && M)
					log.parameters["uspeech"] = M.universal_speak
				else
					log.parameters["uspeech"] = 0

				// If the signal is still compressed, make the log entry gibberish
				if(signal.data["compression"] > 0)
					log.parameters["message"] = Gibberish(multilingual_to_message(signal.data["message"]), signal.data["compression"] + 50)
					log.parameters["job"] = Gibberish(signal.data["job"], signal.data["compression"] + 50)
					log.parameters["name"] = Gibberish(signal.data["name"], signal.data["compression"] + 50)
					log.parameters["realname"] = Gibberish(signal.data["realname"], signal.data["compression"] + 50)
					log.parameters["vname"] = Gibberish(signal.data["vname"], signal.data["compression"] + 50)
					log.input_type = "Corrupt File"

				// Log and store everything that needs to be logged
				rel_add(src, nameof(log_entries), log)
				if(!(signal.data["name"] in stored_names))
					LAZYADD(stored_names, signal.data["name"])
				signal.data["server"] = src // ALLOW(ownership): signal payload data, transient message dict

				// Give the log a name
				var/identifier = num2text( rand(-1000,1000) + world.time )
				log.name = "data packet ([md5(identifier)])"

				if(Compiler && autoruncode)
					if(!Compiler.Run(signal, relay = TRUE))	// execute the code
						return // the script sleeps: it relays the signal when it is done

			relay_signal(signal)

/// Sends a processed signal on: to a hub, or straight to the broadcasters.
/obj/machinery/telecomms/server/proc/relay_signal(datum/signal/signal) as null
	var/can_send = relay_information(signal, /obj/machinery/telecomms/hub)
	if(!can_send)
		relay_information(signal, /obj/machinery/telecomms/broadcaster)

/obj/machinery/telecomms/server/proc/setcode(t as text) as null
	if(t)
		if(istext(t))
			rawcode = t

/obj/machinery/telecomms/server/proc/compile() as /list /*returns: list(/datum/scriptError)*/
	if(Compiler)
		return Compiler.Compile(rawcode)

/// A full log drops its oldest entry that may be collected (the count is the log's own length, so a deleted entry frees its place).
/obj/machinery/telecomms/server/proc/update_logs() as null
	if(LAZYLEN(log_entries) < TCOMMS_SERVER_MAX_LOGS)
		return
	for(var/datum/comm_log_entry/L as anything in log_entries)
		if(L.garbage_collector)
			rel_remove(src, nameof(log_entries), L)
			return

/obj/machinery/telecomms/server/proc/add_entry(content as text, input as text) as null
	var/datum/comm_log_entry/log = new
	var/identifier = num2text( rand(-1000,1000) + world.time )
	log.name = "[input] ([md5(identifier)])"
	log.input_type = input
	LAZYSET(log.parameters, "message", content)
	log.parameters["timecode"] = stationtime2text()
	rel_add(src, nameof(log_entries), log)
	update_logs()

// Simple log entry datum

/datum/comm_log_entry
	var/parameters /* lazily populated carbon-copy to signal.data[] */ //: list(text = json)|null
	var/name = "data packet (#)" as text
	var/garbage_collector = 1 as num // if set to 0, will not be garbage collected
	var/input_type = "Speech File" as text

//Generic telecomm connectivity test proc
/proc/can_telecomm(atom/A, atom/B, ad_hoc = FALSE as num) as num
	if(!A || !B)
		log_mapping("can_telecomm(): Undefined endpoints!")
		return FALSE

	//Can't in this case, obviously!
	if(is_jammed(A) || is_jammed(B))
		return FALSE

	//Items don't have a Z when inside an object or mob
	var/src_z = get_z(A)
	var/dst_z = get_z(B)

	//Nullspace, probably.
	if(!src_z || !dst_z)
		return FALSE

	//We can do the simple check first, if you have ad_hoc radios.
	if(ad_hoc && src_z == dst_z)
		return TRUE

	return src_z in using_map.get_map_levels(dst_z, TRUE, overmap_range = DEFAULT_OVERMAP_RANGE)
