// FluffStation Medical Reference — Conditions tab builder.
//
// Walks every /datum/affliction subtype, instantiates a
// prototype, and emits one TGUI entry per condition: clinical picture,
// cures (with cure-type curative/stabilising), worsens, caused-by
// causes, forward complications (via severity_gate + organ_damage
// causes), surgeries that treat it, and per-stage symptom/effect data.

/proc/_book_conditions() as /list /*returns: list(list(text = json))*/
	var/list/out = list()
	for(var/T in GLOBAL_TABLE_GET(catalogued_affliction_types))
		var/datum/affliction/proto = proto_of(T)
		var/list/entry = list()
		entry["id"]              = "[T]"
		entry["name"]            = proto.name
		entry["category"]        = proto.category || "General"
		entry["subcategory"]     = proto.subcategory
		entry["description"]     = proto.clinical_description || ""
		// Chem-driven conditions clear as soon as the trigger reagent
		// drops below threshold — they're presence-gated, not
		// severity-gated. The standard "stable until treated" /
		// "self-resolving" labels would lie about that.
		if(length(proto.caused_by_chems))
			entry["progression"] = "clears as the chem leaves the body"
		else
			entry["progression"] = describe_progression(proto.progression_rate)

		// Cures and worsens.
		// Cures resolve treatment tags to concrete reagents so the reader
		// sees every drug that works, generics included.
		var/list/cures = list()
		var/list/effective_cures = proto.effective_cures()
		for(var/id in effective_cures)
			cures += list(list(
				"id"   = id,
				"name" = reagent_display_name(id),
				"band" = describe_cure_strength(effective_cures[id]),
			))
		entry["cures"] = cures
		// The mechanisms themselves, so a doctor can reason about
		// unlisted treatments that carry the same tag.
		var/list/mechanisms /*: list(list(text = null|text)) */ = list()
		for(var/tag in proto.treated_by)
			mechanisms += list(list(
				"name" = treatment_tag_name(tag),
				"band" = describe_cure_strength(proto.treated_by[tag]),
			))
		entry["mechanisms"] = mechanisms
		var/list/harmful_mechanisms /*: list(list(text = null|text)) */ = list()
		for(var/tag in proto.worsened_by_tags)
			harmful_mechanisms += list(list(
				"name" = treatment_tag_name(tag),
				"band" = describe_worsen_strength(proto.worsened_by_tags[tag]),
			))
		entry["harmful_mechanisms"] = harmful_mechanisms
		// Niche overdose cures: any reagent whose OD condition lists
		// THIS condition in its od_cures_externally drains. These are
		// dangerous-but-effective backup cures (bicaridine OD draining
		// subdural hematoma, cordradaxon OD restarting a stopped heart).
		// Surfaced as a separate "Overdose" group so a medic reading
		// this condition's cures sees both the safe path and the
		// chemical brute-force path.
		var/list/od_cures = list()
		for(var/CT in GLOBAL_TABLE_GET(catalogued_affliction_types))
			var/datum/affliction/od_proto = proto_of(CT)
			if(od_proto.subcategory != "Overdose")
				continue
			if(!length(od_proto.od_cures_externally))
				continue
			if(!(T in od_proto.od_cures_externally))
				continue
			if(length(od_proto.caused_by_chems) != 1)
				continue
			for(var/id in od_proto.caused_by_chems)
				od_cures += list(list(
					"id"   = id,
					"name" = reagent_display_name(id),
					"band" = describe_cure_strength(od_proto.od_cures_externally[T]),
				))
		entry["od_cures"] = od_cures

		// "Curative" vs "stabilising": cause-driven conditions (spawned
		// by re-evaluating causes — organ_damage / metric_threshold /
		// blood_loss / germ_level) re-spawn while their cause holds, so
		// their `cured_by` reagents only suppress symptoms. One-shot
		// conditions (damage_event / severity_gate cascades) are cleared
		// permanently once severity hits zero. The book reader uses this
		// to know whether they're chasing a fix or buying time.
		entry["cure_type"] = _cure_type_for(T)

		var/list/worsens = list()
		var/list/effective_worsens = proto.effective_worsens()
		for(var/id in effective_worsens)
			worsens += list(list(
				"id"   = id,
				"name" = reagent_display_name(id),
				"band" = describe_worsen_strength(effective_worsens[id]),
			))
		entry["worsens"] = worsens

		// Causes: every cause whose `produces` lists this type. The
		// entries name the cause's display name and id — the book links
		// these to the Causes tab.
		//
		// OD conditions also hardwire spawns from their Critical stage
		// via `always_spawns` (replacing the old severity_gate cascade).
		// We surface these as direct condition→condition links rather
		// than synthesising a cause datum: the OD itself IS the cause
		// of the complication.
		var/list/causes /*: list(list(text = null|text)|list(text = text)) */ = list()
		for(var/datum/affliction_trigger/c as anything in affliction_triggers_producing(T))
			causes += list(_affliction_trigger_link(c))
		for(var/datum/affliction/od_proto as anything in _conditions_spawning(T))
			causes += list(list(
				"id"   = "[od_proto.type]",
				"name" = "[od_proto.name] (Critical)",
				"kind" = "condition",
			))
		entry["causes"] = causes

		// Chem-driven causes are a separate channel: the condition's
		// own `caused_by_chems` table lists reagent IDs and thresholds.
		// Emitted as a single row per condition — the row's `chems` list
		// is every reagent the condition needs above its threshold (one
		// chem for side-effect / OD conditions, two-or-more for
		// interaction conditions). The TGUI renders each row as a
		// separate line with "+" between chems, making it visually
		// obvious when a condition is an interaction.
		var/list/caused_by_reagents /*: list(list(text = list(list(text = null|text)))) */ = list()
		if(length(proto.caused_by_chems))
			var/list/chems /*: list(list(text = null|text)) */ = list()
			for(var/reagent_id in proto.caused_by_chems)
				chems += list(list(
					"id"   = reagent_id,
					"name" = reagent_display_name(reagent_id),
				))
			caused_by_reagents += list(list("chems" = chems))
		entry["caused_by_reagents"] = caused_by_reagents

		// Complications: forward links from this condition, grouped by
		// the cause they flow through. Two cause kinds contribute:
		//   - severity_gate causes whose source is this condition,
		//   - organ_damage causes watching an organ this condition
		//     damages.
		// Each entry shape: {cause_id, cause_name, conditions:[...]} so
		// the book can render the cause as a clickable section label
		// with the produced conditions as inline buttons.
		// Build (cause_id, cause_name, conditions[]) entries. Multiple
		// outcomes on a single cause that point at the same condition
		// (different stages of the same emergent) collapse into one
		// link — we dedupe by condition typepath. We also skip any
		// outcome that points at THIS condition (self-loop: e.g.
		// "Heart damage" complications would otherwise list "Heart
		// damage" itself because the heart_damage condition damages
		// the heart which the same cause watches).
		var/list/complications = list()
		var/list/comp_seen_causes /*: list(text = num) */ = list()  // dedupe cause groups across all sources
		for(var/datum/affliction_trigger/progression/g as anything in affliction_progression_gates_from(T))
			var/list/produced /*: list(list(text = null|text)) */ = list()
			var/list/seen /*: list(text = num) */ = list()
			for(var/datum/affliction_trigger_outcome/o as anything in g.produces)
				if(o.condition_type == T)
					continue
				if(seen["[o.condition_type]"])
					continue
				seen["[o.condition_type]"] = TRUE
				produced += list(list(
					"id"   = "[o.condition_type]",
					"name" = _condition_name(o.condition_type),
				))
			if(length(produced))
				comp_seen_causes["[g.type]"] = TRUE
				complications += list(list(
					"cause_id"   = "[g.type]",
					"cause_name" = g.name,
					"conditions" = produced,
				))
		// Walk both the prototype and every authored stage to collect
		// the full set of damage types this condition can deal. Per-stage
		// organ damage (different organs at different OD stages) all
		// surfaces here, alongside mob-wide damage types (tox/oxy) which
		// resolve to their metric_threshold cause.
		var/list/dam_pairs = list()  // "type|tag" → TRUE for dedupe
		_collect_damage_pairs(proto.organ_damage_type, proto.organ_damage_targets, proto.organ_damage_per_tick, proto.location, proto.caused_by_chems_organ, dam_pairs)
		var/list/proto_stages /*: list(text = record(name = text|null, description = text|null, pain_at_max = num|null, consciousness_at_max = num|null, symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)) */ = TYPE_TABLE_GET(proto, affliction_stages)
		if(islist(proto_stages))
			for(var/sid in proto_stages)
				var/list/sd = proto_stages[sid]
				if(!sd)
					continue
				var/sd_type = isnull(sd["organ_damage_type"]) ? proto.organ_damage_type : sd["organ_damage_type"]
				var/list/sd_targets = isnull(sd["organ_damage_targets"]) ? proto.organ_damage_targets : sd["organ_damage_targets"]
				var/sd_rate = isnull(sd["organ_damage_per_tick"]) ? proto.organ_damage_per_tick : sd["organ_damage_per_tick"]
				_collect_damage_pairs(sd_type, sd_targets, sd_rate, proto.location, proto.caused_by_chems_organ, dam_pairs)
		// For each damage (type, tag) pair, find the matching cause and
		// emit it as a complication group whose conditions are the
		// failures the cause spawns.
		for(var/pair_key in dam_pairs)
			var/list/parts /*: list(text) */ = splittext(pair_key, "|")
			var/dt = parts[1]
			var/tag = (length(parts) >= 2) ? parts[2] : ""
			// Systemic toxin injury feeds the systemic affliction
			// directly — no trigger record in between.
			if(dt == "tox")
				var/pool_type = /datum/affliction/toxic_poisoning
				if(pool_type == T || comp_seen_causes["[pool_type]"])
					continue
				comp_seen_causes["[pool_type]"] = TRUE
				complications += list(list(
					"cause_id"   = null,
					"cause_name" = "Systemic toxicity",
					"conditions" = list(list(
						"id"   = "[pool_type]",
						"name" = _condition_name(pool_type),
					)),
				))
				continue
			var/datum/affliction_trigger/dc = _organ_damage_cause_for(tag)
			if(!dc)
				continue
			if(comp_seen_causes["[dc.type]"])
				continue
			comp_seen_causes["[dc.type]"] = TRUE
			var/list/produced /*: list(list(text = null|text)) */ = list()
			var/list/seen /*: list(text = num) */ = list()
			for(var/datum/affliction_trigger_outcome/o as anything in dc.produces)
				if(o.condition_type == T)
					continue
				if(seen["[o.condition_type]"])
					continue
				seen["[o.condition_type]"] = TRUE
				produced += list(list(
					"id"   = "[o.condition_type]",
					"name" = _condition_name(o.condition_type),
				))
			if(length(produced))
				complications += list(list(
					"cause_id"   = "[dc.type]",
					"cause_name" = dc.name,
					"conditions" = produced,
				))
		// Hardwired stage spawns: any stage of THIS condition with a
		// non-empty always_spawns list contributes a complication group
		// labelled by the stage. OD conditions use this for their
		// Critical-stage cascades.
		var/list/own_stages /*: list(text = record(name = text|null, description = text|null, pain_at_max = num|null, consciousness_at_max = num|null, symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)) */ = TYPE_TABLE_GET(proto, affliction_stages)
		if(islist(own_stages))
			for(var/sid in own_stages)
				var/list/sd = own_stages[sid]
				var/list/spawns = sd && sd["always_spawns"]
				if(!length(spawns))
					continue
				var/list/produced /*: list(list(text = null|text)) */ = list()
				var/list/seen /*: list(text = num) */ = list()
				for(var/spawn_type in spawns)
					if(spawn_type == T)
						continue
					if(seen["[spawn_type]"])
						continue
					seen["[spawn_type]"] = TRUE
					produced += list(list(
						"id"   = "[spawn_type]",
						"name" = _condition_name(spawn_type),
					))
				if(length(produced))
					complications += list(list(
						"cause_id"   = null,
						"cause_name" = "[sid] stage",
						"conditions" = produced,
					))
		entry["complications"] = complications

		// Surgeries that treat this condition. The book renders each as
		// a clickable link to the Surgery tab.
		var/list/surgeries_treating /*: list(list(text = text)) */ = list()
		for(var/datum/surgical_step/S as anything in surgical_steps_answering()[T])
			surgeries_treating += list(list(
				"id"   = "[S.type]",
				"name" = S.name,
			))
		entry["surgeries"] = surgeries_treating

		// Staged conditions emit one entry per stage with that stage's
		// data; non-staged conditions emit a single anonymous "stage"
		// containing the default symptom_pool. The TGUI side renders
		// one section per stage. Damage isn't surfaced here — it folds
		// into the Complications section above so each damage type
		// shows up as a clickable cause link with the failures it can
		// spawn, without doubling up as a separate per-stage block.
		var/list/stages /*: list(text = record(name = text|null, description = text|null, pain_at_max = num|null, consciousness_at_max = num|null, symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)) */ = TYPE_TABLE_GET(proto, affliction_stages)
		var/list/stages_out = list()
		if(stages)
			for(var/stage_id in stages)
				var/list/sd = stages[stage_id]
				stages_out += list(_emit_stage(stage_id, sd["name"], sd["description"], sd["symptom_pool"], body_factor_describe(sd["factors"])))
		else
			stages_out += list(_emit_stage(null, null, null, proto.symptom_pool, body_factor_describe(proto.factors, " at full severity")))
		entry["stages"] = stages_out
		// Keep entry["symptoms"] for back-compat: union of all stages'
		// symptoms so a casual reader sees what the condition can show.
		var/list/union_symptoms = list()
		var/list/seen_symptoms = list()
		for(var/list/sout in stages_out)
			for(var/list/s in sout["symptoms"])
				if(seen_symptoms[s["id"]])
					continue
				seen_symptoms[s["id"]] = TRUE
				union_symptoms += list(s)
		entry["symptoms"] = union_symptoms
		// The seizure condition: what raises and lowers a body's proneness to it.
		if(T == /datum/affliction/seizure)
			entry["raised_by"] = _seizure_proneness_sources()

		out += list(entry)
	out += _book_body_state_conditions()
	return out

