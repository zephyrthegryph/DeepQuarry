// FluffStation Medical Reference — Reagents tab builder.
//
// For each reagent the encyclopedia surfaces:
//   - what conditions it cures (treatment tags + cured_by, inverted)
//   - what conditions it worsens (worsened tags + worsened_by, inverted)
//   - side-effect conditions it spawns above a threshold (single-chem
//     `caused_by_chems` entries on /datum/affliction)
//   - interaction conditions it participates in (multi-chem
//     `caused_by_chems` entries)
//   - the overdose condition (if any) — caused_by_chems with subcategory
//     "Overdose"
//   - the recipe(s) that produce it (chemistry service)
//   - a clinical category for grouping in the left-pane index

/proc/_book_reagents() as /list /*returns: list(list(text = json))*/
	var/list/by_id = list()

	// First pass: invert cured_by / worsened_by AND collect every
	// condition that's chem-caused (so we can attribute it to its
	// reagents below). The reagents named here form the medical "seed"
	// set — anything they reference (including via the recipe graph)
	// is medically relevant; anything not reachable from the seed
	// isn't and gets filtered out below.
	var/list/datum/affliction/chem_caused = list()
	for(var/T in GLOBAL_TABLE_GET(catalogued_affliction_types))
		var/datum/affliction/proto = proto_of(T)
		// Tag-resolved: a reagent lists every condition any of its
		// treatment tags reaches, not just hand-authored pairings.
		var/list/effective_cures = proto.effective_cures()
		for(var/id in effective_cures)
			LAZYINITLIST(by_id[id])
			LAZYINITLIST(by_id[id]["cures"])
			by_id[id]["cures"] += list(list(
				"id"   = "[T]",
				"name" = proto.name,
				"band" = describe_cure_strength(effective_cures[id]),
			))
		var/list/effective_worsens = proto.effective_worsens()
		for(var/id in effective_worsens)
			LAZYINITLIST(by_id[id])
			LAZYINITLIST(by_id[id]["worsens"])
			by_id[id]["worsens"] += list(list(
				"id"   = "[T]",
				"name" = proto.name,
				"band" = describe_worsen_strength(effective_worsens[id]),
			))
		if(length(proto.caused_by_chems))
			chem_caused += proto
			for(var/id in proto.caused_by_chems)
				LAZYINITLIST(by_id[id])

	// Every drug the book groups by clinical category is listed, whether or not a condition names it
	// (sterilizine, a stimulant or a topical may treat no catalogued condition).
	for(var/drug_id in reagent_category_table())
		LAZYINITLIST(by_id[drug_id])

	// Second pass: transitive closure BACKWARD through the recipe graph
	// only. A reagent counts as medical if it appears as ingredient,
	// catalyst, or inhibitor of any chain whose end product is itself
	// medical. Phoron is the canonical case — not flagged medical itself
	// but used as a catalyst for inaprovaline, so it belongs in the
	// index. Bounded iteration because the recipe graph terminates at
	// element-level inputs.
	//
	// We deliberately don't follow recipes FORWARD here. A medical
	// reagent's "used in" index is built below and shown to the reader,
	// but pulling those products into the medical set would balloon the
	// index — phoron catalyses dozens of unrelated cocktails and
	// industrial reactions, all of which would otherwise drag their own
	// ingredients in transitively and bury the medically-useful chems.
	var/list/used_in_by_id = _build_used_in_index()
	var/changed = TRUE
	var/iterations = 0
	while(changed && iterations < 10)
		changed = FALSE
		iterations++
		for(var/id in by_id.Copy())
			var/list/recipe = _reagent_recipe(id)
			if(!length(recipe))
				continue
			for(var/list/rcp in recipe)
				for(var/list/ing in rcp["required"])
					if(!(ing["id"] in by_id))
						by_id[ing["id"]] = list()
						changed = TRUE
				for(var/list/cat in rcp["catalysts"])
					if(!(cat["id"] in by_id))
						by_id[cat["id"]] = list()
						changed = TRUE
				for(var/list/inh in rcp["inhibitors"])
					if(!(inh["id"] in by_id))
						by_id[inh["id"]] = list()
						changed = TRUE

	var/list/out = list()
	for(var/id in by_id)
		var/list/entry = list()
		entry["id"]          = id
		entry["name"]        = reagent_display_name(id)
		entry["category"]    = reagent_category(id)
		entry["description"] = reagent_description(id)
		entry["cures"]       = by_id[id]["cures"] || list()
		entry["worsens"]     = by_id[id]["worsens"] || list()
		entry["recipe"]          = _reagent_recipe(id)
		entry["blocks"]          = _reagent_blocks(id)
		entry["tier"]            = chem_tier_of(id)
		entry["acted_on"]        = _reagent_routes_from(id)
		// Filter the Used-In list: only show destinations that are
		// themselves in the medical index, and dedupe by id (some
		// reagents have multiple recipes that produce the same
		// downstream product).
		var/list/raw_uses = used_in_by_id[id] || list()
		var/list/uses_seen = list()
		var/list/uses_filtered = list()
		for(var/list/u in raw_uses)
			if(uses_seen[u["id"]])
				continue
			if(!(u["id"] in by_id))
				continue
			uses_seen[u["id"]] = TRUE
			uses_filtered += list(u)
		entry["used_in"]         = uses_filtered
		entry["overdose"]        = _reagent_overdose_for(id, chem_caused)
		entry["side_effects"]    = _reagent_side_effects_for(id, chem_caused)
		entry["interactions"]    = _reagent_interactions_for(id, chem_caused)
		// The reagent's own body factors, documented straight from its table.
		var/datum/reagent/R = SSchemistry.ready().chemical_reagents?[id]
		entry["effects"]         = body_factor_describe(R?.factors, " at a standard dose")
		_reagent_profile_entry(entry, R)
		out += list(entry)
	return out


