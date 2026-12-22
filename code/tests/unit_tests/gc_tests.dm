// Garbage-collection regression tests.
//
// Each test targets a ref-leak class that once made objects fail GC and forced
// hard del() sweeps (a full-world reference walk apiece) — 105 of them stacked
// ~30 minutes of wall time onto whatever unit test happened to be running when
// SSgarbage's check queue came due. These don't wait for the async GC pass;
// they assert the *synchronous* preconditions of collection: Destroy() really
// ran (gc_destroyed set) and the known holders really released their refs.

// Dedicated types let the test inspect SSgarbage's queues without confusing
// its objects with mapped station machinery of the same base type.
/obj/machinery/atmospherics/pipe/simple/hidden/supply/fixture_gc_test

/datum/pipeline/fixture_gc_test

/datum/pipe_network/fixture_gc_test

// Destroy a real pipe -> pipeline -> network ownership chain and then yield
// beyond the filter queue.  A retained cycle is moved into GC_QUEUE_CHECK;
// clean ownership vanishes from every queue on the first collection pass.
/datum/unit_test/atmos_topology_collects_without_hard_delete

/datum/unit_test/atmos_topology_collects_without_hard_delete/Run()
	var/turf/test_turf = run_loc_floor_bottom_left ? run_loc_floor_bottom_left : locate(1, 1, 1)
	TEST_ASSERT_NOTNULL(test_turf, "no turf for atmos topology GC test")
	var/obj/machinery/atmospherics/pipe/simple/hidden/supply/fixture_gc_test/pipe = new(test_turf)
	atmos_test_publish_rust_pipenets(list(pipe))
	var/datum/pipeline/line = pipe.parent
	var/datum/pipe_network/network = pipe.return_network()
	TEST_ASSERT_NOTNULL(line, "Rust topology did not materialize a pipeline wrapper")
	TEST_ASSERT_NOTNULL(network, "Rust topology did not materialize a pipenet wrapper")

	qdel(pipe)
	TEST_ASSERT(QDELETED(pipe), "atmos pipe Destroy() did not run")
	TEST_ASSERT(QDELETED(line), "pipeline Destroy() did not run")
	TEST_ASSERT(QDELETED(network), "pipenet Destroy() did not run")
	TEST_ASSERT_NULL(pipe.parent, "destroyed pipe retained its pipeline")
	TEST_ASSERT_NULL(line.network, "destroyed pipeline retained its pipenet")
	TEST_ASSERT_NULL(line.members, "destroyed pipeline retained its pipe members")
	TEST_ASSERT_NULL(network.line_members, "destroyed pipenet retained its pipelines")
	TEST_ASSERT_NULL(network.normal_members, "destroyed pipenet retained its machinery")
	TEST_ASSERT(!(network in SSair.networks), "destroyed pipenet remained in SSair.networks")
	TEST_ASSERT(!(network in SSair.currentrun), "destroyed pipenet remained in SSair.currentrun")

// Explosion teardown is not a one-pipe case: every member may be qdel'd in the
// same tick and each neighbour can already be inside Destroy(). Assert that the
// whole graph loses both directional node references and its shared owners.
/datum/unit_test/atmos_mass_topology_teardown_breaks_all_cycles

/datum/unit_test/atmos_mass_topology_teardown_breaks_all_cycles/Run()
	var/turf/test_turf = run_loc_floor_bottom_left ? run_loc_floor_bottom_left : locate(1, 1, 1)
	var/obj/machinery/atmospherics/pipe/simple/hidden/supply/fixture_gc_test/A = new(test_turf)
	var/obj/machinery/atmospherics/pipe/simple/hidden/supply/fixture_gc_test/B = new(test_turf)
	var/obj/machinery/atmospherics/pipe/simple/hidden/supply/fixture_gc_test/C = new(test_turf)
	rel_set(A, nameof(A.node2), B)
	rel_set(B, nameof(B.node1), A)
	rel_set(B, nameof(B.node2), C)
	rel_set(C, nameof(C.node1), B)
	atmos_test_publish_rust_pipenets(list(A, B, C))
	var/datum/pipeline/line = A.parent
	var/datum/pipe_network/network = A.return_network()
	TEST_ASSERT_NOTNULL(line, "Rust topology did not materialize a shared pipeline wrapper")
	TEST_ASSERT_NOTNULL(network, "Rust topology did not materialize a shared pipenet wrapper")
	qdel(B)
	qdel(A)
	qdel(C)
	TEST_ASSERT(QDELETED(line), "mass pipe deletion retained its shared pipeline")
	TEST_ASSERT(QDELETED(network), "mass pipe deletion retained its shared pipenet")
	TEST_ASSERT_NULL(A.node1, "destroyed first pipe retained node1")
	TEST_ASSERT_NULL(A.node2, "destroyed first pipe retained node2")
	TEST_ASSERT_NULL(B.node1, "destroyed middle pipe retained node1")
	TEST_ASSERT_NULL(B.node2, "destroyed middle pipe retained node2")
	TEST_ASSERT_NULL(C.node1, "destroyed final pipe retained node1")
	TEST_ASSERT_NULL(C.node2, "destroyed final pipe retained node2")

