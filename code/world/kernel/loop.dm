/// The kernel's host loop (doc/rewrite/scheduling_and_kernel.md sec 1). It wakes every tick, measures drift, decides how much
/// of the tick it may take and runs kernel.tick() (phases K S N U D P R G). There is no subsystem queue: what runs is the
/// systems' work items. The loop keeps the values the rest of the game reads off `Kernel` (iteration, last_run, sleep_delta,
/// tickdrift, current_ticklimit, current_runlevel, processing, ...).

/datum/controller/kernel
	/// The generation of the live loop. A loop that wakes to find another generation has superseded it exits.
	var/loop_gen = 0 as num
	/// Detects a stack overflow that killed the loop's stack (the failsafe asks it).
	var/datum/stack_end_detector/stack_end_detector
	/// Rate limit of Recreate_kernel(): not before this world.time, the window it is forgiven after, how often it ran.
	var/static/restart_clear = 0 as num
	var/static/restart_timeout = 0 as num
	var/static/restart_count = 0 as num

CAPABILITIES(/datum/controller/kernel)
	ref_one(nameof(sched))
	owns_one(nameof(stack_end_detector), /datum/stack_end_detector)
	interface("ControllerOverview")
	ui_shape(fast_update = bool(), rolling_length = num(), subsystems = list_of(row(name = schema_text(), ref = int(), init_order = int(), last_fire = num(), next_fire = num(), can_fire = bool(), doesnt_fire = bool(), cost_ms = num(), wall_cost_last_ms = num(), cpu_cost_ms = num(), cpu_cost_last_ms = num(), suspended_cost_last_ms = num(), run_slices_last = num(), tick_usage = num(), usage_per_tick = num(), tick_overrun = num(), initialized = bool(), initialization_failure_message = nullable(schema_text()))), world_time = num(), map_cpu = num())
	op("toggle_fast_update", ui_act("toggle_fast_update"), then(PROC_REF(ui_act_toggle_fast_update)))
	op("set_rolling_length", ui_act("set_rolling_length", arg("rolling_length", num())), then(PROC_REF(ui_act_set_rolling_length)))
	op("view_variables", ui_act("view_variables", arg("ref", schema_ref(/datum/system))), then(PROC_REF(ui_act_view_variables)))

/// Starts the loop after `delay`, and sticks around to restart it if it ever ends: it runs once per init stage (a later
/// stage completing ends a loop with KERNEL_LOOP_RTN_NEWSTAGES and the next one takes up the new stage's hosts).
/datum/controller/kernel/proc/start_loop(delay)
	set waitfor = 0 // ALLOW(scheduler): kernel code (the host loop)
	if(delay)
		sleep(delay) // ALLOW(scheduler): the kernel's own loop: it is the scheduler, so it sleeps between ticks
	testing("Kernel starting processing")
	var/generation = ++loop_gen
	var/started_stage
	var/rtn = -2
	do
		started_stage = Kernel.init_stage_completed
		rtn = loop(generation, started_stage)
	while (rtn == KERNEL_LOOP_RTN_NEWSTAGES && Kernel.processing > 0 && started_stage < Kernel.init_stage_completed)

	if(generation != loop_gen)
		return // a newer loop replaced this one
	if (rtn >= KERNEL_LOOP_RTN_GRACEFUL_EXIT || Kernel.processing < 0)
		return //this was suppose to happen.
	//loop ended, restart it
	log_game("Kernel loop crashed or runtimed, restarting")
	message_admins("Kernel loop crashed or runtimed, restarting")
	var/rtn2 = Recreate_kernel()
	if (rtn2 <= 0)
		log_game("Failed to restart the kernel loop (Error code: [rtn2]), it's up to the watchdog now")
		message_admins("Failed to restart the kernel loop (Error code: [rtn2]), it's up to the watchdog now")
		watchdog?.defcon = 2

