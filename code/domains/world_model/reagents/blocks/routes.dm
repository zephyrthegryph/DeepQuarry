// Generated routes: the reactions the processes make out of the structures that exist (process.dm, structure.dm).
//
// chem_routes_build() runs every process over every structure. A variant whose end structure is a chemical that exists is a route that makes that chemical; one
// whose end structure nobody has is a route that makes organic residue (or, for neutralisation, salts). Each route is written once per catalyst kind its process
// runs on, and compiled into the one transformation table (xform_compile(): the same compile as every declared recipe, the rule type is /transformation/process_route).
// The route stays what it was generated from: /datum/xform.route_id names it, and the matcher, the temperature gate and the step ask it
// (xform_matches(), reaction_temperature_state(), xform_step()).
//
// What a route does when it runs, besides what any recipe does:
//   * it holds only in a loose container (the same gate as temperature) and, by kind, only with the right catalyst there: a sheet of the right kind lying in the
//     container (solid), an enzyme that has not been poisoned (heavy metals), a dissolved acid or base that is present (the rule's catalysts);
//   * its working band is its process's band, moved down by the catalyst: a dissolved acid or base by CHEM_DISSOLVED_REDUCTION, a solid sheet by its effective
//     catalytic activity times CHEM_SOLID_REDUCTION_PER_POINT, where sulfur and heavy metals in the mixture poison the sheet (chem_catalyst_poison());
//   * a step spends a little of its dissolved catalyst into acid or base residue (an enzyme into endotoxin), makes organic residue from the share of the product
//     the catalyst was not selective for, and leaves the process's own trace-potent contaminants (hydrochloric acid, dioxin, nitrosamine, peroxide, methanol, ...).
//
// Everything is written to the world log under GLOB.chem_trace; the whole generated set is dumped by chem_routes_dump() and pinned by a test.

/// A transformation rule type for the generated routes: no rule is ever declared under it, it is only the key and the owner of the ones the generator writes.
/transformation/process_route

/// A route's id => the route. In generation order.
GLOBAL_LIST_EMPTY(chem_routes) //: list(text = /datum/chem_route)
/// Every compiled route rule (what chem_routes_install() puts into the transformation table).
GLOBAL_LIST_EMPTY(chem_route_rules) //: list(/datum/xform)

/// A generated route, kept as the generator wrote it.
/datum/chem_route
	var/id as text|null
	var/process_id as text|null
	var/kind //: text|null
	/// The reagent the rule is filed under (the first substrate).
	var/substrate_id //: text|null
	/// The substrates, 1u each (the first is substrate_id).
	var/list/from //: list(text)
	/// reagent id => units taken, in order: the substrates, then what the process adds.
	var/list/takes //: list(text = num)
	var/list/catalysts //: list(text = num)
	var/list/blocked //: list(text = num)
	/// Rows of list(reagent id, units): the product first, then what else it makes.
	var/list/makes //: list(text = num)
	/// The reagent ids of the products, in order.
	var/list/products //: list(text = num)
	/// TRUE when the product is a chemical that exists; FALSE: residue.
	var/matched = TRUE as num
	/// The band the route runs in before a solid catalyst moves it, kelvin.
	var/list/band_base //: list(num)
	var/fixed_band = FALSE as num
	var/needs_current = FALSE as num
	var/clean = FALSE as num
	/// What a dissolved catalyst or an enzyme is spent into, or null.
	var/catalyst_residue as text|null
	/// reagent id => units left per unit of product by this variant (the poisons of its arm), beside the process's.
	var/list/extra_fallout //: list(text = num)
	/// The key of the process chemical that runs it (an agent route: "reagent:process", GLOB.chem_agents), or null.
	var/agent_key as text|null

/// The process chemical that runs this route, or null.
/datum/chem_route/proc/agent() as /datum/chem_agent
	return agent_key ? GLOB.chem_agents[agent_key] : null

/// The route a compiled rule was generated from, or null for a declared recipe.
/proc/chem_route_of(datum/xform/X) as /datum/chem_route
	return X.route_id ? GLOB.chem_routes[X.route_id] : null

