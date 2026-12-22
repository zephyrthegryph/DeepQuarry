// The DM half of docked pipes (doc/rewrite/proposals/local_grids.md, "Dock transaction and services", Pipes): a port registers its
// turf and socket with itself (rust_pipe_port_socket()), node discovery reads stored neighbours (pipe_step()), never a turf a dock
// seam resolves to, and an end the dock holds paired is joined, not open (rust_apply_dock_ends()). The pairing itself is Rust's dock
// transaction (verdigris/ffi/src/dock_tests.rs). No generated station: a clear floor run of the test map.

/datum/unit_test/dock_pipe_ends
	abstract_type = /datum/unit_test/dock_pipe_ends

/// A line of two simple pipes on `run`'s second and third floors, running along the run, joined and published to Rust: both outer
/// ends open. Returns the two pipes.
/datum/unit_test/dock_pipe_ends/proc/pipe_pair_on(list/run, path = /obj/machinery/atmospherics/pipe/simple/visible) as /list
	var/heading = get_dir(run[1], run[2])
	var/list/made = list()
	for(var/i in 2 to 3)
		var/obj/machinery/atmospherics/pipe/simple/P = allocate(path, run[i])
		P.set_dir(heading)
		P.init_dir()
		made += P
	for(var/obj/machinery/atmospherics/M as anything in made)
		M.atmos_init()
	atmos_test_publish_rust_pipenets(made)
	return made

/// A port's socket is its open directions, its layer and its family; a valve's two ports open where its nodes were found.
/datum/unit_test/dock_pipe_ends/socket_matches_discovery

/datum/unit_test/dock_pipe_ends/socket_matches_discovery/Run()
	var/list/run = atmos_test_find_clear_pipe_run(4)
	TEST_ASSERT_NOTNULL(run, "no clear floor run")
	var/list/pipes = pipe_pair_on(run, /obj/machinery/atmospherics/pipe/simple/visible/supply)
	var/obj/machinery/atmospherics/pipe/simple/A = pipes[1]
	var/expected = VG_PIPE_SOCKET_PLACED | A.initialize_directions | (PIPING_LAYER_SUPPLY << VG_PIPE_SOCKET_LAYER_SHIFT) | (CONNECT_TYPE_SUPPLY << VG_PIPE_SOCKET_FAMILY_SHIFT)
	TEST_ASSERT_EQUAL(A.rust_pipe_port_socket(1), expected, "a supply pipe's socket")
	TEST_ASSERT(A.rust_pipe_port_dirs(1) & get_dir(run[2], run[3]), "the pipe opens towards its neighbour")
	// A valve beside a regular pipe, on a run of its own (the supply pipes above do not join a regular valve): each port opens towards
	// the node it found.
	var/list/valve_run = atmos_test_find_clear_pipe_run(2)
	TEST_ASSERT_NOTNULL(valve_run, "no clear floor run for the valve")
	var/heading = get_dir(valve_run[1], valve_run[2])
	var/obj/machinery/atmospherics/pipe/simple/feed = allocate(/obj/machinery/atmospherics/pipe/simple/visible, valve_run[1])
	feed.set_dir(heading)
	feed.init_dir()
	var/obj/machinery/atmospherics/valve/V = allocate(/obj/machinery/atmospherics/valve, valve_run[2])
	V.set_dir(heading)
	V.init_dir()
	V.atmos_init()
	TEST_ASSERT(V.node1 || V.node2, "the valve found no node")
	for(var/index in 1 to 2)
		var/obj/machinery/atmospherics/node = index == 1 ? V.node1 : V.node2
		if(node)
			TEST_ASSERT_EQUAL(V.rust_pipe_port_dirs(index), get_dir(V, node), "valve port [index] opens towards its node")
	TEST_ASSERT_EQUAL(V.rust_pipe_port_dirs(1) | V.rust_pipe_port_dirs(2), V.initialize_directions, "the valve's two ports cover its directions")
	TEST_ASSERT_EQUAL(V.rust_pipe_port_socket(3), 0, "a port that does not exist opens nowhere")

/// Discovery reads the stored neighbour: the turf beside it on the map, null past the map's edge.
/datum/unit_test/dock_pipe_ends/discovery_reads_stored_neighbours

/datum/unit_test/dock_pipe_ends/discovery_reads_stored_neighbours/Run()
	var/list/run = atmos_test_find_clear_pipe_run(2)
	TEST_ASSERT_NOTNULL(run, "no clear floor run")
	var/turf/T = run[1]
	for(var/direction in GLOB.cardinal)
		var/dx = ((direction & EAST) ? 1 : 0) - ((direction & WEST) ? 1 : 0)
		var/dy = ((direction & NORTH) ? 1 : 0) - ((direction & SOUTH) ? 1 : 0)
		TEST_ASSERT_EQUAL(pipe_step(T, direction), locate(T.x + dx, T.y + dy, T.z), "pipe_step [direction] is the stored neighbour")
	TEST_ASSERT_EQUAL(pipe_step(run[1], get_dir(run[1], run[2])), run[2], "the run's next floor")
	TEST_ASSERT_NULL(pipe_step(locate(1, 1, T.z), WEST), "nothing past the map's edge")
	TEST_ASSERT_NULL(pipe_step(T, 0), "no direction, no neighbour")

/// An open end leaks; while the dock holds it paired it is joined and stops; split again, it leaks again. Only the paired pipe changes.
/datum/unit_test/dock_pipe_ends/joined_end_does_not_leak

/datum/unit_test/dock_pipe_ends/joined_end_does_not_leak/Run()
	var/list/run = atmos_test_find_clear_pipe_run(4)
	TEST_ASSERT_NOTNULL(run, "no clear floor run")
	var/list/pipes = pipe_pair_on(run)
	var/obj/machinery/atmospherics/pipe/simple/A = pipes[1]
	var/obj/machinery/atmospherics/pipe/simple/B = pipes[2]
	TEST_ASSERT(A.leaking && B.leaking, "both lines end open")
	TEST_ASSERT(A.rust_pipe_port_ids?[1], "the pipe has a Rust port")
	var/alist/held = SSair.rust_dock_ports
	SSair.rust_apply_dock_ends(list(A.rust_pipe_port_ids[1]))
	TEST_ASSERT(A.rust_dock_joined(), "the paired end is joined")
	TEST_ASSERT(!A.leaking, "a joined end does not vent")
	TEST_ASSERT(B.leaking, "the unpaired pipe still vents")
	SSair.rust_apply_dock_ends(list())
	TEST_ASSERT(!A.rust_dock_joined(), "split")
	TEST_ASSERT(A.leaking, "split, the open end vents again")
	// The notice path: Rust reports what the docks hold now (none here) and the wrappers commit.
	SSair.rust_apply_dock_ends(list(A.rust_pipe_port_ids[1]))
	SSair.rust_pipe_dock_changed()
	TEST_ASSERT(!length(SSair.rust_dock_ports), "no dock holds a pipe on the test map")
	TEST_ASSERT(A.leaking, "and the end is open again")
	var/list/restore /*: list(num) */ = list()
	for(var/port in held)
		restore += port
	SSair.rust_apply_dock_ends(restore)
