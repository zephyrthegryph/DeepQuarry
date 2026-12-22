/// The kernel (doc/rewrite/kernel.md sec 1.2, 3.1): one host loop step per tick, in fixed phases. The host loop
/// (loop.dm) is the kernel's own: it replaced the MC Loop, and there is no subsystem queue left behind it. What the MC
/// queue used to run is either a host service the kernel fires in phase K or G (tgui transport, dbcore, profiler,
/// garbage) or a system's work items (the input inbox, air, lighting, ticker, ...).
///
///   K  the input inbox, then the host services (tgui transport, dbcore, sqlite, assets, atoms, overlays, profiler), capped and measured
///   S  simulation sync: what Rust needs from DM, pushed right before the native step (never shed)
///   N  native: native_frame(elapsed, budget), the one Rust frame
///   U  urgent requests, from a reserved slice (kernel_urgent())
///   D  deadlines (the scheduler's deadline wheel) and deadline-phase work items
///   P  the borrow pass, then each lane by share: queued wakes, rings, work items
///   R  leftovers, lane order
///   G  garbage (a host service), whatever is left, with a floor per second
///
/// SSbehaviours no longer fires: its work (the scheduler pass, the pipeline audit, the bench counter) is here.
/// The scheduler is the engine; the kernel owns the tick.

/datum/controller/kernel
	name = "Kernel"
	/// world.time of the last kernel_tick() (the failsafe heartbeat), and how many ran.
	var/last_tick = 0 as num
	var/ticks = 0 as num
	/// The live scheduler, or null before SSbehaviours initialized it.
	var/datum/time_scheduler/sched
	/// world.time phase G last got its floor slice (KERNEL_GARBAGE_FLOOR percent of a tick, once a second).
	var/last_g_floor = 0 as num
	/// world.time of the last native frame (deciseconds elapsed feed native_frame()).
	var/last_native = 0 as num

	// ---- work items
	/// Every registered item, in registration order; by owner type; by key.
	var/list/work_all = list() //: list(/datum/work_item)
	var/list/work_by_owner = list() //: list(path = list(/datum/work_item))
	var/list/work_by_key = list() //: list(text = /datum/work_item)
	/// phase -> items in dependency order, rebuilt when the graph changes.
	var/list/phase_items //: list(list(/datum/work_item))
	/// Phase P's items by lane (LANE_* -> items in dependency order), rebuilt with phase_items.
	var/list/phase_lane_items //: list(list(list(/datum/work_item)))
	var/work_dirty = TRUE as num
	/// Phase P items that ran out of their lane's share this tick with work left (a yielded fire(), an open sweep):
	/// phase R gives them what is left of the tick, as the scheduler's leftovers pass does for its rings.
	var/list/p_carry //: list(/datum/work_item)
	/// The earliest world.time any item of a phase list may be due (index: phase, or KERNEL_PHASE_COUNT + lane for phase
	/// P's lane lists), recorded by the last walk of that list: work_run_phase() skips the walk before it. 0: walk.
	/// Reset by rebuild_work_graph() and by any wake (work_due_reset()).
	var/list/phase_due //: list(num)
	/// world/New sets it: the live work (cadence and sequence sweeps) may register now, and kernel() does it once.
	var/registration_open = FALSE as num
	var/live_registered = FALSE as num

	// ---- the test clock (code/tests/driver/kernel_clock.dm; all null/FALSE live)
	/// The injected kernel clock, deciseconds, while a test owns it (kernel_test_begin()); null live.
	var/test_now as num|null
	/// TRUE while a test slot or phase runs: the phase lists below are the test-owned items' (test_enter()).
	var/test_stepping = FALSE as num
	/// A test graph's phase lists, due dates and dirt, and the live graph's while a test step runs (test_enter(), test_leave()).
	var/list/test_items //: list(list(/datum/work_item))
	var/list/test_lane_items //: list(list(list(/datum/work_item)))
	var/list/test_due //: list(num)
	var/test_dirty = TRUE as num
	var/list/live_items //: list(list(/datum/work_item))
	var/list/live_lane_items //: list(list(list(/datum/work_item)))
	var/list/live_due //: list(/datum/work_item = num)
	var/list/live_errors //: list(text)
	var/live_dirty = TRUE as num
	/// The loop's init stage this tick: during boot the carry is off (run_leftover_phase()), so the leftovers of a tick
	/// go to the initializing subsystems sleeping in CHECK_TICK, not to a presentation backlog.
	var/tick_init_stage = INITSTAGE_MAX as num
	/// kernel_latency(), held so the per-item gate is a var read. Taken on first use: the live kernel can be built during
	/// global init, before kernel_latency()'s static is.
	var/datum/kernel_latency/latency_state
	/// Problems the last graph validation found (a missing target, a cycle, an edge into a later phase).
	var/list/work_errors = list() //: list(text)
	/// Capability types some item names in `members`: their holders join the membership store in caps_init().
	var/list/cap_wanted = list() //: list(text = num)
	/// Membership key -> the items that sweep it (so a member leaving can drop its execution token).
	var/list/work_by_members = list() //: list(text = list(/datum/work_item))

	// ---- urgent requests (urgent.dm)
	var/list/urgent_queue = list() //: list(/datum/urgent_request)
	var/urgent_requested = 0 as num
	var/urgent_deduped = 0 as num
	var/urgent_run = 0 as num
	var/urgent_breaches = 0 as num
	var/urgent_lateness_ds = 0 as num
	var/urgent_dropped = 0 as num

	// ---- accounting
	/// Per phase (index = KERNEL_PHASE_*): ms last tick, total ms, and the tick usage the K phase took over its cap.
	var/list/phase_ms_last //: list(num)
	var/list/phase_ms_total //: list(num)
	var/k_over_cap = 0 as num
	var/phase_faults = 0 as num
	var/last_tick_ms = 0 as num
	/// This tick's milliseconds inside the scheduler's own pass pieces (pass_begin/deadlines/borrow/lanes/leftovers/
	/// pass_end), without the native frame and the work items that share phases N..R. It is what SSbehaviours' run_pass
	/// measured before the kernel, so the life benchmark compares like for like (SSbehaviours.bench_ms).
	var/sched_ms_tick = 0 as num
	/// Milliseconds of the whole N..R span since boot (scheduler, native frame and those phases' work items).
	var/pass_ms_total = 0 as num
	/// Caught faults (phases, work items, urgent runs), newest last, bounded. Tests that fault on purpose set expect_errors.
	var/list/fault_log //: list(text)
	var/expect_errors = FALSE as num

