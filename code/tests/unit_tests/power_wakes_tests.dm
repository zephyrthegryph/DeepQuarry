// Power reaches machines through the framework (doc/rewrite/final_api.html sections 5, 7, 10): an area channel is tracked state, a machine's
// has_power reads it (generated deps), its on_change hook acts on the flip, its draw follows the stat, and work gated on operable parks while
// unpowered instead of polling. The APC itself is never polled: Rust reports it when what it shows crosses a band (ApcEvent::Report).

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/// A machine whose periodic work is a capability every() gated on STAT_OPERABLE (started_work()), counting its steps.
/obj/machinery/fixture_power_wake_probe
	use_power = USE_POWER_IDLE
	var/steps = 0

CAPABILITIES(/obj/machinery/fixture_power_wake_probe)
	configure(uses_power(idle = 5, channel = EQUIP))
	powered() // goes dark unpowered: its look follows has_power
	started_work(step = PROC_REF(probe_step), interval = 1 SECOND, starts = TRUE)

/obj/machinery/fixture_power_wake_probe/proc/probe_step(datum/act/timer/A) as null
	steps++

/// The probe's started_work activation.
/proc/power_wake_activation(obj/machinery/fixture_power_wake_probe/probe) as /datum/activation
	return cap_activation(probe, CAP_STARTED_WORK, null)

/// A machine drawing on the lighting channel.
/obj/machinery/fixture_power_wake_light_probe
	use_power = USE_POWER_IDLE

CAPABILITIES(/obj/machinery/fixture_power_wake_light_probe)
	configure(uses_power(idle = 5, channel = LIGHT))

/// A machine's has_power depends on its own channel alone: one channel's flip re-evaluates (and flips) the machines drawing on it, and leaves the
/// machines on the other channels unread and unflipped.
/datum/unit_test/power_change_is_per_channel

/datum/unit_test/power_change_is_per_channel/Run()
	var/obj/machinery/power/apc/apc = power_test_apc()
	TEST_ASSERT_NOTNULL(apc, "the test map has no working APC")
	if(!apc)
		return
	test_driver_begin()
	var/turf/T = get_turf(apc)
	var/area/A = apc.area
	var/list/equip_probes = list()
	for(var/i in 1 to 8)
		equip_probes += allocate(/obj/machinery/fixture_power_wake_probe, T)
	var/obj/machinery/fixture_power_wake_light_probe/lamp = allocate(/obj/machinery/fixture_power_wake_light_probe, T)
	A.set_channels(TRUE, TRUE, TRUE)
	test_drain()
	for(var/obj/machinery/M as anything in equip_probes + lamp)
		TEST_ASSERT(stat_value(M, STAT_HAS_POWER), "[M.type] is powered before the cut")
	var/computes = GLOB.stat_read_computes
	A.set_channels(TRUE, FALSE, TRUE) // only the lighting channel goes dark
	test_drain()
	TEST_ASSERT(!stat_value(lamp, STAT_HAS_POWER), "the machine on the lighting channel went dark")
	for(var/obj/machinery/M as anything in equip_probes)
		TEST_ASSERT(stat_value(M, STAT_HAS_POWER), "a machine on the equipment channel kept its power when only lighting went dark")
	var/composed = GLOB.stat_read_computes - computes
	TEST_ASSERT(composed < length(equip_probes), "the lighting flip recomposed [composed] has_power readings: the 8 equipment machines were not re-evaluated")
	A.set_channels(TRUE, TRUE, FALSE) // lighting back, environment dark: nothing here draws on it
	test_drain()
	TEST_ASSERT(stat_value(lamp, STAT_HAS_POWER), "lighting is back")
	for(var/obj/machinery/M as anything in equip_probes)
		TEST_ASSERT(stat_value(M, STAT_HAS_POWER), "an environment cut does not darken an equipment machine")
	A.set_channels(FALSE, TRUE, TRUE)
	test_drain()
	for(var/obj/machinery/M as anything in equip_probes)
		TEST_ASSERT(!stat_value(M, STAT_HAS_POWER), "an equipment cut darkens the equipment machines")
	TEST_ASSERT(stat_value(lamp, STAT_HAS_POWER), "and leaves the lighting machine lit")
	A.set_channels(TRUE, TRUE, TRUE)
	apc.apply_area_power()
	test_drain()
	test_driver_end()

