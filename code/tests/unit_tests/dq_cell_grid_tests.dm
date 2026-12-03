// The cell grid (code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md): placement, refusal, turning, quick insert, moving
// between holders, placements saved with an item, a machine's grid and where the window is drawn.

/obj/item/dq_cell_test
	name = "cell test item"
	icon = 'icons/obj/weapons.dmi'
	icon_state = "whetstone"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 1000)

/datum/unit_test/proc/dq_cell_item(turf/T, size)
	var/obj/item/dq_cell_test/I = allocate(/obj/item/dq_cell_test, T)
	I.set_w_class(size)
	return I

/// A box cut to `w` x `h` cells that takes anything up to normal size.
/datum/unit_test/proc/dq_cell_box(turf/T, w, h)
	var/obj/item/storage/box/B = allocate(/obj/item/storage/box, T)
	B.set_grid_w(w)
	B.set_grid_h(h)
	B.restrict_hold(null, ITEMSIZE_NORMAL)
	return B

/datum/unit_test/dq_cell_grid_footprints/Run()
	var/turf/T = dq_containment_floor()
	var/list/expect = list("[ITEMSIZE_TINY]" = "1x1", "[ITEMSIZE_SMALL]" = "1x1", "[ITEMSIZE_NORMAL]" = "1x2", "[ITEMSIZE_LARGE]" = "2x2", "[ITEMSIZE_HUGE]" = "2x3")
	for(var/size in expect)
		var/list/fp = cell_footprint(dq_cell_item(T, text2num(size)))
		TEST_ASSERT_EQUAL("[fp[1]]x[fp[2]]", expect[size], "w_class [size] takes [expect[size]] cells")
	var/obj/item/storage/backpack/holding/pack = allocate(/obj/item/storage/backpack/holding, T)
	var/list/declared = cell_footprint(pack)
	TEST_ASSERT_EQUAL("[declared[1]]x[declared[2]]", "8x2", "a declared footprint (item_rules(footprint =)) wins over w_class")

/datum/unit_test/dq_cell_grid_placement_and_refusal/Run()
	var/turf/T = dq_containment_floor()
	var/obj/item/storage/box/B = dq_cell_box(T, 3, 2)
	var/obj/item/a = dq_cell_item(T, ITEMSIZE_SMALL)
	var/obj/item/b = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(B.insert_item(a), "the first item goes in")
	TEST_ASSERT_EQUAL(cell_placement(a, B), CELL_MAKE(1, 1, FALSE), "quick insert puts it at the top left")
	TEST_ASSERT(B.insert_item(b), "the second item goes in")
	TEST_ASSERT_EQUAL(cell_placement(b, B), CELL_MAKE(2, 1, FALSE), "the next free cell is beside it")

	// Moving within the grid.
	TEST_ASSERT(cell_grid_place(B, a, 3, 2, null), "an item moves to a free cell")
	TEST_ASSERT_EQUAL(cell_placement(a, B), CELL_MAKE(3, 2, FALSE), "and is there")
	TEST_ASSERT(!cell_grid_place(B, a, 2, 1, null), "an item does not move onto a taken cell")
	TEST_ASSERT_EQUAL(cell_placement(a, B), CELL_MAKE(3, 2, FALSE), "and stays where it was")
	TEST_ASSERT(!cell_grid_place(B, a, 4, 1, null), "nor off the grid")

	// Putting in at a chosen cell, and refusing a taken one.
	var/obj/item/c = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, c, 1, 2, null), "an item put in at a chosen free cell goes in")
	TEST_ASSERT_EQUAL(cell_placement(c, B), CELL_MAKE(1, 2, FALSE), "at that cell")
	var/obj/item/d = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(!cell_grid_place(B, d, 2, 1, null), "an item asked into a taken cell is refused")
	TEST_ASSERT_EQUAL(d.loc, T, "and stays where it was")
	TEST_ASSERT_NULL(cell_placement(d, B), "with no placement left behind")

	// Full: no free rectangle is a refusal of the storage's own.
	var/obj/item/e = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(B.insert_item(e), "the last free cell takes one more")
	TEST_ASSERT_EQUAL(cell_grid_free_cells(B), 2, "two cells are left, not one above the other")
	var/obj/item/big = dq_cell_item(T, ITEMSIZE_NORMAL)
	var/why = B.insert_refusal(big, null)
	TEST_ASSERT(findtext(why, "no room"), "a 1x2 item has no room in one free cell, said [why]")
	TEST_ASSERT(!B.insert_item(big), "and does not go in")
	dq_verify_ledger(B, "grid box")

