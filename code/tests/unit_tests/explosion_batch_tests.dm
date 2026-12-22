// Batched explosions and the shared EMP ladder (doc/rewrite/damage.md §7, D5).
// Atoms reached by an explosion get their blast packets from
// SSexplosions.deliver_blast_batches(): grouped by type, bounded by a budget,
// with container contents queued in bulk. Objects are destroyed by integrity.

GLOBAL_LIST_EMPTY(blast_probe_log)

/obj/structure/fixture_blast_probe
	name = "blast probe"
	max_integrity = 100

/// Records that the blast reached the probe (ex_act() starts the explode action), and leaves the default to land.
/obj/structure/fixture_blast_probe/proc/log_blast(datum/act/A) as text
	GLOB.blast_probe_log += type
	return HOOK_DECLINE

CAPABILITIES(/obj/structure/fixture_blast_probe)
	extend(/datum/act/explode, instead(then(PROC_REF(log_blast))))

/obj/structure/fixture_blast_probe/alpha
/obj/structure/fixture_blast_probe/beta

/datum/unit_test/explosion_batch
	abstract_type = /datum/unit_test/explosion_batch

/// Deliver a blast of `severity` to `atoms` the way an explosion epoch does.
/datum/unit_test/explosion_batch/proc/blast(list/atoms /*: list(/atom) */, severity as num, budget = INFINITY) as num
	for(var/atom/movable/AM as anything in atoms)
		SSexplosions.queue_blast(AM, severity)
	return SSexplosions.deliver_blast_batches(budget, FALSE)


/// A final blast target can die just as the slice runs out. Resuming must
/// still finish all five physical pieces, exactly once, without another target.
/datum/unit_test/explosion_batch/rat_spray/Run()
	var/turf/site = test_floor()
	var/list/before = contents_of(site, /obj/effect/decal/cleanable/blood/gibs)
	var/mob/living/simple_mob/animal/passive/mouse/rat/R = allocate(/mob/living/simple_mob/animal/passive/mouse/rat, site)
	SSexplosions.queue_blast(R, 1)
	SSexplosions.deliver_blast_batches(1, TRUE)
	TEST_ASSERT(SSexplosions.deliver_blast_batches(INFINITY, FALSE), "remaining spray must drain")
	// The death animation normally expires after the synchronous test exits.
	for(var/atom/movable/overlay/animation in contents_of(site, /atom/movable/overlay))
		if(animation.master == R)
			qdel(animation)
	var/list/pieces = contents_of(site, /obj/effect/decal/cleanable/blood/gibs) - before
	TEST_ASSERT_EQUAL(length(pieces), 5, "rat leaves the complete generic spray")
	var/cores = 0
	for(var/obj/effect/decal/cleanable/blood/gibs/G as anything in pieces)
		if(istype(G, /obj/effect/decal/cleanable/blood/gibs/core))
			cores++
		qdel(G)
	TEST_ASSERT_EQUAL(cores, 1, "exactly one core")

/// A salvaged fitting must describe every orientation without allocating
/// temporary machines in the blast's destroy transaction.
/datum/unit_test/explosion_batch/fitting_geometry/Run()
	var/list/devices = list(
		/obj/machinery/atmospherics/unary/vent_scrubber/on,
		/obj/machinery/atmospherics/unary/vent_pump/on,
		/obj/machinery/atmospherics/pipe/simple,
		/obj/machinery/atmospherics/pipe/simple/heat_exchanging/junction,
		/obj/machinery/atmospherics/pipe/manifold,
		/obj/machinery/atmospherics/pipe/manifold4w,
		/obj/machinery/atmospherics/binary/pump,
		/obj/machinery/atmospherics/trinary/atmos_filter,
		/obj/machinery/atmospherics/tvalve/mirrored,
		/obj/machinery/atmospherics/valve,
		/obj/machinery/atmospherics/pipe/zpipe/up)
	for(var/path in devices)
		var/obj/machinery/atmospherics/device = allocate(path)
		for(var/facing in GLOB.alldirs)
			device.set_dir(facing)
			device.initialize_directions = initial(device.initialize_directions)
			device.init_dir()
			TEST_ASSERT_EQUAL(SSmachines.get_init_dirs(path, facing), device.get_init_dirs(), "fitting mask [path] facing [facing]")

