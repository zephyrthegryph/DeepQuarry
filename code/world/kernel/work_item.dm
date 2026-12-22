/// Work items: the kernel's one unit of scheduled work (doc/rewrite/kernel.md sec 1.2, "The unit of work").
///
/// A work item is "call `handler` on the owner every `interval`, while `run_when` holds, for each member of
/// `members`". The `work_every()` / `on_cross()` / `reaction_on_notice()` reaction constructors (owner: the state/change
/// framework) produce these and hand them to kernel_register_work(); the kernel owns everything after that:
/// phase, ordering, budget, lane, clock, urgent requests, cost accounting and fault isolation.
///
/// Field names follow work_every(interval, handler, when_proc=, members=, phase=, after=, budget=): the constructor argument
/// is the proc-ref slot `when_proc` and the field is `run_when` (a work_every() var gate is its reaction's `when`, work.dm).
///
/// Handler convention (procs on the owner, named with PROC_REF):
///   no members:  handler(dt)            dt in deciseconds since the item's last run (on its clock)
///   members:     handler(member, dt)    once per member, dt since that member's last run
/// A handler returns STEP_DONE (or nothing), STEP_YIELD (resume next tick, from the same member) or
/// STEP_PARK / PROCESS_KILL (leave the schedule until wake_work()).

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/work_item)
/datum/work_item
	/// Display name for the profiler; defaults to the handler.
	var/name as text|null
	/// "[owner_type]:[handler]", set by kernel_register_work(). `after` may name it.
	var/key as text|null
	/// The tick ledger category the item's runs are charged to (measure/ledger.dm), set when it is registered.
	/// The tick ledger category a run is charged to is assigned from a table lookup at registration (kernel/measure/ledger.dm).
	var/ledger_cat = KM_CAT_SYSTEM as num //: int
	/// The datum type whose handler this is: a /datum/system type (its singleton is the owner), or any type with a
	/// global singleton the caller resolves through `owner_resolver`.
	var/owner_type //: path|null
	/// Deciseconds between runs (WORK_EVERY_TICK: every tick). Re-armed from the end of the run.
	var/interval = WORK_EVERY_TICK as num
	/// What the item runs: the proc (PROC_REF) its type's perform() calls (a reaction's handler, a test fixture's), or the name of the work its
	/// type does itself (a sequence's "run_member", a scheduler piece). The item's key and profiler name.
	var/handler //: text|/proc|null
	/// Optional proc on the owner (New()'s proc-ref slot `when_proc`): the item runs only while it returns TRUE. A FALSE answer costs one call.
	var/run_when //: /proc|text|null
	/// A capability or system type: the item runs once per member (membership.dm), not once. Null: runs once.
	var/members //: path|null
	/// KERNEL_PHASE_* the item runs in. U is reserved for urgent requests.
	var/phase = KERNEL_PHASE_P as num
	/// What runs before this item in its phase: owner types (every item of that owner) or item keys. A target in an
	/// earlier phase is satisfied already; a target in a later phase is a validation error.
	var/list/after //: list(text)
	/// Percent of a tick one run may take before it yields (0: the phase's own limit).
	var/budget = 0 as num
	/// LANE_* whose share pays for the item in phase P, and whose latency class governs shedding.
	var/lane = LANE_SIMULATION as num
	/// TRUE when kernel_urgent() may pull one member's run forward.
	var/urgent = FALSE as num
	/// TRUE for an item that runs ahead of the rest of its phase (or lane) list: the scheduler's pieces (sched_items.dm).
	var/first = FALSE as num
	/// TRUE for an item that belongs to the live graph and to a test's alike (the scheduler's pieces: a test slot runs them on its own scheduler).
	var/shared_graph = FALSE as num
	/// TRUE when the item's owner is a /datum/system: each memberless run is reported to it (note_run()).
	var/system_owned = FALSE as num
	/// TRUE for an item its declarer runs itself (an on_notice handler, a non-urgent crossing): it is registered for
	/// cost accounting (metrics(), account()) and never enters a phase list.
	var/event = FALSE as num
	/// TRUE for an item registered while a test owned the kernel clock (kernel_test_begin()): the live loop never runs it
	/// and a test's injected clock runs only these, so a fixture's every() and the live kernel never meet.
	var/test_owned = FALSE as num
	/// The clock dt is measured on: CLOCK_WORLD, or CLOCK_BIO on the member (a stasis pause
	/// pauses it). Each clock is a source: the kernel only asks it how much time has passed.
	var/clock = CLOCK_WORLD as num
	/// Declared reads (a list of field/channel names): what makes runnable() worth re-asking. Informational for
	/// direct items; the stage adapter fills it from the stage.
	var/list/reads //: list(list(text)|text)

	// ---- runtime state (kernel-owned)
	/// world.time the item is next due.
	var/next_run = 0 as num
	/// A rest asked for by system/postpone() (from inside the run, say): after the run the item is due no earlier than this. 0: none.
	var/postponed_to = 0 as num
	/// Member cursor of a sweep that yielded (or, for a spread item, of the sweep in progress); 0 when no sweep is open.
	var/cursor = 0 as num
	/// TRUE: a member sweep is spread across the interval (each member keeps its phase: the sweep takes the share of
	/// members that is due each pass, not all of them at once), so a large member set never lands in one tick.
	var/spread = FALSE as num
	/// A spread sweep: when it began (world.time; 0 while none is open).
	var/sweep_began = 0 as num
	/// TRUE when a memberless step returned STEP_YIELD: it resumes next pass ahead of its interval.
	var/yielded = FALSE as num
	/// TRUE while the item is off the schedule: idle (its step returned STEP_PARK or PROCESS_KILL) or fault-parked.
	var/parked = FALSE as num
	/// TRUE when the item was parked for KERNEL_FAULT_PARK runtimes in a row: wake() does not revive it; the walk revives it
	/// (fault_revive()) once `next_run` (the end of its rest) has passed, and reset_fault() revives it at once.
	var/fault_parked = FALSE as num
	/// Fault parks in a row (a revived item that faults again parks for twice as long). Cleared by a clean run.
	var/fault_parks = 0 as num
	/// The member's handle (handle_of) -> its runtimes in a row (only members that faulted are listed).
	var/alist/member_faults //: alist(num|text = num)
	/// The member's handle -> the time its quarantine ends: a member that faulted KERNEL_MEMBER_QUARANTINE runs in a row is skipped until then.
	var/alist/member_quarantine //: alist(num|text = num)
	/// Members quarantined over the item's life (telemetry).
	var/quarantines = 0 as num
	/// Wakes refused while fault-parked (the first is logged).
	var/refused_wakes = 0 as num
	var/runs = 0 as num
	/// Runs where run_when answered FALSE.
	var/skips = 0 as num
	var/faults = 0 as num
	var/consecutive_faults = 0 as num
	/// Milliseconds spent in the handler since boot, and an EMA of one run (a full sweep counts once).
	var/total_ms = 0 as num
	var/cost = 0 as num
	var/current_ms = 0 as num
	/// Member handler calls since boot.
	var/member_runs = 0 as num
	/// member (or owner for a memberless item) -> world.time of its last run: the execution token. A cadence pass
	/// and an urgent run share it, so an elapsed stretch of time is applied once, never twice.
	var/list/last_at //: list(/datum = num)
	/// Pending urgent requests: the member's slot ("owner" for a memberless item) -> /datum/urgent_request. Dedup lives here.
	var/alist/urgent_pending //: alist(num|text = /datum/urgent_request)
	/// The membership store's list for `members` (members_of(members), kept: the store never replaces a key's list),
	/// so the engine can see an empty sweep without a call. Null for a memberless item.
	var/list/member_list //: list(/datum)
	/// owner()'s system singleton, kept (re-resolved if it is ever deleted).
	var/datum/owner_cache

