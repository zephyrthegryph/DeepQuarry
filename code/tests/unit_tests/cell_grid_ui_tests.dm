// The cell grid window's polish (code/library/containers/cell_grid.dm, code/content/inventory/cell_grid_input.dm): a right click toggles a holder's
// window, the placement preview agrees with where the thing actually goes, and every stored thing is framed by its footprint. Fixtures:
// cell_grid_tests.dm (cell_box(), cell_item()) and input_one_path_tests.dm (the actor that records the default click handling).

/datum/unit_test/proc/grid_cell_at(datum/cell_grid_view/V, x as num, y as num) as /atom/movable/screen/grid_cell
	for(var/atom/movable/screen/grid_cell/C as anything in V?.cells)
		if(C.cell_x == x && C.cell_y == y)
			return C
	return null

/// A right click on a machine toggles its grid, and on a carried box too, through BYOND's own callbacks on the kernel test clock. Neither a double
/// click nor an alt-click opens a container, and none of these clicks is ever held for a double click.
/datum/unit_test/cell_grid_right_click_toggles/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/machinery/chem_hot_plate/plate = allocate(/obj/machinery/chem_hot_plate, get_step(T, EAST))
	var/released = SSinput.held_total

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(plate, plate.loc, "mapwindow.map", "right=1"))
	TEST_ASSERT_NOTNULL(cell_grid_view_of(plate, user), "a right click opens the plate's grid at once")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(plate, plate.loc, "mapwindow.map", "right=1"))
	TEST_ASSERT_NULL(cell_grid_view_of(plate, user), "a second right click closes it")
	TEST_ASSERT(cell_grid_top(user) != plate, "and the viewer is no longer looking into it")
	var/menus = 0
	for(var/list/row as anything in user.path_seen)
		if(row[1] == "default_click")
			menus++
	TEST_ASSERT_EQUAL(menus, 0, "the right click was the plate's own: the click router never saw it")

	// A double click and an alt-click open nothing.
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_DblClick), list(plate, plate.loc, "mapwindow.map", "left=1"))
	TEST_ASSERT_NULL(cell_grid_view_of(plate, user), "a double click does not open the plate's grid")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(plate, plate.loc, "mapwindow.map", "left=1;alt=1"))
	TEST_ASSERT_NULL(cell_grid_view_of(plate, user), "nor does an alt-click")
	TEST_ASSERT(!input_click_waits_for_double(plate, "left=1"), "a plain click on the plate is not held for a double click")
	TEST_ASSERT_EQUAL(SSinput.held_total, released, "no click was held")

	// A carried storage toggles the same way.
	var/obj/item/storage/box/B = cell_box(T, 2, 2)
	user.put_in_active_hand(B)
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(B, null, "mapwindow.map", "right=1"))
	TEST_ASSERT_NOTNULL(cell_grid_view_of(B, user), "a right click opens a carried box")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(B, null, "mapwindow.map", "right=1"))
	TEST_ASSERT_NULL(cell_grid_view_of(B, user), "and a second one closes it")
	TEST_ASSERT_EQUAL(B.loc, user, "the box stays in the hand")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(B, null, "mapwindow.map", "left=1"))
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_DblClick), list(B, null, "mapwindow.map", "left=1"))
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_NULL(cell_grid_view_of(B, user), "a double click does not open a box")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(B, null, "mapwindow.map", "left=1;alt=1"))
	TEST_ASSERT_NULL(cell_grid_view_of(B, user), "nor does an alt-click")
	TEST_ASSERT_EQUAL(SSinput.held_total, released, "and nothing was held")
	input_force_room(null)
	test_driver_end()

