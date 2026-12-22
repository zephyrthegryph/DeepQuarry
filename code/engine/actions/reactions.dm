// reactions(): what a /datum/system reacts to (code/defines/library/reactions.dm). Only a system declares one (the reactions_table_proc lint bans it on every
// other type: an entity's every(), on_change() and extend() entries are its CAPABILITIES block's).
//
//	/datum/system/pump/reactions()
//		. = ..()
//		. += before_op(OP_KEY_SET_PRESSURE, PROC_REF(check_pressure_change))
//		. += reaction_on_change(list(nameof(target_pressure), nameof(on)), PROC_REF(retune))
//		. += reaction_on_notice(/datum/notice/pipe_burst, PROC_REF(burst_seen))
//		. += on_cross(nameof(pressure), list(50, 100), PROC_REF(pressure_band), urgent = TRUE)
//		. += work_every(1 SECONDS, PROC_REF(pump_step), when = nameof(on))
//		. += drawn_from(nameof(on))            // the existing derived() sugar works here too
//
// The composed table of a type is its own reactions() + the generated
// reads (code/_generated/reads.dm, written by tools/ci/derived_reads_lint.py --fix-generated) + its derived()
// entries, built once per type. It answers READERS(): a key nothing reads publishes nothing.
//
// Delivery contracts (handler is a proc-ref slot: a PROC_REF on the holder, or a GLOBAL_PROC_REF; a global handler is called
// with the holder as its first argument, then the arguments listed here: x(holder, keys), x(holder, ctx), x(holder, dt)).
// These are the reaction forms; the short names every(), on_change() and on_notice() are the CAPABILITIES entry forms
// (parts, an activation's context), a different engine: neither takes the other's arguments.
//   reaction_on_change(reads, handler) handler(list/keys): once per drain (rx_drain) however many reads changed.
//               at_most = N     ... and at most once per N deciseconds per holder: changes inside the window are held
//                               and delivered once, with every key they named, when it ends (rx_at_most_admit()).
//               when = X        a var name truthy on the holder or a PROC_REF answering TRUE, asked when a read is
//                               published: a holder it excludes (a mob without a client) queues nothing.
//   reaction_on_notice(type, handler) handler(datum/notice/N): every occurrence, in publish order, never coalesced.
//   before_op(key|type, handler) handler(ctx): synchronous before commit; a non-null return vetoes (a reason).
//   after_op(key|type, handler)  handler(ctx): synchronous after commit; the return is ignored.
//   on_cross(read, bands, handler, urgent) handler(band, previous_band): when the read moves to another band
//                               (band 0 is below the first threshold). urgent: a kernel_urgent() work item (the
//                               kernel's U phase, deduped per holder, carrying the latest band); else at the drain.
//   work_every(interval, handler, ...) declared work: a /datum/work_item/reaction on the kernel (work.dm). The handler runs on
//                               each live instance of the declaring type as handler(dt), on each member of `members`
//                               (a capability) as handler(dt), or, when the declaring type is a /datum/system, on the
//                               system as handler(dt) / handler(member, dt). `when` (a var name or a proc) gates it.
//
// on_cross and on_notice register a work item too, so metrics() accounts their cost per reaction (work.dm).

