// The teardown guard (code/datums/ownership/guard.dm) and the destroy transaction's declared
// step sequence (GLOB.destroy_step_sequence, code/datums/lifecycle/transaction.dm).

/datum/guard_test_holder
	var/datum/guard_test_child/child
	var/list/kids
	var/list/values
	var/datum/guard_test_child/view
	var/list/views
	var/datum/species/species
	var/datum/species/shared_species
	var/fired = 0

CAPABILITIES(/datum/guard_test_holder)
	owns_one(nameof(child))
	owns_many(nameof(kids))
	owns_many(nameof(values))
	owns_one(nameof(species), on_destroy = ON_DESTROY_PRIVATE_COPY, copy_on_write = TRUE)


/datum/guard_test_holder/proc/on_tick() as null
	fired++

/datum/guard_test_holder/proc/on_event() as null
	return

/datum/guard_test_child

/// Every acquiring accessor refuses when the holder or the target is being destroyed: nothing is
/// written, with a stack trace outside a destroy transaction and silently inside one.
/datum/unit_test/ownership_teardown_guard

/datum/unit_test/ownership_teardown_guard/Run()
	contents_case(FALSE)
	contents_case(TRUE)
	contents_phase_case()

/obj/item/storage/box/empty_guard_test
	starts_with = null

/datum/unit_test/ownership_teardown_guard/proc/contents_case(inside as num) as null
	for(var/dying_end in list("holder", "target"))
		var/obj/item/storage/box/holder = allocate(/obj/item/storage/box/empty_guard_test, run_loc_floor_bottom_left)
		var/obj/item/tool/wrench/thing = allocate(/obj/item/tool/wrench, run_loc_floor_bottom_left)
		TEST_ASSERT_NOTNULL(ledger_probe(holder), "the box keeps a ledger")
		var/datum/dying = dying_end == "holder" ? holder : thing
		var/list/capture = list()
		set_global("lifecycle_report_capture", capture)
		dying.destroy_phase = LIFECYCLE_PHASE_LINKS
		if(inside)
			GLOB.destroy_transaction_depth++
		thing.forceMove(holder)
		var/adopted = holder.containment_ledger()?.entries[slot_known(thing)] ? TRUE : FALSE
		if(inside)
			GLOB.destroy_transaction_depth--
		dying.destroy_phase = 0
		set_global("lifecycle_report_capture", null)
		thing.forceMove(run_loc_floor_bottom_left)
		TEST_ASSERT(!adopted, "contents adoption with the [dying_end] dying ([inside ? "inside" : "outside"] a transaction) took a slot")
		if(inside)
			TEST_ASSERT(!length(capture), "a teardown refusal of contents adoption is silent: [json_encode(capture)]")
		else
			TEST_ASSERT(length(capture), "a refusal of contents adoption outside a teardown is reported")

/// A holder in its own contents step (phase 3) still adopts what is moved in.
/// From its links phase on it refuses (above).
/datum/unit_test/ownership_teardown_guard/proc/contents_phase_case() as null
	var/obj/item/storage/box/holder = allocate(/obj/item/storage/box/empty_guard_test, run_loc_floor_bottom_left)
	var/obj/item/tool/wrench/thing = allocate(/obj/item/tool/wrench, run_loc_floor_bottom_left)
	TEST_ASSERT_NOTNULL(ledger_probe(holder), "the box keeps a ledger")
	holder.destroy_phase = LIFECYCLE_PHASE_CONTENTS
	GLOB.destroy_transaction_depth++
	thing.forceMove(holder)
	var/adopted = holder.containment_ledger()?.entries[slot_known(thing)] ? TRUE : FALSE
	GLOB.destroy_transaction_depth--
	holder.destroy_phase = 0
	thing.forceMove(run_loc_floor_bottom_left)
	TEST_ASSERT(adopted, "a holder in its contents step adopts what is moved into it")

/obj/item/storage/box/empty_guard_test
	starts_with = null

/// The destroy transaction runs one declared sequence: every step once, phases never going
/// backwards (except the effects' second half after Destroy()), and the contents release check
/// right after the contents steps, before links dispose of the ledger.

/// The destroy transaction runs one declared sequence: every step once, phases never going
/// backwards (except the effects' second half after Destroy()), and the contents release check
/// right after the contents steps, before links dispose of the ledger.
/datum/unit_test/destroy_step_sequence

