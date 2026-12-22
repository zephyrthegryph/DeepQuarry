// State and change (code/defines/library/reactions.dm).
//
// publish_change(E, key) announces that E's `key` changed. It is demand-gated: TRACKED setters (through
// state_changed()), timed_set and the ownership accessors call it only when READERS(E, key) says someone reads
// that key, so an unread var costs one assoc lookup. Readers are static (the type's reactions() table,
// which folds in capability reactions, derived() and the generated reads) or dynamic (observe()).
//
// The relation ledger holds the internal relation kinds (GRANT, LISTENER, MEMBER, TIMER, CONTAINED) on the
// same holder-centred footing as the declared REF / PAIRED / OWNED views. Every entry counts its sources:
// the relation is present while any source holds it, so two systems granting the same thing revoke
// independently. Writes publish both ends.

/// Everything a datum holds for the reaction layer, allocated on first use (most datums never have one).
/datum/rx_state
	/// Containment lifecycle state, allocated with the holder's reactions.
	var/containment_move_hooks = 0 as num
	var/atom/movable/containment_successor
	/// Cache of the last applied appearance and derived verb decisions.
	var/look_key //: text|null
	/// How many looks show this atom worn or held (look.watch_worn()): while any does, every write of it is read (rx_readers()).
	var/worn_watched = 0 as num
	/// The dir last published to a drawn mover's look (Moved() compares it, because Move() turns a mover natively).
	var/look_seen_dir as num|null
	var/list/look_overlays //: list(/mutable_appearance|/image)
	/// The last look drew underlays: the next apply takes them back before it draws its own.
	var/look_underlays = FALSE as num
	var/list/refresh_hidden_verbs //: list(text)
	var/list/refresh_granted_verbs //: list(text)
	var/refresh_swept = FALSE as num
	var/look_set_bits = 0 as num
	var/list/look_filters //: list(/dm_filter)
	/// The slots of the shared visuals this draw put in vis_contents (slot_datums() reads them back).
	var/list/look_vis //: list(null|num)
	/// kind -> what -> source -> count (rx_ledger_*).
	var/list/ledger //: list(list(num|text|path|/datum))
	/// /datum/rx_listener records observing THIS datum.
	var/list/listeners //: list(/datum/rx_listener)
	/// /datum/rx_listener records where this datum is the listener.
	var/list/listening //: list(/datum/rx_listener)
	/// key -> number of dynamic change/cross observers reading it (READERS).
	var/list/observed //: list(text = num)
	/// notice type -> number of dynamic observers wanting it (WANTS).
	var/list/notice_types //: list(path = num)
	/// on_cross read -> the last band delivered.
	var/list/bands //: list(text = num)
	/// urgent on_cross reaction sig -> list(band, previous_band) waiting for its work item's run (work.dm).
	var/list/cross_pending //: list(text = list(num|text|path|/datum))
	/// on_change(at_most =): reaction sig -> when it was last delivered (the scheduler's clock).
	var/list/at_most_last //: list(text = null|num)
	/// on_change(at_most =): reaction sig -> the keys held until its window ends.
	var/list/at_most_held //: list(text = list(num|text|path|/datum))
	/// Silent construction (refresh.dm): held record key ("rx", or the var of the atom that owns it) -> the var names written under the atom's
	/// construction, published once at its birth.
	var/list/construction_held //: list(text = list(num|text|path|/datum))

/datum
	/// The reaction layer's per-datum state, or null (see /datum/rx_state).
	var/tmp/datum/rx_state/rx

/// D's reaction state, made when first needed.
/proc/rx_of(datum/D) as /datum/rx_state
	RETURN_TYPE(/datum/rx_state)
	if(!D.rx)
		// ALLOW(ownership): flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
		D.rx = new
	return D.rx

/// The relation key a ledger kind publishes on its holder (and "<key>_of" on the partner it names).
GLOBAL_LIST_INIT(rx_kind_keys, list(null, null, null, "rel_grant", "rel_listener", "rel_member", null, "rel_contained")) //: list(null|text)

