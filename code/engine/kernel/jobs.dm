// Chunked work (doc/rewrite/final_api.html, section 2 "Chunked work and paths"; section 19 "E6").
//
//     job(owner, PROC_REF(step), budget = 10, then = PROC_REF(finished))
//
// A long job that must give the tick back is a job(). `step(datum/act/timer/A)` does one chunk of work and returns JOB_MORE or
// JOB_DONE; A.holder is the owner and A.dt the time since the job's last step. `budget` caps how much of a tick the job's steps may
// take in one run, in percent of a tick, so a step that finishes quickly runs again at once (inside the budget) and a job that
// uses its budget waits for the next tick. A job dies with its owner: nothing runs for a deleted owner and then() is not called.
// While a step runs, Kernel.current_ticklimit is the job's limit for this run, so a step that walks a list stops with KERNEL_OVER_BUDGET
// at the job's budget. `idle_budget` (larger than `budget`) is what a run takes in a tick with room: the kernel is not shedding and no
// player's input is queued (job_room_for_idle()); otherwise the run takes `budget`. A run that reaches the pass's limit with work left
// yields the pass, so the kernel's leftover phase lends the job what the tick has spare (run_leftover_phase()).
// When a step returns JOB_DONE, `then(datum/act/timer/A)` (a PROC_REF on the owner) runs once. A step never sleeps.
//
// The map loader, site generation, the POI queue and zone cleanup are the first users: they replace their stoplag() and INVOKE_ASYNC.

/// One chunked job.
/datum/kernel_job
	/// The owner whose proc the step is. A plain reference: a deleted owner is QDELETED and the job is dropped at its next run.
	var/datum/owner
	/// A PROC_REF on the owner: job()'s proc-ref slot `step`.
	var/step as text|null
	/// A PROC_REF on the owner run once when the job is done, or null: job()'s proc-ref slot `then`.
	var/then as text|null
	/// Percent of a tick one run of this job may use.
	var/budget = 10 as num
	/// Percent of a tick one run may use in a tick with room (job_room_for_idle()), when larger than `budget`; 0: always `budget`.
	var/idle_budget = 0 as num
	/// Runs that took idle_budget, and runs that reached the pass's limit with work left (the pass yielded to the leftover phase).
	var/idle_runs = 0 as num
	var/carried_runs = 0 as num
	/// Steps run, ms spent, and the world.time of the last step (the next step's dt).
	var/steps = 0 as num
	var/total_ms = 0 as num
	var/last_step = 0 as num

CAPABILITIES(/datum/kernel_job)
	ref_one(nameof(owner)) // a deleted owner clears it, and the job is dropped at its next run

/// Starts a chunked job. Returns the job, or null when the owner is already gone. The first step runs on the next kernel pass.
/proc/job(datum/owner, step as text, budget = 10 as num, then = null as text, idle_budget = 0 as num) as /datum/kernel_job
	PROC_SLOT(step)
	PROC_SLOT(then)
	if(!owner || QDELETED(owner))
		return null
	var/datum/kernel_job/J = new
	rel_set(J, nameof(owner), owner)
	J.step = step
	J.then = then
	J.budget = clamp(budget, 1, 100)
	J.idle_budget = idle_budget ? clamp(idle_budget, 1, 100) : 0
	J.last_step = world.time // ALLOW(sys_world_time_write): the job's own step stamp, read for dt, not an entity expiry
	SSkernel_jobs.start(J)
	return J

/// A cursor job (what the scheduler's lane slices were): `slice`, a PROC_REF on the owner called as slice(cursor), does one bounded slice and
/// returns the next cursor (lists pass as they are), or null when the work is done; then `on_done` (a PROC_REF on the owner, called with `done_with`)
/// runs. Slices run back to back while the job's budget lasts. Before the kernel runs (world init), or with `now`, every slice runs
/// at once. Deleting the owner drops the rest.
/datum/kernel_job/cursor
	var/cursor //: num|text|/datum|null
	var/slice as text|null
	var/on_done as text|null
	var/list/done_with //: list(num|text|path|/datum|list(json))
	/// Construction steps may coalesce writes within a slice and yield after it.
	var/batch_writes = FALSE as num
	var/one_per_pass = FALSE as num