/// Returns reagent_id -> list of { id, name } entries naming reagents
/// this one can be combined to produce. Walks both the instant and
/// distilling reaction registries once. Each input reagent (required,
/// catalyst, or inhibitor) gets the product attributed.
///
/// "Used in" exposes the inverse of Recipe — given inaprovaline, what
/// can a chemist make with it? Same source data, opposite direction.
/proc/_build_used_in_index() as /list /*returns: list(text = list(list(text = json)))*/
	var/list/out = list()
	for(var/datum/xform/CR as anything in xform_all_rules())
		if(CR.medium != MEDIUM_REAGENTS || (!CR.route_id && !ispath(CR.rule_type, /transformation/chem)))
			continue
		if(CR.wiki & WIKI_SPOILER)
			continue
		var/result = CR.result
		if(!result)
			continue
		// Required ingredients: this reagent is an ingredient of `result`.
		for(var/RQ in CR.reagent_takes)
			LAZYINITLIST(out[RQ])
			out[RQ] |= list(list(
				"id"   = result,
				"name" = reagent_display_name(result),
			))
		// Catalysts go in the same "used in" bucket so a chemist
		// looking up phoron sees every reaction it accelerates.
		for(var/CL in CR.reagent_catalysts)
			LAZYINITLIST(out[CL])
			out[CL] |= list(list(
				"id"   = result,
				"name" = reagent_display_name(result),
			))
	return out


/// Recipe(s) that produce this reagent. Returns a list of entries —
/// most reagents have one recipe but a few have multiple paths.
/proc/_reagent_recipe(reagent_id as text) as /list /*returns: list(list(text = json))*/
	var/list/reactions /*: list(/datum/xform) */ = xform_makers_of(MEDIUM_REAGENTS, REGIME_INSTANT, reagent_id)
	var/list/out = list()
	if(length(reactions))
		for(var/datum/xform/CR as anything in reactions)
			if(CR.wiki & WIKI_SPOILER)
				continue
			out += list(_reagent_recipe_entry(CR))
	var/list/distilled /*: list(/datum/xform) */ = xform_makers_of(MEDIUM_REAGENTS, REGIME_DISTILLING, reagent_id)
	if(length(distilled))
		for(var/datum/xform/CR as anything in distilled)
			if(CR.wiki & WIKI_SPOILER)
				continue
			out += list(_reagent_recipe_entry(CR, distilling = TRUE))
	return length(out) ? out : null


