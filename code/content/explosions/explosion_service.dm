// The explosion system (was SSexplosions). explosion() queues blasts here and wakes explosion_step, which prepares and
// resolves each explosion epoch every 0.5 s, resuming the next tick when a phase runs over budget.
// The work item parks when the epoch is done.
SYSTEM_DEF(explosions)
	name = "Explosions"
	periodic_runlevels = RUNLEVEL_GAME | RUNLEVEL_POSTGAME
	/// An explosion epoch is in progress (was the subsystem's can_fire).
	var/awake = FALSE as num
	/// TRUE while an epoch step that ran over budget waits to resume.
	VAR_PRIVATE/epoch_resuming = FALSE as num
	VAR_PRIVATE/commit_yielded = FALSE as num
	VAR_PRIVATE/commit_wait_started = 0 as num
	VAR_PRIVATE/epoch_slices = 0 as num
	VAR_PRIVATE/epoch_slice_ms = 0 as num
	VAR_PRIVATE/epoch_teardown_ms = 0 as num

	VAR_PRIVATE/resolve_explosions = FALSE as num
	VAR_PRIVATE/list/currentrun = null //: list(/turf = list(num))
	VAR_PRIVATE/list/currentrun_keys = null //: list(/turf)
	VAR_PRIVATE/currentrun_index = 1 as num
	VAR_PRIVATE/list/currentsignals = null //: list(/turf = list(num))
	VAR_PRIVATE/list/current_signal_keys = null //: list(/turf)
	VAR_PRIVATE/current_signal_index = 1 as num
	VAR_PRIVATE/list/pending_explosions = list() //: list(/turf = list(num))
	VAR_PRIVATE/list/resolving_explosions = list() //: list(/turf = list(num))
	VAR_PRIVATE/list/explosion_signals = list() //: list(/turf = list(num))
	VAR_PRIVATE/list/pending_sound_events = list() //: list(/turf = tuple(/turf,num,num,num,num))
	VAR_PRIVATE/atmos_topology_batch_open = FALSE as num
	/// What closing the last epoch's batches cost, ms: pipenets, power, contracts (see suspend_and_invoke_deferred_subsystems()).
	VAR_PRIVATE/list/last_commit_ms //: list(text = num)
	VAR_PRIVATE/epoch_started_at = 0 as num
	VAR_PRIVATE/epoch_prepare_ms = 0 as num
	VAR_PRIVATE/epoch_resolve_ms = 0 as num
	VAR_PRIVATE/epoch_turfs_prepared = 0 as num
	VAR_PRIVATE/epoch_turfs_resolved = 0 as num
	VAR_PRIVATE/epoch_submissions = 0 as num
	VAR_PRIVATE/epoch_visuals = 0 as num
	VAR_PRIVATE/last_epoch_ms = 0 as num
	/// Epoch-wide blast batches (damage.md §7): type -> list of atoms. Turfs
	/// collect strongest severity first; atoms receive their packets only after
	/// all turf transformations complete, one type batch at a time.
	VAR_PRIVATE/list/blast_batches = list() //: list(path = list(path|/atom/movable|null))
	/// Every batch (a list of atoms) in the order it was opened. A type whose
	/// batch is already delivered opens a new one (contents spilled late).
	VAR_PRIVATE/list/blast_batch_order = list() //: list(list(path|/atom/movable|null))
	// A checked hit can resume a generic spray before taking the next atom.
	// Value rows only, so a turf replacement never strands a reference.
	VAR_PRIVATE/list/blast_fragments = list() //: list(tuple(num,num,num,path,list(num),num,num)|null)
	VAR_PRIVATE/blast_fragment_index = 1 as num
	VAR_PRIVATE/collect_fragments = FALSE as num
	VAR_PRIVATE/blast_batch_type_index = 1 as num
	VAR_PRIVATE/blast_batch_atom_index = 2 as num
	/// Most atoms that receive a blast packet in one fire(); the rest resume next fire.
	var/blast_batch_budget = 1024 as num
	VAR_PRIVATE/epoch_blast_batches = 0 as num
	/// Atoms may move between affected turfs or be reached by several nested cell
	/// blasts. Strongest-first resolution plus this epoch set guarantees one
	/// ex_act per atom instead of repeatedly destroying the same ownership graph.
	/// Keyed by the atom's handle_of(), so the map never keeps a deleted atom alive.
	VAR_PRIVATE/alist/resolved_atoms = alist() //: alist(num|text|null = num)
	VAR_PRIVATE/epoch_atoms_resolved = 0 as num
	VAR_PRIVATE/epoch_atoms_deduplicated = 0 as num
	/// Changed turfs (turf -> TRUE, in insertion order). Turfs are changed in
	/// place, so the ref itself is the key; no coordinate strings.
	VAR_PRIVATE/list/deferred_turf_updates = list() //: list(/turf = num)
	VAR_PRIVATE/deferred_turf_update_index = 1 as num
	/// Changed turfs and their neighbours, for one appearance update each.
	VAR_PRIVATE/list/deferred_appearance_updates = list() //: list(/turf = num)
	/// Atoms this epoch destroyed through batched destroy.
	var/epoch_batched_destroys = 0 as num
	VAR_PRIVATE/deferred_appearance_update_index = 1 as num
	/// Lattices that asked for a redraw while the epoch resolved (handle_of(lattice) -> TRUE): each is drawn once when the resolve flushes, instead of
	/// one timer per request (code/content/structures/lattice.dm). A flush moves them into `deferred_lattice_run` (handles, in request order).
	VAR_PRIVATE/alist/deferred_lattices = alist() //: alist(num|text|null = num)
	VAR_PRIVATE/list/deferred_lattice_run = list() //: list(num|text|null)
	VAR_PRIVATE/deferred_lattice_index = 1 as num
	/// Redraw requests the epoch took, and how many of them named a lattice that was already queued (diagnostics).
	var/epoch_lattice_redraws_asked = 0 as num
	var/epoch_lattice_redraws_coalesced = 0 as num
	VAR_PRIVATE/epoch_lattices_drawn = 0 as num
	VAR_PRIVATE/bulk_resolution_active = FALSE as num
	VAR_PRIVATE/list/explosion_resistance_cache = list() //: list(/turf = num|null)
	VAR_PRIVATE/epoch_atom_collect_ms = 0 as num
	VAR_PRIVATE/epoch_atom_resolve_ms = 0 as num
	/// Optional low-rate concrete-type timing, enabled by destructive benchmarks.
	var/profile_atom_types = FALSE as num
	VAR_PRIVATE/atom_profile_index = 0 as num
	VAR_PRIVATE/atom_profile_stride = 16 as num
	VAR_PRIVATE/list/atom_profile_cost = list() //: list(text = num)
	VAR_PRIVATE/list/atom_profile_calls = list() //: list(text = num)
	/// EXPLOSION_SLOW lines logged this epoch (single work items over EXPLOSION_SLOW_ITEM_MS), capped per epoch.
	VAR_PRIVATE/epoch_slow_logged = 0 as num

