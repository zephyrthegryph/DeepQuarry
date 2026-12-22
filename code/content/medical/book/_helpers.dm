// FluffStation Medical Reference — shared helper(s) that don't fit a single tab.
//
// _condition_name() resolves a /datum/affliction
// typepath to its display name by reading the prototype. Used from
// multiple tab builders (conditions complications, causes produces,
// surgeries treats) to render condition cross-links.

/proc/_condition_name(typepath /*: path */) as text
	if(!ispath(typepath, /datum/affliction))
		return "[typepath]"
	var/datum/affliction/proto = proto_of(typepath)
	return proto.name

/datum/affliction
	/// Listed in the reference book, content audits and debug pickers.
	/// FALSE for structural afflictions (injury loads) and runtime-configured
	/// ones (GM custom afflictions) that have no authored clinical picture.
	var/catalogued = TRUE as num
	/// TRUE when the condition recedes on its own once its cause is gone
	/// (its progress() turns progression negative), so it needs no cure.
	var/recedes_without_cause = FALSE as num

// Simple-body injury loads are bookkeeping, not diagnoses.
/datum/affliction/load
	catalogued = FALSE

// Abstract family bases: only their concrete subtypes are real diagnoses (abstract_type, so the subtypes stay catalogued).
/datum/affliction/venom
	abstract_type = /datum/affliction/venom
/datum/affliction/poisoning
	abstract_type = /datum/affliction/poisoning
/datum/affliction/synthetic
	abstract_type = /datum/affliction/synthetic
/datum/affliction/wound
	abstract_type = /datum/affliction/wound
/datum/affliction/wound/synthetic
	abstract_type = /datum/affliction/wound/synthetic
// Marker left on a stump; not something to diagnose or treat.
/datum/affliction/wound/lost_limb
	catalogued = FALSE

/// Every catalogued /datum/affliction subtype. Built once. Abstract family
/// bases (`abstract_type` == their own type) are skipped.
/proc/build_catalogued_affliction_types() as /list /*returns: list(path)*/
	var/list/types /*: list(path) */ = list()
	for(var/T /*: path /datum/affliction */ in subtypesof(/datum/affliction))
		var/datum/affliction/typed /*: path /datum/affliction */ = T
		// Checked before building a prototype: uncatalogued families
		// (engineered contagion strains) have constructors with side effects.
		if(!initial(typed.catalogued))
			continue
		var/datum/affliction/proto = proto_of(T)
		if(proto.catalogued && proto.abstract_type != T)
			types += T
	return types

GLOBAL_TABLE(catalogued_affliction_types, GLOBAL_PROC_REF(build_catalogued_affliction_types)) //: list(text = list(path))

/// One reading a drug masks on instruments (HIDE_* in code/defines/content/drug_profile.dm) in the book's words.
GLOBAL_LIST_INIT(hide_labels, list( //: list(text = text)
	HIDE_PAIN                = "the patient's pain level and every pain finding", \
	HIDE_PAIN_LOCATION       = "where it hurts", \
	HIDE_ORGAN_MILD          = "mild organ damage", \
	HIDE_PULSE_IRREGULAR     = "an irregular pulse (reads as a normal rhythm)", \
	HIDE_INTERNAL_BLEEDING   = "internal bleeding", \
	HIDE_LUNG_HEART          = "lung and heart damage", \
	HIDE_FEVER               = "fever (the temperature reads normal)", \
	HIDE_SYMPTOM_SUPPRESSION = "withdrawal and similar signs", \
))

/// The label of a HIDE_* key.
/proc/hide_label(key) as text
	return GLOB.hide_labels[key] || "[key]"