// ---- the generator ----

/// Writes every route. `reagents` is reagent id => prototype (what exists).
/proc/chem_routes_build(list/reagents /*: list(text = /datum/reagent) */) as null
	GLOB.chem_routes = list()
	GLOB.chem_route_rules = list()
	chem_processes_build()
	var/datum/chem_gen/G = new /datum/chem_gen
	G.structures = GLOB.chem_structures
	G.reagents = reagents
	G.condensed = list()
	var/list/ids /*: list(text) */ = list()
	for(var/structure_id in G.structures)
		ids += structure_id
	sortTim(ids, GLOBAL_PROC_REF(cmp_text_asc))
	G.ids = ids
	// The condensations that made a chemical first: hydrolysis is their reverse.
	var/datum/chem_process/condense = chem_process_of(CHEM_PROCESS_CONDENSE)
	if(condense && !condense.reserved)
		for(var/acid_id in ids)
			if(istype(reagents[acid_id], /datum/reagent/contaminant))
				continue
			var/list/joins /*: list(/datum/chem_variant|null) */ = condense.chem_variants(acid_id, G.structures[acid_id], G)
			for(var/join in joins)
				var/datum/chem_variant/joined = join
				var/datum/chem_structure/T = joined.products[1]
				if(!chem_structure_match(T))
					continue
				LAZYINITLIST(G.condensed[T.key])
				G.condensed[T.key] += list(list(acid_id, joined.from[2]))
	var/written = 0
	for(var/process_id in GLOB.chem_processes)
		var/datum/chem_process/P = GLOB.chem_processes[process_id]
		if(P.reserved)
			continue
		for(var/substrate_id in ids)
			if(P.id != CHEM_PROCESS_NEUTRALISE && istype(reagents[substrate_id], /datum/reagent/contaminant))
				continue // a contaminant is only ever an acid or a base the neutralisation spends
			var/list/made = P.chem_variants(substrate_id, G.structures[substrate_id], G)
			for(var/variant in made)
				written += chem_route_emit(P, variant, G)
	var/agent_written = 0
	chem_agents_build()
	for(var/agent_key in GLOB.chem_agents)
		var/datum/chem_agent/A = GLOB.chem_agents[agent_key]
		var/datum/chem_process/AP = chem_process_of(A.process_id)
		if(!AP || !G.reagents[A.reagent_id])
			continue
		for(var/substrate_id in ids)
			if(istype(reagents[substrate_id], /datum/reagent/contaminant))
				continue
			var/list/agent_variants /*: list(/datum/chem_variant|null) */ = A.variants(substrate_id, G.structures[substrate_id], G)
			for(var/variant in agent_variants)
				agent_written += chem_route_emit(AP, variant, G, A)
	var/clash_written = chem_clashes_build(G)
	log_world("Chemistry routes: [written] generated from [length(GLOB.chem_processes)] processes over [length(ids)] structures; [agent_written] by process chemicals, [clash_written] clashes")

