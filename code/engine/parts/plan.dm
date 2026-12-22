// The op compiler (doc/rewrite/final_api.html, section 9 "Extend targets, overrides and precedence"; section 19 "E2, parts").
//
// An op is declared as an entry (op(key, parts...)); everything that changes it is declared beside it (extend, without, configure of
// E1's table builder). The compiler folds an op and everything addressed to it into ONE /datum/op_plan, by the combine rules of
// section 9: requirements accumulate, single values (wait, cooldown, priority, says, plays, verbs, label) replace and the most specific
// declaration wins, effects append, tags accumulate, costs combine per resource.
//
// Precedence, lowest to highest: library defaults (the tool profile), the op's own parts, group extends (CAP_X, TAG_X; same level, in
// list order), then extend("key"). A subtype beats its parent at each level because the table lists parents first.
//
// A plan is compiled once per compiled type table (and once per interned capability definition for a capability granted at runtime) and
// cached: resolution reads plans, never entries. Compile errors are reported at table build through table_error() with the file:line of
// the declaration, so an author sees them at boot and a test build fails on them.

/// The precedence levels a part is folded in at.
#define PLAN_LEVEL_DEFAULT 0
#define PLAN_LEVEL_OWN 1
#define PLAN_LEVEL_GROUP 2
#define PLAN_LEVEL_KEY 3

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/op_plan)
/// One compiled op. Immutable after build, shared by every instance of the type; never write one.
/datum/op_plan
	var/key //: text|path|null
	/// The key as the op declared it, without the capability's prefix (a window action may name it that way).
	var/base_key //: text|path|null
	/// "file:line" of the op's declaration (kept in every build).
	var/origin as text|null
	/// The key of the capability that brought the op, or null for a type's own.
	var/owner //: text|path|null
	/// The capability definition that brought it, or null.
	var/datum/capability/owner_def
	/// Position among the type's ops: the last tie-break (declaration order).
	var/seq = 0 as num
	/// /datum/entry/part/bind, in declaration order.
	var/list/bindings //: list(/datum/entry/part/bind)
	/// Select columns: "origin", "reach", "by", "authority", "gesture", "presents" -> value; "answers" -> list; "stance" -> list.
	var/list/selects //: list(text = /datum/entry)
	/// Match conditions: every one must hold.
	var/list/conds //: list(/datum/entry/part/req)
	/// Requirements, in order (/datum/entry/part/req).
	var/list/needs //: list(/datum/entry)
	/// The space an at(SPACE_X) places the op in, or null (code/engine/parts/spaces.dm).
	var/space //: text|null
	/// The Wait workflow in declaration order: /datum/entry/part/wait and /datum/entry/part/asks.
	var/list/steps //: list(/datum/entry/part/asks|/datum/entry/part/wait)
	/// resource id -> amount, from costs(); cost_order keeps declaration order.
	var/list/costs //: list(text = num)
	var/list/cost_order //: list(text)
	/// resource id -> TRUE for a costs(..., locked = TRUE): the amount is read when a wait starts and kept.
	var/list/cost_locked //: list(text = num)
	/// takes("name", ...): the argument names a foreign caller may pass to perform_op(with =).
	var/list/takes //: list(text|list(text|num|path))
	/// A cooldown(t) in deciseconds, or null.
	var/cooldown_t //: num|null
	var/consumes = FALSE as num
	/// The captured fields: name -> resume policy.
	var/list/captured //: list(text = json|path|/datum)
	var/datum/entry/part/chance/chance
	/// Effects in declaration order, the early ones (then(.., early = TRUE)) first.
	var/list/effects //: list(/datum/entry/part/effect)
	var/early_effects = 0 as num
	var/datum/entry/part/says/says
	var/datum/entry/part/begins/begins
	var/datum/entry/part/plays/plays
	/// plays(SFX, at_start = TRUE): played when the first wait starts.
	var/datum/entry/part/plays/start_plays
	/// starts(): the handlers that run when the first wait starts.
	var/list/starts //: list(/datum/entry)
	var/datum/entry/part/verbs/verb_pair
	var/datum/entry/part/flash/flash
	var/log_type //: num|null
	var/list/delayed //: list(/datum/entry/part/delayed)
	var/quiet = FALSE as num
	/// claims(mask): what the op holds while it waits (CLAIM_*); null when it declares none (op_derive_claims fills it from the parts at table build:
	/// hands for a wait with an item/tool/stack binding, body for a wait that keeps STAY). claims() alone is CLAIM_ALL; claims(NONE) holds nothing.
	var/claim_mask //: num|null
	/// TRUE when claim_mask was derived from the parts (op_derive_claims), not written with claims().
	var/claims_derived = FALSE as num
	var/passes = FALSE as num
	/// silent_wait(): the wait draws no progress bar.
	var/silent_wait = FALSE as num
	/// on_interrupt(): the handler that runs when the wait is broken.
	var/interrupted //: text|null
	var/label //: text|null
	/// label(state =, state_text =): the state key whose being set swaps the label for `label_state_text`, or null.
	var/label_state //: num|null
	var/label_state_text //: text|null
	/// An explicit OP_PRIORITY_X, or null.
	var/priority_tier as num|null
	/// The first key of the click order, ahead of the tier: the tier, raised to OP_PRIORITY_PART for an op bound to a tool, item, stack or put_in (op_plan_finish()).
	var/band = OP_PRIORITY_NORMAL as num
	/// list("above"|"below", key), or null.
	var/list/priority_rel //: list(text|num)
	/// What a canonical click_order() puts this op above: list(list(input, key pattern, ...), ...), nearest first; or null.
	var/list/click_below //: list(list(text|path|/datum|num))
	var/list/tags //: list(text)
	/// The window action a ui_act() binding is reached by, and the arg() parts it declares.
	var/ui_action //: text|path|null
	var/list/ui_args //: list(/datum/entry/part/ui_arg)
	var/topic_key //: text|null
	/// The href namespace of the topic() binding (null: plain hrefs).
	var/topic_namespace //: text|null
	var/list/topic_args //: list(/datum/entry/part/ui_arg)
	var/toggles = FALSE as num
	var/hostile = FALSE as num
	var/list/undone //: list(/datum/entry/part/undone)
	/// Every part folded in, three items each: level, part, origin text. op_plan_provenance() makes the "level part @ origin" lines from it.
	var/list/provenance //: list(text|num)
	/// The tier the op sits at (OP_PRIORITY_X): explicit priority, else the highest its parts yield.
	var/tier = OP_PRIORITY_NORMAL as num
	/// Build problems found while compiling this plan (also reported through table_error()).
	var/list/problems //: list(text)
	/// What a Menu read can know of the op without its state (op_menu_never_lists()): null until asked, 0 nothing, 1 never a Menu line,
	/// 2 a line only on the actor's own holder. Derived from the immutable parts, once.
	var/menu_static as num|null
	/// P.conds in the order op_conds_cheapest_first() tests them, made on first use.
	var/list/conds_ordered //: list(/datum/entry)
	/// Only this prefix contains holder stat IDs or variable names.
	var/holder_cond_count = 0 as num

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/op_index)
/// The compiled ops of a type table, by key and in order.
/datum/op_index
	var/list/by_key //: list(text|path = /datum/op_plan)
	var/list/ordered //: list(/datum/op_plan)
	/// TRUE when one of the ops has a clicks() binding: its holder, as an actor, has ops its own clicks can reach.
	var/has_clicks = FALSE as num
	/// Topic namespace ("" for plain hrefs) -> topic key -> plan, made on first use (op_topic_table()).
	var/list/topic_plans //: list(text = list(/datum/op_plan))
	/// How many op items (centry of kind op, built or not) the index was built over: a subtype's table that only appends numbers its own ops from here.
	var/op_items = 0 as num

