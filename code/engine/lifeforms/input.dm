// Input with an actor (doc/rewrite/final_api.html section 6 "Lifecycle forms", form 9): click_on(), drag_onto(), drag_over(), hover(),
// tooltip() and with_actor().
//
//	CAPABILITIES(/atom/movable/screen/alert)
//		tooltip(PROC_REF(alert_tooltip))                        // MouseEntered/MouseExited open and close it for the hovering mob
//		click_on(PROC_REF(alert_clicked))                       // x(datum/act/input/A): A.actor is the clicking mob
//	CAPABILITIES(/obj/machinery/feeder)
//		drag_onto("feeder.attach", onto = /mob/living/carbon)   // an op key: the drop performs it with the dragging mob as its actor
//	CAPABILITIES(/atom/movable/screen/radial/slice)
//		hover(PROC_REF(slice_hovered))                          // x(A) on enter and exit: A.entered
//
//	with_actor(user, target, TYPE_PROC_REF(/datum, vv_edit_var), list(name, value))   // admin and callback code: runs it as `user`
//
// There is one input path. BYOND's native mouse callbacks are overridden in one place, code/engine/kernel/entry.dm: each reads `usr` once, builds a typed
// /datum/input_event with the actor in it and hands it to input_submit(). When the event resolves (on the spot, or later from the inbox, the same code)
// input_dispatch() looks up the target type's declared entry for the input in the type tables, runs the first that takes it, and otherwise the input
// goes on to its default handling (the click router, the drop's ops, the mob's hover tracking). No type overrides a native mouse proc
// (the `mouse_override` lint rejects it). Content never reads usr: the handler gets the actor in its context (A.actor), and an op key runs through
// perform_op() with it, so requirements, reach and logging apply as for any input.
//
// tooltip(PROC_REF(x)): x(mob/user) answers list(title, content) or the content alone (the holder's name is the title); the tooltip opens on
// enter and closes on exit (openToolTip(), closeToolTip()). `theme =` picks a tooltip theme.
//
// with_actor(actor, target, PROC_REF(x), list(args)) calls x with `actor` as the acting mob for the code below it that still reads usr
// (with_actor_callback(actor, CALLBACK(...)) for a callback datum): BYOND's own procs (input(), alert(), browse() through them) and legacy
// procs not yet converted. The two are the engine's one writer of usr.

/proc/click_on(handler as text) as /datum/entry
	return entry_make(ENTRY_INPUT, "input:[INPUT_CLICK_ON]", list("input" = INPUT_CLICK_ON, "handler" = handler))

/// double_click_on(PROC_REF(x)): x(datum/act/input/A) on the native DblClick of the holder.
/// `via = PROC_REF(y)`: the holder stands in for another atom's double click (a HUD inventory slot for the item in it, a grid piece for its thing):
/// y(mob/actor) returns that atom or null, and a plain click on the holder is held for a double click only when that atom declares one of its own
/// (input_click_waits_for_double()), so a click on the holder of nothing that opens is never delayed. x forwards the double click to it.
/proc/double_click_on(handler as text, via = null as text) as /datum/entry
	return entry_make(ENTRY_INPUT, "input:[INPUT_DOUBLE_CLICK]", list("input" = INPUT_DOUBLE_CLICK, "handler" = handler, "via" = via))

/proc/drag_onto(handler as text, onto /*: path */ = null) as /datum/entry
	return entry_make(ENTRY_INPUT, "input:[INPUT_DRAG_ONTO]", list("input" = INPUT_DRAG_ONTO, "handler" = handler, "onto" = onto))

/// drag_over(PROC_REF(x)): x(A) on each native MouseDrag while the holder is being dragged (A.over is what it is over now), before the native
/// drag goes on. For hover feedback during a drag; the drop itself is drag_onto().
/proc/drag_over(handler as text) as /datum/entry
	return entry_make(ENTRY_INPUT, "input:[INPUT_DRAG_OVER]", list("input" = INPUT_DRAG_OVER, "handler" = handler))

/proc/hover(handler as text) as /datum/entry
	return entry_make(ENTRY_INPUT, "input:[INPUT_HOVER]", list("input" = INPUT_HOVER, "handler" = handler))

/proc/tooltip(handler as text, theme = null as text) as /datum/entry
	return entry_make(ENTRY_TOOLTIP, "tooltip", list("handler" = handler, "theme" = theme))

/// The context an input handler gets: the holder, the acting mob, and what the input carried.
/datum/act/input
	parent_type = /datum/act/action
	/// The input kind (INPUT_CLICK_ON, INPUT_DOUBLE_CLICK, INPUT_DRAG_ONTO, INPUT_DRAG_OVER, INPUT_HOVER).
	var/input as text|null
	/// The client's params text (modifier keys, screen location).
	var/params //: text|list(text = text|num)|null
	/// A drag's destination.
	var/atom/over
	/// A hover: TRUE on enter, FALSE on exit.
	var/entered = FALSE as num
	/// The native hook's own arguments by name (location, control, src_location, over_location, src_control, over_control, params).
	var/list/native //: list(text = /atom|text)

/// The lifeform plan of `holder`'s type (the declared inputs and the tooltip), or null for a type that declares nothing the engine runs.
/proc/input_plan_of(atom/holder) as /datum/lifeform_plan
	var/datum/type_table/T = type_table_store?[holder.type] || table_of(holder)
	if(!(T.hook_flags & ENGINE_HOOK_LIFEFORMS))
		return null
	return lifeform_plan_of(holder)