/datum/controller/kernel/New()
	..()
	phase_ms_last = new /list(KERNEL_PHASE_COUNT)
	work_due_reset()
	phase_ms_total = new /list(KERNEL_PHASE_COUNT)
	for(var/i in 1 to KERNEL_PHASE_COUNT)
		phase_ms_last[i] = 0
		phase_ms_total[i] = 0
	// Capabilities the generated reaction list runs work per member of: their holders join at init (reactions/work.dm).
	for(var/cap in rx_boot_members())
		cap_wanted[cap] = TRUE

/// The kernel (the `Kernel` global; world/Genesis makes it). Its periodic cadences' sweep items (datums/om/periodic.dm) and the
/// sequences' sweep items (kernel/sequence.dm) register on the first call after world/New opened registration. A kernel a test
/// makes with `new` starts empty.
/proc/kernel() as /datum/controller/kernel
	if(!Kernel)
		Kernel = new /datum/controller/kernel
	if(Kernel.registration_open && !Kernel.live_registered)
		Kernel.live_registered = TRUE
		kernel_register_sequences(Kernel)
		kernel_register_sched_pieces(Kernel)
	return Kernel

// ---------------------------------------------------------------- the tick

/// phase_note() inlined for the tick's own seven phases (one proc call each per tick saved).
#define KERNEL_PHASE_NOTE(phase, started) var/ms_##started = TICK_USAGE_TO_MS(started); phase_ms_last[phase] = ms_##started; phase_ms_total[phase] += ms_##started