/datum/op_index
	/// op key -> list(button name, category or null) of the ops of this index that have a menu() button (op_index_buttons()), made on first use.
	var/list/button_cache //: list(text = list(json|/datum))

/// The ops of a compiled index that show as abilities (a menu() binding with a button): op key -> list(button name, menu(category =) or null). An
/// index never changes once built, so this is interned on it; a holder's ability list (sync_op_abilities()) reads it on every capability change.
/proc/op_index_buttons(datum/op_index/index) as /list /*returns: list(text = list(json|/datum))*/
	if(isnull(index.button_cache))
		var/list/buttons = list()
		for(var/datum/op_plan/plan as anything in index.ordered)
			for(var/datum/entry/part/bind/binding as anything in plan.bindings)
				if(binding.bind_kind == BIND_MENU && istext(binding.args?["button"]))
					buttons[plan.key] = list(binding.args["button"], binding.args["category"])
					break
		index.button_cache = buttons
	return index.button_cache

/datum/type_table
	/// The compiled ops of the table (made on first use), and the ones each granted capability definition would bring to a holder of it, by definition key.
	var/datum/op_index/op_index
	var/list/op_def_indexes //: list(path|text = /datum/op_index)

/// Entries (centry) of an index being built, with the extend items that address them.
/// `base`, when given, is the index of a table whose items are a prefix of `items` (op_inherited_base()), `base_items` long: its plans are shared and only
/// the items after the prefix are built. A plan is immutable and reads only its own centry, the extends, its owner's definition and its position.
/proc/op_index_build(datum/type_table/T, list/items /*: list(/datum/centry) */, list/extends /*: list(/datum/centry) */, report = TRUE as num, datum/op_index/base = null, base_items = 0 as num) as /datum/op_index
	var/datum/op_index/index = new
	var/seq = 0
	var/list/fresh_plans /*: list(/datum/op_plan) */ = null
	if(base)
		index.by_key = base.by_key.Copy()
		index.ordered = base.ordered.Copy()
		index.has_clicks = base.has_clicks
		seq = base.op_items
		fresh_plans = list()
	else
		index.by_key = list()
		index.ordered = list()
	for(var/item_index in (base_items + 1) to length(items))
		var/datum/centry/C = items[item_index]
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/E = table_item
		if(E.kind != ENTRY_OP)
			continue
		seq++
		var/datum/op_plan/P = op_plan_build(T, C, E, extends, seq, report)
		if(!P)
			continue
		// One plan per key: the table already replaced an earlier declaration of the key in place (table_add_item()).
		index.by_key[P.key] = P // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
		LAZYADD(index.ordered, P) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
		if(base)
			fresh_plans += P
	index.op_items = seq
	for(var/datum/op_plan/clicked as anything in (base ? fresh_plans : index.ordered))
		for(var/datum/entry/part/bind/B as anything in clicked.bindings)
			if(B.bind_kind == BIND_CLICKS)
				index.has_clicks = TRUE
	var/list/chains /*: list(/datum/entry) */ = list()
	for(var/datum/centry/C as anything in items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_CLICK_ORDER)
			chains += E
	if(length(chains))
		// The inherited plans already took these same chains (a table with a click order of its own never reuses its parent's index).
		for(var/datum/op_plan/P as anything in (base ? fresh_plans : index.ordered))
			op_plan_take_click_orders(P, chains)
	return index

// ---- canonical click orders ----

/// click_order(input, keys...): the order ops answering one input sit in, highest first, declared ONCE by the bundle that composes them (the
/// maintenance hatch orders the construction steps, the panel, the wires, the subversion reset and the window), so a type that has them needs no
/// priority(above(...)) per op. `input` is a tool quality (TOOL_X) or a binding kind (BIND_HAND, BIND_ITEM, BIND_IN_HAND, BIND_AT_TARGET, ...); only ops with a binding for that input take part. A key ending in
/// "*" names every op whose key starts with the rest ("construction.undo:*"); a list of keys is one rank (its ops are not ordered among
/// themselves). Each op sits just above the nearest lower rank the holder has. Keys the type does not have are skipped, so one order serves every
/// type the bundle is on. An op's own priority(above/below(...)) still wins over it.
/proc/click_order(input as text, k1, k2 as text, k3 as text, k4, k5, k6) as /datum/entry
	var/list/keys = list()
	for(var/k in list(k1, k2, k3, k4, k5, k6))
		if(!isnull(k))
			keys += list(k)
	return entry_make(ENTRY_CLICK_ORDER, null, list("input" = input, "keys" = keys))

