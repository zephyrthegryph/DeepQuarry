// Kernel measurement (unified plan step 2, code/controllers/measure/): the system rule, the roll-up of a
// behaviour's cost to its system, the histogram percentiles, overrun attribution, the flight recorder's ring and
// the input latency record. Tests that need a scheduler use the scheduler test harness (scheduler_test_begin(), scheduler_advance()),
// whose scheduler charges its own meter; the rest build meters directly, so nothing here touches the live one
// except where a test swaps it in on purpose and puts it back before asserting.

/datum/engine_test_entity/var/km_ticks = 0

/// The row of a km_report_systems() list for `key`, or null.
/proc/km_test_row(list/rows, key as text) as /list
	for(var/list/row as anything in rows)
		if(row["key"] == key)
			return row

/// Registers a test system and returns its index.
/proc/km_test_system(key as text, kind = KM_KIND_SCHED as num, lane = LANE_SIMULATION as num) as num
	return km_systems().index_for(key, kind, lane)

// ---------------------------------------------------------------- the system rule

/datum/unit_test/km_every_behaviour_has_a_system

/datum/unit_test/km_every_behaviour_has_a_system/Run()
	var/datum/definition_registry/reg = definition_registry()
	var/datum/km_systems/systems = km_systems()
	TEST_ASSERT(length(reg.behaviours) > 0, "the registry has behaviours")
	for(var/datum/scheduled_behaviour/B as anything in reg.behaviours)
		TEST_ASSERT(B.system_idx >= 1 && B.system_idx <= systems.count(), "[B.type] is bound to a system (system_idx [B.system_idx])")
		var/key = systems.key_of(B.system_idx)
		TEST_ASSERT(length(key) && key != "?", "[B.type] resolves to a system key")
		if(B.system_key)
			TEST_ASSERT_EQUAL(key, B.system_key, "[B.type]: an explicit system_key wins")
		else if(!istype(B, /datum/scheduled_behaviour/inline))
			// KM_SYS_OTHER only when the registry ran out of room.
			TEST_ASSERT(B.system_idx != KM_SYS_OTHER, "[B.type] fell into the overflow system: raise KM_MAX_SYSTEMS")
			// The registry binds at boot, inside global initialisation: what it bound is what the rule says now.
			TEST_ASSERT_EQUAL(key, km_system_key_for_path(B.type), "[B.type] was bound by the rule as it stands")
	// Inline behaviours (a bundle's reacts / ticks / events rows) carry their bundle's name.
	// No bundle declares reacts / ticks / events rows any more, so there may be none: what exists must carry its bundle's name.
	for(var/datum/scheduled_behaviour/inline/B in reg.behaviours)
		TEST_ASSERT(length(B.system_key), "an inline behaviour ([B.name]) has its bundle's name as its system")
	// Every type the folder rows name is real and owns at least one registered behaviour: a stale row would
	// quietly stop attributing a folder.
	var/list/rows = km_system_rows()
	for(var/key in rows)
		for(var/path in rows[key])
			TEST_ASSERT(ispath(path), "row [key]: [path] is not a type")
			var/owns = FALSE
			for(var/datum/scheduled_behaviour/B as anything in reg.behaviours)
				if(ispath(B.type, path))
					owns = TRUE
					break
			TEST_ASSERT(owns, "row [key]: no registered behaviour is a [path]")
	return

// ---------------------------------------------------------------- histogram

/datum/unit_test/km_histogram_bins

/datum/unit_test/km_histogram_bins/Run()
	TEST_ASSERT_EQUAL(km_hist_lower(1), 0, "bin 1 starts at zero")
	TEST_ASSERT(abs(km_hist_lower(2) - KM_HIST_MIN_MS) < 0.0001, "bin 2 starts at the minimum")
	TEST_ASSERT(abs(km_hist_lower(KM_HIST_BINS) - 655.36) < 0.5, "the last closed edge is 0.02 * 2^15 ms (got [km_hist_lower(KM_HIST_BINS)])")
	var/tiny = 0.005
	var/small = 0.021
	var/tick = 50
	var/huge = 100000
	TEST_ASSERT_EQUAL(KM_HIST_BIN(tiny), 1, "under the minimum is bin 1")
	TEST_ASSERT_EQUAL(KM_HIST_BIN(small), 2, "just over the minimum is bin 2")
	TEST_ASSERT_EQUAL(KM_HIST_BIN(huge), KM_HIST_BINS, "anything huge lands in the last bin")
	// A value falls between its bin's edges.
	var/bin = KM_HIST_BIN(tick)
	TEST_ASSERT(km_hist_lower(bin) <= tick && tick < km_hist_upper(bin), "50 ms is inside bin [bin] [km_hist_lower(bin)]..[km_hist_upper(bin)]")
	return

/datum/unit_test/km_histogram_percentiles

/datum/unit_test/km_histogram_percentiles/Run()
	var/datum/km_hist/H = new
	TEST_ASSERT_EQUAL(H.percentile(0.99), 0, "an empty histogram reads 0")
	for(var/i in 1 to 90)
		H.add(1.0)
	for(var/i in 1 to 9)
		H.add(10.0)
	H.add(100.0)
	TEST_ASSERT_EQUAL(H.count, 100, "100 samples")
	var/p50 = H.percentile(0.50)
	var/p95 = H.percentile(0.95)
	var/p99 = H.percentile(0.99)
	// The bins are sqrt(2) wide, so a percentile is exact to one bin, and interpolation stays inside it.
	TEST_ASSERT(p50 >= 0.9 && p50 <= 1.3, "p50 of a 90% mass at 1 ms is about 1 ms (got [p50])")
	TEST_ASSERT(p95 >= 7 && p95 <= 14.2, "p95 lands in the 10 ms bin (got [p95])")
	TEST_ASSERT(p99 >= 7 && p99 <= 14.2, "p99 is the 99th of 100 samples, still in the 10 ms bin, not the 100 ms outlier (got [p99])")
	TEST_ASSERT_EQUAL(H.max_seen, 100, "the exact max is kept")
	TEST_ASSERT_EQUAL(H.min_seen, 1, "the exact min is kept")
	TEST_ASSERT(H.percentile(1) > 50, "the top rank reaches the outlier (got [H.percentile(1)])")
	// A bin of identical samples reads back as that value (clamped to min and max), not a bin edge.
	var/datum/km_hist/same = new
	for(var/i in 1 to 40)
		same.add(5.0)
	TEST_ASSERT_EQUAL(same.percentile(0.5), 5, "identical samples read back exactly")
	TEST_ASSERT_EQUAL(same.percentile(0.99), 5, "identical samples read back exactly at p99")
	H.reset()
	TEST_ASSERT_EQUAL(H.count, 0, "reset empties it")
	TEST_ASSERT_EQUAL(H.percentile(0.5), 0, "and it reads 0 again")
	// The single precision guard: 100 * 0.99 must be rank 99, not 100.
	var/datum/km_hist/ranks = new
	for(var/i in 1 to 99)
		ranks.add(1.0)
	ranks.add(300.0)
	TEST_ASSERT(ranks.percentile(0.99) < 2, "p99 of 99 small and one huge sample is the small ones (got [ranks.percentile(0.99)])")
	return