/// One kernel tick. `tick_limit` is the absolute tick usage the kernel's phases must stay under (K and U may pass
/// it by their own rules); `init_stage` is the loop's init stage.
/datum/controller/kernel/proc/tick(tick_limit as num, init_stage = INITSTAGE_MAX as num, light = FALSE as num, carry_limit = 0 as num) as null
	var/tick_start = TICK_USAGE
	var/saved_limit = Kernel.current_ticklimit
	// ALLOW(sys_world_time_write): the kernel clock: a per-tick timestamp of the scheduler itself, not a per-entity expiry
	last_tick = world.time
	ticks++
	tick_init_stage = init_stage
	if(!sched)
		rel_set(src, nameof(sched), GLOB.live_scheduler)

	phase_begin()
	// The phase lists, rebuilt here when the graph changed, so the phases read them without a call each.
	if(work_dirty || !phase_items)
		rebuild_work_graph()
	var/list/items_by_phase /*: list(list(/datum/work_item)) */ = phase_items
	// Each phase runs inside its own try (not through a call() wrapper, which cost an arglist copy and a dynamic
	// call per phase per tick): a runtime in one phase is reported by phase_fault() and the tick goes on.
	// The tick begins at depth zero: whatever a runtime leaked in the last one is cleared here, and logged.
	act_backstop_reset()
	// K
	var/k_start = TICK_USAGE
	var/k_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_K])
	// The phase's work items first (the input inbox drains here, ahead of every host service), then the host services.
	if(length(items_by_phase[KERNEL_PHASE_K]))
		try
			work_run_phase(KERNEL_PHASE_K, tick_limit, 0, world.time)
		catch(var/exception/k_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_K, k_e)
	if(TICK_USAGE - k_start > KERNEL_INPUT_CAP)
		k_over_cap++
	km_ledger_leave(k_ledger)
	KERNEL_PHASE_NOTE(KERNEL_PHASE_K, k_start)

	// S: simulation sync. Whatever is pushed to Rust is pushed now, so input resolved in K reaches this frame's native
	// step. It has no scheduler piece and is never shed: the phase's own items, under the tick's limit.
	var/s_start = TICK_USAGE
	var/s_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_S])
	if(length(items_by_phase[KERNEL_PHASE_S]))
		try
			work_run_phase(KERNEL_PHASE_S, tick_limit, 0, world.time)
		catch(var/exception/s_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_S, s_e)
	// The Rust pushes marked since the last frame (a rust_push read changed, a fresh bind): before N, never shed.
	if(length(GLOB.refresh_push_queue))
		try
			var/push_start = TICK_USAGE
			var/push_ledger = km_ledger_enter(KM_CAT_DRAW, "refresh", "refresh_drain_pushes")
			refresh_drain_pushes()
			km_ledger_leave(push_ledger)
			slow_span_since(KM_SPAN_DRAIN, "refresh_drain_pushes", push_start, KERNEL_PHASE_S)
		catch(var/exception/push_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_S, push_e)
	km_ledger_leave(s_ledger)
	KERNEL_PHASE_NOTE(KERNEL_PHASE_S, s_start)

	if(!light && sched && isnull(sched.manual_time) && sched_runs(init_stage))
		var/sb_start = TICK_USAGE
		var/sb_ledger = km_ledger_enter(KM_CAT_SCHED, "scheduler", "pass_begin")
		// The pass bookends are isolated like the phases: a runtime here would end loop() and stop input and timers until the restart.
		try
			sched.pass_begin(tick_limit)
			slow_span_since(KM_SPAN_LOOP, "sched.pass_begin", sb_start, KERNEL_PHASE_N)
			stat_tick_begin()
		catch(var/exception/sb_e)
			var/sb_e_msg = phase_fault(KERNEL_PHASE_N, sb_e, FALSE)
			if(!expect_errors)
				report_caught_exception(sb_e, "kernel: [sb_e_msg]")
		km_ledger_leave(sb_ledger)
		sched_ms_tick = TICK_USAGE_TO_MS(sb_start)
		// N
		var/n_start = TICK_USAGE
		var/n_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_N])
		var/elapsed = last_native ? min(world.time - last_native, KERNEL_NATIVE_MAX_CATCHUP * world.tick_lag) : world.tick_lag
		// ALLOW(sys_world_time_write): the kernel clock: a per-tick timestamp of the scheduler itself, not a per-entity expiry
		last_native = world.time
		try
			// The phase's own systems first (the air system's atmos pass), then the one native frame.
			if(length(items_by_phase[KERNEL_PHASE_N]))
				work_run_phase(KERNEL_PHASE_N, tick_limit, 0, world.time)
			run_native(elapsed, sched.world_budget)
		catch(var/exception/n_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_N, n_e)
		km_ledger_leave(n_ledger)
		KERNEL_PHASE_NOTE(KERNEL_PHASE_N, n_start)
		// U
		var/u_start = TICK_USAGE
		var/u_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_U])
		if(length(urgent_queue))
			try
				run_urgent(min(tick_limit, TICK_USAGE + sched.pass_avail * KERNEL_URGENT_SHARE), world.time)
			catch(var/exception/u_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
				phase_fault(KERNEL_PHASE_U, u_e)
		km_ledger_leave(u_ledger)
		KERNEL_PHASE_NOTE(KERNEL_PHASE_U, u_start)
		// D
		var/d_start = TICK_USAGE
		var/d_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_D])
		try
			run_deadline_phase(tick_limit, world.time)
		catch(var/exception/d_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_D, d_e)
		km_ledger_leave(d_ledger)
		KERNEL_PHASE_NOTE(KERNEL_PHASE_D, d_start)
		// P
		var/p_start = TICK_USAGE
		var/p_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_P])
		try
			run_lane_phase(tick_limit, world.time)
		catch(var/exception/p_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_P, p_e)
		km_ledger_leave(p_ledger)
		KERNEL_PHASE_NOTE(KERNEL_PHASE_P, p_start)
		// R
		var/r_start = TICK_USAGE
		var/r_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_R])
		try
			run_leftover_phase(tick_limit, world.time, carry_limit)
		catch(var/exception/r_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_R, r_e)
		km_ledger_leave(r_ledger)
		KERNEL_PHASE_NOTE(KERNEL_PHASE_R, r_start)
		// The scheduler pass is N through R: phase K's host services (input, verbs, tgui, ...) are not part of it.
		var/se_start = TICK_USAGE
		var/se_ledger = km_ledger_enter(KM_CAT_SCHED, "scheduler", "pass_end")
		try
			sched.pass_end()
		catch(var/exception/se_e)
			var/se_e_msg = phase_fault(KERNEL_PHASE_R, se_e, FALSE)
			if(!expect_errors)
				report_caught_exception(se_e, "kernel: [se_e_msg]")
		km_ledger_leave(se_ledger)
		slow_span_since(KM_SPAN_LOOP, "sched.pass_end", se_start, KERNEL_PHASE_G)
		sched_ms_tick += TICK_USAGE_TO_MS(se_start)
		var/pass_ms = TICK_USAGE_TO_MS(sched.pass_start)
		try
			note_behaviours(pass_ms, sched_ms_tick)
		catch(var/exception/nb_e)
			var/nb_e_msg = phase_fault(KERNEL_PHASE_R, nb_e, FALSE)
			if(!expect_errors)
				report_caught_exception(nb_e, "kernel: [nb_e_msg]")

	// G: whatever is left, with a floor once a second.
	var/g_start = TICK_USAGE
	var/g_ledger = km_ledger_enter(KM_CAT_KERNEL, "kernel loop", GLOB.km_phase_labels[KERNEL_PHASE_G])
	var/g_limit = tick_limit
	// ALLOW(sys_world_time_expiry): the kernel clock: compares the scheduler own timestamps, not an entity expiry
	if(world.time - last_g_floor >= KERNEL_GARBAGE_FLOOR_PERIOD)
		g_limit = max(tick_limit, TICK_USAGE + KERNEL_GARBAGE_FLOOR)
		// ALLOW(sys_world_time_write): the kernel clock: a per-tick timestamp of the scheduler itself, not a per-entity expiry
		last_g_floor = world.time
	if(length(items_by_phase[KERNEL_PHASE_G]))
		try
			work_run_phase(KERNEL_PHASE_G, g_limit, 0, world.time)
		catch(var/exception/g_e) // ALLOW(silent_catch): phase_fault() reports it through report_fault()
			phase_fault(KERNEL_PHASE_G, g_e)
	km_ledger_leave(g_ledger)
	KERNEL_PHASE_NOTE(KERNEL_PHASE_G, g_start)

	last_tick_ms = TICK_USAGE_TO_MS(tick_start)
	Kernel.current_ticklimit = saved_limit

