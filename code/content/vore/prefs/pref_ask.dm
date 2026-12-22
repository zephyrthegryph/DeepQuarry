// Ask: a setting (or a rule's verdict) of Ask on a mechanic another player starts on purpose. The check itself answers no at once
// (pref_allows() never waits, so requirements and reactive code can ask it); the owner is asked with a yes/no prompt, and the player
// who tried is told "<owner> is deciding." Nothing blocks them.
//
// The action waits by replaying the actor's input: when the question opens, the input event being resolved (input_resolving(): the
// click, drag, menu pick or window action that ran the check) is kept on the open request with a fingerprint of the actor's situation
// (held item, combat mode and variant, targeted zone, where the actor and the owner stood). A yes starts a grant for that one player
// and mechanic (PREF_ASK_GRANT_TIME, long enough for the action's own later checks, such as a swallow that checks again at its end)
// and, when the actor still drives that body from the same client and the fingerprint still holds, submits the same event again: the
// action runs again through every one of its requirements, and the grant makes this check pass, so the replay never asks again. A
// changed situation (a different held item could turn a click into an attack) or a check no input of the actor's ran (a timer, an
// AI) is not replayed: the actor is told they may try again. A no or no answer in PREF_ASK_TIMEOUT: the actor is told the owner
// declined. One question per owner, actor and mechanic is open at a time (the ask cooldown, which also stops prompt spam).
// A mechanic that happens by accident (a stumble, a slip, a throw) is never asked about: there Ask counts as no, and the settings
// panel does not offer it.

/// The key of a grant or of an open question: the asking player and the mechanic.
/proc/pref_ask_key(mob/actor, mechanic as text) as text
	return "[actor.ckey]|[mechanic]"

/// The answer to an Ask setting for `actor`: yes while an earlier yes still holds, else no (and, when nobody is just testing, the owner is asked).
/proc/pref_ask_resolve(mob/owner, atom/actor, datum/pref_mechanic/M, datum/record/vore_prefs/R, list/explain, prefix as text) as num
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
	// What the actor did to get here, kept now (the event is only "being resolved" inside this call stack), for the replay after a yes.
	var/list/pending = pref_ask_pending_action(asker, owner)
	// Opening the prompt is deferred a moment, so a check that only asks a question starts nothing itself.
	after(owner, 0, TYPE_PROC_REF(/mob, pref_ask_start), with = list(asker, M.id, pending))
	return PREF_NO

/// The input event `asker` is acting through right now, with the fingerprint of their situation (pref_ask_situation()), or null when
/// there is none that is safe to replay: the check did not come from an input (a timer continuation, an AI), or the input is not a
/// click, double click, drag, menu pick or window action of the asker's own, from the client that drives them now.
/proc/pref_ask_pending_action(mob/asker, mob/owner) as /list /*returns: list(text = /datum/input_event|list(text = /turf|null|num|text))*/
	var/datum/input_event/E = input_resolving()
	if(!E)
		return null
	if(E.actor != asker || E.sender != asker.client || !pref_ask_replayable_kind(E))
		log_vore("PREF ASK: [key_name(asker)]'s [E.type] is not kept for a replay: [E.actor != asker ? "it is not their input" : E.sender != asker.client ? "it came from another client" : "that kind of input is not replayed"]")
		return null
	return list("event" = E, "situation" = pref_ask_situation(asker, owner))

/// The input kinds a yes may replay: a player's own deliberate act on something. A hover, the wheel, a mouse press, a chat link, say and point are not.
/proc/pref_ask_replayable_kind(datum/input_event/E) as num
	if(E.type == /datum/input_event/click || E.type == /datum/input_event/click/double)
		return TRUE
	return istype(E, /datum/input_event/drag) || istype(E, /datum/input_event/menu) || istype(E, /datum/input_event/ui_act)

/// What must not have changed for a replay to be the same action: the actor's active-hand item, combat mode and attack variant, the
/// targeted zone, and where the actor and the owner stood.
/proc/pref_ask_situation(mob/actor, mob/owner) as /list /*returns: list(text = /turf|null|num|text)*/
	var/obj/item/held = actor.get_active_hand()
	return list(
		"held" = held ? REF(held) : null,
		"combat" = actor.combat_mode,
		"variant" = actor.attack_variant,
		"zone" = hud_of(actor)?.zone_sel?.selecting,
		"actor_at" = get_turf(actor),
		"owner_at" = get_turf(owner),
	)

/// Null when the situation of `actor` and `owner` still matches `was` (pref_ask_situation()), else what changed. Both may have moved one tile.
/proc/pref_ask_situation_change(list/was, mob/actor, mob/owner) as text
	var/list/now /*: list(text = /turf|null|num|text) */ = pref_ask_situation(actor, owner)
	if(now["held"] != was["held"])
		return "the held item changed"
	if(now["combat"] != was["combat"] || now["variant"] != was["variant"])
		return "the combat mode changed"
	if(now["zone"] != was["zone"])
		return "the targeted zone changed"
	if(!pref_ask_near(was["actor_at"], now["actor_at"]))
		return "the actor moved"
	if(!pref_ask_near(was["owner_at"], now["owner_at"]))
		return "the owner moved"
	return null