/datum/unit_test/km_depth_histogram

/datum/unit_test/km_depth_histogram/Run()
	var/datum/km_depth_hist/D = new
	for(var/usage in list(0, 4.9, 5, 50, 101, 250))
		D.add(usage)
	TEST_ASSERT_EQUAL(D.count, 6, "six samples")
	TEST_ASSERT_EQUAL(D.bins[1], 2, "0 and 4.9 share the first 5% bin")
	TEST_ASSERT_EQUAL(D.bins[2], 1, "5 opens the second")
	TEST_ASSERT_EQUAL(D.bins[KM_DEPTH_BINS], 2, "everything over 100% shares the last bin")
	TEST_ASSERT_EQUAL(D.percentile(0.5), 10, "the median is in the second bin, whose upper edge is 10%")
	return

/datum/unit_test/km_system_stats_totals

/datum/unit_test/km_system_stats_totals/Run()
	var/datum/system_stats/S = new("km_totals", KM_KIND_SCHED)
	for(var/i in 1 to 50)
		S.record(30, FALSE, 0)
	TEST_ASSERT_EQUAL(S.ticks, 50, "50 ticks recorded")
	TEST_ASSERT_EQUAL(S.ms_total(), 1500, "1500 ms in total")
	TEST_ASSERT_EQUAL(S.ms_hi, 1000, "the total flushed a whole KM_FLUSH_MS into its high part")
	TEST_ASSERT_EQUAL(S.ms_lo, 500, "and kept the rest low")
	S.record(0.05, TRUE, 12)
	TEST_ASSERT_EQUAL(S.overrun_ms, 0.05, "an overrun tick's ms is credited")
	TEST_ASSERT_EQUAL(S.late_max, 12, "the worst lateness is kept")
	S.record(1, FALSE, 3)
	TEST_ASSERT_EQUAL(S.late_max, 12, "a smaller lateness does not lower it")
	qdel(S)
	return

// ---------------------------------------------------------------- rollup

// ---------------------------------------------------------------- overrun attribution

/datum/unit_test/km_overrun_attribution

/datum/unit_test/km_overrun_attribution/Run()
	var/a = km_test_system("km_test_a")
	var/b = km_test_system("km_test_b")
	var/c = km_test_system("km_test_c")
	var/d = km_test_system("km_test_d")
	var/datum/tick_meter/M = new(16)
	// Charged out of order, so the top three are found rather than the first three.
	M.charge(d, 3)
	M.charge(b, 18)
	M.charge(a, 40)
	M.charge(c, 9)
	M.charge(b, 1)
	M.input_ms = 0.4
	M.end_tick(143, 24)
	TEST_ASSERT_EQUAL(M.total_overruns, 1, "usage over 100 is an overrun")
	TEST_ASSERT_EQUAL(M.streak, 1, "the streak starts")
	var/list/top = M.last_overrun_top
	TEST_ASSERT_EQUAL(length(top), 3, "the overrun line names the top three")
	TEST_ASSERT_EQUAL(top[1]["key"], "km_test_a", "the biggest system first")
	TEST_ASSERT_EQUAL(top[2]["key"], "km_test_b", "then the next: its two charges added up")
	TEST_ASSERT_EQUAL(top[3]["key"], "km_test_c", "then the third; the fourth is left out")
	TEST_ASSERT(abs(top[2]["ms"] - 19) < 0.01, "a system's charges sum within the tick (got [top[2]["ms"]])")
	var/line = M.last_overrun_line
	TEST_ASSERT(findtext(line, "TICK 143%"), "the line names the tick usage: [line]")
	TEST_ASSERT(findtext(line, "km_test_a 40ms"), "and the biggest system with its ms: [line]")
	TEST_ASSERT(findtext(line, "km_test_b 19ms"), "and the next: [line]")
	TEST_ASSERT(!findtext(line, "km_test_d"), "and not the fourth: [line]")
	TEST_ASSERT(findtext(line, "BYOND maptick"), "and the maptick: [line]")
	TEST_ASSERT(findtext(line, "input 0.4ms"), "and the input cost: [line]")
	TEST_ASSERT(findtext(line, "streak 1"), "and the streak: [line]")
	// The tick's top three are also in the flight recorder entry.
	var/list/entries = M.recorded_entries()
	TEST_ASSERT_EQUAL(length(entries), 1, "one tick recorded")
	var/list/entry = entries[1]
	TEST_ASSERT_EQUAL(entry[3], 143, "the entry holds the usage")
	TEST_ASSERT_EQUAL(entry[4], 24, "the maptick")
	TEST_ASSERT(abs(entry[5] - 0.4) < 0.001, "the input cost")
	var/list/keys = entry[7]
	TEST_ASSERT_EQUAL(jointext(keys, ","), "km_test_a,km_test_b,km_test_c,km_test_d", "and the systems in order, up to KM_TOP_N")

	// A second overrun: the streak grows, and the systems' overrun shares follow the ms they spent on overruns.
	M.charge(b, 30)
	M.charge(a, 10)
	M.end_tick(160, 0)
	TEST_ASSERT_EQUAL(M.streak, 2, "consecutive overruns extend the streak")
	var/list/rows = km_report_systems(M.live, null)
	var/list/row_a = km_test_row(rows, "km_test_a")
	var/list/row_b = km_test_row(rows, "km_test_b")
	TEST_ASSERT_NOTNULL(row_a, "a has a row")
	TEST_ASSERT_NOTNULL(row_b, "b has a row")
	TEST_ASSERT(abs(row_a["overrun_ms"] - 50) < 0.01, "a spent 40 + 10 ms on overruns (got [row_a["overrun_ms"]])")
	TEST_ASSERT(abs(row_b["overrun_ms"] - 49) < 0.01, "b spent 19 + 30 ms on overruns (got [row_b["overrun_ms"]])")
	TEST_ASSERT(row_a["overrun_share"] > row_b["overrun_share"], "a has the larger overrun share")
	TEST_ASSERT_EQUAL(row_a["overrun_top_ticks"], 2, "a was in the top three of both overruns")
	TEST_ASSERT_EQUAL(km_test_row(rows, "km_test_d")["overrun_top_ticks"], 0, "d never was")
	TEST_ASSERT_EQUAL(rows[1]["key"], "km_test_a", "the report is sorted by overrun share")
	M.end_tick(60, 0)
	TEST_ASSERT_EQUAL(M.streak, 0, "a tick within budget ends the streak")
	TEST_ASSERT_EQUAL(M.live.max_streak, 2, "the set remembers the longest streak")
	TEST_ASSERT_EQUAL(M.live.overruns, 2, "and counts the overruns")
	qdel(M)
	return