/// One declared reaction. Built by the constructors below, shared per type, never written after.
/datum/reaction
	var/kind as num|null
	/// before/after_op: the op key (text) or capability type; on_notice: the notice type; on_cross: the read.
	var/key //: path|text|null
	/// on_change: the vars (text) it reads; native() specs are flattened to their keys.
	var/list/reads //: list(list(text|path)|text)
	/// PROC_REF on the holder, or a /proc path.
	var/handler //: text|/proc|null
	/// TRUE when `handler` is a /proc path (decided once, in rx_make()); such a handler is called with the holder first.
	var/global_handler = FALSE as num //: bool
	/// A capability's own reaction (cap_rx()): the handler is a proc of this capability, called as handler(holder, ...).
	var/datum/capability/cap
	/// on_cross: ascending thresholds.
	var/list/bands //: list(num)
	var/urgent = FALSE as num
	/// work_every(): a capability type; the work runs once per member.
	var/members //: path|null
	/// work_every() / reaction_on_change(): a var of the holder that must be truthy (`when =`). A var gate of reaction_on_change() is
	/// an implicit read, and its rising edge delivers one catch-up call.
	var/when as text|null
	/// work_every() / reaction_on_change(): a proc of the holder that must answer TRUE (`when_proc =`, the constructor's proc-ref slot).
	var/when_proc as text|null
	var/interval as num|null
	var/phase as num|null
	/// work_every(): the reaction key or name it must follow in its phase.
	var/after_of //: num|text|null
	var/budget as num|null
	/// work_every(): the LANE_* whose share pays for it (null: LANE_SIMULATION).
	var/lane as num|null
	/// on_change(): deciseconds; deliveries to one holder are at least this far apart (0: every drain).
	var/at_most = 0 as num
	/// The shared work item this reaction registered (every / urgent on_cross / on_notice, from a type table), or null.
	var/datum/work_item/reaction/work
	/// work_every(): the type whose reactions() declared it (the work item is keyed by it and the handler), or null.
	var/declared_by //: path|null
	/// Identity for observe()/unobserve() matching.
	var/sig as text|null
	/// True for a read folded in from derived() / generated_reads(): it feeds READERS, nothing runs.
	var/implicit = FALSE as num

/**
 * Makes R a reaction of capability C: its handler is a PROC_REF on C, called as handler(holder, ...args) (the holder
 * first, then what the reaction's contract passes). A capability's reactions() uses it so its handlers live on the
 * capability, not as procs on every holder type: `. += cap_rx(src, after_op(CAP_EMAG, PROC_REF(committed)))`.
 */
/proc/cap_rx(datum/capability/C, datum/reaction/R) as /datum/reaction
	R.cap = C
	R.sig = "[R.sig]|cap:[C.type]:[C.key]"
	return R

/// Calls reaction R's handler on holder E with the contract's args: on the capability for a cap_rx() reaction.
/// R.handler is rx_make()'s proc-ref slot (a PROC_REF() or GLOBAL_PROC_REF() literal, the proc_slots lint). Every contract but
/// on_cross() passes one argument (keys, ctx, notice); on_cross() passes two (rx_call_reaction_band()).
PROC_SUMMARY(/proc/rx_call_reaction) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/rx_call_reaction(datum/E, datum/reaction/R, a) /*returns: msg|num|/datum/msg|null*/
	if(R.cap)
		return PLANNED_CALL(R.cap, R.handler)(E, a)
	if(R.global_handler)
		return PLANNED_CALL_GLOBAL(R.handler)(E, a) // a global handler gets the holder first, like every other handler form
	return PLANNED_CALL(E, R.handler)(a)

/// rx_call_reaction() for on_cross(): handler(band, previous_band).
PROC_SUMMARY(/proc/rx_call_reaction_band) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/rx_call_reaction_band(datum/E, datum/reaction/R, band as num, previous as num) /*returns: msg|num|/datum/msg|null*/
	if(R.cap)
		return PLANNED_CALL(R.cap, R.handler)(E, band, previous)
	if(R.global_handler)
		return PLANNED_CALL_GLOBAL(R.handler)(E, band, previous)
	return PLANNED_CALL(E, R.handler)(band, previous)

/proc/rx_reads_of(reads /*: text|/datum/native_read|list(text|/datum/native_read) */) as /list /*returns: list(text)*/
	var/list/out /*: list(text) */ = list()
	if(!islist(reads))
		reads = list(reads)
	for(var/read in reads)
		if(istype(read, /datum/native_read))
			var/datum/native_read/N = read
			out |= N.keys
		else if(read)
			out |= "[read]"
	return out

/proc/rx_make(kind as num, key /*: path|text */, list/reads /*: list(text|/datum/native_read) */, handler /*: /proc|text */, when_proc = null as text) as /datum/reaction
	PROC_SLOT(handler)
	PROC_SLOT(when_proc)
	var/datum/reaction/R = new
	R.when_proc = when_proc
	R.kind = kind
	R.key = key
	R.reads = reads
	R.handler = handler
	R.global_handler = deferred_proc_is_global(handler)
	R.sig = "[kind]|[key]|[reads ? jointext(reads, ",") : ""]|[handler]"
	return R

