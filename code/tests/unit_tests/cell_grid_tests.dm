// The cell grid (code/library/containers/cell_grid.dm, doc/rewrite/proposals/cell_inventory.md): placement, refusal, turning, quick insert, moving
// between holders, placements saved with an item, a machine's grid and where the window is drawn.

/obj/item/fixture_cell_test
	name = "cell test item"
	icon = 'icons/obj/weapons.dmi'
	icon_state = "whetstone"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 1000)

/datum/unit_test/proc/cell_item(turf/T, size as num) as /obj/item/fixture_cell_test
	var/obj/item/fixture_cell_test/I = allocate(/obj/item/fixture_cell_test, T)
	I.set_w_class(size)
	return I

/// A box cut to `w` x `h` cells that takes anything up to normal size.
/datum/unit_test/proc/cell_box(turf/T, w as num, h as num) as /obj/item/storage/box
	var/obj/item/storage/box/B = allocate(/obj/item/storage/box, T)
	B.set_grid_w(w)
	B.set_grid_h(h)
	B.restrict_hold(null, ITEMSIZE_NORMAL)
	return B

/datum/unit_test/cell_grid_footprints/Run()
	var/turf/T = containment_floor()
	var/list/expect = list("[ITEMSIZE_TINY]" = "1x1", "[ITEMSIZE_SMALL]" = "1x1", "[ITEMSIZE_NORMAL]" = "1x2", "[ITEMSIZE_LARGE]" = "2x2", "[ITEMSIZE_HUGE]" = "2x3")
	for(var/size in expect)
		var/list/fp = cell_footprint(cell_item(T, text2num(size)))
		TEST_ASSERT_EQUAL("[fp[1]]x[fp[2]]", expect[size], "w_class [size] takes [expect[size]] cells")
	var/obj/item/storage/backpack/holding/pack = allocate(/obj/item/storage/backpack/holding, T)
	var/list/declared = cell_footprint(pack)
	TEST_ASSERT_EQUAL("[declared[1]]x[declared[2]]", "8x2", "a declared footprint (item_rules(footprint =)) wins over w_class")

/datum/unit_test/cell_grid_rectangular_growth/Run()
	var/turf/T = containment_floor()
	var/obj/item/storage/box/B = cell_box(T, 8, 1)
	var/obj/item/big = cell_item(T, ITEMSIZE_HUGE)
	var/datum/capability/lib/cell_grid/G = cell_grid_of(B)
	TEST_ASSERT_EQUAL(G.rows_short(B, list(big)), 1, "A rotated 2x3 footprint fits in two rows")
	for(var/i in 1 to 8)
		cell_item(B, ITEMSIZE_SMALL)
	B.calibrate_size()
	TEST_ASSERT_EQUAL(G.rows_short(B, list(big)), 2, "A full row needs two new rows for the rectangle even though six cells fit in one row")
	TEST_ASSERT_EQUAL(B.grid_h, 1, "Sizing does not change the holder")
	TEST_ASSERT(!cell_placement(big, B), "Sizing does not assign a proposed item a cell")
	B.set_grid_h(CELL_GRID_MAX_H)
	TEST_ASSERT_EQUAL(G.rows_short(B, list(big)), 0, "Sizing respects the height limit")

