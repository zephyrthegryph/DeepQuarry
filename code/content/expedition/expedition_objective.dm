// Expedition objectives — the composable goals a mission is built from.
//
// A mission owns one or more objectives; the mission is a success once all its
// REQUIRED objectives are complete, and pays bonus rewards for any optional
// objectives also finished. Each objective:
//   * populate(site)      — spawns its content into the generated site.
//   * check()             — cheap poll (run on the SSexpedition tick); advances
//                           progress and flips state to COMPLETE / FAILED.
//   * objective_text()    — the console line.
//
// The taxonomy below spans combat, fetch-and-return, rescue, exploration,
// interaction, demolition, and hold-the-line defence so missions can mix them.

/datum/expedition_objective
	/// Console label.
	var/name = "Objective" as text
	/// Required for mission success, or an optional bonus.
	var/required = TRUE as num
	/// EXP_OBJ_* state.
	var/state = EXP_OBJ_INCOMPLETE as num
	/// Extra rewards if this (optional) objective is completed.
	var/settled = FALSE as num
	var/dispatch = FALSE as num
	var/bonus_cash = 0 as num
	/// Back-reference to the site.
	var/tmp/datum/expedition_site/site
	/// Relation list: atoms this objective spawned / tracks (they live on the site; dead ones leave it).
	var/list/atom/tracked
	/// Progress / target for the console readout.
	var/progress = 0 as num
	var/target = 1 as num

/datum/expedition_objective/New(_required = TRUE as num)
	required = _required


/datum/expedition_objective/proc/populate(datum/expedition_site/S) as null
	rel_set(src, nameof(site), S)

/datum/expedition_objective/proc/check() as num
	// A dispatched object leaves tracked only after its receipt is recorded.
	if(dispatch && progress + LAZYLEN(tracked) < target)
		state = EXP_OBJ_FAILED
	return state

/datum/expedition_objective/proc/objective_text() as text
	return name

/datum/expedition_objective/proc/progress_text() as text
	if(target > 1)
		return "[clamp(progress, 0, target)] / [target]"
	return state == EXP_OBJ_COMPLETE ? "Done" : "Pending"

// Shared helpers -------------------------------------------------------------

/datum/expedition_objective/proc/viable() as num
	if(istype(src, /datum/expedition_objective/survive))
		return TRUE
	if(dispatch || istype(src, /datum/expedition_objective/survey) || istype(src, /datum/expedition_objective/eliminate_all))
		return LAZYLEN(tracked) >= target
	return !!LAZYLEN(tracked)

/datum/expedition_objective/proc/receipt(atom/movable/cargo) as num
	if(!dispatch || state != EXP_OBJ_INCOMPLETE || !(cargo in tracked))
		return FALSE
	rel_remove(src, nameof(tracked), cargo)
	progress++
	if(progress >= target)
		state = EXP_OBJ_COMPLETE
	return TRUE

/datum/expedition_objective/proc/count_alive() as num
	var/n = 0
	for(var/mob/living/L in tracked)
		if(!QDELETED(L) && L.stat != DEAD)
			n++
	return n

// (Hostile rosters live in expedition_faction.dm — expedition_hostile_pool(difficulty, faction).)

// ===========================================================================
// COMBAT
// ===========================================================================

// Eliminate every hostile spawned across the site.
/datum/expedition_objective/eliminate_all
	name = "Eliminate hostiles"

/datum/expedition_objective/eliminate_all/populate(datum/expedition_site/S)
	..()
	target = 4 + S.difficulty * 2
	for(var/i in 1 to target)
		var/turf/T = S.random_floor()
		if(!T)
			continue
		var/mob/guard = expedition_spawn_guard(T, S.faction, S.difficulty)
		if(guard)
			rel_add(src, nameof(tracked), guard)

/datum/expedition_objective/eliminate_all/check()
	var/alive = count_alive()
	progress = target - alive
	if(alive <= 0)
		state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/eliminate_all/objective_text()
	return "Eliminate all hostiles"

// Slay a single elite creature.
/datum/expedition_objective/eliminate_boss
	name = "Slay the elite"

