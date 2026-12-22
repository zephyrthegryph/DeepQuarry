// Parts (doc/rewrite/final_api.html, section 9 "Ops and parts"; section 19 "E2, parts").
//
// An op is a list of parts. Every behaviour of an op is a part: a binding that says which input reaches it, a condition that says when it
// exists, a requirement that says what it needs, a wait, a cost, an effect, a message. A part is a flyweight /datum/entry subtype
// (entries.dm interns it by signature, so `hand()` is one datum wherever it is written and a type that adds nothing shares its parent's
// compiled table), its parameters are its `args`, and the stage hooks it implements are procs on its type:
//
//   match(A)       Match: TRUE when the op is what the actor is doing (silent on failure)
//   require(A)     Require: TRUE when allowed; reason(A) gives the /datum/msg type shown when not
//   wait_time(A)   Wait: how long
//   run_effect(A)  Do: the work, returning an OP_* report (the design's do(A); `do` is a DM keyword)
//
// The op compiler (plan.dm) reads the parts of an op and its extends, merges them by their combine rules into one /datum/op_plan, and the
// engine (run.dm) walks the plan stage by stage. Parts never hold per-act state: that lives on the act and the pending op.

/// Base of every part. Never instantiated.
/datum/entry/part
	kind = ENTRY_OP_PART
	/// The stages this part acts in (PART_STAGE_* bits): documentation for explain output and the build checks.
	var/stages = PART_STAGE_NONE as num
	/// The name explain output prints ("hand", "wait", "costs").
	var/part_name = "part" as text

/// The one text an explain dump prints for the part: "hand", "wait(30)", "costs(2, 1)".
/datum/entry/part/proc/describe() as text
	var/list/bits /*: list(text) */ = list()
	for(var/name in src.args)
		var/value = src.args[name]
		if(isnull(value) || value == FALSE)
			continue
		bits += islist(value) ? jointext(value, ", ") : "[value]"
	return length(bits) ? "[part_name]([jointext(bits, ", ")])" : part_name

/// Match: does the op match this input? Silent.
/datum/entry/part/proc/match(datum/act/op/A) as num
	return TRUE

/// Require: is it allowed now?
/datum/entry/part/proc/require(datum/act/op/A) as num
	return TRUE

/// The /datum/msg type shown when require() said no.
/datum/entry/part/proc/reason(datum/act/op/A) /*returns: num|text|path|/datum/msg/instance*/
	return /datum/msg/req_failed

/// Wait: how long, in deciseconds (0: no timed wait).
/datum/entry/part/proc/wait_time(datum/act/op/A) as num
	return 0

/// Do: the work. Returns OP_OK, OP_REFUSED, OP_REPLACED or OP_FAILED (nothing returned is OP_OK).
/datum/entry/part/proc/run_effect(datum/act/op/A) as num
	return OP_OK

/// Folds this part into the plan being compiled. `level` is the precedence level it was declared at (library default, the op's own parts,
/// a group extend, a key extend). The default is to do nothing: a part with no compile work only acts through its stage hooks.
/datum/entry/part/proc/compile(datum/op_plan/P, level as num) as null
	return

/// signature -> the one part made for it (part_make()), and the parts the declaration bake made. A real global: parts are made while the
/// globals are still being built.
GLOBAL_REAL_VAR(list/parts_interned) //: list(text = /datum/entry/part)

/// Builds (and interns) one part of `part_type` with the named `args` and the child entries it nests. A signature the declaration bake holds
/// is that bake's part.
/proc/part_make(part_type /*: path */, list/args /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */, list/children /*: list(/datum/entry) */) as /datum/entry/part
	if(!parts_interned)
		parts_interned = list()
	var/list/interned /*: list(text = /datum/entry/part) */ = parts_interned
	var/sig = "[part_type]|" + entry_signature(ENTRY_OP_PART, null, args, children)
	var/datum/entry/part/known = interned[sig] || declare_tables_interned(sig, "parts")
	if(known)
		return known
	var/datum/entry/part/P = new part_type
	P.args = args && length(args) ? args : null
	P.children = children && length(children) ? children : null
	P.sig = sig
	interned[sig] = P
	return P

/// A part's named argument, or null.
/datum/entry/part/proc/arg_value(name as text) /*returns: json|path|/datum|/file|/icon|/proc|list(/datum|path)*/
	return src.args ? src.args[name] : null

// ---- the op itself and the extend parts ----

/// The slots an op or an extend takes parts in. More than this many go in one list (a bundle).
#define OP_PART_SLOTS p1, p2, p3, p4, p5, p6, p7, p8, p9, p10, p11, p12, p13, p14, p15, p16
#define OP_PART_LIST list(p1, p2, p3, p4, p5, p6, p7, p8, p9, p10, p11, p12, p13, p14, p15, p16)

/// op(key, binding | inputs(bindings...), parts...): an op. The key is a literal: a capability's ops are namespaced by it automatically.
/proc/op(key as text, OP_PART_SLOTS /*: /datum/entry|list(/datum/entry) */) as /datum/entry
	if(!istext(key) || !length(key))
		declare_report("op(): the first argument is the op's key (a literal text), got [isnull(key) ? "null" : "[key]"]")
		return null
	return entry_make(ENTRY_OP, key, null, entry_flatten(OP_PART_LIST))

// ---- bindings ----

/// An input binding: which input reaches the op, with what origin, reach, provider affordance, authority, intent and tier (section 8).
/datum/entry/part/bind
	part_name = "binding"
	stages = PART_STAGE_MATCH
	/// BIND_*.
	var/bind_kind = BIND_HAND as text

/datum/entry/part/bind/hand
	part_name = "hand"
	bind_kind = BIND_HAND

/datum/entry/part/bind/tool
	part_name = "tool"
	bind_kind = BIND_TOOL

/datum/entry/part/bind/item
	part_name = "item"
	bind_kind = BIND_ITEM

/datum/entry/part/bind/stack
	part_name = "stack"
	bind_kind = BIND_STACK

/datum/entry/part/bind/in_hand
	part_name = "in_hand"
	bind_kind = BIND_IN_HAND

/datum/entry/part/bind/at_target
	part_name = "at_target"
	bind_kind = BIND_AT_TARGET

/datum/entry/part/bind/inside
	part_name = "inside"
	bind_kind = BIND_INSIDE

/datum/entry/part/bind/remote
	part_name = "remote"
	bind_kind = BIND_REMOTE

/datum/entry/part/bind/menu
	part_name = "menu"
	bind_kind = BIND_MENU

/datum/entry/part/bind/ui_act
	part_name = "ui_act"
	bind_kind = BIND_UI

/datum/entry/part/bind/topic
	part_name = "topic"
	bind_kind = BIND_TOPIC

/datum/entry/part/bind/ai
	part_name = "ai"
	bind_kind = BIND_AI

/datum/entry/part/bind/clicks
	part_name = "clicks"
	bind_kind = BIND_CLICKS

/datum/entry/part/bind/tk
	part_name = "tk"
	bind_kind = BIND_TK

/datum/entry/part/bind/observe
	part_name = "observe"
	bind_kind = BIND_OBSERVE

/// hand(): the actor's hand on the target.
/proc/hand() as /datum/entry/part
	return part_make(/datum/entry/part/bind/hand)

/// tool(Q): a held tool of quality Q on the target.
/proc/tool(quality as text) as /datum/entry/part
	return part_make(/datum/entry/part/bind/tool, list("quality" = list(quality)))

/// any_of_tools(Q...): a held tool of any of these qualities.
/proc/any_of_tools(... /*: text */) as /datum/entry/part
	return part_make(/datum/entry/part/bind/tool, list("quality" = entry_flatten(args)))

