// Every atmos device family finds its pipe neighbours by stored map coordinates (pipe_step()), never a movement query, and each of its
// ports reports where it opens (rust_pipe_port_dirs()) so the dock transaction can pair it across a seam (doc/rewrite/proposals/
// local_grids.md, "Dock transaction and services", Pipes). Each test places existing devices on a clear floor of the test map with a
// simple pipe stub on every side a port opens to, runs discovery and checks each port's direction against the node it found.

/datum/unit_test/dock_pipe_device_ports
	abstract_type = /datum/unit_test/dock_pipe_device_ports

/// A clear floor whose four stored neighbours are clear floors too (no pipe device on any of the five), in a room nothing regulates
/// when one is free. Its air and the heat of what stands there are put back after the test.
/datum/unit_test/dock_pipe_device_ports/proc/clear_site() as /turf
	atmos_test_restore_walls()
	for(var/pass in 1 to 2)
		for(var/turf/simulated/floor/centre in world)
			if(!site_floor(centre) || (pass == 1 && unit_test_regulated_room(centre)))
				continue
			var/ok = TRUE
			for(var/direction in GLOB.cardinal)
				if(!site_floor(pipe_step(centre, direction)))
					ok = FALSE
					break
			if(!ok)
				continue
			var/list/site = list(centre)
			for(var/direction in GLOB.cardinal)
				site += pipe_step(centre, direction)
			for(var/turf/T as anything in site)
				atmos_test_snapshot_air_around(T)
				restore_occupant_heat_after(T)
			log_test("DEVICE SITE: clear floor and its four neighbours at ([centre.x],[centre.y],[centre.z]) in [get_area(centre)]")
			return centre
	return null

/datum/unit_test/dock_pipe_device_ports/proc/site_floor(turf/T) as num
	if(!istype(T, /turf/simulated/floor))
		return FALSE
	var/turf/simulated/floor/F = T
	return F.turf_air() && !F.blocks_air && !locate_within(F, /obj/machinery/atmospherics)

/// A pipe on the stored neighbour of `centre` toward `direction`, running along that direction (it opens back towards `centre`).
/// Not initialised: it waits for the device's discovery.
/datum/unit_test/dock_pipe_device_ports/proc/stub(turf/centre, direction as num, path = /obj/machinery/atmospherics/pipe/simple/visible) as /obj/machinery/atmospherics
	var/obj/machinery/atmospherics/P = allocate(path, pipe_step(centre, direction))
	P.set_dir(direction)
	P.init_dir()
	return P

/// A device of `path` on `centre`, facing `facing`, its directions set, not yet discovered.
/datum/unit_test/dock_pipe_device_ports/proc/place_device(path, turf/centre, facing as num) as /obj/machinery/atmospherics
	var/obj/machinery/atmospherics/D = allocate(path, centre)
	D.set_dir(facing)
	D.init_dir()
	return D

/// A stub on every side `dirs` names.
/datum/unit_test/dock_pipe_device_ports/proc/stubs(turf/centre, dirs as num, path = /obj/machinery/atmospherics/pipe/simple/visible) as null
	for(var/direction in GLOB.cardinal)
		if(dirs & direction)
			stub(centre, direction, path)

/// Each port of a device with one port per node: the node it found sits on the stored neighbour its port opens to, and the ports
/// together open where the device does (`expected_dirs`). `nodes` is the node of each port index, in order.
/datum/unit_test/dock_pipe_device_ports/proc/check_ports(obj/machinery/atmospherics/D, list/nodes, expected_dirs as num) as null
	var/union = 0
	for(var/index in 1 to length(nodes))
		var/obj/machinery/atmospherics/node = nodes[index]
		var/port_dirs = D.rust_pipe_port_dirs(index)
		union |= port_dirs
		if(!node)
			TEST_FAIL("[D.type] facing [D.dir]: port [index] (opens [port_dirs]) found no node")
			continue
		if(port_dirs != get_dir(D, node))
			TEST_FAIL("[D.type] facing [D.dir]: port [index] opens [port_dirs], its node is [get_dir(D, node)]")
		if(!(node in pipe_step(D, port_dirs)))
			TEST_FAIL("[D.type] facing [D.dir]: port [index]'s node is not on the stored neighbour it opens to")
	if(union != expected_dirs)
		TEST_FAIL("[D.type] facing [D.dir]: its ports open [union], it connects [expected_dirs]")

