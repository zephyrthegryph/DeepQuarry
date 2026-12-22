// Faults and parsing (doc/rewrite/final_api.html, section 2 "Faults, parsing and boot"; section 19 "E6").
//
//     var/datum/result/R = safe_call(PROC_REF(parse_it), text)       // a proc of the caller (src), or GLOBAL_PROC_REF(x)
//     if(R.ok) use(R.value) else log(R.error)
//
// safe_call() runs a proc and returns a /datum/result (ok, value, error) instead of letting a runtime escape. It is for code at a
// boundary that can fail by design (untrusted text, a file that may be absent, a call into a vendored library). The runtime is
// not logged: the caller decides what a failure means. Raw try/catch lives only inside the kernel, where it isolates a faulting
// handler; everything else calls this. try_parse_json() returns the parsed value, or null for malformed text.

/// What safe_call() returns.
/datum/result
	/// TRUE when the call returned; FALSE when it runtimed.
	var/ok = TRUE as num
	/// What the call returned.
	var/value //: json|path|/datum|/client|/file|list(/turf)|null
	/// The runtime's message ("name (file:line)") when it did not return.
	var/error as text|null

/// Calls `proc_ref` (a PROC_REF on the caller, or a GLOBAL_PROC_REF) with the remaining arguments and returns a /datum/result.
/proc/safe_call(proc_ref /*: /proc|text */, ...) as /datum/result
	PROC_SLOT(proc_ref)
	var/datum/result/R = new
	var/list/call_args = args.Copy(2)
	var/datum/target
	if(istext(proc_ref))
		var/callee/frame = callee?.caller
		target = frame?.src
		if(!target)
			CRASH("safe_call([proc_ref]): a PROC_REF needs a calling proc with a src; use GLOBAL_PROC_REF for a global proc")
	try
		// proc_ref is a proc-ref slot (a proc reference literal at every call: the proc_slots lint), so no guard: runtime/crates/type-infer
		// models the call at each safe_call() site.
		if(target)
			R.value = PLANNED_CALL(target, proc_ref)(arglist(call_args))
		else
			R.value = PLANNED_CALL_GLOBAL(proc_ref)(arglist(call_args))
	catch(var/exception/fault) // ALLOW(silent_catch): safe_call hands the fault back as a /datum/result: the caller decides what it means
		R.ok = FALSE
		R.value = null
		R.error = "[fault.name] ([fault.file]:[fault.line])"
	return R

/// safe_call() of a proc of `target` named at run time (a step name a prompt carries): through the guard (call_named_list()).
/proc/safe_call_named(datum/target, name as text, ...) as /datum/result
	RETURN_TYPE(/datum/result)
	var/datum/result/R = new
	var/list/call_args = args.Copy(3)
	try
		R.value = call_named_list(target, name, call_args)
	catch(var/exception/fault) // ALLOW(silent_catch): safe_call_named hands the fault back as a /datum/result, as safe_call() does
		R.ok = FALSE
		R.value = null
		R.error = "[fault.name] ([fault.file]:[fault.line])"
	return R

/// The parsed value of JSON `text`, or null when it is malformed (or empty).
/proc/try_parse_json(text as text) /*returns: json*/
	if(!istext(text) || !length(text))
		return null
	try
		return json_decode(text)
	catch(var/exception/fault) // ALLOW(silent_catch): malformed text is the expected failure: null says so
		return null
