// Deferred callbacks that stay inside their share of a tick (SLOW_TICK 2026-11-13: client glow scan 44-105 ms, glow store 45-65 ms, io lane poll 47 ms, interest drain 10-75 ms).

#define GLOW_BUDGET_SLOW_MS 3

/// Burns about `ms` server milliseconds (a stand-in for a callback with real cost).
/datum/unit_test/proc/glow_budget_burn(ms)
	var/started = TICK_USAGE_REAL
	while(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started) < ms)
		continue

/// A full scan with a budget stops inside a chunk that holds many lights (one light a step at a zero budget), and the steps together hold what a scan in one go holds.
/datum/unit_test/dq_glow_scan_stops_inside_a_chunk

/datum/unit_test/dq_glow_scan_stops_inside_a_chunk/Run()
	var/list/got = list()
	client_glow_holder_setup(got)
	var/datum/client_glow_holder/whole = got[2]
	var/turf/E = client_glow_test_eye(get_turf(got[1]))
	var/made = 0
	for(var/turf/T as anything in block(locate(max(1, E.x - 3), max(1, E.y - 3), E.z), locate(min(world.maxx, E.x + 3), min(world.maxy, E.y + 3), E.z)))
		if(T.density || locate(/obj/machinery/light) in T)
			continue
		allocate(/obj/machinery/light, T)
		if(++made >= 8)
			break
	TEST_ASSERT(made >= 4, "several lights stand about the eye ([made])")
	SSlighting.light_step(0, TRUE)
	var/datum/client_glow_holder/spread = new
	spread.scan_budget_ms = 0
	spread.view_at(E, 7, 7)
	TEST_ASSERT_NOTNULL(spread.scan_chunks, "the first step leaves work for the next ticks")
	TEST_ASSERT(spread.scan_lights <= 1, "a zero budget examines one light in the first step, not the chunk's [made] ([spread.scan_lights])")
	TEST_ASSERT(spread.scan_partial_steps > 0, "the step stopped inside a chunk")
	var/steps = client_glow_finish_scan(spread, 500)
	TEST_ASSERT(steps >= made, "the lights took a step each ([steps] steps)")
	TEST_ASSERT_NULL(spread.scan_chunks, "the scan closed")
	var/datum/client_glow_holder/direct = new
	direct.view_at(E, 7, 7)
	TEST_ASSERT_EQUAL(client_glow_held_keys(spread), client_glow_held_keys(direct), "a scan stopped inside chunks holds what a scan in one go holds")
	spent(spread)
	spent(direct)
	spent(whole)
	client_lighting_set(FALSE)
	SSlighting.light_step(0, TRUE)

/// Door twins are worked out a few ms a turn, not by the call that held the light: a pump with no budget does one light, and a viewer with a budget leaves the light's twins to the pump.
/datum/unit_test/dq_glow_twins_pump_is_bounded

/datum/unit_test/dq_glow_twins_pump_is_bounded/Run()
	var/list/got = list()
	client_glow_holder_setup(got)
	var/turf/E = client_glow_test_eye(get_turf(got[1]))
	var/list/lights = list()
	for(var/turf/T as anything in block(locate(max(1, E.x - 3), max(1, E.y - 3), E.z), locate(min(world.maxx, E.x + 3), min(world.maxy, E.y + 3), E.z)))
		if(T.density || locate(/obj/machinery/light) in T)
			continue
		var/obj/machinery/light/F = allocate(/obj/machinery/light, T)
		lights += F
		if(length(lights) >= 6)
			break
	SSlighting.light_step(0, TRUE)
	var/datum/client_glow_baker/B = GLOB.client_glow_baker
	B.twin_work = list()
	var/queued = 0
	for(var/obj/machinery/light/F as anything in lights)
		var/datum/light_source/L = F.light
		if(!L?.glow_mask_key)
			continue
		L.glow_twins_for = null
		B.twin_work[L.glow_holder_key || L.glow_holder_key()] = TRUE
		queued++
	TEST_ASSERT(queued >= 3, "several held lights wait for their twins ([queued])")
	TEST_ASSERT_EQUAL(client_glow_twins_pump(0), 1, "a pump with no budget works out one light")
	TEST_ASSERT_EQUAL(length(B.twin_work), queued - 1, "the rest waits for the next turn")
	TEST_ASSERT_EQUAL(client_glow_twins_pump(100000), queued - 1, "a turn with room does what is left")
	TEST_ASSERT(!length(B.twin_work), "nothing is left waiting")
	// A viewer with a budget leaves the work to the pump instead of doing it in the call that held the light.
	var/obj/machinery/light/G = lights[1]
	var/datum/light_source/GL = G.light
	GL.glow_twins_for = null
	var/datum/client_glow_holder/H = got[2]
	H.acquire_budget_ms = 4
	H.twins_later(GL)
	TEST_ASSERT_NULL(GL.glow_twins_for, "the light's twins were not worked out by the call")
	TEST_ASSERT(length(B.twin_work), "the light waits for the pump")
	client_glow_twins_pump(100000)
	TEST_ASSERT_EQUAL(GL.glow_twins_for, GL.glow_mask_key, "and the pump worked them out")
	B.twin_work = list()
	spent(H)
	client_lighting_set(FALSE)
	SSlighting.light_step(0, TRUE)

