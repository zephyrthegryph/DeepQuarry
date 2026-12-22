// Mob Life on the kernel's Life sequence (doc/rewrite/life_sequences.md, doc/rewrite/archive/retirement_log.md L1): content
// (tables, overrides, conditions) and the scheduling the sequence owns for Life: cadence and catch-up, sleep and wake
// by channel, once steps, parking, rewakes, suspension, relevance, stasis, statuses, the canmove/HUD/sight reactions,
// and one test per bug the Codex prototype had.

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

#define LIFE_SEQ /datum/sequence/life

/// Puts a test mob on a floor (the living core is gated on "placed"), and makes it relevant: the
/// test world has no living player on any z-level.
/proc/life_test_place(mob/living/L) as num
	L.set_low_priority(FALSE)
	if(isturf(L.loc))
		return TRUE
	var/turf/simulated/floor/T = locate() in world
	if(!T)
		return FALSE
	L.forceMove(T)
	return isturf(L.loc)

/// `L`'s state on the Life sequence.
/proc/life_test_state(mob/living/L) as /datum/seq_state
	RETURN_TYPE(/datum/seq_state)
	var/datum/sequence/S = sequence_def(LIFE_SEQ)
	return SEQ_STATE_OF(L, S.idx)

/// The step keys of `L`'s Life table, in run order.
/proc/life_test_steps(mob/living/L) as /list
	. = list()
	var/datum/seq_state/state = life_test_state(L)
	for(var/datum/seq_step/S as anything in state?.table.steps)
		. += S.key

/// Frames the Life sequence ran on `L`.
/proc/life_test_frames(mob/living/L) as num
	return life_test_state(L)?.frames || 0

/proc/life_test_parked(mob/living/L) as num
	return seq_parked(L, LIFE_SEQ)

/// TRUE when every key in `expected` appears in `actual`, in the same relative order.
/proc/life_test_in_order(list/actual, list/expected /*: list(text) */) as num
	var/last = 0
	for(var/key in expected)
		var/index = actual.Find(key)
		if(!index || index < last)
			return FALSE
		last = index
	return TRUE

/// A mouse that can park: placed on a floor, its AI asleep, and its environment limits opened
/// so the test floor's air can't hurt it.
/proc/life_test_idle_mouse(mob/living/simple_mob/M) as num
	if(!life_test_place(M))
		return FALSE
	M.ai_brain?.go_sleep()
	M.min_oxy = 0
	M.max_oxy = 0
	M.min_tox = 0
	M.max_tox = 0
	M.min_n2 = 0
	M.max_n2 = 0
	M.min_co2 = 0
	M.max_co2 = 0
	M.min_ch4 = 0
	M.max_ch4 = 0
	M.minbodytemp = 0
	M.maxbodytemp = INFINITY
	M.temperature_range = INFINITY
	return TRUE

/// Runs frames until the mob parks, at most `frames` times. Returns TRUE if it did. Each frame is followed by a
/// pass of the test scheduler, so the changes it raised are delivered before the next frame, as they are live.
/proc/life_test_settle(mob/living/L, frames = 6 as num) as num
	for(var/i in 1 to frames)
		if(life_test_parked(L))
			return TRUE
		seq_run_frame_now(L, LIFE_SEQ)
		time_scheduler().run_pass(1e9)
	return life_test_parked(L)

/// Keys of the steps that would keep this mob awake (should_run() holds), for failure messages.
/proc/life_test_busy(mob/living/L) as text
	var/list/names = list()
	var/datum/seq_state/state = life_test_state(L)
	for(var/datum/seq_step/S as anything in state?.table.steps)
		if(seq_should_run(S, L, state))
			names += S.key
	return jointext(names, ", ")

/// TRUE when step `key` sleeps on `L`.
/proc/life_test_asleep(mob/living/L, key as text) as num
	return seq_step_asleep(L, LIFE_SEQ, key)

/// Deciseconds until step `key`'s rewake fires on `L`, or 0 when none is pending.
/proc/life_test_rewake_in(mob/living/L, key) as num
	var/datum/seq_state/state = life_test_state(L)
	var/datum/seq_step/S = state?.table.by_key?[key]
	if(!S || !S.pos || length(state.rewake_at) < S.pos || isnull(state.rewake_at[S.pos]))
		return 0
	return max(state.rewake_at[S.pos] - seq_rewake_now(L), 0.1)

/// Steps of `L` that are awake.
/proc/life_test_awake(mob/living/L) as /list
	. = list()
	var/datum/seq_state/state = life_test_state(L)
	for(var/datum/seq_step/S as anything in state?.table.steps)
		if(!seq_step_asleep(L, LIFE_SEQ, S.key))
			. += S.key

/// The test clock: the kernel on its injected clock (test_time()), the test scheduler current; the Life sweep runs on it.
/proc/life_test_clock_begin() as /datum/time_scheduler
	RETURN_TYPE(/datum/time_scheduler)
	test_driver_begin()
	return time_scheduler()

/proc/life_test_clock_end() as null
	test_driver_end()

/// Lets `seconds` of test time pass: every kernel phase, drain and sweep that falls due. A second at a time, each followed
/// by the change-reaction drain: the live scheduler runs it every tick on its presentation lane, but the test scheduler
/// (manual time) leaves the world's presentation queues alone, so an on_change() reaction (vision, HUD) published with no
/// refresh queued beside it waited for some unrelated refresh to drain it.
/proc/life_test_advance(seconds as num) as null
	var/left = seconds
	while(left > 0)
		var/step = min(left, 1)
		test_time(step * 10)
		life_test_drain()
		left -= step

// --- Test-only contributed steps (added per mob with seq_extra_add(); never in a table otherwise) ---------------------

/// A contributed step: counts its runs per mob and remembers the dt of the frame it last ran in.
/datum/life_test_step
	var/list/runs
	var/last_dt = 0

/datum/life_test_step/proc/count(mob/living/L, datum/seq_frame/life/F) as null
	LAZYSET(runs, "[REF(L)]", (LAZYACCESS(runs, "[REF(L)]") || 0) + 1)
	last_dt = F?.dt

/datum/life_test_step/proc/runs_on(mob/living/L)
	return LAZYACCESS(runs, "[REF(L)]") || 0

/datum/life_test_step/proc/no_work(mob/living/L) as num
	return FALSE

/// Always awake: runs every frame.
/datum/life_test_step/counter/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(count), after = list(LIFE_TAIL, "life_test_deleter"), key = "life_test_counter"))

/// Sleeps after every run, with a rewake.
/datum/life_test_step/timer/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(count), after = LIFE_TAIL, key = "life_test_timer", should_run = PROC_REF(no_work), rewake_in = 3 SECONDS))

/// Raises a health change on its mob during the frame.
/datum/life_test_step/raiser/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(raise), after = LIFE_INPUT, key = "life_test_raiser", should_run = PROC_REF(no_work)))

/datum/life_test_step/raiser/proc/raise(mob/living/L, datum/seq_frame/life/F) as null
	PUBLISH_CHANGE(L, MOB_KEY_HEALTH)

/// Runs once per wake; health changes wake it.
/datum/life_test_step/sleeper/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(count), after = LIFE_TAIL, key = "life_test_sleeper", reads = list(MOB_KEY_HEALTH), once = TRUE))

/// Runs once per wake; status changes wake it.
/datum/life_test_step/status_sleeper/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(count), after = LIFE_TAIL, key = "life_test_status_sleeper", reads = list(MOB_KEY_STATUS), once = TRUE))

/// Deletes its mob during the frame.
/datum/life_test_step/deleter/seq_steps(datum/sequence/seq)
	if(!istype(seq, /datum/sequence/life))
		return null
	return list(seq_step(PROC_REF(delete_mob), after = LIFE_TAIL, key = "life_test_deleter"))

/datum/life_test_step/deleter/proc/delete_mob(mob/living/L, datum/seq_frame/life/F) as null
	qdel(L)

/// Adds a test step of `type` to `L`'s Life table. Returns the contributor.
/proc/life_test_add(mob/living/L, type /*: path */) as /datum/life_test_step
	var/datum/life_test_step/C = new type
	seq_extra_add(L, LIFE_SEQ, C)
	return C

/// A ghost that counts its upkeep runs.
/mob/observer/dead/life_test
	var/upkeeps = 0

/mob/observer/dead/life_test/upkeep()
	upkeeps++
	return ..()