/// A fixed pipe has one port that opens wherever it connects: each node found lies in it, and it is the pipe's directions.
/datum/unit_test/dock_pipe_device_ports/proc/check_pipe_port(obj/machinery/atmospherics/pipe/P, list/nodes, expected_dirs as num) as null
	var/port_dirs = P.rust_pipe_port_dirs(1)
	if(port_dirs != expected_dirs)
		TEST_FAIL("[P.type] facing [P.dir]: its port opens [port_dirs], it connects [expected_dirs]")
	var/found = 0
	for(var/obj/machinery/atmospherics/node as anything in nodes)
		if(!node)
			TEST_FAIL("[P.type] facing [P.dir]: a node was not found")
			continue
		found |= get_dir(P, node)
		if(!(port_dirs & get_dir(P, node)))
			TEST_FAIL("[P.type] facing [P.dir]: its node at [get_dir(P, node)] is outside its port ([port_dirs])")
	if(found != expected_dirs)
		TEST_FAIL("[P.type] facing [P.dir]: found nodes at [found], it connects [expected_dirs]")

/// A three-way and a four-way manifold find a node on each side they open and their one port opens there.
/datum/unit_test/dock_pipe_device_ports/manifolds

/datum/unit_test/dock_pipe_device_ports/manifolds/Run()
	var/turf/site = clear_site()
	TEST_ASSERT_NOTNULL(site, "no clear site for the manifold")
	var/obj/machinery/atmospherics/pipe/manifold/M = place_device(/obj/machinery/atmospherics/pipe/manifold/visible, site, SOUTH)
	TEST_ASSERT_EQUAL(M.initialize_directions, NORTH|EAST|WEST, "a manifold facing south opens north, east and west")
	stubs(site, M.initialize_directions)
	M.atmos_init()
	TEST_ASSERT(!QDELETED(M), "the manifold found no node")
	check_pipe_port(M, list(M.node1, M.node2, M.node3), NORTH|EAST|WEST)

	var/turf/site4 = clear_site()
	TEST_ASSERT_NOTNULL(site4, "no clear site for the four-way manifold")
	var/obj/machinery/atmospherics/pipe/manifold4w/M4 = place_device(/obj/machinery/atmospherics/pipe/manifold4w/visible, site4, SOUTH)
	stubs(site4, NORTH|SOUTH|EAST|WEST)
	M4.atmos_init()
	TEST_ASSERT(!QDELETED(M4), "the four-way manifold found no node")
	check_pipe_port(M4, list(M4.node1, M4.node2, M4.node3, M4.node4), NORTH|SOUTH|EAST|WEST)

/// A pump (binary) finds its node behind and ahead, and its two ports open there.
/datum/unit_test/dock_pipe_device_ports/binary_pump

/datum/unit_test/dock_pipe_device_ports/binary_pump/Run()
	var/turf/site = clear_site()
	TEST_ASSERT_NOTNULL(site, "no clear site")
	var/obj/machinery/atmospherics/binary/pump/P = place_device(/obj/machinery/atmospherics/binary/pump, site, EAST)
	stubs(site, P.initialize_directions)
	P.atmos_init()
	check_ports(P, list(P.node1, P.node2), EAST|WEST)

/// A filter, a T mixer and a mirrored mixer (trinary) find all three nodes, each port opening where its node was found.
/datum/unit_test/dock_pipe_device_ports/trinary

/datum/unit_test/dock_pipe_device_ports/trinary/Run()
	for(var/path in list(/obj/machinery/atmospherics/trinary/atmos_filter, /obj/machinery/atmospherics/trinary/mixer/t_mixer, /obj/machinery/atmospherics/trinary/mixer/m_mixer))
		var/turf/site = clear_site()
		TEST_ASSERT_NOTNULL(site, "no clear site for [path]")
		var/obj/machinery/atmospherics/trinary/T = place_device(path, site, WEST)
		stubs(site, T.initialize_directions)
		T.atmos_init()
		check_ports(T, list(T.node1, T.node2, T.node3), T.initialize_directions)

