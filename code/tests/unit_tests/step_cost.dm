// The cost of one step of a player's mob, itemised per handler (the MOVE_COST trace's parts, code/domains/world_model/atom/move_cost.dm).
//
// A real player has a client; a test world has none, so the mob here carries what a client gives a step that the server pays for: a walking
// human in shoes at run intent (the footstep capability and the shoes_step notice), and an observer holding the chunks around the mob
// (gaze_view_set, what the client's eye does every step), which is what makes the footstep audible and the lighting and draws near.

/// The costliest procs of the profile since the last clear, `count` of them by self time, as one log line each with calls a step.
/datum/unit_test/proc/step_profile_log(label as text, steps as num, count = 40 as num, key = "self" as text) as null
	var/text = world.Profile(PROFILE_REFRESH, format = "json")
	if(!istext(text))
		log_test("STEP_COST [label]: no profile text ([text])")
		return
	var/list/rows = json_decode(text)
	if(!islist(rows))
		return
	log_test("STEP_COST [label]: [length(rows)] profiled procs")
	if(length(rows))
		log_test("STEP_COST [label]: a row is [json_encode(rows[1])]")
	var/list/sorted = list()
	for(var/list/row as anything in rows)
		if(text2num("[row["calls"]]") < steps * 0.5)
			continue // not run on most steps
		sorted += list(row)
	for(var/i in 1 to min(count, length(sorted)))
		var/best = i
		for(var/j in i + 1 to length(sorted))
			if(text2num("[sorted[j][key]]") > text2num("[sorted[best][key]]"))
				best = j
		sorted.Swap(i, best)
		var/list/row = sorted[i]
		log_test("STEP_COST [label] by [key] #[i] [row["name"]]: self [round(text2num("[row["self"]]") * 1000 / steps, 0.001)] ms/step, total [round(text2num("[row["total"]]") * 1000 / steps, 0.001)] ms/step, [round(text2num("[row["calls"]]") / steps, 0.01)] calls/step")

/// Walks `steps` steps (back and forth along a row) measuring each, returns list(ms per step, parts summed, moved).
/datum/unit_test/proc/step_walk(mob/living/carbon/human/H, steps as num, turf/viewer_token_turf = null) as /list
	var/list/sum = new /list(MOVE_COST_PART_COUNT)
	for(var/part in 1 to MOVE_COST_PART_COUNT)
		sum[part] = 0
	var/moved = 0
	var/total = 0
	var/walk_dir = EAST
	for(var/i in 1 to steps)
		var/turf/next = get_step(H, walk_dir)
		if(!next || next.density)
			walk_dir = turn(walk_dir, 180)
			next = get_step(H, walk_dir)
		if(!next)
			break
		var/started = move_cost_begin()
		if(H.Move(next, walk_dir))
			moved++
		if(viewer_token_turf) // the client's eye follows the mob (gaze_update)
			gaze_view_set("step-viewer", get_turf(H), null, world.view)
		total += TICK_USAGE_REAL - started
		move_cost_end(started, H, null, GLOB.refresh_marks_raised, GLOB.gaze_chunks_entered, 0)
		for(var/part in 1 to MOVE_COST_PART_COUNT)
			sum[part] += GLOB.move_cost_parts[part]
		refresh_flush()
	return list(moved ? TICK_DELTA_TO_MS(total) / moved : 0, sum, moved)

/// A walking player's step: the mean cost, the notices taken and the handlers run a step.
/datum/unit_test/step_cost_client_like