/// The machines of one area, cut off and restored through the area's channels: each one's has_power and operable flip within one drain,
/// its look changes, and the probe's gated work parks (no step, no timer) while unpowered and runs again once power is back.
/datum/unit_test/power_wakes_cut_and_restore

/datum/unit_test/power_wakes_cut_and_restore/Run()
	var/obj/machinery/power/apc/apc = power_test_apc()
	TEST_ASSERT_NOTNULL(apc, "the test map has no working APC")
	if(!apc)
		return
	test_driver_begin()
	var/turf/T = get_turf(apc)
	var/area/A = apc.area
	var/obj/machinery/door/airlock/door = allocate(/obj/machinery/door/airlock, T)
	var/obj/machinery/alarm/alarm = allocate(/obj/machinery/alarm, T)
	var/obj/machinery/atmospherics/unary/vent_pump/vent = allocate(/obj/machinery/atmospherics/unary/vent_pump, T)
	var/obj/machinery/fixture_power_wake_probe/probe = allocate(/obj/machinery/fixture_power_wake_probe, T)
	var/list/machines = list(door, alarm, vent, probe)
	A.set_channels(TRUE, TRUE, TRUE)
	test_drain()
	refresh_flush()
	test_time(3 SECONDS)
	for(var/obj/machinery/M as anything in machines)
		TEST_ASSERT(stat_value(M, STAT_HAS_POWER) && M.operable(), "[M.type] is powered and operable before the cut: [power_door_state(door)]")
	TEST_ASSERT(probe.steps > 0, "the probe's gated work runs while powered")
	var/list/looks = list()
	for(var/obj/machinery/M as anything in machines)
		looks[M] = M.rx?.look_key

	// The cut: one write of the area's channels; nothing walks the area.
	A.set_channels(FALSE, FALSE, FALSE)
	test_drain()
	for(var/obj/machinery/M as anything in machines)
		TEST_ASSERT(!stat_value(M, STAT_HAS_POWER), "[M.type]'s has_power flipped within one drain of the cut")
		TEST_ASSERT(!M.operable(), "[M.type] is not operable unpowered")
		TEST_ASSERT(M.power_lost(), "[M.type] acted on the flip (power_change() through its on_change hook)")
	refresh_flush()
	TEST_ASSERT(probe.rx?.look_key != looks[probe], "the probe redrew dark")
	TEST_ASSERT(alarm.rx?.look_key != looks[alarm], "the air alarm redrew dark")
	var/alarm_dark = alarm.rx?.look_key
	var/parks_before = GLOB.every_activation_parks.n
	test_time(2 SECONDS) // the probe's next interval comes due once, finds its gate false and parks
	var/datum/activation/work = power_wake_activation(probe)
	TEST_ASSERT(length(work?.every_parked), "the probe's gated work parked behind its false gate")
	TEST_ASSERT(GLOB.every_activation_parks.n > parks_before, "the park was counted")
	var/steps_unpowered = probe.steps
	var/parks_unpowered = GLOB.every_activation_parks.n
	var/runs_unpowered = GLOB.every_activation_runs.n
	test_time(20 SECONDS)
	TEST_ASSERT_EQUAL(probe.steps, steps_unpowered, "no step while unpowered")
	TEST_ASSERT_EQUAL(GLOB.every_activation_parks.n, parks_unpowered, "a parked every() holds no timer: it is not re-checked while unpowered")
	TEST_NOTICE(src, "activation every() runs on the whole map over 20 unpowered seconds: [GLOB.every_activation_runs.n - runs_unpowered]")

	// Restore: the reverse, and the parked work wakes by itself.
	A.set_channels(TRUE, TRUE, TRUE)
	test_drain()
	for(var/obj/machinery/M as anything in machines)
		TEST_ASSERT(stat_value(M, STAT_HAS_POWER) && M.operable(), "[M.type] is powered and operable again within one drain of the restore")
		TEST_ASSERT(!M.power_lost(), "[M.type] acted on the restore")
	TEST_ASSERT(!length(work?.every_parked), "the probe's work woke on the restore")
	refresh_flush()
	TEST_ASSERT_EQUAL(probe.rx?.look_key, looks[probe], "the probe redrew lit")
	// Not the look it had: while it was dark the area's mapped alarm took over as main, and keeps it.
	TEST_ASSERT(alarm.rx?.look_key != alarm_dark, "the air alarm redrew lit")
	test_time(3 SECONDS)
	TEST_ASSERT(probe.steps > steps_unpowered, "the probe's work runs again")
	apc.apply_area_power()
	test_drain()
	test_driver_end()

