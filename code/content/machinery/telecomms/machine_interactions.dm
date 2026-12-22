// The telecommunications machines' window and what a multitool does to them (doc/rewrite/final_api.html, sections 9, 13).
//
// The window opens with a multitool (in hand, or a silicon's own over its link): the multitool is what reads and writes a machine's network
// settings, so every button needs one (req_tcomms_multitool()). A machine reports what a button did on a status line (report()). Its buffer
// buttons store the machine in the multitool and link another machine to the stored one (a link is symmetric: links(), telecomunications.dm);
// the id, the network and a frequency filter are typed answers (asks()). Nanopaste repairs a damaged machine. Machine types add their own
// settings: the relay's receive/broadcast switches and its station lock, the bus's frequency changer, and the range of a ranged machine
// (the receiver and the broadcaster).


MSG_DEF_SELF(tcomms/needs_multitool, "You need a multitool to work its network settings.")
MSG_DEF_SELF(tcomms/no_buffer, "The multitool holds no telecommunications machine to link to.")
MSG_DEF_SELF(tcomms/whole, "This machine is already in perfect condition.")
MSG_DEF(tcomms/repaired, "You apply the Nanopaste to %T%, repairing some of the damage.", "")
MSG_DEF_SELF(tcomms/no_such_link, "There is no such link.")
MSG_DEF_SELF(tcomms/cannot_lock, "It can only change its signal lock on the telecommunications satellite or the station.")

/obj/machinery/telecomms
	var/list/temp = null /* the status line: list("color", "text") */ //: list(text = text)


/// req_tcomms_multitool(): the actor has a multitool for the machine (in hand; an AI's own; a cyborg's at the machine).
/proc/req_tcomms_multitool() as /datum/entry/part
	return req(TYPE_PROC_REF(/obj/machinery, actor_has_multitool))

/obj/machinery/proc/actor_has_multitool(datum/act/op/A) /*returns: path*/
	return (!!get_multitool(A.actor)) ? null : MSG(tcomms/needs_multitool)

/obj/machinery/telecomms/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	data["temp"] = temp
	data["on"] = running

	data["id"] = null
	data["network"] = null
	data["autolinkers"] = FALSE
	data["shadowlink"] = FALSE
	data["options"] = options_blank()
	data["linked"] = list()
	data["filter"] = list()
	data["multitool"] = FALSE
	data["multitool_buffer"] = null

	if(running || usage_of(src).interact_offline)
		data["id"] = id
		data["network"] = network
		data["autolinkers"] = !!LAZYLEN(autolinkers)
		data["shadowlink"] = !!hide

		data["options"] = Options_Menu()

		var/obj/item/multitool/P = get_multitool(user)
		data["multitool"] = !!P
		data["multitool_buffer"] = null
		var/obj/machinery/telecomms/buffered = P?.buffer()
		if(istype(buffered))
			data["multitool_buffer"] = list("name" = "[buffered]", "id" = "[buffered.id]")

		var/i = 0
		var/list/linked /*: list(list(text = null|num|text)) */ = list()
		for(var/obj/machinery/telecomms/T in links)
			i++
			linked.Add(list(list(
				"ref" = handle_of(T),
				"name" = "[T]",
				"id" = T.id,
				"index" = i,
			)))
		data["linked"] = linked

		var/list/filter = list()
		for(var/x in freq_listening)
			filter.Add(list(list(
				"name" = "[format_frequency(x)]",
				"freq" = x,
			)))
		data["filter"] = filter

	return data

// The actor supplies the actual carried or built-in tool available at this machine.
/obj/machinery/proc/get_multitool(mob/user as mob) as /obj/item/multitool	//No need to have this being a telecomms specific proc.
	return user.multitool_for_machine(src)

/// Every setting the window knows, switched off: a machine type turns on and fills in its own.
/obj/machinery/telecomms/proc/options_blank() as /list /*returns: list(text = null|num)*/
	var/static/list/blank /*: list(text = null|num) */ = list(
			"use_listening_level" = FALSE,
			"use_broadcasting" = FALSE,
			"use_receiving" = FALSE,
			"listening_level" = FALSE,
			"broadcasting" = FALSE,
			"receiving" = FALSE,
			"use_change_freq" = FALSE,
			"change_freq" = null,
			"use_broadcast_range" = FALSE,
			"use_receive_range" = FALSE,
			"range" = null,
			"minRange" = null,
			"maxRange" = null,
		)
	return blank.Copy()

/// The type's own settings in the window (each machine type adds its own; a ranged machine shows its range).
/obj/machinery/telecomms/proc/Options_Menu() as /list /*returns: list(text = json)*/
	var/list/data /*: list(text = null|num) */ = options_blank()
	if(ranged)
		data[ranged] = TRUE
		data["range"] = overmap_range
		data["minRange"] = overmap_range_min
		data["maxRange"] = overmap_range_max
	return data