#define EXPLOSION_SLOW_ITEM_MS 15
#define EXPLOSION_SLOW_LOG_CAP 40
// The collecting scope pays for teardown after delivery. Keep headroom
// for that synchronous work even if the packets themselves were cheap.
#define BLAST_SLICE_TICK_SHARE 30
#define BLAST_SLICE_DESTROYS 6
#define BLAST_COMMIT_PRIOR_SHARE 10

/// Logs one work item of an epoch that alone cost more than EXPLOSION_SLOW_ITEM_MS: a single item no tick check can split.
/datum/system/explosions/proc/trace_slow_item(what as text, started as num) as null
	var/ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	if(ms < EXPLOSION_SLOW_ITEM_MS || epoch_slow_logged >= EXPLOSION_SLOW_LOG_CAP)
		return
	epoch_slow_logged++
	log_runtime("EXPLOSION_SLOW [round(ms, 0.1)] ms: [what]")

/datum/system/explosions/proc/has_work() as num
	return awake

/datum/system/explosions/stat_entry(msg as text)
	var/meme = ""
	switch(length(resolving_explosions))
		if(0 to 10000) meme = ""
		if(10000 to 15000) meme = "- HEAVY LOAD"
		if(15000 to 20000) meme = "- EXTREME LOAD"
		if(20000 to 25000) meme = "- I STILL FUNCTION"
		if(25000 to 30000) meme = "- WANNA BET?"
		if(30000 to INFINITY) meme = "- CALL /abort() TO FORCE END"
	var/remaining = max(0, LAZYLEN(currentrun_keys) - currentrun_index + 1)
	return "[..()]E:[epoch_submissions] P:[length(pending_explosions)] R:[length(resolving_explosions)] CR:[remaining] [resolve_explosions ? "RESOLVE" : remaining ? "PREP" : "IDLE"] last:[round(last_epoch_ms, 0.1)]ms prep:[round(epoch_prepare_ms, 0.1)]ms resolve:[round(epoch_resolve_ms, 0.1)]ms [meme]"