// Deleting a human must Destroy() every organ. The organs list is mutated by
// each organ's own Destroy() (self-removal + children/internal cascades), so a
// live-list iteration in /mob/living/carbon/human/Destroy skipped entries —
// skipped organs kept `owner` set and pinned the whole mob against GC.
/datum/unit_test/human_deletion_destroys_all_organs

/datum/unit_test/human_deletion_destroys_all_organs/Run()
	var/mob/living/carbon/human/H = new(null)
	TEST_ASSERT(length(H.organs), "freshly created human has no external organs")
	var/list/snapshot = H.organs.Copy()
	for(var/obj/item/organ/external/E as anything in H.organs)
		snapshot |= E.held_organs()
	qdel(H)
	TEST_ASSERT(QDELETED(H), "qdel(human) did not run Destroy()")
	for(var/obj/item/organ/O as anything in snapshot)
		TEST_ASSERT(QDELETED(O), "[O.type] was skipped by human deletion (Destroy never ran) — it will pin the mob against GC")
		TEST_ASSERT(isnull(O.owner), "[O.type] kept its owner ref after Destroy()")

// An affliction qdel'd outside cure() must leave its body cleanly: no
// owner/body refs back to the mob, gone from the flat list AND the by-type
// index, and it holds no symptom instances (symptoms are shared singletons
// stored as typepaths, so there is no affliction <-> symptom cycle to break).
/datum/unit_test/affliction_destroy_detaches_from_body

/datum/unit_test/affliction_destroy_detaches_from_body/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/tissue_hypoxia/C = H.body.afflict(/datum/affliction/tissue_hypoxia)
	TEST_ASSERT_NOTNULL(C, "tissue hypoxia could not be afflicted")
	C.roll_symptoms()
	TEST_ASSERT(length(C.active_symptoms), "affliction rolled no symptoms; test is vacuous")
	for(var/symptom_type in C.active_symptoms)
		TEST_ASSERT(ispath(symptom_type, /datum/affliction_symptom), "active_symptoms holds [symptom_type], not a symptom typepath")
	qdel(C)
	TEST_ASSERT(QDELETED(C), "affliction Destroy() did not run")
	TEST_ASSERT(isnull(C.owner), "affliction kept its owner ref after Destroy()")
	TEST_ASSERT(isnull(C.body), "affliction kept its body ref after Destroy()")
	TEST_ASSERT(isnull(C.active_symptoms), "affliction kept its symptoms after Destroy()")
	TEST_ASSERT(!(C in H.body.afflictions), "destroyed affliction is still in the body's list")
	TEST_ASSERT(!H.body.has_affliction(/datum/affliction/tissue_hypoxia), "destroyed affliction is still in the body's type index")

// Items that build an /obj/item/storage/internal must release it on Destroy —
// the un-nulled forward var was the GC pin for 22 leaked internals per run.
/datum/unit_test/internal_storage_released_on_destroy

