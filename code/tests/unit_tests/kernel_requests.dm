/// Requests, chunked jobs and safe_call (code/engine/kernel/requests.dm, jobs.dm, safe.dm; doc/rewrite/final_api.html section 2).

/// A prompt kind with one typed field.
/datum/prompt/e6_probe
	var/role //: text|null

/// The owner of a request or a job: records what its handlers saw.
/datum/e6_probe_owner
	var/list/outcomes = list()
	var/list/answers = list()
	var/still_open = TRUE as num
	var/steps = 0
	var/steps_wanted = 5
	var/finished = 0
	var/list/dts = list()

/datum/e6_probe_owner/proc/done(datum/act/request/A) as null
	outcomes += A.request.outcome
	answers += A.request.value
	if(A.answer)
		answers += "answer:[A.answer.type]"
	return

/datum/e6_probe_owner/proc/is_open(datum/request/R) as num
	return still_open

/datum/e6_probe_owner/proc/chunk(datum/act/timer/A) as num
	steps++
	dts += A.dt
	return steps >= steps_wanted ? JOB_DONE : JOB_MORE

/datum/e6_probe_owner/proc/forgetful_step(datum/act/timer/A) as null
	steps++
	return

/datum/e6_probe_owner/proc/throwing_step(datum/act/timer/A) as null
	steps++
	CRASH("deliberate job step fault")

/datum/e6_probe_owner/proc/throwing_valid(datum/request/R) as null
	CRASH("deliberate valid() fault")

/datum/e6_probe_owner/proc/job_done(datum/act/timer/A) as null
	finished++

/datum/e6_probe_owner/proc/explode(arg) as null
	CRASH("deliberate safe_call fault")

/datum/e6_probe_owner/proc/echo(arg) as text
	return "echo:[arg]"

/datum/e6_probe_owner/proc/call_safely(proc_ref as text, arg as text) as /datum/result
	PROC_SLOT(proc_ref)
	return safe_call(proc_ref, arg)

/datum/unit_test/kernel_request_answered

/datum/unit_test/kernel_request_answered/Run()
	test_driver_begin()
	var/datum/e6_probe_owner/owner = allocate(/datum/e6_probe_owner)
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human)
	var/datum/request/R = open_request_valid(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), TYPE_PROC_REF(/datum/e6_probe_owner, is_open), answerer = actor, role = "tester")
	TEST_ASSERT_NOTNULL(R, "request() opens a request")
	var/datum/prompt/e6_probe/P = R
	TEST_ASSERT_EQUAL(P.role, "tester", "named arguments set the request's typed fields")
	TEST_ASSERT(R.is_open(), "it is open")
	TEST_ASSERT_NULL(R.outcome, "with no outcome yet")
	test_answer(actor, 42)
	TEST_ASSERT(!R.is_open(), "an answer closes it")
	TEST_ASSERT_EQUAL(R.outcome, REQ_ANSWERED, "as answered")
	TEST_ASSERT_EQUAL(R.value, 42, "carrying the answer")
	TEST_ASSERT_EQUAL(length(owner.outcomes), 1, "the handler ran once")
	TEST_ASSERT_EQUAL(owner.outcomes[1], REQ_ANSWERED, "and saw the outcome")
	TEST_ASSERT_EQUAL(owner.answers[1], 42, "and the answer")
	TEST_ASSERT_EQUAL(owner.answers[2], "answer:/datum/prompt/e6_probe", "A.answer is the answered request")
	TEST_ASSERT_NULL(test_answer(actor, 7), "a second answer finds nothing open")
	TEST_ASSERT_EQUAL(length(owner.outcomes), 1, "and the handler does not run again")

	// valid() is asked when the answer arrives: a request that is no longer wanted ends cancelled.
	owner.still_open = FALSE
	var/datum/request/stale = open_request_valid(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), TYPE_PROC_REF(/datum/e6_probe_owner, is_open), answerer = actor)
	test_answer(actor, 1)
	TEST_ASSERT_EQUAL(stale.outcome, REQ_CANCELLED, "an answer that fails valid() ends as REQ_CANCELLED")

	// An outcome of its own: test_answer(outcome =) ends the request without an answer.
	owner.still_open = TRUE
	var/datum/request/ended = open_request(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), answerer = actor)
	test_answer(actor, null, REQ_CANCELLED)
	TEST_ASSERT_EQUAL(ended.outcome, REQ_CANCELLED, "REQ_CANCELLED ends it as cancelled")
	TEST_ASSERT_NULL(owner.answers[length(owner.answers)], "with no answer")
	test_driver_end()

