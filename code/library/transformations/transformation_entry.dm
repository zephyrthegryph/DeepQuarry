// Transformations as a CAPABILITIES entry (doc/rewrite/proposals/transformations.md section 4).
//
// A rule is a type under /transformation with a transformation(...) entry in its CAPABILITIES block, and nobody makes the type but the compile (which
// makes one instance per rule, the owner of its `then`, `data` and condition procs). The entry is a static kind like loot(): read without an instance,
// compiled the first time a rule is asked for (xform_ensure()), looked up with xform_of().
//
//   CAPABILITIES(/transformation/chem/instant/carthatoline)
//       transformation(takes = list(reagent(REAGENT_ID_ANTITOXIN, 1), reagent(REAGENT_ID_CARBON, 2), reagent(REAGENT_ID_PHORON, 0.1)),
//           catalysts = list(reagent(REAGENT_ID_PHORON, 1)), makes = list(reagent(REAGENT_ID_CARTHATOLINE, 2)))
//
//   name, id      display name and id, for the wiki, the handbooks and the logs (the type path is the rule's key; these are for people).   desc: one line about the rule.
//   medium        how the subject stores the terms (MEDIUM_X); inferred from the currency of the first take.
//   regime        which holders run the rule (REGIME_X); a holder declares the regime it runs. Default REGIME_INSTANT.
//   takes         the terms consumed. The first one is the index key (the anchor): the rule is a candidate in a subject holding it.
//   catalysts     present at least this much, not consumed.        blocked_by: present at least this much blocks the rule.
//   holds         the conditions under which the rule holds (code/library/transformations/transformation_conditions.dm); a subtype's `holds` is ANDed over the one
//                 it inherits. (Not `when`: that keyword is the op conditions', and the handler lints read it as one.)
//   rate          how far one step goes, a fraction of the limit: RATE_INSTANT (the default), half_life(n), rate(r).
//   yield         below 1, the rule is inhibited while the product is a large share of the mixture (1: no limit).   floor: a remainder under
//                 this many reaction units completes the rule.
//   makes         the terms produced.   The product of a reagent rule is its first reagent term; its further reagent terms are by-products, made per reaction unit
//                 alongside it (a neutralisation makes salts and water).
//   made          units per reaction unit that the tail is told were made when the rule has no product term (a rule that spawns things reports how many).
//   data          TYPE_PROC_REF(/type, x): x(holder, extent) returns the data of the product, read before anything is taken.
//   with_data     the constant data of the product (a paint's colour), for a rule whose data does not depend on the settle.
//   data_from     data_from_reagent(id, key, default): the data of the product is `key` of the data the holder's reagent `id` carries (a paint takes the blood's colour), else `default`.
//   energy        per_step(joules): booked once per step, into the air around the subject (heat_to = XFORM_HEAT_AIR, the default) or its own heat body.
//   takes_ambient list(gas(id, moles)): gas taken from the air around the subject once per step.
//   priority      PRIORITY_X: lower first. Within a priority the rules run in `order`, which is stamped from the declaration order (D5).
//   capacity      CAPACITY_TRUNCATE (the only one built): a product that does not fit is clamped to the free volume, as chemistry always did (D10).
//   says, plays   the message and the sound of a settle in which the rule fired (once per settle). says = "" says nothing.
//   notice        a /datum/notice/transformed subtype to publish instead of the plain one.
//   spawns        spawns(what, n, at, ...) or a list of them: the atoms a step makes (code/library/transformations/transformation_spawns.dm). Runs after the
//                 energy and before `then`, in declaration order.
//   spends        the name of a var on the subject counting its uses (a slime extract's "uses"): each step spends one through the subject's spend_<var>(left),
//                 which writes it and answers running out. spends_all = TRUE spends every use left (an extract that destroys itself).
//   then          TYPE_PROC_REF(/type, x): the bespoke tail, x(holder, made); counted by the lints. A reagent rule's tail is the legacy on_reaction().
//   important     admin-visible when mixed (the legacy log_is_important).
//   wiki          WIKI_X flags: what the in-game wiki and the handbooks do with the rule (hide it, file it under food or drinks).
//   hotspot       TRUE for a gas rule that makes fires bigger: a hotspot's volume grows by what these rules report in the mixture's reaction_results.
//   cooks_in, cook_time, mix, coating   a kitchen rule's appliance bitfield, cooking time, reagent merge mode and required coating (code/library/transformations/kitchen.dm).
//   energy_in, energy_out, radiation, instability, min_level, min_heat   a fusion rule's numbers per reacting pair (code/modules/power/fusion/fusion_reactions.dm).
//
// A proc named in an entry is TYPE_PROC_REF(/the/rule/type, x), not PROC_REF(x): a static block is read in a global proc, where a bare PROC_REF has no type to
// resolve against. What the compile keeps is the proc's name, called on the rule's one owner instance, so a subtype that overrides x answers for itself.
//
// A subtype changes what it inherits with configure(transformation(...)): the arguments it names (non-null) replace the inherited ones, except
// `holds`, which is ANDed. A plain second transformation() under a type that inherits one is an error. A type whose merged entry has no `takes` is a
// base, not a rule.

