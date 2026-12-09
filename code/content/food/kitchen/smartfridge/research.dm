/*
 * Xenobiological
 */
CAPABILITIES(/obj/machinery/smartfridge/secure/extract)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/smartfridge/science))

/obj/machinery/smartfridge/secure/extract
	name = "\improper Biological Sample Storage"
	desc = "A refrigerated storage unit for xenobiological samples."
	icon_contents = "slime"
	req_access = list(ACCESS_RESEARCH)

/obj/machinery/smartfridge/secure/extract/accept_check(obj/item/O as obj)
	if(istype(O, /obj/item/slime_extract) || istype(O, /obj/item/slimepotion))
		return 1
	return 0