/datum/unit_test/dq_cell_grid_rotation/Run()
	var/turf/T = dq_containment_floor()
	// A one-row grid takes a 1x2 item only lying across.
	var/obj/item/storage/box/flat = dq_cell_box(T, 2, 1)
	var/obj/item/long = dq_cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(flat.insert_item(long), "a 1x2 item goes into a 2x1 grid")
	TEST_ASSERT(CELL_ROT(cell_placement(long, flat)), "lying across")
	// Turning in place, when there is room, and not when there is none.
	var/obj/item/storage/box/square = dq_cell_box(T, 2, 2)
	var/obj/item/stick = dq_cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(square.insert_item(stick), "a 1x2 item goes into a 2x2 grid")
	TEST_ASSERT(!CELL_ROT(cell_placement(stick, square)), "standing up, as it lies by default")
	TEST_ASSERT(cell_grid_turn(square, stick, null), "it turns where there is room")
	TEST_ASSERT(CELL_ROT(cell_placement(stick, square)), "and lies across")
	var/list/occ = cell_grid_of(square).occupancy(square)
	TEST_ASSERT(occ[1] == stick && occ[2] == stick && !occ[3] && !occ[4], "it takes the top row")
	var/obj/item/blocker = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(square, blocker, 1, 2, null), "a small item goes under it")
	TEST_ASSERT(!cell_grid_turn(square, stick, null), "with the cell below taken it cannot stand up again")
	TEST_ASSERT(CELL_ROT(cell_placement(stick, square)), "and still lies across")
	// Asked for a cell where it fits only turned, it is turned.
	var/obj/item/storage/box/other = dq_cell_box(T, 2, 1)
	var/obj/item/second_long = dq_cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(cell_grid_place(other, second_long, 1, 1, null), "a 1x2 item asked into a 2x1 grid goes in")
	TEST_ASSERT(CELL_ROT(cell_placement(second_long, other)), "turned to fit")

/datum/unit_test/dq_cell_grid_quick_insert_from_hand/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 2, 1)
	var/obj/item/first = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, first, 2, 1, null), "the right cell is taken first")
	var/obj/item/held = dq_cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(held)
	TEST_ASSERT(B.try_insert(held, H), "the held item goes in by the usual click path")
	TEST_ASSERT_EQUAL(held.loc, B, "it left the hand")
	TEST_ASSERT_EQUAL(cell_placement(held, B), CELL_MAKE(1, 1, FALSE), "at the first free cell")
	var/obj/item/more = dq_cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(more)
	TEST_ASSERT(!B.try_insert(more, H), "a full grid refuses the next one")
	TEST_ASSERT_EQUAL(more.loc, H, "which stays in the hand")

/datum/unit_test/dq_cell_grid_move_between_containers/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/from = dq_cell_box(T, 2, 2)
	var/obj/item/storage/box/into = dq_cell_box(T, 2, 2)
	var/obj/item/I = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(from.insert_item(I), "the item starts in the first box")
	TEST_ASSERT(cell_grid_place(into, I, 2, 2, H), "dragged onto a cell of the second box, it moves there")
	TEST_ASSERT_EQUAL(I.loc, into, "it is in the second box")
	TEST_ASSERT_EQUAL(cell_placement(I, into), CELL_MAKE(2, 2, FALSE), "at the cell it was dropped on")
	TEST_ASSERT_NULL(cell_placement(I, from), "and has no place left in the first")
	TEST_ASSERT_EQUAL(cell_grid_free_cells(from), 4, "the first box has all its cells back")
	// A refused move keeps it where it was.
	var/obj/item/filler = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(from, filler, 1, 1, H), "a filler takes the first box's top left")
	TEST_ASSERT(!cell_grid_place(from, I, 1, 1, H), "dropped onto the taken cell, it is refused")
	TEST_ASSERT_EQUAL(I.loc, into, "and stays in the second box")
	TEST_ASSERT_EQUAL(cell_placement(I, into), CELL_MAKE(2, 2, FALSE), "at its cell")
	dq_verify_ledger(from, "first box")
	dq_verify_ledger(into, "second box")