/proc/_reagent_recipe_entry(datum/xform/CR, distilling = FALSE as num) as /list /*returns: list(text = json)*/
	var/list/entry = list()
	entry["distilling"] = distilling
	entry["result_amount"] = CR.result_amount
	var/list/reqs /*: list(list(text = null|num|text)) */ = list()
	for(var/RQ in CR.reagent_takes)
		var/list/ingredient /*: list(text = null|num|text) */ = list(
			"id"     = RQ,
			"name"   = reagent_display_name(RQ),
			"amount" = LAZYACCESS(CR.reagent_takes, RQ),
		)
		reqs += list(ingredient)
	// A generated route says which process makes it, what runs it and where it is clean.
	var/datum/chem_route/route = chem_route_of(CR)
	if(route)
		var/datum/chem_process/P = chem_process_of(route.process_id)
		entry["process"] = P ? P.name : "Clash"
		entry["catalyst_kind"] = route.kind
		if(route.band_base)
			entry["ideal_low"] = _book_celsius(route.band_base[2])
			entry["ideal_high"] = _book_celsius(route.band_base[3])
		entry["product"] = route.matched
		// A route that is a process chemical poured in is the dirty way; the others are the clean routes of the process.
		entry["route_kind"] = route.agent_key ? "process chemical" : (route.kind == CHEM_CATALYST_CONTACT ? "on contact" : "clean route")
	else if(findtext("[CR.rule_type]", "shortcut_"))
		entry["route_kind"] = "dirty shortcut"
	entry["required"] = reqs
	var/list/catal /*: list(list(text = null|text)) */ = list()
	for(var/CL in CR.reagent_catalysts)
		var/list/catalyst /*: list(text = null|text) */ = list(
			"id"   = CL,
			"name" = reagent_display_name(CL),
		)
		catal += list(catalyst)
	entry["catalysts"] = catal
	var/list/inhib /*: list(list(text = null|text)) */ = list()
	for(var/IH in CR.reagent_blocked)
		inhib += list(list(
			"id"   = IH,
			"name" = reagent_display_name(IH),
		))
	entry["inhibitors"] = inhib
	if(distilling)
		var/list/temp_range /*: list(null|num) */ = length(CR.bands) ? CR.bands[1] : null
		if(temp_range)
			entry["temp_min"] = temp_range[1]
			entry["temp_max"] = temp_range[2]
	return entry


/// Overdose info: prefers an authored /datum/affliction with
/// subcategory "Overdose" that the reagent is the (single) cause of.
/// Falls back to the upstream `overdose` threshold without a condition
/// link if no overdose condition is authored — that lets the encyclopedia
/// still warn medics about the threshold for chems we haven't documented.
/proc/_reagent_overdose_for(reagent_id, list/datum/affliction/chem_caused) as /list /*returns: list(text = json)*/
	for(var/datum/affliction/proto as anything in chem_caused)
		if(proto.subcategory != "Overdose")
			continue
		if(length(proto.caused_by_chems) != 1)
			continue
		if(!(reagent_id in proto.caused_by_chems))
			continue
		var/list/entry = list(
			"threshold"   = proto.caused_by_chems[reagent_id],
			"condition_id"   = "[proto.type]",
			"condition_name" = proto.name,
			"description"    = proto.clinical_description,
			"lingers"        = proto.chem_scaling,
		)
		// Niche cures: conditions this OD directly drains at peak severity.
		if(length(proto.od_cures_externally))
			var/list/drains /*: list(list(text = null|text)) */ = list()
			for(var/target_type in proto.od_cures_externally)
				drains += list(list(
					"id"   = "[target_type]",
					"name" = _condition_name(target_type),
				))
			entry["drains"] = drains
		// What the overdose does to the body (its body factors), in plain
		// text. Staged overdoses list their worst stage's table.
		var/alist/od_factors = proto.factors
		var/list/od_stages /*: list(text = record(name = text|null, description = text|null, pain_at_max = num|null, consciousness_at_max = num|null, symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)) */ = TYPE_TABLE_GET(proto, affliction_stages)
		if(length(od_stages))
			var/list/last_stage = od_stages[od_stages[length(od_stages)]]
			od_factors = last_stage["factors"] || od_factors
		var/list/effects /*: list(text) */ = body_factor_describe(od_factors, " at peak")
		if(length(effects))
			entry["effects"] = effects
		return entry
	// Fall back to the bare upstream OD threshold so the encyclopedia
	// at least flags "this reagent has a dangerous threshold".
	if(!SSchemistry.ready().chemical_reagents)
		return null
	var/datum/reagent/R = SSchemistry.ready().chemical_reagents[reagent_id]
	if(!R?.overdose)
		return null
	return list("threshold" = R.overdose)


