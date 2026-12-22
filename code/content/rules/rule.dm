// Rules (doc/rewrite/rules.md §4): condition + effect, compiled to reactor
// subscriptions.
//
// Declaring. Subclass /datum/rule, list the types it applies to (subtypes
// inherit it; `excludes` opts subtrees out), return native unit-aware property conditions from rule_condition()
// evaluated on the holder (the object), and declare an effect:
//   effect_kind = RULE_EFFECT_DATA       transform = list(RULE_SWAP_TYPE(...), ...)
//   effect_kind = RULE_EFFECT_BEHAVIOUR  effect_proc = /obj/proc/rule_ignite
// Optional: exit_proc (runs when a fired, repeatable rule stops holding),
// hold_for (the condition must hold this long in total, e.g. "cooked"), once.
//
// Compiling. Each rule compiles its immutable declaration entries to an owned
// native simulation tree, and every property clause becomes a trigger:
//   channel-backed measure vs literal   Threshold watch   (native heat watch)
//   channel-backed vs a static property Threshold watch, level read per instance
//   channel-backed band                 Band watch        (native heat watch)
//   channel-backed vs channel-backed    change watches on both (native heat watch)
//   DM-owned property (dm_key_kind)     key subscription  (rx_on_key)
// Static numeric clauses (per-type measures) are only evaluated. A rule with no
// trigger is a compile error: nothing could ever change its answer.
//
// Running. Nothing exists per instance until the object materializes and
// subscribes (rules_on_materialize). Then one /datum/rule_binding per
// object holds its subscriptions. Every wake re-checks the full native condition;
// the watches only say when to look. A rule fires on the false -> true edge
// (after hold_for, which runs on a rate model and a timer, never polling).

/datum/rule
	var/name as text|null
	/// Types this rule applies to, with their subtypes.
	var/list/applies_to //: list(path)
	/// Subtrees of applies_to it does not apply to.
	var/list/excludes //: list(path)
	/// Owned compiled holder-only simulation condition.
	var/datum/simulation_condition/compiled_condition
	/// Temporary compilers are owned until compilation cleanup, including a crashing visit.
	var/datum/simulation_condition_compiler/native_compiler
	var/datum/rule_compiler/trigger_compiler
	var/effect_kind = RULE_EFFECT_BEHAVIOUR as num
	/// Behaviour: proc on the object, called with (rule).
	var/effect_proc //: /proc|null
	/// Behaviour: proc on the object when a fired rule stops holding. Needs once = FALSE.
	var/exit_proc //: /proc|null
	/// Data: list of RULE_* ops.
	var/list/transform //: list(/datum/xform)
	/// Deciseconds the condition must hold, in total, before the effect.
	var/hold_for = 0 as num
	/// Fire at most once per object, then drop the subscriptions.
	var/once = TRUE as num
	/// Test fixtures: skipped by the type index and boot validation.
	var/test_only = FALSE as num
	/// Concrete types the generated threshold test instantiates; default applies_to.
	var/list/test_types //: list(path)
	/// Skips the generated threshold test (rule_thresholds) entirely: for
	/// rules whose effect has consequences the synchronous quiet/across/further
	/// check can't safely contain on a shared test turf (a delayed explosion,
	/// a spawned singularity, ...). Compilation and boot validation still cover
	/// these rules; only the auto-instantiated firing test is skipped.
	var/skip_generated_test = FALSE as num
	/// Every trigger watches the object's heat node (set by compile()). An
	/// object whose rules are all heat-only subscribes when it first gets a
	/// heat body, not when it materializes: at rest it cannot cross anything.
	var/heat_only = FALSE as num
	// Shared parents (abstract_type == type) are skipped like test_only.
	abstract_type = /datum/rule

	// Compiled
	/// /datum/rule_trigger list.
	var/list/triggers //: list(/datum/rule_trigger)
	var/list/errors //: list(text)

CAPABILITIES(/datum/rule)
	owns_one(nameof(compiled_condition), /datum/simulation_condition)
	owns_one(nameof(native_compiler), /datum/simulation_condition_compiler)
	owns_one(nameof(trigger_compiler), /datum/rule_compiler)
	owns_many(nameof(triggers))