/// item(T): the held item is a T.
/proc/item(item_type /*: path */) as /datum/entry/part
	return part_make(/datum/entry/part/bind/item, list("type" = item_type))

/// stack(T, n): the held item is a stack of T, and n of its units are the op's cost.
/proc/stack(item_type /*: path */, n = 1 as num) as /datum/entry/part
	return part_make(/datum/entry/part/bind/stack, list("type" = item_type, "n" = n))

/// in_hand(): the held item used on itself.
/proc/in_hand() as /datum/entry/part
	return part_make(/datum/entry/part/bind/in_hand)

/// at_target(filter): the held item's op, done to a target of type `filter` (any target when null).
/proc/at_target(filter /*: path */ = null) as /datum/entry/part
	return part_make(/datum/entry/part/bind/at_target, list("filter" = filter))

/// inside(): acting on the container the actor is inside.
/proc/inside() as /datum/entry/part
	return part_make(/datum/entry/part/bind/inside)

/// remote(): through an interface at a distance (a silicon's remote use, a console).
/proc/remote() as /datum/entry/part
	return part_make(/datum/entry/part/bind/remote)

/// menu(button =, bind =, desc =, category =): chosen by key: an ability's button and keybind, or a target's menu entry. `desc` is the hover text the Menu shows beside
/// the label (what a verb's `set desc` was); op_menu() carries it as the row's "desc". `category` (ABILITY_CATEGORY_*) is the Abilities tab section the button
/// goes in when it is the mob's own op (ABILITY_CATEGORY_GENERAL for its settings; the species' section when not given); a carried item's, a ridden vehicle's
/// or a piloted exosuit's button goes in that source's section (op_ability.dm).
/// hotkey = TRUE opts the ability in to a number-key hotkey slot (ability_bindable()) without a key of its own: for a carried item's or a vehicle's op, whose
/// dedicated key (bind =) would act on the mob. An ability is bindable only when it says so, by `hotkey = TRUE` or by a `bind` that names a registered
/// keybinding (keybindings/abilities.dm): a passive, one-off or silly ability gets no key.
/// hint_tool = TRUE beside a tool() binding is no input of its own: the op's tool line stays hidden when the held item does not match, except that
/// this op is listed greyed, "needs a <tool>", so a player can discover the step (construction() ladders).
/// A menu() with no button and no other input of its op (a click, a drag, a double click, an Alt intent, the Alt + right click, a window button, in_hand())
/// is reached only from the shift-click Inspect tab's Actions list. The orphan guard (menu_orphan_guard.dm) fails on such an op unless it says why:
/// inspect_only = TRUE: the Inspect actions are its home on purpose (a rare setting, a second action of a type whose Alt-click is taken, a medical action
/// on a body row); by_key = TRUE: the game's own input names it by key (perform_op(), inbox_menu(): a container window's button, a HUD button, a right click).
/proc/menu(button = null as text, bind = null as text, desc = null as text, hint_tool = FALSE as num, category = null as text, inspect_only = FALSE as num, by_key = FALSE as num, hotkey = FALSE as num) as /datum/entry/part
	var/list/menu_args /*: list(text = num|text) */ = list("button" = button, "bind" = bind, "desc" = desc)
	if(istext(category))
		menu_args["category"] = category
	if(hint_tool)
		menu_args["hint_tool"] = TRUE
	if(inspect_only)
		menu_args["inspect_only"] = TRUE
	if(by_key)
		menu_args["by_key"] = TRUE
	if(hotkey)
		menu_args["hotkey"] = TRUE
	return part_make(/datum/entry/part/bind/menu, menu_args)

/// ai(): an AI controller or a script calls the op by key.
/proc/ai() as /datum/entry/part
	return part_make(/datum/entry/part/bind/ai)

/// clicks(): the actor's own op, performed on whatever the actor clicks (a player-controlled mob's natural weapon: the bite of a carp). The op belongs to the
/// actor and not to the clicked thing, so it is a candidate only on the actor's side; it is physical, so the actor has to be able to act. Beside ai(), it is
/// the input a player uses for the op an AI behaviour reaches by key.
/proc/clicks() as /datum/entry/part
	return part_make(/datum/entry/part/bind/clicks)

/// tk(): the hand's touch of a target the actor reaches only with its mind: out of every hand's reach, in sight, within TK_RANGE (the old INTERACT_TK; an
/// attack_tk() override). The telekinesis provider (AFF_TELEKINESIS, tk_ready(): a TK mutation, or powered kinesis gloves) does it, so the actor half of the hand gate
/// holds (a conscious actor who is not stunned) and the machine half never does: a mind has no posture or dexterity, and a machine's power is the op's own business.
/// The op sits one tier above hand ops, because a TK actor's other providers also reach what it sees (design: any hand op at range): at range the op
/// that means telekinesis goes first, and next to the actor the hand's op does.
/proc/tk() as /datum/entry/part
	return part_make(/datum/entry/part/bind/tk)

/// observer(): a ghost's click or menu pick on the target (the old INTERACT_OBSERVER, attack_ghost). The binding needs AFF_OBSERVE, which only the observer
/// mob provides (CAPABILITIES(/mob/observer/dead)), so no living actor ever reaches the op and a ghost reaches no hand, tool or remote op. Reach is REACH_ANY
/// (a ghost is anywhere it looks), it is not physical (no req_capable(): a ghost is dead by definition), and a target's requirements still apply.
/proc/observer() as /datum/entry/part
	return part_make(/datum/entry/part/bind/observe)