/// Before the operation commits: handler(ctx) may return a reason to veto it. `key_or_type` is an op key
/// (text) or a capability type (every op of that capability).
/proc/before_op(key_or_type as text, handler /*: /proc|text */) as /datum/reaction
	PROC_SLOT(handler)
	return rx_make(RXN_BEFORE_OP, key_or_type, null, handler)

/// After the operation committed: handler(ctx).
/proc/after_op(key_or_type as text, handler as text) as /datum/reaction
	PROC_SLOT(handler)
	return rx_make(RXN_AFTER_OP, key_or_type, null, handler)

/// Every occurrence of a /datum/notice of `type` (or a subtype) published by the holder: handler(notice). A system's reactions() form;
/// a type's CAPABILITIES block reacts with on_notice(type, then(...)) (hooks.dm).
/proc/reaction_on_notice(type /*: path */, handler as text) as /datum/reaction
	PROC_SLOT(handler)
	return rx_make(RXN_NOTICE, type, null, handler)

/// One of `reads` (var names, change keys, or native() specs) changed: handler(list/keys), once per drain. `at_most`
/// (deciseconds) coalesces further: after a delivery, changes within that window wait and arrive together, once,
/// when it ends (a HUD refresh needs the latest state, not every step of a walk). `when` (a var name truthy on the
/// holder, or a PROC_REF answering TRUE) is asked when a read is published: a holder it excludes queues nothing and
/// costs one test. A var gate is also an implicit read: when it is published and holds (its rising edge), one delivery
/// carrying the gate's key catches the reaction up on what it skipped; a PROC_REF gate must be covered by the reaction's
/// reads (or generated ones). A static reaction only: observe() delivers every drain whatever its trigger says.
/proc/reaction_on_change(list/reads /*: list(text) */, handler /*: /proc|text */, at_most = 0 as num, when = null as text, when_proc = null as text) as /datum/reaction
	PROC_SLOT(handler)
	PROC_SLOT(when_proc)
	if(when && when_proc)
		declare_report("reaction_on_change([handler]): a var gate (when =) or a proc gate (when_proc =), not both")
		return null
	var/datum/reaction/R = rx_make(RXN_CHANGE, null, rx_reads_of(reads), handler, when_proc)
	if(at_most > 0)
		R.at_most = at_most
		R.sig = "[R.sig]|at_most:[at_most]"
	if(when)
		R.when = when
		R.sig = "[R.sig]|when:[when]"
	if(when_proc)
		R.sig = "[R.sig]|when_proc:[when_proc]"
	return R

/// `read` moved to another band of `bands` (ascending thresholds): handler(band, previous_band).
/proc/on_cross(read /*: text|/datum/native_read|list(text|/datum/native_read) */, list/bands /*: list(num) */, handler as text, urgent = FALSE as num) as /datum/reaction
	PROC_SLOT(handler)
	var/list/reads /*: list(text) */ = rx_reads_of(read)
	var/datum/reaction/R = rx_make(RXN_CROSS, reads[1], reads, handler)
	R.bands = bands
	R.urgent = urgent
	R.sig = "[R.sig]|[jointext(bands, ",")]"
	return R

/// Declared periodic work on the kernel, in a system's reactions(): a /datum/work_item/reaction (work.dm) whose handler (a proc-ref
/// slot) runs as handler(dt) or handler(member, dt) and returns STEP_DONE or STEP_YIELD. `when` names a var that must hold (or a proc
/// that must answer TRUE); `members` (a capability type) runs it once per member; `phase` (KERNEL_PHASE_*), `after` (owner types or
/// item keys) and `lane` order and pay for it; `budget` caps its cost per run. The kernel schedules it. A type's own periodic work is
/// every(interval, then(...)) in its CAPABILITIES block (every.dm): an activation's timer, a different engine.
/proc/work_every(interval as num, handler as text, when as text, members /*: path */, phase as num, after, budget as num, lane as num, when_proc as text) as /datum/reaction
	PROC_SLOT(handler)
	PROC_SLOT(when_proc)
	if(when && when_proc)
		declare_report("work_every([handler]): a var gate (when =) or a proc gate (when_proc =), not both")
		return null
	if(!isnum(interval) && !istext(interval))
		declare_report("work_every(): the interval must be deciseconds, got [isnull(interval) ? "null" : "[interval]"] for [handler]")
		return null
	var/datum/reaction/R = rx_make(RXN_EVERY, null, null, handler, when_proc)
	// The declaring type is the one whose reactions() calls this: a subtype that re-declares a handler replaces the
	// inherited declaration (rx_table_build) and owns its own work item.
	var/callee/from = callee?.caller
	var/from_proc = from ? "[from.proc]" : null
	if(from_proc && copytext(from_proc, -10) == "/reactions")
		R.declared_by = text2type(copytext(from_proc, 1, -9))
	R.interval = interval
	R.when = when
	R.members = members
	R.phase = phase
	R.after_of = after
	R.budget = budget
	R.lane = lane
	R.sig = "[R.sig]|[interval]|[when]|[members]|[phase]|[lane]"
	return R

