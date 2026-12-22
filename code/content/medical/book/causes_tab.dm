// FluffStation Medical Reference — Triggers tab builder (the TGUI key is still "causes").
//
// Iterates affliction_triggers_registry() and emits one entry per trigger
// with its display name, category, kind (damage / organ damage /
// progression / blood loss / infection / metric), and the afflictions it
// can produce. Also holds the trigger-shape helpers used elsewhere:
// _affliction_trigger_kind, _affliction_trigger_link, and _cure_type_for.

/proc/_book_causes() as /list /*returns: list(list(text = list(list(text = null|num|text))|null|text))*/
	var/list/out /*: list(list(text = list(list(text = null|num|text))|null|text)) */ = list()
	for(var/datum/affliction_trigger/c as anything in affliction_triggers_registry())
		var/list/entry /*: list(text = list(list(text = null|num|text))|null|text) */ = list()
		entry["id"]          = "[c.type]"
		entry["name"]        = c.name
		entry["category"]    = c.category || "Trauma"
		entry["subcategory"] = c.subcategory
		entry["description"] = c.description
		entry["kind"]        = _affliction_trigger_kind(c)
		var/list/produces_out /*: list(list(text = null|num|text)) */ = list()
		for(var/datum/affliction_trigger_outcome/o as anything in c.produces)
			var/list/po /*: list(text = null|num|text) */ = list()
			po["id"]   = "[o.condition_type]"
			po["name"] = _condition_name(o.condition_type)
			po["band"] = describe_cascade_chance(o.chance)
			po["tier"] = o.tier  // present for organ-damage tiered causes
			po["requires_present"] = o.requires_present ? _condition_name(o.requires_present) : null
			po["requires_absent"]  = o.requires_absent ? _condition_name(o.requires_absent) : null
			produces_out += list(po)
		entry["produces"] = produces_out
		out += list(entry)
	return out


/proc/_affliction_trigger_kind(datum/affliction_trigger/c) as text
	if(istype(c, /datum/affliction_trigger/injury))
		return "damage"
	if(istype(c, /datum/affliction_trigger/organ_integrity))
		return "organ damage"
	if(istype(c, /datum/affliction_trigger/progression))
		return "progression"
	if(istype(c, /datum/affliction_trigger/blood_loss))
		return "blood loss"
	if(istype(c, /datum/affliction_trigger/infection))
		return "infection"
	if(istype(c, /datum/affliction_trigger/metric))
		return "metric"
	return "trigger"

/proc/_affliction_trigger_link(datum/affliction_trigger/c) as /list /*returns: list(text = null|text)*/
	return list("id" = "[c.type]", "name" = c.name, "kind" = _affliction_trigger_kind(c))


/// Returns either "curative" or "stabilising" for a condition typepath.
/// Cause-driven conditions (re-evaluated each tick by the emergent /
/// metric dispatchers) get "stabilising" because their cured_by chems
/// only suppress symptoms while the underlying cause holds; the
/// condition re-spawns once the chem wears off. One-shot conditions
/// (damage_event / severity_gate cascades) get "curative" because their
/// cured_by chems can permanently clear the condition.
/proc/_cure_type_for(condition_typepath /*: path */) as text
	// Chem-driven conditions clear when the chem leaves — they don't
	// need their own affliction_trigger record but they're still
	// stabilising-style (cured_by reagents only suppress while present).
	var/datum/affliction/proto = proto_of(condition_typepath)
	if(length(proto.caused_by_chems))
		return "stabilising"
	for(var/datum/affliction_trigger/c as anything in affliction_triggers_producing(condition_typepath))
		if(istype(c, /datum/affliction_trigger/organ_integrity))
			return "stabilising"
		if(istype(c, /datum/affliction_trigger/metric))
			return "stabilising"
		if(istype(c, /datum/affliction_trigger/blood_loss))
			return "stabilising"
		if(istype(c, /datum/affliction_trigger/infection))
			return "stabilising"
	return "curative"
