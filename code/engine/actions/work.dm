// Reactions on the kernel (doc/rewrite/reactions.md "Work"; the kernel side is controllers/kernel/work_item.dm).
//
// An work_every() / urgent on_cross() / reaction_on_notice() declaration becomes a /datum/work_item/reaction, registered with
// kernel_register_work() under the type whose reaction table declared it, when that table is built. One item per
// reaction signature: the tables of a type and of its subtypes each build their own /datum/reaction, and they all
// point at the one item (`reaction.work`).
//
//   work_every()                 a scheduled item: interval, phase, `after` edges, budget and lane are the kernel's. It runs
//                           - per member of `members = <capability>` (handler(dt) on the member, or handler(member, dt)
//                             on the system when the declaring type is a /datum/system),
//                           - once per live instance of the declaring type (instances join the membership store under
//                             "rx:<declaring type>:<handler>" at init, rx_enrol(), and leave when they are destroyed),
//                           - or once, on the system, for a memberless work_every() declared on a /datum/system.
//   on_cross(urgent = TRUE) an urgent item: the crossing is requested with kernel_urgent(holder, item, deadline)
//                           (deduped per holder, run from the kernel's reserved slice, carrying the latest band in the
//                           holder's rx state); the item's perform() calls handler(band, previous_band).
//   on_notice, on_cross     an event item: the declarer still delivers synchronously, in order, and adds the handler's
//                           cost to the item (metrics()); the kernel never schedules it.
//
// The boot pass: tools/ci/derived_reads_lint.py --fix-generated writes rx_boot_types() and rx_boot_members() into
// code/_generated/reads.dm. The kernel reads the members at creation (its holders join at init through
// cap_wanted), and caps_init() enrols an atom only when its type (or one of its capabilities) is listed, so no
// reaction table is built for a type that declares no work_every().

/// The shared work item of a reaction signature.
GLOBAL_LIST_EMPTY(rx_work_by_sig) //: list(text = /datum/work_item/reaction)

/// The reaction work item: it runs a /datum/reaction's handler for the kernel.
/datum/work_item/reaction
	/// The reaction this item runs (the first table's copy; every copy has the same signature).
	var/datum/reaction/reaction
	/// TRUE when the handler runs on the member (a holder); FALSE when it runs on the owner (a /datum/system).
	var/holder_run = FALSE as num
	/// The membership key a holder of the declaring type joins (per-instance work_every()), or null.
	var/enrol_key as text|null

/// Builds the item for `R`, declared by `owner_type` (for an work_every() on a holder, the type whose reactions() declared it).
/datum/work_item/reaction/New(datum/reaction/R, owner_type /*: path */)
	// Flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	reaction = R
	holder_run = !ispath(owner_type, /datum/system)
	system_owned = !holder_run
	var/member_key = R.members
	var/run_every = WORK_EVERY_TICK
	var/run_urgent = FALSE
	var/list/run_after
	switch(R.kind)
		if(RXN_EVERY)
			run_every = R.interval
			if(!isnum(run_every) || run_every < 0)
				CRASH("work_every() on [owner_type]: interval [run_every] is not a number of deciseconds")
			if(R.after_of)
				run_after = islist(R.after_of) ? R.after_of : list(R.after_of)
			if(!member_key && holder_run)
				enrol_key = "rx:[owner_type]:[R.handler]"
				member_key = enrol_key
		if(RXN_CROSS)
			if(R.urgent)
				// Runs only when requested: the cadence pass skips it (runnable() is FALSE without a pending crossing).
				run_urgent = TRUE
				run_every = 10 MINUTES
				holder_run = TRUE
			else
				event = TRUE
		if(RXN_NOTICE)
			event = TRUE
	// A system's work_every() that names no phase runs in the system's own (a host system's K or N).
	var/default_phase = KERNEL_PHASE_P
	if(!holder_run)
		var/datum/system/system_proto /*: path /datum/system */ = owner_type
		default_phase = initial(system_proto.phase)
	..(R.handler, run_every, R.kind == RXN_EVERY ? R.when_proc : null, member_key, R.phase || default_phase, run_after, R.budget || 0, R.lane || LANE_SIMULATION, run_urgent)
	name = "[R.kind == RXN_EVERY ? "every" : (R.kind == RXN_CROSS ? "on_cross" : "on_notice")] [R.handler]"

/datum/work_item/reaction/item_key(owner_type /*: path */)
	if(reaction.kind == RXN_EVERY)
		return ..()
	return "[owner_type]:[reaction.kind == RXN_CROSS ? "cross" : "notice"]:[handler]:[reaction.key]"

/// A holder item has no singleton owner: the item itself stands in (the kernel needs a live datum). A system item
/// runs on the system's singleton.
/datum/work_item/reaction/owner()
	if(holder_run)
		return src
	return ..()

