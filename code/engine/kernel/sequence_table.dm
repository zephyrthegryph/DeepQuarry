// Sequence step tables (doc/rewrite/life_sequences.md). The runner is sequence.dm; frames and states are
// sequence_state.dm.
//
// A sequence's steps are procs on the entity type. The sequence's entity_steps() returns the entity type's table (Life calls
// /mob/living/proc/life_steps()), composed like reactions():
//
//	/mob/living/life_steps()
//		. = ..()
//		. += seq_step(PROC_REF(life_breathing), after = LIFE_INPUT, when = list("placed", "alive"),
//			reads = list(MOB_KEY_LOC, nameof(stat)), should_run = PROC_REF(life_breathing_due))
//
// A subtype changes a step by overriding its proc (with ..() for the parent's code): that is what the pipeline
// runner's families, variants and plans did. An entity's composed table is its type's table (entity_steps()), plus the
// seq_steps(seq) of each capability of its type (a contributed step runs on the capability with (entity, frame)), plus
// those of its own contributors (seq_extra_add()), plus the sequence's anchors. It is built once per key: the type,
// seq_plan_key() (a body plan) and the contributors' types.
//
// Order is `after =` edges only. An anchor (seq_anchor(), a named no-op) is a barrier: it is passed only when no
// step is ready, so the steps after one anchor all run before the next anchor's. Steps no edge orders run by key.

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/seq_step)
/// One declared step, or an anchor. seq_step() and seq_anchor() make them; a table keeps its own compiled copies.
/datum/seq_step
	/// Its name in the table: `after` and run_step_now() name it. Default: the handler, or for a contributed step
	/// "[contributor type]:[handler]".
	var/key //: text|null
	/// seq_step()'s proc-ref slot: a proc on its target. On the entity: handler(frame). On a contributor: handler(entity, frame).
	/// The return value is ignored, except STEP_ABORT.
	var/handler //: text|/proc|null
	/// Keys this step runs after (steps or anchors). A key missing from a table orders nothing there.
	var/list/after //: list(text)
	/// Condition names (the sequence's conditions()) that must hold; "!name": must not.
	var/list/when //: list(text)
	/// What should_run() reads: publish_change() keys (text, a native() spec's keys). Any of them changing wakes the step.
	var/list/reads //: list(text)
	/// Proc name on its target, TRUE while the step has work: should_run() on the entity, should_run(entity) on a
	/// contributor. Null: always (the step never sleeps on its own). Asked when a woken step is about to run (FALSE:
	/// back to sleep without running) and after every run (FALSE: it sleeps). Cheap, read-only, and right for an
	/// entity that isn't running: the missed-wake audit asks it of sleeping steps.
	var/should_run //: text|null
	/// A proc on its target (seq_step()'s proc-ref slot) returning the deciseconds after it falls asleep before it wakes anyway
	/// (a step whose work still drifts; 0: no rewake). Null: rewake_in.
	var/rewake //: text|null
	/// The same as a fixed number of deciseconds (seq_step(rewake_in =)); 0: none.
	var/rewake_in = 0 as num
	/// What raises its reads: list(read key = its producers), plus a LIFE_WOKEN_BY_TIME entry for a
	/// rewake that stands for work drifting with time (the audit's message; Life's steps are checked by
	/// life_seq/steps_declare_their_wakes). Text in older tables.
	var/woken_by //: text|list(text = text)|null
	/// Runs once per wake: a wake by one of its reads runs it without asking should_run(), and it sleeps after every run
	/// (an event-driven step: its reads say there is work, nothing else does). Its should_run is seq_never().
	var/once = FALSE as num
	/// A named no-op: it only orders others.
	var/anchor = FALSE as num

	// ---- compiled into its table
	/// SEQ_TARGET_*.
	var/target_kind = SEQ_TARGET_ENTITY as num
	/// SEQ_TARGET_STATIC: the shared contributor (a capability).
	var/datum/capability/contributor
	/// SEQ_TARGET_EXTRA: its contributor's index in the state's extras.
	var/extra_slot = 0 as num
	/// Its position in the table (runnable steps only).
	var/pos = 0 as num
	/// Condition bits `when` needs true / false.
	var/cond_req = 0 as num
	var/cond_forbid = 0 as num
	/// Condition bits whose reads all wake this step: a skip blocked only by these sleeps.
	var/covered = 0 as num
	/// publish_change() keys that wake it (its reads' and its conditions').
	var/list/keys //: list(text)
	/// Its cost slot in the sequence (profiled frames).
	var/slot = 0 as num