#undef KERNEL_PHASE_NOTE

/// TRUE when the scheduler passes run this tick: SSbehaviours (the scheduler's boot) has initialized for the loop's
/// stage, and the runlevel is one it ran in. The rule SSbehaviours' own MC entry had.
/datum/controller/kernel/proc/sched_runs(init_stage as num) as num
	// ALLOW(system_boundary): the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	if(!SSbehaviours || !SSbehaviours.initialized || SSbehaviours.init_stage > init_stage || !SSbehaviours.can_fire)
		return FALSE
	// ALLOW(system_boundary): the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	return SSbehaviours.periodic_runlevel_ok()

/// Clears the per-tick phase accounting.
/datum/controller/kernel/proc/phase_begin() as null
	for(var/i in 1 to KERNEL_PHASE_COUNT)
		phase_ms_last[i] = 0

/// Records a caught fault, and reports it through report_caught_exception() (the runtime log; a test run counts it) unless
/// errors are expected.
/datum/controller/kernel/proc/report_fault(exception/e, msg as text) as null
	note_fault(msg)
	if(!expect_errors)
		report_caught_exception(e, "kernel: [msg]")

/// Files `msg` in the kernel's fault log (bounded), without reporting it: for a catch that reports the exception itself.
/datum/controller/kernel/proc/note_fault(msg as text) as null
	LAZYADD(fault_log, msg)
	if(length(fault_log) > 200)
		fault_log.Cut(1, 101)