/datum/system/explosions/proc/gotosleep() as null
	awake = FALSE

/datum/system/explosions/reactions()
	. = ..()
	. += work_every(0.5 SECONDS, PROC_REF(explosion_step), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/// One kernel run of an epoch: yields when a phase ran over budget (it resumes next tick), parks once the epoch is done.
/datum/system/explosions/proc/explosion_step(dt as num) as num
	// Phase R can revisit a yielded phase P item in the same tick. An
	// atomic topology publish needs a fresh tick, not just a new call.
	if(commit_yielded && ELAPSED(src, commit_wait_started, CLOCK_WORLD) == 0)
		return STEP_YIELD
	var/step_started = TICK_USAGE_REAL
	var/done = step_epoch(epoch_resuming)
	epoch_slices++
	epoch_slice_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - step_started)
	if(TICK_DELTA_TO_MS(TICK_USAGE_REAL - step_started) >= EXPLOSION_SLOW_ITEM_MS)
		trace_slow_item("whole step (resolve=[resolve_explosions], turf [currentrun_index]/[LAZYLEN(currentrun_keys)], done=[done])", step_started)
	epoch_resuming = !done
	if(!done)
		return STEP_YIELD
	return has_work() ? STEP_DONE : STEP_PARK

/// Called after an explosion happened : (epicenter, devastation_range, heavy_impact_range, light_impact_range, took, orig_dev_range, orig_heavy_range, orig_light_range)
ACTION(world_explosion, turf/epicenter, devastation_range as num, heavy_impact_range as num, light_impact_range as num, took as num, FIXED, notice = /datum/notice/world_explosion)

