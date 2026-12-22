// A machine's dark look follows its has_power through every way power comes and goes: made dark, made lit, the area's channels flipping with the
// machine read (a draw, a check of operable) between the flip and the drain. The full map's look audit caught survival-pod windoors, floor tubes and
// other shuttle machines still drawn dark while powered (REFRESH DRIFT, part:dark).

/datum/unit_test/power_arrival_redraws_dark_machines

/datum/unit_test/power_arrival_redraws_dark_machines/Run()
	var/obj/machinery/power/apc/apc = power_test_apc()
	TEST_ASSERT_NOTNULL(apc, "the test map has no working APC")
	if(!apc)
		return
	test_driver_begin()
	var/turf/T = get_turf(apc)
	var/area/A = apc.area
	var/list/machines = list()
	for(var/powered_at_make in list(FALSE, TRUE))
		A.set_channels(powered_at_make, powered_at_make, powered_at_make)
		test_drain()
		// One pair made at run time, one as the map load makes them (mapload, initial evaluation silent until the frame closes).
		machines += allocate(/obj/machinery/door/window/survival_pod, T)
		machines += allocate(/obj/machinery/light/floortube, T)
		SSatoms.set_tracked_initalized(INITIALIZATION_INSSATOMS, "power_arrival_redraws_dark_machines")
		var/obj/machinery/door/window/survival_pod/loaded_door = new(T)
		var/obj/machinery/light/floortube/loaded_tube = new(T)
		SSatoms.clear_tracked_initalize("power_arrival_redraws_dark_machines")
		own(loaded_door)
		own(loaded_tube)
		SSatoms.InitializeAtoms(list(loaded_door, loaded_tube))
		machines += loaded_door
		machines += loaded_tube
		test_drain()
		refresh_flush()
		power_arrival_check(machines, "made [powered_at_make ? "powered" : "unpowered"]")
	// The channels flip with the machines read before the drain (a draw or an operable() check between the write and the settle), then without.
	for(var/read_between in list(TRUE, FALSE))
		for(var/on in list(FALSE, TRUE, FALSE, TRUE))
			A.set_channels(on, on, on)
			if(read_between)
				for(var/obj/machinery/M as anything in machines)
					M.power_lost()
			test_drain()
			refresh_flush()
			test_time(1 SECOND)
			power_arrival_check(machines, "channels [on ? "on" : "off"][read_between ? ", read before the drain" : ""]")
	// The boot of a shuttle whose APC supplies late (Southern Cross's Ursula and Needle): its after_init darkens the area, the area's own after_init
	// runs every machine's power_change() by hand (they act on the loss and draw dark), and the APC's first report powers the area again, all
	// before the on_change hooks drain. The hooks then see has_power as it was and the machines must still act on the return.
	A.set_channels(TRUE, TRUE, TRUE)
	test_drain()
	refresh_flush()
	A.set_channels(FALSE, FALSE, FALSE)
	stat_drain_marked(LANE_SIMULATION)
	A.power_change()
	refresh_flush()
	for(var/obj/machinery/M as anything in machines)
		TEST_ASSERT(M.power_lost(), "[M.type] acted on the loss by hand")
	A.set_channels(TRUE, TRUE, TRUE)
	stat_drain_marked(LANE_SIMULATION)
	test_drain()
	refresh_flush()
	test_time(1 SECOND)
	power_arrival_check(machines, "power lost and back before the hooks drained, the loss acted on by hand")
	apc.apply_area_power()
	test_drain()
	test_driver_end()

/datum/unit_test/power_arrival_redraws_dark_machines/proc/power_arrival_check(list/machines /*: list(/obj/machinery) */, phase as text) as null
	for(var/obj/machinery/M as anything in machines)
		var/dark = M.power_lost()
		TEST_ASSERT_EQUAL(M.power_seen, !dark, "[phase]: [M.type]'s power_seen follows its has_power")
		TEST_ASSERT_EQUAL(M.rx?.look_key, refresh_look(M, apply = FALSE), "[phase]: [M.type] is drawn as it is (has_power [!dark])")
