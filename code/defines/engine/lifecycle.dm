// Destruction as a framework transaction (roadmap L track, doc/rewrite/lifecycle.md).
// destroy_transaction() (code/library/lifecycle/transaction.dm) runs these in
// order; SSgarbage accumulates per-phase timing on /datum/qdel_item for the
// "per-phase destroy time" test (doc §8) and for live diagnostics, the same
// way it already times Destroy() itself.
#define LIFECYCLE_PHASE_GUARD 1
#define LIFECYCLE_PHASE_MIND 2
#define LIFECYCLE_PHASE_UNBIND 3
#define LIFECYCLE_PHASE_DEMATERIALIZE 4
#define LIFECYCLE_PHASE_CONTENTS 5
#define LIFECYCLE_PHASE_LINKS 6
#define LIFECYCLE_PHASE_TEARDOWN 7
#define LIFECYCLE_PHASE_EFFECTS 8
#define LIFECYCLE_PHASE_DESTROY 9
#define LIFECYCLE_PHASE_SCRUB 10
#define LIFECYCLE_PHASE_COUNT 10
/// Not a phase: destroy_phase once the transaction released the datum's slot (lifecycle_release_slot()). Nothing may name the datum after it.
#define LIFECYCLE_PHASE_SLOTS_RELEASED 11

/// A human label for a LIFECYCLE_PHASE_* id, for logs and test output.
#define LIFECYCLE_PHASE_NAME(id) (list("guard", "mind", "unbind", "dematerialize", "contents", "links", "teardown", "effects", "destroy", "scrub")[id])

/// From this phase on an entity refuses new ownership, relations, timers, hooks, tasks and
/// contents adoption (ownership.md sec 1.1 O5): the one predicate every accessor checks
/// through OWN_GUARD() (code/engine/refs/guard.dm).
#define LIFECYCLE_REFUSE_PHASE LIFECYCLE_PHASE_GUARD
/// TRUE while D is in its destroy transaction at or past LIFECYCLE_REFUSE_PHASE, done, or
/// already marked for deletion (gc_destroyed: queued, or doomed by a destroy batch).
#define LIFECYCLE_DYING(D) ((D).destroy_phase >= LIFECYCLE_REFUSE_PHASE || (D).gc_destroyed)

// ---- The destroy transaction's steps: the one declared sequence ----
// destroy_transaction_phases() runs GLOB.destroy_step_sequence in order and nothing else, so a
// step (the contents release check, say) cannot drift to the wrong phase: its place is here.
// Each step is timed onto, and sets the datum's destroy_phase to, its LIFECYCLE_PHASE_*.
#define DESTROY_STEP_GUARD 1
#define DESTROY_STEP_LEAVE_REGISTRIES 2
#define DESTROY_STEP_MIND 3
#define DESTROY_STEP_UNBIND 4
#define DESTROY_STEP_DEMATERIALIZE 5
#define DESTROY_STEP_CONTENTS_RESOLVE 6
#define DESTROY_STEP_CONTENTS_SPILL 7
#define DESTROY_STEP_CONTENTS_CHECK_RELEASED 8
#define DESTROY_STEP_LINKS 9
#define DESTROY_STEP_TEARDOWN 10
#define DESTROY_STEP_EFFECTS 11
#define DESTROY_STEP_DESTROY 12
#define DESTROY_STEP_EFFECTS_AFTER 13
#define DESTROY_STEP_SCRUB 14
#define DESTROY_STEP_POSTCONDITION 15
#define DESTROY_STEP_COUNT 15
/// The LIFECYCLE_PHASE_* each step belongs to (timing and destroy_phase).
#define DESTROY_STEP_PHASES list(LIFECYCLE_PHASE_GUARD, LIFECYCLE_PHASE_GUARD, LIFECYCLE_PHASE_MIND, LIFECYCLE_PHASE_UNBIND, LIFECYCLE_PHASE_DEMATERIALIZE, LIFECYCLE_PHASE_CONTENTS, LIFECYCLE_PHASE_CONTENTS, LIFECYCLE_PHASE_CONTENTS, LIFECYCLE_PHASE_LINKS, LIFECYCLE_PHASE_TEARDOWN, LIFECYCLE_PHASE_EFFECTS, LIFECYCLE_PHASE_DESTROY, LIFECYCLE_PHASE_EFFECTS, LIFECYCLE_PHASE_SCRUB, LIFECYCLE_PHASE_SCRUB)
#define DESTROY_STEP_PHASE(step) (DESTROY_STEP_PHASES[step])
#define DESTROY_STEP_NAME(step) (list("guard", "leave registries", "mind", "unbind", "dematerialize", "contents: resolve slots", "contents: spill owned", "contents: check released", "links", "teardown", "effects", "destroy", "effects after", "scrub", "postcondition")[step])

