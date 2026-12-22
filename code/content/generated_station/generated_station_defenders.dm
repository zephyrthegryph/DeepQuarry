/// Event-driven binding between one physical defender and its strategic squad.
/datum/generated_station_defender_agent
	var/tmp/mob/living/simple_mob/defender
	var/tmp/datum/generated_station_defense_runtime/runtime
	var/department_id //: text|null
	var/squad_id //: text|null
	var/tmp/turf/home
	/// Relation view: the last hostile that hurt this defender.
	var/atom/last_contact
	var/tmp/turf/last_seen
	var/tmp/datum/generated_station_defender_agent/partner
	var/trust = 0 as num
	var/fatigue = 0 as num
	var/hunger = 0 as num
	var/surrendered = FALSE as num
	var/evacuating = FALSE as num
	var/announce_break = FALSE as num
	var/announce_evac = FALSE as num
	var/flanker = FALSE as num
	var/search_step = 0 as num

CAPABILITIES(/datum/generated_station_defender_agent)
	ref_one(nameof(defender), /mob/living/simple_mob)
	ref_one(nameof(runtime), /datum/generated_station_defense_runtime)
	ref_one(nameof(last_contact), /atom)
	ref_one(nameof(last_seen), /turf)
	ref_one(nameof(partner), /datum/generated_station_defender_agent)
	ref_one(nameof(home))

/datum/generated_station_defender_agent/New(mob/living/simple_mob/new_defender, datum/generated_station_defense_runtime/new_runtime, new_department_id as text, new_squad_id as text, turf/new_home)
	..()
	rel_set(src, nameof(defender), new_defender)
	rel_set(src, nameof(runtime), new_runtime)
	department_id = new_department_id
	squad_id = new_squad_id
	rel_set(src, nameof(home), new_home)
	observe(defender(), /datum/notice/ai_damage_taken, src, then(PROC_REF(on_damage)))
	observe(defender(), /datum/notice/mob_death, src, then(PROC_REF(on_death)))

// its director unregisters the defender.
/datum/generated_station_defender_agent/on_destroy(force as num)
	if(defender())
		runtime()?.director()?.unregister_defender(defender())
	..()

/// A null or deleted defender must never read as "alive"; `defender?.stat < DEAD`
/// evaluates `null < DEAD` and is TRUE for a missing mob.
/datum/generated_station_defender_agent/proc/is_active() as num
	return defender() && !QDELETED(defender()) && defender().stat < DEAD

