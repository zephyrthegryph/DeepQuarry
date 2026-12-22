
GLOBAL_DATUM_INIT(AdminProcCallHandler, /mob/proccall_handler, new())
GLOBAL_PROTECT(AdminProcCallHandler)

/// Used to handle proccalls called indirectly by an admin (e.g. tgs, circuits).
/// Has to be a mob because IsAdminAdvancedProcCall() checks usr, which is a mob variable.
/// So usr is set to this for any proccalls that don't have any usr mob/client to refer to.
/mob/proccall_handler
	name = "ProcCall Handler"
	desc = "If you are seeing this, tell a coder."

	var/list/callers = list() //: list(/client|/mob|num)

	invisibility = INVISIBILITY_ABSTRACT
	density = FALSE

/// Adds a caller.
/mob/proccall_handler/proc/add_caller(caller_name /*: /client|/mob|num */) as null
	callers += caller_name
	name = "[initial(name)] ([callers.Join(") (")])"

/// Removes a caller.
/mob/proccall_handler/proc/remove_caller(caller_name /*: /client|/mob|num */) as null
	callers -= caller_name
	name = "[initial(name)] ([callers.Join(") (")])"

CAPABILITIES(/mob/proccall_handler)
	setup(PROC_REF(become_handler), mapload = TRUE)

/// The first one made is the handler; a second one is discarded.
/mob/proccall_handler/proc/become_handler(mapload as num) as num
	if(GLOB.AdminProcCallHandler && GLOB.AdminProcCallHandler != src)
		return INITIALIZE_HINT_QDEL
	GLOB.AdminProcCallHandler = src

/mob/proccall_handler/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	if(GLOB.AdminProcCallHandler != src)
		return ..()
	return FALSE

/mob/proccall_handler/vv_topic_allowed(mob/user)
	return GLOB.AdminProcCallHandler != src && ..()

/mob/proccall_handler/CanProcCall(procname as text)
	if(GLOB.AdminProcCallHandler != src)
		return ..()
	return FALSE

// Shit will break if this is allowed to be deleted
// The global proc-call handler refuses deletion unless forced.
/mob/proccall_handler/lifecycle_keep(force as num)
	if(force || GLOB.AdminProcCallHandler != src)
		return FALSE
	stack_trace("Attempted deletion on [type] - [name], aborting.")
	return TRUE

/**
 * Handles a userless proccall, used by circuits.
 *
 * Arguments:
 * * user - a string used to identify the user
 * * target - the target to proccall on
 * * proc - the proc to call
 * * arguments - any arguments
 */
/proc/HandleUserlessProcCall(user as num, datum/target, procname as text, list/arguments) /*returns: dispatch(target,procname)*/
	if(IsAdminAdvancedProcCall())
		return
	var/mob/proccall_handler/handler = GLOB.AdminProcCallHandler
	handler.add_caller(user)
	. = with_actor(handler, GLOBAL_PROC, GLOBAL_PROC_REF(WrapAdminProcCall), list(target, procname, arguments))
	handler.remove_caller(user)

/**
 * Handles a userless sdql, used by circuits and tgs.
 *
 * Arguments:
 * * user - a string used to identify the user
 * * query_text - the query text
 */
/proc/HandleUserlessSDQL(user /*: /mob|/client */, query_text) as /list /*returns: list(text)*/
	if(IsAdminAdvancedProcCall())
		return
	var/mob/proccall_handler/handler = GLOB.AdminProcCallHandler
	handler.add_caller(user)
	. = with_actor(handler, GLOBAL_PROC, GLOBAL_PROC_REF(userless_sdql_query), list(query_text, user, handler))
	handler.remove_caller(user)

/// The query of HandleUserlessSDQL(), run as the handler (`world` is no datum, so the guarded call cannot name its proc).
/proc/userless_sdql_query(query_text as text, user as text, mob/proccall_handler/handler) as /list /*returns: list(text)*/
	return world.SDQL2_query(query_text, user, user, handler)

ADMIN_VERB(advanced_proc_call, R_DEBUG, "Advanced ProcCall", "Call a proc on any datum in the server.", ADMIN_CATEGORY_DEBUG_GAME)
	user.callproc_blocking()

/// Asks for a target, proc and arguments, then calls it.
/client/proc/callproc_blocking() as null
	if(!admin_require(src, R_DEBUG, "callproc.blocking"))
		return
	ask_admin(/datum/ask_sequence/admin/callproc, null)

/// A proc call asked for: the target (or none), the proc and the arguments. `want_result`: the call's return value is the sequence's result (View Variables'
/// "proc call" value).
/datum/ask_sequence/admin/callproc
	var/want_result = FALSE as num
	var/targetselected = FALSE as num
	var/procname as text|null
	var/procpath as text|null
	var/proctype as text|null

/datum/ask_sequence/admin/callproc/initial_steps()
	return list(
		question_step("owned", /datum/prompt/choice, question = "Proc owned by something?", choices = list("Yes","No"), buttons = TRUE),
		ask_call(TYPE_PROC_REF(/client, callproc_ask_target)),
		ask_call(TYPE_PROC_REF(/client, callproc_read_target)),
		question_step("path_text", /datum/prompt/text, question = "Proc path, eg: /proc/fake_blood", title = "Path:"),
		ask_call(TYPE_PROC_REF(/client, callproc_check_path)),
		ask_call(TYPE_PROC_REF(/client, callproc_ask_args)),
		ask_call(TYPE_PROC_REF(/client, callproc_run)))

/client/proc/callproc_ask_target(datum/ask_sequence/admin/callproc/asked) as text
	switch(asked.get("owned"))
		if("Yes")
			return asked.ask_child(/datum/ask_sequence/picker/vv_pick, "target_pick", list("default_class" = VV_ATOM_REFERENCE, "classes" = list(VV_ATOM_REFERENCE, VV_DATUM_REFERENCE, VV_MOB_REFERENCE, VV_CLIENT, VV_MARKED_DATUM, VV_TEXT_LOCATE, VV_PROCCALL_RETVAL)))
		if("No")
			return null
	return ASK_STOP

/client/proc/callproc_read_target(datum/ask_sequence/admin/callproc/asked) as text
	if(asked.get("owned") != "Yes")
		return null
	var/list/value = asked.get("target_pick")
	if (!value["class"] || !value["value"])
		return ASK_STOP
	var/datum/target = value["value"]
	if(!istype(target))
		to_chat(src, span_danger("Invalid target."), confidential = TRUE, type = MESSAGE_TYPE_WARNING)
		return ASK_STOP
	asked.targetselected = TRUE
	asked.put("target_w", rerun_wrap(target))
	return null

/client/proc/callproc_check_path(datum/ask_sequence/admin/callproc/asked) as text
	var/procpath = asked.get("path_text")
	if(!procpath)
		return ASK_STOP

	//strip away everything but the proc name
	var/list/proclist /*: list(text) */ = splittext(procpath, "/")
	if (!length(proclist))
		return ASK_STOP

	var/procname = proclist[proclist.len]
	var/proctype = ("verb" in proclist) ? "verb" :"proc"

	if(asked.targetselected)
		var/datum/target = rerun_unwrap(asked.get("target_w"))
		if(!target || !hascall(target, procname))
			to_chat(src, span_warning("Error: callproc(): type [target?.type] has no [proctype] named [procpath]."), confidential = TRUE)
			return ASK_STOP
	else
		procpath = "/[proctype]/[procname]"
		if(!path_text_exists(procpath))
			to_chat(src, span_warning("Error: callproc(): [procpath] does not exist."), confidential = TRUE)
			return ASK_STOP
	asked.procname = procname
	asked.procpath = text_or_null(procpath)
	asked.proctype = proctype
	return null

/client/proc/callproc_ask_args(datum/ask_sequence/admin/callproc/asked) as text
	return asked.ask_child(/datum/ask_sequence/picker/proc_args, "call_args")

/// The last step: the proc is called.
/client/proc/callproc_run(datum/ask_sequence/admin/callproc/asked) as null
	if(!admin_require(src, R_DEBUG, "callproc.blocking"))
		return
	var/list/lst = asked.get("call_args")
	if(!lst)
		return
	var/procname = asked.procname
	var/procpath = asked.procpath
	var/proctype = asked.proctype
	var/returnval

	if(asked.targetselected)
		// The target may have been qdel'd or had its type swapped out from under us while the questions were open.
		// Re-validate before calling into it.
		var/datum/target = rerun_unwrap(asked.get("target_w"))
		if(!target || QDELETED(target) || !istype(target) || !is_valid_src(target))
			to_chat(src, span_red("Error: callproc(): owner of proc no longer exists."), confidential = TRUE)
			return
		if(!hascall(target, procname))
			to_chat(src, span_warning("Error: callproc(): type [target.type] has no [proctype] named [procpath]."), confidential = TRUE)
			return
		var/msg = "[key_name(src)] called [target]'s [procname]() with [lst.len ? "the arguments [list2params(lst)]":"no arguments"]."
		log_admin(msg)
		message_admins(msg) //Proccall announce removed.
		admin_ticket_log(target, msg)
		returnval = WrapAdminProcCall(target, procname, lst) // Pass the lst as an argument list to the proc
	else
		//this currently has no hascall protection. wasn't able to get it working.
		log_admin("[key_name(src)] called [procname]() with [lst.len ? "the arguments [list2params(lst)]":"no arguments"].")
		message_admins("[key_name(src)] called [procname]() with [lst.len ? "the arguments [list2params(lst)]":"no arguments"].") //Proccall announce removed.
		returnval = WrapAdminProcCall(GLOBAL_PROC, procname, lst) // Pass the lst as an argument list to the proc
	feedback_add_details("admin_verb","APC") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!
	if(asked.want_result)
		asked.set_result(returnval)
	var/shown = get_callproc_returnval(returnval, procname)
	if(shown)
		to_chat(src, shown, confidential = TRUE)
	return null

/// The arguments of a proc call: a count, then for each a name (blank for positional) and a value. The result is the argument list.
/datum/ask_sequence/picker/proc_args
	var/argnum //: num|null
	var/named_arg //: text|null
	var/arg_index = 0 as num
	var/list/named_args //: list(text = json|path|/datum|/client|/file|/icon|/proc)
	var/list/arg_list //: list(json|path|/datum|/client|/file|/icon|/proc)
	var/list/picked //: list(json|path|/datum|/client|/file|/icon|/proc)

/datum/ask_sequence/picker/proc_args/initial_steps()
	return list(
		question_step("argnum", /datum/prompt/number, question = "Number of arguments", title = "Number:", default = 0),
		ask_call(PROC_REF(begin_args)))

/datum/ask_sequence/picker/proc_args/proc/begin_args() as text
	arg_list = list()
	named_args = list()
	return queue_next_arg()

/datum/ask_sequence/picker/proc_args/proc/queue_next_arg() as text
	if(arg_index >= argnum)
		if(LAZYLEN(named_args))
			LAZYADD(arg_list, named_args)
		set_result(arg_list)
		return ASK_FINISH
	arg_index++
	add_steps(list(
		question_step("named_arg", /datum/prompt/text, question = "Leave blank for positional argument. Positional arguments will be considered as if they were added first.", title = "Named argument"),
		ask_call(PROC_REF(ask_arg_value)),
		ask_call(PROC_REF(take_arg))))
	return null

/datum/ask_sequence/picker/proc_args/proc/ask_arg_value() as text
	return ask_child(/datum/ask_sequence/picker/vv_pick, "picked", list("restricted_classes" = list(VV_RESTORE_DEFAULT)))

/datum/ask_sequence/picker/proc_args/proc/take_arg() as text
	if(!picked["class"])
		return ASK_STOP
	if(named_arg)
		named_args[named_arg] = picked["value"]
	else
		var/picked_value = picked["value"]
		if(islist(picked_value))
			LAZYADD(arg_list, list(picked_value))
		else
			LAZYADD(arg_list, picked_value)
	return queue_next_arg()

GLOBAL_VAR(AdminProcCaller) //: text|null
GLOBAL_PROTECT(AdminProcCaller)
GLOBAL_VAR_INIT(AdminProcCallCount, 0) //: num|null
GLOBAL_PROTECT(AdminProcCallCount)
GLOBAL_VAR(LastAdminCalledTargetRef) //: num|text|null
GLOBAL_PROTECT(LastAdminCalledTargetRef)
GLOBAL_VAR(LastAdminCalledTarget) //: /datum|null
GLOBAL_PROTECT(LastAdminCalledTarget)
GLOBAL_VAR(LastAdminCalledProc) //: text|null
GLOBAL_PROTECT(LastAdminCalledProc)

/// Wrapper for proccalls where the datum is flagged as vareditted. `user` is the admin whose call it is.
/proc/WrapAdminProcCall(datum/target, procname as text, list/arguments, mob/user) /*returns: dispatch(target,procname)*/
	if(target && procname == "Del")
		to_chat(user, "Calling Del() is not allowed", confidential = TRUE)
		return

	if(target != GLOBAL_PROC && !target.CanProcCall(procname))
		to_chat(user, "Proccall on [target.type]/proc/[procname] is disallowed!", confidential = TRUE)
		return
	// The guard of a call named at run time: arguments only to a proc the code takes as a value, each fitting its parameter.
	var/refusal = named_call_admin_refusal(target == GLOBAL_PROC ? null : target, target == GLOBAL_PROC ? admin_global_proc(procname) : procname, arguments, target == GLOBAL_PROC)
	if(refusal)
		to_chat(user, span_warning("Proccall refused: [refusal]"), confidential = TRUE)
		log_admin("[key_name(user)] proccall refused: [target == GLOBAL_PROC ? "global" : target.type] [procname]: [refusal]")
		return
	var/current_caller = GLOB.AdminProcCaller
	var/user_identifier = user ? user.client?.ckey : GLOB.AdminProcCaller
	var/is_remote_handler = user == GLOB.AdminProcCallHandler
	if(is_remote_handler)
		user_identifier = GLOB.AdminProcCallHandler.name

	if(!user_identifier)
		CRASH("WrapAdminProcCall with no ckey: [target] [procname] [english_list(arguments)]")

	if(!is_remote_handler && current_caller && current_caller != user_identifier)
		to_chat(user, span_adminnotice("Another set of admin called procs are still running. Try again later."), confidential = TRUE)
		return

	GLOB.LastAdminCalledProc = procname
	if(target != GLOBAL_PROC)
		GLOB.LastAdminCalledTargetRef = handle_of(target)

	if(!is_remote_handler)
		GLOB.AdminProcCaller = user_identifier //if this runtimes, too bad for you
		++GLOB.AdminProcCallCount
		. = world.WrapAdminProcCall(target, procname, arguments)
		GLOB.AdminProcCallCount--
		if(GLOB.AdminProcCallCount == 0)
			GLOB.AdminProcCaller = null
	else
		. = world.WrapAdminProcCall(target, procname, arguments)

/// Why an admin's call of a global proc by its typed name is refused (null: it may run); SDQL CALL asks it.
/proc/admin_global_call_refusal(procname as text, list/arguments) as text
	return named_call_admin_refusal(null, admin_global_proc(procname), arguments, TRUE)

/// An admin's call of a global proc by its typed name, through the guard (SDQL CALL).
/proc/admin_global_call(procname as text, list/arguments) /*returns: global(procname)*/
	return call_global_admin(admin_global_proc(procname), arguments)

//adv proc call this, ya nerds
/world/proc/WrapAdminProcCall(datum/target, procname as text, list/arguments) /*returns: dispatch(target,procname)*/
	if(target == GLOBAL_PROC)
		return admin_global_call(procname, arguments)
	else if(target != world)
		return call_named_admin(target, procname, arguments)
	else
		log_admin("[key_name(GLOB.AdminProcCaller)] attempted to call world/proc/[procname] with arguments: [english_list(arguments)]")

/proc/IsAdminAdvancedProcCall() as num
#ifdef TESTING
	return FALSE
#else
	return (GLOB.AdminProcCaller && GLOB.AdminProcCaller == input_actor()?.client?.ckey) || (GLOB.AdminProcCallHandler && input_actor() == GLOB.AdminProcCallHandler)
#endif

ADMIN_VERB_ONLY_CONTEXT_MENU(call_proc_datum, R_DEBUG, "Atom ProcCall", datum/thing as null|area|mob|obj|turf)
	user.callproc_datum(thing)

/client/proc/callproc_datum(datum/thing) as null
	if(!admin_require(src, R_DEBUG, "callproc.datum"))
		return
	ask_admin(/datum/ask_sequence/admin/callproc/on_datum, thing)

/// A proc call on one datum: the proc name, then the arguments.
/datum/ask_sequence/admin/callproc/on_datum

/datum/ask_sequence/admin/callproc/on_datum/initial_steps()
	return list(
		question_step("proc_name", /datum/prompt/text, question = "Proc name, eg: fake_blood", title = "Proc:"),
		ask_call(TYPE_PROC_REF(/client, callproc_datum_check)),
		ask_call(TYPE_PROC_REF(/client, callproc_ask_args)),
		ask_call(TYPE_PROC_REF(/client, callproc_datum_run)))

/client/proc/callproc_datum_check(datum/ask_sequence/admin/callproc/on_datum/asked) as text
	var/datum/thing = asked.subject()
	var/procname = asked.get("proc_name")
	if(!procname || !thing)
		return ASK_STOP
	if(!hascall(thing, procname))
		to_chat(src, span_red("Error: callproc_datum(): type [thing.type] has no proc named [procname]."), confidential = TRUE)
		return ASK_STOP
	asked.procname = text_or_null(procname)
	return null

/client/proc/callproc_datum_run(datum/ask_sequence/admin/callproc/on_datum/asked) as null
	if(!admin_require(src, R_DEBUG, "callproc.datum"))
		return
	var/datum/thing = asked.subject()
	var/procname = asked.procname
	var/list/lst = asked.get("call_args")
	if(!lst)
		return

	if(!thing || !is_valid_src(thing))
		to_chat(src, span_warning("Error: callproc_datum(): owner of proc no longer exists."), confidential = TRUE)
		return
	log_admin("[key_name(src)] called [thing]'s [procname]() with [lst.len ? "the arguments [list2params(lst)]":"no arguments"].")
	var/msg = "[key_name(src)] called [thing]'s [procname]() with [lst.len ? "the arguments [list2params(lst)]":"no arguments"]."
	message_admins(msg)
	admin_ticket_log(thing, msg)
	feedback_add_details("admin_verb","TPC") //If you are copy-pasting this, ensure the 2nd parameter is unique to the new proc!

	var/returnval = WrapAdminProcCall(thing, procname, lst) // Pass the lst as an argument list to the proc
	var/shown = get_callproc_returnval(returnval, procname)
	if(shown)
		to_chat(src, shown, confidential = TRUE)
	return null

/client/proc/get_callproc_returnval(returnval,procname as text) as text
	. = ""
	if(islist(returnval))
		var/list/returnedlist = returnval
		if(returnedlist.len)
			var/assoc_check = returnedlist[1]
			if(istext(assoc_check) && (returnedlist[assoc_check] != null))
				. += "[procname] returned an associative list:"
				for(var/key in returnedlist)
					. += "\n[key] = [returnedlist[key]]"

			else
				. += "[procname] returned a list:"
				for(var/elem in returnedlist)
					. += "\n[elem]"
		else
			. = "[procname] returned an empty list"
		. = span_blue(.)

	else
		. = span_blue("[procname] returned: [!isnull(returnval) ? returnval : "null"]")
