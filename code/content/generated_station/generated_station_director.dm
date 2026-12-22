/datum/generated_station_knowledge_report
	var/id as text|null
	var/subject_id as text|null
	var/category as text|null
	var/details as text|null
	var/source_department_id as text|null
	var/confidence = 0 as num
	var/created_at = 0 as num
	var/expires_at = 0 as num
	/// Relation view: the atom (or turf) this report is about.
	var/atom/target

CAPABILITIES(/datum/generated_station_knowledge_report)
	ref_one(nameof(target), /atom)

/datum/generated_station_knowledge_report/proc/is_expired(at_time = TIME_NOW(CLOCK_WORLD) as num) as num
	return expires_at > 0 && at_time >= expires_at

/datum/generated_station_squad
	var/id as text|null
	var/department_id as text|null
	var/list/member_ids //: list(num|text)
	var/active_order_id as text|null

/datum/generated_station_squad/New()
	..()
	member_ids = list()

/datum/generated_station_squad/proc/add_member(member_id as num|text) as num
	if(!member_id || (member_id in member_ids) || length(member_ids) >= GENERATED_STATION_MAX_SQUAD_MEMBERS)
		return FALSE
	LAZYADD(member_ids, member_id)
	return TRUE

/datum/generated_station_order
	var/id as text|null
	var/squad_id as text|null
	var/report_id as text|null
	var/kind as text|null
	var/global_coordination = FALSE as num
	var/state = GENERATED_STATION_ORDER_PENDING as num
	var/created_at = 0 as num

/// Event-driven strategic state for one station. Producers submit observations
/// and capability changes directly; this layer never discovers state by polling mobs.
/// Report, squad and order numbers of a generated station: each director counts its own (keyed by the director's handle).
SERIAL_DEF(station_report, 1, FALSE)
SERIAL_DEF(station_squad, 1, FALSE)
SERIAL_DEF(station_order, 1, FALSE)

/datum/generated_station_director
	var/tmp/datum/generated_station_simulation/simulation
	var/alert_level = GENERATED_STATION_ALERT_GREEN as num
	var/list/local_alert_levels //: list(text = num)
	var/list/department_connected //: list(text = num)
	var/list/reports //: list(text = /datum/generated_station_knowledge_report)
	/// report id -> TRUE for reports every connected department knows (the reports themselves live in `reports`).
	var/list/global_knowledge //: list(text = num)
	var/list/local_knowledge //: list(text = list(text = /datum/generated_station_knowledge_report))
	var/list/squads //: list(text = /datum/generated_station_squad)
	var/list/orders //: list(text = /datum/generated_station_order)
	var/list/dirty_departments //: list(text = num)
	var/strategic_dirty = TRUE as num
	var/strategic_online = FALSE as num
	var/tmp/datum/generated_station_defense_runtime/defense_runtime

CAPABILITIES(/datum/generated_station_director)
	ref_one(nameof(simulation), /datum/generated_station_simulation)
	owns_many(nameof(orders))
	owns_many(nameof(reports))
	owns_many(nameof(squads))
	ref_many(nameof(registered_defenders))

/datum/generated_station_director/New(datum/generated_station_simulation/new_simulation)
	..()
	rel_set(src, nameof(simulation), new_simulation)
	local_alert_levels = list()
	department_connected = list()
	rel_take_all(src, nameof(reports))
	local_knowledge = list()
	rel_take_all(src, nameof(squads))
	rel_take_all(src, nameof(orders))
	dirty_departments = list()
	for(var/department_id in simulation()?.departments)
		department_connected[department_id] = TRUE
		local_alert_levels[department_id] = GENERATED_STATION_ALERT_GREEN
		local_knowledge[department_id] = list()
	process_dirty()

/datum/generated_station_director/proc/mark_dirty(department_id as text) as null
	strategic_dirty = TRUE
	if(department_id)
		dirty_departments[department_id] = TRUE

/datum/generated_station_director/proc/on_capabilities_changed() as null
	mark_dirty()
	process_dirty()

/datum/generated_station_director/proc/set_department_connected(department_id as text, connected as num) as num
	if(!(department_id in department_connected))
		return FALSE
	connected = !!connected
	if(department_connected[department_id] == connected)
		return TRUE
	department_connected[department_id] = connected
	tracked_changed(src, nameof(department_connected))
	mark_dirty(department_id)
	process_dirty()
	return TRUE

/datum/generated_station_director/proc/compute_strategic_online() as num
	if(!simulation())
		return FALSE
	return simulation().department_state("ai-1") != GENERATED_DEPARTMENT_OFFLINE && simulation().capability_available("data") && simulation().capability_available("coordination")

/datum/generated_station_director/proc/process_dirty() as null
	if(!strategic_dirty)
		return
	strategic_online = compute_strategic_online()
	if(strategic_online)
		for(var/department_id in dirty_departments)
			if(!department_connected[department_id])
				continue
			var/list/knowledge = local_knowledge[department_id]
			for(var/report_id in knowledge)
				var/datum/generated_station_knowledge_report/report = reports?[report_id]
				if(report && !report.is_expired())
					propagate_report(report)
	dirty_departments.Cut()
	strategic_dirty = FALSE

