/// Every mech/fighter/micro-mech blueprint has a valid `result`.
/datum/unit_test/mech_construction/Run()
	var/failed = FALSE
	for(var/datum/mecha_blueprint/path as anything in subtypesof(/datum/mecha_blueprint))
		if(!initial(path.id))
			continue
		var/datum/mecha_blueprint/blueprint = mecha_blueprint_of(path)
		if(!blueprint || !blueprint.result || !ispath(blueprint.result))
			TEST_NOTICE(src, "[path]: Mech Construction - Had invalid result \"[blueprint?.result]\", must be a path.")
			failed = TRUE
	if(failed)
		TEST_FAIL("Mech Construction - A mecha blueprint had incorrect data.")

/datum/unit_test/all_machine_circuits_must_be_printable/Run()
	// get a list of all construction frames that automatically populate their circuitboard, we don't need to test for these
	var/list/prepopulated_circuits = list()
	for(var/datum/frame/frame_types/path as anything in subtypesof(/datum/frame/frame_types))
		var/obj/item/circuitboard/circuit = initial(path.circuit)
		if(!circuit)
			continue
		prepopulated_circuits |= circuit

	// Get all machines with circuitboards
	var/list/all_circuitboard_machines = list()
	for(var/obj/machinery/path as anything in subtypesof(/obj/machinery))
		var/obj/item/circuitboard/circuit = machine_rules_of_type(path).circuit_type
		if(!circuit)
			continue
		all_circuitboard_machines |= circuit

	// Check all circuits that are need has a techweb design
	all_circuitboard_machines -= prepopulated_circuits
	for(var/id in SSresearch.techweb_designs)
		var/datum/design_techweb/design = SSresearch.techweb_designs[id]
		if(!istext(design.build_path) && !(design.build_path in subtypesof(/obj/item/circuitboard))) // a board is a path, or a VARIANT() reference
			continue
		all_circuitboard_machines -= design.build_path

	var/failed = FALSE
	if(length(all_circuitboard_machines))
		for(var/obj/item/circuitboard/circuit as anything in all_circuitboard_machines)
			if(istext(circuit))
				if(variant_initial(circuit, "hidden")) // Intentionally not meant to show up on station
					continue
				TEST_NOTICE(src, "[circuit] - Missing a circuit from techweb. Ensure a techweb entry exists, or [variant_initial(circuit, "build_path")] will not be constructable in round.")
			else if(ispath(circuit))
				if(initial(circuit.hidden)) // Intentionally not meant to show up on station
					continue
				TEST_NOTICE(src, "[circuit] - Missing a circuit from techweb. Ensure a techweb entry exists, or [circuit.build_path] will not be constructable in round.")
			else
				TEST_NOTICE(src, "[circuit] - is a LEGACY STRING and must be converted to a path!!!")
			failed = TRUE

	if(failed)
		TEST_FAIL("missing circuitboard print recipies.")

/datum/unit_test/all_default_circuits_must_match_machines

/datum/unit_test/all_default_circuits_must_match_machines/Run()
	var/failed = FALSE
	var/list/mismatches = list()

	// Check the machine deconstructs into the board
	for(var/obj/machinery/machine_path as anything in subtypesof(/obj/machinery))
		if((machine_path in typesof(/obj/machinery/airlock_sensor)) || (machine_path in typesof(/obj/machinery/embedded_controller/radio/airlock))) // Snowflake multi-type airlock board
			continue
		if(machine_path == /obj/machinery/power/smes) // Ignore this snowflake basetype that isn't constructable
			continue
		if(machine_path == /obj/machinery/power/smes/p2_test) // The plain unit of the SMES behaviour tests: a fixture no board builds
			continue
		if((machine_path in typesof(/obj/machinery/fixture_default_parts_probe)) || (machine_path in typesof(/obj/machinery/fixture_default_parts_probe_plain))) // The default-parts test fixtures borrow a real board
			continue
		if(machine_path == /obj/machinery/computer/mfc_probe) // The plain console of the console behaviour tests: a fixture with a borrowed board
			continue
		if(!machine_rules_of_type(machine_path).circuit_type)
			continue
		var/obj/item/circuitboard/board_path = machine_rules_of_type(machine_path).circuit_type
		if(!board_path)
			continue

		// Get to the actual test!
		var/board_builds = istext(board_path) ? variant_initial(board_path, "build_path") : board_path.build_path // a board is a path, or a VARIANT() reference
		if(!(machine_path in typesof(board_builds))) // This should be stricted someday... but not today.
			TEST_NOTICE(src, "[machine_path]'s default board does not match the machine it constructs. \"[board_path]\".")
			mismatches += "[machine_path] -> [board_path] (builds [board_builds])"
			failed = TRUE

	if(failed)
		TEST_FAIL("machine had an incorrect circuitboard in its definition: [english_list(mismatches)].")