/// Does `key` match a click_order() pattern (exact, a prefix ending in "*", or a list of those: one rank)?
/proc/op_key_matches(key /*: path|text */, pattern as text) as num
	if(islist(pattern))
		for(var/one in pattern)
			if(op_key_matches(key, one))
				return TRUE
		return FALSE
	if(copytext(pattern, -1) == "*")
		return findtext(key, copytext(pattern, 1, -1)) == 1
	return key == pattern

/// Does the op answer the click_order() input (a tool quality, or a binding kind: BIND_HAND, BIND_ITEM, BIND_IN_HAND, BIND_AT_TARGET, ...)?
/// BIND_ITEM takes a stack binding too: a stack is an item.
/proc/op_plan_takes_input(datum/op_plan/P, input) as num
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		if(B.bind_kind == BIND_TOOL)
			if(input in B.args["quality"])
				return TRUE
		else if(B.bind_kind == input || (input == BIND_ITEM && B.bind_kind == BIND_STACK))
			return TRUE
	return FALSE

/// Records on P what each click order puts it above: the ranks after the first one P matches.
/proc/op_plan_take_click_orders(datum/op_plan/P, list/chains /*: list(/datum/entry) */) as null
	for(var/datum/entry/E as anything in chains)
		var/input = E.args["input"]
		if(!op_plan_takes_input(P, input))
			continue
		var/list/keys = E.args["keys"]
		for(var/i in 1 to length(keys))
			if(!op_key_matches(P.key, keys[i]))
				continue
			if(i < length(keys))
				var/list/click_row = list(list(input) + keys.Copy(i + 1))
				LAZYADD(P.click_below, click_row)
			break

/// Does a click order of A put A above B?
/proc/op_plans_click_ordered(datum/op_plan/A, datum/op_plan/B) as num
	for(var/list/chain as anything in A.click_below)
		if(!op_plan_takes_input(B, chain[1]))
			continue
		for(var/i in 2 to length(chain))
			if(op_key_matches(B.key, chain[i]))
				return TRUE
	return FALSE

/// The compiled ops of a type table.
/// `parent`, while table_compile() validates a table, is the table it was compiled from (its index is reused where op_inherited_base() allows).
/// A table read from the declaration bake builds its index on first use, on its parent table's index when that table was read and its index
/// built already (only the caches are looked at: a handler's reads never reach the table builder).
/proc/op_index_of_table(datum/type_table/T, datum/type_table/parent = null) as /datum/op_index
	if(T.op_index)
		return T.op_index
	if(!parent && T.parent_owner_type && !declare_tables_baking())
		var/datum/type_table/read_parent = type_blocks_cache()[T.parent_owner_type] || type_table_cache()[T.parent_owner_type]
		if(read_parent?.owner_type == T.parent_owner_type)
			parent = read_parent
	var/list/extends /*: list(/datum/centry) */ = list()
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_EXTEND)
			extends += C
	var/datum/op_index/base = parent ? op_inherited_base(T, parent) : null
	T.op_index = op_index_build(T, T.items, extends, TRUE, base, base ? length(parent.items) : 0) // ALLOW(ownership): the compiled index belongs to its table: it is dropped with it
	return T.op_index

GLOBAL_VAR_INIT(op_plans_inherited, 0) //: num|null
GLOBAL_VAR_INIT(op_plans_built, 0) //: num|null

/// The parent's op index when T's index is the parent's plus ops of its own, else null (build every plan). That holds when T's items begin with
/// exactly the parent's items (the same centry objects), the rest hold no extend() and no click_order() (they would reach the inherited ops), and every
/// capability definition the parent held is still the same (an op's plan reads its owner's definition).
/proc/op_inherited_base(datum/type_table/T, datum/type_table/parent) as /datum/op_index
	var/datum/op_index/base = parent.op_index
	if(!base)
		return null
	var/list/mine /*: list(/datum/centry) */ = T.items
	var/list/theirs /*: list(/datum/centry) */ = parent.items
	var/count = length(theirs)
	if(length(mine) < count)
		return null
	for(var/i in 1 to count)
		if(mine[i] != theirs[i])
			return null
	for(var/i in (count + 1) to length(mine))
		var/datum/centry/C = mine[i]
		var/datum/entry/E = C.item
		if(istype(E) && (E.kind == ENTRY_EXTEND || E.kind == ENTRY_CLICK_ORDER))
			return null
	for(var/key in parent.caps)
		if(T.caps[key] != parent.caps[key])
			return null
	if(GLOB)
		GLOB.op_plans_inherited += length(base.ordered)
	return base

/// The compiled ops a capability definition brings when it is granted to a holder of table T (T's extends reach them by key, CAP_X and tag).
/proc/op_index_of_def(datum/type_table/T, datum/capability/def) as /datum/op_index
	var/datum/op_index/known = T.op_def_indexes?[def.key]
	if(known)
		return known
	var/list/items = activation_plan(def)
	var/list/extends /*: list(/datum/centry) */ = list()
	for(var/datum/centry/C as anything in items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_EXTEND)
			extends += C
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_EXTEND)
			extends += C
	known = op_index_build(T, items, extends)
	LAZYSET(T.op_def_indexes, def.key, known) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	return known

/// Is `C` (an extend item) addressed to the op `key` brought by capability `owner_def` with tags `tag_list`? level: group or key.
/proc/op_extend_level(datum/entry/E, key /*: path|text */, datum/capability/owner_def, list/tag_list /*: list(text) */) as num
	var/target = E.args["target"]
	if(istext(target))
		return target == key ? PLAN_LEVEL_KEY : null
	if(islist(target))
		return (key in target) ? PLAN_LEVEL_KEY : null
	if(isnum(target))
		if(target >= TAG_BASE)
			return (target in tag_list) ? PLAN_LEVEL_GROUP : null
		return (owner_def && owner_def.cap_id == target) ? PLAN_LEVEL_GROUP : null
	return null