/datum/rule/proc/compile(datum/property_registry/property_registry = null) as num
	errors = list()
	if(!length(applies_to) && !test_only)
		LAZYADD(errors, "applies to no types")
	switch(effect_kind)
		if(RULE_EFFECT_BEHAVIOUR)
			if(!effect_proc)
				LAZYADD(errors, "a behaviour rule needs an effect_proc")
		if(RULE_EFFECT_DATA)
			if(!length(transform))
				LAZYADD(errors, "a data rule needs a transform")
			for(var/list/op in transform)
				if(!(op[1] in list(RULE_OP_SET, RULE_OP_SWAP, RULE_OP_REMOVE)))
					LAZYADD(errors, "unknown transform op [op[1]]")
		else
			LAZYADD(errors, "unknown effect kind [effect_kind]")
	if(exit_proc && once)
		LAZYADD(errors, "exit_proc needs once = FALSE")
	rel_clear(src, nameof(compiled_condition))
	rel_clear(src, nameof(triggers))
	var/spec = rule_condition()
	// Retire any interrupted previous compilation before acquiring new temporary owners.
	rel_clear(src, nameof(native_compiler))
	rel_clear(src, nameof(trigger_compiler))
	try
		rel_set(src, nameof(native_compiler), new /datum/simulation_condition_compiler(property_registry))
		// The returned root is owned immediately, before any validation branch.
		rel_set(src, nameof(compiled_condition), native_compiler.compile(spec))
		if(length(native_compiler.errors))
			LAZYADD(errors, native_compiler.errors)
		rel_clear(src, nameof(native_compiler))
		if(!compiled_condition && !length(errors))
			LAZYADD(errors, "condition compiler produced no root")
		if(length(errors) || !compiled_condition)
			rel_clear(src, nameof(compiled_condition))
		else
			rel_set(src, nameof(trigger_compiler), new /datum/rule_compiler(property_registry))
			trigger_compiler.visit(compiled_condition)
			// Transfer each trigger before deleting its temporary compiler owner.
			for(var/datum/rule_trigger/trigger as anything in trigger_compiler.triggers?.Copy())
				rel_add(src, nameof(triggers), rel_take(trigger_compiler, nameof(trigger_compiler.triggers), trigger))
			LAZYADD(errors, trigger_compiler.errors)
			rel_clear(src, nameof(trigger_compiler))
			if(!length(triggers))
				LAZYADD(errors, "has no trigger: no clause reads a channel-backed or DM-owned property")
			heat_only = length(triggers) > 0
			for(var/datum/rule_trigger/trigger as anything in triggers)
				if(trigger.kind == RULE_TRIGGER_KEY)
					heat_only = FALSE
	catch(var/exception/fault)
		rel_clear(src, nameof(native_compiler))
		rel_clear(src, nameof(trigger_compiler))
		rel_clear(src, nameof(compiled_condition))
		rel_clear(src, nameof(triggers))
		throw fault
	if(!length(errors))
		errors = null
	return !errors

/// Thresholds a generated test must cover.
/datum/rule/proc/thresholds() as /list /*returns: list(/datum/rule_trigger)*/
	. = list()
	for(var/datum/rule_trigger/trigger as anything in triggers)
		if(trigger.is_threshold())
			. += trigger

/// Called by the binding when the rule fires on `thing`.
/datum/rule/proc/fire(atom/thing) as null
	rule_record_fire(thing, src)
	if(effect_kind == RULE_EFFECT_BEHAVIOUR)
		call_named(thing, effect_proc, src)
	else
		rule_apply_transform(thing, transform)

/datum/rule/proc/exit(atom/thing) as null
	if(exit_proc)
		call_named(thing, exit_proc, src)

// ---- Triggers ----

/datum/rule_trigger
	var/datum/property_registry/registry_static
	/// RULE_TRIGGER_*.
	var/kind as text|null
	var/property //: text|null
	/// The domain provider, for channel-backed triggers.
	var/datum/property_provider/domain/provider
	/// Thresholds: SIM_COMPARE_* with NOT applied.
	var/op //: text|null
	/// Literal level, or null when it comes from value_property.
	var/value //: num|text|null
	/// A static property on the same object giving the level.
	var/value_property //: text|null
	/// Bands.
	var/lo //: num|text|null
	var/hi //: num|text|null
	/// Difference: the second side.
	var/property_b //: text|null
	var/datum/property_provider/domain/provider_b
	/// Key triggers.
	var/key_kind as num|null