/datum/expedition_objective/eliminate_boss/populate(datum/expedition_site/S)
	..()
	target = 1
	var/turf/T = S.random_floor()
	if(T)
		rel_add(src, nameof(tracked), expedition_spawn_boss(T, S.faction, S.difficulty))

/datum/expedition_objective/eliminate_boss/check()
	if(count_alive() <= 0)
		progress = 1
		state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/eliminate_boss/objective_text()
	return "Slay the elite creature"

// Use the existing deck. Stamping another building over it can destroy the dock.
/datum/expedition_objective/clear_structure
	name = "Clear the derelict"

/datum/expedition_objective/clear_structure/populate(datum/expedition_site/S)
	..()
	var/list/occupied = list()
	for(var/i in 1 to 4 + S.difficulty)
		var/turf/T = S.random_floor()
		if(!T || occupied[T] || get_dist(T, S.landing()) < 5 || !expedition_is_walkable(T))
			continue
		occupied[T] = TRUE
		var/mob/guard = expedition_spawn_guard(T, S.faction, S.difficulty)
		if(guard)
			rel_add(src, nameof(tracked), guard)
		if(prob(50))
			expedition_spawn_loot(T, expedition_roll_tier(S.difficulty, S.size))
	target = max(1, length(tracked))

/datum/expedition_objective/clear_structure/check()
	if(state == EXP_OBJ_COMPLETE)
		return state
	var/alive = count_alive()
	progress = target - alive
	if(alive <= 0)
		state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/clear_structure/objective_text()
	return "Breach and clear the derelict structure"

// ===========================================================================
// FETCH & RETURN
// ===========================================================================

// Recover a precursor relic from a guarded vault and bring it to the pad.
/datum/expedition_objective/retrieve
	dispatch = TRUE
	name = "Recover the artifact"

/datum/expedition_objective/retrieve/populate(datum/expedition_site/S)
	..()
	target = 1
	var/turf/T = S.random_floor()
	if(!T)
		return
	var/datum/expedition_poi/vault/V = new()
	var/obj/item/expedition_artifact/relic = V.stamp(T, S)
	if(relic)
		rel_add(src, nameof(tracked), relic)

/datum/expedition_objective/retrieve/objective_text()
	return "Submit the precursor relic at field dispatch"

// Recover a quota of scattered salvage.
/datum/expedition_objective/collect
	dispatch = TRUE
	name = "Recover salvage"

/datum/expedition_objective/collect/populate(datum/expedition_site/S)
	..()
	target = 3 + S.difficulty + (S.size - 1)
	var/list/pool /*: list(path) */ = list(
		/obj/item/salvage/ruin/pirate,
		/obj/item/salvage/ruin/russian,
		/obj/item/salvage/ruin/nanotrasen,
		/obj/item/salvage/loot/syndicate,
	)
	for(var/i in 1 to target)
		var/turf/T = S.random_floor()
		if(!T)
			continue
		var/salvage_path = pick(pool)
		var/obj/item/salvage/goods = new salvage_path(T)
		goods.name = "[goods.name] (dispatch tag)"
		rel_add(src, nameof(tracked), goods)

/datum/expedition_objective/collect/objective_text()
	return "Submit [target] tagged salvage pieces at field dispatch"

// ===========================================================================
// RESCUE
// ===========================================================================

// Stabilize the stranded surveyor before medical dispatch.
/datum/expedition_objective/rescue
	dispatch = TRUE
	name = "Rescue the surveyor"

/datum/expedition_objective/rescue/populate(datum/expedition_site/S)
	..()
	target = 1
	var/turf/T = S.random_floor()
	if(!T)
		return
	var/mob/living/carbon/human/expedition_surveyor/patient = new(T)
	patient.injure(INJURY_CUT, 24, BP_L_ARM)
	rel_add(src, nameof(tracked), patient)

/mob/living/carbon/human/expedition_surveyor
	real_name = "Stranded Surveyor"

