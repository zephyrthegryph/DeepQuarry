// /datum/ai_brain — the coordinator. Replaces /datum/ai_holder for any mob
// with use_modern_ai = TRUE.
//
// Lean by design — under 10 instance vars, no behavioural code on the brain
// itself. All decisions are delegated to /datum/ai_behavior and
// /datum/target_selector singletons. State that can't be class-level lives in
// the world model (per-tick perception) or behavior_state (per-mob cooldowns).
//
// Scheduled by two behaviours on the mob (scheduling.dm): a strategic loop (2 s) and a
// tactical loop (0.25 s, only while it has a combat target). They park by the mob's relevance
// and clock; a calm brain hibernates on mob chunks until something moves near it.

#define AI_START_PROCESSING(B) B.start_loop(AI_PROCESSING)
#define AI_STOP_PROCESSING(B) B.stop_loop(AI_PROCESSING)
#define AI_START_FASTPROCESSING(B) B.start_loop(AI_FASTPROCESSING)
#define AI_STOP_FASTPROCESSING(B) B.stop_loop(AI_FASTPROCESSING)

/datum/ai_brain
	// --- Scheduling ---
	var/mob/living/holder = null    // the mob this brain drives; its behaviours run the loops.
	var/process_flags = 0 as num           // loops asked for: AI_PROCESSING / AI_FASTPROCESSING.

	// --- Configuration ---
	var/intelligence = AI_NORMAL as num    // Tiered AI level, mirroring legacy holder.
	var/vision_range = 7 as num
	var/autopilot = FALSE as num           // If TRUE, brain ticks even when a player is in the mob.

	// --- Cached perception. `model` not `world` — `world` is a BYOND global. ---
	var/datum/world_model/model = null

	// --- Targeting ---
	var/mob/living/primary_threat = null     // single "current enemy" slot
	var/list/target_selector_chain = null /* list of typepaths, queried in order */ //: list(path /datum/target_selector/closest)

	// --- Active action ---
	var/active_behavior_type = null   /* typepath of currently-running behavior */ //: path|null
	var/tmp/atom/active_target
	var/tmp/atom/active_source	// null for innate, else the item/modifier granting it
	var/selection_dirty = TRUE as num

	// --- Behavior aggregation ---
	var/list/effective_behaviors = null /* typepath => ref text of its source atom (see behavior_source()) or null */ //: list(path = /datum)
	/// The source atoms effective_behaviors names (a relation list: a deleted source leaves it).
	var/list/behavior_sources = null //: list(path = list(text|path|/datum = num))

	// --- Per-behavior state ---
	var/list/behavior_state = null /* one /datum/behavior_state per behavior type that has a cooldown or charges */ //: list(/datum/behavior_state)

	// Dispositions are standings (standings/standings.dm): grudges, effects and faction rows are rows on the mob, not a list on the brain.

	// --- Behavior trigger subscriptions ---
	var/list/subscribed_signals = null /* AI_TRIGGER_* => list(behavior_typepath, ...) */ //: list(text = list(path))

	// --- Tactical state (read by behaviors) ---
	var/last_attack_at = 0 as num // world.time of the most recent successful attack tick
	var/last_juke_at = 0 as num             // last world.time evasive_juke fired
	var/tmp/turf/home_turf	// for guard / return_home behaviors
	var/mob/leader = null  // for follow_leader / cooperative AI (a relation view)
	/// world.time when primary_threat first left view(). Used to mirror legacy
	/// ai_holder lose_target_timeout: the mob keeps pursuing for
	/// LOSE_THREAT_TIMEOUT deciseconds before dropping the target.
	var/lose_threat_at = 0 as num
	/// Dependency-driven strategic scheduling: the slow work waits `strategic_wait` from `strategic_set_at`. Events set the wait to zero
	/// (due now); a calm brain uses a long discovery cadence while combat stays responsive.
	var/strategic_set_at = 0 as num
	var/strategic_wait = 0 as num
	var/idle_strategic_interval = 10 SECONDS as num
	/// Tactics started so far (type => times): diagnostics for traces and the creature smoke tests.
	var/tmp/list/started_counts = null //: list(path = num)
	/// The interval the action loop was last armed with (action_interval()); poke_action_loop() re-arms a stretched one.
	var/tmp/armed_interval = 0 as num
	/// world.time of the last behaviour selection (pick_and_run()); engaged brains re-select at least every ENGAGED_RECHECK.
	var/last_pick_at = 0 as num
	/// The op the active tactic is waiting on (act_waiting()), null when none.
	var/datum/op_result/waiting_op = null
	/// What rebuild_behaviors() last built from: the innate list, the two flags the build injects from, and whether any entry had a source. An unchanged build is skipped.
	var/tmp/list/built_innate = null //: list(path)
	var/tmp/built_mauling = FALSE as num
	var/tmp/built_returns_home = FALSE as num
	var/tmp/built_sourced = FALSE as num
	/// Builds done and skipped as unchanged, and instant behaviours run without becoming active (diagnostics and the cost tests).
	var/tmp/rebuilds_done = 0 as num
	var/tmp/rebuilds_skipped = 0 as num
	var/tmp/instants_run = 0 as num
	/// Where the last strategic run's time went, in ms: rebuilding behaviours, the pack's backstop perception, the threat pick, behaviour selection and the
	/// instant behaviour it ran (a wander step goes through the op pipeline). ai_slow_tick_log() prints it so a slow run names its stage.
	var/tmp/list/strategic_stage_ms //: list(text = num)