/// Outcome parity: which fixture objects survive each severity ring, and with
/// what integrity, against the deleted severity ladders. The old ladders were
/// coin flips (`prob` then `qdel`); a ring's outcome matches when the new
/// deterministic result is within 0.5 of the old chance of destruction.
/datum/unit_test/explosion_batch/outcome_parity

/datum/unit_test/explosion_batch/outcome_parity/Run()
	// type = old chance of destruction at severity 1, 2, 3
	var/list/fixture = list(
		/obj/item/paper = list(1, 0.5, 0.05),
		/obj/structure/bed = list(1, 0.5, 0.05),
		/obj/structure/closet = list(1, 0.5, 0.05),
		/obj/item/cell = list(1, 0.5, 0.25),
		/obj/structure/fixture_blast_probe = list(1, 0.5, 0.05),
	)
	var/list/remaining = list(1, 0.5, 0.75) // integrity fraction left per ring
	for(var/path in fixture)
		var/list/old_chance = fixture[path]
		for(var/severity in 1 to 3)
			var/obj/O = allocate(path, test_floor())
			var/max_int = O.max_integrity
			blast(list(O), severity)
			var/destroyed = QDELETED(O) ? 1 : 0
			TEST_ASSERT(abs(destroyed - old_chance[severity]) <= 0.5, "[path] at severity [severity]: destroyed=[destroyed], the old ladder destroyed it [old_chance[severity] * 100]% of the time")
			if(!destroyed)
				TEST_ASSERT(abs(O.get_integrity() - max_int * remaining[severity]) <= 1, "[path] at severity [severity] kept [O.get_integrity()]/[max_int] integrity, expected [max_int * remaining[severity]]")
			if(severity == 1)
				TEST_ASSERT(destroyed, "[path] survived a devastating blast")


/// A container's contents take the blast with it, queued in bulk, and spill
/// when the container is destroyed.
/datum/unit_test/explosion_batch/contents_spill

/datum/unit_test/explosion_batch/contents_spill/Run()
	var/turf/T = test_floor()
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	var/obj/structure/fixture_blast_probe/inner = allocate(/obj/structure/fixture_blast_probe, C)
	C.set_opened(FALSE)
	inner.forceMove(C)
	blast(list(C), 1)
	TEST_ASSERT(QDELETED(C), "a devastating blast should destroy the closet")
	TEST_ASSERT(!QDELETED(inner), "the closet shields its contents one step")
	TEST_ASSERT_EQUAL(inner.loc, T, "a destroyed closet spills its contents onto the turf")
	TEST_ASSERT_EQUAL(inner.get_integrity(), inner.max_integrity * 0.5, "contents take the blast one step down (severity 2)")

	// Severity 3 leaves both standing, and the closet shields its contents entirely.
	var/obj/structure/closet/C2 = allocate(/obj/structure/closet, T)
	var/obj/structure/fixture_blast_probe/inner2 = allocate(/obj/structure/fixture_blast_probe, C2)
	inner2.forceMove(C2)
	blast(list(C2), 3)
	TEST_ASSERT(!QDELETED(C2), "a light blast should not destroy a closet")
	TEST_ASSERT_EQUAL(inner2.loc, C2, "an intact closet keeps its contents")
	TEST_ASSERT_EQUAL(inner2.get_integrity(), inner2.max_integrity, "a light blast doesn't reach inside a closet")


/// Delivery stops at the budget and resumes where it stopped; atoms are
/// grouped by type, each hit exactly once at its strongest severity.
/datum/unit_test/explosion_batch/budget_and_grouping