/// Single-chem (= side effect) conditions that name this reagent as
/// their sole trigger. Returns one entry per condition.
/proc/_reagent_side_effects_for(reagent_id, list/datum/affliction/chem_caused) as /list /*returns: list(list(text = json))*/
	var/list/out = list()
	for(var/datum/affliction/proto as anything in chem_caused)
		if(proto.subcategory == "Overdose")
			continue
		if(length(proto.caused_by_chems) != 1)
			continue
		if(!(reagent_id in proto.caused_by_chems))
			continue
		out += list(list(
			"id"           = "[proto.type]",
			"name"         = proto.name,
			"threshold"    = proto.caused_by_chems[reagent_id],
			"description"  = proto.clinical_description,
			"kind"         = ispath(proto.type, /datum/affliction/nausea) ? "nausea" : (ispath(proto.type, /datum/affliction/seizure) ? "seizure" : "symptom"),
		))
	return out


/// Multi-chem (= interaction) conditions that include this reagent.
/// Each entry names the other reagent(s) required and the resulting
/// condition.
/proc/_reagent_interactions_for(reagent_id, list/datum/affliction/chem_caused) as /list /*returns: list(list(text = json))*/
	var/list/out = list()
	for(var/datum/affliction/proto as anything in chem_caused)
		if(length(proto.caused_by_chems) < 2)
			continue
		if(!(reagent_id in proto.caused_by_chems))
			continue
		var/list/others /*: list(list(text = null|num|text)) */ = list()
		for(var/other_id in proto.caused_by_chems)
			if(other_id == reagent_id)
				continue
			others += list(list(
				"id"     = other_id,
				"name"   = reagent_display_name(other_id),
				"amount" = proto.caused_by_chems[other_id],
			))
		// What the interaction does to a drug's treatment (`interferes_with`: weakens, potentiates, cancels). Two drugs weakening
		// each other is a conflict.
		var/list/shifts /*: list(list(text = null|text)) */ = list()
		var/weakened = 0
		for(var/target_id in proto.interferes_with)
			var/multiplier = proto.interferes_with[target_id]
			if(multiplier < 1)
				weakened++
			var/target_name = reagent_display_name(target_id)
			shifts += list(list(
				"id"   = target_id,
				"name" = target_name,
				"kind" = describe_interference(multiplier),
				"text" = "[describe_interference(multiplier)] [target_name] ([describe_interference_strength(multiplier)])",
			))
		out += list(list(
			"id"           = "[proto.type]",
			"name"         = proto.name,
			"threshold"    = proto.caused_by_chems[reagent_id],
			"other_chems"  = others,
			"description"  = proto.clinical_description,
			"shifts"       = shifts,
			"conflict"     = weakened >= 2 && (reagent_id in proto.interferes_with),
			"effects"      = body_factor_describe(proto.factors, " while both are present"),
		))
	return out


/// The drug-profile half of a reagent's entry, read straight from the reagent: the mechanisms it provides (the conditions those reach are
/// `cures`), its strains, what it hides from instruments and how it moves seizure proneness.
/proc/_reagent_profile_entry(list/entry, datum/reagent/R) as null
	var/list/tags /*: list(list(text = null|text)) */ = list()
	var/list/tag_names /*: list(null|text) */ = list()
	for(var/tag in R?.treatment_tags)
		var/tag_name = treatment_tag_name(tag)
		tags += list(list("name" = tag_name, "band" = describe_cure_strength(R.treatment_tags[tag])))
		tag_names += tag_name
	entry["tags"] = tags
	// The one-line "what it treats": the mechanisms it provides, else what the reagent says it does.
	entry["treats_text"] = length(tag_names) ? english_list(tag_names) : (R?.description || "Nothing in the catalogue.")
	var/list/strain_rows /*: list(list(text = null|text)) */ = list()
	for(var/organ_tag in R?.strains)
		var/rate = R.strains[organ_tag]
		strain_rows += list(list(
			"organ" = "[organ_tag]",
			"band" = describe_strain(rate),
			"text" = "[describe_strain(rate)] strain on the [organ_tag]",
		))
	entry["strains"] = strain_rows
	var/list/hide_rows /*: list(null|text) */ = list()
	for(var/key in R?.hides)
		hide_rows += hide_label(key)
	entry["hides"] = hide_rows
	var/proneness = R?.factors ? R.factors[STAT_SEIZURE_PRONENESS] : null
	if(proneness)
		entry["seizure_proneness"] = proneness
	entry["drawbacks"] = _reagent_drawbacks(R)


