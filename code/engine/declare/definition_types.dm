// engine core: DEF types (doc/rewrite/archive/object_model_core.md).
//
// Every DEF is a singleton built once by the registry (registry.dm). Its
// declaration vars are read-only after boot; the registry writes the
// compiled_* / id vars once, during build. Nothing per entity lives on a DEF:
// per-entity state is on the entity's /datum/scheduler_record, per-scheduler state on
// the scheduler. That is what makes "shared mutable per-type config"
// impossible by construction.
//
// Paths live under /datum/core_definition/ because /datum/event and /datum/effect already
// exist in this codebase (xenoarch and random events).

/datum/core_definition
	/// A type whose abstract_type is its own path is not instantiated.
	abstract_type = /datum/core_definition
	/// Only built by registries that name it explicitly (unit tests that
	/// need deliberately broken declarations).
	var/registry_skip = FALSE as num

// ===================================================================== behaviours

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/scheduled_behaviour)
/datum/scheduled_behaviour
	parent_type = /datum/core_definition
	abstract_type = /datum/scheduled_behaviour
	var/name as text|null
	/// Target interval between tick() calls, deciseconds. 0: no cadence.
	var/every = 0 as num
	/// Hard staleness bound, deciseconds. 0: 4 * every. Rings close to it borrow budget.
	var/max_interval = 0 as num
	/// Seconds. A tick with a larger dt is split into equal substeps.
	var/max_dt = 0 as num
	/// Seconds. Fixed-step discrete work: on_step(E) runs once per step elapsed.
	var/step_interval = 0 as num
	/// Max on_step() calls per tick; the rest is dropped and counted as a breach.
	var/max_catchup = 5 as num
	/// CLOCK_* domain id. dt is scaled by the entity's rate in that domain.
	var/clock //: num|null
	/// LANE_*.
	var/lane = LANE_SIMULATION as num
	/// Behaviour types this one runs after (topological, compiled at boot).
	var/list/order_after //: list(text)
	/// Interval per relevance level: list(NONE, NEAR, VISIBLE, WATCHED), each
	/// deciseconds, RELEVANCE_PARK, or null for `every`. Null list: `every` always.
	var/list/relevance //: list(text|num)
	/// Channels on the entity that wake this behaviour (on_wake).
	var/wake_on = 0 as num
	/// Declared fields (fields.dm) of `reads_of` this behaviour reads to decide there is work.
	/// The registry ORs their channels into wake_on at boot; list only the other channels there.
	var/list/reads //: list(list(text|path)|text)
	var/reads_of //: text|null
	/// Native (Rust-owned) watch bits; see native.dm.
	var/wake_on_native = 0 as num
	/// Check spec: on_wake runs only when it passes.
	var/wake_if //: num|text|/datum/entry/part|null
	/// Check specs gating roster membership (re-checked only when their
	/// depends_on channels change).
	var/list/requires //: list(text)
	/// Output channel. Behaviours waking on it are ordered after this one.
	var/produces = 0 as num
	/// Deciseconds. on_wake runs at most this often per entity: wakes in between are
	/// coalesced (their bits unioned) and delivered by a deadline when the interval ends.
	var/min_interval = 0 as num
	/// RUNLEVEL_* mask. Outside these runlevels the behaviour's rings don't run (one test per
	/// ring per pass, none per entity) and resume without catch-up. 0: every runlevel.
	var/runlevels = 0 as num
	/// The measurement system this behaviour's cost is charged to (code/world/kernel/measure/systems.dm): set to
	/// override the rule that derives it from the type path.
	var/system_key //: text

	// ---- compiled by the registry ----
	var/id = 0 as num
	/// Fixed-step behaviours: this behaviour's index in rec.steps (the step accumulators).
	var/step_idx = 0 as num
	var/clock_idx = 0 as num
	var/datum/requirement_definition/compiled_wake_if
	var/list/compiled_requires //: list(/datum/requirement_definition)
	var/requires_mask = 0 as num
	/// Resolved intervals per relevance level (4 numbers, 0 = no cadence).
	var/list/compiled_intervals //: list(num)
	var/compiled_max_interval = 0 as num
	/// wake_on | requires_mask, the channels this behaviour contributes to listen masks.
	var/interest = 0 as num
	/// Index of the measurement system (km_bind_behaviours()); 0 until the registry binds it.
	var/system_idx = 0 as num //: num


