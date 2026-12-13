// Docking end to end, the way a player does it, on the map's own shuttles, ports, airlocks and controllers (no fixture
// controllers, no direct initiate_docking() calls): a pilot presses "move" on a mapped ferry console and the shuttle flies,
// arrives and docks at the far port, then flies back and docks at home; a passenger boards the arrivals shuttle and it
// brings them to the station and docks there. Run on Southern Cross with --full-map; on the test map it drives whatever
// ferries that map has.

/// Time a flight may take, warmup and docking included, before the test gives up on it. The test waits on the wall clock: the
/// injected test clock (test_driver_begin()) never runs the live items the map's controllers and shuttles armed at boot, so under
/// it nothing mapped would ever step (doc/testing.md "The kernel clock").
#define DOCK_E2E_FLIGHT_LIMIT (150 SECONDS)

/// The text state of a docking port and its airlocks' cycles, for a failure message.
/proc/dock_e2e_describe(datum/docking_port/D)
	if(!D)
		return "no controller"
	. = "[D.id_tag]: [D.get_docking_status()] mode [D.control_mode] peer [D.peer?.id_tag || "none"] ready [D.ready_reported]"
	var/obj/machinery/embedded_controller/C = D.console
	if(C)
		. += " step [C.processing_shown ? "on" : "off"] work [work_started(C) ? "started" : "stopped"] operable [C.operable()] area [get_area(C)] at [C.x],[C.y],[C.z]"
	. += " | [docking_diagnostics(D)]"

/// The mapped airlock consoles a docking port docks, found by the map's tags (not through the port's relations): the port's own console
/// when it is an airlock, or the consoles whose master_tag names it.
/proc/dock_e2e_airlocks(datum/docking_port/D)
	. = list()
	if(istype(D.console, /obj/machinery/embedded_controller/radio/airlock))
		. += D.console
	for(var/obj/machinery/embedded_controller/radio/airlock/docking_port_multi/C in world)
		if(C.master_tag && C.master_tag == D.id_tag)
			. += C

/// The mapped doors a docking port opens when it docks (an airlock port's two doors, a simple port's hatch), found by tag.
/proc/dock_e2e_doors(datum/docking_port/D)
	. = list()
	var/list/tags = list()
	for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in dock_e2e_airlocks(D))
		tags += C.tag_interior_door
		tags += C.tag_exterior_door
	if(istype(D.console, /obj/machinery/embedded_controller/radio/simple_docking_controller))
		var/obj/machinery/embedded_controller/radio/simple_docking_controller/S = D.console
		tags += S.tag_door
	for(var/obj/machinery/door/airlock/door in world)
		if(door.id_tag && (door.id_tag in tags))
			. += door

/datum/unit_test/docking_end_to_end
	abstract_type = /datum/unit_test/docking_end_to_end
	timeout = 300 // real flights and airlock cycles, a few minutes of world time
	/// The pilot or passenger.
	var/mob/living/carbon/human/actor
	/// area -> list(atmosalm, firedoors_closed) when the test began: the station's own air alarms trip on drift while minutes of world time pass.
	var/list/area_alarms

/datum/unit_test/docking_end_to_end/Run()
	// The whole station runs for minutes while the shuttles fly: put back what moves on its own meanwhile (floors, alarms, the latency flag).
	// The ambient snapshot is taken now, before any time passes: taken lazily at the first declared turf (mid-flight), it recorded an alarm
	// the drifting server room had already raised and put that back.
	capture_ambient()
	// Minutes of live world time: the station's air alarms run elections meanwhile; the counter is put back at teardown.
	set_global("air_election_runs", GLOB.air_election_runs)
	if(baseline?["solids"])
		defer_cleanup(null, GLOBAL_PROC_REF(unit_test_solid_restore), baseline["solids"])
	area_alarms = list()
	for(var/area/A in world)
		area_alarms[A] = list(A.atmosalm, A.firedoors_closed)
	defer_cleanup(src, PROC_REF(put_alarms_back))
	run_flow()

