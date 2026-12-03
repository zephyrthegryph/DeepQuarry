// watched() (code/modules/heat/watched.dm): a draw that reads Rust-owned heat as a band redraws when Rust reports a band change.

/obj/dq_watched_probe
	name = "watched probe"
	icon = 'icons/obj/stock_parts.dmi'
	icon_state = "fix"
	var/watch_level = 400

/obj/dq_watched_probe/draw(datum/look/look)
	..()
	look.overlay("band-[watched(src, WATCH_HEAT, list(watch_level))]")

/datum/unit_test/dq_watched_band_redraws_on_a_crossing

/datum/unit_test/dq_watched_band_redraws_on_a_crossing/Run()
	var/turf/T = test_floor()
	var/obj/dq_watched_probe/P = allocate(/obj/dq_watched_probe, T)
	TEST_ASSERT(P.create_heat_body(TRUE), "the probe got no heat body")
	P.set_watch_level(P.get_temperature() + 50)
	state_changed(P)
	refresh_flush()
	TEST_ASSERT(("band-0" in P.rx?.look_overlays), "below the level it reads band 0: [json_encode(P.rx?.look_overlays)]")
	SSwatched.arm_pending(0)
	TEST_ASSERT(watched_armed(P, WATCH_HEAT, list(P.watch_level)), "the read armed a heat sensing after the draw")
	dq_sense_test_deliver()
	refresh_flush()
	heat_set(P, P.watch_level + 100)
	dq_sense_test_deliver()
	refresh_flush()
	TEST_ASSERT(P.get_temperature() >= P.watch_level, "the heat did not raise the body past the level: [P.get_temperature()]")
	TEST_ASSERT(("band-1" in P.rx?.look_overlays), "a crossing Rust reported redrew it: [json_encode(P.rx?.look_overlays)]")

// A SMES's charge read as a band (WATCH_CHARGE): the SMES senses the levels its gates read, and they re-check when Rust reports the charge crossing one.

/datum/unit_test/dq_watched_charge_band_publishes_on_a_crossing

/datum/unit_test/dq_watched_charge_band_publishes_on_a_crossing/Run()
	var/obj/machinery/power/smes/buildable/hybrid/S = allocate(/obj/machinery/power/smes/buildable/hybrid, test_floor())
	TEST_ASSERT_NOTNULL(S.vg_entity, "the SMES has no Rust entity")
	set_var(S, nameof(S.recharge_rate), 0) // a hybrid unit makes its own charge: hold it still
	set_var(S, nameof(S.input_attempt), FALSE)
	set_var(S, nameof(S.output_attempt), FALSE)
	set_var(S, nameof(S.safeties_enabled), TRUE)
	S.set_capacity(1000000)
	S.push_to_rust()
	S.set_stored_charge(0)
	dq_test_ticks(5) // the seed and the pushed settings settle before anything is read
	TEST_ASSERT_NULL(S.modify_refusal(null), "an empty unit may be modified")
	SSwatched.arm_pending(0)
	var/list/levels = list(S.capacity / 100)
	TEST_ASSERT((levels[1] in sensed_levels(S, "charge")), "the unit senses the level its safety gate reads")
	var/wakes = SSsense.handled
	dq_test_ticks(5) // the registration settles: DM read the band it starts from, so Rust has nothing to correct
	wakes = SSsense.handled
	dq_test_ticks(3)
	TEST_ASSERT_EQUAL(SSsense.handled, wakes, "no crossing, no wake (charge [S.stored_charge()] of [S.capacity], band [watched(S, WATCH_CHARGE, list(S.capacity / 100))])")
	S.set_stored_charge(S.capacity / 2)
	TEST_WAIT_UNTIL(SSsense.handled > wakes, 60)
	TEST_ASSERT(SSsense.handled > wakes, "the charge crossing the level woke the watch (charge [S.stored_charge()], wakes [SSsense.handled] from [wakes], armed [json_encode(sensed_levels(S, "charge"))])")
	TEST_ASSERT_EQUAL(S.modify_refusal(null), /datum/msg/smes/safety_circuit, "a charged unit with its safeties on refuses")
	TEST_ASSERT(S.hybrid_has_room(null), "an empty unit has room")
	// The hybrid gate follows the capacity level: re-read, re-armed on the new levels (one watch per SMES).
	TEST_ASSERT(S.hybrid_has_room(null), "half charge still has room")
	SSwatched.arm_pending(0)
	TEST_ASSERT((S.capacity in sensed_levels(S, "charge")), "a hybrid unit senses its capacity too")
	TEST_ASSERT((levels[1] in sensed_levels(S, "charge")), "and still the level the safety gate reads")
	S.set_stored_charge(S.capacity)
	TEST_ASSERT(!S.hybrid_has_room(null), "a full unit has no room")