/datum/unit_test/km_overrun_log_line_is_rate_limited

/datum/unit_test/km_overrun_log_line_is_rate_limited/Run()
	var/a = km_test_system("km_test_a")
	var/datum/tick_meter/M = new(16)
	M.log_overruns = TRUE
	var/logged_before = length(GLOB.admin_activities)
	M.charge(a, 60)
	M.end_tick(160, 0)
	TEST_ASSERT_EQUAL(length(GLOB.admin_activities), logged_before + 1, "an overrun writes one admin-log line")
	TEST_ASSERT_EQUAL(GLOB.admin_activities[length(GLOB.admin_activities)], M.last_overrun_line, "and it is the line the meter built")
	// A sustained overload: every overrun of the first KM_LOG_FULL_STREAK is logged, then one per KM_LOG_MIN_GAP.
	for(var/i in 2 to KM_LOG_FULL_STREAK + 5)
		M.charge(a, 60)
		M.end_tick(160, 0)
	var/logged = length(GLOB.admin_activities) - logged_before
	TEST_ASSERT_EQUAL(logged, KM_LOG_FULL_STREAK, "a long streak stops flooding the log after [KM_LOG_FULL_STREAK] lines (got [logged])")
	TEST_ASSERT_EQUAL(M.suppressed_logs, 5, "and counts what it held back")
	TEST_ASSERT_EQUAL(M.total_overruns, KM_LOG_FULL_STREAK + 5, "every overrun is still counted")
	// The meter's default in a test build is silent.
	var/datum/tick_meter/quiet = new(16)
	TEST_ASSERT(!quiet.log_overruns, "test builds do not log overruns unless a test asks")
	qdel(quiet)
	qdel(M)
	return

// ---------------------------------------------------------------- flight recorder

/datum/unit_test/km_flight_recorder_wraps_around

/datum/unit_test/km_flight_recorder_wraps_around/Run()
	// A small ring first, where the arithmetic is easy to follow.
	var/datum/tick_meter/small = new(8)
	for(var/i in 1 to 13)
		small.charge(KM_SYS_SCHED_CORE, i)
		small.end_tick(i * 10, i)
	TEST_ASSERT_EQUAL(small.ring_count, 8, "a full ring holds its length")
	TEST_ASSERT_EQUAL(small.ring_pos, 5, "13 writes into 8 slots leave the write position at 5")
	var/list/entries = small.recorded_entries()
	TEST_ASSERT_EQUAL(length(entries), 8, "eight entries read back")
	TEST_ASSERT_EQUAL(entries[1][3], 60, "the oldest is tick 6 (usage 60)")
	TEST_ASSERT_EQUAL(entries[8][3], 130, "the newest is tick 13 (usage 130)")
	for(var/n in 1 to 8)
		TEST_ASSERT_EQUAL(entries[n][3], (n + 5) * 10, "entry [n] is in write order across the wrap")
		TEST_ASSERT_EQUAL(entries[n][4], n + 5, "with its own maptick")
		var/list/keys = entries[n][7]
		TEST_ASSERT_EQUAL(keys[1], KM_KEY_SCHED_CORE, "and its top system")
		var/list/mss = entries[n][8]
		TEST_ASSERT_EQUAL(mss[1], n + 5, "and that system's ms")
	qdel(small)

	// A partly filled ring reads from the start.
	var/datum/tick_meter/partial = new(8)
	for(var/i in 1 to 3)
		partial.end_tick(i, 0)
	TEST_ASSERT_EQUAL(partial.ring_count, 3, "a partly filled ring holds what was written")
	TEST_ASSERT_EQUAL(partial.recorded_entries()[1][3], 1, "oldest first")
	qdel(partial)

	// The real size: KM_RING_LEN ticks, then 37 more.
	var/datum/tick_meter/full = new
	for(var/i in 1 to KM_RING_LEN + 37)
		full.end_tick(i % 100, 0)
	TEST_ASSERT_EQUAL(full.ring_len, KM_RING_LEN, "the ring is KM_RING_LEN ticks")
	TEST_ASSERT_EQUAL(full.ring_count, KM_RING_LEN, "and stays that size")
	var/list/held = full.recorded_entries()
	TEST_ASSERT_EQUAL(length(held), KM_RING_LEN, "every entry reads back")
	TEST_ASSERT_EQUAL(held[1][3], 38 % 100, "the oldest is tick 38")
	TEST_ASSERT_EQUAL(held[KM_RING_LEN][3], (KM_RING_LEN + 37) % 100, "the newest is the last written")
	var/list/overruns_only = full.recorded_entries(TRUE)
	TEST_ASSERT_EQUAL(length(overruns_only), 0, "no tick here went over 100, so the overrun filter is empty")
	qdel(full)
	return

// ---------------------------------------------------------------- input latency

/datum/unit_test/km_input_latency_record