CAPABILITIES(/datum/ai_brain)
	ref_one(nameof(holder), /mob/living)
	ref_one(nameof(primary_threat), /mob/living)
	ref_one(nameof(active_target), /atom)
	ref_one(nameof(active_source), /atom)
	ref_one(nameof(leader), /mob)
	ref_many(nameof(behavior_sources))
	owns_many(nameof(behavior_state), /datum/behavior_state)
	owns_one(nameof(model), /datum/world_model)
	ref_one(nameof(lord))
	ref_one(nameof(waiting_op))
	modes(nameof(ai_state))
	ref_one(nameof(destination))
	ref_one(nameof(home_turf))
	ref_one(nameof(path_goal))

/datum/ai_brain/New(mob/living/owner)
	if(!owner)
		stack_trace("ai_brain instantiated with no owner")
		spent(src)
		return
	rel_set(src, nameof(holder), owner)
	rel_set(src, nameof(model), new /datum/world_model(owner))
	target_selector_chain = list(/datum/target_selector/closest)
	rel_set(src, nameof(home_turf), get_turf(owner))
	manage_processing(AI_PROCESSING)
	// The holder's stat, injury, login, logout and standing notices reach the brain through the on_notice() entries of /mob/living's ai part
	// (mob_living.dm), not a grant per brain: a brain costs no observer.
	if(holder.client)
		on_holder_login(holder)
	rebuild_behaviors()
	STAMP(src, born_at, CLOCK_WORLD)
	var/datum/capability/ai_state/calm = ai_state_def(state_set()["calm"])
	set_ai_state(calm.type)
	seek_pack()
	return ..()


// effective_behaviors maps behaviour type -> the ref text of its source atom (or null): the brain owns no source.
// The atom itself is in behavior_sources, so a deleted source reads null through behavior_source().

/// A running behaviour is stopped (it ends ai_busy on holder) and the loops and chunk sleep are
/// cancelled while holder is still set; phase 4 then clears holder and holder.ai_brain.
/datum/ai_brain/lifecycle_prerelease()
	leave_pack("brain deleted")
	if(active_behavior_type)
		var/datum/ai_behavior/B = get_behavior(active_behavior_type)
		B.stop(src, active_target(), active_source(), BEHAVIOR_STOP_QDEL)
	manage_processing(0)
	return ..()

