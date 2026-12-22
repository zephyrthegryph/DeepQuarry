// The round-start draw backlog (doc/rewrite/proposals/change_graph.md section 7, step 5).
//
// A map load creates every atom before any drain runs, so each one's first refresh was queued at creation; on the station map that left
// all 310 k space turfs in the draw queue until a client connected (a clientless world does not advance time). The default-look stamp
// samples one fresh instance per type at boot (refresh_settle_created()) and drops the fresh atoms of types whose default look is empty;
// after the verdict, a fresh atom of such a type is not queued at all.

/// A type like a space turf: it may derive a look (a draw() override), and its draw shows nothing.
/obj/fixture_stamp_plain
	name = "stamp plain"
	icon = 'icons/turf/space.dmi'
	icon_state = "default"

CAPABILITIES(/obj/fixture_stamp_plain)
	op("stamp_poke", item(/obj/item), label("Poke"), then(PROC_REF(poke)))

/obj/fixture_stamp_plain/proc/poke(datum/act/op/act) as num
	return OP_PASS

/// It overrides draw() (so its type may derive a look, TYPE_DERIVES_LOOK) and draws nothing: only a first refresh can tell its default look is empty.
/obj/fixture_stamp_plain/draw(datum/look/look)
	..()

/datum/unit_test/draw_queue_default_look

/datum/unit_test/draw_queue_default_look/Run()
	var/turf/T = test_floor()
	var/type = /obj/fixture_stamp_plain
	refresh_flush()
	set_global(nameof(GLOB.boot_created_settled), FALSE) // the boot window: everything queues in the refresh queue, which the settle samples by type
	GLOB.type_look_stamp -= type
	GLOB.type_derives_cache -= type

	// A map load: three fresh instances before any drain, each queued once with the creation mark.
	var/obj/A = new type(T)
	var/obj/B = new type(T)
	var/obj/C = new type(T)
	TEST_ASSERT(A.refresh_queued & DEP_CREATED, "a fresh atom's first refresh carries the creation mark")
	TEST_ASSERT(B.refresh_queued & DEP_CREATED, "a second fresh atom carries it too (the verdict is not in yet)")
	var/skipped_before = GLOB.type_look_stamp_skipped
	refresh_settle_created()
	TEST_ASSERT_EQUAL(GLOB.type_look_stamp[type], TRUE, "the sampled fresh instance records an empty default look")
	TEST_ASSERT(!B.refresh_queued && !C.refresh_queued, "the other fresh atoms leave the queue")
	TEST_ASSERT(!(B in GLOB.refresh_queue) && !(C in GLOB.refresh_queue), "the queue no longer holds them")
	TEST_ASSERT(GLOB.type_look_stamp_skipped - skipped_before >= 2, "the dropped atoms are counted")

	// After the verdict: a fresh atom is not queued at all.
	var/obj/D = new type(T)
	TEST_ASSERT(!D.refresh_queued, "a fresh atom of a stamped type queues no first refresh")
	TEST_ASSERT(!(D in GLOB.refresh_queue), "and is not in the queue")
	TEST_ASSERT_NULL(refresh_look(D, FALSE), "a dry draw of the stamped atom is empty, as the stamp says")

	// A real write still owes the redraw, without the creation mark.
	refresh_mark(D, DEP_ALL) // a real mark (a type that derives nothing is not queued by state_changed() at all)
	TEST_ASSERT(D.refresh_queued & DEP_DRAW, "a write after creation owes the redraw")
	TEST_ASSERT(!(D.refresh_queued & DEP_CREATED), "a real mark clears the creation mark")

	// A fresh atom written before the drain is not dropped by the stamp: the write is a real mark.
	var/obj/E = new type(T)
	refresh_mark(E, DEP_ALL)
	set_global(nameof(GLOB.boot_created_settled), FALSE)
	refresh_settle_created()
	TEST_ASSERT(E.refresh_queued, "a fresh atom written since creation keeps its refresh")

	// What the boot left: no space turf still in the queue on its creation mark alone.
	var/stale = 0
	for(var/datum/Q as anything in GLOB.refresh_queue)
		if(istype(Q, /turf/space) && (Q.refresh_queued & DEP_CREATED) && type_look_stamped(Q))
			stale++
	TEST_ASSERT_EQUAL(stale, 0, "space turfs queued only by their creation mark")

	for(var/obj/O as anything in list(A, B, C, D, E))
		qdel(O)
	refresh_flush()