/// Whether turf `now` is within one tile of `was` on the same level.
/proc/pref_ask_near(turf/was, turf/now) as num
	return was && now && exterior_deck_within(was, now, 1)

/// Asks this mob (the owner) once per PREF_ASK_TIMEOUT for each player and mechanic. `pending` is the asker's action to replay on a yes
/// (pref_ask_pending_action()), or null.
/mob/proc/pref_ask_start(mob/asker, mechanic as text, list/pending) as null
	var/datum/record/vore_prefs/R = pref_record_of(src)
	var/datum/pref_mechanic/M = GLOB.pref_mechanics[mechanic]
	if(!R || !M || !ckey || asker == src)
		if(R && M && asker != src)
			log_vore("PREF ASK: [key_name(asker)] tried [mechanic] on [key_name(src)], who has no player to ask: it counts as no")
		return
	var/key = pref_ask_key(asker, mechanic)
	if(COOLDOWN_KEYED_RUNNING(R, pref_grants, "ask|[key]"))
		// The question is open (or was just answered): no second prompt, and the action kept for it stays the first one.
		log_vore("PREF ASK: [key_name(asker)] tried [mechanic] on [key_name(src)] again while the question was open or just answered: not asked again")
		return
	COOLDOWN_KEYED_START(R, pref_grants, "ask|[key]", PREF_ASK_TIMEOUT)
	open_request(src, /datum/prompt/yes_no, TYPE_PROC_REF(/mob, pref_ask_answered), answerer = src, asker = asker, captured = list("mechanic" = mechanic, "pending" = pending), title = "Preference", question = "[asker.real_name || "Someone"] is trying something your preference \"[M.name]\" is set to ask about. Let them?", timeout = PREF_ASK_TIMEOUT)
	to_chat(asker, span_notice("[real_name || "They"] is deciding."))
	var/datum/input_event/E = pending?["event"]
	log_vore("PREF ASK: [key_name(src)] asked about [mechanic] for [key_name(asker)] ([E ? "their [E.type] is kept for a replay" : "no input to replay"])")

/// The owner's answer, or the question ending unanswered (timed out, or cancelled because someone left).
/mob/proc/pref_ask_answered(datum/act/request/A) as null
	var/mob/asker = A.request.asker
	var/mechanic = A.request.captured?["mechanic"]
	var/list/pending = A.request.captured?["pending"]
	if(!ismob(asker) || !asker.ckey || !GLOB.pref_mechanics[mechanic])
		log_vore("PREF ASK: [key_name(src)]'s question about [mechanic] ended with nobody left to tell (outcome [A.request.outcome])")
		return
	if(!A.answer || !A.answer.value)
		to_chat(asker, span_notice("[real_name || "They"] declined."))
		log_vore("PREF ASK: [key_name(src)] [A.answer ? "declined" : (A.request.outcome == REQ_TIMED_OUT ? "did not answer (timed out)" : "did not answer (cancelled)")] [mechanic] for [key_name(asker)]")
		return
	var/datum/record/vore_prefs/R = pref_record_of(src)
	if(!R)
		log_vore("PREF ASK: [key_name(src)] agreed to [mechanic] for [key_name(asker)], but has no preferences to hold the grant")
		return
	COOLDOWN_KEYED_START(R, pref_grants, pref_ask_key(asker, mechanic), PREF_ASK_GRANT_TIME)
	log_vore("PREF ASK: [key_name(src)] agreed to [mechanic] for [key_name(asker)]")
	var/why_not = pref_ask_replay_refusal(asker, pending)
	if(why_not)
		to_chat(asker, span_notice("[real_name || "They"] agreed. You can try again now."))
		log_vore("PREF ASK: [key_name(asker)]'s [mechanic] was not replayed: [why_not]")
		return
	var/datum/input_event/E = pending["event"]
	log_vore("PREF ASK: replaying [key_name(asker)]'s [E.type] for [mechanic] on [key_name(src)]")
	input_submit(E)

/// Null when the kept action may be replayed for `asker` now, else why not.
/mob/proc/pref_ask_replay_refusal(mob/asker, list/pending) as text
	var/datum/input_event/E = pending?["event"]
	if(!E)
		return "no input of theirs ran the check (a timer, an AI or a non-replayable input)"
	if(QDELETED(asker) || E.actor != asker)
		return "the actor is gone"
	if(E.sender != asker.client)
		return "they no longer have the client that acted"
	var/datum/thing = E.subject()
	if(thing && QDELETED(thing))
		return "what they acted on is gone"
	var/datum/input_event/drag/D = E
	if(istype(D) && D.dragged && QDELETED(D.dragged))
		return "what they dragged is gone"
	return pref_ask_situation_change(pending["situation"], asker, src)
