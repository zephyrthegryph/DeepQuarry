/// Runtime state for one department instance. Stockpiles are finite quantities
/// consumed transactionally by concrete work such as healing and repairs.
/datum/generated_station_department_runtime
	var/tmp/datum/generated_station_department_instance/department
	var/state = GENERATED_DEPARTMENT_OFFLINE as num
	var/integrity = 100 as num
	var/list/stockpiles //: list(text = num)
	var/list/minimum_stockpiles //: list(text = num)

CAPABILITIES(/datum/generated_station_department_runtime)
	ref_one(nameof(department), /datum/generated_station_department_instance)

/datum/generated_station_department_runtime/New(datum/generated_station_department_instance/new_department)
	..()
	rel_set(src, nameof(department), new_department)
	stockpiles = list()
	minimum_stockpiles = list()

/datum/generated_station_department_runtime/proc/has_resources() as num
	for(var/resource_id in minimum_stockpiles)
		if((stockpiles[resource_id] || 0) < minimum_stockpiles[resource_id])
			return FALSE
	return TRUE

/// The runtime simulation of generated station `station_id` (REGISTRY_GENERATED_STATION_RUNTIMES, keyed by id).
/proc/generated_station_runtime(station_id as text) as /datum
	var/list/filed = REGISTRY_KEYED(REGISTRY_GENERATED_STATION_RUNTIMES, station_id)
	return length(filed) ? filed[length(filed)] : null

REGISTRY_MEMBERSHIP(/datum/generated_station_simulation, REGISTRY_GENERATED_STATION_RUNTIMES)

/datum/generated_station_simulation/registry_key(registry_id as text)
	return registry_id == REGISTRY_GENERATED_STATION_RUNTIMES ? spec()?.id : null

/// Authoritative dependency simulation for one generated station.
/datum/generated_station_simulation
	var/tmp/datum/generated_station_spec/spec
	var/list/departments //: list(text = /datum/generated_station_department_runtime)
	var/list/capabilities //: list(text = num)
	var/list/power_areas //: list(/area/generated_station)
	var/dirty = TRUE as num
	var/revision = 0 as num

CAPABILITIES(/datum/generated_station_simulation)
	owns_many(nameof(departments))
	ref_one(nameof(spec), /datum/generated_station_spec)

/datum/generated_station_simulation/New(datum/generated_station_spec/new_spec)
	..()
	rel_set(src, nameof(spec), new_spec)
	rel_take_all(src, nameof(departments))
	capabilities = list()
	power_areas = list()
	for(var/datum/generated_station_department_instance/department in spec()?.departments)
		rel_add(src, nameof(departments), new /datum/generated_station_department_runtime(department), department.id)
	configure_default_resources()
	// Joins the runtime registry (filed by station id) now that the spec is set; the destroy
	// transaction leaves it in phase 2.
	join_registries()

/datum/generated_station_simulation/proc/configure_default_resources() as null
	for(var/id in departments)
		var/datum/generated_station_department_runtime/runtime = departments?[id]
		switch(runtime.department().definition().id)
			if("engineering")
				runtime.stockpiles["fuel"] = 100
				runtime.minimum_stockpiles["fuel"] = 1
			if("logistics")
				runtime.stockpiles["supplies"] = 100
				runtime.minimum_stockpiles["supplies"] = 1
			if("medical")
				runtime.stockpiles["medicine"] = 50
				runtime.minimum_stockpiles["medicine"] = 1

/datum/generated_station_simulation/proc/invalidate() as null
	dirty = TRUE
	revision++
	recompute()
	for(var/area/generated_station/A in power_areas)
		if(!QDELETED(A))
			A.power_change()

/datum/generated_station_simulation/proc/set_integrity(department_id as text, value as num) as num
	var/datum/generated_station_department_runtime/runtime = departments?[department_id]
	if(!runtime)
		return FALSE
	runtime.integrity = clamp(value, 0, 100)
	invalidate()
	return TRUE