/// The re-queue census: what marks space turfs once the world runs (meaningful with --full-map). It logs the sources and fails only when a
/// space turf is still queued on its creation mark alone.
/datum/unit_test/draw_queue_space_requeue

/datum/unit_test/draw_queue_space_requeue/Run()
	var/queued = 0
	var/created_only = 0
	for(var/datum/Q as anything in GLOB.refresh_queue)
		if(istype(Q, /turf/space))
			queued++
			if(Q.refresh_queued & DEP_CREATED)
				created_only++
	log_test("space requeue: [queued] space turf(s) queued at test start, [created_only] on the creation mark alone; stamp [GLOB.type_look_stamp[/turf/space] ? "empty" : "kept"], [GLOB.type_look_stamp_skipped] fresh atom(s) dropped so far")
	GLOB.refresh_mark_probe_sources = list()
	set_global(nameof(GLOB.refresh_mark_probe_type), /turf/space)
	kernel_test_begin()
	for(var/pass in 1 to 20)
		kernel_phase_run(KERNEL_PHASE_D)
		kernel_drain_now()
	set_global(nameof(GLOB.refresh_mark_probe_type), null)
	kernel_test_end()
	var/total = 0
	for(var/chain in GLOB.refresh_mark_probe_sources)
		total += GLOB.refresh_mark_probe_sources[chain]
		log_test("space requeue: [GLOB.refresh_mark_probe_sources[chain]] x [chain]")
	log_test("space requeue: [total] mark(s) of space turfs over 20 deadline passes")
	TEST_ASSERT(!(GLOB.type_look_stamp[/turf/space] && created_only), "space turfs still queued on their creation mark alone after boot: [created_only]")

/// A datum that is not an atom and derives nothing (no derived() values, no push_to_rust()/on_state_changed() of its own) has no live output: its
/// type's verdict comes from declarations at first sight, so even its first tracked write queues nothing (rx_state, vending product rows and reagents
/// were 45 k queue entries at boot, each waiting for a probe refresh that ran after them all).
/datum/refresh_plain_datum
	var/count = 0

/datum/refresh_plain_datum/proc/bump() as null
	count++
	state_changed(src, CHANGE_EXPLICIT, nameof(count))

/// The same datum with a side effect of its own: every write refreshes it, the first one included.
/datum/refresh_plain_datum/side
	var/sides = 0

/datum/refresh_plain_datum/side/on_state_changed(bits as num)
	sides++

/datum/unit_test/datum_refresh_skips_types_that_derive_nothing

/datum/unit_test/datum_refresh_skips_types_that_derive_nothing/Run()
	refresh_flush()
	GLOB.type_derives_cache -= /datum/refresh_plain_datum
	GLOB.type_derives_cache -= /datum/refresh_plain_datum/side
	var/datum/refresh_plain_datum/plain = new
	plain.bump()
	TEST_ASSERT(!plain.refresh_queued, "a datum type that derives nothing was queued for its first write")
	TEST_ASSERT_EQUAL(refresh_live_outputs(plain), 0, "a datum that derives nothing has no live output")
	var/datum/rx_state/rx = new
	TEST_ASSERT_EQUAL(refresh_live_outputs(rx), 0, "an rx_state has no live output: its writes are not queue entries")
	var/datum/refresh_plain_datum/side/side = new
	side.bump()
	TEST_ASSERT(side.refresh_queued, "a datum type with an on_state_changed() of its own was not queued on its first write")
	TEST_ASSERT(refresh_live_outputs(side) & DEP_LEGACY, "its side effect is a live output")
	TEST_ASSERT(!(refresh_live_outputs(side) & (DEP_DRAW | DEP_VALUES)), "and it has no look and no values")
	refresh_flush()
	TEST_ASSERT_EQUAL(side.sides, 1, "its on_state_changed() ran")
	side.bump()
	TEST_ASSERT(side.refresh_queued, "a datum type with an on_state_changed() of its own was not queued")
	refresh_flush()
	TEST_ASSERT_EQUAL(side.sides, 2, "and its on_state_changed() ran again")
	qdel(plain)
	qdel(side)