/datum/unit_test/explosion_batch/budget_and_grouping/Run()
	GLOB.blast_probe_log.Cut()
	var/list/atoms = list()
	for(var/i in 1 to 5)
		atoms += allocate(/obj/structure/fixture_blast_probe/alpha, test_floor())
		atoms += allocate(/obj/structure/fixture_blast_probe/beta, test_floor())
	for(var/atom/movable/AM as anything in atoms)
		SSexplosions.queue_blast(AM, 3)
	SSexplosions.queue_blast(atoms[1], 2) // a stronger ring reaches it too
	TEST_ASSERT_EQUAL(SSexplosions.pending_blast_count(), 10, "a doubly reached atom should be queued once")

	TEST_ASSERT(!SSexplosions.deliver_blast_batches(4, FALSE), "delivery should stop at the budget")
	TEST_ASSERT_EQUAL(length(GLOB.blast_probe_log), 4, "exactly the budget's worth of atoms should get packets")
	TEST_ASSERT_EQUAL(SSexplosions.pending_blast_count(), 6, "the rest should stay queued")
	TEST_ASSERT(SSexplosions.deliver_blast_batches(INFINITY, FALSE), "delivery should finish")
	TEST_ASSERT_EQUAL(length(GLOB.blast_probe_log), 10, "every atom should get one packet")

	var/list/expected = list()
	for(var/i in 1 to 5)
		expected += /obj/structure/fixture_blast_probe/alpha
	for(var/i in 1 to 5)
		expected += /obj/structure/fixture_blast_probe/beta
	TEST_ASSERT_EQUAL(jointext(GLOB.blast_probe_log, ","), jointext(expected, ","), "packets should be delivered in type batches")
	var/obj/structure/fixture_blast_probe/first = atoms[1]
	TEST_ASSERT_EQUAL(first.get_integrity(), first.max_integrity * 0.5, "a doubly reached atom takes the strongest severity once")
	GLOB.blast_probe_log.Cut()


/// Bomb-proof objects are never queued.
/datum/unit_test/explosion_batch/bomb_proof

/datum/unit_test/explosion_batch/bomb_proof/Run()
	var/obj/structure/fixture_blast_probe/P = allocate(/obj/structure/fixture_blast_probe, test_floor())
	P.set_resistance_flags(P.resistance_flags | BOMB_PROOF)
	blast(list(P), 1)
	TEST_ASSERT(!QDELETED(P), "a bomb-proof object survives a devastating blast")
	TEST_ASSERT_EQUAL(P.get_integrity(), P.max_integrity, "a bomb-proof object takes no blast")


/// A blast batch is one power topology commit (M3, fixes.md Q13): cables the
/// blast destroys unbind from the Rust graph as they're deleted, but the
/// topology itself only rebuilds on the next `process_power()` -- cutting
/// both cables within the same explosion epoch still yields one clean split,
/// not an intermediate state.
/datum/unit_test/explosion_batch/one_topology_commit

/datum/unit_test/explosion_batch/one_topology_commit/Run()
	var/list/run = power_test_run(4)
	TEST_ASSERT_NOTNULL(run, "no clear floor run for the power batch test")
	if(!run)
		return
	var/list/cables = power_test_line(run)
	var/obj/structure/cable/left_end = cables[1]
	var/obj/structure/cable/right_end = cables[4]
	SSmachines.process_power()
	var/before = left_end.get_power_region()
	TEST_ASSERT(before, "the line should already have a region before the blast")
	TEST_ASSERT(right_end.get_power_region() == before, "the run should start as one network")

	var/obj/structure/cable/cut_a = cables[2]
	var/obj/structure/cable/cut_b = cables[3]
	blast(list(cut_a, cut_b), 1)
	TEST_ASSERT(QDELETED(cut_a) && QDELETED(cut_b), "a devastating blast should cut the cables")
	SSmachines.process_power()
	var/left_after = left_end.get_power_region()
	var/right_after = right_end.get_power_region()
	TEST_ASSERT(left_after, "the left side lost its network after the batched cut")
	TEST_ASSERT(right_after, "the right side lost its network after the batched cut")
	TEST_ASSERT(left_after != right_after, "cutting both cables in the same explosion epoch should still split the network")

	for(var/obj/structure/cable/C as anything in cables)
		if(!QDELETED(C))
			qdel(C)
	for(var/turf/T as anything in run)
		for(var/obj/item/stack/cable_coil/coil in contents_of(T))
			qdel(coil)


