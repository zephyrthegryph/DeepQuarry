// adjacency(KIND, dirs =, connects =, into =, when =, changed =) (code/engine/lifeforms/adjacency.dm; the index is verdigris/core/src/adjacency.rs).

#define ADJ_KIND_PROBE "probe_vote"

/obj/structure/fixture_adjacency_probe
	name = "adjacency probe"
	anchored = TRUE
	var/adj_mask = 0
	var/changes = 0
	/// A probe that refuses to join (connects =).
	var/aloof = FALSE

CAPABILITIES(/obj/structure/fixture_adjacency_probe)
	adjacency(ADJ_KIND_PROBE, connects = PROC_REF(joins), into = nameof(adj_mask), when = nameof(anchored), changed = PROC_REF(adj_mask_changed))

/obj/structure/fixture_adjacency_probe/proc/joins(obj/structure/fixture_adjacency_probe/other, bit)
	return !aloof && !other.aloof

/obj/structure/fixture_adjacency_probe/proc/adj_mask_changed(mask)
	changes++

/obj/structure/fixture_adjacency_probe/aloof
	aloof = TRUE

/datum/unit_test/lifeform_adjacency

/datum/unit_test/lifeform_adjacency/Run()
	var/turf/T = containment_floor()
	var/turf/east = get_step(T, EAST)
	var/turf/east2 = get_step(east, EAST)
	var/turf/north = get_step(T, NORTH)
	TEST_ASSERT(east && east2 && north, "the test floor has room around it")

	var/obj/structure/fixture_adjacency_probe/A = allocate(/obj/structure/fixture_adjacency_probe, T)
	TEST_ASSERT_EQUAL(A.adj_mask, 0, "alone, it joins nothing")
	var/obj/structure/fixture_adjacency_probe/B = allocate(/obj/structure/fixture_adjacency_probe, east)
	TEST_ASSERT_EQUAL(A.adj_mask, EAST, "a neighbour's creation updates the member next to it")
	TEST_ASSERT_EQUAL(B.adj_mask, WEST, "and the new member sees it")
	TEST_ASSERT(A.changes >= 1, "changed = runs after the mask changed")

	B.forceMove(north)
	TEST_ASSERT_EQUAL(A.adj_mask, NORTH, "a move updates the old and the new neighbours")
	TEST_ASSERT_EQUAL(B.adj_mask, SOUTH, "the moved member is recomputed where it went")

	B.set_anchored(FALSE)
	TEST_ASSERT_EQUAL(A.adj_mask, 0, "a when = that turns false takes the member out")
	B.set_anchored(TRUE)
	TEST_ASSERT_EQUAL(A.adj_mask, NORTH, "and true again puts it back")

	var/obj/structure/fixture_adjacency_probe/aloof/C = allocate(/obj/structure/fixture_adjacency_probe/aloof, east)
	TEST_ASSERT_EQUAL(A.adj_mask, NORTH, "connects = decides: an aloof neighbour is seen but not joined")
	TEST_ASSERT(C in adjacency_seen(A, ADJ_KIND_PROBE), "adjacency_seen() lists every neighbour of the kind")

	qdel(B)
	TEST_ASSERT_EQUAL(A.adj_mask, 0, "a neighbour's destruction updates the member next to it")
	qdel(C)
	qdel(A)
	TEST_ASSERT_EQUAL(A.adj_handle, 0, "a destroyed member gives its handle back")

/// A hold (adjacency_hold_begin(), an explosion's resolve) queues the neighbour recomputes and runs each member once when it drains.
/datum/unit_test/lifeform_adjacency_hold

/datum/unit_test/lifeform_adjacency_hold/Run()
	var/turf/T = containment_floor()
	var/turf/east = get_step(T, EAST)
	var/turf/north = get_step(T, NORTH)
	TEST_ASSERT(east && north, "the test floor has room around it")
	var/obj/structure/fixture_adjacency_probe/A = allocate(/obj/structure/fixture_adjacency_probe, T)
	var/obj/structure/fixture_adjacency_probe/B = allocate(/obj/structure/fixture_adjacency_probe, east)
	TEST_ASSERT_EQUAL(A.adj_mask, EAST, "the pair joins before the hold")
	var/changes_before = A.changes
	adjacency_hold_begin()
	var/obj/structure/fixture_adjacency_probe/C = allocate(/obj/structure/fixture_adjacency_probe, north)
	qdel(B)
	TEST_ASSERT_EQUAL(A.adj_mask, EAST, "while held, a neighbour's changes do not recompute the member")
	TEST_ASSERT(adjacency_hold_drain(FALSE), "the hold drains in one call without a tick check")
	TEST_ASSERT_EQUAL(A.adj_mask, NORTH, "the drain recomputes the member with every change in place")
	TEST_ASSERT_EQUAL(C.adj_mask, SOUTH, "and the member made during the hold")
	TEST_ASSERT_EQUAL(A.changes, changes_before + 1, "two neighbour changes recompute the member once")
	TEST_ASSERT(isnull(GLOB.adjacency_held), "the hold is closed once drained")
	qdel(C)
	qdel(A)

/// A member destroyed while a hold is open frees its datum slot, and the next datum made reuses it (an explosion makes damage reports while
/// its crater's members are destroyed). The drain must not resolve the held entry to that unrelated datum (the runtime was "undefined variable
/// /datum/contract_damage_report/var/adj_handle" from adjacency_hold_drain()).
/datum/unit_test/lifeform_adjacency_hold_slot_reuse

/datum/unit_test/lifeform_adjacency_hold_slot_reuse/Run()
	var/turf/T = containment_floor()
	var/turf/east = get_step(T, EAST)
	TEST_ASSERT(east, "the test floor has room around it")
	var/obj/structure/fixture_adjacency_probe/A = allocate(/obj/structure/fixture_adjacency_probe, T)
	var/obj/structure/fixture_adjacency_probe/B = allocate(/obj/structure/fixture_adjacency_probe, east)
	adjacency_hold_begin()
	var/obj/structure/fixture_adjacency_probe/C = allocate(/obj/structure/fixture_adjacency_probe, get_step(east, EAST))
	TEST_ASSERT(length(GLOB.adjacency_held) >= 1, "a neighbour's creation while held queues B's recompute")
	var/b_slot = SLOT(B)
	TEST_ASSERT(b_slot > 0, "the held member has a datum slot")
	qdel(B)
	var/list/fillers = list()
	var/datum/reused
	for(var/i in 1 to 64)
		var/datum/D = new /datum
		fillers += D
		if(slot_of(D) == b_slot)
			reused = D
			break
	TEST_ASSERT(reused, "a datum made after the destroy reuses the held member's slot")
	TEST_ASSERT(adjacency_hold_drain(FALSE), "the hold drains without resolving the reused slot to the new datum")
	TEST_ASSERT_EQUAL(A.adj_mask, 0, "the drain recomputes the survivor without the destroyed neighbour")
	for(var/datum/D as anything in fillers)
		qdel(D)
	qdel(C)
	qdel(A)