// --- Base: every scheduling test runs on the test clock --------------------------------------------------------------

/datum/unit_test/life_seq
	abstract_type = /datum/unit_test/life_seq
	var/datum/time_scheduler/sched

/datum/unit_test/life_seq/Run()
	rel_set(src, nameof(sched), life_test_clock_begin())
	try
		run_life()
	catch(var/exception/e)
		TEST_FAIL("runtime in life test: [e] ([e.file]:[e.line])")
	life_test_clock_end()

/datum/unit_test/life_seq/proc/run_life() as null
	return

/// The handlers (as text) of `L`'s on_change() reactions.
/proc/life_test_reaction_handlers(mob/living/L) as /list
	. = list()
	for(var/datum/hook/H as anything in hook_table_of(table_of(L)))
		if(H.kind == HOOK_CHANGE)
			. |= life_test_hook_handler(H)

/// The name of the handler a published on_change hook runs (its then()), as text.
/proc/life_test_hook_handler(datum/hook/H) as text
	for(var/datum/entry/part in H.entry.children)
		if(part.kind == ENTRY_THEN)
			return "[part.args["handler"]]"
	return null

/// A handler ref (a PROC_REF name or a TYPE_PROC_REF path) as the bare proc name a hook stores.
/proc/life_test_handler_name(handler as text) as text
	var/name = "[handler]"
	return copytext(name, findlasttext(name, "/") + 1)

/// The on_change hook of `L`'s type that runs `handler`, or null.
/proc/life_test_hook(mob/living/L, handler as text) as /datum/hook
	RETURN_TYPE(/datum/hook)
	var/name = life_test_handler_name(handler)
	for(var/datum/hook/H as anything in hook_table_of(table_of(L)))
		if(H.kind == HOOK_CHANGE && life_test_hook_handler(H) == name)
			return H
	return null

/// Drains what a Life reaction is owed: the legacy change queue, then the marked on_change hooks.
/proc/life_test_drain() as null
	rx_drain()
	act_drain_point()

/// Raises a mob change the way its producer does: publishes the change key Life's steps and the presentation reactions read.
/proc/life_test_raise(mob/living/L, key as text) as null
	PUBLISH_CHANGE(L, key)

/// TRUE when `L`'s on_change hook with `handler` is marked for the next drain (its `when` gate is asked at the drain, not here).
/proc/life_test_rx_queued(mob/living/L, handler as text) as num
	var/datum/hook/H = life_test_hook(L, handler)
	var/list/pending = ALAZYACCESS(GLOB.hook_change_pending, handle_of(L))
	return !!H && !!pending?[H]

/// TRUE while `L`'s coalesce window of the hook running `handler` is open (a trigger passed the hook's gates and its run is waiting).
/proc/life_test_window_open(mob/living/L, handler /*: /proc|text */) as num
	var/datum/hook/H = life_test_hook(L, handler)
	return !!H && coalesce_pending(L, H)

// --- Content: tables, overrides, conditions ----------------------------------------------------------------------------

/// Every Life table builds without errors (no cycle, every condition known) for the main mob families.
/datum/unit_test/life_tables_are_clean

/datum/unit_test/life_tables_are_clean/Run()
	var/datum/sequence/S = sequence_def(LIFE_SEQ)
	for(var/path in list(/mob/living/carbon/human, /mob/living/simple_mob/animal/passive/mouse, /mob/living/simple_mob/animal/passive/chicken, \
		/mob/living/simple_mob/slime/xenobio/amber, /mob/living/silicon/robot, /mob/living/silicon/pai, \
		/mob/living/carbon/brain, /mob/living/carbon/alien/larva, /mob/living/bot/secbot))
		var/mob/living/L = allocate(path)
		var/datum/seq_table/T = S.table_for(L, null)
		TEST_ASSERT_EQUAL(length(T.errors), 0, "[path]'s Life table has errors: [jointext(T.errors, "; ")]")
		TEST_ASSERT(T.n > 0, "[path] runs Life steps")

/// A human runs the living core, carbon germs and the human tail in the legacy order; canmove, HUD and sight are
/// reactions on the mob.
/datum/unit_test/life_human_plan_order

/datum/unit_test/life_human_plan_order/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/list/keys = life_test_steps(H)
	var/list/expected = list(
		"life_type_pre",
		"life_upkeep",
		"life_instability",
		"life_light",
		"life_breathing",
		"life_mutations",
		"life_radiation",
		"life_random_events",
		"life_afk",
		"life_chemicals",
		"life_environment",
		"life_ambience",
		"life_movement",
		"life_status",
		"life_disabilities",
		"life_addictions",
		"life_tf_holder",
		"life_vr_derez",
		"life_germs",
		"life_stasis_sleep",
		"life_fall",
		"life_changeling",
		"life_thermoregulation",
		"life_weight",
		"life_shock",
		"life_medical",
		"life_heartbeat",
		"life_nif",
		"life_phobias",
		"life_npc",
		"life_species_components",
		"life_visible_name",
		"life_pulse",
	)
	TEST_ASSERT(life_test_in_order(keys, expected), "human steps are missing or out of order: [jointext(keys, ", ")]")
	TEST_ASSERT(!("life_robot_power" in keys), "a human must not get robot steps")
	var/list/handlers = life_test_reaction_handlers(H)
	TEST_ASSERT(("life_canmove_changed" in handlers) && ("life_hud_changed" in handlers) && ("life_vision_changed" in handlers), "canmove, HUD and sight are on_change entries of the mob: [jointext(handlers, ", ")]")
	TEST_ASSERT(H.life_canmove_wanted() && H.life_vision_wanted(), "a human derives canmove and sight, client or not")
	TEST_ASSERT(!H.life_hud_wanted(), "but draws no HUD without a client")

/// Every human of a type shares one table; a cyborg's table comes from the robot set only.
/datum/unit_test/life_plan_is_shared

/datum/unit_test/life_plan_is_shared/Run()
	var/mob/living/carbon/human/first = allocate(/mob/living/carbon/human)
	var/mob/living/carbon/human/second = allocate(/mob/living/carbon/human)
	TEST_ASSERT_EQUAL(life_test_state(first).table, life_test_state(second).table, "two plain humans should share one table")

	var/mob/living/silicon/robot/R = allocate(/mob/living/silicon/robot)
	var/list/keys = life_test_steps(R)
	var/list/expected = list(
		"life_robot_cycle",
		"life_robot_senses",
		"life_instability",
		"life_robot_power",
		"life_robot_body",
		"life_robot_alarms",
	)
	TEST_ASSERT(life_test_in_order(keys, expected), "robot steps are missing or out of order: [jointext(keys, ", ")]")
	TEST_ASSERT_EQUAL(length(keys), length(expected), "a robot should run only the robot set: [jointext(keys, ", ")]")
	TEST_ASSERT(R.life_canmove_wanted(), "a robot derives canmove reactively")
	TEST_ASSERT(R.life_vision_wanted(), "a robot's sight and HUD are the presentation reactions")

/// A simple mob's subtype code runs as its own override after the simple mob core; humans have no simple mob steps.
/datum/unit_test/life_simple_mob_variants

/datum/unit_test/life_simple_mob_variants/Run()
	var/mob/living/simple_mob/animal/passive/chicken/C = allocate(/mob/living/simple_mob/animal/passive/chicken)
	TEST_ASSERT("life_type_post" in life_test_steps(C), "a chicken runs its own post-core code")
	TEST_ASSERT(C.life_type_post_due(), "and keeps it awake")
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(!M.life_type_post_due(), "a mouse's simple mob post code does nothing, so it sleeps")
	var/mob/living/simple_mob/slime/xenobio/amber/A = allocate(/mob/living/simple_mob/slime/xenobio/amber)
	TEST_ASSERT("life_special" in life_test_steps(A), "an amber slime runs its own special behaviour")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(!("life_special" in life_test_steps(H)), "humans have no simple mob special behaviour")

/// The "alive" condition skips breathing for a dead body; a living body breathes on its cadence.
/datum/unit_test/life_alive_fact_skips_stages