/datum/unit_test/internal_storage_released_on_destroy/Run()
	// accessory webbing
	var/obj/item/clothing/accessory/storage/webbing/A = new(null)
	var/obj/item/storage/internal/ah = A.hold
	TEST_ASSERT_NOTNULL(ah, "accessory made no internal storage")
	qdel(A)
	TEST_ASSERT(QDELETED(ah), "accessory internal storage not destroyed with its master")
	TEST_ASSERT(isnull(A.hold), "accessory kept its hold ref after Destroy()")
	// PDA storage cartridge
	var/obj/item/cartridge/storage/PC = new(null)
	var/obj/item/storage/internal/ch = PC.hold
	TEST_ASSERT_NOTNULL(ch, "cartridge made no internal storage")
	qdel(PC)
	TEST_ASSERT(QDELETED(ch), "cartridge internal storage not destroyed with its master")
	// e-cig cartridge
	var/obj/item/clothing/mask/smokable/ecig/E = new(null)
	var/obj/item/reagent_containers/ecig_cartridge/ec = E.ec_cartridge
	TEST_ASSERT_NOTNULL(ec, "ecig made no cartridge")
	qdel(E)
	TEST_ASSERT(QDELETED(ec), "ecig cartridge not destroyed with its master")

// Deleting a mob with a shadekin component must leave nothing behind that pins the mob: the shadekin state goes with it, and so do the
// abilities it granted.
/datum/unit_test/shadekin_mob_deletion_leaves_no_hud

/datum/unit_test/shadekin_mob_deletion_leaves_no_hud/Run()
	var/mob/living/carbon/human/H = new(null)
	var/datum/shadekin/SK = H.add_shadekin(/datum/shadekin/phase_only)
	TEST_ASSERT_NOTNULL(SK, "shadekin datum failed to attach")
	qdel(H)
	TEST_ASSERT(QDELETED(H), "mob Destroy() did not run")
	TEST_ASSERT(QDELETED(SK), "shadekin datum was not destroyed with its mob")
	TEST_ASSERT(!length(H.actions), "mob deletion left abilities in the list of the dead mob")

// Deleting a container must Destroy() every item inside it — the base
// /atom/movable/Destroy contents loop had the same live-list skip hazard
// (each member's Destroy pulls it out of contents via moveToNullspace).
/datum/unit_test/container_deletion_destroys_all_contents

/datum/unit_test/container_deletion_destroys_all_contents/Run()
	var/obj/item/storage/box/B = new(null)
	// Ensure a healthy number of members so a skip is very likely to manifest.
	for(var/i in 1 to 6)
		new /obj/item/pen(B)
	var/list/snapshot = B.contents.Copy()
	TEST_ASSERT(length(snapshot) >= 6, "box did not accept its contents")
	qdel(B)
	TEST_ASSERT(QDELETED(B), "box Destroy() did not run")
	for(var/atom/movable/AM as anything in snapshot)
		TEST_ASSERT(QDELETED(AM), "[AM.type] inside a deleted container was skipped by the contents qdel loop")

// A docking console owns its docking port: the port goes with it.
/datum/unit_test/docking_controller_releases_program_aliases

/datum/unit_test/docking_controller_releases_program_aliases/Run()
	var/turf/test_turf = run_loc_floor_bottom_left ? run_loc_floor_bottom_left : locate(1, 1, 1)
	var/obj/machinery/embedded_controller/radio/airlock/docking_port/controller = new(test_turf)
	var/datum/docking_port/port = controller.port
	TEST_ASSERT_NOTNULL(port, "docking controller made no docking port")
	qdel(controller)
	TEST_ASSERT(QDELETED(port), "docking port was not destroyed with its controller")
	TEST_ASSERT_NULL(controller.port, "destroyed controller retained its docking port")

// Integrated-electronics cases and their internal device form an ownership
// pair. Both deletion directions must sever the pair rather than leave the two
// qdel'd objects retaining one another until a hard delete.
/datum/unit_test/electronic_assembly_breaks_device_cycle

/datum/unit_test/electronic_assembly_breaks_device_cycle/Run()
	var/obj/item/assembly/electronic_assembly/case = new(null)
	var/obj/item/electronic_assembly/device/device = case.EA
	TEST_ASSERT_NOTNULL(device, "electronic assembly made no internal device")
	qdel(case)
	TEST_ASSERT(QDELETED(device), "internal electronic device was not destroyed with its case")
	TEST_ASSERT_NULL(case.EA, "destroyed electronic assembly retained its internal device")
	TEST_ASSERT_NULL(device.holder(), "destroyed electronic device retained its case")

// A radio whose frequency was changed must not strand itself in SSradio's
// per-frequency listener list on deletion (registered at old freq, removed at
// new). set_frequency() is the only legal way to retune.
/datum/unit_test/retuned_radio_unregisters_from_ssradio

