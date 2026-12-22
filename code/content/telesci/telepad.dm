///SCI TELEPAD///
/obj/machinery/telepad
	name = "telepad"
	desc = "A bluespace telepad used for teleporting objects to and from a location."
	icon = 'icons/obj/telescience.dmi'
	icon_state = "pad-idle"
	anchored = TRUE
	use_power = USE_POWER_IDLE
	var/efficiency as num|null

// This board declares no req_components, so its default parts are listed here instead of read off the board.
/obj/machinery/telepad/default_parts(obj/item/circuitboard/board)
	var/list/gen /*: list(path = num) */ = list(
		/obj/item/bluespace_crystal = 1,
		/obj/item/stock_parts/capacitor = 2,
		/obj/item/stock_parts/console_screen = 1,
		/obj/item/stack/cable_coil = 5,
	)
	return gen

/obj/machinery/telepad/proc/prepare_empty_parts() as null
	rel_take_all(src, nameof(component_parts))
	RefreshParts()

/obj/machinery/telepad/RefreshParts()
	var/E = get_part_rating(/obj/item/stock_parts/capacitor)
	efficiency = E

/**
 * Old attackby: fingerprinted on any item, then tried a part replacement,
 * falling through to the base attackby (the signal, etc.) otherwise. The
 * fingerprint applies even when the item isn't a part replacer, so this
 * can't reuse the shared part_replacement() op.
 */
/obj/machinery/telepad/proc/interaction_part_replacement_impl(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return default_part_replacement(A.actor, A.held) ? OP_OK : OP_DECLINE

CAPABILITIES(/obj/machinery/telepad)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/telesci_pad), maintenance_flags = MACHINE_MAINT_STANDARD))
	setup(PROC_REF(prepare_empty_parts))
	configure(uses_power(idle = 200, active = 5000))
	op("use_multitool", tool(TOOL_MULTITOOL), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(multitool_used)))
	op("part_replacement_impl", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), then(PROC_REF(interaction_part_replacement_impl)))

/obj/machinery/telepad/proc/multitool_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!panel_open)
		return OP_OK
	var/obj/item/multitool/multitool = tool
	rel_set(multitool, nameof(multitool.connectable), src)
	to_chat(user, span_warning("You save the data in the [multitool.name]'s buffer."))
	return OP_OK