/datum/glow_budget_owner
	var/done = 0

/datum/glow_budget_owner/proc/slow_done(result, error, tag)
	done++
	var/started = TICK_USAGE_REAL
	while(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started) < GLOW_BUDGET_SLOW_MS)
		continue

/// An I/O lane pass whose answers carry slow callbacks stops once it has spent its own share and goes on the next pass; every job is delivered in the end.
/datum/unit_test/io_transport/dq_io_poll_pass_is_bounded

/datum/unit_test/io_transport/dq_io_poll_pass_is_bounded/run_io()
	var/datum/glow_budget_owner/E = allocate(/datum/glow_budget_owner)
	for(var/i in 1 to 24)
		io_job(E, /datum/io_backend/test, "ok", TYPE_PROC_REF(/datum/glow_budget_owner, slow_done), "j[i]")
	var/started = TICK_USAGE_REAL
	io_poll(GLOB.io_lane)
	var/spent_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	TEST_ASSERT(spent_ms < IO_POLL_BUDGET_MS + 2 * GLOW_BUDGET_SLOW_MS, "one pass delivered a few slow answers, not all 24 ([spent_ms] ms)")
	TEST_ASSERT(E.done > 0 && E.done < 24, "some answers went out and some wait ([E.done] of 24)")
	TEST_ASSERT(GLOB.io_lane.poll_cut > 0, "the pass counted its cut")
	for(var/pass in 1 to 40)
		if(!io_job_count())
			break
		io_poll(GLOB.io_lane)
	TEST_ASSERT_EQUAL(E.done, 24, "every job was delivered over the passes")

/// Steps a pending delta crossing walk to its end (the ticks that follow); returns the steps taken.
/datum/unit_test/proc/client_glow_finish_delta(datum/client_glow_holder/H, limit = 500)
	var/steps = 0
	while(H.delta_chunks && steps < limit)
		H.delta_continue()
		steps++
	return steps

/// A delta crossing with a budget stops inside the chunks of its strips (one light a step at a zero budget) and leaves the rest to later steps; the steps together end where a crossing
/// that ran to the end ends, and a crossing that arrives while the walk is pending is a full scan, never a delta from a walk that did not finish.
/datum/unit_test/dq_glow_delta_walk_is_bounded