/// The one EMP ladder: EMP severities read it forwards, ionic hits backwards,
/// and every target (object or mob) is pulsed through the same path.
/obj/structure/fixture_emp_probe
	name = "emp probe"
	var/last_severity //: num|null

/obj/structure/fixture_emp_probe/emp_act(severity as num, recursive)
	last_severity = severity
	return ..()

/datum/unit_test/explosion_batch/emp_ladder

/datum/unit_test/explosion_batch/emp_ladder/Run()
	for(var/severity in EMP_HEAVY to EMP_HARMLESS)
		var/amount = emp_ionic_damage(severity)
		TEST_ASSERT(amount > 0, "severity [severity] should have an ionic amount")
		TEST_ASSERT_EQUAL(emp_severity_for_ionic(amount), severity, "the ladder should round-trip severity [severity]")
		if(severity > EMP_HEAVY)
			TEST_ASSERT(amount < emp_ionic_damage(severity - 1), "the ladder should weaken with severity")
	TEST_ASSERT_EQUAL(emp_ionic_damage(EMP_NONE), 0, "EMP_NONE carries nothing")
	TEST_ASSERT_EQUAL(emp_severity_for_ionic(0), EMP_HARMLESS, "a spent ionic hit is harmless")
	TEST_ASSERT_EQUAL(emp_severity_for_ionic(1000), EMP_HEAVY, "an overwhelming ionic hit is heavy")
	for(var/i in 1 to 20)
		var/blended = emp_severity_for_ionic(emp_ionic_damage(EMP_HEAVY) - 20)
		TEST_ASSERT(blended == EMP_HEAVY || blended == EMP_MEDIUM, "an amount between rungs lands on one of them, got [blended]")

	var/obj/structure/fixture_emp_probe/target = allocate(/obj/structure/fixture_emp_probe, test_floor())
	for(var/severity in EMP_HEAVY to EMP_HARMLESS)
		target.receive_ionic(emp_ionic_damage(severity))
		TEST_ASSERT_EQUAL(target.last_severity, severity, "an ionic hit pulses at the ladder's severity")

	var/obj/item/projectile/ion/bolt = allocate(/obj/item/projectile/ion)
	var/mob/living/simple_mob/fixture_damage_probe/victim = allocate(/mob/living/simple_mob/fixture_damage_probe)
	TEST_ASSERT_EQUAL(bolt.inflict_injury(victim, BP_TORSO), 0, "an ion bolt pulses instead of injuring")

/// An epoch that ends with nothing left to run (here: woken with nothing queued; in a round, its
/// resolve finished in a step that then yielded) closes the deferred batches it opened.
/datum/unit_test/explosion_idle_epoch_closes_batches

/datum/unit_test/explosion_idle_epoch_closes_batches/Run()
	TEST_ASSERT(!SScontracts.is_contract_batching(), "a contract batch was already open")
	SSexplosions.wake_and_defer_subsystem_updates()
	SSair.set_pipe_topology_dirty(TRUE)
	SSair.rust_commit_pending_pipenets()
	TEST_ASSERT(SSair.rust_pipe_topology_dirty, "published during a gap between resolves")
	TEST_ASSERT(SScontracts.is_contract_batching(), "the epoch opens a contract batch")
	for(var/i in 1 to 40)
		if(!SScontracts.is_contract_batching())
			break
		test_ticks(1)
	TEST_ASSERT(!SSair.rust_pipe_topology_dirty, "epoch did not publish final topology")
	TEST_ASSERT(!SScontracts.is_contract_batching(), "the epoch went to sleep with its contract batch still open")

/// A scheduled air pass inside a yielding resolve must leave the publication
/// for the epoch close. The next normal commit still drains the dirty flag.
/datum/unit_test/explosion_pipe_publication