// ---------------------------------------------------------------- READERS

/// TRUE when a static reaction of E's type, a generated / derived() read, a dynamic observer or a draw that shows E worn or held reads `key`.
/// The static tables are consulted only for the classes the reader plan says may read `key` (`bits`, plan_reader_bits(), plan.dm); the dynamic
/// readers (observe(), a pending operation, a worn watch) are per entity and always asked.
/proc/rx_readers(datum/E, key as text, bits as num) as num
	if(isnull(bits))
		bits = plan_reader_bits(key, E.type)
	if(bits & PLAN_READ_REACT)
		var/datum/rx_table/T /*: /datum/rx_table|num */ = GLOB.rx_tables?[E.type]
		if(isnull(T))
			T = rx_table_build(E)
		if(T && T.read_keys[key])
			return TRUE
	if(E.rx?.observed?[key])
		return TRUE
	if(E.rx?.worn_watched && key != HOP_TURF && key != HOP_AREA)
		return TRUE // a human's draw shows E worn or held (look.watch_worn()): it composes whatever E shows, so every write of E reaches it; not
		// where E is (the turf and area hops are no part of what it shows: its own reads of them are its type's, above)
	if((bits & PLAN_READ_LIFEFORM) && lifeform_watching(E, key))
		return TRUE // a lifecycle form follows the var: a registry key, a radio frequency, a derives() input (code/engine/lifeforms/forms.dm)
	if(bits & PLAN_READ_HOOK)
		return hooks_watching(E, key) // an on_change() hook of the engine (code/engine/actions/change.dm)
	if(!bits)
		GLOB.plan_spared_reader_probes++
	return FALSE

/// The tracked var `var_name` of E state_changed (TRACKED setters, a hand-written SETTER): its key is published when
/// someone reads it (READERS) and the outputs that read it re-derive (state_changed(), refresh.dm). No channel is raised.
/proc/tracked_changed(datum/E, var_name as text) as null
	READS_FROM()
	state_changed(E, 0, var_name)

/// A pending operation watching (E, key) counts as a dynamic reader of it while it waits (delta +1 / -1), so
/// publish_change() is called for it and reaches op_reads_changed(). Same table observe() counts in.
/proc/rx_watch_adjust(datum/E, key as text, delta as num) as null
	var/datum/rx_state/S = E.rx
	if(!S)
		if(delta < 0)
			return
		S = rx_of(E)
	if(!S.observed)
		S.observed = list()
	var/n = (S.observed[key] || 0) + delta
	if(n > 0)
		S.observed[key] = n
	else
		if(S.observed)
			S.observed -= key
	if(!length(S.observed))
		S.observed = null
	hop_readers_changed(key)

/**
 * `key` of `E` changed. Delivers to the type's on_change / on_cross reactions and to observe()rs of the key
 * (coalesced: a handler runs once per drain however many of its reads changed; see rx_drain()).
 */