/// Reports a problem of op `key` on `T` and keeps it on the plan.
/proc/op_problem(datum/type_table/T, datum/op_plan/P, report as num, rule as text, message as text, hint as text) as null
	LAZYADD(P.problems, "[rule] [message]")
	if(report && T)
		table_error(T, P.origin, declare_rule(rule), "op \"[P.key]\": [message]", hint)

/// Compiles one op entry and everything addressed to it into a plan.
/proc/op_plan_build(datum/type_table/T, datum/centry/C, datum/entry/E, list/extends /*: list(/datum/centry) */, seq as num, report as num) as /datum/op_plan
	if(GLOB)
		GLOB.op_plans_built++
	var/datum/op_plan/P = new
	P.key = C.eff_key || E.key
	P.base_key = E.key
	P.origin = C.origin
	P.owner = C.owner
	P.seq = seq
	if(C.owner && T)
		var/datum/capability/owner_def = T.caps[C.owner]
		P.owner_def = owner_def
	// the op's own parts
	var/list/own = op_flatten_parts(E.children)
	var/list/tool_qualities = list()
	for(var/datum/entry/part/bind/B in own)
		if(B.bind_kind == BIND_TOOL)
			for(var/quality in B.args["quality"])
				tool_qualities |= quality
	for(var/datum/entry/part/inputs/I in own)
		for(var/datum/entry/part/bind/B in I.children)
			if(B.bind_kind == BIND_TOOL)
				for(var/quality in B.args["quality"])
					tool_qualities |= quality
	// level 0: the tool profile of the tool bindings
	for(var/quality in tool_qualities)
		op_plan_fold(T, P, tool_profile_parts(quality), PLAN_LEVEL_DEFAULT, "tool profile", report)
	// level 1: the op's own parts, checked for an effect written above an asks()
	op_plan_check_order(T, P, own, report)
	op_plan_fold(T, P, own, PLAN_LEVEL_OWN, C.origin, report)
	P.tags = P.tags || list()
	if(P.ui_action || length(P.ui_args) || op_plan_has_binding(P, BIND_UI))
		LAZYOR(P.tags, TAG_UI)
	if(op_plan_has_plain_topic(P))
		LAZYOR(P.tags, TAG_TOPIC)
	// levels 2 and 3: extends
	var/list/group_hits /*: list(/datum/centry) */ = list()
	var/list/key_hits /*: list(/datum/centry) */ = list()
	for(var/datum/centry/XC as anything in extends)
		var/datum/entry/XE = XC.item
		var/level = op_extend_level(XE, P.key, P.owner_def, P.tags)
		if(isnull(level))
			continue
		if(level == PLAN_LEVEL_GROUP)
			group_hits += XC
		else
			key_hits += XC
	for(var/datum/centry/XC as anything in group_hits + key_hits)
		var/datum/entry/XE = XC.item
		var/drop = XE.args["drop"]
		op_plan_fold(T, P, op_flatten_parts(XE.children), PLAN_LEVEL_GROUP, XC.origin, report)
		if(drop)
			var/removed = FALSE
			for(var/requirement in P.needs.Copy())
				if(op_req_id(requirement) == drop)
					if(P.needs)
						P.needs -= requirement
					removed = TRUE
			if(!removed)
				op_problem(T, P, report, RULE_OP_PART, "extend(\"[P.key]\", drop = \"[drop]\") names a requirement the op does not have", "declare the requirement with id = \"[drop]\"")
	op_plan_finish(T, P, report)
	return P

/// Flattens nested lists (bundles) and returns only entries.
/proc/op_flatten_parts(list/children /*: list(/datum/entry) */) as /list /*returns: list(/datum/entry/part)*/
	. = list()
	for(var/part in entry_flatten(children))
		. += part

/proc/op_plan_has_binding(datum/op_plan/P, bind_kind as text) as num
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		if(B.bind_kind == bind_kind)
			return TRUE
	return FALSE

/// A plain Topic link (topic(), not topic_in()): a namespace brings its own gate, so extend(TAG_TOPIC, needs(...)) never reaches it.
/proc/op_plan_has_plain_topic(datum/op_plan/P) as num
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		if(B.bind_kind == BIND_TOPIC && isnull(B.args["namespace"]))
			return TRUE
	return FALSE

/// An effect written above an asks() is a build error: nothing irreversible happens before the last answer.
/proc/op_plan_check_order(datum/type_table/T, datum/op_plan/P, list/parts /*: list(/datum/entry) */, report as num) as null
	var/seen_effect = null
	for(var/part in parts)
		if(istype(part, /datum/entry/part/effect) && !seen_effect)
			var/datum/entry/part/effect/F = part
			seen_effect = F.part_name
		else if(istype(part, /datum/entry) && !istype(part, /datum/entry/part) && !seen_effect)
			var/datum/entry/E = part
			if(E.kind == ENTRY_THEN)
				seen_effect = "then"
		else if(istype(part, /datum/entry/part/asks) && seen_effect)
			var/datum/entry/part/asks/Q = part
			op_problem(T, P, report, RULE_OP_ORDER, "[seen_effect]() is written above [Q.part_name]()", "an effect runs after the last answer: write the asks() or confirms() first (nothing irreversible happens before it)")
			return

/// Every part folded into the plan, one "level part @ origin" line each, made on request (describe() of every part of every op was a
/// tenth of a table's compile).
/proc/op_plan_provenance(datum/op_plan/P) as /list /*returns: list(text)*/
	. = list()
	var/list/raw /*: list(num|text) */ = P.provenance
	for(var/i in 1 to length(raw) step 3)
		var/datum/entry/part/Q = raw[i + 1]
		. += "[raw[i]] [Q.describe()] @ [raw[i + 2]]"

