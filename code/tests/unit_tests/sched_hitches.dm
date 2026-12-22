/// Lets the map's own closets finish filling so a test's counters are its own.
/datum/unit_test/proc/closet_fill_test_drain(datum/closet_fill/Q) as null
	for(var/i in 1 to 120)
		if(!Q.running && !length(Q.waiting))
			return
		test_time(5 SECONDS)

/// A map-loaded closet joins the fill queue: its spawn list is made one item a step, every step is one item or the closet's loose-item pass, and the closet ends with all of it.
/datum/unit_test/closet_fill_queue_is_one_item_a_step

/datum/unit_test/closet_fill_queue_is_one_item_a_step/Run()
	test_driver_begin()
	var/turf/T = test_floor()
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	C.set_starts_with(list(/obj/item/pen = 2, /obj/item/pen/blue))
	var/datum/closet_fill/Q = GLOB.closet_fill
	closet_fill_test_drain(Q) // the map's own closets may still be filling: the counters below are this closet's alone
	var/steps_before = Q.steps
	var/items_before = Q.items_made
	var/done_before = Q.closets_done
	TEST_ASSERT(closet_fill_enqueue(C), "the kernel runs, so the closet joins the queue")
	TEST_ASSERT_EQUAL(length(C.starts_with), 3, "its spawn list is flattened to one entry per item")
	TEST_ASSERT_EQUAL(length(C.contents), 0, "and none is made inside the call that queued it")
	test_time(5 SECONDS)
	TEST_ASSERT_EQUAL(Q.items_made - items_before, 3, "three items made")
	TEST_ASSERT_EQUAL(Q.closets_done - done_before, 1, "the closet finished")
	TEST_ASSERT_EQUAL(Q.steps - steps_before, 4, "in four steps: one for each item and one for the loose-item pass")
	var/pens = 0
	for(var/obj/item/pen/P in C.contents)
		pens++
	TEST_ASSERT_EQUAL(pens, 3, "the closet holds all three")
	TEST_ASSERT_NULL(C.starts_with, "and its list is spent")
	TEST_ASSERT(!Q.running, "the queue is idle again")
	test_driver_end()

/datum/unit_test/closet_fill_slices_random_meal/Run()
	test_driver_begin()
	var/datum/closet_fill/Q = GLOB.closet_fill
	closet_fill_test_drain(Q)
	var/obj/structure/closet/C = allocate(/obj/structure/closet, test_floor())
	test_time(1 SECOND)
	C.set_starts_with(list(/obj/random/mre))
	TEST_ASSERT(closet_fill_enqueue(C), "queued the random meal")
	Q.fill_step()
	TEST_ASSERT(istype(Q.root_kit, /obj/item/storage/mre), "picked a single menu before filling")
	TEST_ASSERT_EQUAL(length(C.contents), 0, "incomplete meal stays private")
	closet_fill_test_drain(Q)
	var/obj/item/storage/mre/meal = locate() in C
	TEST_ASSERT(meal && length(meal.contents), "published the filled meal")