/proc/publish_change(datum/E, key as text, bits /*: num */) as null
	if(!E || QDELING(E) || !islist(GLOB?.rx_tables))
		return
	if(isnull(bits))
		bits = plan_reader_bits(key, E.type)
	// Lookup bindings register every text key through rx_watch_adjust().
	// Skip building a REF-based index string for unobserved publications.
	if(istext(key) && E.rx?.observed?[key])
		lookup_reads_published(E, key)
	var/datum/rx_table/T /*: /datum/rx_table|num */
	if(bits & PLAN_READ_REACT)
		T = GLOB.rx_tables[E.type]
		if(isnull(T))
			T = rx_table_build(E)
	if(T)
		var/list/hits /*: list(/datum/reaction) */ = T.by_key[key]
		for(var/datum/reaction/R as anything in hits)
			if((R.when || R.when_proc) && !rx_when_holds(E, R))
				continue // its gate excludes this holder now: nothing is queued
			rx_pend(E, R, key)
		var/list/crossing = T.crosses[key]
		for(var/datum/reaction/R as anything in crossing)
			rx_cross_check(E, R)
	var/datum/rx_state/S = E.rx
	if(S?.listeners)
		for(var/datum/rx_listener/L as anything in S.listeners.Copy())
			var/datum/reaction/R = L.trigger
			if(R.kind == RXN_CHANGE && (key in R.reads))
				rx_pend(E, L, key)
			else if(R.kind == RXN_CROSS && R.key == key)
				rx_cross_check(E, R, L)
	// The on_change() hooks of the engine that read the key are marked for the next drain point.
	if(islist(GLOB?.change_index_by_type) && (((bits & PLAN_READ_HOOK) && (GLOB.change_index_by_type[E.type] || GLOB.change_hop_keys[key])) || E.rx?.hooks))
		hooks_change_published(E, key)
	// A lifecycle form that follows the var reacts now: a re-key, a retune, a recompute, a scope check (code/engine/lifeforms/forms.dm).
	if(bits & PLAN_READ_LIFEFORM)
		lifeform_published(E, key)
	// A pending operation watching this read re-checks now (a cheap no-op while nothing is pending).
	if(length(GLOB.op_watchers))
		op_reads_changed(E, key)
	// Sequence steps that read the key wake (code/engine/kernel/sequence.dm).
	if(E.seq_states)
		seq_publish(E, key)

/// A reaction_on_change() gate: its var (when =) truthy on `E`, or its proc (when_proc =) on `E` answering TRUE.
/proc/rx_when_holds(datum/E, datum/reaction/R) as num
	if(R.when)
		return !!E.get_var_by_name(R.when)
	return !!PLANNED_CALL(E, R.when_proc)() // reaction_on_change()'s proc-ref slot `when_proc`

// ---------------------------------------------------------------- the relation ledger

/// Adds `source` as a holder of `what` under `kind` on `holder`, n times. Returns TRUE when `what` was not
/// present before (its first source). Publishes both ends.
/proc/rx_ledger_add(datum/holder, kind as num, what, source as text, n = 1 as num) as num
	if(isnum(what))
		what = "[what]" // a number would index the list, not key it
	if(isnum(source))
		source = "[source]"
	var/datum/rx_state/S = rx_of(holder)
	if(!S.ledger)
		S.ledger = list()
	var/list/whats = S.ledger["[kind]"]
	if(!whats)
		whats = list()
		S.ledger["[kind]"] = whats
	var/list/sources = whats[what]
	. = FALSE
	if(!sources)
		sources = list()
		whats[what] = sources
		. = TRUE
	sources[source] = (sources[source] || 0) + n
	if(.)
		rx_ledger_publish(holder, kind, what)

/// Removes n counts of `source` from `what`. Returns TRUE when `what` has no source left (it is gone).
/proc/rx_ledger_remove(datum/holder, kind as num, what, source as text, n = 1 as num) as num
	if(isnum(what))
		what = "[what]"
	if(isnum(source))
		source = "[source]"
	var/list/whats /*: list(/datum|num|path|text) */ = holder.rx?.ledger?["[kind]"]
	var/list/sources = whats?[what]
	if(!sources || !sources[source])
		return FALSE
	var/left = sources[source] - n
	if(left > 0)
		sources[source] = left
		return FALSE
	sources -= source
	if(length(sources))
		return FALSE
	whats -= what
	if(!length(whats))
		if(holder.rx.ledger)
			holder.rx.ledger -= "[kind]"
	rx_ledger_publish(holder, kind, what)
	return TRUE

/// TRUE while any source holds `what` under `kind` on `holder`.
/proc/rx_ledger_has(datum/holder, kind as num, what) as num
	if(isnum(what))
		what = "[what]"
	return !!holder.rx?.ledger?["[kind]"]?[what]

/// The sources holding `what` (a fresh list).
/proc/rx_ledger_sources(datum/holder, kind, what) as /list /*returns: list(/datum|num|text|path)*/
	if(isnum(what))
		what = "[what]"
	var/list/sources = holder.rx?.ledger?["[kind]"]?[what]
	return sources ? sources.Copy() : list()

