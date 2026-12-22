// The explosion system's API (code/game/objects/explosion_service.dm declares the system).
//
//   SSexplosions.append_explosion(...)                  queue one explosion cell (explosion() calls it)
//   SSexplosions.queue_sound_event(...)                 queue an explosion's sound for the epoch
//   SSexplosions.queue_blast(atom, severity)            queue a blast packet for an atom
//   SSexplosions.deliver_blast_batches(budget, tick_checked)  deliver the queued blast batches
//   SSexplosions.pending_blast_count()                  atoms still waiting for a blast packet
//   SSexplosions.is_bulk_resolving()                    TRUE while an epoch resolves (callers defer their own updates)
//   SSexplosions.defer_turf_update(turf)                a changed turf is updated once at the end of the epoch
//   SSexplosions.wake_and_defer_subsystem_updates()     open the epoch's deferred batches
//   SSexplosions.wakeup() / abort()                     start an epoch / end it now
//   SSexplosions.performance_diagnostics()              the epoch's counters

// Queue explosion event, call this from explosion() ONLY
/datum/system/explosions/proc/append_explosion(turf/epicenter, pwr as num, devastation_range as num, heavy_impact_range as num, light_impact_range as num, flash_range as num, z_transfer as num) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	if(pwr <= 0)
		return
	var/x0 = epicenter.x
	var/y0 = epicenter.y
	var/z0 = epicenter.z
	// actual explosion. Do not allow multiple, just take the highest power explosion hitting that turf
	var/max_starting = pwr
	var/key = epicenter
	var/list/dat /*: list(num) */ = pending_explosions[key]
	if(!isnull(dat) && dat[6] > max_starting)
		max_starting = dat[6]
	if(isnull(dat) || pwr >= dat[4])
		// primary explosion
		pending_explosions[key] = list(x0,y0,z0,pwr,0,max_starting)
		// outward radiating explosions
		var/rad_power = pwr - epicenter.explosion_resistance
		var/routed = length(GLOB.exterior_route_levels) // a blast beside a page seam seeds across it (fire_prepare_explosions(), exterior_get_step())
		for(var/direction in GLOB.cardinal)
			var/turf/T = routed ? exterior_get_step(epicenter, direction) : get_step(epicenter, direction)
			if(T)
				dat = pending_explosions[T]
				max_starting = pwr
				if(!isnull(dat) && dat[6] > max_starting)
					max_starting = dat[6]
				if(isnull(dat) || rad_power >= dat[4])
					pending_explosions[T] = list(T.x,T.y,T.z,rad_power,direction,max_starting)

	// send signals to dopplers
	var/list/prior_signal /*: list(num) */ = explosion_signals[key]
	if(!prior_signal || max(devastation_range, heavy_impact_range, light_impact_range) > max(prior_signal[4], prior_signal[5], prior_signal[6]))
		explosion_signals[key] = list(x0, y0, z0, devastation_range, heavy_impact_range, light_impact_range, world.time, z_transfer)
	// BOINK! Time to wake up sleeping beauty!
	wake_and_defer_subsystem_updates()
	epoch_submissions++

/datum/system/explosions/proc/queue_sound_event(turf/epicenter, devastation_range as num, heavy_impact_range as num, light_impact_range as num, flash_range as num) as null
	// Every per-turf table is keyed by the turf itself: turfs change in place,
	// so the ref is stable, and it costs no key string per visit.
	var/key = epicenter
	var/list/prior /*: list(/turf|num) */ = pending_sound_events[key]
	if(!prior || max(devastation_range, heavy_impact_range, light_impact_range) > max(prior[2], prior[3], prior[4]))
		pending_sound_events[key] = list(epicenter, devastation_range, heavy_impact_range, light_impact_range, flash_range)

/// Queue `AM` for a blast packet this epoch. Each atom is hit once, at the
/// strongest severity that reached it. Bomb-proof atoms are never queued.
/datum/system/explosions/proc/queue_blast(atom/movable/AM, severity as num) as null
	if(!AM || QDELETED(AM) || !atom_rules_of(AM).simulated)
		return
	if(isobj(AM))
		var/obj/O = AM
		if(O.resistance_flags & BOMB_PROOF)
			return
	var/atom_h = handle_of(AM)
	var/prior_severity = resolved_atoms[atom_h]
	if(prior_severity)
		epoch_atoms_deduplicated++
		if(severity < prior_severity)
			resolved_atoms[atom_h] = severity
		return
	resolved_atoms[atom_h] = severity
	var/list/batch /*: list(/atom/movable|null|path) */ = blast_batches[AM.type]
	if(!batch)
		batch = list(AM.type) // [1] is the batch's type; atoms follow
		blast_batches[AM.type] = batch
		blast_batch_order[++blast_batch_order.len] = batch
	batch += AM