/// The status line the window shows: what the last button did.
/obj/machinery/telecomms/proc/report(text as text, color = "average" as text) as null
	set_temp(list("color" = color, "text" = text))

/// Whoever presses a button leaves their prints on the machine.
/obj/machinery/telecomms/proc/ui_fingerprint(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return OP_OK

/obj/machinery/telecomms/proc/toggle_reported(datum/act/op/A) as num
	report("-% [src] has been [toggled ? "activated" : "deactivated"].")
	return OP_OK

/obj/machinery/telecomms/proc/id_entered(datum/act/op/A) as num
	var/datum/request/P = A.answer
	var/newid = copytext(reject_bad_text(P?.value), 1, MAX_MESSAGE_LEN)
	if(newid)
		set_id(newid)
		report("-% New ID assigned: \"[id]\" %-")
	return OP_OK

/// A new network breaks every link.
/obj/machinery/telecomms/proc/network_entered(datum/act/op/A) as num
	var/datum/request/P = A.answer
	var/newnet = text_or_null(P?.value)
	if(!newnet)
		return OP_OK
	rel_clear(src, nameof(links))
	set_network(newnet)
	report("-% New network tag assigned: \"[network]\" %-")
	return OP_OK

/// A frequency typed in GHz with its decimal ("145.9") is kept in tenths (1459).
/proc/tcomms_tenths(freq as num) as num
	if(findtext(num2text(freq), "."))
		freq *= 10
	return freq

/obj/machinery/telecomms/proc/filter_frequency_entered(datum/act/op/A) as num
	var/datum/request/P = A.answer
	var/newfreq = P?.value
	if(!newfreq)
		return OP_OK
	newfreq = tcomms_tenths(newfreq)
	if(!(newfreq in freq_listening) && newfreq < TCOMMS_FREQ_LIMIT)
		add_freq_listening(newfreq)
		report("-% New frequency filter assigned: \"[newfreq / 10] GHz\" %-")
	return OP_OK

/obj/machinery/telecomms/proc/ui_act_delete(datum/act/op/A, delete) as num
	remove_freq_listening(delete)
	report("-% Removed frequency filter [delete] %-")
	return OP_OK

/// needs: the link the button names is one of the machine's.
/obj/machinery/telecomms/proc/link_index_valid(datum/act/op/A) /*returns: path*/
	var/index = A.args["unlink"]
	return (isnum(index) && index >= 1 && index <= LAZYLEN(links)) ? null : MSG(tcomms/no_such_link)

/obj/machinery/telecomms/proc/ui_act_unlink(datum/act/op/A, unlink) as num
	var/obj/machinery/telecomms/T = LAZYACCESS(links, unlink)
	report("-% Removed [handle_text(handle_of(T))] [T.name] from linked entities. %-")
	rel_remove(src, nameof(links), T)
	return OP_OK

/// needs: the actor's multitool holds another telecommunications machine to link to.
/obj/machinery/telecomms/proc/buffer_linkable(datum/act/op/A) /*returns: path*/
	var/obj/item/multitool/P = get_multitool(A.actor)
	var/obj/machinery/telecomms/T = P?.buffer()
	return (istype(T) && T != src) ? null : MSG(tcomms/no_buffer)

/obj/machinery/telecomms/proc/ui_act_link(datum/act/op/A) as num
	var/obj/item/multitool/P = get_multitool(A.actor)
	var/obj/machinery/telecomms/target = P.buffer()
	rel_add(src, nameof(links), target)
	report("-% Successfully linked with [handle_text(handle_of(target))] [target.name] %-")
	return OP_OK

/obj/machinery/telecomms/proc/ui_act_buffer(datum/act/op/A) as num
	var/obj/item/multitool/P = get_multitool(A.actor)
	rel_set(P, nameof(/obj/item/multitool::buffer), src)
	report("-% Successfully stored [handle_text(handle_of(src))] [name] in buffer %-")
	return OP_OK

/obj/machinery/telecomms/proc/ui_act_flush(datum/act/op/A) as num
	var/obj/item/multitool/P = get_multitool(A.actor)
	rel_clear(P, nameof(/obj/item/multitool::buffer))
	report("-% Buffer successfully flushed. %-")
	return OP_OK

/obj/machinery/telecomms/proc/ui_act_cleartemp(datum/act/op/A) as num
	set_temp(null)
	return OP_OK

/// A ranged machine's range, within what it can do; a longer range draws more power.
/obj/machinery/telecomms/proc/ui_act_range(datum/act/op/A, range) as num
	set_overmap_range(clamp(range, overmap_range_min, overmap_range_max))
	update_idle_power_usage(power_of_type(type).idle ** (overmap_range + 1))
	return OP_OK

/// needs: the machine is damaged.
/obj/machinery/telecomms/proc/damaged(datum/act/op/A) /*returns: path*/
	return (get_integrity() < max_integrity) ? null : MSG(tcomms/whole)

/// Nanopaste repairs 10 to 20 integrity.
/obj/machinery/telecomms/proc/nanopaste_repair(datum/act/op/A) as num
	repair_damage(rand(10, 20))
	return OP_OK

// ---- the relay ----

CAPABILITIES(/obj/machinery/telecomms/relay)
	configure(uses_power(idle = 600))
	op("receive", ui_act(), toggles(nameof(receiving)), then(PROC_REF(receiving_reported)))
	op("broadcast", ui_act(), toggles(nameof(broadcasting)), then(PROC_REF(broadcasting_reported)))
	op("change_listening", ui_act("change_listening"), needs(req(PROC_REF(can_change_level))), then(PROC_REF(ui_act_change_listening)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/relay))

/obj/machinery/telecomms/relay/Options_Menu()
	var/list/data = ..()
	data["use_listening_level"] = TRUE
	data["use_broadcasting"] = TRUE
	data["use_receiving"] = TRUE
	data["listening_level"] = (listening_level == TCOMMS_STATION_Z)
	data["broadcasting"] = broadcasting
	data["receiving"] = receiving
	return data

/obj/machinery/telecomms/relay/proc/receiving_reported(datum/act/op/A) as num
	report("-% Receiving mode changed. %-")
	return OP_OK

/obj/machinery/telecomms/relay/proc/broadcasting_reported(datum/act/op/A) as num
	report("-% Broadcasting mode changed. %-")
	return OP_OK

/// needs: the relay listens to the station now (it can go back to its own level), or stands on the satellite (it can lock onto the station).
/obj/machinery/telecomms/relay/proc/can_change_level(datum/act/op/A) /*returns: path*/
	return (listening_level == TCOMMS_STATION_Z || read_once(z) == TCOMMS_SATELLITE_Z) ? null : MSG(tcomms/cannot_lock)

/// Locks the relay's signal onto the station, or back onto its own level.
/obj/machinery/telecomms/relay/proc/ui_act_change_listening(datum/act/op/A) as num
	set_listening_level((listening_level == TCOMMS_STATION_Z) ? z : TCOMMS_STATION_Z)
	report("-% [src]'s signal has been successfully changed.")
	return OP_OK

// ---- the bus ----

CAPABILITIES(/obj/machinery/telecomms/bus)
	configure(uses_power(idle = 1000))
	op("change_freq", ui_act("change_freq"), asks(/datum/prompt/number, fields = list("question" = "Specify a new frequency for new signals to change to. Enter 0 to turn off frequency changing. Decimals assigned automatically.", "default" = computed(PROC_REF(change_freq_default)))), then(PROC_REF(change_frequency_entered)))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/bus))

