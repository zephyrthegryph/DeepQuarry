/// The boot phase timers (code/engine/kernel/boot_phase.dm): a phase between BEGIN and END adds its elapsed time and one call, and does
/// nothing while the timers are off.
/datum/unit_test/boot_phase_timers_accumulate

/datum/unit_test/boot_phase_timers_accumulate/Run()
	var/was_on = GLOB.boot_phase_on
	var/list/saved_us = GLOB.boot_phase_us.Copy()
	var/list/saved_calls = GLOB.boot_phase_calls.Copy()
	var/list/saved_types = GLOB.boot_phase_type_us.Copy()
	GLOB.boot_phase_on = FALSE
	BOOT_PHASE_BEGIN(bp_off)
	BOOT_PHASE_END(bp_off, "fixture_test_key: off", null)
	TEST_ASSERT(isnull(GLOB.boot_phase_calls["fixture_test_key: off"]), "a phase recorded while the timers were off")
	GLOB.boot_phase_on = TRUE
	for(var/i in 1 to 3)
		BOOT_PHASE_BEGIN(bp_on)
		BOOT_PHASE_END(bp_on, "fixture_test_key: on", null)
	TEST_ASSERT_EQUAL(GLOB.boot_phase_calls["fixture_test_key: on"], 3, "three timed phases count three calls")
	TEST_ASSERT(GLOB.boot_phase_us["fixture_test_key: on"] >= 0, "a phase's time is never negative")
	var/obj/item/probe = new /obj/item(null)
	BOOT_PHASE_BEGIN(bp_typed)
	BOOT_PHASE_END(bp_typed, "fixture_test_key: typed", probe)
	var/list/by_type = GLOB.boot_phase_type_us["fixture_test_key: typed"]
	TEST_ASSERT(islist(by_type) && !isnull(by_type[probe.type]), "a phase run for an atom is also counted under its type")
	qdel(probe)
	GLOB.boot_phase_on = was_on
	GLOB.boot_phase_us = saved_us
	GLOB.boot_phase_calls = saved_calls
	GLOB.boot_phase_type_us = saved_types

/// The boot split (code/engine/kernel/boot_phase.dm): the boot map load filled a row per kind of atom it scanned, with its atom count, and a row per
/// step of closing the load frame; the logged line names every row and the total, and a lazy system init that ran inside the load is named in it.
/datum/unit_test/atoms_boot_split_filled

/datum/unit_test/atoms_boot_split_filled/Run()
	var/list/split = GLOB.atoms_boot_split
	TEST_ASSERT(!isnull(split["turfs"]) && split["turfs"] >= 0, "the boot map load timed the turfs it initialized")
	TEST_ASSERT(GLOB.atoms_boot_split_counts["turfs"] > 0, "the boot split counted the turfs the map scan initialized")
	for(var/step in list("relation index flush", "stat settles", "machine power binds", "decl and heat binds", "after_init entries", "queued deletions"))
		TEST_ASSERT(!isnull(split[step]), "the boot split has no row for the frame's closing step '[step]'")
	var/total = 0
	for(var/step in split)
		TEST_ASSERT(split[step] >= 0, "the boot split row '[step]' is negative")
		total += split[step]
	var/line = atoms_boot_split_text(list())
	TEST_ASSERT(findtext(line, "turfs ") && findtext(line, "after_init entries ") && findtext(line, "total [round(total / 1000000, 0.01)]s"), "the logged split line misses a row or its total: [line]")
	// A lazy init recorded after the snapshot is named; one recorded before it is not.
	var/list/saved = lazy_system_init_ds?.Copy()
	if(!lazy_system_init_ds)
		lazy_system_init_ds = list()
	lazy_system_init_ds["fixture_test_key lazy system"] += 5
	var/list/before = lazy_system_init_ds.Copy()
	TEST_ASSERT(!findtext(atoms_boot_split_text(before), "fixture_test_key lazy system"), "a lazy init that ran before the load is named in its split")
	lazy_system_init_ds["fixture_test_key lazy system"] += 12
	TEST_ASSERT(findtext(atoms_boot_split_text(before), "fixture_test_key lazy system 1.2s"), "a lazy init that ran inside the load is not named with its own seconds")
	lazy_system_init_ds = saved