/// Deliver queued blast packets, one type batch at a time, to at most
/// `budget` atoms. Containers queue their contents into the same epoch, in
/// bulk, before their own packet lands (a destroyed container spills them).
/// Returns TRUE once every batch is delivered.
/datum/system/explosions/proc/deliver_blast_batches(budget = blast_batch_budget as num, tick_checked = TRUE as num) as num
	// Everything this slice of blast packets destroys goes as one batched
	// destroy (code/datums/lifecycle/batch.dm), run before returning.
	destroy_collect_begin()
	collect_fragments = tick_checked
	try
		. = deliver_blast_batches_collected(budget, tick_checked)
		collect_fragments = FALSE
	catch(var/exception/fault)
		collect_fragments = FALSE
		epoch_batched_destroys += destroy_collect_end()
		throw fault
	var/teardown_start = TICK_USAGE_REAL
	var/destroyed = destroy_collect_end()
	epoch_teardown_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - teardown_start)
	epoch_batched_destroys += destroyed
	trace_slow_item("delivery teardown ([destroyed] destroys)", teardown_start)

/// Only during checked delivery. Outside it, callers see the whole spray synchronously.
/datum/system/explosions/proc/stage_fragment(turf/site, path, list/directions /*: list(num) */, temperature as num) as num
	if(!collect_fragments)
		return FALSE
	blast_fragments[++blast_fragments.len] = list(site.x, site.y, site.z, path, directions, temperature, TIME_NOW(CLOCK_WORLD))
	return TRUE

/// Pending atoms, for tests and diagnostics.
/datum/system/explosions/proc/pending_blast_count() as num
	. = 0
	for(var/i in blast_batch_type_index to length(blast_batch_order))
		var/list/batch /*: list(/atom/movable|null|path) */ = blast_batch_order[i]
		. += length(batch) - 1
	if(blast_batch_type_index <= length(blast_batch_order))
		. -= blast_batch_atom_index - 2

/datum/system/explosions/proc/is_bulk_resolving() as num
	return bulk_resolution_active

/// Includes the gaps between secondary resolves. Ports have already left
/// the native graph, but no consumer should publish temporary DM rosters.
/datum/system/explosions/proc/defers_pipe_publication() as num
	return atmos_topology_batch_open || bulk_resolution_active

/// An explosion is waiting for its epoch or being resolved.
/datum/system/explosions/proc/has_explosion_work() as num
	return bulk_resolution_active || length(pending_explosions)

/datum/system/explosions/proc/defer_turf_update(turf/T) as null
	if(!T)
		return
	if(deferred_turf_updates[T])
		return // its neighbourhood is already queued too
	deferred_turf_updates[T] = TRUE
	for(var/turf/neighbor as anything in RANGE_TURFS(1, T))
		deferred_appearance_updates[neighbor] = TRUE

/// A lattice asks for a redraw while the epoch resolves: it is queued once and drawn when the resolve flushes (flush_deferred_lattices()), so a
/// crater's hundreds of new lattices and their neighbours cost one set entry each, not a timer per request.
/datum/system/explosions/proc/defer_lattice_redraw(obj/structure/lattice/L) as null
	epoch_lattice_redraws_asked++
	var/handle = handle_of(L)
	if(isnull(handle))
		return
	if(deferred_lattices[handle])
		epoch_lattice_redraws_coalesced++
		return
	deferred_lattices[handle] = TRUE

/// Draws the queued lattices (one redraw each, skipping any deleted since), resumable under the tick budget. TRUE once none are left.
/datum/system/explosions/proc/flush_deferred_lattices(tick_checked = TRUE as num) as num
	if(deferred_lattice_index > length(deferred_lattice_run) && length(deferred_lattices))
		deferred_lattice_run.Cut()
		deferred_lattice_index = 1
		for(var/handle in deferred_lattices)
			deferred_lattice_run += handle
		deferred_lattices.Cut()
	var/drawn = 0
	while(deferred_lattice_index <= length(deferred_lattice_run))
		var/obj/structure/lattice/L = handle_get(deferred_lattice_run[deferred_lattice_index++])
		if(istype(L) && !QDELETED(L))
			L.update_overlays_now()
			drawn++
		if(tick_checked && TICK_CHECK)
			epoch_lattices_drawn += drawn
			return FALSE
	epoch_lattices_drawn += drawn
	if(epoch_lattices_drawn)
		log_world("EXPLOSION_LATTICE: drew [epoch_lattices_drawn] deferred lattice(s) for [epoch_lattice_redraws_asked] redraw request(s) ([epoch_lattice_redraws_coalesced] coalesced)")
	deferred_lattice_run.Cut()
	deferred_lattice_index = 1
	epoch_lattices_drawn = 0
	return length(deferred_lattices) == 0

