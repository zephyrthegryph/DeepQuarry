// Explicit every() phase/lane routing. The deadline still uses its owner's
// clock; only ready delivery moves to a kernel work item. No-option entries
// keep their original direct deadline delivery.
GLOBAL_LIST_EMPTY(every_dispatch_items) //: list(text = /datum/work_item/every_dispatch)

/proc/every_dispatch_needed(datum/entry/E) as num
	return !isnull(E.args["phase"]) || !isnull(E.args["lane"])

/proc/every_dispatch_item(datum/entry/E, default_phase = KERNEL_PHASE_P as num) as /datum/work_item/every_dispatch
	var/phase = isnull(E.args["phase"]) ? default_phase : E.args["phase"]
	var/lane = isnull(E.args["lane"]) ? LANE_SIMULATION : E.args["lane"]
	var/key = "[phase]:[lane]:[!isnull(kernel().test_now)]"
	var/datum/work_item/every_dispatch/W = GLOB.every_dispatch_items[key]
	if(!W || QDELETED(W))
		W = new(TYPE_PROC_REF(/datum/work_item/every_dispatch, perform), WORK_EVERY_TICK, phase = phase, lane = lane)
		GLOB.every_dispatch_items[key] = W
	if(!W.key || kernel().work_by_key[W.key] != W)
		kernel_register_work(/datum/work_item/every_dispatch, W)
	return W

/proc/every_dispatch_queue(datum/entry/E, handler /*: /proc|text */, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) as null
	PROC_SLOT(handler)
	var/list/captured = capture_args(arguments, TRUE)
	if(!captured)
		return
	every_dispatch_captured(E, handler, captured)

/proc/every_dispatch_captured(datum/entry/E, handler /*: /proc|text */, list/captured, default_phase = KERNEL_PHASE_P as num) as null
	PROC_SLOT(handler)
	var/datum/work_item/every_dispatch/W = every_dispatch_item(E, default_phase)
	rel_add(W, nameof(W.pending), new /datum/every_dispatch_row(handler, captured))
	W.wake()

/// One queued every() delivery: the global proc to call (a proc-ref slot field: New() fills it) and its captured arguments (capture_args()).
/datum/every_dispatch_row
	var/handler //: text|/proc|null
	var/list/captured //: list(list(text|path|/datum|num))

/datum/every_dispatch_row/New(handler /*: /proc|text */, list/captured /*: list(list(text|path|/datum|num)) */)
	PROC_SLOT(handler)
	src.handler = handler
	src.captured = captured

/datum/work_item/every_dispatch
	/// The queued deliveries (/datum/every_dispatch_row), oldest first.
	var/list/pending //: list(/datum/every_dispatch_row)
	/// Rows whose handler threw (each reported; the batch went on).
	var/row_faults = 0 as num

CAPABILITIES(/datum/work_item/every_dispatch)
	owns_many(nameof(pending), /datum/every_dispatch_row)

/datum/work_item/every_dispatch/item_key(owner_type /*: path */)
	return "[owner_type]:[phase]:[lane]:[test_owned]"

/datum/work_item/every_dispatch/owner()
	return src

/datum/work_item/every_dispatch/runnable(datum/owner, datum/member)
	return !!length(pending)

/datum/work_item/every_dispatch/perform(datum/owner, datum/member, dt as num)
	while(length(pending))
		var/datum/every_dispatch_row/row = rel_take(src, nameof(pending), member = pending[1])
		var/list/captured /*: list(list(text|path|/datum|num)) */ = row.captured
		// One row's runtime is that row's (a row is one firing of one holder's every()): it is reported and counted,
		// the batch goes on, and the shared item never faults or parks for it.
		// resolve_captured() counts the handles it nulled in a caller's scratch count: put back as timers do, so a row whose
		// holder is gone never leaks a count into whoever reads it next.
		var/saved_nulled = GLOB.handle_resolve_nulled
		try
			if(resolve_captured(captured[1], captured[2], TRUE))
				run_row(row.handler, captured[1])
		catch(var/exception/e)
			row_faults++
			report_caught_exception(e, "every() dispatch [key]: handler [row.handler] threw (row fault [row_faults]); the other rows run")
		GLOB.handle_resolve_nulled = saved_nulled
		if(KERNEL_OVER_BUDGET && length(pending))
			return STEP_YIELD
	return STEP_PARK

/// Calls one row's handler (the every() proc-ref slot) with its resolved arguments.
/datum/work_item/every_dispatch/proc/run_row(handler /*: /proc|text */, list/row_args) as null
	PLANNED_CALL_GLOBAL(handler)(arglist(row_args))
