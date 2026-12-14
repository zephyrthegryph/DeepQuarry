/// The map's deferred first draws gate entry: while the refresh queue still holds them, the round does not start (and observing and an
/// admin ghost from the lobby are refused through the same check), and the gate opens for good once the queue is empty.
/datum/unit_test/boot_draws_gate_blocks_round_start/Run()
	// The runner restores these values even if an assertion returns early.
	var/datum/pending = allocate(/datum)
	set_var(SSticker, nameof(SSticker.draws_wait_announced), TRUE)
	set_global("refresh_queue", list(pending))
	set_global("boot_draws_outstanding", TRUE)
	TEST_ASSERT(boot_draws_pending(), "first draws are still queued, so they are pending")
	TEST_ASSERT(SSticker.round_start_blocked(), "the round may not start while the map's first draws are still queued")
	set_global("refresh_queue", list())
	set_global(nameof(GLOB.draw_buckets), alist())
	GLOB.draw_buckets[1] = list(pending)
	TEST_ASSERT(boot_draws_pending(), "look-only chunks still owe their initial art")
	GLOB.draw_buckets -= 1
	set_global(nameof(GLOB.draw_working), list(pending))
	TEST_ASSERT(boot_draws_pending(), "the last bucket is still being drawn")
	GLOB.draw_working = null
	TEST_ASSERT(!boot_draws_pending(), "empty presentation queues open the map")
	TEST_ASSERT(isnull(SSticker.round_start_blocked()), "with the draws done the round may start")
	set_global("refresh_queue", list(pending))
	TEST_ASSERT(!boot_draws_pending(), "once open the gate stays open (later draws are ordinary refreshes)")

/datum/unit_test/boot_draw_share_follows_presentation_gate/Run()
	var/datum/time_scheduler/sched = kernel().sched
	set_global(nameof(GLOB.boot_drain_boost), TRUE)
	TEST_ASSERT_EQUAL(sched.pass_share(LANE_PRESENTATION), SCHED_BOOT_DRAW_SHARE, "Boot draws need their complete share at both budget checks")
	TEST_ASSERT_EQUAL(sched.pass_share(LANE_URGENT), sched.lane_share[LANE_URGENT], "Boot draws must leave the input budget intact")
	set_global(nameof(GLOB.boot_drain_boost), FALSE)
	TEST_ASSERT_EQUAL(sched.pass_share(LANE_PRESENTATION), sched.lane_share[LANE_PRESENTATION], "After boot the ordinary share must return")

/// A separate ticker prevents this test from advancing the live round. The gate above
/// tests actual draw readiness. Here it stays closed so the probe never changes runlevel.
/datum/system/ticker/boot_draws_probe
	abstract_type = /datum/system/ticker/boot_draws_probe
	current_state = GAME_STATE_PREGAME
	timeLeft = 2.5 SECONDS
	var/gate_checks = 0

/datum/system/ticker/boot_draws_probe/round_start_blocked()
	gate_checks++
	return "Waiting for the map's first draws"

/datum/unit_test/boot_draws_gate_retries_expired_countdown/Run()
	// SYSTEM_DEF assigns SSticker in its inherited New() even for an abstract subtype.
	var/datum/system/ticker/live_ticker = SSticker
	var/datum/system/ticker/boot_draws_probe/probe = allocate(/datum/system/ticker/boot_draws_probe)
	SSticker = live_ticker
	set_global("round_progressing", TRUE)
	probe.round_step(0)
	TEST_ASSERT_EQUAL(probe.timeLeft, 2.5 SECONDS, "Entering the lobby consumed the first second")
	probe.round_step(probe.wait)
	TEST_ASSERT_EQUAL(probe.timeLeft, 1.5 SECONDS, "Status must count down by one second per tick")
	probe.round_step(probe.wait)
	TEST_ASSERT(probe.timeLeft > 0 && probe.timeLeft < probe.wait, "The countdown must expire between ticker steps")
	probe.round_step(probe.wait)
	TEST_ASSERT_EQUAL(probe.timeLeft, 0, "Expired countdown became a suspended timer while draws were pending")
	probe.round_step(probe.wait)
	TEST_ASSERT_EQUAL(probe.gate_checks, 2, "The next tick did not retry the draw gate")
	TEST_ASSERT_EQUAL(probe.timeLeft, 0, "Waiting another tick must leave the countdown expired")
	TEST_ASSERT_EQUAL(probe.current_state, GAME_STATE_PREGAME, "A closed gate must not advance the round")
	probe.timeLeft = -1 SECOND
	probe.round_step(probe.wait)
	TEST_ASSERT_EQUAL(probe.gate_checks, 2, "An explicitly suspended timer must not check readiness")
	TEST_ASSERT_EQUAL(probe.timeLeft, -1 SECOND, "Suspended timer changed during a lobby tick")