/datum/unit_test/cell_grid_placement_and_refusal/Run()
	var/turf/T = containment_floor()
	var/obj/item/storage/box/B = cell_box(T, 3, 2)
	var/obj/item/a = cell_item(T, ITEMSIZE_SMALL)
	var/obj/item/b = cell_item(T, ITEMSIZE_SMALL)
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
	var/obj/item/c = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, c, 1, 2, null), "an item put in at a chosen free cell goes in")
	TEST_ASSERT_EQUAL(cell_placement(c, B), CELL_MAKE(1, 2, FALSE), "at that cell")
	var/obj/item/d = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(!cell_grid_place(B, d, 2, 1, null), "an item asked into a taken cell is refused")
	TEST_ASSERT_EQUAL(d.loc, T, "and stays where it was")
	TEST_ASSERT_NULL(cell_placement(d, B), "with no placement left behind")

	// Full: no free rectangle is a refusal of the storage's own.
	var/obj/item/e = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(B.insert_item(e), "the last free cell takes one more")
	TEST_ASSERT_EQUAL(cell_grid_free_cells(B), 2, "two cells are left, not one above the other")
	var/obj/item/big = cell_item(T, ITEMSIZE_NORMAL)
	var/why = B.insert_refusal(big, null)
	TEST_ASSERT(findtext(why, "no room"), "a 1x2 item has no room in one free cell, said [why]")
	TEST_ASSERT(!B.insert_item(big), "and does not go in")
	verify_ledger(B, "grid box")

/datum/unit_test/cell_grid_rotation/Run()
	var/turf/T = containment_floor()
	// A one-row grid takes a 1x2 item only lying across.
	var/obj/item/storage/box/flat = cell_box(T, 2, 1)
	var/obj/item/long = cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(flat.insert_item(long), "a 1x2 item goes into a 2x1 grid")
	TEST_ASSERT(CELL_ROT(cell_placement(long, flat)), "lying across")
	// Turning in place, when there is room, and not when there is none.
	var/obj/item/storage/box/square = cell_box(T, 2, 2)
	var/obj/item/stick = cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(square.insert_item(stick), "a 1x2 item goes into a 2x2 grid")
	TEST_ASSERT(!CELL_ROT(cell_placement(stick, square)), "standing up, as it lies by default")
	TEST_ASSERT(cell_grid_turn(square, stick, null), "it turns where there is room")
	TEST_ASSERT(CELL_ROT(cell_placement(stick, square)), "and lies across")
	var/list/occ = cell_grid_of(square).occupancy(square)
	TEST_ASSERT(occ[1] == stick && occ[2] == stick && !occ[3] && !occ[4], "it takes the top row")
	var/obj/item/blocker = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(square, blocker, 1, 2, null), "a small item goes under it")
	TEST_ASSERT(!cell_grid_turn(square, stick, null), "with the cell below taken it cannot stand up again")
	TEST_ASSERT(CELL_ROT(cell_placement(stick, square)), "and still lies across")
	// Asked for a cell where it fits only turned, it is not turned by itself: it is refused, and goes in when it is turned by the player.
	var/obj/item/storage/box/other = cell_box(T, 2, 1)
	var/obj/item/second_long = cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(!cell_grid_place(other, second_long, 1, 1, null), "a 1x2 item asked upright into a 2x1 grid is refused, not turned")
	TEST_ASSERT_NULL(cell_placement(second_long, other), "and has no placement there")
	TEST_ASSERT(cell_grid_place(other, second_long, 1, 1, null, TRUE), "turned by the player, it goes in")
	TEST_ASSERT(CELL_ROT(cell_placement(second_long, other)), "lying across")

