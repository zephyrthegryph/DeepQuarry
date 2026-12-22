/obj/machinery/reagent_refinery/splitter
	name = "Industrial Chemical Splitter"
	desc = "A large machine made for transfering industrial chemicals to multiple machines equally."
	icon_state = "splitter"
	density = TRUE
	anchored = TRUE
	default_max_vol = 60 // smoll

CAPABILITIES(/obj/machinery/reagent_refinery/splitter)
	configure(uses_power(idle = 0, active = 0))
	after_init(0, then(PROC_REF(apply_default_parts)))
	without("reagent_refinery_set_transfer_amount")
	climb()
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/industrial_reagent_splitter)))

/obj/machinery/reagent_refinery/splitter/refinery_step()
	if(!anchored)
		return

	if(broken_now())
		return

	splitter_transfer()

/obj/machinery/reagent_refinery/proc/splitter_transfer() as num
	if(amount_per_transfer_from_this <= 0 || reagents.total_volume <= 0)
		return 0

	var/list/target_list /*: list(/obj/machinery/reagent_refinery) */ = list()
	var/list/dir_list /*: list(num) */ = list()
	var/list/possible_dirs /*: list(num) */ =  list(turn(dir, 90), turn(dir, -90))
	if(prob(50)) // So neither side has priority
		possible_dirs =  list(turn(dir, -90), turn(dir, 90))
	for(var/dir_check in possible_dirs)
		var/obj/machinery/reagent_refinery/target = locate_within(get_step(get_turf(src),dir_check), /obj/machinery/reagent_refinery)
		if(!target)
			continue
		target_list += list(target)
		dir_list += list(dir_check)
	if(!target_list.len)
		return 0

	// Dynamically set by reagent amount, we always want half
	set_amount_per_transfer_from_this(reagents.total_volume / target_list.len)
	if(amount_per_transfer_from_this < 0.5)
		return 0

	var/total_transfered = 0
	for(var/i = 1 to target_list.len)
		var/scan_dir = dir_list[i]
		var/scan_targ = target_list[i]
		if(reagents.total_volume >= minimum_reagents_for_transfer(scan_targ))
			total_transfered += transfer_tank(reagents, scan_targ, scan_dir)
	return total_transfered

/obj/machinery/reagent_refinery/splitter/handle_transfer(atom/origin_machine, datum/reagents/RT, source_forward_dir as num, transfer_rate as num)
	// pumps, furnaces, splitters and filters can only be FED in a straight line
	if(source_forward_dir != dir)
		return 0
	. = ..(origin_machine, RT, source_forward_dir, transfer_rate)

/obj/machinery/reagent_refinery/splitter/examine(mob/user, infix as text, suffix as text)
	. = ..()
	. += "The meter shows [reagents.total_volume]u / [reagents.maximum_volume]u."
	tutorial(REFINERY_TUTORIAL_SPLITTEROUTPUT|REFINERY_TUTORIAL_INPUT, .)

/// A splitter feeds a hub from either side.
/obj/machinery/reagent_refinery/splitter/hub_intake(back as num)
	return back in list(turn(dir, 90), turn(dir, -90))