/// A relation write publishes the holder's key, and the partner's when `what` is a datum.
/proc/rx_ledger_publish(datum/holder, kind as num, what) as null
	var/key = GLOB.rx_kind_keys[kind]
	if(!key)
		return
	if(READERS(holder, key))
		publish_change(holder, key)
	if(isdatum(what))
		var/datum/partner = what
		if(!QDELING(partner))
			var/partner_key = "[key]_of"
			if(READERS(partner, partner_key))
				publish_change(partner, partner_key)

// ---------------------------------------------------------------- grants

/**
 * `source` grants `what` (a bit name, a permission) to `target`, for `duration`
 * deciseconds of target's clock when given, else until revoke(). The grant is present while any source
 * holds it. Returns TRUE when it was not present before.
 */
/proc/legacy_grant(datum/target, what, source = "grant" as text, duration as num) as num
	if(!target || (isdatum(target) && QDELING(target)))
		return FALSE
	. = rx_ledger_add(target, RELK_GRANT, what, source)
	if(duration)
		after(target, duration, GLOBAL_PROC_REF(rx_grant_expire), key = "grant:[what]:[source]", with = list(target, what, source), keeps_dead = TRUE)

/// Withdraws `source`'s hold on `what`. Returns TRUE when the grant is gone (no source left).
/proc/legacy_revoke(datum/target, what, source = "grant" as text) as num
	if(!target)
		return FALSE
	return rx_ledger_remove(target, RELK_GRANT, what, source)

/proc/rx_grant_expire(datum/target, what, source as text) as null
	if(target && !QDELETED(target))
		legacy_revoke(target, what, source)

/// TRUE while `what` is granted to `target` by any source.
/proc/legacy_granted(datum/target, what) as num
	return rx_ledger_has(target, RELK_GRANT, what)

// ---------------------------------------------------------------- membership

// MEMBER relations live in the kernel's one membership store (controllers/kernel/membership.dm). A key is what
// members belong to: a /datum/system's type (its singleton is the owner), a capability type, or any datum used as
// a system. join() / leave() are the relation API: they add the source, publish both ends (rel_member on the
// system, rel_member_of on the member) and run the system's on_join() / on_leave() hook.

/// The membership key of `system`: a /datum/system stands for its type, anything else for itself.
/proc/member_key(system /*: /datum|path|text */) /*returns: param(system)|path*/
	if(istype(system, /datum/system))
		var/datum/system/S = system
		return S.type
	return system

/// `E` joins `system` (a /datum/system, its type, a capability type, or any datum used as a system), held by
/// `source` (a capability key, a datum, text), optionally under `role` (indexed for members_of(system, role)).
/// Returns TRUE on first membership.
/proc/join(system /*: /datum|path|text */, datum/E, source /*: /datum|path|text */ = "join", role = null as text) as num
	if(!system || !E || QDELING(E))
		return FALSE
	var/datum/owner = rx_member_owner(system)
	if(owner && QDELING(owner))
		return FALSE
	if(!isnull(role) && istype(owner, /datum/system))
		var/datum/system/declared = owner
		if(length(declared.roles) && !(role in declared.roles))
			CRASH("join: [role] is not a role of [declared.type] (it declares [jointext(declared.roles, ", ")])")
	. = member_join(system, E, source, role)
	if(!.)
		return
	if(owner)
		rx_ledger_publish(owner, RELK_MEMBER, E)
	if(istype(owner, /datum/system))
		var/datum/system/S = owner
		S.on_join(E)

/// `source` withdraws E from system (`all`: every source). Returns TRUE when E is no longer a member.
/proc/leave(system /*: /datum|path|text */, datum/E, source /*: /datum|path|text */ = "join", all = FALSE as num) as num
	if(!system || !E)
		return FALSE
	. = member_leave(system, E, source, all)
	if(!.)
		return
	var/datum/owner = rx_member_owner(system)
	if(owner)
		rx_ledger_publish(owner, RELK_MEMBER, E)
	if(istype(owner, /datum/system))
		var/datum/system/S = owner
		S.on_leave(E)

