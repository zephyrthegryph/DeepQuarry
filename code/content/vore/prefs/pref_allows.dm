// pref_allows(): the one question about a character's consent preferences.
//
//	pref_allows(owner, actor, PREF_DEVOUR)   // null when the owner's preferences allow the actor this, else a reason to show the actor
//
// `owner` is the character whose preference it is, `actor` the one doing the thing (null when nothing a character does, a reagent
// in the air). A two-way mechanic (the step, pickup and spontaneous-vore modifiers, feeding) holds only when the actor's own
// setting allows it too, with the roles swapped. What the actor is told never says which preference refused (PREF_REFUSAL).
// Callers that need a yes/no use pref_allowed().

/// Null when `owner`'s preferences allow `actor` the mechanic, else PREF_REFUSAL. `role` is the owner's role in the act when the
/// mechanic is two-way and the role matters to a rule (PREF_ROLE_PREY / PREF_ROLE_PRED). `explain`, when a list is given, gets a line
/// per side saying what decided it (the settings panel's tester reads it; the actor is never shown it).
/proc/pref_allows(mob/owner, atom/actor, mechanic as text, role = PREF_ROLE_NONE as num, list/explain = null) as text
	var/datum/pref_mechanic/M = pref_mechanic_of(mechanic)
	if(pref_side_verdict(owner, actor, M, role, explain, "Your side: ") != PREF_YES)
		return PREF_REFUSAL
	if(M.two_way && actor != owner && ismob(actor))
		if(pref_side_verdict(actor, owner, M, pref_role_swapped(role), explain, "Their side, with the roles swapped: ") != PREF_YES)
			return PREF_REFUSAL
	return null

/// pref_allows() as a yes/no.
/proc/pref_allowed(mob/owner, atom/actor, mechanic as text, role = PREF_ROLE_NONE as num) as num
	return isnull(pref_allows(owner, actor, mechanic, role))

/// The other role of a two-party act.
/proc/pref_role_swapped(role as num) as num
	switch(role)
		if(PREF_ROLE_PREY)
			return PREF_ROLE_PRED
		if(PREF_ROLE_PRED)
			return PREF_ROLE_PREY
	return PREF_ROLE_NONE

/// One character's verdict (PREF_YES / PREF_NO / PREF_ASK) on one mechanic for one actor: the mechanic's own scope first, then the setting.
/proc/pref_side_verdict(mob/owner, atom/actor, datum/pref_mechanic/M, role as num, list/explain = null, prefix = "" as text) as num
	var/datum/record/vore_prefs/R = istype(owner) ? pref_record_of(owner) : null
	if(!R)
		explain?.Add("[prefix]none are stored: refused.")
		return PREF_NO
	if(M.ai_only && !pref_actor_is_ai_animal(actor))
		explain?.Add("[prefix]this only concerns animals acting on their own: not applicable.")
		return PREF_YES
	if(M.afk_only && !pref_owner_is_away(owner))
		explain?.Add("[prefix]this only applies while the character is away: not applicable.")
		return PREF_YES
	var/verdict = pref_rules_decide(R, owner, actor, M, role || M.role, explain, prefix)
	if(isnull(verdict))
		verdict = pref_setting_of(R, M)
		explain?.Add("[prefix]no rule matched, the setting is [pref_setting_word(verdict)].")
	if(verdict == PREF_ASK)
		return pref_ask_resolve(owner, actor, M, R, explain, prefix)
	return verdict

/// A non-player animal acting: what the "mobs may hunt me" setting is about.
/proc/pref_actor_is_ai_animal(atom/actor) as num
	if(!isanimal(actor))
		return FALSE
	var/mob/living/simple_mob/A = actor
	return !A.ckey

/// A player's character that is not at the keyboard (disconnected or AFK) and alive: the AFK settings apply to it. A body no player
/// ever had is not away.
/proc/pref_owner_is_away(mob/M) as num
	if(!M.ckey || M.is_dead())
		return FALSE
	return !M.client || STATE_GET(M, connection, away_from_keyboard)
