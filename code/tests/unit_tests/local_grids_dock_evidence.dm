// Run-time evidence for local_grids.md delivery items 4-5 on the real Southern Cross Merchant (shuttle-grids=1 or merchant-grid=1, RustyDream: the dock
// transaction is native, so on DreamDaemon this test only logs that it has nothing to check). The pilot flies the mapped ship between its
// home berth and Dock 1-E from the vestibule helm, as docking_end_to_end/ferry_console/merchant does, and at every dock and in every
// flight checks the shore power, the hatch air and the vacated berth. Every measurement is an `LGRID` line in the test log.

/// Merchant round trips (two docks each) after the first launch. The world param `lgrid-cycles` overrides it.
#define LGRID_CYCLES 3

/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence
	ferry_name = "Merchant"
	timeout = 540
	/// The failed soft checks of this run (check()).
	var/list/problems

/// The sum of total moles over `turfs` (open turfs only).
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/moles_of(list/turfs) as num
	. = 0
	for(var/turf/T as anything in turfs)
		var/datum/gas_mixture/air = T.return_air()
		if(air)
			. += air.total_moles()

/// One power region's ledger as text: id, node count, avail, load, brown.
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/region_text(region as num) as text
	if(!region)
		return "none"
	var/list/info = power_net_region_read(region)
	return "[region] size [power_net_region_size(region)] avail [islist(info) ? info[1] : "?"] load [islist(info) ? info[2] : "?"] brown [islist(info) ? info[3] : "?"]"

/// Every APC on the ship: its region and external-power state, and the summed cell charge.
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/ship_apcs(datum/shuttle/S) as /list
	. = list()
	for(var/area/A in S.shuttle_area)
		for(var/obj/machinery/power/apc/apc in contents_of(A))
			. += apc

/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/charge_of(list/apcs) as num
	. = 0
	for(var/obj/machinery/power/apc/apc as anything in apcs)
		if(apc.cell)
			. += apc.cell.charge

/// Closes every door in `doors` and waits until they are shut (or 10 s pass).
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/shut(list/doors) as null
	for(var/obj/machinery/door/door as anything in doors)
		if(!door.density)
			door.close(TRUE)
	for(var/second in 1 to 10)
		var/open = FALSE
		for(var/obj/machinery/door/door as anything in doors)
			if(!door.density)
				open = TRUE
		if(!open)
			return
		wait_real(1 SECOND)

/// A soft check: logged either way, collected, and failed together at the end so one finding does not hide the rest.
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/check(condition, text as text) as null
	log_test("LGRID CHECK [condition ? "ok" : "FAIL"]: [text]")
	if(!condition)
		problems += text

/// The power picture around one turf: its cables (directions, region) and the power machines on it.
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/power_at(turf/T) as text
	if(!T)
		return "no turf"
	. = "[T.type] at [T.x],[T.y],[T.z] area [get_area(T)] (requires_power [get_area(T)?.requires_power]):"
	for(var/obj/structure/cable/C in T)
		. += " [C.type] [C.d1]-[C.d2] region [C.get_power_region()];"
	for(var/obj/machinery/power/M in T)
		. += " [M.type] region [M.power_region];"

/// Ship machines whose power region is `region`.
/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/proc/ship_members(datum/shuttle/S, region as num) as /list
	. = list()
	if(!region)
		return
	for(var/area/A in S.shuttle_area)
		for(var/obj/machinery/power/M in contents_of(A))
			if(M.power_region == region)
				. += M

