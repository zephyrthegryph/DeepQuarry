// Timers owned by a turf (code/engine/time/records.dm: sched_resolve(), scheduler_record_of()). A turf has no slot: its scheduler record names
// it by its text handle (its key, then "#generation" on a released level or a backing slot). sched_resolve() read slot numbers only from
// 2026-11-05 (51057574524) until this fix, so no timer owned by a turf was ever armed: wet floors and snow never dried. These tests hold that a
// turf's after() and every() run, that ChangeTurf() takes the old turf's timers with it, and that a timer of a turf whose level or backing slot
// was released never runs on the turf's next occupant, whose own timers do. Generations are bumped through their handle half only (never
// relation_drop_z(), which would clear the harness's views) and put back before any assertion.

GLOBAL_VAR_INIT(turf_timer_probe_hits, 0) //: num

/proc/turf_timer_probe_hit() as null
	GLOB.turf_timer_probe_hits++

/// A floor whose type runs an every() of its own.
/turf/simulated/floor/turf_timer_probe

CAPABILITIES(/turf/simulated/floor/turf_timer_probe)
	every(1 SECOND, then(PROC_REF(probe_tick)))

/turf/simulated/floor/turf_timer_probe/proc/probe_tick(datum/act/timer/A) as null
	GLOB.turf_timer_probe_hits++

/// Puts the tile at x, y, z back to `original_type` (a test that changed it).
/proc/turf_timer_test_restore(x as num, y as num, z as num, original_type /*: path */) as null
	var/turf/current = locate(x, y, z)
	if(current && current.type != original_type)
		current.ChangeTurf(original_type)

/// after() owned by a turf fires, plain and keyed (the wet floor's form), and the turf's record resolves its owner.
/datum/unit_test/turf_timer_after_fires/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	set_global(nameof(GLOB.turf_timer_probe_hits), 0) // restored at teardown
	var/turf/T = test_floor()
	TEST_ASSERT(after(T, 1 SECOND, GLOBAL_PROC_REF(turf_timer_probe_hit)), "a timer on a turf is scheduled")
	TEST_ASSERT(after(T, 2 SECONDS, GLOBAL_PROC_REF(turf_timer_probe_hit), key = "turf_timer_probe"), "a keyed timer on a turf is scheduled")
	TEST_ASSERT_EQUAL(T.sched_rec?.owner(), T, "the turf's record resolves its owner (handle [T.sched_rec?.owner_h])")
	TEST_ASSERT(deadline_deadline_pending(T, definition_registry().timer_behaviour), "and its soonest timer is armed on the wheel")
	TEST_ASSERT(after_pending(T, "turf_timer_probe"), "the keyed timer is pending")
	test_time(3 SECONDS)
	TEST_ASSERT_EQUAL(GLOB.turf_timer_probe_hits, 2, "both timers owned by the turf fired")
	TEST_ASSERT(!after_pending(T, "turf_timer_probe"), "the keyed timer is spent")
	TEST_ASSERT(GLOB.timers_turf_armed > 0, "turf timer armings are counted ([GLOB.timers_turf_armed])")

/// A type-level every() on a turf runs on the turf's own clock; ChangeTurf() takes it (and every timer of the old turf) with the old turf.
/datum/unit_test/turf_timer_every_fires/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	set_global(nameof(GLOB.turf_timer_probe_hits), 0) // restored at teardown
	var/turf/T = test_floor()
	var/x = T.x
	var/y = T.y
	var/z = T.z
	var/original_type = T.type
	defer_cleanup(null, GLOBAL_PROC_REF(turf_timer_test_restore), x, y, z, original_type)
	var/turf/probe = T.ChangeTurf(/turf/simulated/floor/turf_timer_probe)
	TEST_ASSERT(istype(probe, /turf/simulated/floor/turf_timer_probe), "the tile is the probe floor")
	after(probe, 30 SECONDS, GLOBAL_PROC_REF(turf_timer_probe_hit)) // a plain timer of this turf, due after the change back
	test_time(4.5 SECONDS)
	var/ran = GLOB.turf_timer_probe_hits
	var/datum/scheduler_record/old_rec = probe.sched_rec
	turf_timer_test_restore(x, y, z, original_type)
	var/turf/back = locate(x, y, z)
	var/rec_after_change = back.sched_rec
	test_time(30 SECONDS)
	var/after_change = GLOB.turf_timer_probe_hits - ran
	TEST_ASSERT(ran >= 3, "the turf's every() ran each second ([ran] runs in 4.5 s)")
	TEST_ASSERT_EQUAL(back.type, original_type, "the tile was changed back")
	TEST_ASSERT(old_rec?.torn_down, "the old turf's record was torn down by ChangeTurf()")
	TEST_ASSERT(rec_after_change != old_rec, "the changed turf does not hold the old one's record")
	TEST_ASSERT_EQUAL(after_change, 0, "neither the every() nor the old turf's timer ran after ChangeTurf()")