/// A read of a Rust-owned value: `native("temperature")`. Usable wherever a read is named; the Rust
/// frame delivers CHANGED(entity, key) into publish_change() under the same key.
/datum/native_read
	var/list/keys //: list(text)

/proc/native(...) as /datum/native_read
	var/datum/native_read/N = new
	N.keys = list()
	for(var/key in args)
		LAZYADD(N.keys, "[key]")
	return N

// ---------------------------------------------------------------- the per-type sources

/// What this type reacts to. Call ..() first, then `. += before_op(...)` and so on. Built once per type
/// (type_list): read no instance state.
/datum/proc/reactions() as /list /*returns: list(/datum/reaction)*/
	SHOULD_CALL_PARENT(TRUE)
	return list()

/// The reads the framework generated for this type from its draw / should_run / tgui_data / hidden_verbs /
/// push_to_rust / derive_<x> bodies (code/_generated/reads.dm; never write it by hand). They are implicit:
/// they feed READERS() without making the type's derived() exact.
/datum/proc/generated_reads() as /list /*returns: list(/datum/derived_entry)*/
	SHOULD_CALL_PARENT(TRUE)
	return generated_lookup_output_reads()

// ---------------------------------------------------------------- the composed table

/datum/rx_table
	var/owner_type //: path|null
	/// change key -> list of on_change reactions.
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/by_key = list() //: list(text = list(/datum/reaction))
	/// Every key some reaction, generated read or derived() entry reads.
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/read_keys = list() //: list(text = num)
	/// op key -> reactions; typed (capability) reactions in the *_typed lists.
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/before_keyed = list() //: list(text = list(/datum/reaction))
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/after_keyed = list() //: list(text = list(/datum/reaction))
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/before_typed = list() //: list(/datum/reaction)
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/after_typed = list() //: list(/datum/reaction)
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/notices = list() //: list(/datum/reaction)
	/// notice type -> TRUE/FALSE: does this table want it (cache).
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/notice_cache = list() //: list(path = num)
	/// read -> on_cross reactions.
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/crosses = list() //: list(text = /datum/reaction|list(/datum/reaction))
	// ALLOW(instance_list): singleton or per-registration table, one instance per system; not a per-entity list
	var/list/everys = list() //: list(/datum/reaction)
	/// The membership keys a holder of this type joins at init for its per-instance work_every() work (rx_enrol()).
	var/list/holder_keys //: list(text)
	/// sig -> on_change reaction with at_most (a held delivery finds its reaction when its window ends).
	var/list/at_most_by_sig //: list(text = /datum/reaction)

/// type -> /datum/rx_table, or 0 for a type that reacts to nothing and reads nothing.
GLOBAL_LIST_EMPTY(rx_tables) //: list(path = /datum/rx_table|num)

/// D's composed reaction table, or null when its type has none. Built once per type.
/proc/rx_table_of(datum/D) as /datum/rx_table
	var/datum/rx_table/T = GLOB?.rx_tables?[D.type]
	if(isnull(T))
		T = rx_table_build(D)
	return T