/datum/unit_test/kernel_request_ends

/datum/unit_test/kernel_request_ends/Run()
	test_driver_begin()
	var/datum/e6_probe_owner/owner = allocate(/datum/e6_probe_owner)
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human)
	// A timeout fires under test_time.
	var/datum/request/slow = open_request(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), answerer = actor, timeout = 5 SECONDS)
	test_time(4 SECONDS)
	TEST_ASSERT(slow.is_open(), "it is still open inside its timeout")
	test_time(2 SECONDS)
	TEST_ASSERT_EQUAL(slow.outcome, REQ_TIMED_OUT, "and ends REQ_TIMED_OUT when the timeout passes")
	TEST_ASSERT_EQUAL(owner.outcomes[length(owner.outcomes)], REQ_TIMED_OUT, "its handler saw it")
	// An answer before the timeout cancels the timer: no second end.
	var/before = length(owner.outcomes)
	var/datum/request/quick = open_request(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), answerer = actor, timeout = 5 SECONDS)
	test_answer(actor, "yes")
	test_time(10 SECONDS)
	TEST_ASSERT_EQUAL(length(owner.outcomes) - before, 1, "an answered request does not time out afterwards")
	TEST_ASSERT_EQUAL(quick.outcome, REQ_ANSWERED, "and stays answered")
	// A dead owner ends the request cancelled (the system's sweep: here at its own cadence under the test clock).
	var/datum/e6_probe_owner/doomed = new
	var/datum/request/orphan = open_request(doomed, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), answerer = actor)
	qdel(doomed)
	test_time(2 SECONDS)
	TEST_ASSERT_EQUAL(orphan.outcome, REQ_CANCELLED, "a request whose owner died ends cancelled")
	// An unknown field is a programming error, caught where it is written.
	var/crashed
	try
		open_request(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), nonsense = 1)
	catch(var/exception/e)
		crashed = "[e.name]"
	TEST_ASSERT(crashed, "a field the kind does not have is refused")
	test_driver_end()

/datum/unit_test/kernel_job_chunks

/datum/unit_test/kernel_job_chunks/Run()
	test_driver_begin()
	var/datum/e6_probe_owner/owner = allocate(/datum/e6_probe_owner)
	var/datum/kernel_job/J = job(owner, TYPE_PROC_REF(/datum/e6_probe_owner, chunk), budget = 100, then = TYPE_PROC_REF(/datum/e6_probe_owner, job_done))
	TEST_ASSERT_NOTNULL(J, "job() starts a job")
	TEST_ASSERT_EQUAL(owner.steps, 0, "nothing runs before the kernel's pass")
	test_time(1)
	TEST_ASSERT_EQUAL(owner.steps, 5, "steps return JOB_MORE until JOB_DONE, inside the budget of one pass")
	TEST_ASSERT_EQUAL(owner.finished, 1, "then() ran once when the job was done")
	test_time(3)
	TEST_ASSERT_EQUAL(owner.steps, 5, "a finished job runs no more")
	TEST_ASSERT(!(J in SSkernel_jobs.jobs), "and leaves the system")

	// A job dies with its owner.
	var/datum/e6_probe_owner/doomed = new
	doomed.steps_wanted = 100
	var/datum/kernel_job/orphan = job(doomed, TYPE_PROC_REF(/datum/e6_probe_owner, chunk), budget = 100)
	qdel(doomed)
	test_time(2)
	TEST_ASSERT(!(orphan in SSkernel_jobs.jobs), "a job whose owner died is dropped")
	test_driver_end()

/// A step that returns nothing is a bug the system reports and drops, rather than runs for ever.
/datum/unit_test/kernel_job_forgetful_step

