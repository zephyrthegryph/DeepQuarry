// Static entries (doc/rewrite/proposals/loot_and_map_resolvers.md): entries of a CAPABILITIES block that are read without an instance.
//
// A loot table or a map-time resolver belongs to a type that is never made (an /obj/random is resolved before it is instanced, a /loot/...
// table is a datum nobody holds). Its entry is declared in the type's CAPABILITIES block like any other, but a kind marked
// STATIC_ENTRY(kind) (code/defines/engine/declare/markers.dm) does not go into the instance chain, where a table is built from the first
// instance: `analyze gen declare` leaves it out of declared_entries() and writes the block into a typed proc of its own instead, named by
// declared_static_block_procs().
//
// A type's static table is built the first time it is asked for (static_table_of(), the static_tables shared cache) and kept: its nearest
// declaring ancestor's block compiled over that ancestor's own nearest declaring ancestor's table, parents first, one lean table per
// declaring type, shared by the types under it. What a kind makes of a table's entry (a loot declaration, a resolver's info, a type trait)
// is built by the kind's engine the first time a type of the table asks (static_built_of()) and kept on the table. A kind read as a whole
// (every transformation rule) names a root (static_root): its reader compiles every declaring type under the root the first time it is
// asked, and an entry of the kind declared outside the root is an error. The static table of every atom type is read by a job after boot (SSatoms table_warm_start()).
//
// Inheritance is the table builder's: a subtype's block is compiled over its nearest declaring ancestor's table. A kind marked
// singleton (one table, one resolver) takes at most one entry per type; a subtype that has inherited one changes it with
// configure(kind(...)), which the kind's engine merges (merge()); a plain second declaration is an error, reported when the block is
// compiled (the first use of a type under it; a unit test compiles every block).

/datum/entry_engine
	/// TRUE: entries of this kind are declared in CAPABILITIES blocks but read from the static tables (no instance).
	var/static_kind = FALSE as num
	/// TRUE: a type declares at most one entry of this kind; a subtype changes it with configure().
	var/singleton = FALSE as num
	/// A static kind read as a whole (every entry of it, not one type's): the type every declaring type must be under, so the reader compiles
	/// only the blocks under it. Null for a kind read one type at a time.
	var/static_root //: path|null

/// The entry a subtype ends up with when it writes configure(changes) over the inherited `old` (a static kind with singleton = TRUE).
/datum/entry_engine/proc/merge(datum/entry/old, datum/entry/changes) as /datum/entry
	return changes

/// What this static kind makes of the first entry `C` of its kind in table `T` (a loot declaration, a resolver's info, a type trait): built the
/// first time a type of the table asks (static_built_of()), shared by every type that reads the table. Null when the entry makes nothing.
/datum/entry_engine/proc/static_build(datum/type_table/T, datum/centry/C) as /datum
	return null

/// Counters of the static tables built so far, for the boot log (static_entries_report()) and the tests: blocks compiled, the microseconds they took
/// in all, and the slowest single first use (its type and microseconds: the block and every ancestor block it compiled).
GLOBAL_VAR_INIT(static_blocks_compiled, 0) //: num|null
GLOBAL_VAR_INIT(static_compile_us, 0) //: num|null
GLOBAL_VAR_INIT(static_worst_us, 0) //: num|null
GLOBAL_VAR(static_worst_type) //: path|null
/// How many static_table_build()s are running inside each other (an ancestor's block compiled for its subtype's first use).
GLOBAL_VAR_INIT(static_build_depth, 0) //: num|null

/// type => its static table (the static_tables cache): its own block over its ancestors', or the nearest declaring ancestor's; null when no ancestor
/// declares one. Built on first use, never invalidated (the blocks are code).
DECLARE_SHARED_CACHE(static_tables, GLOBAL_PROC_REF(static_table_build), SC_NEVER) //: list(path = /datum/type_table)

