//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:31

/*
	The broadcaster sends processed messages to all radio devices in the game. They
	do not have to be headsets; intercoms and station-bounced radios suffice.

	They receive their message from a server after the message has been logged.
*/

GLOBAL_LIST_EMPTY(recentmessages) /* global list of recent messages broadcasted : used to circumvent massive radio spam */ //: list(text)
GLOBAL_VAR_INIT(message_delay, 0) /* To make sure restarting the recentmessages list is kept in sync */ //: num|null

/obj/machinery/telecomms/broadcaster
	name = "Subspace Broadcaster"
	// icon = 'icons/obj/stationobjs.dmi' // Removal - use parent icon
	icon_state = "broadcaster"
	desc = "A dish-shaped machine used to broadcast processed subspace signals."
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	machinetype = 5
	produces_heat = 0
	delay = 7
	// Linked bluespace radios are BS_RX_RADIOS(src) (the bluespace_rx_from relation).

CAPABILITIES(/obj/machinery/telecomms/broadcaster)
	configure(machine_usage(interact_offline = TRUE))
	configure(uses_power(idle = 25))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/broadcaster))

/obj/machinery/telecomms/broadcaster/receive_information(datum/signal/signal, obj/machinery/telecomms/machine_from)
	// Don't broadcast rejected signals
	if(signal.data["reject"])
		return

	if(signal.data["message"])

		// Prevents massive radio spam
		signal.data["done"] = 1 // mark the signal as being broadcasted
		// Search for the original signal and mark it as done as well
		var/datum/signal/original = signal.data["original"]
		if(original)
			original.data["done"] = 1
			original.data["compression"] = signal.data["compression"]
			original.data["level"] = signal.data["level"]

		var/signal_message = "[signal.frequency]:[signal.data["message"]]:[signal.data["realname"]]"
		if(signal_message in GLOB.recentmessages)
			return
		GLOB.recentmessages.Add(signal_message)

		// simulate the network lag if necessary
		if(signal.data["slow"] > 0)
			defer_signal(signal, signal.data["slow"], PROC_REF(receive_information_delayed))
			return
		receive_information_delayed(signal)

/obj/machinery/telecomms/broadcaster/receive_information_delayed(datum/signal/signal)
	signal.data["level"] |= using_map.get_map_levels(listening_level, TRUE, overmap_range)

	var/list/forced_radios /*: list(/obj/item/radio) */ = src?.bs_rx_radios()

	/** #### - Normal Broadcast - #### **/
	if(signal.data["type"] == SIGNAL_NORMAL)
		/* ###### Broadcast a message using signal.data ###### */
		Broadcast_Message(signal.data["connection"], signal.data["mob"],
							signal.data["vmask"], signal.data["vmessage"],
							signal.data["radio"], signal.data["message"],
							signal.data["name"], signal.data["job"],
							signal.data["realname"], signal.data["vname"], DATA_NORMAL,
							signal.data["compression"], signal.data["level"], signal.frequency,
							signal.data["verb"], forced_radios)

	/** #### - Simple Broadcast - #### **/

	if(signal.data["type"] == SIGNAL_SIMPLE)

		/* ###### Broadcast a message using signal.data ###### */
		Broadcast_SimpleMessage(signal.data["name"], signal.frequency,
								signal.data["message"], DATA_NORMAL, null,
								signal.data["compression"], listening_level, forced_radios)

	/** #### - Artificial Broadcast - #### **/
			// (Imitates a mob)

	if(signal.data["type"] == SIGNAL_FAKE)

		/* ###### Broadcast a message using signal.data ###### */
			// Parameter "data" as DATA_FAKE: AI can't track this person/mob

		Broadcast_Message(signal.data["connection"], signal.data["mob"],
							signal.data["vmask"], signal.data["vmessage"],
							signal.data["radio"], signal.data["message"],
							signal.data["name"], signal.data["job"],
							signal.data["realname"], signal.data["vname"], DATA_FAKE,
							signal.data["compression"], signal.data["level"], signal.frequency,
							signal.data["verb"], forced_radios)

	if(!GLOB.message_delay)
		GLOB.message_delay = 1
		after(src, 1 SECOND, PROC_REF(clear_recent_messages))

	/* --- Do a snazzy animation! --- */
	flick("broadcaster_send", src)

