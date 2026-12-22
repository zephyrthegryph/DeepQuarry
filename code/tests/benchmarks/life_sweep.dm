// Mob Life scheduler cost across mob counts (doc/rewrite/archive/life_sequence_benchmark.md).
//
// The same file runs on both schedulers being compared; each branch supplies the three
// adapter procs in life_sweep_adapter.dm:
//   life_bench_frames(mobs)  Life frames delivered to these mobs so far
//   life_bench_ms()      milliseconds spent so far in the subsystem that runs Life
//   life_bench_scheduler() a label
// One boot measures every configuration in turn: spawn, settle, measure a window, delete.
// <cfg>_life_ms_per_s is the scheduler pass alone (what SSbehaviours.fire() measured before the kernel), so it
// compares across that change; <cfg>_phase_ms_per_s is the kernel's whole N..R span (native frame and work items too).
//   tools/build/build.sh bench --scenario=life_sweep -DOM_NO_STAGE_PROFILE [--arg=seconds=40] [--arg=configs=h32,mix]

/datum/benchmark/life_sweep
	id = "life_sweep"
	description = "Mob Life cost for 32/128/512 humans and a simple-mob mix with hibernation"

/datum/benchmark/life_sweep/Run()
	wait_for_assets()
	var/list/turf/open/turfs = build_floor_fixture(param("width", 26))
	// Breathable station air, so humans run their normal living content instead of suffocating.
	for(var/turf/open/fixture_turf as anything in turfs)
		for(var/datum/gas/gas as anything in fixture_turf.turf_air().get_gases())
			fixture_turf.turf_air().set_moles(gas, 0)
		fixture_turf.turf_air().set_moles(/datum/gas/oxygen, MOLES_O2STANDARD)
		fixture_turf.turf_air().set_moles(/datum/gas/nitrogen, MOLES_N2STANDARD)
		heat_set(fixture_turf.turf_air(), T20C)
		fixture_turf.air_update_turf(FALSE, FALSE)
	var/seconds = param("seconds", 40)
	detail("life_sweep_scheduler", life_bench_scheduler())
	// name = list(humans, busy mice, idle mice)
	var/list/configs = list(
		"h32" = list(32, 0, 0),
		"h128" = list(128, 0, 0),
		"h512" = list(512, 0, 0),
		"mix" = list(64, 96, 288),
	)
	// --arg=configs=h32,mix runs only those (all of them by default).
	var/only = param("configs", "")
	var/list/wanted = length(only) ? splittext(only, ",") : null
	for(var/name in configs)
		if(wanted && !(name in wanted))
			continue
		var/list/config = configs[name]
		run_config(name, turfs, config[1], config[2], config[3], seconds)

/datum/benchmark/life_sweep/proc/run_config(name as text, list/turfs /*: list(/turf) */, humans, busy_mice, idle_mice, seconds as num) as null
	var/list/mob/living/mobs = list()
	var/living_count = 0
	mark("[name]_before")
	for(var/i in 1 to humans)
		var/mob/living/carbon/human/H = new(pick(turfs))
		// Humans are low priority: without this they'd skip Life on a z-level with no players.
		H.set_low_priority(FALSE)
		mobs += H
		CHECK_TICK
	for(var/i in 1 to busy_mice + idle_mice)
		var/mob/living/simple_mob/animal/passive/mouse/M = new(pick(turfs))
		benchmark_quiet_simple_mob(M)
		M.set_low_priority(FALSE)
		if(i <= busy_mice)
			// A long sleep kept the old scheduler's status systems (and so its Life) running; on the
			// engine it is a timed contribution nothing ticks (life_sequence_benchmark.md).
			M.status_set(STAT_SLEEPING, 100000)
		mobs += M
		CHECK_TICK
	living_count = length(mobs)
	metric("[name]_mobs", living_count, "mobs", "none")
	mark("[name]_spawned")
	// Settle: let idle mobs hibernate and every mob reach its steady state.
	wait_seconds(12)
	var/frames_before = life_bench_frames(mobs)
	var/ms_before = life_bench_ms()
	var/pass_ms_before = life_bench_pass_ms()
	begin_window()
	wait_seconds(seconds)
	var/list/tick = end_window(name)
	var/frames = life_bench_frames(mobs) - frames_before
	var/ms = life_bench_ms() - ms_before
	var/pass_ms = life_bench_pass_ms() - pass_ms_before
	var/elapsed = max(seconds, 1)
	metric("[name]_life_frames", frames, "frames", "none")
	metric("[name]_life_frames_per_mob_s", frames / living_count / elapsed, "frames", "none")
	metric("[name]_life_ms", ms, "ms")
	metric("[name]_life_ms_per_s", ms / elapsed, "ms/s")
	// life_ms is the scheduler pass alone (comparable with pre-kernel builds); phase_ms is the whole N..R span.
	metric("[name]_phase_ms_per_s", pass_ms / elapsed, "ms/s")
	metric("[name]_life_us_per_frame", frames ? ms * 1000 / frames : 0, "us")
	var/hibernating = 0
	for(var/mob/living/L as anything in mobs)
		if(life_bench_parked(L))
			hibernating++
	metric("[name]_hibernating", hibernating, "mobs", "none")
	detail("[name]_tick", tick)
	var/list/diag = life_bench_diag()
	if(diag)
		detail("[name]_scheduler", diag)
		metric("[name]_scheduler_breaches", diag["breaches"], "count", "none")
		metric("[name]_scheduler_deferrals", diag["deferrals"], "count", "none")
		metric("[name]_scheduler_late_max_ds", diag["late_max_ds"], "ds", "none")
	for(var/mob/living/L as anything in mobs)
		qdel(L)
		CHECK_TICK
	wait_seconds(5)