/// The datum a membership key stands for, when there is one: the system itself, the registered singleton of a
/// /datum/system type, or the datum used as a system. A capability type has none.
/proc/rx_member_owner(system /*: /datum|path|text */) as /datum
	if(isdatum(system))
		return system
	if(ispath(system, /datum/system))
		return system_table()[system]
	return null

/// TRUE when `E` is a member of `system` through any source.
/proc/is_member(system, datum/E) as num
	return member_is(system, E)

// ---------------------------------------------------------------- teardown

/// Phase 4 of a datum's destruction (own_teardown): every listener record it is an end of goes, it leaves
/// every system it joined, and its ledger is dropped. Both ends are cleaned, so nothing keeps it alive.
/proc/rx_teardown(datum/D) as null
	lookup_reads_source_gone(D)
	var/datum/type_table/engine_table = type_table_cache()[D.type]
	if(engine_table?.hook_flags & ENGINE_HOOK_DESTROY)
		engine_holder_destroy(D)
	if(D.rx?.activations || D.rx?.sourced)
		activations_teardown(D)
	if(D.rx?.stats)
		stat_sources_teardown(D)
	if(D.seq_states)
		seq_teardown(D) // its sequence states go first: they leave their sweeps themselves
	member_teardown(D) // a member with no reaction state still leaves what it joined
	var/datum/rx_state/S = D.rx
	if(!S)
		return
	if(isatom(D))
		look_worn_release(D) // a look that dies shows nothing worn or held any more; a draw that showed nothing still watched (look_key is null then)
	if(S.every_hop_on)
		every_hop_forget(D)
	// ALLOW(ownership): flyweight or pooled framework bookkeeping: the framework is the accessor, not a holder of a relation
	D.rx = null
	rx_state_end(S)

/// The part of rx_teardown() that needs only the state: its listeners leave, its relations clear, and the slot it took (its relations)
/// is released, or the slot table would keep it alive. A queued change for its owner is not removed: the next rx_drain() skips any entry
/// whose handle no longer resolves (delivery.dm), which drops it. rx_teardown() ends a destroyed datum's state here, and a bulk retirement
/// the state of a datum it took without a teardown (rx_forget_retired()).
/proc/rx_state_end(datum/rx_state/S) as null
	for(var/datum/rx_listener/L as anything in S.listeners?.Copy())
		rx_listener_remove(L)
	for(var/datum/rx_listener/L as anything in S.listening?.Copy())
		rx_listener_remove(L)
	if(S.reservations)
		rel_clear(S, nameof(S.reservations))
	if(S.lookup_scope)
		rel_clear(S, nameof(S.lookup_scope))
	if(S.containment_ledger)
		rel_clear(S, nameof(S.containment_ledger))
	if(S.handle_slot)
		slot_release(S)

/// A bulk retirement took `S`'s owner without a teardown (expedition region_retire_accepted(): the runtime hands out the states its retired
/// datums named through `rx`, which only a state's owner does). Its activations went with the level (a retired reference reads null), and
/// the state ends as rx_teardown() ends it: listeners leave, relations clear, its slot is released.
/// Returns how many of its activations were still live (outside the level; traced by the caller's log, dropped with the state).
/proc/rx_forget_retired(datum/rx_state/S) as num
	. = 0
	for(var/datum/activation/A as anything in S.activations)
		if(A && !QDELETED(A))
			.++
	// The activations retired with their holder (a retired reference reads null): nothing is left to deactivate, only the lists to drop.
	S.activations = null
	if(S.sourced)
		rel_clear(S, nameof(S.sourced))
	S.rel_scopes = null
	S.op_dispatch_memo = null
	S.op_provider_memo = null
	rx_state_end(S)