/// An urgent crossing runs when one is pending on the member; an work_every() when its `when` holds: a var name (the
/// member's, or the system's for a system item) that is truthy, or a proc answering TRUE.
/datum/work_item/reaction/runnable(datum/owner, datum/member)
	if(reaction.kind == RXN_CROSS)
		return !!member?.rx?.cross_pending?[reaction.sig]
	if(!reaction.when && !run_when)
		return TRUE
	var/datum/subject = holder_run ? member : owner
	if(!subject)
		return TRUE
	if(reaction.when) // work_every(when =): a var
		return !!subject.get_var_by_name(reaction.when)
	return when_proc_holds(subject, member)

/// work_every(when_proc =), the item's run_when, asked of `subject`. (The planned calls sit in a proc of this type's own: an
/// override has no proc reference the dispatcher list can name.)
/datum/work_item/reaction/proc/when_proc_holds(datum/subject, datum/member) as num
	if(holder_run || !member)
		return !!PLANNED_CALL(subject, run_when)()
	return !!PLANNED_CALL(subject, run_when)(member)

/datum/work_item/reaction/perform(datum/owner, datum/member, dt as num)
	if(reaction.kind == RXN_CROSS)
		return perform_cross(member)
	return call_handler(owner, member, dt)

/// Runs the reaction's handler for one firing.
/datum/work_item/reaction/proc/call_handler(datum/owner, datum/member, dt as num) as num
	// handler is the reaction's: rx_make()'s proc-ref slot (work_every(), on_cross(), reaction_on_notice()). A global handler gets the
	// holder first, as rx_call_reaction() passes it.
	if(reaction.global_handler)
		if(holder_run)
			return PLANNED_CALL_GLOBAL(handler)(member, dt)
		if(members)
			return PLANNED_CALL_GLOBAL(handler)(owner, member, dt)
		return PLANNED_CALL_GLOBAL(handler)(owner, dt)
	if(holder_run)
		return PLANNED_CALL(member, handler)(dt)
	if(members)
		return PLANNED_CALL(owner, handler)(member, dt)
	return PLANNED_CALL(owner, handler)(dt)

/// Delivers the crossing pending on `member`: handler(band, previous_band). A crossing that returned to where it
/// started (its band equals the previous one) delivers nothing.
/datum/work_item/reaction/proc/perform_cross(datum/member) as num
	var/datum/rx_state/S = member?.rx
	var/list/pending /*: list(/datum|num|path|text) */ = S?.cross_pending?[reaction.sig]
	if(!pending)
		return STEP_DONE
	if(S.cross_pending)
		S.cross_pending -= reaction.sig
	if(!length(S.cross_pending))
		S.cross_pending = null
	if(pending[1] != pending[2])
		rx_call_reaction_band(member, reaction, pending[1], pending[2])
	return STEP_DONE

/// A crossing is a discrete event, not an interval of time: it carries no execution token (last_at) and always
/// reports a positive dt to the urgent runner.
/datum/work_item/reaction/take_dt(datum/member, now as num)
	if(reaction.kind == RXN_CROSS)
		return world.tick_lag
	return ..()

/datum/work_item/reaction/token_current(datum/member, now as num)
	if(reaction.kind == RXN_CROSS)
		return FALSE
	return ..()

// ---------------------------------------------------------------- registration

/// Registers the work item of `R` for the table `T` (a type's composed reactions) and links the reaction to it. The
/// first table to declare a signature registers the item under its owner type; the rest share it.
/proc/rx_register_work(datum/rx_table/T, datum/reaction/R) as /datum/work_item/reaction
	// An work_every() is keyed by (owner type, handler): the declaring type for a holder (a subtype that does not
	// re-declare it shares the item, one that does owns another), the system's own type for a system. The other kinds
	// are one item per signature.
	var/owner = T.owner_type
	var/work_sig = R.sig
	if(R.kind == RXN_EVERY)
		if(R.declared_by && !ispath(T.owner_type, /datum/system))
			owner = R.declared_by
		work_sig = "[owner]|[R.handler]"
	var/datum/work_item/reaction/W = GLOB.rx_work_by_sig[work_sig]
	if(!W)
		W = new(R, owner)
		GLOB.rx_work_by_sig[work_sig] = W
		kernel_register_work(owner, W)
	// ALLOW(ownership): flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	R.work = W
	if(W.enrol_key)
		LAZYOR(T.holder_keys, W.enrol_key)
	return W

/// `D` (a holder that declares per-instance work_every()) joins the membership key of each such reaction, held by
/// RX_ENROL_SOURCE. It leaves them when it is destroyed (member_teardown). Builds D's reaction table.
/proc/rx_enrol(datum/D) as null
	var/datum/rx_table/T = rx_table_of(D)
	if(!T)
		return
	for(var/key in T.holder_keys)
		join(key, D, RX_ENROL_SOURCE)

// ---------------------------------------------------------------- the boot list

/// type -> RXB_* kinds its reactions() declare: the generated list plus rx_boot_register() additions.
/proc/rx_boot_flags() as /list /*returns: list(path = num)*/
	// ALLOW(sys_static_getter): a memoized per-type table built once on first call
	var/static/list/flags
	if(!flags)
		flags = rx_boot_types().Copy()
	return flags