/datum/ai_brain/proc/get_owner() as /mob/living
	return holder

/datum/ai_brain/proc/get_leader() as /mob
	return leader

/datum/ai_brain/proc/set_leader(mob/new_leader) as null
	rel_set(src, nameof(leader), new_leader)
	// Following a mob that has a brain is swearing to it: the follower joins its pack as sworn (roles/roles.dm). A player or a brainless leader is only followed.
	if(!new_leader)
		unserve()
	else if(isliving(new_leader) && new_leader != holder)
		var/mob/living/lead = new_leader
		if(lead.ai_brain)
			serve(lead)

/// The atom granting behaviour `btype`, or null (innate, or the source was deleted).
/datum/ai_brain/proc/behavior_source(btype /*: path */) as /atom
	var/key = effective_behaviors?[btype]
	if(!key)
		return null
	var/atom/A = locate(key)
	return (A in behavior_sources) ? A : null

// ---------------------------------------------------------------------------
// Loop scheduling (scheduling.dm).
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/manage_processing(desired as num) as null
	if(desired & AI_PROCESSING)
		AI_START_PROCESSING(src)
	else
		AI_STOP_PROCESSING(src)

/// Legacy stance setter; accepted as a no-op. The brain has no stance enum.
/datum/ai_brain/proc/set_stance(_stance) as null
	return

/// Strategic tick. Slow — 2s in combat, idle_strategic_interval when calm.
/datum/ai_brain/proc/handle_strategicals() as null
	if(QDELETED(holder) || holder.stat >= DEAD)
		// Never qdel from the subsystem tick: the holder's Destroy (or a
		// revive via on_stat_change) owns the brain's lifetime. Just stop
		// ticking; on_stat_change re-arms processing if the mob comes back.
		ai_trace_log("[holder] brain: tick on dead/deleted holder, sleeping")
		manage_processing(0)
		return
	if(holder.client && !autopilot)
		return
	var/stage_t = TICK_USAGE
	rebuild_behaviors()
	stage_t = strategic_stage("rebuild", stage_t)
	// Perception is the pack's: this is only the backstop for a pack nothing has stirred for a window.
	pack?.perceive_if_due()
	stage_t = strategic_stage("perceive", stage_t)
	update_primary_threat()
	stage_t = strategic_stage("threat", stage_t)
	selection_dirty = TRUE
	if(primary_threat)
		// Combat: the quarter-second tactical loop owns behavior selection.
		defer_strategic(2 SECONDS)
		sync_fast_processing()
		return
	// Calm: this is the place no-threat behaviors (wander, idle speak, walk_to_destination, return_home, follow_leader, scavenge, ...) get
	// selected, on the slow cadence rather than per action tick.
	var/instants_before = instants_run
	var/idle_pending = pick_and_run()
	strategic_stage("pick", stage_t)
	if(active_behavior_type)
		// A tick-driven idle behavior is running: the loop drives it until it finishes.
		defer_strategic(2 SECONDS)
		return
	// An instant idle behavior just ran (a wander step, a bark): the next run of the loop picks again, as it did after a tick-driven one finished.
	defer_strategic(instants_run != instants_before ? 0 : idle_strategic_interval)
	// Only park when nothing idle wants to run and no one-shot walk is queued. A brain with an idle behavior scoring > 0 (or cooling down
	// toward one) stays on the slow cadence so it actually gets to act.
	if(!idle_pending && !destination())
		park_calm()

/// Records the ms since `t` against stage `name` of this run (the first stage of a run clears the last run's) and returns the new "since".
/datum/ai_brain/proc/strategic_stage(name as text, t as num) as num
	if(name == "rebuild" || !strategic_stage_ms)
		strategic_stage_ms = list()
	strategic_stage_ms[name] = TICK_USAGE_TO_MS(t)
	return TICK_USAGE

