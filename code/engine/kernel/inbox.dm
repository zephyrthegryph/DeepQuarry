// The input inbox (doc/rewrite/final_api.html, section 2 "The input inbox"; section 19 "E6, kernel completion").
//
// One inbox replaces SSinput, SSverb_manager, the speech lane and the click holdback. Every client entry point (Click,
// client/Topic, say, point, a tgui action, a driver-built input) builds one typed /datum/input_event and hands it to
// input_submit(). There are no opt-in macros and no callbacks:
//
//   - Order and budget. An event resolves on the spot when its client has nothing waiting and the tick has room
//     (TICK_USAGE under the event's threshold); otherwise it queues. Phase K drains the queues round-robin across clients,
//     each in arrival order, under the input budget (KERNEL_INPUT_CAP percent of a tick, one event at least), so one
//     flooding client cannot starve the rest.
//   - Bounded queues. A client's inbox holds INPUT_CLIENT_MAX events. A coalescible input (a held key, a repeated click on one
//     target, a repeated point) keeps only the latest queued copy; past the cap the oldest coalescible input is dropped and
//     counted. An input that cannot coalesce (say, a Topic, a tgui action) is never dropped, so an inbox of such inputs
//     can pass the cap.
//   - Resolution at drain time. Each event is checked by its gate when it is resolved, not when it arrived: a target or an
//     actor that has gone by then ends the event with the gate's reason and nothing runs.
//   - Never shed. The inbox is latency class L0: phase K runs it first, every tick, whatever the load.
//
// What resolves an event is the event's own resolve(), and it is one step whether the event ran on arrival or waited in the inbox: the target type's
// declared entry for the input (click_on(), double_click_on(), drag_onto(), drag_over(), hover(), tooltip(), looked up in the type tables by
// input_dispatch(), code/engine/lifeforms/input.dm) runs first, and an input no entry takes goes on to its default handling: the click router for a
// click, the target's ops for a drop, the Topic dispatch for a Topic, the mob's hover tracking for a hover. No type overrides a native
// mouse proc: BYOND's callbacks are overridden only in code/engine/kernel/entry.dm. E2's resolver takes the click, menu and window-action events over
// through the seams at the bottom (input_resolve_click(), input_resolve_menu(), input_resolve_ui()); a driver-built event reports a missing
// resolver to the test driver (ENGINE_STUB).

MSG_DEF_SELF(input/stale_actor, "You can't do that any more.")
MSG_DEF_SELF(input/stale_target, "That is no longer there.")
MSG_DEF_SELF(input/client_gone, "Your connection is gone.")
MSG_DEF_SELF(input/too_late, "That input waited too long for the server and was ignored.")
MSG_DEF_SELF(input/flood, "You are sending input faster than the server can take it: that one was refused.")

// ---------------------------------------------------------------- events

/// One input a client sent, recorded when it arrived and resolved when the inbox gets to it.
/datum/input_event
	/// The mob the input acts as. A plain reference, held for the few ticks the event lives (a deleted mob is
	/// QDELETED, and the gate drops the event).
	var/mob/actor
	/// ORIGIN_*: which binding the input came through (section 8).
	var/origin = ORIGIN_CLICK as num
	/// world.time and TICK_USAGE when the event arrived: the wait metrics read them when it resolves.
	var/arrived_time = 0 as num
	var/arrived_usage = 0 as num
	/// The client that sent it. A /client is not a datum, so this is a plain reference: a client that has gone reads null.
	var/client/sender
	/// TRUE when the input was built by the test driver, so the resolver behind it is E2's and not the legacy path.
	var/driven = FALSE as num
	/// What the resolver reported (the op's /datum/op_result), or null when nothing resolved.
	var/datum/op_result/result
	/// TICK_USAGE under which this kind resolves on the spot.
	var/resolve_threshold = INPUT_VERB_THRESHOLD as num
	/// TRUE when a click-cost measurement (the tick meter's click stamps) should wrap the resolution.
	var/metered_as_click = FALSE as num
	/// The kernel clock (op_now(): the injected one under a test driver) when the event arrived: its age at resolve time is read from it.
	var/arrived_clock = 0 as num
	/// How long the event may wait in the inbox before it is too late, in deciseconds (INPUT_MAX_WAIT_*), or null for never: a Topic, a tgui action, say, point
	/// and a menu pick are what the player asked for, whenever they are served. The gate checks it when the event resolves.
	var/max_wait = null as num|null
	/// FALSE for inputs the rate limit does not apply to (the server's own: a reboot, the synthetic load).
	var/rate_limited = TRUE as num
	/// coalesce_key() as enqueue() read it when it filed the event: the queue scans compare this, not a proc call and a string build per queued event.
	var/queued_key //: text|null

/datum/input_event/New(mob/user)
	..()
	if(user)
		actor = user // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
		sender = user.client

/// What the inbox files this event's queue under: the client, or the actor for an input with no client (a driver-built event).
/datum/input_event/proc/lane_key() /*returns: /client|/datum|text*/
	return sender || actor

/// Events with the same non-null key replace one another in a queue: only the latest is kept. Null: it never coalesces.
/datum/input_event/proc/coalesce_key() as text
	return null

/// The thing whose deletion makes the event stale, or null.
/datum/input_event/proc/subject() as /datum
	return null

/// The op key chain the event reports under (the recorder's rows and the logs).
/datum/input_event/proc/event_key() as text
	return "input.[type]"

/// Null while the event is still good to resolve, else the /datum/msg type that says why not.
/datum/input_event/proc/gate() /*returns: path*/
	if(actor ? QDELETED(actor) : !driven) // a borrowed actor that was deleted while the event waited: nothing acts
		return /datum/msg/input/stale_actor
	var/datum/thing = subject()
	if(thing && QDELETED(thing))
		return /datum/msg/input/stale_target
	if(!driven && sender && !actor.client)
		return /datum/msg/input/client_gone
	if(expired())
		return /datum/msg/input/too_late
	return null

/// Has the event waited longer than its max_wait?
/datum/input_event/proc/expired() as num
	return !isnull(max_wait) && (op_now() - arrived_clock) > max_wait

/// Does this input, arriving while its client holds `head`, a click held for a double click (SSinput.hold_click()), run that click first? Every input
/// that acts does, so the held click keeps its place before it; the pointer's own feedback (the presses and the drag between a double click's two clicks,
/// a hover, the wheel) does not, or the second press of every double click would release the first click before the DblClick arrives.
/datum/input_event/proc/releases_held_click(datum/input_event/click/head) as num
	return TRUE

/// May a full inbox shed this event (when it can coalesce)? An input that only ever undoes something (a tooltip's close) must not be lost: what it
/// closes would stay open.
/datum/input_event/proc/sheddable() as num
	return TRUE

/// Does the work, as `actor`. Returns the op's /datum/op_result or null.
/datum/input_event/proc/resolve() as /datum/op_result
	return null

/// A click on the map or a screen object.
/datum/input_event/click
	resolve_threshold = INPUT_CLICK_THRESHOLD
	metered_as_click = TRUE
	max_wait = INPUT_MAX_WAIT_CLICK
	var/atom/target
	var/location //: /atom|text|null
	var/control as text|null
	var/params as text|null
	/// Driver-built clicks: the held item and the gesture the click stands for.
	var/atom/movable/held
	var/gesture = GESTURE_CLICK as text
	/// A click held for a double click (SSinput.hold_click()) waits at the head of its client's inbox until this kernel clock (op_now()) time, and then
	/// runs as a single click; 0 when it is not held.
	var/hold_until = 0 as num
	/// TRUE once the DblClick on the same target arrived (SSinput.submit_double()): the double click's resolve() decides whether this click runs.
	var/for_double = FALSE as num

