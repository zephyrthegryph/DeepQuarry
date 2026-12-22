/// Calls whose proc is named at run time (runtime/docs/typed_contracts.md section 9, change 6).
///
/// `call(D, name)` / `call(path)` with a name or path the code computes is the one shared dispatch path below; a raw one is refused by the
/// `open_call` lint (rule `unguarded`). The guard admits a name only when the code takes a proc of that name as a value (a `PROC_REF()`,
/// `TYPE_PROC_REF()`, `GLOBAL_PROC_REF()`, a literal `call(o, "x")` / `hascall(o, "x")`: the generated `callable_procs()`), and a
/// proc or verb path only when the code writes that path as a value (`callable_paths()`),
/// and an argument only when it fits the declared type of the parameter it lands in (null always fits; an untyped
/// parameter takes anything). Anything else is a hard refusal with a logged runtime, never a silent coerce, so
/// `runtime/crates/type-infer` reads a guarded call as reaching only those procs with those arguments.
/// A call whose proc is a literal (`call(D, PROC_REF(x))`, `call(D, "set_[v]")`) needs no guard: its targets are known.

/// `call(target, name)(arguments...)` through the guard.
/proc/call_named(datum/target, name, ...) /*returns: call(target,name)*/
	var/list/arguments = args.Copy(3)
	var/signature = named_call_signature(target, name) // the hot path: one cached lookup; named_call_admit() only to refuse
	if(istext(signature) || (length(arguments) && named_call_argument_refusal(name, signature, arguments)))
		named_call_admit(target, name, arguments)
	return call(target, name)(arglist(arguments))