/datum/unit_test/life_alive_fact_skips_stages/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	var/cycle_before = STATE_GET(H, carbon_misc, breath_cycle)
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT_NOTEQUAL(STATE_GET(H, carbon_misc, breath_cycle), cycle_before, "a living human's breathing step should advance its breath cadence")

	H.death()
	TEST_ASSERT_EQUAL(H.stat, DEAD, "the human should be dead for the condition check")
	seq_wake(H, LIFE_SEQ)
	cycle_before = STATE_GET(H, carbon_misc, breath_cycle)
	var/life_tick_before = H.life_tick
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT_EQUAL(STATE_GET(H, carbon_misc, breath_cycle), cycle_before, "a dead human must not run the alive-only breathing step")
	TEST_ASSERT_EQUAL(H.life_tick, life_tick_before + 1, "a dead human still runs the rest of its frame")
	TEST_ASSERT(life_test_asleep(H, "life_breathing"), "a step a condition with reads (death) skips sleeps")

/// The human pre code aborts the whole frame while transforming, as the old early return did, and an aborted frame
/// puts nothing to sleep.
/datum/unit_test/life_transforming_human_aborts

/datum/unit_test/life_transforming_human_aborts/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/seq_state/S = life_test_state(H)
	seq_wake(H, LIFE_SEQ)
	var/life_tick_before = H.life_tick
	var/cycle_before = STATE_GET(H, carbon_misc, breath_cycle)
	H.set_transforming(TRUE)
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT_EQUAL(H.life_tick, life_tick_before, "a transforming human must not tick")
	TEST_ASSERT_EQUAL(STATE_GET(H, carbon_misc, breath_cycle), cycle_before, "a transforming human must not breathe")
	TEST_ASSERT(!S.asleep, "an aborted frame puts nothing to sleep")
	H.set_transforming(FALSE)
	life_test_place(H)
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT_EQUAL(H.life_tick, life_tick_before + 1, "the human should tick again once the transformation ends")

/// A transforming simple mob still runs its upkeep: transformation is a condition, not a suspension (Codex bug: it
/// halted all upkeep).
/datum/unit_test/life_transforming_keeps_upkeep

/datum/unit_test/life_transforming_keeps_upkeep/Run()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_place(M), "no floor to place the test mouse on")
	var/datum/life_test_step/counter/counter = life_test_add(M, /datum/life_test_step/counter)
	M.set_transforming(TRUE)
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT_EQUAL(counter.runs_on(M), 1, "steps no condition gates run while transforming")
	TEST_ASSERT(!stat_value(M, STAT_SUSPENDED), "transforming is not a suspension")
	M.set_transforming(FALSE)

/// A trait state's step joins the table while the state is attached.
/datum/unit_test/life_trait_stage_follows_component

/datum/unit_test/life_trait_stage_follows_component/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(!("life_trait_photosynth" in life_test_steps(H)), "a plain human has no photosynthesis step")
	var/datum/trait_state/photosynth/P = H.add_trait_state(/datum/trait_state/photosynth)
	TEST_ASSERT_NOTNULL(P, "the photosynthesis trait state should attach")
	var/list/keys = life_test_steps(H)
	TEST_ASSERT("life_trait_photosynth" in keys, "attaching the state should add its step")
	TEST_ASSERT(life_test_in_order(keys, list("life_type_pre", "life_trait_photosynth", "life_upkeep")), "trait steps run where the old Life signal fired: [jointext(keys, ", ")]")
	qdel(P)
	TEST_ASSERT(!("life_trait_photosynth" in life_test_steps(H)), "removing the state should remove its step")

/// Every live Life contributor gives its steps through seq_steps(seq): built into a Life table as the entity's own
/// contributor, each type contributes exactly its one step (key and proc), and nothing to a sequence it does not serve.
/datum/unit_test/life_contributors_give_their_steps

/datum/unit_test/life_contributors_give_their_steps/Run()
	var/datum/sequence/life = sequence_def(/datum/sequence/life)
	var/datum/sequence/other = sequence_def(/datum/sequence/test)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	// contributor type = list(step key, step proc)
	var/list/expected = list(
		/datum/trait_state/promethean_biology = list("life_trait_promethean_biology", "life_tick"),
		/datum/trait_state/burninlight = list("life_trait_burninlight", "life_tick"),
		/datum/trait_state/crowd_detection = list("life_trait_crowd_detection", "life_tick"),
		/datum/trait_state/drippy = list("life_trait_drippy", "life_tick"),
		/datum/trait_state/gargoyle = list("life_trait_gargoyle", "life_tick"),
		/datum/trait_state/schizophrenia = list("life_trait_schizophrenia", "life_tick"),
		/datum/trait_state/diabetic = list("life_trait_diabetic", "life_tick"),
		/datum/trait_state/nutrition_size_change = list("life_trait_nutrition_size_change", "life_tick"),
		/datum/trait_state/photosynth = list("life_trait_photosynth", "life_tick"),
		/datum/trait_state/radiation_effects = list("life_trait_radiation_glow", "life_tick"),
		/datum/trait_state/weaver = list("life_trait_weaver", "life_tick"),
		/datum/using_machine_shim = list("life_trait_using_machine_shim", "life_trait_using_machine_shim"),
		/datum/shadekin = list("life_trait_shadekin", "life_trait_shadekin"),
		/datum/forms = list("life_trait_forms", "life_trait_forms"),
	)
	for(var/path in expected)
		var/datum/X
		if(path == /datum/using_machine_shim)
			X = allocate(path, H, allocate(/obj/item/paper))
		else
			X = allocate(path, H)
		var/list/want = expected[path]
		TEST_ASSERT_NULL(X.seq_steps(other), "[path] contributes nothing to a sequence it does not serve")
		var/datum/seq_table/T = life.build_table(H, list(X), "life_contributors_give_their_steps:[path]")
		var/list/got = list()
		for(var/datum/seq_step/S as anything in T.steps)
			if(S.target_kind == SEQ_TARGET_EXTRA)
				got += "[S.key]=[S.handler]"
		TEST_ASSERT_EQUAL(jointext(got, ", "), "[want[1]]=[want[2]]", "[path]'s steps in a Life table")

/// Loose organs never join Life (Codex bug: they rotted).
/datum/unit_test/life_loose_organs_have_no_life

/datum/unit_test/life_loose_organs_have_no_life/Run()
	var/obj/item/organ/internal/heart/heart = allocate(/obj/item/organ/internal/heart)
	TEST_ASSERT(!length(heart.seq_states), "a loose organ runs no sequence")

// --- Scheduling ----------------------------------------------------------------------------

/// One frame per LIFE_CYCLE, carrying LIFE_CYCLE_SECONDS of dt-scaled time.
/datum/unit_test/life_seq/cadence

/datum/unit_test/life_seq/cadence/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	TEST_ASSERT_NOTNULL(life_test_state(H), "a living mob runs the Life sequence")
	var/datum/life_test_step/counter/counter = life_test_add(H, /datum/life_test_step/counter)
	life_test_advance(LIFE_CYCLE_SECONDS)
	var/before = life_test_frames(H)
	life_test_advance(LIFE_CYCLE_SECONDS * 10)
	var/frames = life_test_frames(H) - before
	TEST_ASSERT(frames >= 9 && frames <= 11, "expected 10 frames in 10 cycles, got [frames]")
	TEST_ASSERT_EQUAL(counter.last_dt, LIFE_CYCLE_SECONDS, "a frame covers one cycle of dt")

/// Skipped ticks: after a long gap the frame runs at most LIFE_MAX_CATCHUP times in one pass, never skips the mob,
/// and counts the dropped frames as breaches.
/datum/unit_test/life_seq/catch_up_is_bounded

/datum/unit_test/life_seq/catch_up_is_bounded/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	life_test_add(H, /datum/life_test_step/counter)
	life_test_advance(LIFE_CYCLE_SECONDS * 2)
	var/before = life_test_frames(H)
	var/datum/sequence/seq = sequence_def(LIFE_SEQ)
	var/breaches_before = seq.breaches
	// A long gap with no slot run in it, then the slot that sees it.
	var/datum/controller/kernel/K = kernel()
	K.test_now += LIFE_CYCLE * 20
	life_test_advance(LIFE_CYCLE_SECONDS)
	var/frames = life_test_frames(H) - before
	TEST_ASSERT(frames >= 1, "a mob is never skipped after skipped ticks")
	TEST_ASSERT(frames <= LIFE_MAX_CATCHUP + 1, "catch-up is capped at [LIFE_MAX_CATCHUP] frames per pass, ran [frames]")
	TEST_ASSERT(seq.breaches > breaches_before, "dropped frames are counted as breaches")
	before = life_test_frames(H)
	life_test_advance(LIFE_CYCLE_SECONDS)
	TEST_ASSERT((life_test_frames(H) - before) <= 1, "after catching up, one frame per cycle again")