STATIC_ENTRY(transformation)

/// The root of the declared transformations: each rule is a type under it, never made by anyone but the compile.
/transformation
	abstract_type = /transformation

LIFECYCLE_KEEP_UNLESS_FORCED(/transformation)
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/xform)

/// A product whose data is one key of the data a reagent in the settled holder carries, else a default: `data_from = data_from_reagent(REAGENT_ID_BLOOD, "blood_colour", "#FE191A")`.
/proc/data_from_reagent(reagent_id as text, key as text, default as text) as /list /*returns: list(text)*/
	return list(reagent_id, key, default)

/proc/transformation(name /*: text */ = null, id /*: num|text */ = null, desc /*: text */ = null, medium /*: text */ = null, regime /*: text */ = null, takes /*: list(path|text = num)|list(list(num|text|path)) */ = null, catalysts /*: list(path|text = num)|list(list(num|text|path)) */ = null, blocked_by /*: list(path|text = num)|list(list(num|text|path)) */ = null, holds /*: /datum/entry|text|/proc */ = null, rate /*: num */ = null, yield /*: num */ = null, floor /*: num */ = null, makes /*: list(path|text = num)|list(list(num|text|path)) */ = null, made /*: num */ = null, data /*: /proc|text */ = null, energy /*: num */ = null, heat_to /*: text */ = null, takes_ambient /*: list(path|text = num) */ = null, priority /*: num */ = null, capacity /*: text */ = null, says /*: text */ = null, plays /*: text */ = null, notice /*: path */ = null, spawns /*: /datum/entry|list(/datum/entry) */ = null, effects /*: /datum/entry|list(/datum/entry) */ = null, then /*: /proc|text */ = null, important /*: num */ = null, wiki /*: num */ = null, hotspot /*: list(num) */ = null, cooks_in /*: num */ = null, cook_time /*: num */ = null, mix /*: num */ = null, coating /*: num|path */ = null, energy_in /*: num */ = null, energy_out /*: num */ = null, radiation /*: num */ = null, instability /*: num */ = null, min_level /*: num */ = null, min_heat /*: num */ = null, chosen /*: /datum/entry */ = null, crafted /*: /datum/entry */ = null,
		with_data /*: json */ = null, data_from /*: json */ = null, spends /*: text */ = null, spends_all /*: num */ = null) as /datum/entry
	RETURN_TYPE(/datum/entry)
	return entry_make(ENTRY_TRANSFORMATION, null, list("name" = name, "id" = id, "desc" = desc, "hotspot" = hotspot, "medium" = medium, "regime" = regime, "takes" = takes, "catalysts" = catalysts, \
		"blocked_by" = blocked_by, "holds" = holds, "rate" = rate, "yield" = yield, "floor" = floor, "makes" = makes, "made" = made, "data" = data, "energy" = energy, \
		"heat_to" = heat_to, "takes_ambient" = takes_ambient, "priority" = priority, "capacity" = capacity, "says" = says, "plays" = plays, \
		"notice" = notice, "spawns" = spawns, "effects" = effects, "then" = then, "important" = important, "wiki" = wiki, "cooks_in" = cooks_in, "cook_time" = cook_time, "mix" = mix, "coating" = coating, \
		"energy_in" = energy_in, "energy_out" = energy_out, "radiation" = radiation, "instability" = instability, "min_level" = min_level, "min_heat" = min_heat, "chosen" = chosen, "crafted" = crafted, \
		"with_data" = with_data, "data_from" = data_from, "spends" = spends, "spends_all" = spends_all))

