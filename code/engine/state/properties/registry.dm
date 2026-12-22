// The property registry (doc/rewrite/rules.md §1).
//
// Reads:
//   PROPERTY(thing, id) / property_of(thing, id)    instance value
//   HAS_TAG(thing, tag) / datum_has_tag(thing, tag)    instance tag
//   type_property(path, id, variant)             per-type value, no instance
//   type_has_tag(path, tag, variant)             per-type tag, no instance
//   property_aggregate(id, things)               aggregators.dm
//
// Per-type values are computed lazily the first time a type (plus variant) is
// read, from initial() and the variant table, and never stored on instances.
// Each type's table is interned: types whose values are all equal share one
// list, so thousands of item types cost a few hundred lists.
//
// Instance reads take the base provider's instance value (saved state through
// state_adapter.dm, else the type value), then fold in contributors
// (behaviours, equipment) with the property's aggregator.

/// The global registry, built and validated on first use. validate_property_registry() builds
/// it at boot and reports validation errors.
/proc/property_registry() as /datum/property_registry
	var/static/datum/property_registry/registry
	if(!registry)
		var/list/defs = list()
		for(var/path in subtypesof(/datum/property_def))
			var/datum/property_def/def /*: path /datum/property_def */ = path
			if(initial(def.id) && !initial(def.test_only))
				defs += new path
		var/list/providers = list()
		for(var/path in subtypesof(/datum/property_provider))
			var/datum/property_provider/provider /*: path /datum/property_provider */ = path
			if(initial(provider.property) && !initial(provider.test_only))
				providers += new path
		registry = new /datum/property_registry(defs, providers)
	return registry

/datum/property_registry
	/// id -> /datum/property_def
	var/list/defs //: list(text = /datum/property_def)
	/// Every provider.
	var/list/providers //: list(/datum/property_provider)
	/// id -> list of base providers.
	var/list/base_providers //: list(text = /datum/property_provider|list(/datum/property_provider))
	/// id -> list of contributors.
	var/list/contributors = list() /* ALLOW(instance_list): d: registry singleton, filled at init */ //: list(text = /datum/property_provider|list(/datum/property_provider))
	/// Tag id -> bit number (0-based, across words).
	var/list/tag_bits //: list(text = num)
	/// Measure ids, sorted, in table order.
	var/list/measure_ids //: list(text)
	/// Validation errors found at build.
	var/list/errors //: list(text)
	/// "[type]" or "[type]:[variant]" -> interned per-type table.
	var/list/type_tables //: list(text = list(json|path|/datum))
	/// Canonical text -> the shared table with those values.
	var/list/interned //: list(text = list(json|path|/datum))

/datum/property_registry/New(list/def_list /*: list(/datum/property_def) */, list/provider_list /*: list(/datum/property_provider) */)
	..()
	providers = provider_list
	errors = list()
	var/list/sorted_defs = sortTim(def_list.Copy(), GLOBAL_PROC_REF(cmp_property_def))
	var/tag_count = 0
	for(var/datum/property_def/def as anything in sorted_defs)
		var/datum/property_def/existing = LAZYACCESS(defs, def.id)
		if(existing)
			LAZYADD(errors, "property [def.id] is declared twice ([existing.type] and [def.type])")
			continue
		LAZYSET(defs, def.id, def)
		LAZYSET(base_providers, def.id, list())
		contributors[def.id] = list()
		if(def.kind == PROP_KIND_TAG)
			LAZYSET(tag_bits, def.id, tag_count++)
		else
			LAZYADD(measure_ids, def.id)
	for(var/datum/property_provider/provider as anything in providers)
		if(!LAZYACCESS(defs, provider.property))
			continue // reported by validate()
		if(provider.is_base())
			LAZYADDASSOC(base_providers, provider.property, provider)
		else
			contributors[provider.property] += provider
	var/list/validation_errors /*: list(text) */ = validate()
	LAZYADD(errors, validation_errors)

/proc/cmp_property_def(datum/property_def/a, datum/property_def/b) as num
	return sorttext(b.id, a.id)

// ---- Validation ----