/// `call(target, name)(arglist(arguments))` through the guard. `arguments` holds positional values only.
/proc/call_named_list(datum/target, name as text, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: call(target,name)*/
	if(isnull(arguments))
		arguments = list()
	var/signature = named_call_signature(target, name) // as call_named()
	if(istext(signature) || (length(arguments) && named_call_argument_refusal(name, signature, arguments)))
		named_call_admit(target, name, arguments)
	return call(target, name)(arglist(arguments))

/// `call(proc_path)(arglist(arguments))` of a global proc through the guard: a path the code writes as a value (`GLOBAL_PROC_REF()`),
/// each argument fitting its parameter. `arguments` holds positional values only.
/proc/call_global_named(proc_path /*: /proc */, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: global(proc_path)*/
	if(isnull(arguments))
		arguments = list()
	if(istext(proc_path))
		CRASH("call_global_named(): [proc_path] is a name, not a proc path")
	named_call_admit(null, proc_path, arguments)
	return call(proc_path)(arglist(arguments))

/// An admin's call (Call Proc, SDQL): any proc of the receiver. Arguments go only to a proc the code takes as a value
/// (checked as above); with arguments for any other proc the call is refused, never run with its arguments dropped.
/// The admin's entry asks `named_call_admin_refusal()` first and shows the reason; this refuses the same calls.
/proc/call_named_admin(datum/target, name as text, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: call(target,name)*/
	if(isnull(arguments))
		arguments = list()
	var/refusal = named_call_admin_refusal(target, name, arguments)
	if(refusal)
		CRASH(refusal)
	return call(target, name)(arglist(arguments))

/// An admin's call of a global proc by path (`/proc/x`): arguments only to a global proc the code takes as a value.
/proc/call_global_admin(proc_path /*: path */, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: global(proc_path)*/
	if(isnull(arguments))
		arguments = list()
	var/refusal = named_call_admin_refusal(null, proc_path, arguments, TRUE)
	if(refusal)
		CRASH(refusal)
	return call(proc_path)(arglist(arguments))

/// Why an admin's call is refused (null: it may run). With no arguments any proc runs; with arguments only a proc the code
/// takes as a value, each argument fitting its parameter.
/proc/named_call_admin_refusal(datum/target, name as text, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */, global_proc = FALSE as num) as text
	if(global_proc && istext(name))
		return "[name] is not a proc path"
	if(!length(arguments))
		return null
	if(global_proc || !istext(name))
		if(isnull(callable_paths(name)))
			return "[name] takes no arguments from an admin's call: no code takes it as a value, so its parameters have no checked types. Call it without arguments, or name it in code (GLOBAL_PROC_REF)"
	else if(isnull(callable_procs(name)))
		return "[name] takes no arguments from an admin's call: no code takes it as a value, so its parameters have no checked types. Call it without arguments, or name it in code (PROC_REF)"
	return named_call_refusal(target, name, arguments)

/// The guard: refuses (a logged runtime) what `named_call_refusal()` names.
/// The tables' answer is one lookup per call (named_call_signature()); only arguments are checked each time.
/proc/named_call_admit(datum/target, name, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) as null
	var/signature = named_call_signature(target, name)
	if(istext(signature))
		CRASH(signature)
	if(length(arguments))
		var/refusal = named_call_argument_refusal(name, signature, arguments)
		if(refusal)
			CRASH(refusal)

/// Why a call named at run time is refused (null: it may run): a name no code takes as a value, a proc path no code writes as
/// a value, a receiver with no proc of that name, a named argument, an argument that does not fit its parameter's declared type.
/proc/named_call_refusal(datum/target, name /*: /proc|text */, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) as text
	var/signature = named_call_signature(target, name)
	if(istext(signature))
		return signature
	return named_call_argument_refusal(name, signature, arguments)

/// What the tables say of `name` on `target`'s type: its parameters' checks (a list; empty when none is typed) or the refusal (a text).
/// Worked out once per (type, name) or proc path: the tables and the types do not change while the world runs, so the answer is the
/// same on every call (the hot dispatchers call a few names on many instances of a few types).
/proc/named_call_signature(datum/target, name /*: /proc|text */) /*returns: text|list(text|path|null)*/
	// Plain lists: a proc path is no alist key.
	var/static/list/by_path /*: list(/proc|text = text|list(text|path|null)) */ = list()
	var/static/list/by_type /*: list(path|text = list(text = text|list(text|path|null))) */ = list()
	if(!istext(name)) // a proc path (`ispath()` is false for one)
		var/path_result /*: text|list(text|path|null) */ = by_path[name]
		if(isnull(path_result))
			var/list/path_params = callable_paths(name)
			path_result = isnull(path_params) ? "call_named(): [name] is not a proc path any code writes as a value" : named_call_checks(path_params)
			by_path[name] = path_result
		return path_result
	var/type_key = target ? target.type : "null"
	var/list/names /*: list(text = text|list(text|path|null)) */ = by_type[type_key]
	if(isnull(names))
		names = list()
		by_type[type_key] = names
	var/signature /*: text|list(text|path|null) */ = names[name]
	if(!isnull(signature))
		return signature
	var/list/rows = callable_procs(name)
	if(isnull(rows))
		signature = "call_named(): [name] is not a proc any code takes as a value (PROC_REF); refused on [target?.type]"
	else
		for(var/i in 1 to length(rows) step 2)
			if(istype(target, rows[i]))
				signature = named_call_checks(rows[i + 1])
				break
		if(isnull(signature))
			signature = "call_named(): [target?.type] has no proc [name]; refused"
	names[name] = signature
	return signature

/// A table row's parameter checks, or an empty list when no parameter is typed (the arguments then need no check but the named one).
/proc/named_call_checks(list/params) as /list /*returns: list(text|path|null)*/
	for(var/want in params)
		if(want)
			return params
	return list()

/// Each positional argument against the declared type of its parameter (null in `params`: untyped, not checked).
/proc/named_call_argument_refusal(name, list/params, list/arguments /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) as text
	var/n = length(arguments)
	for(var/j in 1 to n)
		var/value = arguments[j]
		if(istext(value) && !isnull(arguments[value]))
			return "call_named(): [name] was given a named argument ([value]); a call named at run time takes positional arguments only"
		if(j > length(params) || isnull(value))
			continue
		var/want = params[j]
		if(want && !istype(value, want))
			var/datum/given = value
			return "call_named(): argument [j] of [name] is [value] ([isdatum(value) ? given.type : "not a datum"]), not a [want]; refused"
	return null