/datum/generated_station_defender_agent/proc/on_damage(datum/notice/ai_damage_taken/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/atom/attacker = A.attacker
	if(surrendered)
		defender()?.ai_brain?.go_sleep()
		return
	if(attacker)
		rel_set(src, nameof(last_contact), attacker)
		runtime()?.report_contact(src, attacker)
	if(defender() && defender().vitality() <= GENERATED_STATION_DEFENDER_RETREAT_HEALTH)
		if(runtime()?.casualties && (!partner?.is_active() || trust <= 0))
			surrendered = TRUE
			defender().ai_brain?.go_sleep()
			defender().visible_message(span_warning("[defender()] raises both hands and backs out of the fight."))
			return
		runtime()?.retreat_agent(src)

/datum/generated_station_defender_agent/proc/on_death(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	runtime()?.on_casualty(src)

/datum/generated_station_defender_agent/proc/apply_order(datum/generated_station_order/order, datum/generated_station_knowledge_report/report) as null
	if(!is_active() || surrendered || evacuating)
		return
	var/atom/target = report?.target
	switch(order.kind)
		if(GENERATED_STATION_ORDER_INTERCEPT)
			if(isliving(target))
				rel_set(src, nameof(last_seen), get_turf(target))
				search_step = 0
				// React immediately. The shared station poll maintains the search.
				defender().ai_brain?.give_destination(last_seen)
				defender().ai_brain?.go_wake()
				return
		if(GENERATED_STATION_ORDER_DEFEND)
			defender().ai_brain?.give_destination(home())
		if(GENERATED_STATION_ORDER_SEARCH, GENERATED_STATION_ORDER_PATROL)
			defender().ai_brain?.give_destination(get_turf(target) || home())
		if(GENERATED_STATION_ORDER_RETREAT)
			runtime().retreat_agent(src)
	defender().ai_brain?.go_wake()

/// Owns the finite generated-station roster. It performs no periodic scans.
/datum/generated_station_defense_runtime
	var/tmp/datum/expedition_site/site
	var/tmp/datum/generated_station_director/director
	var/tmp/mob/living/simple_mob/humanoid/port_clerk/merchant
	var/datum/closet_fill/shipment
	var/shift = 0 as num
	COOLDOWN_DECLARE(next_shift)
	var/list/agents //: list(/datum/generated_station_defender_agent)
	var/list/squads_by_department //: list(text = text)
	/// department id -> list(x, y, z) of its control console (coordinates, not turf refs: see department_turf()).
	var/list/department_coords //: list(text = list(num))
	var/list/active_patrols //: list(text = text)
	var/casualties = 0 as num
	var/suppress_sensor_events = FALSE as num

CAPABILITIES(/datum/generated_station_defense_runtime)
	owns_one(nameof(shipment))
	links(/datum/generated_station_defense_runtime::director, /datum/generated_station_director::defense_runtime)
	ref_one(nameof(merchant), /mob/living/simple_mob/humanoid/port_clerk)
	owns_many(nameof(agents))
	ref_one(nameof(site), /datum/expedition_site)

/// Area entry is only an event trigger. A report requires a real powered camera
/// relay in this department to confirm line of sight.
/area/generated_station/Entered(atom/movable/arrived, atom/old_loc)
	. = ..()
	if(!isliving(arrived) || !department_id)
		return
	var/mob/living/entrant = arrived
	if(mob_rules_of(entrant).faction == GENERATED_STATION_DEFENDER_FACTION)
		return
	for(var/obj/machinery/generated_station_data_relay/relay in contents_of(src))
		if(relay.department_id == department_id && relay.report_hostile(entrant, 85))
			return

/datum/generated_station_defense_runtime/New(datum/expedition_site/new_site, datum/generated_station_director/new_director)
	..()
	rel_set(src, nameof(site), new_site)
	rel_set(src, nameof(director), new_director)
	rel_take_all(src, nameof(agents))
	squads_by_department = list()
	department_coords = list()
	active_patrols = list()
	rel_set(director(), nameof(/datum/generated_station_director::defense_runtime), src)

// its director forgets it.


/// The turf of a department's control console, or null when unknown.
/datum/generated_station_defense_runtime/proc/department_turf(department_id as text) as /turf
	var/list/coords /*: list(num) */ = department_coords?[department_id]
	if(length(coords) != 3)
		return null
	return locate(coords[1], coords[2], coords[3])

/datum/generated_station_defense_runtime/proc/create_roster(list/state) as null
	for(var/obj/machinery/generated_station_department_control/control in site().station_controls)
		var/turf/control_turf = get_turf(control)
		if(control_turf)
			department_coords[control.department_id] = list(control_turf.x, control_turf.y, control_turf.z)
	// Relays are tracked by the materialization; never materialise a full-z
	// block() list (and a typed for-loop over turfs would skip every relay anyway).
	for(var/obj/machinery/generated_station_data_relay/relay in site().station_materialization?.infrastructure)
		if(QDELETED(relay))
			continue
		if(relay.station_id == site().station_spec?.id)
			rel_set(relay, nameof(relay.defense_runtime), src)
	if(site().port_pad("register"))
		state["terminal"] = 1
	else
		spawn_department("security-1", 1)
		state["backup"] = TRUE

/// Stock by product and spawn by job so a staffed port never has to
/// construct its entire inventory in a single scheduler invocation.
/datum/generated_station_defense_runtime/proc/roster_step(list/state) as num
	if(state["terminal"] == 1)
		open_terminal(state)
		state["terminal"] = 2
		return TRUE
	if(state["terminal"] == 2)
		connect_displays(state)
		state["terminal"] = 3
		return TRUE
	if(state["backup"])
		state["backup"] = FALSE
		var/id = squads_by_department["security-1"]
		var/datum/generated_station_squad/squad = id ? director().squads[id] : null
		var/turf/post = generated_station_defender_spawn_turf(department_turf("security-1"))
		if(squad && post)
			spawn_defender("security-1", squad, post)
		return TRUE
	var/list/stock = state["stock"]
	var/list/racks = state["racks"]
	var/index = state["index"] || 1
	if(index <= length(stock))
		if(!shipment)
			rel_set(src, nameof(shipment), new /datum/closet_fill)
		var/key = stock[index]
		if(!state["quantity"])
			state["quantity"] = index == 1 ? 2 : (stock[key] >= 100 ? 1 : rand(1, 2))
		var/obj/structure/port_display/rack = racks[state["duplicate"] ? length(racks) : 1 + (index - 1) % length(racks)]
		var/obj/item/product = shipment.product_step(rack, workplace_supply_type(key))
		if(!product)
			return TRUE
		rel_add(rack, nameof(rack.goods), product)
		state["quantity"]--
		state["duplicate"] = !!state["quantity"]
		if(!state["quantity"])
			state["index"] = index + 1
		return TRUE
	state["index"] = index + 1
	if(site().station_spec.workplace_history?["situation"] == "abandoned")
		return FALSE
	var/role = index - length(stock)
	if(role <= 3)
		if(!site().port_pad("register"))
			state["index"] = length(stock) + 4
			return TRUE
		var/datum/generated_station_squad/watch = state["watch"] ? director().squads[state["watch"]] : null
		var/turf/post = site().port_pad("guard")
		if(role <= 2)
			if(watch)
				spawn_defender("docking-1", watch, role == 1 ? post : site().port_pad("worker"))
		else if(site().station_spec.workplace_history?["situation"] == "takeover")
			var/mob/living/simple_mob/humanoid/merc/ranged/poi/raider = new(site().port_pad("via"))
			raider.name = "boarding party gunner"
			raider.ai_brain?.set_attack_on_sight(TRUE)
			raider.ai_brain?.give_destination(post)
			raider.ai_brain?.go_wake()
			if(watch)
				request_patrol("docking-1", site().port_pad("bulkhead"))
		return TRUE
	switch(role)
		if(4)
			spawn_department("medical-1", 1)
			return TRUE
		if(5)
			spawn_department("engineering-1", 1)
			return TRUE
	spawn_department("logistics-1", 1)
	for(var/i in 1 to length(agents))
		var/datum/generated_station_defender_agent/person = agents[i]
		person.hunger = (i * 3) % 7
		person.fatigue = (i * 5) % 9
		if(length(agents) > 1)
			rel_set(person, nameof(person.partner), agents[1 + (i % length(agents))])
	COOLDOWN_START(src, next_shift, 30 SECONDS)
	if(site().station_spec.workplace_history?["situation"] == "outage")
		var/datum/generated_station_defender_agent/porter = available_worker("logistics-1")
		var/turf/drop = site().port_pad("customer")
		if(porter && drop)
			porter.defender().ai_brain?.give_destination(drop)
			porter.defender().ai_brain?.go_wake()
			after(src, 15 SECONDS, PROC_REF(unload_cell), with = list(porter, drop))
	return FALSE

/datum/generated_station_defense_runtime/proc/available_worker(role as text) as /datum/generated_station_defender_agent
	for(var/datum/generated_station_defender_agent/worker in agents)
		if(worker.department_id == role && worker.is_active() && !worker.defender().stat && !worker.surrendered && !worker.evacuating)
			return worker
	return null

/datum/generated_station_defense_runtime/proc/unload_cell(datum/generated_station_defender_agent/porter, turf/drop) as null
	if(!porter?.is_active() || !porter.defender().Adjacent(drop))
		return
	var/obj/item/cell/high/spare = locate_in_list(porter.defender(), /obj/item/cell/high)
	if(spare)
		spare.forceMove(drop)
		porter.defender().visible_message(span_notice("The freight handler unloads a spare cell for the offline counter."))

/datum/generated_station_defense_runtime/proc/spawn_department(department_id as text, count as num) as null
	var/turf/spawn_turf = generated_station_defender_spawn_turf(department_turf(department_id))
	if(!spawn_turf)
		return
	var/datum/generated_station_squad/squad = director().create_squad(department_id)
	if(!squad)
		return
	squads_by_department[department_id] = squad.id
	for(var/index in 1 to count)
		spawn_defender(department_id, squad, spawn_turf)

/// Creates one physical defender bound to a squad. Shared by the initial roster
/// and reinforcement so the two paths cannot drift.
/datum/generated_station_defense_runtime/proc/spawn_defender(department_id as text, datum/generated_station_squad/squad, turf/spawn_turf) as /datum/generated_station_defender_agent
	suppress_sensor_events = TRUE
	var/body = /mob/living/simple_mob/humanoid/merc/ranged/poi
	if(department_id in list("logistics-1", "engineering-1"))
		body = /mob/living/simple_mob/humanoid/merc/melee/poi
	rustg_time_reset("port-npc")
	var/mob/living/simple_mob/humanoid/merc/defender = new body(spawn_turf)
	var/spawn_us = rustg_time_microseconds("port-npc")
	if(spawn_us >= 10000)
		log_world("Expedition: [department_id] construction [spawn_us] us")
	suppress_sensor_events = FALSE
	defender.set_faction(GENERATED_STATION_DEFENDER_FACTION)
	switch(department_id)
		if("docking-1")
			defender.name = "port constable"
		if("engineering-1")
			defender.name = "station engineer"
			new /obj/item/stack/material/steel(defender)
		if("medical-1")
			defender.name = "response medic"
			new /obj/item/stack/medical/bruise_pack(defender)
		if("logistics-1")
			defender.name = "freight handler"
			new /obj/item/cell/high(defender)
	defender.ai_attack_on_sight = FALSE
	defender.ai_brain?.set_attack_on_sight(FALSE)
	defender.ai_brain?.go_sleep()
	var/datum/generated_station_defender_agent/agent = new(defender, src, department_id, squad.id, spawn_turf)
	rel_add(src, nameof(agents), agent)
	squad.add_member(handle_of(defender))
	director().register_defender(defender)
	return agent

/// Finds a walkable tile adjacent to the department core. The core itself is dense.
/proc/generated_station_defender_spawn_turf(turf/core_turf) as /turf
	if(!core_turf)
		return null
	for(var/turf/candidate in exterior_orange(1, core_turf))
		if(candidate.z == core_turf.z && !is_blocked_turf(candidate))
			return candidate
	if(!is_blocked_turf(core_turf))
		return core_turf
	return null

/datum/generated_station_defense_runtime/proc/report_contact(datum/generated_station_defender_agent/observer, atom/contact) as null
	if(!observer || !contact)
		return
	notify_sensor_contact(observer.department_id, contact, "defender", 100)

/// Cameras, relays, doors, and other event producers call this directly. Detection
/// remains local if data or AI coordination is unavailable.
/datum/generated_station_defense_runtime/proc/notify_sensor_contact(department_id as text, atom/contact, source_kind = "sensor" as text, confidence = 80 as num, issue_response = TRUE as num) as /datum/generated_station_knowledge_report
	if(!contact || !director() || !(department_id in director().local_knowledge))
		return null
	var/datum/generated_station_knowledge_report/report = director().submit_report(department_id, REF(contact), "hostile-contact", "[source_kind] detected a hostile.", confidence, GENERATED_STATION_CONTACT_LIFETIME)
	if(!report)
		return null
	rel_set(report, nameof(report.target), contact)
	director().set_alert(GENERATED_STATION_ALERT_RED, department_id)
	if(issue_response)
		var/coordinated = director().ai_can_coordinate()
		var/squad_id = coordinated ? (squads_by_department["security-1"] || squads_by_department["docking-1"]) : squads_by_department[department_id]
		if(squad_id)
			var/datum/generated_station_squad/responders = director().squads[squad_id]
			var/datum/generated_station_order/prior = director().orders?[responders?.active_order_id]
			if(prior?.kind == GENERATED_STATION_ORDER_PATROL)
				director().complete_order(prior.id)
			if(!director().issue_order(squad_id, report.id, GENERATED_STATION_ORDER_INTERCEPT, coordinated) && coordinated && squads_by_department[department_id])
				director().issue_order(squads_by_department[department_id], report.id, GENERATED_STATION_ORDER_INTERCEPT, FALSE)
	after(src, GENERATED_STATION_CONTACT_LIFETIME, PROC_REF(contact_expired), with = list(report.id, department_id))
	return report

/datum/generated_station_defense_runtime/proc/contact_expired(report_id, department_id as text) as null
	if(!director() || QDELETED(src))
		return
	if(director().reports?[report_id])
		return
	director().set_alert(GENERATED_STATION_ALERT_BLUE, department_id)
	after(src, GENERATED_STATION_SEARCH_DURATION, PROC_REF(return_to_green), with = list(department_id))

/datum/generated_station_defense_runtime/proc/return_to_green(department_id as text) as null
	if(director()?.local_alert_levels?[department_id] == GENERATED_STATION_ALERT_BLUE)
		director().set_alert(GENERATED_STATION_ALERT_GREEN, department_id)

/datum/generated_station_defense_runtime/proc/apply_order(datum/generated_station_order/order) as null
	var/datum/generated_station_squad/squad = director().squads?[order.squad_id]
	var/datum/generated_station_knowledge_report/report = director().reports?[order.report_id]
	var/lead_assigned = FALSE
	for(var/datum/generated_station_defender_agent/agent in agents)
		if(agent.squad_id == squad?.id && agent.is_active() && !agent.surrendered && !agent.evacuating)
			agent.flanker = lead_assigned
			agent.apply_order(order, report)
			lead_assigned = TRUE
	after(src, order.kind == GENERATED_STATION_ORDER_PATROL ? GENERATED_STATION_PATROL_DURATION : GENERATED_STATION_SEARCH_DURATION, PROC_REF(finish_order), with = list(order.id))

/datum/generated_station_defense_runtime/proc/finish_order(order_id) as null
	var/datum/generated_station_order/order = director()?.orders?[order_id]
	if(!order)
		return
	var/datum/generated_station_squad/squad = director().squads?[order.squad_id]
	director().complete_order(order.id)
	if(!squad?.active_order_id)
		sleep_squad(squad?.id)

/// Puts every living member of a squad back to sleep after a bounded job.
/datum/generated_station_defense_runtime/proc/sleep_squad(squad_id as text) as null
	if(!squad_id)
		return
	for(var/datum/generated_station_defender_agent/agent in agents)
		if(agent.squad_id == squad_id && agent.is_active() && !agent.evacuating)
			agent.defender().ai_brain?.go_sleep()

/// Patrols are explicitly requested and self-terminate; stable stations schedule none.
/datum/generated_station_defense_runtime/proc/request_patrol(department_id as text, turf/destination) as num
	var/squad_id = squads_by_department[department_id]
	if(!squad_id || active_patrols[squad_id])
		return FALSE
	var/datum/generated_station_knowledge_report/report = director().submit_report(department_id, "patrol-[world.time]", "patrol", "Finite patrol route.", 100, GENERATED_STATION_PATROL_DURATION)
	if(!report)
		return FALSE
	rel_set(report, nameof(report.target), destination || department_turf(department_id))
	var/datum/generated_station_order/order = director().issue_order(squad_id, report.id, GENERATED_STATION_ORDER_PATROL, FALSE)
	if(!order)
		return FALSE
	active_patrols[squad_id] = order.id
	after(src, GENERATED_STATION_PATROL_DURATION, PROC_REF(clear_patrol), with = list(squad_id, order.id))
	return TRUE

/datum/generated_station_defense_runtime/proc/clear_patrol(squad_id, order_id) as null
	if(active_patrols?[squad_id] == order_id)
		active_patrols?.Remove(squad_id)

/// A dead defender leaves the roster entirely: its agent is dropped from `agents`
/// and its squad membership released, so reinforcement is not locked out by
/// corpses still counting against GENERATED_STATION_MAX_SQUAD_MEMBERS.
/datum/generated_station_defense_runtime/proc/on_casualty(datum/generated_station_defender_agent/agent) as null
	if(!agent || QDELETED(agent))
		return
	casualties++
	var/department_id = agent.department_id
	var/datum/generated_station_squad/squad = director()?.squads?[agent.squad_id]
	if(squad && agent.defender())
		squad.member_ids?.Remove(entity_handle_of(agent.defender()))
	director()?.unregister_defender(agent.defender())
	own_take_member(src, nameof(agents), agent)
	spent(agent)
	if(department_id == "security-1" && director()?.request_security_reserve())
		after(src, 10 SECONDS, PROC_REF(spawn_reinforcement), with = list("security-1"))

/datum/generated_station_defense_runtime/proc/spawn_reinforcement(department_id as text) as num
	if(!director() || QDELETED(src))
		return FALSE
	var/turf/spawn_turf = generated_station_defender_spawn_turf(department_turf(department_id))
	var/squad_id = squads_by_department[department_id]
	var/datum/generated_station_squad/squad = director().squads?[squad_id]
	if(!spawn_turf || !squad || length(squad.member_ids) >= GENERATED_STATION_MAX_SQUAD_MEMBERS)
		return FALSE
	spawn_defender(department_id, squad, spawn_turf)
	return TRUE

/// Damage producers call this with the affected department. Engineering consumes
/// finite stockpiles and performs one delayed repair without polling structures.
/datum/generated_station_defense_runtime/proc/request_engineering_repair(department_id as text, amount = 20 as num) as num
	for(var/obj/machinery/generated_station_department_control/control in site().station_controls)
		if(control.department_id == department_id)
			return request_physical_repair(control, amount)
	return FALSE

/datum/generated_station_defense_runtime/proc/retreat_agent(datum/generated_station_defender_agent/agent) as null
	if(!agent?.is_active())
		return
	var/datum/generated_station_defender_agent/medic = available_worker("medical-1")
	var/turf/rally = medic ? get_turf(medic.defender()) : agent.home()
	agent.defender().ai_brain?.give_destination(rally)
	agent.defender().ai_brain?.go_wake()
	if(medic)
		after(src, 8 SECONDS, PROC_REF(heal_and_redeploy), key = "redeploy:[REF(agent)]", with = list(agent, medic))

/datum/generated_station_defense_runtime/proc/heal_and_redeploy(datum/generated_station_defender_agent/agent, datum/generated_station_defender_agent/medic) as null
	if(!agent?.is_active() || !medic?.is_active() || medic.defender().stat || !medic.defender().Adjacent(agent.defender()))
		return
	var/obj/item/stack/medical/medicine = locate_in_list(medic.defender(), /obj/item/stack/medical)
	if(agent.defender().stat == DEAD || !(agent.defender().injury_load(INJURY_CATEGORY_PHYSICAL) || agent.defender().injury_load(INJURY_CATEGORY_THERMAL)) || !medicine || !medicine.use(1))
		return
	medic.defender().visible_message(span_notice("The medic treats [agent.defender()]."))
	agent.defender().mend(TREAT_TISSUE_REPAIR, 30)
	agent.defender().mend(TREAT_BURN_CARE, 30)
	agent.defender().mend(TREAT_PLATING_REPAIR, 30)
	agent.defender().mend(TREAT_WIRING_REPAIR, 30)
	var/atom/contact = agent.last_contact
	if(isliving(contact))
		var/mob/living/living_contact = contact
		agent.defender().ai_brain?.give_target(living_contact, TRUE)
	else
		agent.defender().ai_brain?.give_destination(agent.home())
	agent.defender().ai_brain?.go_wake()

/// Dispatches Engineering to a damaged physical object and consumes tangible
/// repair material after revalidating the target at arrival.
/datum/generated_station_defense_runtime/proc/request_physical_repair(atom/target, amount = 20 as num) as num
	if(!target || !target.max_integrity || target.get_integrity() >= target.max_integrity)
		return FALSE
	var/datum/generated_station_defender_agent/engineer = available_worker("engineering-1")
	var/turf/work = generated_station_defender_spawn_turf(get_turf(target))
	if(!engineer || !work)
		return FALSE
	engineer.defender().ai_brain?.give_destination(work)
	engineer.defender().ai_brain?.go_wake()
	after(src, 10 SECONDS, PROC_REF(complete_physical_repair), key = "repair:[REF(target)]", with = list(target, amount, engineer))
	return TRUE

/datum/generated_station_defense_runtime/proc/complete_physical_repair(atom/target, amount as num, datum/generated_station_defender_agent/engineer) as null
	if(!target || QDELETED(target) || target.get_integrity() >= target.max_integrity || !engineer?.is_active() || engineer.defender().stat || !engineer.defender().Adjacent(target))
		return
	var/obj/item/stack/material/materials = locate_in_list(engineer.defender(), /obj/item/stack/material)
	if(!materials || !materials.use(1))
		return
	target.repair_damage(amount)
	engineer.defender().visible_message(span_notice("The engineer patches [target]."))

/// Moves an actual crate through a bounded delivery job.
/datum/generated_station_defense_runtime/proc/request_logistics_delivery(obj/structure/closet/crate/crate, turf/destination) as num
	if(!crate || !destination)
		return FALSE
	var/squad_id = squads_by_department["logistics-1"]
	if(!squad_id)
		return FALSE
	for(var/datum/generated_station_defender_agent/agent in agents)
		if(agent.squad_id == squad_id && agent.is_active() && !agent.evacuating)
			agent.defender().ai_brain?.give_destination(get_turf(crate))
			agent.defender().ai_brain?.go_wake()
	after(src, 5 SECONDS, PROC_REF(complete_logistics_delivery), with = list(crate, destination, squad_id), keeps_dead = TRUE)
	return TRUE

/// after() drops the call when the crate is gone (the squad then sleeps on its own order timer).
/datum/generated_station_defense_runtime/proc/complete_logistics_delivery(obj/structure/closet/crate/crate, turf/destination, squad_id as text) as null
	if(crate && destination && !QDELETED(crate) && !is_blocked_turf(destination))
		crate.forceMove(destination)
	sleep_squad(squad_id)

/datum/expedition_site
	var/datum/generated_station_defense_runtime/station_defense

/datum/expedition_site/proc/initialize_generated_station_defenders(list/state = null) as num
	if(!station_director || station_defense)
		return FALSE
	rel_set(src, nameof(station_defense), new /datum/generated_station_defense_runtime(src, station_director))
	var/list/work = state || list()
	station_defense.create_roster(work)
	if(!state)
		while(station_defense.roster_step(work))
			continue
	return TRUE


/// Accessor for the defender var.
/datum/generated_station_defender_agent/proc/defender() as /mob/living/simple_mob
	return defender

/// Accessor for the runtime var.
/datum/generated_station_defender_agent/proc/runtime() as /datum/generated_station_defense_runtime
	return runtime

/// Accessor for the home var.
/datum/generated_station_defender_agent/proc/home() as /turf
	return home

/// Accessor for the site var.
/datum/generated_station_defense_runtime/proc/site() as /datum/expedition_site
	return site

/// Accessor for the director var.
/datum/generated_station_defense_runtime/proc/director() as /datum/generated_station_director
	return director




/// Its defenders go with it, before phase 4 deletes the agents that name them.
/datum/generated_station_defense_runtime/lifecycle_prerelease()
	for(var/datum/generated_station_defender_agent/agent in agents)
		var/mob/living/defender = agent.defender()
		if(defender && !QDELETED(defender))
			spent(defender)
	return ..()


// Stock lives in the cabinets. A quote never reserves an item or a price.
/obj/structure/port_display
	name = "sales display"
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "glassbox1"
	density = TRUE
	anchored = TRUE
	max_integrity = 35
	var/tmp/mob/living/simple_mob/humanoid/port_clerk/clerk
	var/list/obj/item/goods

CAPABILITIES(/obj/structure/port_display)
	owns_many(nameof(goods), /obj/item, on_destroy = ON_DESTROY_CONTAINED)
	ref_one(nameof(clerk), /mob/living/simple_mob/humanoid/port_clerk)
	op("shop", hand(), label("Browse"), needs(req_adjacent(), req_capable()), then(PROC_REF(browse)))

/obj/structure/port_display/draw(datum/look/look)
	..()
	look.state(length(goods) ? "glassbox1" : "glassbox0")
	for(var/obj/item/product in goods)
		look.overlay(look_overlay_image(product.icon, product.icon_state, pixel_y = 4))
		break

/obj/structure/port_display/proc/browse(datum/act/op/A) as num
	var/list/labels = list()
	for(var/obj/item/product in goods)
		if(product.loc == src)
			labels += product.name
	if(length(labels))
		to_chat(A.actor, span_notice("[english_list(labels)]. Visit the attendant to trade."))
	else
		to_chat(A.actor, span_notice("Sold out."))
	return TRUE

/obj/structure/port_display/atom_destruction(damage_flag as num|text)
	var/turf/drop = get_turf(src)
	for(var/obj/item/product in goods?.Copy())
		own_take_member(src, nameof(goods), product)
		if(product.loc == src)
			product.forceMove(drop)
			if(clerk)
				observe(product, /datum/notice/item_pickup, clerk, then(TYPE_PROC_REF(/mob/living/simple_mob/humanoid/port_clerk, witness_looting)))
	play_sfx(src, SFX_SHATTER)
	var/datum/expedition_site/port = SSexpedition.site_on_level(z)
	port?.station_defense?.request_patrol("docking-1", drop)
	if(clerk)
		SStgui.update_uis(clerk)
	return ..()

/mob/living/simple_mob/humanoid/port_clerk
	name = "terminal attendant"
	desc = "Trade stock and request local services. Hold an item to get a buyback quote."
	icon = 'icons/mob/robot/civilian.dmi'
	icon_state = "waiter"
	icon_living = "waiter"
	icon_dead = "openpanel_nc"
	anchored = TRUE
	ai_attack_on_sight = FALSE
	var/list/obj/structure/port_display/cases
	var/offline = FALSE as num
	var/service as text|null
	var/datum/money_account/till
	var/list/prices //: list(text = num)
	var/list/wanted //: list(text)
	var/deliveries = 3 as num
	var/pending = FALSE as num

CAPABILITIES(/mob/living/simple_mob/humanoid/port_clerk)
	ref_many(nameof(cases), /obj/structure/port_display)
	owns_one(nameof(till), /datum/money_account)
	interface("PortExchange", title = "Port exchange")
	ui_shape(merchant = schema_text(), specialty = schema_text(), balance = num(), funds = num(), delivery = schema_text(), status = schema_text(), products = list_of(row(sku = schema_text(), name = schema_text(), count = num(), price = num(), bid = num())), held = schema_text(), token = schema_text(), offer = num(), services = list_of(row(sku = schema_text(), name = schema_text(), price = num(), reason = schema_text(), token = schema_text())))
	op("hand", hand(), label("Trade"), needs(req_adjacent(), req_capable()), then(PROC_REF(browse)))
	op("purchase", ui_act("purchase", arg("sku", schema_text(64)), arg("price", num()), arg("token", schema_text(80))), needs(req_adjacent(), req_capable(), req(PROC_REF(available))),
		asks(/datum/prompt/number, fields = list("question" = "Enter your account PIN", "title" = "Port exchange", "timeout" = 0), step = "pin", when_proc = PROC_REF(needs_pin)),
		then(PROC_REF(purchase)))
	op("sell", ui_act("sell", arg("token", schema_text(80)), arg("price", num())), needs(req_adjacent(), req_capable(), req(PROC_REF(available))), then(PROC_REF(buyback)))
	op("restore", item(/obj/item/cell), label("Fit backup cell"), needs(req_adjacent(), req_capable(), req(PROC_REF(needs_cell))), then(PROC_REF(restore)))
	on_notice(/datum/notice/ai_damage_taken, then(PROC_REF(raise_alarm)))

/mob/living/simple_mob/humanoid/port_clerk/proc/browse(datum/act/op/A) as num
	tgui_interact(A.actor)
	return TRUE

/// Only the first pickup of spilled stock can incriminate someone. The patrol
/// investigates the break even when nobody sees the thief.
/mob/living/simple_mob/humanoid/port_clerk/proc/witness_looting(datum/act/notice/event) as null
	var/datum/notice/item_pickup/A = event
	unobserve(A.target, /datum/notice/item_pickup, src)
	var/mob/living/visitor = A.taker
	if(!istype(visitor) || visitor.z != z)
		return
	var/datum/expedition_site/port = SSexpedition.site_on_level(z)
	if(!port?.station_defense)
		return
	for(var/datum/generated_station_defender_agent/guard in port.station_defense.agents)
		if(guard.department_id == "docking-1" && guard.is_active() && can_see(guard.defender(), visitor, 7))
			port.station_defense.notify_sensor_contact("docking-1", visitor, "looting", 100)
			return

/mob/living/simple_mob/humanoid/port_clerk/proc/raise_alarm(datum/act/notice/event) as null
	var/datum/notice/ai_damage_taken/A = event
	if(A.attacker)
		var/datum/expedition_site/port = SSexpedition.site_on_level(z)
		port?.station_defense?.notify_sensor_contact("docking-1", A.attacker, "merchant", 100)

/mob/living/simple_mob/humanoid/port_clerk/proc/needs_cell(datum/act/op/A) as text
	if(!offline || stat)
		return "The terminal does not need a replacement cell."
	var/obj/item/cell/battery = A.held
	if(!istype(battery) || battery.charge < 100)
		return "Fit a cell with at least 100 charge."
	return null

/mob/living/simple_mob/humanoid/port_clerk/proc/restore(datum/act/op/A) as num
	var/obj/item/cell/battery = A.held
	if(!battery.use(100))
		return FALSE
	set_offline(FALSE)
	say("Back online. The counter accepts orders again.")
	return TRUE

/mob/living/simple_mob/humanoid/port_clerk/proc/needs_pin(datum/act/op/A) as num
	var/obj/item/card/id/card = A.actor.GetIdCard()
	var/datum/money_account/account = get_account(card?.associated_account_number)
	return !!account?.security_level

/mob/living/simple_mob/humanoid/port_clerk/proc/available(datum/act/op/A) as text
	if(stat || offline)
		return "The counter is offline."
	if(!A.actor.GetIdCard())
		return "You need a bank-linked ID."
	return null

/mob/living/simple_mob/humanoid/port_clerk/proc/stock_counts() as /list /*returns: list(text = num)*/
	var/list/counts = list()
	for(var/obj/structure/port_display/rack in cases)
		if(rack.z != z || rack.clerk != src || QDELETED(rack))
			continue
		for(var/obj/item/unit in rack.goods)
			if(unit.loc == rack)
				counts[unit.type] = (counts[unit.type] || 0) + 1
	return counts

/// The last unit commands a premium. A local buyer pays more for scarce
/// supplies but always less than the counter's next sale price.
/mob/living/simple_mob/humanoid/port_clerk/proc/quote(sku as text, count as num, buying = FALSE as num) as num
	var/base = prices[sku] * SSexpedition.freight_factor(sku)
	if(!base)
		return 0
	if(buying)
		if(!(sku in wanted) || count >= 4)
			return 0
		return max(1, round(base * (0.65 - count * 0.12)))
	return max(1, round(base * (1 + (2 - clamp(count, 0, 4)) * 0.15)))

/mob/living/simple_mob/humanoid/port_clerk/proc/offer_for(obj/item/unit, list/counts) as num
	if(!unit || QDELETED(unit) || unit.anchored || contents_count(unit) || unit.reagents?.total_volume || (unit.max_integrity && unit.get_integrity() < unit.max_integrity))
		return 0
	if(istype(unit, /obj/item/stack))
		var/obj/item/stack/bundle = unit
		if(bundle.amount != 1)
			return 0
	for(var/sku in wanted)
		if(unit.type == workplace_supply_type(sku))
			return quote(sku, counts[unit.type] || 0, TRUE)
	return 0

/mob/living/simple_mob/humanoid/port_clerk/proc/find_stock(sku as text) as /obj/item
	var/product_type = workplace_supply_type(sku)
	for(var/obj/structure/port_display/rack in cases)
		if(rack.z != z || rack.clerk != src || QDELETED(rack))
			continue
		for(var/obj/item/unit in rack.goods)
			if(unit.type == product_type && unit.loc == rack && !QDELETED(unit))
				return unit
	return null

/mob/living/simple_mob/humanoid/port_clerk/proc/stockroom() as /obj/structure/port_display
	var/datum/expedition_site/site = SSexpedition.site_on_level(z)
	var/turf/location = site?.port_pad("warehouse")
	if(!location)
		return null
	var/obj/structure/port_display/rack = locate_in_list(location, /obj/structure/port_display)
	if(rack?.clerk == src && !QDELETED(rack))
		return rack
	return null

/mob/living/simple_mob/humanoid/port_clerk/proc/buyback(datum/act/op/A, token as text, price as num) as num
	var/mob/living/customer = A.actor
	var/obj/item/unit = customer.get_active_hand()
	var/obj/structure/port_display/rack = stockroom()
	var/datum/money_account/account = get_account(customer.GetIdCard()?.associated_account_number)
	if(!rack || !unit || unit.loc != customer || token != handle_text(handle_of(unit)) || !account || account.suspended || price <= 0 || price != offer_for(unit, stock_counts()) || till.money < price)
		to_chat(customer, span_warning("Sale unavailable. Check the quote, held item and counter funds."))
		return FALSE
	if(!customer.unEquip(unit, FALSE, rack) || unit.loc != rack)
		return FALSE
	if(!transfer_account_funds(till, account, price, "Purchase of [unit.name]", name))
		unit.forceMove(get_turf(customer))
		customer.put_in_hands(unit)
		return FALSE
	rel_add(rack, nameof(rack.goods), unit)
	for(var/sku in wanted)
		if(unit.type == workplace_supply_type(sku))
			SSexpedition.record_trade(sku, -1)
			break
	to_chat(customer, span_notice("Sold [unit.name] for [price] credits."))
	SStgui.update_uis(src)
	return TRUE

/mob/living/simple_mob/humanoid/port_clerk/proc/schedule_delivery() as null
	if(!pending && deliveries && stockroom())
		set_pending(TRUE)
		after(src, 5 MINUTES, PROC_REF(deliver))

/// A limited number of paid shipments. Destroying the warehouse cuts supply.
/mob/living/simple_mob/humanoid/port_clerk/proc/deliver() as null
	set_pending(FALSE)
	var/obj/structure/port_display/rack = stockroom()
	if(!rack || stat || !deliveries)
		return
	var/list/counts = stock_counts()
	var/received = 0
	for(var/sku in prices)
		var/product_type = workplace_supply_type(sku)
		if(counts[product_type])
			continue
		if(SSexpedition.source_freight(src, sku, rack))
			if(++received >= 4)
				break
			continue
		if(!till.debit(max(1, round(prices[sku] * SSexpedition.freight_factor(sku) * 0.7)), "Inbound freight", sku, name))
			continue
		var/obj/item/unit = new product_type(rack)
		rel_add(rack, nameof(rack.goods), unit)
		if(++received >= 4)
			break
	if(received)
		set_deliveries(deliveries - 1)
		say("Received [received] items. Stock is up to date.")
		log_world("Expedition exchange [z]: [received] products delivered, [deliveries] shipments left.")
	SStgui.update_uis(src)

/mob/living/simple_mob/humanoid/port_clerk/proc/service_menu() as /list /*returns: list(text = num)*/
	switch(service)
		if("fuel")
			return list("Fit fresh phoron tank" = 105)
		if("workshop")
			return list("Repair held equipment" = 18, "Charge held cell" = 25)
		if("power")
			return list("Charge held cell" = 18, "Repair held equipment" = 30)
		if("clinic")
			return list("Treat cuts and burns" = 35, "Critical care" = 165, "Resuscitate" = 420)
	return list()

/mob/living/simple_mob/humanoid/port_clerk/proc/fuel_port() as /obj/structure/fuel_port
	var/datum/expedition_site/site = SSexpedition.site_on_level(z)
	var/datum/shuttle/autodock/overmap/ship = site?.assigned_shuttle()
	if(!ship || ship.moving_status != SHUTTLE_IDLE || !site.landing_waypoint || ship.current_location() != site.landing_waypoint)
		return null
	var/obj/item/tank/fresh = find_stock("propellant")
	if(!fresh || !fresh.air_contents.get_by_flag(XGM_GAS_FUEL))
		return null
	var/obj/structure/fuel_port/lowest
	var/remaining = fresh.air_contents.get_by_flag(XGM_GAS_FUEL)
	for(var/obj/structure/fuel_port/port in ship.fuel_ports)
		if(!contents_count(port))
			return port
		var/obj/item/tank/tank = locate_in_list(port, /obj/item/tank)
		if(!istype(tank, /obj/item/tank/phoron))
			continue
		var/moles = tank.air_contents.get_by_flag(XGM_GAS_FUEL)
		if(moles < remaining - 0.01)
			lowest = port
			remaining = moles
	return lowest

/// One patient, item or docked fuel port per order. Bind the quote across PIN entry.
/mob/living/simple_mob/humanoid/port_clerk/proc/service_target(sku as text, mob/living/customer) as /atom/movable
	switch(sku)
		if("Fit fresh phoron tank")
			return fuel_port()
		if("Critical care", "Resuscitate")
			var/mob/living/carbon/human/patient = customer.pulling_target()
			if(istype(patient) && patient.stat != CONSCIOUS && patient.z == z && isturf(patient.loc) && customer.Adjacent(patient))
				return patient
			if(sku == "Critical care")
				return customer
			return null
		if("Treat cuts and burns")
			return customer
	return customer.get_active_hand()

/mob/living/simple_mob/humanoid/port_clerk/proc/service_problem(sku as text, mob/living/customer) as text
	var/obj/item/unit = customer.get_active_hand()
	switch(sku)
		if("Fit fresh phoron tank")
			if(!find_stock("propellant"))
				return "Out of phoron tanks."
			if(!fuel_port())
				return "Dock your shuttle with an empty port or a partly used phoron tank."
		if("Charge held cell")
			if(!istype(unit, /obj/item/cell))
				return "Hold a partly depleted cell."
			var/obj/item/cell/battery = unit
			if(battery.charge >= battery.maxcharge || battery.rigged)
				return "Cell full or unsafe."
		if("Repair held equipment")
			if(!unit || !unit.max_integrity || unit.get_integrity() >= unit.max_integrity || istype(unit, /obj/item/stack))
				return "Hold damaged equipment."
		if("Resuscitate")
			var/mob/living/patient = service_target(sku, customer)
			if(!patient || patient.stat != DEAD)
				return "Pull a deceased crewmate to this counter."
			return patient.can_return_from_death() || ""
		if("Critical care")
			var/mob/living/patient = service_target(sku, customer)
			if(patient.stat == DEAD)
				return "Resuscitation required."
			if(!length(patient.body?.afflictions))
				return "No injuries requiring critical care."
		if("Treat cuts and burns")
			if(!customer.injury_load(INJURY_CATEGORY_PHYSICAL) && !customer.injury_load(INJURY_CATEGORY_THERMAL))
				return "No physical or thermal injuries."
	return ""

/mob/living/simple_mob/humanoid/port_clerk/ui_watch_data(datum/tgui/ui)
	..()
	ui.watch_data(ui.user, list(MOB_KEY_HANDS, MOB_KEY_EQUIPMENT, MOB_KEY_LOC, MOB_KEY_CONDITIONS))

/mob/living/simple_mob/humanoid/port_clerk/ui_data(datum/act/eval/A)
	var/mob/living/customer = A.actor
	if(!istype(customer))
		return list()
	var/obj/item/held = customer.get_active_hand()
	var/datum/money_account/account = get_account(customer.GetIdCard()?.associated_account_number)
	var/list/products = list()
	var/list/services = list()
	var/list/counts = stock_counts()
	var/list/menu = service_menu()
	for(var/sku in prices)
		var/obj/item/prototype = workplace_supply_type(sku)
		var/count = counts[prototype] || 0
		products += list(list("sku" = sku, "name" = initial(prototype.name), "count" = count, "price" = quote(sku, count), "bid" = quote(sku, count, TRUE)))
	for(var/task in menu)
		var/atom/movable/target = service_target(task, customer)
		var/label = task
		if(isliving(target))
			label += " — [target.name]"
		else if(istype(target, /obj/structure/fuel_port))
			var/obj/structure/fuel_port/port = target
			var/obj/item/tank/tank = locate_in_list(port, /obj/item/tank)
			label += " — [port.parent_shuttle.name] ([tank ? round(tank.air_contents.get_by_flag(XGM_GAS_FUEL), 0.1) : 0] mol left)"
		services += list(list("sku" = task, "name" = label, "token" = target ? handle_text(handle_of(target)) : "none", "price" = menu[task], "reason" = service_problem(task, customer)))
	var/status = ""
	if(offline || stat)
		status = "Offline. Use a charged cell to restart."
	else if(!account || account.suspended)
		status = "A working bank-linked ID is required."
	var/obj/structure/port_display/store = stockroom()
	return list("merchant" = name, "specialty" = service, "status" = status, "balance" = account?.money || 0, "funds" = till.money,
		"products" = products, "held" = held?.name || "", "token" = held ? handle_text(handle_of(held)) : "none", "offer" = store ? offer_for(held, counts) : 0,
		"delivery" = !store ? "Warehouse unavailable" : pending ? "Delivery pending" : "[deliveries] shipments left", "services" = services)

/mob/living/simple_mob/humanoid/port_clerk/proc/purchase(datum/act/op/A, sku as text, price as num, token as text) as num
	var/mob/living/customer = A.actor
	var/obj/item/held = customer.get_active_hand()
	var/list/menu = service_menu()
	var/obj/structure/fuel_port/port
	var/obj/item/unit
	var/mob/living/patient
	if(menu[sku])
		if(price != menu[sku] || service_problem(sku, customer))
			return FALSE
		var/atom/movable/target = service_target(sku, customer)
		if(!target || handle_text(handle_of(target)) != token)
			to_chat(customer, span_warning("The service target changed. Review the new order."))
			return FALSE
		if(isliving(target))
			patient = target
		if(sku == "Fit fresh phoron tank")
			port = target
			unit = find_stock("propellant")
			if(!port || !unit)
				return FALSE
	else
		if(!prices[sku])
			return FALSE
		unit = find_stock(sku)
		var/list/counts = stock_counts()
		if(!unit || price != quote(sku, counts[unit.type]))
			to_chat(customer, span_warning("Stock or price changed. Please review the counter."))
			return FALSE
	var/obj/item/card/id/card = customer.GetIdCard()
	var/description = unit ? unit.name : sku
	if(!card || price <= 0 || !purchase_with_id_card(card, customer, name, "Port exchange", description, price, till, A.step_value("pin")))
		return FALSE
	var/success = TRUE
	if(unit)
		var/obj/structure/port_display/rack = unit.loc
		own_take_member(rack, nameof(rack.goods), unit)
		if(port)
			var/obj/item/tank/old = locate_in_list(port, /obj/item/tank)
			if(old)
				old.forceMove(get_turf(port))
			unit.forceMove(port)
			port.set_loaded(TRUE)
		else
			unit.forceMove(get_turf(customer))
			customer.put_in_hands(unit)
		SSexpedition.record_trade(sku, 1)
		schedule_delivery()
	else
		switch(sku)
			if("Charge held cell")
				var/obj/item/cell/battery = held
				success = battery.give(battery.maxcharge) > 0
			if("Repair held equipment")
				var/before = held.get_integrity()
				held.repair_damage(held.max_integrity)
				success = held.get_integrity() > before
			if("Treat cuts and burns")
				var/healed = customer.mend(TREAT_TISSUE_REPAIR, 20) + customer.mend(TREAT_BURN_CARE, 20)
				success = healed > 0
			if("Critical care")
				var/static/list/treatments = list(TREAT_HEMOSTATIC, TREAT_OXYGENATION, TREAT_ANTITOXIN, TREAT_TISSUE_REPAIR, TREAT_BURN_CARE, TREAT_BONE_REPAIR, TREAT_SURGICAL_REPAIR, TREAT_CARDIAC, TREAT_RESPIRATORY, TREAT_HEPATORENAL)
				var/total = 0
				for(var/treatment in treatments)
					total += patient.mend(treatment, 35)
				success = total > 0
			if("Resuscitate")
				success = patient.return_from_death("expedition trauma clinic", src, REVIVE_UNCONSCIOUS) == TRUE
	if(!success)
		transfer_account_funds(till, get_account(card.associated_account_number), price, "Reversal: [sku]", name)
		to_chat(customer, span_warning("Service unsuccessful. Payment reversed."))
		return FALSE
	to_chat(customer, span_notice("Purchased [description] for [price] credits."))
	SStgui.update_uis(src)
	return TRUE

/datum/expedition_site/proc/port_pad(key as text) as /turf
	var/list/pad /*: list(num) */ = station_spec?.workplace_anchors?[key]
	if(length(pad) == 2)
		return station_materialization.world_turf(pad[1], pad[2])
	return null

/// The shared public terminal can belong to a restricted department (e.g. a
/// dispensary). Classify the visitor by position before applying department rules.
/datum/expedition_site/proc/in_terminal(atom/visitor) as num
	var/turf/gate = port_pad("bulkhead")
	var/turf/pier = port_pad("outer")
	if(!gate || !pier || visitor.z != gate.z)
		return FALSE
	var/turf/lounge = port_pad("lounge")
	if(lounge)
		var/list/point = station_spec.workplace_anchors["bulkhead"]
		var/lx = point[1] + visitor.x - gate.x
		var/ly = point[2] + visitor.y - gate.y
		var/list/tile = station_spec.workplace_cells["[lx],[ly]"]
		if(tile?[3] == "Visitor lounge" || tile?[3] == "Guest cabin")
			return TRUE
	if(gate.x == pier.x)
		return abs(visitor.x - gate.x) <= 6 && (visitor.y - gate.y) * (visitor.y - pier.y) <= 0
	return abs(visitor.y - gate.y) <= 6 && (visitor.x - gate.x) * (visitor.x - pier.x) <= 0

/datum/generated_station_defense_runtime/proc/open_terminal(list/state) as null
	var/datum/expedition_site/port = site()
	var/list/history = port.station_spec.workplace_history
	var/service = text_or_null(history["service"])
	var/list/stock
	var/list/demand
	var/title = "Power technician"
	switch(service)
		if("fuel")
			title = "Propellant dealer"
			stock = list("propellant" = 85, "weldpack" = 55, "industrial_welder" = 110, "jetpack" = 280, "oxygen" = 32, "gasmask" = 36, "survival" = 28, "extinguisher" = 26, "gas_meter" = 38, "magboots" = 175, "welding" = 27, "helmet" = 22, "mechanical" = 64, "gps" = 55, "wrench" = 15, "pry" = 12, "steel" = 8, "platinum" = 98, "laser" = 320, "longhaul" = 195, "helmboard" = 240, "ore_titanium" = 43, "ore_plastitanium" = 110, "ore_phoron" = 70, "supercell" = 155, "rescue" = 185)
			demand = list("steel", "wrench", "pry", "platinum", "ore_titanium", "ore_phoron", "helmet", "welding")
		if("inn")
			title = "Innkeeper — cabins free beyond the counter"
			stock = list("waffles" = 9, "omelette" = 12, "slippers" = 10, "pillow" = 12, "blanket" = 16, "towel" = 8, "soap" = 6, "cup" = 4, "pie" = 10, "sandwich" = 8, "soup" = 12, "cookie" = 5, "chocolatebar" = 6, "donut" = 5, "tray" = 14, "steak" = 20, "muffin" = 5)
			demand = list("tray", "cup", "steak", "blanket", "pillow")
		if("foundry")
			title = "Materials broker"
			stock = list("plasteel" = 32, "durasteel" = 125, "crystal" = 285, "copper" = 14, "graphite" = 20, "lead" = 18, "glass_reinforced" = 19, "titanium_glass" = 65, "ore_plastitanium" = 108, "ore_titanium" = 38, "ore_osmium" = 130, "ore_gold" = 48, "ore_silver" = 30, "ore_phoron" = 80, "platinum" = 105, "diamond" = 145, "steel" = 9, "material" = 120, "pickaxe" = 45)
			demand = list("steel", "plasteel", "ore_gold", "ore_silver", "ore_osmium", "ore_titanium", "ore_phoron", "platinum", "diamond", "copper")
		if("workshop")
			title = "Machine shop foreman"
			stock = list("parts_tool" = 90, "bluespace_tool" = 520, "bluespace_beaker" = 210, "laser_part" = 48, "capacitor" = 32, "scanner_part" = 40, "manipulator" = 38, "crystal" = 320, "glass_reinforced" = 20, "plasteel" = 36, "mechanical" = 68, "electrical" = 70, "industrial_welder" = 108, "hypercell" = 380, "helmboard" = 245, "steel" = 12, "wrench" = 15, "driver" = 15)
			demand = list("steel", "capacitor", "scanner_part", "laser_part", "manipulator", "plasteel", "crystal", "wrench", "driver")
		if("canteen")
			title = "Galley cook"
			stock = list("cheeseburger" = 12, "fries" = 6, "cup" = 5, "steak" = 22, "pie" = 14, "soup" = 11, "sandwich" = 8, "donut" = 6, "cookie" = 4, "chips" = 5, "candy" = 3, "chocolatebar" = 7, "cracker" = 3, "muffin" = 6, "popcorn" = 7, "lunchbox" = 32, "hydro" = 45, "rolling_pin" = 20, "spoon" = 6, "tray" = 16)
			demand = list("rolling_pin", "spoon", "tray")
		if("armory")
			title = "Frontier quartermaster"
			stock = list("vest" = 135, "taser" = 160, "combathelmet" = 85, "laser" = 310, "ion" = 410, "xray" = 650, "lasercannon" = 540, "riotshield" = 130, "baton" = 85, "cuffs" = 25, "sec_hud" = 110, "flashkit" = 75, "stuns" = 160, "cell" = 55, "supercell" = 145, "gasmask" = 38, "magboots" = 170, "radio" = 25, "rescue" = 195, "gauze" = 15, "survival" = 30, "ore_titanium" = 42)
			demand = list("vest", "combathelmet", "riotshield", "cuffs", "ore_titanium")
		if("clinic")
			title = "Field pharmacist"
			stock = list("burnkit" = 50, "clotting" = 80, "diagnostic" = 95, "defib" = 350, "rescue" = 185, "bonekit" = 120, "oxygenkit" = 85, "toxkit" = 95, "antitoxin" = 40, "bicaridine" = 50, "gauze" = 14, "ointment" = 15, "analyzer" = 60, "scalpel" = 24, "hemostat" = 28, "cautery" = 30, "retractor" = 26, "bonesetter" = 60, "surgicaldrill" = 110, "circular_saw" = 120, "dexplus" = 105, "peridaxon" = 295, "rezadone" = 360, "alkysine" = 210, "hyronalin" = 140, "cryoxadone" = 180)
			demand = list("scalpel", "hemostat", "cautery", "retractor", "bonesetter", "surgicaldrill", "circular_saw")
		else
			stock = list("supercell" = 150, "insulated" = 100, "electrical" = 65, "hypercell" = 390, "cell" = 55, "tester" = 40, "scanner" = 55, "meson" = 90, "material" = 120, "platinum" = 115, "diamond" = 145, "maglight" = 26, "cutters" = 17, "driver" = 15, "wrench" = 14, "steel" = 10, "radio" = 25, "lantern" = 22, "slimelight" = 45, "ore_silver" = 29, "ore_gold" = 52, "ore_titanium" = 37, "ore_plastitanium" = 104, "ore_osmium" = 138, "ore_uranium" = 65, "ore_phoron" = 85)
			demand = list("steel", "platinum", "diamond", "ore_silver", "ore_gold", "ore_osmium", "ore_uranium", "driver", "cutters", "wrench", "insulated")
	var/mob/living/simple_mob/humanoid/port_clerk/vendor
	if(history["situation"] != "abandoned")
		rustg_time_reset("port-npc")
		vendor = new(port.port_pad("register"))
		var/spawn_us = rustg_time_microseconds("port-npc")
		if(spawn_us >= 10000)
			log_world("Expedition: merchant construction [spawn_us] us")
		rel_set(src, nameof(merchant), vendor)
		vendor.name = title
		vendor.set_service(service)
		vendor.set_prices(stock)
		vendor.set_wanted(demand)
		var/datum/money_account/merchant_account = new
		merchant_account.set_owner_name("[title] [port.z_level]")
		merchant_account.set_money(650)
		rel_set(vendor, nameof(vendor.till), merchant_account)
		vendor.set_faction(GENERATED_STATION_DEFENDER_FACTION)
		vendor.set_offline(history["situation"] == "outage")
		vendor.ai_brain?.set_attack_on_sight(FALSE)
		vendor.ai_brain?.go_sleep()
		vendor.set_dir(get_dir(vendor, port.port_pad("customer")))
	state["catalog"] = stock

/datum/generated_station_defense_runtime/proc/connect_displays(list/state) as null
	var/datum/expedition_site/port = site()
	var/list/history = port.station_spec.workplace_history
	var/service = text_or_null(history["service"])
	var/list/stock = state["catalog"]
	var/mob/living/simple_mob/humanoid/port_clerk/vendor = merchant
	var/list/obj/structure/port_display/racks = list()
	for(var/pad in list("display1", "display2", "display3", "warehouse"))
		var/turf/at = port.port_pad(pad)
		var/obj/structure/port_display/display = locate_in_list(at, /obj/structure/port_display)
		if(!display)
			log_world("Expedition: missing [pad] on z[port.z_level]")
			continue
		if(pad == "warehouse")
			display.name = "bonded stockroom cabinet"
		racks += display
		if(vendor)
			rel_add(vendor, nameof(vendor.cases), display)
			rel_set(display, nameof(display.clerk), vendor)
	if(length(racks))
		state["racks"] = racks
		state["stock"] = stock
		log_world("Expedition exchange [port.z_level]: [service], [length(stock)] product lines, [length(racks)] cabinets, [history["situation"]].")
	var/turf/threshold = port.port_pad("bulkhead")
	new /obj/effect/expedition_checkpoint(threshold)
	floor_decal_paint(threshold, /obj/effect/floor_decal/industrial/warning, SOUTH, "#ee7942")
	if(history["situation"] == "abandoned")
		return
	var/turf/post = port.port_pad("guard")
	department_coords["docking-1"] = list(post.x, post.y, post.z)
	var/datum/generated_station_squad/watch = director().create_squad("docking-1")
	if(watch)
		squads_by_department["docking-1"] = watch.id
		state["watch"] = watch.id

/obj/effect/expedition_checkpoint
	name = "staff checkpoint"
	anchored = TRUE
	invisibility = INVISIBILITY_ABSTRACT

/obj/effect/expedition_checkpoint/Crossed(atom/movable/arrived)
	..()
	if(!isliving(arrived))
		return
	var/mob/living/visitor = arrived
	if(!visitor.client || visitor.stat)
		return
	var/datum/expedition_site/port = SSexpedition.site_on_level(z)
	if(!port || port.station_spec.workplace_history["situation"] == "abandoned")
		return
	var/turf/public_side = port.port_pad("entry")
	if(!public_side)
		return
	to_chat(visitor, span_warning("Checkpoint: staff only past the stripe. Return to the terminal within five seconds."))
	after(src, 5 SECONDS, PROC_REF(check_passage), with = list(visitor))

/obj/effect/expedition_checkpoint/proc/check_passage(mob/living/visitor) as null
	var/datum/expedition_site/port = SSexpedition.site_on_level(z)
	if(!port?.station_defense || !visitor || visitor.z != z || visitor.stat)
		return
	if(port.in_terminal(visitor))
		return
	for(var/datum/generated_station_defender_agent/guard in port.station_defense.agents)
		if(guard.department_id == "docking-1" && guard.is_active() && can_see(guard.defender(), visitor, 7))
			port.station_defense.notify_sensor_contact("docking-1", visitor, "checkpoint", 100)
			return
	port.station_defense.request_patrol("docking-1", get_turf(src))

// Evaluate one candidate movement on the owning station. Never include the
// location of an unseen target. Side preference separates the guard pair.
/proc/expedition_guard_rank(station as num, visible as num, flank as num, phase as num, vitality as num, candidate as num, distance as num, sideways as num, shield as num) as num
	if(!visible)
		return (candidate + phase + 2 * flank) % 4
	if(vitality >= 0.6 && (!flank || phase >= 2))
		return 100
	if(!candidate)
		return -100
	return 6 * sideways + 8 * shield - distance

/// One transaction per guard. Pick a move and advance the search once,
/// regardless of how many adjacent squares are occupied. Zero means engage.
/proc/expedition_guard_tick(station as num, datum/generated_station_defender_agent/crew, visible as num, health as num, count as num, a as num, ad as num, af as num, ac as num, b as num, bd as num, bf as num, bc as num, c as num, cd as num, cf as num, cc as num, d as num, dd as num, df as num, dc as num) as num
	var/phase = crew.search_step
	crew.search_step = phase + 1
	var/best = expedition_guard_rank(station, visible, crew.flanker, phase, health, a, ad, af, ac)
	if(best == 100)
		return 0
	var/choice = 1
	if(count > 1)
		var/second = expedition_guard_rank(station, visible, crew.flanker, phase, health, b, bd, bf, bc)
		if(second > best)
			choice = 2
			best = second
	if(count > 2)
		var/third = expedition_guard_rank(station, visible, crew.flanker, phase, health, c, cd, cf, cc)
		if(third > best)
			choice = 3
			best = third
	if(count > 3)
		var/fourth = expedition_guard_rank(station, visible, crew.flanker, phase, health, d, dd, df, dc)
		if(fourth > best)
			choice = 4
	return choice

/datum/generated_station_defense_runtime/proc/prepare_search(list/rows, list/moves) as null
	var/datum/generated_station_director/command = director()
	if(!command || !site())
		return
	var/station = site().deck_levels?[1] || site().z_level
	for(var/datum/generated_station_defender_agent/crew in agents)
		if(!crew.last_seen || crew.surrendered || crew.evacuating || !crew.is_active() || crew.defender().stat)
			continue
		var/datum/generated_station_order/order = command.orders?[command.squads?[crew.squad_id]?.active_order_id]
		if(order?.kind != GENERATED_STATION_ORDER_INTERCEPT)
			continue
		var/datum/generated_station_knowledge_report/report = command.reports?[order.report_id]
		var/mob/living/contact = report?.target
		var/mob/living/simple_mob/body = crew.defender()
		var/visible = isliving(contact) && !contact.stat && contact.z == body.z && can_see(body, contact, 7)
		if(visible)
			rel_set(crew, nameof(crew.last_seen), get_turf(contact))
		var/dir_to = get_dir(body, crew.last_seen)
		var/flank = turn(dir_to, crew.flanker ? 90 : -90)
		var/turf/center = visible ? get_turf(body) : crew.last_seen
		var/health = body.vitality()
		var/index = 0
		var/list/frame = list(station, crew, !!visible, health, 0)
		var/list/options = list()
		for(var/direction in GLOB.cardinal)
			index++
			var/turf/spot = get_step(center, direction)
			if(!spot || !expedition_is_walkable(spot) || istype(spot, /turf/space) || is_blocked_turf(spot))
				continue
			var/cover = 0
			if(visible)
				for(var/side in GLOB.cardinal)
					var/turf/barrier = get_step(spot, side)
					if(barrier?.density && (side & dir_to))
						cover++
			options += spot
			frame.Add(index, get_dist(spot, crew.last_seen), !!(direction & flank), cover)
		if(!length(options))
			options += crew.last_seen
		frame[5] = length(options)
		while(length(frame) < 21)
			frame.Add(0, 0, 0, 0)
		rows += list(frame)
		moves += list(list(crew, order.id, visible ? contact : null, length(rows), options))

/proc/expedition_apply_search(list/rows, list/moves, ticket = 0 as num) as num
	if(!length(rows))
		return 0
	var/list/scores
	if(world.params["rustydream-session"] == "1" || world.params["rustydream-stations"] == "1")
		var/handle = RUNTIME_API("station_batch")
		scores = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_guard_tick), ticket ? ticket : rows)
	for(var/list/move in moves)
		var/datum/generated_station_defender_agent/crew = move[1]
		if(QDELETED(crew) || !crew.is_active() || crew.surrendered || crew.evacuating || crew.runtime()?.director()?.squads?[crew.squad_id]?.active_order_id != move[2])
			continue
		var/mob/living/contact = move[3]
		var/start /*: num */ = move[4]
		var/list/options = move[5]
		var/choice = scores ? scores[start] : expedition_guard_tick(arglist(rows[start]))
		var/turf/goal = choice ? options[choice] : options[1]
		var/mob/living/simple_mob/body = crew.defender()
		if(!choice && contact && !QDELETED(contact) && !contact.stat && contact.z == body.z && can_see(body, contact, 7))
			body.ai_brain?.give_target(contact, TRUE)
		else
			body.ai_brain?.forget_everything()
			body.ai_brain?.give_destination(goal)
		body.ai_brain?.go_wake()
	return length(scores)

