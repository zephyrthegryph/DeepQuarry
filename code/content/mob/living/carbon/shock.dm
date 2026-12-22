/mob/living/carbon/var/shock_stage = 0 as num

// How much pain the mob is in right now is current_pain(): the body computes it (afflictions + wound load - analgesia,
// scaled by species trauma_mod) and the shock-stage / feral / HUD consumers read it from there.

/// Maximum traumatic shock stage the shock system tracks.
#define SHOCK_STAGE_MAX 160

/// The one writer of shock_stage outside the shock life stage. Adds `amount`
/// (negative to relieve), clamps to [0, SHOCK_STAGE_MAX] and wakes the shock stage.
/// `source` is a short reason for debugging/tracing. Returns the new stage.
/mob/living/carbon/proc/adjust_shock(amount as num, source as text) as num
	if(!amount)
		return shock_stage
	return set_shock(shock_stage + amount, source)

/// Sets shock_stage absolutely (clamped) and wakes the shock stage.
/mob/living/carbon/proc/set_shock(value as num, source as text) as num
	return set_shock_stage(value)

SETTER(/mob/living/carbon, shock_stage)
/mob/living/carbon/proc/set_shock_stage(value as num) as num
	var/new_stage = clamp(value, 0, SHOCK_STAGE_MAX)
	if(new_stage == shock_stage)
		return shock_stage
	shock_stage = new_stage
	PUBLISH_CHANGE(src, MOB_KEY_HEALTH)
	return shock_stage

#undef SHOCK_STAGE_MAX