/// A runtime escaped phase `phase`: it is logged and counted, and the tick goes on.
/datum/controller/kernel/proc/phase_fault(phase as num, exception/e, report = TRUE as num) as text
	phase_faults++
	var/msg = "kernel phase [phase_letter(phase)] aborted: [e] ([e.file]:[e.line])"
	if(report)
		report_fault(e, msg)
	else
		note_fault(msg)
	return msg

/// The letter of a KERNEL_PHASE_*.
/proc/phase_letter(phase as num) as text
	var/list/letters /*: list(text) */ = KERNEL_PHASE_LETTERS
	return letters[phase] || "?"

// ---------------------------------------------------------------- phases

/// N: the native frame. native_frame() (native.dm) runs the native system's frame.
/datum/controller/kernel/proc/run_native(elapsed as num, budget as num) as null
	native_frame(elapsed, budget)

/// D: the deadline wheel (the scheduler's sched_deadlines item runs first), then deadline-phase work items in what is left of the
/// deadline share.
/datum/controller/kernel/proc/run_deadline_phase(tick_limit as num, now as num) as null
	drain_point(KERNEL_PHASE_D)
	work_run_phase(KERNEL_PHASE_D, min(tick_limit, sched.pass_start + sched.pass_avail * SCHED_DEADLINE_SHARE + sched.pass_avail * KERNEL_URGENT_SHARE), 0, now)

/// A drain point (the marked stats, the queued notices and on_change hooks) at the start of phase `phase`, timed as a span of the slow-tick trace.
/datum/controller/kernel/proc/drain_point(phase as num) as null
	var/started = TICK_USAGE
	var/drain_ledger = km_ledger_enter(KM_CAT_STAT_DRAIN, "drain point", GLOB.km_phase_labels[phase])
	stat_drain_point()
	km_ledger_leave(drain_ledger)
	slow_span_since(KM_SPAN_DRAIN, "stat_drain_point", started, phase)
	// These phase boundaries run outside work_run_phase. Attribute the
	// enclosing drain once, including hooks and notices, even on short ticks.
	var/used = max(TICK_USAGE - started, 0)
	if(used)
		LAZYSET(perf_tick_breakdown, PERF_REACTIVE_DRAIN, (LAZYACCESS(perf_tick_breakdown, PERF_REACTIVE_DRAIN) || 0) + used)

/// Adds a span of the slow-tick trace for work that began at `started` (a TICK_USAGE) if it took KM_SLOW_SPAN_MIN_MS or more.
/datum/controller/kernel/proc/slow_span_since(kind as num, name as text, started as num, phase = 0 as num) as null
	var/ms = TICK_USAGE_TO_MS(started)
	if(ms >= KM_SLOW_SPAN_MIN_MS)
		km_meter().slow.span(kind, name, ms, phase)

/// P: each lane, in order. A lane's items start with the scheduler's pieces: the borrow pass (lane 1 only), then the lane's
/// share of the pass (sched_lane); that lane's other work items follow.
/datum/controller/kernel/proc/run_lane_phase(tick_limit as num, now as num) as null
	drain_point(KERNEL_PHASE_P)
	var/datum/kernel_latency/latency = latency_state || (latency_state = kernel_latency())
	for(var/lane in 1 to LANE_COUNT)
		// kernel_admit_lane(), asked only while shedding (it admits everything otherwise).
		if(latency.shedding && !latency.admit(kernel_lane_class(lane), "lane [lane]"))
			continue
		var/lane_limit = min(TICK_USAGE + sched.pass_avail * sched.pass_share(lane), tick_limit)
		work_run_phase(KERNEL_PHASE_P, lane_limit, lane, now)

