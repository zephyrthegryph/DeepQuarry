// Batched destroy (doc/rewrite/init_and_turfs.md §4.4, doc/rewrite/lifecycle.md §2).
//
// destroy_transaction()'s phases, run across a doomed set instead of one
// object at a time:
//
//   1. Mark first. The whole set is collected and every member gets
//      gc_destroyed = GC_BATCH_DOOMED before any phase runs, so every
//      QDELETED() check in every handler already sees the final state, and
//      qdel() on a member is a silent no-op (the batch runs it).
//   2. Contents that would land somewhere doomed are deleted without moving.
//      A doomed holder's contents are doomed too when the holder's drop
//      location is itself doomed (a doomed atom, or a doomed turf -- a z-level
//      wipe or a shuttle's landing footprint). Phase 3 skips QDELETED things,
//      so they are never moved; they get their own transaction in the batch.
//      Contents whose drop location survives (a gibbed body's organs on the
//      floor, a blown-up locker's contents) still spill as usual. A protected
//      mob (mob_is_protected(): a player's body, connected or not) is never
//      doomed through its holder.
//   3. Edges between doomed atoms are dropped with no bookkeeping: links.dm
//      nulls only our own var when the far end of a pair, a back-list owner,
//      or a holder is doomed.
//   4. One Rust unbind call per kind: entity handles owned by doomed datums
//      are queued (entity_unbind()) and freed with one
//      vg_entity_unbind_list(); heat bodies (heat_body_drop()), power
//      nodes (power_unbind_node()) and pipe ports
//      (pipe_port_remove()) likewise go in one call each, and the pipe
//      topology commits once for the batch.
//   5. One pass over the registries: a doomed member's registry leaves are
//      queued per registry and applied as one `members -= doomed` each.
//   6. Effects merged per turf: one object's declared destroy effects play
//      per turf, and each neighbour update runs once per turf and type.
//
// Entry points: qdel_batch(list, turfs) for a set already in hand, and a
// collecting scope -- destroy_collect_begin()/_end() -- around code that
// qdel()s things one by one (explosion blast delivery, gib(), shuttle crush):
// inside it, qdel() of a movable marks it doomed and defers it, and _end()
// runs everything collected as one batch.

/// The batch whose transactions are running, or null.
GLOBAL_DATUM(destroy_batch, /datum/destroy_batch)
/// Collecting scopes open (destroy_collect_begin()); qdel() defers movables while > 0.
GLOBAL_VAR_INIT(destroy_collect_depth, 0) //: num|null
/// The record of the open collecting scopes: its `collected` set is what they deferred (datum -> force). Made by the first qdel() of a scope, dropped
/// when the outermost scope ends.
GLOBAL_DATUM(destroy_collecting, /datum/destroy_batch)
/// world.time the outermost collecting scope opened. A scope never spans a
/// sleep; one still open on a later tick was left by a runtime and is closed.
GLOBAL_VAR_INIT(destroy_collect_time, 0) //: num|null
/// Turfs where a destroy effect (sparks, debris, a destruction message or
/// sound) already played in the open collecting scope or running batch:
/// turf -> TRUE. Cleared when the outermost scope/batch ends.
GLOBAL_LIST_EMPTY(destroy_effect_turfs) //: list(/turf = num)

/datum/destroy_batch
	/// A collecting scope's deferred datums: datum -> force (destroy_collect_add()).
	var/list/collected //: list(/datum = num)
	/// Doomed datum -> TRUE, in marking (pre-)order.
	var/list/doomed = list() /* ALLOW(instance_list): one per batched destroy, always filled */ //: list(/datum = num)
	/// Turfs whose contents are doomed: anything that would land there is part of the set.
	var/list/doomed_places = list() /* ALLOW(instance_list): one per batched destroy, always filled */ //: list(/turf = num)
	/// Doomed datum -> force.
	var/list/forced = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(/datum = num)
	/// Entity handles freed by the one unbind call at the end.
	var/list/unbind_entities = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(num)
	/// Heat body handles released by one vg_heat_body_drop_list().
	var/list/drop_heat_bodies = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(num)
	/// Entity handles whose power node goes in one vg_power_unbind_node_list().
	var/list/unbind_power_nodes = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(num)
	/// Flat `port, /datum/gas_mixture or 0` pairs removed by one vg_pipe_remove_list().
	var/list/remove_pipe_ports = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(num)
	/// Pipe port handles whose /datum/pipe_port is freed after that removal.
	var/list/free_pipe_ports = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(num)
	/// Pipe device edge handles removed from the Rust network at the end (pipe_device_remove()); null while there are none.
	var/list/remove_pipe_devices //: list(num)
	/// A pipe topology commit was asked for while the batch ran: it runs once at the end.
	var/pipe_commit_pending = FALSE as num
	/// /datum/registry -> members leaving it in one pass.
	var/list/registry_leaves = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(/datum/registry = list(/datum))
	/// Turf -> TRUE once one object's destroy effects played there.
	var/list/effect_turfs = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(/turf = num)
	/// Turf -> list of /datum/destroy_effects_data whose apply_after() runs once at the end.
	var/list/after_effects = list() /* ALLOW(instance_list): one per batched destroy, filled in the teardown pass */ //: list(/turf = /datum/destroy_effects_data)
	/// Diagnostics.
	var/effects_merged = 0 as num