// The first argument routes every deck of a site to the same worker.
// Return one command per crew member. The VM applies the completed batch in
// the same stable order even when workers finish out of order.
#define PORT_EVACUATE 1
#define PORT_ORDER 2
#define PORT_MEAL 3
#define PORT_REST 4
#define PORT_PARTNER 5
#define PORT_HOME 6
#define PORT_INSPECTION 7
#define PORT_HOIST 8
#define PORT_LOUNGE 9
#define PORT_REPAIR 10
#define PORT_EAT 11
#define PORT_RECOVER 12

/proc/expedition_crew_decision(station as num, shift as num, index as num, hunger as num, fatigue as num, danger as num, ordered as num, friend as num, at_food as num, at_rest as num, role as num) as num
	if(danger)
		return PORT_EVACUATE
	if(ordered)
		return PORT_ORDER
	if(hunger >= 7)
		if(at_food)
			return PORT_EAT
		return PORT_MEAL
	if(fatigue >= 9)
		if(at_rest)
			return PORT_RECOVER
		return PORT_REST
	if((shift + index) % 4 == 0 && friend)
		return PORT_PARTNER
	if((shift + index) % 2)
		return role
	return PORT_HOME

/// All state transitions in a shift run together. Only calls into the shared
/// movement and speech systems remain in apply_shift.
/proc/expedition_crew_tick(station as num, datum/generated_station_defender_agent/crew, shift as num, index as num, danger as num, ordered as num, friend as num, at_food as num, at_rest as num, role as num, together as num) as num
	var/command = expedition_crew_decision(station, shift, index, crew.hunger, crew.fatigue, danger, ordered, friend, at_food, at_rest, role)
	crew.announce_evac = FALSE
	crew.announce_break = FALSE
	if(command == PORT_EVACUATE)
		if(!crew.evacuating)
			crew.announce_evac = TRUE
		crew.evacuating = TRUE
		return command
	crew.evacuating = FALSE
	if(command == PORT_ORDER)
		return command
	crew.hunger = crew.hunger + 1
	crew.fatigue = crew.fatigue + 1
	if(together)
		if(crew.trust == 0)
			crew.announce_break = TRUE
		crew.trust = min(5, crew.trust + 1)
	if(command == PORT_EAT)
		crew.hunger = 0
	if(command == PORT_RECOVER)
		crew.fatigue = 0
	return command