/datum/unit_test/docking_end_to_end/proc/put_alarms_back()
	for(var/area/A as anything in area_alarms)
		var/list/was = area_alarms[A]
		A.set_atmosalm(was[1])
		A.set_firedoors_closed(was[2])

/// The air the flight to `destination` moves: the shuttle's own turfs and the ones it lands on, put back when the test ends.
/datum/unit_test/docking_end_to_end/proc/declare_flight_air(datum/shuttle/S, obj/effect/shuttle_landmark/destination)
	for(var/area/A in S.shuttle_area)
		var/list/moved = get_turf_translation(S.interior_origin(), get_turf(destination), A.contents)
		for(var/turf/T as anything in moved)
			atmos_test_snapshot_air(T)
			atmos_test_snapshot_air(moved[T])

/// Lets `delay` of real time pass, the live kernel stepping everything meanwhile.
/datum/unit_test/docking_end_to_end/proc/wait_real(delay)
	sleep(delay)

/// A flight of the test takes seconds: the shuttle's warmup and transit times are its configuration, not its code path.
/datum/unit_test/docking_end_to_end/proc/hurry(datum/shuttle/autodock/S)
	S.set_warmup_time(0)
	S.set_move_time(5)

/datum/unit_test/docking_end_to_end/proc/run_flow()
	return

/// A person with an ID that opens every station and CentCom door, standing at `T`.
/datum/unit_test/docking_end_to_end/proc/make_actor(turf/T)
	// A mob created in place never enters its area; the walk-in that wakes a shuttle waiting for passengers (area/Entered) is a move from outside.
	var/turf/outside = locate(world.maxx, world.maxy, T.z)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, get_area(outside) == get_area(T) ? get_step(T, NORTH) : outside)
	H.forceMove(T)
	H.enable_godmode()
	var/obj/item/card/id/I = allocate(/obj/item/card/id, T)
	I.set_access(SSaccess.get_all_accesses() | SSaccess.get_all_centcom_access())
	H.equip_to_slot_or_del(allocate(/obj/item/clothing/under/color/grey, T), SLOT_ID_UNIFORM)
	H.equip_to_slot_or_del(I, SLOT_ID_ID)
	return H

/// Lets time pass until `S` has flown, arrived and finished docking at `destination` (or the limit passes). Returns the failure text, or null.
/datum/unit_test/docking_end_to_end/proc/await_docked(datum/shuttle/autodock/S, obj/effect/shuttle_landmark/destination)
	var/waited = 0
	var/resident = world.params[MERCHANT_GRID_PARAMETER] == "1"
	var/verify_approach = (resident || world.params[MERCHANT_FLIGHT_PARAMETER] == "1") && S.name == "Merchant" && S.current_location() != destination
	var/datum/shuttle/autodock/ferry/ferry = S
	var/scheduled = istype(ferry) && (ferry.approach_x || ferry.approach_y) && world.params[SHUTTLE_GRID_PARAMETER] == "1" && S.current_location() != destination
	var/through_route = (resident && verify_approach) || (scheduled && ferry.through_corridor)
	var/saw_departure = FALSE
	var/saw_motion = FALSE
	while(waited < DOCK_E2E_FLIGHT_LIMIT)
		var/sample_interval = through_route ? (0.5 SECONDS) : (2 SECONDS)
		wait_real(sample_interval)
		waited += sample_interval
		if(verify_approach || scheduled)
			var/flight = load_ext("rustydream", "flight")
			var/list/pose = call_ext(flight)("state", S)
			if(pose && (!resident || S.moving_status == SHUTTLE_INTRANSIT))
				if(S.moving_status != SHUTTLE_INTRANSIT || S.current_location() == destination || pose[10])
					return "[S.name] hull blocked or transferred before arrival"
				var/horizontal = !scheduled || ferry.approach_x
				var/obj/effect/shuttle_landmark/reference = scheduled && ferry.station_corridor ? ferry.landmark_station() : destination
				var/distance = scheduled ? abs(horizontal ? ferry.approach_x : ferry.approach_y) : MERCHANT_APPROACH_DISTANCE
				var/remaining = horizontal ? abs(text2num(pose[1]) + pose[4] - reference.x) : abs(text2num(pose[2]) + pose[5] - reference.y)
				if(pose[horizontal ? 7 : 8] && remaining > 0 && remaining < distance && text2num(pose[3]) == reference.z)
					saw_motion = TRUE
				if(through_route && pose[horizontal ? 7 : 8] && text2num(pose[3]) == S.current_location().z)
					var/travelled = horizontal ? abs(text2num(pose[1]) + pose[4] - S.current_location().x) : abs(text2num(pose[2]) + pose[5] - S.current_location().y)
					if(travelled > 0 && travelled < distance)
						saw_departure = TRUE
				if(resident && !scheduled)
					var/turf/hatch = get_step(S.interior_origin(), NORTH)
					if(get_step(hatch, NORTH))
						return "Resident hatch still exposes a berth in flight"
					var/obj/structure/cable/ender/berth/plug/plug = locate() in hatch
					if(!plug || plug.id)
						return "Shore power failed to release during departure"
			else if(S.current_location() == destination && through_route && !saw_departure)
				return "[S.name] left without a moving native hull at departure"
			else if(S.current_location() == destination && !saw_motion)
				return "[S.name] docked without a moving native hull"
		if(S.current_location() != destination || S.moving_status != SHUTTLE_IDLE || S.process_state != IDLE_STATE)
			continue
		if(S.shuttle_docking_controller?.docked() && S.active_docking_controller()?.docked())
			log_test("[S.name] docked at [destination.name] after [waited / (1 SECOND)] s")
			return null
	return "[S.name] at [S.current_location()?.name] (wanted [destination.name]), moving [S.moving_status], state [S.process_state] after [waited / (1 SECOND)] s; \
		shuttle side {[dock_e2e_describe(S.shuttle_docking_controller)]}; port side {[dock_e2e_describe(S.active_docking_controller())]}"