// The emitter's beam reads its network's availability through the power grid's tracked avail (power_avail() -> /datum/power_grid): a Rust-polled
// value DM holds as state, so no world-watch channel is needed; the draw re-evaluates when the grid's avail changes.

/// The icon states of the overlays an atom shows now.
/proc/dq_overlay_states(atom/A)
	. = list()
	for(var/mutable_appearance/entry as anything in A.overlays)
		. += entry.icon_state

/datum/unit_test/dq_emitter_beam_follows_the_grids_avail

/datum/unit_test/dq_emitter_beam_follows_the_grids_avail/Run()
	var/obj/machinery/power/emitter/E = allocate(/obj/machinery/power/emitter, test_floor())
	var/grid_id = -4711
	power_test_join(grid_id, E)
	var/datum/power_grid/grid = power_grid(grid_id)
	TEST_ASSERT_NOTNULL(grid, "the detached test grid exists")
	set_var(E, nameof(E.powered), TRUE)
	set_var(E, nameof(E.active), TRUE)
	grid.set_avail(0)
	state_changed(E)
	refresh_flush()
	TEST_ASSERT(!E.beam_shown(), "no availability, no beam")
	var/before_states = dq_overlay_states(E)
	grid.set_avail(5000)
	refresh_flush()
	TEST_ASSERT(E.beam_shown(), "a live network shows the beam")
	TEST_ASSERT(("emitter-beam" in dq_overlay_states(E)) && !("emitter-beam" in before_states), "the grid's avail changing redrew the emitter with its beam (overlays [json_encode(before_states)] -> [json_encode(dq_overlay_states(E))])")
	power_test_drop_grid(grid_id)

/// The old rule refused above 1%, not at it: a strict band read keeps exactly 1% modifiable.
/datum/unit_test/dq_watched_charge_refusal_is_strict_at_one_percent

/datum/unit_test/dq_watched_charge_refusal_is_strict_at_one_percent/Run()
	var/obj/machinery/power/smes/buildable/hybrid/S = allocate(/obj/machinery/power/smes/buildable/hybrid, test_floor())
	TEST_ASSERT_NOTNULL(S.vg_entity, "the SMES has no Rust entity")
	set_var(S, nameof(S.recharge_rate), 0)
	set_var(S, nameof(S.input_attempt), FALSE)
	set_var(S, nameof(S.output_attempt), FALSE)
	set_var(S, nameof(S.safeties_enabled), TRUE)
	S.set_capacity(1000000)
	S.push_to_rust()
	S.set_stored_charge(S.capacity / 100)
	dq_test_ticks(5)
	TEST_ASSERT_EQUAL(S.stored_charge(), S.capacity / 100, "the charge sits exactly on 1%")
	TEST_ASSERT_NULL(S.modify_refusal(null), "exactly 1% is not above 1%: the unit may be modified")
	S.set_stored_charge(S.capacity / 100 + 100)
	dq_test_ticks(5)
	TEST_ASSERT_EQUAL(S.modify_refusal(null), /datum/msg/smes/safety_circuit, "above 1% refuses")
	TEST_ASSERT_EQUAL(watched_band(5, list(5), TRUE), 0, "a strict band leaves a value on its level below it")
	TEST_ASSERT_EQUAL(watched_band(5, list(5)), 1, "a plain band puts a value on its level above it")
