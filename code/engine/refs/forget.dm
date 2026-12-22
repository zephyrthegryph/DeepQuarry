// engine_forget(D): the one place a dying datum leaves the engine's own tables and queues.
//
// An engine queue or index that names a datum by reference would keep it alive past qdel(), so each one drops the datum here, once, in the destroy
// transaction, before the last reference goes. A queue that holds the datum itself adds its removal to engine_forget(), a table keyed by the datum's
// slot or by its shared_cache_uid adds its removal to engine_forget_keys(), and only there: refs does not need to know about them.
//
// WHEN: engine_forget(D) is the first half of the last thing a destroy transaction does (lifecycle_release_slot(), code/library/lifecycle/transaction.dm), after
// Destroy() and the scrub and BEFORE slot_release(D). slot_of(D) and D.handle_slot are still valid inside it, so a per-slot table can find and drop its row. After
// it returns the slot is freed (code/engine/refs/slots.dm) and nothing may name D again. It can run twice for one datum (an aborted transaction
// finishes the teardown again), so every removal in it is idempotent.
//
// A datum can also leave without a destroy transaction: RustyDream's bulk retirement of a station's level (code/content/expedition/api.dm,
// region_retire_accepted()) takes it whole and hands DM only its slot and its shared_cache_uid. engine_forget_keys() is the removal both paths share,
// so a keyed table added to it is dropped either way.

/// Drops every engine row keyed by slot `slot` or by shared_cache_uid `uid` (either may be empty). `holder` is the datum when it is being destroyed,
/// null when it was retired in bulk. Idempotent.
/proc/engine_forget_keys(slot as num, uid, datum/holder = null) as null
	capability_runtime_forget_uid(uid, holder)
	lazy_state_forget_slot(slot)
	per_type_forget_slot(slot)
	init_open_forget_slot(slot)
	if(slot && GLOB.derived_watch?[slot])
		GLOB.derived_watch.Remove(slot)

/// Slot `id` names nothing any more: its datum left without a destroy transaction (the runtime's bulk retirement wrote its handle_data
/// entry null). Drops the engine's rows keyed by that slot (engine_forget_keys()) and frees the slot. FALSE when the slot was not taken or
/// still names a datum.
/proc/engine_forget_slot(id as num) as num
	if(!slot_taken(id) || !isnull(handle_data[id]))
		return FALSE
	engine_forget_keys(id, null)
	// The queues that hold a datum by reference (engine_forget()) had their entries written null by the runtime: what is left of the draw
	// queue's is its slot row, which would keep the slot's next datum from ever being filed.
	draw_unfile_slot(id, null)
	slot_free(id)
	return TRUE

/// Drops `D` from every engine table and queue that holds it by reference. Called once per destroyed datum, in the teardown phase, before its slot is released.
/proc/engine_forget(datum/D) as null
	D.datum_flags &= ~DF_INIT_OPEN // its open init frame's row goes with the slot's rows (init_open_forget_slot())
	engine_forget_keys(slot_known(D), D.shared_cache_uid, D)
	staleness_forget(D)
	derived_forget(D)
	refresh_forget(D)
	sense_forget(D)