/datum/rule_trigger/proc/is_threshold() as num
	return !isnull(op) && op != SIM_COMPARE_EQ && op != SIM_COMPARE_NE

/// Whether the condition passes above the level (for > and >=).
/datum/rule_trigger/proc/fires_above() as num
	return op == SIM_COMPARE_GT || op == SIM_COMPARE_GTE

/// The threshold level for `thing`, or null if it has none.
/datum/rule_trigger/proc/level_for(atom/thing) as num|text
	if(!registry_static || QDELETED(registry_static))
		return null
	return isnull(value_property) ? value : registry_static.read_value(thing, value_property)

/datum/rule_trigger/proc/describe() as text
	switch(kind)
		if(RULE_TRIGGER_BAND)
			return "[property] in [lo]..[hi]"
		if(RULE_TRIGGER_DIFFERENCE)
			return "[property] [op] [property_b]"
	return "[property] [op] [isnull(value_property) ? value : value_property]"

// ---- Compiler ----

/datum/rule_compiler
	var/datum/property_registry/registry_static
	var/list/triggers = list() /* ALLOW(instance_list): per-rule compiler output: filled while the rule compiles and read for the rule's whole life */ //: list(/datum/rule_trigger)
	var/list/errors = list() /* ALLOW(instance_list): per-rule compiler output: filled while the rule compiles and read for the rule's whole life */ //: list(text)

CAPABILITIES(/datum/rule_compiler)
	owns_many(nameof(triggers))
	ref_one(nameof(registry_static), /datum/property_registry)

/datum/rule_compiler/New(datum/property_registry/property_registry = null)
	..()
	rel_set(src, nameof(registry_static), property_registry ? property_registry : property_registry())

/datum/rule_compiler/proc/error(text as text) as null
	errors += "[text]"

/// The domain provider answering `id` on the rule's types, or null.
/datum/rule_compiler/proc/domain_provider(id as text) as /datum/property_provider/domain
	var/datum/property_provider/domain/found
	for(var/datum/property_provider/provider as anything in registry().base_providers[id])
		if(provider.source != PROP_SOURCE_DOMAIN)
			continue
		if(!istype(provider, /datum/property_provider/domain))
			error("[id] is channel-backed by [provider.type], which is not a /datum/property_provider/domain")
			return null
		found = provider
	return found

/datum/rule_compiler/proc/dm_key(id as text) as num
	var/datum/property_def/def = registry().defs[id]
	return def?.dm_key_kind

/datum/rule_compiler/proc/visit(datum/simulation_condition/node) as null
	if(node.kind == SIM_CONDITION_GROUP)
		for(var/datum/simulation_condition/child as anything in node.children)
			visit(child)
		return
	if(node.kind == SIM_CONDITION_MEASURE)
		var/datum/simulation_condition/cmp = node
		add_measure(cmp.property, cmp.compare, cmp.value, null)
		return
	if(node.kind == SIM_CONDITION_BAND)
		var/datum/simulation_condition/band = node
		var/datum/property_provider/domain/provider = domain_provider(band.property)
		if(provider)
			var/datum/rule_trigger/trigger = new
			rel_set(trigger, nameof(trigger.registry_static), registry())
			trigger.kind = RULE_TRIGGER_BAND
			trigger.property = band.property
			rel_set(trigger, nameof(trigger.provider), provider)
			trigger.lo = band.lo
			trigger.hi = band.hi
			rel_add(src, nameof(triggers), trigger)
		else if(dm_key(band.property))
			add_key(band.property)
		return
	if(node.kind == SIM_CONDITION_COMPARE)
		var/datum/simulation_condition/rel = node
		var/datum/property_provider/domain/a = domain_provider(rel.property)
		var/datum/property_provider/domain/b = domain_provider(rel.other_property)
		if(a && b)
			var/datum/rule_trigger/trigger = new
			rel_set(trigger, nameof(trigger.registry_static), registry())
			trigger.kind = RULE_TRIGGER_DIFFERENCE
			trigger.property = rel.property
			rel_set(trigger, nameof(trigger.provider), a)
			trigger.property_b = rel.other_property
			rel_set(trigger, nameof(trigger.provider_b), b)
			rel_add(src, nameof(triggers), trigger)
			return
		if(b || dm_key(rel.other_property))
			// Dynamic on the right: flip it so the dynamic side is on the left.
			if(a || dm_key(rel.property))
				add_key(rel.property)
				add_key(rel.other_property)
				return
			add_measure(rel.other_property, rule_mirror_cmp(rel.compare), null, rel.property)
			return
		add_measure(rel.property, rel.compare, null, rel.other_property)
		return
	// Opaque simulation leaves are rejected by the engine condition compiler.