/// A timer of a turf whose level was released never runs, on the cached plain handle's path; the turf's next occupant gets a fresh record and
/// its timer runs.
/datum/unit_test/turf_timer_stale_level/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	set_global(nameof(GLOB.turf_timer_probe_hits), 0) // restored at teardown
	var/turf/T = test_floor()
	var/z = T.z
	var/stale_before = GLOB.sched_stale_turf_records
	after(T, 1 SECOND, GLOBAL_PROC_REF(turf_timer_probe_hit))
	var/datum/scheduler_record/old_rec = T.sched_rec
	relation_z_generation_bump(z) // the level's release, handle half
	test_time(2 SECONDS)
	var/stale_runs = GLOB.turf_timer_probe_hits
	var/stale_owner = old_rec.owner()
	var/next_scheduled = after(T, 1 SECOND, GLOBAL_PROC_REF(turf_timer_probe_hit))
	var/datum/scheduler_record/next_rec = T.sched_rec
	var/next_owner = next_rec?.owner()
	var/next_handle = next_rec?.owner_h
	test_time(2 SECONDS)
	var/next_runs = GLOB.turf_timer_probe_hits
	GLOB.z_generations[z]-- // the test map's level was not really released
	scheduler_record_of(T) // the test occupant's record goes with the generation put back
	TEST_ASSERT_EQUAL(stale_runs, 0, "the released level's timer did not run")
	TEST_ASSERT_NULL(stale_owner, "its record names nobody")
	TEST_ASSERT(next_scheduled && next_rec != old_rec, "the next occupant's timer is on a fresh record")
	TEST_ASSERT(old_rec.torn_down, "the stale record was torn down")
	TEST_ASSERT_EQUAL(next_owner, T, "the fresh record names the turf ([next_handle])")
	TEST_ASSERT(findtext(next_handle, "#"), "by a handle that carries the level's generation ([next_handle])")
	TEST_ASSERT_EQUAL(next_runs, 1, "the next occupant's timer ran")
	TEST_ASSERT(GLOB.sched_stale_turf_records - stale_before >= 1, "the stale record drop is counted")
	TEST_ASSERT_EQUAL(T.sched_rec?.owner(), T, "with the generation put back the turf's record names it")

