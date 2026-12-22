// Containment ledger and slots (roadmap C1, doc/rewrite/containment.md §2-3):
// a conservation fuzz over every migrated holder type, drop policies, slot
// acceptance, capacity, transactions, entry ids and aggregates.

// ---- Fixtures ----

/obj/item/fixture_containment_test
	name = "containment test item"
	icon = 'icons/obj/weapons.dmi'
	icon_state = "whetstone"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 1000)

/obj/item/fixture_containment_test/glass
	w_class = ITEMSIZE_NORMAL
	MATERIAL_BULK(MAT_GLASS, 500)

/obj/item/fixture_containment_test/wood
	w_class = ITEMSIZE_TINY
	MATERIAL_BULK(MAT_WOOD, 2000)

CAPABILITIES(/obj/item/fixture_containment_test/wood)
	configure(item_combat(sharp = TRUE))

/obj/item/fixture_containment_test/anchored
	anchored = TRUE

/// A two-slot holder: a sharp-only "main" slot of three things that spills, and
/// a "pocket" that transfers into whatever holds the box.
/obj/item/fixture_containment_box
	name = "containment test box"
	w_class = ITEMSIZE_NORMAL

/datum/relation_definition/slot/test_main
	holder = /obj/item/fixture_containment_box
	slot_id = "main"
	capacity_model = SLOT_CAPACITY_COUNT
	capacity = 3
	drop_policy = SLOT_DROP_SPILL

/datum/relation_definition/slot/test_pocket
	holder = /obj/item/fixture_containment_box
	slot_id = "pocket"
	drop_policy = SLOT_DROP_TRANSFER
	is_default = TRUE

/datum/relation_definition/slot/test_main/accepts_requirements()
	return req_tag(TAG_SHARP, because = "must be sharp")

/// Blocks moves through the pre signals and records what the ledger reported.
/datum/containment_listener
	var/block_insert = FALSE
	var/block_remove = FALSE
	var/list/events

/datum/containment_listener/proc/watch(atom/holder) as null
	observe(holder, /datum/act/insert, src, needs(req(PROC_REF(blocks_insert))))
	observe(holder, /datum/act/remove, src, needs(req(PROC_REF(blocks_remove))))
	observe(holder, /datum/notice/slot_inserted, src, then(PROC_REF(on_inserted)))
	observe(holder, /datum/notice/slot_removed, src, then(PROC_REF(on_removed)))

/datum/containment_listener/proc/blocks_insert(datum/act/op/A) as text
	return block_insert ? "it won't go in" : null

/datum/containment_listener/proc/blocks_remove(datum/act/op/A) as text
	return block_remove ? "it won't come out" : null

