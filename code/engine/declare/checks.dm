// engine core: checks (doc/rewrite/archive/object_model_core.md section H).
//
// A check spec is any of:
//   /datum/requirement_definition/powered                   a check type, no parameter
//   list(/datum/requirement_definition/in_range = 1)         a parameterised check (the CHECK() macro is gone: admission.md wave 8)
//   "machine_usable"                           a named check from a bundle's `checks`
//   ALL_OF(a, b), ANY_OF(a, b), NOT_OF(a)      combinators over specs
// Every spec compiles once to a cached instance, keyed by value, so equal
// specs share one instance. A combinator's depends_on is the union of its parts.
//
// Single-entity checks read `target` when given, else `actor`. Actor-side
// checks (holding, wearing, stat_at_most, ...) always read the actor.

/proc/definition_check_get(spec /*: nested(num|text|path|/datum/entry/part|/datum/requirement_definition|null) */, datum/definition_registry/reg) as /datum/requirement_definition
	reg = reg || definition_registry()
	if(isnull(spec))
		return null
	if(istype(spec, /datum/requirement_definition))
		return spec
	var/key = definition_spec_key(spec, reg)
	if(!key)
		return null
	var/datum/requirement_definition/C = reg.checks_cache[key]
	if(C)
		return C
	if(istext(spec))
		if(!reg.named_checks.Find(spec))
			return null
		// Guard against a name referring to itself.
		reg.checks_cache[key] = new /datum/requirement_definition/combinator
		C = definition_check_get(reg.named_checks[spec], reg)
		if(reg.checks_cache)
			reg.checks_cache -= key
		if(!C)
			return null
		reg.checks_cache[key] = C
		return C
	if(ispath(spec, /datum/requirement_definition))
		C = new spec
	else if(islist(spec))
		var/list/L = spec
		var/check_op = length(L) ? L[1] : null
		if(istext(check_op) && (check_op in list("all", "any", "not")))
			var/datum/requirement_definition/combinator/combo = new
			combo.op = check_op
			combo.parts = list()
			for(var/i in 2 to length(L))
				var/datum/requirement_definition/part = definition_check_get(L[i], reg)
				if(!part)
					return null
				LAZYADD(combo.parts, part)
				combo.depends_on |= part.depends_on
			if(!length(combo.parts) || (combo.op == "not" && length(combo.parts) != 1))
				return null
			C = combo
		else if(length(L) == 1 && ispath(L[1], /datum/requirement_definition))
			var/path = L[1]
			C = new path
			C.arg = L[path]
		else
			return null
	else
		return null
	C.key = key
	reg.checks_cache[key] = C
	return C

/// A value key for a spec: equal specs get equal keys.
/proc/definition_spec_key(spec /*: nested(num|text|path|/datum/entry/part|/datum/requirement_definition|null) */, datum/definition_registry/reg) as text
	if(istext(spec))
		return "name:[spec]"
	if(ispath(spec))
		return "[spec]"
	if(!islist(spec))
		return null
	var/list/L = spec
	if(length(L) && istext(L[1]) && (L[1] in list("all", "any", "not")))
		var/list/parts /*: list(null|text) */ = list()
		for(var/i in 2 to length(L))
			var/part = definition_spec_key(L[i], reg)
			if(!part)
				return null
			parts += part
		return "[L[1]]([jointext(parts, ",")])"
	if(length(L) == 1 && ispath(L[1]))
		var/arg = L[L[1]]
		return "[L[1]]=[islist(arg) ? json_encode(arg) : "[arg]"]"
	return null

/datum/requirement_definition/combinator
	var/op //: text|null
	var/list/parts //: list(/datum/requirement_definition)

/datum/requirement_definition/combinator/why_not(datum/actor, datum/target)
	switch(op)
		if("all")
			for(var/datum/requirement_definition/part as anything in parts)
				var/reason = part.why_not(actor, target)
				if(!isnull(reason))
					return reason
			return null
		if("any")
			var/first
			for(var/datum/requirement_definition/part as anything in parts)
				var/reason = part.why_not(actor, target)
				if(isnull(reason))
					return null
				first = first || reason
			return first
		if("not")
			var/datum/requirement_definition/part = parts[1]
			return isnull(part.why_not(actor, target)) ? "not allowed" : null
	return "malformed check"

/// The parameter, resolved against the actor (FROM_VAR etc).
/datum/requirement_definition/proc/param(datum/actor) /*returns: json|path|/datum*/
	return definition_read(actor, arg)

/// The one entity a single-entity check reads.
/datum/requirement_definition/proc/subject(datum/actor, datum/target) as /datum
	return target || actor