/datum/generated_station_defense_runtime/proc/prepare_shift(list/rows, list/roster) as null
	if(!length(agents) || COOLDOWN_RUNNING(src, next_shift) || !site())
		return
	COOLDOWN_START(src, next_shift, 30 SECONDS)
	shift++
	var/datum/expedition_site/port = site()
	var/turf/lounge = port.port_pad("lounge")
	var/turf/customer = port.port_pad("customer")
	var/index = 0
	for(var/datum/generated_station_defender_agent/crew in agents)
		index++
		if(!crew.is_active() || crew.surrendered || crew.defender().stat)
			continue
		var/mob/living/simple_mob/body = crew.defender()
		var/datum/generated_station_squad/unit = director()?.squads?[crew.squad_id]
		var/danger = gas_pressure_of(body.loc?.return_air()) < 35 || (casualties && director()?.alert_level == GENERATED_STATION_ALERT_RED && crew.department_id != "docking-1")
		var/role = PORT_HOME
		switch(crew.department_id)
			if("docking-1")
				role = PORT_INSPECTION
			if("logistics-1")
				role = PORT_HOIST
			if("medical-1")
				role = PORT_LOUNGE
			if("engineering-1")
				role = PORT_REPAIR
		var/ready = customer ? (merchant && !merchant.stat && !merchant.offline && body.Adjacent(customer)) : body.Adjacent(crew.home())
		rows += list(list(port.deck_levels?[1] || port.z_level, crew, shift, index, !!danger, !!unit?.active_order_id, !!crew.partner?.is_active(), !!ready, !!body.Adjacent(lounge || crew.home()), role, !!(crew.partner?.is_active() && body.Adjacent(crew.partner.defender()))))
		roster += crew