// releases the global message-delay latch.
/obj/machinery/telecomms/broadcaster/on_destroy(force as num)
	// In case message_delay is left on 1, otherwise it won't reset the list and people can't say the same thing twice anymore.
	if(GLOB.message_delay)
		GLOB.message_delay = 0
	..()

/*
	Basically just an empty shell for receiving and broadcasting radio messages. Not
	very flexible, but it gets the job done.
	NOTE: This AIO device listens on *every* zlevel (it does not even check)
*/

/obj/machinery/telecomms/allinone
	name = "Telecommunications Mainframe"
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "allinone"
	desc = "A compact machine used for portable subspace telecommuniations processing."
	density = TRUE
	use_power = USE_POWER_IDLE
	anchored = TRUE
	machinetype = 6
	produces_heat = 0
	var/intercept = 0 as num // if nonzero, broadcasts all messages to syndicate channel

	// Linked bluespace radios: BS_TX_RADIOS(src) transmit to it, BS_RX_RADIOS(src) receive from it.

CAPABILITIES(/obj/machinery/telecomms/allinone)
	configure(uses_power(idle = 20))

/obj/machinery/telecomms/allinone/receive_signal(datum/signal/signal)

	// Has to be on to receive messages
	if(!running)
		return

	// Why did you use this subtype?
	if(!using_map.use_overmap)
		return

	// Is there a valid signal
	if(!signal)
		return

	// Where are we able to hear from (and talk to, since we're AIO) anyway?
	var/map_levels = using_map.get_map_levels(z, TRUE, overmap_range)

	//Bluespace can skip this check
	if(signal.transmission_method != TRANSMISSION_BLUESPACE)
		var/list/signal_levels = list()
		signal_levels += signal.data["level"] //If it's text/number, it'll be the only entry, if it's a list, it'll get combined
		var/list/overlap = map_levels & signal_levels //Returns a list of similar levels
		if(!overlap.len)
			return

	if(is_freq_listening(signal)) // detect subspace signals

		signal.data["done"] = 1 // mark the signal as being broadcasted since we're a broadcaster
		signal.data["compression"] = 0 // decompress since we're a processor

		// Search for the original signal and mark it as done as well
		var/datum/signal/original = signal.data["original"]
		if(original)
			original.data["done"] = 1

		// For some reason level is both used as a list and not a list, and now it needs to be a list.
		signal.data["level"] = map_levels

		if(signal.data["slow"] > 0)
			defer_signal(signal, signal.data["slow"], PROC_REF(broadcast_signal))

/obj/machinery/telecomms/allinone/proc/broadcast_signal(datum/signal/signal) as null
	/* ###### Broadcast a message using signal.data ###### */
	var/datum/radio_frequency/connection = signal.data["connection"]

	var/list/forced_radios = src?.bs_rx_radios() | src?.bs_tx_radios()

	Broadcast_Message(
		signal.data["connection"],
		signal.data["mob"],
		signal.data["vmask"],
		signal.data["vmessage"],
		signal.data["radio"],
		signal.data["message"],
		signal.data["name"],
		signal.data["job"],
		signal.data["realname"],
		signal.data["vname"],
		DATA_NORMAL,
		signal.data["compression"],
		signal.data["level"],
		connection.frequency,
		signal.data["verb"],
		forced_radios
	)

//Antag version with unlimited range (doesn't even check) and uses no power, to enable antag comms to work anywhere.
/obj/machinery/telecomms/allinone/antag
	use_power = USE_POWER_OFF

CAPABILITIES(/obj/machinery/telecomms/allinone/antag)
	configure(uses_power(idle = 0))