/// Put down on the bottom row (or the last column), a thing whose footprint would hang off the grid's edge is shifted back inside it, lying as it
/// lies: it is never turned to fit (a 1x2 box clicked onto the bottom row of a backpack went in lying across).
/datum/unit_test/cell_grid_no_implicit_rotation_at_edge/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 4, 2)
	var/obj/item/long = cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(long)
	TEST_ASSERT(cell_grid_place(B, long, 2, 2, H), "a 1x2 item put on the bottom row goes in")
	TEST_ASSERT_EQUAL(cell_placement(long, B), CELL_MAKE(2, 1, FALSE), "upright, shifted up one row so it stays on the grid")
	// Moving it within the grid: the same.
	TEST_ASSERT(cell_grid_place(B, long, 4, 2, H), "moved to the bottom right cell")
	TEST_ASSERT_EQUAL(cell_placement(long, B), CELL_MAKE(4, 1, FALSE), "it stands in the last column, upright")
	// Lying across, it is shifted left at the right edge.
	TEST_ASSERT(cell_grid_place(B, long, 4, 2, H, TRUE), "turned and moved to the bottom right")
	TEST_ASSERT_EQUAL(cell_placement(long, B), CELL_MAKE(3, 2, TRUE), "lying across the last two cells of the bottom row")
	// Where the shifted footprint is taken it is refused, never turned to fit.
	var/obj/item/storage/box/flat = cell_box(T, 3, 2)
	var/obj/item/blocker = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(flat, blocker, 1, 1, null), "a small item takes the top left")
	var/obj/item/stick = cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(stick)
	TEST_ASSERT(!cell_grid_place(flat, stick, 1, 2, H), "upright under the blocker there is no room")
	TEST_ASSERT_EQUAL(stick.loc, H, "it stays in the hand, not turned into the free bottom row")
	TEST_ASSERT(!cell_grid_place(flat, stick, 4, 1, H), "a column off the grid is no cell at all")
	var/datum/capability/lib/cell_grid/C = cell_grid_of(flat)
	TEST_ASSERT_NULL(C.anchor_at(flat, cell_item(T, ITEMSIZE_HUGE), 1, 1, FALSE), "a footprint bigger than the grid has no anchor")
	// Quick insert (no cell chosen) still looks for room both ways (cell_grid_rotation: a 1x2 item into a 2x1 grid lies across).
	TEST_ASSERT(flat.insert_item(stick), "quick insert puts it in")
	TEST_ASSERT_EQUAL(cell_placement(stick, flat), CELL_MAKE(2, 1, FALSE), "at the first free place, upright where that fits")

/datum/unit_test/cell_grid_quick_insert_from_hand/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 2, 1)
	var/obj/item/first = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, first, 2, 1, null), "the right cell is taken first")
	var/obj/item/held = cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(held)
	TEST_ASSERT(B.try_insert(held, H), "the held item goes in by the usual click path")
	TEST_ASSERT_EQUAL(held.loc, B, "it left the hand")
	TEST_ASSERT_EQUAL(cell_placement(held, B), CELL_MAKE(1, 1, FALSE), "at the first free cell")
	var/obj/item/more = cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(more)
	TEST_ASSERT(!B.try_insert(more, H), "a full grid refuses the next one")
	TEST_ASSERT_EQUAL(more.loc, H, "which stays in the hand")

/datum/unit_test/cell_grid_move_between_containers/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/from = cell_box(T, 2, 2)
	var/obj/item/storage/box/into = cell_box(T, 2, 2)
	var/obj/item/I = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(from.insert_item(I), "the item starts in the first box")
	TEST_ASSERT(cell_grid_place(into, I, 2, 2, H), "dragged onto a cell of the second box, it moves there")
	TEST_ASSERT_EQUAL(I.loc, into, "it is in the second box")
	TEST_ASSERT_EQUAL(cell_placement(I, into), CELL_MAKE(2, 2, FALSE), "at the cell it was dropped on")
	TEST_ASSERT_NULL(cell_placement(I, from), "and has no place left in the first")
	TEST_ASSERT_EQUAL(cell_grid_free_cells(from), 4, "the first box has all its cells back")
	// A refused move keeps it where it was.
	var/obj/item/filler = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(from, filler, 1, 1, H), "a filler takes the first box's top left")
	TEST_ASSERT(!cell_grid_place(from, I, 1, 1, H), "dropped onto the taken cell, it is refused")
	TEST_ASSERT_EQUAL(I.loc, into, "and stays in the second box")
	TEST_ASSERT_EQUAL(cell_placement(I, into), CELL_MAKE(2, 2, FALSE), "at its cell")
	verify_ledger(from, "first box")
	verify_ledger(into, "second box")