/datum/input_event/click/New(mob/user, atom/clicked, location /*: /atom|text */, control as text, params as text)
	..(user)
	if(clicked)
		target = clicked // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	src.location = location
	src.control = control
	src.params = params

/// Repeated clicks on one target keep only the latest.
/datum/input_event/click/coalesce_key()
	return target ? "click:[REF(target)]" : null

/datum/input_event/click/subject()
	return target

/// A click on a cell of an exterior page is checked against the page it names (exterior_click_refusal(), code/world/systems/mapping_exterior.dm):
/// a stale reference from a client's screen never acts on the next occupant of a recycled backing slot. Nothing to check with no live route.
/datum/input_event/click/gate()
	. = ..()
	if(. || driven || !length(GLOB.exterior_route_levels))
		return
	if(exterior_click_refusal(actor, target, arrived_time))
		return /datum/msg/input/stale_target

/datum/input_event/click/event_key()
	return "input.click"

/// The native hook's arguments by name, as a declared handler's A.native reads them.
/datum/input_event/click/proc/native_args() as /list /*returns: list(text = /atom|text)*/
	return list("location" = location, "control" = control, "params" = params)

/// A pending choice of map target takes precedence over the clicked object's ordinary actions.
/atom/movable/proc/input_map_pick(atom/target, params as text) as num
	return FALSE

/// After any pending map choice, the target's own answer to a plain right click (input_right_click(): a container toggles its grid), then
/// the type's click_on() entry (a driver-built click is the ops' own and runs no declared entry), then the click router.
/datum/input_event/click/resolve()
	if(!driven && actor?.input_map_pick(target, params))
		return null
	if(!driven && actor && target && input_click_right_plain(params) && target.input_right_click(actor, params))
		log_input("Input: [key_name(actor)]'s right click on [target] ([target.type]) was answered by the target itself.")
		return null
	if(!driven && input_dispatch(target, actor, INPUT_CLICK_ON, params, null, FALSE, native_args()))
		return null
	return input_resolve_click(src)

/// An atom (an item, or a mob dragging itself) dragged onto another: the Drag action. The ops of the target see the dragged atom as A.dragged (gesture GESTURE_DRAG);
/// what no op answers is dropped: a type declares what a drop does with drag_onto() (on the dragged type) or an op that takes the dragged atom as the held one.
/datum/input_event/drag
	resolve_threshold = INPUT_CLICK_THRESHOLD
	metered_as_click = TRUE
	max_wait = INPUT_MAX_WAIT_DRAG
	var/atom/dragged
	var/atom/over
	/// The native arguments of the drag (the locations, the controls and the params of the drag).
	var/list/native_drag //: list(text|num)
	/// TRUE for a drop BYOND handed over (atom/MouseDrop, code/engine/kernel/entry.dm): the drop must be within reach of the actor when it resolves,
	/// which a drop an adapter already checked (adapter.drag()) is not asked twice.
	var/native = FALSE as num

/datum/input_event/drag/New(mob/user, atom/dragged_atom, atom/dropped_on, list/drag_args /*: list(text|num) */, native_drop = FALSE as num)
	..(user)
	native = native_drop
	if(dragged_atom)
		dragged = dragged_atom // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	if(dropped_on)
		over = dropped_on // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	native_drag = drag_args

/datum/input_event/drag/subject()
	return over

/datum/input_event/drag/gate()
	if(dragged && QDELETED(dragged))
		return /datum/msg/input/stale_target
	. = ..()
	if(. || driven || !length(GLOB.exterior_route_levels))
		return
	// Both ends of a drop, checked as a click is (exterior_click_refusal()).
	if(exterior_click_refusal(actor, over, arrived_time) || exterior_click_refusal(actor, dragged, arrived_time))
		return /datum/msg/input/stale_target

/datum/input_event/drag/event_key()
	return "input.drag"

/// The drag's native arguments, as a declared handler's A.native reads them.
/datum/input_event/drag/proc/native_args() as /list /*returns: list(text = /atom|num|text)*/
	return list("over_object" = over, "src_location" = native_drag?[1], "over_location" = native_drag?[2], "src_control" = native_drag?[3], "over_control" = native_drag?[4], "params" = native_drag?[5])

/// The dragged type's drag_onto() entry first (no reach is asked of it: the entry says what it takes), then the target's ops.
/datum/input_event/drag/resolve()
	if(!driven && dragged && input_dispatch(dragged, actor, INPUT_DRAG_ONTO, native_drag?[5], over, FALSE, native_args()))
		return null
	return input_resolve_drag(src)

/// A double click on a target. Repeated ones on one target keep only the latest.
/datum/input_event/click/double
	metered_as_click = FALSE

/datum/input_event/click/double/coalesce_key()
	return target ? "double:[REF(target)]" : null

/datum/input_event/click/double/event_key()
	return "input.double_click"

/// A double click settles the click held for it itself (resolve()); a click held on another target runs first.
/datum/input_event/click/double/releases_held_click(datum/input_event/click/head)
	return !(head.for_double && head.target == target)

/// A double click that is dropped (stale, too late) takes the click held for it with it: logged, so a lost click is never silent.
/datum/input_event/click/double/gate()
	. = ..()
	if(.)
		var/datum/input_event/click/first = SSinput.take_click_held_for(src)
		if(first)
			log_input("Input: [actor ? key_name(actor) : "nobody"]'s double click on [target] ([target?.type]) was dropped ([.]), and the click held for it with it.")

/// The type's double_click_on() entry first, for a plain double click (one with a modifier key or another button is not what the entry declares, as
/// its first click was not held: input_click_plain()). The click held for it is dropped when the entry takes it; what no entry takes runs the held
/// click as the single click it was, then the mob's double click.
/datum/input_event/click/double/resolve()
	var/datum/input_event/click/first = SSinput.take_click_held_for(src)
	if(!driven && actor?.input_map_pick(target, params))
		if(first)
			SSinput.held_cancelled++
		return null
	if(!driven && input_click_plain(params) && input_dispatch(target, actor, INPUT_DOUBLE_CLICK, params, null, FALSE, native_args()))
		if(first)
			SSinput.held_cancelled++
			log_input("Input: [key_name(actor)] double-clicked [target] ([target.type]): its double_click_on() took it, and the click held for it was dropped.")
		return null
	if(first)
		SSinput.release_click(first, "the double click on it was not taken by a double_click_on() entry")
	actor.input_double_click(target, params)
	return null

/// The mouse wheel over a target. Every notch counts: it never coalesces.
/datum/input_event/click/wheel
	metered_as_click = FALSE
	max_wait = INPUT_MAX_WAIT_WHEEL
	var/delta_x = 0 as num
	var/delta_y = 0 as num

/datum/input_event/click/wheel/New(mob/user, atom/over, location /*: /atom|text */, control as text, params as text, delta_x as num, delta_y as num)
	..(user, over, location, control, params)
	src.delta_x = delta_x
	src.delta_y = delta_y

/datum/input_event/click/wheel/coalesce_key()
	return null

/datum/input_event/click/wheel/releases_held_click(datum/input_event/click/head)
	return FALSE

/datum/input_event/click/wheel/event_key()
	return "input.wheel"

/datum/input_event/click/wheel/resolve()
	actor.input_wheel(target, delta_x, delta_y, params)
	return null

/// The mouse entering a target, or leaving it (`entered` FALSE). Only the latest hover of a target is worth keeping: an exit that finds its enter still waiting
/// replaces it, so the pair does nothing.
/datum/input_event/click/hover
	metered_as_click = FALSE
	max_wait = INPUT_MAX_WAIT_FEEDBACK
	/// TRUE on enter, FALSE on exit.
	var/entered = TRUE as num