// ---- Declared references ----
// Ownership kinds and their declarations live in code/defines/engine/ownership.dm
// (doc/rewrite/ownership.md).

/// Declared destruction effects (phase 6): DATA is a `new /datum/destroy_effects_data(...)`
/// with named arguments, built once per type. Replaces message/sound/debris/
/// neighbour-smoothing bodies in Destroy().
#define DESTROY_EFFECTS(PATH, DATA) ##PATH/destroy_effects() { var/static/datum/destroy_effects_data/data = DATA; return data; }

// ---- Object pools (code/engine/state/pool.dm, lifecycle.md §4.1) ----
/// /datum/var/pool_state values. Null: the datum is not pooled.
#define POOL_STATE_FREE 1
#define POOL_STATE_TAKEN 2
/// Released while poisoning was on: never handed out again, and every
/// POOL_ASSERT_LIVE on it crashes.
#define POOL_STATE_POISONED 3

/// pool_reset_plan() values: a field reset to its initial value, and a list New() allocated (kept, emptied).
#define POOL_RESET_VALUE 1
#define POOL_RESET_LIST 2


/// First line of a pooled type's procs: crashes when the object was released
/// (poisoned) or is sitting in the pool, catching use after release.
#define POOL_ASSERT_LIVE(D) if((D).pool_state != POOL_STATE_TAKEN) { pool_use_after_release(D); }

/// PATH refuses qdel() unless forced (singletons, registries, pooled objects):
/// the object is left untouched. See /datum/proc/lifecycle_keep().
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
// A test build treats an unforced qdel() of a kept type as a bug: a kept type is "never deleted", so something that deletes one means the mark is
// wrong (and its holders keep an object they believe is gone). A test that checks the refusal itself sets GLOB.lifecycle_keep_expected first.
GLOBAL_VAR_INIT(lifecycle_keep_expected, FALSE) //: num|null
#define LIFECYCLE_KEEP_UNLESS_FORCED(PATH) ##PATH/lifecycle_keep(force as num) { if(!force && !GLOB.lifecycle_keep_expected) { stack_trace("unforced qdel() of [type], which is marked LIFECYCLE_KEEP_UNLESS_FORCED: nothing may delete it, or the mark is wrong"); } return !force; }
#else
#define LIFECYCLE_KEEP_UNLESS_FORCED(PATH) ##PATH/lifecycle_keep(force as num) { return !force; }
#endif
/// PATH refuses every qdel(), forced or not.
#define LIFECYCLE_KEEP_ALWAYS(PATH) ##PATH/lifecycle_keep(force as num) { return TRUE; }

/// datum_flags bit (bits 0 to 3 are code/defines/base/flags.dm's): the atom's own init frame past Initialize() is open (its setup() hooks, or a map-loaded
/// atom's after_init() entries waiting for the load frame): init_open_begin()/init_open_end(), code/engine/change/refresh.dm.
#define DF_INIT_OPEN (1<<4)
/// datum_flags bit: the atom is under construction, from InitAtom()'s start to its birth after its setup() rows (code/world/systems/atoms_init.dm).
/// Its own writes are silent then (state_changed(), construction_note()); the birth publishes each var it wrote once.
#define DF_CONSTRUCTING (1<<5)
/// datum_flags bit: the atom under construction noted a var for its birth (construction_note()), so its birth looks its notes up.
#define DF_CONSTRUCT_NOTED (1<<6)
/// datum_flags bit: a fresh atom of the boot map load is held out of every queue until its type's look verdict is known (boot_created_hold(), code/engine/change/look_stamp.dm).
/// A mark of a held atom does nothing; the boot settle marks it once, or drops it when its type's default look is empty.
#define DF_BOOT_HELD (1<<7)
/// A private builder owns the end of this child init frame until the complete tree is checked.
#define DF_TREE_BIRTH (1<<8)
/// Factory requested private initialization. Consumed before building any children.
#define DF_PRIVATE_ROOT (1<<9)