/// Destroys `roots` (datums; a movable's contents follow it when their drop
/// location is doomed) and everything on `doomed_turfs` (turfs themselves are
/// not deleted) as one batch. `roots[D]`, when set, is D's qdel force.
/// Returns how many datums the batch destroyed.
/proc/qdel_batch(list/roots /*: list(/datum) */, list/doomed_turfs /*: list(/turf) */, force = FALSE as num) as num
	var/datum/destroy_batch/batch = new
	for(var/turf/T as anything in doomed_turfs)
		batch.doomed_places[T] = TRUE
	// 1. Mark first.
	var/list/order = list()
	for(var/turf/T as anything in doomed_turfs)
		for(var/atom/movable/AM as anything in contents_of(T))
			batch_mark(batch, AM, order, force, TRUE)
	for(var/datum/D as anything in roots)
		var/root_force = roots[D]
		batch_mark(batch, D, order, force || root_force, FALSE)
	if(!length(order))
		return 0
	var/next = 1
	while(next <= length(order))
		var/datum/D = order[next++]
		if(ismovable(D))
			batch_mark_contents(batch, D, order, force)
	var/datum/destroy_batch/outer = GLOB.destroy_batch
	GLOB.destroy_batch = batch
	// Children before parents: reverse marking order.
	for(var/i in length(order) to 1 step -1)
		var/datum/D = order[i]
		if(isnull(D) || D.gc_destroyed != GC_BATCH_DOOMED)
			continue // hard-deleted by an earlier member, or already destroyed
		var/member_started = TICK_USAGE
		var/member_type = D.type
		qdel_run(D, batch.forced[D])
		KM_SLOW_INNER(member_started, "batch teardown [member_type]")
	var/flush_started = TICK_USAGE
	batch_flush(batch)
	KM_SLOW_INNER(flush_started, "batch publish [length(order)] members")
	GLOB.destroy_batch = outer
	if(!outer && !GLOB.destroy_collect_depth)
		GLOB.destroy_effect_turfs.Cut()
	return length(order)

/// Adds `D` to the set. Returns FALSE when it can't be (already deleted,
/// already doomed, or a protected mob reached through its holder/turf).
/proc/batch_mark(datum/destroy_batch/batch, datum/D, list/order, force as num, spare_clients as num) as num
	if(!D || !isnull(D.gc_destroyed) && D.gc_destroyed != GC_BATCH_DOOMED)
		return FALSE
	if(batch.doomed[D] || isturf(D))
		return FALSE
	if(spare_clients && ismob(D))
		var/mob/M = D
		if(mob_is_protected(M))
			return FALSE
	D.gc_destroyed = GC_BATCH_DOOMED
	batch.doomed[D] = TRUE
	if(force)
		batch.forced[D] = TRUE
	order += D
	return TRUE

/// A doomed holder's contents join the set when they would land somewhere
/// doomed. `order` grows as this runs; qdel_batch()'s loop reaches the new
/// members too, so nesting is followed to any depth.
/proc/batch_mark_contents(datum/destroy_batch/batch, atom/movable/holder, list/order, force as num) as null
	if(!length(holder.contents))
		return
	var/atom/drop = holder.drop_location()
	if(drop && !batch.doomed[drop] && !batch.doomed_places[drop])
		return
	for(var/atom/movable/thing as anything in contents_of(holder))
		batch_mark(batch, thing, order, force, TRUE)

