// Unit-aware property conditions for simulation rules.
// Unit-aware simulation conditions. No library/content/provider subclass references.

// Immutable flyweights: declarations own no temporary leaves.
/proc/cond_measure(property as text, compare as text, value as num, unit as text, subject = "holder" as text) as /datum/entry
	return entry_make(SIM_ENTRY_KIND, null, list("leaf_kind" = SIM_CONDITION_MEASURE, "subject" = subject, "property" = property, "compare" = compare, "value" = value, "unit" = unit))
/proc/cond_compare(property as text, compare as text, other_property as text) as /datum/entry
	return entry_make(SIM_ENTRY_KIND, null, list("leaf_kind" = SIM_CONDITION_COMPARE, "subject" = "holder", "property" = property, "compare" = compare, "other_property" = other_property))
/proc/cond_band(property as text, lo as num, lo_unit as text, hi as num, hi_unit as text) as /datum/entry
	return entry_make(SIM_ENTRY_KIND, null, list("leaf_kind" = SIM_CONDITION_BAND, "subject" = "holder", "property" = property, "lo" = lo, "lo_unit" = lo_unit, "hi" = hi, "hi_unit" = hi_unit))

// Immutable compiled nodes. The compiled root owns every child; declarations
// are interned entries shared by declarations and are never deleted.
/datum/simulation_condition
	var/list/children //: list(/datum/simulation_condition)
	var/any = FALSE as num
	var/kind //: text|null
	var/property //: text|null
	var/compare //: text|null
	var/value //: num|text|null
	var/other_property //: text|null
	var/lo //: num|text|null
	var/hi //: num|text|null
	var/outside = FALSE as num
	var/datum/property_registry/registry_static

CAPABILITIES(/datum/simulation_condition)
	owns_many(nameof(children))
	ref_one(nameof(registry_static), /datum/property_registry)

/datum/simulation_condition/proc/holds(datum/holder) as num
	if(!registry_static || QDELETED(registry_static))
		return FALSE
	if(kind == SIM_CONDITION_GROUP)
		for(var/datum/simulation_condition/C as anything in children)
			var/held = C.holds(holder)
			if(any && held)
				return TRUE
			if(!any && !held)
				return FALSE
		return !any
	if(!holder)
		return FALSE
	var/current = registry_static.read_value(holder, property)
	if(isnull(current))
		return FALSE
	if(kind == SIM_CONDITION_BAND)
		return (current >= lo && current <= hi) != outside
	var/level = value
	if(kind == SIM_CONDITION_COMPARE)
		level = registry_static.read_value(holder, other_property)
		if(isnull(level))
			return FALSE
	return simulation_compare(current, compare, level)

// Complete metadata traversal is independent of short-circuit evaluation.
// The rule compiler may visit these same nodes; no second declaration parser.
/datum/simulation_condition/proc/leaves() as /list /*returns: list(/datum/simulation_condition)*/
	if(kind != SIM_CONDITION_GROUP)
		return list(src)
	. = list()
	for(var/datum/simulation_condition/C as anything in children)
		. += C.leaves()

/proc/simulation_compare(a, compare as text, b) as num
	switch(compare)
		if(SIM_COMPARE_GT)
			return a > b
		if(SIM_COMPARE_GTE)
			return a >= b
		if(SIM_COMPARE_LT)
			return a < b
		if(SIM_COMPARE_LTE)
			return a <= b
		if(SIM_COMPARE_EQ)
			return a == b
		if(SIM_COMPARE_NE)
			return a != b
	return FALSE

/proc/simulation_invert_compare(compare /*: text */) as text
	switch(compare)
		if(SIM_COMPARE_GT)
			return SIM_COMPARE_LTE
		if(SIM_COMPARE_GTE)
			return SIM_COMPARE_LT
		if(SIM_COMPARE_LT)
			return SIM_COMPARE_GTE
		if(SIM_COMPARE_LTE)
			return SIM_COMPARE_GT
		if(SIM_COMPARE_EQ)
			return SIM_COMPARE_NE
		if(SIM_COMPARE_NE)
			return SIM_COMPARE_EQ
	return null

/datum/simulation_condition_compiler
	var/datum/simulation_condition/scratch
	var/datum/property_registry/registry_static
	var/list/errors //: list(text)

/datum/simulation_condition_compiler/New(datum/property_registry/registry)
	..()
	rel_set(src, nameof(registry_static), registry ? registry : property_registry())

/datum/simulation_condition_compiler/proc/error(text as text) as null
	LAZYADD(errors, text)

/datum/simulation_condition_compiler/proc/measure(property as text) as /datum/property_def
	if(!registry_static || QDELETED(registry_static))
		error("property registry is unavailable")
		return null
	var/datum/property_def/D = LAZYACCESS(registry_static.defs, property)
	if(!D)
		error("unknown property [property]")
		return null
	if(D.kind != PROP_KIND_MEASURE)
		error("[property] is a tag, not a measure")
		return null
	return D