/// Both ports report docked and every door they opened is open (given the few seconds a door takes to swing).
/datum/unit_test/docking_end_to_end/proc/check_docked(datum/shuttle/autodock/S, where)
	var/list/ports = list(S.shuttle_docking_controller, S.active_docking_controller())
	var/list/doors = list()
	for(var/datum/docking_port/D in ports)
		TEST_ASSERT_EQUAL(D.get_docking_status(), "docked", "[S.name] at [where]: [D.id_tag] finished docking")
		var/list/own = dock_e2e_doors(D)
		TEST_ASSERT(length(own), "[S.name] at [where]: [D.id_tag] drives a mapped door")
		doors += own
	for(var/second in 1 to 10)
		var/closed = FALSE
		for(var/obj/machinery/door/airlock/door as anything in doors)
			if(door.density)
				closed = TRUE
		if(!closed)
			break
		wait_real(1 SECOND)
	for(var/obj/machinery/door/airlock/door as anything in doors)
		TEST_ASSERT(!door.density, "[S.name] at [where]: door [door.id_tag] opened once docked")

/// Save physical identities before the first launch. A round trip can otherwise hide a move away and back.
/datum/unit_test/docking_end_to_end/proc/resident_snapshot(datum/shuttle/S, turf/open/seat)
	if(world.params[SHUTTLE_GRID_PARAMETER] != "1" && !(S.name == "Merchant" && world.params[MERCHANT_GRID_PARAMETER] == "1"))
		return null
	var/list/cells = list()
	var/list/machines = list()
	for(var/area/A in S.shuttle_area)
		for(var/turf/T in contents_of(A))
			cells[T] = list(A, T.x, T.y, T.z, REF(T))
		for(var/obj/machinery/M in contents_of(A))
			machines[M] = M.loc
	TEST_ASSERT(seat in cells, "[S.name] passenger starts on the ship")
	TEST_ASSERT(length(machines), "[S.name] has mapped fixtures")
	return list("origin" = S.interior_origin(), "cells" = cells, "machines" = machines, "seat" = seat, "air" = seat.turf_air(), "calls" = GLOB.turf_move_calls)