/// A healthy idle mob parks (out of the sweep); a change wakes the steps that read it and brings it back; the frame
/// after a long nap covers at most one cycle (Codex bug: the whole nap was passed as seconds).
/datum/unit_test/life_seq/parking

/datum/unit_test/life_seq/parking/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	TEST_ASSERT(life_test_settle(M), "an idle healthy mouse should park; still busy: [life_test_busy(M)]")
	var/datum/sequence/seq = sequence_def(LIFE_SEQ)
	TEST_ASSERT(member_is(seq.parked_key, M), "a parked mob is listed")
	TEST_ASSERT_NULL(seq.missed_wake(M), "a freshly parked mob has no missed wake")
	// Only rewakes bring a parked mob back (the simple mob environment's is 15 s); without them it runs no frames.
	seq_cancel_rewakes(M, life_test_state(M))
	var/before = life_test_frames(M)
	life_test_advance(LIFE_CYCLE_SECONDS * 20)
	TEST_ASSERT_EQUAL(life_test_frames(M), before, "a parked mob with no rewake runs no frames")
	TEST_ASSERT(M.injure(INJURY_BLUNT, 1) > 0, "the injury should land")
	TEST_ASSERT(!life_test_parked(M), "injure() unparks a mob")
	TEST_ASSERT(!life_test_asleep(M, "life_simple_vitals"), "the steps that read health wake")
	before = life_test_frames(M)
	life_test_advance(LIFE_CYCLE_SECONDS)
	TEST_ASSERT((life_test_frames(M) - before) <= 1, "the first frame after a nap covers at most one cycle, ran [life_test_frames(M) - before]")

/// A sleeping step wakes only on its own reads; a once step runs once per wake; a change raised during a frame wakes
/// a later step back.
/datum/unit_test/life_seq/channels_wake_stages

/datum/unit_test/life_seq/channels_wake_stages/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	var/datum/life_test_step/sleeper/S = life_test_add(M, /datum/life_test_step/sleeper)
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	TEST_ASSERT(life_test_asleep(M, "life_test_sleeper"), "a once step sleeps after its run")
	var/runs = S.runs_on(M)
	PUBLISH_CHANGE(M, MOB_KEY_EQUIPMENT)
	TEST_ASSERT(life_test_asleep(M, "life_test_sleeper"), "a channel the step doesn't read leaves it asleep")
	PUBLISH_CHANGE(M, MOB_KEY_HEALTH)
	TEST_ASSERT(!life_test_asleep(M, "life_test_sleeper"), "its read wakes it")
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT_EQUAL(S.runs_on(M), runs + 1, "a woken once step runs in the next frame, with no pre-check")
	TEST_ASSERT(life_test_asleep(M, "life_test_sleeper"), "and sleeps again")

	// A step early in the frame raises the channel; the later step runs after it in the same frame (it sees the
	// change), so nothing is lost when it sleeps again.
	life_test_add(M, /datum/life_test_step/raiser)
	runs = S.runs_on(M)
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT_EQUAL(S.runs_on(M), runs + 1, "the later step runs after the change raised earlier in the frame")

/// A rewake brings a parked mob back partially: only the step whose rewake is due.
/datum/unit_test/life_seq/rewake_unparks_partially

/datum/unit_test/life_seq/rewake_unparks_partially/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	life_test_add(M, /datum/life_test_step/timer)
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	TEST_ASSERT(seq_rewake_pending(M, LIFE_SEQ, "life_test_timer"), "the test step's rewake is pending")
	var/waited = 0
	while(life_test_parked(M) && waited < 60)
		life_test_advance(0.1)
		waited++
	TEST_ASSERT(!life_test_parked(M) || life_test_state(M).frames, "the rewake brought the mob back")
	var/list/awake = life_test_awake(M)
	TEST_ASSERT(!length(awake - "life_test_timer"), "only the rewoken step wakes, not [jointext(awake - "life_test_timer", ", ")]")

/// A rewake wakes a sleeping step by its timer and never runs an extra frame on an awake mob (Codex bug: +20-30%
/// frames).
/datum/unit_test/life_seq/rewakes_do_not_run_frames

/datum/unit_test/life_seq/rewakes_do_not_run_frames/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	life_test_add(H, /datum/life_test_step/timer)
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT(life_test_asleep(H, "life_test_timer"), "the step sleeps")
	TEST_ASSERT(seq_rewake_pending(H, LIFE_SEQ, "life_test_timer"), "with a rewake pending")
	var/frames = life_test_frames(H)
	// Advance past the rewake (3 s) but not a whole cycle.
	var/waited = 0
	while(seq_rewake_pending(H, LIFE_SEQ, "life_test_timer") && waited < 40)
		life_test_advance(0.1)
		waited++
	TEST_ASSERT(!seq_rewake_pending(H, LIFE_SEQ, "life_test_timer"), "the rewake went off")
	TEST_ASSERT(life_test_frames(H) - frames <= 1, "the rewake ran no extra frame")

/// Deleting a mob during its frame stops the frame at once; its rewakes go with it.
/datum/unit_test/life_seq/deletion_mid_frame

/datum/unit_test/life_seq/deletion_mid_frame/run_life()
	var/mob/living/carbon/human/H = new(run_loc_floor_bottom_left)
	life_test_add(H, /datum/life_test_step/timer)
	life_test_add(H, /datum/life_test_step/deleter)
	var/datum/life_test_step/counter/counter = life_test_add(H, /datum/life_test_step/counter)
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT(QDELETED(H), "the deleter step deleted the mob")
	TEST_ASSERT(!counter.runs_on(H), "no step runs on a deleted mob")
	life_test_advance(2)
	TEST_ASSERT_EQUAL(length(sched.errors), 0, "no scheduler errors after deleting a mob with a pending rewake: [jointext(sched.errors, "; ")]")

/// Death wakes the steps that read stat; a dead mob parks too; revival brings it back.
/datum/unit_test/life_seq/death_and_revive

/datum/unit_test/life_seq/death_and_revive/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	M.death()
	TEST_ASSERT(!life_test_parked(M), "death is a stat change: it unparks the mob")
	var/before = life_test_frames(M)
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT_EQUAL(life_test_frames(M), before + 1, "a dead mob still runs its frame")
	TEST_ASSERT(life_test_settle(M), "a dead mob parks: its alive-only steps sleep on the stat channel; still busy: [life_test_busy(M)]")
	M.revive()
	TEST_ASSERT(!life_test_parked(M), "revival wakes the mob")
	TEST_ASSERT_NOTEQUAL(M.stat, DEAD, "the mouse is alive again")

/// Suspension (absorbed prey, bodies kept for reforming) runs no frame until resumed.
/datum/unit_test/life_seq/suspension

/datum/unit_test/life_seq/suspension/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	life_test_add(H, /datum/life_test_step/counter)
	life_test_advance(LIFE_CYCLE_SECONDS)
	hold(H, STAT_SUSPENDED, TRUE, H)
	TEST_ASSERT(stat_value(H, STAT_SUSPENDED), "suspended")
	var/before = life_test_frames(H)
	life_test_advance(LIFE_CYCLE_SECONDS * 5)
	TEST_ASSERT_EQUAL(life_test_frames(H), before, "a suspended mob runs no frame")
	release(H, STAT_SUSPENDED, H)
	life_test_advance(LIFE_CYCLE_SECONDS * 2)
	TEST_ASSERT(life_test_frames(H) > before, "a resumed mob runs again")

/// Relevance replaces the per-frame z-level test: a low-priority mob on a z-level without living players leaves the
/// sweep; one that isn't low priority holds its own relevance.
/datum/unit_test/life_seq/relevance_parks_low_priority