/obj/machinery/telecomms/allinone/antag/receive_signal(datum/signal/signal)
	if(!running) // has to be on to receive messages
		return

	if(is_freq_listening(signal)) // detect subspace signals

		//signal.data["done"] = 1 // mark the signal as being broadcasted since we're a broadcaster
		signal.data["compression"] = 0

		/*
		// Search for the original signal and mark it as done as well
		var/datum/signal/original = signal.data["original"]
		if(original)
			original.data["done"] = 1
		*/

		// For some reason level is both used as a list and not a list, and now it needs to be a list.
		// Because this is a 'all in one' machine, we're gonna just cheat.
		//signal.data["level"] = using_map.contact_levels.Copy()

		if(signal.data["slow"] > 0)
			defer_signal(signal, signal.data["slow"], PROC_REF(broadcast_signal))

/obj/machinery/telecomms/allinone/antag/broadcast_signal(datum/signal/signal)
	/* ###### Broadcast a message using signal.data ###### */

	var/datum/radio_frequency/connection = signal.data["connection"]

	var/list/forced_radios = src?.bs_rx_radios() | src?.bs_tx_radios()

	if(connection.frequency in GLOB.antag_frequencies) // if antag broadcast, just
		Broadcast_Message(signal.data["connection"], signal.data["mob"],
							signal.data["vmask"], signal.data["vmessage"],
							signal.data["radio"], signal.data["message"],
							signal.data["name"], signal.data["job"],
							signal.data["realname"], signal.data["vname"], DATA_NORMAL,
							signal.data["compression"], list(0), connection.frequency,
							signal.data["verb"], forced_radios)
	else
		if(intercept)
			Broadcast_Message(signal.data["connection"], signal.data["mob"],
							signal.data["vmask"], signal.data["vmessage"],
							signal.data["radio"], signal.data["message"],
							signal.data["name"], signal.data["job"],
							signal.data["realname"], signal.data["vname"], DATA_ANTAG,
							signal.data["compression"], list(0), connection.frequency,
							signal.data["verb"], forced_radios)

/**

	Here is the big, bad function that broadcasts a message given the appropriate
	parameters.

	@param connection:
		The datum generated in radio.dm, stored in signal.data["connection"].

	@param M:
		Reference to the mob/speaker, stored in signal.data["mob"]

	@param vmask:
		Boolean value if the mob is "hiding" its identity via voice mask, stored in
		signal.data["vmask"]

	@param vmessage:
		If specified, will display this as the message; such as "chimpering"
		for monkies if the mob is not understood. Stored in signal.data["vmessage"].

	@param radio:
		Reference to the radio broadcasting the message, stored in signal.data["radio"]

	@param message:
		The actual string message to display to mobs who understood mob M. Stored in
		signal.data["message"]

	@param name:
		The name to display when a mob receives the message. signal.data["name"]

	@param job:
		The name job to display for the AI when it receives the message. signal.data["job"]

	@param realname:
		The "real" name associated with the mob. signal.data["realname"]

	@param vname:
		If specified, will use this name when mob M is not understood. signal.data["vname"]

	@param data:
		If specified:
				1 -- Will only broadcast to intercoms
				2 -- Will only broadcast to intercoms and station-bounced radios
				3 -- Broadcast to syndicate frequency
				4 -- AI can't track down this person. Useful for imitation broadcasts where you can't find the actual mob

	@param compression:
		If 0, the signal is audible
		If nonzero, the signal may be partially inaudible or just complete gibberish.

	@param level:
		The list of Z levels that the sending radio is broadcasting to. Having 0 in the list broadcasts on all levels

	@param freq
		The frequency of the signal

**/

