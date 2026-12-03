// The cell grid window's polish (code/library/containers/cell_grid.dm, code/content/inventory/cell_grid_input.dm): a double click toggles a holder's
// window, the placement preview agrees with where the thing actually goes, and every stored thing is framed by its footprint. Fixtures:
// dq_cell_grid_tests.dm (dq_cell_box(), dq_cell_item()) and dq_input_one_path_tests.dm (the actor that records the default click handling).

/datum/unit_test/proc/dq_grid_cell_at(datum/cell_grid_view/V, x, y)
	for(var/atom/movable/screen/grid_cell/C as anything in V?.cells)
		if(C.cell_x == x && C.cell_y == y)
			return C
	return null

/// A double click on a machine whose grid is open closes it, through BYOND's own callbacks on the kernel test clock, and the click held for the
/// double click is dropped, not run as a single click.
/datum/unit_test/dq_cell_grid_double_click_toggles/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/dq_one_path_actor/user = allocate(/mob/living/carbon/human/dq_one_path_actor, T)
	var/obj/machinery/chem_hot_plate/plate = allocate(/obj/machinery/chem_hot_plate, get_step(T, EAST))
	var/cancelled = SSinput.held_cancelled

	with_actor(user, plate, "Click", plate.loc, "mapwindow.map", "left=1")
	with_actor(user, plate, "DblClick", plate.loc, "mapwindow.map", "left=1")
	TEST_ASSERT_NOTNULL(cell_grid_view_of(plate, user), "a double click opens the plate's grid")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)

	with_actor(user, plate, "Click", plate.loc, "mapwindow.map", "left=1")
	with_actor(user, plate, "DblClick", plate.loc, "mapwindow.map", "left=1")
	TEST_ASSERT_NULL(cell_grid_view_of(plate, user), "a second double click closes it")
	TEST_ASSERT(user.s_active != plate, "and the viewer is no longer looking into it")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(SSinput.held_cancelled - cancelled, 2, "both double clicks dropped the click held for them")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "nothing is left waiting")
	var/singles = 0
	for(var/list/row as anything in user.path_seen)
		if(row[1] == "default_click")
			singles++
	TEST_ASSERT_EQUAL(singles, 0, "no single click ran")

	// A carried storage toggles the same way (its own double click entry).
	var/obj/item/storage/box/B = dq_cell_box(T, 2, 2)
	user.put_in_active_hand(B)
	with_actor(user, B, "Click", null, "mapwindow.map", "left=1")
	with_actor(user, B, "DblClick", null, "mapwindow.map", "left=1")
	TEST_ASSERT_NOTNULL(cell_grid_view_of(B, user), "a double click opens a carried box")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	with_actor(user, B, "Click", null, "mapwindow.map", "left=1")
	with_actor(user, B, "DblClick", null, "mapwindow.map", "left=1")
	TEST_ASSERT_NULL(cell_grid_view_of(B, user), "and a second one closes it")
	TEST_ASSERT_EQUAL(B.loc, user, "the box stays in the hand")
	input_force_room(null)
	test_driver_end()

/// The preview of a held thing over a cell says what putting it there does: green where it goes in, red where it is refused, turned where only that fits.
/datum/unit_test/dq_cell_grid_preview_matches_placement/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 2, 2)
	var/obj/item/blocker = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, blocker, 1, 2, null), "a small item takes the bottom left cell")
	TEST_ASSERT(cell_grid_show(B, H), "the box's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)

	var/obj/item/long = dq_cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(long)
	// Off the grid either way: refused.
	var/atom/movable/screen/grid_cell/corner = dq_grid_cell_at(V, 2, 2)
	input_dispatch(corner, H, INPUT_HOVER, null, null, TRUE)
	TEST_ASSERT_NOTNULL(V.preview?.screen_loc, "hovering a cell with a thing in hand shows a preview")
	TEST_ASSERT(!V.preview_fits, "a 1x2 item at the bottom right of a 2x2 grid is shown refused")
	TEST_ASSERT(!V.preview.preview_fits, "and drawn red")
	TEST_ASSERT_EQUAL(V.preview_thing, long, "of the held item")
	TEST_ASSERT(!cell_grid_place(B, long, 2, 2, H), "and putting it there is refused")
	TEST_ASSERT_EQUAL(long.loc, H, "it stays in the hand")

	// Upright it is blocked, turned it fits: shown turned, and it goes in turned.
	var/atom/movable/screen/grid_cell/top_left = dq_grid_cell_at(V, 1, 1)
	input_dispatch(top_left, H, INPUT_HOVER, null, null, TRUE)
	input_dispatch(corner, H, INPUT_HOVER, null, null, FALSE)
	TEST_ASSERT_EQUAL(V.hovered, top_left, "an exit from the cell left before does not take the new hover away")
	TEST_ASSERT(V.preview_fits, "at the top left it fits")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(1, 1, TRUE), "lying across, the only way it fits")
	TEST_ASSERT_EQUAL("[V.preview.preview_w]x[V.preview.preview_h]", "2x1", "the preview covers the turned footprint")
	TEST_ASSERT(cell_grid_place(B, long, 1, 1, H), "putting it there succeeds")
	TEST_ASSERT_EQUAL(cell_placement(long, B), CELL_MAKE(1, 1, TRUE), "where the preview showed it")
	TEST_ASSERT_NULL(V.preview.screen_loc, "the hand is empty now: the preview is gone")

	// Leaving the grid clears it.
	var/obj/item/small = dq_cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(small)
	input_dispatch(corner, H, INPUT_HOVER, null, null, TRUE)
	TEST_ASSERT(V.preview_fits, "a small item fits the last free cell")
	input_dispatch(corner, H, INPUT_HOVER, null, null, FALSE)
	TEST_ASSERT_NULL(V.preview.screen_loc, "the mouse leaving the grid clears the preview")
	TEST_ASSERT_NULL(V.hovered, "and no cell is hovered")

	// Emptying the hand some other way clears it too.
	input_dispatch(corner, H, INPUT_HOVER, null, null, TRUE)
	TEST_ASSERT_NOTNULL(V.preview.screen_loc, "shown again on the cell")
	H.drop_item()
	for(var/i in 1 to 10)
		hooks_drain_changes()
	TEST_ASSERT_NULL(V.preview.screen_loc, "dropping what was held clears the preview")
	cell_grid_close(B, H)