/// A comparison of `property` (op) a literal `value` or a static `value_property`.
/datum/rule_compiler/proc/add_measure(property as text, op as text, value as num|text, value_property as text) as null
	var/datum/property_provider/domain/provider = domain_provider(property)
	var/key_kind = dm_key(property)
	if(!provider && !key_kind)
		return // static
	var/datum/rule_trigger/trigger = new
	rel_set(trigger, nameof(trigger.registry_static), registry())
	trigger.kind = provider ? RULE_TRIGGER_THRESHOLD : RULE_TRIGGER_KEY
	trigger.property = property
	rel_set(trigger, nameof(trigger.provider), provider)
	trigger.op = op
	trigger.value = value
	trigger.value_property = value_property
	trigger.key_kind = key_kind
	if(value_property && (domain_provider(value_property) || dm_key(value_property)))
		error("threshold [property] against [value_property]: the level must be a static property")
	if(provider && (op == SIM_COMPARE_EQ || op == SIM_COMPARE_NE))
		error("[property] compared with == or !=; a watch needs a threshold or a band")
	rel_add(src, nameof(triggers), trigger)

/datum/rule_compiler/proc/add_key(property as text) as null
	var/key_kind = dm_key(property)
	if(!key_kind)
		return
	for(var/datum/rule_trigger/existing as anything in triggers)
		if(existing.kind == RULE_TRIGGER_KEY && existing.property == property && !existing.is_threshold())
			return
	var/datum/rule_trigger/trigger = new
	rel_set(trigger, nameof(trigger.registry_static), registry())
	trigger.kind = RULE_TRIGGER_KEY
	trigger.property = property
	trigger.key_kind = key_kind
	rel_add(src, nameof(triggers), trigger)

/// a op b  <=>  b (mirror op) a.
/proc/rule_mirror_cmp(op as text) as text
	switch(op)
		if(SIM_COMPARE_GT)
			return SIM_COMPARE_LT
		if(SIM_COMPARE_GTE)
			return SIM_COMPARE_LTE
		if(SIM_COMPARE_LT)
			return SIM_COMPARE_GT
		if(SIM_COMPARE_LTE)
			return SIM_COMPARE_GTE
	return op

// ---- Registry ----

/// Every compiled rule singleton: type -> /datum/rule.
GLOBAL_TABLE(rule_table, GLOBAL_PROC_REF(build_rules))

/proc/build_rules() as /list /*returns: list(path = /datum/rule)*/
	var/list/rules /*: list(path = /datum/rule) */
	rules = list()
	for(var/path /*: path /datum/rule */ in subtypesof(/datum/rule))
		var/datum/rule/proto /*: path /datum/rule */ = path
		// A test fixture or an abstract parent is never a singleton: it is not made, since nothing would own it.
		if(initial(proto.test_only) || path == initial(proto.abstract_type))
			continue
		var/datum/rule/rule = new path
		if(!rule.compile())
			stack_trace("rule [path] failed to compile: [jointext(rule.errors, "; ")]")
			continue
		rules[path] = rule
	return rules

/// A compiled test-only rule singleton.
/proc/rule_fixture(path /*: path */) as /datum/rule
	var/static/list/fixtures /*: list(path = /datum/rule) */ = list()
	. = fixtures[path]
	if(!.)
		var/datum/rule/rule = new path
		if(!rule.compile())
			CRASH("rule fixture [path]: [jointext(rule.errors, "; ")]")
		fixtures[path] = rule
		. = rule

/// The rules on `path`: a shared list, or null. Cached per type.
/proc/rules_for_type(path /*: path */) /*returns: num|list(/datum/rule)*/
	return CACHED(rules_for_type, path) || null