/datum/unit_test/explosion_pipe_publication/Run()
	SSair.rust_commit_pending_pipenets()
	set_var(SSexplosions, "bulk_resolution_active", TRUE)
	SSair.set_pipe_topology_dirty(TRUE)
	SSair.rust_commit_pending_pipenets()
	var/deferred = SSair.rust_pipe_topology_dirty
	set_var(SSexplosions, "bulk_resolution_active", FALSE)
	SSair.rust_commit_pending_pipenets()
	TEST_ASSERT(deferred, "periodic air work published a partial split")
	TEST_ASSERT(!SSair.rust_pipe_topology_dirty, "final publication was lost")

/// A lane step whose blast delivery runs out of budget resumes it next tick: every queued atom
/// gets its packet and the epoch ends, closing its contract batch.
/datum/unit_test/explosion_epoch_resumes_blast_delivery

/datum/unit_test/explosion_epoch_resumes_blast_delivery/Run()
	TEST_ASSERT(!SScontracts.is_contract_batching(), "a contract batch was already open")
	set_var(SSexplosions, "blast_batch_budget", 2)
	GLOB.blast_probe_log.Cut()
	var/turf/T = test_floor()
	for(var/i in 1 to 6)
		allocate(/obj/structure/fixture_blast_probe/alpha, T)
	explosion(T, 0, 0, 1)
	for(var/i in 1 to 80)
		if(!SScontracts.is_contract_batching())
			break
		test_ticks(1)
	TEST_ASSERT_EQUAL(SSexplosions.pending_blast_count(), 0, "blasts were left queued after the epoch")
	TEST_ASSERT(length(GLOB.blast_probe_log) >= 6, "only [length(GLOB.blast_probe_log)] of 6 probes got a packet")
	TEST_ASSERT(!SScontracts.is_contract_batching(), "the epoch ended with its contract batch still open")

/// Lattices that ask for a redraw while an epoch resolves are queued once and drawn when the resolve flushes: no timer is armed, and the
/// drawn state is the final layout's.
/datum/unit_test/explosion_lattice_redraw_deferred

/datum/unit_test/explosion_lattice_redraw_deferred/Run()
	var/turf/space/open_a
	var/turf/space/open_b
	for(var/turf/space/S in world)
		var/turf/east = get_step(S, EAST)
		if(istype(east, /turf/space))
			open_a = S
			open_b = east
			break
	TEST_ASSERT(open_a && open_b, "the test world has two space turfs side by side")
	var/asked_before = SSexplosions.epoch_lattice_redraws_asked
	var/coalesced_before = SSexplosions.epoch_lattice_redraws_coalesced
	set_var(SSexplosions, "bulk_resolution_active", TRUE)
	var/obj/structure/lattice/first = allocate(/obj/structure/lattice, open_a)
	var/obj/structure/lattice/second = allocate(/obj/structure/lattice, open_b)
	TEST_ASSERT(!QDELETED(first) && !QDELETED(second), "both lattices stay on open space")
	TEST_ASSERT(!after_pending(first, "overlays"), "no redraw timer is armed for a lattice made during the resolve")
	TEST_ASSERT(!after_pending(second, "overlays"), "nor for its neighbour")
	TEST_ASSERT(SSexplosions.epoch_lattice_redraws_asked - asked_before >= 3, "the lattices asked for [SSexplosions.epoch_lattice_redraws_asked - asked_before] redraws (two of their own, one for the neighbour)")
	TEST_ASSERT(SSexplosions.epoch_lattice_redraws_coalesced - coalesced_before >= 1, "the neighbour's request joined the one already queued")
	first.set_icon_state("latticeblank")
	second.set_icon_state("latticeblank")
	TEST_ASSERT(SSexplosions.flush_deferred_lattices(FALSE), "the queued lattices drain in one call")
	set_var(SSexplosions, "bulk_resolution_active", FALSE)
	TEST_ASSERT_NOTEQUAL(first.icon_state, "latticeblank", "the first lattice was drawn by the flush")
	TEST_ASSERT_NOTEQUAL(second.icon_state, "latticeblank", "the second lattice was drawn by the flush")
	var/drawn_state = first.icon_state
	first.update_overlays_now()
	TEST_ASSERT_EQUAL(first.icon_state, drawn_state, "it shows the same sides the timed redraw shows")