/// A switching valve and a mirrored one find all three nodes, each port opening where its node was found.
/datum/unit_test/dock_pipe_device_ports/tvalve

/datum/unit_test/dock_pipe_device_ports/tvalve/Run()
	for(var/path in list(/obj/machinery/atmospherics/tvalve, /obj/machinery/atmospherics/tvalve/mirrored))
		var/turf/site = clear_site()
		TEST_ASSERT_NOTNULL(site, "no clear site for [path]")
		var/obj/machinery/atmospherics/tvalve/V = place_device(path, site, NORTH)
		stubs(site, V.initialize_directions)
		V.atmos_init()
		check_ports(V, list(V.node1, V.node2, V.node3), V.initialize_directions)

/// An omni mixer with three ports in use finds a node on each, each port opening its own way; the unused port opens nowhere.
/datum/unit_test/dock_pipe_device_ports/omni

/datum/unit_test/dock_pipe_device_ports/omni/Run()
	var/turf/site = clear_site()
	TEST_ASSERT_NOTNULL(site, "no clear site")
	var/obj/machinery/atmospherics/omni/mixer/O = allocate(/obj/machinery/atmospherics/omni/mixer, site)
	TEST_ASSERT_EQUAL(length(O.ports), 4, "an omni device has four ports")
	var/list/nodes = list()
	var/used = 0
	for(var/datum/omni_port/port as anything in O.ports)
		if(port.dir != WEST)
			port.set_mode(port.dir == EAST ? ATM_OUTPUT : ATM_INPUT)
			used |= port.dir
	O.initialize_directions = used
	stubs(site, NORTH|SOUTH|EAST|WEST)
	O.atmos_init()
	for(var/index in 1 to length(O.ports))
		var/datum/omni_port/port = O.ports[index]
		if(port.mode > 0)
			nodes += port.node
		else
			TEST_ASSERT_NULL(port.node, "an unused port finds no node")
			TEST_ASSERT_EQUAL(O.rust_pipe_port_dirs(index), 0, "an unused port opens nowhere")
			nodes += null
	for(var/index in 1 to length(O.ports))
		var/datum/omni_port/port = O.ports[index]
		if(port.mode > 0)
			TEST_ASSERT_NOTNULL(port.node, "omni port [index] ([port.dir]) found its node")
			TEST_ASSERT_EQUAL(O.rust_pipe_port_dirs(index), get_dir(O, port.node), "omni port [index] opens towards its node")
	var/union = 0
	for(var/index in 1 to length(O.ports))
		union |= O.rust_pipe_port_dirs(index)
	TEST_ASSERT_EQUAL(union, O.initialize_directions, "the omni ports cover its directions")

/// One-port devices that face their node: a connector, a cap, a tank, a pipe vent, a freezer and a heater.
/datum/unit_test/dock_pipe_device_ports/one_port

/datum/unit_test/dock_pipe_device_ports/one_port/Run()
	var/list/paths = list(
		/obj/machinery/atmospherics/portables_connector,
		/obj/machinery/atmospherics/pipe/cap/visible,
		/obj/machinery/atmospherics/pipe/tank/air,
		/obj/machinery/atmospherics/pipe/vent,
		/obj/machinery/atmospherics/unary/freezer,
		/obj/machinery/atmospherics/unary/heater
	)
	for(var/path in paths)
		var/turf/site = clear_site()
		TEST_ASSERT_NOTNULL(site, "no clear site for [path]")
		var/obj/machinery/atmospherics/D = place_device(path, site, EAST)
		TEST_ASSERT_EQUAL(D.initialize_directions, EAST, "[path] facing east opens east")
		stubs(site, EAST)
		D.atmos_init()
		var/obj/machinery/atmospherics/node
		if(istype(D, /obj/machinery/atmospherics/unary))
			var/obj/machinery/atmospherics/unary/U = D
			node = U.node
		else if(istype(D, /obj/machinery/atmospherics/portables_connector))
			var/obj/machinery/atmospherics/portables_connector/C = D
			node = C.node
		else if(istype(D, /obj/machinery/atmospherics/pipe/cap))
			var/obj/machinery/atmospherics/pipe/cap/cap = D
			node = cap.node
		else
			node = D.node1
		check_ports(D, list(node), EAST)