/// A fixture whose setup() writes a var its draw reads: the writes an atom's own construction makes after Initialize() returned.
/obj/fixture_setup_marks_probe
	name = "setup marks probe"
	var/shade = 0

CAPABILITIES(/obj/fixture_setup_marks_probe)
	setup(PROC_REF(probe_setup))

/obj/fixture_setup_marks_probe/draw(datum/look/look)
	. = ..()
	look.state("shade-[shade]")

/obj/fixture_setup_marks_probe/proc/probe_setup() as null
	set_shade(2)

/// What an atom's setup() writes is its construction (the first draw queued at creation covers it): the creation mark survives, so the type is
/// still sampled at boot (refresh_settle_created()) instead of every instance waiting, unsampled, for the post-boot drain. A write after construction
/// is a real mark and clears it, as before.
/datum/unit_test/refresh_setup_writes_are_construction

/datum/unit_test/refresh_setup_writes_are_construction/Run()
	var/turf/T = test_floor()
	refresh_flush()
	GLOB.type_look_stamp -= /obj/fixture_setup_marks_probe
	set_global(nameof(GLOB.boot_created_settled), FALSE)
	var/obj/fixture_setup_marks_probe/first = new(T)
	var/obj/fixture_setup_marks_probe/second = new(T)
	TEST_ASSERT_EQUAL(first.shade, 2, "its setup() ran")
	TEST_ASSERT(first.refresh_queued & DEP_CREATED, "the setup() write did not clear the creation mark")
	TEST_ASSERT(first.refresh_queued & DEP_DRAW, "and its first draw is still owed")
	refresh_settle_created()
	TEST_ASSERT(!isnull(GLOB.type_look_stamp[/obj/fixture_setup_marks_probe]), "the boot settle sampled the type: its instances were fresh")
	TEST_ASSERT(!GLOB.type_look_stamp[/obj/fixture_setup_marks_probe], "and its default look is not empty (the setup write is drawn)")
	// A write after construction is a real mark.
	second.set_shade(5)
	TEST_ASSERT(!(second.refresh_queued & DEP_CREATED), "a write after construction clears the creation mark")
	refresh_flush()
	TEST_ASSERT_EQUAL(second.shade, 5, "and the write stands")
	TEST_ASSERT_EQUAL(second.refresh_queued, 0, "and the drain draws it")
	GLOB.type_look_stamp -= /obj/fixture_setup_marks_probe
	qdel(first)
	qdel(second)
	refresh_flush()

/// A wall or floor built while the round runs (ChangeTurf) takes its material and flooring in setup(), is drawn from them and still answers later changes.
/datum/unit_test/refresh_runtime_built_turfs_draw

/datum/unit_test/refresh_runtime_built_turfs_draw/Run()
	var/turf/T = test_floor()
	var/floor_type = T.type
	refresh_flush()
	var/turf/simulated/wall/W = T.ChangeTurf(/turf/simulated/wall)
	TEST_ASSERT(istype(W), "the floor became a wall")
	if(!istype(W))
		return
	TEST_ASSERT(istype(W.material, /datum/material), "the wall took its material in setup()")
	TEST_ASSERT(W.density, "the wall is solid")
	refresh_flush()
	TEST_ASSERT_EQUAL(W.refresh_queued, 0, "the wall's first draw ran")
	var/before = W.icon_state
	var/turf/back = W.ChangeTurf(floor_type)
	refresh_flush()
	TEST_ASSERT(!istype(back, /turf/simulated/wall), "the wall became a floor again ([back.type]; was drawn [before])")
	TEST_ASSERT(!back.density, "which can be walked on")
	TEST_ASSERT_EQUAL(back.refresh_queued, 0, "and the floor's draw ran")