/// The preview of a held thing over a cell says what putting it there does: green where it goes in, red where it is refused, lying the way the thing
/// lies (shifted inside the grid at an edge, never turned by itself).
/datum/unit_test/cell_grid_preview_matches_placement/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 2, 2)
	var/obj/item/blocker = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, blocker, 1, 2, null), "a small item takes the bottom left cell")
	TEST_ASSERT(cell_grid_show(B, H), "the box's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)

	var/obj/item/long = cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(long)
	// The bottom right cell: upright it would hang off the bottom, so it is shown one row up, upright, where it goes.
	var/atom/movable/screen/grid_cell/corner = grid_cell_at(V, 2, 2)
	input_dispatch(corner, H, INPUT_HOVER, null, null, TRUE)
	TEST_ASSERT_NOTNULL(V.preview?.screen_loc, "hovering a cell with a thing in hand shows a preview")
	TEST_ASSERT(V.preview_fits, "a 1x2 item over the bottom right of a 2x2 grid fits, shifted up")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(2, 1, FALSE), "upright in the right column, not turned")
	TEST_ASSERT_EQUAL("[V.preview.preview_w]x[V.preview.preview_h]", "1x2", "the preview covers the upright footprint")
	TEST_ASSERT_EQUAL(V.preview_thing, long, "of the held item")

	// The top left: upright it is blocked; it is shown refused there, not turned into the free top row.
	var/atom/movable/screen/grid_cell/top_left = grid_cell_at(V, 1, 1)
	input_dispatch(top_left, H, INPUT_HOVER, null, null, TRUE)
	input_dispatch(corner, H, INPUT_HOVER, null, null, FALSE)
	TEST_ASSERT_EQUAL(V.hovered, top_left, "an exit from the cell left before does not take the new hover away")
	TEST_ASSERT(!V.preview_fits, "upright over the blocker it is refused")
	TEST_ASSERT(!V.preview.preview_fits, "and drawn red")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(1, 1, FALSE), "at the cell, upright")
	TEST_ASSERT(!cell_grid_place(B, long, 1, 1, H), "and putting it there is refused")
	TEST_ASSERT_EQUAL(long.loc, H, "it stays in the hand")

	// Leaving the grid clears it.
	input_dispatch(top_left, H, INPUT_HOVER, null, null, FALSE)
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