CAPABILITIES(/datum/work_item)
	ref_one(nameof(owner_cache))

/datum/work_item/New(handler /*: /proc|text */, interval = WORK_EVERY_TICK as num, when_proc /*: /proc|text */ = null, members /*: path */ = null, phase = KERNEL_PHASE_P as num, list/after /*: list(text) */ = null, budget = 0 as num, lane = LANE_SIMULATION as num, urgent = FALSE as num, clock = CLOCK_WORLD as num)
	PROC_SLOT(when_proc)
	..()
	src.handler = handler
	src.interval = interval
	src.run_when = when_proc
	src.members = members
	src.phase = phase
	src.after = after
	src.budget = budget
	src.lane = lane
	src.urgent = urgent
	src.clock = clock

/// The key the item is filed under: "[owner_type]:[handler]". Adapters and reactions override it.
/datum/work_item/proc/item_key(owner_type /*: path */) as text
	return "[owner_type]:[handler]"

/// Adds one run's cost to the item (an event item, whose declarer runs the handler itself).
/datum/work_item/proc/account(ms as num, faulted = FALSE as num) as null
	runs++
	total_ms += ms
	cost = cost ? KERNEL_AVERAGE_FAST(cost, ms) : ms
	if(faulted)
		faults++

/// `member` left the item's membership key: its execution token goes with it (a token holds a reference).
/datum/work_item/proc/forget(datum/member) as null
	last_at?.Remove(member)
	if(member_faults || member_quarantine)
		var/handle = handle_of(member)
		if(handle)
			member_faults_drop(handle)
			member_quarantine_drop(handle)