/// Records that `part` was folded into the plan at `level` from `origin_text` (op_plan_provenance() makes the text).
/proc/op_plan_note(datum/op_plan/P, level as num, datum/entry/part/part, origin_text as text) as null
	var/list/notes /*: list(/datum/entry/part|num|text) */ = P.provenance || list()
	notes.Add(level, part, origin_text)
	P.provenance = notes

/// Folds `parts` into the plan at `level`.
/proc/op_plan_fold(datum/type_table/T, datum/op_plan/P, list/parts /*: list(/datum/entry) */, level as num, origin_text as text, report as num) as null
	for(var/part in entry_flatten(parts))
		if(istype(part, /datum/entry/part))
			var/datum/entry/part/Q = part
			op_plan_note(P, level, Q, origin_text)
			Q.compile(P, level)
		else if(istype(part, /datum/entry))
			var/datum/entry/E = part
			if(E.kind == ENTRY_THEN)
				// E4's then(): the op's custom effect.
				var/datum/entry/part/effect/then/then_part = part_make(/datum/entry/part/effect/then, list("handler" = E.args["handler"], "checks" = E.args["checks"], "early" = E.args["early"]))
				op_plan_note(P, level, then_part, origin_text)
				then_part.compile(P, level)
			else if(E.kind == ENTRY_CHANCE)
				// E4's chance(): the roll after the last answer and the reservation, with the failed roll's feedback as its children.
				var/datum/entry/part/chance/CH = part_make(/datum/entry/part/chance, list("percent" = E.args["percent"]), E.children)
				op_plan_note(P, level, CH, origin_text)
				CH.compile(P, level)
			else if(E.kind == ENTRY_WHEN)
				if(length(E.children))
					op_problem(T, P, report, RULE_OP_PART, "a when() that wraps parts inside an op is not supported", "give the op a when(cond) part, or wrap whole ops: when(cond, op(...))")
				else
					LAZYADD(P.conds, list(E.args["cond"]))
			else if(E.kind == "graph_at")
				P.space = E.args["space"]
			else
				op_problem(T, P, report, RULE_OP_PART, "[E.kind] is not an op part", "an op holds the constructors of code/engine/parts/part.dm")
		else if(!isnull(part))
			op_problem(T, P, report, RULE_OP_PART, "[part] is not an op part", "an op holds the constructors of code/engine/parts/part.dm")

/// After every layer is folded: derive the tier, check what only the whole plan can say.
/proc/op_plan_finish(datum/type_table/T, datum/op_plan/P, report as num) as null
	if(!length(P.bindings))
		// An op with no binding is reached by key only (a state-graph edge's stand-in, a fixture's placeholder).
		P.bindings = P.bindings || list()
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		if(B.bind_kind == BIND_UI)
			P.ui_action = P.ui_action || B.args["action"] || P.key
		if(B.bind_kind == BIND_TOPIC)
			var/list/topic_args = B.args
			P.topic_key = topic_args["key"]
			P.topic_namespace = topic_args["namespace"]
	// Tier: an explicit priority, else the highest tier the parts yield.
	var/part_floor = OP_PRIORITY_NORMAL
	for(var/datum/entry/part/bind/B as anything in P.bindings)
		part_floor = max(part_floor, B.yielded_tier())
	for(var/datum/entry/part/effect/F as anything in P.effects)
		part_floor = max(part_floor, F.yielded_tier())
	if(!isnull(P.priority_tier))
		P.tier = P.priority_tier
	else
		var/tier = OP_PRIORITY_NORMAL
		if(P.hostile)
			tier = max(tier, OP_PRIORITY_ATTACK)
		P.tier = max(tier, part_floor)
	// Band: the order's first key, ahead of the tier. What a tool, item, stack or put_in yields (OP_PRIORITY_PART) is a floor no pin goes under: a legacy
	// OP_PRIORITY_DEFAULT - 1 on a wrench op would let the holder's own hand() op answer a click with the tool in hand, and the more specific held-item op
	// always wins (final_api.html section 1 "Precedence"). The pin still orders such ops among themselves (the tier is the second key).
	P.band = max(P.tier, part_floor)
	op_derive_claims(P)
	if(length(P.captured) && !length(P.steps))
		op_problem(T, P, report, RULE_OP_PART, "captures() on an op with no wait(), asks() or confirms()", "captures() snapshots fields when the op first suspends at a workflow step: an op without one has nothing to capture")
	for(var/requirement in P.needs)
		if(istype(requirement, /datum/entry/part/req))
			var/datum/entry/part/req/R = requirement
			var/problem = R.build_problem()
			if(problem)
				op_problem(T, P, report, RULE_OP_PART, problem, "give the requirement because = MSG(x), or a library requirement that carries a reason")

/// What an effect or a binding yields to the op's tier (OP_PRIORITY_X): by default nothing above normal.
/datum/entry/part/proc/yielded_tier() as num
	return OP_PRIORITY_NORMAL

/// A requirement's build check: text when it cannot be built, else null.
/datum/entry/part/req/proc/build_problem() as text
	return null

// ---- how each part folds into a plan ----