/datum/containment_listener/proc/on_inserted(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/slot_inserted/event = N
	LAZYADD(events, "in:[event.slot_id]")

/datum/containment_listener/proc/on_removed(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/slot_removed/event = N
	LAZYADD(events, "out:[event.slot_id]")

/// An open floor turf with open floor to its east (the test map has no
/// run_loc landmarks).
/datum/unit_test/proc/containment_floor() as /turf/simulated/floor
	// Earlier tests leave litter; a closet made closed takes in whatever lies on
	// its turf, so look for a clean pair every time.
	// The first pass keeps to rooms the map does not regulate (their thermostats and vents drift while world time passes); the second takes what is left.
	for(var/pass in 1 to 2)
		for(var/turf/simulated/floor/T in world)
			var/turf/east = get_step(T, EAST)
			if(T.density || !istype(east, /turf/simulated/floor) || east.density)
				continue
			if(!T.turf_air() || T.return_air().return_pressure() < ONE_ATMOSPHERE * 0.8)
				continue // a body set down here breathes: an airless floor starves its organs
			if(pass == 1 && unit_test_regulated_room(T))
				continue
			if((locate_within(T, /obj/item)) || (locate_within(T, /obj/structure)) || (locate_within(T, /mob)))
				continue
			if((locate_on(east, /obj/item)) || (locate_on(east, /obj/structure)) || (locate_on(east, /mob)))
				continue
			atmos_test_snapshot_air_around(T) // a shared world floor: restore_atmos() puts its air back after the test
			return T
	return null

/// Fails with every mismatch the ledger's own verification finds.
/datum/unit_test/proc/verify_ledger(atom/holder, label as text) as num
	var/datum/ledger/L = ledger_probe(holder)
	if(!L)
		TEST_FAIL("[label]: [holder] has no ledger")
		return FALSE
	var/list/problems = L.verify()
	for(var/problem in problems)
		TEST_FAIL("[label]: [problem]")
	return !length(problems)

/// Real door transitions must keep the served density and its native stat in agreement.
/datum/unit_test/closet_density_state/Run()
	var/turf/T = containment_floor()
	TEST_ASSERT_NOTNULL(T, "A real clear floor is available")
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	TEST_ASSERT(C.density, "A closed closet starts solid")
	TEST_ASSERT(C.open(), "The real closet opens")
	TEST_ASSERT(!C.density, "Opening makes the actual closet passable")
	TEST_ASSERT_EQUAL(stat_value(C, STAT_DENSITY), FALSE, "The composed stat agrees while open")
	TEST_ASSERT(C.close(), "The real closet closes")
	TEST_ASSERT(C.density, "Closing restores actual collision")
	TEST_ASSERT_EQUAL(stat_value(C, STAT_DENSITY), TRUE, "The composed stat agrees while closed")

	hold(C, STAT_DENSITY, TRUE, src, priority = PRIORITY_FORCE + 1)
	TEST_ASSERT(C.open(), "An independent density source does not prevent opening")
	TEST_ASSERT(C.density, "The independent stronger source stays in force")
	TEST_ASSERT(C.close(), "The closet can close while the other source is active")
	release(C, STAT_DENSITY, src)
	TEST_ASSERT(C.density, "Releasing the other source retains the closed door's density")
	TEST_ASSERT_EQUAL(stat_value(C, STAT_DENSITY), TRUE, "Closing records an absolute state, not a toggle of a masked value")
	TEST_ASSERT(C.open(), "The closet opens again after the independent source is released")
	TEST_ASSERT(!C.density, "Opening is still passable after composition")

	var/obj/structure/closet/walllocker/W = allocate(/obj/structure/closet/walllocker, get_step(T, EAST))
	TEST_ASSERT(!W.density, "A wall locker starts passable")
	TEST_ASSERT(W.open(), "The real wall locker opens")
	TEST_ASSERT(!W.density, "Opening does not make a non-dense subtype solid")
	TEST_ASSERT(W.close(), "The real wall locker closes")
	TEST_ASSERT(!W.density, "Closing preserves the non-dense subtype")

// ---- Conservation fuzz ----

/datum/unit_test/containment_conservation_fuzz
	tier = TEST_TIER_EXHAUSTIVE
	/// Random operations to run, each followed by a full conservation check.
	var/steps = 400
	var/list/holders = list()
	var/list/things = list()
	var/list/made = list()
	var/turf/floor
	var/moves_done = 0
	var/moves_refused = 0

CAPABILITIES(/datum/unit_test/containment_conservation_fuzz)
	owns_many(nameof(made))
	ref_one(nameof(floor))
	ref_many(nameof(holders))
	ref_many(nameof(things))

/datum/unit_test/containment_conservation_fuzz/Run()
	rel_set(src, nameof(floor), containment_floor())
	var/list/holder_types = list(/obj/structure/closet, /obj/structure/closet/crate, /obj/item/folder, /obj/item/fixture_containment_box, /obj/item/storage/backpack)
	for(var/path in holder_types)
		for(var/i in 1 to 3)
			add_holder(path)
	for(var/i in 1 to 12)
		make_thing(null)
	// Mapped-style contents: made straight inside, adopted without a move.
	for(var/atom/H as anything in holders)
		make_thing(H)

	var/list/op_counts = list()
	for(var/step in 1 to steps)
		var/op = pick(
			20; "insert",
			12; "remove",
			12; "transfer",
			6; "legacy_move",
			6; "create_inside",
			5; "destroy_holder",
			4; "destroy_thing",
			5; "open_close"
		)
		op_counts[op] = (op_counts[op] || 0) + 1
		if(!run_op(op, step))
			break
		if(!check_world("step [step] ([op])"))
			break
	for(var/path in holder_types)
		var/seen = FALSE
		for(var/atom/H as anything in holders)
			if(istype(H, path))
				seen = TRUE
		TEST_ASSERT(seen, "the fuzz kept a [path] alive")
	TEST_NOTICE(src, "ops: [json_encode(op_counts)], moves [moves_done], refused [moves_refused]")
	// Scaled from the 400-step run's floors (25 moves, 5 refusals).
	TEST_ASSERT(moves_done >= round(steps / 16), "the fuzz exercised real moves ([moves_done])")
	TEST_ASSERT(moves_refused >= max(round(steps / 80), 1), "the fuzz exercised refusals ([moves_refused])")


/datum/unit_test/containment_conservation_fuzz/proc/add_holder(path /*: path */) as /atom/movable
	var/atom/movable/H = new path(floor)
	rel_add(src, nameof(made), H)
	rel_add(src, nameof(holders), H)
	rel_add(src, nameof(things), H)
	if(istype(H, /obj/structure/closet))
		var/obj/structure/closet/C = H
		C.set_grid_w(istype(C, /obj/structure/closet/crate) ? 6 : CELL_GRID_MAX_W)
		C.set_grid_h(istype(C, /obj/structure/closet/crate) ? 1 : CELL_GRID_MAX_H)
	return H

/datum/unit_test/containment_conservation_fuzz/proc/make_thing(atom/where) as /atom/movable
	var/path
	if(istype(where, /obj/item/folder))
		path = /obj/item/paper
	else
		path = pick(/obj/item/fixture_containment_test, /obj/item/fixture_containment_test/glass, /obj/item/fixture_containment_test/wood, /obj/item/paper)
	var/atom/movable/T = new path(where || floor)
	rel_add(src, nameof(made), T)
	rel_add(src, nameof(things), T)
	return T

/datum/unit_test/containment_conservation_fuzz/proc/live_holders() as /list
	. = list()
	for(var/atom/H as anything in holders)
		if(!QDELETED(H))
			. += H

/datum/unit_test/containment_conservation_fuzz/proc/run_op(op, step) as num
	var/list/live = live_holders()
	switch(op)
		if("insert", "transfer", "legacy_move")
			var/atom/movable/T = pick(things)
			var/atom/H = pick(live)
			var/slot = istype(H, /obj/item/fixture_containment_box) ? pick("main", "pocket") : null
			var/in_holder = !isturf(T.loc)
			if(op == "transfer" && !in_holder)
				return TRUE
			if(op == "insert" && in_holder)
				return TRUE
			if(op == "legacy_move")
				for(var/atom/A = H; A; A = A.loc)
					if(A == T)
						return TRUE
				T.forceMove(H)
				return TRUE
			var/atom/before = T.loc
			var/why = ledger_refusal(T, H, slot)
			var/moved = (op == "transfer") ? before.slot_transfer(T, H, slot) : move_into(H, slot, T)
			if(moved)
				moves_done++
			else
				moves_refused++
			if(!moved)
				if(T.loc != before)
					TEST_FAIL("step [step]: a refused move ([why]) moved [T] from [before] to [T.loc]")
					return FALSE
				if(!why)
					TEST_FAIL("step [step]: [T] into [H] failed with no reason")
					return FALSE
			else if(T.loc != H)
				TEST_FAIL("step [step]: [T] reported moved into [H] but is in [T.loc]")
				return FALSE
		if("remove")
			var/atom/movable/T = pick(things)
			var/atom/source = T.loc
			if(isturf(source) || !source)
				return TRUE
			if(!source.slot_remove(T, floor))
				TEST_FAIL("step [step]: couldn't remove [T] from [source]")
				return FALSE
			if(T.loc != floor)
				TEST_FAIL("step [step]: removed [T] is in [T.loc]")
				return FALSE
		if("create_inside")
			make_thing(pick(live))
		if("destroy_holder")
			var/atom/movable/H = pick(live)
			if(!destroy_holder(H, step))
				return FALSE
			add_holder(H.type)
		if("destroy_thing")
			var/atom/movable/T = pick(things)
			if(T in holders)
				return TRUE
			rel_remove(src, nameof(things), T)
			qdel(T)
		if("open_close")
			var/list/closets = list()
			for(var/obj/structure/closet/C in live)
				if(isturf(C.loc))
					closets += C
			if(!length(closets))
				return TRUE
			var/obj/structure/closet/C = pick(closets)
			var/list/inside = C.slot_contents(CONTAINER_SLOT_INTERIOR)
			if(!C.open())
				C.close()
				return TRUE
			for(var/atom/movable/T as anything in inside)
				if(!QDELETED(T) && T.loc != C.loc) // stacks may merge on landing
					TEST_FAIL("step [step]: opening [C] left [T] in [T.loc]")
					return FALSE
			C.close()
	return TRUE

/// Destroys a holder and checks each slot's drop policy was applied.
/datum/unit_test/containment_conservation_fuzz/proc/destroy_holder(atom/movable/H, step) as num
	var/datum/ledger/L = ledger_probe(H)
	var/atom/drop = H.drop_location()
	var/atom/parent = H.loc
	var/list/expected = list()
	for(var/datum/relation_definition/slot/def as anything in L.defs)
		for(var/atom/movable/T as anything in H.slot_contents(def.slot_id))
			expected[T] = def.drop_policy
	rel_remove(src, nameof(holders), H)
	rel_remove(src, nameof(things), H)
	qdel(H)
	// A delete policy takes nested holders with it (a folder in a bag).
	for(var/atom/movable/nested as anything in holders.Copy())
		if(QDELETED(nested))
			rel_remove(src, nameof(holders), nested)
			rel_remove(src, nameof(things), nested)
			add_holder(nested.type)
	for(var/atom/movable/T as anything in expected)
		switch(expected[T])
			if(SLOT_DROP_DELETE)
				if(!QDELETED(T))
					TEST_FAIL("step [step]: [T] outlived [H] despite a delete policy")
					return FALSE
				rel_remove(src, nameof(things), T)
				rel_remove(src, nameof(holders), T)
			if(SLOT_DROP_SPILL)
				if(QDELETED(T) || T.loc != drop)
					TEST_FAIL("step [step]: [T] should have spilled to [drop], is [QDELETED(T) ? "deleted" : "in [T.loc]"]")
					return FALSE
			if(SLOT_DROP_TRANSFER)
				if(QDELETED(T) || (T.loc != parent && T.loc != drop))
					TEST_FAIL("step [step]: [T] should have transferred to [parent] or spilled to [drop], is [QDELETED(T) ? "deleted" : "in [T.loc]"]")
					return FALSE
	return TRUE

/// Nothing lost, nothing listed twice, every ledger sound.
/datum/unit_test/containment_conservation_fuzz/proc/check_world(label as text) as num
	. = TRUE
	for(var/atom/H as anything in holders)
		if(QDELETED(H))
			TEST_FAIL("[label]: [H] is deleted but still counted as a holder")
			return FALSE
		if(!verify_ledger(H, label))
			. = FALSE
	for(var/atom/movable/T as anything in things.Copy())
		if(QDELETED(T))
			rel_remove(src, nameof(things), T)
			continue
		if(!T.loc)
			TEST_FAIL("[label]: [T] was lost to nullspace")
			return FALSE
		var/listed = 0
		for(var/atom/H as anything in holders)
			if(H.containment_ledger()?.entries[slot_known(T)])
				listed++
		var/expect = (T.loc in holders) ? 1 : 0
		if(listed != expect)
			TEST_FAIL("[label]: [T] in [T.loc] is listed by [listed] ledgers, expected [expect]")
			return FALSE

// ---- Drop policies ----

/datum/unit_test/containment_drop_policies

/datum/unit_test/containment_drop_policies/Run()
	var/turf/T = containment_floor()
	// Spill: a closet's contents land where it stood.
	var/obj/structure/closet/closet = allocate(/obj/structure/closet, T)
	var/obj/item/fixture_containment_test/a = allocate(/obj/item/fixture_containment_test, closet)
	var/obj/item/fixture_containment_test/b = allocate(/obj/item/fixture_containment_test/glass, closet)
	TEST_ASSERT_EQUAL(length(closet.slot_contents(CONTAINER_SLOT_INTERIOR)), 2, "items made inside are adopted")
	qdel(closet)
	TEST_ASSERT(!QDELETED(a) && a.loc == T, "spill: the first item is on the floor")
	TEST_ASSERT(!QDELETED(b) && b.loc == T, "spill: the second item is on the floor")

	// A destroyed folder drops its pages; a forced delete takes them with it (admission.md D10).
	var/obj/item/folder/folder = allocate(/obj/item/folder, T)
	var/obj/item/paper/page = allocate(/obj/item/paper, T)
	TEST_ASSERT(move_into(folder, null, page), "paper goes in a folder")
	qdel(folder)
	TEST_ASSERT(!QDELETED(page) && page.loc == T, "spill: the destroyed folder dropped its page")
	var/obj/item/folder/forced_folder = allocate(/obj/item/folder, T)
	var/obj/item/paper/forced_page = allocate(/obj/item/paper, T)
	TEST_ASSERT(move_into(forced_folder, null, forced_page), "paper goes in the second folder")
	qdel(forced_folder, TRUE)
	TEST_ASSERT(QDELETED(forced_page), "forced delete: the page went with the folder")

	// Spill into a holder: a box inside a closet spills its main slot into the
	// closet (the closet allows drops), and transfers its pocket there too.
	var/obj/structure/closet/outer = allocate(/obj/structure/closet, T)
	var/obj/item/fixture_containment_box/box = allocate(/obj/item/fixture_containment_box, T)
	var/obj/item/fixture_containment_test/wood/knife = allocate(/obj/item/fixture_containment_test/wood, T)
	var/obj/item/fixture_containment_test/pocketed = allocate(/obj/item/fixture_containment_test, T)
	TEST_ASSERT(move_into(box, "main", knife), "sharp thing into main")
	TEST_ASSERT(move_into(box, "pocket", pocketed), "anything into the pocket")
	TEST_ASSERT(move_into(outer, null, box), "box into closet")
	qdel(box)
	TEST_ASSERT(!QDELETED(pocketed) && pocketed.loc == outer, "transfer: the pocket went into the closet")
	TEST_ASSERT(!QDELETED(knife) && knife.loc == outer, "spill: the main slot dropped into the closet")
	verify_ledger(outer, "after the box was destroyed")

	// Transfer with nowhere to transfer to spills.
	var/obj/item/fixture_containment_box/loose_box = allocate(/obj/item/fixture_containment_box, T)
	var/obj/item/fixture_containment_test/c = allocate(/obj/item/fixture_containment_test, T)
	TEST_ASSERT(move_into(loose_box, "pocket", c), "into the pocket")
	qdel(loose_box)
	TEST_ASSERT(!QDELETED(c) && c.loc == T, "transfer with no holder around falls back to spilling")


// ---- Acceptance, capacity and transactions ----

/datum/unit_test/containment_slot_acceptance

/datum/unit_test/containment_slot_acceptance/Run()
	var/turf/T = containment_floor()
	// Closets first: a closet made closed takes in whatever lies on its turf.
	var/obj/structure/closet/closet = allocate(/obj/structure/closet, T)
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, T)
	var/obj/item/folder/folder = allocate(/obj/item/folder, T)
	var/obj/item/paper/page = allocate(/obj/item/paper, T)
	var/obj/item/fixture_containment_test/item = allocate(/obj/item/fixture_containment_test, T)

	// The predicate decides, with its reason.
	TEST_ASSERT_EQUAL(reason_text(ledger_refusal(item, folder)), "only paper, photos and bundles fit", "folder refuses a non-paper item")
	TEST_ASSERT(!move_into(folder, null, item), "the refused move fails")
	TEST_ASSERT_EQUAL(item.loc, T, "a refused move changes nothing")
	TEST_ASSERT_NULL(ledger_refusal(page, folder), "paper fits")
	TEST_ASSERT(move_into(folder, null, page), "paper goes in")
	TEST_ASSERT_EQUAL(ledger_refusal(page, folder), "it is already there", "no double insert")

	// Closets refuse what is fastened down.
	var/obj/item/fixture_containment_test/anchored/bolted = allocate(/obj/item/fixture_containment_test/anchored, T)
	TEST_ASSERT_EQUAL(reason_text(ledger_refusal(bolted, closet)), "it is fastened down", "anchored things stay out")

	// Room: a crate holds what has cells in its grid.
	crate.set_grid_w(2)
	crate.set_grid_h(1)
	var/obj/item/fixture_containment_test/one = allocate(/obj/item/fixture_containment_test, T)
	var/obj/item/fixture_containment_test/two = allocate(/obj/item/fixture_containment_test, T)
	var/obj/item/fixture_containment_test/three = allocate(/obj/item/fixture_containment_test, T)
	TEST_ASSERT(move_into(crate, null, one) && move_into(crate, null, two), "two fit")
	TEST_ASSERT_EQUAL(cell_grid_taken_cells(crate), 2, "two cells taken")
	TEST_ASSERT_EQUAL(ledger_refusal(three, crate), "there's no room for it", "the third doesn't")
	TEST_ASSERT_EQUAL(three.loc, T, "and stays put")

	// Box: a multi-slot holder. Main takes sharp things, three at most.
	var/obj/item/fixture_containment_box/box = allocate(/obj/item/fixture_containment_box, T)
	TEST_ASSERT_EQUAL(ledger_refusal(item, box, "main"), "must be sharp", "main is sharp-only")
	TEST_ASSERT_NULL(ledger_refusal(item, box), "the default slot is the pocket")
	TEST_ASSERT_EQUAL(ledger_refusal(item, box, "lid"), "[box] has no lid", "unknown slot")

	// Nothing goes inside itself.
	TEST_ASSERT(move_into(closet, null, box), "box into closet")
	TEST_ASSERT_EQUAL(ledger_refusal(closet, box), "it can't go inside itself", "closet into the box it holds")
	TEST_ASSERT_EQUAL(ledger_refusal(closet, closet), "it can't go inside itself", "closet into itself")

	// Moving between two slots of one holder.
	var/obj/item/fixture_containment_test/wood/knife = allocate(/obj/item/fixture_containment_test/wood, T)
	TEST_ASSERT(move_into(box, "pocket", knife), "knife into the pocket")
	var/pocket_id = box.slot_entry_id(knife)
	TEST_ASSERT(move_into(box, "main", knife), "knife from pocket to main")
	TEST_ASSERT_EQUAL(knife.loc, box, "still in the box")
	var/list/main = box.slot_contents("main")
	TEST_ASSERT(length(main) == 1 && main[1] == knife, "listed in main")
	TEST_ASSERT_EQUAL(length(box.slot_contents("pocket")), 0, "pocket is empty")
	TEST_ASSERT_NULL(box.slot_find_entry(pocket_id), "the pocket entry id is stale")
	TEST_ASSERT_EQUAL(box.slot_find_entry(box.slot_entry_id(knife)), knife, "the new id finds it")

	// Pre signals block, and a block leaves everything in place.
	var/datum/containment_listener/listener = allocate(/datum/containment_listener)
	listener.watch(crate)
	listener.set_block_remove(TRUE)
	TEST_ASSERT(!crate.slot_remove(one, T), "a blocked removal fails")
	TEST_ASSERT_EQUAL(one.loc, crate, "and leaves it inside")
	TEST_ASSERT_EQUAL(ledger_refusal(one, folder), "it won't come out", "both sides are checked before anything moves")
	listener.set_block_remove(FALSE)
	TEST_ASSERT(crate.slot_remove(one, T), "unblocked removal")
	listener.set_block_insert(TRUE)
	TEST_ASSERT_EQUAL(ledger_refusal(three, crate), "it won't go in", "a blocked insert")
	TEST_ASSERT(!move_into(crate, null, three), "and the move fails")
	listener.set_block_insert(FALSE)
	TEST_ASSERT(move_into(crate, null, three), "room again")
	TEST_ASSERT_EQUAL(jointext(listener.events || list(), ","), "out:[CONTAINER_SLOT_INTERIOR],in:[CONTAINER_SLOT_INTERIOR]", "inserted and removed signals")

	// Legacy moves are still accounted for, in the default slot.
	var/obj/item/fixture_containment_test/legacy = allocate(/obj/item/fixture_containment_test, T)
	legacy.forceMove(box)
	var/list/pocket = box.slot_contents("pocket")
	TEST_ASSERT(length(pocket) == 1 && pocket[1] == legacy, "forceMove lands in the default slot")
	verify_ledger(box, "after a legacy move")

	// Closets end to end: close scoops the floor within capacity, open dumps.
	// On a turf of its own, since a closet won't close next to other closets.
	var/turf/B = get_step(T, EAST)
	var/obj/structure/closet/locker = allocate(/obj/structure/closet, B)
	locker.open()
	locker.set_grid_w(2)
	locker.set_grid_h(1)
	var/obj/item/fixture_containment_test/small1 = allocate(/obj/item/fixture_containment_test, B)
	var/obj/item/fixture_containment_test/small2 = allocate(/obj/item/fixture_containment_test, B)
	var/obj/item/fixture_containment_test/small3 = allocate(/obj/item/fixture_containment_test, B)
	locker.close()
	var/inside = (small1.loc == locker) + (small2.loc == locker) + (small3.loc == locker)
	TEST_ASSERT_EQUAL(inside, 2, "close stores what has cells")
	locker.open()
	TEST_ASSERT(small1.loc == B && small2.loc == B && small3.loc == B, "open dumps everything")
	verify_ledger(locker, "after open")

// ---- Aggregates ----

/datum/unit_test/containment_aggregates

/datum/unit_test/containment_aggregates/Run()
	var/turf/T = containment_floor()
	var/obj/structure/closet/closet = allocate(/obj/structure/closet, T)
	var/obj/item/fixture_containment_test/steel = allocate(/obj/item/fixture_containment_test, T)
	var/obj/item/fixture_containment_test/wood/wood = allocate(/obj/item/fixture_containment_test/wood, T)
	var/obj/item/fixture_containment_box/box = allocate(/obj/item/fixture_containment_box, T)

	TEST_ASSERT_NULL(closet.contents_property(PROP_MASS), "empty: no mass")
	TEST_ASSERT(move_into(closet, null, steel), "steel in")
	TEST_ASSERT_EQUAL(closet.contents_property(PROP_MASS), PROPERTY(steel, PROP_MASS), "mass is the item's")
	TEST_ASSERT_NOTNULL(closet.contents_property(PROP_HEAT_CAPACITY), "heat capacity from steel")
	TEST_ASSERT(!closet.contents_has_tag(TAG_SHARP), "nothing sharp yet")

	// Nested: wood goes in a box, the box in the closet. The closet sees both.
	TEST_ASSERT(move_into(closet, null, box), "box in")
	TEST_ASSERT(move_into(box, "main", wood), "wood into the box inside the closet")
	var/expected_mass = PROPERTY(steel, PROP_MASS) + PROPERTY(wood, PROP_MASS)
	TEST_ASSERT(abs(closet.contents_property(PROP_MASS) - expected_mass) < 1e-6, "nested mass rolls up: [closet.contents_property(PROP_MASS)] vs [expected_mass]")
	TEST_ASSERT(closet.contents_has_tag(TAG_SHARP), "a sharp thing in a nested box counts")
	TEST_ASSERT(closet.contents_has_tag(TAG_FLAMMABLE), "wood is flammable")
	var/wood_ignition = PROPERTY(wood, PROP_IGNITION_POINT)
	TEST_ASSERT_NOTNULL(wood_ignition, "wood has an ignition point")
	TEST_ASSERT_EQUAL(closet.contents_property(PROP_IGNITION_POINT), wood_ignition, "minimum threshold is the wood's")
	var/steel_melt = PROPERTY(steel, PROP_MELTING_POINT)
	var/wood_melt = PROPERTY(wood, PROP_MELTING_POINT)
	var/expected_min_melt = isnull(wood_melt) ? steel_melt : min(steel_melt, wood_melt)
	TEST_ASSERT_EQUAL(closet.contents_property(PROP_MELTING_POINT), expected_min_melt, "lowest melting point")
	verify_ledger(closet, "nested")

	// Removing from the inner holder updates the outer one.
	TEST_ASSERT(box.slot_remove(wood, T), "wood out of the box")
	TEST_ASSERT_EQUAL(closet.contents_property(PROP_MASS), PROPERTY(steel, PROP_MASS), "mass drops back")
	TEST_ASSERT(!closet.contents_has_tag(TAG_SHARP), "the sharp flag clears")
	TEST_ASSERT_NULL(closet.contents_property(PROP_IGNITION_POINT), "no ignition point left")
	TEST_ASSERT_EQUAL(closet.contents_property(PROP_MELTING_POINT), steel_melt, "the minimum recomputes when the lowest leaves")
	verify_ledger(closet, "after removal")

	// Entry ids are stable while a thing stays, and stale once it leaves.
	var/id = closet.slot_entry_id(steel)
	TEST_ASSERT_NOTNULL(id, "steel has an entry id")
	TEST_ASSERT_EQUAL(closet.slot_find_entry(id), steel, "the id finds it")
	TEST_ASSERT(closet.slot_remove(steel, T), "steel out")
	TEST_ASSERT(move_into(closet, null, steel), "and back in")
	TEST_ASSERT_NULL(closet.slot_find_entry(id), "the old id is stale")
	TEST_ASSERT_NOTEQUAL(closet.slot_entry_id(steel), id, "a new id")

	// The serializer numbers children in ledger order.
	var/list/order = state_children(closet)
	var/datum/ledger/L = ledger_probe(closet)
	TEST_ASSERT_EQUAL(jointext(order, ","), jointext(L.ordered(), ","), "state children follow the ledger")
	TEST_ASSERT_EQUAL(order[length(order)], steel, "the re-inserted item is numbered last")

// ---- J2: spill and transfer are real ledger transactions ----

/datum/unit_test/containment_j2_forced_spill

/datum/unit_test/containment_j2_forced_spill/Run()
	var/turf/T = containment_floor()
	var/obj/structure/closet/closet = allocate(/obj/structure/closet, T)
	var/obj/item/fixture_containment_test/steel = allocate(/obj/item/fixture_containment_test, T)
	closet.open()
	TEST_ASSERT(move_into(closet, null, steel), "steel in")
	closet.close()

	// A blocked pre-remove would normally refuse the move; the forced spill
	// must not be refusable, so it still leaves.
	var/datum/containment_listener/listener = allocate(/datum/containment_listener)
	listener.watch(closet)
	listener.set_block_remove(TRUE)
	listener.set_block_insert(TRUE)
	qdel(closet)
	TEST_ASSERT(QDELETED(closet), "closet with a blocking listener still deletes")
	TEST_ASSERT_EQUAL(steel.loc, T, "steel spilled to the drop location despite the blocks")
	TEST_ASSERT_EQUAL(jointext(listener.events || list(), ","), "out:[CONTAINER_SLOT_INTERIOR]", "the forced move still fires the commit signals")

/datum/unit_test/containment_j2_forced_transfer

/datum/unit_test/containment_j2_forced_transfer/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_containment_box/outer = allocate(/obj/item/fixture_containment_box, T)
	var/obj/item/fixture_containment_box/inner = allocate(/obj/item/fixture_containment_box, T)
	TEST_ASSERT(move_into(outer, "pocket", inner), "the inner box into the outer one's pocket")
	var/obj/item/fixture_containment_test/wood/knife = allocate(/obj/item/fixture_containment_test/wood, T)
	// "pocket" is the slot with SLOT_DROP_TRANSFER; "main" spills instead.
	TEST_ASSERT(move_into(inner, "pocket", knife), "knife into the inner box's transferring slot")
	TEST_ASSERT_EQUAL(inner.loc, outer, "the inner box is inside the outer one")
	qdel(inner)
	TEST_ASSERT_EQUAL(knife.loc, outer, "SLOT_DROP_TRANSFER moved the knife into the outer box's default slot")
	verify_ledger(outer, "after a forced transfer")

// ---- J4: keyed slots ----

/// A single keyed slot: unlimited capacity, keyed on the item's name.
/obj/item/fixture_containment_test/keyed
	name = "keyed test item"

/obj/item/fixture_containment_test/keyed/slot_key()
	return name

/obj/item/fixture_containment_keyring
	name = "keyring"
	w_class = ITEMSIZE_NORMAL

/datum/relation_definition/slot/test_keyed
	holder = /obj/item/fixture_containment_keyring
	slot_id = "keyed"
	is_default = TRUE
	keyed = TRUE

/datum/unit_test/containment_j4_keyed_slots

/datum/unit_test/containment_j4_keyed_slots/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_containment_keyring/ring = allocate(/obj/item/fixture_containment_keyring, T)
	var/obj/item/fixture_containment_test/keyed/red = allocate(/obj/item/fixture_containment_test/keyed, T)
	red.name = "red key"
	var/obj/item/fixture_containment_test/keyed/red2 = allocate(/obj/item/fixture_containment_test/keyed, T)
	red2.name = "red key"
	var/obj/item/fixture_containment_test/keyed/blue = allocate(/obj/item/fixture_containment_test/keyed, T)
	blue.name = "blue key"

	TEST_ASSERT(move_into(ring, null, red), "the first red key goes in")
	TEST_ASSERT_EQUAL(ring.slot_lookup("keyed", "red key"), red, "O(1) lookup finds it by key")
	TEST_ASSERT_EQUAL(ledger_refusal(red2, ring), "[red] already has that", "a duplicate key is refused")
	TEST_ASSERT(!move_into(ring, null, red2), "and the move fails")
	TEST_ASSERT(move_into(ring, null, blue), "an unrelated key still goes in")
	verify_ledger(ring, "with two distinct keys")

	// Rekeying: renaming red frees its old key and claims the new one.
	red.name = "renamed key"
	red.ledger_rekey()
	TEST_ASSERT_NULL(ring.slot_lookup("keyed", "red key"), "the old key is gone")
	TEST_ASSERT_EQUAL(ring.slot_lookup("keyed", "renamed key"), red, "the new key resolves")
	TEST_ASSERT(move_into(ring, null, red2), "the freed key can be reused by another thing")
	verify_ledger(ring, "after a rekey")

	// Leaving frees the key.
	TEST_ASSERT(ring.slot_remove(blue, T), "blue leaves")
	TEST_ASSERT_NULL(ring.slot_lookup("keyed", "blue key"), "its key is freed")
	verify_ledger(ring, "after a removal")

// ---- J6: thing-side commit hooks ----

/obj/item/fixture_containment_test/hooked
	name = "hooked test item"
	var/list/log

CAPABILITIES(/obj/item/fixture_containment_test/hooked)
	configure(item_combat(sharp = TRUE))

/obj/item/fixture_containment_test/hooked/on_slotted(atom/holder, slot_id as text)
	LAZYADD(log, "on:[holder]:[slot_id]")

/obj/item/fixture_containment_test/hooked/on_unslotted(atom/holder, slot_id as text)
	LAZYADD(log, "off:[holder]:[slot_id]")

/datum/unit_test/containment_j6_commit_hooks

/datum/unit_test/containment_j6_commit_hooks/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_containment_box/box = allocate(/obj/item/fixture_containment_box, T)
	var/obj/item/fixture_containment_test/hooked/thing = allocate(/obj/item/fixture_containment_test/hooked, T)
	var/obj/item/fixture_containment_test/plain = allocate(/obj/item/fixture_containment_test, T)

	TEST_ASSERT(move_into(box, "pocket", thing), "into the pocket")
	TEST_ASSERT_EQUAL(jointext(thing.log || list(), ","), "on:[box]:pocket", "on_slotted fires on insert")

	LAZYCLEARLIST(thing.log)
	TEST_ASSERT(move_into(box, "main", thing), "reslot from pocket to the sharp-only main slot")
	TEST_ASSERT_EQUAL(jointext(thing.log || list(), ","), "off:[box]:pocket,on:[box]:main", "reslot fires leave-then-enter, on the same move")

	LAZYCLEARLIST(thing.log)
	TEST_ASSERT(box.slot_remove(thing, T), "out of the box entirely")
	TEST_ASSERT_EQUAL(jointext(thing.log || list(), ","), "off:[box]:main", "on_unslotted fires on removal")

	// A type that never overrides the hooks (has_slot_hooks stays FALSE)
	// pays no proc call: nothing to observe, but this must not runtime.
	TEST_ASSERT(move_into(box, "pocket", plain), "an unhooked item moves normally")
	TEST_ASSERT(box.slot_remove(plain, T), "and leaves normally")

// ---- J8: slot_item ----

/datum/unit_test/containment_j8_slot_item

/datum/unit_test/containment_j8_slot_item/Run()
	var/turf/T = containment_floor()
	var/obj/item/fixture_containment_box/box = allocate(/obj/item/fixture_containment_box, T)
	TEST_ASSERT_NULL(box.slot_item("pocket"), "empty slot: null")
	var/obj/item/fixture_containment_test/wood/knife = allocate(/obj/item/fixture_containment_test/wood, T)
	TEST_ASSERT(move_into(box, "main", knife), "knife into main")
	TEST_ASSERT_EQUAL(box.slot_item("main"), knife, "slot_item returns the one thing in it")
	var/obj/item/fixture_containment_test/wood/knife2 = allocate(/obj/item/fixture_containment_test/wood, T)
	TEST_ASSERT(move_into(box, "main", knife2), "a second sharp item into main")
	TEST_ASSERT_EQUAL(box.slot_item("main"), knife, "slot_item still returns the first (insertion order)")
	TEST_ASSERT_NULL(box.slot_item("lid"), "an unknown slot: null, not a runtime")


/// Normal tier: the same fuzz, deterministic (seeded by its type name), over a
/// shorter run. The 400-step run is in CI and nightly.
/datum/unit_test/containment_conservation_fuzz/representative
	tier = TEST_TIER_NORMAL
	steps = 120