/// The window's screen objects all go on the viewer's screen the first time it is laid out: the preview and the close button are made with the window,
/// before its first layout, and a difference against what it had before never put them there (no preview was ever seen in a client).
/datum/unit_test/cell_grid_window_screen_objects/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 2, 2)
	TEST_ASSERT(cell_grid_show(B, H), "the box's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	var/list/atoms = V.screen_atoms()
	var/list/first = V.screen_additions(atoms, atoms)
	TEST_ASSERT(V.preview in first, "the first layout puts the preview on the screen")
	TEST_ASSERT(V.closer in first, "and the close button")
	TEST_ASSERT_EQUAL(length(first), length(atoms), "and every cell")
	V.on_screen = TRUE
	TEST_ASSERT_EQUAL(length(V.screen_additions(atoms, atoms)), 0, "once on the screen, a layout adds only what is new")
	V.on_screen = FALSE
	cell_grid_close(B, H)

/// With a thing in hand over an open grid, a right click on a cell (or on a piece) or R turns the thing without putting it in: the preview shows the
/// turned footprint, and only the left click puts it in, the way it was turned.
/datum/unit_test/cell_grid_turn_held_before_placing/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 3, 2)
	var/obj/item/blocker = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, blocker, 1, 2, null), "a small item takes the bottom left cell")
	TEST_ASSERT(cell_grid_show(B, H), "the box's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	var/obj/item/long = cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(long)
	var/atom/movable/screen/grid_cell/top_left = grid_cell_at(V, 1, 1)
	input_dispatch(top_left, H, INPUT_HOVER, null, null, TRUE)
	TEST_ASSERT(!V.preview_fits, "upright over the blocker it is refused")

	// A right click turns it, and does not put it in.
	input_dispatch(top_left, H, INPUT_CLICK_ON, "right=1;icon-x=16;icon-y=16")
	TEST_ASSERT_EQUAL(long.loc, H, "a right click does not put the held thing in")
	TEST_ASSERT_EQUAL(V.held_turned_for, long, "it turns the held thing")
	TEST_ASSERT(V.preview_fits, "lying across it fits the top row")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(1, 1, TRUE), "the preview lies across")
	TEST_ASSERT_EQUAL("[V.preview.preview_w]x[V.preview.preview_h]", "2x1", "over the turned footprint")
	// R turns it back, and again, while the mouse is over the grid.
	TEST_ASSERT(cell_grid_turn_held(H), "R over the grid turns the held thing")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(1, 1, FALSE), "upright again")
	TEST_ASSERT(cell_grid_turn_held(H), "and R again")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(1, 1, TRUE), "lying across again")

	// A right click on a piece with the thing in hand turns it too, and never puts it in.
	var/atom/movable/screen/grid_piece/P = V.pieces[1]
	input_dispatch(P, H, INPUT_CLICK_ON, "right=1;icon-x=16;icon-y=16")
	TEST_ASSERT_EQUAL(long.loc, H, "a right click on a stored thing does not put the held thing in either")
	TEST_ASSERT_NULL(V.held_turned_for, "it turned the held thing back")
	input_dispatch(P, H, INPUT_CLICK_ON, "right=1;icon-x=16;icon-y=16")
	TEST_ASSERT_EQUAL(V.held_turned_for, long, "and across again")

	// The left click puts it in, the way it was turned.
	input_dispatch(top_left, H, INPUT_CLICK_ON, "left=1;icon-x=16;icon-y=16")
	TEST_ASSERT_EQUAL(long.loc, B, "the left click puts it in")
	TEST_ASSERT_EQUAL(cell_placement(long, B), CELL_MAKE(1, 1, TRUE), "lying across, where the preview showed it")
	TEST_ASSERT_NULL(V.held_turned_for, "the turn is spent")

	// Off the grid, R is the key's own again.
	var/obj/item/other = cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(other)
	input_dispatch(top_left, H, INPUT_HOVER, null, null, FALSE)
	TEST_ASSERT(!cell_grid_turn_held(H), "with the mouse off the grid, R turns nothing")
	cell_grid_close(B, H)

/// Dragging a piece shows where it would land, turned when the drag is turned (R or a right click), and the drop agrees; the preview goes with the drag.
/datum/unit_test/cell_grid_preview_while_dragging/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 3, 3)
	var/obj/item/stick = cell_item(T, ITEMSIZE_NORMAL)
	TEST_ASSERT(B.insert_item(stick), "a 1x2 item goes in")
	var/obj/item/blocker = cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, blocker, 3, 3, null), "a small item takes the bottom right cell")
	B.open(H)
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	var/atom/movable/screen/grid_piece/P
	for(var/atom/movable/screen/grid_piece/piece as anything in V.pieces)
		if(piece.thing == stick)
			P = piece
	TEST_ASSERT_NOTNULL(P, "the stick has a piece")

	input_dispatch(P, H, INPUT_DRAG_OVER, null, grid_cell_at(V, 2, 1))
	TEST_ASSERT(V.preview_fits, "dragged over a free cell it fits")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(2, 1, FALSE), "standing up, as it lies")
	TEST_ASSERT(cell_grid_turn_dragged(H), "R turns the drag")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(2, 1, TRUE), "the preview turns with it")
	input_dispatch(P, H, INPUT_DRAG_OVER, null, grid_cell_at(V, 2, 3))
	TEST_ASSERT(!V.preview_fits, "over a cell where neither way fits (the blocker, the bottom edge) it is refused")
	input_dispatch(P, H, INPUT_DRAG_OVER, null, grid_cell_at(V, 2, 1))
	input_dispatch(P, H, INPUT_DRAG_ONTO, null, grid_cell_at(V, 2, 1))
	TEST_ASSERT_EQUAL(cell_placement(stick, B), CELL_MAKE(2, 1, TRUE), "dropped, it lies where the preview showed it")
	TEST_ASSERT_NULL(V.preview?.screen_loc, "and the drag's preview is gone")

	// A drag let go off the grid clears the preview as well.
	input_dispatch(P, H, INPUT_DRAG_OVER, null, grid_cell_at(V, 1, 2))
	TEST_ASSERT_NOTNULL(V.preview.screen_loc, "dragging again shows it")
	cell_grid_drag_ended(H)
	TEST_ASSERT_NULL(V.preview.screen_loc, "letting go elsewhere clears it")
	B.close(H)