/// Restarts the kernel loop: the old loop (if it is still alive) is superseded and a fresh loop starts from the stage
/// boot reached. Returns 1 when restarted, 0 when one ran too recently, -1 on a runtime.
/// A restart does not touch the systems: their state carries over, which is why it is cheap.
/proc/Recreate_kernel()
	. = -1 //so if we runtime, things know we failed
	var/datum/controller/kernel/K = kernel()
	if (world.time < K.restart_timeout) // ALLOW(sys_world_time_expiry): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
		return 0
	if (world.time < K.restart_clear) // ALLOW(sys_world_time_expiry): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
		K.restart_count = round(K.restart_count / 2)
	var/delay = 5 SECONDS * ++K.restart_count
	K.restart_timeout = world.time + delay // ALLOW(sys_world_time_write): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
	K.restart_clear = world.time + (delay * 2) // ALLOW(sys_world_time_write): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
	try
		K.restart_loop()
	catch(var/exception/e)
		report_caught_exception(e, "Kernel loop restart")
		return -1
	return 1

/// Supersedes the running loop and starts a new one.
/datum/controller/kernel/proc/restart_loop()
	loop_gen++ // the old loop sees a stale generation at its next wake and exits
	Kernel.processing = max(Kernel.processing, 1)
	start_loop(1 SECOND)

/// Drops every work item's in-flight run (a yielded sweep, an open cursor), so the next loop starts them clean.
/datum/controller/kernel/proc/reset_work()
	for(var/datum/work_item/W as anything in work_all)
		W.cursor = 0
		W.yielded = FALSE
		W.next_run = 0
	work_due_reset()

/// One generation of the loop, for init stage `init_stage`. Returns KERNEL_LOOP_RTN_NEWSTAGES when a later stage completed
/// (so start_loop() takes it up), KERNEL_LOOP_RTN_GRACEFUL_EXIT when superseded, or falls out with a negative number when it
/// must be restarted. The kernel carries the values the rest of the game reads.
/datum/controller/kernel/proc/loop(generation, init_stage) as num
	. = -1
	Kernel.init_timeofday = REALTIMEOFDAY
	Kernel.init_time = world.time // ALLOW(sys_world_time_write): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
	Kernel.iteration = 1
	var/sleep_delta = 1

	//setup the stack overflow detector
	rel_set(src, nameof(stack_end_detector), new /datum/stack_end_detector())
	var/datum/handle_sentinel/stack_canary/canary = stack_end_detector.prime_canary()
	canary.use_variable()
	//the actual loop.
	while (1)
		if(generation != loop_gen)
			return KERNEL_LOOP_RTN_GRACEFUL_EXIT
		var/newdrift = ((REALTIMEOFDAY - Kernel.init_timeofday) - (world.time - Kernel.init_time)) / world.tick_lag
		Kernel.tickdrift = max(0, KERNEL_AVERAGE_FAST(Kernel.tickdrift, newdrift))
		var/starting_tick_usage = TICK_USAGE
		Kernel.perf_tick_top_name = "None"
		Kernel.perf_tick_top_usage = 0
		Kernel.perf_tick_peak_usage = starting_tick_usage
		Kernel.perf_tick_start_usage = starting_tick_usage
		LAZYCLEARLIST(Kernel.perf_tick_breakdown)

		if (init_stage != Kernel.init_stage_completed)
			// Initialization deliberately blocks for long stretches. Establish the
			// drift baseline without treating boot work as a gameplay outlier.
			Kernel.olddrift = newdrift
			return KERNEL_LOOP_RTN_NEWSTAGES

		if(newdrift - Kernel.olddrift >= CONFIG_GET(number/drift_dump_threshold))
			Kernel.AttemptProfileDump(CONFIG_GET(number/drift_profile_delay))
		Kernel.olddrift = newdrift
		if (Kernel.processing <= 0)
			Kernel.current_ticklimit = TICK_LIMIT_RUNNING
			sleep(1 SECONDS) // ALLOW(scheduler): the kernel's own loop: it is the scheduler, so it sleeps between ticks
			continue

		//Anti-tick-contention heuristics:
		if (init_stage == INITSTAGE_MAX)
			//if there are multiple sleeping procs running before us hogging the cpu, we have to run later.
			// (because sleeps are processed in the order received, longer sleeps are more likely to run first)
			if (starting_tick_usage > TICK_LIMIT_MC) //if there isn't enough time to bother doing anything this tick, sleep a bit.
				sleep_delta *= 2
				Kernel.current_ticklimit = TICK_LIMIT_RUNNING * 0.5
				sleep(world.tick_lag * (Kernel.processing * sleep_delta)) // ALLOW(scheduler): the kernel's own loop: it is the scheduler, so it sleeps between ticks
				continue

			//Byond resumed us late. assume it might have to do the same next tick
			if (Kernel.last_run + CEILING(world.tick_lag * (Kernel.processing * sleep_delta), world.tick_lag) < world.time) // ALLOW(sys_world_time_expiry): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
				sleep_delta += 1

			sleep_delta = KERNEL_AVERAGE_FAST(sleep_delta, 1) //decay sleep_delta

			if (starting_tick_usage > (TICK_LIMIT_MC*0.75)) //we ran 3/4 of the way into the tick
				sleep_delta += 1
		else
			sleep_delta = 1

		//debug
		if (Kernel.make_runtime)
			CRASH("Kernel.make_runtime: a runtime made on purpose to test the loop's restart")

		if (!watchdog || (watchdog.processing_interval > 0 && (watchdog.lasttick+(watchdog.processing_interval*5)) < world.time)) // ALLOW(sys_world_time_expiry): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
			start_watchdog() // (re)start the watchdog

		// The tick ledger's window opens here: everything before the loop resumed this tick is BYOND's (measure/ledger.dm).
		GLOB.km_ledger.begin(starting_tick_usage)
		//now do the actual stuff: a laggy map update ahead (skip_ticks) runs only the input phase this tick
		tick(Kernel.current_ticklimit, init_stage, light = !!Kernel.skip_ticks)

		Kernel.iteration++
		Kernel.last_run = world.time // ALLOW(sys_world_time_write): the kernel loop's own bookkeeping (drift, restart rate limit), not an entity expiry
		if (Kernel.skip_ticks)
			Kernel.skip_ticks--
		Kernel.sleep_delta = KERNEL_AVERAGE_FAST(Kernel.sleep_delta, sleep_delta)