/// Tactical tick. Fast — 250ms. Runs while a threat exists OR while a
/// tick-driven behavior (combat or idle) is active; see sync_fast_processing.
/datum/ai_brain/proc/handle_tactics() as null
	if(QDELETED(holder) || holder.stat >= DEAD)
		manage_processing(0)
		return
	if(holder.client && !autopilot)
		return
	if(is_busy())
		return

	if(active_behavior_type)
		var/datum/ai_behavior/B = get_behavior(active_behavior_type)
		var/result = B.tick(src, active_target(), active_source())
		switch(result)
			if(BEHAVIOR_CONTINUE)
				// Still running: re-select only on an event (selection_dirty) or, engaged, once ENGAGED_RECHECK has passed.
				if(!primary_threat || (!selection_dirty && ELAPSED(src, last_pick_at, CLOCK_WORLD) < ENGAGED_RECHECK))
					return
				if(!selection_dirty)
					trace("engaged recheck (minimum interval)")
				pick_and_run()
				return
			if(BEHAVIOR_DONE)
				stop_active(BEHAVIOR_STOP_COMPLETED)
			if(BEHAVIOR_INTERRUPTED)
				stop_active(BEHAVIOR_STOP_INTERRUPTED)
			if(BEHAVIOR_FAILED)
				stop_active(BEHAVIOR_STOP_FAILED)

	if(!primary_threat)
		// Calm: idle selection lives on the slow cadence (handle_strategicals), never here.
		// If the idle behavior just finished, ask for a prompt re-pick on the next slow run.
		if(!active_behavior_type)
			strategic_wait = 0
		return

	if(!selection_dirty && active_behavior_type)
		return

	pick_and_run()

// ---------------------------------------------------------------------------
// Behavior aggregation.
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/rebuild_behaviors() as null
	if(!holder)
		return
	// Innate behaviors via the mob's getter — falls back to the default factory
	// for simple_mobs that haven't been hand-tuned yet.
	var/list/innate = TYPE_TABLE_GET(holder, get_ai_behaviors)
	if(!innate && istype(holder, /mob/living/simple_mob))
		innate = default_behavior_list_for(holder)
	var/list/held /*: list(/obj/item) */ = holder.get_all_held_items()
	var/list/effects = holder.body_effects()
	// Nothing held, no body effect, the same innate list and flags as the last build that had none of them: the result is the one already there.
	if(effective_behaviors && !built_sourced && !length(held) && !length(effects) && innate == built_innate && mauling == built_mauling && returns_home == built_returns_home)
		rebuilds_skipped++
		return
	rebuilds_done++
	var/list/old /*: list(path = /datum) */ = effective_behaviors
	effective_behaviors = list()
	rel_clear(src, nameof(behavior_sources))
	built_innate = innate
	built_mauling = mauling
	built_returns_home = returns_home
	built_sourced = FALSE

	if(innate)
		for(var/btype as anything in innate)
			effective_behaviors[btype] = null

	// Equipment-granted (held items).
	for(var/obj/item/I as anything in held)
		var/list/granted /*: list(path /datum/ai_behavior/aimed_shot|path /datum/ai_behavior/throw_grenade) */ = TYPE_TABLE_GET(I, item_granted_behaviors)
		if(granted)
			var/source_ref = ref(I) // effective_behaviors keeps the ref text only; the source itself is behavior_sources
			for(var/btype as anything in granted)
				rel_add(src, nameof(behavior_sources), I)
				effective_behaviors[btype] = source_ref
				built_sourced = TRUE

	// Modifier-granted (statuses, buffs).
	for(var/effect_type in effects)
		var/list/granted = body_effect_def(effect_type).get_granted_behaviors()
		if(granted)
			for(var/btype as anything in granted)
				rel_add(src, nameof(behavior_sources), holder)
				effective_behaviors[btype] = ref(holder)
				built_sourced = TRUE

	// Inject behaviors implied by legacy-compat flags so callers can flip
	// brain.returns_home = TRUE on a mob even after spawn and have it work.
	if(mauling && !effective_behaviors[/datum/ai_behavior/maul_unconscious])
		effective_behaviors[/datum/ai_behavior/maul_unconscious] = null
	if(returns_home && !effective_behaviors[/datum/ai_behavior/return_home])
		effective_behaviors[/datum/ai_behavior/return_home] = null

	resync_behavior_signals(old, effective_behaviors)

