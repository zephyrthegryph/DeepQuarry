// Dynamic utility connections, the DM half (doc/rewrite/proposals/local_grids.md, "Dock transaction and services"): a pipe built,
// removed or rebuilt on a docked face WHILE docked is matched again by the change itself (the port's own registration, vg_pipe_upsert and
// vg_pipe_remove), through the dock transaction's matching, and DM's joined ends follow (rust_pipe_dock_changed()); a republish of the same
// faces (a hull face republished after damage or repair) moves nothing. The dock is a page seam (vg_set_seam_links, the same transaction a
// berth uses) between the two ends of a clear floor run. The Rust half: verdigris/ffi/src/dock_tests.rs. No generated station.

/datum/unit_test/dock_utility_changes
	abstract_type = /datum/unit_test/dock_utility_changes

/// The seam owner these tests publish under (no map seam or grid uses it).
/datum/unit_test/dock_utility_changes/var/seam_owner = 7340033

/// Two simple pipes on `first` and `second` running along `heading`, joined to each other (a lone simple pipe removes itself) and published
/// to Rust as machines built in play are. Returns them in order.
/datum/unit_test/dock_utility_changes/proc/pipes_on(turf/first, turf/second, heading as num) as /list
	var/list/made = list()
	for(var/turf/T in list(first, second))
		var/obj/machinery/atmospherics/pipe/simple/P = allocate(/obj/machinery/atmospherics/pipe/simple/visible, T)
		P.set_dir(heading)
		P.init_dir()
		made += P
	for(var/obj/machinery/atmospherics/M as anything in made)
		M.atmos_init()
	atmos_test_publish_rust_pipenets(made)
	return made

/// The pipe ports a dock holds paired now, as Rust reports them, after the notice DM takes at the next frame.
/datum/unit_test/dock_utility_changes/proc/joined_now() as /list
	SSair.rust_pipe_dock_changed()
	return vg_pipe_dock_ends()

/// Builds, removes and rebuilds a pipe on the far end of a seam while it is published; returns the first thing that went wrong, or null.
/// The run's second floor ends the near line and its fifth starts the far one; the seam joins the near end's face to the far end's.
/datum/unit_test/dock_utility_changes/proc/exercise(list/run) as text
	var/turf/A = run[2]
	var/turf/B = run[5]
	var/heading = get_dir(run[1], run[2])
	var/list/near_line = pipes_on(run[1], A, heading)
	var/obj/machinery/atmospherics/pipe/simple/near = near_line[2]
	var/near_port = near.rust_pipe_port_ids?[1]
	if(!near_port)
		return "the near pipe has no Rust port"
	if(!near.leaking)
		return "the near line's end should be open before the dock"
	var/list/seam = list(A.x, A.y, A.z, heading, B.x, B.y, B.z, turn(heading, 180))
	var/list/published /*: list(num) */ = vg_set_seam_links(seam_owner, seam)
	var/revision = published[1]
	log_test("DOCK UTILITY: seam [A.x],[A.y],[A.z] -> [B.x],[B.y],[B.z] heading [heading] published at revision [revision]")
	if(revision <= 0)
		return "the seam was refused ([revision])"
	if(near_port in joined_now())
		return "a lone end paired with nothing"
	// Built while docked: the port's own registration pairs it across the seam.
	var/list/far_line = pipes_on(B, run[6], heading)
	var/obj/machinery/atmospherics/pipe/simple/far = far_line[1]
	var/far_port = far.rust_pipe_port_ids?[1]
	var/list/joined = joined_now()
	if(!(near_port in joined) || !(far_port in joined))
		return "a pipe built on the docked face did not pair: joined [json_encode(joined)], near [near_port], far [far_port]"
	if(!near.rust_dock_joined() || !far.rust_dock_joined())
		return "DM does not hold the new pair as joined"
	if(near.leaking)
		return "a joined end still vents"
	// A republish of the same faces keeps the pair as it is.
	var/list/republished /*: list(num) */ = vg_set_seam_links(seam_owner, seam)
	var/again = republished[1]
	if(again <= revision)
		return "the republish was refused ([again])"
	joined = joined_now()
	if(!(near_port in joined) || !(far_port in joined))
		return "a republish of the same faces split the pair"
	// Removed while docked: the pair goes with it, once.
	qdel(far)
	joined = joined_now()
	if(near_port in joined)
		return "the near end stayed paired after its partner was removed"
	if(near.rust_dock_joined() || !near.leaking)
		return "DM still holds the near end joined"
	// Rebuilt: paired again.
	var/obj/machinery/atmospherics/pipe/simple/tail = far_line[2]
	if(QDELETED(tail))
		return "the far line's other pipe went with the removed one"
	var/obj/machinery/atmospherics/pipe/simple/replacement = allocate(/obj/machinery/atmospherics/pipe/simple/visible, B)
	replacement.set_dir(heading)
	replacement.init_dir()
	replacement.atmos_init()
	tail.atmos_init()
	atmos_test_publish_rust_pipenets(list(replacement, tail))
	var/replacement_port = replacement.rust_pipe_port_ids?[1]
	joined = joined_now()
	if(!(near_port in joined) || !(replacement_port in joined))
		return "a replacement pipe did not pair: joined [json_encode(joined)]"
	// The seam removed: every pair splits.
	vg_set_seam_links(seam_owner, list())
	joined = joined_now()
	if((near_port in joined) || (replacement_port in joined))
		return "the pair outlived its seam"
	return null

/datum/unit_test/dock_utility_changes/pipe_built_removed_and_rebuilt_while_docked

/datum/unit_test/dock_utility_changes/pipe_built_removed_and_rebuilt_while_docked/Run()
	var/list/run = atmos_test_find_clear_pipe_run(6)
	TEST_ASSERT_NOTNULL(run, "no clear floor run")
	var/failure = exercise(run)
	// Whatever happened, the seam goes: no later test may meet it.
	vg_set_seam_links(seam_owner, list())
	SSair.rust_pipe_dock_changed()
	TEST_ASSERT_NULL(failure, failure)
	TEST_ASSERT(!length(SSair.rust_dock_ports), "no dock holds a pipe after the seam is gone")
