// Grew a little tired of having to juggle with preference checks
// So instead of having multiple checks all over the code
// Let's get some helper procs so that we don't have to do it ALL OVER

/// Most basic check of them all.
/// Checks if PRED can eat PREY.
/proc/can_vore(mob/living/pred, mob/living/prey, allow_incorporeal = FALSE as num) as num
	if(pred == prey)
		return FALSE
	if(!istype(pred) || !istype(prey))
		return FALSE
	if(!pref_allowed(prey, pred, PREF_DEVOUR, PREF_ROLE_PREY))
		return FALSE
	if(!is_vore_predator(pred))
		return FALSE
	if(prey.is_incorporeal() || pred.is_incorporeal())
		if(!allow_incorporeal)
			return FALSE
	if(!vore_selected_of(pred))
		return FALSE
	if(!pref_allowed(pred, prey, PREF_AFK_PRED, PREF_ROLE_PRED))
		return FALSE
	if(!pref_allowed(prey, pred, PREF_AFK_PREY, PREF_ROLE_PREY))
		return FALSE
	if(!pref_allowed(prey, pred, PREF_MOB_VORE, PREF_ROLE_PREY))
		return FALSE
	return TRUE

/// Basic spont vore check.
/// Checks if both have spont vore enable
/proc/can_spontaneous_vore(mob/living/pred, mob/living/prey, allow_incorporeal = FALSE as num) as num
	if(!can_vore(pred, prey, allow_incorporeal))
		return FALSE
	if(!pref_allowed(pred, prey, PREF_SPONT_PRED, PREF_ROLE_PRED) || !pref_allowed(prey, pred, PREF_SPONT_PREY, PREF_ROLE_PREY))
		return FALSE
	return TRUE

/// The spontaneous-vore modifier checks: both characters must allow the one way it happened.
/proc/can_stumble_vore(mob/living/pred, mob/living/prey) as num
	return can_spontaneous_vore(pred, prey) && pref_allowed(prey, pred, PREF_STUMBLE_VORE, PREF_ROLE_PREY)

/proc/can_drop_vore(mob/living/pred, mob/living/prey) as num
	return can_spontaneous_vore(pred, prey) && pref_allowed(prey, pred, PREF_DROP_VORE, PREF_ROLE_PREY)

/proc/can_throw_vore(mob/living/pred, mob/living/prey) as num
	return can_spontaneous_vore(pred, prey) && pref_allowed(prey, pred, PREF_THROW_VORE, PREF_ROLE_PREY)

/proc/can_food_vore(mob/living/pred, mob/living/prey) as num
	return can_spontaneous_vore(pred, prey) && pref_allowed(prey, pred, PREF_FOOD_VORE, PREF_ROLE_PREY)

/proc/can_phase_vore(mob/living/pred, mob/living/prey, allow_incorporeal = FALSE as num) as num
	return can_spontaneous_vore(pred, prey, allow_incorporeal) && pref_allowed(prey, pred, PREF_PHASE_VORE, PREF_ROLE_PREY)

/// A slip needs only one of the two to allow slip vore, and the prey must not be shielded from a recent slip.
/proc/can_slip_vore(mob/living/pred, mob/living/prey) as num
	if(!can_spontaneous_vore(pred, prey))
		return FALSE
	if(!pref_allowed(prey, pred, PREF_SLIP_VORE, PREF_ROLE_PREY) && !pref_allowed(pred, prey, PREF_SLIP_VORE, PREF_ROLE_PRED))
		return FALSE
	if(!STATE_GET(pred, mob_misc, is_slipping) && !STATE_GET(prey, mob_misc, is_slipping))
		return FALSE
	if(!COOLDOWN_FINISHED(cooldowns_view(prey), slip_protect))
		return FALSE
	return TRUE
