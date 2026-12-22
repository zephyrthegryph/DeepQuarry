// Unit tests for the Rust world on the scheduler (code/engine/time/world_watches.dm,
// object_model_core.md §4.8): cancel, merged wakes, once per tick, owner deletion,
// lanes and the wake budget, watches through the Rust bind (probe and gas domains),
// diagnostics and the wake-test helper.

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/// Waits `ticks` MC ticks (SSbehaviours runs the scheduler, and so the world step, every tick).
/proc/test_ticks(ticks as num) as null
	sleep(world.tick_lag * ticks)

/**
 * Waits, a tick at a time and for at most `max_ticks`, until `D.get_var_by_name(var_name)` is truthy (a non-empty list
 * counts). A world watch's wake is delivered by the kernel's urgent phase, which a loaded world (sharded test
 * boots, overrun ticks) can skip for several ticks, so a positive assertion waits for the delivery itself
 * instead of guessing a tick count with test_ticks(). Returns whether it arrived.
 */
/proc/test_wait_for(datum/D, var_name as text, max_ticks = 60 as num) as num
	for(var/attempt in 1 to max_ticks)
		if(test_has_arrived(D.get_var_by_name(var_name)))
			return TRUE
		sleep(world.tick_lag)
	return test_has_arrived(D.get_var_by_name(var_name))

/proc/test_has_arrived(value) as num
	return islist(value) ? length(value) > 0 : !!value

/// A test probe entity (a Probe component, verdigris/ffi/src/sched.rs) by a test's own
/// number, created on first use.
/proc/world_test_probe(cell as num)
	var/static/list/probes = list()
	var/entity = probes["[cell]"]
	if(!entity || !vg_component_has(entity, VG_KIND_PROBE))
		entity = vg_component_bind(0, VG_KIND_PROBE, list())
		probes["[cell]"] = entity
	return entity

/proc/world_test_probe_set(cell as num, kpa as num, kelvin as num) as null
	var/entity = world_test_probe(cell)
	vg_component_set(entity, VG_KIND_PROBE, VG_PROBE_FIELD_KPA, -1, kpa)
	vg_component_set(entity, VG_KIND_PROBE, VG_PROBE_FIELD_KELVIN, -1, kelvin)

#define WORLD_PROBE(cell) WORLD_HANDLE(VG_KIND_PROBE, world_test_probe(cell))
#define WORLD_TEST_WAKE TYPE_PROC_REF(/datum/world_test_subscriber, on_world_wake)

/**
 * The wake test for any world-watch owner: with its input held steady `D` must stay
 * asleep, and after `change` runs it must wake within `ticks`. Returns null on success or
 * the failure. Settles for `ticks` first (a Band watch reports its starting band).
 */
/proc/world_wake_test(datum/D, datum/callback/change, ticks = 4 as num) as text
	world_wake_trace(D)
	test_ticks(ticks)
	var/before = world_wake_traced(D)
	test_ticks(ticks)
	if(world_wake_traced(D) != before)
		world_wake_untrace(D)
		return "[D.type] woke while its input held steady"
	change.Invoke()
	// Positive: wait for the wake itself (bounded), not a guessed tick count.
	TEST_WAIT_UNTIL(world_wake_traced(D) != before, max(ticks, 30))
	var/after = world_wake_traced(D)
	world_wake_untrace(D)
	if(after == before)
		return "[D.type] did not wake after its input changed"
	return null

/// Whether every subscriber in `subs` has been woken at least once.
/proc/test_all_woken(list/subs) as num
	for(var/datum/world_test_subscriber/S as anything in subs)
		if(!length(S.wakes))
			return FALSE
	return TRUE

/// Records every wake: list(reason, source, source_kind, step tick, previous step tick, lane).
/datum/world_test_subscriber
	var/list/wakes = list()
	/// Change probe cell `republish_cell`'s pressure this many more times from the wake (each change a new value, past the hysteresis).
	var/republish = 0
	var/republish_cell //: num|null