/datum/scheduled_behaviour/proc/tick(datum/E, dt as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/scheduled_behaviour/proc/on_wake(datum/E, changes as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/scheduled_behaviour/proc/on_deadline(datum/E) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/scheduled_behaviour/proc/on_step(datum/E) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/// A deadline set with a sub-key (deadline_deadline(E, delay, B, sub)), sub >= DEADLINE_SUB_STAGE.
/datum/scheduled_behaviour/proc/on_keyed_deadline(datum/E, sub as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/scheduled_behaviour/proc/on_start(datum/E) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/scheduled_behaviour/proc/on_stop(datum/E) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/// The entity `E` is being destroyed. Runs in the destroy transaction's phase 4, before the
/// declared links (ref_one()/owns_one()) are cleared, so E's vars still read; on_stop follows in phase 5.
/// Every attached behaviour gets it, started or not. The behaviour's destroy hook: put teardown
/// here instead of a Destroy() override on the entity.
/datum/scheduled_behaviour/proc/on_entity_destroy(datum/E) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/// Rust-owned watch delivery (native.dm).
/datum/scheduled_behaviour/proc/on_native(datum/E, native_bits as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/// A behaviour synthesised from a decl's reacts/ticks row: calls a
/// proc on the entity itself (src is the entity, typed).
/datum/scheduled_behaviour/inline
	abstract_type = /datum/scheduled_behaviour/inline
	var/call_path //: path|null
	var/mode //: text|null

/datum/scheduled_behaviour/inline/tick(datum/E, dt as num)
	call_named(E, call_path, dt)

/datum/scheduled_behaviour/inline/on_wake(datum/E, changes as num)
	call_named(E, call_path, changes)

/datum/scheduled_behaviour/inline/on_deadline(datum/E)
	call_named(E, call_path)

// ===================================================================== relations

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/relation_definition)
/datum/relation_definition
	parent_type = /datum/core_definition
	abstract_type = /datum/relation_definition
	var/name as text|null
	/// A source has at most one edge of this relation.
	var/source_single = FALSE as num
	/// A target has at most one edge of this relation.
	var/target_single = FALSE as num
	/// REL_REPLACE or REL_REFUSE when a single end is already taken.
	var/conflict = REL_REPLACE as num
	/// REL_END_UNLINK or REL_END_DELETE_OTHER when that end is deleted.
	var/on_source_delete = REL_END_UNLINK as num
	var/on_target_delete = REL_END_UNLINK as num
	/// Check spec (actor = source, target = target); the edge counts as active only while it passes.
	var/active_if //: num|text|/datum/entry/part|null
	/// Check spec (actor = source, target = target): the edge holds only while it passes and is
	/// unlinked outright the moment it fails (range, same-z, visibility), rather than just losing
	/// its contributions. Runs alongside active_if off the same watched channels.
	var/holds_while //: num|text|/datum/entry/part|null
	/// REL_ONE_TO_ONE, REL_ONE_TO_MANY, REL_MANY_TO_MANY or REL_SYMMETRIC (sets source_single /
	/// target_single at registration). Null: the singles as written.
	var/shape //: text|num|null
	/// Framework-maintained view vars: the source's var naming its target (1:1 from the source),
	/// and the target's var naming its source. Raw writes are banned (ownership_lint.py).
	var/source_view //: text|null
	var/target_view //: text|null
	/// List-undo: a list var on the target the source is added to on link and removed from on
	/// unlink (alternate_appearance viewers, lg_imageholder, song listeners, multicam).
	var/undo_list //: text|null
	/// A proc name on the source recomputing a view from linked() after every structural change
	/// (omni filter/mixer port roles).
	var/derived_view //: text|null
	/// Bundles whose relation fields (contributes, grants_*) are merged in.
	var/list/include //: list(path)

	var/id = 0 as num
	var/datum/requirement_definition/compiled_active_if
	var/datum/requirement_definition/compiled_holds_while

/// Hooks get both ends, never null: an end being deleted is QDELETED but not null.
/datum/relation_definition/proc/on_link(datum/source, datum/target) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/datum/relation_definition/proc/on_unlink(datum/source, datum/target) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

/// A member leaving through its own domain proc (relation_leave()): a cloning pod releasing its
/// occupant record, a jukebox listener walking off, a resleever, a conveyor switch. Runs before
/// the edge is unlinked; `member` is the end that asked.
/datum/relation_definition/proc/on_member_leave(datum/source, datum/target, datum/member) as null
	SHOULD_NOT_SLEEP(TRUE)
	return

// ===================================================================== checks

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/requirement_definition)
/datum/requirement_definition
	parent_type = /datum/core_definition
	abstract_type = /datum/requirement_definition
	/// Channels whose change can flip the answer (on the actor unless noted).
	var/depends_on = 0 as num
	/// Parameter (resolved against the actor if it is FROM_VAR(...)).
	var/arg //: json|path|/datum|/client|null
	/// Cache key (set by definition_check_get()).
	var/key as text|null

/// Returns null when the check passes, else a short reason.
/datum/requirement_definition/proc/why_not(datum/actor, datum/target) as text
	SHOULD_NOT_SLEEP(TRUE)
	return null

// ===================================================================== derived

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/derived_definition)
/datum/derived_definition
	parent_type = /datum/core_definition
	abstract_type = /datum/derived_definition
	/// Name used by derived_derived(E, name); defaults to the type path.
	var/name //: text|null
	/// Channels on the entity that make the value dirty.
	var/inputs = 0 as num
	/// Other derived names used as inputs (ordered before this one).
	var/list/derived_inputs //: list(text)
	/// Output channel raised when the value changes (0: lazy only, no channel).
	var/channel = 0 as num
	/// Deciseconds: recompute on read if older (engine-owned inputs).
	var/max_age = 0 as num
	/// Check spec for DERIVE() rows.
	var/expr //: num|text|/datum/entry/part|null

	var/idx = 0 as num
	var/order = 0 as num
	var/datum/requirement_definition/compiled_expr

/// Plain derived values compute from the entity.
/datum/derived_definition/proc/compute(datum/E) as num
	SHOULD_NOT_SLEEP(TRUE)
	if(compiled_expr)
		return isnull(compiled_expr.why_not(E, null))
	return null

// ===================================================================== clocks

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/clock_definition)
/datum/clock_definition
	parent_type = /datum/core_definition
	abstract_type = /datum/clock_definition
	var/id //: text|null
	var/idx = 0 as num
	var/min_rate = 0 as num
	var/max_rate = 10 as num

// ===================================================================== services

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/service_definition)
/// Global observers: wake_on_any = list(type = mask). on_changes(E, bits)
/// runs once per tick per entity with the union of bits.
/datum/service_definition
	parent_type = /datum/core_definition
	abstract_type = /datum/service_definition
	var/list/wake_on_any //: list(path)
	var/id = 0 as num

/datum/service_definition/proc/on_changes(datum/E, bits as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	return




/datum/scheduled_behaviour/internal
	abstract_type = /datum/scheduled_behaviour/internal