/// Builds and caches D's type table. Null (cached as 0) when the type declares nothing.
PROC_SUMMARY(/proc/rx_table_build) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/rx_table_build(datum/D) as /datum/rx_table
	if(!islist(GLOB?.rx_tables))
		return null // the globals are still being built
	var/list/own = type_list(D, TYPE_PROC_REF(/datum, reactions))
	var/list/generated = type_list(D, TYPE_PROC_REF(/datum, generated_reads))
	var/list/derived = type_list(D, TYPE_PROC_REF(/datum, derived))
	if(!length(own) && !length(generated) && !length(derived))
		GLOB.rx_tables[D.type] = 0
		return null
	var/datum/rx_table/T = new
	T.owner_type = D.type
	// A subtype that re-declares an work_every() handler replaces the inherited declaration: the last one of a handler
	// (the subtype's, reactions() chains parent first) is the table's, so a holder never runs one handler twice.
	var/list/last_every = list()
	for(var/datum/reaction/R in own)
		if(R.kind == RXN_EVERY)
			last_every[R.handler] = R
	for(var/datum/reaction/R in own)
		if(R.kind == RXN_EVERY && last_every[R.handler] != R)
			continue
		rx_table_add(T, R)
	for(var/datum/derived_entry/E in generated + derived)
		if(E.kind == DKIND_REACTION)
			rx_table_add_reaction_reads(T, own, E, D)
		else
			rx_table_add_reads(T, E)
	GLOB.rx_tables[D.type] = T
	return T

/// reaction_reads(handler, ...): each read also runs the type's on_change() reactions with that handler (the same
/// reaction datum, so the reads coalesce with its declared ones: one pend per drain). A handler that is the then() of a published
/// on_change hook of the type's CAPABILITIES block is the hook engine's: its reads join that hook's index (change_generated_reads()).
/proc/rx_table_add_reaction_reads(datum/rx_table/T, list/own /*: list(/datum/reaction) */, datum/derived_entry/E, datum/D) as null
	var/found = FALSE
	for(var/datum/reaction/R in own)
		if(R.kind != RXN_CHANGE || R.handler != E.name)
			continue
		found = TRUE
		for(var/read in E.reads)
			if(!istext(read))
				continue
			LAZYINITLIST(T.by_key[read])
			T.by_key[read] |= R
			T.read_keys[read] = TRUE
	if(!found && !change_handler_declared(D, E.name))
		stack_trace("reaction_reads([E.name]) on [T.owner_type]: no on_change() reaction of the type has that handler")

/proc/rx_table_add_reads(datum/rx_table/T, datum/derived_entry/E) as null
	for(var/read in E.reads)
		if(istext(read))
			T.read_keys[read] = TRUE
		else if(istype(read, /datum/derived_hop))
			var/datum/derived_hop/H = read
			T.read_keys[H.link] = TRUE

/proc/rx_table_add(datum/rx_table/T, datum/reaction/R) as null
	switch(R.kind)
		if(RXN_CHANGE)
			for(var/read in R.reads)
				LAZYINITLIST(T.by_key[read])
				T.by_key[read] += R
				T.read_keys[read] = TRUE
			if(R.when)
				// A var gate is a read: when it turns true the reaction is owed a catch-up delivery (publish_change()).
				LAZYINITLIST(T.by_key[R.when])
				T.by_key[R.when] |= R
				T.read_keys[R.when] = TRUE
			if(R.at_most)
				// Flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
				LAZYSET(T.at_most_by_sig, R.sig, R)
		if(RXN_BEFORE_OP)
			rx_table_add_op(T.before_keyed, T.before_typed, R)
		if(RXN_AFTER_OP)
			rx_table_add_op(T.after_keyed, T.after_typed, R)
		if(RXN_NOTICE)
			// Flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
			LAZYADD(T.notices, R)
			rx_register_work(T, R)
		if(RXN_CROSS)
			for(var/read in R.reads)
				LAZYINITLIST(T.crosses[read])
				T.crosses[read] += R
				T.read_keys[read] = TRUE
			rx_register_work(T, R)
		if(RXN_EVERY)
			// Flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
			T.everys += R
			rx_register_work(T, R)
			if(R.when)
				T.read_keys[R.when] = TRUE

/proc/rx_table_add_op(list/keyed /*: list(text = list(/datum/reaction)) */, list/typed /*: list(/datum/reaction) */, datum/reaction/R) as null
	if(ispath(R.key))
		typed += R
		return
	LAZYINITLIST(keyed[R.key])
	keyed[R.key] += R