/// Returns FALSE when a phase ran over the tick budget (the step resumes next tick), TRUE otherwise.
/datum/system/explosions/proc/step_epoch(resumed as num) as num
	// Build both queues. The first one gets the explosion power in each turf
	// The second queue applies that explosion power to all turfs and objects in them
	if(!resumed)
		dispatch_sound_events()
		if(resolve_explosions && currentrun_index > LAZYLEN(currentrun_keys))
			end_resolve()
		if(!resolve_explosions)
			// Setup the explosion buffer!
			load_currentrun(pending_explosions)
			currentsignals = explosion_signals.Copy()
			pending_explosions.Cut()
			explosion_signals.Cut()
	if(currentrun_index > LAZYLEN(currentrun_keys) && !resolve_explosions) // Wait till we're useful if we have nothing to do!
		// Sleeping ends the epoch, so it closes the batches wake_and_defer_subsystem_updates() opened.
		// An epoch whose resolve finished in a step that then yielded (TICK_CHECK in the signal pass)
		// lands here on its next step, not on the finish path below; a plain gotosleep() left the
		// contract batch open, so every later contract fact stayed queued until the next explosion.
		suspend_and_invoke_deferred_subsystems()
		return TRUE

	// The heavy lifting part...
	var/slice_started = TICK_USAGE
	var/profile_resolve_phase = resolve_explosions
	var/phase_profile_start = TICK_USAGE
	while(currentrun_index <= length(currentrun_keys))
		// Lets handle list management here instead of in each proc
		// get the first key of the current run, use the key to get the
		// data, use the data, than discard it from the list using the key!
		var/key = currentrun_keys[currentrun_index]
		var/entry_complete = TRUE
		var/item_started = TICK_USAGE_REAL
		if(resolve_explosions)
			entry_complete = fire_resolve_explosions(currentrun[key])
			if(entry_complete)
				epoch_turfs_resolved++
		else
			fire_prepare_explosions(currentrun[key])
			epoch_turfs_prepared++
		var/turf/traced_turf = key
		if(TICK_DELTA_TO_MS(TICK_USAGE_REAL - item_started) >= EXPLOSION_SLOW_ITEM_MS)
			trace_slow_item("[resolve_explosions ? "resolve" : "prepare"] turf [traced_turf] ([traced_turf.type]) at [traced_turf.x],[traced_turf.y],[traced_turf.z]", item_started)
		if(entry_complete)
			currentrun_index++
		else
			record_turf_phase_cost(profile_resolve_phase, phase_profile_start)
			return TRUE

		// Check if we move on to final resolution
		if(currentrun_index > length(currentrun_keys))
			if(!resolve_explosions)
				start_resolve()
				load_currentrun(resolving_explosions, TRUE)
				resolving_explosions.Cut()
				record_turf_phase_cost(profile_resolve_phase, phase_profile_start)
				return TRUE
			break // In resolution mode, break into final res ahead

		if(TICK_CHECK)
			record_turf_phase_cost(profile_resolve_phase, phase_profile_start)
			return FALSE
	record_turf_phase_cost(profile_resolve_phase, phase_profile_start)

	// Out of budget: yield (FALSE), so the lane resumes this phase next tick. Returning TRUE ended the
	// step, and the next fresh step saw the run finished, called end_resolve() and went to sleep:
	// the queued blast batches were never delivered and the epoch's deferred batches never closed.
	if(resolve_explosions && !deliver_blast_batches())
		return FALSE
	if(resolve_explosions && !flush_deferred_turf_updates())
		return FALSE

	// Finalization is resumable too. A cascade can contain thousands of nested
	// submissions; emitting every global signal in one call used to defeat the
	// carefully bounded turf/atom phases above.
	if(!current_signal_keys)
		current_signal_keys = list()
		for(var/signal_key in currentsignals)
			LAZYADD(current_signal_keys, signal_key)
		current_signal_index = 1
	while(current_signal_index <= length(current_signal_keys))
		var/signal_key = current_signal_keys[current_signal_index++]
		var/list/time_dat /*: list(num) */ = currentsignals[signal_key]
		var/turf/epicenter = locate(time_dat[1],time_dat[2],time_dat[3])
		if(!epicenter)
			continue
		var/z_transfer			= time_dat[8]
		if(z_transfer != (UP|DOWN)) // Only the initial explosion in a multiz explosion transfers both up and down!
			continue
		var/devastation_range 	= time_dat[4]
		var/heavy_impact_range 	= time_dat[5]
		var/light_impact_range 	= time_dat[6]
		var/took 				= (world.time - time_dat[7]) / (1 SECOND) // Horrifyingly, this has always been server performance dependant. Should really only be used for cosmetic stuff.
		var/publish_started = TICK_USAGE_REAL
		PUBLISH(WORLD_NOTICE_BUS, world_explosion, epicenter = epicenter, devastation_range = devastation_range, heavy_impact_range = heavy_impact_range, light_impact_range = light_impact_range, took = took)
		if(TICK_DELTA_TO_MS(TICK_USAGE_REAL - publish_started) >= EXPLOSION_SLOW_ITEM_MS)
			trace_slow_item("world_explosion notice", publish_started)
		if(TICK_CHECK)
			return FALSE
	// Profiling sorts every affected type and emits up to 25 records.
	// Charge it before reserving commit headroom and never repeat on resume.
	if(!commit_yielded && !length(pending_explosions))
		dump_atom_profile()
	// Keep the completed signal cursor until the last atomic publish can
	// start a fresh slice. Only charge work done by this invocation, so a
	// busy lane cannot keep postponing a ready commit.
	if(!commit_yielded && !length(pending_explosions) && atmos_topology_batch_open && TICK_USAGE - slice_started >= BLAST_COMMIT_PRIOR_SHARE)
		STAMP(src, commit_wait_started, CLOCK_WORLD)
		commit_yielded = TRUE
		return FALSE
	commit_yielded = FALSE
	currentsignals.Cut()
	current_signal_keys = null
	current_signal_index = 1

	// return to setup mode... Unless...
	end_resolve()
	if(!length(pending_explosions))
		last_epoch_ms = (REALTIMEOFDAY - epoch_started_at) * 100
		log_runtime("EXPLOSION_PROFILE [json_encode(performance_diagnostics())]")
		suspend_and_invoke_deferred_subsystems()
	return TRUE

/datum/system/explosions/proc/record_turf_phase_cost(resolve_phase as num, profile_start as num) as null
	if(resolve_phase)
		epoch_resolve_ms += TICK_DELTA_TO_MS(TICK_USAGE - profile_start)
	else
		epoch_prepare_ms += TICK_DELTA_TO_MS(TICK_USAGE - profile_start)

/datum/system/explosions/proc/load_currentrun(list/source /*: list(/turf = list(num)) */, strongest_first = FALSE as num) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	currentrun = source.Copy()
	currentrun_keys = list()
	if(strongest_first)
		var/list/high /*: list(/turf) */ = list()
		var/list/medium /*: list(/turf) */ = list()
		var/list/low /*: list(/turf) */ = list()
		for(var/key in source)
			var/list/data /*: list(num) */ = source[key]
			var/ratio = data[4] / max(3, data[5] / 3)
			if(ratio >= 2.5)
				high += key
			else if(ratio >= 1.5)
				medium += key
			else
				low += key
		currentrun_keys = high + medium + low
	else
		for(var/key in source)
			LAZYADD(currentrun_keys, key)
	currentrun_index = 1