/// The APC is not polled: Rust's ApcTick reports a channel change (a manual override written straight into Rust here), the frame's outbox
/// delivers it, the area's channel follows and the machine on it flips. A settled APC is reported nothing.
/// Steps an APC under its charge ceiling must see surplus before its charging lamp comes on (the chargecount threshold in laws.rs), and how many steps the test gives the lamp to settle.
#define APC_CHARGE_START_STEPS 10
#define APC_CHARGE_SETTLE_STEPS 60

/datum/unit_test/power_wakes_apc_report

/datum/unit_test/power_wakes_apc_report/Run()
	var/obj/machinery/power/apc/apc = power_test_apc()
	TEST_ASSERT_NOTNULL(apc, "the test map has no working APC")
	if(!apc)
		return
	TEST_ASSERT(apc.vg_entity, "the APC is bound to the power domain")
	var/obj/machinery/door/airlock/door = allocate(/obj/machinery/door/airlock, get_turf(apc))
	for(var/i in 1 to 3)
		power_test_step()
	test_drain()
	TEST_ASSERT(apc.area.power_environ, "the APC powers its area's environment channel: [power_door_state(door)]; rust channels [apc.get_channels(0)]/[apc.get_channels(1)]/[apc.get_channels(2)] reported [apc.get_reported()] heard [apc.power_event_count]")
	TEST_ASSERT(!door.power_lost(), "the airlock has power")

	// Settled: Rust reports nothing, whatever steps run. An APC under its charge ceiling starts charging only after APC_CHARGE_START_STEPS steps of surplus (its
	// chargecount, verdigris/domains/power/src/laws.rs), so where in that count the world happens to be when this test begins moves with how many steps ran
	// before it (the boot, the tests ahead): step until the lamp has held for longer than the count, then the quiet is the APC's, not luck.
	var/held = 0
	var/last_charging = apc.charging
	for(var/i in 1 to APC_CHARGE_SETTLE_STEPS)
		power_test_step()
		held = (apc.charging == last_charging) ? held + 1 : 0
		last_charging = apc.charging
		if(held > APC_CHARGE_START_STEPS)
			break
	test_drain()
	TEST_ASSERT(held > APC_CHARGE_START_STEPS, "the APC's charging lamp settled within [APC_CHARGE_SETTLE_STEPS] steps (held [held], lamp [apc.charging])")
	var/heard = apc.power_event_count
	var/charge = apc.get_charge()
	var/charging_before = apc.charging
	var/status_before = apc.main_status
	for(var/i in 1 to 5)
		power_test_step()
	if(round(apc.get_charge() * 100 / max(apc.cell.maxcharge, 1)) == round(charge * 100 / max(apc.cell.maxcharge, 1)))
		TEST_ASSERT_EQUAL(apc.power_event_count, heard, "a settled APC is reported nothing (charge [charge] -> [apc.get_charge()] of [apc.cell.maxcharge], charging [charging_before] -> [apc.charging], external status [status_before] -> [apc.main_status], channels [apc.equipment]/[apc.lighting]/[apc.environ], alarm [apc.power_alarm_raised])")

	// Rust turns the environment channel off: the report brings it to DM and the airlock goes dark.
	native_write(apc, NATIVE_APC_CHANNELS, POWERCHAN_OFF, POWER_CHANNEL_ENVIRON)
	power_test_step()
	test_drain()
	TEST_ASSERT_EQUAL(apc.environ, POWERCHAN_OFF, "the report set the APC's environment channel")
	TEST_ASSERT(!apc.area.power_environ, "the area's environment channel followed the report")
	TEST_ASSERT(door.power_lost(), "the airlock lost power from the report: [power_door_state(door)]")

	// And back.
	native_write(apc, NATIVE_APC_CHANNELS, POWERCHAN_ON_AUTO, POWER_CHANNEL_ENVIRON)
	power_test_step()
	test_drain()
	TEST_ASSERT(apc.area.power_environ, "the environment channel is back")
	TEST_ASSERT(!door.power_lost(), "the airlock has power again: [power_door_state(door)]")

#endif