/// A step of a sequence's table (see the top of this file). `when`, `after` and `reads` take one value or a list.
/// Named seq_step() because step() is BYOND's movement proc.
/proc/seq_step(handler as text, after /*: text|list(text) */ = null, when /*: text|list(text) */ = null, reads /*: text|/datum/native_read|list(text|/datum/native_read) */ = null, should_run = null as text, rewake = null as text, key = null as text, woken_by /*: text|list(text = text) */ = null, once = FALSE as num, rewake_in = 0 as num) as /datum/seq_step
	PROC_SLOT(handler)
	PROC_SLOT(should_run)
	PROC_SLOT(rewake)
	var/datum/seq_step/S = new(handler, rewake)
	if(once && should_run)
		CRASH("[handler]: a once seq step has no should_run (it runs once per wake)")
	if(rewake && rewake_in)
		CRASH("[handler]: a seq step's rewake (a proc) and rewake_in (deciseconds) are one setting: give one")
	S.once = !!once
	S.key = isnull(key) ? null : "[key]"
	S.after = seq_as_list(after)
	S.when = seq_as_list(when)
	S.reads = seq_reads(reads)
	S.should_run = once ? TYPE_PROC_REF(/datum, seq_never) : should_run
	S.rewake_in = rewake_in
	S.woken_by = woken_by
	return S

/// `handler` and `rewake` are the step's procs (proc-ref slots: seq_step() and seq_collect() pass them on).
/datum/seq_step/New(handler /*: /proc|text */, rewake as text)
	PROC_SLOT(handler)
	PROC_SLOT(rewake)
	src.handler = handler
	src.rewake = rewake

/// The should_run of a once step: it has work only when a read woke it, which the wake itself says.
/datum/proc/seq_never() as num
	return FALSE

/// A named no-op step that orders others (a band: `after = LIFE_BODY`). A barrier: passed only when no step is ready.
/proc/seq_anchor(key as text, after = null as text) as /datum/seq_step
	var/datum/seq_step/S = new
	S.key = "[key]"
	S.after = seq_as_list(after)
	S.anchor = TRUE
	return S

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/seq_condition)
/// A named gate for steps (`when = "alive"`), replacing the pipeline runner's facts. `check` is a proc name on the
/// sequence's frame type (it reads the frame's entity); `reads` are the keys and channels whose change can flip it.
/// A step blocked by a condition with reads sleeps until one of them changes; one without reads (nothing announces
/// its change) keeps the step awake. Evaluated lazily, once per frame.
/datum/seq_condition
	var/name as text|null
	var/check as text|null
	var/list/reads //: list(text)

/proc/seq_condition(name as text, check as text, reads = null as text) as /datum/seq_condition
	PROC_SLOT(check)
	var/datum/seq_condition/C = new
	C.name = "[name]"
	C.check = check
	C.reads = seq_reads(reads)
	return C

/proc/seq_as_list(value /*: text|list(text) */) as /list /*returns: list(text)*/
	if(isnull(value))
		return null
	if(islist(value))
		var/list/L = value
		return length(L) ? L.Copy() : null
	return list(value)