/datum/unit_test/docking_end_to_end/proc/check_resident(datum/shuttle/S, list/before, aboard = TRUE)
	if(!before)
		return
	var/turf/open/seat = before["seat"]
	var/list/cells = before["cells"]
	var/list/machines = before["machines"]
	TEST_ASSERT_EQUAL(GLOB.turf_move_calls, before["calls"], "[S.name] made no bulk turf changes")
	TEST_ASSERT_EQUAL(S.interior_origin(), before["origin"], "[S.name] retained its physical origin")
	if(aboard)
		TEST_ASSERT_EQUAL(actor.loc, seat, "[S.name] kept the same passenger on the same turf")
	TEST_ASSERT_EQUAL(seat.turf_air(), before["air"], "[S.name] retained its air handle")
	for(var/turf/T as anything in cells)
		var/list/saved = cells[T]
		TEST_ASSERT_EQUAL(locate(saved[2], saved[3], saved[4]), T, "[S.name] replaced a backing turf")
		TEST_ASSERT_EQUAL(REF(T), saved[5], "[S.name] changed a backing turf ID")
		TEST_ASSERT_EQUAL(get_area(T), saved[1], "[S.name] reassigned a backing turf")
	for(var/obj/machinery/M as anything in machines)
		TEST_ASSERT_EQUAL(M.loc, machines[M], "[S.name] moved a fixture")
	log_test("[S.name] verified [length(cells)] backing turfs, [length(machines)] machines, seat [REF(seat)], passenger [REF(actor)], bulk changes [GLOB.turf_move_calls - before["calls"]]")

// ---- A pilot flies a mapped ferry from its console, there and back (one ferry per test: each is minutes of live world time) ----

/datum/unit_test/docking_end_to_end/ferry_console
	abstract_type = /datum/unit_test/docking_end_to_end/ferry_console
	/// The shuttle's name; a map without it has nothing to fly.
	var/ferry_name

/// A simple hatch at both ends.
/datum/unit_test/docking_end_to_end/ferry_console/merchant
	ferry_name = "Merchant"

/// An airlock docking port at the station end.
/datum/unit_test/docking_end_to_end/ferry_console/administration
	ferry_name = "Administration"

/datum/unit_test/docking_end_to_end/ferry_console/centcom
	ferry_name = "Centcom"

/// The ferries a player can fly from a mapped console, with a docking port at both ends.
/datum/unit_test/docking_end_to_end/ferry_console/proc/console_ferries()
	. = list()
	for(var/obj/machinery/computer/shuttle_control/console in world)
		if(istype(console, /obj/machinery/computer/shuttle_control/web) || console.skip_act)
			continue
		var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()[console.shuttle_tag]
		if(!istype(F) || F.always_process || istype(F, /datum/shuttle/autodock/ferry/escape_pod) || istype(F, /datum/shuttle/autodock/ferry/emergency) || istype(F, /datum/shuttle/autodock/ferry/supply))
			continue
		if(!F.shuttle_docking_controller || !F.landmark_station()?.docking_controller() || !F.landmark_offsite()?.docking_controller())
			continue
		// A tag can also name a remote dispatch desk. A pilot riding the ferry must use its onboard helm.
		if((world.params[SHUTTLE_GRID_PARAMETER] == "1" || (F.name == "Merchant" && world.params[MERCHANT_GRID_PARAMETER] == "1")) && !(get_area(console) in F.shuttle_area))
			continue
		// Exercise the vestibule helm on Merchant, even when the private
		// bridge console was created first.
		if(!(F in .) || (F.name == "Merchant" && (ACCESS_PILOT in console.req_one_access)))
			.[F] = console