/datum/system/explosions/proc/dispatch_sound_events() as null
	if(!length(pending_sound_events))
		return
	// One perceptual event per listener and subsystem slice. Cascading cells no
	// longer perform two complete player-list scans apiece or layer hundreds of
	// identical sounds; each player hears the strongest/closest queued blast.
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		var/list/best
		var/best_score = -INFINITY
		var/best_distance = INFINITY
		for(var/key in pending_sound_events)
			var/list/event = pending_sound_events[key]
			var/turf/epicenter = event[1]
			if(!epicenter || epicenter.z != M.z)
				continue
			var/distance = get_dist(get_turf(M), epicenter)
			var/score = event[2] * 20 + event[3] * 5 + event[4] - distance
			if(score > best_score)
				best = event
				best_score = score
				best_distance = distance
		if(!best)
			continue
		var/turf/epicenter = best[1]
		var/max_range = max(best[2], best[3], best[4], best[5])
		var/far_dist = best[3] * 5 + best[2] * 20
		if(best_distance <= round(max_range + world.view - 2, 1))
			M.playsound_local(epicenter, get_sfx(SFX_EXPLOSION), 100, TRUE, get_rand_frequency(), falloff = 5)
			if(isliving(M))
				var/mob/living/living_listener = M
				living_listener.deaf_loop.start()
		else if(best_distance <= far_dist || !istype(M.loc, /turf/space))
			var/far_volume = CLAMP(far_dist, 30, 50) + (best_distance <= far_dist * 0.5 ? 50 : 0)
			M.playsound_local(epicenter, 'sound/effects/explosionfar.ogg', far_volume, TRUE, get_rand_frequency(), falloff = 5)
	pending_sound_events.Cut()

/datum/system/explosions/proc/fire_prepare_explosions(list/data /*: list(num) */) as null
	var/pwr = data[4]
	var/direction = data[5]
	var/starting_power = data[6]
	if(pwr <= 0)
		return
	//This step handles the gathering of turfs which will be ex_act() -ed in the next step. It also ensures each turf gets the maximum possible amount of power dealt to it.
	var/turf/epicenter = locate(data[1],data[2],data[3])
	if(!epicenter)
		return
	var/list/res_explo /*: list(num) */ = resolving_explosions[epicenter] // check if this has already resolved
	if(res_explo && res_explo[4] >= pwr)
		return
	if(direction)
		//This is the amount of power that will be spread to the tile in the direction of the blast, subtracted from everything blocking it in the turf!
		var/spread_power = pwr - cached_explosion_resistance(epicenter)
		if(spread_power > 0)
			// Fan outward from the original explosion. On a level of a live exterior route a step crosses a page seam onto the canonical
			// neighbour's live turf, as onto ordinary floor (exterior_get_step(): a page that is not resident is no cell, and is never leased
			// for a blast); everywhere else it is get_step(), checked once here.
			var/routed = length(GLOB.exterior_route_levels)
			var/turf/T = routed ? exterior_get_step(epicenter, direction) : get_step(epicenter, direction)
			if(T)
				append_currentrun(T,spread_power,direction,starting_power)
				T = routed ? exterior_get_step(epicenter, turn(direction,90)) : get_step(epicenter, turn(direction,90))
				if(T)
					append_currentrun(T,spread_power,direction,starting_power)
				T = routed ? exterior_get_step(epicenter, turn(direction,-90)) : get_step(epicenter, turn(direction,-90))
				if(T)
					append_currentrun(T,spread_power,direction,starting_power)
			// Make these feel a little more flashy
			if(epoch_visuals < 64 && spread_power > 3 && spread_power < GLOB.max_explosion_range && prob(6)) // bombs above maxcap are probably badmins, lets not make 10000 effects
				epoch_visuals++
				if(prob(30))
					var/datum/effect/effect/system/smoke_spread/S = new/datum/effect/effect/system/smoke_spread()
					S.set_up(2,0,epicenter,direction)
					S.start()
				else
					var/datum/effect/system/expl_particles/P = new/datum/effect/system/expl_particles()
					P.set_up(2,epicenter,direction)
					P.start()
	// Build the final explosion list, will be processed when we get to final resolution
	finalize_explosion(epicenter,pwr,starting_power)