/// rate = half_life(n): half the reagents react after n chemistry ticks (0: at once).
/proc/half_life(ticks as num) as num
	return ticks ? 1.0 - (0.5) ** (1.0 / (ticks * PROCESS_REACTION_ITER)) : 1.0

/// rate = rate(r): r of the reagents react each chemistry tick.
/proc/rate(fraction) as num
	return 1.0 - (1.0 - fraction) ** (1.0 / PROCESS_REACTION_ITER)

/// energy = per_step(joules): the joules booked on each step the rule goes (negative: absorbed).
/proc/per_step(joules as num) as num
	return joules

/datum/entry_engine/transformation
	kind = ENTRY_TRANSFORMATION
	static_kind = TRUE
	singleton = TRUE
	static_root = /transformation // read as a whole (every rule): xform_build() compiles the declaring types under it

/datum/entry_engine/transformation/merge(datum/entry/old, datum/entry/changes)
	var/list/merged = old.args ? old.args.Copy() : list()
	for(var/name in changes.args)
		var/value = changes.args[name]
		if(isnull(value))
			continue
		if(name == "holds")
			merged[name] = xform_cond_and(merged[name], value)
		else
			merged[name] = value
	return entry_make(ENTRY_TRANSFORMATION, null, merged)

/// The transformation table, compiled the first time a rule is asked for (xform_ensure()): one key, XFORM_TABLE_ALL, TRUE once GLOB.xforms and its
/// indexes are filled.
/// Never invalidated: the rules are code.
DECLARE_SHARED_CACHE(xform_table, GLOBAL_PROC_REF(xform_build), SC_NEVER) //: list(num)
/// type => its /datum/xform, for every rule. Built the first time a rule is asked for (xform_build()), never after.
GLOBAL_LIST_EMPTY(xforms) //: list(path = /datum/xform)
/// rule type => the one instance that owns its procs (then, data, PROC_REF conditions).
GLOBAL_LIST_EMPTY(xform_owners) //: list(path = /transformation)
/// Every rule, sorted by (priority, order).
GLOBAL_LIST_EMPTY(xform_rules) //: list(/datum/xform)
/// medium => regime => the rules of that medium and regime, sorted (what a consumer walks to list every rule of a family).
GLOBAL_LIST_EMPTY(xform_by_regime) //: list(text = list(text = list(/datum/xform)))
/// medium => regime => anchor key => the rules that are candidates when a subject holds the key, sorted by (priority, order).
GLOBAL_LIST_EMPTY(xform_index) //: list(text = list(text = list(path|text = list(/datum/xform))))
/// medium => regime => product key => the rules that make it, in order (the reverse index the wiki, the handbooks and the synthesizer read).
GLOBAL_LIST_EMPTY(xform_by_product) //: list(text = list(text = list(path|text = list(/datum/xform))))
/// The table of a medium and regime that has no rules.
GLOBAL_LIST_EMPTY(xform_empty_table) //: list(/datum/xform)

/// Sorts rules by priority, then by their stamped order.
/proc/cmp_xform_asc(datum/xform/a, datum/xform/b) as num
	if(a.priority != b.priority)
		return a.priority - b.priority
	return a.order - b.order

