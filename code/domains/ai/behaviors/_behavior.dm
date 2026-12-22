// /datum/ai_behavior — the unit of AI action.
//
// Behaviors are FLYWEIGHTS. One instance per type ever, fetched via
// get_behavior(typepath). Per-mob runtime state (cooldowns, charges) lives
// on the brain or on the source item, NOT on the behavior. Behavior procs are
// pure functions over (brain, target, source).
//
// Lifecycle: evaluate -> start -> tick* -> stop.
//
//   evaluate(brain, source) returns null (ineligible) or AI_RESULT(score, target).
//   start(brain, target, source) runs once when the brain picks this behavior.
//   tick(brain, target, source) runs every fast tick while active; returns
//     BEHAVIOR_CONTINUE / DONE / INTERRUPTED / FAILED.
//   stop(brain, target, source, reason) cleanup.
//
// All initial(var) values are immutable defaults — DO NOT assign to src.* in
// behavior code unless you're prepared for every mob in the round to share
// that change. State lives on brain.behavior_state_of(type) (cooldowns) or on
// the source.
//
// STANCE CONVENTION: Most behaviors call simple_mob.attack_target() / shoot_target()
// directly, which bypass the click pipeline and don't consult combat mode. If a
// behavior instead routes through the click pipeline — e.g. IAttack() on a
// humanoid mob, which becomes ClickOn(), which dispatches by input_stance() — the
// behavior MUST call owner.set_use_stance() before calling, and restore it in stop().
// HURT for kill behaviors, GRAB for vore-style restraint behaviors, DISARM for
// shoves. HELP is for medical / friendly behaviors. The `valid_intents` field
// on this datum is used by player verbs to gate which intents can trigger the
// move; AI ignores it.

GLOBAL_LIST_EMPTY(behaviors) //: list(path = /datum/ai_behavior)

/proc/get_behavior(type /*: path */) as /datum/ai_behavior
	. = GLOB.behaviors[type]
	if(!.)
		. = new type()
		GLOB.behaviors[type] = .

/datum/ai_behavior
	/// Human-readable; used in radial menus + logs.
	var/name = "abstract behavior" as text
	var/desc = "" as text
	var/icon_state = null         /* optional radial icon */ //: text|null

	/// Bitmask of INTENT_* flags the behavior is valid under. Used only by
	/// player-controlled mobs; AI ignores. Default: hurt-only.
	var/valid_intents = INTENT_HURT_FLAG as num

	/// Class for the priority-class comparator. INTERRUPT > OVERRIDE > NORMAL > IDLE.
	var/priority_class = BEHAVIOR_PRIORITY_NORMAL as num

	/// Cooldown after a successful execution, in deciseconds. 0 = no cooldown.
	/// Applied to brain.behavior_state_of(type) for innate behaviors only —
	/// item-granted behaviors (requires_held_source = TRUE) MUST gate via the
	/// source's own state (e.g. gun.next_fire_time, grenade.active). The
	/// combat_ai_item_granted_behaviors_have_no_brain_cooldown unit test
	/// enforces this.
	var/cooldown = 0 as num


	/// Bitmask description of what evaluate()'s target field will be.
	var/target_kind = TARGET_MOB as num

	/// Range constraints. Optional; behaviors can compute their own.
	var/min_range = 0 as num
	var/max_range = INFINITY as num

	/// Signal types the brain should subscribe this behavior's owner to so the
	/// brain re-evaluates only when something relevant changes. Empty = re-eval
	/// every slow tick.
	var/list/eval_triggers = null //: list(text)

	/// If TRUE, the brain marks itself busy() during start/tick, blocking new
	/// behavior selection. For long windup attacks like charge_slam.
	var/blocks_reselection = FALSE as num

	/// If TRUE, the behaviour is one action that start() does and answers BEHAVIOR_DONE for: the brain runs it and ends it in one call (run_instant()) without
	/// making it the active behaviour. A tick() it has is never called.
	var/instant = FALSE as num

	/// If TRUE, the behavior should be considered even if the brain has no
	/// primary_threat (e.g. wander, idle_speak).
	var/no_threat_required = FALSE as num

	/// If TRUE, the behavior's source must be in the mob's hands (granted from
	/// a held item).
	var/requires_held_source = FALSE as num

	/// Deciseconds between ticks of this behaviour while it is the active one: null is ACTION_TICK (today's rate for every behaviour).
	/// IDLE and BACKGROUND behaviours stretch x3 while their mob is below RELEVANCE_VISIBLE (interval_for()); NORMAL and above never do.
	var/tick_interval = null //: num|null

