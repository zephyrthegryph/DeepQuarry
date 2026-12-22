// Stat declarations (doc/rewrite/final_api.html, section 5 "Declaring"; section 19 "E3, stats").
//
// STAT(T, name, RULE, ...) registers one stat on a type. The id is per NAME, not per type: two types may declare the same name only with the
// same rule and the same base, which is how one meaning is shared across unrelated types (operable on every machine and on anything else that
// can lose power); the same name with another rule or base is a build error naming both declarations. A subtype cannot redeclare a stat with
// another rule. A stat belongs to its type: a contribution or a hold that names a stat the type does not declare is an error naming the type
// and the stat.
//
// A stat's effective value lives in a plain var that only the engine writes. The var is the type's own var of the stat's name; a stat whose
// type has no such var is virtual, and its value is read with stat_value(E, STAT_X).

/// Registration rows of STAT: list(type, list(name, rule, options)).
/datum/stat_decl/proc/spec() as /list /*returns: tuple(path, list(text|num|list(text = json|path|/proc)))*/
	return null

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/stat_def)
/// One declared stat. Immutable once built.
/datum/stat_def
	var/id as num|null
	/// "[id]": the text key of every per-stat list (built once; a text of a number costs an allocation each time it is written).
	var/skey as text|null
	/// "stat:[id]": the key this stat publishes under and other stats read it by.
	var/stat_key as text|null
	var/name as text|null
	var/rule //: text|null
	/// TRUE for the SUM_PER_KEY rule: the value is a key -> sum list and every hold names a key.
	var/keyed = FALSE as num
	/// TRUE for a boolean (ALL, ANY) stat.
	var/boolean = FALSE as num
	/// TRUE for a FORMULA stat.
	var/is_formula = FALSE as num
	/// TRUE for the rules stat_compute_fast() folds without a row list (ALL, ANY, SUM, PRODUCT, MAX, MIN, MASK_OR).
	var/fast = FALSE as num
	/// bounds = list(lo, hi): the composed value of a numeric stat is clamped to them (before an override replaces it). A bound the declaration leaves
	/// infinite stays null, so an unbounded side costs nothing. `clamps` is TRUE when either side is set.
	var/bound_lo //: num|null
	var/bound_hi //: num|null
	var/clamps = FALSE as num
	/// What the stat is with nothing contributing: the rule's own, or base =.
	var/base //: num|text|null
	var/reapply = REAPPLY_MAX as num
	/// Deciseconds one unit of a status lasts (units =), or null for a plain stat.
	var/units //: num|null
	/// FORMULA: the holder proc (a name) the stat is the result of.
	var/formula //: text|null
	/// The declared reads of a FORMULA stat (hand-written until E5's generated reads replace them).
	var/list/formula_reads //: list(text|list(text|path))
	/// X5: the kind and range of the base and of every contribution.
	var/datum/schema/schema
	/// The types that declare it.
	var/list/types //: list(path)
	/// A status's companion immunity stat (STAT_<NAME>_IMMUNE) points at its status.
	var/datum/stat_def/immune_of
	/// Ranks come from the reads graph: one above the highest rank of any stat it reads on the same entity.
	var/rank = 0 as num

CAPABILITIES(/datum/stat_def)
	ref_one(nameof(immune_of)) // a definition lives for the round; the link names the status an immunity stat belongs to

GLOBAL_LIST_EMPTY(stat_defs) /* "[id]" -> /datum/stat_def */ //: list(text = /datum/stat_def)
GLOBAL_LIST_EMPTY(stat_defs_by_name) /* name -> /datum/stat_def */ //: list(text = /datum/stat_def)
GLOBAL_VAR_INIT(stat_defs_built, FALSE) //: num|null
GLOBAL_LIST_EMPTY(stat_type_index) /* type -> /datum/stat_type_info */ //: list(path = /datum/stat_type_info|num)

