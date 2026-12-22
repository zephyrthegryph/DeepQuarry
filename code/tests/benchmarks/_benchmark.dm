// Benchmark framework. Compiled only under -DBENCHMARK (the `bench` build
// target; see doc/testing.md). A benchmark build boots like a unit-test build,
// but RunUnitTests() hands over to RunBenchmarks(), which runs the scenarios
// named in the `bench` world parameter and writes data/bench/scenarios.json.
//
// Scenarios are /datum/benchmark subtypes with an `id`. Each reports numbers
// through metric() and structured context through detail(); the framework adds
// tick/overrun statistics, subsystem costs, memory readings and runtimes.
// Process memory comes from the external runner (tools/build/lib/bench.ts),
// which samples DreamDaemon and keeps data/bench/process.json current.

#define BENCHMARK_RESULTS_FILE "data/bench/scenarios.json"
#define BENCHMARK_PROCESS_FILE "data/bench/process.json"

/datum/benchmark
	/// Scenario name used on the command line. Types without an id are abstract.
	var/id //: text|null
	var/description = ""
	/// Included when `bench` runs without a scenario list.
	var/default_scenario = FALSE
	var/list/metrics
	var/list/details
	var/list/phases
	/// World parameters for this run; scenario options are `bench_<name>=value`.
	var/list/params
	/// Set by `bench_profile=1`: wrap each window in the BYOND proc profiler.
	var/profiling = FALSE
	var/window_start_position //: num|null
	var/window_start_time //: num|null
	/// __verdigris_ffi_calls when the window began.
	var/window_start_ffi_calls = 0
	var/list/window_work_cost
	var/list/window_system_fires
	/// The scheduler's world wakes when the window began.
	var/window_world_wakes = 0
	/// The machine world service's cumulative step time at the window start (it is no subsystem).
	var/window_machines_ms = 0
	var/window_stat_evals = 0
	var/window_stat_read_computes = 0
	var/window_sched_deadlines = 0

/// The scenario body. Call fail() to abort with a reason.
/datum/benchmark/proc/Run() as null
	return

/// Records a scalar measurement. `better` is "lower", "higher" or "none"; it
/// drives regression detection in `bench-compare`. `metric_class` is "count"
/// (load-independent — FFI calls, reactor wakes, subsystem fire/work counts,
/// atom/list census, memory bytes — compared directly against a baseline) or
/// "timing" (wall-clock/tick cost — compared only when both runs were taken
/// under similar machine load; see tools/build/lib/bench.ts loadSimilar()).
/datum/benchmark/proc/metric(name as text, value as num, unit = "" as text, better = "lower" as text, metric_class = "timing" as text) as null
	LAZYSET(metrics, name, list("value" = value, "unit" = unit, "better" = better, "class" = metric_class))

/// Shorthand for a load-independent count/size metric.
/datum/benchmark/proc/count_metric(name as text, value as num, unit = "" as text, better = "lower" as text) as null
	metric(name, value, unit, better, "count")

/// Records structured context that isn't compared (tables, breakdowns).
/datum/benchmark/proc/detail(name as text, value) as null
	LAZYSET(details, name, value)

/// Reads a scenario option from the `bench_<name>` world parameter.
/datum/benchmark/proc/param(name as text, default_value as num|text)
	var/value = params?["bench_[name]"]
	if(isnull(value))
		return default_value
	if(isnum(default_value))
		var/number = text2num(value)
		return isnull(number) ? default_value : number
	return value

/datum/benchmark/proc/fail(reason as text) as null
	CRASH("benchmark [id] failed: [reason]")

/// Waits for deferred asset generation so it isn't measured as scenario work.
/datum/benchmark/proc/wait_for_assets(timeout_seconds = 120 as num) as null
	timeout_seconds = param("asset_timeout", timeout_seconds) // --arg=asset_timeout=N: a slow sheet generation on a loaded machine
	var/waited = 0
	while((length(asset_loading_generate_queue()) || asset_loading_assets_generating() || asset_loading_last_queue_len()) && waited++ < world.fps * timeout_seconds)
		stoplag()
	if(waited >= world.fps * timeout_seconds)
		fail("deferred assets did not settle within [timeout_seconds]s")
	metric("assets_settle_seconds", waited / world.fps, "s", "none")

