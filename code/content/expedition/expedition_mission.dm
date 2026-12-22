// Mission types for the expedition system.
//
// A mission is a bundle of /datum/expedition_objective (see expedition_objective.dm)
// bound to one /datum/expedition_site. The completion system:
//   * populate(site)       builds the objectives and spawns their content.
//   * check_completion()   polled by SSexpedition.service_step(): advances each
//                          objective, fails on a deadline or a party wipe, and
//                          returns TRUE once every REQUIRED objective is done.
//   * on_complete()        pays the base reward plus a bonus for each optional
//                          objective the crew also finished.
// Subtypes just declare build_objectives() — the mix of goals defines the run.

/datum/expedition_mission
	var/port_service as text|null
	var/situation = "open" as text
	var/station_purpose as text|null
	/// Short title shown on the launch console.
	var/name = "Expedition" as text
	/// Flavour / briefing text.
	var/desc = "A standard expedition." as text
	/// Difficulty band (EXP_DIFF_*). Scales content and rewards.
	var/difficulty = EXP_DIFF_LOW as num
	/// EXP_MISSION_* state.
	var/state = EXP_MISSION_ACTIVE as num
	/// Back-reference to the site, set in populate().
	var/tmp/datum/expedition_site/site
	/// Base Thalers paid on success.
	var/reward_cash = 350 as num
	/// The objectives this mission is made of.
	var/list/objectives //: list(/datum/expedition_objective|null)
	/// Optional time limit (0 = none); failure if the deadline passes.
	var/time_limit = 0 as num
	COOLDOWN_DECLARE(deadline)
	/// Optional: pin the enemy faction (EXP_FACTION_*). 0/null = roll one for the site.
	var/faction_type = null //: int

CAPABILITIES(/datum/expedition_mission)
	owns_many(nameof(objectives))
	ref_one(nameof(site), /datum/expedition_site)

/datum/expedition_mission/New(_difficulty = EXP_DIFF_LOW as num)
	difficulty = _difficulty
	if(!port_service)
		if(istype(src, /datum/expedition_mission/derelict))
			situation = "abandoned"
		else if(istype(src, /datum/expedition_mission/raid))
			situation = "lockdown"
		else
			situation = pick("open", "lockdown", "outage", "takeover")
	reward_cash = quote_reward(difficulty)

/datum/expedition_mission/proc/quote_reward(band as num) as num
	return port_service ? 0 : initial(reward_cash) + (band - EXP_DIFF_LOW) * 200


// Override per mission: return the list of objectives.
/datum/expedition_mission/proc/build_objectives() as /list /*returns: list(/datum/expedition_objective|null)*/
	return list()

// Convenience constructors for build_objectives().
/datum/expedition_mission/proc/required_obj(path /*: path /datum/expedition_objective */) as /datum/expedition_objective
	return new path(TRUE)

/datum/expedition_mission/proc/bonus_obj(path /*: path */, cash = 0 as num) as /datum/expedition_objective
	var/datum/expedition_objective/O = new path(FALSE)
	O.bonus_cash = cash
	return O

/datum/expedition_mission/proc/populate(datum/expedition_site/S) as null
	rel_set(src, nameof(site), S)
	rel_clear(src, nameof(objectives))
	for(var/datum/expedition_objective/built as anything in build_objectives())
		rel_add(src, nameof(objectives), built)
	for(var/datum/expedition_objective/O in objectives)
		O.populate(S)
	if(time_limit && S.deployed_at)
		COOLDOWN_START(src, deadline, time_limit)

/datum/expedition_mission/proc/has_viable_objectives() as num
	if(!length(objectives))
		return FALSE
	for(var/datum/expedition_objective/objective in objectives)
		if(!objective.required)
			continue
		if(!objective.viable())
			return FALSE
	return TRUE

// Polled by SSexpedition.service_step(). Returns TRUE when all required objectives are
// done; flips state to FAILED on a deadline or a total party wipe.
/datum/expedition_mission/proc/check_completion() as num
	if(state == EXP_MISSION_COMPLETE)
		return TRUE
	if(state == EXP_MISSION_FAILED)
		return FALSE
	if(!length(objectives))
		return FALSE
	if(time_limit && !deadline && site()?.deployed_at)
		COOLDOWN_START(src, deadline, time_limit)
	if(deadline && COOLDOWN_FINISHED(src, deadline))
		state = EXP_MISSION_FAILED
		return FALSE
	if(party_wiped())
		state = EXP_MISSION_FAILED
		return FALSE
	var/all_required = TRUE
	for(var/datum/expedition_objective/O in objectives)
		if(O.state == EXP_OBJ_INCOMPLETE)
			O.check()
		if(O.required)
			if(O.state == EXP_OBJ_FAILED)
				state = EXP_MISSION_FAILED
				return FALSE
			if(O.state != EXP_OBJ_COMPLETE)
				all_required = FALSE
	return all_required