/datum/unit_test/step_cost_client_like/Run()
	set_global(nameof(GLOB.move_cost_steps), GLOB.move_cost_steps)
	set_global(nameof(GLOB.move_cost_sampled), GLOB.move_cost_sampled)
	set_global(nameof(GLOB.move_cost_slow), GLOB.move_cost_slow)
	set_global(nameof(GLOB.move_cost_worst_ms), GLOB.move_cost_worst_ms)
	set_global(nameof(GLOB.move_cost_total_ms), GLOB.move_cost_total_ms)
	set_global(nameof(GLOB.move_cost_on), FALSE)
	set_global(nameof(GLOB.staleness_on), FALSE) // the staleness checker re-derives every stat and draw read: it is a correctness tool, not a step's cost
	draw_isolate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/clothing/shoes/black/shoes = allocate(/obj/item/clothing/shoes/black)
	TEST_ASSERT(H.equip_to_slot_if_possible(shoes, SLOT_ID_SHOES, quiet = TRUE), "the walker wears shoes")
	TEST_ASSERT_EQUAL(H.m_intent, I_RUN, "the walker runs")
	// What a connected client gives the body (a test world has no real one): someone controlling it, its HUD, and a place in the Life sequence.
	var/mob/controller = allocate(/mob/living/simple_mob/e0_fixture, test_floor())
	controller.set_invisibility(INVISIBILITY_MAXIMUM)
	controller.set_density(FALSE)
	STATE_REF_SET(H, mob_misc, teleop, controller)
	H.set_hud_used(new /datum/hud(H))
	H.hud_used.instantiate()
	life_test_place(H)
	gaze_view_set("step-viewer", get_turf(H), null, world.view)
	refresh_flush()
	step_walk(H, 20, T) // warm: the first steps build caches
	// Who hears a moved notice from this mob: the hooks that run when the step publishes it (the trace of what a step pays the notice for).
	var/datum/type_table/moved_table = table_of(H)
	for(var/datum/hook/hook as anything in notice_hooks_static(moved_table, /datum/notice/moved))
		log_test("STEP_COST moved listener (static): cap [hook.cap_key] origin [hook.origin] on [hook.source_entry?.sig]")
	for(var/datum/hook/hook as anything in H.rx?.hooks)
		if(hook.kind == HOOK_NOTICE && ispath(/datum/notice/moved, hook.target))
			var/datum/listener = hook.activation?.source
			if(!isdatum(listener))
				listener = null
			log_test("STEP_COST moved listener (live): cap [hook.cap_key] origin [hook.origin] on [hook.source_entry?.sig] heard for [hook.activation?.source] ([listener?.type]) active [hook.activation?.runs]")
	var/notices_before = GLOB.notice_taken
	var/marks_before = GLOB.refresh_marks_raised
	var/stat_reads_before = GLOB.stat_value_reads
	var/wanted_before = GLOB.notice_wanted_calls
	var/audible_before = GLOB.footsteps_audible
	world.Profile(PROFILE_CLEAR)
	world.Profile(PROFILE_START)
	GLOB.refresh_mark_probe_type = /atom
	GLOB.refresh_mark_probe_sources = list()
	var/list/result = step_walk(H, 1500, T)
	GLOB.refresh_mark_probe_type = null
	var/moved = result[3]
	var/list/sum = result[2]
	TEST_ASSERT(moved >= 1000, "the mob walked ([moved] steps)")
	var/notices = GLOB.notice_taken - notices_before
	var/marks = GLOB.refresh_marks_raised - marks_before
	var/stat_reads = GLOB.stat_value_reads - stat_reads_before
	var/wanted = GLOB.notice_wanted_calls - wanted_before
	log_test("STEP_COST counters a step: stat reads [round(stat_reads / moved, 0.01)], notice_wanted calls [round(wanted / moved, 0.01)], footsteps audible [round((GLOB.footsteps_audible - audible_before) / moved, 0.01)]")
	var/list/mark_sources = sortTim(GLOB.refresh_mark_probe_sources.Copy(), GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	for(var/i in 1 to min(12, length(mark_sources)))
		log_test("STEP_COST mark source #[i] [mark_sources[i]]: [round(mark_sources[mark_sources[i]] / moved, 0.01)] a step")
	log_test("STEP_COST client-like over [moved] steps: [round(result[1], 0.001)] ms a step (profiled, so inflated); notices taken [round(notices / moved, 0.01)] a step, marks raised [round(marks / moved, 0.01)] a step")
	log_test("STEP_COST parts, ms a step: handlers [round(TICK_DELTA_TO_MS(sum[MOVE_COST_MOVE]) / moved, 0.001)], Moved() [round(TICK_DELTA_TO_MS(sum[MOVE_COST_MOVED]) / moved, 0.001)] (notices [round(TICK_DELTA_TO_MS(sum[MOVE_COST_NOTICES]) / moved, 0.001)], loc readers [round(TICK_DELTA_TO_MS(sum[MOVE_COST_LOC_READS]) / moved, 0.001)], hops [round(TICK_DELTA_TO_MS(sum[MOVE_COST_HOPS]) / moved, 0.001)], heat [round(TICK_DELTA_TO_MS(sum[MOVE_COST_HEAT]) / moved, 0.001)], interest [round(TICK_DELTA_TO_MS(sum[MOVE_COST_INTEREST]) / moved, 0.001)], living [round(TICK_DELTA_TO_MS(sum[MOVE_COST_LIVING]) / moved, 0.001)], body [round(TICK_DELTA_TO_MS(sum[MOVE_COST_BODY]) / moved, 0.001)])")
	log_test("STEP_COST eye part, ms a step: eye [round(TICK_DELTA_TO_MS(sum[MOVE_COST_EYE]) / moved, 0.001)] (proximity cell [round(TICK_DELTA_TO_MS(sum[MOVE_COST_EYE_CELL]) / moved, 0.001)], gaze hold [round(TICK_DELTA_TO_MS(sum[MOVE_COST_EYE_GAZE]) / moved, 0.001)], lighting screen [round(TICK_DELTA_TO_MS(sum[MOVE_COST_EYE_GLOW]) / moved, 0.001)])")
	step_profile_log("client-like", moved)
	step_profile_log("client-like", moved, 150, "total")
	world.Profile(PROFILE_STOP)
	// Who asks notice_wanted(): a short walk with the asks counted by notice type and holder type.
	GLOB.notice_wanted_trace = list()
	GLOB.stat_value_trace = list()
	var/list/traced = step_walk(H, 200, T)
	var/list/stat_by = GLOB.stat_value_trace.Copy()
	GLOB.stat_value_trace = null
	for(var/key in stat_by)
		log_test("STEP_COST stat_value [key]: [round(stat_by[key] / max(traced[3], 1), 0.01)] a step")
	var/turf/simulated/floor_here = T
	var/datum/turfslip/slide = H.current_turfslip()
	log_test("STEP_COST walker: turfslip [slide ? "yes (dirtslip [slide.dirtslip], slip_dist [slide.slip_dist])" : "none"], floor wet [floor_here.wet], species dirtslip [H.species.dirtslip], dirt [floor_here.dirt]")
	var/list/wanted_by = sortTim(GLOB.notice_wanted_trace.Copy(), GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	GLOB.notice_wanted_trace = null
	for(var/i in 1 to min(16, length(wanted_by)))
		log_test("STEP_COST notice_wanted #[i] [wanted_by[i]]: [round(wanted_by[wanted_by[i]] / max(traced[3], 1), 0.01)] a step")
	// Unprofiled, for the number that is reported.
	for(var/run in 1 to 5)
		var/list/plain = step_walk(H, 300, T)
		for(var/obj/effect/decal/cleanable/mess in world) // the dirt a walker leaves
			qdel(mess)
		log_test("STEP_COST client-like unprofiled run [run]: [round(plain[1], 0.001)] ms a step over [plain[3]] steps")
	// What a step costs is counted, not only timed: the notices taken, and the relation rows the mob's followers are asked from.
	TEST_ASSERT(stat_reads / moved <= 1, "a step reads at most one composed stat ([round(stat_reads / moved, 0.01)] a step): flight is a var")
	TEST_ASSERT(wanted / moved <= 11, "a step asks notice_wanted at most 11 times ([round(wanted / moved, 0.01)] a step)")
	TEST_ASSERT(marks / moved <= 2, "a step marks few draws ([round(marks / moved, 0.01)] a step): no state write of the mob publishes every step")
	TEST_ASSERT(notices / moved <= 0.5, "a step takes almost no notice (nothing of a plain human hears its moves) ([round(notices / moved, 0.01)] a step)")

/// Observers follow a mob that walks (follower_list() reads the observers, not the mob's whole relation index).
/datum/unit_test/step_cost_followers_follow

/datum/unit_test/step_cost_followers_follow/Run()
	var/turf/T = test_floor()
	var/turf/next = get_step(T, EAST)
	TEST_ASSERT(next && !next.density, "there is a floor to step to")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/mob/observer/dead/ghost = allocate(/mob/observer/dead, T)
	TEST_ASSERT_EQUAL(length(H.follower_list()), 0, "nobody follows a fresh mob")
	rel_set(ghost, OBSERVER_FOLLOWING_VAR, H)
	TEST_ASSERT(ghost in H.follower_list(), "a following observer is a follower")
	TEST_ASSERT(!(H in ghost.follower_list()), "and the observer itself has none")
	TEST_ASSERT(H.Move(next, EAST), "the mob steps")
	TEST_ASSERT_EQUAL(get_turf(ghost), get_turf(H), "the follower came along")
	ghost.stop_following()
	TEST_ASSERT_EQUAL(length(H.follower_list()), 0, "and stopped following")

/// A hose socket hears its carrier's moves only while a hose is plugged in: a carrier with a bare socket publishes no moved notice per step.
/datum/unit_test/step_cost_hose_socket_hears_moves_only_when_plugged

/datum/unit_test/step_cost_hose_socket_hears_moves_only_when_plugged/Run()
	var/turf/T = test_floor()
	var/turf/next = get_step(T, EAST)
	var/mob/living/carbon/human/first = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/second = allocate(/mob/living/carbon/human, next)
	var/datum/hose_connector/out_socket = first.add_hose_connector(/datum/hose_connector/output)
	var/datum/hose_connector/in_socket = second.add_hose_connector(/datum/hose_connector/input)
	TEST_ASSERT_NOTNULL(out_socket, "the first carrier took a socket")
	TEST_ASSERT_NOTNULL(in_socket, "the second carrier took a socket")
	TEST_ASSERT(!notice_wanted(first, /datum/notice/moved, ACT_COMMITTED), "a bare socket hears no move of its carrier")
	var/datum/hose/hose = new
	hose.set_hose(out_socket, in_socket, 5)
	act_drain_point() // the socket's on_change reaction runs at the next drain point
	TEST_ASSERT(notice_wanted(first, /datum/notice/moved, ACT_COMMITTED), "a plugged socket hears its carrier move (the beam follows)")
	spent(hose) // a dying hose disconnects both ends
	act_drain_point()
	for(var/obj/item/stack/hose/spare in T) // the hose item a disconnect drops
		qdel(spare)
	TEST_ASSERT(!notice_wanted(first, /datum/notice/moved, ACT_COMMITTED), "an unplugged socket stops hearing it")

/// A step names its dearest listener: a carrier whose plugged hose follows it times each moved-notice listener, keeps the slowest of the step for the SLOW
/// line, and runs a bounded number of them (a step is not a cascade of listeners).
/datum/unit_test/step_cost_names_slowest_listener

/datum/unit_test/step_cost_names_slowest_listener/Run()
	set_global(nameof(GLOB.move_cost_on), FALSE)
	set_global(nameof(GLOB.move_cost_listeners_timed), 0)
	set_global(nameof(GLOB.move_cost_listener_ms), 0)
	set_global(nameof(GLOB.move_cost_listener_what), "")
	set_global(nameof(GLOB.move_cost_listener_worst_ms), 0)
	set_global(nameof(GLOB.move_cost_listener_worst_what), "")
	var/turf/T = test_floor()
	var/turf/next = get_step(T, EAST)
	var/mob/living/carbon/human/first = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/second = allocate(/mob/living/carbon/human, next)
	var/datum/hose_connector/out_socket = first.add_hose_connector(/datum/hose_connector/output)
	var/datum/hose_connector/in_socket = second.add_hose_connector(/datum/hose_connector/input)
	var/datum/hose/hose = new
	hose.set_hose(out_socket, in_socket, 5)
	act_drain_point()
	TEST_ASSERT(notice_wanted(first, /datum/notice/moved, ACT_COMMITTED), "the plugged carrier hears its own move")
	var/steps = 0
	var/walk_dir = WEST
	for(var/i in 1 to 20)
		var/turf/target = get_step(first, walk_dir)
		if(!target || target.density)
			walk_dir = turn(walk_dir, 180)
			target = get_step(first, walk_dir)
		var/before = GLOB.move_cost_listeners_timed
		var/started = move_cost_begin()
		var/moved = first.Move(target, walk_dir)
		move_cost_end(started, first, null, GLOB.refresh_marks_raised, GLOB.gaze_chunks_entered, 0)
		if(!moved)
			continue
		steps++
		TEST_ASSERT(GLOB.move_cost_listeners_timed - before >= 1, "step [i]: a moved listener was timed")
		TEST_ASSERT(GLOB.move_cost_listeners_timed - before <= 8, "step [i]: a step runs at most 8 timed listeners ([GLOB.move_cost_listeners_timed - before])")
		TEST_ASSERT(length(GLOB.move_cost_listener_what), "step [i]: the slowest listener is named")
		TEST_ASSERT(findtext(GLOB.move_cost_listener_what, "moved"), "step [i]: it is a moved-notice listener ([GLOB.move_cost_listener_what])")
		refresh_flush()
	TEST_ASSERT(steps >= 10, "the carrier walked ([steps] steps)")
	TEST_ASSERT(length(GLOB.move_cost_listener_worst_what), "the dearest listener of any step is kept ([GLOB.move_cost_listener_worst_what])")
	spent(hose)
	act_drain_point()
	for(var/obj/item/stack/hose/spare in T)
		qdel(spare)