/proc/Broadcast_Message(datum/radio_frequency/connection, mob/M,
						vmask as num, vmessage_pieces /*: text|list(/datum/multilingual_say_piece) */, obj/item/radio/radio,
						list/message_pieces /*: list(/datum/multilingual_say_piece) */, name as text, job as text, realname as text, vname as text,
						data as num, compression as num, level /*: num|list(num) */, freq as num, verbage = "says" as text,
						list/forced_radios /*: list(/obj/item/radio) */) as num

	/* ###### Prepare the radio connection ###### */

	var/display_freq = freq

	// Who hears it: the players a receiving radio reaches. The listeners are placed first (a few players against ~900
	// radios on Common), so only a radio someone stands in reach of is asked whether it receives.
	var/list/receive = list()
	var/list/listeners = radio_listeners(receive)

	radio_reach(forced_radios, display_freq, list(0), listeners, receive)

	// --- Broadcast only to intercom devices ---

	if(data == DATA_INTERCOM)
		var/list/intercoms /*: list(/obj/item/radio/intercom) */ = list()
		for(var/obj/item/radio/intercom/R in connection.devices["[RADIO_CHAT]"])
			intercoms += R
		radio_reach(intercoms, display_freq, level, listeners, receive)

	// --- Broadcast only to intercoms and station-bounced radios ---

	else if(data == DATA_LOCAL)
		var/list/bounced /*: list(/obj/item/radio) */ = list()
		for(var/obj/item/radio/R in connection.devices["[RADIO_CHAT]"])
			if(istype(R, /obj/item/radio/headset) && !R.adhoc_fallback)
				continue
			bounced += R
		radio_reach(bounced, display_freq, level, listeners, receive)

	// --- Broadcast to antag radios! ---

	else if(data == DATA_ANTAG)
		for(var/antag_freq in GLOB.antag_frequencies)
			var/datum/radio_frequency/antag_connection = SSradio.return_frequency(antag_freq)
			radio_reach(antag_connection.devices["[RADIO_CHAT]"], antag_freq, level, listeners, receive)

	// --- Broadcast to ALL radio devices ---

	else
		radio_reach(connection.devices["[RADIO_CHAT]"], display_freq, level, listeners, receive)

	/* ###### Organize the receivers into categories for displaying the message ###### */

	// Understood the message:
	var/list/heard_masked /*: list(/mob) */ 	= list() // masked name or no real name
	var/list/heard_normal /*: list(/mob) */ 	= list() // normal message

	// Did not understand the message:
	var/list/heard_voice /*: list(/mob) */ 	= list() // voice message	(ie "chimpers")
	var/list/heard_garbled /*: list(/mob) */	= list() // garbled message (ie "f*c* **u, **i*er!")
	var/list/heard_gibberish /*: list(/mob) */= list() // completely screwed over message (ie "F%! (O*# *#!<>&**%!")

	// Ghosts hearing all radio chat skip these channels: the blacklist does not depend on the listener.
	var/static/list/ghostradio_freq_blacklist /*: list(num) */ = list(ENT_FREQ, BDCM_FREQ) // Kept for Downstream use // Enable BDCM_FREQ
	var/ghost_blacklisted = (data == DATA_ANTAG) || (connection.frequency in ghostradio_freq_blacklist)

	for (var/mob/R in receive)

	  /* --- Loop through the receivers and categorize them --- */
		if(isnewplayer(R)) // we don't want new players to hear messages. rare but generates runtimes.
			continue

		// Ghosts hearing all radio chat don't want syndicate intercepts (duplicates) or the blacklisted channels
		if(ghost_blacklisted && isobserver(R) && (data == DATA_ANTAG || istype(R, /mob/observer/dead)) && R.client)
			continue

		// --- Check for compression ---
		if(compression > 0)
			heard_gibberish += R
			continue

		// --- Can understand the speech ---

		if(!M || R.say_understands(M))

			// - Not human or wearing a voice mask -
			if(!M || !ishuman(M) || vmask)
				heard_masked += R

			// - Human and not wearing voice mask -
			else
				heard_normal += R

		// --- Can't understand the speech ---

		else
			// - The speaker has a prespecified "voice message" to display if not understood -
			if(vmessage_pieces)
				heard_voice += R

			// - Just display a garbled message -
			else
				heard_garbled += R

	/* ###### Begin formatting and sending the message ###### */
	if(length(heard_masked) || length(heard_normal) || length(heard_voice) || length(heard_garbled) || length(heard_gibberish))

	  /* --- Some miscellaneous variables to format the string output --- */
		var/freq_text = get_frequency_name(display_freq)

		var/part_b_extra = ""
		if(data == DATA_ANTAG) // intercepted radio message
			part_b_extra = " <i>(Intercepted)</i>"
		var/part_a = "<span class='[frequency_span_class(display_freq)]'>"
		var/part_b = "[icon2html(radio, heard_masked + heard_normal + heard_voice + heard_garbled + heard_gibberish)]<b>\[[freq_text]\][part_b_extra]</b> <span class='name'>" // goes in the actual output

		// --- Some more pre-message formatting ---
		var/part_c = "</span> <span class='message'>" // Tweaked for security headsets -- TLE
		var/part_d = "</span>"
		var/part_e = "</span>"

		// --- Filter the message; place it in quotes apply a verb ---
		var/quotedmsg = null
		if(M)
			quotedmsg = "[M.say_quote(multilingual_to_message(message_pieces))], \"[multilingual_to_message(message_pieces)]\""
		else
			quotedmsg = "says, \"[multilingual_to_message(message_pieces)]\""

		// --- This following recording is intended for research and feedback in the use of department radio channels ---

		var/part_blackbox_c = "</span><b> \[[freq_text]\]</b> <span class='message'>" // Tweaked for security headsets -- TLE
		var/blackbox_msg = "[part_a][part_b][name][part_blackbox_c][quotedmsg][part_d][part_e]"

		if(istype(GLOB.blackbox))
			switch(display_freq)
				if(PUB_FREQ)
					LAZYADD(GLOB.blackbox.msg_common, blackbox_msg)
				if(SCI_FREQ)
					LAZYADD(GLOB.blackbox.msg_science, blackbox_msg)
				if(COMM_FREQ)
					LAZYADD(GLOB.blackbox.msg_command, blackbox_msg)
				if(MED_FREQ)
					LAZYADD(GLOB.blackbox.msg_medical, blackbox_msg)
				if(ENG_FREQ)
					LAZYADD(GLOB.blackbox.msg_engineering, blackbox_msg)
				if(SEC_FREQ)
					LAZYADD(GLOB.blackbox.msg_security, blackbox_msg)
				if(DTH_FREQ)
					LAZYADD(GLOB.blackbox.msg_deathsquad, blackbox_msg)
				if(SYND_FREQ)
					LAZYADD(GLOB.blackbox.msg_syndicate, blackbox_msg)
				if(RAID_FREQ)
					LAZYADD(GLOB.blackbox.msg_raider, blackbox_msg)
				if(SUP_FREQ)
					LAZYADD(GLOB.blackbox.msg_cargo, blackbox_msg)
				if(SRV_FREQ)
					LAZYADD(GLOB.blackbox.msg_service, blackbox_msg)
				if(EXP_FREQ)
					LAZYADD(GLOB.blackbox.msg_explorer, blackbox_msg)
				else
					GLOB.blackbox.messages.Add(blackbox_msg)

		//End of research and feedback code.

		/* ###### Send the message ###### */
		/* --- Process all the mobs that heard a masked voice (understood) --- */
		if(length(heard_masked))
			for (var/mob/R in heard_masked)
				R.hear_radio(message_pieces, verbage, part_a, part_b, part_c, part_d, part_e, M, 0, name)
				R << 'sound/effects/radio_common_quieter.ogg'

		/* --- Process all the mobs that heard the voice normally (understood) --- */
		if(length(heard_normal))
			for (var/mob/R in heard_normal)
				R.hear_radio(message_pieces, verbage, part_a, part_b, part_c, part_d, part_e, M, 0, realname)
				R << 'sound/effects/radio_common_quieter.ogg'

		/* --- Process all the mobs that heard the voice normally (did not understand) --- */
		if(length(heard_voice))
			for (var/mob/R in heard_voice)
				R.hear_radio(message_pieces, verbage, part_a, part_b, part_c, part_d, part_e, M,0, vname)
				R << 'sound/effects/radio_common_quieter.ogg'

		/* --- Process all the mobs that heard a garbled voice (did not understand) --- */
			// Displays garbled message (ie "f*c* **u, **i*er!")
		if(length(heard_garbled))
			for (var/mob/R in heard_garbled)
				R.hear_radio(message_pieces, verbage, part_a, part_b, part_c, part_d, part_e, M, 1, vname)
				R << 'sound/effects/radio_common_quieter.ogg'

		/* --- Complete gibberish. Usually happens when there's a compressed message --- */
		if(length(heard_gibberish))
			for (var/mob/R in heard_gibberish)
				R.hear_radio(message_pieces, verbage, part_a, part_b, part_c, part_d, part_e, M, 1)
				R << 'sound/effects/radio_common_quieter.ogg'

	return 1