/proc/job_cursor(datum/owner, slice as text, cursor, on_done = null as text, now = FALSE as num, list/done_with = null, budget = 10 as num, batch_writes = FALSE as num, one_per_pass = FALSE as num, idle_budget = 0 as num) as /datum/kernel_job/cursor
	PROC_SLOT(slice)
	PROC_SLOT(on_done)
	if(!owner || QDELETED(owner))
		return null
	if(now || !Kernel?.processing)
		while(!isnull(cursor) && !QDELETED(owner))
			cursor = batch_writes ? state_batch(owner, slice, list(cursor), TRUE) : PLANNED_CALL(owner, slice)(cursor)
		if(on_done && !QDELETED(owner))
			done_with ||= list()
			PLANNED_CALL(owner, on_done)(arglist(done_with))
		return null
	var/datum/kernel_job/cursor/J = new
	rel_set(J, nameof(owner), owner)
	J.slice = slice
	J.budget = clamp(budget, 1, 100)
	J.idle_budget = idle_budget ? clamp(idle_budget, 1, 100) : 0
	J.batch_writes = batch_writes
	J.one_per_pass = one_per_pass
	J.cursor = cursor
	J.on_done = on_done
	J.done_with = done_with
	J.last_step = world.time // ALLOW(sys_world_time_write): the job's own step stamp, read for dt, not an entity expiry
	SSkernel_jobs.start(J)
	return J

SYSTEM_DEF(kernel_jobs)
	name = "Jobs"
	phase = KERNEL_PHASE_P
	latency_class = LATENCY_L2
	init_stage = INITSTAGE_FIRST
	/// The jobs, oldest first.
	var/list/jobs = list() //: list(/datum/job)
	var/started = 0 as num
	var/finished = 0 as num
	var/dropped = 0 as num
	/// Jobs whose step (or then()) threw.
	var/faulted = 0 as num
	/// Where the next run starts, so a budget that ends mid-list does not always favour the same jobs.
	var/datum/kernel_job/next_job

CAPABILITIES(/datum/system/kernel_jobs)
	ref_many(nameof(jobs), /datum/kernel_job)
	ref_one(nameof(next_job)) // a job deleted while the pass waited is simply not found: the next pass starts at the first

/datum/system/kernel_jobs/reactions()
	. = ..()
	. += work_every(WORK_EVERY_TICK, PROC_REF(run_jobs), when_proc = PROC_REF(has_jobs))

/datum/system/kernel_jobs/proc/has_jobs() as num
	return length(jobs) > 0

/datum/system/kernel_jobs/proc/start(datum/kernel_job/J) as null
	rel_add(src, nameof(jobs), J)
	started++

/// One kernel pass: every job runs steps inside its own budget, until the pass's limit is reached. A pass that reaches its limit
/// with work left yields (STEP_YIELD): the next run (the leftover phase's, with what the tick has spare) starts with the next job.
/datum/system/kernel_jobs/proc/run_jobs(dt as num) as num
	var/pass_limit = Kernel.current_ticklimit
	var/list/running = jobs.Copy()
	var/at = next_job ? running.Find(next_job) : 1
	if(at > 1)
		running = running.Copy(at) + running.Copy(1, at)
	rel_clear(src, nameof(next_job))
	for(var/datum/kernel_job/J as anything in running)
		if(TICK_USAGE >= pass_limit)
			rel_set(src, nameof(next_job), J)
			return STEP_YIELD
		if(!(J in jobs))
			continue
		var/datum/owner = J.owner
		if(!owner || QDELETED(owner))
			job_remove(J)
			dropped++
			continue
#ifdef CITESTING
		var/trace_jobs = world.params["station-profile"]
		if(trace_jobs)
			rustg_time_reset("port-job")
#endif
		run_job(J, owner, pass_limit)
#ifdef CITESTING
		if(trace_jobs)
			var/took = rustg_time_microseconds("port-job")
			if(took >= 20000)
				log_world("PORT JOB [owner?.type] cost=[took]")
#endif
		if(TICK_USAGE >= pass_limit && (J in jobs))
			J.carried_runs++
	// The last job ran out of the pass with work left: the pass yields, so the leftover phase lends the jobs what the tick has spare.
	if(TICK_USAGE >= pass_limit && length(jobs))
		return STEP_YIELD
	return STEP_DONE

/// TRUE when a job may take its idle budget this run: the kernel is not shedding work for an overrun streak and no player's
/// input waits in the inbox (a queued input is a player waiting on the kernel).
/proc/job_room_for_idle() as num
	if(kernel_latency().shedding)
		return FALSE
	return !length(SSinput?.ready)

/// `J` leaves the queue and is deleted: its slot goes with it.
/datum/system/kernel_jobs/proc/job_remove(datum/kernel_job/J) as null
	rel_remove(src, nameof(jobs), J)
	qdel(J) // ALLOW(lifecycle): a job is a plain record with no lifecycle verb: a job that left the queue is deleted

