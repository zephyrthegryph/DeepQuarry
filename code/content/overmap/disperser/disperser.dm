//Most interesting stuff happens in disperser_fire.dm
//This is just basic construction and deconstruction and the like

/obj/machinery/disperser
	name = "abstract parent for disperser"
	desc = "You should never see one of these, bap your mappers."
	icon = 'icons/obj/disperser.dmi'
	density = TRUE
	anchored = TRUE

/obj/machinery/disperser/examine(mob/user)
	. = ..()
	if(panel_open)
		. += "The maintenance panel is open."

/obj/machinery/disperser/proc/wrench_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!panel_open)
		to_chat(user, span_notice("The maintenance panel must be screwed open for this!"))
		return OP_OK
	act_message(user, src, MSG_SELF(span_notice("You rotate %T% with %I%.")), \
		MSG_OTHERS(span_infoplain(span_bold("%U%") + " rotates %T% with %I%.")), \
		item = tool)
	set_dir(turn(dir, 90))
	play_sfx(src, SFX_ITEMS_JAWS_PRY)
	return OP_OK

/obj/machinery/disperser/proc/screwdriver_used(datum/act/op/A) as num
	return OP_DECLINE

CAPABILITIES(/obj/machinery/disperser)
	configure(machine_rules(maintenance_flags = MACHINE_MAINT_STANDARD))
	configure(uses_power(idle = 200))
	op("use_crowbar", tool(TOOL_CROWBAR), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(crowbar_used)))
	op("use_wrench", tool(TOOL_WRENCH), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(wrench_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	default_parts()

/obj/machinery/disperser/proc/crowbar_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(default_part_replacement(user, tool))
		return OP_OK
	return OP_DECLINE

CAPABILITIES(/obj/machinery/disperser/front)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/disperserfront)))

/obj/machinery/disperser/front
	name = "obstruction removal ballista beam generator"
	desc = "A complex machine which shoots concentrated material beams.\
		<br>A sign on it reads: <i>STAY CLEAR! DO NOT BLOCK!</i>"
	icon_state = "front"

CAPABILITIES(/obj/machinery/disperser/middle)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/dispersermiddle)))

/obj/machinery/disperser/middle
	name = "obstruction removal ballista fusor"
	desc = "A complex machine which transmits immense amount of data \
		from the material deconstructor to the particle beam generator.\
		<br>A sign on it reads: <i>EXPLOSIVE! DO NOT OVERHEAT!</i>"
	icon_state = "middle"
	// maximum_component_parts = list(/obj/item/stock_parts = 15)

CAPABILITIES(/obj/machinery/disperser/back)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/disperserback)))

/obj/machinery/disperser/back
	name = "obstruction removal ballista material deconstructor"
	desc = "A prototype machine which can deconstruct materials atom by atom.\
		<br>A sign on it reads: <i>KEEP AWAY FROM LIVING MATERIAL!</i>"
	icon_state = "back"
	density = FALSE
	layer = UNDER_JUNK_LAYER //So the charges go above us.