/// The drawbacks a reagent declares as data beyond strains, masks and seizures, as lines of text: blood drain, stomach purge, slowed healing, clot risk, and
/// what it does to an unset fracture (the fracture's `knits_crooked_by`).
/proc/_reagent_drawbacks(datum/reagent/R) as /list /*returns: list(text)*/
	var/list/out /*: list(text) */ = list()
	if(!R)
		return out
	if(R.drains_blood)
		out += "Drains blood: [R.drains_blood] unit[R.drains_blood == 1 ? "" : "s"] for every unit metabolised."
	if(R.purges_stomach)
		out += "Flushes everything else out of the stomach while it works."
	for(var/tag in R.slows_other)
		out += "On a limb where it is giving [lowertext(treatment_tag_name(tag))], the limb's other wounds heal [round((1 - R.slows_other[tag]) * 100)]% slower."
	if(R.clot_risk)
		out += "Risks an ischemic event in the brain or heart (a lodged clot) while the heart is damaged or the blood pressure is low."
	var/datum/affliction/untreated_fracture/fracture = proto_of(/datum/affliction/untreated_fracture)
	var/datum/affliction/crooked = proto_of(fracture.crooked_into)
	for(var/tag in R.treatment_tags)
		if((tag in fracture.knits_crooked_by) && R.treatment_tags[tag] >= fracture.knit_min_level)
			out += "On an unset fracture the bone knits crooked ([crooked.name]); set the bone first."
			break
	return out


/// Reference-book category for a reagent id.
/proc/reagent_category(reagent_id) as text
	return reagent_category_table()[reagent_id] || "Other"