/obj/machinery/telecomms/bus/Options_Menu()
	var/list/data = ..()
	data["use_change_freq"] = TRUE
	data["change_freq"] = change_frequency
	return data

/// The question's default: the frequency it changes to now, in GHz.
/obj/machinery/telecomms/bus/proc/change_freq_default(datum/act/op/A) as num
	return change_frequency ? change_frequency / 10 : 0

/// The answer is the frequency signals change to; 0 turns frequency changing off.
/obj/machinery/telecomms/bus/proc/change_frequency_entered(datum/act/op/A) as num
	var/datum/request/P = A.answer
	set_change_frequency(P?.value)
	return OP_OK

/obj/machinery/telecomms/bus/proc/set_change_frequency(newfreq as num) as null
	if(!newfreq)
		change_frequency = ZERO_FREQ
		tracked_changed(src, nameof(change_frequency))
		report("-% Frequency changing deactivated %-")
		return
	newfreq = tcomms_tenths(newfreq)
	if(newfreq < TCOMMS_FREQ_LIMIT)
		change_frequency = num_or_null(newfreq)
		tracked_changed(src, nameof(change_frequency))
		report("-% New frequency to change to assigned: \"[newfreq] GHz\" %-")

// ---- ranged machines: the receiver and the broadcaster ----

/obj/machinery/telecomms/broadcaster
	ranged = "use_broadcast_range"

/obj/machinery/telecomms/receiver
	ranged = "use_receive_range"

CAPABILITIES(/obj/machinery/telecomms/receiver)
	configure(machine_usage(interact_offline = TRUE))
	configure(uses_power(idle = 600))
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/receiver))