/// Draw on first view at boot: while the boot map loads, a type with no look verdict queues one fresh instance as its sample and holds the rest out of
/// the queue by type; the settle drops the held atoms of an empty default look without walking the queue, and a real mark on a held atom queues it.
/datum/unit_test/boot_created_held_by_type

/datum/unit_test/boot_created_held_by_type/Run()
	var/turf/T = test_floor()
	var/type = /obj/fixture_stamp_plain
	refresh_flush()
	GLOB.type_look_stamp -= type
	GLOB.type_derives_cache -= type
	set_global(nameof(GLOB.boot_created_settled), FALSE)
	var/datum/materialize_batch/batch = SSatoms.batch_open("boot_created_held_by_type") // the boot map load's frame is open
	var/obj/sample = new type(T)
	var/obj/held = new type(T)
	var/obj/written = new type(T)
	SSatoms.batch_close(batch)
	TEST_ASSERT(sample.refresh_queued & DEP_CREATED, "the first fresh instance is queued as the type's sample")
	TEST_ASSERT(held.datum_flags & DF_BOOT_HELD, "a later one is held out of every queue, owing its first refresh")
	TEST_ASSERT(!(held in GLOB.refresh_queue) && !held.refresh_queued, "and is not in the queue")
	refresh_mark(written, DEP_ALL)
	TEST_ASSERT(!written.refresh_queued, "a mark on a held atom marks nothing: the settle draws it once")
	refresh_settle_created()
	TEST_ASSERT(GLOB.type_look_stamp[type], "the sample records an empty default look")
	TEST_ASSERT(!(held.datum_flags & DF_BOOT_HELD) && !held.refresh_queued, "the held atom of an empty default look is released with its type, untouched")
	TEST_ASSERT(!(held in GLOB.refresh_queue), "and never enters the queue")
	TEST_ASSERT(GLOB.boot_created_settled, "the boot settle closes the hold: a later map load queues as before")
	refresh_flush()
	qdel(sample)
	qdel(held)
	qdel(written)

/// Draw on first view holds only atoms on the map: a client's HUD (screen objects in nullspace: plane masters, fullscreen overlays) made during
/// boot is drawn at once, so a player who connects while the server boots never keeps an undrawn screen. A map atom of the same kind is still held.
/datum/unit_test/boot_hold_spares_screens_and_non_map_atoms

/datum/unit_test/boot_hold_spares_screens_and_non_map_atoms/Run()
	var/type = /obj/fixture_stamp_plain
	refresh_flush()
	GLOB.type_look_stamp -= type
	GLOB.type_derives_cache -= type
	set_global(nameof(GLOB.boot_created_settled), FALSE)
	var/datum/materialize_batch/batch = SSatoms.batch_open("boot_hold_spares_screens") // the boot map load's frame is open
	var/obj/sample = new type(test_floor())
	var/obj/on_map = new type(test_floor())
	var/obj/in_nullspace = new type(null) // where a HUD's screen objects live
	var/atom/movable/screen/hud_piece = new
	SSatoms.batch_close(batch)
	TEST_ASSERT(sample.refresh_queued & DEP_CREATED, "the first map instance is the type's sample")
	TEST_ASSERT(on_map.datum_flags & DF_BOOT_HELD, "a later map instance is still held for the verdict")
	TEST_ASSERT(!(in_nullspace.datum_flags & DF_BOOT_HELD), "an atom with no turf under it (a HUD's) is never held")
	TEST_ASSERT(!(hud_piece.datum_flags & DF_BOOT_HELD), "and neither is a screen object")
	refresh_settle_created()
	refresh_flush()
	qdel(sample)
	qdel(on_map)
	qdel(in_nullspace)
	qdel(hud_piece)