/datum/input_event/click/hover/New(mob/user, atom/over, location /*: /atom|text */, control as text, params as text, entering = TRUE as num)
	..(user, over, location, control, params)
	entered = entering

/datum/input_event/click/hover/coalesce_key()
	return target ? "hover:[REF(target)]" : "hover"

/// An exit closes what the enter opened (a tooltip, a lit slice): it is run however late it is and never shed, or that stays open (a tooltip stuck on screen).
/datum/input_event/click/hover/expired()
	return entered && ..()

/datum/input_event/click/hover/sheddable()
	return entered

/datum/input_event/click/hover/releases_held_click(datum/input_event/click/head)
	return FALSE

/datum/input_event/click/hover/event_key()
	return "input.hover"

/// The tooltip the type declares opens or closes, its hover() entry runs, and an enter goes on to the mob's hover tracking whatever the entry said.
/datum/input_event/click/hover/resolve()
	input_tooltip(target, actor, entered, params)
	if(!driven)
		input_dispatch(target, actor, INPUT_HOVER, params, null, entered, native_args())
	if(entered)
		actor.input_hover(target, params)
	else
		actor.input_hover_exit(target)
	return null

/// A mouse button pressed on a target (atom/MouseDown). A press and its release are a pair: it never coalesces.
/datum/input_event/click/pressed
	metered_as_click = FALSE
	max_wait = INPUT_MAX_WAIT_FEEDBACK

/datum/input_event/click/pressed/releases_held_click(datum/input_event/click/head)
	return FALSE

/datum/input_event/click/pressed/event_key()
	return "input.pressed"

/datum/input_event/click/pressed/coalesce_key()
	return null

/// A press closes the tooltip of what it lands on: run however late it is.
/datum/input_event/click/pressed/expired()
	return FALSE

/datum/input_event/click/pressed/resolve()
	actor.input_pressed(target, params)
	return null

/// The client's own mouse procs (client/MouseDown, MouseUp, MouseDrag): INPUT_MOUSE_*, what the pointer is on, and for a drag what it is over.
/datum/input_event/click/client_mouse
	metered_as_click = FALSE
	/// A press or a release is a click's own wait; a drag is feedback (silent when late).
	max_wait = INPUT_MAX_WAIT_CLICK
	var/kind = INPUT_MOUSE_DOWN as text
	var/atom/over

/datum/input_event/click/client_mouse/New(mob/user, mouse_kind as text, atom/pointed, atom/dragged_over, location /*: /atom|text */, control as text, params as text)
	..(user, pointed, location, control, params)
	kind = mouse_kind
	if(kind == INPUT_MOUSE_DRAG)
		max_wait = INPUT_MAX_WAIT_FEEDBACK
	if(dragged_over)
		over = dragged_over // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input

/// A drag keeps only its latest position; a press and a release never coalesce.
/datum/input_event/click/client_mouse/coalesce_key()
	return kind == INPUT_MOUSE_DRAG ? "mouse_drag" : null

/datum/input_event/click/client_mouse/releases_held_click(datum/input_event/click/head)
	return FALSE

/datum/input_event/click/client_mouse/event_key()
	return "input.[kind]"

/// A press and its release are a pair: a release whose press ran is never too late (the press is held until it arrives), whatever it waited. A release
/// whose press never ran (it was late, refused or dropped) expires like any other input.
/datum/input_event/click/client_mouse/expired()
	if(kind == INPUT_MOUSE_UP && SSinput.press_ran(lane_key()))
		return FALSE
	return ..()

/// A drag first runs the dragged type's drag_over() entry (it only watches: the drag goes on to the mob's hook either way).
/datum/input_event/click/client_mouse/resolve()
	if(kind == INPUT_MOUSE_DOWN)
		SSinput.note_press(lane_key(), TRUE)
	else if(kind == INPUT_MOUSE_UP)
		SSinput.note_press(lane_key(), FALSE)
	if(kind == INPUT_MOUSE_DRAG && target && over)
		input_dispatch(target, actor, INPUT_DRAG_OVER, params, over, FALSE, list("over_object" = over, "over_location" = location, "over_control" = control, "params" = params))
	actor.input_client_mouse(kind, target, over, params)
	return null

/// A pick from a target's context menu (origin ORIGIN_MENU).
/datum/input_event/menu
	origin = ORIGIN_MENU
	resolve_threshold = INPUT_CLICK_THRESHOLD
	var/atom/target
	var/op_key //: text|null
	var/atom/movable/held

/datum/input_event/menu/New(mob/user, atom/picked, key /*: text|null */, atom/movable/in_hand)
	..(user)
	if(picked)
		target = picked // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	op_key = key
	if(in_hand)
		held = in_hand // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input

/datum/input_event/menu/subject()
	return target

/datum/input_event/menu/event_key()
	return "input.menu"

/datum/input_event/menu/resolve()
	return input_resolve_menu(src)

/// A tgui window action (origin ORIGIN_UI): a player's, through a /datum/tgui, or a driver-built one naming the window's host.
/datum/input_event/ui_act
	origin = ORIGIN_UI
	/// Opaque presentation metadata. Never exposed as button arguments.
	var/list/window_receipt //: list(text = json)
	var/action //: text|null
	var/list/payload //: list(text = json|path|/datum)
	/// A player's: the window and the state it ran under. Null for a driver-built one.
	var/datum/ui
	var/datum/state
	/// A driver-built one: the entity hosting the window.
	var/datum/window

CAPABILITIES(/datum/input_event/ui_act)
	ref_one(nameof(state))

/datum/input_event/ui_act/New(mob/user, datum/window_ui, act_type as text, list/act_payload /*: list(text = json|path|/datum) */, datum/act_state)
	..(user)
	if(window_ui)
		ui = window_ui // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	action = act_type
	payload = act_payload
	rel_set(src, nameof(state), act_state)

/datum/input_event/ui_act/subject()
	return ui || window

/datum/input_event/ui_act/event_key()
	return "input.ui.[action]"

/datum/input_event/ui_act/resolve()
	if(driven)
		return input_resolve_ui(src)
	ui.input_window_action(action, payload, state)
	return null

/// The presentation adapter supplies a window's concrete dispatch protocol.
/datum/proc/input_window_action(action as text, list/payload /*: list(text = json|path|/datum) */, datum/state) as null
	return null

/// A previously waiting window operation has a terminal outcome.
/datum/proc/input_window_result(list/receipt /*: list(text = json) */, outcome as num) as null
	return null

/// A Topic href: the dispatch the client's own hrefs and every datum's Topic() take. Never dropped.
/datum/input_event/topic
	var/datum/hsrc
	var/href //: text|null
	var/list/href_list //: list(text = text)
	/// TRUE for a link BYOND already carried to the datum's own Topic() (/datum/Topic, code/engine/kernel/entry.dm): the dispatch answers it, and the
	/// client's chain is not walked again.
	var/at_datum = FALSE as num
	/// What the datum dispatch answered (TRUE when an op took the link), for the Topic() that submitted it.
	var/answered //: num|null

/datum/input_event/topic/New(mob/user, datum/source, link as text, list/link_list /*: list(text = text) */, reached_datum = FALSE as num)
	..(user)
	at_datum = reached_datum
	if(source)
		hsrc = source // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	href = link
	href_list = link_list

/datum/input_event/topic/subject()
	return hsrc

/datum/input_event/topic/event_key()
	return "input.topic"

/datum/input_event/topic/resolve()
	if(at_datum)
		answered = hsrc.input_topic_dispatch(actor, href_list)
		return null
	// The op that names the href answers it, through the same Match, Require and Do as a click; what no op names is the legacy Topic() chain's.
	// Not named `answered`: a local of the member's name declared below the member's write above makes DreamMaker fail with a bare
	// "invalid variable" (var_before_def), and in DM that write would go to the local.
	var/datum/op_result/op_answer = op_topic_href(actor, hsrc, href_list)
	if(op_answer)
		return op_answer
	if(driven)
		input_compatibility().compatibility_topic(hsrc, actor, href_list) // a driver-built link: the table's row, as the actor (a player's reaches it through Topic())
		return null
	sender?.input_topic(hsrc, href, href_list)
	return null