/datum/generated_station_director/proc/submit_report(source_department_id as text, subject_id as text, category as text, details as text, confidence = 50 as num, lifetime = 5 MINUTES as num) as /datum/generated_station_knowledge_report
	if(!(source_department_id in local_knowledge) || !subject_id || !category)
		return null
	var/list/source_knowledge = local_knowledge[source_department_id]
	for(var/existing_report_id in source_knowledge)
		var/datum/generated_station_knowledge_report/existing_report = reports?[existing_report_id]
		if(existing_report && !existing_report.is_expired() && existing_report.subject_id == subject_id && existing_report.category == category)
			return existing_report
	var/datum/generated_station_knowledge_report/report = new
	report.id = "report-[next_serial_keyed(station_report, handle_of(src))]"
	report.subject_id = subject_id
	report.category = category
	report.details = details
	report.source_department_id = source_department_id
	report.confidence = clamp(confidence, 0, 100)
	STAMP(report, created_at, CLOCK_WORLD)
	report.expires_at = lifetime > 0 ? world.time + lifetime : 0
	rel_add(src, nameof(reports), report, report.id)
	source_knowledge[report.id] = report
	process_dirty()
	if(strategic_online && department_connected[source_department_id])
		propagate_report(report)
	if(report.expires_at)
		after(src, lifetime, PROC_REF(expire_report), with = list(report.id, report.expires_at))
	return report

/datum/generated_station_director/proc/propagate_report(datum/generated_station_knowledge_report/report) as num
	if(!strategic_online || !report || report.is_expired() || !department_connected[report.source_department_id])
		return FALSE
	LAZYSET(global_knowledge, report.id, TRUE)
	for(var/department_id in local_knowledge)
		if(department_connected[department_id])
			var/list/knowledge = local_knowledge[department_id]
			knowledge[report.id] = report
	return TRUE

/datum/generated_station_director/proc/expire_report(report_id as text, expected_expiry as num) as null
	// The director may already be torn down when a stale timer fires.
	if(QDELETED(src) || !reports)
		return
	var/datum/generated_station_knowledge_report/report = reports?[report_id]
	if(!report || report.expires_at != expected_expiry || !report.is_expired())
		return
	LAZYREMOVE(global_knowledge, report_id)
	for(var/department_id in local_knowledge)
		var/list/knowledge = local_knowledge[department_id]
		knowledge?.Remove(report_id)
	own_take_member(src, nameof(reports), report_id)
	spent(report)

/datum/generated_station_director/proc/department_knows(department_id as text, report_id as text) as num
	var/list/knowledge = local_knowledge[department_id]
	var/datum/generated_station_knowledge_report/report = knowledge?[report_id]
	return report && !report.is_expired()

/datum/generated_station_director/proc/globally_knows(report_id as text) as num
	if(!global_knowledge?[report_id])
		return FALSE
	var/datum/generated_station_knowledge_report/report = reports?[report_id]
	return report && !report.is_expired()

/datum/generated_station_director/proc/set_alert(new_level as num, source_department_id) as num
	new_level = clamp(new_level, GENERATED_STATION_ALERT_GREEN, GENERATED_STATION_ALERT_DELTA)
	if(source_department_id in local_alert_levels)
		local_alert_levels[source_department_id] = new_level
	process_dirty()
	if(strategic_online && department_connected[source_department_id])
		alert_level = new_level
		for(var/department_id in local_alert_levels)
			if(department_connected[department_id])
				local_alert_levels[department_id] = new_level
		return TRUE
	return FALSE

/datum/generated_station_director/proc/create_squad(department_id as text) as /datum/generated_station_squad
	if(!(department_id in local_knowledge) || length(squads) >= GENERATED_STATION_MAX_SQUADS)
		return null
	var/datum/generated_station_squad/squad = new
	squad.id = "squad-[next_serial_keyed(station_squad, handle_of(src))]"
	squad.department_id = department_id
	rel_add(src, nameof(squads), squad, squad.id)
	return squad

/datum/generated_station_director/proc/issue_order(squad_id as text, report_id as text, kind as text, global_coordination = FALSE as num) as /datum/generated_station_order
	var/datum/generated_station_squad/squad = squads?[squad_id]
	if(!squad || !kind || squad.active_order_id || length(orders) >= GENERATED_STATION_MAX_ORDERS)
		return null
	if(global_coordination)
		process_dirty()
		if(!strategic_online || !department_connected[squad.department_id] || !globally_knows(report_id))
			return null
	else if(!department_knows(squad.department_id, report_id))
		return null
	var/datum/generated_station_order/order = new
	order.id = "order-[next_serial_keyed(station_order, handle_of(src))]"
	order.squad_id = squad.id
	order.report_id = report_id
	order.kind = kind
	order.global_coordination = global_coordination
	STAMP(order, created_at, CLOCK_WORLD)
	order.state = GENERATED_STATION_ORDER_ACTIVE
	rel_add(src, nameof(orders), order, order.id)
	squad.active_order_id = order.id
	defense_runtime()?.apply_order(order)
	return order

/datum/generated_station_director/proc/complete_order(order_id as text) as num
	var/datum/generated_station_order/order = orders?[order_id]
	if(!order || order.state != GENERATED_STATION_ORDER_ACTIVE)
		return FALSE
	order.state = GENERATED_STATION_ORDER_COMPLETE
	var/datum/generated_station_squad/squad = squads?[order.squad_id]
	if(squad?.active_order_id == order.id)
		squad.active_order_id = null
	own_take_member(src, nameof(orders), order.id)
	spent(order)
	return TRUE

/// Accessor for the simulation var.
/datum/generated_station_director/proc/simulation() as /datum/generated_station_simulation
	return simulation

/// Accessor for the defense_runtime var.
/datum/generated_station_director/proc/defense_runtime() as /datum/generated_station_defense_runtime
	return defense_runtime