/datum/world_test_subscriber/proc/on_world_wake(datum/native_watch/world/watch, reason as text, source, source_kind as text) as null
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	wakes += list(list(reason, source, source_kind, sched.world_step_tick, sched.world_previous_step_tick, watch.lane))
	if(republish > 0)
		republish--
		world_test_probe_set(republish_cell, 200 + 100 * (3 - republish), 293)

/// A sensed band change: list(band, was).
/datum/world_test_subscriber/proc/on_band(band as num, was as num) as null
	wakes += list(list(band, was))

/// Several changes landing in one tick merge into one wake.
/datum/unit_test/world_wakes_merge

/datum/unit_test/world_wakes_merge/Run()
	world_test_probe_set(70, 100, 293)
	test_ticks(2)
	var/datum/world_test_subscriber/S = allocate(/datum/world_test_subscriber)
	var/datum/native_watch/world/W = world_watch_changed(S, WORLD_PROBE(70), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
	test_ticks(2)
	world_test_probe_set(70, 110, 293)
	world_test_probe_set(70, 120, 293)
	world_test_probe_set(70, 130, 293)
	TEST_WAIT_UNTIL(length(S.wakes) >= 1, 60)
	test_ticks(3) // a wake that failed to merge would be a second one
	TEST_ASSERT_EQUAL(length(S.wakes), 1, "merged wakes")
	var/list/wake = S.wakes[1]
	TEST_ASSERT(wake[1] & CH_BIT(CH_PROBE_PRESSURE), "merged reason lacks the pressure bit")
	qdel(W)

/// A watch is woken at most once per tick, even when it changes its own input from the wake.
/datum/unit_test/world_once_per_tick

/datum/unit_test/world_once_per_tick/Run()
	world_test_probe_set(71, 100, 293)
	test_ticks(2)
	var/datum/world_test_subscriber/S = allocate(/datum/world_test_subscriber)
	S.republish = 3
	S.republish_cell = 71
	var/datum/native_watch/world/W = world_watch_changed(S, WORLD_PROBE(71), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
	test_ticks(2)
	world_test_probe_set(71, 200, 293)
	TEST_WAIT_UNTIL(length(S.wakes) >= 4, 80)
	test_ticks(3) // a fifth wake would be a double wake
	TEST_ASSERT_EQUAL(length(S.wakes), 4, "one wake per change round")
	var/list/ticks = list()
	for(var/list/wake as anything in S.wakes)
		TEST_ASSERT(!(wake[4] in ticks), "woken twice in step [wake[4]]")
		ticks += wake[4]
	qdel(W)

/// A cancelled watch is never woken, and its Rust subscription is gone.
/datum/unit_test/world_cancel

/datum/unit_test/world_cancel/Run()
	world_test_probe_set(72, 100, 293)
	test_ticks(2)
	var/datum/world_test_subscriber/S = allocate(/datum/world_test_subscriber)
	var/datum/native_watch/world/W = world_watch_changed(S, WORLD_PROBE(72), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
	var/handle = W.handle
	TEST_ASSERT_EQUAL(vg_world_subscriptions(handle), 1, "a new watch has one subscription")
	qdel(W)
	TEST_ASSERT_EQUAL(vg_world_subscriptions(handle), 0, "a cancelled watch kept its subscription")
	world_test_probe_set(72, 200, 293)
	test_ticks(4)
	TEST_ASSERT_EQUAL(length(S.wakes), 0, "woke after cancelling")

/// A deleted owner is never called: its watch is dropped (and freed) at its next wake.
/datum/unit_test/world_owner_deleted

/datum/unit_test/world_owner_deleted/Run()
	world_test_probe_set(73, 100, 293)
	test_ticks(2)
	var/datum/world_test_subscriber/S = new
	var/datum/native_watch/world/W = world_watch_changed(S, WORLD_PROBE(73), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
	var/handle = W.handle
	test_ticks(2)
	qdel(S)
	world_test_probe_set(73, 200, 293)
	TEST_WAIT_UNTIL(!W.handle, 60) // the watch is dropped when its wake is delivered
	test_ticks(2)
	TEST_ASSERT_EQUAL(length(S.wakes), 0, "a deleted owner was woken")
	TEST_ASSERT(!W.handle, "a watch whose owner is gone was kept")
	TEST_ASSERT_EQUAL(vg_world_subscriptions(handle), 0, "a dropped watch left its subscription in Rust")

/// Wakes run on their watch's lane: urgent ones ignore the budget, the rest spread over ticks.
/datum/unit_test/world_lanes_and_budget

/datum/unit_test/world_lanes_and_budget/Run()
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	world_test_probe_set(74, 100, 293)
	test_ticks(2)
	var/old_budget = sched.world_budget
	sched.world_budget = 2
	var/list/watches = list()
	var/list/normal = list()
	for(var/i in 1 to 6)
		var/datum/world_test_subscriber/S = allocate(/datum/world_test_subscriber)
		watches += world_watch_changed(S, WORLD_PROBE(74), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
		normal += S
	var/list/urgent = list()
	for(var/i in 1 to 4)
		var/datum/world_test_subscriber/S = allocate(/datum/world_test_subscriber)
		watches += world_watch_changed(S, WORLD_PROBE(74), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE, LANE_URGENT)
		urgent += S
	test_ticks(2)
	world_test_probe_set(74, 200, 293)
	// Six normal wakes at two per tick take three ticks; wait for all ten deliveries (bounded).
	TEST_WAIT_UNTIL(test_all_woken(normal) && test_all_woken(urgent), 80)
	sched.world_budget = old_budget
	var/first_urgent_tick
	for(var/datum/world_test_subscriber/S as anything in urgent)
		TEST_ASSERT_EQUAL(length(S.wakes), 1, "urgent wakes")
		var/list/wake = S.wakes[1]
		TEST_ASSERT_EQUAL(wake[6], LANE_URGENT, "an urgent watch ran on lane [wake[6]]")
		if(isnull(first_urgent_tick))
			first_urgent_tick = wake[4]
		TEST_ASSERT_EQUAL(wake[4], first_urgent_tick, "urgent wakes were spread over ticks")
	// Per step: at most the budget times the ticks it covers (skipped ticks carry over).
	var/list/per_step = list()
	var/list/allowed = list()
	for(var/datum/world_test_subscriber/S as anything in normal)
		TEST_ASSERT_EQUAL(length(S.wakes), 1, "normal wakes")
		if(!length(S.wakes))
			continue
		var/list/wake = S.wakes[1]
		TEST_ASSERT_EQUAL(wake[6], LANE_SIMULATION, "a default watch ran on lane [wake[6]]")
		per_step["[wake[4]]"]++
		allowed["[wake[4]]"] = 2 * clamp(wake[4] - wake[5], 1, 8)
	for(var/step in per_step)
		TEST_ASSERT(per_step[step] <= allowed[step], "[per_step[step]] normal wakes in step [step], over its budget [allowed[step]]")
	for(var/datum/native_watch/W as anything in watches)
		qdel(W)

/// A change watch crosses the Rust bind: it respects hysteresis and never fires at registration (threshold, band and difference conditions are
/// sensing now: sense_tests.dm).
/datum/unit_test/world_probe_watches

/datum/unit_test/world_probe_watches/Run()
	world_test_probe_set(50, 100, 293)
	test_ticks(2) // settle the new cell; nothing is asserted on it
	var/datum/world_test_subscriber/changed = allocate(/datum/world_test_subscriber)
	var/datum/native_watch/world/W = world_watch_changed(changed, WORLD_PROBE(50), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
	test_ticks(3)
	TEST_ASSERT_EQUAL(length(changed.wakes), 0, "Changed fired at registration")
	world_test_probe_set(50, 100.2, 293) // inside the 0.5 kPa hysteresis
	test_ticks(3)
	TEST_ASSERT_EQUAL(length(changed.wakes), 0, "Changed fired inside its hysteresis")
	world_test_probe_set(50, 110, 293)
	TEST_WAIT_UNTIL(length(changed.wakes) >= 1, 60)
	TEST_ASSERT_EQUAL(length(changed.wakes), 1, "Changed wakes")
	var/list/wake = changed.wakes[1]
	TEST_ASSERT(wake[1] & CH_BIT(CH_PROBE_PRESSURE), "Changed reason [wake[1]] lacks the pressure bit")
	TEST_ASSERT_EQUAL(wake[2], world_test_probe(50), "a watch wake's source is the watched entity")
	test_ticks(3)
	TEST_ASSERT_EQUAL(length(changed.wakes), 1, "woke while holding steady")
	qdel(W)

/// Wakes are counted by owner type (bounded) and reach the profiler and the Rust metrics.
/datum/unit_test/world_diagnostics

/datum/unit_test/world_diagnostics/Run()
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	var/datum/world_test_subscriber/S = allocate(/datum/world_test_subscriber)
	world_test_probe_set(75, 100, 293)
	test_ticks(2)
	var/datum/native_watch/world/W = world_watch_changed(S, WORLD_PROBE(75), CH_BIT(CH_PROBE_PRESSURE), WORLD_TEST_WAKE)
	test_ticks(2)
	world_test_probe_set(75, 200, 293)
	TEST_WAIT_UNTIL(length(S.wakes) >= 1, 60)
	qdel(W)
	var/list/diagnostics = world_diagnostics()
	var/list/by_type = diagnostics["wakes_by_type"]
	TEST_ASSERT(by_type["[S.type]"] >= 1, "the wake is not counted by type")
	TEST_ASSERT(diagnostics["rust"]["wakes_delivered"] >= 1, "Rust wake counts are missing")
	var/list/rust = verdigris_metrics_list()
	TEST_ASSERT(!isnull(rust["world_sched.wakes_delivered"]), "world scheduler metrics are not in verdigris_metrics")
	// Bounded: once full, new types count under "other".
	var/list/saved = sched.world_wakes_by_type
	var/list/full = list()
	for(var/i in 1 to SCHED_MAX_STAT_TYPES)
		full["filler [i]"] = 1
	sched.world_wakes_by_type = full
	sched.world_count(/datum/unit_test)
	sched.world_wakes_by_type = saved
	TEST_ASSERT(!full[/datum/unit_test], "the wake table grew past its bound")
	TEST_ASSERT(full["other"], "overflow was not counted under other")

/// An owner that watches a probe cell's pressure: the wake-test helper's example.
/datum/world_test_gauge
	var/last_pressure //: num|null
	var/datum/native_watch/world/watch

CAPABILITIES(/datum/world_test_gauge)
	owns_one(nameof(watch))

/datum/world_test_gauge/New(cell as num)
	rel_set(src, nameof(watch), world_watch_changed(src, WORLD_PROBE(cell), CH_BIT(CH_PROBE_PRESSURE), PROC_REF(on_pressure)))



/datum/world_test_gauge/proc/on_pressure(datum/native_watch/world/W, reason as text, source, source_kind as text) as null
	last_pressure = source

/datum/unit_test/world_wake_test_helper

/datum/unit_test/world_wake_test_helper/Run()
	world_test_probe_set(60, 100, 293)
	var/datum/world_test_gauge/gauge = allocate(/datum/world_test_gauge, 60)
	var/failure = world_wake_test(gauge, CALLBACK(GLOBAL_PROC, GLOBAL_PROC_REF(world_test_probe_set), 60, 150, 293))
	TEST_ASSERT(!failure, failure)
	// And the helper catches an owner that misses its input.
	world_test_probe_set(61, 100, 293)
	var/datum/world_test_gauge/deaf = allocate(/datum/world_test_gauge, 61)
	failure = world_wake_test(deaf, CALLBACK(GLOBAL_PROC, GLOBAL_PROC_REF(world_test_probe_set), 62, 150, 293))
	TEST_ASSERT(findtext(failure, "did not wake"), "the helper passed an owner that missed its input")

#undef WORLD_PROBE

/// Gas is a Rust world domain (M1b): a Threshold on a turf's gas pressure and a
/// Changed on a main-owned mixture wake their owners, and stay quiet while the
/// gas holds steady.
/datum/unit_test/world_gas_watches

/datum/unit_test/world_gas_watches/Run()
	var/turf/open/T
	for(var/turf/simulated/floor/cand in world)
		if(cand.turf_air() && !cand.blocks_air && !cand.planetary_atmos && cand.turf_air().arena_id() >= GAS_HANDLE_TURF_BASE)
			T = cand
			break
	TEST_ASSERT_NOTNULL(T, "no floor whose air is a gas field cell")
	// Seal it so the injected gas stays over the threshold for the frame.
	var/turf/open/partner = null
	for(var/turf/open/N as anything in vg_atmos_adjacent_turfs(T))
		partner = N
		break
	TEST_ASSERT_NOTNULL(partner, "the watched floor has no open neighbour")
	atmos_test_isolate_pair(T, partner)
	var/datum/world_test_subscriber/turf_sub = allocate(/datum/world_test_subscriber)
	var/datum/world_test_subscriber/tank_sub = allocate(/datum/world_test_subscriber)
	var/datum/gas_mixture/tank = new(70)
	heat_set(tank, T20C, HEAT_SOURCE_OTHER)
	tank.adjust_gas(/datum/gas/oxygen, 10)
	SSair.run_gas_frames(2)
	var/limit = T.turf_air().return_pressure() + 200
	var/datum/sense_sub/turf_watch = sense_gas(turf_sub, TYPE_PROC_REF(/datum/world_test_subscriber, on_band), T.turf_air(), CH_GAS_PRESSURE, list(limit))
	var/datum/native_watch/world/tank_watch = world_watch_changed(tank_sub, WORLD_GAS_HANDLE(tank), CH_BIT(CH_GAS_PRESSURE), WORLD_TEST_WAKE, LANE_URGENT)
	SSair.run_gas_frames(2)
	test_ticks(3)
	TEST_ASSERT_EQUAL(length(turf_sub.wakes), 0, "turf gas threshold fired while below")
	TEST_ASSERT_EQUAL(length(tank_sub.wakes), 0, "Changed on a tank fired at registration")

	var/datum/gas_mixture/donor = new(70)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	donor.adjust_gas(/datum/gas/nitrogen, 2000)
	T.assume_air(donor)
	tank.adjust_gas(/datum/gas/oxygen, 10)
	SSair.run_gas_frames(1)
	sense_test_deliver()
	test_wait_for(turf_sub, nameof(turf_sub.wakes))
	test_wait_for(tank_sub, nameof(tank_sub.wakes))
	TEST_ASSERT(length(turf_sub.wakes) >= 1, "turf gas pressure crossed [limit] kPa ([T.turf_air().return_pressure()]) but the watch did not wake")
	if(length(turf_sub.wakes))
		var/list/wake = turf_sub.wakes[1]
		TEST_ASSERT_EQUAL(wake[1], 1, "the turf gas sensing reported band [wake[1]], not the band over the limit")
	TEST_ASSERT(length(tank_sub.wakes) >= 1, "tank pressure changed but its Changed watch did not wake")

	// Put the turf back.
	qdel(turf_watch)
	qdel(tank_watch)
	var/datum/gas_mixture/removed = T.turf_air().remove(2000)
	qdel(removed)
	qdel(tank)
	atmos_test_restore_walls()
	SSair.run_gas_frames(2)

#undef WORLD_TEST_WAKE

#endif