/// The base a rule has with nothing contributing when the declaration gives none.
/proc/stat_rule_base(rule /*: text */) as num
	switch(rule)
		if(STAT_RULE_ALL)
			return TRUE
		if(STAT_RULE_ANY)
			return FALSE
		if(STAT_RULE_SUM, STAT_RULE_MASK_OR)
			return 0
		if(STAT_RULE_PRODUCT)
			return 1
		if(STAT_RULE_SET)
			return null
	return null

/// TRUE for the rules whose value is not one number (a keyed list, a formula's result): they take no bounds.
/proc/def_keyed_or_formula(rule /*: text */) as num
	return rule == STAT_RULE_SUM_PER_KEY || rule == STAT_RULE_FORMULA

/// TRUE for a rule that takes no value from a contribution (a boolean stat).
/proc/stat_rule_is_boolean(rule as text) as num
	return rule == STAT_RULE_ALL || rule == STAT_RULE_ANY

/// Builds the registry from the STAT lines. Called on first use.
PROC_SUMMARY(/proc/stat_defs_build) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_defs_build() as null
	GLOB.stat_defs_built = TRUE
	for(var/decl_type /*: path /datum/stat_decl */ in subtypesof(/datum/stat_decl))
		var/datum/stat_decl/D = new decl_type
		var/list/row = D.spec()
		if(!length(row))
			continue
		var/list/made = row[2]
		stat_def_register(row[1], made[1], made[2], made[3])

/// One STAT line.
/proc/stat_def_register(type, name as text, rule as text, list/opts) as null
	var/id = opts["id"]
	if(!isnum(id) || id < STAT_ID_BASE)
		declare_report("STAT([type], [name]): id = must be a number from STAT_ID_BASE up (STAT_[uppertext(name)]), got [id]")
		return
	var/datum/stat_def/known = GLOB.stat_defs_by_name[name]
	var/base = opts["base"]
	if(isnull(base))
		base = stat_rule_base(rule)
	if(known)
		if(known.rule != rule || known.base != base)
			declare_report("STAT([type], [name]): '[name]' is already declared [known.rule] with base [known.base] (for [known.types[1]]); one name has one rule and one base, here [rule] with base [base]")
			return
		if(known.id != id)
			declare_report("STAT([type], [name]): id [id] differs from the id [known.id] of the same name")
			return
		LAZYADD(known.types, type)
		return
	if(GLOB.stat_defs["[id]"])
		var/datum/stat_def/clash = GLOB.stat_defs["[id]"]
		declare_report("STAT([type], [name]): id [id] is already the id of '[clash.name]'")
		return
	var/datum/stat_def/def = new
	def.id = id
	def.skey = "[id]"
	def.stat_key = "stat:[id]"
	def.name = name
	def.rule = rule
	def.boolean = stat_rule_is_boolean(rule)
	def.is_formula = (rule == STAT_RULE_FORMULA)
	def.keyed = (rule == STAT_RULE_SUM_PER_KEY)
	def.fast = (rule == STAT_RULE_ALL || rule == STAT_RULE_ANY || rule == STAT_RULE_SUM || rule == STAT_RULE_PRODUCT || rule == STAT_RULE_MAX || rule == STAT_RULE_MIN || rule == STAT_RULE_MASK_OR)
	def.base = base
	var/list/bounds = opts["bounds"]
	if(!isnull(bounds))
		if(!islist(bounds) || length(bounds) != 2 || stat_rule_is_boolean(rule) || def_keyed_or_formula(rule))
			declare_report("STAT([type], [name]): bounds = list(lo, hi) is for a numeric stat")
		else
			def.bound_lo = (isnum(bounds[1]) && bounds[1] > -INFINITY) ? bounds[1] : null
			def.bound_hi = (isnum(bounds[2]) && bounds[2] < INFINITY) ? bounds[2] : null
			def.clamps = !isnull(def.bound_lo) || !isnull(def.bound_hi)
	if(!isnull(opts["reapply"]))
		def.reapply = num_or_null(opts["reapply"])
	if(def.keyed)
		def.reapply = REAPPLY_REPLACE // a key's hold is its latest count, not the stronger of two
	def.units = opts["units"]
	def.formula = opts["formula"]
	var/list/declared_formula_reads = opts["reads"]
	def.formula_reads = declared_formula_reads
	var/datum/schema/declared_schema = opts["schema"]
	def.schema = declared_schema // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
	def.types = list(type)
	if(rule == STAT_RULE_FORMULA && !def.formula)
		declare_report("STAT([type], [name]): a FORMULA stat needs formula = PROC_REF(x)")
	if(rule != STAT_RULE_FORMULA && def.formula)
		declare_report("STAT([type], [name]): formula = is for the FORMULA rule only")
	GLOB.stat_defs["[id]"] = def
	GLOB.stat_defs_by_name[name] = def
	// A status (units =) carries a companion boolean ANY stat, STAT_<NAME>_IMMUNE: while it is TRUE the status reads 0.
	if(def.units)
		var/datum/stat_def/immune = new
		immune.id = STAT_IMMUNE(id)
		immune.skey = "[immune.id]"
		immune.stat_key = "stat:[immune.id]"
		immune.name = "[name]_immune"
		immune.rule = STAT_RULE_ANY
		immune.boolean = TRUE
		immune.base = FALSE
		immune.types = list(type)
		rel_set(immune, nameof(immune.immune_of), def)
		GLOB.stat_defs["[immune.id]"] = immune
		GLOB.stat_defs_by_name[immune.name] = immune

