/// Turfs per batched destroy when a z-level is wiped.
#define WIPE_Z_CHUNK 64
/// Objects a teardown step destroys at once from a turf holding more (wipe_next()): the slice may stop between groups.
#define WIPE_TURF_GROUP 4
/// Percent of a tick one run of a level's teardown job takes (job_cursor() budget), and what it takes in a tick with room
/// (idle_budget: the kernel is not shedding and no player's input waits) when no player is on the level: all the room the jobs' pass has
/// (the run's limit is never past the lane's, run_job()).
#define EXP_TEARDOWN_BUDGET 10
#define EXP_TEARDOWN_IDLE_BUDGET 100
/// A wipe step (one turf) longer than this many ms logs where its time went (log_slow_wipe_step()).
#define EXP_SLOW_STEP_MS 100
/// A level's wipe logs its progress at most once per this much real time (deciseconds), from a slice or from its heartbeat timer.
#define EXP_TEARDOWN_TRACE_DS 50
#define EXP_TEARDOWN_TRACE_DELAY (5 SECONDS)

// On-demand expedition z-level generator + lifecycle controller.
//
// One expedition owns an ordered group of independent pressure volumes.
// Each level has its own utilities. The first owns flight and mission state.
//
// Z-levels are never truly freed in BYOND (world.maxz only grows), so released
// sites are wiped back to bare substrate and their z pushed onto free_z for the
// next generate_site() to reuse.

/datum/expedition_teardown_job
	/// The released site, owned by the job (taken from the service's sites) until the wipe ends.
	var/tmp/datum/expedition_site/site
	var/z_level as num|null
	var/reason //: text|null
	var/yield_count = 0 as num
	/// The job's budget (percent of a tick a run takes), and the one it takes in a tick with room (0: none, a player is on the level).
	var/tick_budget = EXP_TEARDOWN_BUDGET as num
	var/idle_budget = 0 as num
	/// The z's turfs, in wipe order, while the job runs.
	var/tmp/list/turfs //: list(/turf)
	/// The costliest single wipe step: share of a tick, and the turf it cleared.
	var/peak = 0 as num
	var/peak_where as text|null
	/// REALTIMEOFDAY when execute() began.
	var/started_at = 0 as num
	/// The runtime retired the deck in bulk (await_region_retire()): the wipe only reset its substrate.
	var/retired_in_bulk = FALSE as num
	/// The runtime accepted the bulk retirement (region_retire_accepted() ran: the deck's handle slots are freed).
	var/retire_accepted = FALSE as num
	/// The region save of the deck's station the teardown waits for (release_site(save_as =)): nothing is cleared or retired before it answers.
	var/await_save as text|null
	/// Shared children of retired owners. Areas must outlive the turf reset.
	var/list/retired_children //: list(/datum)
	/// Where the wipe's time goes (finish() logs it), as summed shares of a tick (TICK_USAGE): the whole slices, the batched destroy of
	/// a turf's contents, the sweep of what spilled, ChangeTurf(), ChangeArea(), and the tile plan's teardown; the turfs each touched.
	var/cost_slices = 0 as num
	var/cost_batch = 0 as num
	var/cost_sweep = 0 as num
	var/cost_change_turf = 0 as num
	var/cost_change_area = 0 as num
	var/cost_plan = 0 as num
	/// The turf edit batch's flush at each slice's end (turf_move_finish(): starlight and edge masks around the changed turfs, once each), or,
	/// when the level's work is carried, the carried flush's slices at the end.
	var/cost_flush = 0 as num
	/// Nobody is on the level (idle_budget): each slice's starlight and edge masks are carried (turf_move_finish_carry()) and run once over the
	/// whole level after its last turf (turf_move_flush_carried()), not around the one to three turfs a slice changes.
	var/carry_flush = FALSE as num
	/// The carried work: the turfs the slices changed, the edge masks they queued, and the ring turfs the carried flush has lit.
	var/list/carried_changed //: list(/turf = num)
	var/list/carried_edges //: list(/turf/simulated = num)
	var/list/carried_seen //: list(/turf = num)
	/// Slices the carried flush took after the last turf, and the most turfs one slice changed.
	var/carried_flush_slices = 0 as num
	var/slice_turfs_peak = 0 as num
	/// With nobody on the level (carry_flush), the filed draws of its turfs not yet space are dropped at the start and after each slice
	/// (draw_drop_level_turfs()): each is replaced unseen before the wipe ends. The entries dropped and the time it took (a share of a tick).
	var/draws_dropped = 0 as num
	var/cost_draw_drop = 0 as num
	/// The neighbour joins held over each slice (adjacency_hold_begin()) and recomputed at its end: their time (a share of a tick), the
	/// recomputes asked while held and the members recomputed when drained.
	var/cost_adjacency = 0 as num
	var/adjacency_asks = 0 as num
	var/adjacency_runs = 0 as num
	/// Of ChangeTurf's time, the new turf's own creation (`new N`, its Initialize chain), in ms (GLOB.turf_move_new_ms while the batch is open).
	var/new_turf_ms = 0 as num
	/// ChangeTurf()'s time by stage (GLOB.turf_move_stage_ms) when the wipe started: finish() logs what each stage cost over the wipe.
	var/list/turf_stage_before //: list(text = num)
	/// GLOB.lifecycle_postcondition_ms when the wipe started (the destroy postcondition's share, a test build's check).
	var/postcondition_ms_before = 0 as num
	/// GLOB.turf_move_flush_ms when the wipe started: the edit batch flush's starlight and edge parts over the wipe.
	var/list/flush_parts_before //: list(text = num)
	/// GLOB.turf_unbind_ms when the wipe started: the open turfs' unbind by part (fire, air arena, own mixture) over the wipe.
	var/list/unbind_parts_before //: list(text = num)
	/// The longest slice, and the most a slice ran past the limit its job run set (Kernel.current_ticklimit), in shares of a tick.
	var/slice_peak = 0 as num
	var/overrun_peak = 0 as num
	/// Slices that ran with the idle budget's limit (the run took idle_budget).
	var/idle_slices = 0 as num
	var/turfs_skipped = 0 as num
	var/turfs_wiped = 0 as num
	/// Steps that destroyed a group of a crowded turf's objects (WIPE_TURF_GROUP) before the turf's own step.
	var/turf_groups = 0 as num
	var/turfs_changed = 0 as num
	var/areas_changed = 0 as num
	var/slices = 0 as num
	/// The destroy transaction's per-phase time on turf types when the wipe started (turf_destroy_phases()): the finish logs what the
	/// replaced turfs' destroys cost, phase by phase.
	var/list/turf_phase_before //: list(num)
	/// The scheduler's share: the room (percent of a tick) each slice was given, the ticks that ran a slice and the world.time the wipe began.
	var/room_total = 0 as num
	var/slice_ticks = 0 as num
	var/last_slice_time = -1 as num
	var/wipe_began = 0 as num
	/// The tick meter's window over the wipe (km_meter().open_set()): finish() names the systems that took the ticks' time while it ran,
	/// the room the job's slices did not get.
	var/datum/km_stats_set/kernel_window
	/// The tick meter's attribution totals (callbacks, reactions, draws: kernel_attr_totals()) when the wipe started: finish() names the
	/// rows that grew most while it ran.
	var/list/attr_before //: list(text = list(num))
	/// The presentation lane's audit ms (GLOB.presentation_audit_ms: a debug or test build's look-drift and staleness sweep) and draw drain ms
	/// (GLOB.draw_drain_ms) when the wipe started: finish() names how much of appearance_drain they were.
	var/audit_ms_before = 0 as num
	var/draw_ms_before = 0 as num
	/// Progress tracing (trace_progress()): where the wipe is ("turfs", "tile plan", "carried flush", "finishing"), the next turf's index, and
	/// what the last progress line saw (real time, slices, idle slices, turfs changed, and the slice, draw drop, neighbour join and flush costs).
	var/stage = "queued" as text
	var/cursor_at = 0 as num
	var/trace_real = 0 as num
	var/trace_slices = 0 as num
	var/trace_idle = 0 as num
	var/trace_changed = 0 as num
	var/trace_cost = 0 as num
	var/trace_drop = 0 as num
	var/trace_adjacency = 0 as num
	var/trace_flush = 0 as num
	var/trace_batch = 0 as num
	var/trace_audit = 0 as num
	var/trace_carried = 0 as num

CAPABILITIES(/datum/expedition_teardown_job)
	owns_one(nameof(site), /datum/expedition_site)
	owns_many(nameof(retired_children))
	owns_one(nameof(kernel_window), /datum/km_stats_set)

/datum/expedition_teardown_job/New(datum/expedition_site/new_site, new_reason as text)
	..()
	own_move(new_site, src, nameof(site))
	z_level = new_site?.z_level
	reason = new_reason

/// Clears the z as lane work (job_cursor(), code/engine/kernel/jobs.dm): a turf at a time,
/// resuming by cursor, within the scheduler's budget. Nothing sleeps.
/datum/expedition_teardown_job/proc/execute() as null
	if(!controller() || !site() || QDELETED(site()))
		spent(src)
		return
	started_at = REALTIMEOFDAY
	if(await_save)
		await_station_save()
		return
	if(controller().region_retire_status(z_level) != "off")
		await_region_retire()
		return
	start_wipe()

/// The deck's station is being saved (release_site(save_as =)): the save must see the deck whole, so nothing is wiped and its bulk
/// retirement, held at detachment (the runtime refuses to save a region whose retirement is queued), is queued only once the runtime has
/// answered. Polls every decisecond; the answer goes to the station's save_result and the log, then the teardown carries on.
/datum/expedition_teardown_job/proc/await_station_save() as null
	var/status /*: text */ = controller().region_persist_status(await_save)
	if(status == "queued" && REALTIMEOFDAY - started_at < 1 MINUTES)
		after(src, 1 DECISECONDS, PROC_REF(await_station_save))
		return
	if(status == "queued")
		status = "failed: no answer from the runtime in a minute; the deck is cleared without it"
	var/datum/expedition_station/station = controller().station_of_level(z_level)
	if(station?.save_as == await_save)
		station.save_result = status
	log_world("Expedition: z[z_level] teardown: region save '[await_save]' answered after [REALTIMEOFDAY - started_at] ds: [status].")
	await_save = null
	var/datum/expedition_site/deck = site()
	if(deck)
		own_clear(deck, nameof(deck.landing_waypoint), OWN_DELETE)
	controller().queue_bulk_retirement(z_level)
	execute()

/// The wipe as a cursor job: EXP_TEARDOWN_BUDGET of a tick a run, EXP_TEARDOWN_IDLE_BUDGET in a tick with room while no player is on the
/// level (job_cursor()'s idle_budget: the kernel's own signals decide when a tick has room). Each slice stops at its run's limit
/// (KERNEL_OVER_BUDGET), so a populated turf at most runs past it.
/datum/expedition_teardown_job/proc/start_wipe() as null
	if(retired_in_bulk)
		var/retire = RUNTIME_API("region_retire")
		turfs = RUSTG_CALL(retire)("dirty_turfs", z_level, /turf/space, generated_station_space_area())
	if(islist(turfs))
		turfs_skipped = world.maxx * world.maxy - length(turfs)
		log_world("Expedition: native substrate scan z[z_level] kept [turfs_skipped] clean cells, [length(turfs)] require lifecycle work.")
	else
		turfs = block(locate(1, 1, z_level), locate(world.maxx, world.maxy, z_level))
	idle_budget = controller().players_on_z(z_level) ? 0 : EXP_TEARDOWN_IDLE_BUDGET
	// With a player on the level its neighbourhood is redrawn slice by slice, as they would see it; with nobody, once at the end.
	carry_flush = idle_budget > 0
	if(carry_flush)
		carried_changed = list()
		carried_edges = list()
		carried_seen = list()
		drop_doomed_draws()
	turf_phase_before = turf_destroy_phases()
	turf_stage_before = GLOB.turf_move_stage_ms.Copy()
	postcondition_ms_before = GLOB.lifecycle_postcondition_ms
	flush_parts_before = GLOB.turf_move_flush_ms.Copy()
	unbind_parts_before = GLOB.turf_unbind_ms.Copy()
	STAMP(src, wipe_began, CLOCK_WORLD)
	rel_set(src, nameof(kernel_window), km_meter().open_set(GLOB.live_scheduler))
	attr_before = kernel_attr_totals()
	audit_ms_before = GLOB.presentation_audit_ms
	draw_ms_before = GLOB.draw_drain_ms
	log_world("Expedition: wiping z[z_level] at [tick_budget]% of a tick a run[idle_budget ? ", [idle_budget]% in a tick with room" : " (a player is on the level)"], [length(turfs)] turfs.")
	stage = "turfs"
	trace_real = REALTIMEOFDAY
	trace_audit = GLOB.presentation_audit_ms
	trace_carried = GLOB.staleness_carried
	after(src, EXP_TEARDOWN_TRACE_DELAY, PROC_REF(trace_heartbeat))
	job_cursor(src, PROC_REF(wipe_slice), 1, PROC_REF(finish), budget = tick_budget, idle_budget = idle_budget)