/datum/unit_test/km_input_latency_record/Run()
	var/datum/tick_meter/M = new(8)
	// Verbs that waited: 90 for ~1 ms, 9 for ~10 ms, one for 100 ms; clicks near zero.
	for(var/i in 1 to 90)
		M.record_input(KM_INPUT_VERB, 1, 20)
	for(var/i in 1 to 9)
		M.record_input(KM_INPUT_VERB, 10, 60)
	M.record_input(KM_INPUT_VERB, 100, 95)
	for(var/i in 1 to 200)
		M.record_input(KM_INPUT_CLICK, 0.005, 5)
	var/list/report = km_report_input(M.live)
	TEST_ASSERT_EQUAL(report["samples"], 300, "300 inputs recorded")
	TEST_ASSERT_EQUAL(report["clicks"], 200, "200 of them clicks")
	TEST_ASSERT_EQUAL(report["verbs_run"], 100, "and 100 verbs")
	// 300 samples: 200 near zero, 90 at 1 ms, 9 at 10 ms, 1 at 100 ms. The 99th percentile is rank 297: in the 10 ms group.
	TEST_ASSERT(report["wait_p50_ms"] < 0.05, "the median input barely waited (got [report["wait_p50_ms"]])")
	TEST_ASSERT(report["wait_p95_ms"] >= 0.7 && report["wait_p95_ms"] <= 1.5, "p95 is the 1 ms group (got [report["wait_p95_ms"]])")
	TEST_ASSERT(report["wait_p99_ms"] >= 7 && report["wait_p99_ms"] <= 14.2, "p99 is the 10 ms group (got [report["wait_p99_ms"]])")
	TEST_ASSERT(abs(report["wait_max_ms"] - 100) < 0.01, "the worst wait is exact (got [report["wait_max_ms"]])")
	TEST_ASSERT(report["click_p99_ms"] < 0.05, "clicks alone waited nothing (got [report["click_p99_ms"]])")
	TEST_ASSERT(report["verb_p99_ms"] >= 7, "verbs alone waited (got [report["verb_p99_ms"]])")
	var/tick_ms = world.tick_lag * 100
	TEST_ASSERT(abs(report["wait_p99_ticks"] - report["wait_p99_ms"] / tick_ms) < 0.001, "the wait is also given in ticks")
	TEST_ASSERT(report["depth_p50"] <= 10, "most input ran near the start of the tick (p50 [report["depth_p50"]]%)")
	TEST_ASSERT(report["depth_p95"] >= 20, "some ran later (p95 [report["depth_p95"]]%)")
	// Queue depth.
	M.verb_queued(3)
	M.verb_queued(7)
	M.verb_queued(2)
	M.verb_direct()
	report = km_report_input(M.live)
	TEST_ASSERT_EQUAL(report["queue_hwm"], 7, "the queue high-water mark is the deepest it got")
	TEST_ASSERT_EQUAL(report["verbs_queued"], 3, "three verbs were queued")
	TEST_ASSERT_EQUAL(report["verbs_direct"], 1, "one ran at once")
	// A window records alongside and clears on its own.
	var/datum/km_stats_set/window = M.open_set()
	M.record_input(KM_INPUT_CLICK, 2, 30)
	TEST_ASSERT_EQUAL(window.input.wait.count, 1, "the window saw the input recorded after it opened")
	TEST_ASSERT_EQUAL(M.live.input.wait.count, 301, "and the live set saw it too")
	M.close_set(window)
	M.record_input(KM_INPUT_CLICK, 2, 30)
	TEST_ASSERT_EQUAL(window.input.wait.count, 1, "a closed window stops recording")
	qdel(window)
	M.live.reset()
	TEST_ASSERT_EQUAL(km_report_input(M.live)["samples"], 0, "reset clears the record")
	qdel(M)
	return

/// The hooks in the input inbox and atom/Click reach the meter: swaps a fresh one in for the length of the test.
/datum/unit_test/km_input_hooks_record_real_paths

/datum/unit_test/km_input_hooks_record_real_paths/Run()
	var/mob/observer/dead/clicker = allocate(/mob/observer/dead, run_loc_floor_bottom_left)
	var/datum/tick_meter/live_meter = km_meter()
	var/datum/tick_meter/probe = new(8)
	var/queue_before = length(SSinput.waiting(GLOB.km_synthetic))
	var/synthetic_before = GLOB.km_synthetic.verbs_run
	// Nothing below sleeps, so the MC cannot call end_tick() on the wrong meter meanwhile.
	km_holder().meter = probe
	for(var/i in 1 to 3)
		km_synthetic_verb()
	var/queued_now = length(SSinput.waiting(GLOB.km_synthetic)) - queue_before
	SSinput.drain_step(1, TRUE)
	km_synthetic_click(clicker, run_loc_floor_bottom_left)
	km_synthetic_click(clicker, run_loc_floor_bottom_left)
	km_holder().meter = live_meter
	var/list/report = km_report_input(probe.live)

	TEST_ASSERT_EQUAL(queued_now, 3, "three verbs sat in the verb queue")
	TEST_ASSERT_EQUAL(report["verbs_queued"], 3, "the meter saw three verbs queued")
	TEST_ASSERT(report["queue_hwm"] >= 3, "and the queue depth reached at least 3 (got [report["queue_hwm"]])")
	// Other verbs may have been waiting in the queue too, so "at least" on what ran.
	TEST_ASSERT(report["verbs_run"] >= 3, "and the verbs run, each with a wait recorded (got [report["verbs_run"]])")
	TEST_ASSERT_EQUAL(GLOB.km_synthetic.verbs_run, synthetic_before + 3, "the queued verbs really ran")
	TEST_ASSERT_EQUAL(report["clicks"], 2, "two real clicks through /atom/Click were stamped")
	TEST_ASSERT_EQUAL(probe.live.input.click_wait.count, 2, "each with a wait sample")
	TEST_ASSERT(probe.live.input.depth.count >= 5, "and a run depth per input (got [probe.live.input.depth.count])")
	TEST_ASSERT(report["wait_max_ms"] < 500, "waits are sane numbers (max [report["wait_max_ms"]] ms)")
	TEST_ASSERT(probe.input_ms >= 0, "the click's own cost is accumulated as input cost")
	qdel(probe)
	return

// ---------------------------------------------------------------- the input cost

/// The input inbox's drain is charged to the input system, and counts as input cost in the tick record.
/datum/unit_test/km_inbox_drain_is_input_cost