/datum/unit_test/kernel_job_forgetful_step/Run()
	test_driver_begin()
	var/datum/e6_probe_owner/owner = allocate(/datum/e6_probe_owner)
	var/datum/controller/kernel/K = kernel()
	set_var(K, "expect_errors", TRUE)
	var/faults_before = length(K.fault_log)
	var/datum/kernel_job/J = job(owner, TYPE_PROC_REF(/datum/e6_probe_owner, forgetful_step), budget = 100)
	test_time(2)
	TEST_ASSERT_EQUAL(length(K.fault_log) - faults_before, 1, "the mistake is reported once")
	TEST_ASSERT_EQUAL(owner.steps, 1, "the step ran once")
	TEST_ASSERT(!(J in SSkernel_jobs.jobs), "and the job was dropped")
	test_driver_end()

/// A job whose step throws is dropped and reported; the jobs behind it still run, and the jobs system is never faulted for it.
/datum/unit_test/kernel_job_throwing_step_is_dropped

/datum/unit_test/kernel_job_throwing_step_is_dropped/Run()
	test_driver_begin()
	var/datum/e6_probe_owner/bad = allocate(/datum/e6_probe_owner)
	var/datum/e6_probe_owner/good = allocate(/datum/e6_probe_owner)
	var/faulted_before = SSkernel_jobs.faulted
	var/list/saved_capture = GLOB.caught_capture
	GLOB.caught_capture = list()
	var/datum/kernel_job/B = job(bad, TYPE_PROC_REF(/datum/e6_probe_owner, throwing_step), budget = 100)
	var/datum/kernel_job/G = job(good, TYPE_PROC_REF(/datum/e6_probe_owner, chunk), budget = 100, then = TYPE_PROC_REF(/datum/e6_probe_owner, job_done))
	test_time(1)
	test_time(1)
	var/list/caught = GLOB.caught_capture
	GLOB.caught_capture = saved_capture
	TEST_ASSERT_EQUAL(bad.steps, 1, "the throwing step ran once")
	TEST_ASSERT(!(B in SSkernel_jobs.jobs), "and its job was dropped, not retried at the head of every pass")
	TEST_ASSERT_EQUAL(SSkernel_jobs.faulted - faulted_before, 1, "the fault is counted")
	TEST_ASSERT_EQUAL(length(caught), 1, "and reported once: [json_encode(caught)]")
	TEST_ASSERT_EQUAL(good.finished, 1, "the job behind it still ran to the end")
	TEST_ASSERT(!(G in SSkernel_jobs.jobs), "and left the system")
	test_driver_end()

/// A valid() check that throws ends the request cancelled (it is never left open but unregistered), and the handler still runs.
/datum/unit_test/kernel_request_throwing_valid_cancels

/datum/unit_test/kernel_request_throwing_valid_cancels/Run()
	test_driver_begin()
	var/datum/e6_probe_owner/owner = allocate(/datum/e6_probe_owner)
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human)
	var/datum/request/R = open_request_valid(owner, /datum/prompt/e6_probe, TYPE_PROC_REF(/datum/e6_probe_owner, done), TYPE_PROC_REF(/datum/e6_probe_owner, throwing_valid), answerer = actor)
	var/list/saved_capture = GLOB.caught_capture
	GLOB.caught_capture = list()
	test_answer(actor, 5)
	var/list/caught = GLOB.caught_capture
	GLOB.caught_capture = saved_capture
	TEST_ASSERT_EQUAL(length(caught), 1, "the fault is reported: [json_encode(caught)]")
	TEST_ASSERT(!R.is_open(), "the request ended")
	TEST_ASSERT_EQUAL(R.outcome, REQ_CANCELLED, "cancelled")
	TEST_ASSERT_EQUAL(length(owner.outcomes), 1, "its handler ran once, with the cancel")
	test_driver_end()

/datum/unit_test/kernel_safe_call

/datum/unit_test/kernel_safe_call/Run()
	var/datum/e6_probe_owner/owner = allocate(/datum/e6_probe_owner)
	var/datum/result/fine = owner.call_safely(TYPE_PROC_REF(/datum/e6_probe_owner, echo), "x")
	TEST_ASSERT(fine.ok, "a call that returns is ok")
	TEST_ASSERT_EQUAL(fine.value, "echo:x", "with its value")
	var/datum/result/broke = owner.call_safely(TYPE_PROC_REF(/datum/e6_probe_owner, explode), "x")
	TEST_ASSERT(!broke.ok, "a call that runtimes is not ok")
	TEST_ASSERT_NULL(broke.value, "and has no value")
	TEST_ASSERT(findtext(broke.error, "deliberate safe_call fault"), "its error names the fault: [broke.error]")
	TEST_ASSERT_EQUAL(try_parse_json("{\"a\": 1}")["a"], 1, "try_parse_json parses well-formed text")
	TEST_ASSERT_NULL(try_parse_json("{not json"), "and returns null for malformed text")
	TEST_ASSERT_NULL(try_parse_json(""), "and for nothing")