// Force any verbs into overtime, to test how they perfrom under load
// For local ONLY
#ifdef VERB_STRESS_TEST
		/// Target enough tick usage to only allow time for our maptick estimate and verb processing, and nothing else
		var/overtime_target = TICK_LIMIT_RUNNING
// This will leave just enough cpu time for maptick, forcing verbs to run into overtime
// Use this for testing the worst case scenario, when maptick is spiking and usage is otherwise completely consumed
#ifdef FORCE_VERB_OVERTIME
		overtime_target += TICK_BYOND_RESERVE
#endif
		CONSUME_UNTIL(overtime_target)
#endif

		if (init_stage != INITSTAGE_MAX)
			Kernel.current_ticklimit = TICK_LIMIT_RUNNING * 2
		else
			Kernel.current_ticklimit = TICK_LIMIT_RUNNING
			if (Kernel.processing * sleep_delta <= world.tick_lag)
				Kernel.current_ticklimit -= (TICK_LIMIT_RUNNING * 0.25) //reserve the tail 1/4 of the next tick for the loop if we plan on running next tick

		var/fast_update_start = TICK_USAGE
		var/fast_update_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", "fast update")
		Kernel.check_and_perform_fast_update()
		km_ledger_leave(fast_update_ledger)
		var/fast_update_ms = TICK_USAGE_TO_MS(fast_update_start)
		if(fast_update_ms >= KM_SLOW_SPAN_MIN_MS)
			km_meter().slow.span(KM_SPAN_LOOP, "fast update", fast_update_ms)
		Kernel.record_performance_tick(max(Kernel.perf_tick_peak_usage, TICK_USAGE))
		sleep(world.tick_lag * (Kernel.processing * sleep_delta)) // ALLOW(scheduler): the kernel's own loop: it is the scheduler, so it sleeps between ticks