/datum/unit_test/km_inbox_drain_is_input_cost/Run()
	var/datum/tick_meter/live_meter = km_meter()
	var/datum/tick_meter/probe = new(8)
	km_holder().meter = probe
	SSinput.charge_drain(TICK_USAGE - 5)
	km_holder().meter = live_meter
	TEST_ASSERT(probe.input_ms > 0, "the drain's cost is input cost")
	TEST_ASSERT(probe.tick_ms[KM_SYS_INPUT] > 0, "and it is charged to the input system")
	qdel(probe)

// ---------------------------------------------------------------- BYOND reserve, surfaces

/datum/unit_test/km_byond_reserve_follows_maptick

/datum/unit_test/km_byond_reserve_follows_maptick/Run()
	var/datum/tick_meter/M = new(8)
	TEST_ASSERT_EQUAL(M.byond_reserve(), 0, "no reserve before anything is measured")
	M.end_tick(50, 12)
	TEST_ASSERT_EQUAL(M.byond_reserve(), 12, "a spike sets the reserve")
	M.end_tick(50, 0)
	TEST_ASSERT(M.byond_reserve() > 11 && M.byond_reserve() < 12, "and it decays slowly (got [M.byond_reserve()])")
	M.end_tick(50, 20)
	TEST_ASSERT_EQUAL(M.byond_reserve(), 20, "a bigger spike replaces it")
	qdel(M)
	// The define the MC's stress test reads is the live meter's.
	TEST_ASSERT_EQUAL(TICK_BYOND_RESERVE, km_meter().byond_reserve(), "TICK_BYOND_RESERVE is the measured reserve")
	return

/datum/unit_test/km_surfaces_render

/datum/unit_test/km_surfaces_render/Run()
	var/panel = km_panel_data()
	TEST_ASSERT(islist(panel["systems"]), "the panel data has a system list")
	TEST_ASSERT(islist(panel["input"]), "and an input record")
	TEST_ASSERT(!isnull(panel["streak"]) && !isnull(panel["overruns"]), "and the tick counters")
	var/list/diag = km_diagnostics(null)
	TEST_ASSERT(islist(diag["systems"]) && islist(diag["input"]), "diagnostics carry the same records")
	var/list/om = scheduler_diagnostics(GLOB.live_scheduler)
	TEST_ASSERT(islist(om["kernel"]), "scheduler_diagnostics() exposes them")
	TEST_ASSERT(islist(om["kernel"]["systems"]), "with the per-system rows")
	var/datum/tick_meter/M = new(8)
	var/a = km_test_system("km_test_a")
	M.charge(a, 20)
	M.end_tick(120, 3)
	var/datum/tick_meter/live_meter = km_meter()
	km_holder().meter = M
	var/html = km_tick_report_html(FALSE)
	var/html_over = km_tick_report_html(TRUE)
	km_holder().meter = live_meter
	TEST_ASSERT(findtext(html, "<table") && findtext(html, "km_test_a"), "the tick report is a table naming the top system")
	TEST_ASSERT(findtext(html_over, "km_test_a"), "the overruns-only report includes the overrun")
	qdel(M)
	return

// ---------------------------------------------------------------- attribution inside sched_core / appearance_drain (attribution.dm)

/// The row of `attr` for (a, b), or null.
/proc/km_attr_test_row(datum/km_attr/attr, a /*: path */, b /*: /proc|text */)
	var/list/by_a = attr.rows[a]
	return by_a ? by_a[b] : null

/datum/unit_test/km_attr_names_the_timer_callback

/datum/unit_test/km_attr_names_the_timer_callback/Run()
	var/datum/time_scheduler/sched = scheduler_test_begin()
	var/datum/tick_meter/test_meter = sched.meter
	var/datum/km_attr/attr = sched.meter.attr
	var/datum/engine_test_entity/E = new
	var/datum/engine_test_entity/F = new
	after(E, 1 SECONDS, TYPE_PROC_REF(/datum/engine_test_entity, timer_hit), with = list("a"))
	after(E, 1 SECONDS, TYPE_PROC_REF(/datum/engine_test_entity, timer_hit), with = list("b"))
	// A keyed timer goes through rx_timer_fire(): the row still names the handler, not the dispatcher.
	after(F, 1 SECONDS, TYPE_PROC_REF(/datum/engine_test_entity, inline_react), key = "km_attr_keyed", with = list(0))
	scheduler_advance(2)
	var/handler = TYPE_PROC_REF(/datum/engine_test_entity, timer_hit)
	var/list/plain = km_attr_test_row(attr, /datum/engine_test_entity, handler)
	TEST_ASSERT_NOTNULL(plain, "the callback has a row keyed by owner type and proc")
	TEST_ASSERT_EQUAL(plain[KA_COUNT], 2, "both calls of the callback are counted on its row")
	TEST_ASSERT_EQUAL(plain[KA_SYS], KM_SYS_SCHED_CORE, "timer callbacks are charged inside sched_core")
	TEST_ASSERT_EQUAL(plain[KA_KIND], KA_KIND_CALLBACK, "as callbacks")
	var/list/keyed = km_attr_test_row(attr, /datum/engine_test_entity, TYPE_PROC_REF(/datum/engine_test_entity, inline_react))
	TEST_ASSERT_NOTNULL(keyed, "a keyed timer is attributed to the proc it ran")
	TEST_ASSERT_EQUAL(keyed[KA_COUNT], 1, "once")
	TEST_ASSERT_NULL(km_attr_test_row(attr, /datum/engine_test_entity, GLOBAL_PROC_REF(rx_timer_fire)), "and not to the dispatcher")
	TEST_ASSERT_EQUAL(km_attr_describe(plain), "/datum/engine_test_entity -> [handler]", "its name is the owner type and the proc")
	qdel(E)
	qdel(F)
	scheduler_test_end()
	TEST_ASSERT(QDELETED(test_meter), "ending the test scheduler releases its private meter")
	TEST_ASSERT(!QDELETED(time_scheduler().meter), "the live scheduler keeps its meter")
	return

/datum/unit_test/km_attr_names_the_after_init_entry