/// Conditions the body keeps as state rather than as an affliction (withdrawal, ear damage): a plain entry each, so a doctor can look them up
/// and learn what the scanners read for them. Same shape as the entries above.
/proc/_book_body_state_conditions() as /list /*returns: list(list(text = json))*/
	return list(
		_plain_condition_entry("body_state/withdrawal", "withdrawal", "Dependence", \
			"A body that has come to depend on a chemical goes into withdrawal when it runs short: cravings, chills, weakness and vomiting that get worse the longer it goes without. The basic analyzer reads \"chemical dependance, with signs of withdrawal\"; the improved analyzer names the drug; the advanced analyzer also recommends treatment. A dose of the drug ends it for a while.", \
			"fades very slowly without the drug, and ends the moment the dependence is gone", \
			list(list("id" = REAGENT_ID_INAPROVALINE, "name" = reagent_display_name(REAGENT_ID_INAPROVALINE), "band" = describe_cure_strength(0.4))), \
			list("cravings (\"You're dying for some...\")", "chills and pallor", "weakness and vomiting")),
		_plain_condition_entry("body_state/ear_damage", "ear damage and deafness", "Senses", \
			"Flashbangs, concussive blasts and loud weapons damage the ears. Mild damage rings and muffles and heals on its own; wearing ear protection speeds it up. Past a heavy dose the damage does not heal by itself. The basic analyzer reads the degree of ear damage and any deafness.", \
			"mild damage heals slowly; severe damage does not", \
			list(list("id" = REAGENT_ID_COCHLEXINE, "name" = reagent_display_name(REAGENT_ID_COCHLEXINE), "band" = describe_cure_strength(2))), \
			list("ringing and muffled hearing", "deafness")),
		_plain_condition_entry("body_state/destroyed_eardrum", "destroyed eardrum", "Senses", \
			"Heavy noise or blast can destroy an eardrum outright (ear damage past the permanent line). No drug rebuilds it. The basic analyzer reads severe, permanent-looking damage to the ears. The Repair Eardrum surgery on the opened head rebuilds the drum; cochlexine then heals what is left.", \
			"does not heal; needs the Repair Eardrum surgery, then cochlexine", \
			list(list("id" = REAGENT_ID_COCHLEXINE, "name" = reagent_display_name(REAGENT_ID_COCHLEXINE), "band" = describe_cure_strength(2))), \
			list("deafness")),
		_plain_condition_entry("body_state/cataracts", "cataracts", "Senses", \
			"A clouded lens that blinds the patient, from a welding flash or other eye injury. The body scanner reads cataracts, and the advanced analyzer's guidance names the cure: the Remove Cataracts surgery on the opened head. Imidazoline mends the eye itself but cannot clear a clouded lens.", \
			"does not clear on its own; needs the Remove Cataracts surgery", \
			list(), \
			list("blindness")),
		_plain_condition_entry("body_state/abnormal_tissue_mass", "abnormal tissue mass (tumour)", "Growths", \
			"A tumour grows in a limb or the torso, from radiation or other causes, and eventually does its host harm. The body scanner reads an abnormal tissue mass and where it is. It does not answer to drugs: the Resect Necrotic Tissue surgery cuts it out (so does Remove Organ).", \
			"keeps growing; needs surgery", \
			list(), \
			list("pain at the site", "malaise")),
		_plain_condition_entry("body_state/parasitic_organism", "parasitic organism", "Growths", \
			"A parasite lodged in the head, chest or abdomen feeds on its host and does odd things to them. The body scanner reads a parasitic organism and where it is. Anthelmin kills it over a few minutes; the Resect Necrotic Tissue surgery cuts it out.", \
			"stays until it is killed or cut out", \
			list(list("id" = REAGENT_ID_ANTHELMIN, "name" = reagent_display_name(REAGENT_ID_ANTHELMIN), "band" = describe_cure_strength(1))), \
			list("hunger", "odd urges")),
	)