/// End of batch: the one unbind call per kind, one pass per registry, merged effects.
/// Pipe ports and power nodes go before the entities behind them are freed.
/proc/batch_flush(datum/destroy_batch/batch) as null
	if(length(batch.remove_pipe_ports))
		vg_pipe_remove_list(batch.remove_pipe_ports)
		for(var/port in batch.free_pipe_ports)
			rust_free_pipe_port(port)
	if(batch.pipe_commit_pending || length(batch.remove_pipe_ports))
		batch.pipe_commit_pending = FALSE
		if(SSair)
			SSair.set_pipe_topology_dirty(TRUE)
			// An explosion's bulk resolve commits once itself when it ends.
			if(!SSair.pipe_publication_pending())
				// Directly: rust_commit_pending_pipenets() would defer to this batch again.
				SSair.set_pipe_topology_dirty(FALSE)
				SSair.rust_apply_pipe_commit()
	if(length(batch.remove_pipe_devices))
		SSair?.rust_remove_devices(batch.remove_pipe_devices)
	if(length(batch.unbind_power_nodes))
		vg_power_unbind_node_list(batch.unbind_power_nodes)
		power_topology_edited(/datum/destroy_batch)
	if(length(batch.drop_heat_bodies))
		heat_drop_log(vg_heat_body_drop_list(batch.drop_heat_bodies))
	if(length(batch.unbind_entities))
		// By handle, not by mover: a doomed mover is queued mid-destroy, when the teardown guard refuses a relation write to it. SSvg's entity
		// table still names each one, and its movers leave SSvg.bound in one pass before the entities are freed.
		SSvg.unregister_entities(batch.unbind_entities)
		vg_entity_unbind_list(batch.unbind_entities)
	for(var/datum/registry/registry as anything in batch.registry_leaves)
		registry.remove_many(batch.registry_leaves[registry])
	for(var/turf/T as anything in batch.after_effects)
		for(var/datum/destroy_effects_data/effects as anything in batch.after_effects[T])
			effects.apply_after(null, T)

/// Frees Rust entity `entity`, owned by `owner`: queued for the batch's one
/// unbind call when `owner` is doomed, freed now otherwise.
/proc/entity_unbind(datum/owner, entity as num) as null
	if(!entity)
		return
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(batch?.doomed[owner])
		batch.unbind_entities += entity
		return
	vg_entity_unbind(entity)

/// Releases heat body `handle`, owned by `owner`: queued for the batch's one
/// release call when `owner` is doomed, released now otherwise.
/proc/heat_body_drop(datum/owner, handle as num) as null
	if(!handle)
		return
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(batch?.doomed[owner])
		batch.drop_heat_bodies += handle
		return
	heat_drop_log(vg_heat_body_drop(handle))

/// Drops the power node of entity `entity`, owned by `owner`: queued for the
/// batch's one call when `owner` is doomed, dropped now otherwise.
/proc/power_unbind_node(datum/owner, entity as num) as null
	if(!entity)
		return
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(batch?.doomed[owner])
		batch.unbind_power_nodes += entity
		return
	vg_power_unbind_node(entity)
	power_topology_edited(owner)

/// Removes device edge `device` of pipe machine `owner` from the Rust network (and the device count), and frees the handle with the
/// batch's entities when it is one of its own (`own_handle`: rust_new_pipe_device() made it; a device bound to the machine's own entity
/// frees nothing here). Returns TRUE when the batch queued it (`owner` doomed); FALSE: the caller removes it now.
/proc/pipe_device_remove(datum/owner, device as num, own_handle as num) as num
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(!device || !batch?.doomed[owner])
		return FALSE
	LAZYADD(batch.remove_pipe_devices, device)
	if(own_handle)
		LAZYADD(batch.unbind_entities, device)
	return TRUE

/// Removes pipe port `port` of `owner` (its gas to the /datum/gas_mixture `mixture_handle`, 0:
/// discarded) and frees the port datum. Returns TRUE when the batch queued
/// both for its one removal call (`owner` doomed); FALSE: the caller removes
/// and frees the port now.
/proc/pipe_port_remove(datum/owner, port as num, mixture_handle = 0 as num) as num
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(!port || !batch?.doomed[owner])
		return FALSE
	batch.remove_pipe_ports += port
	batch.remove_pipe_ports += mixture_handle
	batch.free_pipe_ports += port
	return TRUE

/// TRUE (and deferred to the end of the batch) while a batch runs: pipe
/// topology commits once per batch, after its one removal call.
/proc/batch_defer_pipe_commit() as num
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(!batch)
		return FALSE
	batch.pipe_commit_pending = TRUE
	return TRUE

/// TRUE (and queued) when `member` is doomed: its leave from `registry`
/// happens in the batch's one pass over that registry.
/proc/batch_defer_registry_leave(datum/registry/registry, datum/member) as num
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(!batch?.doomed[member])
		return FALSE
	var/list/leaving = batch.registry_leaves[registry]
	if(!leaving)
		leaving = batch.registry_leaves[registry] = list()
	leaving += member
	return TRUE