/// Ends the fault streak filed under member handle `handle`.
/datum/work_item/proc/member_faults_drop(handle as num|text) as null
	if(!member_faults)
		return
	if(member_faults)
		member_faults -= handle
	if(!length(member_faults))
		member_faults = null

/// Ends the quarantine filed under member handle `handle`.
/datum/work_item/proc/member_quarantine_drop(handle as num|text) as null
	if(!member_quarantine)
		return
	if(member_quarantine)
		member_quarantine -= handle
	if(!length(member_quarantine))
		member_quarantine = null

/// TRUE while `member` sits out a quarantine at `now`. A member whose rest is over is let back in (logged).
/datum/work_item/proc/member_held(datum/member, now as num) as num
	var/handle = handle_of(member)
	var/until = ALAZYACCESS(member_quarantine, handle)
	if(isnull(until))
		return FALSE
	if(now < until)
		return TRUE
	// Its streak stays: one more fault quarantines it again, for twice as long; a clean run ends it (member_clean()).
	member_quarantine_drop(handle)
	log_world("Kernel: work item [key] lets quarantined member [member] ([member.type]) back in after its rest.")
	return FALSE

/// Counts a runtime against `member`: logged with the item and member; KERNEL_MEMBER_QUARANTINE in a row quarantine it
/// (it is skipped until the rest ends; the rest of the sweep runs). Returns the fault line, for the caller's report.
/datum/work_item/proc/member_fault(datum/controller/kernel/K, datum/member, exception/e, now as num) as text
	faults++
	var/handle = handle_of(member)
	// Rows of members that are gone (deleted without leaving) are dropped here, on the fault path, so the tables never grow.
	var/list/gone
	for(var/old in member_faults)
		if(old != handle && !handle_get(old))
			LAZYADD(gone, old)
	for(var/old in gone)
		member_faults_drop(old)
		member_quarantine_drop(old)
	var/streak = (ALAZYACCESS(member_faults, handle) || 0) + 1
	if(handle)
		ALAZYSET(member_faults, handle, streak)
	. = "work item [key] member [member] ([member?.type]) runtime ([streak] in a row): [e] ([e?.file]:[e?.line])"
	K.note_fault(.)
	if(streak < KERNEL_MEMBER_QUARANTINE)
		return
	quarantines++
	var/rest = KERNEL_FAULT_REST(streak - KERNEL_MEMBER_QUARANTINE + 1)
	if(handle)
		ALAZYSET(member_quarantine, handle, now + rest)
	var/msg = "Kernel: work item [key] quarantined member [member] ([member?.type]) for [rest / 10] s after [streak] runtimes in a row; the rest of the sweep runs."
	log_world(msg)
	message_admins(msg)

/// A member's step ran clean: its fault streak (if any) ends.
/datum/work_item/proc/member_clean(datum/member) as null
	member_faults_drop(handle_of(member))

