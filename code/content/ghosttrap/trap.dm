// This system is used to grab a ghost from observers with the required preferences and
// lack of bans set. See posibrain.dm for an example of how they are called/used. ~Z

/// The table of traps (object name -> trap), built once at global init: it is fixed for the life of the world.
GLOBAL_LIST_INIT(ghost_traps, populate_ghost_traps()) //: list(text = /datum/ghosttrap)

/proc/get_ghost_trap(trap_key as text) as /datum/ghosttrap
	return GLOB.ghost_traps[trap_key]

/proc/populate_ghost_traps() /*returns: list(text = /datum/ghosttrap)*/
	. = list()
	for(var/traptype /*: path /datum/ghosttrap */ in typesof(/datum/ghosttrap))
		var/datum/ghosttrap/G = new traptype
		.[G.object] = G

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/ghosttrap)
/datum/ghosttrap
	var/object = "positronic brain" as text
	var/pref_check = BE_AI as num
	var/ghost_trap_message = "They are occupying a positronic brain now." as text
	var/ghost_trap_role = "Positronic Brain" as text
	/// The offers request_player() has issued and not yet answered: target handle -> (candidate handle -> time the offer lapses). Handles, never references.
	var/list/offers //: list(text = list(text = num))

TYPE_TABLE_DECLARE(/datum/ghosttrap, ghosttrap_ban_checks, list(JOB_AI,JOB_CYBORG))

/// Why the candidate may not enter play as this trap's object, or null: the text of the refusal (an empty string for a ghost that cannot be asked at all).
/datum/ghosttrap/proc/candidate_refusal(mob/observer/dead/candidate) /*returns: text|path*/
	READS_FROM() // the bans and the respawn rules are read when the ghost asks, never cached
	if(!istype(candidate) || !candidate.client || !candidate.ckey)
		return /datum/msg/req_silent
	if(!candidate.MayRespawn())
		return span_infoplain("You have made use of the AntagHUD and hence cannot enter play as \a [object].")
	if(islist(TYPE_TABLE_GET(src, ghosttrap_ban_checks)))
		for(var/bantype in TYPE_TABLE_GET(src, ghosttrap_ban_checks))
			if(jobban_isbanned(candidate, "[bantype]"))
				return span_infoplain("You are banned from one or more required roles and hence cannot enter play as \a [object].")
	return null

// Check for bans, proper atom types, etc.
/datum/ghosttrap/proc/assess_candidate(mob/observer/dead/candidate) as num
	var/why = candidate_refusal(candidate)
	if(isnull(why))
		return 1
	if(istext(why))
		to_chat(candidate, why)
	return 0