/datum/unit_test/retuned_radio_unregisters_from_ssradio/Run()
	var/obj/item/radio/headset/R = new(null)
	// Retune the WRONG way a mob subtype used to (direct var write bypasses
	// re-registration)... which is now impossible to test through the public
	// API since callers were fixed — so retune correctly and assert both
	// directions of the registration moved.
	var/datum/radio_frequency/old_freq = SSradio.return_frequency(R.frequency)
	R.set_frequency(ERT_FREQ)
	if(old_freq)
		for(var/list/devices in old_freq.devices)
			TEST_ASSERT(!(R in old_freq.devices[devices]), "retuned radio still registered on its old frequency")
	var/datum/radio_frequency/new_freq = SSradio.return_frequency(ERT_FREQ)
	TEST_ASSERT_NOTNULL(new_freq, "ERT frequency datum missing after retune")
	qdel(R)
	var/found = FALSE
	for(var/filter_key in new_freq.devices)
		if(R in new_freq.devices[filter_key])
			found = TRUE
	TEST_ASSERT(!found, "deleted radio still registered in SSradio listener list — hard GC leak")

// A spent reagent holder (a pill's, a preview mannequin's loadout) deleted its
// reagents through reagent_list, but its reagent_by_id index kept pointing at
// them: every reagent hard-deleted (REF SEARCH found it only in reagent_by_id).
/datum/unit_test/spent_reagent_holder_releases_reagents

/datum/unit_test/spent_reagent_holder_releases_reagents/Run()
	var/datum/reagents/holder = new /datum/reagents(60)
	holder.add_reagent(REAGENT_ID_PARACETAMOL, 10)
	holder.add_reagent(REAGENT_ID_SPACEACILLIN, 10)
	holder.add_reagent(REAGENT_ID_INAPROVALINE, 10)
	var/list/held = holder.reagent_list.Copy()
	TEST_ASSERT_EQUAL(length(held), 3, "the holder took all three reagents")
	spent(holder)
	TEST_ASSERT(QDELETED(holder), "the holder is gone")
	for(var/datum/reagent/R as anything in held)
		TEST_ASSERT(QDELETED(R), "[R.type] died with its holder")
		TEST_ASSERT(!(R in holder.reagent_list), "[R.type] left reagent_list")
		TEST_ASSERT(holder.reagent_by_id[R.id] != R, "the deleted holder's id index still holds [R.type]: it hard-deletes")

// A reagent deleted on its own leaves a live holder's id index too.
/datum/unit_test/deleted_reagent_leaves_live_holder_index

/datum/unit_test/deleted_reagent_leaves_live_holder_index/Run()
	var/datum/reagents/holder = new /datum/reagents(60)
	holder.add_reagent(REAGENT_ID_PARACETAMOL, 10)
	holder.add_reagent(REAGENT_ID_SPACEACILLIN, 10)
	var/datum/reagent/R = holder.reagent_by_id[REAGENT_ID_PARACETAMOL]
	TEST_ASSERT_NOTNULL(R, "paracetamol is indexed")
	qdel(R)
	TEST_ASSERT(!(R in holder.reagent_list), "the deleted reagent left reagent_list")
	TEST_ASSERT_NULL(holder.reagent_by_id[REAGENT_ID_PARACETAMOL], "the live holder's id index still holds the deleted reagent")
	TEST_ASSERT(!holder.has_reagent(REAGENT_ID_PARACETAMOL), "has_reagent() sees the deleted reagent")
	TEST_ASSERT(holder.has_reagent(REAGENT_ID_SPACEACILLIN), "the other reagent stays")
	qdel(holder)

/// Refuses an unforced qdel(): a kept thing whose verb recorded a caused ending.
/datum/gc_kept

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/gc_kept)

// A caused ending (ended_with(thing, screen)) on a thing that refuses deletion
// never reaches ending_begin(), so its ending_causes entry stayed forever and
// held its `by` (a HUD screen object): the screen hard-deleted.
/datum/unit_test/refused_ending_drops_its_cause