/// A compiled rule: the flat, read-only form the matcher uses. Built from the merged entry of a rule type; never written after the build.
/datum/xform
	var/rule_type //: path|null
	var/name //: text|null
	var/id //: num|text|null
	var/desc //: text|null
	var/medium //: text|null
	var/regime = REGIME_INSTANT as text
	/// Rows of list(currency, key, amount, into).
	var/list/takes //: list(tuple(text, path|text, num, path|text|null))
	var/list/catalysts //: list(tuple(text, path|text, num, path|text|null))
	var/list/blocked_by //: list(tuple(text, path|text, num, path|text|null))
	var/list/makes //: list(tuple(text, path|text, num, path|text|null))
	/// The reagent terms as key => amount (the shape holders are asked in), or null.
	var/list/reagent_takes //: list(text = num)
	var/list/reagent_catalysts //: list(text = num)
	var/list/reagent_blocked //: list(text = num)
	/// The id of the generated route this rule is (code/domains/world_model/reagents/blocks/routes.dm), or null for a declared rule.
	var/route_id as text|null
	/// The gas terms of a gas rule as gas type => minimum moles (the shape the dispatcher reads the mixture's readings in), or null.
	var/list/gas_takes //: list(path|text = num)
	/// A gas rule's temperature window (null: open), read from its temperature_in() condition.
	var/min_temp //: num|null
	var/max_temp //: num|null
	/// A gas rule that makes fires bigger (hotspot = TRUE).
	var/expands_hotspot = FALSE as num
	/// A kitchen rule's ingredients: the item types in order (one entry per term, duplicates kept) and the grown items by kitchen tag.
	var/list/cook_items //: list(path /obj/item|text)
	var/list/fruit_takes //: list(text = num)
	var/cooks_in = 0 as num
	var/cook_time = 0 as num
	var/mix = 0 as num
	/// The coating the items must carry: null for none, -1 for any, or a type.
	var/coating //: path|num|null
	/// A fusion rule: its two reactants (the first two reagent terms of `takes`), the energy it consumes and releases, the radiation and instability it adds per pair,
	/// the field energy and temperature it needs, and what it makes (reagent id => amount per pair).
	var/reactant_a //: path|text|null
	var/reactant_b //: path|text|null
	var/energy_in = 0 as num
	var/energy_out = 0 as num
	var/radiation = 0 as num
	var/instability = 0 as num
	var/min_level = 0 as num
	var/min_heat = 0 as num
	var/list/field_products //: list(text = num)
	/// A stack recipe (chosen mode, code/library/transformations/stack_recipes.dm): its title, who it is for, what it costs and makes, and how it is built.
	var/title //: text|null
	var/subject //: path|text|null
	var/cost = 1 as num
	var/max_made = 1 as num
	var/build_time = 0 as num
	var/one_per_turf = 0 as num
	var/on_floor = 0 as num
	var/use_material //: text|null
	var/pass_color //: num|null
	var/matter_material //: text|null
	var/group //: text|null
	var/replaces = FALSE as num
	var/list/drops //: list(path)
	/// A crafting recipe (code/library/transformations/crafting_recipes.dm): what the crafting window and steps read.
	var/list/reqs //: list(list(path = num))
	var/list/blacklist //: list(path|text)
	var/list/tool_behaviors //: list(text)
	var/list/tool_paths //: list(path /obj/item)
	var/list/parts //: list(path = num)
	var/list/chem_catalysts //: list(/atom)
	var/list/machinery //: list(/obj/machinery)
	var/category //: text|null
	var/subcategory //: text|null
	var/always_available = TRUE as num
	var/additional_req_text //: text|null
	var/material_template //: path /datum/material_template
	var/material_total = 0 as num
	/// Gas taken from the air around the subject once per step, gas => moles, or null.
	var/list/takes_ambient //: list(path|text = num)
	var/holds //: /datum/entry|text|/proc|null
	var/rate = RATE_INSTANT as num
	var/yield = 1 as num
	var/floor = 2 as num
	var/data_proc as text|null
	/// The constant data of the product (a paint's colour), or null: `with_data =`. Wins nothing over data_proc; a rule declares one of the two.
	var/data_const //: json|null
	/// list(reagent id, key, default) from `data_from = data_from_reagent(...)`: the product's data is that key of the settled holder's reagent data, else the default.
	var/list/data_from //: list(text)
	var/energy = 0 as num
	var/heat_to = XFORM_HEAT_AIR as text
	var/priority = PRIORITY_DEFAULT as num
	/// The declaration order of the type (its place in subtypesof(/transformation)), stamped at compile: what decides between rules of one priority.
	var/order = 0 as num
	var/capacity = CAPACITY_TRUNCATE as text
	var/says //: text|null
	var/plays //: text|null
	var/wiki = 0 as num
	var/notice_type = /datum/notice/transformed //: path|null
	var/then_proc as text|null
	/// The subject var whose uses a step spends (`spends`), or null; spends_all spends them all.
	var/spends //: text|null
	var/spends_all = FALSE as num
	/// The compiled spawns() rows of the rule (xform_spawn_rows()), or null.
	var/list/spawn_rows //: list(/datum/xform_spawn)
	/// The compiled sets_off() rows of the rule (xform_effect_rows()), or null.
	var/list/effect_rows //: list(/datum/xform_effect)
	var/important = FALSE as num
	// ---- derived at compile ----
	/// The first take's key: the index key.
	var/anchor //: path|text|null
	/// The reagent a reagent rule makes and how much per reaction unit.
	var/result //: path|text|null
	var/result_amount = 0 as num
	/// The reagent terms a reagent rule makes after its product, as rows of list(reagent id, units per reaction unit), or null.
	var/list/byproducts //: list(list(text|num))
	/// The number of terms taken: the specificity of the rule.
	var/specificity = 0 as num
	/// The type a subject_is() condition pins, or null.
	var/subject_type //: path|null
	/// Rows of list(lo, hi): the temperature bounds of the rule's conditions, registered as watch bands.
	var/list/bands //: list(list(num|null))
	/// TRUE when nothing but data decides the rule: no `then`, no `data`, no PROC_REF condition.
	var/plain = TRUE as num