/datum/unit_test/dq_glow_delta_walk_is_bounded/Run()
	var/list/got = list()
	client_glow_holder_setup(got)
	var/turf/A = client_glow_test_eye(get_turf(got[1]))
	var/turf/B = locate(A.x + CLIENT_GLOW_CHUNK, A.y, A.z)
	var/turf/C = locate(A.x + 2 * CLIENT_GLOW_CHUNK, A.y, A.z)
	TEST_ASSERT(B && C, "the chunks beside the eye exist")
	var/made = 0
	for(var/turf/T as anything in block(locate(max(1, B.x - 4), max(1, B.y - 4), B.z), locate(min(world.maxx, B.x + 4), min(world.maxy, B.y + 4), B.z)))
		if(T.density || locate(/obj/machinery/light) in T)
			continue
		allocate(/obj/machinery/light, T)
		if(++made >= 8)
			break
	TEST_ASSERT(made >= 4, "several lights stand in the next chunk ([made])")
	SSlighting.light_step(0, TRUE)
	var/datum/client_glow_holder/spread = new
	spread.view_at(A, 7, 7)
	TEST_ASSERT(spread.scanned, "the first scan finished")
	spread.delta_budget_ms = 0
	var/steps_before = GLOB.client_glow_holder_delta_steps
	spread.view_at(B, 7, 7) // a delta crossing
	TEST_ASSERT_NOTNULL(spread.delta_chunks, "the first step leaves the walk for the next ticks")
	TEST_ASSERT(!spread.scanned, "a delta needs a finished walk to start from")
	TEST_ASSERT_EQUAL(GLOB.client_glow_holder_delta_steps - steps_before, 1, "the crossing took one step")
	var/steps = client_glow_finish_delta(spread)
	TEST_ASSERT(steps >= 2, "the walk took several steps ([steps])")
	TEST_ASSERT_NULL(spread.delta_chunks, "the walk closed")
	TEST_ASSERT(spread.scanned, "and the next crossing is a delta again")
	var/datum/client_glow_holder/direct = new
	direct.view_at(A, 7, 7)
	direct.view_at(B, 7, 7)
	TEST_ASSERT_EQUAL(client_glow_held_keys(spread), client_glow_held_keys(direct), "a walk spread over steps holds what a crossing in one go holds")
	// A crossing while the walk is pending.
	var/datum/client_glow_holder/hurried = new
	hurried.view_at(A, 7, 7)
	hurried.delta_budget_ms = 0
	hurried.scan_budget_ms = 0
	hurried.view_at(B, 7, 7)
	TEST_ASSERT_NOTNULL(hurried.delta_chunks, "a walk is pending")
	hurried.view_at(C, 7, 7)
	TEST_ASSERT_NULL(hurried.delta_chunks, "the pending walk was dropped")
	TEST_ASSERT(!hurried.scanned, "a crossing over a pending walk is a full scan")
	client_glow_finish_scan(hurried)
	client_glow_finish_delta(hurried)
	var/datum/client_glow_holder/direct_c = new
	direct_c.view_at(C, 7, 7)
	for(var/h in direct_c.held)
		TEST_ASSERT(!isnull(LAZYACCESS(hurried.held, h)), "a crossing over a pending walk holds every glow a scan from there holds")
	for(var/datum/client_glow_holder/H as anything in list(got[2], spread, direct, hurried, direct_c))
		spent(H)
	client_lighting_set(FALSE)
	SSlighting.light_step(0, TRUE)

/// A shape a held glow waits on is taken in before older finished bakes that were only asked ahead (prefetch, door twins): the lights round a player come first
/// however long the backlog asked ahead (2026-12-01: 289 finished, the ones on screen filed 12 s before they were taken in).
/datum/unit_test/dq_glow_wanted_shapes_first

/datum/unit_test/dq_glow_wanted_shapes_first/Run()
	var/datum/client_glow_baker/B = GLOB.client_glow_baker
	var/list/was_finished = B.finished
	var/list/was_wanted = B.wanted
	var/list/was_pending = B.pending
	var/list/was_queue = B.queue
	var/was_first = B.wanted_first
	B.finished = list()
	B.wanted = list()
	B.pending = list()
	B.queue = list()
	for(var/n in 1 to 5)
		B.finished += list(list("test|ahead[n]|", "", "", 0, 0, REALTIMEOFDAY))
	B.finished += list(list("test|held|", "", "", 0, 0, REALTIMEOFDAY))
	B.pending["test|held|"] = TRUE
	client_glow_mask_request("test|held|") // a held glow asks for a shape already baking: it is wanted
	client_glow_mask_request("test|prefetch|", TRUE) // a shape asked ahead is not
	TEST_ASSERT(B.wanted["test|held|"], "the shape a held glow asked for is wanted")
	TEST_ASSERT(!B.wanted["test|prefetch|"], "a shape asked ahead is not")
	TEST_ASSERT(client_glow_finished_next(), "bakes are finished")
	TEST_ASSERT_EQUAL(B.finished[1][1], "test|held|", "the wanted bake goes before the five older ones asked ahead")
	TEST_ASSERT_EQUAL(length(B.finished), 6, "nothing is dropped")
	TEST_ASSERT_EQUAL(client_glow_finished_wanted_count(), 1, "one wanted bake is finished")
	B.wanted -= "test|held|"
	B.finished.Cut(1, 2)
	TEST_ASSERT(client_glow_finished_next(), "the rest are still finished")
	TEST_ASSERT_EQUAL(B.finished[1][1], "test|ahead1|", "with none wanted, the oldest goes first")
	B.finished = was_finished
	B.wanted = was_wanted
	B.pending = was_pending
	B.queue = was_queue
	B.wanted_first = was_first
	B.asked_at -= list("test|held|", "test|prefetch|")
