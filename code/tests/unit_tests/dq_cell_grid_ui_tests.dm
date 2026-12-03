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

/// The preview of a held thing over a cell says what putting it there does: green where it goes in, red where it is refused, lying the way the thing
/// lies (shifted inside the grid at an edge, never turned by itself).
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
	// The bottom right cell: upright it would hang off the bottom, so it is shown one row up, upright, where it goes.
	var/atom/movable/screen/grid_cell/corner = dq_grid_cell_at(V, 2, 2)
	input_dispatch(corner, H, INPUT_HOVER, null, null, TRUE)
	TEST_ASSERT_NOTNULL(V.preview?.screen_loc, "hovering a cell with a thing in hand shows a preview")
	TEST_ASSERT(V.preview_fits, "a 1x2 item over the bottom right of a 2x2 grid fits, shifted up")
	TEST_ASSERT_EQUAL(V.preview_cell, CELL_MAKE(2, 1, FALSE), "upright in the right column, not turned")
	TEST_ASSERT_EQUAL("[V.preview.preview_w]x[V.preview.preview_h]", "1x2", "the preview covers the upright footprint")
	TEST_ASSERT_EQUAL(V.preview_thing, long, "of the held item")

	// The top left: upright it is blocked; it is shown refused there, not turned into the free top row.
	var/atom/movable/screen/grid_cell/top_left = dq_grid_cell_at(V, 1, 1)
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
/datum/unit_test/dq_cell_grid_window_screen_objects/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 2, 2)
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
/datum/unit_test/dq_cell_grid_turn_held_before_placing/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/B = dq_cell_box(T, 3, 2)
	var/obj/item/blocker = dq_cell_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(cell_grid_place(B, blocker, 1, 2, null), "a small item takes the bottom left cell")
	TEST_ASSERT(cell_grid_show(B, H), "the box's grid opens")
	var/datum/cell_grid_view/V = cell_grid_view_of(B, H)
	var/obj/item/long = dq_cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(long)
	var/atom/movable/screen/grid_cell/top_left = dq_grid_cell_at(V, 1, 1)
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
	var/obj/item/other = dq_cell_item(T, ITEMSIZE_NORMAL)
	H.put_in_active_hand(other)
	input_dispatch(top_left, H, INPUT_HOVER, null, null, FALSE)
	TEST_ASSERT(!cell_grid_turn_held(H), "with the mouse off the grid, R turns nothing")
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

