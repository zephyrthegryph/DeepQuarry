/// scheduler profiling panel (completion_plan sec 3.6, K2): per-behaviour and per-lane cost
/// from the scheduler's own counters (run_slot() measures TICK_USAGE per slot and
/// behaviour; profiled pipeline frames time each stage). Opened by the admin verb
/// "Scheduler Profiler" (Debug); tgui interface SchedulerProfiler.tsx.

/datum/system/behaviours
	/// world.time the profiler counters were last cleared (0: since boot).
	var/profile_reset_time = 0 as num

CAPABILITIES(/datum/system/behaviours)
	interface("SchedulerProfiler", title = "Scheduler Profiler", rights = R_DEBUG)
	ui_shape(elapsed_s = num(), last_run_ms = num(), error_count = int(), behind = bool(), shared_bucket = bool(), behaviours = list_of(row(name = schema_text(), type = schema_text(), lane = schema_text(), runs = num(), ms = num(), ms_per_s = num(), us_per_run = num(), call_max_ms = num(), late_max = num(), deferrals = num(), breaches = num(), errors = num(), wakes = num(), parks = num(), population = num(), parked = num())), lanes = list_of(row(name = schema_text(), share = num(), behaviours = int(), runs = num(), ms = num(), ms_per_s = num(), wake_queue = num(), world_queue = num())), stages = list_of(row(key = schema_text(), calls = num(), ms = num(), us_per_call = num())), services = list_of(row(name = schema_text(), type = schema_text(), initialized = bool(), on_demand = bool(), parked = bool(), resuming = bool(), steps = num(), ms = num(), ms_per_s = num(), avg_ms = num(), status = schema_text())), caches = list_of(row(name = schema_text(), hits = nullable(num()), misses = num(), hit_rate = num(), entries = num(), max_entries = num(), evictions = num(), invalidations = num(), kb = num(), policy = schema_text())), world_step = nullable(row(step_ms = num(), total_wakes = num(), last_wakes = num(), dropped = num())))
	op("reset", ui_act("reset"), then(PROC_REF(ui_act_reset)))

