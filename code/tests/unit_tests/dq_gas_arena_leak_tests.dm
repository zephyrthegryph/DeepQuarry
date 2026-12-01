// Arena slot leak (doc/rewrite/ownership.md §8): every /datum/gas_mixture holds a Rust arena slot,
// freed only when the mixture is destroyed. A mixture nobody owns (an orphan) is dropped by BYOND
// without Destroy() and its slot leaks. These tests build and tear down pipe machinery and
// networks, then ask the arena (vg_gas_retain_mixtures()) how many slots no live datum names.

/// Every live gas mixture datum that still holds a slot.
/proc/dq_gas_arena_live_mixtures()
	. = list()
	for(var/datum/gas_mixture/mix)
		if(!isnull(mix._extools_pointer_gasmixture))
			. += mix

/// How many live mixtures are not being destroyed.
/proc/dq_gas_arena_live_count()
	. = 0
	for(var/datum/gas_mixture/mix as anything in dq_gas_arena_live_mixtures())
		if(!QDELETED(mix))
			.++

/datum/unit_test/dq_gas_arena_slots_return_to_baseline

/datum/unit_test/dq_gas_arena_slots_return_to_baseline/Run()
	// Baseline: drop slots that were already stale, then count what is alive.
	vg_gas_retain_mixtures(dq_gas_arena_live_mixtures())
	var/baseline_live = dq_gas_arena_live_count()
	var/list/baseline_set = list()
	for(var/datum/gas_mixture/known as anything in dq_gas_arena_live_mixtures())
		baseline_set[known] = TRUE

	var/list/run = dq_atmos_test_find_clear_pipe_run(3)
	TEST_ASSERT_NOTNULL(run, "no clear floor run for the arena leak test")
	var/turf/A = run[1]
	var/turf/B = run[2]
	var/turf/C = run[3]
	var/axis = get_dir(A, B) | get_dir(B, A)

	// pipe - pump - pipe: a binary device between two pipelines (PROTO ports bound to the
	// region mixtures, private until bound).
	var/obj/machinery/atmospherics/pipe/simple/P1 = new(A)
	P1.set_dir(axis)
	P1.initialize_directions = axis
	var/obj/machinery/atmospherics/binary/pump/pump = new(B, get_dir(A, B))
	var/obj/machinery/atmospherics/pipe/simple/P2 = new(C)
	P2.set_dir(axis)
	P2.initialize_directions = axis
	var/list/machines = list(P1, pump, P2)
	for(var/obj/machinery/atmospherics/machine as anything in machines)
		machine.atmos_init()
	dq_atmos_test_publish_rust_pipenets(machines)
	TEST_ASSERT_NOTNULL(P1.parent, "the fixture pipe did not join a pipeline")

	// Unconnected devices of every port family: unary, trinary, omni, and a turbine.
	var/list/loose = list(
		new /obj/machinery/atmospherics/unary/vent_pump(A),
		new /obj/machinery/atmospherics/trinary/mixer(B),
		new /obj/machinery/atmospherics/omni/mixer(C),
		new /obj/machinery/atmospherics/pipeturbine(A),
	)

	// Two legacy networks merged, and one rebuilt from member mixtures.
	var/datum/pipe_network/receiver = new
	rel_set(receiver, nameof(receiver.air), new /datum/gas_mixture(70))
	var/datum/pipe_network/donor = new
	rel_set(donor, nameof(donor.air), new /datum/gas_mixture(70))
	receiver.merge(donor)
	TEST_ASSERT(QDELETED(donor), "the merged donor network survived")

	// Teardown.
	for(var/obj/machinery/atmospherics/machine as anything in machines + loose)
		qdel(machine)
	qdel(receiver)
	SSair.rust_commit_pending_pipenets()
	// The floor snapshots dq_atmos_test_find_clear_pipe_run() took are fixture mixtures held until the test's restore: put the floors back first so
	// only what the machinery and networks left behind is counted.
	dq_atmos_test_restore_state()

	var/leaked = vg_gas_retain_mixtures(dq_gas_arena_live_mixtures())
	TEST_ASSERT_EQUAL(leaked, 0, "[leaked] arena slot(s) lost their gas mixture without it being destroyed (an orphaned mixture)")
	var/after_live = dq_gas_arena_live_count()
	if(after_live > baseline_live)
		for(var/datum/gas_mixture/mix as anything in dq_gas_arena_live_mixtures())
			if(baseline_set[mix] || QDELETED(mix))
				continue
			var/datum/owner_datum = owner_of(mix)
			log_test("gas arena leak: [REF(mix)] volume=[mix.return_volume()] own_holder_ref=[mix.own_holder_ref] own_slot=[mix.own_slot] owner=[owner_datum ? "[owner_datum.type] [REF(owner_datum)]" : "none"]")
	TEST_ASSERT(after_live <= baseline_live, "live gas mixtures went from [baseline_live] to [after_live]: a destroyed machine or network left a mixture alive")