/datum/unit_test/km_attr_names_the_after_init_entry/Run()
	var/datum/time_scheduler/sched = scheduler_test_begin()
	var/datum/km_attr/attr = sched.meter.attr
	var/obj/item/fixture_forms_timer/timer = new(containment_floor())
	scheduler_advance(3)
	TEST_ASSERT_EQUAL(timer.fired, 1, "the after_init() ran")
	var/found = 0
	var/list/by_a = attr.rows[/obj/item/fixture_forms_timer]
	for(var/b in by_a)
		var/list/row = by_a[b]
		TEST_ASSERT(istype(b, /datum/entry), "an after_init() row is keyed by its declared entry, not by the dispatcher")
		TEST_ASSERT(findtext(km_attr_describe(row), "go_off"), "and its name shows the handler: [km_attr_describe(row)]")
		found += row[KA_COUNT]
	TEST_ASSERT_EQUAL(found, 1, "the one fire is counted once, not again as the timer that carried it")
	qdel(timer)
	scheduler_test_end()
	return

/datum/unit_test/km_attr_top_callbacks_on_overrun

/datum/unit_test/km_attr_top_callbacks_on_overrun/Run()
	var/datum/tick_meter/M = new(16)
	var/datum/km_attr/attr = M.attr
	// Out of order, across two systems: the line names the top three of each by this tick's ms.
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "slow_a", 2)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "slow_b", 30)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/item/gun, "slow_c", 12)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/item/gun, "slow_d", 1)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "slow_b", 5)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/item/gun, "slow_e", 8)
	attr.note(KA_KIND_DRAW, KM_SYS_APPEARANCE, /obj/structure/table, km_attr_reason(DEP_DRAW), 9)
	attr.note(KA_KIND_REACTION, KM_SYS_APPEARANCE, /obj/machinery/door, "on_open", 14)
	M.charge(KM_SYS_SCHED_CORE, 58)
	M.end_tick(160, 0)
	var/line = M.last_overrun_line
	TEST_ASSERT(findtext(line, "sched_core top: /obj/machinery/light -> slow_b 35ms; /obj/item/gun -> slow_c 12ms; /obj/item/gun -> slow_e 8ms"), "the tick line names the top three callbacks, summed per row: [line]")
	TEST_ASSERT(!findtext(line, "slow_d") && !findtext(line, "slow_a"), "and not the rest: [line]")
	TEST_ASSERT(findtext(line, "appearance_drain top: /obj/machinery/door on_change -> on_open 14ms; /obj/structure/table draw (draw) 9ms"), "and the redraw / reaction rows behind appearance_drain: [line]")
	TEST_ASSERT_EQUAL(attr.n_touched, 0, "the per-tick accumulators reset")
	// The next tick starts from zero: a row's tick ms does not carry over.
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/item/gun, "slow_d", 3)
	M.end_tick(150, 0)
	line = M.last_overrun_line
	TEST_ASSERT(findtext(line, "sched_core top: /obj/item/gun -> slow_d 3ms"), "the second tick names only what ran in it: [line]")
	TEST_ASSERT(!findtext(line, "slow_b"), "slow_b did not carry over: [line]")
	TEST_ASSERT(!findtext(line, "appearance_drain top"), "and nothing ran behind appearance_drain: [line]")
	var/list/by_total = attr.select_top(1, KA_BY_TOTAL)
	TEST_ASSERT_EQUAL(by_total[1][KA_B], "slow_b", "the totals pick the heaviest row over both ticks")
	qdel(M)
	return

/datum/unit_test/km_attr_counts_redraws_per_type

/datum/unit_test/km_attr_counts_redraws_per_type/Run()
	var/datum/km_holder/holder = km_holder()
	var/datum/tick_meter/live = holder.meter
	var/datum/tick_meter/M = new(16)
	holder.meter = M
	var/turf/T = test_floor()
	var/obj/fixture_draw_effect/A = allocate(/obj/fixture_draw_effect, T)
	var/obj/fixture_draw_effect/B = allocate(/obj/fixture_draw_effect, T)
	refresh_flush()
	A.set_mode(2)
	refresh_flush()
	A.set_mode(3)
	B.set_mode(1)
	refresh_flush()
	holder.meter = live
	var/count = 0
	var/list/by_a = M.attr.rows[/obj/fixture_draw_effect]
	TEST_ASSERT_NOTNULL(by_a, "the redrawn type has rows")
	for(var/b in by_a)
		var/list/row = by_a[b]
		TEST_ASSERT_EQUAL(row[KA_KIND], KA_KIND_DRAW, "redraw rows are draws")
		TEST_ASSERT_EQUAL(row[KA_SYS], KM_SYS_APPEARANCE, "charged inside appearance_drain")
		count += row[KA_COUNT]
	TEST_ASSERT(count >= 5, "two creates plus three changes are all counted on the type (got [count])")
	var/list/mine
	for(var/list/entry as anything in M.attr.type_rows(100000))
		if(entry["type"] == "[/obj/fixture_draw_effect]")
			mine = entry
	TEST_ASSERT_NOTNULL(mine, "the report lists the type")
	TEST_ASSERT_EQUAL(mine["count"], count, "with its count")
	TEST_ASSERT(mine["total_ms"] >= mine["max_ms"], "and a total at least its worst redraw")
	TEST_ASSERT(istext(mine["reason"]), "and the reason it was queued")
	qdel(M)
	return

/datum/unit_test/km_attr_records_post_init_settle