/datum/unit_test/docking_end_to_end/ferry_console/run_flow()
	var/list/ferries = console_ferries()
	log_test("[length(ferries)] ferries can be flown from their consoles: [english_list(ferries)]")
	var/datum/shuttle/autodock/ferry/wanted = shuttles_shuttles()[ferry_name]
	if(!wanted)
		log_test("this map has no [ferry_name] shuttle")
		return
	TEST_ASSERT(wanted in ferries, "[ferry_name] has a console and a docking port at both ends")
	for(var/datum/shuttle/autodock/ferry/F as anything in list(wanted))
		var/obj/machinery/computer/shuttle_control/console = ferries[F]
		actor = make_actor(get_turf(console))
		hurry(F)
		var/start_failure = await_docked(F, F.current_location()) // roundstart docking may still be cycling
		TEST_ASSERT(!start_failure, "[F.name] at its start: [start_failure]")
		if(start_failure)
			return
		// Leg 1 launches the moment the start port reports docked, while its doors may still be swinging open: a quick pilot.
		// hc_ui exercises buttons directly. Also check the actual hand entry
		// so a console whose window can never open does not pass this test.
		if(F.name == "Merchant" && world.params[MERCHANT_GRID_PARAMETER] == "1")
			TEST_ASSERT(ACCESS_PILOT in console.req_one_access, "The vestibule helm accepts station pilots")
			var/obj/item/card/id/pilot_badge = locate(/obj/item/card/id) in actor
			TEST_ASSERT_NOTNULL(pilot_badge, "Pilot has a badge")
			pilot_badge.set_access(list())
			TEST_ASSERT(!console.allowed(actor), "Uncredentialled pilots cannot use the helm")
			pilot_badge.set_access(SSaccess.get_all_station_access().Copy())
			TEST_ASSERT(console.allowed(actor), "Captain station access suffices without private Trader credentials")
		var/list/open_row
		for(var/list/row as anything in op_menu(actor, console, null))
			if(row["key"] == "ui_open")
				open_row = row
		TEST_ASSERT(open_row?["enabled"], "[F.name] has an enabled open-controls action")
		var/merchant_grid = world.params[MERCHANT_GRID_PARAMETER] == "1" && F.name == "Merchant"
		var/turf/open/cabin = get_turf(console)
		var/list/resident = resident_snapshot(F, cabin)
		var/obj/item/card/id/passenger_id
		if(resident)
			if(F.name == "Merchant")
				TEST_ASSERT_EQUAL(length(resident["cells"]), 548, "Merchant grid footprint")
			TEST_ASSERT(console in resident["machines"], "The helm is onboard")
			passenger_id = locate(/obj/item/card/id) in actor
			TEST_ASSERT(passenger_id, "Actor has a carried ID")
		var/legs = merchant_grid ? 4 : 2
		for(var/leg in 1 to legs)
			var/obj/effect/shuttle_landmark/destination = F.next_location()
			declare_flight_air(F, destination)
			var/datum/op_result/pressed = hc_ui(actor, console, "move")
			log_test("[F.name] leg [leg]: move pressed ([pressed?.outcome]), launching to [destination?.name]")
			var/failure = await_docked(F, destination)
			TEST_ASSERT(!failure, "[F.name] leg [leg]: [failure]")
			if(failure)
				return
			check_docked(F, destination.name)
			if(resident)
				check_resident(F, resident)
				TEST_ASSERT_EQUAL(console.loc, cabin, "Console kept the same backing turf")
				TEST_ASSERT_EQUAL(passenger_id.loc, actor, "Passenger retained the same ID")
				TEST_ASSERT(console.operable(), "Helm retained power")
			if(merchant_grid)
				var/turf/hatch = get_step(F.interior_origin(), NORTH)
				var/turf/port = locate(destination.x, destination.y + 2, destination.z)
				TEST_ASSERT_EQUAL(get_step(hatch, NORTH), port, "Ship hatch leads to this berth")
				TEST_ASSERT_EQUAL(get_step(port, SOUTH), hatch, "Berth leads to ship hatch")
				if(port.blocks_air)
					TEST_ASSERT(!(port in vg_atmos_adjacent_turfs(hatch)), "Fixed Trade Station flooring remains sealed")
				else
					TEST_ASSERT(port in vg_atmos_adjacent_turfs(hatch), "Open hatch shares air with berth")
					TEST_ASSERT(hatch in vg_atmos_adjacent_turfs(port), "Open berth shares air with hatch")
				var/obj/structure/cable/ender/berth/plug/plug = locate() in hatch
				var/obj/structure/cable/ender/berth/socket = locate() in port
				TEST_ASSERT(plug && socket && plug.get_power_region(), "Both shore contacts are registered")
				TEST_ASSERT_EQUAL(plug.get_power_region(), socket.get_power_region(), "Power topology paired this berth")
				TEST_ASSERT(hatch.Adjacent(port) && port.Adjacent(hatch), "Open hatch permits interaction across backing grids")
				actor.forceMove(hatch)
				actor.Move(get_step(hatch, NORTH), NORTH)
				TEST_ASSERT_EQUAL(actor.loc, port, "Passenger stepped onto berth")
				actor.Move(get_step(port, SOUTH), SOUTH)
				TEST_ASSERT_EQUAL(actor.loc, hatch, "Passenger boarded via berth")
				log_test("Merchant resident leg [leg] verified helm [REF(console)] and two-way hatch crossing")
			actor.forceMove(get_turf(console)) // the console flew with the shuttle; stay at it