/datum/unit_test/docking_end_to_end/ferry_console/merchant_dock_evidence/run_flow()
	problems = list()
	var/datum/shuttle/autodock/ferry/F = shuttles_shuttles()["Merchant"]
	if(!istype(F) || !F.grid_enabled())
		log_test("LGRID skipped: no Merchant grid (shuttle-grids=[world.params[SHUTTLE_GRID_PARAMETER]] merchant-grid=[world.params[MERCHANT_GRID_PARAMETER]])")
		return
	var/list/ferries = console_ferries()
	var/obj/machinery/computer/shuttle_control/console = ferries[F]
	TEST_ASSERT(console, "Merchant has an onboard helm")
	if(!console)
		return
	actor = make_actor(get_turf(console))
	hurry(F)
	var/failure = await_docked(F, F.current_location())
	TEST_ASSERT(!failure, "Merchant at its start: [failure]")
	if(failure)
		return
	var/cycles = text2num(world.params["lgrid-cycles"]) || LGRID_CYCLES
	var/obj/effect/shuttle_landmark/home = F.landmark_offsite()
	var/obj/effect/shuttle_landmark/dock = F.landmark_station()
	var/turf/hatch = get_step(F.interior_origin(), NORTH)
	var/turf/cabin = F.interior_origin()
	var/turf/home_port = locate(home.x, home.y + 2, home.z)
	var/turf/dock_port = locate(dock.x, dock.y + 2, dock.z)
	var/obj/structure/cable/ender/berth/plug/plug = locate() in hatch
	var/obj/structure/cable/ender/berth/home_socket
	var/obj/structure/cable/ender/berth/dock_socket
	for(var/obj/structure/cable/ender/berth/B in home_port)
		if(!istype(B, /obj/structure/cable/ender/berth/plug))
			home_socket = B
	for(var/obj/structure/cable/ender/berth/B in dock_port)
		if(!istype(B, /obj/structure/cable/ender/berth/plug))
			dock_socket = B
	TEST_ASSERT(plug && home_socket && dock_socket, "Merchant has a plug and both berth sockets")
	if(!plug || !home_socket || !dock_socket)
		return
	var/list/apcs = ship_apcs(F)
	var/list/ship_turfs = list()
	var/list/ship_power = list()
	for(var/area/A in F.shuttle_area)
		for(var/turf/T in contents_of(A))
			ship_turfs += T
		for(var/obj/machinery/power/M in contents_of(A))
			ship_power["[M.type]"] = (ship_power["[M.type]"] || 0) + 1
	// The gas the dock can move: the ship and both berths' approach rooms (the ports and the 5x3 north of them).
	var/list/air_turfs = ship_turfs.Copy()
	for(var/turf/port as anything in list(home_port, dock_port))
		for(var/turf/T in block(locate(port.x - 2, port.y, port.z), locate(port.x + 2, port.y + 2, port.z)))
			air_turfs |= T
	log_test("LGRID setup: hatch [hatch.x],[hatch.y],[hatch.z] cabin [cabin.x],[cabin.y] home port [home_port.x],[home_port.y],[home_port.z] dock port [dock_port.x],[dock_port.y],[dock_port.z]; \
		[length(ship_turfs)] ship turfs, [length(air_turfs)] measured air turfs, [length(apcs)] ship APCs, cycles [cycles]; ship power machines [json_encode(ship_power)]")
	log_test("LGRID power at hatch {[power_at(hatch)]} cabin {[power_at(cabin)]} home port {[power_at(home_port)]} north of home port {[power_at(get_step(home_port, NORTH))]} \
		dock port {[power_at(dock_port)]} north of dock port {[power_at(get_step(dock_port, NORTH))]}; dock socket region {[region_text(dock_socket.get_power_region())]}, home socket region {[region_text(home_socket.get_power_region())]}")
	var/list/docked_rows = list() // landmark -> list of per-dock rows (region size, joined pipe ends)
	var/list/gas_rows = list()
	var/legs = cycles * 2
	for(var/leg in 1 to legs)
		var/obj/effect/shuttle_landmark/source = F.current_location()
		var/obj/effect/shuttle_landmark/destination = F.next_location()
		declare_flight_air(F, destination)
		var/moles_before = moles_of(air_turfs)
		var/charge_before = charge_of(apcs)
		var/pressed_at = world.time
		var/datum/op_result/pressed = hc_ui(actor, console, "move")
		log_test("LGRID leg [leg]: move pressed ([pressed?.outcome]) [source?.name] -> [destination?.name] at [world.time]")
		// In flight: nothing of the berth just left may still be joined to the hatch.
		var/turf/left_port = source == home ? home_port : dock_port
		var/obj/structure/cable/ender/berth/left_socket = source == home ? home_socket : dock_socket
		var/waited = 0
		while(F.moving_status != SHUTTLE_INTRANSIT && waited < 30 SECONDS)
			wait_real(0.5 SECONDS)
			waited += 0.5 SECONDS
		if(F.moving_status == SHUTTLE_INTRANSIT)
			wait_real(1 SECOND)
			var/left_moles = moles_of(list(left_port))
			var/list/left_adjacent = vg_atmos_adjacent_turfs(left_port) || list()
			var/list/hatch_adjacent = vg_atmos_adjacent_turfs(hatch) || list()
			check(!(hatch in left_adjacent), "Leg [leg] flight: the berth just left ([source.name]) shares no air with the hatch")
			check(!(left_port in hatch_adjacent), "Leg [leg] flight: the hatch shares no air with the berth just left")
			check(get_step(left_port, SOUTH) != hatch, "Leg [leg] flight: the berth just left has no stale neighbour (south of it: [get_step(left_port, SOUTH)])")
			check(!get_step(hatch, NORTH), "Leg [leg] flight: the hatch has no berth neighbour in flight ([get_step(hatch, NORTH)])")
			check(plug.get_power_region() != left_socket.get_power_region(), "Leg [leg] flight: shore power released (plug [plug.get_power_region()], left socket [left_socket.get_power_region()])")
			check(!length(SSair.rust_dock_ports), "Leg [leg] flight: no pipe end stays joined ([length(SSair.rust_dock_ports)])")
			wait_real(1 SECOND)
			log_test("LGRID leg [leg] flight: left port moles [left_moles] -> [moles_of(list(left_port))] over 1 s, plug region {[region_text(plug.get_power_region())]}, left socket {[region_text(left_socket.get_power_region())]}, joined pipe ends [length(SSair.rust_dock_ports)]")
		else
			check(FALSE, "Leg [leg]: Merchant never left [source?.name]")
		failure = await_docked(F, destination)
		TEST_ASSERT(!failure, "Leg [leg]: [failure]")
		if(failure)
			break
		check_docked(F, destination.name)
		var/turf/port = destination == home ? home_port : dock_port
		var/turf/vacated = destination == home ? dock_port : home_port
		var/obj/structure/cable/ender/berth/socket = destination == home ? home_socket : dock_socket
		var/obj/structure/cable/ender/berth/vacated_socket = destination == home ? dock_socket : home_socket
		check(get_step(hatch, NORTH) == port, "Leg [leg] docked: hatch leads to [destination.name]")
		check(get_step(vacated, SOUTH) != hatch, "Leg [leg] docked: the vacated berth has no stale neighbour (south of it: [get_step(vacated, SOUTH)])")
		check(!(hatch in (vg_atmos_adjacent_turfs(vacated) || list())), "Leg [leg] docked: the vacated berth shares no air with the hatch")
		check(plug.get_power_region() != vacated_socket.get_power_region(), "Leg [leg] docked: the vacated socket is not paired")
		// Seal both ends (bolts up, doors shut), then measure: power still crosses the closed hatch, air does not.
		var/list/doors = dock_e2e_doors(F.shuttle_docking_controller) | dock_e2e_doors(F.active_docking_controller())
		var/bolted = 0
		for(var/obj/machinery/door/airlock/door as anything in doors)
			bolted += door.bolted
			door.raise_bolts(TRUE)
		shut(doors)
		var/closed = 0
		for(var/obj/machinery/door/door as anything in doors)
			closed += door.density
		// The radio draws a pulse per service interval. Check the closed circuit
		// throughout that interval so an idle settlement cannot hide a real draw.
		var/region = plug.get_power_region()
		var/peak_load = 0
		for(var/sample in 1 to (MACHINE_SERVICE_INTERVAL / (1 DECISECONDS)))
			wait_real(1 DECISECONDS)
			var/list/reading = power_net_region_read(region)
			if(reading && reading[1] > 0 && plug.get_power_region() == region && socket.get_power_region() == region)
				peak_load = max(peak_load, reading[2])
		var/list/info = power_net_region_read(region)
		var/apc_text = ""
		for(var/obj/machinery/power/apc/apc as anything in apcs)
			apc_text += " [apc.name] region [apc.terminal?.power_region] external [apc.main_status] cell [apc.cell?.charge];"
		var/list/members = ship_members(F, region)
		var/sealed_air = !(port in (vg_atmos_adjacent_turfs(hatch) || list())) && !(hatch in (vg_atmos_adjacent_turfs(port) || list()))
		var/cabin_moles = moles_of(list(cabin))
		var/port_moles = moles_of(list(port))
		wait_real(2 SECONDS)
		var/cabin_moles_after = moles_of(list(cabin))
		var/port_moles_after = moles_of(list(port))
		check(closed == length(doors), "Leg [leg] docked: every hatch door at [destination.name] shut ([closed]/[length(doors)], [bolted] were bolted)")
		check(region && region == plug.get_power_region() && region == socket.get_power_region(), "Leg [leg] docked: plug and [destination.name] socket share a region with the doors shut ([region] / [socket.get_power_region()])")
		check(islist(info) && info[1] > 0 && peak_load > 0, "Leg [leg] docked: the joined region carries load (peak [peak_load] W, final {[region_text(region)]})")
		check(length(members), "Leg [leg] docked: a ship power machine is on the joined region ([length(members)])")
		check(sealed_air, "Leg [leg] docked: no air path across the shut hatch")
		var/list/rows = list(power_net_region_size(region), length(SSair.rust_dock_ports))
		var/list/at = docked_rows[destination]
		if(!at)
			at = list()
			docked_rows[destination] = at
		at += list(rows)
		var/moles_after = moles_of(air_turfs)
		gas_rows += list(list(leg, moles_before, moles_after))
		log_test("LGRID leg [leg] docked at [destination.name] [world.time - pressed_at] ds after move: doors shut [closed]/[length(doors)], \
			region {[region_text(region)]}, socket region [socket.get_power_region()], vacated socket region [vacated_socket.get_power_region()], ship machines on it [length(members)], APCs:[apc_text] \
			sealed air [sealed_air], cabin moles [cabin_moles] -> [cabin_moles_after], port moles [port_moles] -> [port_moles_after], joined pipe ends [length(SSair.rust_dock_ports)], \
			measured air [moles_before] -> [moles_after], ship APC charge [charge_before] -> [charge_of(apcs)]")
		// Open the hatch again the way it was, so the next undock runs its own sequence.
		for(var/obj/machinery/door/door as anything in doors)
			door.open(TRUE)
		wait_real(2 SECONDS)
		actor.forceMove(get_turf(console))
	// Every dock at the same berth leaves the same graph: power region size and joined pipe ends.
	for(var/obj/effect/shuttle_landmark/L as anything in docked_rows)
		var/list/rows = docked_rows[L]
		var/list/first = rows[1]
		for(var/list/row as anything in rows)
			check(row[1] == first[1] && row[2] == first[2], "[L.name]: dock graph [row[1]] nodes, [row[2]] pipe ends; first dock [first[1]], [first[2]]")
		log_test("LGRID membership at [L.name]: [json_encode(rows)]")
	log_test("LGRID gas per leg (leg, before, after): [json_encode(gas_rows)]")
	TEST_ASSERT(!length(problems), "[length(problems)] dock evidence checks failed: [jointext(problems, "; ")]")

#undef LGRID_CYCLES
