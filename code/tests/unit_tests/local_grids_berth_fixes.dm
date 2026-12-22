// Southern Cross berths the clearance sweep and the local grids plan left unproven (doc/rewrite/proposals/local_grids.md, notes of 2026-12-21).
// Run on the real map: --full-map. On a map without these ships each test logs that it has nothing to check.

// ---- Merchant: shore power and an isolated pipe across Dock 1-E ----

/// The mapped Merchant berth services cross the dock and part on undock. The dock is the page seam transaction a berth publishes
/// (vg_set_seam_links(), as dock_utility_changes and the exterior seam tests use it), between the ship's hatch face at its home berth
/// and Dock 1-E's port face: the native docking path publishes the same pairs. Mapped: a wire from the D1 hallway APC's knot to the port's
/// socket, a ship knot behind the hatch, and a pipe cap on each face (an isolated volume on either side). The shore contacts themselves are
/// what the berth landmarks make with a grid configuration (find_docking_controller()); on DreamDaemon the test makes them in the same cells.
/datum/unit_test/merchant_berth_services
	timeout = 60
	/// The seam owner this test publishes under (no map seam, grid or other test uses it).
	var/seam_owner = 7340035

/datum/unit_test/merchant_berth_services/Run()
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()["Merchant"]
	if(!istype(F) || !F.landmark_station() || !F.landmark_offsite())
		log_test("MERCHANT BERTH: this map has no Merchant with both berths")
		return
	var/failure = exercise(F)
	// Whatever happened, the seam goes: no later test may meet it.
	vg_set_seam_links(seam_owner, list())
	SSair.rust_pipe_dock_changed()
	SSmachines.process_power()
	TEST_ASSERT_NULL(failure, failure)

/// A mapped cable on `T` with ends `d1`-`d2` (a berth contact is not one), or null.
/datum/unit_test/merchant_berth_services/proc/wire_on(turf/T, d1 as num, d2 as num) as /obj/structure/cable
	for(var/obj/structure/cable/C in T)
		if(!istype(C, /obj/structure/cable/ender) && C.d1 == d1 && C.d2 == d2)
			return C
	return null

/// The total moles of the pipe network `cap` is on, as DM reads it.
/datum/unit_test/merchant_berth_services/proc/network_moles(obj/machinery/atmospherics/pipe/cap/cap) as num
	var/datum/gas_mixture/air = cap.parent?.network?.air || cap.parent?.air
	return air ? air.total_moles() : -1

/// One power region as text: id, node count and available power.
/datum/unit_test/merchant_berth_services/proc/region_text(region as num) as text
	return region ? "[region] (size [power_net_region_size(region)], avail [power_avail(region)])" : "none"