/// Writes the routes of one variant (one per catalyst kind of its process). Returns how many were new.
/proc/chem_route_emit(datum/chem_process/P, datum/chem_variant/V, datum/chem_gen/G, datum/chem_agent/A = null) as num
	var/list/matched_ids = list()
	var/list/residue_ids /*: list(text) */ = list()
	for(var/entry in V.products)
		if(istext(entry))
			matched_ids += entry
			continue
		var/datum/chem_structure/T = entry
		var/found = chem_structure_match(T)
		if(found && !(found in V.from))
			matched_ids += found
		else
			residue_ids += (V.residue || P.residue_id)
	var/matched = length(matched_ids) > 0
	if(!matched && !P.residue_routes)
		return 0
	// No process chemical makes an exotic blend in one pot: the exotic trees have no dirty shortcut (chemistry_recipes.md section 13).
	if(A)
		for(var/matched_id in matched_ids)
			var/datum/chem_structure/made_structure = G.structures[matched_id]
			if(made_structure?.has_exotic_core())
				return 0
	var/list/makes = list()
	for(var/product in matched_ids + residue_ids)
		makes[product] = (makes[product] || 0) + 1
	for(var/byproduct in V.byproducts)
		makes[byproduct] = (makes[byproduct] || 0) + V.byproducts[byproduct]
	var/list/take_rows = list()
	for(var/substrate in V.from)
		// An exotic core wastes a third of itself in every step: the exotic trees give small yields.
		var/datum/chem_structure/substrate_structure = G.structures[substrate]
		take_rows[substrate] = (take_rows[substrate] || 0) + (substrate_structure?.has_exotic_core() ? CHEM_EXOTIC_TAKE : 1)
	for(var/agent in V.agents)
		take_rows[agent] = (take_rows[agent] || 0) + V.agents[agent]
	for(var/taken_id in take_rows)
		if(!G.reagents[taken_id])
			return 0
	for(var/made_id in makes)
		if(!G.reagents[made_id])
			return 0
	var/list/products = matched_ids + residue_ids
	var/written = 0
	var/list/run_kinds /*: list(text) */ = A ? list(CHEM_CATALYST_AGENT) : (V.kinds || P.kinds)
	for(var/kind in run_kinds)
		var/list/catalysts /*: list(text = num) */
		var/residue
		switch(kind)
			if(CHEM_CATALYST_ACID)
				catalysts = list(REAGENT_ID_SACID = 1)
				residue = REAGENT_ID_CONTAMINANT_ACID_RESIDUE
			if(CHEM_CATALYST_BASE)
				catalysts = list(REAGENT_ID_LYE = 1)
				residue = REAGENT_ID_CONTAMINANT_BASE_RESIDUE
			if(CHEM_CATALYST_ENZYME)
				catalysts = list(REAGENT_ID_ENZYME = 1)
				residue = REAGENT_ID_CONTAMINANT_BIOLOGICAL
		var/usable = TRUE
		for(var/catalyst_id in catalysts)
			if(!G.reagents[catalyst_id] || (catalyst_id in take_rows) || (catalyst_id in makes))
				usable = FALSE
		if(!usable)
			continue
		var/route_id = "[P.id]:[jointext(V.from, "+")]:[A ? "agent_[A.reagent_id]" : kind]>[jointext(products, "+")]"
		if(GLOB.chem_routes[route_id])
			var/list/agent_names /*: list(text) */ = list()
			for(var/agent_name in V.agents)
				agent_names += agent_name
			route_id = "[route_id]~[jointext(agent_names, "+")]"
			if(GLOB.chem_routes[route_id])
				continue
		var/datum/chem_route/R = new /datum/chem_route
		R.id = route_id
		R.process_id = P.id
		R.kind = kind
		R.substrate_id = V.from[1]
		R.from = V.from
		R.takes = take_rows
		R.catalysts = catalysts
		if(P.blocked_by_water && !A?.ignores_water)
			R.blocked = list(REAGENT_ID_WATER = 1)
		if(!A)
			for(var/blocker in V.blocked)
				if(!R.blocked)
					R.blocked = list()
				R.blocked[blocker] = 1
		R.extra_fallout = V.fallout
		R.agent_key = A ? "[A.reagent_id]:[A.process_id]" : null
		var/list/rows = list()
		for(var/make_id in makes)
			rows += list(list(make_id, makes[make_id]))
		R.makes = rows
		R.products = products
		R.matched = matched
		R.band_base = P.band_for(kind, A ? A.band : V.band)
		R.fixed_band = P.fixed_band
		R.needs_current = P.needs_current
		R.clean = P.clean
		R.catalyst_residue = residue
		GLOB.chem_routes[route_id] = R
		written++
	return written

