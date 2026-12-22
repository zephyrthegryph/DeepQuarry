// Test-only exact read-key metadata and real finite cell grid transitions of a closet.
/datum/unit_test/closet_resident_cost_reads/proc/has_pair(list/pairs, datum/owner, key as text) as num
	for(var/list/pair as anything in pairs)
		if(pair[1] == owner && pair[2] == key)
			return TRUE
	return FALSE

/datum/unit_test/closet_resident_cost_reads/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	var/obj/item/pen/resident = allocate(/obj/item/pen, T)
	var/obj/item/pen/candidate = allocate(/obj/item/pen, T)
	resident.set_w_class(ITEMSIZE_SMALL)
	candidate.set_w_class(ITEMSIZE_NORMAL)
	C.set_grid_w(2)
	C.set_grid_h(2)
	TEST_ASSERT(move_into(C, CONTAINER_SLOT_INTERIOR, resident), "Actual finite closet contains resident")
	TEST_ASSERT_EQUAL(resident.loc, C, "Resident has real closet custody")
	var/list/reads = ledger_read_keys(candidate, C, CONTAINER_SLOT_INTERIOR, null, FALSE)
	TEST_ASSERT(has_pair(reads, resident, nameof(resident.w_class)), "The admission reads the resident's size, not only the candidate's")
	TEST_ASSERT(has_pair(reads, candidate, nameof(candidate.w_class)), "The admission reads the candidate's size")
	TEST_ASSERT(has_pair(reads, C, CELL_GRID_KEY), "The admission reads the closet's placements")
	TEST_ASSERT_NULL(ledger_refusal(candidate, C, CONTAINER_SLOT_INTERIOR, null, FALSE), "A 1x2 candidate fits beside a 1x1 resident in a 2x2 grid")
	resident.set_w_class(ITEMSIZE_LARGE)
	TEST_ASSERT(ledger_refusal(candidate, C, CONTAINER_SLOT_INTERIOR, null, FALSE), "A resident grown to 2x2 fills the grid")
	TEST_ASSERT_EQUAL(resident.loc, C, "Pure room refusal leaves resident custody unchanged")
	TEST_ASSERT_EQUAL(candidate.loc, T, "Pure room refusal leaves candidate outside")
	resident.set_w_class(ITEMSIZE_SMALL)
	TEST_ASSERT_NULL(ledger_refusal(candidate, C, CONTAINER_SLOT_INTERIOR, null, FALSE), "The resident shrunk back leaves room again")
	var/mob/living/simple_mob/e0_fixture/M = allocate(/mob/living/simple_mob/e0_fixture, T)
	var/list/fp = cell_footprint(M)
	TEST_ASSERT(fp[1] * fp[2] >= 1, "A creature has a footprint by its size ([fp[1]]x[fp[2]])")
	var/obj/structure/closet/nested = allocate(/obj/structure/closet, T)
	var/list/nfp = cell_footprint(nested)
	TEST_ASSERT_EQUAL(nfp[1] * nfp[2], nested.storage_cost, "A closet's footprint is its storage cost in cells")

// Keep item construction separate from admission, movement and settlement.
/datum/unit_test/closet_fill_cost/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	C.set_grid_w(8)
	C.set_grid_h(4)
	var/list/pens = list()
	var/start = TICK_USAGE_REAL
	for(var/i in 1 to 32)
		pens += allocate(/obj/item/pen, T)
	var/create_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - start)
	start = TICK_USAGE_REAL
	for(var/obj/item/pen/P as anything in pens)
		TEST_ASSERT(move_into(C, CONTAINER_SLOT_INTERIOR, P), "A pen fits in each cell")
	var/fill_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - start)
	var/datum/capability/lib/cell_grid/grid = cell_grid_of(C)
	start = TICK_USAGE_REAL
	for(var/i in 1 to 32)
		grid.settle(C)
	var/settle_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - start)
	log_test("CLOSET_FILL_COST: 32 pens, create [create_ms] ms, insert [fill_ms] ms, 32 full settlements [settle_ms] ms")
	var/list/occupied = grid.occupancy(C)
	TEST_ASSERT_EQUAL(length(occupied), length(pens), "The closet stayed at its configured size")
	for(var/i in 1 to length(pens))
		TEST_ASSERT_EQUAL(occupied[i], pens[i], "First-free order survives repeated settlement at cell [i]")

/obj/item/storage/box/fixture_grid_fill
	grid_w = 8
	grid_h = 1
	starts_with = list(/obj/item/pen = 1)

/obj/item/storage/box/fixture_grid_fill/eight
	starts_with = list(/obj/item/pen = 8)