/proc/Broadcast_SimpleMessage(source as text, frequency as num, list/message_pieces /*: list(/datum/multilingual_say_piece) */, data as num, mob/M, compression as num, level as num, list/forced_radios /*: list(/obj/item/radio) */) as null
	var/text = multilingual_to_message(message_pieces)
	/* ###### Prepare the radio connection ###### */

	if(!M)
		var/mob/living/carbon/human/H = new
		M = H

	var/datum/radio_frequency/connection = SSradio.return_frequency(frequency)

	var/display_freq = connection.frequency

	var/list/receive = list()

	for(var/obj/item/radio/R in forced_radios)
		receive |= R.send_hear(display_freq)

	// --- Broadcast only to intercom devices ---

	if(data == DATA_INTERCOM)
		for (var/obj/item/radio/intercom/R in connection.devices["[RADIO_CHAT]"])
			var/turf/position = get_turf(R)
			if(position && position.z == level)
				receive |= R.send_hear(display_freq, level)

	// --- Broadcast only to intercoms and station-bounced radios ---

	else if(data == DATA_LOCAL)
		for (var/obj/item/radio/R in connection.devices["[RADIO_CHAT]"])

			if(istype(R, /obj/item/radio/headset))
				continue
			var/turf/position = get_turf(R)
			if(position && position.z == level)
				receive |= R.send_hear(display_freq)

	// --- Broadcast to antag radios! ---

	else if(data == DATA_ANTAG)
		for(var/freq in GLOB.antag_frequencies)
			var/datum/radio_frequency/antag_connection = SSradio.return_frequency(freq)
			for (var/obj/item/radio/R in antag_connection.devices["[RADIO_CHAT]"])
				var/turf/position = get_turf(R)
				if(position && position.z == level)
					receive |= R.send_hear(freq)

	// --- Broadcast to ALL radio devices ---

	else
		for (var/obj/item/radio/R in connection.devices["[RADIO_CHAT]"])
			var/turf/position = get_turf(R)
			if(position && position.z == level)
				receive |= R.send_hear(display_freq)

	/* ###### Organize the receivers into categories for displaying the message ###### */

	// Understood the message:
	var/list/heard_normal /*: list(/mob) */ 	= list() // normal message

	// Did not understand the message:
	var/list/heard_garbled /*: list(/mob) */	= list() // garbled message (ie "f*c* **u, **i*er!")
	var/list/heard_gibberish /*: list(/mob) */= list() // completely screwed over message (ie "F%! (O*# *#!<>&**%!")

	for (var/mob/R in receive)

	  /* --- Loop through the receivers and categorize them --- */
		// --- Check for compression ---
		if(compression > 0)

			heard_gibberish += R
			continue

		// --- Can understand the speech ---

		if(R.say_understands(M))

			heard_normal += R

		// --- Can't understand the speech ---

		else
			// - Just display a garbled message -

			heard_garbled += R

	/* ###### Begin formatting and sending the message ###### */
	if(length(heard_normal) || length(heard_garbled) || length(heard_gibberish))

	  /* --- Some miscellaneous variables to format the string output --- */
		var/part_a = "<span class='[frequency_span_class(display_freq)]'><span class='name'>" // goes in the actual output
		var/freq_text = get_frequency_name(display_freq)

		// --- Some more pre-message formatting ---

		var/part_b_extra = ""
		if(data == DATA_ANTAG) // intercepted radio message
			part_b_extra = " <i>(Intercepted)</i>"

		// Create a radio headset for the sole purpose of using its icon
		var/obj/item/radio/headset/radio = new

		var/part_b = "</span><b>[icon2html(radio, heard_normal + heard_garbled + heard_gibberish)]\[[freq_text]\][part_b_extra]</b> <span class='message'>" // Tweaked for security headsets -- TLE
		var/part_blackbox_b = "</span><b> \[[freq_text]\]</b> <span class='message'>" // Tweaked for security headsets -- TLE
		var/part_c = "</span></span>"

		var/blackbox_msg = "[part_a][source][part_blackbox_b]\"[text]\"[part_c]"

		if(istype(GLOB.blackbox))
			switch(display_freq)
				if(PUB_FREQ)
					LAZYADD(GLOB.blackbox.msg_common, blackbox_msg)
				if(SCI_FREQ)
					LAZYADD(GLOB.blackbox.msg_science, blackbox_msg)
				if(COMM_FREQ)
					LAZYADD(GLOB.blackbox.msg_command, blackbox_msg)
				if(MED_FREQ)
					LAZYADD(GLOB.blackbox.msg_medical, blackbox_msg)
				if(ENG_FREQ)
					LAZYADD(GLOB.blackbox.msg_engineering, blackbox_msg)
				if(SEC_FREQ)
					LAZYADD(GLOB.blackbox.msg_security, blackbox_msg)
				if(DTH_FREQ)
					LAZYADD(GLOB.blackbox.msg_deathsquad, blackbox_msg)
				if(SYND_FREQ)
					LAZYADD(GLOB.blackbox.msg_syndicate, blackbox_msg)
				if(RAID_FREQ)
					LAZYADD(GLOB.blackbox.msg_raider, blackbox_msg)
				if(SUP_FREQ)
					LAZYADD(GLOB.blackbox.msg_cargo, blackbox_msg)
				if(SRV_FREQ)
					LAZYADD(GLOB.blackbox.msg_service, blackbox_msg)
				else
					GLOB.blackbox.messages.Add(blackbox_msg)

		//End of research and feedback code.

		/* ###### Send the message ###### */

		/* --- Process all the mobs that heard the voice normally (understood) --- */

		if(length(heard_normal))
			var/rendered = "[part_a][source][part_b]\"[text]\"[part_c]"

			for (var/mob/R in heard_normal)
				R.show_message(rendered, 2)

		/* --- Process all the mobs that heard a garbled voice (did not understand) --- */
			// Displays garbled message (ie "f*c* **u, **i*er!")

		if(length(heard_garbled))
			var/quotedmsg = "\"[stars(text)]\""
			var/rendered = "[part_a][source][part_b][quotedmsg][part_c]"

			for (var/mob/R in heard_garbled)
				R.show_message(rendered, 2)

		/* --- Complete gibberish. Usually happens when there's a compressed message --- */

		if(length(heard_gibberish))
			var/quotedmsg = "\"[Gibberish(text, compression + 50)]\""
			var/rendered = "[part_a][Gibberish(source, compression + 50)][part_b][quotedmsg][part_c]"

			for (var/mob/R in heard_gibberish)
				R.show_message(rendered, 2)