/// say: the message is processed by the mob's say(). Never dropped.
/datum/input_event/say
	var/message as text|null

/datum/input_event/say/New(mob/user, text as text)
	..(user)
	message = text

/datum/input_event/say/event_key()
	return "input.say"

/datum/input_event/say/resolve()
	actor.input_say(message)
	return null

/// Point To: a repeated point keeps only the latest.
/datum/input_event/point
	var/atom/pointing_at

/datum/input_event/point/New(mob/user, atom/target)
	..(user)
	if(target)
		pointing_at = target // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input

/datum/input_event/point/coalesce_key()
	return "point"

/datum/input_event/point/subject()
	return pointing_at

/datum/input_event/point/event_key()
	return "input.point"

/datum/input_event/point/resolve()
	actor.input_point(pointing_at)
	return null

/// world.Reboot(): who asked, and whether the world goes on to reboot (the hook, input_reboot()). It resolves on arrival whatever the tick says:
/// a reboot waits for no drain, and a server-side one has no actor.
/datum/input_event/reboot
	resolve_threshold = 1000
	rate_limited = FALSE
	var/reason = 0 as num
	var/fast_track = FALSE as num
	/// What the hook answered: TRUE when the native reboot goes on.
	var/proceed = FALSE as num
	/// TRUE once the hook returned (an input that sleeps detaches in input_run(), so a hook that slept has not).
	var/finished = FALSE as num

/datum/input_event/reboot/New(mob/user, reboot_reason as num, reboot_fast_track as num)
	..(user)
	reason = reboot_reason
	fast_track = reboot_fast_track

/datum/input_event/reboot/lane_key()
	return "reboot"

/datum/input_event/reboot/gate()
	return null

/datum/input_event/reboot/event_key()
	return "input.reboot"

/datum/input_event/reboot/resolve()
	proceed = world.input_reboot(actor, reason, fast_track)
	finished = TRUE
	return null

// ---------------------------------------------------------------- the system

// What the inbox remembers about one client between its inputs, a list by these indexes (kept under the lane's REF text, so a client that leaves is not held, and
// forgotten after a minute of nothing): the rate window, the refusal bursts, the time near the cap, an unreleased press.
#define INPUT_LANE_RATE_START 1
#define INPUT_LANE_RATE_COUNT 2
/// When the last input of the lane was refused, and when the player was last told (null: never).
#define INPUT_LANE_LAST_REFUSAL 3
#define INPUT_LANE_LAST_NOTICE 4
/// When the inbox first reached INPUT_CLIENT_NEAR_CAP in this run of it, and when the server last warned.
#define INPUT_LANE_NEAR_SINCE 5
#define INPUT_LANE_LAST_NEAR_WARNING 6
/// TRUE from a press that ran until its release runs.
#define INPUT_LANE_PRESSED 7
#define INPUT_LANE_TOUCHED 8

SYSTEM_DEF(input)
	name = "Input"
	phase = KERNEL_PHASE_K
	latency_class = LATENCY_L0
	init_stage = INITSTAGE_EARLY
	/// lane key (a client, or a mob with none) -> its queue: /datum/input_event, oldest first.
	var/list/inboxes = list() //: list(/client|/datum|text = list(/datum/input_event))
	/// The event whose resolve() is running right now (run_event() sets it around the call and puts the outer one back after), or null
	/// between inputs. Read through input_resolving().
	var/datum/input_event/resolving
	/// The lane keys that have a queue, in the order the drain serves them (round-robin).
	var/list/ready = list() //: list(/client|/datum|text)
	/// The lane key the next drain starts with (set when a drain ran out of budget in the middle of a round).
	var/next_source //: /client|/datum|text|null
	/// TRUE/FALSE forces the "does the tick have room" answer (test builds); null asks the tick.
	var/room_override as num|null
	/// Counters since boot.
	var/resolved_in_place = 0 as num
	var/resolved_queued = 0 as num
	var/queued = 0 as num
	var/coalesced = 0 as num
	var/dropped_cap = 0 as num
	var/dropped_stale = 0 as num
	var/faults = 0 as num
	/// The deepest any inbox got.
	var/queue_high_water = 0 as num
	var/last_drop_log = 0 as num
	/// When the last expired input was logged (one line a second at most).
	var/last_expiry_log = 0 as num
	/// Inputs refused over a client's hard cap or rate limit, and inputs that waited past their max_wait, since boot.
	var/hard_refused = 0 as num
	var/rate_refused = 0 as num
	var/expired = 0 as num
	var/near_cap_warnings = 0 as num
	/// lane key REF text -> that lane's state (INPUT_LANE_*).
	var/list/lanes = list() //: list(text = list(/datum|/client|num|text))
	var/next_lane_prune = 0 as num
	/// TRUE while the drain item is parked (the drain found nothing queued): the enqueue that ends the idle wakes it, and every other
	/// enqueue reads this flag instead of looking the item up.
	var/drain_parked = FALSE as num
	/// lane key -> list(REF of the target, kernel clock until): the double click just submitted on an atom that tells one apart, whose second
	/// press's release still comes as a Click (submit_double(), take_double_tail()).
	var/list/double_tails //: list(/client|/datum|text = list(num|text|/datum))
	/// Those trailing Clicks dropped since boot.
	var/double_tails_dropped = 0 as num
	/// Clicks held for a double click since boot, and how each ended: dropped for the double click's entry, or run as a single click.
	var/held_total = 0 as num
	var/held_cancelled = 0 as num
	var/held_released = 0 as num

CAPABILITIES(/datum/system/input)
	ref_one(nameof(resolving))

/datum/system/input/reactions()
	. = ..()
	. += work_every(WORK_EVERY_TICK, PROC_REF(drain_step), phase = KERNEL_PHASE_K, lane = LANE_URGENT)
	. += work_every(WORK_EVERY_TICK, PROC_REF(key_step), phase = KERNEL_PHASE_K, lane = LANE_URGENT, after = list("[/datum/system/input]:drain_step"))

/// Forces the "does the tick have room" answer (TRUE: inputs resolve on the spot, FALSE: they queue), or null to ask the tick again.
/// For tests and the benchmarks' synthetic input.
/proc/input_force_room(room as num) as null
	SSinput.room_override = room

/// Hands an event to the inbox. Returns TRUE when it resolved on the spot (E.result holds what it reported), FALSE when it
/// was queued or dropped.
/proc/input_submit(datum/input_event/E) as num
	return SSinput.submit(E)

/// The input event being resolved right now: the player's click, drag, menu pick, window action, ... whose handling is running in this
/// call stack, or null (a timer, a Life step, an AI, server code). Code that must act on "what the player just did" later (replay it after
/// an answer, code/content/vore/prefs/pref_ask.dm) reads it here. Reads only.
/proc/input_resolving() as /datum/input_event
	return SSinput?.resolving

/// BYOND's Click (code/engine/kernel/entry.dm): a plain click on an atom that tells a double click apart is held for INPUT_DOUBLE_CLICK_WINDOW
/// (SSinput.hold_click()); any other click goes to the inbox at once, as input_submit() would take it. Returns TRUE when it resolved on the spot.
/proc/input_submit_click(datum/input_event/click/E) as num
	if(input_click_waits_for_double(E.target, E.params, E.actor))
		if(SSinput.take_double_tail(E))
			return FALSE
		SSinput.hold_click(E)
		return FALSE
	return SSinput.submit(E)