/datum/unit_test/closet_fill_slices_nested_stock/Run()
	test_driver_begin()
	var/datum/closet_fill/Q = GLOB.closet_fill
	closet_fill_test_drain(Q)
	var/obj/structure/closet/C = allocate(/obj/structure/closet, test_floor())
	test_time(1 SECOND)
	C.set_starts_with(list(/obj/item/storage/firstaid/o2))
	TEST_ASSERT(closet_fill_enqueue(C), "queued the oxygen kit")
	var/before = Q.steps
	for(var/i in 1 to 100)
		Q.fill_step()
		if(length(C.contents))
			break
		TEST_ASSERT(Q.root_kit && !Q.root_kit.loc, "kit stays private at step [i]")
	TEST_ASSERT(Q.steps - before > 54, "large grids split placement beyond the original four whole settlements")
	var/obj/item/storage/firstaid/o2/kit = locate() in C
	TEST_ASSERT(kit && length(kit.contents) == 7, "the complete kit was published")
	var/bottles = 0
	for(var/obj/item/I in kit.contents)
		TEST_ASSERT(cell_placement(I, kit), "each kit item has a placement")
		if(istype(I, /obj/item/storage/pill_bottle))
			bottles++
			TEST_ASSERT_EQUAL(length(I.contents), 14, "bottle filled before publication")
			for(var/obj/item/P in I.contents)
				TEST_ASSERT(cell_placement(P, I), "each pill has a placement")
	TEST_ASSERT_EQUAL(bottles, 3, "all three bottles were made")
	test_time(1 SECOND)
	var/obj/structure/closet/gone = allocate(/obj/structure/closet, test_floor())
	test_time(1 SECOND)
	gone.set_starts_with(list(/obj/item/storage/firstaid/o2))
	closet_fill_enqueue(gone)
	for(var/i in 1 to 8)
		Q.fill_step()
	var/obj/item/storage/aborted = Q.root_kit
	TEST_ASSERT(aborted && !aborted.loc, "unfinished kit private")
	qdel(gone)
	test_time(1 SECOND)
	TEST_ASSERT(QDELETED(aborted) && !Q.frames && !Q.running, "deleted closet cancels its private tree")
	test_driver_end()

/// A queued closet outgrows its initial grid. Starting contents retain
/// spawn order and get first choice of cells before it takes in loose items.
/datum/unit_test/closet_fill_sizes_before_placing_loose_items/Run()
	test_driver_begin()
	var/datum/closet_fill/Q = GLOB.closet_fill
	closet_fill_test_drain(Q)
	var/turf/T = test_floor()
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	test_time(1 SECOND) // let the empty fixture finish its ordinary after_init before exercising the map job
	C.set_grid_w(2)
	C.set_grid_h(1)
	C.set_starts_with(list(/obj/item/pen = 2, /obj/item/pen/blue))
	var/obj/item/pen/loose = allocate(/obj/item/pen, T)
	TEST_ASSERT(closet_fill_enqueue(C), "the closet joins the fill job")
	test_time(5 SECONDS)
	TEST_ASSERT_EQUAL(length(C.contents), 4, "all four items made it into the closet")
	TEST_ASSERT_EQUAL(loose.loc, C, "the original loose item moved into the closet")
	TEST_ASSERT(C.grid_h >= 2, "the grid grew before the loose item moved")
	var/list/seen = list()
	for(var/obj/item/pen/P in C.contents)
		var/cell = cell_placement(P, C)
		TEST_ASSERT(cell && !(cell in seen), "each pen has a distinct cell")
		seen += cell
	TEST_ASSERT_EQUAL(length(seen), 4, "all pens have placements")
	TEST_ASSERT_EQUAL(cell_placement(loose, C), CELL_MAKE(2, 2, 0), "the loose pen fills the last cell")
	test_driver_end()

/// One move per job step. A player can pick up a pending item while
/// the initial layout is settling, and a later step must not reclaim it.
/datum/unit_test/closet_fill_floor_steps/Run()
	test_driver_begin()
	var/datum/closet_fill/Q = GLOB.closet_fill
	closet_fill_test_drain(Q)
	var/turf/T = test_floor()
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	test_time(1 SECOND)
	C.set_starts_with(list(/obj/item/pen))
	allocate(/obj/item/pen, T)
	allocate(/obj/item/pen, T)
	allocate(/obj/item/pen, T)
	TEST_ASSERT(closet_fill_enqueue(C), "queued the floor sweep")
	Q.fill_step()
	Q.fill_step()
	TEST_ASSERT_EQUAL(length(C.contents), 1, "sizing the grid moves no floor items")
	TEST_ASSERT_EQUAL(length(Q.floor_items), 3, "the floor snapshot contains only the loose pens")
	Q.fill_step()
	TEST_ASSERT_EQUAL(length(C.contents), 2, "one move per step")
	var/obj/item/pen/taken = Q.floor_items[1]
	var/turf/away = get_step(T, EAST)
	taken.forceMove(away)
	Q.fill_step()
	Q.fill_step()
	TEST_ASSERT_EQUAL(taken.loc, away, "never reclaim a moved pen")
	TEST_ASSERT_EQUAL(length(C.contents), 3, "collected only the remaining floor stock")
	closet_fill_test_drain(Q)
	test_driver_end()

