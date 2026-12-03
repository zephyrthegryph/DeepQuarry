// Storage on slots (roadmap C4, doc/rewrite/containment.md section 8): insert
// and remove through the ledger with room from the cell grid, quick-gather and
// quick-empty, and a window that exists only while someone is looking.

/// An item whose size each test sets.
/obj/item/dq_storage_test
	name = "storage test item"
	icon = 'icons/obj/weapons.dmi'
	icon_state = "whetstone"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 1000)

/datum/unit_test/proc/dq_storage_item(turf/T, size)
	var/obj/item/dq_storage_test/I = allocate(/obj/item/dq_storage_test, T)
	I.set_w_class(size)
	return I

// ---- Insert and remove parity ----

/datum/unit_test/dq_storage_limits

/datum/unit_test/dq_storage_limits/Run()
	var/turf/T = dq_containment_floor()
	var/obj/item/storage/box/box = allocate(/obj/item/storage/box, T)
	TEST_ASSERT_EQUAL(box.grid_w * box.grid_h, 8, "a box has eight cells")

	// Size: a box takes pocket-sized things only (its hold constraint).
	var/obj/item/big = dq_storage_item(T, ITEMSIZE_NORMAL)
	var/why = box.insert_refusal(big, null)
	TEST_ASSERT(findtext(why, "too big"), "box refusing a normal item says it's too big, said [why]")
	TEST_ASSERT(!box.insert_item(big), "a refused item doesn't go in")
	TEST_ASSERT_EQUAL(big.loc, T, "a refused item stays put")

	// Room: one cell per small thing, on a grid cut to two cells.
	box.set_grid_w(2)
	box.set_grid_h(1)
	var/obj/item/a = dq_storage_item(T, ITEMSIZE_SMALL)
	var/obj/item/b = dq_storage_item(T, ITEMSIZE_SMALL)
	var/obj/item/c = dq_storage_item(T, ITEMSIZE_TINY)
	TEST_ASSERT(box.insert_item(a), "the first small item goes in")
	TEST_ASSERT(box.insert_item(b), "the second small item goes in")
	TEST_ASSERT_EQUAL(cell_grid_free_cells(box), 0, "two small items take both cells")
	why = box.insert_refusal(c, null)
	TEST_ASSERT(findtext(why, "no room"), "a full box refuses even a tiny item for room, said [why]")

	// Removal frees the space.
	TEST_ASSERT(box.remove_from_storage(a, T), "an item comes out")
	TEST_ASSERT_EQUAL(a.loc, T, "it lands where asked")
	TEST_ASSERT_EQUAL(cell_grid_free_cells(box), 1, "the box got the cell back")
	TEST_ASSERT(box.insert_item(c), "the tiny item fits now")
	TEST_ASSERT(box.remove_from_storage(c), "no destination: out onto the floor")
	TEST_ASSERT_EQUAL(c.loc, get_turf(box), "it lands under the box")

	// Whitelists come from the hold constraint on the slot.
	var/obj/item/storage/wallet/wallet = allocate(/obj/item/storage/wallet, T)
	var/obj/item/tool/wrench/wrench = allocate(/obj/item/tool/wrench, T)
	TEST_ASSERT_EQUAL(wallet.insert_refusal(wrench, null), "it doesn't take that", "wallet refuses a wrench")
	var/obj/item/spacecash/cash = allocate(/obj/item/spacecash, T)
	TEST_ASSERT(wallet.insert_item(cash), "wallet takes cash")

	dq_verify_ledger(box, "box")
	dq_verify_ledger(wallet, "wallet")

/datum/unit_test/dq_storage_nested

/datum/unit_test/dq_storage_nested/Run()
	var/turf/T = dq_containment_floor()
	var/obj/item/storage/backpack/pack = allocate(/obj/item/storage/backpack, T)
	var/obj/item/storage/box/box = allocate(/obj/item/storage/box, T)
	TEST_ASSERT(pack.insert_item(box), "a box goes in a backpack")
	var/before = pack.contents_property(PROP_MASS) || 0
	var/obj/item/I = dq_storage_item(T, ITEMSIZE_SMALL)
	TEST_ASSERT(box.insert_item(I), "an item goes in the box inside the backpack")
	TEST_ASSERT((pack.contents_property(PROP_MASS) || 0) > before, "the backpack's aggregate mass includes the nested item")
	var/why = box.insert_refusal(pack, null)
	TEST_ASSERT(why, "the backpack can't go inside the box it holds")
	var/obj/item/storage/backpack/other = allocate(/obj/item/storage/backpack, T)
	TEST_ASSERT(pack.insert_refusal(other, null), "a backpack refuses another backpack")
	// Straight from one storage into another.
	var/obj/item/storage/box/second = allocate(/obj/item/storage/box, T)
	TEST_ASSERT(second.insert_item(I), "an item moves from one box into another")
	TEST_ASSERT_EQUAL(I.loc, second, "it is in the second box")
	TEST_ASSERT(!(I in box.slot_contents()), "the first box no longer lists it")
	dq_verify_ledger(pack, "backpack")
	dq_verify_ledger(box, "box")
	dq_verify_ledger(second, "second box")