/// Takes a temporary out of a mixture the way a caller does and lets go of it (the caller never qdel()s it).
/proc/dq_gas_arena_test_drop_temporaries(datum/gas_mixture/source)
	source.remove_ratio(0.5)
	source.remove(1)
	source.copy()

/// A mixture a caller takes out of another and drops without qdel() must not keep its arena slot.
/datum/unit_test/dq_gas_arena_dropped_temporary_frees_slot

/datum/unit_test/dq_gas_arena_dropped_temporary_frees_slot/Run()
	vg_gas_retain_mixtures(dq_gas_arena_live_mixtures())
	var/datum/gas_mixture/source = new(CELL_VOLUME)
	source.adjust_gas(/datum/gas/oxygen, 50)
	for(var/i in 1 to 20)
		dq_gas_arena_test_drop_temporaries(source)
	var/leaked = vg_gas_retain_mixtures(dq_gas_arena_live_mixtures())
	TEST_ASSERT_EQUAL(leaked, 0, "[leaked] arena slot(s) were left by temporaries dropped without qdel")

/// A hotspot exposure step takes a sample of the turf's air, reacts it and gives it back: it must not leave a slot behind.
/datum/unit_test/dq_gas_arena_hotspot_exposure_frees_slot

/datum/unit_test/dq_gas_arena_hotspot_exposure_frees_slot/Run()
	var/turf/simulated/T = null
	for(var/turf/simulated/sim_turf in world)
		if(sim_turf.turf_air())
			T = sim_turf
			break
	TEST_ASSERT_NOTNULL(T, "no air-bearing turf for the hotspot leak test")
	dq_atmos_test_snapshot_air_around(T)
	if(T.active_hotspot)
		qdel(T.active_hotspot)
		T.active_hotspot = null
	var/datum/gas_mixture/air = T.return_air()
	air.adjust_gas(/datum/gas/plasma, 20)
	air.adjust_gas(/datum/gas/oxygen, 50)
	heat_set(air, PLASMA_MINIMUM_BURN_TEMPERATURE + 300, HEAT_SOURCE_OTHER)
	T.hotspot_expose(PLASMA_MINIMUM_BURN_TEMPERATURE + 300, CELL_VOLUME, soh = TRUE)
	var/obj/effect/hotspot/fire = T.active_hotspot
	TEST_ASSERT_NOTNULL(fire, "no hotspot to expose")
	vg_gas_retain_mixtures(dq_gas_arena_live_mixtures())
	fire.just_spawned = FALSE
	fire.volume = CELL_VOLUME * 0.25
	for(var/i in 1 to 10)
		fire.perform_exposure()
	var/leaked = vg_gas_retain_mixtures(dq_gas_arena_live_mixtures())
	if(!QDELETED(fire))
		qdel(fire)
	T.active_hotspot = null
	dq_atmos_test_restore_state()
	TEST_ASSERT_EQUAL(leaked, 0, "[leaked] arena slot(s) were left by hotspot exposure steps")
