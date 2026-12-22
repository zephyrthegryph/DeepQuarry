// The OUTPUT queue's per-pass stamp (doc/rewrite/proposals/change_graph.md section 11 step 4): an entity marked any number of times runs its
// outputs once in a refresh_drain() pass, and the pass number it carries is the drain's.

/datum/unit_test/change_refresh_pass

/datum/unit_test/change_refresh_pass/Run()
	refresh_flush()
	var/obj/cap_fixture/dx_core/A = allocate(/obj/cap_fixture/dx_core) // a type that derives something, so its refresh is wanted
	var/obj/cap_fixture/dx_core/B = allocate(/obj/cap_fixture/dx_core)
	refresh_flush()
	var/before = GLOB.refresh_bench_drained
	refresh_mark(A, DEP_ALL)
	refresh_mark(A, DEP_ALL)
	refresh_mark(B, DEP_ALL)
	refresh_mark(A, DEP_ALL)
	var/pass_before = GLOB.refresh_drain_pass
	refresh_drain(null)
	TEST_ASSERT_EQUAL(GLOB.refresh_drain_pass, pass_before + 1, "a drain takes one pass number")
	TEST_ASSERT_EQUAL(GLOB.refresh_bench_drained - before, 2, "three marks of A and one of B run two entities once each")
	TEST_ASSERT_EQUAL(A.refresh_pass, GLOB.refresh_drain_pass, "A carries the pass that ran it")
	TEST_ASSERT_EQUAL(B.refresh_pass, GLOB.refresh_drain_pass, "B carries it too")
	TEST_ASSERT(!A.refresh_queued && !B.refresh_queued, "nothing is left queued")
	// A mark after the drain runs in the next pass, not never.
	refresh_mark(A, DEP_ALL)
	var/second = GLOB.refresh_bench_drained
	refresh_drain(null)
	TEST_ASSERT_EQUAL(GLOB.refresh_bench_drained - second, 1, "a later mark runs in the next pass")
	TEST_ASSERT_EQUAL(A.refresh_pass, GLOB.refresh_drain_pass, "with the next pass number")

/// A timer's fire re-runs its owner's outputs but not the look (refresh_dispatched(spare_draw)): the tracked writes it made marked
/// their own outputs. A mob keeps the full mark (its species and traits grant verbs no type flag knows).
/datum/unit_test/change_timer_fire_spares_draw

/datum/unit_test/change_timer_fire_spares_draw/Run()
	refresh_flush()
	var/obj/cap_fixture/dx_core/A = allocate(/obj/cap_fixture/dx_core)
	refresh_flush()
	var/spared = GLOB.refresh_dispatched_draws_spared
	refresh_dispatched(A, TRUE)
	TEST_ASSERT(A.refresh_queued, "a timer's fire still queues its owner's outputs")
	TEST_ASSERT(!(A.refresh_queued & DEP_DRAW), "but not its look")
	TEST_ASSERT_EQUAL(GLOB.refresh_dispatched_draws_spared, spared + 1, "the spared draw is counted")
	refresh_flush()
	refresh_dispatched(A)
	TEST_ASSERT(A.refresh_queued & DEP_DRAW, "any other dispatched call redraws")
	refresh_flush()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	refresh_flush()
	refresh_dispatched(H, TRUE)
	TEST_ASSERT(H.refresh_queued & DEP_DRAW, "a mob keeps the full mark")
	refresh_flush()

/// A write on a mapped atom that waits for its init publishes nothing (state_changed()'s map-load gate): the init queues its first full
/// refresh itself. Once initialized, the same write queues a refresh again.
/datum/unit_test/change_preinit_write_publishes_nothing

/datum/unit_test/change_preinit_write_publishes_nothing/Run()
	refresh_flush()
	var/source = "[type]"
	var/skipped = GLOB.state_changed_preinit_skipped
	SSatoms.map_loader_begin(source)
	var/obj/cap_fixture/dx_core/A
	try
		A = new(run_loc_floor_bottom_left)
		TEST_ASSERT(!(A.flags & ATOM_INITIALIZED), "an atom made during a map load waits for its init")
		state_changed(A)
		TEST_ASSERT(!(A.refresh_queued & ~DEP_CREATED), "a write before its init queues no refresh")
		TEST_ASSERT_EQUAL(GLOB.state_changed_preinit_skipped, skipped + 1, "the gate answered it")
	catch(var/exception/e)
		SSatoms.map_loader_stop(source)
		throw e
	SSatoms.map_loader_stop(source)
	SSatoms.InitializeAtoms(list(A))
	TEST_ASSERT(A.flags & ATOM_INITIALIZED, "the atom initializes after the load")
	refresh_flush()
	state_changed(A)
	TEST_ASSERT(A.refresh_queued, "an initialized atom's write queues its refresh")
	refresh_flush()
	qdel(A)

/// An atom partway through its own Initialize() while a child's init runs inside it is still "in init": a write the child makes to it publishes nothing.
/obj/fixture_nest_outer
	var/obj/fixture_nest_kid/kid

CAPABILITIES(/obj/fixture_nest_outer)
	owns_one(nameof(kid), starts = /obj/fixture_nest_kid)

/obj/fixture_nest_kid
	var/saw_outer_open = FALSE
	var/skipped_by_write = 0

/obj/fixture_nest_kid/Initialize(mapload as num)
	. = ..()
	if(!isatom(loc))
		return
	saw_outer_open = (loc in GLOB.atoms_init_outer)
	var/before = GLOB.state_changed_preinit_skipped
	state_changed(loc)
	skipped_by_write = GLOB.state_changed_preinit_skipped - before

/datum/unit_test/change_outer_atom_is_in_init_while_child_inits

/datum/unit_test/change_outer_atom_is_in_init_while_child_inits/Run()
	refresh_flush()
	var/obj/fixture_nest_outer/outer = allocate(/obj/fixture_nest_outer, run_loc_floor_bottom_left)
	TEST_ASSERT_NOTNULL(outer.kid, "the outer atom made its child")
	TEST_ASSERT(outer.kid.saw_outer_open, "the outer atom was not listed as partway through its init while its child's init ran")
	TEST_ASSERT_EQUAL(outer.kid.skipped_by_write, 1, "a write to the outer atom during the child's init was not treated as a pre-init write")
	TEST_ASSERT_EQUAL(length(GLOB.atoms_init_outer), 0, "the list of open outer atoms was not emptied")