/// The datum whose handler runs: the singleton of `owner_type`. Overridden by adapters.
/datum/work_item/proc/owner() as /datum
	if(owner_cache && !QDELETED(owner_cache))
		return owner_cache
	rel_set(src, nameof(owner_cache), system(owner_type))
	return owner_cache

/// The latency class of this item's lane.
/datum/work_item/proc/latency_class() as num
	return kernel_lane_class(lane)

/// Whether the item may run at all this pass (a whole-item gate, asked before any member: run levels, say).
/datum/work_item/proc/admitted_now() as num
	return TRUE

/// Whether the item (or one member) should run now. The default asks `run_when` on the owner.
/datum/work_item/proc/runnable(datum/owner, datum/member) as num
	if(!run_when)
		return TRUE
	if(member)
		return !!PLANNED_CALL(owner, run_when)(member) // New()'s proc-ref slot `when_proc`
	return !!PLANNED_CALL(owner, run_when)()

/// Does the work for one invocation (`member` null for a memberless item). Returns the step protocol. Every item type does its own work: a
/// reaction calls its handler (work.dm), a sequence runs its frames, a stage its pipeline, a scheduler piece its pass (sweep()); nothing is
/// called by name here.
/datum/work_item/proc/perform(datum/owner, datum/member, dt as num) as num
	return STEP_DONE

/// Deciseconds since this item last ran for `member` (or on its own), on the item's clock, and stamps now as
/// the last run. Returns 0 when it already ran at this instant (a urgent run and the cadence in one tick):
/// nothing to apply twice.
/datum/work_item/proc/take_dt(datum/member, now as num) as num
	var/token = member || src
	now = work_clock_now(clock, member, now)
	var/prev = last_at?[token]
	if(isnull(prev))
		prev = now - max(interval, world.tick_lag)
	LAZYSET(last_at, token, now)
	return max(now - prev, 0)

/// TRUE when this member already ran at the current instant on its clock (its execution token is current).
/datum/work_item/proc/token_current(datum/member, now as num) as num
	var/prev = last_at?[member || src]
	return !isnull(prev) && prev >= work_clock_now(clock, member, now)

/// One run of the item on kernel `K`: a member sweep (spread or whole) or one call. Returns TRUE when done. An item
/// type with its own member loop (a sequence: kernel/sequence.dm) overrides it; the protocol is run_item_spread()'s.
/datum/work_item/proc/sweep(datum/controller/kernel/K, datum/owner, limit_abs as num, now as num) as num
	if(members)
		return spread ? K.run_item_spread(src, owner, limit_abs, now) : K.run_item_members(src, owner, limit_abs, now)
	return K.run_item_once(src, owner, now)

/// Puts an idle-parked item back on the schedule. A fault-parked item stays parked (logged): only reset_fault() revives it.
/// Returns TRUE when the item is on the schedule afterwards.
/datum/work_item/proc/wake() as num
	if(fault_parked)
		refused_wakes++
		if(refused_wakes == 1) // once per fault park: a dispatch item may be woken many times a tick
			log_world("Kernel: wake of work item [key] refused: it is fault-parked after [consecutive_faults] faults in a row (revived at [next_run], or by reset_fault()).")
		return FALSE
	parked = FALSE
	consecutive_faults = 0
	next_run = 0
	kernel().work_due_reset() // its list may be resting on an earlier walk's due date
	return TRUE

/// The fault park's rest is over (the walk saw `next_run` pass): the item runs again, logged. One more fault parks it
/// again, for twice as long (fault_parks).
/datum/work_item/proc/fault_revive(now as num) as num
	var/msg = "Kernel: work item [key] revived after a fault park ([fault_parks] in a row, [faults] faults in all)."
	log_world(msg)
	message_admins(msg)
	fault_parked = FALSE
	refused_wakes = 0
	parked = FALSE
	consecutive_faults = KERNEL_FAULT_PARK - 1
	next_run = now
	return TRUE