/// Phase 6 under a batch: plays `effects` for doomed `D` unless another
/// member already played effects on the same turf, and queues the neighbour
/// update once per turf. Returns TRUE when it handled D (the caller skips
/// the unbatched apply/apply_after).
/proc/batch_effects(datum/D, datum/destroy_effects_data/effects) as num
	var/datum/destroy_batch/batch = GLOB.destroy_batch
	if(!batch?.doomed[D] || !isatom(D))
		return FALSE
	var/turf/T = get_turf(D)
	if(!T)
		return TRUE
	if(batch.effect_turfs[T] || !destroy_effects_once(T))
		batch.effects_merged++
	else
		batch.effect_turfs[T] = TRUE
		effects.apply(D)
	if(effects.neighbor_type)
		var/list/after = batch.after_effects[T]
		if(!after)
			after = batch.after_effects[T] = list()
		after |= effects
	return TRUE

/// Defers `D` (qdel() inside a collecting scope) to the batch the outermost scope runs when it ends.
/proc/destroy_collect_add(datum/D, force as num) as null
	var/datum/destroy_batch/scope = GLOB.destroy_collecting
	if(!scope)
		scope = new /datum/destroy_batch
		GLOB.destroy_collecting = scope
	if(!scope.collected)
		scope.collected = list()
	scope.collected[D] = force

/// Opens a collecting scope: until the matching destroy_collect_end(),
/// qdel() of a movable marks it doomed and defers it into one batch.
/proc/destroy_collect_begin() as null
	if(GLOB.destroy_collect_depth && !destroy_collect_live())
		return destroy_collect_begin()
	if(!GLOB.destroy_collect_depth)
		GLOB.destroy_collect_time = TIME_NOW(CLOCK_WORLD)
		GLOB.destroy_effect_turfs.Cut()
		// Contract damage reports accumulate per atom and publish once when
		// the outermost scope ends (code/modules/contracts/damage_batch.dm),
		// for every collecting scope, not only explosion epochs.
		SScontracts?.begin_contract_batch()
	GLOB.destroy_collect_depth++

/// TRUE while the open collecting scope is current. A scope left open by a
/// runtime (or a sleep) is closed here -- what it collected runs as its
/// batch -- so qdel() never defers forever.
/proc/destroy_collect_live() as num
	if(GLOB.destroy_collect_time == world.time)
		return TRUE
	stack_trace("destroy collecting scope left open since [GLOB.destroy_collect_time]; closing it")
	GLOB.destroy_collect_depth = 1
	destroy_collect_end()
	return FALSE

/// Closes a collecting scope; the outermost one runs everything collected as
/// one batch. Returns how many datums that batch destroyed.
/proc/destroy_collect_end() as num
	if(GLOB.destroy_collect_depth <= 0) // unbalanced end: nothing is open (keeps the contract batch balanced)
		GLOB.destroy_collect_depth = 0
		return 0
	if(--GLOB.destroy_collect_depth > 0)
		return 0
	GLOB.destroy_collect_depth = 0
	. = 0
	// A batch's own leftover Destroy() may qdel() more movables; they run
	// normally (the scope is closed), so this runs once.
	var/datum/destroy_batch/scope = GLOB.destroy_collecting
	GLOB.destroy_collecting = null
	var/list/collected /*: list(/datum = num) */ = scope?.collected
	if(length(collected))
		for(var/datum/D as anything in collected)
			if(D?.gc_destroyed == GC_BATCH_DOOMED)
				D.gc_destroyed = null // re-marked by qdel_batch(), in its order
		. = qdel_batch(collected)
	GLOB.destroy_effect_turfs.Cut()
	SScontracts?.end_contract_batch()

/// Per-turf destroy effects (init_and_turfs.md §4.4 step 5). Outside a
/// collecting scope or batch this is always TRUE. Inside one it is TRUE for
/// the first caller on `A`'s turf and FALSE after, so a blast plays at most
/// one spark/debris roll, destruction message and sound per turf instead of
/// one per object. Wrap cosmetic destruction effects in it; never gameplay.
/proc/destroy_effects_once(atom/A) as num
	if(!GLOB.destroy_collect_depth && !GLOB.destroy_batch)
		return TRUE
	var/turf/T = get_turf(A)
	if(!T)
		return TRUE
	if(GLOB.destroy_effect_turfs[T])
		return FALSE
	GLOB.destroy_effect_turfs[T] = TRUE
	return TRUE