/// The wipe's heartbeat on the world clock: a progress line even while no slice runs (a starved job), re-armed until finish().
/datum/expedition_teardown_job/proc/trace_heartbeat() as null
	if(!turfs)
		return
	trace_progress("heartbeat")
	after(src, EXP_TEARDOWN_TRACE_DELAY, PROC_REF(trace_heartbeat))

/// One progress line of the wipe at most every EXP_TEARDOWN_TRACE_DS of real time (from a slice or the heartbeat): turfs done of the total, the
/// stage, the slices and their cost since the last line by part, and the kernel's state (jobs queued, shedding, room for the idle budget).
/datum/expedition_teardown_job/proc/trace_progress(source as text) as null
	var/now = REALTIMEOFDAY
	if(now - trace_real < EXP_TEARDOWN_TRACE_DS)
		return
	var/ms = world.tick_lag
	var/real_s = (now - trace_real) / 10
	var/datum/generated_station_tile_plan/plan = site()?.station_materialization?.tile_plan
	var/list/parts /*: list(text) */ = list()
	parts += "stage [stage], turf [cursor_at] of [length(turfs)] ([turfs_wiped] wiped, [turfs_changed] changed (+[turfs_changed - trace_changed]), [turf_groups] groups, [turfs_skipped] bare)"
	parts += "tile plan [length(plan?.tiles)] left, carried [length(carried_changed)] changed / [length(carried_edges)] edges"
	parts += "[slices - trace_slices] slices ([idle_slices - trace_idle] idle) in [round(real_s, 0.1)] s real, [round((cost_slices - trace_cost) * ms)] ms of work: destroy [round((cost_batch - trace_batch) * ms)], draw drop [round((cost_draw_drop - trace_drop) * ms)], neighbour joins [round((cost_adjacency - trace_adjacency) * ms)], flush [round((cost_flush - trace_flush) * ms)]"
	parts += "presentation audit +[round(GLOB.presentation_audit_ms - trace_audit)] ms (+[GLOB.staleness_carried - trace_carried] sweeps carried at the tick's limit)"
	parts += "kernel: [length(SSkernel_jobs.jobs)] jobs, shedding [kernel_latency().shedding ? "yes" : "no"], idle room [job_room_for_idle() ? "yes" : "no"], tick usage [round(TICK_USAGE)]%"
	log_world("Expedition: wipe z[z_level] progress ([source]): [jointext(parts, "; ")].")
	trace_real = now
	trace_slices = slices
	trace_idle = idle_slices
	trace_changed = turfs_changed
	trace_cost = cost_slices
	trace_batch = cost_batch
	trace_drop = cost_draw_drop
	trace_adjacency = cost_adjacency
	trace_flush = cost_flush
	trace_audit = GLOB.presentation_audit_ms
	trace_carried = GLOB.staleness_carried

/// The runtime retires this deck in bulk (retire_level_workers()): no wipe while it is queued or reclaiming. Polls the
/// runtime's answer every decisecond; region_retire_answer() acts on it.
/datum/expedition_teardown_job/proc/await_region_retire() as null
	if(!region_retire_answer(controller().region_retire_status(z_level)))
		after(src, 1 DECISECONDS, PROC_REF(await_region_retire))

/// Acts on the runtime's bulk retirement status of this deck. FALSE while it is still queued or reclaiming (once accepted, the
/// deck's handle slots are freed: region_retire_accepted()). Otherwise starts the wipe and returns TRUE: over the emptied level
/// once reclaimed (the runtime leaves the substrate's turf types and areas), the ordinary way on a refusal (nothing of the
/// deck was released before the answer, so the ordinary wipe finds it whole).
/datum/expedition_teardown_job/proc/region_retire_answer(status as text) as num
	var/reclaiming = copytext(status, 1, 11) == "reclaiming"
	var/reusable = copytext(status, 1, 9) == "reusable"
	if((reclaiming || reusable) && !retire_accepted)
		retire_accepted = TRUE
		controller().region_retire_accepted(z_level, src)
	if(copytext(status, 1, 7) == "queued" || reclaiming)
		return FALSE
	if(reusable)
		retired_in_bulk = TRUE
		log_world("Expedition: z[z_level] retired in bulk after [REALTIMEOFDAY - started_at] ds ([status]); resetting its substrate.")
	else
		log_world("Expedition: bulk retirement of z[z_level] not done ([status]); wiping it the ordinary way.")
	start_wipe()
	return TRUE

/// A slice of the wipe: turfs from `cursor` until the job run's limit (KERNEL_OVER_BUDGET: the job's budget, jobs.dm). The slice runs
/// inside the turf edit batch (GLOB.turf_move_open, turf_changing.dm, as the continuous-space streaming slices do): the neighbourhood
/// work of each ChangeTurf() (starlight around a changed cell, edge masks) runs once per turf at the slice's end.
/datum/expedition_teardown_job/proc/wipe_slice(cursor as num) as num
	var/started = TICK_USAGE
	var/limit = Kernel.current_ticklimit
	slices++
	if(limit - started > tick_budget)
		idle_slices++
	room_total += max(limit - started, 0)
	if(last_slice_time != TIME_NOW(CLOCK_WORLD, src))
		STAMP(src, last_slice_time, CLOCK_WORLD)
		slice_ticks++
	var/outer_batch = GLOB.turf_move_open
	GLOB.turf_move_open = TRUE
	// Every turf of the level is being replaced: a neighbour's joins are recomputed once at the slice's end (the hold explosions use,
	// adjacency.dm), not once per neighbour replaced beside it; a neighbour the slice replaced too is not recomputed at all.
	var/own_hold = !GLOB.adjacency_held
	if(own_hold)
		adjacency_hold_begin()
	var/new_ms_before = GLOB.turf_move_new_ms
	var/changed_before = turfs_changed
	// Asked while the slice replaces turfs, run while the hold drains: both counted from here.
	var/asks_before = GLOB.adjacency_held_asks
	var/runs_before = GLOB.adjacency_held_runs
	try
		. = wipe_slice_turfs(cursor, started)
		new_turf_ms += GLOB.turf_move_new_ms - new_ms_before
		if(own_hold)
			var/hold_started = TICK_USAGE
			adjacency_hold_drain(FALSE, log_drain = FALSE)
			cost_adjacency += TICK_USAGE - hold_started
			adjacency_asks += GLOB.adjacency_held_asks - asks_before
			adjacency_runs += GLOB.adjacency_held_runs - runs_before
	catch(var/exception/e)
		// The batch closes first: a throw from the drain itself must not leave the edit batch open for every later slice. The drain then
		// resumes past the member that threw (its index moved before the read).
		if(!outer_batch)
			if(carry_flush)
				turf_move_finish_carry(carried_changed, carried_edges)
			else
				turf_move_finish()
		if(own_hold)
			adjacency_hold_drain(FALSE, log_drain = FALSE)
		throw e
	slice_turfs_peak = max(slice_turfs_peak, turfs_changed - changed_before)
	if(carry_flush)
		// The slice's replacements marked their neighbours' looks (wall junctions, floor edges): those neighbours are replaced later, unseen.
		drop_doomed_draws()
	if(!outer_batch)
		var/flush_started = TICK_USAGE
		if(carry_flush)
			turf_move_finish_carry(carried_changed, carried_edges)
			// Every turf is changed and the plan is gone: the level's layout is final, so its neighbourhood is read once, in slices of its own.
			if(isnull(.) && (length(carried_changed) || length(carried_edges)))
				if(!carried_flush_slices)
					stage = "carried flush"
					log_world("Expedition: wipe z[z_level] starts its carried end-of-teardown flush: [length(carried_changed)] changed turfs' starlight rings, [length(carried_edges)] edge masks, in slices.")
				carried_flush_slices++
				if(!turf_move_flush_carried(carried_changed, carried_edges, carried_seen))
					. = length(turfs) + 1
		else
			turf_move_finish()
		cost_flush += TICK_USAGE - flush_started
	var/used = TICK_USAGE - started
	cost_slices += used
	slice_peak = max(slice_peak, used)
	overrun_peak = max(overrun_peak, TICK_USAGE - limit)
	if(!isnull(.))
		yield_count++
		cursor_at = .
	trace_progress("slice")

/// Drops the filed draws of the level's turfs that are not space yet (draw_drop_level_turfs()): with nobody on the level each is replaced unseen
/// before the wipe ends, and its successor files its own first draw.
/datum/expedition_teardown_job/proc/drop_doomed_draws() as null
	var/drop_started = TICK_USAGE
	draws_dropped += draw_drop_level_turfs(z_level, /turf/space)
	cost_draw_drop += TICK_USAGE - drop_started

/datum/expedition_teardown_job/proc/wipe_slice_turfs(cursor as num, started as num) as num
	var/area/space/space_area = generated_station_space_area()
	var/i = cursor
	while(i <= length(turfs))
		i = controller().wipe_next(turfs, i, space_area, src)
		if(i <= length(turfs) && KERNEL_OVER_BUDGET)
			return i
	if(stage == "turfs")
		stage = "tile plan"
	var/plan_started = TICK_USAGE
	// The site owns a keyed intent per grid cell. Releasing the site with
	// this table intact recursively destroys the entire plan in one call.
	// Keep the level reserved and the remaining intents owned between slices.
	var/datum/generated_station_tile_plan/plan = site()?.station_materialization?.tile_plan
	while(length(plan?.tiles))
		var/key = plan.tiles[length(plan.tiles)]
		var/datum/generated_station_tile_intent/intent = plan.tiles[key]
		if(!intent || !rel_remove(plan, nameof(plan.tiles), intent))
			break
		if(KERNEL_OVER_BUDGET)
			cost_plan += TICK_USAGE - plan_started
			return i
	cost_plan += TICK_USAGE - plan_started
	return null