/// ui_act(args...) or ui_act("name", args...): a window button. The window action is the op's key unless a name is given. The arguments
/// are arg(name, schema) parts.
/proc/ui_act(name /*: text|/datum/entry/part */ = null, ... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	var/list/rest = args.Copy()
	var/action = null
	if(istext(name))
		action = name
		rest.Cut(1, 2)
	return part_make(/datum/entry/part/bind/ui_act, list("action" = action), entry_flatten(rest))

/// topic("key", args...): a Topic link.
/proc/topic(key as text, ... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	var/list/rest = args.Copy(2)
	return part_make(/datum/entry/part/bind/topic, list("key" = key), entry_flatten(rest))

/// topic_in(NAMESPACE, "key", args...): a Topic link in a separate href namespace (the View Variables dropdown, VV_TOPIC). A plain href never reaches it:
/// only a dispatch that names the namespace does (op_topic_href(..., namespace)), and that dispatch brings its own gate.
/proc/topic_in(namespace as text, key as text, ... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	var/list/rest = args.Copy(3)
	return part_make(/datum/entry/part/bind/topic, list("key" = key, "namespace" = namespace), entry_flatten(rest))

/// inputs(bindings...): the whole set of an op's bindings; in an extend it replaces them.
/proc/inputs(... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	return part_make(/datum/entry/part/inputs, null, entry_flatten(args))

/// binds(binding...): one more binding for an inherited op.
/proc/binds(... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	return part_make(/datum/entry/part/binds, null, entry_flatten(args))

/// Groups bindings (op(key, inputs(hand(), ui_act()), ...)).
/datum/entry/part/inputs
	part_name = "inputs"
	stages = PART_STAGE_MATCH

/datum/entry/part/binds
	part_name = "binds"
	stages = PART_STAGE_MATCH

/// A UI or topic argument: arg(name, schema) validates a value the player sent, arg(name, from = nameof(v)) takes a tracked var's schema.
/datum/entry/part/ui_arg
	part_name = "arg"

/// optional = TRUE: a link or button may leave the value out, and the handler gets null (a present value still crosses the schema).
/// among = SOURCE: a ref arg names its thing by the text of its ref, and is looked up only in SOURCE (TOPIC_IN_MOBS, TOPIC_IN_WORLD, TOPIC_IN_CONTENTS, a
/// proc on the holder that returns the list to search, ...: topic_resolve_ref()) instead of anywhere locate() reaches.
/proc/arg(name as text, datum/schema/schema = null, from = null as text, optional = FALSE as num, among = null as num|text) as /datum/entry/part
	return part_make(/datum/entry/part/ui_arg, list("name" = name, "schema" = schema, "from" = from, "optional" = optional, "among" = among))

/// takes("name", ...): the values a caller outside the op's own input may pass it: perform_op(actor, target, key, held, origin, authority, with = list("name" = v)).
/// The op reads one with A.arg("name") in a wait(PROC_REF(x)), a requirement, a handler or then(); a value the op does not name is dropped (and logged).
/// Not for a window or topic op, whose arg(name, schema) are validated for what a player sent; this is for the game's own hooks (an unbuckle, a resist, a
/// retried move), which already hold the values.
/proc/takes(... /*: text|list(text) */) as /datum/entry/part
	var/list/names /*: list(text) */ = list()
	for(var/name in args)
		if(istext(name))
			names += name
	return part_make(/datum/entry/part/takes, list("names" = names))

/datum/entry/part/takes
	part_name = "takes"
	stages = PART_STAGE_MATCH

// ---- select parts (each replaces one column of what the binding implies) ----

/datum/entry/part/select
	part_name = "select"
	stages = PART_STAGE_MATCH
	/// Which column: "origin", "reach", "by", "authority", "gesture", "stance", "answers", "presents", "ungated".
	var/column as text|null

/datum/entry/part/select/origin
	part_name = "origin"
	column = "origin"

/datum/entry/part/select/reach
	part_name = "reach"
	column = "reach"

/datum/entry/part/select/by
	part_name = "by"
	column = "by"

/datum/entry/part/select/authority
	part_name = "authority"
	column = "authority"

/datum/entry/part/select/gesture
	part_name = "gesture"
	column = "gesture"

/datum/entry/part/select/stance
	part_name = "stance"
	column = "stance"

/datum/entry/part/select/answers
	part_name = "answers"
	column = "answers"

/datum/entry/part/select/presents
	part_name = "presents"
	column = "presents"

/datum/entry/part/select/ungated
	part_name = "ungated"
	column = "ungated"

/// ungated(): the op's hand binding skips the machine half of the hand gate (power, posture, dexterity: what the old attack_hand did before `..()`;
/// INTERACT_HAND_UNGATED). Every hand() op is refused for an actor who is unconscious or stunned; without ungated() one on a machine is also refused for
/// a machine that does not work and an actor who is down or cannot use their hands.
/proc/ungated() as /datum/entry/part
	return part_make(/datum/entry/part/select/ungated, list("value" = TRUE))

/// answers(INTENT_X...): the intents the op answers (replaces what the binding implies).
/proc/answers(... /*: num|text */) as /datum/entry/part
	return part_make(/datum/entry/part/select/answers, list("value" = entry_flatten(args)))

/// hostile(): sugar for answers(INTENT_ATTACK), and the op yields the attack tier.
/proc/hostile() as /datum/entry/part
	return part_make(/datum/entry/part/select/answers, list("value" = list(INTENT_ATTACK), "hostile" = TRUE))

/// origin(mask): the origins that reach the op.
/proc/origin(mask as num) as /datum/entry/part
	return part_make(/datum/entry/part/select/origin, list("value" = mask))

/// reach(policy): REACH_ADJACENT, REACH_RANGE(n), REACH_INSIDE, REACH_VIEW or REACH_ANY.
/proc/reach(policy as num) as /datum/entry/part
	return part_make(/datum/entry/part/select/reach, list("value" = policy))

/// by(affordances): what the provider must give.
/proc/by(affordances as num) as /datum/entry/part
	return part_make(/datum/entry/part/select/by, list("value" = affordances))

/// authority(mask): the authorities the op accepts.
/proc/authority(mask as num) as /datum/entry/part
	return part_make(/datum/entry/part/select/authority, list("value" = mask))

/// gesture(G): pins a raw gesture. Rare.
/proc/gesture(gesture_id as text) as /datum/entry/part
	return part_make(/datum/entry/part/select/gesture, list("value" = gesture_id))

/// stance(S...): sugar for when(req_stance(S...)).
/proc/stance(... /*: text|list(text) */) as /datum/entry/part
	return part_make(/datum/entry/part/select/stance, list("value" = entry_flatten(args)))

/// presents(T): the held item is a credential of type T, not "used" (intent INTENT_PRESENT).
/proc/presents(item_type /*: path */) as /datum/entry/part
	return part_make(/datum/entry/part/select/presents, list("value" = item_type))

// ---- Match: when(cond...) is E1's when() entry; in an op it is the Match condition ----
// (E1's when(cond, entries...) with no child entries is the Match form: the op compiler reads an ENTRY_WHEN child of an op as a condition.)

// ---- Require: needs(req...) and the bay ----

/// needs(req...): the requirements an op has to meet to run. Accumulates.
/proc/needs(... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	return part_make(/datum/entry/part/needs, null, entry_flatten(args))

/datum/entry/part/needs
	part_name = "needs"
	stages = PART_STAGE_REQUIRE

// ---- Wait: wait(t), asks(), confirms(), captures() ----

/// wait(t, keeps = WAIT_KEEPS_DEFAULT): a timed wait, scaled by the held tool's speed. `t` is a number of deciseconds, or a PROC_REF(x) that returns one.
/// `repeats` (proc_value(PROC_REF(x)), x(datum/act/op/A) reads and returns a boolean, the shape of asks(repeats =)): after each lap, once the keeps and the
/// requirements hold, x runs; while it returns TRUE the same wait starts again (t is read again, so a lap may be shorter than the last). The whole series is
/// ONE op: the claims, the keeps, the progress and the begins() message belong to it, the costs are reserved once after the last lap, and then() runs once at
/// the end. `after_step` (PROC_REF(y), y(datum/act/op/A)) runs the effect of each finished lap (a bag filled, a notch drawn), before `repeats` is asked;
/// A.laps() is the number of laps finished including the one that just ended. An interruption ends the series with the laps done so far (the effects of
/// after_step stay done) and on_interrupt() reads A.laps().
/proc/wait(t as num|text, keeps = WAIT_KEEPS_DEFAULT as num, repeats /*: num|list(num|text) */ = null, after_step = null as text) as /datum/entry/part
	return part_make(/datum/entry/part/wait, list("t" = t, "keeps" = keeps, "repeats" = repeats, "after_step" = after_step))

/// wait_until(until = cond, keeps = WAIT_KEEPS_DEFAULT): an unbounded wait, a hold the actor keeps up (pressure on a wound, a grip). It has no length: it ends when
/// `until` (a condition: a var, a stat, a tree or proc_value(PROC_REF(x)), x(datum/act/op/A) reading and returns a boolean) holds, re-read whenever something it reads is
/// published, when release_op(actor, key) lets it go (the op then goes on to its later steps and Do, as after a timed wait), or when a keep breaks or a
/// requirement now refuses (the op ends with its message and on_interrupt() runs). With no `until` only release_op() or a broken keep ends it. A hold draws
/// no progress bar. If `until` already holds when the step is reached, the step is skipped. Named `wait_until` because hold() is the stat verb (section 5).
/proc/wait_until(until /*: num|text|/datum/entry|list(/datum/entry) */ = null, keeps = WAIT_KEEPS_DEFAULT as num) as /datum/entry/part
	return part_make(/datum/entry/part/wait/open, list("t" = 0, "keeps" = keeps, "until" = until, "open" = TRUE))

/datum/entry/part/wait
	part_name = "wait"
	stages = PART_STAGE_WAIT

/datum/entry/part/wait/open
	part_name = "wait_until"

/// How long the wait lasts (the held tool's speed scales the profile's base: tool_quality(Q, speed = 1.5) makes it shorter).
/datum/entry/part/wait/wait_time(datum/act/op/A)
	var/t = src.args["t"]
	if(istext(t)) // wait(PROC_REF(x)) / wait(CAP_PROC(x)): x(datum/act/A) returns the time in deciseconds, read when the op starts (a repair that takes as long as the damage)
		t = op_call(A, t) || 0
	var/speed = op_var(A.held_provider(), "tool_speed")
	return (isnum(speed) && speed > 0 && A.binding?.bind_kind == BIND_TOOL) ? t / speed : t

/// asks(/datum/request/x, field = v..., step =, resume =, keeps =, when =): a workflow step. DM cannot carry free named arguments through one
/// proc, so the request's fields go in `fields` as a list(name = value) the call names (asks(/datum/prompt/text/rename, fields = list("a" = 1))).
/// `when` (a condition: a var, a stat, a tree, or a proc: when_proc = PROC_REF(x), x(datum/act/op/A)) is read when the step is reached: the step is skipped, with no
/// prompt, while it does not hold (a PIN is asked only of a card that has one). A skipped step leaves A.answer as it was.
/// `ends_on_no`: a falsy answer (a yes_no prompt answered "no") ends the op and nothing is spent, as confirms() does, for a prompt that has its own
/// title, timeout or fields.
/// `repeats` (PROC_REF(x), x(datum/act/op/A) reads and returns a boolean): after the step is answered and the op's checks pass, x runs; while it
/// returns TRUE the same question is asked again (its fields are computed again, so it can name the next thing) and the answers accumulate in
/// order: A.step_values("name") is the list, A.step_value("name") the latest. When x returns FALSE the workflow goes on to the next step.
/// A cancel at any round ends the op as for any step.
/// `answerer` (PROC_REF(x), x(datum/act/op/A) returns a mob): this question goes to that mob, not to the actor (a kiosk asks the patient, a cryopod asks the
/// sleeper). The answer lands in the op like any other. The op ends with the usual feedback to the actor if that mob declines, closes the prompt, is deleted,
/// cannot act any more or moves out of reach of the actor while the question is open; the same holds if the actor goes. x returning no mob ends the op as failed.
/// `answerer_bound` (default TRUE): the third party must stay conscious and within reach of the actor (a loc chain counts: a carrier holding the actor's card). FALSE
/// leaves only the window check (a screen's owner confirming a change made on their own panel by someone else).
/// `optional` + `default`: a cancel or a timeout does not end the op: the step is answered with `default` (a value, or computed(PROC_REF(x)), x(datum/act/op/A)) and the
/// workflow goes on, with every requirement asked again as for a real answer (a cancelled sub-menu that still applies the mode). A.step_value("name") is the default
/// then; the prompt's own `outcome` still says it was not answered. Anything that ends the question otherwise (the op's own checks failing) still ends the op.
/// `keeps_answer`: the answer is a thing (an atom: the person a healing is aimed at) and the op keeps it from then on, as it keeps its target: the
/// later waits end when it is deleted, when it moves away from where it was answered (TARGET_PRESENT) or out of the actor's reach (ADJACENT), and
/// A.answer_target() is that thing in needs() and then(). Written keeps_answer = PROC_REF(x), x(datum/act/op/A) returns the atom the answer names (a
/// prompt that lists texts: the limb whose name was picked); TRUE means the answer itself. An answer that names no atom ends the op as failed. Only the
/// keeps the wait names apply.
/proc/asks(request_type /*: path */, list/fields /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */ = null, step = null as text, resume = CAPTURE as num, keeps = WAIT_KEEPS_DEFAULT as num, when /*: num|text|/datum/entry|list(/datum/entry) */ = null, ends_on_no = FALSE as num, repeats /*: num|list(num|text) */ = null, answerer = null as text, keeps_answer = FALSE as num, answerer_bound = TRUE as num, optional = FALSE as num, default /*: json|path|/datum|/file|/icon */ = null, when_proc = null as text) as /datum/entry/part
	PROC_SLOT(when_proc)
	return part_make(/datum/entry/part/asks, list("answerer_bound" = answerer_bound, "optional" = optional, "default" = default, "type" = request_type, "fields" = fields, "step" = step, "resume" = resume, "keeps" = keeps, "when" = cond_with_proc(when, when_proc), "ends_on_no" = ends_on_no, "repeats" = repeats, "answerer" = answerer, "keeps_answer" = keeps_answer))

/datum/entry/part/asks
	part_name = "asks"
	stages = PART_STAGE_WAIT

/// computed(PROC_REF(x)): a field value of an asks() read from the holder when the question is opened: x(datum/act/A) returns it (the question text
/// of a door that says what it would do now). A plain text field is a literal, and one naming a var of the holder reads that var.
/proc/computed(handler as text) as /list /*returns: list(text)*/
	return list("computed", handler)

/// arg_of("name"): a field value of an asks() that is an argument of the op, read when the question is opened (the target of a topic link, the language a key
/// is set for): the argument's checked value, as the handler receives it. A field shaped from the argument (a question that names it, a default that
/// depends on it) is built by the request type's prepare(), which has the field.
/proc/arg_of(arg_name as text) as /list /*returns: list(text)*/
	return list("arg_of", arg_name)

/// confirms("text"): asks(/datum/prompt/yes_no, question = "text"); a "no" ends the op and nothing is spent.
/proc/confirms(text as text, keeps = WAIT_KEEPS_DEFAULT as num) as /datum/entry/part
	return part_make(/datum/entry/part/asks, list("type" = /datum/prompt/yes_no, "fields" = list("question" = text), "step" = "confirm", "resume" = CAPTURE, "keeps" = keeps, "confirms" = TRUE))

/// captures(nameof(v), ..., resume = CAPTURE): the fields snapshotted when the op first suspends at a workflow step: an asks(), a confirms() or a timed wait(),
/// and read back (A.captured(nameof(v))) after it. After a wait, resume = LATEST refreshes them and CANCEL_IF_CHANGED ends the op if one changed.
/proc/captures(p1 as text, p2 as text, p3 as text, p4 as text, p5 as text, p6 as text, p7 as text, p8 as text, resume = CAPTURE as num) as /datum/entry/part
	var/list/names /*: list(text) */ = list()
	for(var/field in list(p1, p2, p3, p4, p5, p6, p7, p8))
		if(istext(field))
			names += field
	return part_make(/datum/entry/part/captures, list("fields" = names, "resume" = resume))

/datum/entry/part/captures
	part_name = "captures"
	stages = PART_STAGE_WAIT

// ---- costs, cooldown, consumes ----

/// costs(RES_X, n): reserves n of a resource after the last answer, commits after the effects. costs(RES_X, +n) is written costs(RES_X, n, add = TRUE).
/// `n` may be a handler (PROC_REF(x) or CAP_PROC(x), x(datum/act/op/A) returns a number: the charge to drain, the fuel proportional to the damage), asked when
/// the amount is needed. `locked = TRUE`: for an op that waits, the handler is asked once, when the wait starts, and that amount is what the end of the wait
/// reserves and commits, whatever the target became meanwhile (the length of a wait and the cost of it come from the same moment).
/proc/costs(resource as num, n = 1 as num|text, add = FALSE as num, locked = FALSE as num) as /datum/entry/part
	return part_make(/datum/entry/part/costs, list("resource" = resource, "n" = n, "add" = add, "locked" = locked))

/datum/entry/part/costs
	part_name = "costs"
	stages = PART_STAGE_REQUIRE | PART_STAGE_DO

/// cooldown(t): the op can run again t deciseconds after it commits.
/proc/cooldown(t as num) as /datum/entry/part
	return part_make(/datum/entry/part/cooldown, list("t" = t))

/datum/entry/part/cooldown
	part_name = "cooldown"
	stages = PART_STAGE_REQUIRE | PART_STAGE_DO

/// consumes(): uses up the held item (or the one item(T) matched) at commit.
/proc/consumes() as /datum/entry/part
	return part_make(/datum/entry/part/consumes)

/datum/entry/part/consumes
	part_name = "consumes"
	stages = PART_STAGE_REQUIRE | PART_STAGE_DO

// ---- Do: chance and effects ----

/// chance(p, otherwise = parts) and then(PROC_REF(x), checks = ...) are E4's constructors (code/engine/actions/hooks.dm); an op folds their entries into the
/// parts below (op_plan_fold). The failed roll's feedback is `otherwise`: parts that play when chance() fails.

/datum/entry/part/chance
	part_name = "chance"
	stages = PART_STAGE_DO

/// An effect: runs in declaration order in Do and reports an OP_* value.
/datum/entry/part/effect
	part_name = "effect"
	stages = PART_STAGE_DO

/datum/entry/part/effect/then
	part_name = "then"

/// toggles(KEY, when =): flips a tracked boolean var (nameof(v)) or a capability state key on the holder; with `when`, the op exists only while it holds.
/proc/toggles(key as num|text, when = null as text, when_proc = null as text) as /datum/entry/part
	PROC_SLOT(when_proc)
	return part_make(/datum/entry/part/effect/toggles, list("key" = key, "when" = cond_with_proc(when, when_proc)))

/datum/entry/part/effect/toggles
	part_name = "toggles"

/// sets(KEY, v): writes a tracked var or capability state key.
/proc/sets(key as num|text, value /*: json|path|/datum|/file|/icon */) as /datum/entry/part
	return part_make(/datum/entry/part/effect/sets, list("key" = key, "value" = value))

/datum/entry/part/effect/sets
	part_name = "sets"

/// holds(STAT_X, v, lasts =, on =, source =, outlives =, outlives_source =): a stat hold on the selected entity.
/proc/holds(stat_id as num, value = null as num, lasts = null as num, on = ON_TARGET as num, source /*: num|text|/datum */ = null, outlives = FALSE as num, outlives_source = FALSE as num) as /datum/entry/part
	return part_make(/datum/entry/part/effect/holds, list("stat" = stat_id, "value" = value, "lasts" = lasts, "on" = on, "source" = source, "outlives" = outlives, "outlives_source" = outlives_source))

/datum/entry/part/effect/holds
	part_name = "holds"

/// releases(STAT_X, on =, source =): releases the op's hold on the stat.
/proc/releases(stat_id as num, on = ON_TARGET as num, source /*: num|text|/datum */ = null) as /datum/entry/part
	return part_make(/datum/entry/part/effect/releases, list("stat" = stat_id, "on" = on, "source" = source))

/datum/entry/part/effect/releases
	part_name = "releases"

/// toggles_hold(STAT_X, v, on =, source =): releases the source's hold if it has one, places it otherwise.
/proc/toggles_hold(stat_id as num, value = null as num, on = ON_TARGET as num, source /*: num|text|/datum */ = null) as /datum/entry/part
	return part_make(/datum/entry/part/effect/toggles_hold, list("stat" = stat_id, "value" = value, "on" = on, "source" = source))

/datum/entry/part/effect/toggles_hold
	part_name = "toggles_hold"

/// grants(what, lasts =, on =, source =, outlives =, bound =): grants a capability to the selected entity.
/proc/grants(what /*: path */, lasts = null as num, on = ON_TARGET as num, source /*: num|/datum */ = null, outlives = FALSE as num, bound = FALSE as num) as /datum/entry/part
	return part_make(/datum/entry/part/effect/grants, list("what" = what, "lasts" = lasts, "on" = on, "source" = source, "outlives" = outlives, "bound" = bound))

/datum/entry/part/effect/grants
	part_name = "grants"

/// put_in(slot): inserts the held item (or the units a stack(T, n) binding reserved) into a slot of the target.
/proc/put_in(slot_id as text) as /datum/entry/part
	return part_make(/datum/entry/part/effect/put_in, list("slot" = slot_id))

/datum/entry/part/effect/put_in
	part_name = "put_in"
	stages = PART_STAGE_REQUIRE | PART_STAGE_DO

/// take_out(slot): takes the contents of a slot out to the actor's hand or the floor.
/proc/take_out(slot_id as text) as /datum/entry/part
	return part_make(/datum/entry/part/effect/take_out, list("slot" = slot_id))

/datum/entry/part/effect/take_out
	part_name = "take_out"
	stages = PART_STAGE_REQUIRE | PART_STAGE_DO

/// fixes(): repairs the holder (its integrity goes to the maximum).
/proc/fixes() as /datum/entry/part
	return part_make(/datum/entry/part/effect/fixes)

/datum/entry/part/effect/fixes
	part_name = "fixes"

/// becomes(T): the holder is replaced by a new T.
/proc/becomes(new_type /*: path */) as /datum/entry/part
	return part_make(/datum/entry/part/effect/becomes, list("type" = new_type))

/datum/entry/part/effect/becomes
	part_name = "becomes"

/// spawns(T, n): adds n of T where the holder is.
/// A transformation also takes the rest (code/library/transformations/transformation_spawns.dm): `at`, `per`, `amount`, `scatter`, `inherit`, `tell` and
/// `audit` are carried only when given, so an op's part is the same interned part as before.
/proc/spawns(spawn_type /*: path|text|list(path|text)|/datum/entry/part/pick_from */, n /*: num|list(num) */ = 1, at /*: text|num */ = null, per /*: text */ = null, amount /*: num */ = null, scatter /*: num */ = null, inherit /*: text|num */ = null, tell /*: text|num */ = null, audit /*: text */ = null,
	sfx /*: text */ = null,
	scatter_chance /*: num */ = null) as /datum/entry/part
	var/list/arguments /*: record(type = path|text|list(path|text)|/datum/entry/part/pick_from, n = num|list(num), at = text|num|null, per = text|null, amount = num|null, scatter = num|null, inherit = text|num|null, tell = text|num|null, audit = text|null, sfx = text|null, scatter_chance = num|null) */ = list("type" = spawn_type, "n" = n)
	if(!isnull(at))
		arguments["at"] = at
	if(!isnull(per))
		arguments["per"] = per
	if(!isnull(amount))
		arguments["amount"] = amount
	if(!isnull(scatter))
		arguments["scatter"] = scatter
	if(!isnull(inherit))
		arguments["inherit"] = inherit
	if(!isnull(tell))
		arguments["tell"] = tell
	if(!isnull(audit))
		arguments["audit"] = audit
	if(!isnull(sfx))
		arguments["sfx"] = sfx
	if(!isnull(scatter_chance))
		arguments["scatter_chance"] = scatter_chance
	return part_make(/datum/entry/part/effect/spawns, arguments)

/datum/entry/part/effect/spawns
	part_name = "spawns"

/// sets_off(kind = ..., ...): the stock effect a reagent step sets off (code/library/transformations/transformation_effects.dm): XFORM_FX_SMOKE, XFORM_FX_FOAM,
/// XFORM_FX_EXPLOSION, XFORM_FX_EMP. Arguments are carried only when given. `clears` empties the holder after a smoke, foam or pulse unless it is a living thing
/// (no powergaming a tiny amount); `tell` is what viewers within 5 see; `variant` is the foam kind; `divisor` scales an explosion (made / divisor) and
/// `divisors` the four pulse ranges; `skip_in_tests` leaves the effect out of a test world; `amount` is a fixed size for smoke or foam in place of what the step made; XFORM_FX_AREA applies `body_effect` (a path or a list of them) for `lasts` to every mob within `range` of the subject. `chance` (percent) gates the whole row (rolled first); XFORM_FX_BLAST takes `blast` = list(devastation, heavy, light, flash), each a number or list(lo, hi) rolled with rand() in order; XFORM_FX_FROST uses `amount`; XFORM_FX_LATER calls the GLOBAL_PROC_REF `handler` on the subject after `delay`, after the `audit` line, the `tell` message and the `sfx` sound. XFORM_FX_LIGHTNING, XFORM_FX_RADIATION (`range`, `strength`) and XFORM_FX_EMP with fixed `ranges` = list(a, b, c, d) take the same `audit`, `tell`, `sfx` and an optional `delay`, then `fire_sfx` when they go. XFORM_FX_GRAVITY takes `direction`, `range`, `pulses` (pull) and `empties` (clear the holder whatever it is); XFORM_FX_BURN takes `gases` (gas = amount), `scale_by_made`, `temperature`, `hotspot` = list(temperature, volume), `range`, `line_of_sight`, `floors_only` and `consumes` (a reagent id removed from the holder); XFORM_FX_MOOD takes `mood`; `sfx_volume` is the volume multiplier of `sfx` and `fire_sfx` (play_sfx's volume_mult; null is 1). XFORM_FX_CONTAGION takes `edit` and, for evolving, `levels` = list(min, max) or `symptoms`.
/proc/sets_off(kind /*: text */, clears /*: num */ = null, tell /*: num|text */ = null, sfx /*: text */ = null, variant /*: num */ = null, divisor /*: num */ = null, divisors /*: list(num) */ = null, skip_in_tests /*: num */ = null, amount /*: num */ = null, range /*: num */ = null, body_effect /*: path|list(path) */ = null, lasts /*: num */ = null, chance /*: num */ = null, blast /*: list(num|list(num)) */ = null, delay /*: num */ = null, handler /*: /proc|text */ = null, audit /*: text */ = null,
	strength /*: num */ = null,
	fire_sfx /*: text */ = null,
	ranges /*: list(num) */ = null,
	direction /*: text */ = null,
	pulses /*: num */ = null,
	empties /*: num */ = null,
	gases /*: list(path|text = num) */ = null,
	scale_by_made /*: num */ = null,
	temperature /*: num */ = null,
	hotspot /*: list(num) */ = null,
	line_of_sight /*: num */ = null,
	floors_only /*: num */ = null,
	consumes /*: text */ = null,
	mood /*: text */ = null,
	edit /*: text */ = null,
	levels /*: list(num) */ = null,
	symptoms /*: list(text|path) */ = null,
	sfx_volume /*: num */ = null,
	mob_type /*: path /mob */ = null,
	statuses /*: list(list(num|text)) */ = null,
	flash /*: num */ = null,
	mends /*: list(text|path) */ = null,
	mend_amount /*: num */ = null,
	poison /*: list(num) */ = null,
	tell_each /*: text */ = null,
	sparks /*: num */ = null,
	joules /*: num */ = null,
	slime_damage /*: list(num) */ = null,
	distance /*: num */ = null,
	freeze /*: num */ = null) as /datum/entry/part
	var/list/arguments = list("kind" = kind)
	if(!isnull(mob_type))
		arguments["mob_type"] = mob_type
	if(!isnull(statuses))
		arguments["statuses"] = statuses
	if(!isnull(flash))
		arguments["flash"] = flash
	if(!isnull(mends))
		arguments["mends"] = mends
	if(!isnull(mend_amount))
		arguments["mend_amount"] = mend_amount
	if(!isnull(poison))
		arguments["poison"] = poison
	if(!isnull(tell_each))
		arguments["tell_each"] = tell_each
	if(!isnull(sparks))
		arguments["sparks"] = sparks
	if(!isnull(joules))
		arguments["joules"] = joules
	if(!isnull(slime_damage))
		arguments["slime_damage"] = slime_damage
	if(!isnull(distance))
		arguments["distance"] = distance
	if(!isnull(freeze))
		arguments["freeze"] = freeze
	if(!isnull(clears))
		arguments["clears"] = clears
	if(!isnull(tell))
		arguments["tell"] = tell
	if(!isnull(sfx))
		arguments["sfx"] = sfx
	if(!isnull(variant))
		arguments["variant"] = variant
	if(!isnull(divisor))
		arguments["divisor"] = divisor
	if(!isnull(divisors))
		arguments["divisors"] = divisors
	if(!isnull(skip_in_tests))
		arguments["skip_in_tests"] = skip_in_tests
	if(!isnull(amount))
		arguments["amount"] = amount
	if(!isnull(range))
		arguments["range"] = range
	if(!isnull(body_effect))
		arguments["body_effect"] = body_effect
	if(!isnull(lasts))
		arguments["lasts"] = lasts
	if(!isnull(chance))
		arguments["chance"] = chance
	if(!isnull(blast))
		arguments["blast"] = blast
	if(!isnull(delay))
		arguments["delay"] = delay
	if(!isnull(handler))
		arguments["handler"] = handler
	if(!isnull(audit))
		arguments["audit"] = audit
	if(!isnull(strength))
		arguments["strength"] = strength
	if(!isnull(fire_sfx))
		arguments["fire_sfx"] = fire_sfx
	if(!isnull(ranges))
		arguments["ranges"] = ranges
	if(!isnull(direction))
		arguments["direction"] = direction
	if(!isnull(pulses))
		arguments["pulses"] = pulses
	if(!isnull(empties))
		arguments["empties"] = empties
	if(!isnull(gases))
		arguments["gases"] = gases
	if(!isnull(scale_by_made))
		arguments["scale_by_made"] = scale_by_made
	if(!isnull(temperature))
		arguments["temperature"] = temperature
	if(!isnull(hotspot))
		arguments["hotspot"] = hotspot
	if(!isnull(line_of_sight))
		arguments["line_of_sight"] = line_of_sight
	if(!isnull(floors_only))
		arguments["floors_only"] = floors_only
	if(!isnull(consumes))
		arguments["consumes"] = consumes
	if(!isnull(mood))
		arguments["mood"] = mood
	if(!isnull(edit))
		arguments["edit"] = edit
	if(!isnull(levels))
		arguments["levels"] = levels
	if(!isnull(symptoms))
		arguments["symptoms"] = symptoms
	if(!isnull(sfx_volume))
		arguments["sfx_volume"] = sfx_volume
	return part_make(/datum/entry/part/effect/sets_off, arguments)

/datum/entry/part/effect/sets_off
	part_name = "sets_off"

/// pick_from(choices = list(list(weight, source, amount), ...)): what a spawns() row makes, chosen in two steps. A table is picked by weight, then a type from
/// the table by its own weights. `weight` is a number, length_of(nameof(GLOB.x)) (the length of that list: a one-in-(n+1) chance is weights 1 and length_of(x))
/// or weight_sum_of(list(nameof(GLOB.x), ...)) (the sum of the weights in those lists). `source` is nameof(GLOB.x) for a list of types (weighted or not), a list of
/// such names (their union), subtypes_of(path, except = list(paths)) or types_of(path, where = GLOBAL_PROC_REF(pred)). `amount` (optional) is the second
/// constructor argument of what that choice makes. Every name must be a GLOB var: a typo fails at the boot gate. Name `choices` in the call.
/proc/pick_from(list/choices /*: list(list(text|num|path|list(text|num|path|/proc|list(path|text)|null))) */) as /datum/entry/part/pick_from
	return part_make(/datum/entry/part/pick_from, list("choices" = choices))

/datum/entry/part/pick_from
	part_name = "pick_from"

/// subtypes_of(path, except = list(paths)): a pick_from() source: the subtypes of `path`, less the subtypes of each excepted path.
/proc/subtypes_of(path /*: path */, list/except /*: list(path) */ = null) as /list /*returns: list(list(path)|path|text)*/
	return list("subtypes", path, except)

/// types_of(path, where = GLOBAL_PROC_REF(pred)): a pick_from() source: `path` and its subtypes for which pred(type) is true.
/proc/types_of(path /*: path */, where /*: /proc */ = null) as /list /*returns: tuple(text, path, /proc|null)*/
	return list("types", path, where)

/// length_of(nameof(GLOB.x)): a pick_from() weight: how many entries that list has.
/proc/length_of(list_name as text) as /list /*returns: list(text)*/
	return list("length_of", list_name)

/// weight_sum_of(list(nameof(GLOB.x), ...)): a pick_from() weight: the sum of the weights of the entries of those lists (an entry without a weight counts 1).
/proc/weight_sum_of(list/list_names /*: list(text) */) as /list /*returns: list(list(text)|text)*/
	return list("weight_sum_of", list_names)

/// opens_ui(): opens the holder's window for the actor.
/proc/opens_ui() as /datum/entry/part
	return part_make(/datum/entry/part/effect/opens_ui)

/datum/entry/part/effect/opens_ui
	part_name = "opens_ui"

/// passes(): lets the next candidate run after this one commits.
/proc/passes() as /datum/entry/part
	return part_make(/datum/entry/part/passes)

/datum/entry/part/passes
	part_name = "passes"
	stages = PART_STAGE_MATCH

/// shares_effects(key): runs another op's Require and effects in this act (no Match, no Wait, none of its costs, no asks()).
/proc/shares_effects(key /*: path|text */) as /datum/entry/part
	return part_make(/datum/entry/part/effect/shares_effects, list("key" = key))

/datum/entry/part/effect/shares_effects
	part_name = "shares_effects"

/// undone(PROC_REF(x)): runs when a state-graph stage is undone.
/proc/undone(handler as text) as /datum/entry/part
	return part_make(/datum/entry/part/undone, list("handler" = handler))

/datum/entry/part/undone
	part_name = "undone"

// ---- feedback ----

/// says(msg_type | self, others =, blind =): the message the actor and onlookers get on commit.
/proc/says(msg_type /*: path|text */, others = null as text, blind = null as text) as /datum/entry/part
	return part_make(/datum/entry/part/says, list("msg" = msg_type, "others" = others, "blind" = blind))

/datum/entry/part/says
	part_name = "says"
	stages = PART_STAGE_DO

/// msg_text(self, others, blind): a message built at run time, for a begins()/says() handler to return (begins(PROC_REF(x)), x(datum/act/op/A)): the lines
/// may name the held item, the victims or a material. Tokens (%U%, %T%, %I%) are filled as in a /datum/msg. `chat_type` is the chat category (MESSAGE_TYPE_*) of the lines.
/proc/msg_text(self = null as text, others = null as text, blind = null as text, chat_type = null as text) as /list /*returns: list(text)*/
	return list("msg_text", self, others, blind, chat_type)

/// begins(msg_type | PROC_REF(x), others =, blind =): the message the actor and onlookers get when the op starts its first wait (the one who begins to
/// inject someone is seen to), where says() is what they get when it commits. Like says(), the msg may be a proc that answers the message type.
/proc/begins(msg_type /*: path|text */, others = null as text, blind = null as text) as /datum/entry/part
	return part_make(/datum/entry/part/begins, list("msg" = msg_type, "others" = others, "blind" = blind))

/datum/entry/part/begins
	part_name = "begins"
	stages = PART_STAGE_WAIT

/// starts(PROC_REF(x)): x(datum/act/op/A) runs when the op's first wait starts, with the begins() message: the effects that belong to the moment the work
/// begins (a flick, facing the target, an admin log line, warning a hidden mob). It runs once, only for a wait that lasts, and changes nothing the
/// op's cost or refusal depend on. Like a requirement it may return a reason (a /datum/msg type): the op then ends with that message before the wait begins
/// (no begins() message, no progress bar, no timer), nothing spent; any other return value is ignored.
/proc/starts(handler as text) as /datum/entry/part
	return part_make(/datum/entry/part/starts, list("handler" = handler))

/datum/entry/part/starts
	part_name = "starts"
	stages = PART_STAGE_WAIT

/// plays(SFX): the sound on commit; plays(SFX, at_start = TRUE) plays it when the op's first wait starts, with the begins() message.
/// `volume` is play_sfx()'s volume factor (plays(SFX_X, volume = 0.6)).
/proc/plays(sfx as text, at_start = FALSE as num, volume = null as num) as /datum/entry/part
	return part_make(/datum/entry/part/plays, list("sfx" = sfx, "at_start" = at_start, "volume" = volume))

/datum/entry/part/plays
	part_name = "plays"
	stages = PART_STAGE_DO

/// verbs(you, they): the verb pair messages use.
/proc/verbs(you as text, they as text) as /datum/entry/part
	return part_make(/datum/entry/part/verbs, list("you" = you, "they" = they))

/datum/entry/part/verbs
	part_name = "verbs"
	stages = PART_STAGE_DO

/// flash(look_layer): a look layer flashed on commit.
/proc/flash(look_layer as num) as /datum/entry/part
	return part_make(/datum/entry/part/flash, list("layer" = look_layer))

/datum/entry/part/flash
	part_name = "flash"
	stages = PART_STAGE_DO

/// logs(LOG_GAME | LOG_ADMIN): writes the op's log line on commit.
/proc/logs(log_type = LOG_GAME as num) as /datum/entry/part
	return part_make(/datum/entry/part/logs, list("type" = log_type))

/datum/entry/part/logs
	part_name = "logs"
	stages = PART_STAGE_DO

/// delayed(t, parts...): more parts, run later on the holder's clock with only the holder and the three snapshot names.
/proc/delayed(t as num, ... /*: /datum/entry/part|list(/datum/entry/part) */) as /datum/entry/part
	return part_make(/datum/entry/part/delayed, list("t" = t), entry_flatten(args.Copy(2)))

/datum/entry/part/delayed
	part_name = "delayed"
	stages = PART_STAGE_DO

/// silent_wait(): the op's wait() draws no progress bar (an op whose wait is not a visible action). Without it a timed wait shows the actor a bar and onlookers a cog.
/proc/silent_wait() as /datum/entry/part
	return part_make(/datum/entry/part/silent_wait)

/datum/entry/part/silent_wait
	part_name = "silent_wait"
	stages = PART_STAGE_WAIT

/// on_interrupt(PROC_REF(x)): x(datum/act/op/A) runs when the op's wait or question is broken before the effects (a keep broke, a requirement refused, the
/// answerer said no or ran out of time), with the reason in A.reason and the actor, holder and held item still named. It does not run when the op is
/// refused before it waits, when it completes, or when its holder or actor is gone. When the target is deleted mid-wait it runs once, with A.target null
/// (the borrower hears /datum/notice/borrow_ended). A cleanup, never a second try: nothing was spent.
/proc/on_interrupt(handler as text) as /datum/entry/part
	return part_make(/datum/entry/part/on_interrupt, list("handler" = handler))

/datum/entry/part/on_interrupt
	part_name = "on_interrupt"
	stages = PART_STAGE_WAIT

/// quiet(): no op_done notice.
/proc/quiet() as /datum/entry/part
	return part_make(/datum/entry/part/quiet)

/datum/entry/part/quiet
	part_name = "quiet"
	stages = PART_STAGE_DO

/// claims(mask): what the op holds while it waits, as CLAIM_HANDS, CLAIM_BODY and CLAIM_TARGET ored together (claims() alone is all three, claims(0)
/// holds nothing). Ops whose claims overlap conflict, and ops that share none coexist, however many an actor has pending:
///   - CLAIM_TARGET: a second claiming op on the same target is refused (/datum/msg/op/claimed) instead of starting, and op_claimed(target) answers
///     TRUE so the target can draw the work (a door being pried shows its prying sprite). It lasts as long as the op is pending.
///   - CLAIM_HANDS and CLAIM_BODY: while a wait() step runs, the actor's next input that needs those (any physical click needs the hands) stops the
///     wait ("You stop what you were doing."), and an AI's is refused as busy. An op with no claims() of its own gets them derived from its parts
///     (op_derive_claims: hands for a wait with an item/tool/stack binding, body for a wait that keeps STAY, nothing without a wait); claims(NONE) opts out.
/// Every claim ends with the wait, however it ends.
/proc/claims(mask = null as num) as /datum/entry/part
	return part_make(/datum/entry/part/claims, isnull(mask) ? null : list("mask" = mask))

/datum/entry/part/claims
	part_name = "claims"
	stages = PART_STAGE_WAIT

/// req_unclaimed(because =): no claiming op is waiting on the holder (an op without claims() of its own that must not run over one that does).
/proc/req_unclaimed(because /*: text|path */ = null, fails = null as num) as /datum/entry/part
	return req_fails_wrap(part_make(/datum/entry/part/req/unclaimed, list("because" = because)), fails)

/datum/entry/part/req/unclaimed
	part_name = "req_unclaimed"
	default_reason = /datum/msg/op/claimed

/datum/entry/part/req/unclaimed/holds(datum/act/op/A)
	return !op_claimed(A.holder)

// ---- metadata ----

/// label("Text"): the op's menu name. label("Lock", state = LOCK_LOCKED, state_text = "Unlock") reads `state_text` instead while that state key is set on the
/// holder (a toggle names what it will do now).
/proc/label(text as text, state = null as num, state_text = null as text) as /datum/entry/part
	return part_make(/datum/entry/part/label, list("text" = text, "state" = state, "state_text" = state_text))

/datum/entry/part/label
	part_name = "label"

/// priority(OP_PRIORITY_X | above(key) | below(key)): where the op sits among candidates.
/proc/priority(value /*: num|list(num|text) */) as /datum/entry/part
	return part_make(/datum/entry/part/priority, list("value" = value))

/datum/entry/part/priority
	part_name = "priority"

/// above(key): just above the named op, whatever the tiers.
/proc/above(key as text) as /list /*returns: list(text)*/
	return list("above", key)

/// below(key): just below the named op.
/proc/below(key /*: path|text */) as /list /*returns: list(path|text)*/
	return list("below", key)

/// tag(T): a TAG_X the op carries; extend(TAG_X, ...) reaches it.
/proc/tag(tag_id /*: path|text */) as /datum/entry/part
	return part_make(/datum/entry/part/tag, list("tag" = tag_id))

/datum/entry/part/tag
	part_name = "tag"

/// replaces(parts...): inside an extend, swaps the op's effect list for these parts.
/proc/replaces(... /*: text|list(text) */) as /datum/entry/part
	return part_make(/datum/entry/part/replaces, null, entry_flatten(args))

/datum/entry/part/replaces
	part_name = "replaces"

/// A bundle: force_pry() and component_swap() are procs returning a list of parts (entry_flatten() flattens them).

// ---- the tool profiles (TOOL_PROFILE, section 9): the defaults tool(Q) brings, per slot ----

/// The parts tool(Q) expands to as defaults: wait, sound, verbs and costs. An op's own wait(), plays(), verbs() or costs(RES_X, n) replaces that slot.
/proc/tool_profile_parts(quality as text) as /list /*returns: list(/datum/entry/part|null)*/
	switch(quality)
		if(TOOL_CROWBAR)
			return list(wait(2 SECONDS), verbs("pry", "pries"))
		if(TOOL_SCREWDRIVER)
			return list(wait(2 SECONDS), verbs("screw", "unscrew"))
		if(TOOL_WRENCH)
			return list(wait(2 SECONDS), verbs("wrench", "wrenches"))
		if(TOOL_WIRECUTTER)
			return list(wait(2 SECONDS), verbs("cut", "cuts"))
		if(TOOL_MULTITOOL)
			return list(wait(5 SECONDS), verbs("pulse", "pulses"))
		if(TOOL_WELDER)
			return list(wait(3 SECONDS), verbs("weld", "unweld"), costs(RES_FUEL, 1))
	return list()

// ---- windows ----

/// interface(window, title =, rights =, host =, input = hand(), state =): the window an entity opens. Declaring it adds the open op ("ui_open"), bound to
/// the input and to remote() at the lowest tier: what a type does when nothing more specific answers. `state` is the tgui state the window uses (who may see
/// and use it): `nameof(GLOB.tgui_physical_state)`, the name of a state global (read when the window opens, so the declaration never depends on the global init
/// order), or a /datum/tgui_state; `rights` (an R_* mask, at least one of them) with no state is ADMIN_STATE(rights). Neither: the default state, or the
/// host's own `tgui_window_state` var / `ui_rights` (interface_state() in code/library/sys/ui.dm). A state that depends on the instance stays a
/// tgui_state() override. `forwards` (nameof(var): a var of the holder that holds the datum, or a list of them) is where a window action the holder has no
/// op for goes: the sleeper console's window is its sleeper's panel, so every button of it is an op of the sleeper (the old UI_ACT_FORWARD). The target's
/// op answers as if its own window sent the button; the actor's reach to the target is not asked (a window's ops have none).
/// `window_var` (nameof(var)) names the window from a var of the host when each subtype sets its own (a module's tgui_id; `window` is null then).
/// `pinned` keeps it open through "close all windows" (a dedicated skin element: the lobby, a
/// tooltip, the media panel), `preinitialized` opens a window the host already initialized (its ui_window()). `pressed` (PROC_REF(x), `x(mob/actor, action)`)
/// runs on the holder for every button pressed in its window, its own ops' and the forwarded ones alike, before the op: the PDA's click and fingerprint.
/// `observe` (TRUE) adds the read-only view for a ghost: the op "ui_observe", bound to observer() (by(AFF_OBSERVE): only a ghost provides it), which opens the same
/// window for the observer. The observer's tgui state is update-only, so the ghost sees the data and no button of it reaches an op. Requirements the window's ops share
/// (a broken machine shows nothing) are given to it with extend("ui_observe", needs(...)).
/proc/interface(window as text, title = null as text, rights = null as num, host = null as text, input /*: /datum/entry/part|list(/datum/entry/part) */ = null, state = null as text, forwards = null as text, window_var = null as text, pinned = FALSE as num, preinitialized = FALSE as num, pressed = null as text, observe = FALSE as num) as /list /*returns: list(/datum/entry|null)*/
	var/list/declared /*: list(/datum/entry|null) */ = list(entry_make("interface", null, list("window" = window, "title" = title, "rights" = rights, "host" = host, "state" = state, "forwards" = forwards, "window_var" = window_var, "pinned" = pinned, "preinitialized" = preinitialized, "pressed" = pressed)), 		op("ui_open", inputs(input || hand(), remote()), priority(OP_PRIORITY_DEFAULT), label("Open controls"), opens_ui()))
	if(observe)
		declared += op("ui_observe", observer(), priority(OP_PRIORITY_DEFAULT), label("View"), opens_ui())
	return declared

/// ui_shape(operating, channels = list_of(row(...))): the declared shape of the window's data. `analyze gen ui_types` reads the declaration from source and
/// writes the TypeScript type of the window (each field's schema range as the doc comment of its field); at runtime the entry carries no data. It is a
/// macro (code/defines/engine/declare/declare.dm) so that a field can be written `name = schema`, which no proc taking `...` accepts as a named argument.