/// The declared stat with this id, or null.
/proc/stat_def_of(id as num|text) as /datum/stat_def
	if(!islist(GLOB?.stat_defs))
		return null
	if(!GLOB.stat_defs_built)
		stat_defs_build()
	return GLOB.stat_defs["[id]"]

/// The declared stat of this name, or null.
/proc/stat_def_named(name as text) as /datum/stat_def
	if(!islist(GLOB?.stat_defs))
		return null
	if(!GLOB.stat_defs_built)
		stat_defs_build()
	return GLOB.stat_defs_by_name[name]

/// The stats declared on `type` or one of its ancestors, as def -> TRUE, or null when there are none. Reads an index
/// of declaring type -> defs, built once from the registry (rebuilt if the registry grew).
/proc/stat_defs_declared_under(type /*: path */) as /list /*returns: list(/datum/stat_def = num)*/
	var/static/list/by_declaring_type
	var/static/indexed_count = -1
	if(!GLOB.stat_defs_built)
		stat_defs_build()
	if(indexed_count != length(GLOB.stat_defs))
		indexed_count = length(GLOB.stat_defs)
		by_declaring_type = list()
		for(var/id in GLOB.stat_defs)
			var/datum/stat_def/def = GLOB.stat_defs[id]
			for(var/declared in def.types)
				var/list/defs = by_declaring_type[declared]
				if(!defs)
					defs = list()
					by_declaring_type[declared] = defs
				defs[def] = TRUE
	// A few dozen declaring types: ispath() against each is exact (it honours parent_type) and far cheaper than asking every stat.
	for(var/declared in by_declaring_type)
		if(!ispath(type, declared))
			continue
		if(!.)
			. = list()
		var/list/defs = by_declaring_type[declared]
		for(var/stat_definition in defs)
			.[stat_definition] = TRUE

/// TRUE when `type` (or an ancestor) declares the stat.
/proc/stat_declared_on(type /*: path */, datum/stat_def/def) as num
	for(var/declared in def.types)
		if(ispath(type, declared))
			return TRUE
	return FALSE

/// The text of a stat id for reports: "operable (100001)".
/proc/stat_label(id as num) as text
	var/datum/stat_def/def = stat_def_of(id)
	return def ? "[def.name]" : "stat [id]"