/// Docks, checks power and gas across the faces, undocks and checks both sides stand alone. Returns the first failure, or null.
/datum/unit_test/merchant_berth_services/proc/exercise(datum/shuttle/autodock/ferry/F) as text
	var/obj/effect/shuttle_landmark/home = F.landmark_offsite()
	var/obj/effect/shuttle_landmark/station = F.landmark_station()
	if(F.current_location() != home)
		return "the Merchant starts at [F.current_location()?.name], not its home berth"
	var/turf/hatch = locate(home.x, home.y + 1, home.z)
	var/turf/port = locate(station.x, station.y + 2, station.z)
	log_test("MERCHANT BERTH: hatch [hatch.x],[hatch.y],[hatch.z] ([hatch.type]), port [port.x],[port.y],[port.z] ([port.type])")

	// The mapped pieces.
	var/obj/machinery/atmospherics/pipe/cap/ship_cap = locate() in hatch
	var/obj/machinery/atmospherics/pipe/cap/berth_cap = locate() in port
	if(!ship_cap || ship_cap.dir != NORTH)
		return "no north-facing pipe cap on the ship's hatch ([ship_cap?.dir])"
	if(!berth_cap || berth_cap.dir != SOUTH)
		return "no south-facing pipe cap on the berth's port ([berth_cap?.dir])"
	var/obj/structure/cable/ship_wire = wire_on(get_step(hatch, SOUTH), 0, NORTH)
	var/obj/structure/cable/berth_wire = wire_on(get_step(port, NORTH), SOUTH, EAST)
	if(!ship_wire || !berth_wire)
		return "the mapped shore wiring is missing: ship knot [ship_wire ? "yes" : "no"], berth wire [berth_wire ? "yes" : "no"]"
	var/obj/machinery/power/apc/hall_apc = locate() in locate(port.x + 1, port.y + 22, port.z)
	if(!hall_apc?.terminal)
		return "no D1 hallway APC terminal at [port.x + 1],[port.y + 22],[port.z]"

	// The shore contacts, where the berth landmarks put them with a grid configuration.
	var/obj/structure/cable/ender/berth/plug/plug = locate() in hatch
	if(!plug)
		plug = allocate(/obj/structure/cable/ender/berth/plug, hatch)
	var/obj/structure/cable/ender/berth/socket
	for(var/obj/structure/cable/ender/berth/E in port)
		if(!istype(E, /obj/structure/cable/ender/berth/plug))
			socket = E
	if(!socket)
		socket = allocate(/obj/structure/cable/ender/berth, port)
	SSmachines.process_power()
	var/station_region = hall_apc.terminal.power_region
	log_test("MERCHANT BERTH: before the dock: plug [region_text(plug.get_power_region())], ship knot [region_text(ship_wire.get_power_region())], socket [region_text(socket.get_power_region())], berth wire [region_text(berth_wire.get_power_region())], hall APC terminal [region_text(station_region)]")
	if(!socket.get_power_region() || socket.get_power_region() != berth_wire.get_power_region() || socket.get_power_region() != station_region)
		return "the berth socket is not on the station grid through the mapped wire"
	if(!plug.get_power_region() || plug.get_power_region() != ship_wire.get_power_region())
		return "the ship plug is not on the ship's knot"
	if(plug.get_power_region() == socket.get_power_region())
		return "the contacts are joined before any dock"

	// A ship-side supply that reaches the station only through the dock.
	var/obj/machinery/power/terminal/ship_supply = allocate(/obj/machinery/power/terminal, get_step(hatch, SOUTH))
	ship_supply.set_power_supply(1000)
	vg_world_run_steps(1)
	SSmachines.process_power()
	var/ship_region = ship_supply.power_region
	if(ship_region != plug.get_power_region())
		return "the ship's test supply is not on the plug's network"

	// Gas: the berth's isolated cap holds a measured charge, the ship's is empty.
	var/datum/gas_mixture/berth_air = berth_cap.parent?.network?.air || berth_cap.parent?.air
	if(!berth_air)
		return "the berth cap has no pipe network air"
	berth_air.adjust_gas(/datum/gas/nitrogen, 10)
	var/ship_before = network_moles(ship_cap)
	var/berth_before = network_moles(berth_cap)
	var/total = ship_before + berth_before
	if(berth_cap.leaking || ship_cap.leaking)
		return "a mapped cap vents while undocked"
	log_test("MERCHANT BERTH: pipe moles before the dock: ship [ship_before], berth [berth_before]")

	// Dock: the hatch's north face meets the port's south face.
	var/list/seam = list(hatch.x, hatch.y, hatch.z, NORTH, port.x, port.y, port.z, SOUTH)
	var/list/published /*: list(num) */ = vg_set_seam_links(seam_owner, seam)
	var/revision = length(published) ? published[1] : -1
	log_test("MERCHANT BERTH: dock published at revision [revision]")
	if(!isnum(revision) || revision <= 0)
		return "the dock was refused ([revision])"
	SSair.rust_pipe_dock_changed()
	var/list/joined = vg_pipe_dock_ends()
	var/ship_port = ship_cap.rust_pipe_port_ids?[1]
	var/berth_port = berth_cap.rust_pipe_port_ids?[1]
	log_test("MERCHANT BERTH: joined pipe ends [json_encode(joined)] (ship [ship_port], berth [berth_port])")
	if(!ship_cap.rust_dock_joined() || !berth_cap.rust_dock_joined())
		return "the caps did not pair across the dock"
	vg_world_run_steps(1)
	SSmachines.process_power()
	log_test("MERCHANT BERTH: docked: plug [region_text(plug.get_power_region())], socket [region_text(socket.get_power_region())], ship supply [region_text(ship_supply.power_region)], hall APC [region_text(hall_apc.terminal.power_region)]")
	if(plug.get_power_region() != socket.get_power_region() || ship_supply.power_region != hall_apc.terminal.power_region)
		return "the contacts did not join the ship's network to the station's"
	if(power_avail(hall_apc.terminal.power_region) < 1000)
		return "the ship's supply did not reach the station grid: [power_avail(hall_apc.terminal.power_region)] W"
	vg_world_run_steps(2)
	var/ship_docked = network_moles(ship_cap)
	var/berth_docked = network_moles(berth_cap)
	log_test("MERCHANT BERTH: pipe moles docked: ship [ship_docked], berth [berth_docked] (same network [ship_cap.parent?.network == berth_cap.parent?.network])")

	// Undock: both networks stand alone again, the gas split between the two equal volumes and none lost.
	ship_supply.set_power_supply(0)
	vg_set_seam_links(seam_owner, list())
	SSair.rust_pipe_dock_changed()
	vg_world_run_steps(1)
	SSmachines.process_power()
	if(ship_cap.rust_dock_joined() || berth_cap.rust_dock_joined())
		return "a cap stayed paired after the undock"
	if(ship_cap.leaking || berth_cap.leaking)
		return "a cap vents after the undock"
	var/ship_after = network_moles(ship_cap)
	var/berth_after = network_moles(berth_cap)
	log_test("MERCHANT BERTH: undocked: plug [region_text(plug.get_power_region())], socket [region_text(socket.get_power_region())], ship supply [region_text(ship_supply.power_region)]; pipe moles ship [ship_after], berth [berth_after]")
	if(plug.get_power_region() == socket.get_power_region() || ship_supply.power_region == hall_apc.terminal.power_region)
		return "the power networks stayed joined after the undock"
	if(socket.get_power_region() != hall_apc.terminal.power_region || plug.get_power_region() != ship_wire.get_power_region())
		return "a side lost its own wiring in the split"
	if(power_avail(ship_supply.power_region) != 0)
		return "the ship's network still reads [power_avail(ship_supply.power_region)] W with its own supply off and no dock"
	if(abs(ship_after + berth_after - total) > 0.01)
		return "pipe gas was not conserved across the dock: [total] before, [ship_after + berth_after] after"
	if(ship_after <= ship_before + 1)
		return "no measured gas crossed the dock: the ship's cap holds [ship_after] moles (from [ship_before])"
	// No residual flow: further steps move nothing between the parted halves.
	vg_world_run_steps(2)
	if(abs(network_moles(ship_cap) - ship_after) > 0.001 || abs(network_moles(berth_cap) - berth_after) > 0.001)
		return "gas still moves after the undock: ship [network_moles(ship_cap)], berth [network_moles(berth_cap)]"
	return null