/// A disconnected pilot used to trigger automatic return even without a Dock input.
/datum/unit_test/docking_end_to_end/merchant_helm_loss/run_flow()
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()["Merchant"]
	if(!istype(F) || !F.grid_enabled())
		return
	var/obj/machinery/computer/shuttle_control/helm
	for(var/obj/machinery/computer/shuttle_control/C in world)
		if(C.shuttle_tag == F.name && (get_area(C) in F.shuttle_area) && (ACCESS_PILOT in C.req_one_access))
			helm = C
			break
	TEST_ASSERT(helm, "Mapped Merchant needs a vestibule helm")
	actor = make_actor(get_turf(helm))
	var/obj/effect/shuttle_landmark/source = F.current_location()
	var/failure = await_docked(F, source)
	TEST_ASSERT(!failure, "Initial Merchant docking: [failure]")
	declare_flight_air(F, F.next_location())
	F.launch(helm, actor)
	TEST_ASSERT_EQUAL(F.in_use, helm, "The onboard console holds the launch lock")
	// A test actor has no client. Set up the same condition as disconnecting during departure.
	rel_set(F, nameof(F.helm_pilot), actor)
	F.manual_flight = TRUE
	var/waited = 0
	while(waited < DOCK_E2E_FLIGHT_LIMIT && F.moving_status != SHUTTLE_INTRANSIT)
		wait_real(1 SECOND)
		waited += 1 SECOND
	TEST_ASSERT_EQUAL(F.moving_status, SHUTTLE_INTRANSIT, "Manual launch registered a native flight")
	wait_real(4 SECONDS)
	TEST_ASSERT(F.manual_flight && !F.helm_pilot, "Access loss releases the pilot without engaging guidance")
	TEST_ASSERT_EQUAL(F.moving_status, SHUTTLE_INTRANSIT, "No automatic arrival or return after the two-second docking window")
	TEST_ASSERT_EQUAL(F.in_use, helm, "The helm stays available for another authorized pilot")
	TEST_ASSERT(F.helm_command(actor, "return"), "An explicit return still works")
	failure = await_docked(F, source)
	TEST_ASSERT(!failure, "Explicit return: [failure]")
	check_docked(F, source.name)

// ---- A passenger rides the arrivals shuttle to the station ----

/datum/unit_test/docking_end_to_end/arrivals_passenger