/datum/system/explosions/proc/fire_resolve_explosions(list/data /*: list(num) */) as num
	var/pwr = data[4]
	var/starting_power = data[5]
	if(pwr <= 0)
		return
	var/turf/T = locate(data[1],data[2],data[3])
	if(!T)
		return TRUE
	//Wow severity looks confusing to calculate... Fret not, I didn't leave you with any additional instructions or help. (just kidding, see the line under the calculation)
	var/severity = 4 - round(max(min( 3, ((pwr - T.explosion_resistance) / (max(3,(starting_power/3)))) ) ,1), 1)								//sanity			effective power on tile				divided by either 3 or one third the total explosion power
							//															One third because there are three power levels and I
							//															want each one to take up a third of the crater
	var/collect_start = TICK_USAGE
	FOR_CONTENTS(var/atom/movable/AM as anything, T)
		queue_blast(AM, severity)
	epoch_atom_collect_ms += TICK_DELTA_TO_MS(TICK_USAGE - collect_start)
	T.ex_act(severity)
	return TRUE

/datum/system/explosions/proc/deliver_blast_batches_collected(budget as num, tick_checked as num) as num
	PRIVATE_PROC(TRUE)
	var/profile_start = TICK_USAGE
	var/delivered = 0
	while(blast_batch_type_index <= length(blast_batch_order))
		var/list/batch /*: list(/atom/movable|null|path) */ = blast_batch_order[blast_batch_type_index]
		while(length(blast_fragments) || blast_batch_atom_index <= length(batch))
			if(delivered >= budget || (tick_checked && (TICK_CHECK || TICK_USAGE - profile_start >= BLAST_SLICE_TICK_SHARE || (delivered && length(GLOB.destroy_collecting?.collected) >= BLAST_SLICE_DESTROYS))))
				epoch_atom_resolve_ms += TICK_DELTA_TO_MS(TICK_USAGE - profile_start)
				return FALSE
			if(length(blast_fragments))
				// Advance before delivery so fragments appended by callbacks remain FIFO.
				var/list/piece /*: list(list(num)|num|path) */ = blast_fragments[blast_fragment_index]
				blast_fragments[blast_fragment_index++] = null
				if(blast_fragment_index > length(blast_fragments))
					blast_fragments.Cut()
					blast_fragment_index = 1
				var/turf/site = locate(piece[1], piece[2], piece[3])
				if(site)
					spray_gib(site, piece[4], piece[5], null, null, null, piece[6], TIME_NOW(CLOCK_WORLD) - piece[7])
				continue
			if(blast_batch_atom_index == 2)
				epoch_blast_batches++
			var/atom/movable/AM = batch[blast_batch_atom_index++]
			delivered++
			if(!AM || QDELETED(AM))
				continue
			var/severity = resolved_atoms[handle_of(AM)]
			if(!severity)
				continue
			var/contents_severity = length(AM.contents) ? explosion_contents_severity_of(AM, severity) : 0
			if(contents_severity)
				FOR_CONTENTS(var/atom/movable/inner as anything, AM)
					queue_blast(inner, contents_severity)
			epoch_atoms_resolved++
			atom_profile_index++
			if(profile_atom_types && !(atom_profile_index % atom_profile_stride))
				var/atom_type = "[AM.type]"
				var/atom_started = TICK_USAGE
				var/real_started = TICK_USAGE_REAL
				AM.ex_act(severity)
				atom_profile_cost[atom_type] += TICK_DELTA_TO_MS(TICK_USAGE - atom_started) * atom_profile_stride
				if(TICK_DELTA_TO_MS(TICK_USAGE_REAL - real_started) >= EXPLOSION_SLOW_ITEM_MS)
					trace_slow_item("atom [atom_type] severity [severity]", real_started)
				atom_profile_calls[atom_type] += atom_profile_stride
			else
				var/atom_started = TICK_USAGE_REAL
				AM.ex_act(severity)
				if(TICK_DELTA_TO_MS(TICK_USAGE_REAL - atom_started) >= EXPLOSION_SLOW_ITEM_MS)
					trace_slow_item("atom [AM.type] severity [severity]", atom_started)
		// Later atoms of this type (spilled contents) open a fresh batch.
		var/batch_type = batch[1]
		if(blast_batches[batch_type] == batch)
			blast_batches -= batch_type
		blast_batch_type_index++
		blast_batch_atom_index = 2
	epoch_atom_resolve_ms += TICK_DELTA_TO_MS(TICK_USAGE - profile_start)
	clear_blast_batches()
	return TRUE