// ---- Supply: the cargo bay berth ----

/// Supply's berth geometry on Southern Cross, flown the DM way (attempt_move(), the path without a grid configuration): the hull lands on
/// the cargo bay pad on nothing dense, its hatches open onto the bay's conveyors, both docking ports dock, and it docks again at the depot.
/// The grid lane (`approach_x`) is judged by grid_lane_blocker() at both berths and logged; the clearance sweep asserts it.
/datum/unit_test/docking_end_to_end/supply_berth
	timeout = 180

/datum/unit_test/docking_end_to_end/supply_berth/run_flow()
	var/datum/shuttle/autodock/ferry/supply/S = shuttles_shuttles()["Supply"]
	if(!istype(S) || !S.landmark_station() || !S.landmark_offsite())
		log_test("SUPPLY BERTH: this map has no Supply with both berths")
		return
	var/obj/effect/shuttle_landmark/station = S.landmark_station()
	var/obj/effect/shuttle_landmark/depot = S.landmark_offsite()
	var/list/hull /*: list(/turf) */ = S.hull_turfs()
	var/turf/origin = S.interior_origin()
	TEST_ASSERT(length(hull) && origin, "Supply has a hull")
	for(var/obj/effect/shuttle_landmark/berth as anything in list(station, depot))
		var/turf/lane = S.grid_lane_blocker(berth, hull, S.approach_x, S.approach_y)
		log_test("SUPPLY BERTH: lane ([S.approach_x], [S.approach_y]) at [berth.name] ([berth.x],[berth.y],[berth.z]): [lane ? "blocked at [lane.x],[lane.y],[lane.z] by [lane.type]" : "clear"]")
	// The pad: nothing dense under the hull's footprint at the station.
	var/turf/at = get_turf(station)
	var/list/dense = list()
	for(var/turf/T as anything in hull)
		var/turf/seat = locate(at.x + T.x - origin.x, at.y + T.y - origin.y, at.z)
		if(!seat || seat.density)
			dense += "[seat ? "[seat.x],[seat.y] [seat.type]" : "off the map"]"
			continue
		for(var/atom/movable/AM as anything in seat)
			if(AM.density && !istype(AM, /obj/effect))
				dense += "[seat.x],[seat.y] [AM.type]"
	TEST_ASSERT(!length(dense), "Supply's station footprint lands on nothing dense: [jointext(dense, "; ")]")
	hurry(S)
	for(var/obj/effect/shuttle_landmark/destination as anything in list(station, depot))
		declare_flight_air(S, destination)
		S.force_undock()
		TEST_ASSERT(S.attempt_move(destination), "Supply moves to [destination.name]")
		S.set_active_docking_controller(destination.docking_controller())
		S.update_docking_target(destination)
		S.dock()
		var/waited = 0
		// The depot has no docking port of its own (supply_offsite names none): Supply rests there as an old-style shuttle.
		var/has_port = !!destination.docking_controller()
		while(has_port && waited < 30 SECONDS && !(S.shuttle_docking_controller?.docked() && S.active_docking_controller()?.docked()))
			wait_real(1 SECOND)
			waited += 1 SECOND
		log_test("SUPPLY BERTH: at [destination.name] after [waited / (1 SECOND)] s: shuttle side {[dock_e2e_describe(S.shuttle_docking_controller)]}; berth side {[has_port ? dock_e2e_describe(S.active_docking_controller()) : "no berth port"]}")
		if(has_port)
			TEST_ASSERT(S.shuttle_docking_controller?.docked(), "Supply's own port docked at [destination.name]")
			TEST_ASSERT(S.active_docking_controller()?.docked(), "[destination.name]'s port docked with Supply")
		// Each hatch opens onto a cell a crate can cross: a non-dense turf off the hull.
		var/hatches = 0
		for(var/obj/machinery/door/airlock/door in dock_e2e_doors(S.shuttle_docking_controller))
			hatches++
			var/turf/outside = get_step(door, EAST)
			var/list/blockers = list()
			if(!outside || outside.density)
				blockers += "[outside?.type || "the map edge"]"
			else
				for(var/atom/movable/AM as anything in outside)
					if(AM.density && !istype(AM, /obj/machinery/door))
						blockers += "[AM.type]"
			log_test("SUPPLY BERTH: hatch at [door.x],[door.y],[door.z] opens east onto [outside?.x],[outside?.y] [outside?.type] [length(blockers) ? "BLOCKED by [jointext(blockers, ", ")]" : "clear"]")
			TEST_ASSERT(!length(blockers), "Supply's hatch at [door.x],[door.y] opens onto a clear cell at [destination.name]")
		TEST_ASSERT(hatches, "Supply's port drives its mapped hatches")
	TEST_ASSERT_EQUAL(S.current_location(), depot, "Supply is back at its depot")