/// Every stored thing is framed by its footprint as it lies, and the frame's images are shared by every footprint of a size.
/datum/unit_test/cell_grid_item_outline/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = cell_box(T, 3, 3)
	var/obj/item/small = cell_item(T, ITEMSIZE_SMALL)
	var/obj/item/upright = cell_item(T, ITEMSIZE_NORMAL)
	var/obj/item/across = cell_item(T, ITEMSIZE_NORMAL)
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

/// With a thing in hand, a right click on a holder only opens its grid, and a single click puts the thing in at once (no click is held). Each case is
/// the atom the click actually lands on: a box on the floor, a worn backpack's HUD slot (where the bag shows no pixels), a box in the other hand, a
/// machine, and a box shown inside another holder's open grid.
/datum/unit_test/cell_grid_right_click_with_held_item/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/held = cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(held)
	var/held_before = SSinput.held_total

	// A box on the floor beside the person.
	var/obj/item/storage/box/floor_box = cell_box(get_step(T, EAST), 2, 2)
	right_click(H, floor_box, floor_box.loc)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(floor_box, H), "a right click opens a box on the floor in reach")
	TEST_ASSERT_EQUAL(held.loc, H, "and the held item stays in the hand")
	right_click(H, floor_box, floor_box.loc)
	TEST_ASSERT_NULL(cell_grid_view_of(floor_box, H), "a second right click closes it")
	TEST_ASSERT_EQUAL(held.loc, H, "still not putting the item in")
	var/obj/item/storage/box/far_box = cell_box(locate(T.x + 4, T.y, T.z), 2, 2)
	right_click(H, far_box, far_box.loc)
	TEST_ASSERT_NULL(cell_grid_view_of(far_box, H), "a box out of reach does not open")

	// A worn backpack, right-clicked on its HUD slot: the slot screen object receives the click, and stands in for the bag.
	var/obj/item/storage/backpack/pack = allocate(/obj/item/storage/backpack, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(pack, SLOT_ID_BACK, quiet = TRUE), "the backpack is worn")
	var/atom/movable/screen/inventory/slot = new
	slot.name = "back"
	slot.slot_id = SLOT_ID_BACK
	TEST_ASSERT(!input_click_waits_for_double(slot, "left=1", H), "a click on the slot of a bag is not held")
	right_click(H, slot, null)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(pack, H), "a right click on the back slot opens the worn backpack")
	TEST_ASSERT_EQUAL(held.loc, H, "and the held item stays in the hand")
	right_click(H, slot, null)
	TEST_ASSERT_NULL(cell_grid_view_of(pack, H), "and closes it again")

	// A box in the other hand, clicked itself.
	var/obj/item/storage/box/hand_box = cell_box(T, 2, 2)
	TEST_ASSERT(H.put_in_inactive_hand(hand_box), "a box goes in the other hand")
	right_click(H, hand_box, null)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(hand_box, H), "a right click opens a box in the other hand")
	TEST_ASSERT_EQUAL(held.loc, H, "and the held item stays in the hand")
	right_click(H, hand_box, null)
	TEST_ASSERT_NULL(cell_grid_view_of(hand_box, H), "and closes it")

	// A machine, with something it takes in hand.
	var/obj/machinery/chem_hot_plate/plate = allocate(/obj/machinery/chem_hot_plate, get_step(T, WEST))
	var/obj/item/reagent_containers/glass/beaker/beaker = allocate(/obj/item/reagent_containers/glass/beaker, T)
	H.drop_item()
	H.put_in_active_hand(beaker)
	right_click(H, plate, plate.loc)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(plate, H), "a right click opens the plate's grid")
	TEST_ASSERT_EQUAL(beaker.loc, H, "and the beaker stays in the hand")
	TEST_ASSERT_NULL(plate.held_container, "the plate holds nothing")
	right_click(H, plate, plate.loc)
	TEST_ASSERT_NULL(cell_grid_view_of(plate, H), "and a second one closes it")
	TEST_ASSERT_EQUAL(SSinput.held_total, held_before, "no click was held")

	// Right click over a cell of an open grid, holding a thing: it turns the thing, it does not close the grid.
	var/obj/item/storage/box/open_box = cell_box(T, 3, 3)
	H.drop_item()
	var/obj/item/turnable = cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(turnable)
	cell_grid_show(open_box, H)
	var/datum/cell_grid_view/V = cell_grid_view_of(open_box, H)
	TEST_ASSERT_NOTNULL(V, "the box's grid is open")
	var/atom/movable/screen/grid_cell/cell = grid_cell_at(V, 1, 1)
	var/rot_before = V.held_rotation()
	with_actor(H, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(cell, null, "mapwindow.map", "right=1;icon-x=16;icon-y=16"))
	TEST_ASSERT_NOTNULL(cell_grid_view_of(open_box, H), "a right click over a cell with a thing in hand leaves the grid open")
	TEST_ASSERT(V.held_rotation() != rot_before, "and turns the thing")
	TEST_ASSERT_EQUAL(turnable.loc, H, "without putting it in")
	cell_grid_close(open_box, H)

	// A single click on a bag with a thing in hand puts it in at once.
	var/obj/item/storage/box/put_box = cell_box(get_step(T, NORTH), 3, 3)
	with_actor(H, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(put_box, put_box.loc, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(turnable.loc, put_box, "a single click puts the held thing in with no time passing")
	TEST_ASSERT_EQUAL(SSinput.held_total, held_before, "and was not held")
	qdel(slot)
	input_force_room(null)
	test_driver_end()

/// One right click as a client sends it (the click itself; nothing follows it).
/datum/unit_test/proc/right_click(mob/user, atom/target, location /*: /atom|text */) as null
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(target, location, "mapwindow.map", "right=1"))
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)