/datum/unit_test/life_seq/relevance_parks_low_priority/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	life_test_add(H, /datum/life_test_step/counter)
	TEST_ASSERT_EQUAL(stat_value(H, STAT_RELEVANCE), RELEVANCE_NEAR, "a mob that isn't low priority keeps itself relevant")
	H.set_low_priority(TRUE)
	var/z = get_z(H)
	var/datum/life_z_presence/P = life_z_presence(z)
	TEST_ASSERT(H in P.members, "its z-level's presence lists it")
	if(P.occupied)
		TEST_NOTICE(src, "the test z-level has a living player; relevance by presence not checked")
		H.set_low_priority(FALSE)
		return
	TEST_ASSERT_EQUAL(stat_value(H, STAT_RELEVANCE), RELEVANCE_NONE, "a low-priority mob on a z-level without players is not relevant")
	life_test_advance(LIFE_CYCLE_SECONDS)
	var/before = life_test_frames(H)
	life_test_advance(LIFE_CYCLE_SECONDS * 3)
	TEST_ASSERT_EQUAL(life_test_frames(H), before, "and runs no frame, with nothing tested per frame")
	GLOB.living_players_by_zlevel[z] += H
	defer_cleanup(null, GLOBAL_PROC_REF(life_test_drop_living_player), z, H)
	life_z_occupancy_changed(z)
	TEST_ASSERT_EQUAL(stat_value(H, STAT_RELEVANCE), RELEVANCE_NEAR, "a living player arriving makes the z-level's low-priority mobs relevant")
	life_test_advance(LIFE_CYCLE_SECONDS * 2)
	TEST_ASSERT(life_test_frames(H) > before, "so they run again")
	life_test_drop_living_player(z, H)
	TEST_ASSERT_EQUAL(stat_value(H, STAT_RELEVANCE), RELEVANCE_NONE, "and the last one leaving takes them out of the sweep")
	H.set_low_priority(FALSE)
	TEST_ASSERT(!(H in P.members), "a mob that isn't low priority leaves the presence")

/// Stasis slows biology, not the frame: deep stasis (0.9) runs biology one frame in ten, total stasis never; the frame
/// itself keeps running.
/datum/unit_test/life_seq/stasis_clock

/datum/unit_test/life_seq/stasis_clock/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	H.set_stasis(/datum/body_effect/stasis/deep, src)
	TEST_ASSERT(abs(H.clock_rate_bio - 0.1) < 0.001, "deep stasis holds the biology clock at 0.1, got [H.clock_rate_bio]")
	var/biology = 0
	var/frames_before = life_test_frames(H)
	for(var/i in 1 to 20)
		seq_run_frame_now(H, LIFE_SEQ)
		if(!H.body.stasis_paused)
			biology++
	TEST_ASSERT_EQUAL(biology, 2, "deep stasis runs biology on 2 frames in 20")
	TEST_ASSERT_EQUAL(life_test_frames(H), frames_before + 20, "the frame itself keeps running in stasis")
	H.set_stasis(/datum/body_effect/stasis/total, src)
	TEST_ASSERT_EQUAL(H.clock_rate_bio, 0, "total stasis stops the biology clock")
	biology = 0
	for(var/i in 1 to 10)
		seq_run_frame_now(H, LIFE_SEQ)
		if(!H.body.stasis_paused)
			biology++
	TEST_ASSERT_EQUAL(biology, 0, "total stasis never runs biology")
	H.set_stasis(null, src)
	TEST_ASSERT_EQUAL(H.clock_rate_bio, 1, "leaving stasis restores the clock")
	seq_run_frame_now(H, LIFE_SEQ)
	TEST_ASSERT(!H.body.stasis_paused, "biology runs every frame again")

/// Stun, weaken and paralysis are status stats: durations in LIFE_CYCLE units of biological time, exact set and adjust
/// semantics, and canmove follows at once.
/datum/unit_test/life_seq/statuses_are_contributions

/datum/unit_test/life_seq/statuses_are_contributions/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	// Statuses end on their own on the biology clock: no frame is needed (or wanted: a test human's own frames can knock it
	// out and hide canmove). Suspension would stop that clock too, so the human leaves the Life sequence instead.
	seq_stop(H, LIFE_SEQ) // no frames: the statuses below run on their own
	H.status_at_least(STAT_STUNNED, 2)
	TEST_ASSERT(H.has_status(STAT_STUNNED), "status_at_least() applies STAT_STUNNED")
	TEST_ASSERT(stat_value(H, STAT_STUNNED) > 0, "as a stat")
	TEST_ASSERT_EQUAL(H.status_units(STAT_STUNNED), 2, "two units left")
	TEST_ASSERT_EQUAL(H.status_remaining(STAT_STUNNED), 2 * LIFE_CYCLE, "status_remaining() reads the time left")
	TEST_ASSERT(!H.canmove, "canmove follows the stun at once, without a frame")
	H.status_at_least(STAT_STUNNED, 1)
	TEST_ASSERT_EQUAL(H.status_units(STAT_STUNNED), 2, "status_at_least() never shortens")
	life_test_advance(LIFE_CYCLE_SECONDS + 0.1)
	TEST_ASSERT_EQUAL(H.status_units(STAT_STUNNED), 1, "one unit per LIFE_CYCLE of real time")
	life_test_advance(LIFE_CYCLE_SECONDS)
	TEST_ASSERT(!H.has_status(STAT_STUNNED), "the stun ends on its own")
	TEST_ASSERT(H.canmove, "canmove comes back when it ends (stat [H.stat], sleeping [H.has_status(STAT_SLEEPING)], lying [H.lying], resting [H.resting], paralysed [H.has_status(STAT_PARALYZED)], weakened [H.has_status(STAT_WEAKENED)], buckled [H?.buckled_to()])")

	H.status_at_least(STAT_WEAKENED, 5)
	H.status_set(STAT_WEAKENED, 1)
	TEST_ASSERT_EQUAL(H.status_units(STAT_WEAKENED), 1, "status_set() sets the remaining duration")
	H.status_adjust(STAT_WEAKENED, 2)
	TEST_ASSERT_EQUAL(H.status_units(STAT_WEAKENED), 3, "status_adjust() adds to it")
	H.status_adjust(STAT_WEAKENED, -10)
	TEST_ASSERT(!H.has_status(STAT_WEAKENED), "adjusting below zero ends it")
	H.status_at_least(STAT_PARALYZED, 3)
	H.status_set(STAT_PARALYZED, 0)
	TEST_ASSERT(!H.has_status(STAT_PARALYZED), "status_set(0) ends it")

/// canmove is a reaction: a status change derives it at the drain, with no Life frame. A clientless mob's HUD
/// reaction opens no window (its `when` gate).
/datum/unit_test/life_seq/derive_and_present

/datum/unit_test/life_seq/derive_and_present/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	var/frames = life_test_frames(H)
	H.status_set(STAT_SLEEPING, 2)
	H.set_canmove(TRUE)
	life_test_raise(H, MOB_KEY_STATUS)
	TEST_ASSERT(life_test_rx_queued(H, TYPE_PROC_REF(/mob/living, life_canmove_changed)), "the canmove reaction is marked")
	life_test_drain()
	TEST_ASSERT(!life_test_window_open(H, TYPE_PROC_REF(/mob/living, life_hud_changed)), "a clientless mob opens no HUD window: the when gate stops the trigger")
	TEST_ASSERT(!H.canmove, "a status change ran the canmove derivation without a frame")
	TEST_ASSERT_EQUAL(life_test_frames(H), frames, "no life frame ran for it")
	H.status_set(STAT_SLEEPING, 0)
	life_test_drain() // the reset above marked the canmove hook again: drain it so the test leaves nothing queued

/// A human whose HUD gate and HUD pass the tests control (no client is possible in a test).
/mob/living/carbon/human/fixture_test_hud_probe
	var/pretend_client = FALSE as num
	var/hud_runs = 0
	/// The place part of the HUD (a move's own reaction, life_hud_place_changed()).
	var/place_runs = 0

/mob/living/carbon/human/fixture_test_hud_probe/life_hud_wanted(datum/act/A)
	return pretend_client

/mob/living/carbon/human/fixture_test_hud_probe/life_hud()
	hud_runs++
	return ..()

/mob/living/carbon/human/fixture_test_hud_probe/life_hud_place()
	place_runs++
	return ..()

/// The HUD reaction's `when` is the has_client gate: without one a HUD key runs nothing; with one the next drain draws it.
/datum/unit_test/life_seq/hud_gate_has_client