/datum/unit_test/dq_storage_gather_and_empty

/datum/unit_test/dq_storage_gather_and_empty/Run()
	var/turf/T = dq_containment_floor()
	var/turf/pile = get_step(T, EAST)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/box/box = allocate(/obj/item/storage/box, T)
	box.set_grid_w(CELL_GRID_MAX_W)
	box.set_grid_h(4)
	var/list/small = list()
	for(var/i in 1 to 4)
		small += dq_storage_item(pile, ITEMSIZE_SMALL)
	var/obj/item/big = dq_storage_item(pile, ITEMSIZE_NORMAL)

	box.gather_all(pile, user)
	for(var/obj/item/I as anything in small)
		TEST_ASSERT_EQUAL(I.loc, box, "quick-gather took [I]")
	TEST_ASSERT_EQUAL(big.loc, pile, "quick-gather left what doesn't fit")
	TEST_ASSERT_EQUAL(length(box.slot_contents()), 4, "the box lists four things")

	box.drop_contents(user)
	for(var/obj/item/I as anything in small)
		TEST_ASSERT_EQUAL(I.loc, get_turf(box), "quick-empty dropped [I]")
	TEST_ASSERT_EQUAL(length(box.slot_contents()), 0, "the box is empty")

	// From the user's hand, with the user plumbed through.
	var/obj/item/held = dq_storage_item(T, ITEMSIZE_SMALL)
	user.put_in_active_hand(held)
	TEST_ASSERT_EQUAL(held.loc, user, "the item is held")
	TEST_ASSERT(box.insert_item(held, user), "a held item goes in")
	TEST_ASSERT_EQUAL(held.loc, box, "it left the hand")
	TEST_ASSERT(user.get_active_hand() != held, "the hand is empty")
	dq_verify_ledger(box, "box")

// ---- The grid window per viewer ----

/datum/unit_test/dq_storage_hud_per_viewer

/datum/unit_test/dq_storage_hud_per_viewer/Run()
	var/turf/T = dq_containment_floor()
	var/mob/living/carbon/human/first = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/second = allocate(/mob/living/carbon/human, T)
	var/obj/item/storage/backpack/pack = allocate(/obj/item/storage/backpack, T)
	var/obj/item/storage/box/box = allocate(/obj/item/storage/box, T)
	TEST_ASSERT_EQUAL(length(cell_grid_viewers(pack)), 0, "no window before anyone opens the backpack")

	var/obj/item/I = dq_storage_item(T, ITEMSIZE_SMALL)
	pack.insert_item(I)
	pack.open(first)
	var/datum/cell_grid_view/V = cell_grid_view_of(pack, first)
	TEST_ASSERT_NOTNULL(V, "opening makes the window")
	TEST_ASSERT_EQUAL(length(V.cells), pack.grid_w * pack.grid_h, "a cell on screen for every cell of the grid")
	TEST_ASSERT_EQUAL(length(V.pieces), 1, "one piece for the stored item")

	// A change while open lays the window out again.
	var/obj/item/J = dq_storage_item(T, ITEMSIZE_SMALL)
	pack.insert_item(J)
	TEST_ASSERT_EQUAL(length(V.pieces), 2, "an item put in while open gets a piece")
	pack.remove_from_storage(J, T)
	TEST_ASSERT_EQUAL(length(V.pieces), 1, "an item taken out loses its piece")

	// Each viewer has a window of their own.
	pack.open(second)
	var/datum/cell_grid_view/W = cell_grid_view_of(pack, second)
	TEST_ASSERT(W && W != V, "a second viewer gets a window of their own")
	var/list/atoms = V.screen_atoms()
	pack.close(first)
	TEST_ASSERT(QDELETED(V), "closing deletes that viewer's window")
	for(var/atom/movable/A as anything in atoms)
		TEST_ASSERT(QDELETED(A), "screen object [A] was deleted with the window")
	TEST_ASSERT_EQUAL(cell_grid_view_of(pack, second), W, "the other viewer's window stays")
	pack.close(second)
	TEST_ASSERT_EQUAL(length(cell_grid_viewers(pack)), 0, "no window left")

	// Switching storages.
	box.insert_item(dq_storage_item(T, ITEMSIZE_SMALL))
	box.open(first)
	pack.open(first)
	TEST_ASSERT_NULL(cell_grid_view_of(box, first), "opening another storage closes the first")
	TEST_ASSERT_EQUAL(first.s_active, pack, "the viewer is looking into the backpack")

	// Deleting an open storage deletes its window.
	qdel(pack)
	TEST_ASSERT_NULL(first.s_active, "the viewer isn't left looking at a deleted storage")