// ---------------------------------------------------------------------------
// Lifecycle hooks. Override in subtypes.
// ---------------------------------------------------------------------------

/// Score this behavior's current desirability.
/// Returns null/0 if ineligible, or AI_RESULT(score, target) where score is
/// a positive number and target is the atom the behavior wants to act on.
/datum/ai_behavior/proc/evaluate(datum/ai_brain/brain, atom/source) as /list /*returns: list(text = /mob|/obj/item|/obj/machinery|/turf|null|num)*/
	return null

/// Called once when the brain commits to running this behavior.
/// Default sets click cooldown if applicable and faces the target.
/datum/ai_behavior/proc/start(datum/ai_brain/brain, atom/target, atom/source) as num|null
	var/mob/living/owner = brain.get_owner()
	if(!owner)
		return BEHAVIOR_FAILED
	if(ismob(target) || isobj(target) || isturf(target))
		owner.face_atom(target)
	if(blocks_reselection)
		owner.ai_busy_begin(5 MINUTES)
	return BEHAVIOR_CONTINUE

/// Called every fast tick while this behavior is active. Default returns DONE
/// — a behavior with no tick body runs once on start() and finishes.
/datum/ai_behavior/proc/tick(datum/ai_brain/brain, atom/target, atom/source) as num
	return BEHAVIOR_DONE

/// Called when the behavior ends (DONE/INTERRUPTED/FAILED/QDEL). Subtypes
/// should clean up timers, overlays, telegraphs etc here. Always call ..()
/// — the base ends the busy hold.
/datum/ai_behavior/proc/stop(datum/ai_brain/brain, atom/target, atom/source, reason as num) as null
	if(blocks_reselection)
		brain.get_owner()?.ai_busy_end()
	if(reason == BEHAVIOR_STOP_COMPLETED && cooldown)
		brain.set_cooldown(type, source, cooldown)
	else if(reason == BEHAVIOR_STOP_FAILED)
		brain.set_cooldown(type, source, BEHAVIOR_FAIL_COOLDOWN)
	return

/// Called when one of the behavior's eval_triggers fires. Default re-runs
/// brain.invalidate_selection() so the active behavior gets re-considered.
/// Additional positional args appear in the implicit `args` list.
/datum/ai_behavior/proc/on_signal(datum/ai_brain/brain, sig_type) as null
	brain.invalidate_selection()
	return

// ---------------------------------------------------------------------------
// Helpers usable by subtypes.
// ---------------------------------------------------------------------------

/// True if the behavior's cooldown (per-source if item-granted) has expired.
/datum/ai_behavior/proc/is_off_cooldown(datum/ai_brain/brain, atom/source) as num
	return !brain.cooldown_active(type, source)

/// Override to limit a behavior to a specific mob shape. Cheaper than checking
/// in evaluate() because the brain caches eligibility once per slow tick.
/datum/ai_behavior/proc/applicable_to(mob/living/owner) as num
	return TRUE

/// Deciseconds until this behaviour's next tick for `brain`'s mob: its tick_interval, stretched x3 for an IDLE or BACKGROUND
/// behaviour whose mob no player can see (below RELEVANCE_VISIBLE). NORMAL and higher never stretch.
/datum/ai_behavior/proc/interval_for(datum/ai_brain/brain) as num
	var/t = isnull(tick_interval) ? ACTION_TICK : tick_interval
	if(priority_class <= BEHAVIOR_PRIORITY_IDLE && brain?.holder && stat_value(brain.holder, STAT_RELEVANCE) < RELEVANCE_VISIBLE)
		t *= IDLE_STRETCH
	return t