/datum/generated_station_simulation/proc/set_stockpile(department_id as text, resource_id as text, amount as num) as num
	var/datum/generated_station_department_runtime/runtime = departments?[department_id]
	if(!runtime || !resource_id)
		return FALSE
	runtime.stockpiles[resource_id] = max(0, amount)
	invalidate()
	return TRUE

/datum/generated_station_simulation/proc/add_stockpile(department_id as text, resource_id as text, amount as num) as num
	var/datum/generated_station_department_runtime/runtime = departments?[department_id]
	if(!runtime || !resource_id)
		return FALSE
	return set_stockpile(department_id, resource_id, (runtime.stockpiles[resource_id] || 0) + amount)

/datum/generated_station_simulation/proc/consume_stockpile(department_id as text, resource_id as text, amount as num) as num
	var/datum/generated_station_department_runtime/runtime = departments?[department_id]
	if(!runtime || amount < 0 || (runtime.stockpiles[resource_id] || 0) < amount)
		return FALSE
	runtime.stockpiles[resource_id] -= amount
	invalidate()
	return TRUE

/datum/generated_station_simulation/proc/recompute() as null
	if(!dirty)
		return
	var/list/candidates = list()
	for(var/id in departments)
		var/datum/generated_station_department_runtime/runtime = departments?[id]
		if(runtime.integrity > 0 && runtime.has_resources())
			candidates[id] = TRUE
	var/changed = TRUE
	while(changed)
		changed = FALSE
		var/list/available = aggregate_capabilities(candidates)
		for(var/id in candidates.Copy())
			var/datum/generated_station_department_runtime/runtime = departments?[id]
			for(var/datum/generated_station_capability_requirement/requirement in runtime.department().definition().requirements)
				if(requirement.optional)
					continue
				if((available[requirement.capability_id] || 0) < requirement.amount)
					candidates -= id
					changed = TRUE
					break
	capabilities = aggregate_capabilities(candidates)
	for(var/id in departments)
		var/datum/generated_station_department_runtime/runtime = departments?[id]
		if(!candidates[id])
			runtime.state = GENERATED_DEPARTMENT_OFFLINE
		else if(runtime.integrity < 50)
			runtime.state = GENERATED_DEPARTMENT_DEGRADED
		else
			runtime.state = GENERATED_DEPARTMENT_OPERATIONAL
	dirty = FALSE

/datum/generated_station_simulation/proc/aggregate_capabilities(list/candidates) as /list /*returns: list(text = num)*/
	var/list/available = list()
	for(var/id in candidates)
		var/datum/generated_station_department_runtime/runtime = departments?[id]
		var/output_scale = runtime.integrity < 50 ? 0.5 : 1
		for(var/datum/generated_station_capability_provision/provision in runtime.department().definition().provisions)
			available[provision.capability_id] = (available[provision.capability_id] || 0) + provision.amount * output_scale
	return available

/datum/generated_station_simulation/proc/department_state(department_id as text) as num
	recompute()
	var/datum/generated_station_department_runtime/runtime = departments?[department_id]
	return runtime?.state || GENERATED_DEPARTMENT_OFFLINE

/datum/generated_station_simulation/proc/capability_available(capability_id as text, amount = 1 as num) as num
	var/datum/generated_station_utility_topology/utilities = generated_station_utility_topology(spec()?.id)
	if(capability_id == "power")
		return amount <= 1 && utilities?.power_available()
	if(capability_id == "atmosphere")
		return amount <= 1 && utilities?.atmosphere_available()
	recompute()
	return (capabilities[capability_id] || 0) >= amount

/// Accessor for the department var.
/datum/generated_station_department_runtime/proc/department() as /datum/generated_station_department_instance
	return department

/// Accessor for the spec var.
/datum/generated_station_simulation/proc/spec() as /datum/generated_station_spec
	return spec

// areas the station materialization owns; the simulation is its child