/// A placement is saved with the item (the movable_misc lazy state), so a reloaded bag keeps its layout; an item saved before there were cells (no
/// placement) is placed at the first free cell, and so is one whose saved cell is taken.
/datum/unit_test/dq_cell_grid_old_save_auto_place/Run()
	var/turf/T = dq_containment_floor()
	var/obj/item/storage/box/B = dq_cell_box(T, 3, 1)
	var/obj/item/placed = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, placed, 3, 1, null), "an item sits in the last cell")
	var/list/extra = placed.state_extra()
	var/saved_key
	for(var/key in extra)
		if(findtext(key, "grid_cell"))
			saved_key = key
	TEST_ASSERT(saved_key, "its cell is part of what is saved with it")

	// Loaded: the saved cell comes back without the (unsaved, weak) holder reference.
	var/obj/item/loaded = dq_cell_item(T, ITEMSIZE_SMALL)
	loaded.state_apply_extra(list("[saved_key]" = extra[saved_key]))
	var/obj/item/storage/box/reloaded = dq_cell_box(T, 3, 1)
	TEST_ASSERT(reloaded.insert_item(loaded), "the loaded item goes into the reloaded box")
	TEST_ASSERT_EQUAL(cell_placement(loaded, reloaded), CELL_MAKE(3, 1, FALSE), "at its saved cell")

	// An old save: no placement at all.
	var/obj/item/old = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(reloaded.insert_item(old), "an item from an old save goes in")
	TEST_ASSERT_EQUAL(cell_placement(old, reloaded), CELL_MAKE(1, 1, FALSE), "at the first free cell")

	// A saved cell that is taken now.
	var/obj/item/clash = dq_cell_item(T, ITEMSIZE_SMALL)
	clash.state_apply_extra(list("[saved_key]" = CELL_MAKE(1, 1, FALSE)))
	TEST_ASSERT(reloaded.insert_item(clash), "an item whose saved cell is taken goes in")
	TEST_ASSERT_EQUAL(cell_placement(clash, reloaded), CELL_MAKE(2, 1, FALSE), "at the first free cell instead")

	// A bag that starts with more than its grid holds grows rows for it (a loadout spawned into it, a mapped bag).
	var/obj/item/storage/box/small = dq_cell_box(T, 1, 1)
	for(var/i in 1 to 3)
		dq_cell_item(small, ITEMSIZE_SMALL)
	small.calibrate_size()
	TEST_ASSERT(small.grid_h >= 3, "the grid grew to fit what it started with ([small.grid_w]x[small.grid_h])")
	for(var/obj/item/I as anything in small.stored_items())
		TEST_ASSERT(cell_placement(I, small), "[I] has a cell")

/// A machine keeps its container in its own var; the grid only says where it sits, and the window opens over the machine in the world.
/datum/unit_test/dq_cell_grid_machine_holder/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/chem_hot_plate/plate = allocate(/obj/machinery/chem_hot_plate, get_step(T, EAST))
	var/obj/item/reagent_containers/glass/beaker/beaker = allocate(/obj/item/reagent_containers/glass/beaker, T)
	var/datum/capability/lib/cell_grid/C = cell_grid_of(plate)
	TEST_ASSERT_NOTNULL(C, "the hot plate declares a cell grid")
	TEST_ASSERT_EQUAL(length(C.things_in(plate)), 0, "an empty plate holds nothing")
	TEST_ASSERT(move_into(plate, nameof(plate.held_container), beaker), "the beaker stands on the plate")
	TEST_ASSERT(beaker in C.things_in(plate), "the grid sees the plate's container")
	TEST_ASSERT(cell_grid_show(plate, H), "the plate's grid opens")
	TEST_ASSERT(cell_placement(beaker, plate), "the container has a cell")
	var/datum/cell_grid_view/V = cell_grid_view_of(plate, H)
	TEST_ASSERT_NOTNULL(V, "the viewer has a window")
	TEST_ASSERT(!V.carried(), "the plate is not carried")
	var/atom/movable/screen/grid_cell/first = V.cells[1]
	TEST_ASSERT(findtext(first.screen_loc, "CENTER") == 1, "the window is drawn over the plate in the world ([first.screen_loc])")
	TEST_ASSERT_EQUAL(length(V.pieces), 1, "the container is drawn in it")
	cell_grid_close(plate, H)
	TEST_ASSERT_NULL(cell_grid_view_of(plate, H), "and closes")