/datum/unit_test/destroy_step_sequence/Run()
	var/list/sequence = GLOB.destroy_step_sequence
	TEST_ASSERT_EQUAL(length(sequence), DESTROY_STEP_COUNT, "every step is declared once")
	for(var/step in 1 to DESTROY_STEP_COUNT)
		TEST_ASSERT_EQUAL(count_in(sequence, step), 1, "step [DESTROY_STEP_NAME(step)] appears exactly once")
	var/last_phase = 0
	for(var/step in sequence)
		var/phase = DESTROY_STEP_PHASE(step)
		if(step != DESTROY_STEP_EFFECTS_AFTER)
			TEST_ASSERT(phase >= last_phase, "step [DESTROY_STEP_NAME(step)] (phase [phase]) runs before a later phase ([last_phase])")
			last_phase = phase
	var/resolve = sequence.Find(DESTROY_STEP_CONTENTS_RESOLVE)
	var/spill = sequence.Find(DESTROY_STEP_CONTENTS_SPILL)
	var/check = sequence.Find(DESTROY_STEP_CONTENTS_CHECK_RELEASED)
	var/links = sequence.Find(DESTROY_STEP_LINKS)
	TEST_ASSERT(spill == resolve + 1 && check == spill + 1, "the release check follows the contents steps directly")
	TEST_ASSERT(check < links, "the release check runs before links dispose of the ledger")
	TEST_ASSERT(sequence.Find(DESTROY_STEP_GUARD) == 1, "the guard step runs first")
	// A real destroy walks the whole sequence.
	var/obj/item/storage/box/box = allocate(/obj/item/storage/box, run_loc_floor_bottom_left)
	qdel(box)
	TEST_ASSERT_EQUAL(box.destroy_phase, LIFECYCLE_PHASE_SLOTS_RELEASED, "a finished destroy transaction released the datum's slot after the scrub phase")

/datum/unit_test/destroy_step_sequence/proc/count_in(list/L, value) as num
	. = 0
	for(var/item in L)
		if(item == value)
			.++

/// D10 (admission.md): a destroyed box spills what it holds onto its turf; a forced delete (cleanup, admin) deletes it instead.
/datum/unit_test/storage_destroy_spills_unless_forced

/datum/unit_test/storage_destroy_spills_unless_forced/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/item/storage/box/empty_guard_test/box = new(T)
	var/obj/item/tool/wrench/kept = new(T)
	TEST_ASSERT(box.insert_item(kept, null, TRUE), "setup: the wrench goes in the box")
	qdel(box)
	TEST_ASSERT(!QDELETED(kept), "an ordinary destroy keeps the contents")
	TEST_ASSERT_EQUAL(kept.loc, T, "an ordinary destroy spills the contents onto the box's turf")
	qdel(kept)
	var/obj/item/storage/box/empty_guard_test/forced_box = new(T)
	var/obj/item/tool/wrench/gone = new(T)
	TEST_ASSERT(forced_box.insert_item(gone, null, TRUE), "setup: the second wrench goes in the second box")
	qdel(forced_box, TRUE)
	TEST_ASSERT(QDELETED(gone), "a forced delete deletes the contents: no litter")

/// D10 at depth: a forced delete is forced all the way down. The box a forced-deleted backpack holds is deleted with its contents, not
/// spilled; an ordinary destroy spills the box whole, its contents still in it.
/datum/unit_test/storage_forced_delete_reaches_nested_storage

/datum/unit_test/storage_forced_delete_reaches_nested_storage/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/item/storage/backpack/pack = new(T)
	var/obj/item/storage/box/empty_guard_test/box = new(T)
	var/obj/item/tool/wrench/kept = new(T)
	TEST_ASSERT(box.insert_item(kept, null, TRUE), "setup: the wrench goes in the box")
	TEST_ASSERT(pack.insert_item(box, null, TRUE), "setup: the box goes in the backpack")
	qdel(pack)
	TEST_ASSERT(!QDELETED(box) && box.loc == T, "an ordinary destroy spills the box onto the turf")
	TEST_ASSERT(!QDELETED(kept) && kept.loc == box, "and the wrench stays in the box")
	qdel(box, TRUE)
	var/obj/item/storage/backpack/forced_pack = new(T)
	var/obj/item/storage/box/empty_guard_test/inner = new(T)
	var/obj/item/tool/wrench/gone = new(T)
	TEST_ASSERT(inner.insert_item(gone, null, TRUE), "setup: the second wrench goes in the second box")
	TEST_ASSERT(forced_pack.insert_item(inner, null, TRUE), "setup: the second box goes in the second backpack")
	qdel(forced_pack, TRUE)
	TEST_ASSERT(QDELETED(inner), "a forced delete deletes the nested box")
	TEST_ASSERT(QDELETED(gone), "and what the nested box held: no litter at any depth")