/// The title of a route's rule: "Condense: Kelotane + Ethanol -> Dermaline".
/datum/chem_route/proc/title() as text
	var/datum/chem_process/P = chem_process_of(process_id)
	var/list/from_names /*: list(text) */ = list()
	for(var/from_id in from)
		var/datum/reagent/from_reagent = SSchemistry.ready().chemical_reagents[from_id]
		from_names += from_reagent ? from_reagent.name : from_id
	var/list/to_names /*: list(text) */ = list()
	for(var/product_id in products)
		var/datum/reagent/product_reagent = SSchemistry.ready().chemical_reagents[product_id]
		to_names += product_reagent ? product_reagent.name : product_id
	return "[P ? P.name : "Clash"]: [jointext(from_names, " + ")] -> [jointext(to_names, " + ")]"

// ---- compile and install ----

/// Compiles every route into a rule and puts the rules into the transformation table. Idempotent: a rule already in the table is left; the table being rebuilt
/// (xform_build()) puts the same rules back.
/proc/chem_routes_install() as null
	if(!length(GLOB.chem_routes) || !length(GLOB.xform_rules))
		return // nothing generated yet, or the transformations are not compiled yet (they compile on first use): xform_build() calls this when they are
	if(!length(GLOB.chem_route_rules))
		// Routes that make a chemical that exists take their place before the routes that end in residue only: a settle steps its candidates in this order and a step
		// takes what it can, so where a substrate could go either way (another group of it, or a bare heat route like decarboxylation) the product route has the
		// reagents first, and residue is what is left when the conditions are wrong (too little of the reagent, too hot, a dirty batch), not a coin flip that beats the
		// clean route at the clean conditions.
		var/order = CHEM_ROUTE_ORDER_BASE
		for(var/products_first in list(TRUE, FALSE))
			for(var/route_id in GLOB.chem_routes)
				var/datum/chem_route/R = GLOB.chem_routes[route_id]
				if(R.matched != products_first)
					continue
				var/datum/xform/X = chem_route_compile(R, ++order)
				if(X)
					LAZYADD(GLOB.chem_route_rules, X)
	var/list/touched = list()
	var/added = 0
	for(var/datum/xform/X as anything in GLOB.chem_route_rules)
		if(X in GLOB.xform_rules)
			continue
		LAZYADD(GLOB.xform_rules, X)
		xform_index_rule(X, touched)
		added++
	if(!added)
		return
	sortTim(GLOB.xform_rules, GLOBAL_PROC_REF(cmp_xform_asc))
	// `touched` names a bucket once per rule filed in it (a regime's bucket thousands of times): sort each one once. Sorting a bucket at every
	// mention ran 24 million comparisons, about 40 s of the boot map load (the first reagent holder initializes chemistry).
	var/list/sorted = list()
	for(var/list/bucket in touched)
		if(bucket in sorted)
			continue
		sorted += list(bucket)
		sortTim(bucket, GLOBAL_PROC_REF(cmp_xform_asc))
	if(!GLOB.xform_owners[/transformation/process_route])
		GLOB.xform_owners[/transformation/process_route] = new /transformation/process_route
	log_world("Chemistry routes: [added] rule(s) installed in the transformation table")

/// One route's rule, compiled like any recipe.
/proc/chem_route_compile(datum/chem_route/R, order as num) as /datum/xform
	var/list/take_terms /*: list(/datum/entry|null) */ = list()
	for(var/take_id in R.takes)
		take_terms += reagent(take_id, R.takes[take_id])
	var/list/catalyst_terms /*: list(/datum/entry|null) */ = list()
	for(var/catalyst_id in R.catalysts)
		catalyst_terms += reagent(catalyst_id, R.catalysts[catalyst_id])
	var/list/blocked_terms /*: list(/datum/entry|null) */ = list()
	for(var/blocked_id in R.blocked)
		blocked_terms += reagent(blocked_id, R.blocked[blocked_id])
	var/list/make_terms /*: list(/datum/entry|null) */ = list()
	for(var/list/row as anything in R.makes)
		make_terms += reagent(row[1], row[2])
	var/datum/entry/E = transformation(name = R.title(), id = R.id, takes = take_terms, catalysts = length(catalyst_terms) ? catalyst_terms : null, \
		blocked_by = length(blocked_terms) ? blocked_terms : null, makes = make_terms, effects = chem_route_effects(R))
	var/datum/xform/X = xform_compile(/transformation/process_route, E, order, "chem route [R.id]")
	if(!X)
		return null
	X.route_id = R.id
	return X