/// Sleeps until `subsystem` has fired `count` more times.
/datum/benchmark/proc/wait_fires(datum/system/subsystem, count as num, timeout_seconds = 300 as num) as null
	var/target = subsystem.times_fired + count
	var/deadline = REALTIMEOFDAY + timeout_seconds * 10
	while(subsystem.times_fired < target)
		if(REALTIMEOFDAY > deadline)
			fail("[subsystem.name] fired [count - (target - subsystem.times_fired)]/[count] times in [timeout_seconds]s")
		stoplag()

/datum/benchmark/proc/wait_seconds(seconds as num) as null
	var/until = REALTIMEOFDAY + seconds * 10
	while(REALTIMEOFDAY < until)
		stoplag()

/// Starts a measurement window. Pair with end_window().
/datum/benchmark/proc/begin_window() as null
	stoplag() // start on a fresh tick so setup work isn't counted
	Kernel.perf_outliers.Cut()
	Kernel.perf_worst_tick = list()
	window_start_position = Kernel.perf_samples_total + 1
	window_start_time = REALTIMEOFDAY
	window_start_ffi_calls = __verdigris_ffi_calls
	window_work_cost = list()
	window_world_wakes = GLOB.live_scheduler?.world_wakes
	window_machines_ms = kernel().work_cost_of(/datum/system/machines)["total_ms"]
	window_stat_evals = GLOB.stat_evals
	window_stat_read_computes = GLOB.stat_read_computes
	GLOB.stat_read_compute_by = list()

	window_sched_deadlines = benchmark_deadline_count()
	window_system_fires = kernel_system_fire_counts()
	for(var/datum/system/system as anything in window_system_fires)
		window_work_cost[system] = kernel().work_cost_of(system.type)
	if(profiling)
		world.Profile(PROFILE_CLEAR) // each window's dump covers only that window
		world.Profile(PROFILE_CLEAR, type = "sendmaps")
		SSprofiler.StartProfiling()

