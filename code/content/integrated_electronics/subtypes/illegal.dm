/obj/item/integrated_circuit/illegal
	complexity = 3
	category_text = "Illegal Parts"
	power_draw_per_use = 50

/obj/item/integrated_circuit/illegal/EPv2_Discoverer
	name = "\improper EPv2 Discovery circuit"
	desc = "Finds all Exonet devices currently connected to the node (even if not publicly listed)."
	extended_desc = "An EPv2 address is a string with the format of XXXX:XXXX:XXXX:XXXX.  Data can be received using the \
	second pin, with additonal data reserved for the third pin.  When a message is received, the second activation pin \
	will pulse whatever's connected to it.  Pulsing the first activation pin will set the given EPv2 address.\
	\
	Note: Discovering Exonet Devices sends off a ping to each device, making it a 'noisy' circuit."
	icon_state = "signal_illegal"
	complexity = 3
	outputs = list("addresses found" = IC_PINTYPE_LIST)
	activators = list("start discovery" = IC_PINTYPE_PULSE_IN, "on addresses found" = IC_PINTYPE_PULSE_OUT)
	spawn_flags = IC_SPAWN_ILLEGAL
	power_draw_per_use = 300
	var/datum/exonet_protocol/exonet = null
	var/obj/machinery/exonet_node/node = null

/obj/item/integrated_circuit/illegal/EPv2_Discoverer/proc/get_connection_to_tcomms() as num
	if(node && node.on)
		return can_telecomm(src,node)
	return 0

CAPABILITIES(/obj/item/integrated_circuit/illegal/EPv2_Discoverer)
	setup(PROC_REF(prepare_discovery_address))
	ref_one(nameof(node), /obj/machinery/exonet_node)
	owns_one(nameof(exonet), /datum/exonet_protocol, starts = /datum/exonet_protocol)

/obj/item/integrated_circuit/illegal/EPv2_Discoverer/proc/prepare_discovery_address() as null
	exonet.make_address("EPv2_Discovery_circuit-[handle_text(handle_of(src))]")
	desc += "<br>This circuit's EPv2 address is: [exonet.address]"
	rel_set(src, nameof(node), get_exonet_node())
	message_admins("A EPv2 Discovery circuit has been created. [REF(src)]")


/obj/item/integrated_circuit/illegal/EPv2_Discoverer/do_work()
	if(!get_connection_to_tcomms())
		set_pin_data(IC_OUTPUT, 1, null)

		push_data()
		activate_pin(2)
	else
		var/list/addresses /*: list(text) */ = list()

		for(var/datum/exonet_protocol/target_exonet in REGISTRY_MEMBERS(REGISTRY_EXONET_CONNECTIONS))
			if(target_exonet.address && istext(target_exonet.address))
				var/random = rand(200,350)
				random = random / 10
				exonet.send_message(target_exonet.address, "text", "64 bytes received from [exonet.address] ecmp_seq=1 ttl=51 time=[random] ms")
				addresses += target_exonet.address

		set_pin_data(IC_OUTPUT, 1, addresses)

		push_data()
		activate_pin(2)