/// Every structural check on definitions and providers. Returns error strings.
/datum/property_registry/proc/validate() as /list /*returns: list(text)*/
	var/list/out /*: list(text) */ = list()
	// The known PROP_UNIT_* symbols. A proc-local static, not a GLOBAL_LIST_INIT: the registry can
	// be built while globals are still initializing, before a GLOB list would be filled.
	var/static/list/units /*: list(text) */ = list(PROP_UNIT_KELVIN, PROP_UNIT_JOULES, PROP_UNIT_PASCALS, PROP_UNIT_MOLES, PROP_UNIT_WATTS, PROP_UNIT_HEAT_CAPACITY, PROP_UNIT_KILOGRAMS, PROP_UNIT_CUBIC_METRES, PROP_UNIT_SIZE_CLASS, PROP_UNIT_RATIO)
	for(var/id in defs)
		var/datum/property_def/def = LAZYACCESS(defs, id)
		if(!property_valid_aggregator(def.aggregator))
			out += "property [id] has an unknown aggregator [def.aggregator]"
		if(def.min_value > def.max_value)
			out += "property [id] has min [def.min_value] above max [def.max_value]"
		switch(def.kind)
			if(PROP_KIND_TAG)
				if(!isnull(def.unit))
					out += "tag [id] has a unit ([def.unit]); tags have none"
				if(def.aggregator != PROP_AGG_OR)
					out += "tag [id] must aggregate with OR"
			if(PROP_KIND_MEASURE)
				if(!(def.unit in units))
					out += "measure [id] has unknown unit [isnull(def.unit) ? "null" : def.unit]"
				if(def.aggregator == PROP_AGG_OR)
					out += "measure [id] cannot aggregate with OR"
			else
				out += "property [id] has unknown kind [def.kind]"
		if(!length(LAZYACCESS(base_providers, id)) && !length(contributors[id]))
			out += "property [id] has no provider"
	for(var/datum/property_provider/provider as anything in providers)
		var/datum/property_def/def = LAZYACCESS(defs, provider.property)
		var/label = "[provider.type]"
		if(!def)
			out += "[label] provides unknown property [provider.property]"
			continue
		if(!(provider.source in list(PROP_SOURCE_TYPE, PROP_SOURCE_MATERIAL, PROP_SOURCE_DOMAIN, PROP_SOURCE_BEHAVIOUR, PROP_SOURCE_EQUIPMENT)))
			out += "[label] has unknown source [provider.source]"
		if(!ispath(provider.applies_to))
			out += "[label] applies to [provider.applies_to], which is not a type"
		if(provider.unit != def.unit)
			out += "[label] yields [isnull(provider.unit) ? "no unit" : provider.unit] but [def.id] is in [isnull(def.unit) ? "no unit" : def.unit]"
		if(!provider.is_base() && def.aggregator == PROP_AGG_NONE)
			out += "[label] contributes to [def.id], which has no aggregator"
		if(provider.source == PROP_SOURCE_BEHAVIOUR)
			var/datum/property_provider/behaviour/beh = provider
			if(!ispath(beh.behaviour_type, /datum/capability))
				out += "[label] names [beh.behaviour_type], which is not a capability"
	// Conflicting base providers: two answering for the same types.
	for(var/id in base_providers)
		var/list/bases = LAZYACCESS(base_providers, id)
		for(var/i in 1 to length(bases))
			var/datum/property_provider/a = bases[i]
			for(var/j in i + 1 to length(bases))
				var/datum/property_provider/b = bases[j]
				if(a.applies_to == b.applies_to)
					out += "[a.type] and [b.type] both provide [id] for [a.applies_to]"
				else if(ispath(b.applies_to, a.applies_to) && !(a.type in b.overrides))
					out += "[b.type] provides [id] for [b.applies_to] under [a.type] without declaring overrides"
				else if(ispath(a.applies_to, b.applies_to) && !(b.type in a.overrides))
					out += "[a.type] provides [id] for [a.applies_to] under [b.type] without declaring overrides"
	return out


/// Checks one value against its definition. Returns an error string or null.
/datum/property_registry/proc/check_value(id, value as num) as text
	if(isnull(value))
		return null
	var/datum/property_def/def = LAZYACCESS(defs, id)
	if(!isnum(value))
		return "[id] = [value] is not a number"
	if(def.kind == PROP_KIND_TAG && value != TRUE && value != FALSE)
		return "tag [id] = [value] is not TRUE or FALSE"
	if(value < def.min_value || value > def.max_value)
		return "[id] = [value] is outside [def.min_value]..[def.max_value]"
	return null

// ---- Resolution ----

/// The base provider answering `id` for `path`: the deepest applies_to.
/datum/property_registry/proc/base_provider(path /*: path */, id as text) as /datum/property_provider
	// A memo of references to our own providers, kept off the (registered, frozen-after-boot)
	// registry instance: "[registry key]" -> type path -> property id -> the base provider, or FALSE.
	// The registry is named by its slot, not ref(src): this runs per property read
	// (~365k times at boot), and the three-part text key it replaced was built on every one.
	var/static/alist/resolved_base = alist()
	var/list/by_path = resolved_base[SLOT(src)]
	if(!by_path)
		by_path = list()
		resolved_base[SLOT(src)] = by_path
	var/list/by_id = by_path[path]
	if(!by_id)
		by_id = list()
		by_path[path] = by_id
	. = by_id[id]
	if(!isnull(.))
		return . || null
	var/datum/property_provider/best
	for(var/datum/property_provider/provider as anything in LAZYACCESS(base_providers, id))
		if(!ispath(path, provider.applies_to))
			continue
		if(!best || ispath(provider.applies_to, best.applies_to))
			best = provider
	by_id[id] = best || FALSE
	return best