/// Maintains signal subscriptions: behaviors that listen to events get their
/// eval_triggers registered on the holder, with one shared dispatch proc.
/datum/ai_brain/proc/resync_behavior_signals(list/old_set, list/new_set) as null
	if(!holder)
		return
	LAZYINITLIST(subscribed_signals)
	for(var/btype in new_set)
		if(old_set && (btype in old_set))
			continue
		var/datum/ai_behavior/B = get_behavior(btype)
		if(!B.eval_triggers)
			continue
		for(var/sig in B.eval_triggers)
			LAZYADD(subscribed_signals[sig], btype)
	if(old_set)
		for(var/btype in old_set)
			if(btype in new_set)
				continue
			var/datum/ai_behavior/B = get_behavior(btype)
			if(!B.eval_triggers)
				continue
			for(var/sig in B.eval_triggers)
				LAZYREMOVE(subscribed_signals[sig], btype)
	UNSETEMPTY(subscribed_signals)

// ---------------------------------------------------------------------------
// Behavior selection.
// ---------------------------------------------------------------------------

/// Evaluates every eligible behavior and runs the winner. Returns TRUE if any
/// behavior scored > 0 or is merely cooling down toward eligibility (callers
/// use this to decide whether a calm brain may hibernate), FALSE otherwise.
/datum/ai_brain/proc/pick_and_run() as num
	selection_dirty = FALSE
	STAMP(src, last_pick_at, CLOCK_WORLD)
	assess_state()
	if(!effective_behaviors || !length(effective_behaviors))
		return FALSE

	var/best_score = 0
	var/best_class = -INFINITY
	var/best_type = null
	var/atom/best_target = null
	var/atom/best_source = null
	var/any_pending = FALSE

	for(var/btype as anything in effective_behaviors)
		var/source = behavior_source(btype)
		var/datum/ai_behavior/B = get_behavior(btype)
		if(B.requires_held_source && !source)
			continue
		if(!state_allows(B))
			continue
		if(!B.applicable_to(holder))
			continue
		if(!B.is_off_cooldown(src, source))
			// It wants to run later — don't let the brain hibernate past it.
			any_pending = TRUE
			continue
		var/list/result = B.evaluate(src, source)
		if(!result)
			continue
		var/score = result["score"]
		if(score <= 0)
			continue
		any_pending = TRUE
		if(B.priority_class > best_class || (B.priority_class == best_class && score > best_score))
			best_class = B.priority_class
			best_score = score
			best_type = btype
			best_target = result["target"]
			best_source = source

	if(!best_type)
		return any_pending

	if(best_type == active_behavior_type && active_behavior_type)
		// Same behavior, possibly new target. Retargeting in-place is correct
		// for tick-driven behaviors (approach_threat reads `target` each tick).
		// Re-face the new target so the mob's sprite reorients immediately
		// instead of waiting for the next step.
		if(active_target() != best_target)
			rel_set(src, nameof(active_target), best_target)
			if(holder && best_target)
				holder.face_atom(best_target)
		return TRUE

	run_behavior(best_type, best_target, best_source)
	return TRUE