/datum/unit_test/cell_grid_multiple_windows/Run()
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/bag = cell_box(T, 2, 2)
	bag.forceMove(H)
	var/obj/item/storage/box/nearby = cell_box(get_step(T, EAST), 2, 2)
	var/obj/item/storage/box/far_box = cell_box(locate(T.x + 4, T.y, T.z), 2, 2)
	TEST_ASSERT(cell_grid_show(bag, H), "open the carried bag")
	TEST_ASSERT(cell_grid_show(nearby, H), "open a second grid in reach")
	TEST_ASSERT(!cell_grid_show(far_box, H), "direct show cannot open a remote grid")
	TEST_ASSERT_EQUAL(length(H.mob_misc.open_grids), 2, "opening a second grid keeps the first")
	var/datum/cell_grid_view/V = cell_grid_view_of(nearby, H)
	var/old_x = V.origin_x
	nearby.forceMove(T)
	TEST_ASSERT_EQUAL(V.origin_x, old_x - 1, "the window follows the holder onto the viewer tile")
	TEST_ASSERT_EQUAL(H.escape_pressed(), ESCAPE_CANCELLED, "Escape consumes the latest grid")
	TEST_ASSERT_NULL(cell_grid_view_of(nearby, H), "Escape closes the world window")
	TEST_ASSERT_EQUAL(cell_grid_top(H), bag, "the older bag is still open")
	cell_grid_show(nearby, H)
	nearby.forceMove(get_turf(far_box))
	TEST_ASSERT_NULL(cell_grid_view_of(nearby, H), "a holder moving out of reach closes its own window")
	TEST_ASSERT_EQUAL(H.escape_pressed(), ESCAPE_CANCELLED, "Escape closes the carried window")
	TEST_ASSERT_NULL(cell_grid_top(H), "there are no open windows")