/// R: leftovers. The scheduler's leftovers (its sched_leftovers item runs first), R's own items, then phase P items that ran out of their lane's share with
/// work left (p_carry), in the order they stopped: a backlog (lighting after a power change, a long fire()) drains with
/// whatever the tick has spare instead of one lane share per tick.
/datum/controller/kernel/proc/run_leftover_phase(tick_limit as num, now as num, carry_limit = 0 as num) as null
	drain_point(KERNEL_PHASE_R)
	work_run_phase(KERNEL_PHASE_R, tick_limit, 0, now)
	if(!length(p_carry))
		return
	var/list/carry /*: list(/datum/work_item) */ = p_carry
	p_carry = null
	if(tick_init_stage < INITSTAGE_MAX)
		// Boot: the rest of the tick belongs to the subsystems still initializing (they sleep in CHECK_TICK).
		return
	// The loop alone lends time. Direct ticks, tests and shedding retain
	// their original ceilings. No due date or periodic cadence changes.
	if(carry_limit > tick_limit && !latency_state?.shedding)
		tick_limit = carry_limit
	for(var/datum/work_item/W as anything in carry)
		if(TICK_USAGE >= tick_limit)
			break
		run_item(W, tick_limit, now)

// ---------------------------------------------------------------- SSbehaviours' remaining duties

/// SSbehaviours stopped firing; its profiler and benchmark counters are fed from the kernel's scheduler passes.
/// `pass_ms` is the whole N..R span (native frame and work items included); `sched_ms` only the scheduler's pieces.
/datum/controller/kernel/proc/note_behaviours(pass_ms as num, sched_ms as num) as null
	pass_ms_total += pass_ms
	if(!SSbehaviours)
		return
	// ALLOW(system_boundary): the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	SSbehaviours.bench_ms += sched_ms
	// ALLOW(system_boundary): the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	SSbehaviours.last_done = sched.pass_done
	// ALLOW(system_boundary): the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	SSbehaviours.fire_cost = SSbehaviours.fire_cost ? KERNEL_AVERAGE_FAST(SSbehaviours.fire_cost, pass_ms) : pass_ms
	// ALLOW(system_boundary): the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	SSbehaviours.times_fired++
	// ALLOW(sys_world_time_write, system_boundary): the kernel clock: a per-tick timestamp of the scheduler itself, not a per-entity expiry; the kernel is the scheduler core SSbehaviours delegates to: it reads and updates that subsystem own fire bookkeeping
	SSbehaviours.last_fire = world.time

// ---------------------------------------------------------------- telemetry

/// Telemetry for the profiler and the stat panel: the phases, the queue depths, urgent requests and the busiest
/// work items. Per-reaction cost accounting: every item's own metrics, plus the sum by owner type.
/datum/controller/kernel/proc/metrics() as /list /*returns: alist(text = num|text|list(text = alist(text = num|text)|list(text = num))|alist(text = num))*/
	var/list/phases = list()
	for(var/i in 1 to KERNEL_PHASE_COUNT)
		phases[phase_letter(i)] = alist("ms_last" = phase_ms_last[i], "ms_total" = phase_ms_total[i])
	var/list/by_owner /*: list(text = list(text = num)) */ = list()
	for(var/owner in work_by_owner)
		by_owner["[owner]"] = work_cost_of(owner)
	var/list/items = list()
	for(var/datum/work_item/W as anything in work_all)
		items[W.key] = W.metrics()
	return alist("ticks" = ticks, "last_tick_ms" = last_tick_ms, "phases" = phases, "k_over_cap" = k_over_cap, "phase_faults" = phase_faults, \
		"work_items" = length(work_all), "work_errors" = length(work_errors), "by_owner" = by_owner, "work" = items, \
		"urgent" = alist("requested" = urgent_requested, "deduped" = urgent_deduped, "run" = urgent_run, "breaches" = urgent_breaches, \
			"lateness_ds" = urgent_lateness_ds, "pending" = length(urgent_queue), "dropped" = urgent_dropped))

/// The summed cost of every item `owner_type` registered: alist(items, runs, member_runs, total_ms, faults).
/datum/controller/kernel/proc/work_cost_of(owner_type /*: path */) as /list /*returns: list(text = num)*/
	var/items = 0
	var/runs = 0
	var/member_runs = 0
	var/total_ms = 0
	var/faults = 0
	for(var/datum/work_item/W as anything in work_by_owner[owner_type])
		items++
		runs += W.runs
		member_runs += W.member_runs
		total_ms += W.total_ms
		faults += W.faults
	return alist("items" = items, "runs" = runs, "member_runs" = member_runs, "total_ms" = total_ms, "faults" = faults)