/// BYOND's DblClick: the click held for it, when it was on the same target, waits for it (SSinput.submit_double()), and the double click goes to the inbox.
/proc/input_submit_double_click(datum/input_event/click/double/E) as num
	return SSinput.submit_double(E)

/// Does a click on `target` wait to see whether a double click follows? Only a plain click (input_click_plain()) on a type that declares a
/// double_click_on() entry whose handler is not its click_on() handler again: a type that answers both with one handler counts the second press as
/// one more click, so there is nothing to tell apart. Every other click (no double click declared, examine, pull, point, the menu) is not held.
/// A target whose entry stands in for another atom (double_click_on(via =): a HUD slot for its item) waits only when that atom, as `actor` finds
/// it now, would wait itself.
/proc/input_click_waits_for_double(atom/target, params as text, mob/actor = null) as num
	if(!target || QDELETED(target))
		return FALSE
	var/datum/lifeform_plan/P = input_plan_of(target)
	if(!P)
		return FALSE
	var/double_handler
	var/click_handler
	var/via
	for(var/datum/centry/C as anything in P.inputs)
		var/datum/entry/E = C.item
		var/input = E.args["input"]
		if(input == INPUT_DOUBLE_CLICK && isnull(double_handler))
			double_handler = E.args["handler"]
			via = E.args["via"]
		else if(input == INPUT_CLICK_ON && isnull(click_handler))
			click_handler = E.args["handler"]
	if(isnull(double_handler) || double_handler == click_handler)
		return FALSE
	if(via)
		var/atom/stands_for = istext(via) && hascall(target, via) ? call_named(target, via, actor) : null
		if(!isatom(stands_for) || stands_for == target || !input_click_waits_for_double(stands_for, params, actor))
			return FALSE
	return input_click_plain(params)

/// A plain right click: the right button with no modifier key (alt-right is the secondary alternate, shift, ctrl and the middle button are clicks of their own).
/proc/input_click_right_plain(params as text) as num
	if(!params)
		return FALSE
	var/list/mods /*: list(text = text) */ = params2list(params)
	return !!mods["right"] && !(mods["shift"] || mods["ctrl"] || mods["alt"] || mods["middle"])

/// What a plain right click on this atom does by itself, instead of what the click router would do (the player's right-click binding: nothing by default): TRUE when it did it. Content
/// overrides it (a container toggles its cell grid, code/content/inventory/cell_grid_input.dm); the host answers nothing.
/atom/proc/input_right_click(mob/user, params as text) as num
	return FALSE

/// A plain click: the left button (or none named, a driver's click) with no modifier key. Shift, ctrl and alt (examine, pull, the alt action), the
/// middle button (point) and the right button (a container's own right click) are clicks of their own, never the first half of a double click a type declares.
/proc/input_click_plain(params as text) as num
	if(!params)
		return TRUE
	var/list/mods /*: list(text = text) */ = params2list(params)
	return !(mods["shift"] || mods["ctrl"] || mods["alt"] || mods["middle"] || mods["right"])

// A click held for a double click waits at the head of its client's inbox (hold_click()), where every input of the client's waits, with hold_until set:
// the inbox's queue is what holds it, so nothing else names it. The drain serves the feedback inputs behind it (a press, a hover) and releases it when
// its window ends; an input that acts releases it on arrival (submit()), so it keeps its place before that input; the DblClick on the same target
// marks it for the double click (submit_double()), whose resolve() takes it out (take_click_held_for()) and drops it or runs it.

/// The click held at the head of `queue` (a client's inbox), or null.
/datum/system/input/proc/held_head(list/queue /*: list(/datum/input_event) */) as /datum/input_event/click
	if(!length(queue))
		return null
	var/datum/input_event/click/head = queue[1]
	return (istype(head) && head.hold_until) ? head : null

/// Holds `E`, a plain click on an atom that declares a double click, for INPUT_DOUBLE_CLICK_WINDOW at the head of its client's inbox (behind anything
/// already waiting there). A click already held there runs first, as the single click it was.
/datum/system/input/proc/hold_click(datum/input_event/click/E) as null
	var/source = E.lane_key()
	var/datum/input_event/click/head = held_head(inboxes[source])
	if(head)
		release_head(source, "another click arrived")
	E.hold_until = op_now() + INPUT_DOUBLE_CLICK_WINDOW
	held_total++
	log_input("Input: held [E.actor ? key_name(E.actor) : "nobody"]'s click on [E.target] ([E.target.type]) for [INPUT_DOUBLE_CLICK_WINDOW] ds: it declares a double click ([held_total] held so far).")
	enqueue(E, source, inboxes[source])

/// BYOND's DblClick: a click held on the same target waits for this double click (its resolve() decides, take_click_held_for()), for one more
/// window at most, so a double click that never resolves cannot hold it for ever. Then the double click goes to the inbox (submit()).
/datum/system/input/proc/submit_double(datum/input_event/click/double/D) as num
	var/datum/input_event/click/head = held_head(inboxes[D.lane_key()])
	if(head && head.target == D.target && !head.for_double)
		log_input("Input: [D.actor ? key_name(D.actor) : "nobody"] double-clicked [D.target] ([D.target?.type]) [INPUT_DOUBLE_CLICK_WINDOW - (head.hold_until - op_now())] ds after the click held for it.")
		head.for_double = TRUE
		head.hold_until = op_now() + INPUT_DOUBLE_CLICK_WINDOW
	// The release of the double click's second press reaches the server as one more Click on the same target, after the DblClick (a real client
	// sends Click, DblClick, Click for one double click: seen in the test server's input log, the third about 0.1 s after the DblClick). On an
	// atom that tells a double click apart that Click is part of the double click, not a click of its own: take_double_tail() drops it.
	if(D.target && input_click_waits_for_double(D.target, D.params, D.actor))
		LAZYSET(double_tails, D.lane_key(), list(REF(D.target), op_now() + INPUT_DOUBLE_CLICK_WINDOW))
	return submit(D)

/// Is `E` the Click a real client sends when the second press of a double click on the same target is let go (submit_double())? It is dropped, and
/// logged; TRUE when it was. Only the first Click on that target within INPUT_DOUBLE_CLICK_WINDOW of the DblClick is taken, so a click after it
/// is a click again.
/datum/system/input/proc/take_double_tail(datum/input_event/click/E) as num
	var/source = E.lane_key()
	var/list/tail = LAZYACCESS(double_tails, source)
	if(!tail)
		return FALSE
	LAZYREMOVE(double_tails, source)
	if(tail[1] != REF(E.target) || op_now() > tail[2])
		return FALSE
	double_tails_dropped++
	log_input("Input: dropped [E.actor ? key_name(E.actor) : "nobody"]'s click on [E.target] ([E.target?.type]): the release of the double click on it, not a click of its own ([double_tails_dropped] dropped so far).")
	return TRUE

/// The click held for the double click `D` (on its target, its DblClick arrived), taken out of the inbox; null when there is none.
/datum/system/input/proc/take_click_held_for(datum/input_event/click/double/D) as /datum/input_event/click
	var/source = D.lane_key()
	var/list/queue = inboxes[source]
	var/datum/input_event/click/head = held_head(queue)
	if(!head || !head.for_double || head.target != D.target)
		return null
	queue.Cut(1, 2)
	if(!length(queue))
		inbox_done(source)
	head.hold_until = 0
	head.for_double = FALSE
	return head

/// The click held at the head of `source`'s inbox runs as the single click it was: `why` is logged.
/datum/system/input/proc/release_head(source /*: /client|/datum|text */, why as text) as null
	var/list/queue = inboxes[source]
	var/datum/input_event/click/head = held_head(queue)
	if(!head)
		return
	queue.Cut(1, 2)
	if(!length(queue))
		inbox_done(source)
	release_click(head, why)

