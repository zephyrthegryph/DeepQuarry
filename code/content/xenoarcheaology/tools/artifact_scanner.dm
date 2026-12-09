/obj/machinery/artifact_scanpad
	name = "Anomaly Scanner Pad"
	desc = "Place things here for scanning."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "tele0"
	anchored = TRUE
	density = FALSE

CAPABILITIES(/obj/machinery/artifact_scanpad)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/artifact_scanpad), maintenance_flags = MACHINE_MAINT_STANDARD))
	op("part_replacement", item(/obj/item/storage/part_replacer), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), then(TYPE_PROC_REF(/obj/machinery, op_part_replacement)))
	default_parts()

