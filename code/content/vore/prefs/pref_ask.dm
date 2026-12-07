// Ask: a setting (or a rule's verdict) of Ask on a mechanic another player starts on purpose. The check itself answers no at once
// (pref_allows() never waits); the owner is asked with a yes/no prompt, and a yes lets that one player try that one mechanic for
// PREF_ASK_GRANT_TIME. No answer in PREF_ASK_TIMEOUT is a no. A mechanic that happens by accident (a stumble, a slip, a throw) is never
// asked about: there Ask counts as no, and the settings panel does not offer it.

/// The key of a grant or of an open question: the asking player and the mechanic.
/proc/pref_ask_key(mob/actor, mechanic)
	return "[actor.ckey]|[mechanic]"

/// The answer to an Ask setting for `actor`: yes while an earlier yes still holds, else no (and, when nobody is just testing, the owner is asked).
/proc/pref_ask_resolve(mob/owner, atom/actor, datum/pref_mechanic/M, datum/record/vore_prefs/R, list/explain, prefix)
	var/mob/asker = ismob(actor) ? actor : null
	if(M.accidental || !asker?.ckey)
		explain?.Add("[prefix]the setting is ask, which counts as no here: this does not happen on purpose by a player.")
		return PREF_NO
	var/key = pref_ask_key(asker, M.id)
	if(COOLDOWN_KEYED_RUNNING(R, pref_grants, key))
		explain?.Add("[prefix]the setting is ask and an earlier yes still holds.")
		return PREF_YES
	if(!isnull(explain))
		explain.Add("[prefix]the setting is ask: they would be asked, and it counts as no until they agree.")
		return PREF_NO
	// Opening the prompt is deferred a moment, so a check that only asks a question starts nothing itself.
	after(owner, 0, TYPE_PROC_REF(/mob, pref_ask_start), with = list(asker, M.id))
	return PREF_NO

/// Asks this mob (the owner) once per PREF_ASK_TIMEOUT for each player and mechanic.
/mob/proc/pref_ask_start(mob/asker, mechanic)
	var/datum/record/vore_prefs/R = pref_record_of(src)
	var/datum/pref_mechanic/M = GLOB.pref_mechanics[mechanic]
	if(!R || !M || !client || asker == src)
		return
	var/key = pref_ask_key(asker, mechanic)
	if(COOLDOWN_KEYED_RUNNING(R, pref_grants, "ask|[key]"))
		return
	COOLDOWN_KEYED_START(R, pref_grants, "ask|[key]", PREF_ASK_TIMEOUT)
	open_request(src, /datum/prompt/yes_no, TYPE_PROC_REF(/mob, pref_ask_answered), answerer = src, asker = asker, captured = list("mechanic" = mechanic), title = "Preference", question = "[asker.real_name || "Someone"] is trying something your preference \"[M.name]\" is set to ask about. Let them for the next minute?", timeout = PREF_ASK_TIMEOUT)
	to_chat(asker, span_notice(PREF_ASKED))
	log_vore("PREF ASK: [key_name(src)] asked about [mechanic] for [key_name(asker)]")

/// The owner's answer: a yes starts the grant.
/mob/proc/pref_ask_answered(datum/act/request/A)
	if(!A.answer || !A.answer.value)
		return
	var/mob/asker = A.request.asker
	var/mechanic = A.request.captured?["mechanic"]
	var/datum/record/vore_prefs/R = pref_record_of(src)
	if(!R || !ismob(asker) || !asker.ckey || !GLOB.pref_mechanics[mechanic])
		return
	COOLDOWN_KEYED_START(R, pref_grants, pref_ask_key(asker, mechanic), PREF_ASK_GRANT_TIME)
	to_chat(asker, span_notice("[real_name || "They"] agreed. You can try again now."))
	log_vore("PREF ASK: [key_name(src)] agreed to [mechanic] for [key_name(asker)]")