/// One book entry for a body-state condition: the whole shape of a catalogue entry, with the lists a state has no data for left empty.
/proc/_plain_condition_entry(id as text, name as text, category as text, description as text, progression as text, list/cures /*: list(list(text = null|text)) */, list/symptom_names /*: list(text) */) as /list /*returns: list(text = json)*/
	var/list/symptoms /*: list(list(text = null|text)) */ = list()
	for(var/symptom_name in symptom_names)
		symptoms += list(list("id" = "[id]/[symptom_name]", "name" = symptom_name, "frequency" = describe_symptom_frequency(60)))
	return list(
		"id" = id,
		"name" = name,
		"category" = category,
		"subcategory" = null,
		"description" = description,
		"progression" = progression,
		"cures" = cures,
		"mechanisms" = list(),
		"harmful_mechanisms" = list(),
		"od_cures" = list(),
		"cure_type" = "stabilising",
		"worsens" = list(),
		"causes" = list(),
		"caused_by_reagents" = list(),
		"complications" = list(),
		"surgeries" = list(),
		"stages" = list(list("id" = null, "name" = null, "description" = null, "symptoms" = symptoms, "effects" = list())),
		"symptoms" = symptoms,
	)


/// Build one stage entry for the book: id, name (override), description,
/// symptom list with frequency bands, and the body-factor effects (lines
/// from body_factor_describe()).
/proc/_emit_stage(stage_id, stage_name, stage_desc, list/symptom_pool, list/effects) as /list /*returns: list(text = json)*/
	var/list/syms /*: list(list(text = null|text)) */ = list()
	if(symptom_pool)
		for(var/sym_path in symptom_pool)
			var/datum/affliction_symptom/S = proto_of(sym_path)
			syms += list(list(
				"id"        = "[sym_path]",
				"name"      = S.name,
				"frequency" = describe_symptom_frequency(symptom_pool[sym_path]),
			))
	return list(
		"id"          = stage_id,
		"name"        = stage_name,
		"description" = stage_desc,
		"symptoms"    = syms,
		"effects"     = effects || list(),
	)