/datum/system/explosions/proc/clear_blast_batches() as null
	blast_batches.Cut()
	blast_batch_order.Cut()
	blast_fragments.Cut()
	blast_fragment_index = 1
	blast_batch_type_index = 1
	blast_batch_atom_index = 2
	resolved_atoms.Cut()

/datum/system/explosions/proc/dump_atom_profile() as null
	if(!profile_atom_types || !length(atom_profile_cost))
		return
	var/list/sorted_cost /*: list(text = num) */ = atom_profile_cost.Copy()
	sortTim(sorted_cost, /proc/cmp_numeric_desc, TRUE)
	var/rank = 0
	for(var/atom_type in sorted_cost)
		log_runtime("EXPLOSION_ATOM_PROFILE type=[atom_type] estimated_cost_ms=[round(atom_profile_cost[atom_type], 0.01)] estimated_calls=[atom_profile_calls[atom_type]] stride=[atom_profile_stride]")
		if(++rank >= 25)
			break

/datum/system/explosions/proc/cached_explosion_resistance(turf/T) as num
	. = explosion_resistance_cache[T]
	if(!isnull(.))
		return
	. = T.explosion_resistance
	FOR_CONTENTS(var/obj/O, T)
		. += rules_of(O).explosion_resistance
	explosion_resistance_cache[T] = .

/datum/system/explosions/proc/start_resolve() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	resolve_explosions = TRUE
	bulk_resolution_active = TRUE
	adjacency_hold_begin() // neighbour joins recompute once per member when the resolve flushes (flush_deferred_turf_updates())

/datum/system/explosions/proc/end_resolve() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	resolve_explosions = FALSE
	bulk_resolution_active = FALSE
	adjacency_hold_drain(FALSE) // normally drained by flush_deferred_turf_updates(); never leave a hold open past the resolve
	flush_deferred_lattices(FALSE) // likewise: a redraw asked after the flush (or an aborted resolve) never waits for a resolve that is over

/datum/system/explosions/proc/flush_deferred_turf_updates() as num
	while(deferred_turf_update_index <= length(deferred_turf_updates))
		var/turf/T = deferred_turf_updates[deferred_turf_update_index++]
		var/change_started = TICK_USAGE_REAL
		T?.finalize_explosion_deferred_change(FALSE)
		if(TICK_DELTA_TO_MS(TICK_USAGE_REAL - change_started) >= EXPLOSION_SLOW_ITEM_MS)
			trace_slow_item("deferred change [T?.type]", change_started)
		if(TICK_CHECK)
			return FALSE
	deferred_turf_updates.Cut()
	deferred_turf_update_index = 1
	while(deferred_appearance_update_index <= length(deferred_appearance_updates))
		var/turf/T = deferred_appearance_updates[deferred_appearance_update_index++]
		T?.finalize_explosion_deferred_appearance()
		if(TICK_CHECK)
			return FALSE
	deferred_appearance_updates.Cut()
	deferred_appearance_update_index = 1
	if(!flush_deferred_lattices())
		return FALSE
	// Last: the turf updates above may ask neighbours to recompute too, and each held member recomputes once with the crater final.
	if(!adjacency_hold_drain())
		return FALSE
	return TRUE

/datum/system/explosions/proc/suspend_and_invoke_deferred_subsystems() as null
	// Resolve all the stuff we put off for after the explosion resolved
	if(atmos_topology_batch_open)
		atmos_topology_batch_open = FALSE
		// Each commit is timed: they run in the tick that ends the epoch, after the profile is logged, and the tick meter attributes none of it.
		var/stamp = TICK_USAGE_REAL
		SSair.rust_commit_pending_pipenets()
		var/pipenets_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
		stamp = TICK_USAGE_REAL
		power_net_commit()
		var/power_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
		stamp = TICK_USAGE_REAL
		SScontracts?.end_contract_batch()
		var/contracts_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
		last_commit_ms = list("pipenets" = round(pipenets_ms, 0.1), "power" = round(power_ms, 0.1), "contracts" = round(contracts_ms, 0.1))
		log_runtime("EXPLOSION_COMMIT: closing the epoch's batches took pipenets [round(pipenets_ms, 0.1)] ms, power [round(power_ms, 0.1)] ms, contracts [round(contracts_ms, 0.1)] ms (epoch: [epoch_submissions] explosions, [epoch_turfs_resolved] turfs, [epoch_atoms_resolved] atoms)")
	// we've finished. Pause because was have no more work to do.
	if(!awake) // already asleep
		return
	gotosleep()