/// Dragging a piece shows where it would land, turned when the drag is turned (R or a right click), and the drop agrees; the preview goes with the drag.
/datum/unit_test/dq_cell_grid_preview_while_dragging/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 3, 3)
	var/obj/item/stick = dq_cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(B.insert_item(stick), "a 1x2 item goes in")
	var/obj/item/blocker = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, blocker, 3, 3, null), "a small item takes the bottom right cell")
	B.open(H)
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	var/atom/movable/screen/grid_piece/P
	for(var/atom/movable/screen/grid_piece/piece as anything in V.pieces)
		if(piece.thing == stick)
			P = piece
	TEST_ASSERT_NOTNULL(P, "the stick has a piece")

	input_dispatch(P, H, INPUT_DRAG_OVER, null, dq_grid_cell_at(V, 2, 1))
	TEST_ASSERT(V.preview_fits, "dragged over a free cell it fits")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(2, 1, FALSE), "standing up, as it lies")
	TEST_ASSERT(cell_grid_turn_dragged(H), "R turns the drag")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(2, 1, TRUE), "the preview turns with it")
	input_dispatch(P, H, INPUT_DRAG_OVER, null, dq_grid_cell_at(V, 2, 3))
	TEST_ASSERT(!V.preview_fits, "over a cell where neither way fits (the blocker, the bottom edge) it is refused")
	input_dispatch(P, H, INPUT_DRAG_OVER, null, dq_grid_cell_at(V, 2, 1))
	input_dispatch(P, H, INPUT_DRAG_ONTO, null, dq_grid_cell_at(V, 2, 1))
	TEST_ASSERT_EQUAL(cell_placement(stick, B), CELL_MAKE(2, 1, TRUE), "dropped, it lies where the preview showed it")
	TEST_ASSERT_NULL(V.preview?.screen_loc, "and the drag's preview is gone")

	// A drag let go off the grid clears the preview as well.
	input_dispatch(P, H, INPUT_DRAG_OVER, null, dq_grid_cell_at(V, 1, 2))
	TEST_ASSERT_NOTNULL(V.preview.screen_loc, "dragging again shows it")
	cell_grid_drag_ended(H)
	TEST_ASSERT_NULL(V.preview.screen_loc, "letting go elsewhere clears it")
	B.close(H)

/// Every stored thing is framed by its footprint as it lies, and the frame's images are shared by every footprint of a size.
/datum/unit_test/dq_cell_grid_item_outline/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 3, 3)
	var/obj/item/small = dq_cell_item(T, ITEMSIZE_SMALL)
	var/obj/item/upright = dq_cell_item(T, ITEMSIZE_NORMAL)
	var/obj/item/across = dq_cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(cell_grid_place(B, small, 1, 1, null), "a small item goes in")
	TEST_ASSERT(cell_grid_place(B, upright, 2, 1, null), "a 1x2 item goes in upright")
	TEST_ASSERT(cell_grid_place(B, across, 1, 3, null, TRUE), "a 1x2 item goes in lying across")
	TEST_ASSERT(cell_grid_show(B, H), "the box's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	TEST_ASSERT_EQUAL(length(V.pieces), 3, "one piece per stored item")
	for(var/atom/movable/screen/grid_piece/P as anything in V.pieces)
		var/list/ext = cell_extent(P.thing, cell_placement(P.thing, B))
		TEST_ASSERT_EQUAL("[P.outline_w]x[P.outline_h]", "[ext[1]]x[ext[2]]", "[P.thing] is framed by its [ext[1]]x[ext[2]] footprint")
	TEST_ASSERT(cell_grid_rect_image(CELL_GRID_RECT_TOP, 1, 2) == cell_grid_rect_image(CELL_GRID_RECT_TOP, 1, 2), "one shared frame image per footprint size")
	TEST_ASSERT(cell_grid_rect_image(CELL_GRID_RECT_TOP, 1, 2) != cell_grid_rect_image(CELL_GRID_RECT_TOP, 2, 1), "a different size has its own")
	cell_grid_close(B, H)