/// Ends a window and records tick, overrun and subsystem statistics under `prefix`.
/datum/benchmark/proc/end_window(prefix = "window" as text) as /list
	var/elapsed_seconds = max((REALTIMEOFDAY - window_start_time) * 0.1, 0.1)
	var/list/tick = Kernel.performance_window(elapsed_seconds, Kernel.perf_index_of(window_start_position))
	metric("[prefix]_seconds", elapsed_seconds, "s", "none")
	metric("[prefix]_tick_avg", tick["avg"], "%")
	metric("[prefix]_tick_p50", tick["p50"], "%")
	metric("[prefix]_tick_p95", tick["p95"], "%")
	metric("[prefix]_tick_p99", tick["p99"], "%")
	metric("[prefix]_tick_max", tick["max"], "%")
	metric("[prefix]_overruns", tick["overruns"], "ticks")
	metric("[prefix]_overrun_ratio", tick["samples"] ? tick["overruns"] / tick["samples"] : 0, "ratio")
	metric("[prefix]_tps", tick["tps"], "tps", "higher")
	// FFI call counts are load-independent (same work happens regardless of
	// how fast the machine gets through it), unlike the timings above.
	count_metric("[prefix]_ffi_calls", __verdigris_ffi_calls - window_start_ffi_calls, "calls")
	// Stat work: recomputes after an input changed, and reads that composed a value nothing had cached (code/engine/stats/recompute.dm).
	count_metric("[prefix]_stat_evals", GLOB.stat_evals - window_stat_evals, "evals")
	count_metric("[prefix]_stat_read_computes", GLOB.stat_read_computes - window_stat_read_computes, "computes")
	var/list/by_stat = sortTim(GLOB.stat_read_compute_by.Copy(), GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	if(length(by_stat) > 30)
		by_stat.Cut(31)
	detail("[prefix]_stat_read_computes_by", by_stat)
	var/list/subsystems = list()
	var/total_work_items = 0
	// Systems with periodic work (air, lighting, ticker, tgui, garbage ...), by name.
	for(var/datum/system/system as anything in window_system_fires)
		var/fires = system.times_fired - window_system_fires[system]
		var/alist/before = window_work_cost[system]
		var/alist/current = kernel().work_cost_of(system.type)
		var/runs = current["runs"] - before["runs"]
		var/total_ms = current["total_ms"] - before["total_ms"]
		if(!fires && !runs && !total_ms)
			continue
		total_work_items += runs
		subsystems[system.name] = list(
			"measured_total_ms" = total_ms,
			"ms_per_run" = runs ? total_ms / runs : 0,
			"fires" = fires,
			"avg_cost_ms" = system.fire_cost,
			"estimated_total_ms" = system.fire_cost * fires,
			"tick_usage" = 0,
			"tick_overrun" = system.tick_overrun,
			"work_items" = runs,
		)
		count_metric("[prefix]_[system.name]_fires", fires, "fires")
	count_metric("[prefix]_total_work_items", total_work_items, "items")
	detail("[prefix]_subsystems", subsystems)
	// Cumulative work captures rare spikes even after the rolling average decays.
	var/list/air = subsystems[SSair.display_name()]
	metric("[prefix]_air_ms", air ? air["measured_total_ms"] : 0, "ms")
	// Per-second rates: windows measured in subsystem cycles last as long as
	// that subsystem's cadence, so totals only compare at equal length.
	metric("[prefix]_air_ms_per_s", (air ? air["measured_total_ms"] : 0) / elapsed_seconds, "ms/s")
	// Machine system work uses the kernel's cumulative measured cost, not an estimate.
	metric("[prefix]_machines_ms_per_s", (kernel().work_cost_of(/datum/system/machines)["total_ms"] - window_machines_ms) / elapsed_seconds, "ms/s")

	metric("[prefix]_ffi_calls_per_s", (__verdigris_ffi_calls - window_start_ffi_calls) / elapsed_seconds, "calls/s")
	// Rust world wakes by owner type (cumulative since boot) and this window's wake count.
	// Wake count is load-independent (it's driven by game events, not wall clock).
	var/list/world_step = world_diagnostics()
	world_step["window_wakes"] = world_step["total_wakes"] - window_world_wakes
	count_metric("[prefix]_world_wakes", world_step["window_wakes"], "wakes", "lower")
	// deadline wheel entries (timers, task steps, throttles) at the window's ends: a boot
	// backlog still draining shows as a large start count falling over the window.
	count_metric("[prefix]_wheel_deadlines_start", window_sched_deadlines, "entries")
	count_metric("[prefix]_wheel_deadlines_end", benchmark_deadline_count(), "entries")
	detail("[prefix]_world_step", world_step)
	detail("[prefix]_outliers", Kernel.perf_outliers.Copy())
	detail("[prefix]_worst_tick", LAZYCOPY(Kernel.perf_worst_tick))
	// What is inside sched_core and appearance_drain, by callback, reaction and redrawn type (cumulative since boot; the
	// settle rows count only what ran after init): names the owner type and proc behind a heavy tick.
	detail("[prefix]_attribution", km_meter().attr.report(30))
	if(profiling)
		SSprofiler.StopProfiling()
		SSprofiler.DumpFile(allow_yield = FALSE)
	return tick

/// Entries on the scheduler's deadline wheel right now.
/proc/benchmark_deadline_count() as num
	. = 0
	var/datum/time_scheduler/sched = time_scheduler()
	for(var/list/L as anything in sched?.buckets)
		. += length(L) / 4

/// Records a named point in time with process memory and every Rust metric.
/datum/benchmark/proc/mark(name as text) as null
	var/list/process = benchmark_process_memory()
	var/list/rust = verdigris_metrics_list()
	LAZYINITLIST(phases); phases += list(list(
		"name" = name,
		"world_time" = world.time,
		"realtime" = REALTIMEOFDAY,
		"process" = process,
		"rust" = rust,
	))
	// Process RSS is load-sensitive machine-wide (other processes' pages get
	// evicted/resident too), but the Rust heap and byte counts below reflect
	// this world's own allocations, so they're COUNT metrics.
	if(islist(process) && !isnull(process["private_mb"]))
		metric("[name]_private_mb", process["private_mb"], "MB")
	if(!islist(rust))
		return
	if(!isnull(rust["alloc.heap.current_bytes"]))
		count_metric("[name]_rust_heap_mb", rust["alloc.heap.current_bytes"] / (1024 * 1024), "MB")
		count_metric("[name]_rust_heap_peak_mb", rust["alloc.heap.peak_bytes"] / (1024 * 1024), "MB")
	// Per-domain Rust heap from the allocator tags (alloc.<tag>.current_bytes).
	for(var/key in rust)
		if(findtext(key, "alloc.") != 1 || findtext(key, ".current_bytes") != length(key) - 13)
			continue
		var/tag = copytext(key, 7, length(key) - 13)
		if(tag == "heap" || tag == "total" || !rust[key])
			continue
		count_metric("[name]_rust_[tag]_mb", rust[key] / (1024 * 1024), "MB")

/// Latest DreamDaemon memory sample written by the runner, or null.
/proc/benchmark_process_memory() as /list
	if(!fexists(BENCHMARK_PROCESS_FILE))
		return null
	var/text = file2text(BENCHMARK_PROCESS_FILE)
	if(!length(text))
		return null
	var/list/decoded
	try
		decoded = json_decode(text)
	catch
		return null
	return decoded

/// Counts live instances by type. Walking every datum takes seconds on the
/// full map, so only memory scenarios call this.
/proc/benchmark_census(top = 40 as num) as /list
	var/list/by_type = list()
	var/total = 0
	for(var/datum/thing)
		total++
		by_type[thing.type]++
		CHECK_TICK
	for(var/atom/thing in world)
		total++
		by_type[thing.type]++
		CHECK_TICK
	var/list/by_root = list("area" = 0, "turf" = 0, "obj" = 0, "mob" = 0, "other_movable" = 0, "datum" = 0)
	for(var/path in by_type)
		var/count = by_type[path]
		if(ispath(path, /area))
			by_root["area"] += count
		else if(ispath(path, /turf))
			by_root["turf"] += count
		else if(ispath(path, /obj))
			by_root["obj"] += count
		else if(ispath(path, /mob))
			by_root["mob"] += count
		else if(ispath(path, /atom/movable))
			by_root["other_movable"] += count
		else
			by_root["datum"] += count
	var/list/top_types = list()
	for(var/path in by_type)
		var/count = by_type[path]
		var/insert_at = 1
		while(insert_at <= length(top_types) && by_type[top_types[insert_at]] >= count)
			insert_at++
		if(insert_at > top)
			continue
		top_types.Insert(insert_at, path)
		if(length(top_types) > top)
			top_types.Cut(top + 1)
	var/list/top_counts = list()
	for(var/path in top_types)
		top_counts["[path]"] = by_type[path]
	return list("total" = total, "distinct_types" = length(by_type), "by_root" = by_root, "top_types" = top_counts)

/// Counts the distinct lists held in instance vars, by owning type and var.
/// Built-in lists (contents, overlays, verbs...) are skipped. A list shared by
/// several instances counts once, against the first holder seen.
/proc/benchmark_var_lists(top = 60 as num) as /list
	var/static/list/skip = list("vars" = TRUE, "contents" = TRUE, "overlays" = TRUE, "underlays" = TRUE, "verbs" = TRUE, "vis_contents" = TRUE, "vis_locs" = TRUE, "locs" = TRUE, "filters" = TRUE, "screen" = TRUE, "images" = TRUE, "group" = TRUE, "client_images" = TRUE, "transform" = TRUE)
	var/list/seen = list()
	var/list/by_key = list()
	var/total = 0
	var/empty = 0
	var/entries = 0
	var/list/holders = list()
	for(var/datum/thing)
		holders += thing
	for(var/atom/thing in world)
		holders += thing
	for(var/datum/thing as anything in holders)
		for(var/name in thing.vars)
			if(skip[name])
				continue
			var/list/value = thing.get_var_by_name(name)
			if(!islist(value))
				continue
			var/key = ref(value)
			if(seen[key])
				continue
			seen[key] = TRUE
			total++
			var/len = length(value)
			entries += len
			if(!len)
				empty++
			by_key["[thing.type].[name]"]++
		CHECK_TICK
	holders.Cut()
	by_key = sortTim(by_key, GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	if(length(by_key) > top)
		by_key.Cut(top + 1)
	return list("total" = total, "empty" = empty, "entries" = entries, "top" = by_key)

/// Compiled type counts; every type costs memory whether or not it's instanced.
/proc/benchmark_type_counts() as /list
	var/atoms = length(typesof(/atom))
	return list(
		"area" = length(typesof(/area)),
		"turf" = length(typesof(/turf)),
		"obj" = length(typesof(/obj)),
		"mob" = length(typesof(/mob)),
		"atom" = atoms,
		"datum" = length(typesof(/datum)) - atoms,
	)

/// system -> times_fired, for every registered system (a window's start reading).
/proc/kernel_system_fire_counts() as /list
	. = list()
	for(var/datum/system/system as anything in kernel_pure_systems())
		.[system] = system.times_fired

/proc/benchmark_subsystem_init_times() as /list
	var/list/times = list()
	for(var/datum/system/system as anything in kernel_pure_systems())
		if(system.init_time_ms)
			times[system.name] = system.init_time_ms
	return times

/proc/RunBenchmarks() as null
	CHECK_TICK
	benchmark_rust_mark("bench: start")
	// Same isolation as RunUnitTests: mapped patrol bots add unrelated load.
	for(var/mob/living/bot/map_bot in world)
		qdel(map_bot)
	SSticker.set_round_end_delay(TRUE)

	var/list/params = world.params
	var/list/available = list()
	for(var/datum/benchmark/path as anything in subtypesof(/datum/benchmark))
		if(initial(path.id))
			available[initial(path.id)] = path

	var/list/requested = list()
	var/requested_text = params["bench"]
	if(!length(requested_text) || requested_text == "default")
		for(var/scenario_id in available)
			var/datum/benchmark/path = available[scenario_id]
			if(initial(path.default_scenario))
				requested += scenario_id
	else if(requested_text == "all")
		requested = available.Copy()
	else
		requested = splittext(requested_text, ",")

	var/list/results = list()
	var/list/unit_results = list()
	log_test("Benchmark run starting: [jointext(requested, ", ")]")
	for(var/scenario_id in requested)
		var/datum/benchmark/path = available[scenario_id]
		var/list/result = list("id" = scenario_id)
		if(!path)
			result["status"] = "unknown"
			result["error"] = "No benchmark with id '[scenario_id]'. Available: [jointext(available, ", ")]"
			GLOB.failed_any_test = TRUE
			log_test("::error::Unknown benchmark '[scenario_id]'")
		else
			var/datum/benchmark/scenario = new path
			scenario.params = params
			scenario.profiling = !!text2num(params["bench_profile"] || "0")
			result["description"] = scenario.description
			var/runtimes_before = GLOB.total_runtimes
			var/start = REALTIMEOFDAY
			log_test("Benchmark [scenario_id]: running")
			// Every scenario reports the same kernel numbers over its whole run (kernel_metrics.dm).
			var/datum/km_stats_set/kernel_run = km_meter().open_set(GLOB.live_scheduler)
			var/kernel_start_position = Kernel.perf_samples_total + 1
			try
				scenario.Run()
				result["status"] = "passed"
			catch(var/exception/error)
				result["status"] = "failed"
				result["error"] = "[error.name] ([error.file]:[error.line])"
				GLOB.failed_any_test = TRUE
				log_test("::error::Benchmark [scenario_id] failed: [error.name]")
			km_meter().close_set(kernel_run)
			scenario.record_scenario_kernel_metrics(kernel_run, kernel_start_position, start)
			qdel(kernel_run)
			km_write_tick_series(scenario_id)
			result["duration_seconds"] = (REALTIMEOFDAY - start) / 10
			result["runtimes"] = GLOB.total_runtimes - runtimes_before
			result["metrics"] = (scenario.metrics || list())
			result["details"] = (scenario.details || list())
			result["phases"] = (scenario.phases || list())
			log_test("Benchmark [scenario_id]: [result["status"]] in [result["duration_seconds"]]s, [length(scenario.metrics)] metrics")
			qdel(scenario)
		results[scenario_id] = result
		unit_results["/datum/benchmark/[scenario_id]"] = list(
			"status" = result["status"] == "passed" ? UNIT_TEST_PASSED : UNIT_TEST_FAILED,
			"message" = result["error"] || "",
			"name" = "/datum/benchmark/[scenario_id]",
			"duration_ds" = (result["duration_seconds"] || 0) * 10,
		)
	SSticker.set_round_end_delay(FALSE)

	var/list/document = list(
		"byond_version" = "[world.byond_version].[world.byond_build]",
		"map" = using_map?.name,
		"world" = list("maxx" = world.maxx, "maxy" = world.maxy, "maxz" = world.maxz, "fps" = world.fps),
		"init_seconds" = Kernel.initializations_seconds,
		"subsystem_init_ms" = benchmark_subsystem_init_times(),
		"total_runtimes" = GLOB.total_runtimes,
		"scenarios" = results,
	)
	fdel(BENCHMARK_RESULTS_FILE)
	text2file(json_encode(document), BENCHMARK_RESULTS_FILE)
	// The runner's watchdog waits on unit_tests.json, as for dm-test.
	fdel("data/unit_tests.json")
	file("data/unit_tests.json") << json_encode(unit_results)
	log_test("Benchmark run finished.")
	SSticker.request_round_ending(ADMIN_FORCE_END_ROUND)
	SSticker.declare_completion()

#undef BENCHMARK_RESULTS_FILE
#undef BENCHMARK_PROCESS_FILE

/// Estimated DM memory per type: instances, vars changed from their compiled
/// value, lists held in vars and their entries, and an estimate of bytes.
/// Vars are walked on up to `sample` instances per type and scaled by the
/// type's count (a full walk of every var of every datum outlives the bench
/// watchdog). BYOND has no memory profiler, so the estimate is a model: 48
/// bytes per datum (96 per atom), 12 per changed var, 32 per list and 12 per
/// entry (24 for an associative one). Built-in lists are skipped.
/proc/benchmark_type_memory(top = 20 as num, sample = 200 as num) as /list
	var/static/list/skip = list("vars" = TRUE, "contents" = TRUE, "overlays" = TRUE, "underlays" = TRUE, "verbs" = TRUE, "vis_contents" = TRUE, "vis_locs" = TRUE, "locs" = TRUE, "filters" = TRUE, "screen" = TRUE, "images" = TRUE, "group" = TRUE, "client_images" = TRUE, "transform" = TRUE, "type" = TRUE, "parent_type" = TRUE)
	// type -> list(count, sampled, changed vars, lists, entries, assoc entries, var name -> entries)
	var/list/rows = list()
	for(var/datum/thing)
		benchmark_type_memory_visit(thing, rows, skip, sample)
		CHECK_TICK
	for(var/atom/thing in world)
		benchmark_type_memory_visit(thing, rows, skip, sample)
		CHECK_TICK
	var/list/estimates = list()
	var/total = 0
	for(var/path in rows)
		var/list/row = rows[path]
		var/scale = row[2] ? row[1] / row[2] : 0
		var/header = ispath(path, /atom) ? 96 : 48
		// Overlay/vis entries: ~8 bytes per ref plus the list header when non-empty (approx 32).
		var/bytes = row[1] * header + scale * (row[3] * 12 + row[4] * 32 + row[5] * 12 + row[6] * 12 + row[8] * 8 + row[9] * 8)
		estimates[path] = bytes
		total += bytes
	estimates = sortTim(estimates, GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	var/list/out = list()
	for(var/path in estimates)
		if(length(out) >= top)
			break
		var/list/row = rows[path]
		var/scale = row[2] ? row[1] / row[2] : 0
		var/list/by_var = sortTim(row[7], GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
		if(length(by_var) > 3)
			by_var.Cut(4)
		out["[path]"] = list(
			"instances" = row[1],
			"changed_vars" = round(row[2] ? row[3] / row[2] : 0, 0.1),
			"lists" = round(row[4] * scale),
			"list_entries" = round(row[5] * scale),
			"overlay_entries" = round(row[8] * scale),
			"vis_contents_entries" = round(row[9] * scale),
			"est_mb" = round(estimates[path] / 1048576, 0.01),
			"top_list_vars" = by_var,
		)
	return list("total_est_mb" = round(total / 1048576, 0.1), "top" = out)

/proc/benchmark_type_memory_visit(datum/thing, list/rows, list/skip, sample as num) as null
	var/list/row = rows[thing.type]
	if(!row)
		row = list(0, 0, 0, 0, 0, 0, list(), 0, 0)
		rows[thing.type] = row
	row[1]++
	if(row[2] >= sample)
		return
	row[2]++
	if(isatom(thing))
		var/atom/A = thing
		// Appearance overhead: every overlay/underlay entry is a shared appearance
		// ref, and a non-empty list is its own allocation on the atom.
		row[8] += length(A.overlays) + length(A.underlays)
		if(ismovable(A))
			var/atom/movable/AM = A
			row[9] += length(AM.vis_contents)
	var/list/by_var = row[7]
	for(var/name in thing.vars)
		if(skip[name])
			continue
		var/value = thing.get_var_by_name(name)
		if(value != thing.initial_var_by_name(name))
			row[3]++
		if(!islist(value))
			continue
		var/list/L = value
		var/len = length(L)
		row[4]++
		row[5] += len
		if(len && !isnum(L[1]) && !isnull(L[L[1]]))
			row[6] += len
		by_var[name] += len + 1

// Keyed by subsystems (singletons).

/// Load-independent work done so far: the same boot does the same work whatever else the machine runs, so these compare from one run where timings need many.
/datum/benchmark/proc/work_counts() as /list
	var/list/looks = GLOB.refresh_look_stats
	return list(
		"writes_published" = GLOB.plan_reader_probes,
		"writes_preinit" = GLOB.state_changed_preinit_skipped,
		"relation_writes_spared" = GLOB.own_field_memo_spared,
		"relation_writes_full_path" = GLOB.own_field_full_paths,
		"construction_writes_noted" = GLOB.construction_writes_noted,
		"construction_writes_published" = GLOB.construction_writes_published,
		"ctor_plans_built" = ctor_plans_built,
		"stat_evals" = GLOB.stat_evals,
		"stat_read_computes" = GLOB.stat_read_computes,
		"rel_index_writes" = GLOB.rel_index_writes,
		"ffi_calls" = __verdigris_ffi_calls,
		"looks_first" = looks["first"] || 0,
		"looks_changed" = looks["changed"] || 0,
		"looks_same" = looks["same"] || 0,
		"draws_spared" = GLOB.refresh_dispatched_draws_spared,
		"draws_dirtied" = GLOB.draw_n["dirtied"],
		"draws_filed" = GLOB.draw_n["filed_total"],
		"draws_drained" = GLOB.draw_n["drawn"],
		"draw_drain_ms" = GLOB.draw_drain_ms,
	)

/datum/benchmark/proc/work_metrics(prefix as text, list/since) as null
	var/list/now = work_counts()
	for(var/name in now)
		count_metric("[prefix]_work_[name]", now[name] - (since ? since[name] : 0), "count")
	// Timers and draws fired since the census last took them, whatever their source.
	var/list/churn = GLOB.churn_census.take()
	for(var/kind in list("timer", "draw"))
		var/total = 0
		var/list/rows = churn[kind]
		for(var/key in rows)
			total += rows[key]
		count_metric("[prefix]_work_[kind]s", total, "count")