/// A held click, out of the inbox, runs as a single click: it arrives anew (the hold was the server's wait, not the player's), so it resolves on the
/// spot while the tick has room and else waits in order. It is gated first, as a queued input is: the actor, the client or the target may have gone.
/datum/system/input/proc/release_click(datum/input_event/click/E, why as text) as null
	E.hold_until = 0
	E.for_double = FALSE
	E.arrived_clock = op_now()
	var/reason = E.gate()
	if(reason)
		dropped_stale++
		log_input("Input: [E.actor ? key_name(E.actor) : "nobody"]'s held click on [E.target] ([E.target?.type]) was dropped when released ([why]): [reason].")
		return
	held_released++
	log_input("Input: released [key_name(E.actor)]'s held click on [E.target] ([E.target.type]) as a single click: [why].")
	submit(E)

/datum/system/input/proc/submit(datum/input_event/E) as num
	var/source = E.lane_key()
	var/list/queue = inboxes[source]
	var/datum/input_event/click/head = held_head(queue)
	if(head)
		if(E.releases_held_click(head))
			// The client's held click came first: it runs (or queues) before this input.
			release_head(source, "a later [E.event_key()] from the same client arrived")
		else if(length(queue) == 1)
			queue = null // only a held click waits, and this input does not release it: it does not wait behind it
	if(E.rate_limited)
		E.actor?.input_activity()
	E.arrived_time = world.time // ALLOW(sys_world_time_write): the inbox's own arrival stamp, read for the wait metrics, not an entity expiry
	E.arrived_usage = TICK_USAGE
	E.arrived_clock = op_now()
	if(E.rate_limited && source && !E.coalesce_key() && rate_exceeded(source))
		// An input that cannot coalesce is not bounded by the soft cap, so its rate is: the newest is refused, never one already waiting.
		rate_refused++
		refuse(E, source, "more than [INPUT_CLIENT_RATE_MAX] such inputs in [INPUT_RATE_WINDOW / (1 SECONDS)] second")
		return FALSE
	if(queue)
		queue = inboxes[source] // what is waiting now (a released click may have run or queued)
	// has_room() inlined: this is the stretch between an input's arrival stamp and its dispatch stamp, which the wait metrics count.
#ifdef UNIT_TESTS
	if(!length(queue) && (isnull(room_override) ? TRUE : room_override)) // a test world boots through ticks past 100%: only room_override decides
#else
	if(!length(queue) && (isnull(room_override) ? (TICK_USAGE < E.resolve_threshold) : room_override))
#endif
		resolved_in_place++
		var/datum/kernel_latency/latency = Kernel.latency_state || kernel_latency()
		latency.input_immediate++
		latency.input_bins[1]++ // record_input(0): an input that ran on arrival waited no ticks
		run_event(E, FALSE, latency, TRUE)
		return TRUE
	enqueue(E, source, inboxes[source])
	return FALSE

/// Does the tick have room for `E` now: the test override, else TICK_USAGE under the event kind's threshold.
/datum/system/input/proc/has_room(datum/input_event/E) as num
	if(!isnull(room_override))
		return room_override
	return input_room(E)

/// The tick's own answer (no override).
/datum/system/input/proc/input_room(datum/input_event/E) as num
	return TICK_USAGE < E.resolve_threshold

/// Files `E` in `source`'s queue: a coalescible event replaces the queued one with its key, and a full inbox sheds its oldest
/// coalescible input (an event that cannot coalesce is kept, past the cap if it must).
/datum/system/input/proc/enqueue(datum/input_event/E, source /*: /client|/datum|text */, list/queue /*: list(/datum/input_event) */) as null
	if(!queue)
		queue = list()
		inboxes[source] = queue
		ready.Add(source)
		wake_work_item(PROC_REF(drain_step))
	var/key = E.coalesce_key()
	E.queued_key = key
	if(key)
		for(var/i in length(queue) to 1 step -1)
			var/datum/input_event/older = queue[i]
			if(older.queued_key == key)
				queue.Cut(i, i + 1)
				coalesced++
				break
	if(length(queue) >= INPUT_CLIENT_MAX)
		var/dropped = FALSE
		for(var/i in 1 to length(queue))
			var/datum/input_event/older = queue[i]
			if(older.queued_key && older.sheddable())
				queue.Cut(i, i + 1)
				note_drop(older, "the inbox is full")
				dropped = TRUE
				break
		if(!dropped && key && E.sheddable())
			// Nothing in the inbox can be shed and this one could be: it goes.
			note_drop(E, "the inbox is full of inputs that cannot be dropped")
			return
	if(length(queue) >= INPUT_CLIENT_HARD_MAX)
		// Nothing left to shed and the inbox is full of inputs that cannot be dropped: the newest is refused, and said so.
		hard_refused++
		refuse(E, source, "the inbox holds [INPUT_CLIENT_HARD_MAX] waiting inputs")
		return
	queue += E
	queued++
	kernel_latency().input_queued++
	if(length(queue) > queue_high_water)
		queue_high_water = length(queue)
	watch_near_cap(source, length(queue))
	km_meter().verb_queued(length(queue))

/// A coalescible input was dropped over the cap: counted, and logged at most once a second.
/datum/system/input/proc/note_drop(datum/input_event/E, why as text) as null
	dropped_cap++
	kernel_latency().input_dropped++
	if(world.time - last_drop_log >= 1 SECONDS) // ALLOW(sys_world_time_expiry): the inbox's own log throttle, not an entity expiry
		last_drop_log = world.time // ALLOW(sys_world_time_write): the inbox's own log throttle, not an entity expiry
		log_world("Input: dropped a [E.type] from [E.actor ? key_name(E.actor) : "nobody"]: [why] (inbox cap [INPUT_CLIENT_MAX], [dropped_cap] dropped so far).")

/// Resolves one event now (from its arrival, or from the drain). `waited` events were queued: their wait is recorded.
/// `on_arrival`: it is resolving in the call that received it, so a player's own input (not a driver-built one) cannot have gone
/// stale since BYOND handed it over, and its gate is not asked.
/datum/system/input/proc/run_event(datum/input_event/E, waited = TRUE as num, datum/kernel_latency/latency = null, on_arrival = FALSE as num) as null
	latency ||= Kernel.latency_state || kernel_latency()
	if(waited)
		latency.record_input((world.time - E.arrived_time) / world.tick_lag)
		km_meter().verb_run(E.arrived_time, E.arrived_usage)
		resolved_queued++
	var/reason = (on_arrival && !E.driven) ? null : E.gate()
	if(reason)
		if(reason == /datum/msg/input/too_late)
			expired++
			// Not told to the player (playtest 2026-11-08: three of these in chat during a stalled join read as the server losing their input). Only
			// clicks, drags, the wheel and hover feedback expire; a Topic, a verb or a window action never does. The log keeps the count.
			if(world.time - last_expiry_log >= 1 SECONDS) // ALLOW(sys_world_time_expiry): the inbox's own log throttle, not an entity expiry
				last_expiry_log = world.time // ALLOW(sys_world_time_write): the inbox's own log throttle, not an entity expiry
				log_world("Input: a [E.type] from [E.actor ? key_name(E.actor) : "nobody"] waited past its [E.max_wait] ds and was dropped ([expired] so far).")
		else
			dropped_stale++
		TEST_REC_OUTCOME(E.event_key(), ACT_REFUSED, reason, E.actor)
		TEST_REC_LOG(E.event_key(), ACT_REFUSED, E.origin, E.actor, E.subject(), "[reason]")
		return
	var/datum/tick_meter/meter = km_holder().meter || km_meter()
	var/entry_time = world.time
	var/dispatch_usage = E.metered_as_click ? meter.click_dispatched(E.arrived_time, E.arrived_usage) : 0
	// input_resolving() names E while it resolves; an input resolved inside another (a held click released, a replay) puts the outer one back.
	// input_run() returns when the resolve sleeps, so a slept input is no longer the one resolving.
	var/datum/input_event/outer = resolving
	rel_set(src, nameof(resolving), E)
	try
		E.result = world.input_run(E.actor, E) // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	catch(var/exception/fault) // ALLOW(silent_catch): the inbox is the kernel's own isolation point: one input's runtime must not stop the drain
		faults++
		kernel().report_fault(fault, "input event [E.type] runtime: [fault] ([fault.file]:[fault.line])")
	if(outer && !QDELETED(outer))
		rel_set(src, nameof(resolving), outer)
	else
		rel_clear(src, nameof(resolving))
	if(E.metered_as_click)
		meter.click_done(entry_time, dispatch_usage)