/// The generated routes as one sorted text line each: what the pin test compares. A route is its id, what it takes (with catalysts and blockers) and what it makes.
/proc/chem_routes_dump() as /list /*returns: list(text = text)*/
	var/list/lines /*: list(text = text) */ = list()
	for(var/route_id in GLOB.chem_routes)
		var/datum/chem_route/R = GLOB.chem_routes[route_id]
		var/list/takes /*: list(text) */ = list()
		for(var/take_id in R.takes)
			takes += "[take_id] [R.takes[take_id]]"
		var/list/catalysts /*: list(text) */ = list()
		for(var/catalyst_id in R.catalysts)
			catalysts += "[catalyst_id] [R.catalysts[catalyst_id]]"
		var/list/blocked /*: list(text) */ = list()
		for(var/blocked_id in R.blocked)
			blocked += "[blocked_id]"
		var/list/makes /*: list(text) */ = list()
		for(var/list/row as anything in R.makes)
			makes += "[row[1]] [row[2]]"
		var/list/band /*: list(num) */ = R.band_base
		var/band_text = band ? "[round(band[1] - T0C)]..[round(band[2] - T0C)]..[round(band[3] - T0C)]..[round(band[4] - T0C)] C" : "on contact"
		var/list/fallout_text /*: list(text) */ = list()
		for(var/fallout_id in R.extra_fallout)
			fallout_text += fallout_id
		var/datum/chem_agent/runs = R.agent()
		for(var/fallout_id in runs?.leaves)
			fallout_text += fallout_id
		lines[route_id] = "takes [jointext(takes, ", ")] | catalysts [jointext(catalysts, ", ") || "none"] | blocked by [jointext(blocked, ", ") || "none"] | makes [jointext(makes, ", ")] | [R.matched ? "product" : "residue"] | band [band_text][length(fallout_text) ? " | leaves [jointext(fallout_text, ", ")]" : ""]"
	return lines

// ---- the matcher, the gate and the step ask the route ----

/// Does this route hold in `holder` now: a loose container, the catalyst kind there, a current if it needs one.
/datum/chem_route/proc/can_run(datum/reagents/holder) as num
	if(kind == CHEM_CATALYST_CONTACT)
		return holder.clash_allowed()
	if(!holder.temperature_gated())
		return FALSE
	if(needs_current && !holder.current_flows())
		return FALSE
	switch(kind)
		if(CHEM_CATALYST_SOLID_METAL, CHEM_CATALYST_SOLID_ACID, CHEM_CATALYST_SOLID_REFRACTORY)
			var/list/solid = holder.solid_catalyst()
			if(!solid || !solid_runs(solid[1]) || solid[2] < CHEM_SOLID_MIN_ACTIVITY)
				return FALSE
		if(CHEM_CATALYST_ENZYME)
			if(holder.heavy_metal_share() > CHEM_ENZYME_POISON_SHARE)
				if(GLOB.chem_trace)
					log_world("CHEM: route [id] refused in [holder.my_atom]: heavy metals poison the enzyme")
				return FALSE
	return TRUE

/// Does a solid catalyst of this kind run this route? Its own kind does, and a refractory metal (tungsten) also does everything a solid metal does.
/datum/chem_route/proc/solid_runs(catalyst_kind as text) as num
	return catalyst_kind == kind || (kind == CHEM_CATALYST_SOLID_METAL && catalyst_kind == CHEM_CATALYST_SOLID_REFRACTORY)