// Print a message to all ghosts with the right prefs/lack of bans.
/datum/ghosttrap/proc/request_player(mob/target, request_string as text) as null
	if(!target)
		return
	offers_prune()
	for(var/mob/observer/dead/O in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(!O.MayRespawn())
			continue
		if(islist(TYPE_TABLE_GET(src, ghosttrap_ban_checks)))
			for(var/bantype in TYPE_TABLE_GET(src, ghosttrap_ban_checks))
				if(jobban_isbanned(O, "[bantype]"))
					continue
		if(pref_check && !(O.client.prefs.read_preference(/datum/preference/numeric/human/be_special) & pref_check)) // migrated
			continue
		if(O.client)
			offer_record(target, O)
			to_chat(O, "[request_string]<a href='byond://?src=[REF(src)];candidate=[REF(O)];target=[REF(target)]'>Click here</a> if you wish to play as this option.")

// Handles a response to request_player().
CAPABILITIES(/datum/ghosttrap)
	op("candidate", topic("candidate", arg("candidate", schema_ref(/mob/observer/dead), optional = TRUE, among = TOPIC_IN_MOBS), arg("target", schema_ref(/mob), optional = TRUE, among = TOPIC_IN_MOBS)), then(PROC_REF(topic_candidate)))

/datum/ghosttrap/proc/topic_candidate(datum/act/op/A, href_candidate /*: /mob/observer/dead */, href_target /*: /mob */) as num
	var/mob/user = A.actor
	var/mob/observer/dead/candidate = href_candidate
	var/mob/target = href_target
	if(!target || !candidate)
		return
	if(candidate != user)
		return TRUE
	if(!offer_open(target, candidate))
		log_world("ghosttrap: [key_name(user)] answered for [target] ([object]) without an open offer; refused")
		to_chat(user, span_warning("That offer is no longer open."))
		return TRUE
	if(assess_candidate(candidate) && !target.ckey)
		offers_clear(target)
		transfer_personality(candidate,target)
	return TRUE

/// How long an offer made by request_player() stays answerable.
#define GHOSTTRAP_OFFER_LIFETIME (5 MINUTES)

/// Records that `candidate` was offered `target`.
/datum/ghosttrap/proc/offer_record(mob/target, mob/candidate) as null
	var/target_key = handle_text(handle_of(target))
	var/candidate_key = handle_text(handle_of(candidate))
	if(isnull(target_key) || isnull(candidate_key))
		return
	var/list/for_target = offers?[target_key]
	if(!for_target)
		for_target = list()
		LAZYSET(offers, target_key, for_target)
	for_target[candidate_key] = TIME_NOW(CLOCK_OWN, src) + GHOSTTRAP_OFFER_LIFETIME

/// TRUE when request_player() offered `target` to `candidate` and the offer has not lapsed.
/datum/ghosttrap/proc/offer_open(mob/target, mob/candidate) as num
	var/target_key = handle_text(handle_of(target))
	var/candidate_key = handle_text(handle_of(candidate))
	if(isnull(target_key) || isnull(candidate_key))
		return FALSE
	var/list/for_target /*: list(text = num) */ = offers?[target_key]
	var/lapses = for_target?[candidate_key]
	return isnum(lapses) && lapses > TIME_NOW(CLOCK_OWN, src)

/// Withdraws every offer of `target` (it has a player now).
/datum/ghosttrap/proc/offers_clear(mob/target) as null
	var/target_key = handle_text(handle_of(target))
	if(!isnull(target_key))
		LAZYREMOVE(offers, target_key)

/// Drops lapsed offers.
/datum/ghosttrap/proc/offers_prune() as null
	var/now = TIME_NOW(CLOCK_OWN, src)
	for(var/target_key in offers?.Copy())
		var/list/for_target /*: list(text = num) */ = offers[target_key]
		for(var/candidate_key in for_target.Copy())
			if(for_target[candidate_key] <= now)
				for_target -= candidate_key
		if(!length(for_target))
			LAZYREMOVE(offers, target_key)

// Shunts the ckey/mind into the target mob.
/datum/ghosttrap/proc/transfer_personality(mob/candidate, mob/target) as num
	if(!assess_candidate(candidate))
		return 0
	bind_player(target, candidate.ckey, as_ckey = TRUE)
	if(target.mind)
		target.mind.set_assigned_role("[ghost_trap_role]")
	announce_ghost_joinleave(candidate, 0, "[ghost_trap_message]")
	welcome_candidate(target)
	set_new_name(target)
	return 1

// Fluff!
/datum/ghosttrap/proc/welcome_candidate(mob/target) as null
	to_chat(target, span_infoplain(span_bold("You are a positronic brain, brought into existence on [station_name()].")))
	to_chat(target, span_infoplain(span_bold("As a synthetic intelligence, you answer to all crewmembers, as well as the AI.")))
	to_chat(target, span_infoplain(span_bold("Remember, the purpose of your existence is to serve the crew and the station. Above all else, do no harm.")))
	to_chat(target, span_infoplain(span_bold("Use say #b to speak to other artificial intelligences.")))
	var/turf/T = get_turf(target)
	T.visible_message(span_infoplain(span_bold("\The [src]") + " chimes quietly."))
	var/obj/item/mmi/digital/posibrain/P = target.loc
	if(!istype(P)) //wat
		return
	P.searching = 0
	P.name = "positronic brain ([P.get_occupant()?.name])"
	P.set_icon_state("posibrain-occupied")

// Allows people to set their own name. May or may not need to be removed for posibrains if people are dumbasses.
/datum/ghosttrap/proc/set_new_name(mob/target) as null
	open_request(src, /datum/prompt/text/ghosttrap_name, PROC_REF(ghosttrap_name_answered), answerer = target)

/datum/ghosttrap/proc/ghosttrap_name_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/mob/target = context.answer.answerer
	var/newname = sanitizeSafe(context.answer.value, MAX_NAME_LEN)
	if (newname != "")
		target.set_real_name(newname)
		target.name = target.real_name
	SStgui.update_uis(src)

// Doona pods and walking mushrooms.
/datum/ghosttrap/plant
	object = "living plant"
	pref_check = BE_PLANT
	ghost_trap_message = "They are occupying a living plant now."
	ghost_trap_role = "Plant"

TYPE_TABLE(/datum/ghosttrap/plant, ghosttrap_ban_checks, list(JOB_DIONAEA))

/datum/ghosttrap/plant/welcome_candidate(mob/target)
	to_chat(target, span_infoplain(span_alium(span_bold("You awaken slowly, stirring into sluggish motion as the air caresses you."))))
	// This is a hack, replace with some kind of species blurb proc.
	if(istype(target,/mob/living/carbon/alien/diona))
		to_chat(target, span_infoplain(span_bold("You are \a [target], one of a race of drifting interstellar plantlike creatures that sometimes share their seeds with human traders.")))
		to_chat(target, span_infoplain(span_bold("Too much darkness will send you into shock and starve you, but light will help you heal.")))

/datum/prompt/text/ghosttrap_name
	title = "Name change"
	question = "Enter a name, or leave blank for the default name."
	max_len = MAX_NAME_LEN
	encode = FALSE
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/text/ghosttrap_name/normalize(given as text)
	return istext(given) ? strip_name_tokens(given) : null

/datum/prompt/text/ghosttrap_name/recheck_extra()
	var/datum/ghosttrap/trap = owner
	var/mob/target = answerer
	if(!istype(trap) || QDELETED(trap) || !istype(target) || QDELETED(target))
		return "gone"
	return null
