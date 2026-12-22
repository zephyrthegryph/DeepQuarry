/datum/unit_test/generated_station_microgrid_failure_recovery

/datum/unit_test/generated_station_microgrid_failure_recovery/Run()
	var/datum/generated_station_planner/planner = new
	// The planner's default grid is 160x160 now; a 96x96 station centred on the level fits the test world
	// (the old fixed origin maxx - 73 assumed a 72-tile station and put the default one out of bounds).
	var/datum/generated_station_spec/spec = planner.plan(5150, 96, 96)
	TEST_ASSERT_NOTNULL(spec, "Microgrid test station was not planned: [planner.error_message]")
	var/datum/generated_station_materializer/materializer = new
	var/origin_x = max(1, round((world.maxx - spec.grid_width) / 2))
	var/origin_y = max(1, round((world.maxy - spec.grid_height) / 2))
	var/datum/generated_station_materialization/materialized = materializer.materialize(spec, world.maxz, origin_x, origin_y)
	TEST_ASSERT_NOTNULL(materialized, "Microgrid test station did not materialize: [materializer.last_failure_details]")
	var/datum/generated_station_utility_builder/builder = new
	var/datum/generated_station_utility_topology/topology = builder.build(spec, materialized)
	TEST_ASSERT_NOTNULL(topology, "Microgrid test station did not build physical utilities")
	// Power regions are assigned by the native power step after the cables and machines are placed, not
	// during the build: give it up to 10 s of real ticks.
	var/waited = 0
	while(!topology.power_available() && waited < 100)
		sleep(1)
		waited++
	TEST_ASSERT(topology.power_available(), "Operational generated microgrid did not provide physical power within [waited] ds")
	var/list/smes_charges = list()
	var/list/generators = list()
	for(var/obj/machinery/power/smes/SMES in topology.power_objects)
		smes_charges[SMES] = SMES.stored_charge()
		SMES.set_stored_charge(0)
	for(var/obj/machinery/power/generator/generated_station/generator in topology.power_objects)
		generators += generator
		generator.set_broken_condition(TRUE)
	TEST_ASSERT(!topology.power_available(), "Generated microgrid remained available after every source was depleted")
	for(var/obj/machinery/power/smes/SMES as anything in smes_charges)
		SMES.set_stored_charge(smes_charges[SMES])
	for(var/obj/machinery/power/generator/generated_station/generator as anything in generators)
		generator.set_broken_condition(FALSE)
	TEST_ASSERT(topology.power_available(), "Generated microgrid did not recover after restoring its physical sources")
	qdel(topology)
	qdel(builder)
	qdel(materialized)
	qdel(spec)
	qdel(materializer)
	qdel(planner)

/datum/unit_test/generated_station_repeated_materialization_is_bounded

/datum/unit_test/generated_station_repeated_materialization_is_bounded/Run()
	// A 96x96 station centred on the level: the old origin maxx - 73 assumed a 72-tile station, and the
	// planner's 160x160 default no longer fits there.
	for(var/seed in list(101, 101, 101))
		var/datum/generated_station_planner/planner = new
		var/datum/generated_station_spec/spec = planner.plan(seed, 96, 96)
		TEST_ASSERT_NOTNULL(spec, "Repeated generated-station plan failed for seed [seed]: [planner.error_message]")
		var/origin_x = max(1, round((world.maxx - spec.grid_width) / 2))
		var/origin_y = max(1, round((world.maxy - spec.grid_height) / 2))
		var/datum/generated_station_materializer/materializer = new
		var/datum/generated_station_materialization/materialized = materializer.materialize(spec, world.maxz, origin_x, origin_y)
		TEST_ASSERT_NOTNULL(materialized, "Repeated generated-station materialization failed for seed [seed]: [materializer.last_failure_details]")
		var/datum/expedition_site/site = new(world.maxz, EXP_DIFF_LOW)
		rel_set(site, nameof(site.station_spec), spec)
		rel_set(site, nameof(site.station_materialization), materialized)
		TEST_ASSERT(site.initialize_generated_station_runtime(), "Repeated station failed runtime initialization for seed [seed]")
		TEST_ASSERT(site.initialize_generated_station_infrastructure(), "Repeated station failed infrastructure initialization for seed [seed]")
		var/atom_count = 0
		var/breathable_floor_count = 0
		for(var/turf/open/T in block(locate(origin_x, origin_y, world.maxz), locate(origin_x + spec.grid_width - 1, origin_y + spec.grid_height - 1, world.maxz)))
			for(var/atom/movable/thing in contents_of(T))
				if(!QDELETED(thing))
					atom_count++
			if(istype(T, /turf/simulated/floor) && istype(get_area(T), /area/generated_station))
				breathable_floor_count++
				TEST_ASSERT(abs(T.turf_air().return_pressure() - ONE_ATMOSPHERE) < 5, "Seed [seed] contains an unpressurized generated floor")
		TEST_ASSERT(breathable_floor_count > 100, "Seed [seed] produced too little habitable station floor")
		TEST_ASSERT(atom_count < 2500, "Seed [seed] exceeded the generated-station atom budget ([atom_count])")
		var/list/owned_atoms = materialized.owned_furnishing_atoms.Copy()
		owned_atoms |= materialized.doors
		owned_atoms |= materialized.infrastructure
		if(materialized.entry())
			owned_atoms |= materialized.entry()
		var/station_id = spec.id
		qdel(site)
		stoplag(1)
		TEST_ASSERT_NULL(generated_station_runtime(station_id), "Deleted generated site leaked its runtime registry entry")
		for(var/atom/movable/owned_atom as anything in owned_atoms)
			TEST_ASSERT(QDELETED(owned_atom), "Deleted generated site left owned atom [owned_atom.type] live")
		qdel(materializer)
		qdel(planner)
