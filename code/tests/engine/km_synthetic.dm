// Kernel measurement: synthetic player input for the benchmarks and the tests.
//
// A benchmark world has no clients, so nothing would ever record input latency. These drive the real paths: a
// click goes through the real /atom/Click (the router's stamps), a verb through the real input inbox
// (input_submit() and the phase K drain), so what the meter records is what a player's input would.
// Compiled into test and benchmark builds only (code/tests/_tests.dm).

GLOBAL_DATUM_INIT(km_synthetic, /datum/km_synthetic, new)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/km_synthetic)
/// The target of synthetic verbs.
/datum/km_synthetic
	/// Synthetic verbs that have run.
	var/verbs_run = 0

/datum/km_synthetic/proc/verb_noop() as null
	verbs_run++

/// `user` clicks `target` as if a client had: /atom/Click under its own usr. The user is restored after.
/proc/km_synthetic_click(mob/user, atom/target) as null
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(target, get_turf(target), "mapwindow.map", ""))

/// A no-op input in the synthetic lane.
/datum/input_event/synthetic
	driven = TRUE
	rate_limited = FALSE

/datum/input_event/synthetic/lane_key()
	return GLOB.km_synthetic

/datum/input_event/synthetic/resolve()
	GLOB.km_synthetic.verb_noop()
	return null

/// Queues a no-op input in the inbox the way one sent while the tick is busy is, whatever the usage now.
/proc/km_synthetic_verb() as null
	input_force_room(FALSE)
	input_submit(new /datum/input_event/synthetic)
	input_force_room(null)

// BYOND's own input procs of an atom, as global procs a test runs under with_actor(): a builtin /atom proc is not a proc reference the
// native compiler captures (TYPE_PROC_REF(/atom, Click)), a global proc is.
/proc/test_input_Click(atom/A, location /*: /atom|text */, control as text, params as text)
	return A.Click(location, control, params)

/proc/test_input_DblClick(atom/A, location /*: /atom|text */, control as text, params as text)
	return A.DblClick(location, control, params)

/proc/test_input_MouseEntered(atom/A, location /*: /atom|text */, control as text, params as text)
	return A.MouseEntered(location, control, params)

/proc/test_input_MouseExited(atom/A, location /*: /atom|text */, control as text, params as text)
	return A.MouseExited(location, control, params)

/proc/test_input_MouseDown(atom/A, location /*: /atom|text */, control as text, params as text)
	return A.MouseDown(location, control, params)

/proc/test_input_MouseDrop(atom/A, over /*: /atom */, src_location /*: /atom|text */, over_location /*: /atom|text */, src_control as text, over_control as text, params as text)
	return A.MouseDrop(over, src_location, over_location, src_control, over_control, params)

/proc/test_input_MouseWheel(atom/A, delta_x, delta_y, location /*: /atom|text */, control as text, params as text)
	return A.MouseWheel(delta_x, delta_y, location, control, params)