/datum/unit_test/refused_ending_drops_its_cause/Run()
	var/datum/gc_kept/kept = new
	var/atom/movable/screen/by = new
	set_global(nameof(GLOB.lifecycle_keep_expected), TRUE) // this test checks the refusal itself
	ended_with(kept, by)
	set_global(nameof(GLOB.lifecycle_keep_expected), FALSE)
	TEST_ASSERT(!QDELETED(kept), "the kept thing refused the delete")
	TEST_ASSERT(!(kept in ending_causes), "the refused ending's cause stays in ending_causes, holding its `by`")
	qdel(by)
	qdel(kept, TRUE)
	TEST_ASSERT(QDELETED(kept), "a forced qdel() ends it")

/// A holder that keeps a deleted datum alive, the leak the check pass is for.
/datum/gc_leak_holder
	var/datum/gc_leak_subject/kept

/datum/gc_leak_subject

// A deleted datum something still references is a leak: the check pass counts and logs it by type and does not hard-delete it, so the
// holder still reads a datum (not a freed null) afterwards.
/datum/unit_test/gc_leak_is_counted_not_hard_deleted

/datum/unit_test/gc_leak_is_counted_not_hard_deleted/Run()
	var/datum/system/garbage/G = SSgarbage
	var/list/saved_timeouts = G.collection_timeout
	var/saved_limit = Kernel.current_ticklimit
	// Finish the collector's pending cut without expiring the entire world's
	// deletion backlog. A search for an unrelated leak ends a check pass early.
	G.collection_timeout = list(INFINITY, INFINITY, INFINITY)
	G.HandleQueue(GC_QUEUE_FILTER)
	var/list/saved_queues = G.queues
	G.queues = list(list(), list(), list())
	G.collection_timeout = list(-1, -1, -1) // only the fixture is due
	Kernel.current_ticklimit = 1000000 // the passes run to the end of their queues, not to this tick's budget
	var/datum/gc_leak_holder/holder = new
	holder.kept = new
	var/datum/gc_leak_subject/subject = holder.kept
	qdel(subject)
	TEST_ASSERT(QDELETED(subject), "the subject was destroyed")
	G.HandleQueue(GC_QUEUE_FILTER)
	G.HandleQueue(GC_QUEUE_CHECK)
	G.HandleQueue(GC_QUEUE_HARDDELETE)
	G.queues = saved_queues
	G.collection_timeout = saved_timeouts
	Kernel.current_ticklimit = saved_limit
	var/datum/qdel_item/I = G.items[/datum/gc_leak_subject]
	TEST_ASSERT_NOTNULL(I, "the type has a qdel item")
	TEST_ASSERT(I.leaks >= 1, "the still-referenced subject was counted as a leak ([I.leaks])")
	TEST_ASSERT_EQUAL(I.hard_deletes, 0, "a leak is not hard-deleted")
	TEST_ASSERT(!isnull(holder.kept), "the holder still reads the subject: it was not freed under it")
	holder.kept = null

// The radio system watches a listening device once, however many frequencies it joined; destroyed, it leaves all of them.
/datum/unit_test/radio_device_on_two_frequencies_leaves_both

/datum/unit_test/radio_device_on_two_frequencies_leaves_both/Run()
	var/obj/item/radio/headset/R = new(null)
	SSradio.add_object(R, ERT_FREQ)
	SSradio.add_object(R, DTH_FREQ)
	TEST_ASSERT_EQUAL(length(SSradio.listening[num2text(slot_known(R), 12)]), length(SSradio.listening[num2text(slot_known(R), 12)] | list("[ERT_FREQ]", "[DTH_FREQ]")), "the system records both frequencies the device joined")
	SSradio.remove_object(R, DTH_FREQ)
	TEST_ASSERT(("[ERT_FREQ]" in SSradio.listening[num2text(slot_known(R), 12)]) && !("[DTH_FREQ]" in SSradio.listening[num2text(slot_known(R), 12)]), "leaving one frequency keeps the other")
	SSradio.add_object(R, DTH_FREQ)
	var/handle = num2text(slot_known(R), 12)
	qdel(R)
	TEST_ASSERT(!(handle in SSradio.listening), "a destroyed device keeps no membership record")
	for(var/freq in list(ERT_FREQ, DTH_FREQ))
		var/datum/radio_frequency/F = SSradio.return_frequency(freq)
		for(var/filter_key in F.devices)
			TEST_ASSERT(!(R in F.devices[filter_key]), "a destroyed device is still listening on [freq]")
