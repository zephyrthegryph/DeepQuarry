/// Actual bolt-wire cutting drops bolts; mending repairs the conductor without raising bolts, and only a subsequent intact powered pulse raises them.
/datum/unit_test/engine/interim_airlock_bolt_wire_recovery
	parent_type = /datum/unit_test/p2_door

/datum/unit_test/engine/interim_airlock_bolt_wire_recovery/run_gate()
	var/turf/T = tile(2, 2)
	var/obj/machinery/door/airlock/door = allocate(/obj/machinery/door/airlock, T)
	p2_door_set_power(door, TRUE)
	door.set_autoclose(FALSE)
	var/datum/wires_test_adapter/wires = wires_test(door)
	TEST_ASSERT(istype(wires), "the actual airlock creates its real wires datum")
	TEST_ASSERT(door.power_systems_on() && door.density && !door.operating, "the actual airlock starts powered, closed and idle")
	TEST_ASSERT(!is_bolted(door) && !wires.is_cut(WIRE_DOOR_BOLTS), "the actual bolt mechanism starts raised with an intact conductor")
	var/timers_before = time_scheduler().timer_count(door)
	wires.cut(WIRE_DOOR_BOLTS, null)
	TEST_ASSERT(wires.is_cut(WIRE_DOOR_BOLTS) && wire_is_cut(door, WIRE_DOOR_BOLTS), "the actual interactive wire API cuts the bolt conductor")
	TEST_ASSERT(is_bolted(door), "actual cutting drops the airlock bolts")
	TEST_ASSERT(!set_bolted(door, FALSE), "actual ordinary bolt raising refuses the cut conductor despite available power")
	wires.pulse(WIRE_DOOR_BOLTS, null)
	TEST_ASSERT(is_bolted(door), "the actual wire API refuses to pulse a cut bolt conductor")
	TEST_ASSERT(!door.open(TRUE), "actual forced opening cannot bypass the dropped bolts")
	TEST_ASSERT(door.density && !door.operating, "actual cut-wire refusals leave the passage closed and idle")
	TEST_ASSERT_EQUAL(time_scheduler().timer_count(door), timers_before, "actual cut-wire refusals schedule no motion")
	wires.cut(WIRE_DOOR_BOLTS, null)
	TEST_ASSERT(!wires.is_cut(WIRE_DOOR_BOLTS) && !wire_is_cut(door, WIRE_DOOR_BOLTS), "the actual interactive wire API mends the bolt conductor")
	TEST_ASSERT(is_bolted(door), "actual mending leaves the previously dropped bolts in place")
	TEST_ASSERT(!door.open(TRUE), "actual forced opening still refuses the bolts after conductor repair")
	TEST_ASSERT(door.density && !door.operating, "actual mending alone leaves the passage closed and idle")
	wires.pulse(WIRE_DOOR_BOLTS, null)
	TEST_ASSERT(!is_bolted(door), "actual intact powered pulse raises the repaired bolt mechanism")
	TEST_ASSERT(!wire_is_cut(door, WIRE_DOOR_BOLTS) && door.power_systems_on(), "actual bolt recovery preserves the repaired conductor and available power")
	door.open()
	TEST_ASSERT(door.density && door.operating, "actual ordinary opening begins only after the bolt recovery")
	test_time(2 SECONDS)
	TEST_ASSERT(!door.density && !door.opacity && !door.operating, "actual opening timers finish with a passable idle airlock after bolt recovery")

/// The wire window has a separate host record. A remote switch or breaker
/// recovery must update it even when the viewer pressed no button.
/datum/unit_test/engine/airlock_wire_display
	parent_type = /datum/unit_test/p2_door

/datum/unit_test/engine/airlock_wire_display/run_gate()
	var/turf/T = tile(2, 2)
	var/obj/machinery/door/airlock/door = allocate(/obj/machinery/door/airlock, T)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, tile(2, 1))
	p2_door_set_power(door, TRUE)
	var/datum/cap_data/wires/W = wiring_of(door)
	var/datum/tgui/ui_counter/ui = new(user, W, "WiresAirlock")
	ui.status_watch()
	ui_frame()
	var/before = ui.data_sends
	W.cut_wire(WIRE_DOOR_BOLTS)
	ui_frame()
	TEST_ASSERT_EQUAL(ui.data_sends, before + 1, "bolt cut updates the separate wire viewer once")
	TEST_ASSERT_EQUAL(door.icon_state, "door_locked", "cut drives the closed door bolt sprite")
	var/list/data = W.tgui_data(user)
	var/list/rows = data["wires"]
	var/color = W.color_of(WIRE_DOOR_BOLTS)
	var/shows_cut = FALSE
	for(var/list/row in rows)
		if(row["color"] == color)
			shows_cut = row["cut"]
	TEST_ASSERT(shows_cut, "the cut row follows the actual conductor")
	TEST_ASSERT("The door bolts have fallen!" in data["status"], "status lamps reflect the same snapshot")
	door.set_lights(FALSE)
	ui_frame()
	TEST_ASSERT_EQUAL(ui.data_sends, before + 2, "remote lamp toggle updates the wire viewer")
	TEST_ASSERT_EQUAL(door.icon_state, "door_closed", "remote lamp toggle also clears the lock sprite")
	ui.status_unwatch()
	door.set_lights(TRUE)
	ui_frame()
	TEST_ASSERT_EQUAL(ui.data_sends, before + 2, "a released viewer has no subscriptions")
	qdel(ui)

/datum/unit_test/engine/shuttle_onboard_electricity/Run()
	var/area/shuttle/cabin = new
	var/turf/T = test_floor()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/door/airlock/door = allocate(/obj/machinery/door/airlock, T)
	TEST_ASSERT(!cabin.get_apc() && cabin.powered(EQUIP), "the vessel has automatic service and no APC")
	TEST_ASSERT(electrocute_mob(user, cabin, door, 0.7) > 0, "a live onboard supply reaches the body through the normal damage path")
	// The successful shock leaves transient sparks on the fixture's floor.
	for(var/obj/effect/effect/sparks/S in range(2, T))
		own(S)
	set_var(cabin, nameof(cabin.requires_power), TRUE)
	TEST_ASSERT_EQUAL(electrocute_mob(user, cabin, door, 0.7), 0, "a vessel requiring its own APC does not get free power")
	qdel(cabin)