/// reagent id -> clinical category: the drugs the book lists, whether or not a condition names them.
GLOBAL_LIST_INIT(reagent_category_by_id, list( //: list(text = text)
		// --- Trauma & wound management ---
		REAGENT_ID_BICARIDINE     = "Trauma",
		REAGENT_ID_KELOTANE       = "Trauma",
		REAGENT_ID_DERMALINE      = "Trauma",
		REAGENT_ID_OSTEODAXON     = "Trauma",
		REAGENT_ID_MYELAMINE      = "Trauma",
		// --- Organ repair (the *-daxon family) ---
		REAGENT_ID_PERIDAXON         = "Organ repair",
		REAGENT_ID_CORDRADAXON       = "Organ repair",
		REAGENT_ID_RESPIRODAXON      = "Organ repair",
		REAGENT_ID_HEPANEPHRODAXON   = "Organ repair",
		REAGENT_ID_GASTIRODAXON      = "Organ repair",
		REAGENT_ID_ALKYSINE          = "Organ repair",
		REAGENT_ID_SYNAPTIZINE       = "Organ repair",
		REAGENT_ID_IMIDAZOLINE       = "Organ repair",
		REAGENT_ID_REZADONE          = "Organ repair",
		REAGENT_ID_NECROXADONE       = "Organ repair",
		// --- Anti-infective ---
		REAGENT_ID_SPACEACILLIN   = "Anti-infective",
		REAGENT_ID_PANACILLIN     = "Anti-infective",
		REAGENT_ID_COROPHIZINE    = "Anti-infective",
		REAGENT_ID_STERILIZINE    = "Anti-infective",
		// --- Toxicology ---
		REAGENT_ID_ANTITOXIN      = "Toxicology",
		REAGENT_ID_CARTHATOLINE   = "Toxicology",
		REAGENT_ID_ETHYLREDOXRAZINE = "Toxicology",
		// --- Environmental ---
		REAGENT_ID_LEPORAZINE     = "Environmental",
		REAGENT_ID_HYRONALIN      = "Environmental",
		REAGENT_ID_ARITHRAZINE    = "Environmental",
		REAGENT_ID_TERCOZOLAM     = "Environmental",
		// --- Respiratory support ---
		REAGENT_ID_DEXALIN        = "Respiratory support",
		REAGENT_ID_DEXALINP       = "Respiratory support",
		// --- Cardiac / vital stabilisers ---
		REAGENT_ID_INAPROVALINE   = "Vital stabiliser",
		REAGENT_ID_TRICORDRAZINE  = "Vital stabiliser",
		REAGENT_ID_NUTRIMENT      = "Vital stabiliser",
		REAGENT_ID_IRON           = "Vital stabiliser",
		REAGENT_ID_IRONSALINE     = "Vital stabiliser",
		REAGENT_ID_ADRENALINE     = "Vital stabiliser",
		REAGENT_ID_NOREPINEPHRINE = "Vital stabiliser",
		// --- Analgesia ---
		REAGENT_ID_PARACETAMOL    = "Analgesic",
		REAGENT_ID_TRAMADOL       = "Analgesic",
		REAGENT_ID_OXYCODONE      = "Analgesic",
		REAGENT_ID_ANTICONVULSANT = "Neurological",
		REAGENT_ID_NALOXONE       = "Analgesic",
		REAGENT_ID_COCHLEXINE     = "Organ repair",
		REAGENT_ID_ANTHELMIN      = "Anti-infective",
		REAGENT_ID_CALCIUMCARBONATE = "Gastrointestinal",
		REAGENT_ID_ADRANOL        = "Neurological",
		// --- Combat stimulants (code/content/reagents/reagents/content/combat_stims/; not medicine) ---
		REAGENT_ID_HYPERZINE          = "Combat stimulants",
		REAGENT_ID_CLARIDYL           = "Combat stimulants",
		REAGENT_ID_BLOODSEALER        = "Combat stimulants",
		REAGENT_ID_PERFORMANCEPEAKER  = "Combat stimulants",
))

/proc/reagent_category_table() as /list /*returns: list(text = text)*/
	return GLOB.reagent_category_by_id


/// The block diagram of a reagent: its cores, groups, links or ions, and what is derived from them (formula, class, tags). Null for a reagent with no structure.
/proc/_reagent_blocks(reagent_id as text) as /list /*returns: list(text = list(text)|null|num|text)*/
	var/datum/chem_structure/S = chem_structure_of(reagent_id)
	if(!S)
		return null
	return list(
		"formula" = S.formula(),
		"class"   = S.class_name(),
		"tags"    = S.tags.Copy(),
		"cores"   = S.cores.Copy(),
		"groups"  = S.groups.Copy(),
		"links"   = S.links.Copy(),
		"cation"  = S.cation,
		"anion"   = S.anion,
	)

/// The processes that act on a reagent and what they give: one row per generated route that has it among its substrates.
/proc/_reagent_routes_from(reagent_id as text) as /list /*returns: list(list(text = list(null|text)|null|num|text))*/
	var/list/out /*: list(list(text = list(null|text)|null|num|text)) */ = list()
	for(var/route_id in GLOB.chem_routes)
		var/datum/chem_route/R = GLOB.chem_routes[route_id]
		if(!(reagent_id in R.from))
			continue
		var/datum/chem_process/P = chem_process_of(R.process_id)
		var/list/partners /*: list(null|text) */ = list()
		for(var/id in R.takes)
			if(id != reagent_id)
				partners += reagent_display_name(id)
		var/list/gives /*: list(null|text) */ = list()
		for(var/list/row as anything in R.makes)
			gives += reagent_display_name(row[1])
		out += list(list(
			"process"  = P ? P.name : "Clash",
			"kind"     = R.kind,
			"with"     = partners,
			"gives"    = gives,
			"product"  = R.matched,
			"low"      = R.band_base ? _book_celsius(R.band_base[2]) : null,
			"high"     = R.band_base ? _book_celsius(R.band_base[3]) : null,
		))
	return out