/// The static table of `type`: its own block over its ancestors', or the nearest ancestor's; null when no ancestor declares one.
/proc/static_table_of(type /*: path */) as /datum/type_table
	if(!ispath(type))
		return null
	return CACHED(static_tables, type)

/// The static_tables builder: the nearest declaring ancestor's table (the real parent chain, type_parent_of()), compiling its block over its own
/// ancestor's table when `type` is the declarer.
/proc/static_table_build(type /*: path */) as /datum/type_table
	var/list/procs = declared_static_block_procs()
	var/declarer = null
	for(var/at = type; at; at = type_parent_of(at))
		if(procs[at])
			declarer = at
			break
	if(!declarer)
		return null
	if(declarer != type)
		return static_table_of(declarer)
	var/started = rustg_time_microseconds(STATIC_ENTRIES_CLOCK)
	GLOB.static_build_depth++
	var/datum/type_table/parent = static_table_of(type_parent_of(type))
	var/list/row = call(procs[type])()
	var/datum/type_table/T = static_compile(type, parent, row[1], row[2], row[3])
	GLOB.static_build_depth--
	var/took = rustg_time_microseconds(STATIC_ENTRIES_CLOCK) - started // the ancestor blocks it compiled included: the cost of this first use
	GLOB.static_blocks_compiled++
	if(!GLOB.static_build_depth)
		GLOB.static_compile_us += took // the outermost build counts its chain once
	if(took > GLOB.static_worst_us)
		GLOB.static_worst_us = took
		GLOB.static_worst_type = type
	return T

/// What `kind`'s engine made of table `T`'s entry of the kind (static_build()), built the first time it is asked for and kept on the table; null when
/// T holds no entry of the kind or the entry makes nothing.
/proc/static_built_of(datum/type_table/T, kind as text) /*returns: num|/datum*/
	if(!T)
		return null
	var/known = T.static_built?[kind]
	if(!isnull(known))
		return known || null
	var/datum/centry/C = static_find(T, kind)
	var/datum/entry_engine/engine = C && entry_engine_for(kind)
	// The first use builds the type's shared declaration (a loot table's owned rows are rel_set() on the new datum): construction of data
	// nothing has read yet, not a write of the condition or output that happened to ask first, so the purity guard does not count it.
	var/pure_depth = GLOB.op_pure_depth
	var/derived_depth = GLOB.derived_evaluating
	GLOB.op_pure_depth = 0
	GLOB.derived_evaluating = 0
	var/made
	try
		made = engine ? engine.static_build(T, C) : null
	catch(var/exception/fault)
		GLOB.op_pure_depth = pure_depth
		GLOB.derived_evaluating = derived_depth
		throw fault
	GLOB.op_pure_depth = pure_depth
	GLOB.derived_evaluating = derived_depth
	LAZYSET(T.static_built, kind, made || FALSE)
	return made

/// The static tables built so far and the slowest first use, for the boot log.
/proc/static_entries_report(label as text) as null
	// DreamMaker reads neither a macro call inside a text's embedded expression ("bad embedded expression") nor a member of one
	// (`SHARED_CACHE(x).y` is "expected end of statement"): name the cache first.
	var/datum/shared_cache/traits = SHARED_CACHE(type_traits_of_entry)
	log_world("STATIC_ENTRIES ([label]): [traits.entry_count()] type traits built so far")
	log_world("STATIC_ENTRIES ([label]): [GLOB.static_blocks_compiled] of [length(declared_static_block_procs())] declaring blocks compiled on first use in [GLOB.static_compile_us / 1000] ms; slowest first use [GLOB.static_worst_type] [GLOB.static_worst_us / 1000] ms")

/// Sorts type paths by their text.
/proc/cmp_type_text_asc(a, b) as num
	return cmp_text_asc("[a]", "[b]")

/// Sorts numbers, biggest first.
/proc/cmp_numeric_dsc(a as num, b as num) as num
	return b - a