/// A job owner whose every step spins for one percent of a tick, adding up what its steps used.
/datum/idle_job_probe
	var/steps = 0 as num
	var/used = 0 as num

/datum/idle_job_probe/proc/spin(datum/act/timer/A) as num
	var/started = TICK_USAGE
	while(TICK_USAGE < started + 1)
		continue
	steps++
	used += TICK_USAGE - started
	return JOB_MORE

/// One run of the jobs' pass with `room` percent of a tick for it (the lane's limit), as the kernel runs it. Returns what the pass used.
/datum/unit_test/kernel_idle_job_takes_room_and_shares_it/proc/pass(room as num) as num
	var/saved = Kernel.current_ticklimit
	var/started = TICK_USAGE
	Kernel.current_ticklimit = started + room
	SSkernel_jobs.run_jobs(0)
	Kernel.current_ticklimit = saved
	return TICK_USAGE - started

/// A job's idle_budget (jobs.dm): in a tick with room it runs past its budget up to the pass's limit and yields the moment the pass is
/// spent; the job behind it runs first in the next pass; while a player's input waits it keeps to its budget and the other job runs in
/// the same pass.
/datum/unit_test/kernel_idle_job_takes_room_and_shares_it

/datum/unit_test/kernel_idle_job_takes_room_and_shares_it/Run()
	var/datum/idle_job_probe/idle = allocate(/datum/idle_job_probe)
	var/datum/idle_job_probe/other = allocate(/datum/idle_job_probe)
	var/datum/kernel_job/I = job(idle, TYPE_PROC_REF(/datum/idle_job_probe, spin), budget = 10, idle_budget = 100)
	var/datum/kernel_job/O = job(other, TYPE_PROC_REF(/datum/idle_job_probe, spin), budget = 10)
	// Only these two jobs, the idle one first.
	var/list/saved_jobs = SSkernel_jobs.jobs.Copy() - list(I, O)
	for(var/datum/kernel_job/J as anything in saved_jobs)
		rel_remove(SSkernel_jobs, nameof(SSkernel_jobs.jobs), J)
	rel_clear(SSkernel_jobs, nameof(SSkernel_jobs.next_job))
	TEST_ASSERT(job_room_for_idle(), "the test world's tick has room (no input waiting, not shedding)")
	var/used = pass(40)
	TEST_ASSERT(idle.used > 12, "with room the idle job ran past its budget of 10: it used [idle.used]")
	TEST_ASSERT(used <= 40 + 3, "and the pass stopped at its limit of 40 (one step past it at most): it used [used]")
	TEST_ASSERT(I.idle_runs >= 1, "the run took the idle budget")
	TEST_ASSERT(SSkernel_jobs.next_job == O, "the pass yielded with the other job next")
	var/other_before = other.steps
	pass(40)
	TEST_ASSERT(other.steps > other_before, "the other job ran in the next pass")
	TEST_ASSERT(other.used <= 10 + 3, "inside its own budget: [other.used]")
	// A player's input waiting: the idle job keeps to its budget, and the other job gets the rest of the pass.
	idle.used = 0
	other.used = 0
	rel_clear(SSkernel_jobs, nameof(SSkernel_jobs.next_job))
	SSinput.ready += "kernel_idle_job_test"
	TEST_ASSERT(!job_room_for_idle(), "a queued input is a player waiting")
	pass(40)
	SSinput.ready -= "kernel_idle_job_test"
	TEST_ASSERT(idle.used <= 10 + 3, "with input waiting the idle job kept to its budget: [idle.used]")
	TEST_ASSERT(other.used > 0, "and the other job ran in the same pass")
	SSkernel_jobs.job_remove(I)
	SSkernel_jobs.job_remove(O)
	for(var/datum/kernel_job/J as anything in saved_jobs)
		if(!QDELETED(J))
			rel_add(SSkernel_jobs, nameof(SSkernel_jobs.jobs), J)