//Use this to test if an obj can communicate with a Telecommunications Network.
//The signal it answers is the caller's: read it, then signal_release() it.

/atom/proc/telecomms_process(do_sleep = 1 as num) as /datum/signal

	// First, we want to generate a new radio signal
	var/datum/signal/signal = new
	signal.transmission_method = TRANSMISSION_SUBSPACE
	var/pos_z = get_z(src)

	// --- Finally, tag the actual signal with the appropriate values ---
	signal.data = list(
		"slow" = 0, // broadcast delay - simulates net lag
		"message" = "TEST",
		"compression" = rand(45, 50), // If the signal is compressed, compress our message too.
		"traffic" = 0, // dictates the total traffic sum that the signal went through
		"type" = SIGNAL_TEST, // determines what type of radio input it is: test broadcast
		"reject" = 0,
		"done" = 0,
		"level" = pos_z // The level it is being broadcasted at.
	)
	signal.frequency = PUB_FREQ// Common channel

	//#### Sending the signal to all subspace receivers ####//
	for(var/obj/machinery/telecomms/receiver/R in REGISTRY_MEMBERS(REGISTRY_TELECOMMS))
		R.receive_signal(signal)


	return signal

//This is meant for essentially linking a separate z-level to the rest with telecomms
/obj/machinery/telecomms/allinone/link
	name = "Telecommunications Mainframe"
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "allinone"
	desc = "A compact machine used for portable subspace telecommuniations processing."
	density = 1
	use_power = USE_POWER_IDLE
	anchored = 1
	machinetype = 6
	produces_heat = 0