/// A closet deleted while it waits for its items leaves the queue and the queue carries on.
/datum/unit_test/closet_fill_queue_skips_a_deleted_closet

/datum/unit_test/closet_fill_queue_skips_a_deleted_closet/Run()
	test_driver_begin()
	var/turf/T = test_floor()
	var/obj/structure/closet/gone = allocate(/obj/structure/closet, T)
	var/obj/structure/closet/kept = allocate(/obj/structure/closet, T)
	gone.set_starts_with(list(/obj/item/pen))
	kept.set_starts_with(list(/obj/item/pen))
	var/datum/closet_fill/Q = GLOB.closet_fill
	closet_fill_test_drain(Q)
	var/done_before = Q.closets_done
	closet_fill_enqueue(gone)
	closet_fill_enqueue(kept)
	qdel(gone)
	test_time(5 SECONDS)
	TEST_ASSERT_EQUAL(Q.closets_done - done_before, 1, "only the closet that was left is finished")
	TEST_ASSERT_EQUAL(length(Q.waiting), 0, "nothing is left waiting")
	test_driver_end()

/// The manifest record's photos are only enqueued by the join's registration call: it holds the placeholder at once, no portrait is translated or drawn inside it
/// or on any tick after beyond a job's budgeted layer steps, and the photos arrive through the portrait cache's async path.
/datum/unit_test/manifest_photos_arrive_async

/datum/unit_test/manifest_photos_arrive_async/Run()
	test_driver_begin()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	H.mind_initialize()
	defer_cleanup(null, GLOBAL_PROC_REF(gameplay_forget_mind), H.mind)
	SSjob.equip_rank(H, JOB_INTERN, TRUE, FALSE)
	refresh_flush()
	var/datum/portrait_cache/cache = GLOB.portrait_cache
	var/translated_before = cache.translated
	var/fallbacks_before = cache.fallbacks
	var/records_before = length(GLOB.data_core.general)
	var/started = TICK_USAGE_REAL
	var/datum/data/record/G = GLOB.data_core.CreateGeneralRecord(H, "TEST", FALSE)
	var/call_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	var/placeholder = G.fields["photo-south"]
	TEST_ASSERT(placeholder && G.fields["photo-west"], "the record holds a placeholder in both directions at once")
	TEST_ASSERT_EQUAL(cache.translated, translated_before, "no portrait was translated inside the call that made the record")
	TEST_ASSERT_EQUAL(cache.fallbacks, fallbacks_before, "and none was drawn the old way")
	TEST_ASSERT(length(cache.translations) || length(G.photos_waiting) < 2, "the translations are queued, or the photos were already cached")
	TEST_NOTICE(src, "MANIFEST_PHOTOS the record call with its photos enqueued: [round(call_ms, 0.01)] ms")
	for(var/i in 1 to 80)
		if(!length(G.photos_waiting) && !length(cache.translations))
			break
		test_time(0.25 SECONDS)
	TEST_ASSERT(cache.translated > translated_before, "the portraits went through the translation job")
	TEST_ASSERT_NULL(G.photos_waiting, "and every photo landed")
	TEST_ASSERT(G.fields["photo-south"] != placeholder, "the front photo is the person's, not the placeholder")
	qdel(G)
	TEST_ASSERT_EQUAL(length(GLOB.data_core.general), records_before, "the test's record is gone again")
	test_driver_end()