/// Runs `J`'s steps until it is done, its budget is spent, or the pass's limit is.
/datum/system/kernel_jobs/proc/run_job(datum/kernel_job/J, datum/owner, pass_limit as num) as null
	var/started_usage = TICK_USAGE
	var/budget = J.budget
	if(J.idle_budget > budget && job_room_for_idle())
		budget = J.idle_budget
		J.idle_runs++
	var/limit = min(pass_limit, started_usage + budget)
	// A step reads the job's limit as the tick's (KERNEL_OVER_BUDGET): it stops at the job's budget, not at the lane's.
	var/saved_ticklimit = Kernel.current_ticklimit
	Kernel.current_ticklimit = limit
	var/result = JOB_MORE
	while(result == JOB_MORE)
		var/datum/act/timer/A = take(/datum/act/timer)
		A.holder = owner // ALLOW(ownership): a transient reference: the job is dropped when its owner is deleted, and the act is pooled and reset on release
		A.dt = world.time - J.last_step
		J.last_step = world.time // ALLOW(sys_world_time_write): the job's own step stamp, read for dt, not an entity expiry
		var/step_start = TICK_USAGE
		try
			if(istype(J, /datum/kernel_job/cursor))
				var/datum/kernel_job/cursor/C = J
				C.cursor = C.batch_writes ? state_batch(owner, C.slice, list(C.cursor), TRUE) : PLANNED_CALL(owner, C.slice)(C.cursor) // job_cursor()'s proc-ref slot `slice`
				result = isnull(C.cursor) ? JOB_DONE : JOB_MORE
			else
				result = PLANNED_CALL(owner, J.step)(A) // job()'s proc-ref slot `step`
		catch(var/exception/e)
			// A step that throws would throw again at the head of every pass and starve the jobs behind it: it is
			// dropped (a half-done job is not retried), its act goes back to the pool, and the pass goes on.
			Kernel.current_ticklimit = saved_ticklimit
			A.release()
			report_caught_exception(e, job_fault(J, owner, e))
			return
		KM_SLOW_INNER(step_start, "job [owner?.type] [istype(J, /datum/kernel_job/cursor) ? J.type : J.step]")
		J.total_ms += TICK_USAGE_TO_MS(step_start)
		J.steps++
		A.release()
		if(result != JOB_MORE)
			break
		if(QDELETED(owner) || TICK_USAGE >= limit)
			break
		if(istype(J, /datum/kernel_job/cursor))
			var/datum/kernel_job/cursor/C = J
			if(C.one_per_pass)
				break
	Kernel.current_ticklimit = saved_ticklimit
	if(result != JOB_MORE && result != JOB_DONE)
		var/message = "job: [J.step] on [owner.type] returned [isnull(result) ? "nothing" : result] (a step returns JOB_MORE or JOB_DONE): the job is dropped"
		kernel().report_fault(new /exception(message, "jobs.dm", 0), message)
		job_remove(J)
		dropped++
		return
	if(result == JOB_DONE)
		finished++
		if(istype(J, /datum/kernel_job/cursor))
			var/datum/kernel_job/cursor/C = J
			var/on_done = C.on_done
			var/list/done_with = C.done_with || list()
			job_remove(J)
			if(on_done && !QDELETED(owner))
				try
					PLANNED_CALL(owner, on_done)(arglist(done_with)) // job_cursor()'s proc-ref slot `on_done`
				catch(var/exception/e)
					report_caught_exception(e, "job_cursor: on_done [on_done] on [owner.type] threw after completion")
					faulted++
			return
		var/then = J.then
		job_remove(J)
		if(then && !QDELETED(owner))
			var/datum/act/timer/D = take(/datum/act/timer)
			D.holder = owner // ALLOW(ownership): a transient reference: the job is dropped when its owner is deleted, and the act is pooled and reset on release
			try
				PLANNED_CALL(owner, then)(D) // job()'s proc-ref slot `then`
			catch(var/exception/e)
				report_caught_exception(e, "job: then() [then] on [owner.type] threw; the job had finished")
				faulted++
			D.release()

/// `J`'s step threw: the job is dropped (logged with the job and its owner), so one bad job never stops the rest.
/// Returns the context line for the report.
/datum/system/kernel_jobs/proc/job_fault(datum/kernel_job/J, datum/owner, exception/e) as text
	faulted++
	var/step = J.step
	if(istype(J, /datum/kernel_job/cursor))
		var/datum/kernel_job/cursor/C = J
		step = C.slice
	var/message = "job: step [step] on [owner?.type] threw after [J.steps] steps: [e] ([e?.file]:[e?.line]); the job is dropped, the other jobs run"
	log_world(message)
	if(!QDELETED(J))
		job_remove(J)
	dropped++
	return message

/datum/system/kernel_jobs/metrics()
	. = ..()
	.["jobs"] = length(jobs)
	.["started"] = started
	.["finished"] = finished
	.["dropped"] = dropped
	.["faulted"] = faulted
	var/idle_runs = 0
	var/carried_runs = 0
	for(var/datum/kernel_job/J as anything in jobs)
		idle_runs += J.idle_runs
		carried_runs += J.carried_runs
	.["idle_runs"] = idle_runs
	.["carried_runs"] = carried_runs
