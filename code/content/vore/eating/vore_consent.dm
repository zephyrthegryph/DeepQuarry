// What a belly may do to its prey: the prey's preferences (pref_allows(), code/content/vore/prefs/) and the state the prey is in.

/// Why `predator` may not do `mechanic` (PREF_DEVOUR, PREF_DIGEST, PREF_ABSORB, PREF_HEAL, PREF_STRIP, PREF_AFFECT_WORN) to `prey`, or
/// null. The prey's preferences come first and are never specific to the actor; the state refusals after them name the state.
/proc/vore_consent_refusal(mechanic as text, mob/living/predator, mob/living/prey) as text
	if(!istype(prey))
		return PREF_REFUSAL
	var/refusal = pref_allows(prey, predator, mechanic, PREF_ROLE_PREY)
	if(refusal)
		return refusal
	switch(mechanic)
		if(PREF_DEVOUR)
			if(prey.absorbed)
				return VORE_NOT_IN_STATE_REFUSAL
			if(istype(predator) && predator.absorbed)
				return VORE_NOT_IN_STATE_REFUSAL
		if(PREF_DIGEST, PREF_ABSORB)
			if(prey.absorbed)
				return "they are already absorbed"
		if(PREF_HEAL)
			if(prey.stat == DEAD)
				return "they are dead"
	return null

/// vore_consent_refusal() as a yes/no, for the effects that only need it.
/proc/vore_consents(mechanic as text, mob/living/predator, mob/living/prey) as num
	return isnull(vore_consent_refusal(mechanic, predator, prey))

/datum/digest_mode
	/// The preference mechanic the prey must allow for this mode to work on it, or null.
	var/consent as text|null

/datum/digest_mode/proc/consent_refusal(obj/belly/B, mob/living/L) as text
	return consent ? vore_consent_refusal(consent, B.owner, L) : null

/datum/digest_mode/digest
	consent = PREF_DIGEST
/datum/digest_mode/absorb
	consent = PREF_ABSORB
/datum/digest_mode/heal
	consent = PREF_HEAL

/// Tells the predator why this mode will only hold the arriving prey.
/obj/belly/proc/show_mode_refusal(mob/living/L) as null
	var/datum/digest_mode/DM = GLOB.digest_modes["[digest_mode]"]
	var/reason = DM?.consent_refusal(src, L)
	if(reason && L.stat != DEAD && !L.absorbed)
		to_chat(owner, span_vnotice("Your [lowertext(name)] will only hold [L]: [reason]."))