/datum/unit_test/docking_end_to_end/arrivals_passenger/run_flow()
	var/datum/shuttle/autodock/ferry/arrivals/S
	for(var/name in shuttles_shuttles())
		S = shuttles_shuttles()[name]
		if(istype(S))
			break
		S = null
	if(!S)
		log_test("this map has no arrivals shuttle")
		return
	TEST_ASSERT(S.location == FERRY_LOCATION_OFFSITE, "the arrivals shuttle starts away from the station")
	var/turf/seat
	for(var/area/A in S.shuttle_area)
		for(var/turf/simulated/floor/T in A)
			seat = T
			break
		if(seat)
			break
	TEST_ASSERT_NOTNULL(seat, "the arrivals shuttle has a floor to stand on")
	var/list/resident = resident_snapshot(S, seat)
	hurry(S)
	declare_flight_air(S, S.landmark_station())
	actor = make_actor(seat)
	wait_real(2 SECONDS)
	log_test("arrivals: passenger at [seat.x],[seat.y],[seat.z] in [get_area(seat)]; sees passengers [S.check_for_passengers()], working [S.working], flags [S.shuttle_flags], process [S.process_state], moving [S.moving_status], awaiting passengers [S.awaiting_passengers]")
	var/failure = await_docked(S, S.landmark_station())
	TEST_ASSERT(!failure, "arrivals: [failure]")
	check_docked(S, "the station")
	check_resident(S, resident)
	// The passenger steps off and the empty shuttle undocks and goes back on its own (the shuttle's own automation), as after every arrival.
	actor.forceMove(get_turf(S.active_docking_controller().console))
	var/waited = 0
	while(waited < DOCK_E2E_FLIGHT_LIMIT && !(S.location == FERRY_LOCATION_OFFSITE && S.moving_status == SHUTTLE_IDLE && S.process_state == IDLE_STATE))
		wait_real(2 SECONDS)
		waited += 2 SECONDS
	TEST_ASSERT(S.location == FERRY_LOCATION_OFFSITE, "the empty arrivals shuttle undocked and went back after [waited / (1 SECOND)] s: shuttle side {[dock_e2e_describe(S.shuttle_docking_controller)]}")
	check_resident(S, resident, FALSE)

// ---- A late joiner is made in place on the arrivals shuttle (never walking in), as the join does ----

/datum/unit_test/docking_end_to_end/arrivals_joiner

/datum/unit_test/docking_end_to_end/arrivals_joiner/run_flow()
	var/datum/shuttle/autodock/ferry/arrivals/S
	for(var/name in shuttles_shuttles())
		S = shuttles_shuttles()[name]
		if(istype(S))
			break
		S = null
	if(!S)
		log_test("this map has no arrivals shuttle")
		return
	var/turf/seat
	for(var/area/A in S.shuttle_area)
		for(var/turf/simulated/floor/T in A)
			seat = T
			break
		if(seat)
			break
	TEST_ASSERT_NOTNULL(seat, "the arrivals shuttle has a floor to stand on")
	var/list/resident = resident_snapshot(S, seat)
	hurry(S)
	declare_flight_air(S, S.landmark_station())
	var/idle = 0
	while(!S.awaiting_passengers && idle < 30 SECONDS)
		wait_real(2 SECONDS)
		idle += 2 SECONDS
	TEST_ASSERT(S.awaiting_passengers, "the empty arrivals shuttle waits for a passenger (process [S.process_state], moving [S.moving_status], working [S.working])")
	// The late join: the body is made in place on the arrivals spot, then the join tells the shuttle system.
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, seat)
	H.enable_godmode()
	SSshuttles.body_placed(H)
	TEST_ASSERT(!S.awaiting_passengers, "a joiner made in place on the arrivals shuttle wakes it")
	actor = H
	var/failure = await_docked(S, S.landmark_station())
	TEST_ASSERT(!failure, "arrivals (joiner): [failure]")
	check_docked(S, "the station")
	check_resident(S, resident)
	// Empty, it goes back on its own (the test leaves the shuttle where it found it).
	declare_flight_air(S, S.landmark_offsite())
	actor.forceMove(get_turf(S.active_docking_controller().console))
	var/waited = 0
	while(waited < DOCK_E2E_FLIGHT_LIMIT && !(S.location == FERRY_LOCATION_OFFSITE && S.moving_status == SHUTTLE_IDLE && S.process_state == IDLE_STATE))
		wait_real(2 SECONDS)
		waited += 2 SECONDS
	TEST_ASSERT(S.location == FERRY_LOCATION_OFFSITE, "the empty arrivals shuttle went back after [waited / (1 SECOND)] s")
	check_resident(S, resident, FALSE)

#undef DOCK_E2E_FLIGHT_LIMIT