/// A storage the viewer carries is drawn on the HUD.
/datum/unit_test/dq_cell_grid_carried_on_hud/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 2, 2)
	H.put_in_active_hand(B)
	B.open(H)
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	TEST_ASSERT(V?.carried(), "a held box is carried")
	var/atom/movable/screen/grid_cell/first = V.cells[1]
	TEST_ASSERT(findtext(first.screen_loc, "CENTER") == 0, "its window is on the HUD ([first.screen_loc])")
	B.close(H)

/// Roundstart census (run it with --full-map): every item a storage starts with has a cell (calibrate_size() grew whatever started fuller than its
/// grid), and how many movable_misc lazy rows the placements cost: the rows that hold nothing but a placement exist only because of the grid.
/datum/unit_test/dq_cell_grid_roundstart_census/Run()
	var/holders = 0
	var/placed = 0
	var/unplaced = 0
	var/rows_for_grid_only = 0
	var/rows_total = 0
	for(var/obj/item/storage/S in world)
		holders++
		for(var/obj/item/I in S.contents)
			if(cell_placement(I, S))
				placed++
			else
				unplaced++
				log_world("CELL_GRID census: [I] ([I.type]) in [S] ([S.type]) at [S.x],[S.y],[S.z] has no cell")
			var/datum/movable_misc_state/row = movable_misc_peek(I)
			if(!row)
				continue
			rows_total++
			var/other = FALSE
			for(var/field in row.vars)
				if(field == "grid_cell" || field == "grid_holder" || !issaved(row.vars[field]))
					continue
				if(row.vars[field] != initial(row.vars[field]))
					other = TRUE
					break
			if(!other)
				rows_for_grid_only++
	log_world("CELL_GRID census: [holders] storage items, [placed] stored items placed, [unplaced] unplaced; [rows_total] movable_misc rows on stored items, [rows_for_grid_only] of them hold only a placement")
	TEST_ASSERT_EQUAL(unplaced, 0, "every item a storage starts with has a cell ([unplaced] without)")

/// R or a right click while a piece is dragged turns it: the drop on a cell lays it turned.
/datum/unit_test/dq_cell_grid_turn_while_dragging/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 3, 3)
	var/obj/item/stick = dq_cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(B.insert_item(stick), "a 1x2 item goes in")
	TEST_ASSERT(!CELL_ROT(cell_placement(stick, B)), "standing up")
	B.open(H)
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	var/atom/movable/screen/grid_piece/P = V.pieces[1]
	TEST_ASSERT(!cell_grid_turn_dragged(H), "nothing is turned while nothing is dragged")
	input_dispatch(P, H, INPUT_DRAG_OVER, null, V.cells[1])
	TEST_ASSERT_EQUAL(P.dragged_by, H, "dragging the piece marks it as dragged by the viewer")
	TEST_ASSERT(cell_grid_turn_dragged(H), "R while dragging turns it")
	TEST_ASSERT(P.drag_turned, "the piece is turned while dragged")
	cell_grid_drag_mouse(H, INPUT_MOUSE_DOWN, "right=1")
	TEST_ASSERT(!P.drag_turned, "a right click while dragging turns it back")
	cell_grid_drag_mouse(H, INPUT_MOUSE_DOWN, "right=1")
	TEST_ASSERT(P.drag_turned, "and again")
	var/atom/movable/screen/grid_cell/target
	for(var/atom/movable/screen/grid_cell/C as anything in V.cells)
		if(C.cell_x == 1 && C.cell_y == 3)
			target = C
	input_dispatch(P, H, INPUT_DRAG_ONTO, null, target)
	TEST_ASSERT_EQUAL(cell_placement(stick, B), CELL_MAKE(1, 3, TRUE), "dropped on the bottom left cell it lies across")
	TEST_ASSERT_NULL(cell_grid_dragged_piece(H), "and nothing is being dragged any more")
	B.close(H)