DECLARE_SHARED_CACHE(rules_for_type, GLOBAL_PROC_REF(build_rules_for_type), SC_NEVER) //: list(path = num|list(/datum))

/proc/build_rules_for_type(path) /*returns: num|list(/datum/rule)*/
	var/list/found /*: list(/datum/rule) */
	var/list/rules /*: list(path = /datum/rule) */ = GLOBAL_TABLE_GET(rule_table)
	for(var/rule_path in rules)
		var/datum/rule/rule = rules[rule_path]
		if(!rule_applies(rule, path))
			continue
		LAZYADD(found, rule)
	return found || FALSE

/// Whether every rule on `path` watches only its heat node: such objects
/// subscribe when they first get a heat body (rules_heat_body_created()).
/proc/rules_heat_deferred(path /*: path */) as num
	return CACHED(rules_heat_deferred, path)

DECLARE_SHARED_CACHE(rules_heat_deferred, GLOBAL_PROC_REF(build_rules_heat_deferred), SC_NEVER) //: list(path = num)

/proc/build_rules_heat_deferred(path /*: path */) as num
	. = TRUE
	for(var/datum/rule/rule as anything in rules_for_type(path))
		if(!rule.heat_only)
			. = FALSE
			break

/proc/rule_applies(datum/rule/rule, path /*: path */) as num
	for(var/root in rule.applies_to)
		if(ispath(path, root))
			for(var/excluded in rule.excludes)
				if(ispath(path, excluded))
					return FALSE
			return rule.applies_to_type(path)
	return FALSE

/// Per-type filter under applies_to, read from type vars once and cached with
/// the type index. A type it rejects has no binding and costs nothing.
/datum/rule/proc/applies_to_type(path /*: path */) as num
	return TRUE

/// Boot validation: every declared rule compiles, and every applies_to is a type.
/proc/rules_validate() as /list /*returns: list(text)*/
	. = list()
	var/list/compiled /*: list(path = /datum/rule) */ = GLOBAL_TABLE_GET(rule_table)
	for(var/path /*: path /datum/rule */ in subtypesof(/datum/rule))
		var/datum/rule/proto /*: path /datum/rule */ = path
		if(initial(proto.test_only) || path == initial(proto.abstract_type))
			continue
		var/datum/rule/rule = compiled[path]
		if(!rule)
			. += "rule [path]: failed to compile (build_rules() traced the errors)"
			continue
		for(var/root in rule.applies_to)
			if(!ispath(root))
				. += "rule [path]: applies to [root], which is not a type"

// ---- Fire log (generated tests) ----

/// While a test records: "[ref]|[rule type]" -> fire count.
GLOBAL_LIST_EMPTY(rule_fire_log) //: list(text = num)
GLOBAL_VAR_INIT(rule_recording, FALSE) //: num|null

/proc/rule_record_fire(datum/thing, datum/rule/rule) as null
	if(GLOB.rule_recording)
		var/key = "[handle_text(handle_of(thing))]|[rule.type]"
		GLOB.rule_fire_log[key] = (GLOB.rule_fire_log[key] || 0) + 1

/proc/rule_fire_count(datum/thing, datum/rule/rule) as num
	return rule_fire_count_of(handle_of(thing), rule)

/// The fire count of the object whose handle_of() was `token` (a deleted object has no token any more).
/proc/rule_fire_count_of(token as num|text, datum/rule/rule) as num
	return GLOB.rule_fire_log["[handle_text(token)]|[rule.type]"] || 0

/// The domain provider for channel-backed triggers (a relation view).
/datum/rule_trigger/proc/provider() as /datum/property_provider/domain
	return provider

/// The second domain provider (a relation view).
/datum/rule_trigger/proc/provider_b() as /datum/property_provider/domain
	return provider_b

/// A shared definition/flyweight (implicitly shared), never cleared.
/datum/rule_compiler/proc/registry() as /datum/property_registry
	return registry_static



/datum/rule/proc/rule_condition() as /datum/entry
	return null

CAPABILITIES(/datum/rule_trigger)
	ref_one(nameof(provider))
	ref_one(nameof(provider_b))
	ref_one(nameof(registry_static), /datum/property_registry)