/datum/entry/part/bind/compile(datum/op_plan/P, level as num)
	LAZYADD(P.bindings, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	if(bind_kind == BIND_UI)
		for(var/datum/entry/part/ui_arg/arg_part in children)
			LAZYADD(P.ui_args, arg_part) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	if(bind_kind == BIND_TOPIC)
		for(var/datum/entry/part/ui_arg/arg_part2 in children)
			LAZYADD(P.topic_args, arg_part2) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/inputs/compile(datum/op_plan/P, level as num)
	P.bindings = null
	P.ui_args = null
	P.topic_args = null
	for(var/datum/entry/part/bind/B in children)
		B.compile(P, level)

/datum/entry/part/binds/compile(datum/op_plan/P, level as num)
	for(var/datum/entry/part/bind/B in children)
		B.compile(P, level)

/datum/entry/part/select/compile(datum/op_plan/P, level as num)
	LAZYSET(P.selects, column, src.args["value"])
	if(column == "answers" && src.args["hostile"])
		P.hostile = TRUE

/datum/entry/part/needs/compile(datum/op_plan/P, level as num)
	for(var/requirement in children)
		LAZYADD(P.needs, requirement)

/datum/entry/part/wait/compile(datum/op_plan/P, level as num)
	// A wait written in a later layer replaces the one before it, in the position the earlier one held; a first one is added where it is declared.
	for(var/i in 1 to length(P.steps))
		if(istype(P.steps[i], /datum/entry/part/wait))
			P.steps[i] = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
			return
	LAZYADD(P.steps, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/takes/compile(datum/op_plan/P, level as num)
	for(var/name in src.args["names"])
		LAZYOR(P.takes, name)

/datum/entry/part/asks/compile(datum/op_plan/P, level as num)
	LAZYADD(P.steps, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/captures/compile(datum/op_plan/P, level as num)
	for(var/field in src.args["fields"])
		LAZYSET(P.captured, field, src.args["resume"])

/datum/entry/part/costs/compile(datum/op_plan/P, level as num)
	var/id = src.args["resource"]
	var/n = src.args["n"]
	if(src.args["add"] && !isnull(LAZYACCESS(P.costs, "[id]")))
		n += P.costs["[id]"]
	LAZYSET(P.costs, "[id]", n)
	if(src.args["locked"])
		LAZYSET(P.cost_locked, "[id]", TRUE)
	P.cost_order = P.cost_order || list()
	LAZYOR(P.cost_order, "[id]")

/datum/entry/part/cooldown/compile(datum/op_plan/P, level as num)
	var/list/cooldown_t_args = src.args
	P.cooldown_t = cooldown_t_args["t"]

/datum/entry/part/consumes/compile(datum/op_plan/P, level as num)
	P.consumes = TRUE

/datum/entry/part/chance/compile(datum/op_plan/P, level as num)
	P.chance = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/effect/compile(datum/op_plan/P, level as num)
	LAZYADD(P.effects, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/effect/then/compile(datum/op_plan/P, level as num)
	if(!src.args["early"])
		return ..()
	if(!P.effects)
		P.effects = list()
	P.effects.Insert(++P.early_effects, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/effect/toggles/compile(datum/op_plan/P, level as num)
	..()
	P.toggles = TRUE
	// toggles(KEY, when = cond): the switch exists only while cond holds (a setting the type locks: a lasertag turret's targets), so the op is not a
	// candidate otherwise, the button does nothing and says nothing, and no handler repeats the check.
	if(!isnull(src.args["when"]))
		LAZYADD(P.conds, list(src.args["when"]))

/datum/entry/part/passes/compile(datum/op_plan/P, level as num)
	P.passes = TRUE

/datum/entry/part/says/compile(datum/op_plan/P, level as num)
	P.says = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/begins/compile(datum/op_plan/P, level as num)
	P.begins = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/plays/compile(datum/op_plan/P, level as num)
	if(src.args["at_start"])
		P.start_plays = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
		return
	P.plays = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/starts/compile(datum/op_plan/P, level as num)
	LAZYADD(P.starts, src.args["handler"])

/datum/entry/part/verbs/compile(datum/op_plan/P, level as num)
	P.verb_pair = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/flash/compile(datum/op_plan/P, level as num)
	P.flash = src // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/logs/compile(datum/op_plan/P, level as num)
	var/list/log_type_args = src.args
	P.log_type = log_type_args["type"]

/datum/entry/part/delayed/compile(datum/op_plan/P, level as num)
	LAZYADD(P.delayed, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/datum/entry/part/on_interrupt/compile(datum/op_plan/P, level as num)
	var/list/interrupted_args = src.args
	P.interrupted = interrupted_args["handler"]

/datum/entry/part/silent_wait/compile(datum/op_plan/P, level as num)
	P.silent_wait = TRUE

/datum/entry/part/quiet/compile(datum/op_plan/P, level as num)
	P.quiet = TRUE

/datum/entry/part/claims/compile(datum/op_plan/P, level as num)
	P.claim_mask = isnull(src.args?["mask"]) ? CLAIM_ALL : (src.args["mask"] & CLAIM_ALL)

/datum/entry/part/label/compile(datum/op_plan/P, level as num)
	var/list/label_args = src.args
	P.label = label_args["text"]
	P.label_state = label_args["state"]
	P.label_state_text = label_args["state_text"]

/datum/entry/part/priority/compile(datum/op_plan/P, level as num)
	var/value = src.args["value"]
	if(islist(value))
		P.priority_rel = value
	else
		P.priority_tier = num_or_null(value)

/datum/entry/part/tag/compile(datum/op_plan/P, level as num)
	LAZYOR(P.tags, src.args["tag"])

/datum/entry/part/undone/compile(datum/op_plan/P, level as num)
	LAZYADD(P.undone, src) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)

/// replaces(parts...): swaps the effect list for these parts (only meaningful inside an extend).
/datum/entry/part/replaces/compile(datum/op_plan/P, level as num)
	P.effects = null
	for(var/part in children)
		if(istype(part, /datum/entry/part/effect))
			var/datum/entry/part/effect/F = part
			F.compile(P, level)
		else if(istype(part, /datum/entry/part))
			var/datum/entry/part/Q = part
			Q.compile(P, level)

/datum/entry/part/ui_arg/compile(datum/op_plan/P, level as num)
	return

// yielded tiers
/datum/entry/part/bind/yielded_tier()
	switch(bind_kind)
		// at_target is the held item's own op on what it is used on: a held-item binding like item() on the target's side, so the same
		// floor (the band, op_plan_finish()) puts it over a target's catch-all item() op whatever either pins.
		if(BIND_TOOL, BIND_ITEM, BIND_STACK, BIND_TK, BIND_AT_TARGET)
			return OP_PRIORITY_PART
	return OP_PRIORITY_NORMAL

/datum/entry/part/effect/put_in/yielded_tier()
	return OP_PRIORITY_PART

/datum/entry/part/effect/take_out/yielded_tier()
	return OP_PRIORITY_TAKE_OUT

/datum/entry/part/req/is/build_problem()
	var/key = src.args["key"]
	if(src.args["because"])
		return null
	if(isnum(key) && key > 255 && cap_key_reason(key) && src.args["value"] == TRUE)
		return null
	return "req_is([isnum(key) ? key : "\"[key]\""], [src.args["value"]]) has no reason"

/datum/entry/part/req/at_least/build_problem()
	return src.args["because"] ? null : "req_at_least([src.args["key"]], [src.args["n"]]) has no reason"

// ---- build-time checks that need the whole table ----

/// Compiles every op of a table (reporting each problem at table build) and checks the one rule that spans ops: two ops of a type with the same
/// input, the same intent and the same tier are a build error naming both lines.
/proc/op_validate_table(datum/type_table/T, datum/type_table/parent = null) as null
	var/datum/op_index/index = op_index_of_table(T, parent)
	var/list/plans /*: list(/datum/op_plan) */ = index.ordered
	for(var/pair in op_clash_candidates(plans))
		var/datum/op_plan/A = plans[pair[1]]
		var/datum/op_plan/B = plans[pair[2]]
		var/clash = op_plans_clash(A, B)
		if(clash)
			table_error(T, B.origin, declare_rule(RULE_OP_CLASH), "ops \"[A.key]\" ([A.origin]) and \"[B.key]\" take the same input ([clash]) at the same tier ([op_tier_name(A.tier)])", "give one a different input, a different tier, or passes() on the first; order them in the composing bundle's click_order(), or with priority(above(\"[A.key]\")); or make their when() parts mutually exclusive")

/// The text two bindings must share to answer the same input (op_plans_clash() compares exactly this), or null for a binding that never clashes.
/proc/op_binding_input_key(datum/op_plan/P, datum/entry/part/bind/B) as text
	switch(B.bind_kind)
		if(BIND_UI)
			return "[B.bind_kind]|ui|[B.args["action"] || P.key]"
		if(BIND_TOPIC)
			return "[B.bind_kind]|topic|[B.args["key"]]"
		if(BIND_MENU, BIND_AI)
			return null // chosen by key, and keys are unique
	return "[B.bind_kind]|[B.sig]"

/// The pairs (i, j), i < j, of `plans` that share at least one binding input, in the order the full i-then-j walk would reach them: the only
/// pairs op_plans_clash() can report, because it returns null unless some binding of one equals some binding of the other.
/proc/op_clash_candidates(list/plans /*: list(/datum/op_plan) */) as /list /*returns: list(tuple(num, num))*/
	var/list/buckets = list()
	var/list/seen_pairs /*: list(text = num) */ = list()
	var/list/pairs = list()
	var/count = length(plans)
	for(var/j in 1 to count)
		var/datum/op_plan/B = plans[j]
		var/list/mine = list()
		for(var/datum/entry/part/bind/BB as anything in B.bindings)
			var/key = op_binding_input_key(B, BB)
			if(isnull(key) || mine[key])
				continue
			mine[key] = TRUE
			var/list/earlier = buckets[key]
			if(earlier)
				for(var/i in earlier)
					var/id = i * (count + 1) + j
					if(seen_pairs["[id]"])
						continue
					seen_pairs["[id]"] = TRUE
					pairs += id
				earlier += j
			else
				buckets[key] = list(j)
	pairs = sortTim(pairs, GLOBAL_PROC_REF(cmp_numeric_asc))
	var/list/ordered = list()
	for(var/id in pairs)
		var/second = id % (count + 1)
		ordered += list(list((id - second) / (count + 1), second))
	return ordered

/// The shared input text of two ops that would answer the same input at the same tier and intent, or null.
/proc/op_plans_clash(datum/op_plan/A, datum/op_plan/B) as text
	if(A.tier != B.tier)
		return null
	// priority(above(key)) / priority(below(key)) orders two ops: the hint of the build error, so it must also silence it
	if((A.priority_rel && A.priority_rel[2] == B.key) || (B.priority_rel && B.priority_rel[2] == A.key))
		return null
	// so does a canonical click_order() that names both
	if(op_plans_click_ordered(A, B) || op_plans_click_ordered(B, A))
		return null
	if(op_conds_exclusive(A, B))
		return null
	// two ops that answer disjoint stances (stance(I_HELP) and stance(I_HURT): the old _AS interactions) never answer the same click
	var/list/stances_a = LAZYACCESS(A.selects, "stance")
	var/list/stances_b = LAZYACCESS(B.selects, "stance")
	if(length(stances_a) && length(stances_b) && !length(stances_a & stances_b))
		return null
	for(var/datum/entry/part/bind/BA as anything in A.bindings)
		for(var/datum/entry/part/bind/BB as anything in B.bindings)
			if(BA.bind_kind != BB.bind_kind)
				continue
			var/same_input = null
			switch(BA.bind_kind)
				if(BIND_UI)
					same_input = ((BA.args["action"] || A.key) == (BB.args["action"] || B.key)) ? "ui_act(\"[BA.args["action"] || A.key]\")" : null
				if(BIND_TOPIC)
					same_input = (BA.args["key"] == BB.args["key"]) ? "topic(\"[BA.args["key"]]\")" : null
				if(BIND_MENU, BIND_AI)
					same_input = null // chosen by key, and keys are unique
				else
					same_input = (BA.sig == BB.sig) ? BA.describe() : null
			if(!same_input)
				continue
			if(BA.bind_kind in list(BIND_UI, BIND_TOPIC))
				return same_input
			// physical bindings clash only when they answer an intent in common
			var/list/ia = op_answers(A, BA)
			var/list/ib = op_answers(B, BB)
			for(var/intent in ia)
				if(intent in ib)
					return "[same_input], intent [op_intent_name(intent)]"
	return null

/// Are two ops' when conditions mutually exclusive? (when(c) against when(not(c)), req_is(K) against req_is(K, FALSE).)
/proc/op_conds_exclusive(datum/op_plan/A, datum/op_plan/B) as num
	for(var/cond_a in A.conds)
		for(var/cond_b in B.conds)
			if(op_cond_negates(cond_a, cond_b) || op_cond_negates(cond_b, cond_a))
				return TRUE
	return FALSE

/// Can `cond_a` and `cond_b` never both hold? any_of(...) excludes a condition when every alternative does, all_of(...) when one conjunct does, so
/// any_of(req_is(a), req_is(b)) excludes all_of(req_is(a, FALSE), req_is(b, FALSE)) (and the other way round); the leaves are compared one by one.
/// What `cond` negates: the inner condition of a ("not", x) tree or of a not(requirement) part, else null.
/proc/op_cond_negated_inner(cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) /*returns: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc)*/
	if(islist(cond))
		var/list/L = cond
		return (length(L) == 2 && L[1] == "not") ? L[2] : null
	if(istype(cond, /datum/entry/part/req/negation))
		var/datum/entry/part/req/negation/N = cond
		return length(N.children) ? N.children[1] : null
	return null

/proc/op_cond_negates(cond_a /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, cond_b /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) as num|text
	var/inner_b = op_cond_negated_inner(cond_b)
	if(!isnull(inner_b) && op_cond_same(inner_b, cond_a))
		return TRUE
	if(istype(cond_a, /datum/entry/part/req/any) || istype(cond_a, /datum/entry/part/req/all))
		return op_cond_group_negates(cond_a, cond_b)
	if(istype(cond_b, /datum/entry/part/req/any) || istype(cond_b, /datum/entry/part/req/all))
		return op_cond_group_negates(cond_b, cond_a)
	return op_cond_leaf_negates(cond_a, cond_b)

/// The same condition: the same value, or two proc_value() leaves (each call a list of its own) of one proc.
/proc/op_cond_same(cond_a /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, cond_b /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) as num
	if(cond_a == cond_b)
		return TRUE
	var/handler = proc_value_handler(cond_a)
	return !isnull(handler) && handler == proc_value_handler(cond_b)

/// `group` is an any_of or an all_of; does it exclude `other` (a leaf or another group)?
/proc/op_cond_group_negates(datum/entry/group, other /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) as num
	var/list/members /*: list(/datum/entry) */ = group.children
	if(!length(members))
		return FALSE
	if(istype(group, /datum/entry/part/req/all))
		for(var/member in members)
			if(op_cond_negates(member, other) || op_cond_negates(other, member))
				return TRUE
		return FALSE
	for(var/member in members)
		if(!op_cond_negates(member, other) && !op_cond_negates(other, member))
			return FALSE
	return TRUE

/proc/op_cond_leaf_negates(cond_a /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, cond_b /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */) as num|text
	var/inner_b = op_cond_negated_inner(cond_b)
	if(!isnull(inner_b) && op_cond_same(inner_b, cond_a))
		return TRUE
	// req_actor_kind(T) against req_actor_kind(T, not = TRUE), or against not(req_actor_kind(T)): one actor is of a kind or it is not
	if(istype(cond_a, /datum/entry/part/req/actor_kind))
		var/datum/entry/part/req/actor_kind/KA = cond_a
		if(istype(cond_b, /datum/entry/part/req/actor_kind))
			var/datum/entry/part/req/actor_kind/KB = cond_b
			return !!KA.args["not"] != !!KB.args["not"] && actor_kind_same_types(KA.args["types"], KB.args["types"])
		if(istype(inner_b, /datum/entry/part/req/actor_kind))
			var/datum/entry/part/req/actor_kind/KN = inner_b
			return !!KA.args["not"] == !!KN.args["not"] && actor_kind_same_types(KA.args["types"], KN.args["types"])
	if(istype(cond_a, /datum/entry/part/req/graph_at) && istype(cond_b, /datum/entry/part/req/graph_at))
		return graph_at_exclusive(cond_a, cond_b)
	if(istype(cond_a, /datum/entry/part/req/is/exact) && istype(cond_b, /datum/entry/part/req/is/exact))
		var/datum/entry/part/req/is/exact/SA = cond_a
		var/datum/entry/part/req/is/exact/SB = cond_b
		return SA.args["key"] == SB.args["key"] && SA.args["of"] == SB.args["of"] && SA.args["value"] != SB.args["value"]
	if(istype(cond_a, /datum/entry/part/req/is) && istype(cond_b, /datum/entry/part/req/is))
		var/datum/entry/part/req/is/RA = cond_a
		var/datum/entry/part/req/is/RB = cond_b
		return RA.args["key"] == RB.args["key"] && RA.args["of"] == RB.args["of"] && !!RA.args["value"] != !!RB.args["value"]
	return FALSE

/// Do two req_actor_kind() type arguments name the same kinds (a type, or a list of them, in any order)?
/proc/actor_kind_same_types(a, b) as num
	if(ispath(a) || ispath(b))
		return a == b
	var/list/la = islist(a) ? a : list()
	var/list/lb = islist(b) ? b : list()
	return length(la) == length(lb) && !length(la ^ lb)

/// The claims of an op that writes no claims(), derived once when the table is built: CLAIM_HANDS when it has a wait() and works with a held item or tool
/// (an item(), tool() or stack() binding), CLAIM_BODY when a wait() keeps the actor in place (STAY), nothing for an op without a wait. An explicit
/// claims() (claims(NONE) included) is never touched.
/proc/op_derive_claims(datum/op_plan/P) as null
	if(!isnull(P.claim_mask))
		return
	var/mask = NONE
	for(var/datum/entry/part/wait/W in P.steps)
		if(W.args["keeps"] & STAY)
			mask |= CLAIM_BODY
		for(var/datum/entry/part/bind/B as anything in P.bindings)
			if(B.bind_kind in list(BIND_ITEM, BIND_TOOL, BIND_STACK))
				mask |= CLAIM_HANDS
	P.claim_mask = mask
	P.claims_derived = TRUE