/// One block's static table over its ancestor's `parent` (null: none): the entries of file:line, in order, each with its own line.
/proc/static_compile(type /*: path */, datum/type_table/parent, file as text, line as num, list/entries /*: list(/datum/entry|/datum/entry/line|null) */) as /datum/type_table
	var/datum/type_table/T = new
	T.owner_type = type
	T.items = parent ? parent.items.Copy() : list()
	T.caps = list()
	var/origin = entry_origin_text(file, line)
	for(var/item in entry_flatten(entries))
		if(istype(item, /datum/entry/line))
			var/datum/entry/line/L = item
			origin = entry_origin_text(L.file || file, L.line, L.section_name)
			continue
		static_apply(T, item, origin)
	return T

/// Applies one declared item of a static block.
/proc/static_apply(datum/type_table/T, item, origin as text) as null
	var/datum/entry/E = item
	if(!istype(E))
		table_error(T, origin, declare_rule(RULE_NOT_AN_ENTRY), "[item] is not an entry", "a static block holds the constructors of its kinds (loot(), map_resolver(), ...) and configure() of them")
		return
	if(E.kind == ENTRY_CONFIGURE)
		static_configure(T, E, origin)
		return
	var/datum/entry_engine/engine = entry_engine_for(E.kind)
	if(!engine?.static_kind)
		table_error(T, origin, declare_rule(RULE_STATIC), "[E.kind] is not a static entry", "only kinds marked STATIC_ENTRY() are read without an instance")
		return
	if(engine.static_root && !ispath(T.owner_type, engine.static_root))
		table_error(T, origin, declare_rule(RULE_STATIC), "[E.kind]() is declared on [T.owner_type], outside [engine.static_root]", "[E.kind] is read as a whole from the types under [engine.static_root]: declare it on one of them")
		return
	if(engine.singleton)
		var/datum/centry/known = static_find(T, E.kind)
		if(known)
			table_error(T, origin, declare_rule(RULE_STATIC), "[E.kind]() is already declared for [T.owner_type] or an ancestor (at [known.origin])", "change what the supertype declared with configure([E.kind](...)); a second [E.kind]() would silently replace it")
			return
	table_add_item(T, E, origin, null, null, E.key)

/// configure(kind(...)) of a static entry: the engine's merge over the inherited entry, in the inherited entry's place.
/proc/static_configure(datum/type_table/T, datum/entry/E, origin as text) as null
	var/datum/entry/changes = E.args["def"]
	if(!istype(changes))
		table_error(T, origin, declare_rule(RULE_CONFIGURE), "configure() of a static block takes an entry constructor, got [changes]", "configure(loot(chance = 20))")
		return
	var/datum/entry_engine/engine = entry_engine_for(changes.kind)
	if(!engine?.static_kind)
		table_error(T, origin, declare_rule(RULE_CONFIGURE), "configure([changes.kind](...)) names no static kind", "only kinds marked STATIC_ENTRY() are configured here")
		return
	var/datum/centry/known = static_find(T, changes.kind)
	if(!known)
		table_error(T, origin, declare_rule(RULE_CONFIGURE), "configure([changes.kind](...)) names a [changes.kind] the type does not inherit", "declare it with [changes.kind](...) in this block, or configure one an ancestor declares")
		return
	var/datum/entry/merged = engine.merge(known.item, changes)
	if(T.items)
		T.items -= known
	table_add_item(T, merged, origin, null, null, known.eff_key)

/// The centry of `kind` in a static table (the first), or null.
/proc/static_find(datum/type_table/T, kind as text) as /datum/centry
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == kind)
			return C
	return null

/// The entry of `kind` that `type` ends up with (declared by it or an ancestor, configure()s applied), or null.
/proc/static_entry_of(type /*: path */, kind as text) as /datum/entry
	var/datum/type_table/T = static_table_of(type)
	if(!T)
		return null
	var/datum/centry/C = static_find(T, kind)
	return C?.item