/datum/expedition_teardown_job/proc/finish() as null
	stage = "finishing"
	log_world("Expedition: wipe z[z_level] finishing after [slices] slices: destroying the site and what it owns ([site()?.type || "none"]).")
	turfs = null
	carried_changed = null
	carried_edges = null
	carried_seen = null
	// A deck retired in bulk may have lost its site with it: the level is still reported below.
	if(!controller() || (!retired_in_bulk && (!site() || QDELETED(site()))))
		spent(src)
		return
	var/site_name = site()?.name || "z[z_level]"
	// The site goes first, with the plan, specification and utilities it owns: their destruction
	// may still name this level. The level is offered for reuse only after nothing left can.
	var/destroy_started = REALTIMEOFDAY
	rel_clear(src, nameof(site))
	rel_clear(src, nameof(retired_children))
	log_world("Expedition: wipe z[z_level] destroyed [site_name] and its owned parts in [REALTIMEOFDAY - destroy_started] ds.")
	var/datum/expedition_station/station = controller().station_of_level(z_level)
	if(station && peak > station.wipe_peak)
		station.wipe_peak = peak
		station.wipe_peak_where = peak_where
	if(z_level >= 1 && z_level <= world.maxz)
		// Nothing may keep naming a turf of a pooled z: drop the views made during the wipe too.
		var/dropped = relation_drop_z(z_level)
		log_world("Expedition: relation_drop_z(z[z_level]) cleared [dropped] relation view(s) before pooling.")
	log_world("Expedition: cleared [site_name], z[z_level] after [yield_count] budget yields in [REALTIMEOFDAY - started_at] ds[retired_in_bulk ? " (retired in bulk)" : ""], costliest step [round(peak, 0.1)]% of a tick[peak_where ? " at [peak_where]" : ""] (reason: [reason]).")
	// The wipe's own time by stage, in milliseconds of tick (TICK_USAGE is a percentage of world.tick_lag); the rest of the wall time is
	// the scheduler's: the job takes at most tick_budget% of a tick per slice.
	var/ms = world.tick_lag // percent of a tick -> ms: pct / 100 * tick_lag ds * 100 ms/ds
	log_world("Expedition: wipe stages of z[z_level]: [slices] slices [round(cost_slices * ms)] ms (budget [tick_budget]% of a [world.tick_lag] ds tick, [idle_budget ? "[idle_budget]% with room: [idle_slices] slices took it" : "no idle budget"]), batched destroy [round(cost_batch * ms)] ms, sweep [round(cost_sweep * ms)] ms, ChangeTurf [round(cost_change_turf * ms)] ms on [turfs_changed] turfs (new turf [round(new_turf_ms)] ms), ChangeArea [round(cost_change_area * ms)] ms on [areas_changed] turfs, tile plan [round(cost_plan * ms)] ms, edit batch flush [round(cost_flush * ms)] ms, held neighbour joins [round(cost_adjacency * ms)] ms ([adjacency_asks] asked, [adjacency_runs] recomputed), doomed turfs' draws dropped [draws_dropped] in [round(cost_draw_drop * ms)] ms, rest (scan, metering) [round((cost_slices - cost_batch - cost_sweep - cost_change_turf - cost_change_area - cost_plan - cost_flush - cost_adjacency - cost_draw_drop) * ms)] ms; [turfs_wiped] turfs wiped ([turf_groups] groups of a crowded turf's objects before them), [turfs_skipped] already bare; longest slice [round(slice_peak * ms, 0.1)] ms, most past its limit [round(max(overrun_peak, 0) * ms, 0.1)] ms; at most [slice_turfs_peak] turfs changed in a slice; [carry_flush ? "neighbourhood carried to the end (nobody on the level), flushed in [carried_flush_slices] slices" : "neighbourhood flushed per slice"].")
	if(turf_phase_before)
		var/list/now = turf_destroy_phases()
		var/list/parts = list()
		for(var/phase in 1 to LIFECYCLE_PHASE_COUNT)
			parts += "[LIFECYCLE_PHASE_NAME(phase)] [round(now[phase] - turf_phase_before[phase])]"
		log_world("Expedition: wipe of z[z_level] ran in [slice_ticks] of [round(ELAPSED(src, wipe_began, CLOCK_WORLD) / world.tick_lag)] ticks, [round(room_total / max(slices, 1), 0.1)]% of a tick of room a slice on average.")
		log_world("Expedition: turf destroys of z[z_level]: [now[LIFECYCLE_PHASE_COUNT + 1] - turf_phase_before[LIFECYCLE_PHASE_COUNT + 1]] turfs, ms by phase: [jointext(parts, ", ")] (the leak check after them is untimed).")
	if(turf_stage_before)
		log_world("Expedition: ChangeTurf stages of z[z_level], ms: [turf_move_stage_text(turf_stage_before)]; the destroy postcondition (test builds) [round(GLOB.lifecycle_postcondition_ms - postcondition_ms_before)] ms of it.")
		var/list/flush_now = GLOB.turf_move_flush_ms
		log_world("Expedition: edit batch flush of z[z_level] by part: starlight [round(flush_now["starlight"] - (flush_parts_before?["starlight"] || 0))] ms, edge masks [round(flush_now["edges"] - (flush_parts_before?["edges"] || 0))] ms on [flush_now["edge turfs"] - (flush_parts_before?["edge turfs"] || 0)] turfs.")
		var/list/unbind_parts /*: list(text) */ = list()
		for(var/part in GLOB.turf_unbind_ms)
			unbind_parts += "[part] [round(GLOB.turf_unbind_ms[part] - (unbind_parts_before?[part] || 0))]"
		log_world("Expedition: open turfs' unbind of z[z_level] by part, ms: [length(unbind_parts) ? jointext(unbind_parts, ", ") : "none"].")
		unbind_parts_before = null
		turf_stage_before = null
	if(kernel_window)
		log_world("Expedition: tick time while z[z_level] was wiped: [kernel_window_text(kernel_window)]; of appearance_drain, the filed draws' drain [round(GLOB.draw_drain_ms - draw_ms_before)] ms and the debug or test build's audit (look drift and staleness sweep, not in production) [round(GLOB.presentation_audit_ms - audit_ms_before)] ms.")
		if(attr_before)
			log_world("Expedition: the costliest callbacks, reactions and draws while z[z_level] was wiped: [kernel_attr_text(attr_before)].")
			attr_before = null
		km_meter().close_set(kernel_window)
		rel_clear(src, nameof(kernel_window))
	// Every deck reports, whatever became of its level: the station is reclaimed on the last report.
	if(z_level >= 1)
		controller().finish_deck_wipe(z_level)
	spent(src)

/// The systems that took more than 100 ms of tick in a tick meter window, by ms (the window's own km_report_systems() rows), with the
/// window's ticks and overruns.
/proc/kernel_window_text(datum/km_stats_set/window) as text
	var/list/parts /*: list(text) */ = list()
	var/total = 0
	for(var/list/row as anything in km_report_systems(window, GLOB.live_scheduler))
		var/ms = row["ms_total"]
		total += ms
		if(ms >= 100)
			parts += "[row["key"]] [round(ms)] ms (max [round(row["max_ms"], 0.1)])"
	return "[window.ticks] ticks, [window.overruns] overrun, [round(total)] ms charged: [length(parts) ? jointext(parts, ", ") : "no system over 100 ms"]"

/// The tick meter's attribution rows (attribution.dm: a callback, a reaction or a draw, by owner type and proc or reason) as
/// "kind type what" -> list(count, ms so far).
/proc/kernel_attr_totals() as /list /*returns: list(text = list(num))*/
	. = list()
	var/datum/km_attr/attr = km_meter().attr
	for(var/a in attr.rows)
		var/list/by_a = attr.rows[a]
		for(var/b in by_a)
			var/list/row = by_a[b]
			var/kind = row[KA_KIND] == KA_KIND_DRAW ? "draw" : (row[KA_KIND] == KA_KIND_REACTION ? "reaction" : "callback")
			.["[kind] [a] [b]"] = list(row[KA_COUNT], row[KA_MS] + row[KA_MS_HI])

/// The six attribution rows that took the most ms since `before` (kernel_attr_totals()), with their counts.
/proc/kernel_attr_text(list/before /*: list(text = list(num)) */) as text
	var/list/now = kernel_attr_totals()
	var/list/grown /*: list(text = num) */ = list()
	var/list/counts /*: list(text = num) */ = list()
	for(var/key in now)
		var/list/was = before[key]
		var/list/is = now[key]
		var/ms = is[2] - (was ? was[2] : 0)
		if(ms >= 1)
			grown[key] = ms
			counts[key] = is[1] - (was ? was[1] : 0)
	var/list/parts /*: list(text) */ = list()
	for(var/n in 1 to 6)
		var/best
		for(var/key in grown)
			if(isnull(best) || grown[key] > grown[best])
				best = key
		if(isnull(best))
			break
		parts += "[best] [round(grown[best])] ms in [counts[best]]"
		grown -= best
	return length(parts) ? jointext(parts, "; ") : "none over 1 ms"

/// The destroy transaction's time on every turf type so far, by phase (LIFECYCLE_PHASE_*, ms), then the count of turf destroys.
/proc/turf_destroy_phases() as /list
	. = new /list(LIFECYCLE_PHASE_COUNT + 1)
	for(var/i in 1 to LIFECYCLE_PHASE_COUNT + 1)
		.[i] = 0
	var/list/items = garbage_items()
	for(var/path in items)
		if(!ispath(path, /turf))
			continue
		var/datum/qdel_item/item = items[path]
		.[LIFECYCLE_PHASE_COUNT + 1] += item.qdels
		for(var/phase in 1 to min(LIFECYCLE_PHASE_COUNT, length(item.phase_ms)))
			.[phase] += item.phase_ms[phase] || 0

/// A deck's wipe has ended. The whole group stays unavailable until the last deck's has:
/// the last old shaft endpoint is gone then, and reclaim_station() pools the levels together.
/datum/system/expedition/proc/finish_deck_wipe(z as num) as null
	var/datum/expedition_station/station = station_of_level(z)
	if(!station)
		// A level wiped outside any station's reservation: back in the pool, its workers accept its next occupant.
		teardown_z -= "[z]"
		free_z |= z
		set_level_workers(z, TRUE)
		return
	teardown_z["[z]"] = 2
	for(var/level in station.levels)
		if(teardown_z["[level]"] != 2)
			return
	reclaim_station(station)

// The expedition system (was SSexpedition). On demand: the lifecycle poll is parked
// while no site is live and woken when a site is registered.
/// acquire_z(): the new z-level is loading as a job.
#define EXP_Z_PENDING -1

SYSTEM_DEF(expedition)
	name = "Expedition"
	periodic_runlevels = RUNLEVELS_DEFAULT
	// Sites are generated on demand (nothing is preallocated at startup); boot after the station
	// mapload so the z-levels a site later claims follow it.
	needs = list(/datum/system/mapping, /datum/system/atoms)
	/// "[z]" -> /datum/expedition_site for every live site (a lookup of live sites, like a keyed
	/// registry; a released site is owned by its teardown job).
	var/list/sites = list() //: list(text = /datum/expedition_site)
	/// Surveyed site descriptors not yet materialized (z_level 0). Flight
	/// destinations and vessels name a descriptor only through relation views, so this
	/// owned list holds it until it is materialized, abandoned or deleted.
	var/list/descriptors //: list(/datum/expedition_site)
	/// The blank template owns each in-flight load. Keep it alive across callbacks.
	var/datum/map_template/expedition_site/blank_template
	/// Wiped z-levels available for reuse.
	var/list/free_z = list() //: list(num)
	/// Net demand across all operating ports, by stable product key.
	var/list/freight_balance //: list(text = num)
	/// Number of distinct configured ports already submitted this round.
	var/resident_attempts = 0 as num
	/// Every station from its reservation to its reclamation (/datum/expedition_station): the one
	/// owner of a deck group's levels and lifecycle. `sites` stays the per-level lookup.
	var/list/stations //: list(/datum/expedition_station)
	/// Z-levels currently being cleared incrementally and unavailable for reuse.
	var/list/teardown_z = list() //: list(text = num)
	/// Worker tickets that fell back to the serial path this round, by kind.
	var/list/worker_fallbacks //: list(text = num)

CAPABILITIES(/datum/system/expedition)
	owns_one(nameof(blank_template))
	owns_many(nameof(descriptors))
	owns_many(nameof(sites))
	owns_many(nameof(stations))