/// The resolver's lookup (every input event runs it when it resolves, whether it was resolved on arrival or waited in the inbox): the holder's
/// declared entry for `input`, run with `actor`. A holder proc gets the context; an op key runs through perform_op(). Returns TRUE when a handler took
/// the input; FALSE when the holder declares none, none accepts, or the handler answered INPUT_FALLTHROUGH, and the caller goes on to the default handling.
/proc/input_dispatch(atom/holder, mob/actor, input as text, params = null as text, atom/over = null, entered = FALSE as num, list/native /*: list(text = /atom|text) */ = null) as num
	if(!holder || QDELETED(holder))
		return FALSE
	var/datum/lifeform_plan/P = input_plan_of(holder)
	if(!P)
		return FALSE
	. = FALSE
	for(var/datum/centry/C as anything in P.inputs)
		var/datum/entry/E = C.item
		if(E.args["input"] != input)
			continue
		if(input == INPUT_DRAG_ONTO && E.args["onto"] && !istype(over, E.args["onto"]))
			continue
		var/handler = E.args["handler"]
		if(istext(handler) && hascall(holder, handler))
			var/datum/act/input/A = take(/datum/act/input)
			A.holder = holder // ALLOW(ownership): a one-input context, dropped when the handler returns
			A.actor = actor
			A.target = holder
			A.input = input
			A.params = params
			A.over = over // ALLOW(ownership): a one-input context, dropped when the handler returns
			A.entered = entered
			A.native = native
			A.origin = ORIGIN_CLICK
			var/reply = call_named(holder, handler, A)
			A.release()
			return reply != INPUT_FALLTHROUGH
		if(istext(handler))
			// A double click names its op the way a menu pick does (an op bound with menu(), which takes no plain
			// click): it runs as chosen by key, through the same gates as a click. Every other input's op runs as the click it is.
			var/origin = input == INPUT_DOUBLE_CLICK ? ORIGIN_MENU : ORIGIN_CLICK
			var/datum/op_result/result = perform_op(actor, holder, handler, null, origin)
			if(result?.outcome == ACT_REFUSED)
				log_input("Input: [key_name(actor)]'s [input] on [holder] ([holder.type]) ran its op \"[handler]\": refused ([reason_text(result.reason)])")
			return TRUE
	return .

/// The tooltip of `holder` for `user`: opened on enter, closed on exit.
/proc/input_tooltip(atom/holder, mob/user, entered as num, params as text) as num
	var/datum/lifeform_plan/P = input_plan_of(holder)
	var/datum/centry/C = P?.tooltip
	if(!C || !user)
		return FALSE
	if(!entered)
		user.close_declared_tooltip(holder)
		return TRUE
	var/datum/entry/E = C.item
	var/answer = call_named(holder, E.args["handler"], user)
	if(isnull(answer))
		return TRUE
	var/title = holder.name
	var/content = answer
	if(islist(answer))
		var/list/pair = answer
		title = pair[1]
		content = length(pair) > 1 ? pair[2] : ""
	var/theme = E.args["theme"]
	if(istext(theme) && (theme in holder.vars))
		theme = holder.get_var_by_name(theme) // tooltip(theme = nameof(var)): the holder's own style
	user.open_declared_tooltip(holder, params, title, content, theme || "")
	return TRUE

/// Calls `proc_ref` on `target` (GLOBAL_PROC for a global proc) with `call_args`, `actor` being the acting mob (usr) for the procs below it
/// that still read it; restores the previous one. Returns the call's result. proc_ref is a proc-ref slot: PROC_REF(x), TYPE_PROC_REF(T, x),
/// GLOBAL_PROC_REF(x) or a slot its caller forwards (the proc_slots lint), so the call is planned, not guarded.
/proc/with_actor(mob/actor, target /*: /datum|/datum/admin_verb|text */, proc_ref /*: /proc|text */, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: dispatch(target,proc_ref)*/
	PROC_SLOT(proc_ref)
	var/mob/previous = usr
	usr = actor
	try
		if(target == GLOBAL_PROC)
			. = PLANNED_CALL_GLOBAL(proc_ref)(arglist(call_args))
		else
			. = PLANNED_CALL(target, proc_ref)(arglist(call_args))
	catch(var/exception/e)
		usr = previous
		throw e
	usr = previous

/// with_actor() for a callback datum: runs `callback` (with `call_args` after its own) as `actor`. Returns the callback's result.
/proc/with_actor_callback(mob/actor, datum/actor_callback/callback, list/call_args /*: list(json|path|/datum|/client|/file|/proc|/icon|/image) */) /*returns: json|path|/datum|/client*/
	var/mob/previous = usr
	usr = actor
	try
		. = callback.invoke_actor(arglist(call_args || list()))
	catch(var/exception/e)
		usr = previous
		throw e
	usr = previous

/// Does this atom declare a tooltip or a hover entry (so a press on it closes one)?
/proc/input_declares_tooltip(atom/holder) as num
	var/datum/lifeform_plan/P = input_plan_of(holder)
	if(!P)
		return FALSE
	if(P.tooltip)
		return TRUE
	for(var/datum/centry/C as anything in P.inputs)
		var/datum/entry/E = C.item
		if(E.args["input"] == INPUT_HOVER)
			return TRUE
	return FALSE

/// The acting mob of the native input running now (usr), for the engine's own entry points. Content gets its actor as an argument.
/proc/input_actor() as /mob
	return usr

/// A compatibility callback has an engine-level invocation interface.
/datum/actor_callback

/datum/actor_callback/proc/invoke_actor(...) /*returns: json|path|/datum|/client*/
	return

/mob/proc/close_declared_tooltip(atom/holder) as null
	return

/mob/proc/open_declared_tooltip(atom/holder, params as text, title as text, content, theme) as null
	return