/// A timer of a turf on a backing slot that was released never runs on the slot's next occupant. The test level is made a split level for the
/// test (its level generation at least 1, as relation_slot_split() leaves it) and put back.
/datum/unit_test/turf_timer_stale_slot/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	set_global(nameof(GLOB.turf_timer_probe_hits), 0) // restored at teardown
	var/turf/T = test_floor()
	var/z = T.z
	var/list/spans = GLOB.z_slot_spans
	var/list/slot_gens = GLOB.z_slot_generations
	var/spans_len = length(spans)
	var/gens_len = length(slot_gens)
	var/old_span = z <= spans_len ? spans[z] : null
	TEST_ASSERT_NULL(old_span, "the test level is not split already")
	// Split, handle half: the level's generation moves on and the level takes slots of 8 tiles.
	relation_z_generation_bump(z)
	if(spans_len < z)
		spans.len = z
	if(gens_len < z)
		slot_gens.len = z
	spans[z] = 8
	slot_gens[z] = alist()
	var/slot = relation_slot_index(T.x, T.y, z)
	after(T, 1 SECOND, GLOBAL_PROC_REF(turf_timer_probe_hit))
	var/handle_split = T.sched_rec?.owner_h
	var/armed_split = T.sched_rec?.owner() == T
	var/alist/by_slot = slot_gens[z]
	by_slot[slot] = 1 // the slot's release, handle half
	test_time(2 SECONDS)
	var/stale_runs = GLOB.turf_timer_probe_hits
	after(T, 1 SECOND, GLOBAL_PROC_REF(turf_timer_probe_hit))
	var/handle_next = T.sched_rec?.owner_h
	test_time(2 SECONDS)
	var/next_runs = GLOB.turf_timer_probe_hits
	// Put the level back as it was.
	spans[z] = null
	slot_gens[z] = null
	spans.len = spans_len
	slot_gens.len = gens_len
	GLOB.z_generations[z]--
	scheduler_record_of(T)
	TEST_ASSERT(slot > 0, "the test floor is on a whole slot ([T.x],[T.y])")
	TEST_ASSERT(armed_split, "on a split level the turf's record names it ([handle_split])")
	TEST_ASSERT_EQUAL(stale_runs, 0, "the released slot's timer did not run")
	TEST_ASSERT(handle_next != handle_split, "the slot's next occupant has another handle ([handle_split] -> [handle_next])")
	TEST_ASSERT_EQUAL(next_runs, 1, "and its timer ran")
	TEST_ASSERT_EQUAL(T.sched_rec?.owner(), T, "with the level put back the turf's record names it")

/// The boot census: what turf timers the round started with now that they run. Every live turf record with pending timers has its soonest timer
/// armed; the counts (records, pending timers, stale records of released levels, by type and handler) are logged so a flood is visible.
/datum/unit_test/turf_timer_boot_census/Run()
	var/records = 0
	var/with_timers = 0
	var/pending = 0
	var/stale = 0
	var/unarmed = 0
	var/list/by_kind /*: list(text = num) */ = list()
	var/datum/scheduled_behaviour/B = definition_registry().timer_behaviour
	for(var/turf/T in world)
		var/datum/scheduler_record/rec = T.sched_rec
		if(!rec)
			continue
		records++
		var/n = length(rec.timers) / SCHED_TIMER_STRIDE
		if(!n)
			continue
		with_timers++
		pending += n
		if(rec.owner() != T)
			stale++
			continue
		if(!deadline_deadline_pending(T, B))
			unarmed++
		for(var/i in 1 to length(rec.timers) step SCHED_TIMER_STRIDE)
			var/kind = "[T.type] [rec.timers[i + 2]]"
			by_kind[kind] = (by_kind[kind] || 0) + 1
	var/list/lines = list()
	for(var/kind in by_kind)
		lines += "[kind]: [by_kind[kind]]"
	log_world("TURF TIMER CENSUS: [records] turf record(s), [with_timers] with timers, [pending] timer(s) pending, [stale] stale, [unarmed] unarmed; [GLOB.timers_turf_armed] turf timer arming(s) since boot. [jointext(lines, "; ")]")
	TEST_ASSERT_EQUAL(unarmed, 0, "every live turf record with pending timers has its soonest one armed")

/// IS_CARDINAL() takes an expression whole: an unparenthesised `x` read `a | 0` as `a | (0 & (a | -1))` and `a | a` as `a | (a & (a | (a - 1)))`.
/datum/unit_test/is_cardinal_parenthesises/Run()
	var/east = EAST
	var/north = NORTH
	var/none = 0
	TEST_ASSERT(IS_CARDINAL(east | none), "EAST | 0 is cardinal")
	TEST_ASSERT(IS_CARDINAL(north | north), "NORTH | NORTH is cardinal")
	TEST_ASSERT(IS_CARDINAL(east & (east | north)), "a masked cardinal is cardinal")
	TEST_ASSERT(!IS_CARDINAL(east | north), "NORTHEAST is not")
	TEST_ASSERT(!IS_CARDINAL(north + east), "NORTH + EAST is not")
	TEST_ASSERT(IS_CARDINAL(north + north), "NORTH + NORTH (SOUTH) is")
	for(var/d in GLOB.cardinal)
		TEST_ASSERT(IS_CARDINAL(d), "[d] is cardinal")
	for(var/d in GLOB.cornerdirs)
		TEST_ASSERT(!IS_CARDINAL(d), "[d] is not")