/// The explicit admin/reset path: clears a fault park and puts the item back on the schedule. `by` names who reset it, for the log.
/datum/work_item/proc/reset_fault(by as text) as num
	var/was_faulted = fault_parked
	fault_parked = FALSE
	fault_parks = 0
	refused_wakes = 0
	if(was_faulted)
		var/msg = "Kernel: work item [key] fault park reset[by ? " by [by]" : ""] after [consecutive_faults] faults in a row."
		log_world(msg)
		message_admins(msg)
	return wake()

/// Telemetry for the profiler (Kernel.metrics()).
/datum/work_item/proc/metrics() as /list /*returns: alist(text = num|text|list(text = num))*/
	return alist("key" = key, "phase" = phase, "lane" = lane, "interval" = interval, "runs" = runs, "skips" = skips, "faults" = faults, "member_runs" = member_runs, "total_ms" = total_ms, "cost" = cost, "parked" = parked, "fault_parked" = fault_parked, "fault_parks" = fault_parks, "quarantined" = length(member_quarantine), "quarantines" = quarantines)

// ---- clocks are sources

/// Now on `clock`, for `member`. CLOCK_WORLD is world.time; an entity clock is the member's own (clock_now()),
/// which stands still while the member is paused. A member without that clock reads world time.
/proc/work_clock_now(clock as num, datum/member, now as num) as num
	if(clock == CLOCK_WORLD || !member)
		return now
	return clock_now(member, clock) || now

// ---- registration

/// Registers `W` for `owner_type` and returns it. Called by the reaction constructors (work_every() and friends) and by
/// adapters. Registering the same key again replaces the earlier item (a type re-declared through a refinement).
/// A capability type named in `members` is remembered so its holders join the membership store when they
/// initialize (caps_init); register before atoms initialize, or call kernel_backfill_members().
/proc/kernel_register_work(owner_type /*: path */, datum/work_item/W) as /datum/work_item
	var/datum/controller/kernel/K = kernel()
	return K.register_work(owner_type, W)

/// Wakes a parked item.
/proc/kernel_wake_work(key as text) as num
	var/datum/controller/kernel/K = kernel()
	var/datum/work_item/W = K.work_by_key[key]
	W?.wake()
	return !!W

// ---- stages as work items (adapters; the 294 stages are not migrated)

/// The stage vocabulary of the work-item model, on every existing stage: it should run while it is not idle.
/// Stages keep idle()/wake_on/rewake_delay; this is the inverted, declared-reads form the kernel asks.
/datum/work_stage/proc/should_step(datum/E) as num
	SHOULD_NOT_SLEEP(TRUE)
	return !idle(E)

/// The declared reads of a stage: its `reads` fields, plus its wake channels as a mask (`wake_mask`).
/datum/work_stage/proc/declared_reads() as /list /*returns: list(list(text)|text)*/
	return reads ? reads.Copy() : list()

/// A work item that runs one stage (a family root or variant type) on every entity that has it in `members`:
/// runnable() is the stage's own (!idle), and the work is pipeline_stage_run_now(). The stage stays where it is.
/datum/work_item/stage
	/// The stage family type.
	var/stage_type //: path|null

/// Builds the adapter for `stage_type`. `owner_type` is what kernel_register_work() files it under.
/proc/stage_work_item(stage_type /*: path */, members /*: path */ = null, interval = 1 SECONDS as num, phase = KERNEL_PHASE_P as num) as /datum/work_item/stage
	var/datum/work_stage/T = definition_registry().stage_by_type[stage_type]
	if(!T)
		CRASH("stage_work_item: [stage_type] is not a stage")
	var/datum/work_item/stage/W = new(null, interval, null, members, phase)
	W.stage_type = stage_type
	W.name = T.name || "[stage_type]"
	W.reads = T.declared_reads()
	return W

/datum/work_item/stage/owner()
	return src

/datum/work_item/stage/runnable(datum/owner, datum/member)
	var/datum/work_stage/T = definition_registry().stage_by_type[stage_type]
	return T && (!member || T.should_step(member))

/datum/work_item/stage/perform(datum/owner, datum/member, dt as num)
	if(!member)
		return STEP_DONE
	pipeline_stage_run_now(member, stage_type)
	return STEP_DONE