/datum/system/expedition/initialize()
	initialized = TRUE
	if(world.params["rustydream-session"] == "1" || world.params["rustydream-map-levels"] == "1")
		var/handle = RUNTIME_API("grow_level")
		var/reserved /*: num */ = RUSTG_CALL(handle)(EXP_MAX_SITE_ZLEVELS)
		log_world("Expedition: object capacity hint for [EXP_MAX_SITE_ZLEVELS] decks returned [reserved].")
	warm_mob_spawn_types(list(/mob/living/simple_mob/humanoid/port_clerk, /mob/living/simple_mob/humanoid/merc/ranged/poi, /mob/living/simple_mob/humanoid/merc/melee/poi))
	log_world("World service [name] initialized: [length(free_z)] free z-levels.")
	if(world.params["station-workers"])
		after(src, 1 SECOND, PROC_REF(start_station_workers))

/// Reserve in order so concurrent stack growth cannot interleave decks. Once
/// published, each site uses the same world, players and native frame workers.
/datum/system/expedition/proc/start_station_workers(datum/act/timer/A) as null
	var/static/list/roles = list("fuel" = /datum/expedition_mission/port/fuel, "food" = /datum/expedition_mission/port/food, "clinic" = /datum/expedition_mission/port/clinic, "power" = /datum/expedition_mission/port/power, "armory" = /datum/expedition_mission/port/armory, "inn" = /datum/expedition_mission/port/inn, "workshop" = /datum/expedition_mission/port/workshop, "foundry" = /datum/expedition_mission/port/foundry)
	var/list/requested = splittext(world.params["station-workers"], ",")
	var/list/seen = list()
	for(var/role in requested)
		if(!roles[role] || seen[role])
			continue
		seen[role] = TRUE
		if(length(seen) <= resident_attempts)
			continue
		if(stack_extending() || !SSair?.initialized || !SSflight?.initialized || !SSticker?.initialized)
			after(src, 1 SECOND, PROC_REF(start_station_workers))
			return
		resident_attempts++
		var/mission_type = roles[role]
		var/datum/expedition_mission/mission = new mission_type(EXP_DIFF_LOW)
		generate_site_async(mission, then_with = list("resident" = role))
		return

/datum/system/expedition/proc/materialize_site_async(datum/expedition_site/descriptor, datum/flight_plan/plan) as null
	if(!descriptor || QDELETED(descriptor) || !plan || QDELETED(plan))
		return
	// The descriptor keeps owning its mission while the site generates (the deferred
	// steps capture it as a handle, and the generation list is copied into each step);
	// publish_generated_site() moves it to the generated site with own_move().
	var/datum/expedition_mission/mission = descriptor.mission
	plan.generation_progress = 15
	plan.generation_stage = "Generating terrain"
	generate_site_async(mission, descriptor.difficulty, descriptor.assigned_shuttle(), descriptor.origin_console(), plan, list(descriptor, plan, mission))

/// The generated site replaces its descriptor (the destination the crew planned against).
/datum/system/expedition/proc/site_materialized(datum/expedition_site/descriptor, datum/flight_plan/plan, datum/expedition_mission/mission, datum/expedition_site/site) as null
	if(!site)
		if(plan && !QDELETED(plan))
			plan.generation_state = FLIGHT_GENERATION_FAILED
			plan.generation_stage = "Terrain generation failed"
		return
	for(var/mob/living/member in descriptor.participants)
		rel_add(site, nameof(site.participants), member)
	if(descriptor.contract_ship)
		rel_set(site, nameof(site.contract_ship), descriptor.contract_ship)
		rel_set(descriptor.contract_ship, nameof(/datum/shuttle/constructed::assignment), site)
	var/descriptor_name = descriptor.name
	var/old_destination_id = descriptor.flight_destination_id
	site.name = descriptor_name
	if(site.overmap_sector())
		site.overmap_sector().name = descriptor_name
	if(site.landing_waypoint)
		site.landing_waypoint.name = "[descriptor_name] - Expedition Berth"
	if(descriptor.origin_console()?.active_expedition() == descriptor)
		rel_set(descriptor.origin_console(), nameof(/obj/machinery/computer/shuttle_control/explore::active_expedition), site)
	if(descriptor.assigned_flight_vessel()?.active_expedition() == descriptor)
		rel_set(descriptor.assigned_flight_vessel(), nameof(/datum/flight_vessel::active_expedition), site)
	rel_set(site, nameof(site.assigned_flight_vessel), descriptor.assigned_flight_vessel())
	rel_set(site, nameof(site.payout_turf), descriptor.payout_turf())
	var/datum/flight_destination/destination = SSflight?.destination_by_id(old_destination_id)
	if(destination)
		var/generated_destination_id = site.flight_destination_id
		if(generated_destination_id && generated_destination_id != old_destination_id)
			SSflight.unregister_destination(generated_destination_id)
		destination.set_name(descriptor_name)
		rel_set(destination, nameof(destination.expedition), site)
		rel_set(destination, nameof(destination.target), site.overmap_sector())
		SSflight.index_destination_target(destination)
		site.flight_destination_id = destination.id
	rel_clear(descriptor, nameof(descriptor.origin_console))
	rel_clear(descriptor, nameof(descriptor.assigned_shuttle))
	rel_clear(descriptor, nameof(descriptor.assigned_flight_vessel))
	rel_clear(descriptor, nameof(descriptor.payout_turf))
	spent(descriptor)
	if(!plan || QDELETED(plan))
		return
	plan.generation_progress = 100
	plan.generation_state = FLIGHT_GENERATION_READY
	plan.generation_stage = "Landing zone ready"

/datum/system/expedition/reactions()
	. = ..()
	. += work_every(10 MINUTES, PROC_REF(settle_freight), lane = LANE_BACKGROUND)
	. += work_every(2 SECONDS, PROC_REF(poll_sites), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/// Wakes the poll after a site is registered.
/datum/system/expedition/proc/demand() as null
	wake_work_item(PROC_REF(poll_sites))

/// Mission polling and site release; parks while no site is live.
/datum/system/expedition/proc/poll_sites(dt as num) as num
	// A station whose levels waited on a protected occupant is tried again.
	for(var/datum/expedition_station/waiting as anything in stations?.Copy())
		if(waiting.blocked)
			reclaim_station(waiting)
	var/list/rows = list()
	var/list/roster = list()
	var/list/candidates = list()
	var/list/moves = list()
	var/list/relays = list()
	for(var/key in sites)
		var/datum/expedition_site/port = sites[key]
		port?.station_defense?.prepare_shift(rows, roster)
		for(var/obj/machinery/generated_station_data_relay/relay in port?.station_materialization?.infrastructure)
			if(!QDELETED(relay))
				relays += list(list(port.deck_levels?[1] || port.z_level, relay, !!relay.operable()))
	// Compute the shifts during tactical observation, then let the guards
	// score their moves while the world publishes the shift changes.
	var/shift_ticket = 0
	var/search_ticket = 0
	var/use_workers = world.params["rustydream-session"] == "1" || world.params["rustydream-stations"] == "1"
	var/relay_ticket = 0
	if(length(relays) && use_workers)
		var/handle = RUNTIME_API("station_batch")
		relay_ticket = RUSTG_CALL(handle)(/obj/machinery/generated_station_data_relay, TYPE_PROC_REF(/obj/machinery/generated_station_data_relay, expedition_relay_tick), relays, TRUE) || 0
	if(length(rows) && use_workers)
		var/handle = RUNTIME_API("station_batch")
		shift_ticket = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), rows, TRUE) || 0
	for(var/key in sites)
		var/datum/expedition_site/port = sites[key]
		port?.station_defense?.prepare_search(candidates, moves)
	if(length(candidates) && use_workers)
		var/handle = RUNTIME_API("station_batch")
		search_ticket = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_guard_tick), candidates, TRUE) || 0
	expedition_apply_shifts(rows, roster, shift_ticket)
	expedition_apply_search(candidates, moves, search_ticket)
	var/list/radio_results
	if(relay_ticket)
		var/handle = RUNTIME_API("station_batch")
		radio_results = RUSTG_CALL(handle)(/obj/machinery/generated_station_data_relay, TYPE_PROC_REF(/obj/machinery/generated_station_data_relay, expedition_relay_tick), relay_ticket)
	if(!radio_results)
		if(relay_ticket)
			if(!worker_fallbacks)
				worker_fallbacks = list()
			worker_fallbacks["relay"] = (worker_fallbacks["relay"] || 0) + 1
		for(var/list/row in relays)
			var/obj/machinery/generated_station_data_relay/device = row[2]
			device.expedition_relay_tick(row[3])
	for(var/key in sites.Copy())
		var/datum/expedition_site/site = sites?[key]
		if(!istype(site))
			own_take_member(src, nameof(sites), key)
			continue

		if(site.deck_number > 1)
			continue
		if(site.resident_port)
			continue
		if(!site.deployed_at)
			for(var/mob/living/member in site.participants)
				if(member.client && member.stat != DEAD && site.contains_level(member.z))
					STAMP(site, deployed_at, CLOCK_WORLD)
					site.status = EXP_STATUS_ACTIVE
					break
		if(site.rewarded)
			site.mission?.settle_optional()
		if(site.deployed_at && site.mission && !site.rewarded && site.mission.state == EXP_MISSION_ACTIVE)
			if(site.mission.check_completion())
				site.mission.on_complete()
				site.rewarded = TRUE
				site.status = EXP_STATUS_COMPLETE
				log_world("Expedition: mission '[site.mission.name]' completed on [site.name] (z[site.z_level]).")

		// Presence-driven lifecycle.
		var/players = players_at_site(site)
		if(players > 0)
			STAMP(site, last_occupied, CLOCK_WORLD)
			continue
		if(site.status >= EXP_STATUS_ACTIVE)
			if(site.has_travel_lease())
				continue
			if(site.has_active_assignment() && site.status != EXP_STATUS_COMPLETE && site.mission?.state != EXP_MISSION_FAILED)
				continue
			// Never release within the deploy grace window: crew may still be in the
			// bluespace-travel gap (0 on-z players) between service_step() and arrival.
			if(site.deployed_at && ELAPSED(site, deployed_at, CLOCK_WORLD) <= EXP_DEPLOY_GRACE)
				continue
			if(ELAPSED(site, last_occupied, CLOCK_WORLD) > EXP_AUTO_RELEASE_GRACE)
				release_site(site, "unoccupied after deployment")
		else if(site.status == EXP_STATUS_READY && !site.has_active_assignment() && ELAPSED(site, generated_at, CLOCK_WORLD) > 5 MINUTES)
			release_site(site, "unassigned before deployment")
	return has_work() ? STEP_DONE : STEP_PARK

// ---- Generation -----------------------------------------------------------

/// Minimal sealed publication target used only after every rich-layout attempt
/// fails. It deliberately has no department simulation contract: its job is to
/// guarantee a pressurized, walkable destination and preserve the expedition.
/proc/generated_station_emergency_spec(seed as num) as /datum/generated_station_spec
	var/datum/generated_station_spec/spec = new
	spec.seed = seed
	spec.id = "station-emergency-[seed]"
	spec.name = "[generated_station_designation(seed)] Emergency Annex"
	spec.grid_width = 17
	spec.grid_height = 17
	spec.maximum_area = 225
	spec.size_class = "emergency"
	spec.layout_archetype = "fallback_annex"
	return spec