/// Walk one (damage_type, organ_targets, rate) triple and add normalised
/// (type|tag) keys to `out` for every damage source it implies. Used by
/// the Complications builder to collect damage emitted across all stages
/// of a condition without double-counting. Tox/oxy use an empty tag.
/proc/_collect_damage_pairs(damage_type as num|text, list/organ_targets, rate as num, default_organ /*: /datum */, fallback_organ as text, list/out) as null
	if(!damage_type || !rate || rate <= 0)
		return
	if(damage_type == INJURY_TOXIN)
		out["tox|"] = TRUE
		return
	var/list/tags = list()
	if(length(organ_targets))
		for(var/t in organ_targets)
			tags += t
	else
		var/o = default_organ || fallback_organ
		if(istext(o))
			tags += o
	for(var/tag in tags)
		out["[damage_type]|[tag]"] = TRUE


/// Find the /datum/affliction_trigger/organ_integrity subtype watching a given organ
/// tag. Returns null when no cause is registered for that organ.
/proc/_organ_damage_cause_for(organ_tag as text) as /datum/affliction_trigger/organ_integrity
	if(!organ_tag)
		return null
	for(var/datum/affliction_trigger/organ_integrity/c as anything in affliction_triggers_of_kind("/datum/affliction_trigger/organ_integrity"))
		if(c.organ == organ_tag)
			return c
	return null