/datum/system/explosions/proc/wake_and_defer_subsystem_updates() as null
	// Even a small blast can destroy a cell, cable, or pipe.  Keep one
	// transaction open for the complete nested explosion epoch: every cable
	// the blast removes reaches Rust as one power commit. Gas geometry needs
	// no matching begin/commit here (unlike master's old turf-adjacency-graph
	// atmos, M1b's field applies the whole epoch's turf commands in order at
	// its next frame) -- only the power side batches.
	if(!atmos_topology_batch_open)
		atmos_topology_batch_open = TRUE
		SScontracts?.begin_contract_batch()
	// waking from sleep, we are absolutely not resuming, and INSTANT feedback to players is required here.
	if(awake) // already awake
		return
	epoch_started_at = REALTIMEOFDAY
	epoch_prepare_ms = 0
	epoch_resolve_ms = 0
	epoch_turfs_prepared = 0
	epoch_turfs_resolved = 0
	epoch_submissions = 0
	epoch_visuals = 0
	epoch_slow_logged = 0
	epoch_atoms_resolved = 0
	epoch_atoms_deduplicated = 0
	epoch_batched_destroys = 0
	epoch_blast_batches = 0
	epoch_slices = 0
	epoch_slice_ms = 0
	epoch_teardown_ms = 0
	epoch_atom_collect_ms = 0
	epoch_atom_resolve_ms = 0
	atom_profile_index = 0
	atom_profile_cost.Cut()
	atom_profile_calls.Cut()
	clear_blast_batches()
	explosion_resistance_cache.Cut()
	deferred_turf_updates.Cut()
	deferred_turf_update_index = 1
	deferred_appearance_updates.Cut()
	deferred_appearance_update_index = 1
	deferred_lattices.Cut()
	deferred_lattice_run.Cut()
	deferred_lattice_index = 1
	epoch_lattice_redraws_asked = 0
	epoch_lattice_redraws_coalesced = 0
	current_signal_keys = null
	current_signal_index = 1
	wakeup()

/// Starts an epoch: the work item steps at the kernel's next pass.
/datum/system/explosions/proc/wakeup() as null
	awake = TRUE
	wake_work_item(PROC_REF(explosion_step))

/datum/system/explosions/proc/abort() as null
	if(currentrun_index > LAZYLEN(currentrun_keys))
		return
	// Removes all entries except the top most, so we enter resolution phase properly, need at least one entry to do so...
	var/key = currentrun_keys[currentrun_index]
	var/data = currentrun[key]
	currentrun = list()
	currentrun[key] = data
	currentrun_keys = list(key)
	currentrun_index = 1

/datum/system/explosions/proc/performance_diagnostics() as /list /*returns: list(text = list(text = num)|num|text)*/
	return list(
		"phase" = resolve_explosions ? "resolve" : currentrun_index <= LAZYLEN(currentrun_keys) ? "prepare" : "idle",
		"pending" = length(pending_explosions),
		"prepared" = length(resolving_explosions),
		"current" = max(0, LAZYLEN(currentrun_keys) - currentrun_index + 1),
		"signals" = length(explosion_signals),
		"epoch_submissions" = epoch_submissions,
		"epoch_prepare_ms" = epoch_prepare_ms,
		"epoch_resolve_ms" = epoch_resolve_ms,
		"epoch_turfs_prepared" = epoch_turfs_prepared,
		"epoch_turfs_resolved" = epoch_turfs_resolved,
		"epoch_visuals" = epoch_visuals,
		"epoch_atoms_resolved" = epoch_atoms_resolved,
		"epoch_atoms_deduplicated" = epoch_atoms_deduplicated,
		"epoch_blast_batches" = epoch_blast_batches,
		"epoch_batched_destroys" = epoch_batched_destroys,
		"epoch_slices" = epoch_slices,
		"epoch_slice_ms" = epoch_slice_ms,
		"epoch_teardown_ms" = epoch_teardown_ms,
		"epoch_atom_collect_ms" = epoch_atom_collect_ms,
		"epoch_atom_resolve_ms" = epoch_atom_resolve_ms,
		"lattice_redraws_asked" = epoch_lattice_redraws_asked,
		"lattice_redraws_coalesced" = epoch_lattice_redraws_coalesced,
		"deferred_turf_updates" = max(0, length(deferred_turf_updates) - deferred_turf_update_index + 1),
		"deferred_appearance_updates" = max(0, length(deferred_appearance_updates) - deferred_appearance_update_index + 1),
		"last_epoch_wall_ms" = last_epoch_ms,
		"topology_batch_open" = atmos_topology_batch_open,
		"last_commit_ms" = last_commit_ms,
	)

/// Starts the per-atom-type explosion profiling (benchmarks).
/datum/system/explosions/proc/enable_atom_type_profiling(stride = 16 as num) as null
	atom_profile_stride = max(1, round(stride))
	profile_atom_types = TRUE