/proc/generated_station_emergency_materialization(datum/generated_station_spec/spec, z as num) as /datum/generated_station_materialization
	var/datum/generated_station_materialization/materialization = new
	materialization.station_id = spec.id
	materialization.z_level = z
	materialization.origin_x = max(1, round((world.maxx - spec.grid_width) / 2))
	materialization.origin_y = max(1, round((world.maxy - spec.grid_height) / 2))
	var/area/generated_station/transit/emergency_area = generated_station_create_area(/area/generated_station/transit)
	emergency_area.station_id = spec.id
	emergency_area.department_id = "emergency"
	emergency_area.name = "[spec.name] Habitable Annex"
	rel_set(materialization, nameof(materialization.transit_area), emergency_area)
	for(var/local_x in 1 to spec.grid_width)
		for(var/local_y in 1 to spec.grid_height)
			var/turf/T = materialization.world_turf(local_x, local_y)
			if(local_x == 1 || local_y == 1 || local_x == spec.grid_width || local_y == spec.grid_height)
				T = T.ChangeTurf(/turf/simulated/wall, tell_universe = FALSE)
				materialization.wall_count++
			else
				T = T.ChangeTurf(/turf/simulated/floor/tiled, tell_universe = FALSE)
				generated_station_seed_air(T)
				materialization.floor_count++
			ChangeArea(T, emergency_area)
	var/turf/arrival = materialization.world_turf(round(spec.grid_width / 2), round(spec.grid_height / 2))
	rel_set(materialization, nameof(materialization.entry), new /obj/effect/landmark/generated_station_entry(arrival))
	materialization.entry().station_id = spec.id
	generated_station_emergency_utilities(spec, materialization, emergency_area)
	LAZYADD(materialization.degradation_events, "rich station generation exhausted; published sealed emergency annex")
	return materialization

/// The annex is a real destination, so it gets a minimal self-contained power
/// and lighting set: one cell-backed APC on the west wall and a wall light on
/// each side. Everything is owned by the materialization so teardown removes it.
/proc/generated_station_emergency_utilities(datum/generated_station_spec/spec, datum/generated_station_materialization/materialization, area/generated_station/emergency_area) as null
	var/mid_x = round(spec.grid_width / 2)
	var/mid_y = round(spec.grid_height / 2)
	var/turf/apc_turf = materialization.world_turf(2, mid_y)
	if(istype(apc_turf, /turf/simulated/floor))
		var/obj/machinery/power/apc/APC = new(apc_turf)
		APC.set_dir(WEST)
		rel_set(emergency_area, nameof(emergency_area.apc), APC)
		rel_add(materialization, nameof(materialization.infrastructure), APC)
		// The APC owns its terminal (deleted with it); it is not adopted separately.
	var/list/light_sockets /*: list(list(/turf|null|num)) */ = list(
		list(materialization.world_turf(mid_x, spec.grid_height - 1), NORTH, 0, 26),
		list(materialization.world_turf(mid_x, 2), SOUTH, 0, -26),
		list(materialization.world_turf(spec.grid_width - 1, mid_y), EAST, 26, 0),
		list(materialization.world_turf(2, mid_y + 2), WEST, -26, 0),
	)
	for(var/list/socket /*: list(/turf|null|num) */ in light_sockets)
		var/turf/T = socket[1]
		if(!istype(T, /turf/simulated/floor))
			continue
		var/obj/machinery/light/light = new(T)
		light.set_dir(socket[2])
		light.set_pixel_x(socket[3])
		light.set_pixel_y(socket[4])
		rel_add(materialization, nameof(materialization.infrastructure), light)
	emergency_area.power_change()

/// generate_site() for the live game: the same attempts, but planning and materializing run as
/// lane work and timers (object_model_core.md §4.11), so nothing sleeps. when it ends,
/// Flight plans and debug visits use the same scheduled build and publication.
/datum/system/expedition/proc/deliver_site(list/context, datum/expedition_site/site) as null
	if(context?["resident"])
		if(site)
			site.resident_port = TRUE
			log_world("Expedition: resident [context["resident"]] ready on z[site.z_level].")
		else
			log_world("Expedition: failed to commission resident [context["resident"]].")
		after(src, 1 SECOND, PROC_REF(start_station_workers))
		return
	if(context?["visitor"])
		var/mob/visitor = handle_get(context["visitor"])
		if(!visitor?.client || !admin_can(visitor.client, R_DEBUG))
			return
		if(!site?.landing())
			to_chat(visitor, span_warning("Expedition generation failed. Check capacity and the world log."))
			return
		visitor.forceMove(site.landing())
		to_chat(visitor, span_notice("Generated [site.name] on z[site.z_level] (seed [site.generation_seed]). [site.mission ? site.mission.objective_text() : ""]"))
		return
	after(src, 0, PROC_REF(site_materialized), with = (context || list()) + list(site))

/datum/system/expedition/proc/generate_site_async(datum/expedition_mission/mission = null, difficulty = EXP_DIFF_LOW as num, datum/shuttle/autodock/overmap/assigned_shuttle = null, obj/machinery/computer/shuttle_control/explore/origin_console = null, datum/flight_plan/flight_plan = null, list/then_with /*: list(/datum/expedition_mission|/datum/expedition_site|/datum/flight_plan)|list(text = num) */ = null, list/blocking_result = null) as null
	if(mission)
		difficulty = mission.difficulty
	// One reservation for the whole deck group: any free levels are reused (a contiguous run first),
	// and two growing stacks never interleave (reserve_station()).
	var/datum/expedition_station/station = reserve_station(clamp(difficulty, 1, 3))
	if(!station)
		if(!blocking_result)
			deliver_site(then_with, null)
		return
	// Every async hop (a map load, a wipe, a planner, a timer) hands the next step a resolved copy of
	// this list and of each list in it (resolve_captured_value()), so nothing shared lives here:
	// the levels are read from the station, the one owner that keeps its identity across hops.
	var/list/generation = list(
		"mission" = mission, "difficulty" = difficulty, "shuttle" = assigned_shuttle,
		"console" = origin_console, "plan" = flight_plan, "then_with" = then_with,
		"started" = REALTIMEOFDAY, "yields" = 0, "elapsed" = 0,
		"station" = station, "blocking" = blocking_result, "count" = station.count, "stages" = list(),
		"purpose" = mission?.station_purpose || pick("yard", "clinic", "listening"),
		"service" = mission?.port_service || "",
		"situation" = mission?.situation || "open",
		"faction" = mission?.faction_type || expedition_pick_faction(difficulty))
	reserve_next_deck(generation)

/datum/system/expedition/proc/reserve_next_deck(list/generation) as null
	var/datum/expedition_station/station = generation["station"]
	if(generation["blocking"])
		generation_z_ready(generation, station_level_now(station))
		return
	if(length(station.pool))
		var/next_z = station.pool[1]
		station.pool.Cut(1, 2)
		generation_z_ready(generation, next_z, istype(locate(1, 1, next_z), /turf/space) ? null : list(next_z))
		return
	var/list/dirty = list()
	var/z = acquire_z(dirty, PROC_REF(generation_z_ready), src, list(generation), TRUE)
	if(z != EXP_Z_PENDING)
		generation_z_ready(generation, z, dirty)

/datum/system/expedition/proc/generation_z_ready(list/generation, z as num, list/dirty = null) as null
	var/datum/expedition_station/station = generation["station"]
	var/list/levels = station.levels
	if(!isnum(z) || z < 1)
		abort_station(generation, "no level could be acquired")
		return
	levels += z
	if(station.cancelled)
		abort_station(generation)
		return
	// Any level will do: the decks' vertical order is their order in station.levels, held by the deck links made at publication
	// (link_station_decks()), never by their level numbers.
	if(length(levels) > 1)
		var/below = levels[length(levels) - 1]
		log_world("Expedition: station #[station.serial] deck [length(levels)] on z[z], over deck [length(levels) - 1] on z[below][z == below + 1 ? "" : " (not the next level: the decks join through a deck link)"].")
	else
		log_world("Expedition: station #[station.serial] deck 1 on z[z].")
	if(length(levels) == 1)
		station.enter(EXP_STATION_BUILDING)
		// Large realtime floats zeroed the low bits, pinning four-way building
		// choices to the same layout. Keep the profile exactly representable.
		var/list/context = generation["then_with"]
		generation["profile"] = context?["seed"] || rand(1, 15999999)
		if(context?["seed"])
			var/static/list/purposes = list("yard", "clinic", "listening")
			generation["purpose"] = purposes[1 + (context["seed"] % 3)]
		log_world("Expedition: [generation["count"]] deck(s), profile [num2text(generation["profile"], 20)].")
		generation["zalloc"] = REALTIMEOFDAY
	generation["z"] = z
	generation["seed"] = 1 + ((generation["profile"] - 1 + 7919 * (length(levels) - 1)) % 16000000)
	generation["attempt"] = 0
	var/datum/flight_plan/flight_plan = generation["plan"]
	if(flight_plan && !QDELETED(flight_plan))
		flight_plan.generation_progress = 20
		flight_plan.generation_stage = "Surveying deck [length(levels)] of [generation["count"]]"
	if(length(dirty))
		if(!wipe_z_async(z, PROC_REF(generation_attempt), list(generation)))
			abort_station(generation, "a protected mob is on reserved level [z]")
		return
	generation_attempt(generation)

/// Retires an unpublished station from any provisional state: reserved with no level, part of
/// its levels acquired, decks planned or built, decks commissioned, or publication half done.
/// Every acquired level is cleared and the group returns to the pool together; untouched
/// reserved levels return at once. Runs once per station.
/datum/system/expedition/proc/abort_station(list/generation, why = "incomplete station" as text) as null
	var/datum/expedition_station/station = generation["station"]
	if(!station || !station.provisional())
		return
	var/list/levels = station.levels
	var/list/stages = generation["stages"]
	station.enter(EXP_STATION_CLOSING, station.cancelled || why)
	station.growing = FALSE
	if(length(station.pool))
		free_z |= station.pool
	station.pool = null
	station.count = length(levels)
	log_world("Expedition: retiring incomplete station #[station.serial] after acquiring [length(levels)] level(s): [station.reason].")
	var/datum/generated_station_utility_builder/builder = generation["builder"]
	if(builder)
		spent(builder)
		generation["builder"] = null
	if(station.linked)
		unlink_station_decks(levels, "station #[station.serial] retired")
		station.linked = FALSE
	evacuate_levels(levels)
	var/datum/expedition_site/commissioning = generation["current"]
	generation["current"] = null
	var/list/partials = list()
	for(var/z in levels)
		var/list/stage = stages["[z]"]
		var/datum/expedition_site/partial = site_on_level(z)
		if(partial)
			// Publication stopped part way: this deck was already registered.
			close_site(partial)
			own_take_member(src, nameof(sites), "[z]")
		else if(length(stage) >= 4)
			partial = stage[4]
		else if(commissioning?.z_level == z)
			partial = commissioning
		else
			partial = new(z, generation["difficulty"])
			if(stage)
				rel_set(partial, nameof(partial.station_spec), stage[1])
				rel_set(partial, nameof(partial.station_materialization), stage[2])
		partial.deck_levels = levels
		partial.status = EXP_STATUS_EXPIRED
		teardown_z["[z]"] = TRUE
		relation_drop_z(z)
		retire_level_workers(z)
		partials += partial
	station.enter(EXP_STATION_DETACHED)
	if(!length(partials))
		reclaim_station(station)
	for(var/datum/expedition_site/partial as anything in partials)
		var/datum/expedition_teardown_job/cleanup = new(partial, station.reason)
		cleanup.execute()
	if(!generation["blocking"])
		deliver_site(generation["then_with"], null)