/// The instance that owns the rule's procs.
/datum/xform/proc/owner_of() as /transformation
	return GLOB.xform_owners[rule_type]

/// How far one step of the rule goes in `holder`, in reaction units, given its stoichiometric `reaction_limit` (react still caps it at the limit).
/// The maths is Rust's (verdigris/domains/chem/src/reaction.rs); DM gathers the numbers.
/datum/xform/proc/progress(datum/reagents/holder, reaction_limit as num) as num
	var/list/reactants /*: list(null|num) */ = list()
	for(var/reactant in reagent_takes)
		reactants += holder.get_reagent_amount(reactant)
		reactants += LAZYACCESS(reagent_takes, reactant)
	// Catalytic material surfaces alter the ordinary reaction rate; no recipe knows an alloy name.
	var/multiplier = holder.my_atom?.material_reaction_rate_multiplier() || 1
	return vg_chem_reaction_progress(reaction_limit, rate, multiplier, yield, result_amount, result ? holder.get_reagent_amount(result) : 0, floor, reactants)

/// The rule of this type, or null when it is not one (a base, or not a transformation).
/proc/xform_of(rule_type /*: path */) as /datum/xform
	xform_ensure()
	return GLOB.xforms[rule_type]

/// The rules that are candidates for subjects holding `key` (its anchor bucket), sorted, or null.
/proc/xform_candidates(medium as text, regime as text, key /*: path|text */) as /list /*returns: list(/datum/xform)*/
	xform_ensure()
	var/list/by_regime /*: list(text = list(path|text = list(/datum/xform))) */ = GLOB.xform_index[medium]
	var/list/by_key /*: list(path|text = list(/datum/xform)) */ = by_regime?[regime]
	return by_key?[key]

/// The whole anchor table of a medium and regime: key => rules. The settle reads one entry per reagent of the subject.
/proc/xform_bucket_table(medium as text, regime as num|text) as /list /*returns: list(text|path = list(/datum/xform))*/
	xform_ensure()
	var/list/by_regime /*: list(text = list(path|text = list(/datum/xform))) */ = GLOB.xform_index[medium]
	return by_regime?[regime] || GLOB.xform_empty_table

/// Every rule of a medium and regime, sorted. The list is shared: read it, never write it.
/proc/xform_rules_in(medium as text, regime as text) as /list /*returns: list(/datum/xform)*/
	xform_ensure()
	var/list/by_regime /*: list(text = list(/datum/xform)) */ = GLOB.xform_by_regime[medium]
	return by_regime?[regime] || GLOB.xform_empty_table