/// Runs `E.resolve()` as `user_mob` (usr), and puts usr back.
/// Deliberate native-input shim: unconverted callbacks still receive BYOND's acting mob through usr; engine event records carry actor explicitly.
/world/proc/input_run(mob/user_mob, datum/input_event/E) as /datum/op_result
	set waitfor = FALSE // ALLOW(scheduler): kernel code: an input that sleeps (a legacy Topic) detaches here instead of holding phase K
	var/temp = usr // the inbox runs an input as its actor: the engine sets usr for a resolved input
	usr = user_mob
	try
		. = E.resolve()
	catch(var/exception/fault)
		// usr is put back before the fault goes on to the drain's catch, so the rest of the tick never runs as this actor.
		usr = temp
		throw fault
	usr = temp

/// Phase K: serves the queues round-robin, each client's oldest first, under the input budget (one event at least).
/datum/system/input/proc/drain_step(dt as num, unlimited = FALSE as num) as num
	if(op_now() >= next_lane_prune)
		next_lane_prune = op_now() + 1 MINUTES
		prune_lanes()
	if(!length(ready))
		// Nothing queued: the item parks and the next enqueue() wakes it (no per-tick poll of an empty inbox).
		drain_parked = TRUE
		return STEP_PARK
	var/started = TICK_USAGE
	// `unlimited`, or a test owning the kernel clock: no budget, so a loaded test machine cannot change how many events a drain serves.
	var/limit = (unlimited || !isnull(kernel().test_now)) ? WORK_TEST_LIMIT : min(Kernel.current_ticklimit, started + KERNEL_INPUT_CAP)
	var/served = 0
	// Start with the client after the last one the previous drain reached, so a budget that runs out in the middle of a round
	// does not always shed the same clients.
	var/list/serving = ready.Copy()
	var/start = next_source ? serving.Find(next_source) : 1
	if(start > 1)
		serving = serving.Copy(start) + serving.Copy(1, start)
	next_source = null
	while(length(serving))
		var/list/still = list()
		for(var/source in serving)
			if(served && TICK_USAGE >= limit)
				next_source = source
				kernel_latency().input_over_cap++
				charge_drain(started)
				return STEP_DONE
			var/list/queue = inboxes[source]
			if(!length(queue))
				inbox_done(source)
				continue
			var/datum/input_event/click/head = held_head(queue)
			if(head)
				if(op_now() >= head.hold_until)
					release_head(source, head.for_double ? "its double click never resolved" : "no double click came in [INPUT_DOUBLE_CLICK_WINDOW] ds")
					served++
					if(length(inboxes[source]))
						still += source
					continue
				if(length(queue) < 2)
					continue // only a click held for a double click waits: the lane stays ready, and the drain looks again next tick
				// What waits behind a held click does not release it (submit()): a press, a hover, the double click it waits for.
				var/datum/input_event/behind = queue[2]
				queue.Cut(2, 3)
				if(length(queue) > 1)
					still += source
				served++
				run_event(behind)
				continue
			var/datum/input_event/E = queue[1]
			queue.Cut(1, 2)
			if(length(queue))
				still += source
			else
				inbox_done(source)
			served++
			run_event(E)
		serving = still
	charge_drain(started)
	return STEP_DONE

/// The drain's cost is the input system's, and input cost in the tick record.
/datum/system/input/proc/charge_drain(started as num) as null
	var/ms = TICK_USAGE_TO_MS(started)
	if(ms <= 0)
		return
	var/datum/tick_meter/meter = km_meter()
	meter.charge(KM_SYS_INPUT, ms)
	meter.input_ms += ms

/// `source`'s queue is empty: it leaves the round.
/datum/system/input/proc/inbox_done(source /*: /client|/datum|text */) as null
	inboxes -= source
	ready?.Remove(source)
	var/list/L = lanes["[REF(source)]"]
	if(L)
		L[INPUT_LANE_NEAR_SINCE] = null

/// Phase K, after the drain: every client's held keys (the movement loop SSinput ran).
/datum/system/input/proc/key_step(dt as num) as num
	SHOULD_NOT_SLEEP(TRUE)
	var/list/clients /*: list(/client) */ = GLOB.clients
	if(!length(clients))
		// No one is connected: parked until a client joins (client/New wakes it).
		return STEP_PARK
	for(var/i in 1 to length(clients))
		var/client/C = clients[i]
		C?.input_key_loop()
	return STEP_DONE

/// The events waiting for `source` (a client, or a mob with none), oldest first. The store's own list: read it only.
/datum/system/input/proc/waiting(source /*: /client|/datum|text */) as /list /*returns: list(/datum/input_event)*/
	return inboxes[source] || list()

/// Total events queued across every inbox.
/datum/system/input/proc/queued_total() as num
	. = 0
	for(var/source in inboxes)
		. += length(inboxes[source])

/// Test builds: forgets every queued event and the room override, so one test's inputs never reach the next.
/datum/system/input/proc/reset_for_test() as null
	inboxes = list()
	ready = list()
	next_source = null
	room_override = null
	lanes = list()

/datum/system/input/stat_entry(msg as text)
	return "[msg] I:[resolved_in_place + resolved_queued] Q:[queued_total()]"

/datum/system/input/metrics()
	. = ..()
	.["resolved_in_place"] = resolved_in_place
	.["resolved_queued"] = resolved_queued
	.["queued"] = queued
	.["coalesced"] = coalesced
	.["dropped_cap"] = dropped_cap
	.["dropped_stale"] = dropped_stale
	.["faults"] = faults
	.["queue_high_water"] = queue_high_water
	.["hard_refused"] = hard_refused
	.["rate_refused"] = rate_refused
	.["expired"] = expired
	.["near_cap_warnings"] = near_cap_warnings
	.["held_clicks"] = held_total
	.["held_cancelled"] = held_cancelled
	.["held_released"] = held_released
	var/list/depth = depth_stats()
	.["depth_max"] = depth[1]
	.["depth_p95"] = depth[2]

/// The state of `source`'s lane, made on first use.
/datum/system/input/proc/lane_of(source /*: /client|/datum|text */) as /list /*returns: list(/client|/datum|null|num|text)*/
	var/key = "[REF(source)]"
	var/list/L = lanes[key]
	if(!L)
		L = list(0, 0, null, null, null, null, FALSE, 0)
		lanes[key] = L
	L[INPUT_LANE_TOUCHED] = op_now()
	return L

/// Has `source` sent more inputs that cannot coalesce than INPUT_CLIENT_RATE_MAX in the current INPUT_RATE_WINDOW (this one counted)?
/datum/system/input/proc/rate_exceeded(source /*: /client|/datum|text */) as num
	var/list/L = lane_of(source)
	var/now = op_now()
	if(now - L[INPUT_LANE_RATE_START] >= INPUT_RATE_WINDOW)
		L[INPUT_LANE_RATE_START] = now
		L[INPUT_LANE_RATE_COUNT] = 0
	L[INPUT_LANE_RATE_COUNT]++
	return L[INPUT_LANE_RATE_COUNT] > INPUT_CLIENT_RATE_MAX