/// The band the route runs in in `holder`, kelvin: its process's, moved down by a solid catalyst's effective activity.
/datum/chem_route/proc/band_in(datum/reagents/holder) as /list /*returns: list(num)*/
	if(fixed_band || (kind != CHEM_CATALYST_SOLID_METAL && kind != CHEM_CATALYST_SOLID_ACID && kind != CHEM_CATALYST_SOLID_REFRACTORY))
		return band_base
	var/list/solid = holder.solid_catalyst()
	if(!solid || !solid_runs(solid[1]))
		return band_base
	var/shift = solid[2] * CHEM_SOLID_REDUCTION_PER_POINT
	return list(band_base[1] - shift, band_base[2] - shift, band_base[3] - shift, band_base[4] - shift)

/// The share (0..1) of a step's product that is clean: what ran it decides.
/datum/chem_route/proc/selectivity(datum/reagents/holder) as num
	if(clean)
		return 1
	if(kind == CHEM_CATALYST_AGENT)
		var/datum/chem_agent/runs = agent()
		return runs ? runs.selectivity : CHEM_SELECTIVITY_NONE
	switch(kind)
		if(CHEM_CATALYST_ACID, CHEM_CATALYST_BASE)
			return CHEM_SELECTIVITY_DISSOLVED
		if(CHEM_CATALYST_ENZYME)
			return CHEM_SELECTIVITY_ENZYME
		if(CHEM_CATALYST_SOLID_METAL, CHEM_CATALYST_SOLID_ACID, CHEM_CATALYST_SOLID_REFRACTORY)
			var/list/solid = holder.solid_catalyst()
			var/activity = (solid && solid_runs(solid[1])) ? solid[2] : 0
			return clamp(CHEM_SELECTIVITY_NONE + (1 - CHEM_SELECTIVITY_NONE) * activity / 100, CHEM_SELECTIVITY_NONE, 1)
	return CHEM_SELECTIVITY_NONE

/// A step of this route made `produced` units: the catalyst is spent, the share that was not selective is residue, the process leaves its trace-potent contaminants.
/datum/chem_route/proc/after_step(datum/reagents/holder, produced as num) as null
	if(produced <= 0)
		return
	var/datum/chem_process/P = chem_process_of(process_id)
	var/temperature = holder.reaction_temperature()
	var/list/parts /*: list(text) */ = list()
	if(catalyst_residue)
		for(var/catalyst_id in catalysts)
			var/spent = min(produced * CHEM_CATALYST_RESIDUE_RATE, holder.get_reagent_amount(catalyst_id))
			if(spent <= 0)
				continue
			holder.remove_reagent(catalyst_id, spent, safety = 1)
			holder.add_reagent(catalyst_residue, spent, safety = 1)
			parts += "[round(spent, 0.001)]u [catalyst_id] spent into [catalyst_residue]"
	var/residue = produced * (1 - selectivity(holder)) * CHEM_RESIDUE_PER_LOST
	if(residue > 0)
		holder.add_reagent(REAGENT_ID_CONTAMINANT_ORGANIC_RESIDUE, residue, safety = 1)
		parts += "[round(residue, 0.001)]u organic residue from what the [kind] route was not selective for"
	var/datum/chem_structure/S = chem_structure_of(substrate_id)
	var/list/summed = list()
	var/list/process_traces /*: list(text = num) */ = P?.fallout(kind, S, temperature)
	for(var/trace_id in process_traces)
		summed[trace_id] = (summed[trace_id] || 0) + process_traces[trace_id]
	for(var/extra_id in extra_fallout)
		summed[extra_id] = (summed[extra_id] || 0) + extra_fallout[extra_id]
	var/datum/chem_agent/runs = agent()
	if(runs)
		for(var/leave_id in runs.leaves)
			summed[leave_id] = (summed[leave_id] || 0) + runs.leaves[leave_id]
		var/list/agent_traces /*: list(text = num) */ = runs.trace(S, temperature)
		for(var/leave_id in agent_traces)
			summed[leave_id] = (summed[leave_id] || 0) + agent_traces[leave_id]
	var/list/traces = summed
	for(var/trace_id in traces)
		var/units = produced * traces[trace_id]
		if(units <= 0)
			continue
		holder.add_reagent(trace_id, units, safety = 1)
		parts += "[round(units, 0.0001)]u [trace_id]"
	if(GLOB.chem_trace)
		log_world("CHEM: route [id] made [round(produced, 0.001)]u in [holder.my_atom] at [round(temperature - T0C, 0.1)] C: [jointext(parts, "; ") || "clean"]")