/// The next planning attempt (a live destination is monotonic once its z-level is reserved:
/// retry with deterministic alternate seeds, then publish a small emergency station).
/datum/system/expedition/proc/generation_attempt(list/generation) as null
	var/datum/expedition_station/station = generation["station"]
	if(station.cancelled)
		abort_station(generation)
		return
	generation["attempt"]++
	if(generation["attempt"] > 3)
		generation_publish(generation, null, null)
		return
	var/attempt_seed = ((generation["seed"] + (generation["attempt"] - 1) * 104729 - 1) % 16000000) + 1
	generation["attempt_seed"] = attempt_seed
	var/datum/generated_station_planner/planner = new
	planner.workplace = TRUE
	var/deck = length(station.levels)
	var/static/list/budgets = list(135, 110, 160)
	planner.workplace_brief = list("expedition" = 1, "deck" = deck, "decks" = generation["count"], "purpose" = generation["purpose"], "profile" = generation["profile"], "credits" = budgets[deck], "service" = generation["service"])
	if(generation["blocking"])
		generation_planned(generation, planner, planner.plan(attempt_seed))
		return
	planner.plan_async(attempt_seed, 160, 160, PROC_REF(generation_planned), src, list(generation, planner))

/datum/system/expedition/proc/generation_planned(list/generation, datum/generated_station_planner/planner, datum/generated_station_spec/station_spec) as null
	var/planner_error = planner.error_message
	spent(planner)
	var/datum/expedition_station/station = generation["station"]
	if(station.cancelled)
		spent(station_spec)
		abort_station(generation)
		return
	if(!station_spec)
		log_world("Expedition: generated-station planning attempt [generation["attempt"]] failed on z[generation["z"]] (seed [generation["attempt_seed"]]): [planner_error || "no specification"].")
		generation_attempt(generation)
		return
	var/datum/generated_station_materializer/materializer = new
	materializer.strict_room_contracts = FALSE
	station_spec.workplace_history["situation"] = generation["situation"]
	var/origin_x = max(1, round((world.maxx - station_spec.grid_width) / 2))
	var/origin_y = max(1, round((world.maxy - station_spec.grid_height) / 2))
	var/list/datum_point /*: list(num) */ = station_spec.workplace_anchors["bulkhead"]
	if(datum_point)
		origin_x = round(world.maxx / 2) - datum_point[1] + 1
		origin_y = round(world.maxy / 2) - datum_point[2] + 1
	if(generation["blocking"])
		generation_materialized(generation, materializer, station_spec, materializer.materialize(station_spec, generation["z"], origin_x, origin_y, generation["plan"]))
		return
	materializer.materialize_async(station_spec, generation["z"], origin_x, origin_y, generation["plan"], FALSE, PROC_REF(generation_materialized), src, list(generation, materializer, station_spec))

/datum/system/expedition/proc/generation_materialized(list/generation, datum/generated_station_materializer/materializer, datum/generated_station_spec/station_spec, datum/generated_station_materialization/station_materialization) as null
	generation["yields"] += materializer.last_yield_count
	generation["elapsed"] += materializer.last_elapsed_seconds
	var/materialization_error = materializer.last_failure_details
	spent(materializer)
	var/datum/expedition_station/station = generation["station"]
	if(station.cancelled)
		// What stands on the level is recorded so the retirement owns and clears it.
		if(station_materialization)
			var/list/cancelled_stages = generation["stages"]
			cancelled_stages["[generation["z"]]"] = list(station_spec, station_materialization, generation["attempt_seed"])
		else
			spent(station_spec)
		abort_station(generation)
		return
	if(station_materialization)
		generation["seed"] = generation["attempt_seed"]
		generation_publish(generation, station_spec, station_materialization)
		return
	log_world("Expedition: generated-station materialization attempt [generation["attempt"]] failed on z[generation["z"]] (seed [generation["attempt_seed"]]): [materialization_error || "no result"].")
	spent(station_spec)
	if(generation["blocking"])
		if(!wipe_z(generation["z"]))
			abort_station(generation, "a protected mob is on level [generation["z"]]")
			return
		generation_attempt(generation)
		return
	if(!wipe_z_async(generation["z"], PROC_REF(generation_attempt), list(generation)))
		abort_station(generation, "a protected mob is on level [generation["z"]]")

/datum/system/expedition/proc/generation_publish(list/generation, datum/generated_station_spec/station_spec, datum/generated_station_materialization/station_materialization) as null
	var/list/stages = generation["stages"]
	var/datum/expedition_station/station = generation["station"]
	var/list/levels = station.levels
	if(generation["count"] > 1 && !station_materialization)
		abort_station(generation, "a deck of a multi-deck station could not be built")
		return
	stages["[generation["z"]]"] = list(station_spec, station_materialization, generation["seed"])
	if(length(levels) < generation["count"])
		reserve_next_deck(generation)
		return
	station.growing = FALSE
	if(!link_station_decks(station))
		abort_station(generation, "a deck link was refused")
		return
	generation["deck"] = length(levels)
	generation["step"] = 1
	job_cursor(src, PROC_REF(commission_decks), generation, PROC_REF(open_decks), !!generation["blocking"], list(generation), budget = 12)

/// Do not expose a deck while its machines, staff or access controls are incomplete.
/datum/system/expedition/proc/commission_decks(list/generation) as /list
	var/datum/expedition_station/station = generation["station"]
	if(station.cancelled)
		return null // open_decks() retires the station
	var/step = generation["step"]
	var/pass = generation["network"]?["pass"] || generation["runtime"]?["pass"] || generation["infrastructure"]?["pass"] || generation["roster"]?["index"]
	rustg_time_reset("expedition-commission")
	. = commission_step(generation)
	var/us = rustg_time_microseconds("expedition-commission")
	if(us > (generation["peak_us"] || 0))
		generation["peak_us"] = us
		generation["peak_step"] = step
		generation["peak_pass"] = pass
	if(us >= 10000)
		log_world("Expedition: commissioning step=[step] pass=[pass] cost=[us] us")
	if(!.)
		log_world("Expedition: commissioning peak=[generation["peak_us"]] us at step=[generation["peak_step"]] pass=[generation["peak_pass"]]")

/datum/system/expedition/proc/commission_step(list/generation) as /list
	var/datum/expedition_station/station = generation["station"]
	var/list/levels = station.levels
	var/z = levels[generation["deck"]]
	var/list/stages = generation["stages"]
	var/list/stage = stages["[z]"]
	var/datum/generated_station_materialization/built = stage[2]
	var/datum/expedition_site/site = generation["current"]
	var/step = generation["step"]
	switch(step)
		if(1)
			if(!built)
				var/seed = max(1, stage[3] % 16000000)
				stage[3] = seed
				stage[1] = generated_station_emergency_spec(seed)
				built = generated_station_emergency_materialization(stage[1], z)
				stage[2] = built
				log_world("Expedition: rich generation exhausted on z[z]; publishing emergency station.")
				SSair?.update_dynamic_multiz_atmos_level(z)
			site = new(z, generation["difficulty"])
			site.generation_seed = num_or_null(stage[3])
			rel_set(site, nameof(site.station_spec), stage[1])
			rel_set(site, nameof(site.station_materialization), built)
			generation["current"] = site
			var/datum/generated_station_utility_builder/builder = new
			builder.begin_build(stage[1], built)
			generation["builder"] = builder
			generation["network"] = list()
		if(2)
			var/datum/generated_station_utility_builder/builder = generation["builder"]
			if(builder.build_step(generation["network"]))
				return generation
			if(builder.result)
				own_move(builder.result, site, nameof(site.station_utilities))
			else
				LAZYADD(built.degradation_events, "utility initialization failed; station published with local emergency services")
			spent(builder)
			generation["builder"] = null
			generation["network"] = null
		if(3)
			if(!generation["runtime"])
				generation["runtime"] = list()
			if(site.runtime_step(generation["runtime"]))
				return generation
			generation["runtime"] = null
			if(!site.station_director)
				LAZYADD(built.degradation_events, "strategic runtime initialization failed")
		if(4)
			if(site.station_director)
				if(!generation["infrastructure"])
					generation["infrastructure"] = list()
				if(site.infrastructure_step(generation["infrastructure"]))
					return generation
				generation["infrastructure"] = null
		if(5)
			var/access_ready = FALSE
			if(site.station_spec.workplace_cells)
				if(!generation["access"])
					generation["access"] = list()
				access_ready = built.workplace_route_open(site.station_spec, generation["access"])
				if(isnull(access_ready))
					return generation
				generation["access"] = null
			else
				access_ready = site.repair_generated_station_runtime_access()
			if(!access_ready)
				LAZYADD(built.degradation_events, "post-utility access repair was incomplete")
		if(6)
			generation["roster"] = list()
			if(site.station_director && !site.initialize_generated_station_defenders(generation["roster"]))
				LAZYADD(built.degradation_events, "defender initialization failed")
		if(7)
			if(site.station_defense?.roster_step(generation["roster"]))
				return generation
			generation["roster"] = null
			stage += site
			generation["current"] = null
			generation["step"] = 1
			generation["deck"]--
			return generation["deck"] ? generation : null
	generation["step"]++
	return generation

/// Publication: every deck is registered in this one call, at one safe point. When any step of
/// it fails, the whole station is retired, so no deck stays registered without its siblings.
/datum/system/expedition/proc/open_decks(list/generation) as null
	var/datum/expedition_station/station = generation["station"]
	if(station.cancelled)
		abort_station(generation)
		return
	var/datum/result/published = safe_call(PROC_REF(publish_decks), generation)
	var/datum/expedition_site/site = generation["published"]
	generation["published"] = null
	if(!published.ok || !site)
		log_world("Expedition: station #[station.serial] publication failed[published.error ? " ([published.error])" : ""]; retiring every deck.")
		abort_station(generation, "publication failed")
		return
	station.enter(EXP_STATION_ACTIVE)
	var/list/blocking_result = generation["blocking"]
	if(blocking_result)
		blocking_result["site"] = site
		return
	deliver_site(generation["then_with"], site)

/// Registers every deck, the approach last so every sibling is present before the mission is
/// populated. Leaves the first deck's site in generation["published"] once all are registered.
/datum/system/expedition/proc/publish_decks(list/generation) as null
	var/datum/expedition_station/station = generation["station"]
	var/list/levels = station.levels
	var/list/stages = generation["stages"]
	var/datum/expedition_site/site
	for(var/i = length(levels), i >= 1, i--)
		var/z = levels[i]
		var/list/stage = stages["[z]"]
		site = publish_generated_site(generation["mission"], generation["difficulty"], generation["shuttle"], generation["console"], generation["plan"], z, generation["started"], generation["zalloc"], stage[3], stage[1], stage[2], stage[4], generation["yields"], generation["elapsed"], levels, i, generation["faction"])
	for(var/z in levels)
		if(!site_on_level(z))
			return
	generation["published"] = site

/// wipe_z() as lane work: a turf at a time within the scheduler's budget, then src.on_done(on_done_with...).
/// FALSE, with nothing wiped and `on_done` never called, when a protected mob could not be moved off the level.
/datum/system/expedition/proc/wipe_z_async(z as num, on_done as text, list/on_done_with = null) as num
	PROC_SLOT(on_done)
	if(length(evacuate_levels(list(z))))
		return FALSE
	// The z is about to be reused: views naming its turfs are cleared first.
	relation_drop_z(z)
	job_cursor(src, PROC_REF(wipe_z_slice), list(block(locate(1, 1, z), locate(world.maxx, world.maxy, z)), 1), on_done, FALSE, on_done_with)
	return TRUE

/datum/system/expedition/proc/wipe_z_slice(list/cursor) as /list /*returns: list(num)*/
	var/list/turfs = cursor[1]
	var/area/space/space_area = generated_station_space_area()
	var/i = cursor[2]
	var/started = TICK_USAGE
	while(i <= length(turfs))
		i = wipe_next(turfs, i, space_area)
		if(i <= length(turfs) && (TICK_USAGE - started >= 10 || time_scheduler().out_of_budget()))
			cursor[2] = i
			return cursor
	return null