/// A real client sends one double click as Click, DblClick, Click (the release of the second press arrives after the DblClick). With a thing in hand,
/// a double click on a holder only opens its grid: neither the held first click nor that trailing click puts the thing in. Each case is the atom the
/// click actually lands on: a box on the floor, a worn backpack's HUD slot (where the bag shows no pixels), a box in the other hand, and a machine.
/// A single click afterwards still runs as a click, so the holds do not swallow ordinary clicks.
/datum/unit_test/dq_cell_grid_double_click_with_held_item/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/held = dq_cell_item(T, ITEMSIZE_SMALL)
	H.put_in_active_hand(held)
	// No click of a double click may run as a single click (that is what put the held item in): none is released, every trailing one is dropped.
	var/released = SSinput.held_released
	var/tails = SSinput.double_tails_dropped

	// A box on the floor beside the person.
	var/obj/item/storage/box/floor_box = dq_cell_box(get_step(T, EAST), 2, 2)
	dq_real_double_click(H, floor_box, floor_box.loc)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(floor_box, H), "a double click opens a box on the floor in reach")
	TEST_ASSERT_EQUAL(held.loc, H, "and the held item stays in the hand")
	dq_real_double_click(H, floor_box, floor_box.loc)
	TEST_ASSERT_NULL(cell_grid_view_of(floor_box, H), "a second double click closes it")
	TEST_ASSERT_EQUAL(held.loc, H, "still not putting the item in")
	var/obj/item/storage/box/far_box = dq_cell_box(locate(T.x + 4, T.y, T.z), 2, 2)
	dq_real_double_click(H, far_box, far_box.loc)
	TEST_ASSERT_NULL(cell_grid_view_of(far_box, H), "a box out of reach does not open")

	// A worn backpack, double-clicked on its HUD slot: the slot screen object receives the clicks, and stands in for the bag.
	var/obj/item/storage/backpack/pack = allocate(/obj/item/storage/backpack, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(pack, SLOT_ID_BACK, quiet = TRUE), "the backpack is worn")
	var/atom/movable/screen/inventory/slot = new
	slot.name = "back"
	slot.slot_id = SLOT_ID_BACK
	TEST_ASSERT(input_click_waits_for_double(slot, "left=1", H), "a click on the slot of a bag is held for a double click")
	dq_real_double_click(H, slot, null)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(pack, H), "a double click on the back slot opens the worn backpack")
	TEST_ASSERT_EQUAL(held.loc, H, "and the held item stays in the hand")
	dq_real_double_click(H, slot, null)
	TEST_ASSERT_NULL(cell_grid_view_of(pack, H), "and closes it again")
	var/atom/movable/screen/inventory/empty_slot = new
	empty_slot.name = "belt"
	empty_slot.slot_id = SLOT_ID_BELT
	TEST_ASSERT(!input_click_waits_for_double(empty_slot, "left=1", H), "a click on an empty slot is never held")

	// A box in the other hand, clicked itself.
	var/obj/item/storage/box/hand_box = dq_cell_box(T, 2, 2)
	TEST_ASSERT(H.put_in_inactive_hand(hand_box), "a box goes in the other hand")
	dq_real_double_click(H, hand_box, null)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(hand_box, H), "a double click opens a box in the other hand")
	TEST_ASSERT_EQUAL(held.loc, H, "and the held item stays in the hand")
	dq_real_double_click(H, hand_box, null)
	TEST_ASSERT_NULL(cell_grid_view_of(hand_box, H), "and closes it")

	// A machine, with something it takes in hand.
	var/obj/machinery/chem_hot_plate/plate = allocate(/obj/machinery/chem_hot_plate, get_step(T, WEST))
	var/obj/item/reagent_containers/glass/beaker/beaker = allocate(/obj/item/reagent_containers/glass/beaker, T)
	H.drop_item()
	H.put_in_active_hand(beaker)
	dq_real_double_click(H, plate, plate.loc)
	TEST_ASSERT_NOTNULL(cell_grid_view_of(plate, H), "a double click opens the plate's grid")
	TEST_ASSERT_EQUAL(beaker.loc, H, "and the beaker stays in the hand")
	TEST_ASSERT_NULL(plate.held_container, "the plate holds nothing")
	dq_real_double_click(H, plate, plate.loc)
	TEST_ASSERT_NULL(cell_grid_view_of(plate, H), "and a second one closes it")

	TEST_ASSERT_EQUAL(SSinput.held_released - released, 0, "no click of any of those double clicks ran as a single click")
	TEST_ASSERT_EQUAL(SSinput.double_tails_dropped - tails, 9, "the trailing Click of each of the nine double clicks was dropped")

	// The control: one click is still a click (it waits out the window, then runs as the single click it is).
	with_actor(H, floor_box, "Click", floor_box.loc, "mapwindow.map", "left=1")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(H)), 1, "a single click waits for a double click that may follow")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(SSinput.held_released - released, 1, "then runs as a single click")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(H)), 0, "nothing is left waiting")
	qdel(slot)
	qdel(empty_slot)
	input_force_room(null)
	test_driver_end()

/// One double click as a real client sends it: Click, DblClick, then the second press's release as a Click, then the window passes.
/datum/unit_test/proc/dq_real_double_click(mob/user, atom/target, location)
	with_actor(user, target, "Click", location, "mapwindow.map", "left=1")
	test_time(1)
	with_actor(user, target, "DblClick", location, "mapwindow.map", "left=1")
	with_actor(user, target, "Click", location, "mapwindow.map", "left=1")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