/proc/expedition_apply_shifts(list/rows, list/roster, ticket = 0 as num) as num
	if(!length(rows))
		return 0
	var/list/actions
	if(world.params["rustydream-session"] == "1" || world.params["rustydream-stations"] == "1")
		var/handle = RUNTIME_API("station_batch")
		actions = RUSTG_CALL(handle)(GLOBAL_PROC_REF(expedition_crew_tick), ticket ? ticket : rows)
	for(var/i in 1 to length(rows))
		var/datum/generated_station_defender_agent/crew = roster[i]
		if(!QDELETED(crew) && crew.is_active() && !crew.surrendered && !crew.defender().stat && crew.runtime()?.site())
			var/command = actions ? actions[i] : expedition_crew_tick(arglist(rows[i]))
			crew.apply_shift(command)
	return length(actions)

/datum/generated_station_defender_agent/proc/apply_shift(command as num) as null
	var/mob/living/simple_mob/body = defender()
	var/datum/expedition_site/port = runtime().site()
	if(command == PORT_EVACUATE)
		if(announce_evac)
			body.say("Fall back to the ladder!")
			body.ai_brain?.forget_everything()
		var/turf/safe = port.port_pad("ladder") || port.port_pad("lounge") || port.landing()
		if(body.ai_brain?.destination() != safe)
			body.ai_brain?.give_destination(safe)
		body.ai_brain?.go_wake()
		return
	if(command == PORT_ORDER)
		return
	// Off the combat order, a medic can still find a wounded coworker.
	if(department_id == "medical-1" && locate_in_list(body, /obj/item/stack/medical))
		var/datum/generated_station_defense_runtime/duty = runtime()
		for(var/datum/generated_station_defender_agent/patient in duty.agents)
			if(patient == src || !patient.is_active() || patient.surrendered)
				continue
			var/mob/living/simple_mob/wounded = patient.defender()
			if(wounded.z != body.z || wounded.stat == DEAD || !(wounded.injury_load(INJURY_CATEGORY_PHYSICAL) || wounded.injury_load(INJURY_CATEGORY_THERMAL)) || !can_see(body, wounded, 7))
				continue
			if(!body.Adjacent(wounded))
				body.ai_brain?.give_destination(get_turf(wounded))
				body.ai_brain?.go_wake()
			after(duty, 8 SECONDS, TYPE_PROC_REF(/datum/generated_station_defense_runtime, heal_and_redeploy), key = "redeploy:[REF(patient)]", with = list(patient, src))
			return
	if(announce_break && partner?.is_active())
		body.say("I'll cover your break, [partner.defender()].")
	var/turf/destination = home()
	switch(command)
		if(PORT_MEAL, PORT_EAT)
			destination = port.port_pad("customer") || destination
			if(command == PORT_EAT && port.port_pad("customer"))
				body.say("One shift ration, please.")
		if(PORT_REST, PORT_RECOVER, PORT_LOUNGE)
			destination = port.port_pad("lounge") || destination
		if(PORT_PARTNER)
			destination = get_turf(partner?.defender()) || destination
		if(PORT_INSPECTION)
			destination = port.port_pad("bulkhead")
		if(PORT_HOIST)
			destination = port.port_pad("freight")
		if(PORT_REPAIR)
			destination = port.port_pad("worker")
	if(destination && get_turf(body) != destination)
		if(body.ai_brain?.destination() != destination)
			body.ai_brain?.give_destination(destination)
		body.ai_brain?.go_wake()
	else
		body.ai_brain?.go_sleep()

#undef PORT_EVACUATE
#undef PORT_ORDER
#undef PORT_MEAL
#undef PORT_REST
#undef PORT_PARTNER
#undef PORT_HOME
#undef PORT_INSPECTION
#undef PORT_HOIST
#undef PORT_LOUNGE
#undef PORT_REPAIR
#undef PORT_EAT
#undef PORT_RECOVER