/// type -> whether an instance of that type is enrolled at init: rx_type_enrols()'s per-type memo, cleared by rx_boot_register(). A real global made by the
/// first call, not a GLOB list: datums are made (and ask) while the globals are still being made, and before the GLOB list existed every one of them
/// walked the boot list again (3 667 walks at a test-world boot, 2 835 of them repeats).
GLOBAL_REAL_VAR(list/rx_enrol_cache) //: list(path = num)

/// Adds `type` to the boot list (a type whose reactions() the generator did not see, e.g. a test fixture).
/proc/rx_boot_register(type /*: path */, kinds = RXB_EVERY) as null
	var/list/flags = rx_boot_flags()
	flags[type] = (flags[type] || 0) | kinds
	rx_enrol_cache?.Cut()

/// TRUE when `D` declares per-instance work_every() work, by its type or (an atom) by one of its capabilities. Worked out once per type: the type's
/// ancestors are looked up in the boot list (a few list reads), where every listed row used to be tested with ispath() (56 rows, 13 k types).
/proc/rx_type_enrols(datum/D) as num
	var/cached = rx_enrol_cache?[D.type]
	if(!isnull(cached))
		return cached
	cached = FALSE
	rx_enrol_walk_count(D)
	var/list/flags = rx_boot_flags()
	for(var/at = D.type; at; at = type_parent_of(at))
		if(flags[at] & RXB_EVERY)
			cached = TRUE
			break
	if(!cached && isatom(D) && rx_boot_lists_capability(flags))
		for(var/datum/capability/C as anything in caps_of(D))
			for(var/at = C.type; at; at = type_parent_of(at))
				if(flags[at] & RXB_EVERY)
					cached = TRUE
					break
			if(cached)
				break
	if(!rx_enrol_cache)
		rx_enrol_cache = list()
	rx_enrol_cache[D.type] = cached
	return cached

/// Whether the boot list names any capability with work_every() work (an atom's capabilities need asking only then).
/proc/rx_boot_lists_capability(list/flags) as num
	for(var/listed in flags)
		if((flags[listed] & RXB_EVERY) && ispath(listed, /datum/capability))
			return TRUE
	return FALSE

/// The rx_type_enrols() walks (cache misses): reason -> walks, and the types walked more than once (a memo that does not hold). Logged by
/// rx_enrol_census_report() at the end of the map load.
GLOBAL_REAL_VAR(list/rx_enrol_walks) //: list(text = num)
GLOBAL_REAL_VAR(list/rx_enrol_walk_types) //: list(path = num)

/proc/rx_enrol_walk_count(datum/D) as null
	var/reason = isatom(D) ? "first of its type (atom)" : "first of its type (datum)"
	if(!rx_enrol_walks)
		rx_enrol_walks = list()
		rx_enrol_walk_types = list()
	rx_enrol_walks[reason] += 1
	rx_enrol_walk_types[D.type] += 1

/proc/rx_enrol_census_report(label as text) as null
	var/repeats = 0
	var/list/top /*: list(text) */ = list()
	for(var/type in rx_enrol_walk_types)
		var/n = rx_enrol_walk_types[type]
		if(n > 1)
			repeats += n - 1
			if(length(top) < 8)
				top += "[type]=[n]"
	var/list/parts /*: list(text) */ = list()
	for(var/reason in rx_enrol_walks)
		parts += "[reason]=[rx_enrol_walks[reason]]"
	log_world("RX ENROL census ([label]): [jointext(parts, ", ")]; [length(rx_enrol_walk_types)] types walked, [repeats] repeat walks (first: [jointext(top, ", ")])")

/// Joins every already-initialized holder of capability `key` to its membership key (a work item began to sweep
/// `key` after holders existed). Returns how many joined. Holders that initialize later join in caps_init().
/proc/kernel_backfill_members(key /*: path */) as num
	. = 0
	if(!ispath(key, /datum/capability))
		return
	for(var/atom/A in world)
		if(!A.reaction_holder_initialized())
			continue
		for(var/datum/capability/C as anything in caps_all(A))
			if(C.type == key && join(key, A, C))
				.++

// ---------------------------------------------------------------- urgent crossings

/// Asks the kernel to deliver `E`'s crossing of the urgent reaction `R`. The holder's rx state carries the band (the
/// latest band, the first previous one); kernel_urgent() dedups the request. Returns FALSE when the kernel refused
/// (the item is parked): the caller delivers it at once.
/proc/rx_request_cross(datum/E, datum/reaction/R, band as num, previous) as num
	var/datum/rx_state/S = rx_of(E)
	var/list/pending /*: list(/datum|num|path|text) */ = S.cross_pending?[R.sig]
	if(pending)
		pending[1] = band
	else
		LAZYSET(S.cross_pending, R.sig, list(band, previous))
	if(!kernel_urgent(E, R.work, urgent_deadline(RX_URGENT_DEADLINE)))
		if(S.cross_pending)
			S.cross_pending -= R.sig
		if(!length(S.cross_pending))
			S.cross_pending = null
		return FALSE
	return TRUE

/// The lifecycle adapter answers whether a holder can join a newly requested sweep.
/datum/proc/reaction_holder_initialized() as num
	return TRUE