/// Reads as a flat list: native() specs give their keys, anything else is a key.
/proc/seq_reads(reads /*: text|/datum/native_read|list(text|/datum/native_read) */) as /list /*returns: list(text)*/
	if(isnull(reads))
		return null
	if(!islist(reads))
		reads = list(reads)
	var/list/out /*: list(text) */ = list()
	for(var/read in reads)
		if(isnum(read))
			CRASH("seq_reads: [read] is a number; change channels are gone, name the key it stands for")
		if(istype(read, /datum/native_read))
			var/datum/native_read/N = read
			out |= N.keys
		else if(!isnull(read))
			out |= "[read]"
	return length(out) ? out : null

// ---------------------------------------------------------------- the compiled table

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/seq_table)
/// One composed, ordered and compiled step list, shared by every entity with the same key.
/datum/seq_table
	var/key //: num|text|null
	var/datum/sequence/seq
	/// Runnable steps, in run order (anchors are dropped).
	var/list/steps //: list(/datum/seq_step)
	var/n = 0 as num
	/// Parallel to steps: TRUE where the step has conditions.
	var/list/gated //: list(num)
	/// Every key in run order, anchors included (what the order tests lock).
	var/list/order //: list(text)
	/// Step key -> position in steps.
	var/list/pos_of //: list(text = num)
	/// publish_change() key -> positions it wakes.
	var/list/by_key //: list(text = list(num))
	/// `after` targets this table does not have (a step of another type or contributor, or a typo: the graph
	/// tests check every one is declared somewhere).
	var/list/unresolved //: list(text = num)
	var/list/errors //: list(text)

/datum/seq_table/proc/error(msg as text) as null
	LAZYADD(errors, msg)
	seq?.error("[key]: [msg]")

/// E's table: built on first use per key. `extras` are E's own contributors, sorted by type (seq_state.extras).
/datum/sequence/proc/table_for(datum/E, list/extras /*: list(/datum) */) as /datum/seq_table
	var/key = table_key(E, extras)
	var/datum/seq_table/T = tables[key]
	if(!T)
		T = build_table(E, extras, key)
		tables[key] = T
	return T

/datum/sequence/proc/table_key(datum/E, list/extras /*: list(/datum) */) as text
	. = "[E.type]"
	var/plan = E.seq_plan_key()
	if(!isnull(plan))
		. += "#[plan]"
	if(length(extras))
		var/list/names /*: list(text) */ = list()
		for(var/datum/X as anything in extras)
			names += "[X.type]"
		. += "|[jointext(names, ",")]"

/// Instance state (beyond the type) that a table proc reads, folded into the table key: a body plan. An entity
/// that changes it calls seq_replan().
/datum/proc/seq_plan_key() /*returns: text|path*/
	return null