/// The rest of a generation once the station stands (or every attempt failed): the emergency
/// annex if needed, the site, its runtime, landing zone and mission. Returns the site.
/datum/system/expedition/proc/publish_generated_site(datum/expedition_mission/mission, difficulty as num, datum/shuttle/autodock/overmap/assigned_shuttle, obj/machinery/computer/shuttle_control/explore/origin_console, datum/flight_plan/flight_plan, z as num, gen_started as num, t_zalloc as num, generation_seed as num, datum/generated_station_spec/station_spec, datum/generated_station_materialization/station_materialization, datum/expedition_site/site, materialization_yields as num, materialization_elapsed as num, list/levels = null, deck = 1 as num, faction = 0 as num) as /datum/expedition_site
	var/t_biome = REALTIMEOFDAY
	var/t_multiz = t_biome
	site.size = expedition_roll_size()
	// Roll (or take the mission's pinned) enemy faction — themes every hostile here.
	site.faction = faction || mission?.faction_type || expedition_pick_faction(difficulty)
	site.floors = station_spec.workplace_cells ? (station_materialization.landing_floors || list()) : scan_floors(z)
	station_materialization.landing_floors = null
	var/t_scan = REALTIMEOFDAY
	if(flight_plan && !QDELETED(flight_plan))
		flight_plan.generation_progress = 72
		flight_plan.generation_stage = "Selecting landing zone"
	if(!length(site.floors))
		var/turf/fallback_floor = locate(round(world.maxx / 2), round(world.maxy / 2), z)
		fallback_floor = fallback_floor.ChangeTurf(/turf/simulated/floor/tiled, tell_universe = FALSE)
		ChangeArea(fallback_floor, station_materialization.transit_area())
		generated_station_seed_air(fallback_floor)
		LAZYADD(site.floors, fallback_floor)
		LAZYADD(station_materialization.degradation_events, "no planned floor survived; installed an emergency landing floor")
	rel_set(site, nameof(site.landing), get_turf(station_materialization.entry()))
	if(!site.landing() || site.landing().density)
		rel_set(site, nameof(site.landing), site.floors[1])
		rel_set(station_materialization, nameof(station_materialization.entry), new /obj/effect/landmark/generated_station_entry(site.landing()))
		station_materialization.entry().station_id = station_spec.id
		LAZYADD(station_materialization.degradation_events, "planned docking entry was unusable; moved arrival to the first walkable floor")
	site.name = mission?.port_service ? mission.name : station_spec.name
	if(!mission?.port_service)
		site.name += " — [expedition_faction_name(site.faction)]"
	site.deck_number = deck
	site.deck_levels = levels || list(z)
	if(length(levels) > 1)
		site.name += " (deck [deck]/[length(levels)])"
		if(deck > 1)
			site.status = EXP_STATUS_READY
			rel_add(src, nameof(sites), site, "[z]")
			return site
		link_decks(site)
	rel_set(site, nameof(site.assigned_shuttle), assigned_shuttle)
	rel_set(site, nameof(site.origin_console), origin_console)
	rel_set(site, nameof(site.payout_turf), get_turf(origin_console))

	var/turf/berth = site.berth_origin(assigned_shuttle)
	if(berth)
		var/obj/effect/shuttle_landmark/automatic/expedition/waypoint = new(berth)
		rel_set(waypoint, nameof(waypoint.site), site)
		rel_set(site, nameof(site.landing_waypoint), waypoint)
	else
		log_world("Expedition: no safe exterior berth for [site.name] on deck [z].")

	// Let the mission lay down its objective content.
	if(mission)
		mission.populate(site)
		if(!mission.has_viable_objectives() || !site.landing())
			log_world("Expedition: rejected [site.name] before admission. Missing landing or required targets for [mission.name].")
			rel_clear(mission, nameof(mission.site))
			return null
		own_move(mission, site, nameof(site.mission))
		if(!mission.port_service)
			var/obj/structure/expedition_dispatch/terminal = new(site.landing())
			rel_set(terminal, nameof(terminal.assignment), site)
	if(flight_plan && !QDELETED(flight_plan))
		flight_plan.generation_progress = 92
		flight_plan.generation_stage = "Validating objectives and approach"

	site.status = EXP_STATUS_READY
	rel_add(src, nameof(sites), site, "[z]")
	demand()
	SSflight?.register_expedition(site)
	log_world("Expedition: generated [site.name] on z[z] (seed [generation_seed], difficulty [difficulty][mission ? ", mission '[mission.name]'" : ""]).")
	log_world("Expedition: incremental materialization used [materialization_yields] budget yields across [materialization_elapsed]s.")
	// Phase timing (real seconds) — generation is rare, so always log; this is
	// the first place to look when site generation gets slow.
	log_world("Expedition: timing z-alloc=[(t_zalloc - gen_started) / 10]s station-and-commissioning=[(t_biome - t_zalloc) / 10]s floor-scan=[(t_scan - t_multiz) / 10]s content=[(REALTIMEOFDAY - t_scan) / 10]s total=[(REALTIMEOFDAY - gen_started) / 10]s")
	return site

// Reuse a pooled z if available, else allocate a fresh one — capped so runaway
// launches can't grow world.maxz without bound. Returns null on failure.
/// `needs_wipe`: instead of wiping a pooled level that isn't vacuum, add it to this list (the
/// caller wipes it as lane work). `on_new_z`: a fresh level loads as a job instead and EXP_Z_PENDING is returned;
/// the callback gets the new z (or FALSE).
/datum/system/expedition/proc/acquire_z(list/needs_wipe, on_new_z = null as text, datum/on_new_z_owner = null, list/on_new_z_with = null, reserved = FALSE as num) as num
	PROC_SLOT(on_new_z)
	if(!reserved && (stack_extending() || levels_in_use() >= EXP_MAX_SITE_ZLEVELS))
		return null
	while(!reserved && length(free_z))
		var/z = free_z[1]
		free_z.Cut(1, 2)
		if(isnum(z) && z >= 1 && z <= world.maxz)
			// Pooled levels must expose vacuum beyond the generated hull even if a
			// failed or interrupted teardown left another substrate behind.
			if(!istype(locate(1, 1, z), /turf/space))
				if(islist(needs_wipe))
					needs_wipe += z
				else if(!wipe_z(z))
					// A protected mob is stranded on it: the level goes back, last in line.
					free_z += z
					return null
			return z
	// Pool is empty: only allocate a new z if we're under the site-z cap.
	if(!reserved && (levels_in_use() + length(free_z)) >= EXP_MAX_SITE_ZLEVELS)
		log_world("Expedition: at the [EXP_MAX_SITE_ZLEVELS]-z site cap with an empty reuse pool; refusing to allocate a new z-level.")
		return null
	if(!blank_template)
		rel_set(src, nameof(blank_template), new /datum/map_template/expedition_site())
	var/datum/map_template/expedition_site/template = blank_template
	if(on_new_z)
		template.load_new_z_async(FALSE, on_new_z, on_new_z_owner, on_new_z_with)
		return EXP_Z_PENDING
	return template.load_new_z()

