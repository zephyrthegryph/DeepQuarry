// Phase 4 of the destroy transaction: relations and ownership (doc/rewrite/ownership.md).
//
// Every object-typed var is exactly one of own / shared / proto / relation, declared next to its
// type (code/defines/engine/ownership.dm). The ownership framework (code/datums/ownership/) does the
// work; this file is the transaction's entry point and the lifecycle report channel.

/// Runs in the destroy transaction just before phase 4 (links) nulls, deletes and
/// unlinks the declared vars: the place for teardown that must still read them
/// (a holder ending its busy state, a hologram handing bellies back to its master,
/// a projectile drawing its tracers from owned beam segments). Must not sleep.
/datum/proc/lifecycle_prerelease() as null
	return

/// Phase 4 (doc/rewrite/lifecycle.md sec 2): the slot memberships (their on_unlink hooks), the watches (the OM
/// core), the sparse declared links, then owned values by policy, then REF views on both ends.
/proc/lifecycle_clear_links(datum/D) as null
	entity_slot_teardown(D)
	if(D.sched_rec)
		entity_teardown_links(D)
	if(D.rx?.link_ends)
		link_teardown(D) // sparse declared links (code/engine/declare/link_state.dm): both ends told, the other end's policy applied
	if(GLOB.lifecycle_trace_depth)
		log_world("LIFECYCLE_TRACE: [D.type] [ref(D)] links: om teardown done")
	// The scheduler record is an owned value (records.dm): it is let go here, before the owned values are disposed of, so the ownership teardown
	// finds the var empty and never deletes the record (a record is dropped, not qdel()ed; its slot is released here).
	if(D.sched_rec)
		entity_teardown_rest(D)
	own_teardown(D)
	if(GLOB.lifecycle_trace_depth)
		log_world("LIFECYCLE_TRACE: [D.type] [ref(D)] links: owned values done")
	rel_teardown(D)
	if(GLOB.lifecycle_trace_depth)
		log_world("LIFECYCLE_TRACE: [D.type] [ref(D)] links: relation views done")

/// While a list, lifecycle framework reports (ownership cycles, leaks) are
/// appended here instead of raised as runtimes (unit tests of the checks).
GLOBAL_VAR(lifecycle_report_capture) //: list(text)|null

/// Reports a lifecycle framework violation: a stack_trace (a runtime, so a
/// test run fails), or into GLOB.lifecycle_report_capture while a test
/// captures. Each distinct message is reported once per round.
/proc/lifecycle_report(message as text) as null
	var/list/capture /*: list(text) */ = GLOB.lifecycle_report_capture
	if(islist(capture))
		capture += message
		return
	var/static/list/reported /*: list(text = num) */ = list()
	if(reported[message])
		return
	reported[message] = TRUE
	stack_trace(message)