// ---- the holder's side ----

/// The share (0..1) of the poison sulfur and the heavy metals make of the mixture, times CHEM_POISON_SCALE: the share of a metal catalyst's activity they take.
/datum/reagents/proc/catalyst_poison() as num
	if(total_volume <= 0)
		return 0
	var/poisons = get_reagent_amount(REAGENT_ID_CONTAMINANT_SULFUR) + get_reagent_amount(REAGENT_ID_CONTAMINANT_HEAVY_METAL) + get_reagent_amount(REAGENT_ID_SULFUR) \
		+ get_reagent_amount(REAGENT_ID_MERCURY) + get_reagent_amount(REAGENT_ID_LEAD)
	return clamp(poisons / total_volume * CHEM_POISON_SCALE, 0, 1)

/// The share of the mixture that is heavy metal (the contaminant, mercury, lead): what an enzyme is poisoned by.
/datum/reagents/proc/heavy_metal_share() as num
	if(total_volume <= 0)
		return 0
	return (get_reagent_amount(REAGENT_ID_CONTAMINANT_HEAVY_METAL) + get_reagent_amount(REAGENT_ID_MERCURY) + get_reagent_amount(REAGENT_ID_LEAD)) / total_volume

/// The solid catalyst in the container: list(its kind, its effective catalytic activity after poisoning), or null with none.
/datum/reagents/proc/solid_catalyst() as /list /*returns: tuple(text, num)*/
	if(!istype(my_atom, /obj/item/reagent_containers/glass))
		return null
	var/obj/item/reagent_containers/glass/vessel = my_atom
	var/kind = vessel.catalyst_kind()
	if(!kind)
		return null
	return list(kind, vessel.catalyst_activity() * (1 - catalyst_poison()))

/// A current flows through the mixture: the container stands on a hot plate whose element is on and carries a clip-on electrode pair in the liquid.
/datum/reagents/proc/current_flows() as num
	var/obj/machinery/chem_hot_plate/plate = my_atom?.loc
	var/obj/item/reagent_containers/glass/vessel = my_atom
	return istype(plate) && plate.heating && istype(vessel) && !!vessel.electrode

/// Do the clashes (reactions on contact by group, agents.dm) run in this holder: in a loose container, and in the stomach where swallowed doses mix. Never in the
/// bloodstream or on the skin.
/datum/reagents/proc/clash_allowed() as num
	if(temperature_gated())
		return TRUE
	var/mob/living/carbon/body = my_atom
	return istype(body) && body.ingested == src

// ---- peroxide ----

/// The units of peroxide that would go off now: a loose container, hot enough, enough of it. 0 when none.
/datum/reagents/proc/peroxide_hazard() as num
	if(!temperature_gated())
		return 0
	var/units = get_reagent_amount(REAGENT_ID_CONTAMINANT_PEROXIDE)
	if(units < PEROXIDE_MIN_UNITS || reaction_temperature() < PEROXIDE_DETONATION_TEMP)
		return 0
	return units

/// Peroxide in a container that is heated goes off: an explosion of PEROXIDE_BLAST_PER_UNIT per unit (two or less is a pop), and the container's contents with it.
/// Returns TRUE when it did.
/datum/reagents/proc/detonate_peroxide() as num
	var/units = peroxide_hazard()
	if(units <= 0)
		return FALSE
	var/atom/container = my_atom
	log_world("CHEM: [units]u of peroxide in [container] at [round(reaction_temperature() - T0C, 0.1)] C detonates")
	clear_reagents()
	var/datum/effect/effect/system/reagents_explosion/blast = new /datum/effect/effect/system/reagents_explosion
	blast.set_up(units * PEROXIDE_BLAST_PER_UNIT, container, 0, 0)
	blast.start()
	return TRUE