/obj/item/storage/box/fixture_grid_fill/thirty_two
	starts_with = list(/obj/item/pen = 32)

/obj/item/storage/box/fixture_grid_fill/sixty_four
	starts_with = list(/obj/item/pen = 64)

/datum/unit_test/construction_grid_fills/Run()
	var/turf/T = containment_floor()
	var/list/cases = list(/obj/item/storage/box/fixture_grid_fill = 1, /obj/item/storage/box/fixture_grid_fill/eight = 8, /obj/item/storage/box/fixture_grid_fill/thirty_two = 32, /obj/item/storage/box/fixture_grid_fill/sixty_four = 64)
	for(var/path in cases)
		var/n = cases[path]
		var/list/old_counts = GLOB.boot_phase_counts
		var/was_on = GLOB.boot_phase_on
		var/list/spawn_counts = list()
		var/list/control_counts = list()
		var/list/insert_counts = list()
		var/was_fast = GLOB.cell_grid_single_fill
		var/obj/item/storage/box/control
		var/obj/item/storage/box/spawned
		var/obj/item/storage/box/manual = cell_box(T, 8, CEILING(n / 8, 1))
		var/list/pens = list()
		for(var/i in 1 to n)
			pens += allocate(/obj/item/pen, T)
		GLOB.boot_phase_on = TRUE
		try
			GLOB.cell_grid_single_fill = FALSE
			GLOB.boot_phase_counts = control_counts
			control = allocate(path, T)
			GLOB.cell_grid_single_fill = TRUE
			GLOB.boot_phase_counts = spawn_counts
			spawned = allocate(path, T)
			GLOB.boot_phase_counts = insert_counts
			for(var/obj/item/pen/P as anything in pens)
				manual.insert_item(P)
		catch(var/exception/e)
			GLOB.cell_grid_single_fill = was_fast
			GLOB.boot_phase_counts = old_counts
			GLOB.boot_phase_on = was_on
			throw e
		GLOB.boot_phase_counts = old_counts
		GLOB.boot_phase_on = was_on
		GLOB.cell_grid_single_fill = was_fast
		for(var/list/stats as anything in list(control_counts, spawn_counts, insert_counts))
			var/method = (stats == control_counts) ? "trial" : ((stats == spawn_counts) ? "cursor" : "individual")
			log_test("CONSTRUCTION_GRID: [n] [method] sizing=[stats["cell grid: sizing reads"] || 0] scans=[stats["cell grid: resident scans"] || 0] trials=[stats["cell grid: trials"] || 0] settlements=[stats["cell grid: settlements"] || 0] occupancy=[stats["cell grid: occupancy builds"] || 0]")
		TEST_ASSERT_EQUAL(spawn_counts["cell grid: settlements"], 1, "One settlement per single-cell spawn batch")
		TEST_ASSERT(!spawn_counts["cell grid: trials"], "Single-cell sizing needs no trial")
		TEST_ASSERT_EQUAL(spawn_counts["cell grid: resident scans"], n, "Each spawn resident is laid out once")
		TEST_ASSERT_EQUAL(spawned.grid_h, manual.grid_h, "Exactly the required rows were added")
		TEST_ASSERT_EQUAL(spawned.grid_h, control.grid_h, "Trial sizing and the single-cell formula agree")
		for(var/obj/item/storage/box/B as anything in list(control, spawned, manual))
			var/list/residents = B.stored_items()
			TEST_ASSERT_EQUAL(length(B.contents), n, "Every pen physically arrived")
			TEST_ASSERT_EQUAL(length(residents), n, "The index matches physical contents")
			var/list/occupied = cell_grid_of(B).occupancy(B)
			for(var/i in 1 to n)
				var/obj/item/pen/P = residents[i]
				TEST_ASSERT_EQUAL(P.loc, B, "Indexed pen has the right holder")
				TEST_ASSERT_EQUAL(occupied[i], P, "Ledger order is first-free order")
				if(B == manual)
					TEST_ASSERT_EQUAL(pens[i], P, "Admitted pens retain insertion order")
		var/obj/item/pen/extra = allocate(/obj/item/pen, T)
		var/reason = manual.insert_refusal(extra)
		TEST_ASSERT_EQUAL(control.insert_refusal(extra), reason, "Trial and individual placement agree on the refusal")
		TEST_ASSERT_EQUAL(spawned.insert_refusal(extra), reason, "Spawned and individually filled boxes give the same refusal")
		if(n >= 8)
			TEST_ASSERT(reason && !spawned.insert_item(extra), "The full box refuses overflow")
			TEST_ASSERT_EQUAL(extra.loc, T, "Refusal leaves custody unchanged")