/// Composes, orders and compiles E's table.
/datum/sequence/proc/build_table(datum/E, list/extras /*: list(/datum) */, key as text) as /datum/seq_table
	var/datum/seq_table/T = new
	T.key = key
	T.seq = src
	/// key -> step; a later declaration of a key replaces the earlier one in place.
	var/list/decls /*: list(text = /datum/seq_step) */ = list()
	/// Keys in declaration order: the node order the validator reports cycles in.
	var/list/declared /*: list(text) */ = list()
	for(var/datum/seq_step/A as anything in anchor_decls)
		seq_collect(T, decls, declared, A, SEQ_TARGET_ENTITY, null, 0)
	seq_collect_list(T, decls, declared, entity_steps(E), SEQ_TARGET_ENTITY, null, 0)
	if(isatom(E))
		for(var/datum/capability/C as anything in caps_of(E))
			seq_collect_list(T, decls, declared, C.seq_steps(src), SEQ_TARGET_STATIC, C, 0)
	for(var/i in 1 to length(extras))
		var/datum/X = extras[i]
		seq_collect_list(T, decls, declared, X.seq_steps(src), SEQ_TARGET_EXTRA, X, i)
	var/list/deps /*: list(text = list(text)) */ = list()
	var/list/anchor_set /*: list(text = num) */ = list()
	for(var/k in declared)
		var/datum/seq_step/S = decls[k]
		if(S.anchor)
			anchor_set[k] = TRUE
		var/list/mine /*: list(text) */ = list()
		for(var/target in S.after)
			if(decls[target])
				mine |= target
			else
				LAZYOR(T.unresolved, target)
				LAZYSET(unresolved, target, TRUE)
		deps[k] = mine
	var/datum/graph_check/G = graph_validate(declared, deps)
	for(var/problem in G.errors)
		T.error(problem)
	T.order = seq_order_keys(declared, deps, anchor_set)
	T.steps = list()
	T.gated = list()
	T.pos_of = list()
	T.by_key = list()
	for(var/k in T.order)
		var/datum/seq_step/S = decls[k]
		if(S.anchor)
			continue
		LAZYADD(T.steps, S)
		S.pos = length(T.steps)
		T.pos_of[k] = S.pos
		compile_step(T, S)
		var/has_gate = (S.cond_req || S.cond_forbid) ? TRUE : FALSE
		LAZYADD(T.gated, has_gate)
	T.n = length(T.steps)
	if(min_relevance)
		T.by_key[SEQ_KEY_RELEVANCE] = list() // no step wakes on it; the key reaches seq_publish() so the member follows its relevance
	seq_register_reads(E, T)
	return T

/// Compiles one step of `T`: its condition masks, what wakes it, its cost slot and rewake key.
/datum/sequence/proc/compile_step(datum/seq_table/T, datum/seq_step/S) as null
	var/list/keys /*: list(text) */ = wake_keys ? wake_keys.Copy() : list()
	for(var/read in S.reads)
		keys |= read
	for(var/name in S.when)
		var/negated = copytext(name, 1, 2) == "!"
		var/cond_name = negated ? copytext(name, 2) : name
		var/i = cond_index[cond_name]
		if(!i)
			T.error("[S.key]: when names unknown condition [cond_name]")
			continue
		var/bit = 1 << (i - 1)
		if(negated)
			S.cond_forbid |= bit
		else
			S.cond_req |= bit
		var/datum/seq_condition/C = conds[i]
		if(length(C.reads))
			S.covered |= bit
			for(var/read in C.reads)
				keys |= read
	S.keys = length(keys) ? keys : null
	for(var/k in keys)
		var/list/positions /*: list(num) */ = T.by_key[k]
		if(!positions)
			positions = list()
			T.by_key[k] = positions
		positions += S.pos
	S.slot = slot_for(S.key)
	if(!S.handler)
		T.error("[S.key]: a step needs a handler")

/// The cost slot of step `key` (one per key across the sequence's tables).
/datum/sequence/proc/slot_for(key as text) as num
	var/slot = slot_keys.Find(key)
	if(slot)
		return slot
	LAZYADD(slot_keys, key)
	LAZYADD(step_ms, 0)
	LAZYADD(step_calls, 0)
	slot = length(slot_keys)
	slot_of[key] = slot // the key => slot map the profile readers use
	return slot

