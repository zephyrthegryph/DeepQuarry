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