/datum/system/expedition/proc/scan_floors(z as num) as /list /*returns: list(/turf)*/
	var/list/out /*: list(/turf) */ = list()
	for(var/turf/T in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		if(expedition_is_walkable(T))
			out += T
	return out

/datum/system/expedition/proc/scatter_loot(datum/expedition_site/site) as null
	var/loot_count = min(length(site.floors), (4 + site.difficulty * 2) * site.size)
	for(var/i in 1 to loot_count)
		expedition_spawn_loot(pick(site.floors), expedition_roll_tier(site.difficulty, site.size))

/datum/system/expedition/proc/scatter_ambient_pois(datum/expedition_site/site, count as num) as null
	var/static/list/ambient_pool /*: list(path = num) */ = list(
		/datum/expedition_poi/nest = 12,
		/datum/expedition_poi/cache = 14,
		/datum/expedition_poi/salvage_field = 8,
		/datum/expedition_poi/relay = 6,
		/datum/expedition_poi/outpost = 5,
		/datum/expedition_poi/hive = 5,
	)
	for(var/i in 1 to count)
		var/turf/T = site.random_floor()
		if(!T)
			break
		var/poi_type = pickweight(ambient_pool)
		var/datum/expedition_poi/P = new poi_type()
		// Respect each POI's min_difficulty — too-tough POIs just don't seed here.
		if(P.min_difficulty > site.difficulty)
			spent(P)
			continue
		P.stamp(T, site)
		spent(P)

// ---- Release / recycle ----------------------------------------------------

// Every mob still on a level that is about to be wiped is either protected (a player's body,
// connected or not: mob_is_protected()) or an NPC. Protected mobs are moved to a safe turf by
// evacuate_levels() (expedition_station.dm), wherever they are held; a level with one that
// could not be placed is not wiped. NPCs are removed with the rest of the level.

// Clear every movable off a z and reset it to vacuum for the next generated station.
// FALSE, with nothing wiped, when a protected mob could not be moved off it.
/datum/system/expedition/proc/wipe_z(z as num) as num
	if(length(evacuate_levels(list(z))))
		return FALSE
	// The z is about to be reused: views naming its turfs are cleared first.
	relation_drop_z(z)
	var/area/space/space_area = generated_station_space_area()
	var/list/turfs /*: list(/turf) */ = block(locate(1, 1, z), locate(world.maxx, world.maxy, z))
	for(var/i = 1, i <= length(turfs), i += WIPE_Z_CHUNK)
		wipe_turfs(turfs.Copy(i, min(length(turfs), i + WIPE_Z_CHUNK - 1) + 1), space_area)
		CHECK_TICK
	return TRUE

/// Scan already empty vacuum in groups. A populated turf can own a full
/// machine, inventory and wiring. Give the scheduler control after each.
/// `meter`, when given, records the costliest populated turf (its share of a tick and what it held).
/datum/system/expedition/proc/wipe_next(list/turfs /*: list(/turf) */, first as num, area/space/space_area, datum/expedition_teardown_job/meter = null) as num
	var/last = min(length(turfs), first + WIPE_Z_CHUNK - 1)
	for(var/i in first to last)
		var/turf/T = turfs[i]
		if(istype(T, /turf/space) && T.loc == space_area && !length(contents_of(T)))
			if(meter)
				meter.turfs_skipped++
			continue
		// Retire each product as a unit so nested ammo, organs and other owned parts cannot be observed half removed between steps:
		// every product on the turf goes in one destroy batch (one step), not one batch and one rescan of the turf per product
		// (a shelf of 22 took 130 ms that way).
		var/list/products /*: list(/obj/item) */ = list()
		for(var/obj/holder in contents_of(T))
			if(!istype(holder, /obj/structure/closet) && !istype(holder, /obj/structure/port_display))
				continue
			var/obj/structure/port_display/rack = istype(holder, /obj/structure/port_display) ? holder : null
			for(var/obj/item/product in contents_of(holder))
				if(QDELETED(product))
					continue
				if(rack && (product in rack.goods))
					own_take_member(rack, nameof(rack.goods), product)
				products += product
		if(length(products))
			var/products_started = TICK_USAGE
			qdel_batch(products, null)
			if(meter)
				meter.cost_batch += TICK_USAGE - products_started
			return i
		if(!meter)
			wipe_turfs(list(T), space_area)
			return i + 1
		// A turf holding many things (a stocked room: 8-32, 90-290 ms in one step) loses its objects a few at a time, each group one
		// destroy batch (a thing goes whole, with what it owns and holds), so the slice can stop between groups. The turf's own step
		// below takes what is left (mobs, what the groups spilled) and changes it. A group that frees nothing (a thing refusing its
		// delete) ends the split, and the turf's step goes on as before.
		var/list/objs /*: list(/obj) */ = list()
		for(var/obj/O in contents_of(T))
			if(!QDELETED(O))
				objs += O
		if(length(objs) > WIPE_TURF_GROUP)
			var/held_before = length(contents_of(T))
			var/group_started = TICK_USAGE
			qdel_batch(objs.Copy(1, WIPE_TURF_GROUP + 1), null)
			var/group_cost = TICK_USAGE - group_started
			meter.cost_batch += group_cost
			meter.turf_groups++
			if(group_cost > meter.peak)
				meter.peak = group_cost
				meter.peak_where = "([T.x],[T.y],[T.z]) a group of [WIPE_TURF_GROUP] of the [length(objs)] objects on [T.type]"
			if(length(contents_of(T)) < held_before)
				return i
		var/turf_type = T.type
		var/list/held = contents_of(T)
		var/held_count = length(held)
		var/atom/first_held = held_count ? held[1] : null
		var/first_type = first_held?.type
		var/list/stages_before = list(meter.cost_batch, meter.cost_sweep, meter.cost_change_turf, meter.cost_change_area, GLOB.turf_move_new_ms)
		var/datum/qdel_item/turf_item = garbage_items()[turf_type]
		var/list/phases_before = turf_item?.phase_ms?.Copy()
		var/before = TICK_USAGE
		if(!held_count && meter.retired_in_bulk)
			// No contents to mark, spill or destroy. Keep the turf transaction.
			wipe_turf(T, space_area, meter)
		else
			wipe_turfs(list(T), space_area, meter)
		var/cost = TICK_USAGE - before
		meter.turfs_wiped++
		if(cost * world.tick_lag > EXP_SLOW_STEP_MS)
			log_slow_wipe_step(T, turf_type, held_count, first_type, cost, stages_before, phases_before, meter)
		if(cost > meter.peak)
			meter.peak = cost
			meter.peak_where = "([T.x],[T.y],[T.z]) [turf_type] holding [held_count] thing(s)[first_type ? ", first [first_type]" : ""]"
		return i + 1
	return last + 1

/// A wipe step over EXP_SLOW_STEP_MS: where its time went (the meter's stages, the turf's own destroy by phase, `new` of its successor).
/datum/system/expedition/proc/log_slow_wipe_step(turf/T, turf_type /*: path */, held_count as num, first_type /*: path|null */, cost as num, list/stages_before /*: list(num) */, list/phases_before /*: list(num)|null */, datum/expedition_teardown_job/meter) as null
	var/ms = world.tick_lag
	var/list/stages_now = list(meter.cost_batch, meter.cost_sweep, meter.cost_change_turf, meter.cost_change_area, GLOB.turf_move_new_ms)
	var/list/parts = list()
	parts += "contents destroy [round((stages_now[1] - stages_before[1]) * ms, 0.1)]"
	parts += "sweep [round((stages_now[2] - stages_before[2]) * ms, 0.1)]"
	parts += "ChangeTurf [round((stages_now[3] - stages_before[3]) * ms, 0.1)]"
	parts += "ChangeArea [round((stages_now[4] - stages_before[4]) * ms, 0.1)]"
	parts += "new turf [round(stages_now[5] - stages_before[5], 0.1)]"
	var/datum/qdel_item/turf_item = garbage_items()[turf_type]
	var/list/phase_parts = list()
	for(var/phase in 1 to min(LIFECYCLE_PHASE_COUNT, length(turf_item?.phase_ms)))
		var/spent_ms = (turf_item.phase_ms[phase] || 0) - (phases_before ? (phases_before[phase] || 0) : 0)
		if(spent_ms >= 1)
			phase_parts += "[LIFECYCLE_PHASE_NAME(phase)] [round(spent_ms, 0.1)]"
	log_world("Expedition: slow wipe step [round(cost * ms, 0.1)] ms at ([T.x],[T.y],[T.z]) [turf_type] holding [held_count][first_type ? " (first [first_type])" : ""]: [jointext(parts, ", ")] ms; its destroy by phase: [length(phase_parts) ? jointext(phase_parts, ", ") : "none over 1 ms"].")

/// Clear the batch and any contents that would spill, preserving protected mobs.
/datum/system/expedition/proc/wipe_turfs(list/turfs /*: list(/turf) */, area/space/space_area, datum/expedition_teardown_job/meter = null) as null
	var/before = TICK_USAGE
	qdel_batch(null, turfs)
	if(meter)
		meter.cost_batch += TICK_USAGE - before
	for(var/turf/T as anything in turfs)
		wipe_turf(T, space_area, meter)

/// Clears one turf of a released site back to vacuum, sparing protected mobs.
/datum/system/expedition/proc/wipe_turf(turf/T, area/space/space_area, datum/expedition_teardown_job/meter = null) as null
	var/before = TICK_USAGE
	// Deleting a closet or crate spills what it holds onto the turf (its
	// drop policy), so sweep again until only protected mobs are left.
	for(var/pass in 1 to 8)
		var/list/doomed /*: list(/atom/movable) */ = list()
		for(var/atom/movable/AM in contents_of(T))
			if(ismob(AM))
				var/mob/M = AM
				if(mob_is_protected(M))
					continue
			doomed += AM
		if(!length(doomed))
			break
		for(var/atom/movable/AM as anything in doomed)
			if(!QDELETED(AM))
				spent(AM)
	if(meter)
		meter.cost_sweep += TICK_USAGE - before
		before = TICK_USAGE
	if(!istype(T, /turf/space))
		T.ChangeTurf(/turf/space, tell_universe = FALSE)
		if(meter)
			meter.turfs_changed++
			meter.cost_change_turf += TICK_USAGE - before
			before = TICK_USAGE
	if(T.loc != space_area && meter)
		meter.areas_changed++
	ChangeArea(T, space_area)
	if(meter)
		meter.cost_change_area += TICK_USAGE - before
	// What is still here after the sweep outlives the level's reuse: say what and who owns it.
	for(var/atom/movable/AM in contents_of(T))
		var/mob/M = ismob(AM) ? AM : null
		if(M && mob_is_protected(M))
			continue
		var/datum/holder = owner_of(AM)
		log_world("Expedition: wipe left [AM.type] at ([T.x],[T.y],[T.z]) (deleted [QDELETED(AM) ? "yes" : "no"], owner [holder ? "[holder.type].[owner_slot_of(AM)]" : "none"]).")

// ---- Helpers --------------------------------------------------------------

/datum/system/expedition/proc/players_at_site(datum/expedition_site/site) as num
	var/count = 0
	for(var/z in site.deck_levels || list(site.z_level))
		count += players_on_z(z)
	return count

/datum/system/expedition/proc/players_on_z(z as num) as num
	var/count = 0
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(M.z == z)
			count++
	return count

/// The expedition service (a world-service singleton; not held in a var).
/datum/expedition_teardown_job/proc/controller() as /datum/system/expedition
	return SSexpedition

/// The site being torn down (owned by the job).
/datum/expedition_teardown_job/proc/site() as /datum/expedition_site
	return site

/// Work while any site is live, or a station's levels wait on a protected occupant.
/datum/system/expedition/proc/has_work() as num
	return length(sites) || stations_blocked()

/datum/system/expedition/stat_entry(msg as text)
	return "[..()]Stations:[length(stations)] Sites:[length(sites)] Free z:[length(free_z)] Teardown:[length(teardown_z)]"


// Only the publisher joins aligned landings after all physical floors are ready.
/obj/structure/ladder/expedition
	name = "escape ladder"

/obj/structure/ladder/expedition/attempt_connection()
	return

/obj/structure/ladder/expedition/freight
	name = "freight elevator"
	icon = 'icons/turf/shuttle_parts.dmi'
	desc = "A powered one-deck cargo platform. Pull cargo onto it to ride together. Use the escape ladder during an outage."

/obj/structure/ladder/expedition/freight/draw(datum/look/look)
	..()
	look.state("platform")

/obj/structure/ladder/expedition/climb_done(datum/act/op/A)
	var/obj/structure/ladder/endpoint = A.arg("target_ladder")
	if(QDELETED(endpoint) || (endpoint != target_up && endpoint != target_down))
		return
	var/turf/destination = get_turf(endpoint)
	// The landing is the turf over or under this one through the deck links (a deck above need not be the next level).
	if(!destination || destination.density || (destination != GetAbove(src) && destination != GetBelow(src)))
		return
	if(istype(src, /obj/structure/ladder/expedition/freight) && (!get_area(src)?.powered(EQUIP) || !get_area(destination)?.powered(EQUIP)))
		to_chat(A.actor, span_warning("The freight elevator has no power. Use the escape ladder."))
		return
	var/mob/living/operator = A.actor
	var/atom/movable/load
	if(istype(src, /obj/structure/ladder/expedition/freight) && istype(operator))
		load = operator.pulling_target()
		if(load && (load.anchored || !isturf(load.loc) || !exterior_deck_within(operator, load, 1)))
			load = null
	if(load)
		for(var/atom/blocker in turf_contents_of_type(destination, /atom))
			if(!blocker.CanPass(load, load.loc, 1.5, 0))
				to_chat(operator, span_notice("The cargo landing is blocked."))
				return
	..()
	if(!QDELETED(load) && operator.loc == destination)
		load.forceMove(destination)

/datum/system/expedition/proc/link_decks(datum/expedition_site/root) as null
	var/list/levels = root.deck_levels
	for(var/shaft in list("freight", "ladder"))
		var/obj/structure/ladder/previous
		for(var/i = 1, i <= length(levels), i++)
			var/datum/expedition_site/member = i == 1 ? root : site_on_level(levels[i])
			var/list/pad /*: list(num) */ = member.station_spec.workplace_anchors[shaft]
			var/turf/T = member.station_materialization.world_turf(pad[1], pad[2])
			var/obj/structure/ladder/endpoint = shaft == "freight" ? new /obj/structure/ladder/expedition/freight(T) : new /obj/structure/ladder/expedition(T)
			member.station_materialization.register_furnishing(endpoint)
			endpoint.set_allowed_directions((i > 1 ? DOWN : 0) | (i < length(levels) ? UP : 0))
			endpoint.name = "[initial(endpoint.name)] (deck [i] of [length(levels)])"
			// The deck above is the linked deck (SSmapping.link_decks()), whatever its level number.
			if(previous && SSmapping.vertical_turf(get_turf(previous), UP) == get_turf(endpoint))
				rel_set(endpoint, nameof(endpoint.target_down), previous)
			else if(previous)
				log_world("Expedition: [shaft] of deck [i] at ([endpoint.x],[endpoint.y],[endpoint.z]) is not over deck [i - 1]'s at ([previous.x],[previous.y],[previous.z]); left unjoined.")
			previous = endpoint
	log_world("Expedition: linked [length(levels)] decks in order [json_encode(levels)] for [root.name].")

/// Background production and consumption pull prices back towards equilibrium.
/datum/system/expedition/proc/settle_freight(dt as num) as num
	for(var/sku in freight_balance?.Copy())
		var/balance = freight_balance[sku]
		if(abs(balance) <= 1)
			LAZYREMOVE(freight_balance, sku)
		else
			freight_balance[sku] = balance + (balance > 0 ? -1 : 1)
	return STEP_DONE

/datum/persistent/expedition_freight
	name = "expedition_freight"
	var/load_failed = FALSE as num

/datum/persistent/expedition_freight/load_saved()
	if(CONFIG_GET(flag/persistence_disabled) || world.params["unit-tests-file"] || !fexists(filename))
		return
	var/list/archive = safe_json_decode(file2text(filename))
	if(!islist(archive))
		load_failed = TRUE
		log_world("Expedition: unreadable freight ledger, retaining [filename]")
		return
	for(var/sku in archive)
		if(!istext(sku) || !isnum(archive[sku]) || !workplace_supply_type(sku))
			load_failed = TRUE
			continue
		SSexpedition.record_trade(sku, archive[sku])

/datum/persistent/expedition_freight/Shutdown()
	if(CONFIG_GET(flag/persistence_disabled) || world.params["unit-tests-file"] || load_failed || !SSexpedition)
		return
	rustg_file_write(json_encode(SSexpedition.freight_balance || list()), filename)