/proc/seq_collect_list(datum/seq_table/T, list/decls /*: list(text = /datum/seq_step) */, list/declared /*: list(text) */, list/entries /*: list(/datum/seq_step) */, kind as num, datum/contributor, extra_slot as num) as null
	for(var/entry in entries)
		if(!istype(entry, /datum/seq_step))
			T.error("[contributor ? contributor.type : "the entity's table"] returned [entry], not a step of seq_step")
			continue
		seq_collect(T, decls, declared, entry, kind, contributor, extra_slot)

/// Adds a compiled copy of `D` to the table being built.
/proc/seq_collect(datum/seq_table/T, list/decls /*: list(text = /datum/seq_step) */, list/declared /*: list(text) */, datum/seq_step/D, kind as num, datum/contributor, extra_slot as num) as null
	var/datum/seq_step/S = new(D.handler, D.rewake)
	S.after = D.after
	S.when = D.when
	S.reads = D.reads
	S.should_run = D.should_run
	S.rewake_in = D.rewake_in
	S.woken_by = D.woken_by
	S.once = D.once
	S.anchor = D.anchor
	S.key = D.key
	if(!S.anchor)
		S.target_kind = kind
		if(kind == SEQ_TARGET_STATIC)
			var/datum/capability/static_contributor = contributor
			S.contributor = static_contributor
		else if(kind == SEQ_TARGET_EXTRA)
			S.extra_slot = extra_slot
		if(isnull(S.key))
			S.key = kind == SEQ_TARGET_ENTITY ? "[S.handler]" : "[contributor.type]:[S.handler]"
	if(!decls[S.key])
		declared += S.key
	decls[S.key] = S

/// The sequence reads its tables' keys: READERS(E, key) holds for them, so TRACKED setters, timed_set and the
/// ownership accessors publish them (and publish_change() reaches seq_publish()).
/proc/seq_register_reads(datum/E, datum/seq_table/T) as null
	if(!length(T.by_key) || !islist(GLOB?.rx_tables))
		return
	var/datum/rx_table/R = rx_table_of(E)
	if(!R)
		// The type declares no reaction: the table holds only what its sequences read.
		R = new
		R.owner_type = E.type
		GLOB.rx_tables[E.type] = R
	for(var/key in T.by_key)
		R.read_keys[key] = TRUE

// ---------------------------------------------------------------- order

/// Orders `nodes` (keys) by `deps` (key -> keys it runs after). Kahn's algorithm: among the ready nodes a step goes
/// before an anchor (an anchor is a barrier: it is passed only when no step is ready), then the lowest key
/// (sorttextEx). A dep missing from `nodes` orders nothing. Nodes caught in a cycle follow, by key (graph_validate()
/// reports the cycle): a bad table must not silence the entity.
/proc/seq_order_keys(list/nodes /*: list(text) */, list/deps /*: list(text = list(text)) */, list/anchor_set /*: list(text = num) */) as /list /*returns: list(text)*/
	var/list/indegree /*: list(text = num) */ = list()
	var/list/succ /*: list(text = list(text)) */ = list()
	for(var/node in nodes)
		indegree[node] = 0
		succ[node] = list()
	for(var/node in nodes)
		for(var/dep in deps[node])
			if(isnull(indegree[dep]) || dep == node)
				continue
			indegree[node] += 1
			var/list/after_dep /*: list(text) */ = succ[dep]
			after_dep += node
	var/list/ready /*: list(text) */ = list()
	var/list/ready_anchors /*: list(text) */ = list()
	for(var/node in nodes)
		if(!indegree[node])
			seq_insert_sorted(anchor_set?[node] ? ready_anchors : ready, node)
	. = list()
	while(length(ready) || length(ready_anchors))
		var/node
		if(length(ready))
			node = ready[1]
			ready.Cut(1, 2)
		else
			node = ready_anchors[1]
			ready_anchors.Cut(1, 2)
		. += node
		for(var/next in succ[node])
			indegree[next] -= 1
			if(!indegree[next])
				seq_insert_sorted(anchor_set?[next] ? ready_anchors : ready, next)
	if(length(.) < length(nodes))
		var/list/stuck /*: list(text) */ = list()
		for(var/node in nodes)
			if(!(node in .))
				seq_insert_sorted(stuck, node)
		. += stuck

/// Inserts `key` into the sorted list `L` (sorttextEx: case-sensitive, deterministic).
/proc/seq_insert_sorted(list/L /*: list(text) */, key /*: text */) as null
	var/i = 1
	while(i <= length(L) && sorttextEx(L[i], key) > 0)
		i++
	L.Insert(i, key)

// ---------------------------------------------------------------- deriving edges (the S3 migration aid)