/// A placement is saved with the item (the movable_misc lazy state), so a reloaded bag keeps its layout; an item saved before there were cells (no
/// placement) is placed at the first free cell, and so is one whose saved cell is taken.
/datum/unit_test/cell_grid_old_save_auto_place/Run()
	var/turf/T = containment_floor()
	var/obj/item/storage/box/B = cell_box(T, 3, 1)
	var/obj/item/placed = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, placed, 3, 1, null), "an item sits in the last cell")
	var/list/extra = placed.state_extra()
	var/saved_key
	for(var/key in extra)
		if(findtext(key, "grid_cell"))
			saved_key = key
	TEST_ASSERT(saved_key, "its cell is part of what is saved with it")

	// Loaded: the saved cell comes back without the (unsaved, weak) holder reference.
	var/obj/item/loaded = cell_item(T, ITEMSIZE_SMALL)
	loaded.state_apply_extra(list("[saved_key]" = extra[saved_key]))
	var/obj/item/storage/box/reloaded = cell_box(T, 3, 1)
	TEST_ASSERT(reloaded.insert_item(loaded), "the loaded item goes into the reloaded box")
	TEST_ASSERT_EQUAL(cell_placement(loaded, reloaded), CELL_MAKE(3, 1, FALSE), "at its saved cell")

	// An old save: no placement at all.
	var/obj/item/old = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(reloaded.insert_item(old), "an item from an old save goes in")
	TEST_ASSERT_EQUAL(cell_placement(old, reloaded), CELL_MAKE(1, 1, FALSE), "at the first free cell")

	// A saved cell that is taken now.
	var/obj/item/clash = cell_item(T, ITEMSIZE_SMALL)
	clash.state_apply_extra(list("[saved_key]" = CELL_MAKE(1, 1, FALSE)))
	TEST_ASSERT(reloaded.insert_item(clash), "an item whose saved cell is taken goes in")
	TEST_ASSERT_EQUAL(cell_placement(clash, reloaded), CELL_MAKE(2, 1, FALSE), "at the first free cell instead")

	// A bag that starts with more than its grid holds grows rows for it (a loadout spawned into it, a mapped bag).
	var/obj/item/storage/box/small = cell_box(T, 1, 1)
	for(var/i in 1 to 3)
		cell_item(small, ITEMSIZE_SMALL)
	small.calibrate_size()
	TEST_ASSERT(small.grid_h >= 3, "the grid grew to fit what it started with ([small.grid_w]x[small.grid_h])")
	for(var/obj/item/I as anything in small.stored_items())
		TEST_ASSERT(cell_placement(I, small), "[I] has a cell")

/// A machine keeps its container in its own var; the grid only says where it sits, and the window opens over the machine in the world.
/datum/unit_test/cell_grid_machine_holder/Run()
	var/turf/T = containment_floor()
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

/datum/unit_test/cell_grid_window_edges/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 2, 2)
	B.open(H)
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	TEST_ASSERT_NOTNULL(V, "grid opened")
	V.fit_window(8, 5, 0, 15, 15, 7, 7)
	TEST_ASSERT_EQUAL(V.loc_at(8, 4), "CENTER+7:0,CENTER+7:0", "top and side controls stay inside")
	V.fit_window(8, 5, 0, 15, 15, -20, -20)
	TEST_ASSERT_EQUAL(V.loc_at(0, 0), "CENTER-7:0,CENTER-7:0", "bottom left stays inside")
	V.fit_window(2, 1, 3, 15, 11, 0, 5)
	TEST_ASSERT_EQUAL(V.loc_at(2, 3), "CENTER+2:0,CENTER+5:0", "action stack fits a short view")
	B.close(H)

/// A storage the viewer carries is drawn on the HUD.
/datum/unit_test/cell_grid_carried_on_hud/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 2, 2)
	H.put_in_active_hand(B)
	B.open(H)
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	TEST_ASSERT(V?.carried(), "a held box is carried")
	var/atom/movable/screen/grid_cell/first = V.cells[1]
	TEST_ASSERT(findtext(first.screen_loc, "CENTER") == 0, "its window is on the HUD ([first.screen_loc])")
	B.close(H)