/datum/unit_test/km_attr_records_post_init_settle/Run()
	var/datum/km_attr/attr = new
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "before_init", 1)
	TEST_ASSERT_EQUAL(length(attr.select_top(5, KA_BY_POST)), 0, "nothing counts as post-init before init completes")
	attr.init_complete()
	TEST_ASSERT(attr.next_settle > attr.init_real, "the first SETTLE is scheduled")
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "before_init", 2)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/power/apc, "settle_x", 6)
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/power/apc, "settle_x", 4)
	var/list/post = attr.select_top(5, KA_BY_POST)
	TEST_ASSERT_EQUAL(length(post), 2, "both sources that ran after init are in the settle table")
	TEST_ASSERT_EQUAL(post[1][KA_B], "settle_x", "heaviest first")
	TEST_ASSERT_EQUAL(post[1][KA_POST_COUNT], 2, "with its post-init count")
	TEST_ASSERT(abs(post[1][KA_POST_MS] - 10) < 0.01, "and ms")
	var/list/before = km_attr_test_row(attr, /obj/machinery/light, "before_init")
	TEST_ASSERT_EQUAL(before[KA_COUNT], 2, "the row keeps its whole count")
	TEST_ASSERT_EQUAL(before[KA_POST_COUNT], 1, "but only the run after init complete is post-init")
	TEST_ASSERT_EQUAL(before[KA_LATE_COUNT], 0, "and none of it ran past +2min yet")
	// Time passes: a run past KA_SETTLE_FIRST is counted as late and "last ran" moves with it.
	attr.init_real -= KA_SETTLE_FIRST + 50
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/power/apc, "settle_x", 3)
	var/list/apc = km_attr_test_row(attr, /obj/machinery/power/apc, "settle_x")
	TEST_ASSERT_EQUAL(apc[KA_LATE_COUNT], 1, "work past +2min is counted late")
	TEST_ASSERT(abs(apc[KA_LATE_MS] - 3) < 0.01, "with its ms")
	var/list/data = attr.row_data(apc)
	TEST_ASSERT(data["last_seconds_after_init"] >= (KA_SETTLE_FIRST + 50) / 10 - 0.5, "its last run is reported as seconds after init complete: [data["last_seconds_after_init"]]")
	// The SETTLE line names it and is logged once per stage.
	attr.next_settle = 1
	var/stage = attr.settle_stage
	attr.end_tick(FALSE)
	TEST_ASSERT_EQUAL(attr.settle_stage, stage + 1, "a due settle logs its summary")
	TEST_ASSERT(findtext(attr.last_settle_line, "SETTLE:") == 1 && findtext(attr.last_settle_line, "settle_x"), "naming the source: [attr.last_settle_line]")
	TEST_ASSERT(attr.next_settle > 1, "and arms the 10 minute one")
	attr.end_tick(FALSE)
	attr.end_tick(FALSE)
	TEST_ASSERT_EQUAL(attr.settle_stage, stage + 1, "which does not log again before it is due")
	attr.next_settle = 1
	attr.end_tick(FALSE)
	TEST_ASSERT_EQUAL(attr.next_settle, 0, "the second summary is the last")
	qdel(attr)
	return

/datum/unit_test/km_attr_table_is_bounded

/datum/unit_test/km_attr_table_is_bounded/Run()
	var/datum/km_attr/attr = new
	// A heavy key first, then more keys than the table holds: the overflow row takes the excess and a prune keeps the heavy one.
	attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "heavy", 500)
	for(var/i in 1 to KA_MAX_ROWS + 50)
		attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "key[i]", 0.01)
	TEST_ASSERT_EQUAL(attr.n_rows, KA_MAX_ROWS, "the table stops at its bound")
	TEST_ASSERT(attr.overflowed > 0, "and counts what overflowed")
	TEST_ASSERT(attr.overflow[KA_KIND_CALLBACK][KA_COUNT] > 0, "which landed on the overflow row")
	attr.end_tick(FALSE)
	TEST_ASSERT_EQUAL(attr.prunes, 1, "a full table is pruned at the end of the tick")
	TEST_ASSERT(attr.n_rows < KA_MAX_ROWS, "down from the bound ([attr.n_rows] rows)")
	TEST_ASSERT_NOTNULL(km_attr_test_row(attr, /obj/machinery/light, "heavy"), "the heavy row survived the prune")
	TEST_ASSERT_EQUAL(attr.select_top(1, KA_BY_TOTAL)[1][KA_B], "heavy", "and still ranks first")
	var/live = 0
	for(var/a in attr.rows)
		live += length(attr.rows[a])
	TEST_ASSERT_EQUAL(live, attr.n_rows, "n_rows matches what the table holds")
	var/list/report = attr.report(20)
	TEST_ASSERT(length(report["callbacks"]) <= 20, "a report is at most the top 20")
	TEST_ASSERT_EQUAL(report["callbacks"][1]["source"], "/obj/machinery/light -> heavy", "led by the heaviest callback")
	qdel(attr)
	return

/// The profiler's walk of the table a few rows at a time is the report made at once.
/datum/unit_test/km_attr_walk_matches_report

/datum/unit_test/km_attr_walk_matches_report/Run()
	var/datum/km_attr/attr = new
	var/list/types = list(/obj/machinery/light, /obj/item/gun, /obj/structure/table, /obj/machinery/door)
	for(var/t in types)
		for(var/i in 1 to 30)
			attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, t, "cb[i]", i * 0.5)
	attr.note(KA_KIND_DRAW, KM_SYS_APPEARANCE, /obj/machinery/light, "draw", 3)
	attr.end_tick(FALSE)
	var/list/whole = attr.report(5)
	var/datum/km_attr_walk/W = attr.walk_begin(5)
	var/turns = 1
	while(!attr.walk_step(W, 0))
		turns++
		TEST_ASSERT(turns <= length(types) + 2, "the walk ends")
	TEST_ASSERT(turns > 1, "a spent budget leaves the rest for the next turn ([turns] turns)")
	TEST_ASSERT_EQUAL(json_encode(attr.walk_result(W)), json_encode(whole), "the slices add up to the report")
	qdel(attr)

/// The bookkeeping cost, measured: the whole per-call price of an attributed callback (two TICK_USAGE reads and note()) over a working set of
/// keys, with the allocation check. The bound is generous (the test world is a loaded machine); the measured figure is logged.
/datum/unit_test/km_attr_overhead

/datum/unit_test/km_attr_overhead/Run()
	var/datum/km_attr/attr = new
	var/list/keys = list()
	for(var/i in 1 to 64)
		keys += "cb[i]"
	var/list/types = list(/obj/machinery/light, /obj/item/gun, /obj/structure/table, /obj/machinery/door)
	// Warm up: make every row, then count them.
	for(var/t in types)
		for(var/k in keys)
			attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, t, k, 0.01)
	var/rows_before = attr.n_rows
	var/runs = 200000
	var/bare_start = REALTIMEOFDAY
	var/sink = 0
	for(var/i in 1 to runs)
		var/started = TICK_USAGE
		sink += TICK_USAGE_TO_MS(started)
	var/bare_ds = REALTIMEOFDAY - bare_start
	var/start = REALTIMEOFDAY
	for(var/i in 1 to runs)
		var/started = TICK_USAGE
		attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, types[1 + (i % 4)], keys[1 + (i % 64)], TICK_USAGE_TO_MS(started))
		if(!(i % 500))
			attr.end_tick(FALSE) // ticks pass: the touched list resets
	var/with_ds = REALTIMEOFDAY - start
	var/per_call_us = max(with_ds - bare_ds, 0) * 100000 / runs
	var/total_us = with_ds * 100000 / runs
	TEST_NOTICE(src, "km_attr bookkeeping: [round(per_call_us, 0.01)] us per attributed call over the two TICK_USAGE reads ([round(total_us, 0.01)] us per call in all, [runs] calls, [rows_before] rows)")
	TEST_ASSERT_EQUAL(attr.n_rows, rows_before, "no row was made after warm-up: the hot path allocates nothing")
	TEST_ASSERT_EQUAL(attr.notes, 256 + runs, "every call was counted")
	TEST_ASSERT(total_us < 15, "an attributed call costs [total_us] us; the bookkeeping must stay a few microseconds")
	TEST_ASSERT(sink >= 0, "the bare loop ran")
	qdel(attr)
	return