/datum/ai_brain/proc/run_behavior(btype /*: path */, atom/target, atom/source) as null
	var/datum/ai_behavior/instant = get_behavior(btype)
	if(instant.instant)
		run_instant(instant, btype, target, source)
		return
	if(active_behavior_type)
		stop_active(BEHAVIOR_STOP_INTERRUPTED)
	active_behavior_type = btype
	rel_set(src, nameof(active_target), target)
	rel_set(src, nameof(active_source), source)
	var/datum/ai_behavior/B = get_behavior(btype)
	LAZYINITLIST(started_counts)
	started_counts[btype] = (started_counts[btype] || 0) + 1
	if(traced || GLOB.ai_trace_all)
		trace("start [btype] on [target]")
	var/result = B.start(src, target, source)
	if(result == BEHAVIOR_DONE)
		stop_active(BEHAVIOR_STOP_COMPLETED)
	else if(result == BEHAVIOR_FAILED)
		stop_active(BEHAVIOR_STOP_FAILED)
	else
		assess_state() // a fleeing tactic running makes the brain fleeing

/// An instant behaviour (its whole effect is its start()) runs and ends in one call: it never becomes the active behaviour, so nothing is bound,
/// released or re-assessed around it. A start() that does not answer DONE has no tick to carry on in, so that is a failure. The calm brain's wander and
/// idle speech are these: a run of the action loop does the whole thing instead of one run to start it and a second to tick and stop it.
/datum/ai_brain/proc/run_instant(datum/ai_behavior/B, btype /*: path */, atom/target, atom/source) as null
	instants_run++
	LAZYINITLIST(started_counts)
	started_counts[btype] = (started_counts[btype] || 0) + 1
	if(traced || GLOB.ai_trace_all)
		trace("instant [btype] on [target]")
	var/result = B.start(src, target, source)
	B.stop(src, target, source, result == BEHAVIOR_DONE ? BEHAVIOR_STOP_COMPLETED : BEHAVIOR_STOP_FAILED)

/datum/ai_brain/proc/stop_active(reason as num) as null
	if(!active_behavior_type)
		return
	var/datum/ai_behavior/B = get_behavior(active_behavior_type)
	if(traced || GLOB.ai_trace_all)
		trace("stop [active_behavior_type] (reason [reason])")
	cancel_waiting_op()
	B.stop(src, active_target(), active_source(), reason)
	active_behavior_type = null
	rel_clear(src, nameof(active_target))
	rel_clear(src, nameof(active_source))
	// Defensive: if a behavior's start() runtimed before releasing its hold, the
	// brain would lock up. stop_active is the funnel for every termination,
	// so always release the hold here regardless of blocks_reselection.
	holder?.ai_busy_end()
	// Force the next tick to re-pick rather than wait for the slow tick to
	// flip selection_dirty.
	selection_dirty = TRUE
	assess_state()

/datum/ai_brain/proc/invalidate_selection() as null
	selection_dirty = TRUE
	strategic_wait = 0
	wake_loops()
	sync_fast_processing()
	poke_action_loop()

/// The action loop runs while the brain is awake (not parked), alive and not player-driven.
/datum/ai_brain/proc/sync_fast_processing() as null
	var/should_process_fast = (process_flags & AI_PROCESSING) && holder && !QDELETED(holder) && holder.stat < DEAD && (!holder.client || autopilot)
	if(should_process_fast)
		AI_START_FASTPROCESSING(src)
	else
		AI_STOP_FASTPROCESSING(src)