/// Roundstart census (run it with --full-map): every item a storage starts with has a cell (calibrate_size() grew whatever started fuller than its
/// grid), and how many movable_misc lazy rows the placements cost: the rows that hold nothing but a placement exist only because of the grid.
/datum/unit_test/cell_grid_roundstart_census/Run()
	// Exercise nested spawn-list adoption even on maps with no emergency closets.
	var/obj/item/storage/firstaid/o2/kit = allocate(/obj/item/storage/firstaid/o2, containment_floor())
	TEST_ASSERT_NULL(kit.starts_with, "the kit's spawn list was consumed")
	TEST_ASSERT_EQUAL(length(kit.contents), 7, "the complete kit was created")
	var/bottles = 0
	for(var/obj/item/I in kit.contents)
		TEST_ASSERT(cell_placement(I, kit), "each starting item has a placement")
		if(istype(I, /obj/item/storage/pill_bottle))
			bottles++
			TEST_ASSERT_EQUAL(length(I.contents), 14, "each bottle has its complete starting contents")
			for(var/obj/item/P in I.contents)
				TEST_ASSERT(cell_placement(P, I), "each bottle's contents have placements")
	TEST_ASSERT_EQUAL(bottles, 3, "the kit retains all three bottles")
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
				if(field == "grid_cell" || field == "grid_holder" || !row.saved_var_by_name(field))
					continue
				if(row.get_var_by_name(field) != row.initial_var_by_name(field))
					other = TRUE
					break
			if(!other)
				rows_for_grid_only++
	log_world("CELL_GRID census: [holders] storage items, [placed] stored items placed, [unplaced] unplaced; [rows_total] movable_misc rows on stored items, [rows_for_grid_only] of them hold only a placement")
	TEST_ASSERT_EQUAL(unplaced, 0, "every item a storage starts with has a cell ([unplaced] without)")