// ---------------------------------------------------------------- the slow-tick trace

/// A work-item owner whose handler takes a couple of milliseconds, for a span the trace must name.
/datum/test_work_owner/slow_burner

/datum/test_work_owner/slow_burner/proc/burn(dt as num) as null
	var/started = TICK_USAGE
	while(TICK_USAGE_TO_MS(started) < 3)
		continue

/datum/unit_test/km_slow_tick_trace_names_items

/datum/unit_test/km_slow_tick_trace_names_items/Run()
	var/datum/tick_meter/M = new(16)
	var/datum/slow_tick/S = M.slow
	S.span(KM_SPAN_ITEM, "test:small_item", 0.4, KERNEL_PHASE_P)
	S.span(KM_SPAN_ITEM, "test:slow_item", 120, KERNEL_PHASE_P)
	S.span(KM_SPAN_ITEM, "test:mid_item", 15, KERNEL_PHASE_K)
	M.attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "heavy_timer", 40)
	M.charge(KM_SYS_SCHED_CORE, 55)
	// Under the threshold: nothing is traced, and the ring still empties.
	M.end_tick(150, 0)
	TEST_ASSERT_EQUAL(S.traces, 0, "a tick under the threshold is not traced")
	TEST_ASSERT_EQUAL(S.n, 0, "and its spans are gone")
	S.span(KM_SPAN_ITEM, "test:small_item", 0.4, KERNEL_PHASE_P)
	S.span(KM_SPAN_ITEM, "test:slow_item", 120, KERNEL_PHASE_P)
	S.span(KM_SPAN_ITEM, "test:mid_item", 15, KERNEL_PHASE_K)
	M.attr.note(KA_KIND_CALLBACK, KM_SYS_SCHED_CORE, /obj/machinery/light, "heavy_timer", 40)
	M.charge(KM_SYS_SCHED_CORE, 55)
	var/list/phases = list(20, 0, 0, 0, 0, 126, 0, 0)
	S.note_kernel(phases, 150, 1, 146, 4, alist("vg_frame" = 0))
	M.end_tick(600, 0)
	TEST_ASSERT_EQUAL(S.traces, 1, "a tick over 200% is traced")
	var/list/top = S.last_rows
	TEST_ASSERT_EQUAL(top[1][2], "test:slow_item", "the slowest item ranks first: [S.last_trace]")
	TEST_ASSERT_EQUAL(top[1][3], 120, "with its time")
	TEST_ASSERT(findtext(S.last_trace, "item test:slow_item 120ms"), "the line names it: [S.last_trace]")
	TEST_ASSERT(findtext(S.last_trace, "/obj/machinery/light -> heavy_timer 40ms"), "and the timer callback behind sched_core: [S.last_trace]")
	TEST_ASSERT(findtext(S.last_trace, "sched_core 55ms"), "and the system charges: [S.last_trace]")
	// Phase K took 20 ms and one 15 ms item explains it; phase P took 126 with 120.4 itemised; the rest are rows of their own.
	TEST_ASSERT(findtext(S.last_trace, "phase K time not itemised 5ms"), "time a phase's items do not cover is its own row: [S.last_trace]")
	TEST_ASSERT(findtext(S.last_trace, "K=20 P=126"), "the header lists the phases: [S.last_trace]")
	TEST_ASSERT_EQUAL(S.n, 0, "the ring is empty for the next tick")
	TEST_ASSERT_EQUAL(S.kview, null, "and so is the kernel's view")
	// A full ring keeps the heaviest spans.
	for(var/i in 1 to KM_SLOW_SPANS + 5)
		S.span(KM_SPAN_ITEM, "filler", 1, KERNEL_PHASE_P)
	S.span(KM_SPAN_ITEM, "late_heavy", 90, KERNEL_PHASE_P)
	var/found = FALSE
	for(var/i in 1 to S.n)
		if(S.span_key[i] == "late_heavy")
			found = TRUE
	TEST_ASSERT(found, "a heavy span arriving at a full ring displaces a light one")
	TEST_ASSERT_EQUAL(S.n, KM_SLOW_SPANS, "the ring never grows past its size")
	qdel(M)
	return

/datum/unit_test/km_slow_tick_run_item_records_a_span

/datum/unit_test/km_slow_tick_run_item_records_a_span/Run()
	var/datum/controller/kernel/K = new
	K.expect_errors = TRUE
	var/datum/tick_meter/live = km_meter()
	live.slow.clear()
	var/datum/test_work_owner/slow_burner/O = new
	var/datum/work_item/test_fixture/W = K.register_work(/datum/test_work_owner/slow_burner, test_work_item(O, TYPE_PROC_REF(/datum/test_work_owner/slow_burner, burn), phase = KERNEL_PHASE_R))
	TEST_ASSERT(K.run_item(W, WORK_TEST_LIMIT, 100), "the slow item ran")
	var/datum/slow_tick/S = live.slow
	var/at = 0
	for(var/i in 1 to S.n)
		if(S.span_key[i] == W.key)
			at = i
	TEST_ASSERT(at, "the run left a span named by the item's key ([S.n] spans)")
	TEST_ASSERT(S.span_ms[at] >= 2, "with its time: [S.span_ms[at]] ms")
	TEST_ASSERT_EQUAL(S.span_phase[at], KERNEL_PHASE_R, "and its phase")
	S.clear()
	return