/// Return every condition prototype whose the affliction_stages table contains a stage
/// whose `always_spawns` list includes `target_type`. Used by the book's
/// Causes section to surface OD conditions as causes of the complication
/// they hardwire-spawn at Critical stage.
/proc/_conditions_spawning(target_type) as /list /*returns: list(/datum/affliction)*/
	var/list/out /*: list(/datum/affliction) */ = list()
	for(var/CT in GLOBAL_TABLE_GET(catalogued_affliction_types))
		var/datum/affliction/cproto = proto_of(CT)
		var/list/stages /*: list(text = record(name = text|null, description = text|null, pain_at_max = num|null, consciousness_at_max = num|null, symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)) */ = TYPE_TABLE_GET(cproto, affliction_stages)
		if(!islist(stages))
			continue
		for(var/sid in stages)
			var/list/sd = stages[sid]
			var/list/spawns = sd && sd["always_spawns"]
			if(!length(spawns))
				continue
			if(target_type in spawns)
				out += cproto
				break
	return out


/// Every reagent that moves STAT_SEIZURE_PRONENESS (its factor table), as { id, name, value, raises }: what the seizure condition lists as
/// raising or lowering the chance of a seizure. Read from the reagents, never written out here.
/proc/_seizure_proneness_sources() as /list /*returns: list(list(text = json))*/
	var/list/out = list()
	var/list/registry = SSchemistry.ready().chemical_reagents
	for(var/id in registry)
		var/datum/reagent/R = registry[id]
		var/value = R.factors ? R.factors[STAT_SEIZURE_PRONENESS] : null
		if(!value)
			continue
		out += list(list(
			"id"     = id,
			"name"   = reagent_display_name(id),
			"value"  = value,
			"raises" = value > 0,
		))
	return out