/// A machine's open window follows its contents when they change by its own path, with no grid action.
/datum/unit_test/dq_cell_grid_machine_window_live/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/chem_hot_plate/plate = allocate(/obj/machinery/chem_hot_plate, get_step(T, EAST))
	var/obj/item/reagent_containers/glass/beaker/beaker = allocate(/obj/item/reagent_containers/glass/beaker, T)
	TEST_ASSERT(cell_grid_show(plate, H), "the empty plate's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(plate, H)
	TEST_ASSERT_EQUAL(length(V.pieces), 0, "nothing is drawn on an empty plate")
	TEST_ASSERT(move_into(plate, nameof(plate.held_container), beaker), "the beaker is stood on the plate by the plate's own path")
	for(var/i in 1 to 10) // the on_change reaction runs when the hook change queue drains
		hooks_drain_changes()
	TEST_ASSERT_EQUAL(length(V.pieces), 1, "the open window draws it")
	TEST_ASSERT(cell_placement(beaker, plate), "and gives it a cell")
	plate.remove_container(H)
	for(var/i in 1 to 10)
		hooks_drain_changes()
	TEST_ASSERT_EQUAL(length(V.pieces), 0, "taken off by the plate's own path, it is gone from the window")
	cell_grid_close(plate, H)

/// A device keeps its cell in its own var: the cell has a cell of the device's grid, and the grid opens on the device.
/datum/unit_test/dq_cell_grid_device_family/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/flashlight/F = allocate(/obj/item/flashlight, T)
	var/obj/item/cell/device/C = allocate(/obj/item/cell/device, T)
	TEST_ASSERT_NOTNULL(cell_grid_of(F), "a flashlight declares a cell grid")
	if(!F.cell)
		TEST_ASSERT(move_into(F, nameof(F.cell), C), "a cell goes into the flashlight by its own var")
	TEST_ASSERT(cell_grid_show(F, H), "the flashlight's grid opens")
	TEST_ASSERT(F.cell in cell_grid_of(F).things_in(F), "the grid sees its cell")
	TEST_ASSERT(cell_placement(F.cell, F), "and gives it a cell")
	cell_grid_close(F, H)

/// A machine family: the space heater's cell sits in its grid.
/datum/unit_test/dq_cell_grid_machine_family/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/space_heater/heater = allocate(/obj/machinery/space_heater, get_step(T, EAST))
	TEST_ASSERT_NOTNULL(cell_grid_of(heater), "a space heater declares a cell grid")
	TEST_ASSERT(cell_grid_show(heater, H), "its grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(heater, H)
	TEST_ASSERT_EQUAL(length(V.pieces), length(cell_grid_of(heater).things_in(heater)), "every thing it holds is drawn")
	cell_grid_close(heater, H)

/// Closets fit creatures by size: a locker (8x5) takes two people (4x5 each), and the third stays out.
/datum/unit_test/dq_cell_grid_closet_creatures/Run()
	var/turf/T = dq_containment_floor()
	var/obj/structure/closet/locker = allocate(/obj/structure/closet, T)
	TEST_ASSERT_EQUAL("[locker.grid_w]x[locker.grid_h]", "8x5", "a locker is 8x5")
	locker.open()
	var/list/people = list()
	for(var/i in 1 to 3)
		people += allocate(/mob/living/carbon/human, T)
	var/list/fp = cell_footprint(people[1])
	TEST_ASSERT_EQUAL("[fp[1]]x[fp[2]]", "4x5", "a person takes 4x5")
	locker.close()
	var/inside = 0
	for(var/mob/living/M as anything in people)
		if(M.loc == locker)
			inside++
			TEST_ASSERT(cell_placement(M, locker), "[M] has a place in the locker")
	TEST_ASSERT_EQUAL(inside, 2, "two people fit, the third stays out")
	locker.open()
	for(var/mob/living/M as anything in people)
		TEST_ASSERT_EQUAL(M.loc, T, "opening lets everyone out")
		TEST_ASSERT_NULL(cell_placement(M, locker), "with no place left behind")
