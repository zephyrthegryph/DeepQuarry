// Public brain API — methods external systems call to manipulate AI state.
//
// This file exists so non-AI code (vore mobs, gaia, telesci, capture crystal,
// admin verbs, simple_mob subtypes) doesn't need to know about behaviors or
// the brain's internals. It mirrors the surface of the legacy /datum/ai_holder
// that callers were using.

// ---------------------------------------------------------------------------
// Target management
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/give_target(mob/M, urgent = FALSE as num) as null
	if(!M)
		return
	rel_set(src, nameof(primary_threat), M)
	add_personal(M, DISPOSITION_HOSTILE, 60 SECONDS, "given_target")
	invalidate_selection()

/datum/ai_brain/proc/lose_target() as null
	lose_threat_at = 0
	if(primary_threat)
		rel_clear(src, nameof(primary_threat))
		if(active_behavior_type)
			stop_active(BEHAVIOR_STOP_INTERRUPTED)
		assess_state()
		invalidate_selection()

/// Legacy name for lose_target — kept so direct sed-style migrations work.
/datum/ai_brain/proc/remove_target() as null
	lose_target()

/datum/ai_brain/proc/forget_everything() as null
	lose_target()
	if(holder)
		release_all(holder, src) // every grudge this brain held
	clear_path()
	rel_clear(src, nameof(leader))

// ---------------------------------------------------------------------------
// Following / leader
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/set_follow(mob/leader) as null
	set_leader(leader)
	invalidate_selection()

/datum/ai_brain/proc/lose_follow() as null
	rel_clear(src, nameof(leader))
	unserve()
	invalidate_selection()

// ---------------------------------------------------------------------------
// Sleep / wake (legacy: go_sleep / go_wake)
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/go_sleep() as null
	if(process_flags == 0)
		return
	stop_active(BEHAVIOR_STOP_INTERRUPTED)
	forget_everything()
	manage_processing(0)

/datum/ai_brain/proc/go_wake() as null
	if(process_flags & AI_PROCESSING)
		return
	if(QDELETED(holder) || holder.stat >= DEAD)
		return
	if(holder.client && !autopilot)
		return
	manage_processing(AI_PROCESSING)
	sync_fast_processing()

// ---------------------------------------------------------------------------
// Legacy attribute proxies — getters/setters so caller code that reads or
// writes ai_holder fields can be ported with one find-and-replace.
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/set_attack_on_sight(value) as null
	if(istype(holder, /mob/living/simple_mob))
		var/mob/living/simple_mob/SM = holder
		SM.ai_attack_on_sight = value ? TRUE : FALSE
		invalidate_selection()

/datum/ai_brain/proc/get_hostile() as num
	if(istype(holder, /mob/living/simple_mob))
		var/mob/living/simple_mob/SM = holder
		return SM.ai_attack_on_sight
	return FALSE

// ---------------------------------------------------------------------------
// react_to_attack — legacy proc external code calls when something attacks
// the holder mob. In the modern brain this is the same as a damage event
// from that attacker, so we just route through notify_damage with 0 damage
// (the brain handles the personal HOSTILE entry promotion).
// ---------------------------------------------------------------------------

/datum/ai_brain/proc/react_to_attack(atom/movable/attacker) as null
	if(!attacker || !ismob(attacker))
		return
	if(!holder)
		return
	// Faction-mates / declared allies don't start a feud over a stray hit
	// (splash damage, friendly fire, a shove). See should_retaliate_against.
	if(!should_retaliate_against(attacker))
		return
	add_personal(attacker, DISPOSITION_HOSTILE, GRUDGE_DURATION, "react_to_attack")
	// Record in the world model so retaliate_to_attacker.evaluate() can see
	// who struck us even when they're outside view() range.
	if(model && ismob(attacker))
		model.record_damage(0, INJURY_BLUNT, attacker)
	if(!primary_threat)
		rel_set(src, nameof(primary_threat), attacker)
	invalidate_selection()

// ---------------------------------------------------------------------------
// Legacy-compat fields exposed as vars so callers can write
//   mob.ai_brain.hostile = TRUE
// and have the change take effect. These are wired in `vars[name]` so the
// brain stays a clean datum but accepts the same writes external code used
// to do on /datum/ai_holder.
//
// Field reads also work because each of these is a real instance var.
// ---------------------------------------------------------------------------

// Legacy-mirror-style vars that the modern brain actually reads/writes.
// Anything inert was removed in the audit pass — readers were updated to use
// the modern API (`primary_threat`, `personal[]`, etc).
/datum/ai_brain
	/// Writes propagate to /mob/living/simple_mob.ai_attack_on_sight; reads
	/// return that flag directly via vv_edit_var + set_attack_on_sight/get_hostile.
	var/hostile = TRUE as num
	/// Adds /datum/ai_behavior/maul_unconscious to effective behaviors when TRUE.
	var/mauling = TRUE as num
	/// Adds /datum/ai_behavior/return_home when TRUE.
	var/returns_home = FALSE as num
	/// Toggles whether idle_wander behavior fires. Default TRUE.
	var/wander = TRUE as num
	/// Used by return_home behavior to gate the threshold.
	var/max_home_distance = 7 as num
	/// Destination turf for a one-shot walk. Set via give_destination, read by
	/// /datum/ai_behavior/walk_to_destination.
	var/tmp/turf/destination

/// Legacy stubs for procs that mob subtypes still try to call. Each returns
/// a safe default — the real behavior moved to /datum/ai_behavior selection.
/datum/ai_brain/proc/list_targets() as /list /*returns: list(/mob)*/
	return model ? model.visible_hostiles : list()

/datum/ai_brain/proc/find_target() as /mob/living
	update_primary_threat()
	return primary_threat

/datum/ai_brain/proc/check_attacker(mob/M) as num
	var/value = grudge_value(M)
	return !isnull(value) && standing_disposition(value) <= DISPOSITION_HOSTILE

/datum/ai_brain/proc/on_hear_say(mob/living/speaker, message as text) as null
	stir_pack("member heard")
	return

/datum/ai_brain/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	. = ..()
	switch(var_name)
		if("hostile")
			set_attack_on_sight(var_value)
		if("returns_home", "mauling")
			invalidate_selection()

/// the destination this refers to (a relation view: null once it is deleted).
/datum/ai_brain/proc/destination() as /turf
	return destination