/datum/unit_test/life_seq/hud_gate_has_client/run_life()
	var/mob/living/carbon/human/fixture_test_hud_probe/H = allocate(/mob/living/carbon/human/fixture_test_hud_probe)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	life_test_drain()
	H.hud_runs = 0
	for(var/key in list(MOB_KEY_LOC, MOB_KEY_HEALTH, MOB_KEY_EQUIPMENT, MOB_KEY_STATUS))
		life_test_raise(H, key)
	life_test_drain()
	TEST_ASSERT(!life_test_window_open(H, TYPE_PROC_REF(/mob/living, life_hud_changed)), "no client: no window opens")
	TEST_ASSERT_EQUAL(H.hud_runs, 0, "and no HUD pass runs")
	H.pretend_client = TRUE
	life_test_raise(H, MOB_KEY_CLIENT)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.hud_runs, 1, "a client logging in draws the HUD once")

/// coalesce(LIFE_PRESENT_MIN_INTERVAL, leading = TRUE): a walking player raises a location change most ticks; the HUD draws
/// once, then the changes inside the window are held and drawn once when it ends.
/datum/unit_test/life_seq/hud_at_most_coalesces

/datum/unit_test/life_seq/hud_at_most_coalesces/run_life()
	var/mob/living/carbon/human/fixture_test_hud_probe/H = allocate(/mob/living/carbon/human/fixture_test_hud_probe)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	H.pretend_client = TRUE
	life_test_drain()
	life_test_advance(LIFE_PRESENT_MIN_INTERVAL / 10 + 0.1)
	life_test_drain()
	H.place_runs = 0
	life_test_raise(H, MOB_KEY_LOC)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.place_runs, 1, "the first change draws at the drain")
	for(var/i in 1 to 4)
		life_test_raise(H, MOB_KEY_LOC)
		life_test_raise(H, MOB_KEY_HEALTH)
		life_test_drain()
	TEST_ASSERT_EQUAL(H.place_runs, 1, "changes inside the window are held")
	life_test_advance(LIFE_PRESENT_MIN_INTERVAL / 10 + 0.1)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.place_runs, 2, "and drawn once when it ends")
	life_test_advance(LIFE_PRESENT_MIN_INTERVAL / 10 + 0.1)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.place_runs, 2, "nothing more was held")

/// The step profiler samples by a sequence-wide frame counter, so every mob is sampled at the same rate (Codex bug:
/// sampling bias from a run list that restarted each cycle), and a sampled frame records the steps it ran.
/datum/unit_test/life_seq/profiler_is_uniform

/datum/unit_test/life_seq/profiler_is_uniform/run_life()
	var/mob/living/carbon/human/A = allocate(/mob/living/carbon/human)
	var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(A) && life_test_place(B), "no floor to place the test humans on")
	var/datum/sequence/seq = sequence_def(LIFE_SEQ)
	var/stride = seq.profile_stride
	if(!stride)
		TEST_NOTICE(src, "built without the step profiler (NO_STAGE_PROFILE)")
		return
	life_test_add(A, /datum/life_test_step/counter)
	life_test_add(B, /datum/life_test_step/counter)
	seq_run_frame_now(A, LIFE_SEQ)
	var/slot = seq.slot_of["life_test_counter"]
	TEST_ASSERT(slot, "the counter step has a cost slot")
	var/frames_before = seq_frames(list(A, B), LIFE_SEQ)
	var/calls_before = seq.step_calls[slot]
	for(var/i in 1 to stride * 2)
		seq_wake(A, LIFE_SEQ)
		seq_wake(B, LIFE_SEQ)
		seq_run_frame_now(A, LIFE_SEQ)
		seq_run_frame_now(B, LIFE_SEQ)
	var/frames = seq_frames(list(A, B), LIFE_SEQ) - frames_before
	var/sampled = (seq.step_calls[slot] - calls_before) / stride
	TEST_ASSERT_EQUAL(frames, stride * 4, "every frame counted")
	TEST_ASSERT(abs(sampled - frames / stride) <= 1, "one frame in [stride] is sampled: [sampled] of [frames]")

// --- Producers and the audit -----------------------------------------------------------------

/// A reagent entering a parked mob wakes it.
/datum/unit_test/life_seq/reagent_wakes

/datum/unit_test/life_seq/reagent_wakes/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	if(!M.reagents)
		M.create_reagents(30)
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	M.reagents.add_reagent(REAGENT_ID_WATER, 5)
	life_test_advance(0.1)
	TEST_ASSERT(!life_test_parked(M), "adding a reagent should wake a parked mob")

/// A stun wakes the mob; once it wears off the mob parks again.
/datum/unit_test/life_seq/stun_wakes_then_parks

/datum/unit_test/life_seq/stun_wakes_then_parks/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	M.status_at_least(STAT_STUNNED, 3)
	TEST_ASSERT_EQUAL(M.status_units(STAT_STUNNED), 3, "the stun should land")
	TEST_ASSERT(!life_test_parked(M), "a stun should wake a parked mob")
	life_test_advance(LIFE_CYCLE_SECONDS * 3 + 1)
	TEST_ASSERT_EQUAL(M.status_units(STAT_STUNNED), 0, "the stun should have worn off")
	life_test_advance(LIFE_CYCLE_SECONDS * 4)
	TEST_ASSERT(life_test_parked(M), "the mouse should park again once the stun wears off; still busy: [life_test_busy(M)]")

/// A client logging in wakes the whole mob.
/datum/unit_test/life_seq/client_login_wakes

/datum/unit_test/life_seq/client_login_wakes/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	// /mob/living/Login() calls this hook; a unit test has no client to log in with.
	M.on_client_changed("login")
	TEST_ASSERT(!life_test_parked(M), "a login should wake a parked mob")
	TEST_ASSERT(!life_test_state(M).asleep, "a login wakes every step (MOB_KEY_CLIENT is one of the sequence's wake_keys)")

/// The missed-wake audit finds a change made without raising its channel, logs it and wakes the mob.
/datum/unit_test/life_seq/audit_catches_missed_wake

/datum/unit_test/life_seq/audit_catches_missed_wake/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	var/datum/sequence/seq = sequence_def(LIFE_SEQ)
	TEST_ASSERT_NULL(seq.missed_wake(M), "the audit must not flag a mob that is correctly parked")
	// A deliberately missed wake: write state a sleeping step reads (healing ears) without raising a channel.
	// Bypasses set_ear_damage() on purpose, by name, since every direct write to a declared field is linted
	// (field_write); this is the one write that must not raise.
	M.vars["ear_damage"] = 50
	TEST_ASSERT(life_test_parked(M), "a direct write must not wake the mob (that is the bug the audit catches)")
	var/missed_before = seq.missed
	seq_audit(400, 0, TRUE)
	TEST_ASSERT_EQUAL(seq.missed, missed_before + 1, "the audit should count the missed wake")
	TEST_ASSERT(!life_test_parked(M), "the audit should wake the mob")
	M.set_ear_damage(0)

// --- Statuses, immunity and the frame's own changes (doc/rewrite/archive/life_sequence_origin.md §7) ---------------------------

/// Every former counter is a timed status: it ends by deadline, in its own units per cycle, with no frame running;
/// the magnitude statuses read back in points.
/datum/unit_test/life_seq/statuses_expire_by_deadline