CAPABILITIES(/obj/machinery/telecomms/allinone/link)
	configure(uses_power(idle = 20))

/obj/machinery/telecomms/allinone/link/receive_signal(datum/signal/signal)

	// Has to be on to receive messages
	if(!running)
		return

	// Why did you use this subtype?
	if(!using_map.use_overmap)
		return

	// Is there a valid signal
	if(!signal)
		return

	// Where are we able to hear from (and talk to, since we're AIO) anyway?
	//var/map_levels = using_map.get_map_levels(z, TRUE, overmap_range)

	if("[signal.data["level"]]" == "[z]")
		signal.data["level"] = list(0)
	else
		signal.data["level"] = list(z)

	if(is_freq_listening(signal)) // detect subspace signals

		signal.data["done"] = 1 // mark the signal as being broadcasted since we're a broadcaster
		signal.data["compression"] = 0 // decompress since we're a processor

		if(signal.data["slow"] > 0)
			defer_signal(signal, signal.data["slow"], PROC_REF(broadcast_signal))

/obj/machinery/telecomms/broadcaster/proc/clear_recent_messages() as null
	GLOB.message_delay = 0
	GLOB.recentmessages = list()

/// The players who may hear a broadcast, by level ("z" -> mob -> turf). Observers hear every broadcast: they go straight into
/// `heard`. A player in reach of a receiving radio is taken out once placed (radio_reach()).
/proc/radio_listeners(list/heard /*: list(/mob) */, list/mob/candidates = null) as /list /*returns: list(text = list(/mob = /turf))*/
	var/list/by_level = list()
	if(isnull(candidates))
		candidates = list()
		for(var/mob/M as anything in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			if(M.client || isobserver(M))
				candidates += M
	for(var/mob/M as anything in candidates)
		if(isobserver(M))
			heard |= M
			continue
		var/turf/T = get_turf(M)
		if(!T)
			continue
		var/list/on_level = by_level["[T.z]"]
		if(!on_level)
			on_level = list()
			by_level["[T.z]"] = on_level
		on_level[M] = T
	return by_level

/// Adds to `heard` the listeners still unplaced in `by_level` whom one of `radios` reaches and who hear it: the radio must
/// receive `freq` on `level` (receive_range()), asked only of a radio someone stands in reach of.
/proc/radio_reach(list/obj/item/radio/radios, freq as num, level /*: num|list(num) */, list/by_level /*: list(text = list(/mob = /turf)) */, list/heard /*: list(/mob) */) as null
	if(!length(radios) || !length(by_level))
		return
	for(var/obj/item/radio/R as anything in radios)
		var/turf/from = get_turf(R)
		if(!from)
			continue
		var/list/on_level /*: list(/mob = /turf) */ = by_level["[from.z]"]
		if(!length(on_level))
			continue
		var/list/reached /*: list(/mob) */
		for(var/mob/M as anything in on_level)
			if(R.reaches(from, on_level[M]))
				LAZYADD(reached, M)
		if(!reached || R.receive_range(freq, level) <= -1)
			continue
		heard |= reached
		on_level -= reached

/// Which of `candidates` hear any of `radios` on `freq`: radio_listeners() and radio_reach() for one set of radios.
/proc/radio_hearers(list/obj/item/radio/radios, list/mob/candidates, freq = PUB_FREQ as num, list/level /*: list(num) */ = list(0)) as /list /*returns: list(/mob)*/
	. = list()
	radio_reach(radios, freq, level, radio_listeners(., candidates), .)
