CAPABILITIES(/obj/machinery/computer/shuttle_control/mining)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/mining_shuttle)))

/obj/machinery/computer/shuttle_control/mining
	name = "mining shuttle control console"
	shuttle_tag = "Mining"

CAPABILITIES(/obj/machinery/computer/shuttle_control/engineering)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/engineering_shuttle)))

/obj/machinery/computer/shuttle_control/engineering
	name = "engineering shuttle control console"
	shuttle_tag = "Engineering"

CAPABILITIES(/obj/machinery/computer/shuttle_control/research)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/research_shuttle)))

/obj/machinery/computer/shuttle_control/research
	name = "research shuttle control console"
	shuttle_tag = "Research"