/datum/unit_test/life_seq/statuses_expire_by_deadline/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	seq_stop(H, LIFE_SEQ) // no frames: the statuses below run on their own
	var/frames_before = life_test_frames(H)
	var/list/one_per_cycle = list(STAT_CONFUSED, STAT_BLINDED, STAT_BLURRY, STAT_DEAFENED, STAT_STUTTERING, STAT_MUTED, STAT_DRUGGED, STAT_SLURRING, STAT_DROWSY)
	for(var/id in one_per_cycle)
		H.status_at_least(id, 2)
		TEST_ASSERT_EQUAL(H.status_units(id), 2, "[id]: two units after status_at_least(2)")
	life_test_advance(LIFE_CYCLE_SECONDS + 0.1)
	for(var/id in one_per_cycle)
		TEST_ASSERT_EQUAL(H.status_units(id), 1, "[id]: one unit wears off per cycle")
	life_test_advance(LIFE_CYCLE_SECONDS)
	for(var/id in one_per_cycle)
		TEST_ASSERT(!H.has_status(id), "[id]: ends on its own after two cycles")
	TEST_ASSERT_EQUAL(life_test_frames(H), frames_before, "no frame ran: nothing counts statuses down")

	// Hallucination wore off two points per cycle.
	H.status_at_least(STAT_HALLUCINATING, 10)
	life_test_advance(LIFE_CYCLE_SECONDS * 2 + 0.1)
	TEST_ASSERT_EQUAL(H.status_units(STAT_HALLUCINATING), 6, "hallucination: 2 points per cycle")

	// Dizziness: 3 points per cycle, 15 while resting, capped at 1000.
	H.status_adjust(STAT_DIZZY, 5000)
	TEST_ASSERT_EQUAL(H.status_units(STAT_DIZZY), 1000, "dizziness is capped at 1000 points")
	H.status_set(STAT_DIZZY, 30)
	life_test_advance(LIFE_CYCLE_SECONDS + 0.1)
	TEST_ASSERT_EQUAL(H.status_units(STAT_DIZZY), 27, "dizziness: 3 points per cycle")
	H.set_resting(TRUE)
	H.status_rate_check(STAT_DIZZY)
	TEST_ASSERT_EQUAL(H.status_units(STAT_DIZZY), 27, "a rate change keeps the points left")
	life_test_advance(LIFE_CYCLE_SECONDS)
	TEST_ASSERT_EQUAL(H.status_units(STAT_DIZZY), 12, "dizziness: 15 points per cycle while resting")
	H.set_resting(FALSE)
	H.status_end(STAT_DIZZY)
	TEST_ASSERT(!H.has_status(STAT_DIZZY), "the status (the shake's gate) ends")

	// Alerts follow the status, with no step maintaining them.
	H.status_at_least(STAT_CONFUSED, 1)
	TEST_ASSERT(H.alerts?["confused"], "the confused alert starts with the status")
	life_test_advance(LIFE_CYCLE_SECONDS + 0.1)
	TEST_ASSERT(!H.alerts?["confused"], "and ends with it")

/// Immunity is a stat: it blocks the statuses that name it, gaining it zeroes them, and every source holds its own (mob type
/// declarations, mutations, godmode).
/datum/unit_test/life_seq/status_immunity

/datum/unit_test/life_seq/status_immunity/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	seq_stop(H, LIFE_SEQ) // no frames: the statuses below run on their own
	var/datum/source = new /datum
	hold(H, STAT_IMMUNE(STAT_STUNNED), source = source)
	TEST_ASSERT(H.status_immune(STAT_STUNNED), "the immunity is held")
	H.status_at_least(STAT_STUNNED, 3)
	TEST_ASSERT(!H.has_status(STAT_STUNNED), "an immune mob can't be stunned")
	H.status_at_least(STAT_WEAKENED, 3)
	TEST_ASSERT(H.has_status(STAT_WEAKENED), "stun immunity doesn't block weakness")
	release(H, STAT_IMMUNE(STAT_STUNNED), source)
	H.status_at_least(STAT_STUNNED, 3)
	TEST_ASSERT(H.has_status(STAT_STUNNED), "without the immunity the stun lands")
	hold(H, STAT_IMMUNE(STAT_STUNNED), source = source)
	TEST_ASSERT(!H.has_status(STAT_STUNNED), "gaining the immunity zeroes an active stun")
	qdel(source)
	TEST_ASSERT(!H.status_immune(STAT_STUNNED), "the immunity dies with its source")

	// Mutations: the hulk can't be stunned, weakened or paralysed.
	H.add_mutation(HULK)
	TEST_ASSERT(!H.has_status(STAT_WEAKENED), "becoming a hulk ends weakness")
	H.status_at_least(STAT_PARALYZED, 2)
	TEST_ASSERT(!H.has_status(STAT_PARALYZED), "a hulk can't be paralysed")
	H.remove_mutation(HULK)
	H.status_at_least(STAT_PARALYZED, 2)
	TEST_ASSERT(H.has_status(STAT_PARALYZED), "losing the mutation loses the immunity")
	H.status_end(STAT_PARALYZED)

	// Godmode is an effect implying all three; removing it releases only its own.
	var/datum/other = new /datum
	hold(H, STAT_IMMUNE(STAT_WEAKENED), source = other)
	H.enable_godmode()
	TEST_ASSERT(in_godmode(H), "enable_godmode() holds STAT_GODMODE")
	H.status_at_least(STAT_STUNNED, 2)
	TEST_ASSERT(!H.has_status(STAT_STUNNED), "godmode blocks stuns")
	H.disable_godmode()
	TEST_ASSERT(!in_godmode(H), "disable_godmode() ends it")
	TEST_ASSERT(!H.status_immune(STAT_STUNNED), "ending godmode ends its stun immunity")
	TEST_ASSERT(H.status_immune(STAT_WEAKENED), "but not another source's immunity (the old flags were cleared wholesale)")
	qdel(other)

	// Mob types declare theirs (one multi-type decl for the natural immunes).
	var/mob/living/simple_mob/animal/sif/leech/leech = allocate(/mob/living/simple_mob/animal/sif/leech)
	TEST_ASSERT(leech.status_immune(STAT_STUNNED) && leech.status_immune(STAT_WEAKENED) && leech.status_immune(STAT_PARALYZED), "leeches are immune to incapacitation by declaration")
	leech.status_at_least(STAT_STUNNED, 2)
	TEST_ASSERT(!leech.has_status(STAT_STUNNED), "so a stun doesn't land")
	var/mob/living/simple_mob/vore/morph/morph = allocate(/mob/living/simple_mob/vore/morph)
	TEST_ASSERT(morph.status_immune(STAT_STUNNED), "morphs are immune by declaration too")
	var/mob/living/silicon/robot/robot = allocate(/mob/living/silicon/robot)
	TEST_ASSERT(robot.status_immune(STAT_DIZZY) && !robot.status_immune(STAT_STUNNED), "silicons don't get dizzy, and can be stunned")

/// Godmode is a stat: code asks in_godmode(), and harm is cancelled.
/datum/unit_test/life_seq/godmode_effect

/datum/unit_test/life_seq/godmode_effect/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	seq_stop(H, LIFE_SEQ) // no frames: the statuses below run on their own
	TEST_ASSERT(!in_godmode(H), "no godmode by default")
	H.enable_godmode()
	TEST_ASSERT(in_godmode(H), "enable_godmode() holds it")
	TEST_ASSERT(H.status_immune(STAT_PARALYZED), "godmode implies the incapacitation immunities")
	TEST_ASSERT_EQUAL(H.injure(INJURY_BLUNT, 20), 0, "injure() lands nothing in godmode")
	H.disable_godmode()
	TEST_ASSERT(!H.status_immune(STAT_PARALYZED), "the implied immunities end with it")
	TEST_ASSERT(H.injure(INJURY_BLUNT, 1) > 0, "and harm lands again")

/// Voluntary sleep is a hold: no dose wearing off or ending wakes the mob; choosing to wake does. A hold has no
/// duration: status_units() and status_remaining() read the timed doses only.
/datum/unit_test/life_seq/voluntary_sleep

/datum/unit_test/life_seq/voluntary_sleep/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	seq_stop(H, LIFE_SEQ) // no frames: the statuses below run on their own
	H.set_voluntary_sleep(TRUE)
	TEST_ASSERT(H.sleeping_voluntarily(), "sleeping by choice")
	TEST_ASSERT(H.has_status(STAT_SLEEPING), "the hold is the sleep status")
	TEST_ASSERT_EQUAL(H.status_units(STAT_SLEEPING), 0, "a hold has no units (no hidden floor)")
	TEST_ASSERT_EQUAL(H.status_remaining(STAT_SLEEPING), 0, "nor a remaining time")
	H.status_at_least(STAT_SLEEPING, 1)
	life_test_advance(LIFE_CYCLE_SECONDS * 3)
	TEST_ASSERT(H.has_status(STAT_SLEEPING), "a dose wearing off doesn't wake a voluntary sleeper")
	H.status_set(STAT_SLEEPING, 0)
	TEST_ASSERT(H.has_status(STAT_SLEEPING), "nor does ending the dose")
	H.set_voluntary_sleep(FALSE)
	TEST_ASSERT(!H.has_status(STAT_SLEEPING), "choosing to wake ends it")
	TEST_ASSERT(!H.alerts?["asleep"], "and its alert")

/// A human that counts the deliveries of its status key.
/mob/living/carbon/human/fixture_test_status_probe
	var/status_deliveries = 0

CAPABILITIES(/mob/living/carbon/human/fixture_test_status_probe)
	on_change(cond_published(MOB_KEY_STATUS), ANY, then(PROC_REF(probe_status)))