// ---------------------------------------------------------------------------
// Targeting.
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/update_primary_threat() as null
	// A threat that no longer exists in the world (deleted, or pulled out of
	// the map into nullspace) gets dropped at once — no grace timer, since
	// there is nothing to pursue and stale refs would keep behaviors chasing it.
	if(primary_threat && (QDELETED(primary_threat) || !primary_threat.loc))
		ai_trace_log("[holder] brain: dropping vanished threat [primary_threat]")
		drop_primary_threat()
		return
	if(!model || !length(model.visible_hostiles))
		if(primary_threat)
			// Mirror legacy ai_holder lose_target_timeout: hold the target for
			// LOSE_THREAT_TIMEOUT after it leaves view before giving up.
			// This prevents caves-are-dark from dropping the target the instant
			// the player steps one tile out of the narrow view() cone.
			if(!lose_threat_at)
				STAMP(src, lose_threat_at, CLOCK_WORLD)
				return  // Start the grace timer; don't drop yet.
			if(ELAPSED(src, lose_threat_at, CLOCK_WORLD) < LOSE_THREAT_TIMEOUT)
				return  // Still within the grace period.
			// Grace period expired — drop the target.
			drop_primary_threat()
		return
	// Target is visible again — reset the grace timer.
	lose_threat_at = 0
	var/new_threat = null
	// The pack hands each member the hostiles it may pick from (doctrine: spread or focus); a pack of one gets its own list.
	var/list/candidates = pack ? pack.targeting_candidates(src) : model.visible_hostiles
	for(var/typepath as anything in target_selector_chain)
		var/datum/target_selector/S = get_selector(typepath)
		new_threat = S.select(src, candidates)
		if(new_threat)
			break
	if(new_threat != primary_threat)
		trace("target [new_threat || "none"] (was [primary_threat || "none"]) from [length(candidates)] candidate(s)")
		pack?.trace("[holder] assigned [new_threat || "no target"]")
		rel_set(src, nameof(primary_threat), new_threat)
		sync_fast_processing()
		assess_state()

/// Shared "we no longer have a threat" path: clears the slot, signals, stops
/// whatever combat behavior was chasing it and leaves the fast loop.
/datum/ai_brain/proc/drop_primary_threat() as null
	lose_threat_at = 0
	rel_clear(src, nameof(primary_threat))
	if(active_behavior_type)
		stop_active(BEHAVIOR_STOP_INTERRUPTED)
	sync_fast_processing()
	assess_state()

/// TRUE if being struck by `attacker` should make us hostile to them. Same-faction
/// mobs and table-declared allies don't feud over friendly fire / splash damage;
/// an explicit personal grudge (already HOSTILE) always counts.
/datum/ai_brain/proc/should_retaliate_against(mob/attacker) as num
	if(!attacker || !holder || attacker == holder)
		return FALSE
	var/grudge = grudge_value(attacker)
	if(!isnull(grudge) && standing_disposition(grudge) <= DISPOSITION_HOSTILE)
		return TRUE
	if(mob_rules_of(holder).faction && mob_rules_of(attacker).faction == mob_rules_of(holder).faction)
		ai_trace_log("[holder] brain: ignoring hit from faction-mate [attacker]")
		return FALSE
	if(disposition_to(attacker) >= DISPOSITION_ALLY)
		ai_trace_log("[holder] brain: ignoring hit from ally [attacker]")
		return FALSE
	return TRUE

// ---------------------------------------------------------------------------
// Dispositions: standings/standings.dm (disposition_to(), add_personal(), grudge_value()).
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Behavior state (cooldowns, charges).
// ---------------------------------------------------------------------------

/// What a brain keeps of one behavior type: when its cooldown started and how long it lasts, and its charges (null: unlimited).
/datum/behavior_state
	var/behavior //: path|null
	var/cooldown_duration = 0 as num
	var/charges = null //: num|null
	var/cooldown_started_at = 0 as num

/// The brain's record of `btype`, or null when it has none.
/datum/ai_brain/proc/behavior_state_of(btype /*: path */) as /datum/behavior_state
	for(var/datum/behavior_state/state as anything in behavior_state)
		if(state.behavior == btype)
			return state
	return null

/// TRUE while the cooldown of `btype` is still running. An item-granted behavior (a `source`) manages its own cooldown.
/datum/ai_brain/proc/cooldown_active(btype /*: path */, atom/source) as num
	if(source)
		return FALSE
	var/datum/behavior_state/state = behavior_state_of(btype)
	return state && ELAPSED(state, cooldown_started_at, CLOCK_WORLD) < state.cooldown_duration

