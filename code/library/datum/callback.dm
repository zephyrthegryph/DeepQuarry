/*
	USAGE:

		var/datum/callback/C = new(object|null, /proc/type/path|"procstring", arg1, arg2, ... argn)
		Deferred calls are after(owner, delay, proc, with = list(args...)), not callbacks.

		Note: proc strings can only be given for datum proc calls, global procs must be proc paths
		Also proc strings are strongly advised against because they don't compile error if the proc stops existing
		See the note on proc typepath shortcuts

	INVOKING THE CALLBACK:
		var/result = C.Invoke(args, to, add) //additional args are added after the ones given when the callback was created
		OR
		var/result = C.InvokeAsync(args, to, add) //Sleeps will not block, returns . on the first sleep (then continues on in the "background" after the sleep/block ends), otherwise operates normally.
		OR
		INVOKE_ASYNC(<CALLBACK args>) to immediately create and call InvokeAsync

	PROC TYPEPATH SHORTCUTS (these operate on paths, not types, so to these shortcuts, datum is NOT a parent of atom, etc...)

		global proc while in another global proc:
			.procname
			Example:
				CALLBACK(GLOBAL_PROC, GLOBAL_PROC_REF(some_proc_here))

		proc defined on current(src) object (when in a /proc/ and not an override) OR overridden at src or any of it's parents:
			.procname
			Example:
				CALLBACK(src, PROC_REF(some_proc_here))

		when the above doesn't apply:
			PROC_REF(procname)
			Example:
				CALLBACK(src,

		proc defined on a parent of a some type:
			Example: TYPE_PROC_REF(/some/type, some_proc_here))

		Other wise you will have to do the full typepath of the proc (/type/of/thing/proc/procname)
*/

/datum/callback
	parent_type = /datum/actor_callback
	/// Receiver for non-global callbacks (a relation view, so a deleted target reads null
	/// and nothing is called). Read with target_object().
	var/datum/object
	var/global_target = FALSE as num
	var/delegate //: text|/proc|null
	var/list/arguments //: list(json|path|/datum|/client|/file|/icon|/proc)
	/// The mob whose usr the call runs as: a relation view.
	var/mob/user

/datum/callback/New(thingtocall /*: /datum */, proctocall /*: /proc|text */, ...)
	PROC_SLOT(proctocall)
	global_target = !thingtocall || thingtocall == GLOBAL_PROC
	if (!global_target)
		rel_set(src, nameof(object), thingtocall)
	delegate = proctocall
	if (length(args) > 2)
		arguments = args.Copy(3)
	var/mob/actor = input_actor() // the native input's acting mob, captured so a later Invoke runs as it
	if(actor)
		rel_set(src, nameof(user), actor)

/world/proc/ImmediateInvokeAsync(thingtocall /*: /datum/SDQL2_query|/datum/asset/spritesheet_batched|/datum/material_service */, proctocall as text, ...) as null
	PROC_SLOT(proctocall)
	set waitfor = FALSE // ALLOW(scheduler): INVOKE_ASYNC primitive (goes with the last INVOKE_ASYNC caller)

	if (!thingtocall)
		return

	var/list/calling_arguments = length(args) > 2 ? args.Copy(3) : null

	if (thingtocall == GLOBAL_PROC) // proctocall is a proc-ref slot: no guard
		PLANNED_CALL_GLOBAL(proctocall)(arglist(calling_arguments))
	else
		PLANNED_CALL(thingtocall, proctocall)(arglist(calling_arguments))

/datum/callback/proc/Invoke(...) /*returns: json|path|/datum|/client*/
	if(!input_actor())
		var/mob/M = user
		if(M)
			return world.PushUsr(M, src)

	var/object = target_object()
	if (!object)
		return

	var/list/calling_arguments = arguments
	if (length(args))
		if (length(arguments))
			calling_arguments = calling_arguments + args //not += so that it creates a new list so the arguments list stays clean
		else
			calling_arguments = args
	// delegate is a proc-ref slot field (filled only by New()'s slot: the proc_slots lint), so no guard.
	if (object == GLOBAL_PROC)
		return PLANNED_CALL_GLOBAL(delegate)(arglist(calling_arguments))
	return PLANNED_CALL(object, delegate)(arglist(calling_arguments))

//copy and pasted because fuck proc overhead
/datum/callback/proc/InvokeAsync(...) /*returns: json|path|/datum|/client*/
	set waitfor = FALSE // ALLOW(scheduler): InvokeAsync primitive (goes with the last async caller)

	if(!input_actor())
		var/mob/M = user
		if(M)
			return world.PushUsr(M, src)

	var/object = target_object()
	if (!object)
		return

	var/list/calling_arguments = arguments
	if (length(args))
		if (length(arguments))
			calling_arguments = calling_arguments + args //not += so that it creates a new list so the arguments list stays clean
		else
			calling_arguments = args
	// delegate is a proc-ref slot field (filled only by New()'s slot: the proc_slots lint), so no guard.
	if (object == GLOBAL_PROC)
		return PLANNED_CALL_GLOBAL(delegate)(arglist(calling_arguments))
	return PLANNED_CALL(object, delegate)(arglist(calling_arguments))

// Makes a call in the context of a different usr
// Use sparingly
/world/proc/PushUsr(mob/M, datum/callback/CB) /*returns: json|path|/datum|/client*/
	return with_actor_callback(M, CB)

/// GLOBAL_PROC, the datum this callback calls, or null once that datum is deleted.
/datum/callback/proc/target_object() /*returns: text|/datum*/
	if(global_target)
		return GLOBAL_PROC
	return object

/datum/callback/invoke_actor(...)
	return Invoke(arglist(args))

CAPABILITIES(/datum/callback)
	ref_one(nameof(object))
	ref_one(nameof(user))