// INTERNAL explosion proc, meant for GROWING a currently processing blast.
/datum/system/explosions/proc/append_currentrun(turf/key,pwr as num,direction as num,starting_power /*: num */) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	if(pwr <= 0)
		return
	// check if there is already an explosion calculated by our current run...
	var/final_data = resolving_explosions[key]
	var/final_power = 0
	if(final_data)
		final_power = final_data[4]
	// If there is already a stronger explosion calculated there, then we don't need to bother
	if(pwr <= final_power)
		return
	// Update data at position for next run. Floodfill until the current_run is empty of new explosions!
	var/max_starting = starting_power
	var/list/dat /*: list(num) */ = currentrun[key]
	if(!isnull(dat) && dat[6] > max_starting)
		max_starting = dat[6]
	if(isnull(dat) || pwr >= dat[4])
		if(isnull(dat))
			LAZYADD(currentrun_keys, key)
		currentrun[key] = list(key.x,key.y,key.z,pwr,direction,max_starting)

// Collect prepared explosions for BLAST PROCESSING
/datum/system/explosions/proc/finalize_explosion(turf/key,pwr as num,max_starting /*: num */) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	if(pwr <= 0)
		return
	var/list/dat /*: list(num) */ = resolving_explosions[key]
	if(isnull(dat) || pwr >= dat[4])
		resolving_explosions[key] = list(key.x,key.y,key.z,pwr,max_starting)

/proc/explosion(atom/epicenter, devastation_range as num, heavy_impact_range as num, light_impact_range as num, flash_range as num, adminlog = 1 as num, z_transfer = UP|DOWN as num, shaped as num) as null
	// Rarely objects might explode during init... Don't.
	if(!SSticker.HasRoundStarted())
		return

	// Lets assume recursive prey has happened...
	var/limit_escape = 10
	while(isbelly(epicenter))
		if(limit_escape-- <= 0)
			break
		var/obj/belly/B = epicenter
		epicenter = B.owner.loc
	var/turf/center = get_turf(epicenter)
	if(!center)
		return

	// Handles recursive propagation of explosions.
	var/multi_z_scalar = CONFIG_GET(number/multi_z_explosion_scalar)
	if(z_transfer && multi_z_scalar)
		var/adj_dev   = max(0, (multi_z_scalar * devastation_range) - (shaped ? 2 : 0) )
		var/adj_heavy = max(0, (multi_z_scalar * heavy_impact_range) - (shaped ? 2 : 0) )
		var/adj_light = max(0, (multi_z_scalar * light_impact_range) - (shaped ? 2 : 0) )
		var/adj_flash = max(0, (multi_z_scalar * flash_range) - (shaped ? 2 : 0) )
		if(adj_dev > 0 || adj_heavy > 0)
			if(HasAbove(center.z) && z_transfer & UP)
				explosion(GetAbove(center), round(adj_dev), round(adj_heavy), round(adj_light), round(adj_flash), 0, UP, shaped)
			if(HasBelow(center.z) && z_transfer & DOWN)
				explosion(GetBelow(center), round(adj_dev), round(adj_heavy), round(adj_light), round(adj_flash), 0, DOWN, shaped)
	SSexplosions.queue_sound_event(center, devastation_range, heavy_impact_range, light_impact_range, flash_range)

	if(adminlog)
		message_admins("Explosion with [shaped ? "shaped" : "non-shaped"] size ([devastation_range], [heavy_impact_range], [light_impact_range]) in area [center.loc.name] ([center.x],[center.y],[center.z]) (<A href='byond://?_src_=holder;[HREF_TOKEN_PLACEHOLDER];adminplayerobservecoodjump=1;X=[center.x];Y=[center.y];Z=[center.z]'>JMP</a>)")
		log_game("Explosion with [shaped ? "shaped" : "non-shaped"] size ([devastation_range], [heavy_impact_range], [light_impact_range]) in area [center.loc.name] ")

	if(heavy_impact_range > 1)
		var/datum/effect/system/explosion/E = new/datum/effect/system/explosion()
		E.set_up(center)
		E.start()

	// Queue explosion event
	var/power = devastation_range * 2 + heavy_impact_range + light_impact_range //The ranges add up, ie light 14 includes both heavy 7 and devestation 3. So this calculation means devestation counts for 4, heavy for 2 and light for 1 power, giving us a cap of 27 power.
	SSexplosions.append_explosion(center,power,devastation_range,heavy_impact_range,light_impact_range,flash_range,z_transfer)