/// A heat-exchange junction finds the regular pipe on one side and the heat-exchange pipe on the other; its one port opens both ways.
/datum/unit_test/dock_pipe_device_ports/he_junction

/datum/unit_test/dock_pipe_device_ports/he_junction/Run()
	var/turf/site = clear_site()
	TEST_ASSERT_NOTNULL(site, "no clear site")
	var/obj/machinery/atmospherics/pipe/simple/heat_exchanging/junction/J = place_device(/obj/machinery/atmospherics/pipe/simple/heat_exchanging/junction, site, SOUTH)
	TEST_ASSERT_EQUAL(J.initialize_directions, NORTH, "the junction's regular side")
	TEST_ASSERT_EQUAL(J.initialize_directions_he, SOUTH, "the junction's heat-exchange side")
	stub(site, NORTH)
	stub(site, SOUTH, /obj/machinery/atmospherics/pipe/simple/heat_exchanging)
	J.atmos_init()
	TEST_ASSERT(!QDELETED(J), "the junction found no node")
	TEST_ASSERT(!istype(J.node1, /obj/machinery/atmospherics/pipe/simple/heat_exchanging), "node 1 is the regular pipe")
	TEST_ASSERT(istype(J.node2, /obj/machinery/atmospherics/pipe/simple/heat_exchanging), "node 2 is the heat-exchange pipe")
	check_pipe_port(J, list(J.node1, J.node2), NORTH|SOUTH)
	// A plain heat-exchange pipe's port is its heat-exchange directions (its initialize_directions is 0).
	var/obj/machinery/atmospherics/pipe/simple/heat_exchanging/H = J.node2
	TEST_ASSERT_EQUAL(H.initialize_directions, 0, "a heat-exchange pipe has no regular directions")
	TEST_ASSERT_EQUAL(H.rust_pipe_port_dirs(1), NORTH|SOUTH, "a heat-exchange pipe's port opens along it")

/// A turbine finds its nodes to either side, its two ports opening there.
/datum/unit_test/dock_pipe_device_ports/pipeturbine

/datum/unit_test/dock_pipe_device_ports/pipeturbine/Run()
	var/turf/site = clear_site()
	TEST_ASSERT_NOTNULL(site, "no clear site")
	// Its directions are set when it is made (facing south: east and west), so it keeps the facing it was made with.
	var/obj/machinery/atmospherics/pipeturbine/T = allocate(/obj/machinery/atmospherics/pipeturbine, site)
	TEST_ASSERT_EQUAL(T.initialize_directions, EAST|WEST, "a turbine facing south opens east and west")
	stubs(site, EAST|WEST)
	T.atmos_init()
	check_ports(T, list(T.node1, T.node2), EAST|WEST)

/// A heat exchanger finds the exchanger behind it as its partner by stored neighbour, and its pipe ahead as its node.
/datum/unit_test/dock_pipe_device_ports/heat_exchanger_partner

/datum/unit_test/dock_pipe_device_ports/heat_exchanger_partner/Run()
	var/turf/site = clear_site()
	TEST_ASSERT_NOTNULL(site, "no clear site")
	var/obj/machinery/atmospherics/unary/heat_exchanger/B = place_device(/obj/machinery/atmospherics/unary/heat_exchanger, pipe_step(site, WEST), WEST)
	var/obj/machinery/atmospherics/unary/heat_exchanger/A = place_device(/obj/machinery/atmospherics/unary/heat_exchanger, site, EAST)
	stubs(site, EAST)
	A.atmos_init()
	TEST_ASSERT_EQUAL(A.partner, B, "the exchanger behind is its partner")
	check_ports(A, list(A.node), EAST)