/datum/simulation_condition_compiler/proc/unit_matches(datum/property_def/D, value, unit) as num
	if(!isnum(value))
		error("compares [D.id] with [value], which is not a number")
		return FALSE
	if(unit != D.unit)
		error("compares [D.id] ([D.unit]) with [value] [isnull(unit) ? "(no unit)" : unit]")
		return FALSE
	return TRUE

/datum/simulation_condition_compiler/proc/compile(spec /*: /datum/entry */, negate = FALSE as num) as /datum
	rel_clear(src, nameof(scratch))
	var/error_count = length(errors)
	var/datum/simulation_condition/result
	try
		result = build(spec, negate)
	catch(var/exception/fault)
		rel_clear(src, nameof(scratch))
		throw fault
	if(!result || length(errors) != error_count)
		rel_clear(src, nameof(scratch))
		return null
	return rel_take(src, nameof(scratch))

/// Attach before configuration or recursion: one declared owner covers every failure.
/datum/simulation_condition_compiler/proc/allocate_node(datum/simulation_condition/parent) as /datum/simulation_condition
	var/datum/simulation_condition/node = new
	if(parent)
		rel_add(parent, nameof(parent.children), node)
	else
		rel_set(src, nameof(scratch), node)
	rel_set(node, nameof(node.registry_static), registry_static)
	return node

/datum/simulation_condition_compiler/proc/build(spec, negate = FALSE as num, datum/simulation_condition/parent = null) as /datum/simulation_condition
	// all_of(), any_of() and not() over conditions build ("all" | "any" | "not", ...) trees; with no condition among their arguments (all_of() with none
	// at all) they are requirement parts, read here as the same groups.
	if(istype(spec, /datum/entry/part/req/negation))
		var/datum/entry/part/req/negation/N = spec
		if(length(N.children) != 1)
			error("not() needs one condition")
			return null
		return build(N.children[1], !negate, parent)
	if(istype(spec, /datum/entry/part/req/all) || istype(spec, /datum/entry/part/req/any))
		var/datum/entry/part/req/R = spec
		spec = list(istype(R, /datum/entry/part/req/any) ? "any" : "all") + (R.children || list())
	if(islist(spec))
		var/list/L = spec
		if(!length(L))
			error("empty simulation condition group")
			return null
		var/form = L[1]
		if(form == "not")
			if(length(L) != 2)
				error("not() needs one condition")
				return null
			return build(L[2], !negate, parent)
		if(!(form in list("all", "any")))
			error("unsupported simulation condition group [form]")
			return null
		var/datum/simulation_condition/G = allocate_node(parent)
		G.any = (form == "any") != negate
		G.kind = SIM_CONDITION_GROUP
		for(var/i in 2 to length(L))
			if(!build(L[i], negate, G))
				return null
		return G
	if(!istype(spec, /datum/entry))
		error("simulation conditions need structured property leaves, not opaque callbacks")
		return null
	var/datum/entry/S = spec
	if(S.kind != SIM_ENTRY_KIND)
		error("simulation conditions need structured property leaves")
		return null
	if(S.args["subject"] != "holder")
		error("clauses must read the object; a rule has no actor or held item")
		return null
	var/datum/property_def/D = measure(S.args["property"])
	if(!D)
		return null
	var/list/leaf_args = S.args
	var/leaf_kind = leaf_args["leaf_kind"]
	if(leaf_kind == SIM_CONDITION_BAND)
		if(!unit_matches(D, leaf_args["lo"], S.args["lo_unit"]) || !unit_matches(D, leaf_args["hi"], S.args["hi_unit"]))
			return null
		if(leaf_args["lo"] > leaf_args["hi"])
			error("condition band on [D.id] has its bounds reversed")
			return null
	else
		if(isnull(simulation_invert_compare(leaf_args["compare"])))
			error("unknown comparison [leaf_args["compare"]]")
			return null
		if(leaf_kind == SIM_CONDITION_MEASURE)
			if(!unit_matches(D, leaf_args["value"], S.args["unit"]))
				return null
		else if(leaf_kind == SIM_CONDITION_COMPARE)
			var/datum/property_def/B = measure(leaf_args["other_property"])
			if(!B)
				return null
			if(B.unit != D.unit)
				error("compares [D.id] ([D.unit]) with [B.id] ([B.unit])")
				return null
		else
			error("unknown simulation condition leaf [leaf_kind]")
			return null
	// Every leaf is fully validated before its first allocation.
	var/datum/simulation_condition/C = allocate_node(parent)
	C.kind = leaf_kind
	C.property = leaf_args["property"]
	if(leaf_kind == SIM_CONDITION_BAND)
		C.lo = leaf_args["lo"]
		C.hi = leaf_args["hi"]
		C.outside = negate
	else
		C.compare = negate ? simulation_invert_compare(leaf_args["compare"]) : leaf_args["compare"]
		if(leaf_kind == SIM_CONDITION_MEASURE)
			C.value = leaf_args["value"]
		else
			C.other_property = leaf_args["other_property"]
	return C


CAPABILITIES(/datum/simulation_condition_compiler)
	owns_one(nameof(scratch), /datum/simulation_condition)
	ref_one(nameof(registry_static), /datum/property_registry)