/// Refuses `E`: counted by the caller, logged (once per burst, to staff too), and the player told (at most every INPUT_REFUSE_NOTICE_EVERY). Never silent.
/datum/system/input/proc/refuse(datum/input_event/E, source /*: /client|/datum|text */, why as text) as null
	var/list/L = lane_of(source)
	var/now = op_now()
	var/kind = E.event_key()
	TEST_REC_OUTCOME(kind, ACT_REFUSED, /datum/msg/input/flood, E.actor)
	TEST_REC_LOG(kind, ACT_REFUSED, E.origin, E.actor, E.subject(), "refused: [why]")
	if(isnull(L[INPUT_LANE_LAST_REFUSAL]) || now - L[INPUT_LANE_LAST_REFUSAL] >= INPUT_REFUSE_BURST_GAP)
		var/who = E.actor ? key_name(E.actor) : "nobody"
		log_world("Input: refused a [kind] from [who]: [why] ([hard_refused] hard-cap and [rate_refused] rate refusals so far).")
		world.input_flood_report(E.actor, kind, why)
	L[INPUT_LANE_LAST_REFUSAL] = now
	if(isnull(L[INPUT_LANE_LAST_NOTICE]) || now - L[INPUT_LANE_LAST_NOTICE] >= INPUT_REFUSE_NOTICE_EVERY)
		L[INPUT_LANE_LAST_NOTICE] = now
		op_tell(E.actor, /datum/msg/input/flood)

/// `source`'s inbox now holds `depth` events: a client that stays at INPUT_CLIENT_NEAR_CAP or more for INPUT_NEAR_CAP_WARN gets a warning in the server log.
/datum/system/input/proc/watch_near_cap(source /*: /client|/datum|text */, depth as num) as null
	var/list/L = lane_of(source)
	if(depth < INPUT_CLIENT_NEAR_CAP)
		L[INPUT_LANE_NEAR_SINCE] = null
		return
	var/now = op_now()
	if(isnull(L[INPUT_LANE_NEAR_SINCE]))
		L[INPUT_LANE_NEAR_SINCE] = now
		return
	var/last_warning = L[INPUT_LANE_LAST_NEAR_WARNING]
	if(now - L[INPUT_LANE_NEAR_SINCE] >= INPUT_NEAR_CAP_WARN && (isnull(last_warning) || now - last_warning >= INPUT_NEAR_CAP_REPEAT))
		L[INPUT_LANE_LAST_NEAR_WARNING] = now
		near_cap_warnings++
		var/mob/who = ismob(source) ? source : null
		if(!who && istype(source, /client))
			var/client/C = source
			who = C.mob
		log_world("WARNING: Input: [who ? key_name(who) : "a client"]'s inbox has held [depth] of its [INPUT_CLIENT_MAX] inputs for [(now - L[INPUT_LANE_NEAR_SINCE]) / (1 SECONDS)] seconds.")

/// The deepest inbox and the 95th percentile of the inbox depths, over the clients that have one waiting: list(max, p95).
/datum/system/input/proc/depth_stats() as /list /*returns: list(num)*/
	var/list/depths = list()
	for(var/source in inboxes)
		depths += length(inboxes[source])
	if(!length(depths))
		return list(0, 0)
	depths = sortTim(depths, GLOBAL_PROC_REF(cmp_numeric_asc))
	return list(depths[length(depths)], depths[max(1, CEILING(length(depths) * 0.95, 1))])

/// Did the press of `source`'s last mouse button run and its release not yet?
/datum/system/input/proc/press_ran(source /*: /client|/datum|text */) /*returns: num|text|/client|/datum*/
	var/list/L /*: list(/client|/datum|num|text) */ = lanes["[REF(source)]"]
	return L ? L[INPUT_LANE_PRESSED] : FALSE

/datum/system/input/proc/note_press(source /*: /client|/datum|text */, down as num) as null
	var/list/L = lane_of(source)
	L[INPUT_LANE_PRESSED] = down

/// Forgets the lanes that have been quiet for a minute.
/datum/system/input/proc/prune_lanes() as null
	var/now = op_now()
	for(var/key in lanes)
		var/list/L /*: list(/client|/datum|num|text) */ = lanes[key]
		if(now - L[INPUT_LANE_TOUCHED] >= 1 MINUTES && !L[INPUT_LANE_PRESSED])
			lanes -= key

/// The inbox's counters and depths (SSinput.metrics()), for the server metrics source (code/content/metrics/metrics_sources.dm).
/proc/input_metrics() as /list /*returns: list(text = json)*/
	return SSinput.metrics()

// ---------------------------------------------------------------- the resolver seams (E2)
// input_resolve_click(), input_resolve_menu() and input_resolve_ui() are code/engine/parts/inputs.dm.

// ---------------------------------------------------------------- the driver's entry points

/// The click params a gesture stands for.
/proc/input_params_for(gesture as text) as text
	switch(gesture)
		if(GESTURE_SHIFT)
			return "left=1;shift=1"
		if(GESTURE_CTRL)
			return "left=1;ctrl=1"
		if(GESTURE_ALT)
			return "left=1;alt=1"
		if(GESTURE_MIDDLE)
			return "middle=1"
		if(GESTURE_ALT_RIGHT)
			return "right=1;alt=1"
	return "left=1"

/// Resolves a click through the input inbox as origin `origin` would, and returns the op's /datum/op_result (null outcome
/// while it waits), or null when nothing resolved (queued, dropped, or E2's resolver is not there yet).
/proc/inbox_click(mob/actor, atom/target, atom/movable/held, gesture as text, origin as num) as /datum/op_result
	var/datum/input_event/click/E = new(actor, target, null, "mapwindow.map", input_params_for(gesture))
	E.driven = TRUE
	E.origin = origin || ORIGIN_CLICK
	E.gesture = gesture
	E.held = held // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	input_submit(E)
	return E.result

/// Drags `dragged` onto `over` through the input inbox as a player's drag would: the target's ops see it as the held atom. Returns the op's /datum/op_result.
/proc/inbox_drag(mob/actor, atom/dragged, atom/over) as /datum/op_result
	var/datum/input_event/drag/E = new(actor, dragged, over)
	E.driven = TRUE
	input_submit(E)
	return E.result

/// Presses a window button: the args cross the schema boundary, the op's ui_act() binding matches. Returns the op's /datum/op_result.
/proc/inbox_ui(mob/actor, datum/window, action as text, list/args /*: list(text = json|path|/datum) */) as /datum/op_result
	var/datum/input_event/ui_act/E = new(actor, null, action, args)
	E.driven = TRUE
	E.window = window // ALLOW(ownership): a transient input record: the inbox drops it once resolved, and a relation would allocate an scheduler record per input
	input_submit(E)
	return E.result

/// Follows a topic link through the input inbox as a player's href would: the op of `holder` that names the href runs, origin ORIGIN_UI. Returns its
/// /datum/op_result, or null when no op names it.
/proc/inbox_topic(mob/actor, datum/holder, list/href_list /*: list(text = text) */) as /datum/op_result
	var/datum/input_event/topic/E = new(actor, holder, list2params(href_list), href_list)
	E.driven = TRUE
	input_submit(E)
	return E.result

/// Picks an op by key from a target's menu (origin ORIGIN_MENU), with `held` as the held item. Returns the op's /datum/op_result.
/proc/inbox_menu(mob/actor, atom/target, op_key as text, atom/movable/held) as /datum/op_result
	var/datum/input_event/menu/E = new(actor, target, op_key, held)
	E.driven = TRUE
	input_submit(E)
	return E.result