/// The rules that make `key`, in order (the reverse index).
/proc/xform_makers_of(medium as text, regime as text, key as text) as /list /*returns: list(/datum/xform)*/
	xform_ensure()
	var/list/by_regime /*: list(text = list(path|text = list(/datum/xform))) */ = GLOB.xform_by_product[medium]
	var/list/by_key /*: list(path|text = list(/datum/xform)) */ = by_regime?[regime]
	return by_key?[key]

/// Compiles the rules the first time one is asked for.
/proc/xform_ensure() as num
	return CACHED(xform_table, XFORM_TABLE_ALL)

/// Every rule, sorted by (priority, order), compiled on first use. The list is shared: read it, never write it.
/proc/xform_all_rules() as /list /*returns: list(/datum/xform)*/
	xform_ensure()
	return GLOB.xform_rules

/// Compiles every rule: one /datum/xform per type under /transformation that declares a transformation() with takes (its static table, compiled
/// here), its owner instance, the index and the product index. Reports a rule that cannot compile (an unknown medium, a capacity not built, takes
/// with no key) and leaves it out. Once, the first time a rule is asked for (xform_ensure()).
/proc/xform_build(key) as num
	var/started = REALTIMEOFDAY
	GLOB.xforms = list()
	GLOB.xform_owners = list()
	GLOB.xform_rules = list()
	GLOB.xform_index = list()
	GLOB.xform_by_product = list()
	GLOB.xform_by_regime = list()
	var/list/order_of = list()
	var/place = 0
	for(var/type in typesof(/transformation))
		order_of[type] = ++place
	var/list/declaring = list()
	var/list/blocks = declared_static_block_procs()
	for(var/type in typesof(/transformation)) // static_root: a transformation() outside /transformation is a declaration error
		if(blocks[type])
			declaring += type
	sortTim(declaring, GLOBAL_PROC_REF(cmp_type_text_asc))
	for(var/type in declaring)
		var/datum/type_table/T = static_table_of(type)
		var/datum/centry/C = static_find(T, ENTRY_TRANSFORMATION)
		var/datum/entry/E = C?.item
		if(!E || (!length(E.args?["takes"]) && !E.args?["chosen"] && !E.args?["crafted"]))
			continue // a base: defaults for the rules under it
		var/datum/xform/X = xform_compile(type, E, order_of[type], C.origin)
		if(!X)
			continue
		GLOB.xforms[type] = X
		LAZYADD(GLOB.xform_rules, X)
	sortTim(GLOB.xform_rules, GLOBAL_PROC_REF(cmp_xform_asc))
	for(var/datum/xform/X as anything in GLOB.xform_rules)
		GLOB.xform_owners[X.rule_type] = new X.rule_type
		xform_index_rule(X)
	chem_routes_install() // the generated chemistry routes join the table when the reagents are known
	log_world("Transformations compiled: [length(GLOB.xform_rules)] rule(s) in [(REALTIMEOFDAY - started) / 10] s")
	return TRUE // the table is GLOB.xforms and its indexes; chem_routes_install() adds the routes' rules to them later

/// Files one compiled rule in the indexes (by anchor, by regime, by product). `touched` collects the lists it added to, for a caller that sorts them afterwards.
/proc/xform_index_rule(datum/xform/X, list/touched = null) as null
	var/list/by_regime /*: list(text = list(path|text = list(/datum/xform))) */ = GLOB.xform_index[X.medium]
	if(!by_regime)
		by_regime = list()
		GLOB.xform_index[X.medium] = by_regime
	var/list/by_key /*: list(path|text = list(/datum/xform)) */ = by_regime[X.regime]
	if(!by_key)
		by_key = list()
		by_regime[X.regime] = by_key
	LAZYINITLIST(by_key[X.anchor])
	by_key[X.anchor] += X
	touched?.Add(list(by_key[X.anchor]))
	var/list/listed_by_regime /*: list(text = list(/datum/xform)) */ = GLOB.xform_by_regime[X.medium]
	if(!listed_by_regime)
		listed_by_regime = list()
		GLOB.xform_by_regime[X.medium] = listed_by_regime
	LAZYINITLIST(listed_by_regime[X.regime])
	listed_by_regime[X.regime] += X
	touched?.Add(list(listed_by_regime[X.regime]))
	if(X.result)
		var/list/products_by_regime /*: list(text = list(path|text = list(/datum/xform))) */ = GLOB.xform_by_product[X.medium]
		if(!products_by_regime)
			products_by_regime = list()
			GLOB.xform_by_product[X.medium] = products_by_regime
		var/list/by_product /*: list(path|text = list(/datum/xform)) */ = products_by_regime[X.regime]
		if(!by_product)
			by_product = list()
			products_by_regime[X.regime] = by_product
		LAZYINITLIST(by_product[X.result])
		by_product[X.result] += X
		touched?.Add(list(by_product[X.result]))

