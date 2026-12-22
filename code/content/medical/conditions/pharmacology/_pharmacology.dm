// Pharmacological conditions: chem side effects, drug interactions and
// overdoses, split by drug class across this folder.
//
// These conditions are spawned by the chem dispatcher (check_chem_conditions
// in emergent.dm) while the relevant reagent(s) are in the body above a
// threshold. They despawn automatically when the chems clear — the patient
// doesn't have to do anything special to recover, the effect just fades.
//
// They are intentionally low-impact below overdose: mild symptoms that
// complicate the diagnostic picture rather than threaten the patient. A medic
// who sees "confusion" on a brain-damage patient who's been dosed with
// alkysine has to work out whether the confusion is the brain damage
// (worsening) or the alkysine (expected side effect).
//
// Each condition declares its trigger via `caused_by_chems`:
//   list(REAGENT_ID = threshold)                — single chem: side effect / overdose
//   list(A = threshold, B = threshold)          — multi-chem: interaction
// `caused_by_chems_organ` sets the host organ for the spawned condition.
//
// The three families below carry the shared header (category, subcategory,
// no natural progression); concrete conditions only declare what is theirs.
// Staged overdoses build their Mild -> Severe -> Critical table with
// overdose_stages() and chem_stage().

/// Shared by every pharmacological condition: the dispatcher adds and clears
/// them with the chem, so they never progress on their own.
/datum/affliction/chem_side_effect
	abstract_type = /datum/affliction/chem_side_effect
	category = "Pharmacological"
	subcategory = "Side effect"
	progression_rate = 0

/// Two chems in the body together. Silent markers (no symptoms) exist only to
/// scale another chem's effectiveness through `interferes_with`.
/datum/affliction/chem_interaction
	abstract_type = /datum/affliction/chem_interaction
	category = "Pharmacological"
	subcategory = "Interaction"
	progression_rate = 0

/// A reagent above its `overdose` threshold. Thresholds match the reagent
/// declarations (code/modules/reagents/reagents/content/medicine.dm); severity scales
/// with the excess (chem_scaling), and the reagent's encyclopedia entry links
/// straight to the condition.
/datum/affliction/overdose
	abstract_type = /datum/affliction/overdose
	category = "Pharmacological"
	subcategory = "Overdose"
	progression_rate = 0
	chem_scaling = TRUE
	/// P2-D5: the Mild -> Severe -> Critical table as data, built once per type
	/// into the affliction_stages table. Three entries, each
	/// list(symptom_pool, min_symptoms, max_symptoms[, extra stage keys]).
	var/list/overdose_stage_data //: list(tuple(list(path = num), num, num)|tuple(list(path = num), num, num, record(always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)))

/// One generic builder for every overdose: `overdose_stage_data` becomes the
/// stage table, built once per type.
TYPE_TABLE(/datum/affliction/overdose, affliction_stages, build_overdose_stage_table(overdose_stage_data))

/// Stage table from overdose data, or null for malformed data (logged).
/proc/build_overdose_stage_table(list/data /*: list(tuple(list(path = num), num, num)|tuple(list(path = num), num, num, record(always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)))|null */) as /list /*returns: list(text = record(symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null))*/
	if(!length(data))
		return null
	if(length(data) != 3)
		stack_trace("overdose stage data needs exactly three stages, got [length(data)]")
		return null
	var/list/stages = list()
	for(var/list/entry as anything in data)
		if(!islist(entry) || length(entry) < 3)
			stack_trace("malformed overdose stage entry")
			return null
		stages += list(chem_stage(entry[1], entry[2], entry[3], length(entry) >= 4 ? entry[4] : null))
	return overdose_stages(stages[1], stages[2], stages[3])

/// One stage of a staged pharmacological condition: its symptom pool, how
/// many of those symptoms show, and any other stage keys (organ damage,
/// "factors", "always_spawns", emotes...).
// dm-health: alias ChemStageExtra = record<always_spawns?:list<typepath</datum/affliction>>,factors?:alist<num,num>,organ_damage_per_tick?:num,organ_damage_targets?:list<text>,organ_damage_type?:oneof<num,text>>
// dm-health: alias ChemStage = merge<record<symptom_pool:assoc<typepath</datum/affliction_symptom>,num>?,min_symptoms:num?,max_symptoms:num?>,@ChemStageExtra>
// dm-health: param symptom_pool assoc<typepath</datum/affliction_symptom>,num>
// dm-health: param min_symptoms num
// dm-health: param max_symptoms num
// dm-health: param extra @ChemStageExtra?
/proc/chem_stage(list/symptom_pool /*: list(path = num) */, min_symptoms as num, max_symptoms as num, list/extra /*: record(always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)|null */) as /list /*returns: record(symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null)*/
	. = list("symptom_pool" = symptom_pool, "min_symptoms" = min_symptoms, "max_symptoms" = max_symptoms)
	if(extra)
		for(var/key in extra)
			.[key] = extra[key]

/// The Mild -> Severe -> Critical stage table every overdose uses.
// dm-health: param mild @ChemStage
// dm-health: param severe @ChemStage
// dm-health: param critical @ChemStage
// dm-health: returns assoc<text,@ChemStage?>
/proc/overdose_stages(list/mild /*: record(symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null) */, list/severe /*: record(symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null) */, list/critical /*: record(symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null) */) as /list /*returns: list(text = record(symptom_pool = list(path = num)|null, min_symptoms = num|null, max_symptoms = num|null, always_spawns = list(path)|null, factors = alist(num = num)|null, organ_damage_per_tick = num|null, organ_damage_targets = list(text)|null, organ_damage_type = num|text|null))*/
	return list("Mild" = mild, "Severe" = severe, "Critical" = critical)
