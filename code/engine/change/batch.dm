// Atomic publication of a synchronous setter cohort. Values are written by
// their real setters; observers see the completed cohort at the outer boundary.
// Queue rows contain weak handles and scalar keys only, never datum receivers.
GLOBAL_VAR_INIT(state_batch_depth, 0) //: num|null
GLOBAL_VAR_INIT(state_batch_flushing, FALSE) //: num|null
GLOBAL_ALIST(state_batch_pending) /* null while nothing is queued: test the var, never length() (an alist's length counts its keys) */ //: alist(num|text = list(text = tuple(text|null,num,num)))

/// Run one synchronous writer. Nested batches share the same publication queue.
/// A failed writer's completed mutations still publish before its fault propagates.
/proc/state_batch(datum/holder, writer as text, list/arguments = null, relations = FALSE as num) /*returns: call(holder,writer)*/
	SHOULD_NOT_SLEEP(TRUE)
	OP_PURE_GUARD("a state publication batch began")
	if(!holder || QDELING(holder))
		return
	GLOB.state_batch_depth++
	if(relations)
		rel_write_batch_begin()
	try
		. = call_named_list(holder, writer, arguments || list())
	catch(var/exception/fault)
		try
			state_batch_end(relations)
		catch(var/exception/delivery_fault)
			report_caught_exception(delivery_fault, "State batch publication failed while preserving its writer fault")
		throw fault
	state_batch_end(relations)

/// Framework-only boundary paired by state_batch(); callers use the wrapper.
/proc/state_batch_end(relations = FALSE as num) as null
	if(relations)
		try
			rel_write_batch_commit()
		catch(var/exception/fault)
			try
				state_batch_end(FALSE)
			catch(var/exception/delivery_fault)
				report_caught_exception(delivery_fault, "State publication failed while preserving a relation publication fault")
			throw fault
	if(GLOB.state_batch_depth <= 0)
		CRASH("unbalanced state publication batch")
	GLOB.state_batch_depth--
	if(!GLOB.state_batch_depth && !GLOB.state_batch_flushing)
		state_batch_flush()

/// Preserve the actual key and all its channel bits once per receiver/cohort.
/proc/state_batch_queue(datum/receiver, channel as num, key as text, key_delivered = FALSE as num) as null
	var/handle = handle_of(receiver)
	var/list/record = ALAZYACCESS(GLOB.state_batch_pending, handle)
	if(!record)
		record = list()
		ALAZYSET(GLOB.state_batch_pending, handle, record)
	var/token = isnull(key) ? "all" : "key:[key]"
	var/list/change = record[token]
	if(!change)
		change = list(key, 0, key_delivered)
		record[token] = change
	change[2] |= channel
	if(!key_delivered)
		change[3] = FALSE

/// Continue delivering the cohort after a receiver faults, then rethrow the
/// first fault with all framework flags restored. A nested writer queues the
/// next cohort; it never replaces the delivery currently being iterated.
/proc/state_batch_flush() as null
	SHOULD_NOT_SLEEP(TRUE)
	if(GLOB.state_batch_flushing || GLOB.state_batch_depth)
		return
	GLOB.state_batch_flushing = TRUE
	var/exception/first_fault
	while(GLOB.state_batch_pending)
		var/alist/cohort = GLOB.state_batch_pending
		GLOB.state_batch_pending = null
		for(var/handle in cohort)
			var/list/record = cohort[handle]
			for(var/token in record)
				var/datum/receiver = handle_get(handle)
				if(!receiver || QDELING(receiver))
					break
				var/list/change = record[token]
				var/prior_pure_depth = GLOB.op_pure_depth
				var/prior_output_depth = GLOB.derived_evaluating
				try
					state_changed(receiver, change[2], change[1], change[3])
				catch(var/exception/fault)
					GLOB.op_pure_depth = prior_pure_depth
					GLOB.derived_evaluating = prior_output_depth
					if(first_fault)
						report_caught_exception(fault, "Additional state batch publication fault")
					else
						first_fault = fault
	GLOB.state_batch_flushing = FALSE
	if(first_fault)
		throw first_fault

/// Synchronous gameplay commit. Register each inverse before its first write.
/// The writer receives the undo stack first. Refusal or a fault unwinds inside
/// the publication boundary. Irreversible effects belong after success.
/proc/state_transaction(datum/holder, writer as text, list/arguments = null) as num
	PROC_SLOT(writer)
	return !!state_batch(holder, TYPE_PROC_REF(/datum, run_state_transaction), list(writer, arguments), TRUE)

/proc/state_undo(list/undo, datum/owner, restore as text, list/arguments = null) as null
	PROC_SLOT(restore)
	undo += list(list(owner, restore, arguments))

/datum/proc/run_state_transaction(writer as text, list/arguments) as num
	SHOULD_NOT_SLEEP(TRUE)
	PROC_SLOT(writer)
	var/list/undo /*: list(list(/datum|text|list|null)) */ = list()
	var/exception/failure
	try
		if(call_named_list(src, writer, list(undo) + (arguments || list())))
			return TRUE
	catch(var/exception/fault)
		failure = fault
	for(var/i = length(undo), i >= 1, i--)
		var/list/inverse = undo[i]
		try
			var/datum/owner = inverse[1]
			if(QDELETED(owner))
				CRASH("Transaction lost its rollback owner")
			call_named_list(owner, inverse[2], inverse[3])
		catch(var/exception/rollback_fault)
			if(failure)
				report_caught_exception(rollback_fault, "Gameplay transaction rollback failed")
			else
				failure = rollback_fault
	if(failure)
		throw failure
	return FALSE