/// The interned per-type table for `path` and `variant`: measure id -> value,
/// plus "#tags" -> list of tag words. Shared: never mutate.
/datum/property_registry/proc/type_table(path /*: path */, variant) as /list /*returns: list(json|path|/datum)*/
	var/key = isnull(variant) ? "[path]" : "[path]:[variant]"
	. = LAZYACCESS(type_tables, key)
	if(.)
		return .
	var/list/variant_vars = property_environment().variant_values(path, variant)
	var/list/table = list()
	var/list/canonical /*: list(text) */ = list()
	for(var/id in measure_ids)
		var/datum/property_provider/provider = base_provider(path, id)
		var/value = provider?.type_value(path, variant_vars)
		if(isnull(value))
			continue
		table[id] = value
		canonical += "[id]=[value]"
	var/list/words
	for(var/id in tag_bits)
		var/datum/property_provider/provider = base_provider(path, id)
		if(!provider?.type_value(path, variant_vars))
			continue
		var/bit = LAZYACCESS(tag_bits, id)
		var/word = round(bit / PROP_TAG_WORD_BITS) + 1
		if(!words)
			words = list()
		if(length(words) < word)
			words.len = word
		words[word] = (words[word] || 0) | (1 << (bit % PROP_TAG_WORD_BITS))
	if(words)
		table["#tags"] = words
		canonical += "#tags=[jointext(words, ",")]"
	var/canonical_text = jointext(canonical, ";")
	var/list/shared = LAZYACCESS(interned, canonical_text)
	if(!shared)
		shared = table
		LAZYSET(interned, canonical_text, shared)
	LAZYSET(type_tables, key, shared)
	return shared

// ---- Public reads ----

/// Per-type value of property `id` for `path` (and variant), with no instance.
/proc/type_property(path /*: path */, id as text, variant = null as text) /*returns: json|path|/datum*/
	var/datum/property_registry/registry = property_registry()
	var/datum/property_def/def = LAZYACCESS(registry.defs, id)
	if(!def)
		CRASH("unknown property [id]")
	if(def.kind == PROP_KIND_TAG)
		return type_has_tag(path, id, variant)
	return registry.type_table(path, variant)[id]

/// Whether `path` (and variant) has tag `tag`, with no instance.
/proc/type_has_tag(path /*: path */, tag as text, variant = null as text) as num
	var/datum/property_registry/registry = property_registry()
	var/bit = LAZYACCESS(registry.tag_bits, tag)
	if(isnull(bit))
		CRASH("unknown tag [tag]")
	var/list/words = registry.type_table(path, variant)["#tags"]
	var/word = round(bit / PROP_TAG_WORD_BITS) + 1
	if(length(words) < word)
		return FALSE
	return (words[word] & (1 << (bit % PROP_TAG_WORD_BITS))) ? TRUE : FALSE

/// Instance value of property `id`: the base provider's value, then every
/// contributor folded in with the property's aggregator.
/proc/property_of(datum/thing, id as text) as num
	return property_registry().read_value(thing, id)

/datum/property_registry/proc/read_value(datum/thing, id as text) as num
	var/datum/property_def/def = LAZYACCESS(defs, id)
	if(!def)
		CRASH("unknown property [id]")
	var/datum/property_provider/base = base_provider(thing.type, id)
	. = base?.instance_value(thing)
	for(var/datum/property_provider/contributor as anything in contributors[id])
		if(!istype(thing, contributor.applies_to))
			continue
		. = property_combine(def.aggregator, ., contributor.contribute(thing))

/// Whether instance `thing` has tag `tag`.
/proc/datum_has_tag(datum/thing, tag as text) as num
	return property_of(thing, tag) ? TRUE : FALSE

/// Native requirement dependencies: an unproved provider must fail closed.
/datum/property_registry/proc/read_keys(datum/thing, id as text) as /list /*returns: list(list(/obj/item|text)|list(/obj|text))*/
	. = list()
	if(!thing)
		return
	for(var/datum/property_provider/P as anything in contributors[id])
		if(!istype(thing, P.applies_to))
			continue
		var/list/keys /*: list(list(/obj/item|text)|list(/obj|text)) */ = P.read_keys(thing)
		if(!islist(keys))
			CRASH("property contributor [P.type] needs native dependency metadata")
		. += keys
	var/datum/property_provider/base = base_provider(thing.type, id)
	if(base)
		var/list/keys /*: list(list(/obj/item|text)|list(/obj|text)) */ = base.read_keys(thing)
		if(!islist(keys))
			CRASH("property base [base.type] needs native dependency metadata")
		. += keys