/datum/expedition_objective/rescue/objective_text()
	return "Treat the surveyor’s left arm, stop bleeding and escort them to field dispatch"

// ===========================================================================
// EXPLORATION
// ===========================================================================

// Record readings from a set of survey markers.
/datum/expedition_objective/survey
	name = "Survey the site"

/datum/expedition_objective/survey/populate(datum/expedition_site/S)
	..()
	target = 3 + S.difficulty + (S.size - 1)
	for(var/i in 1 to target)
		var/turf/T = S.random_floor()
		if(!T)
			continue
		var/obj/structure/expedition_survey_beacon/beacon = new(T)
		rel_add(src, nameof(tracked), beacon)

/datum/expedition_objective/survey/check()
	var/done = 0
	for(var/obj/structure/expedition_survey_beacon/B in tracked)
		if(!QDELETED(B) && B.scanned)
			done++
	progress = done
	if(length(tracked) < target)
		state = EXP_OBJ_FAILED
	if(done >= target)
		state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/survey/objective_text()
	return "Record readings from all [target] survey markers"

// Reach a waypoint planted at a far corner of the site.
/datum/expedition_objective/reach
	name = "Reach the waypoint"
	var/obj/structure/expedition_marker/marker

CAPABILITIES(/datum/expedition_objective/reach)
	owns_one(nameof(marker), /obj/structure/expedition_marker)

/datum/expedition_objective/reach/populate(datum/expedition_site/S)
	..()
	target = 1
	// Pick the farthest of a few candidates from the landing point.
	var/turf/best = null
	var/best_dist = -1
	for(var/i in 1 to 8)
		var/turf/T = S.random_floor()
		if(!T)
			continue
		var/d = S.landing() ? get_dist(T, S.landing()) : 0
		if(d > best_dist)
			best_dist = d
			best = T
	if(best)
		rel_set(src, nameof(marker), new /obj/structure/expedition_marker(best))
		rel_add(src, nameof(tracked), marker)

/datum/expedition_objective/reach/check()
	if(QDELETED(marker) || !site())
		state = EXP_OBJ_FAILED
		return state
	for(var/mob/living/L in site().participants)
		if(QDELETED(L) || L.stat == DEAD)
			continue
		if(exterior_deck_within(L, marker, 2) && can_see(L, marker, 2))
			progress = 1
			state = EXP_OBJ_COMPLETE
			break
	return state

/datum/expedition_objective/reach/objective_text()
	return "Reach the marked waypoint"

// ===========================================================================
// ENGINEERING
// ===========================================================================

// Use the installed turbine and its native power bus. Never replace arrivals with a map template.
/datum/expedition_objective/commission_engine
	name = "Commission the engine"
	var/power_threshold = 50000 as num

/datum/expedition_objective/commission_engine/populate(datum/expedition_site/S)
	..()
	for(var/obj/machinery/power/generator/generated_station/G in S.station_utilities?.power_objects)
		if(!G.power_region)
			continue
		G.set_generation_rate(0)
		G.reconsider(null)
		rel_add(src, nameof(tracked), G)
		break

/datum/expedition_objective/commission_engine/check()
	if(!length(tracked))
		state = EXP_OBJ_FAILED
	for(var/obj/machinery/power/generator/generated_station/G in tracked)
		if(G.power_region && !G.broken_now() && G.power_supply_rate >= power_threshold)
			progress = 1
			state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/commission_engine/objective_text()
	return "Rewire the engineering turbine with five lengths of cable and supply [round(power_threshold / 1000)] kW to the bus"

CAPABILITIES_PART(/obj/machinery/power/generator/generated_station, expedition_turbine)
	op("rewire", item(/obj/item/stack/cable_coil), label("Rewire turbine"), needs(req_adjacent(), req_capable(), req(PROC_REF(rewire_refusal))), wait(5 SECONDS), then(PROC_REF(rewire)))

/obj/machinery/power/generator/generated_station/proc/rewire_refusal(datum/act/op/A) as text
	if(generation_rate)
		return "The turbine wiring is intact."
	var/obj/item/stack/cable_coil/C = A.held
	if(!istype(C) || C.get_amount() < 5)
		return "Five lengths of cable are required."
	return null