/// One rule's flyweight from its merged entry, or null (and a report) when it cannot compile.
/proc/xform_compile(type /*: path */, datum/entry/E, order as num, origin as text) as /datum/xform
	var/list/arguments = E.args
	var/datum/xform/X = new
	X.rule_type = type
	X.order = order
	X.takes = xform_rows(arguments["takes"])
	X.catalysts = xform_rows(arguments["catalysts"])
	X.blocked_by = xform_rows(arguments["blocked_by"])
	X.makes = xform_rows(arguments["makes"])
	if(!length(X.takes) && !arguments["chosen"] && !arguments["crafted"])
		declare_report("[origin]: [type]: transformation() takes no terms -- a rule takes at least one")
		return null
	X.anchor = length(X.takes) ? X.takes[1][2] : type
	X.specificity = length(X.takes)
	X.medium = arguments["medium"] || (length(X.takes) ? xform_medium_of(X.takes[1][1]) : null)
	if(!X.medium)
		declare_report("[origin]: [type]: no medium for currency [X.takes[1][1]] -- name it with medium =")
		return null
	X.regime = text_or_null(arguments["regime"] || REGIME_INSTANT)
	X.name = arguments["name"]
	X.id = arguments["id"]
	X.desc = arguments["desc"]
	X.expands_hotspot = !!arguments["hotspot"]
	X.holds = arguments["holds"]
	if(!isnull(arguments["rate"]))
		X.rate = num_or_null(arguments["rate"])
	if(!isnull(arguments["yield"]))
		X.yield = num_or_null(arguments["yield"])
	if(!isnull(arguments["floor"]))
		X.floor = num_or_null(arguments["floor"])
	X.data_proc = "[xform_proc_name(arguments["data"])]" // a proc name (text): "" when there is none
	X.data_const = arguments["with_data"]
	var/list/data_from_arg = arguments["data_from"]
	X.data_from = data_from_arg
	if(!isnull(arguments["energy"]))
		X.energy = num_or_null(arguments["energy"])
	if(arguments["heat_to"])
		X.heat_to = text_or_null(arguments["heat_to"])
	if(!isnull(arguments["priority"]))
		X.priority = num_or_null(arguments["priority"])
	var/capacity = arguments["capacity"] || CAPACITY_TRUNCATE
	if(capacity != CAPACITY_TRUNCATE)
		declare_report("[origin]: [type]: capacity = [capacity] is not built -- only CAPACITY_TRUNCATE is (D10: a family flips through intended_changes.md)")
		return null
	X.capacity = CAPACITY_TRUNCATE
	X.says = arguments["says"]
	X.plays = arguments["plays"]
	if(arguments["notice"])
		var/notice = arguments["notice"]
		if(!ispath(notice, /datum/notice/transformed))
			declare_report("[origin]: [type]: notice must be a transformed notice type")
			return null
		X.notice_type = notice
	X.then_proc = "[xform_proc_name(arguments["then"])]" // a proc name (text): "" when there is none
	X.important = !!arguments["important"]
	X.spends = arguments["spends"]
	X.spends_all = !!arguments["spends_all"]
	if(arguments["spawns"])
		if(X.medium != MEDIUM_REAGENTS)
			declare_report("[origin]: [type]: spawns() is built for the reagents medium only")
			return null
		X.spawn_rows = xform_spawn_rows(type, origin, arguments["spawns"])
		if(!X.spawn_rows)
			return null
	if(arguments["effects"])
		if(X.medium != MEDIUM_REAGENTS)
			declare_report("[origin]: [type]: effects = sets_off() is built for the reagents medium only")
			return null
		X.effect_rows = xform_effect_rows(type, origin, arguments["effects"])
		if(!X.effect_rows)
			return null
	X.wiki = num_or_null(arguments["wiki"] || 0)
	if(X.medium == MEDIUM_FIELD)
		if(length(X.takes) >= 2)
			X.reactant_a = X.takes[1][2]
			X.reactant_b = X.takes[2][2]
		X.field_products = xform_assoc(X.makes, XCUR_REAGENT)
		X.energy_in = num_or_null(arguments["energy_in"] || 0)
		X.energy_out = num_or_null(arguments["energy_out"] || 0)
		X.radiation = num_or_null(arguments["radiation"] || 0)
		X.instability = num_or_null(arguments["instability"] || 0)
		X.min_level = num_or_null(arguments["min_level"] || 0)
		X.min_heat = num_or_null(arguments["min_heat"] || 0)
	if(X.medium == MEDIUM_CONTENTS)
		X.reagent_takes = xform_assoc(X.takes, XCUR_REAGENT)
		X.fruit_takes = xform_assoc(X.takes, XCUR_FRUIT)
		for(var/list/row as anything in X.takes)
			if(row[1] == XCUR_ITEM)
				LAZYADD(X.cook_items, row[2])
		for(var/list/row as anything in X.makes)
			if(row[1] == XCUR_ITEM)
				X.result = row[2]
				X.set_result_amount(num_or_null(row[3]))
				break
		X.cooks_in = num_or_null(arguments["cooks_in"] || 0)
		X.cook_time = num_or_null(arguments["cook_time"] || 0)
		X.mix = num_or_null(arguments["mix"] || 0)
		X.coating = arguments["coating"]
	if(arguments["chosen"])
		xform_compile_chosen(X, arguments["chosen"])
	if(arguments["crafted"])
		xform_compile_crafted(X, arguments["crafted"])
	if(X.medium == MEDIUM_REAGENTS)
		X.reagent_takes = xform_assoc(X.takes, XCUR_REAGENT)
		X.reagent_catalysts = xform_assoc(X.catalysts, XCUR_REAGENT)
		X.reagent_blocked = xform_assoc(X.blocked_by, XCUR_REAGENT)
		for(var/list/row as anything in X.makes)
			if(row[1] == XCUR_REAGENT)
				X.result = row[2]
				X.set_result_amount(num_or_null(row[3]))
				break
		var/passed_product = FALSE
		for(var/list/row as anything in X.makes)
			if(row[1] != XCUR_REAGENT)
				continue
			if(!passed_product)
				passed_product = TRUE
				continue
			LAZYADD(X.byproducts, list(list(row[2], row[3])))
		if(!X.result && !isnull(arguments["made"]))
			X.set_result_amount(num_or_null(arguments["made"]))
	if(X.medium == MEDIUM_GAS)
		X.gas_takes = xform_assoc(X.takes, XCUR_GAS)
	for(var/list/row as anything in xform_rows(arguments["takes_ambient"]))
		LAZYSET(X.takes_ambient, row[2], row[3])
	X.bands = xform_cond_bands(X.holds)
	if(X.medium == MEDIUM_GAS && length(X.bands))
		X.min_temp = X.bands[1][1]
		X.max_temp = X.bands[1][2]
	X.subject_type = text2type("[xform_cond_subject_type(X.holds)]") // a type path, or null
	X.plain = !X.then_proc && !X.data_proc && isnull(X.data_const) && !X.data_from && !xform_cond_calls_proc(X.holds)
	return X

/// The medium a currency lives in, when a rule does not name one.
/proc/xform_medium_of(currency as text) as text
	switch(currency)
		if(XCUR_REAGENT)
			return MEDIUM_REAGENTS
		if(XCUR_GAS)
			return MEDIUM_GAS
		if(XCUR_ITEM, XCUR_STACK, XCUR_FRUIT)
			return MEDIUM_CONTENTS
		if(XCUR_ORE)
			return MEDIUM_ORE_STOCK
	return null