// A wipe is when at least one crew deployed and none are left alive.
/datum/expedition_mission/proc/party_wiped() as num
	if(!site() || !length(site().participants))
		return FALSE
	for(var/mob/living/L in site().participants)
		if(!QDELETED(L) && L.stat != DEAD)
			return FALSE
	return TRUE

#define EXP_CREW_CASH_SHARE 0.5

/datum/expedition_mission/proc/on_complete() as null
	if(state != EXP_MISSION_ACTIVE)
		return
	state = EXP_MISSION_COMPLETE
	pay(reward_cash, name)
	settle_optional()

/datum/expedition_mission/proc/settle_optional() as null
	if(state != EXP_MISSION_COMPLETE)
		return
	for(var/datum/expedition_objective/O in objectives)
		if(O.required || O.settled)
			continue
		if(O.state == EXP_OBJ_INCOMPLETE)
			O.check()
		if(O.state == EXP_OBJ_COMPLETE)
			O.settled = TRUE
			pay(O.bonus_cash, O.name)

/datum/expedition_mission/proc/pay(cash as num, reason as text) as null
	if(cash <= 0)
		return
	var/list/mob/living/crew = list()
	if(site())
		for(var/mob/living/L in site().participants)
			if(!QDELETED(L) && L.stat != DEAD)
				crew += L
	var/crew_pool = round(cash * EXP_CREW_CASH_SHARE)
	var/crew_share = length(crew) ? floor(crew_pool / length(crew)) : 0
	var/paid_to_crew = 0
	for(var/mob/living/L as anything in crew)
		var/obj/item/card/id/id = L.GetIdCard()
		var/datum/money_account/account = id ? get_account(id.associated_account_number) : null
		if(account && crew_share > 0 && account.credit(crew_share, "Exploration program", "Expedition crew share"))
			paid_to_crew += crew_share
			to_chat(L, span_notice("[reason] — [crew_share] Thalers credited to [id]."))
		else if(id)
			to_chat(L, span_notice("[reason] — your crew share could not be credited to [id]."))
		else
			to_chat(L, span_notice("[reason] — you have no ID to credit a crew share to."))
	var/department_cash = cash - paid_to_crew
	if(department_cash > 0)
		var/datum/money_account/exploration_budget = GLOB.department_accounts[DEPARTMENT_PLANET]
		exploration_budget?.credit(department_cash, "Exploration program", "Expedition mission proceeds")
	log_world("Expedition: contract '[reason]' paid [paid_to_crew] Thalers to [length(crew)] crew, [department_cash] Thalers to [DEPARTMENT_PLANET].")

#undef EXP_CREW_CASH_SHARE

// Per-objective rows for the console.
/datum/expedition_mission/proc/objective_rows() as /list /*returns: list(list(text = null|num|text))*/
	var/list/rows /*: list(list(text = null|num|text)) */ = list()
	for(var/datum/expedition_objective/O in objectives)
		rows += list(list(
			"text" = O.objective_text(),
			"progress" = O.progress_text(),
			"state" = O.state,
			"required" = O.required,
			"bonus" = O.bonus_cash,
		))
	return rows

// Compact console fields mirror every task, including follow-up work.
/datum/expedition_mission/proc/objective_text() as text
	if(!length(objectives))
		return desc
	var/list/lines /*: list(text) */ = list()
	for(var/datum/expedition_objective/O in objectives)
		lines += (O.required ? "" : "Optional: ") + O.objective_text()
	return jointext(lines, " / ")

/datum/expedition_mission/proc/progress_text() as text
	if(!length(objectives))
		return "Awaiting deployment"
	var/list/lines /*: list(text) */ = list()
	for(var/datum/expedition_objective/O in objectives)
		lines += "[O.name]: [O.progress_text()]"
	return jointext(lines, " / ")

// ===========================================================================
// MISSION DEFINITIONS — each is a mix of objectives.
// ===========================================================================

/datum/expedition_mission/survey
	name = "Geological Survey"
	desc = "Deploy to the site and record readings from each survey marker before returning."

/datum/expedition_mission/survey/build_objectives()
	return list(required_obj(/datum/expedition_objective/survey))

/datum/expedition_mission/extermination
	name = "Hostile Clearance"
	desc = "Hostiles have overrun the site. Eliminate the threat."

/datum/expedition_mission/extermination/build_objectives()
	return list(required_obj(/datum/expedition_objective/eliminate_all))

/datum/expedition_mission/salvage
	name = "Salvage Recovery"
	desc = "Deliver tagged salvage to the field dispatch terminal at arrivals."
	reward_cash = 400

/datum/expedition_mission/salvage/build_objectives()
	return list(required_obj(/datum/expedition_objective/collect))

/datum/expedition_mission/retrieval
	name = "Artifact Retrieval"
	desc = "Submit the recovered precursor relic at field dispatch — survey the site for a bonus."
	difficulty = EXP_DIFF_MED