/obj/machinery/power/generator/generated_station/proc/rewire(datum/act/op/A) as null
	var/obj/item/stack/cable_coil/C = A.held
	if(C.use(5))
		set_generation_rate(initial(generation_rate))
		reconsider(null)
		visible_message(span_notice("[A.actor] replaces the turbine's burnt wiring."))

// ===========================================================================
// DEMOLITION
// ===========================================================================

// Rig and bring down an unstable structure (timed hand interaction).
/datum/expedition_objective/destroy
	name = "Demolish the target"
	var/obj/structure/expedition_demo_target/target_obj

CAPABILITIES(/datum/expedition_objective/destroy)
	owns_one(nameof(target_obj), /obj/structure/expedition_demo_target)

/datum/expedition_objective/destroy/populate(datum/expedition_site/S)
	..()
	target = 1
	var/turf/T = S.random_floor()
	if(!T)
		return
	rel_set(src, nameof(target_obj), new /obj/structure/expedition_demo_target(T))
	rel_add(src, nameof(tracked), target_obj)
	for(var/turf/G in exterior_range(2, T))
		if(G == T || !expedition_is_walkable(G))
			continue
		if(prob(25))
			expedition_spawn_guard(G, S.faction, S.difficulty)

/datum/expedition_objective/destroy/check()
	if(QDELETED(target_obj))
		progress = 1
		state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/destroy/objective_text()
	return "Demolish the unstable structure"

// ===========================================================================
// DEFENCE
// ===========================================================================

// Hold the site against escalating waves for a duration. Pauses if the crew
// isn't present, so it can't tick down while nobody's aboard.
/datum/expedition_objective/survive
	name = "Hold position"
	var/hold_time = 90 SECONDS as num
	var/last_present = 0 as num
	var/held_time = 0 as num
	COOLDOWN_DECLARE(wave_cooldown)
	var/wave_interval = 12 SECONDS as num

/datum/expedition_objective/survive/populate(datum/expedition_site/S)
	..()
	hold_time = (60 + S.difficulty * 30) SECONDS
	target = round(hold_time / 10)

/datum/expedition_objective/survive/check()
	if(!site() || !players_present())
		last_present = 0
		return state
	if(last_present)
		held_time += ELAPSED(src, last_present, CLOCK_WORLD)
	STAMP(src, last_present, CLOCK_WORLD)
	if(COOLDOWN_FINISHED(src, wave_cooldown))
		spawn_wave()
		COOLDOWN_START(src, wave_cooldown, wave_interval)
	var/elapsed = held_time
	progress = round(elapsed / 10)
	if(elapsed >= hold_time)
		state = EXP_OBJ_COMPLETE
	return state

/datum/expedition_objective/survive/proc/players_present() as num
	for(var/mob/living/M in site().participants)
		if(M.client && M.stat != DEAD && site().contains_level(M.z))
			return TRUE
	return FALSE

/datum/expedition_objective/survive/proc/spawn_wave() as null
	var/turf/anchor = null
	for(var/mob/living/L in site().participants)
		if(!QDELETED(L) && L.client && L.stat != DEAD && site().contains_level(L.z))
			anchor = get_turf(L)
			break
	if(!anchor)
		anchor = site().landing()
	if(!anchor)
		return
	var/list/spots /*: list(/turf) */ = list()
	for(var/turf/T in exterior_range(6, anchor))
		if(expedition_is_walkable(T))
			spots += T
	if(!length(spots))
		return
	for(var/i in 1 to 2 + site().difficulty)
		expedition_spawn_guard(pick(spots), site().faction, site().difficulty)

/datum/expedition_objective/survive/objective_text()
	return "Hold the site for [round(hold_time / 10)] seconds"



/// Accessor for the site var.
/datum/expedition_objective/proc/site() as /datum/expedition_site
	return site

CAPABILITIES(/datum/expedition_objective)
	ref_many(nameof(tracked))
	ref_one(nameof(site), /datum/expedition_site)