/mob/living/carbon/human/fixture_test_status_probe/proc/probe_status(datum/act/A) as null
	status_deliveries++

/// A status change publishes MOB_KEY_STATUS, and a change that doesn't change the value publishes nothing.
/datum/unit_test/life_seq/status_raises_once

/datum/unit_test/life_seq/status_raises_once/run_life()
	var/mob/living/carbon/human/fixture_test_status_probe/H = allocate(/mob/living/carbon/human/fixture_test_status_probe)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	hold(H, STAT_SUSPENDED, TRUE, H) // no frames
	life_test_drain()
	H.status_deliveries = 0
	H.status_at_least(STAT_STUNNED, 2)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.status_deliveries, 1, "starting a stun publishes the status key once")
	H.status_at_least(STAT_SLURRING, 3)
	life_test_drain()
	H.status_deliveries = 0
	H.status_at_least(STAT_STUNNED, 4)
	H.status_adjust(STAT_STUNNED, -1)
	H.status_at_least(STAT_SLURRING, 5)
	H.status_at_least(STAT_STUNNED, 1)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.status_deliveries, 0, "extending or shortening an active status publishes nothing")
	H.status_set(STAT_STUNNED, 0)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.status_deliveries, 1, "ending it publishes once")

/// Life never wakes itself: a frame on a mob with running statuses raises no status change, so a sleeping mouse
/// parks like an idle one.
/datum/unit_test/life_seq/no_self_wake

/datum/unit_test/life_seq/no_self_wake/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	M.status_set(STAT_SLEEPING, 100)
	M.status_at_least(STAT_CONFUSED, 100)
	sched.run_pass(1e9)
	var/datum/life_test_step/status_sleeper/S = life_test_add(M, /datum/life_test_step/status_sleeper)
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT(life_test_asleep(M, "life_test_status_sleeper"), "a once step reading the status key sleeps after its run")
	var/runs = S.runs_on(M)
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT_EQUAL(S.runs_on(M), runs, "a frame publishes no status change on its own mob (the status reader never woke)")
	TEST_ASSERT(life_test_settle(M), "a sleeping, confused mouse parks; still busy: [life_test_busy(M)]")
	TEST_ASSERT(M.has_status(STAT_SLEEPING), "and stays asleep while parked")

/// Parking hysteresis: a mob parks only after LIFE_PARK_AFTER frames in a row end with every step asleep; a wake in
/// between starts the count again.
/datum/unit_test/life_seq/park_hysteresis

/datum/unit_test/life_seq/park_hysteresis/run_life()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	TEST_ASSERT(life_test_idle_mouse(M), "no floor to place the test mouse on")
	TEST_ASSERT(life_test_settle(M), "the mouse should park first; still busy: [life_test_busy(M)]")
	var/datum/seq_state/S = life_test_state(M)
	seq_wake(M, LIFE_SEQ)
	TEST_ASSERT(!life_test_parked(M), "an explicit wake un-parks it")
	var/frames = 0
	while(S.asleep < S.table.n && frames < 6)
		seq_run_frame_now(M, LIFE_SEQ)
		sched.run_pass(1e9)
		frames++
	TEST_ASSERT(S.asleep >= S.table.n, "its steps sleep again; still busy: [life_test_busy(M)]")
	TEST_ASSERT(!life_test_parked(M), "one idle frame doesn't park it")
	TEST_ASSERT_EQUAL(S.idle_frames, 1, "one idle frame counted")
	seq_run_frame_now(M, LIFE_SEQ)
	TEST_ASSERT(life_test_parked(M), "it parks after [LIFE_PARK_AFTER] idle frames in a row")

/// Clientless mobs get correct sight flags: the vision reaction runs for every mob when an input changes (a mutation,
/// stat), not per frame and not on movement.
/datum/unit_test/life_seq/npc_vision_follows_inputs

/datum/unit_test/life_seq/npc_vision_follows_inputs/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	TEST_ASSERT(!H.client, "a clientless mob")
	TEST_ASSERT(H.life_vision_wanted(), "vision runs for clientless mobs too")
	sched.run_pass(1e9)
	TEST_ASSERT(!(H.sight & SEE_MOBS), "no x-ray sight to begin with")
	H.add_mutation(XRAY)
	life_test_advance(1)
	TEST_ASSERT(H.sight & SEE_MOBS, "gaining the x-ray mutation gives an NPC x-ray sight, with no frame and no client")
	TEST_ASSERT_EQUAL(H.see_in_dark, 8, "and darksight")
	// A sentinel the vision pass would overwrite: walking must leave it alone.
	H.see_in_dark = 77
	for(var/i in 1 to 5)
		H.forceMove(get_step(H, pick(GLOB.cardinal)) || H.loc)
		sched.run_pass(1e9)
	TEST_ASSERT_EQUAL(H.see_in_dark, 77, "walking around doesn't recompute sight")
	H.see_in_dark = 8
	H.remove_mutation(XRAY)
	life_test_advance(1)
	TEST_ASSERT(!(H.sight & SEE_MOBS), "losing the mutation takes it away")
	H.death()
	life_test_advance(1)
	TEST_ASSERT(H.sight & SEE_TURFS, "the dead see everything (stat raises the vision channel)")

/// Relevance follows every loc change: nullspace, forceMove, and moves inside containers.
/datum/unit_test/life_seq/relevance_follows_loc

/datum/unit_test/life_seq/relevance_follows_loc/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	var/turf/T = H.loc
	H.set_low_priority(TRUE)
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, life_z), T.z, "a low-priority mob joins its z-level's presence")
	H.moveToNullspace()
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, life_z), 0, "nullspace leaves it")
	TEST_ASSERT(!(H in life_z_presence(T.z).members), "and the presence forgets it")
	H.forceMove(T)
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, life_z), T.z, "forceMove() back joins again")
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	H.forceMove(C)
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, life_z), T.z, "inside a container on the same z-level it stays")
	H.forceMove(T)
	H.set_low_priority(FALSE)
	TEST_ASSERT_EQUAL(STATE_GET(H, living_misc, life_z), 0, "a mob that isn't low priority keeps its own relevance")

// --- Human sleep rules ------------------------------------------------------------------------------------------------

/// A healthy, placed human's event-driven steps have nothing to do: they sleep after a frame until their reads or
/// rewakes.
/datum/unit_test/life_seq/human_idle_rules

/datum/unit_test/life_seq/human_idle_rules/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	seq_run_frame_now(H, LIFE_SEQ)
	for(var/key in list("life_germs", "life_fall", "life_pulse", "life_stasis_sleep"))
		TEST_ASSERT(key in life_test_steps(H), "a human's table has [key]")
		TEST_ASSERT(life_test_asleep(H, key), "[key] should sleep on a healthy human")

/// Germ creep is charged for the biological time since the last roll, so sleeping between rolls loses nothing; stasis
/// (a stopped biology clock) charges nothing.
/datum/unit_test/life_seq/germs_catch_up_on_bio_time

/datum/unit_test/life_seq/germs_catch_up_on_bio_time/run_life()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor to place the test human on")
	H.set_germs(0)
	STATE_SET(H, carbon_misc, germs_rolled_at, clock_now(H, CLOCK_BIO) - 20 * LIFE_CYCLE)
	H.life_germs()
	TEST_ASSERT(H.germs() >= 5 && H.germs() <= 7, "20 cycles at 30% should give 6 germs, gave [H.germs()]")
	var/datum/stasis_source = new
	hold(H, STAT_CLOCK_RATE_BIO, 0, stasis_source, clock = HOLD_CLOCK_WORLD)
	var/level = H.germs()
	life_test_advance(LIFE_CYCLE_SECONDS * 20)
	H.life_germs()
	TEST_ASSERT(H.germs() - level <= 1, "a stopped biology clock charges at most the one roll, gained [H.germs() - level]")
	qdel(stasis_source)

#undef LIFE_SEQ

#endif

/// Takes a test mob back out of its z-level's living players (a no-op once it has left).
/proc/life_test_drop_living_player(z as num, mob/living/H) as null
	if(!(H in GLOB.living_players_by_zlevel[z]))
		return
	GLOB.living_players_by_zlevel[z] -= H
	life_z_occupancy_changed(z)

CAPABILITIES(/datum/unit_test/life_seq)
	ref_one(nameof(sched))