/// /datum/system/behaviours's window data.
/datum/system/behaviours/ui_data(datum/act/eval/A)
	var/list/data = list()
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	var/datum/definition_registry/reg = definition_registry()
	var/static/list/lane_names /*: list(text) */ = list("Urgent", "Simulation", "Derived", "Presentation", "Background", "World")
	var/elapsed = max(world.time - profile_reset_time, 1) / (1 SECONDS)
	data["elapsed_s"] = round(elapsed, 0.1)
	data["last_run_ms"] = sched ? round(sched.last_run_ms, 0.001) : 0
	data["error_count"] = sched ? length(sched.errors) : 0
	data["behind"] = last_done ? FALSE : TRUE
	var/list/behaviours = list()
	var/list/lane_ms = new /list(LANE_COUNT)
	var/list/lane_runs = new /list(LANE_COUNT)
	var/list/lane_count = new /list(LANE_COUNT)
	for(var/i in 1 to LANE_COUNT)
		lane_ms[i] = 0
		lane_runs[i] = 0
		lane_count[i] = 0
	var/shared_bucket = FALSE
	if(sched && reg)
		for(var/datum/scheduled_behaviour/B as anything in reg.behaviours)
			if(!B?.id)
				continue
			if(B.id >= SCHED_MAX_STAT_TYPES)
				shared_bucket = TRUE
			var/list/S = (length(sched.stats) >= min(B.id, SCHED_MAX_STAT_TYPES)) ? sched.stats[min(B.id, SCHED_MAX_STAT_TYPES)] : null
			var/ms = S ? S[SCHED_STAT_MS] : 0
			var/runs = S ? S[SCHED_STAT_RUNS] : 0
			var/lane = clamp(B.lane || LANE_SIMULATION, 1, LANE_COUNT)
			var/population = 0
			if(B.id <= length(sched.rings))
				for(var/datum/cadence_ring/R as anything in sched.rings[B.id])
					population += R.population()
			var/parked = 0
			if(istype(B, /datum/work_pipeline))
				var/datum/work_pipeline/P = B
				parked = length(P.parked_on(sched))
			lane_ms[lane] += ms
			lane_runs[lane] += runs
			lane_count[lane] += 1
			behaviours += list(list(
				"name" = B.name || "[B.type]",
				"type" = "[B.type]",
				"lane" = lane_names[lane],
				"runs" = runs,
				"ms" = round(ms, 0.001),
				"ms_per_s" = round(ms / elapsed, 0.001),
				"us_per_run" = runs ? round(ms * 1000 / runs, 0.01) : 0,
				"call_max_ms" = S ? round(S[SCHED_STAT_CALL_MAX], 0.001) : 0,
				"late_max" = S ? S[SCHED_STAT_LATE_MAX] : 0,
				"deferrals" = S ? S[SCHED_STAT_DEFERRALS] : 0,
				"breaches" = S ? S[SCHED_STAT_BREACHES] : 0,
				"errors" = S ? S[SCHED_STAT_ERRORS] : 0,
				"wakes" = S ? S[SCHED_STAT_WAKES] : 0,
				"parks" = S ? S[SCHED_STAT_PARKS] : 0,
				"population" = population,
				"parked" = parked,
			))
	data["behaviours"] = behaviours
	data["shared_bucket"] = shared_bucket
	var/list/world_diag = sched ? world_diagnostics(sched) : null
	var/list/world_queued = world_diag?["queued"]
	var/list/lanes = list()
	for(var/i in 1 to LANE_COUNT)
		lanes += list(list(
			"name" = lane_names[i],
			"share" = sched ? sched.lane_share[i] : 0,
			"behaviours" = lane_count[i],
			"runs" = lane_runs[i],
			"ms" = round(lane_ms[i], 0.001),
			"ms_per_s" = round(lane_ms[i] / elapsed, 0.001),
			"wake_queue" = sched ? length(sched.wake_q?[i]) : 0,
			"world_queue" = world_queued ? world_queued[i] : 0,
		))
	data["lanes"] = lanes
	var/list/stages /*: list(list(text = num|text)) */ = list()
	if(sched)
		for(var/key in sched.stage_cost)
			var/calls = sched.stage_calls[key] || 0
			var/cost = sched.stage_cost[key]
			stages += list(list(
				"key" = key,
				"calls" = calls,
				"ms" = round(cost, 0.001),
				"us_per_call" = calls ? round(cost * 1000 / calls, 0.01) : 0,
			))
	data["stages"] = stages
	// The world services are systems now (their cost is in the systems section); the key stays for the panel.
	data["services"] = list()
	data["caches"] = shared_cache_stats()
	data["world_step"] = null
	if(world_diag)
		data["world_step"] = list(
			"step_ms" = round(world_diag["step_ms"], 0.001),
			"total_wakes" = world_diag["total_wakes"],
			"last_wakes" = world_diag["last_wakes"],
			"dropped" = world_diag["dropped"],
		)
	return data

/datum/system/behaviours/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user || !check_rights_for(user.client, R_DEBUG))
		return FALSE
	return TRUE

/datum/system/behaviours/proc/ui_act_reset(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/datum/time_scheduler/sched = GLOB.live_scheduler
	if(sched)
		sched.stats = list()
		sched.stage_cost = list()
		sched.stage_calls = list()
	// The per-system record (histograms, overrun share, input latency) restarts with it; the flight recorder stays.
	km_meter().live.reset()
	STAMP(src, profile_reset_time, CLOCK_WORLD)
	log_admin("[key_name(user)] reset the scheduler profiler counters.")
	return TRUE

ADMIN_VERB(scheduler_profiler, R_DEBUG, "Scheduler Profiler", "Opens the engine profiler: cost per behaviour, per lane and per pipeline stage.", ADMIN_CATEGORY_DEBUG_INVESTIGATE)
	SSbehaviours.tgui_interact(user.mob)
	feedback_add_details("admin_verb","OMPROF") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!