/datum/expedition_mission/retrieval/build_objectives()
	return list(
		required_obj(/datum/expedition_objective/retrieve),
		bonus_obj(/datum/expedition_objective/survey, 70),
	)

/datum/expedition_mission/rescue
	name = "Search & Rescue"
	desc = "Treat the injured surveyor and deliver them to the evacuation desk within eight minutes of deployment."
	time_limit = 8 MINUTES

/datum/expedition_mission/rescue/build_objectives()
	return list(required_obj(/datum/expedition_objective/rescue))

/datum/expedition_mission/derelict
	name = "Derelict Sweep"
	desc = "A derelict outpost has gone dark and hostile. Breach and clear it — recover its salvage for a bonus."
	reward_cash = 350

/datum/expedition_mission/derelict/build_objectives()
	return list(
		required_obj(/datum/expedition_objective/clear_structure),
		bonus_obj(/datum/expedition_objective/collect, 150),
	)

/datum/expedition_mission/raid
	name = "Demolition Raid"
	desc = "An unstable structure guarded by an elite must come down. Slay the elite and demolish the target."
	difficulty = EXP_DIFF_MED
	reward_cash = 300

/datum/expedition_mission/raid/build_objectives()
	return list(
		required_obj(/datum/expedition_objective/destroy),
		required_obj(/datum/expedition_objective/eliminate_boss),
	)

/datum/expedition_mission/siege
	name = "Hold the Line"
	desc = "Establish a foothold and hold the site against escalating waves. Slay the elite that shows for a bonus."
	difficulty = EXP_DIFF_MED
	reward_cash = 350

/datum/expedition_mission/siege/build_objectives()
	return list(
		required_obj(/datum/expedition_objective/survive),
		bonus_obj(/datum/expedition_objective/eliminate_boss, 90),
	)

/datum/expedition_mission/recon
	name = "Deep Recon"
	desc = "Push to the far waypoint and survey the site. Hauling back any salvage you find pays a bonus."

/datum/expedition_mission/recon/build_objectives()
	return list(
		required_obj(/datum/expedition_objective/reach),
		required_obj(/datum/expedition_objective/survey),
		bonus_obj(/datum/expedition_objective/collect, 150),
	)

/datum/expedition_mission/restore
	name = "Engine Commissioning"
	desc = "Replace the burnt wiring on the engineering turbine with five lengths of cable and restore grid power. Clearing the hostiles drawn to the work pays a bonus."
	difficulty = EXP_DIFF_MED
	reward_cash = 350

/datum/expedition_mission/restore/build_objectives()
	return list(
		required_obj(/datum/expedition_objective/commission_engine),
		bonus_obj(/datum/expedition_objective/eliminate_all, 100),
	)

/// Accessor for the site var.
/datum/expedition_mission/proc/site() as /datum/expedition_site
	return site

// Commercial voyages do not award contract cash or force a combat objective.
/datum/expedition_mission/port
	desc = "Dock at the visitor concourse. Talk to the counter attendant to trade."
	station_purpose = "yard"

/datum/expedition_mission/port/New(_difficulty = EXP_DIFF_LOW as num)
	..()
	reward_cash = 0

/datum/expedition_mission/port/on_complete()
	state = EXP_MISSION_COMPLETE

/datum/expedition_mission/port/build_objectives()
	return list(required_obj(/datum/expedition_objective/visit))

/datum/expedition_mission/port/food
	name = "Visit — Wayfarer canteen"
	port_service = "canteen"
	station_purpose = "listening"

/datum/expedition_mission/port/fuel
	name = "Visit — Propellant depot"
	port_service = "fuel"

/datum/expedition_mission/port/power
	name = "Visit — Battery exchange"
	port_service = "power"

/datum/expedition_mission/port/inn
	name = "Visit — Last Light Inn"
	port_service = "inn"
	station_purpose = "listening"

/datum/expedition_mission/port/foundry
	name = "Visit — Meridian materials exchange"
	port_service = "foundry"

/datum/expedition_mission/port/workshop
	name = "Visit — Orbital machine shop"
	port_service = "workshop"

/datum/expedition_mission/port/armory
	name = "Visit — Frontier outfitter"
	port_service = "armory"
	station_purpose = "listening"

/datum/expedition_mission/port/clinic
	name = "Visit — Outpatient clinic"
	port_service = "clinic"
	station_purpose = "clinic"

/datum/expedition_objective/visit
	name = "Visit the public concourse"

/datum/expedition_objective/visit/populate(datum/expedition_site/S)
	..()
	rel_add(src, nameof(tracked), S.landing())

/datum/expedition_objective/visit/check()
	for(var/mob/living/visitor in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(site()?.in_terminal(visitor))
			progress = 1
			state = EXP_OBJ_COMPLETE
			return TRUE
	return FALSE

/datum/expedition_objective/visit/objective_text()
	return "Visit the terminal. The attendant accepts ID cards. Stay on the marked public side."