/datum/ai_brain/proc/set_cooldown(btype /*: path */, atom/source, duration as num) as null
	if(source)
		return
	var/datum/behavior_state/state = behavior_state_of(btype)
	if(!state)
		state = new
		state.behavior = btype
		rel_add(src, nameof(behavior_state), state)
	state.cooldown_duration = duration
	STAMP(state, cooldown_started_at, CLOCK_WORLD)

/datum/ai_brain/proc/consume_charge(btype /*: path */, atom/source) as null
	if(source)
		return
	var/datum/behavior_state/state = behavior_state_of(btype)
	if(state && !isnull(state.charges))
		state.charges -= 1

// ---------------------------------------------------------------------------
// Event handlers.
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/on_stat_change(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/mob_statchange/event = A
	var/old_stat = event.old_stat
	var/new_stat = event.new_stat
	if(new_stat >= DEAD)
		manage_processing(0)
		stop_active(BEHAVIOR_STOP_INTERRUPTED)
		release_servants()
		unserve()
		leave_pack("died")
	else if(old_stat >= DEAD)
		manage_processing(AI_PROCESSING)
		seek_pack()

/// Called by /mob/living/notify_mob_damage when the mob takes a hit.
/datum/ai_brain/proc/notify_damage(amount as num, injury_kind as num, atom/attacker) as null
	if(!model || !holder)
		return
	model.record_damage(amount, injury_kind, attacker)
	stir_pack("member hurt")
	if(ismob(attacker) && attacker != holder && should_retaliate_against(attacker))
		add_personal(attacker, DISPOSITION_HOSTILE, GRUDGE_DURATION, "hit me")
		if(!primary_threat)
			rel_set(src, nameof(primary_threat), attacker)
	PUBLISH(holder, ai_damage_taken, amount = amount, injury_kind = injury_kind, attacker = attacker)
	dispatch_behavior_signal(AI_TRIGGER_DAMAGE_TAKEN, amount, injury_kind, attacker)
	var/wellness = holder.vitality()
	if(wellness <= LOW_HP_THRESHOLD)
		dispatch_behavior_signal(AI_TRIGGER_LOW_HEALTH, wellness)
	invalidate_selection()

/// Forwards a behavior signal to every subscribed behavior. `args` after
/// sig_type are passed through verbatim.
/datum/ai_brain/proc/dispatch_behavior_signal(sig_type as text) as null
	if(!subscribed_signals || !subscribed_signals[sig_type])
		return
	var/list/tail = args.Copy(2)
	for(var/btype in subscribed_signals[sig_type])
		var/datum/ai_behavior/B = get_behavior(btype)
		B.on_signal(arglist(list(src, sig_type) + tail))

/// The loops check this: TRUE while an op of the brain's mob is waiting (waits_on_op()) or the mob is busy work -- an ability's wind-up
/// or a behavior that blocks reselection (code/library/jobs/busy.dm).
/datum/ai_brain/proc/is_busy() as num
	if(waits_on_op())
		return TRUE
	return holder ? (work_busy(holder)) : FALSE

/// An AI mob starts an ability whose later steps are timers: a hold task claims the mob, so its
/// brain stops choosing, until ai_busy_end() or `cap` runs out. No-op without an AI.
/mob/living/proc/ai_busy_begin(cap = 1 MINUTE as num) as num|text
	if(!ai_brain)
		return
	return hold_busy(src, cap)

/// Ends the hold ai_busy_begin() started (a timed action's own claim ends with its task).
/mob/living/proc/ai_busy_end() as null
	release_busy(src)

/// the active_target this refers to (a relation view: null once it is deleted).
/datum/ai_brain/proc/active_target() as /atom
	return active_target

/// null for innate, else the item/modifier granting it (a relation view: null once it is deleted).
/datum/ai_brain/proc/active_source() as /atom
	return active_source

/// for guard / return_home behaviors (a relation view: null once it is deleted).
/datum/ai_brain/proc/home_turf() as /turf
	return home_turf
