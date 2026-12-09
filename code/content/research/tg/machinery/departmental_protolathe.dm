CAPABILITIES(/obj/machinery/rnd/production/protolathe/department)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department))

/obj/machinery/rnd/production/protolathe/department
	name = "department protolathe"
	desc = "A special protolathe with a built in interface meant for departmental usage, with built in ExoSync receivers allowing it to print designs researched that match its ROM-encoded department type."
	icon_state = "protolathe"

CAPABILITIES(/obj/machinery/rnd/production/protolathe/department/engineering)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department/engineering))

/obj/machinery/rnd/production/protolathe/department/engineering
	name = "department protolathe (Engineering)"
	allowed_department_flags = DEPARTMENT_BITFLAG_ENGINEERING
	stripe_color = "#EFB341"

CAPABILITIES(/obj/machinery/rnd/production/protolathe/department/service)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department/service))

/obj/machinery/rnd/production/protolathe/department/service
	name = "department protolathe (Service)"
	allowed_department_flags = DEPARTMENT_BITFLAG_SERVICE
	stripe_color = "#83ca41"

CAPABILITIES(/obj/machinery/rnd/production/protolathe/department/medical)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department/medical))

/obj/machinery/rnd/production/protolathe/department/medical
	name = "department protolathe (Medical)"
	allowed_department_flags = DEPARTMENT_BITFLAG_MEDICAL
	stripe_color = "#52B4E9"

CAPABILITIES(/obj/machinery/rnd/production/protolathe/department/cargo)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department/cargo))

/obj/machinery/rnd/production/protolathe/department/cargo
	name = "department protolathe (Cargo)"
	allowed_department_flags = DEPARTMENT_BITFLAG_CARGO
	stripe_color = "#956929"

CAPABILITIES(/obj/machinery/rnd/production/protolathe/department/science)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department/science))

/obj/machinery/rnd/production/protolathe/department/science
	name = "department protolathe (Science)"
	allowed_department_flags = DEPARTMENT_BITFLAG_SCIENCE
	stripe_color = "#D381C9"

CAPABILITIES(/obj/machinery/rnd/production/protolathe/department/security)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/machine/protolathe/department/security))

/obj/machinery/rnd/production/protolathe/department/security
	name = "department protolathe (Security)"
	allowed_department_flags = DEPARTMENT_BITFLAG_SECURITY
	stripe_color = "#DE3A3A"