/// R or a right click while a piece is dragged turns it: the drop on a cell lays it turned.
/datum/unit_test/cell_grid_turn_while_dragging/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 3, 3)
	var/obj/item/stick = cell_item(T, ITEMSIZE_NORMAL)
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
/datum/unit_test/cell_grid_machine_window_live/Run()
	var/turf/T = containment_floor()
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
/datum/unit_test/cell_grid_device_family/Run()
	var/turf/T = containment_floor()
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
/datum/unit_test/cell_grid_machine_family/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/space_heater/heater = allocate(/obj/machinery/space_heater, get_step(T, EAST))
	TEST_ASSERT_NOTNULL(cell_grid_of(heater), "a space heater declares a cell grid")
	TEST_ASSERT(cell_grid_show(heater, H), "its grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(heater, H)
	TEST_ASSERT_EQUAL(length(V.pieces), length(cell_grid_of(heater).things_in(heater)), "every thing it holds is drawn")
	cell_grid_close(heater, H)

/// Closets fit creatures by size: a locker (8x5) takes two people (4x5 each), and the third stays out.
/datum/unit_test/cell_grid_closet_creatures/Run()
	var/turf/T = containment_floor()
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

/// A microwave keeps its ingredients in a slot of its cell grid: they have cells, cooking and ejecting find them, its parts are not among them, and no room refuses.
/datum/unit_test/cell_grid_microwave_slot/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/microwave/microwave = allocate(/obj/machinery/microwave, get_step(T, EAST))
	var/obj/item/reagent_containers/food/snacks/grown/first = allocate(/obj/item/reagent_containers/food/snacks/grown, T, PLANT_APPLE)
	var/obj/item/reagent_containers/food/snacks/grown/second = allocate(/obj/item/reagent_containers/food/snacks/grown, T, PLANT_APPLE)
	first.set_w_class(ITEMSIZE_TINY)
	second.set_w_class(ITEMSIZE_TINY)
	var/datum/capability/lib/cell_grid/G = cell_grid_of(microwave)
	TEST_ASSERT_NOTNULL(G, "a microwave declares a cell grid")
	for(var/obj/item/stock_parts/P in microwave.contents)
		TEST_ASSERT(!(P in G.things_in(microwave)), "its own part [P.type] is not in the grid")
	microwave.set_grid_w(1)
	microwave.set_grid_h(1)
	microwave.try_insert_item(first, H)
	TEST_ASSERT_EQUAL(first.loc, microwave, "the apple went into the microwave by its own loading")
	TEST_ASSERT(first in microwave.slot_contents(CONTAINER_SLOT_MICROWAVE), "in the ingredient slot")
	TEST_ASSERT(cell_placement(first, microwave), "with a cell")
	TEST_ASSERT(first in microwave.cookingContents(), "cooking finds it")
	microwave.try_insert_item(second, H)
	TEST_ASSERT_NOTEQUAL(second.loc, microwave, "a second one with no room left is refused")
	TEST_ASSERT_NULL(cell_placement(second, microwave), "and has no cell")
	microwave.dispose(FALSE)
	TEST_ASSERT_EQUAL(first.loc, get_turf(microwave), "ejecting puts the ingredient out")
	TEST_ASSERT_NULL(cell_placement(first, microwave), "and gives its cell up")
	TEST_ASSERT_EQUAL(length(microwave.cookingContents()), 0, "nothing is left to cook")

/// A biogenerator keeps the plants it processes in a slot of its grid beside its beaker: they go in by its own insert, have cells, activating eats them, no room refuses.
/datum/unit_test/cell_grid_biogenerator_slot/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/biogenerator/biogen = allocate(/obj/machinery/biogenerator, get_step(T, EAST))
	var/datum/capability/lib/cell_grid/G = cell_grid_of(biogen)
	TEST_ASSERT_NOTNULL(G, "a biogenerator declares a cell grid")
	TEST_ASSERT(biogen.beaker in G.things_in(biogen), "the grid still holds its beaker")
	var/obj/item/reagent_containers/food/snacks/grown/plant = allocate(/obj/item/reagent_containers/food/snacks/grown, T, PLANT_APPLE)
	TEST_ASSERT(H.put_in_active_hand(plant), "the user holds a plant")
	test_click(H, biogen, plant)
	TEST_ASSERT(plant in biogen.slot_contents(CONTAINER_SLOT_BIOGENERATOR), "the plant went into the plant slot")
	TEST_ASSERT(cell_placement(plant, biogen), "with a cell")
	TEST_ASSERT(plant in G.things_in(biogen), "the grid sees it")
	var/list/parts = list()
	for(var/obj/item/stock_parts/P in biogen.contents)
		parts += P
	for(var/obj/item/stock_parts/P as anything in parts)
		TEST_ASSERT(!(P in G.things_in(biogen)), "its own part [P.type] is not in the grid")
	biogen.activate(H)
	TEST_ASSERT_EQUAL(length(biogen.slot_contents(CONTAINER_SLOT_BIOGENERATOR)), 0, "activating processes the plant")
	// fill the grid, then one more is refused
	var/filled = 0
	while(filled < 60)
		var/obj/item/reagent_containers/food/snacks/grown/more = allocate(/obj/item/reagent_containers/food/snacks/grown, T, PLANT_APPLE)
		if(!move_into(biogen, CONTAINER_SLOT_BIOGENERATOR, more))
			TEST_ASSERT_NULL(cell_placement(more, biogen), "a plant with no room has no cell")
			break
		filled++
	TEST_ASSERT(filled > 0 && filled < 60, "the grid takes some plants and then refuses ([filled])")

/// A toilet keeps what is hidden in its cistern in a slot of its grid: it goes in by the toilet's own use, has a cell, a hand finds it, the full cistern refuses.
/datum/unit_test/cell_grid_toilet_cistern/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/structure/toilet/toilet = allocate(/obj/structure/toilet, get_step(T, EAST))
	toilet.set_cistern(TRUE)
	toilet.set_open(FALSE)
	var/datum/capability/lib/cell_grid/G = cell_grid_of(toilet)
	TEST_ASSERT_NOTNULL(G, "a toilet declares a cell grid")
	var/obj/item/stash = cell_item(T, ITEMSIZE_TINY)
	TEST_ASSERT(H.put_in_active_hand(stash), "the user holds the item")
	test_click(H, toilet, stash)
	TEST_ASSERT(stash in toilet.slot_contents(CONTAINER_SLOT_CISTERN), "it went into the cistern slot")
	TEST_ASSERT(cell_placement(stash, toilet), "with a cell")
	TEST_ASSERT_EQUAL(toilet.cistern_loot_count(), 1, "the cistern counts it")
	TEST_ASSERT(!(toilet.bin in G.things_in(toilet)), "the bin is not in the cistern's grid")
	test_click(H, toilet, null)
	TEST_ASSERT_EQUAL(stash.loc, H, "a hand in the cistern finds it")
	TEST_ASSERT_NULL(cell_placement(stash, toilet), "and it gives its cell up")
	// fill it to the last cell, then one more is refused
	var/filled = 0
	while(filled < 40)
		var/obj/item/more = cell_item(T, ITEMSIZE_TINY)
		if(!move_into(toilet, CONTAINER_SLOT_CISTERN, more))
			break
		filled++
	TEST_ASSERT(filled >= 5 && filled < 40, "the cistern takes at least the five tiny things it always did, and then refuses ([filled])")
	var/obj/item/last = cell_item(T, ITEMSIZE_TINY)
	H.drop_item()
	TEST_ASSERT(H.put_in_active_hand(last), "the user holds one more")
	test_click(H, toilet, last)
	TEST_ASSERT_EQUAL(last.loc, H, "a full cistern keeps it in the hand")

/// A micro carried as an item takes cells by its scaled size: a person at a quarter size is 1x1 in a backpack; grown back to full size it no longer
/// fits the backpack's 7x2 grid and is put out where the backpack is.
/datum/unit_test/cell_grid_micro_scales/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/micro = allocate(/mob/living/carbon/human, T)
	micro.set_size_multiplier(0.25)
	var/list/fp = cell_footprint(micro)
	TEST_ASSERT_EQUAL("[fp[1]]x[fp[2]]", "1x1", "a person at a quarter size takes one cell")
	var/obj/item/storage/backpack/pack = allocate(/obj/item/storage/backpack, T)
	var/obj/item/holder/H = new micro.holder_type(T, micro)
	var/list/hfp = cell_footprint(H)
	TEST_ASSERT_EQUAL("[hfp[1]]x[hfp[2]]", "1x1", "carried as an item, the micro takes its own scaled cells")
	TEST_ASSERT(pack.insert_item(H), "the carried micro goes into the backpack")
	TEST_ASSERT(cell_placement(H, pack), "at a cell")
	micro.set_size_multiplier(1)
	for(var/i in 1 to 10)
		hooks_drain_changes()
	TEST_ASSERT(H.loc != pack, "grown back to full size (4x5), it no longer fits the 7x2 backpack and is put out")
	TEST_ASSERT_EQUAL(get_turf(micro), get_turf(pack), "where the backpack is")
	TEST_ASSERT_NULL(cell_placement(H, pack), "with no place left in the backpack")

/// A disposal bin takes people (4x5 each) in its 8x6 grid: two fit, a third does not.
/datum/unit_test/cell_grid_disposal_person/Run()
	var/turf/T = containment_floor()
	var/obj/machinery/disposal/bin = allocate(/obj/machinery/disposal, get_step(T, EAST))
	var/mob/living/carbon/human/person = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT_NOTNULL(cell_grid_of(bin), "a disposal bin declares a cell grid")
	TEST_ASSERT(move_into(bin, CONTAINER_SLOT_DISPOSAL, person), "a person goes into the bin")
	TEST_ASSERT(cell_placement(person, bin), "and takes a place in its grid")
	var/obj/item/fixture_cell_test/trash = allocate(/obj/item/fixture_cell_test, T)
	TEST_ASSERT(move_into(bin, CONTAINER_SLOT_DISPOSAL, trash), "trash goes in beside them")
	var/mob/living/carbon/human/second = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(move_into(bin, CONTAINER_SLOT_DISPOSAL, second), "a second person fits beside the first")
	var/mob/living/carbon/human/third = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(!move_into(bin, CONTAINER_SLOT_DISPOSAL, third), "a third has no room left")
	TEST_ASSERT_NULL(cell_placement(third, bin), "and no place")

/// A magazine's grid is one cell a round, ten to a row, and its stored_ammo stays the count: a round taken out by the magazine's own path is gone from
/// the grid as well.
/datum/unit_test/cell_grid_magazine/Run()
	var/turf/T = containment_floor()
	var/obj/item/ammo_magazine/M = allocate(/obj/item/ammo_magazine, T)
	var/datum/capability/lib/cell_grid/G = cell_grid_of(M)
	TEST_ASSERT_NOTNULL(G, "a magazine declares a cell grid")
	TEST_ASSERT_EQUAL(G.width(M) * G.height(M) >= M.max_ammo, TRUE, "its grid has a cell for every round it can hold ([G.width(M)]x[G.height(M)] for [M.max_ammo])")
	TEST_ASSERT(G.width(M) <= 10, "ten to a row")
	TEST_ASSERT_EQUAL(length(G.things_in(M)), length(M.stored_ammo), "the grid shows exactly the rounds stored_ammo holds")
	G.settle(M)
	for(var/obj/item/ammo_casing/C as anything in M.stored_ammo)
		TEST_ASSERT(cell_placement(C, M), "[C] has a cell")

/// A tool step is a requirement on the grid's take and put: the suit cooler's cell comes out through the grid only with the cover open.
/datum/unit_test/cell_grid_access_step/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/suit_cooling_unit/U = allocate(/obj/item/suit_cooling_unit, T)
	if(!U.cell)
		TEST_ASSERT(move_into(U, nameof(U.cell), allocate(/obj/item/cell, T)), "the cooler has a cell")
	var/obj/item/cell/C = U.cell
	U.set_cover_open(FALSE)
	TEST_ASSERT(!cell_grid_take(U, C, H), "with the cover shut the grid does not let the cell out")
	TEST_ASSERT_EQUAL(C.loc, U, "the cell stays in")
	U.set_cover_open(TRUE)
	TEST_ASSERT(cell_grid_take(U, C, H), "with the cover open it comes out")
	TEST_ASSERT(C.loc != U, "out of the cooler")
	TEST_ASSERT_NULL(U.cell, "and the cooler's own var no longer holds it")

/datum/unit_test/locker_door_anim/Run()
	var/turf/T = containment_floor()
	var/obj/structure/closet/L = allocate(/obj/structure/closet, T)
	var/datum/decl/closet_appearance/D = L.closet_looks()
	TEST_ASSERT(L.open(), "locker opens")
	TEST_ASSERT(L.is_animating_door && (L.door_obj in L.vis_contents), "swinging door attached")
	var/matrix/start_pose = L.get_door_transform(0)
	var/matrix/mid_pose = L.get_door_transform(D.door_anim_angle / 2)
	TEST_ASSERT(mid_pose.a < start_pose.a && mid_pose.a > 0, "door turns through a partial front pose")
	cancel_after(L, "door_animation")
	L.end_door_animation(FALSE)
	TEST_ASSERT_EQUAL(L.door_obj.icon_state, "door_back", "opened door shows back")
	TEST_ASSERT(!L.is_animating_door, "opening complete")
	TEST_ASSERT(L.close(), "locker closes")
	TEST_ASSERT_EQUAL(L.door_obj.icon_state, "door_front", "closing targets front")
	cancel_after(L, "door_animation")
	L.end_door_animation(TRUE)
	TEST_ASSERT(!L.is_animating_door && !(L.door_obj in L.vis_contents), "closed sprite replaces swinging door")
