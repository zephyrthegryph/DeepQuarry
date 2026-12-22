// The table builder (doc/rewrite/final_api.html, section 1 "Declarations", "Precedence"; section 19 "E1, declarations").
//
// A type's entries are the CAPABILITIES lists on its ancestors and on itself, parents first. The builder compiles each type from
// its parent's compiled table plus its own list: it walks the list once, interns every entry (entries.dm), applies extend,
// configure and without in list order, expands each capability into the entries its definition brings, validates, and keeps the
// result. A type whose list adds nothing shares its parent's table. Every entry keeps the file:line of its CAPABILITIES list in
// every build (the explain tools say where anything came from in production too).
//
// Errors are reported as `file:line: [rule] message -- hint`. In a test build a report fails the run (stack_trace), unless a test
// captures them (GLOB.declare_report_capture); `declare_report()` is the one place.

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/centry)
/// One compiled item: an interned entry (or capability definition), where it came from, the capability that brought it, and the
/// when() blocks it sits inside. Immutable once built; tables of a parent and its subtypes share them.
/datum/centry
	/// A /datum/entry, or a /datum/capability definition.
	var/datum/item
	/// "file:line" of the CAPABILITIES list that declared it.
	var/origin as text|null
	/// The key of the capability whose definition brought this entry, or null for a type's own entry.
	var/owner //: path|text|null
	/// The enclosing when() entries, outermost first, or null.
	var/list/whens //: list(/datum/entry)
	/// The key extend/configure/without address it by: its own key =, namespaced by the capability for an op.
	var/eff_key //: path|text|null

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/type_table)
/// One type's compiled table. Read-only after build: never write one (its memos, entries_by_kind and static_built, fill themselves).
/datum/type_table
	var/owner_type //: path|null
	/// owner_type of the table this one was compiled on (null: compiled on nothing). table_build_chain() reuses a cached block table only on
	/// that same parent, so a chain walked wrongly can never hand a later lookup a block compiled on the wrong ancestors.
	var/parent_owner_type //: path|null
	/// /datum/centry in effective order.
	var/list/items //: list(/datum/centry)
	/// capability key -> the definition (type-level capabilities only).
	var/list/datum/capability/caps
	/// The reports made while building it.
	var/list/errors //: list(text)
	/// "kind|key" -> the centry a later declaration of the same key replaces in place (table_add_item()). Copied from the parent table.
	var/list/keyed //: list(text = /datum/centry)
	/// var names of the rel_grants() entries (relation-scoped grants), or null.
	var/list/rel_grant_vars //: list(text)
	/// TRUE when the type declares a while_slotted() entry: the ledger asks before it spends anything on a slot move (scopes.dm).
	var/has_slotted = FALSE as num
	/// TRUE when the type declares a type-level entry of a condition-scoped kind (cond_scope.dm).
	var/has_cond_scoped = FALSE as num
	/// ENGINE_HOOK_*: the lifecycle work an instance of the type needs.
	var/hook_flags = 0 as num
	/// compiled_entries()' cache: kind -> its centries, valid for `entries_items` (the items list it was built from) at `entries_items_len`.
	var/list/entries_by_kind //: list(text = list(/datum/centry))
	var/list/entries_items //: list(/datum/centry)
	var/entries_items_len = 0 as num
	/// A static table's (static_entries.dm): static kind -> what its engine made of the table's entry of that kind (static_built_of()), FALSE
	/// for nothing; filled the first time a type of the table asks.
	var/list/static_built //: list(text = /datum|num)

/// block type -> /datum/type_table. A static, not a GLOB list: global datums are made while the globals are still being built, and their
/// declarations (a rel_add(..., key) in a global's New()) must already be readable. The table builds lazily on the first lookup.
/proc/type_blocks_cache() as /list /*returns: list(path = /datum/type_table)*/
	var/static/list/cache = list() // ALLOW(cache,sys_static_getter): a mutable static, not a GLOB list, because the declaration tables are built while the globals are still being made
	return cache

/// instance type -> /datum/type_table (see type_blocks_cache()). A real global, not a GLOB list, for the same reason: tables are built while the
/// globals are still being made. Hot readers index it directly (`type_table_store?[T.type]`: null before the first table is built, a list
/// index instead of a proc call; table_of() runs ~2.6 M times in a Southern Cross boot); everything else asks type_table_cache().
GLOBAL_REAL_VAR(list/type_table_store) //: list(path = /datum/type_table)

/proc/type_table_cache() as /list /*returns: list(path = /datum/type_table)*/
	if(!type_table_store)
		type_table_store = list()
	return type_table_store

GLOBAL_VAR(declare_report_capture) //: list(text)|null

/// Reports a declaration error. A test that expects them sets GLOB.declare_report_capture to a list and reads it after.
/proc/declare_report(message as text) as null
	var/list/capture /*: list(text) */ = GLOB.declare_report_capture
	if(islist(capture))
		capture += message
		return
	var/static/list/reported /*: list(text = num) */ = list()
	if(reported[message])
		return
	reported[message] = TRUE
	if(!declare_reports_made)
		declare_reports_made = list()
	var/list/made = declare_reports_made
	made += message // the bake world refuses its bake when any was made (baked_tables.dm)
	stack_trace("DECLARE: [message]")

/// Every declaration error reported in this world, in order (declare_report()). A real global: tables are built while the globals are made.
GLOBAL_REAL_VAR(list/declare_reports_made) //: list(text = num)

/// The base proc CAPABILITIES overrides: appends this type's entry block (parents first through ..()).
/datum/proc/declared_entries(list/into /*: list(/datum/entry) */) as null
	SHOULD_CALL_PARENT(FALSE)
	SHOULD_NOT_SLEEP(TRUE)
	return

/// The compiled table of D's type, built once per type from its parent's.
/proc/table_of(datum/D) as /datum/type_table
	var/datum/type_table/T = type_table_store?[D.type]
	if(T)
		return T
	return table_build(D)

/// The table of a type that declares nothing, shared. Never written.
/proc/table_empty() as /datum/type_table
	var/static/datum/type_table/empty
	if(!empty)
		empty = new
		empty.items = list()
		empty.caps = list()
	return empty

/// The compiled table of `type` without an instance in hand (explain tools, tests). No instance is made: the generated block proc of every ancestor that
/// declares a block is called as a plain proc (src null; it reads nothing of src, only nameof() and PROC_REF() names, which are
/// compile-time text), so nothing of the type runs: no New(), no Initialize(), no registration. Null for a type with no block anywhere above it.
/// Each block is a proc its type defines (generated `declared_block_<type>()`, by typed path in declared_entries_procs()): text2path() of
/// "/T/proc/declared_entries" names only the base /datum definition for an override, which built and cached every table empty. A chain that brings no block for a type that has one is not
/// cached: it is reported, and the empty result returned uncached so table_of() later builds the real table from an instance.
/proc/table_of_type(type /*: path */, rebuild = FALSE as num) as /datum/type_table
	if(!ispath(type))
		return null
	var/datum/type_table/T = type_table_cache()[type]
	if(T)
		return T
	if(!rebuild && !declare_tables_baking())
		// A world reads its tables from the declaration bake (baked_tables.dm); only the bake world builds them.
		for(var/at = type; at; at = type_parent_of(at))
			if(declared_entries_procs()[at])
				return table_read(type)
		return null
	// The chain declared_entries() would bring, parents first: each ancestor's own block proc (a typed definition, generated), called with no src.
	var/list/procs = declared_entries_procs()
	var/list/block_procs = list()
	var/declarer = null
	for(var/at = type; at; at = type_parent_of(at)) // the real parent: a type with parent_type (/datum/prompt under /datum/request) is not its path's parent
		var/block_proc = procs[at]
		if(block_proc)
			block_procs.Insert(1, block_proc)
			declarer ||= at
	if(!length(block_procs))
		return null
	var/list/chain /*: list(/datum/entry/skip_built) */ = list(new /datum/entry/skip_built)
	for(var/block_proc in block_procs)
		try
			call(block_proc)(chain)
		catch(var/exception/E)
			// A block that reads its instance (a var as an entry argument) cannot be built without one: reported, never cached.
			log_world("table_of_type([type]): [block_proc] faulted without an instance: [E] at [E.file]:[E.line]; table not cached")
			declare_report("table_of_type([type]): [block_proc] reads its instance ([E] at [E.file]:[E.line]) -- a declaration takes constants, not instance vars")
			return null
	if(!length(table_split_blocks(chain)))
		log_world("table_of_type([type]): the block procs of [declarer] ([jointext(block_procs, ", ")]) brought no block; table not cached")
		declare_report("table_of_type([type]): the block procs of [declarer] brought no block -- the generated proc map is stale or the proc path did not resolve")
		return null
	return table_build_chain(type, chain)

/// The table of D's type: read from the declaration bake (baked_tables.dm). Only the bake world, which writes that bake, builds one here.
/proc/table_build(datum/D) as /datum/type_table
	if(!declare_tables_baking())
		return table_read(D.type)
	BOOT_PHASE_BEGIN(bp_chain)
	var/list/chain /*: list(/datum/entry/skip_built) */ = list(new /datum/entry/skip_built)
	D.declared_entries(chain)
	BOOT_PHASE_END(bp_chain, "table_build: declared_entries chain", D)
	return table_build_chain(D.type, chain)

/// The table of `type` from its declared_entries() chain: each block not yet compiled is compiled on its parent's table, in order.
/proc/table_build_chain(type /*: path */, list/chain /*: list(/datum/entry/skip_built) */) as /datum/type_table
	var/list/blocks = table_split_blocks(chain)
	var/datum/type_table/T = null
	// Set once a cached block table turns out to have been compiled on other ancestors than this chain's: every later block of the chain is
	// then compiled fresh and kept out of the cache (a block table cached under the wrong parent must never be built upon).
	var/mismatched = FALSE
	for(var/list/block in blocks)
		var/datum/entry/block/B = block[1]
		var/datum/type_table/built = mismatched ? null : type_blocks_cache()[B.block_type]
		if(built && built.parent_owner_type != T?.owner_type)
			log_world("table_build_chain([type]): the cached table of block [B.block_type] was compiled on [built.parent_owner_type || "nothing"], but this chain puts it on [T?.owner_type || "nothing"]; compiling the rest of the chain fresh, uncached")
			declare_report("table_build_chain([type]): block [B.block_type] was cached on parent [built.parent_owner_type || "nothing"], not [T?.owner_type || "nothing"] -- an ancestor walk ignored parent_type")
			mismatched = TRUE
			built = null
		if(!built)
			var/list/entries = block[2]
			if(mismatched)
				entries = table_block_entries(B.block_type, entries)
			BOOT_PHASE_BEGIN(bp_compile)
			built = table_compile(B.block_type, T, entries, entry_origin_text(B.file, B.line), B.file)
			BOOT_PHASE_END(bp_compile, "table_build: table_compile (block)", null)
			if(!mismatched)
				type_blocks_cache()[B.block_type] = built
		T = built
	if(!T)
		T = table_compile(type, null, null, null)
	else if(T.owner_type != type && stat_type_needs_own_table(type, T.owner_type))
		// A type that declares nothing shares its ancestor's table, but a FORMULA stat it declares (STAT lines are not table entries) must be
		// computed at init: it gets its own table, whose hooks say so.
		T = table_compile(type, T, null, null)
	if(!mismatched)
		type_table_cache()[type] = T
	return T

/// The entries of `block_type`'s own CAPABILITIES block. A chain collected with the skip_built marker carries none for a block that was already
/// cached (`chain_entries` empty), so they are read again from the generated block proc, called without an instance as table_of_type() does.
PROC_SUMMARY(/proc/table_block_entries) // call() of a generated block proc: it only appends declaration entries, reading no instance var
/proc/table_block_entries(block_type /*: path */, list/chain_entries) as /list /*returns: list(/datum/entry)*/
	if(length(chain_entries))
		return chain_entries
	var/block_proc = declared_entries_procs()[block_type]
	if(!block_proc)
		return chain_entries
	var/list/full = list()
	call(block_proc)(full)
	for(var/list/block in table_split_blocks(full))
		var/datum/entry/block/B = block[1]
		if(B.block_type == block_type)
			return block[2]
	return chain_entries

/// The first item of the chain table_build() asks declared_entries() for: a block whose table is already compiled adds its marker and nothing
/// else (the generated `declare_block_skipped(into, T)`), because table_build() only reads the entries of blocks it has not compiled. A chain
/// without it (profile_sets_of(), tests) gets every block's entries.
/datum/entry/skip_built
	kind = "skip_built"

/proc/declare_block_skipped(list/into /*: list(/datum/entry) */, block_type /*: path */) as num
	return length(into) && istype(into[1], /datum/entry/skip_built) && !isnull(type_blocks_cache()[block_type])

/// A declared_entries() chain split at its blocks: list(list(block, entries), ...) in order.
/proc/table_split_blocks(list/chain) as /list /*returns: list(tuple(/datum/entry/block, list(/datum/entry)))*/
	. = list()
	var/list/current = null
	for(var/entry in chain)
		if(istype(entry, /datum/entry/block))
			current = list(entry, list())
			. += list(current)
		else if(current)
			current[2] += list(entry)

/// A table from `parent` (null: empty) plus `entries`, all declared at `origin` (or, when the list carries entry_line() markers and `file` is
/// given, each at file:line of its own marker). Builds, applies, validates.
/proc/table_compile(type /*: path */, datum/type_table/parent, list/entries, origin as text, file = null as text) as /datum/type_table
	var/datum/type_table/T = new
	T.owner_type = type
	T.parent_owner_type = parent?.owner_type
	T.items = parent ? parent.items.Copy() : list()
	T.caps = parent ? parent.caps.Copy() : list()
	T.errors = parent?.errors ? parent.errors.Copy() : null
	T.keyed = parent?.keyed ? parent.keyed.Copy() : null
	var/origin_now = origin
	BOOT_PHASE_BEGIN(bp_apply)
	for(var/item in entry_flatten(entries))
		if(istype(item, /datum/entry/line))
			var/datum/entry/line/L = item
			if(file || L.file)
				origin_now = entry_origin_text(L.file || file, L.line, L.section_name)
			continue
		table_apply(T, item, origin_now, null, null)
	BOOT_PHASE_END(bp_apply, "table_compile: apply entries", null)
	BOOT_PHASE_BEGIN(bp_validate)
	table_validate(T, parent)
	BOOT_PHASE_END(bp_validate, "table_compile: table_validate", null)
	T.rel_grant_vars = null
	T.has_slotted = FALSE
	T.has_cond_scoped = FALSE
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/E = C.item
		if(istype(E) && E.kind == ENTRY_REL_GRANTS)
			LAZYOR(T.rel_grant_vars, E.args["var"])
		else if(istype(E) && E.kind == ENTRY_WHILE_SLOTTED)
			T.has_slotted = TRUE
		else if(istype(E) && isnull(C.owner) && entry_engine_for(E.kind)?.cond_scoped)
			T.has_cond_scoped = TRUE
	if(T.has_slotted)
		table_slot_gates(T) // a gated or reading while_slotted entry is re-applied when what it reads changes (scopes.dm)
	if(T.has_cond_scoped)
		table_cond_gates(T) // a condition-scoped entry is re-applied when its conditions or the vars it reads change (cond_scope.dm)
	BOOT_PHASE_BEGIN(bp_flags)
	T.hook_flags = table_hook_flags(T)
	BOOT_PHASE_END(bp_flags, "table_compile: hook flags", null)
	BOOT_PHASE_BEGIN(bp_accept)
	acceptance_compile_table(T)
	BOOT_PHASE_END(bp_accept, "table_compile: acceptance", null)
	return T

/// ENGINE_HOOK_* bits of a compiled table: what the lifecycle must call on an instance of the type.
/proc/table_hook_flags(datum/type_table/T) as num
	. = 0
	for(var/datum/centry/C as anything in T.items)
		if(istype(C.item, /datum/capability))
			var/datum/capability/def = C.item
			. |= def.holder_hooks
		else
			var/datum/entry/E = C.item
			if(istype(E) && E.kind == ENTRY_REL_GRANTS)
				. |= ENGINE_HOOK_INIT
			else if(istype(E) && E.kind == ENTRY_ON_CHANGE)
				. |= ENGINE_HOOK_INIT // the baseline of an on_change hook is taken when the holder initializes
			else if(istype(E) && E.kind == ENTRY_MODES)
				. |= ENGINE_HOOK_INIT | ENGINE_HOOK_MODES // the mode its var names is granted when the holder initializes
			else if(istype(E) && E.kind == ENTRY_VERB)
				. |= ENGINE_HOOK_INIT // a type's verb entries are put on the instance when it initializes
			else if(istype(E) && E.kind == ENTRY_EVERY && isnull(C.owner))
				. |= ENGINE_HOOK_INIT // a type-level every() is armed when the holder initializes
			else if(istype(E) && E.kind == ENTRY_SLOT && !isnull(E.args["starts"]))
				. |= ENGINE_HOOK_INIT | ENGINE_HOOK_SLOT_STARTS // a slot's starting contents are made when the holder initializes
			else if(istype(E) && E.kind == ENTRY_AFTER_INIT)
				. |= ENGINE_HOOK_INIT | ENGINE_HOOK_AFTER_INIT // armed when the instance's init is complete
	if(T.has_cond_scoped)
		. |= ENGINE_HOOK_INIT | ENGINE_HOOK_COND_SCOPED
	if(stat_table_needs_init(T))
		. |= ENGINE_HOOK_INIT | ENGINE_HOOK_STATS
	. |= lifeform_hook_flags(T) // the lifecycle forms (code/engine/lifeforms/forms.dm)



/// Reports an error on `T` and through declare_report().
/proc/table_error(datum/type_table/T, origin as text, rule as text, message as text, hint as text) as null
	var/text = "[origin || "?"]: [rule] [T.owner_type]: [message][hint ? " -- [hint]" : ""]"
	LAZYADD(T.errors, text)
	declare_report(text)

/// Applies one declared item to the table being built.
/proc/table_apply(datum/type_table/T, item, origin as text, owner /*: path|text */, list/whens) as null
	if(istype(item, /datum/capability))
		table_add_capability(T, item, origin, owner, whens)
		return
	var/datum/entry/E = item
	if(!istype(E))
		table_error(T, origin, "[declare_rule(RULE_NOT_AN_ENTRY)]", "[item] is not an entry or a capability", "a declaration list holds the constructors of code/engine/declare/entries.dm and the library")
		return
	switch(E.kind)
		if(ENTRY_BLOCK)
			return
		if(ENTRY_WHEN)
			var/list/inner = whens ? whens.Copy() : list()
			inner += E
			for(var/child in E.children)
				table_apply(T, child, origin, owner, inner)
			return
		if(ENTRY_EXTEND)
			table_apply_extend(T, E, origin, owner, whens)
			return
		if(ENTRY_CONFIGURE)
			table_apply_configure(T, E, origin)
			return
		if(ENTRY_WITHOUT)
			table_apply_without(T, E, origin)
			return
		if(ENTRY_REF_ONE, ENTRY_REF_MANY, ENTRY_OWNS_ONE, ENTRY_OWNS_MANY)
			table_add_relation(T, E, origin, owner, whens)
			return
		if(ENTRY_LINK)
			link_register(E)
	table_add_item(T, E, origin, owner, whens, E.key)

/// Adds a centry. `eff_key` is what extend/configure/without address it by.
///
/// The one override rule: an entry of a keyed kind (table_keyed_kind(): an op, a relation, a lifecycle form) whose key the table already has
/// replaces that entry at its position; a new key appends. So a subtype's re-declaration of its parent's op keeps the parent's place in the
/// menu and the click order, and a later entry of the same block replaces an earlier one the same way. Every consumer (the op index, the
/// lifeform plan, the relation tables) reads the items once each and never sees two entries of one key.
/proc/table_add_item(datum/type_table/T, datum/item, origin as text, owner /*: path|text */, list/whens, eff_key /*: path|text */) as /datum/centry
	var/datum/centry/C = new
	C.item = item // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	C.origin = origin
	C.owner = owner
	C.whens = whens
	C.eff_key = eff_key
	var/slot_key = table_keyed_kind(item, eff_key)
	if(slot_key)
		var/datum/centry/old = T.keyed?[slot_key]
		var/at = old ? T.items.Find(old) : 0
		LAZYSET(T.keyed, slot_key, C) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
		if(at)
			T.items[at] = C // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
			return C
	LAZYADD(T.items, C) // ALLOW(ownership): an engine record owned by its own end path (a flyweight, or a record the framework tears down)
	return C

/// The replacement key of an item (see table_add_item()), or null for an item that accumulates (extend, on_change, every, ...). A relation is
/// keyed by its var, whatever its kind (table_add_relation() checks the kinds agree); an op by its effective key; a lifecycle form by its key.
/proc/table_keyed_kind(datum/item, eff_key /*: path|text */) as text
	if(!istype(item, /datum/entry))
		return null
	var/datum/entry/E = item
	switch(E.kind)
		if(ENTRY_REF_ONE, ENTRY_REF_MANY, ENTRY_OWNS_ONE, ENTRY_OWNS_MANY)
			return "relation|[E.args["var"]]"
		if(ENTRY_OP)
			return isnull(eff_key) ? null : "op|[eff_key]"
	if(isnull(E.key) || !lifeform_kinds()[E.kind])
		return null
	return "lifeform|[E.key]"

/proc/declare_rule(rule as text) as text
	return "\[[rule]]"

/proc/table_add_capability(datum/type_table/T, datum/capability/def, origin as text, owner /*: path|text */, list/whens) as null
	var/key = def.key
	var/datum/capability/known = T.caps[key]
	if(known)
		if(known == def)
			return // an identical repeat dedupes
		var/datum/centry/first = table_find_cap_centry(T, known)
		table_error(T, origin, declare_rule(RULE_CAP_CONFLICT), "capability [key] is declared twice with different params ([cap_params_text(known)] at [first?.origin || "?"], and [cap_params_text(def)] here)", "use configure(CAP_X, param = value) to change what the type inherits")
		return
	T.caps[key] = def
	table_add_item(T, def, origin, owner, whens, key)
	var/list/children = def.entries()
	if(!length(children))
		return
	for(var/child in entry_flatten(children))
		table_apply_child(T, child, origin, def, whens)

/// An entry a capability's definition brings: kept with its owner, ops namespaced by the capability.
/proc/table_apply_child(datum/type_table/T, child, origin as text, datum/capability/owner_def, list/whens) as null
	if(istype(child, /datum/entry))
		var/datum/entry/E = child
		if(E.kind == ENTRY_WHEN)
			var/list/inner = whens ? whens.Copy() : list()
			inner += E
			for(var/grandchild in E.children)
				table_apply_child(T, grandchild, origin, owner_def, inner)
			return
		if(E.kind in list(ENTRY_EXTEND, ENTRY_CONFIGURE, ENTRY_WITHOUT, ENTRY_BLOCK))
			table_apply(T, E, origin, owner_def.key, whens)
			return
		var/eff = E.key
		if(E.kind == "op" && E.key)
			eff = cap_op_key(owner_def, E.key)
		table_add_item(T, E, origin, owner_def.key, whens, eff)
		return
	table_apply(T, child, origin, owner_def.key, whens)

/// The namespaced key of an op a capability brings: "cover.open", "cover.hatch.open", "cell_bay.cell.insert". A selector at its
/// default value adds nothing.
/proc/cap_op_key(datum/capability/def, op_key /*: path|text */) as text
	var/datum/capability_info/info = def.cap_id ? capability_info(def.cap_id) : null
	var/prefix = info?.name || "[def.cap_id]"
	if(def.selector && !cap_selector_is_default(def, info))
		return "[prefix].[def.selector].[op_key]"
	return "[prefix].[op_key]"

/proc/cap_selector_is_default(datum/capability/def, datum/capability_info/info) as num
	if(!info?.key_param)
		return TRUE
	var/default_value = null
	if(info.key_param in def.vars)
		default_value = def.initial_var_by_name(info.key_param)
	return isnull(default_value) ? FALSE : "[default_value]" == def.selector

/proc/table_find_cap_centry(datum/type_table/T, datum/capability/def) as /datum/centry
	for(var/datum/centry/C as anything in T.items)
		if(C.item == def)
			return C
	return null

/// A relation entry: replaces an earlier one for the same var of the same kind family; a different kind for a var is an error.
/proc/table_add_relation(datum/type_table/T, datum/entry/E, origin as text, owner /*: path|text */, list/whens) as null
	var/var_name = E.args["var"]
	var/datum/centry/old = T.keyed?["relation|[var_name]"]
	var/datum/entry/OE = old?.item
	if(istype(OE) && (old in T.items))
		if(OE == E)
			return
		var/old_owns = (OE.kind == ENTRY_OWNS_ONE || OE.kind == ENTRY_OWNS_MANY)
		var/new_owns = (E.kind == ENTRY_OWNS_ONE || E.kind == ENTRY_OWNS_MANY)
		if(old_owns != new_owns)
			table_error(T, origin, declare_rule(RULE_RELATION_KIND), "var '[var_name]' is declared [OE.kind] at [old.origin] and [E.kind] here", "one kind per var across the hierarchy: a subtype may change an option, never the kind")
			return
	table_add_item(T, E, origin, owner, whens, E.key) // replaces the earlier declaration of the var in place

/// Does an extend()/without() target name something the table has? Text: an entry key. A number: a capability id the table has, or a tag. A
/// path: an action type. A list of keys (extend(list("a", "b"), ...)): every one of them.
/proc/table_resolves(datum/type_table/T, target) as num
	if(islist(target))
		for(var/one in target)
			if(!table_resolves(T, one))
				return FALSE
		return length(target) > 0
	if(ispath(target))
		return ispath(target, /datum/act) || ispath(target, /datum/notice)
	if(isnum(target))
		if(target >= TAG_BASE)
			return !!declared_op_tags()["[target]"] // a tag some op carries (the generated registry; analyze gen rejects an extend of any other)
		for(var/key in T.caps)
			var/datum/capability/def = T.caps[key]
			if(def.cap_id == target)
				return TRUE
		return FALSE
	for(var/datum/centry/C as anything in T.items)
		if(C.eff_key == target)
			return TRUE
	return FALSE

/proc/table_apply_extend(datum/type_table/T, datum/entry/E, origin as text, owner /*: path|text */, list/whens) as null
	var/target = E.args["target"]
	if(!table_resolves(T, target))
		table_error(T, origin, declare_rule(RULE_UNKNOWN_KEY), "extend([islist(target) ? "list([jointext(target, ", ")])" : target]) names a key nothing in the table has", "spell an op key as the declaration does (\"cover.open\"), or use CAP_X, TAG_X or an action type")
		return
	table_add_item(T, E, origin, owner, whens, null)

/proc/table_cap_defs(datum/type_table/T, cap_id as num, selector as text) as /list /*returns: list(/datum/capability)*/
	. = list()
	for(var/key in T.caps)
		var/datum/capability/def = T.caps[key]
		if(def.cap_id == cap_id && (isnull(selector) || def.selector == selector))
			. += def

/proc/table_apply_configure(datum/type_table/T, datum/entry/E, origin as text) as null
	var/datum/capability/change_call = E.args["def"]
	var/variant = E.args["variant"]
	if(!istype(change_call) || !change_call.cap_id)
		table_error(T, origin, declare_rule(RULE_CONFIGURE), "configure() takes a capability constructor change_call, got [change_call]", "configure(e1_widget(\"a\", power = 9))")
		return
	var/list/defs /*: list(/datum/capability) */ = table_cap_defs(T, change_call.cap_id, change_call.selector)
	if(!length(defs) && isnull(change_call.selector))
		defs = table_cap_defs(T, change_call.cap_id, null)
	if(!length(defs))
		table_error(T, origin, declare_rule(RULE_CONFIGURE), "configure(CAP [change_call.cap_id][change_call.selector ? ", \"[change_call.selector]\"" : ""]) names a capability the type does not have", "declare it first in this or an ancestor's list")
		return
	if(length(defs) > 1)
		table_error(T, origin, declare_rule(RULE_CONFIGURE), "configure(CAP [change_call.cap_id]) matches [length(defs)] capabilities and no selector was given", "name the selector: configure(e1_widget(\"selector\", ...))")
		return
	var/datum/capability/old = defs[1]
	var/list/changes = change_call.ctor ? change_call.ctor.Copy() : list()
	if(old.selector)
		var/datum/capability_info/info = capability_info(old.cap_id)
		if(info?.key_param)
			changes -= info.key_param // the selector names which one; it is not a change
	var/datum/capability/replacement = cap_reconfigured(old, changes, variant, E.args["reset"])
	if(replacement == old)
		return
	// Expand against the surviving table so nested definitions participate in
	// the normal deduplication, conflict checks and keyed replacement rules.
	var/datum/centry/root = table_find_cap_centry(T, old)
	var/at = table_remove_entries(T, list(root))
	var/start = length(T.items) + 1
	table_add_capability(T, replacement, root.origin, root.owner, root.whens)
	if(at < start && start <= length(T.items))
		T.items = T.items.Copy(1, at) + T.items.Copy(start) + T.items.Copy(at, start)

/proc/table_apply_without(datum/type_table/T, datum/entry/E, origin as text) as null
	var/target = E.args["target"]
	var/selector = E.args["selector"]
	var/list/removed /*: list(/datum/centry) */ = list()
	for(var/datum/centry/C as anything in T.items)
		if(isnum(target))
			var/datum/capability/def = C.item
			if(istype(def) && def.cap_id == target && (isnull(selector) || def.selector == selector))
				removed += C
		else if(C.eff_key == target)
			removed += C
	if(!length(removed))
		table_error(T, origin, declare_rule(RULE_WITHOUT), "without([target]) names nothing the type has", "the key must exist in an ancestor's list, or be the CAP id of a capability it declares")
		return
	table_remove_entries(T, removed)

/// Both configure and without remove the entire owned expansion. A keyed
/// override can precede its owner, so find all child definitions first.
/// Return the first named entry's position among the surviving entries.
/proc/table_remove_entries(datum/type_table/T, list/removed /*: list(/datum/centry) */) as num
	var/list/dropped_caps /*: list(path|text) */ = list()
	for(var/datum/centry/C as anything in removed)
		var/datum/table_item = C.item
		if(istype(table_item, /datum/capability))
			var/datum/capability/def = table_item
			dropped_caps += def.key
	var/previous = 0
	while(previous < length(dropped_caps))
		previous = length(dropped_caps)
		for(var/datum/centry/C as anything in T.items)
			if(C.owner && (C.owner in dropped_caps) && istype(C.item, /datum/capability))
				var/datum/capability/child = C.item
				dropped_caps |= child.key
	for(var/key in dropped_caps)
		if(T.caps)
			T.caps -= key
	var/list/keep /*: list(/datum/centry) */ = list()
	for(var/datum/centry/C as anything in T.items)
		if(C == removed[1])
			. = length(keep) + 1
		if((C in removed) || (C.owner && (C.owner in dropped_caps)))
			var/slot_key = table_keyed_kind(C.item, C.eff_key)
			if(slot_key && T.keyed?[slot_key] == C)
				LAZYREMOVE(T.keyed, slot_key)
			continue
		keep += C
	T.items = keep

/// The checks that need the whole table: a placed state-graph stage with several paths needs via =, and so on (graph.dm).
/proc/table_validate(datum/type_table/T, datum/type_table/parent = null) as null
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(istype(table_item, /datum/capability))
			var/datum/capability/def = table_item
			def.validate_in(T, C.origin)
			var/refusal = def.composition_error(T, null, null)
			if(refusal)
				table_error(T, C.origin, declare_rule(RULE_CAP_CONFLICT), refusal, "check the final composed capability set")
	BOOT_PHASE_BEGIN(bp_op)
	op_validate_table(T, parent)
	BOOT_PHASE_END(bp_op, "table_validate: op_validate_table", null)
	modes_validate_table(T)
	input_validate_table(T, parent)

/// Is `name` a proc (or verb) of `type` or of one of its ancestors? Read from the type tree, without an instance.
/proc/type_has_proc(type /*: path */, name as text) as num
	var/t = type
	while(t)
		if(path_text_exists("[t]/proc/[name]") || path_text_exists("[t]/verb/[name]"))
			return TRUE
		t = type_parent_of(t)
	return FALSE

/// A text handler of an input entry (click_on(), drag_onto(), ...) names a proc of the type or, failing that, an op key: input_dispatch() runs an op
/// for a name with no proc. A name that is neither (a typo, a renamed proc) would silently do nothing at click time, so it is a build error here.
/proc/input_validate_table(datum/type_table/T, datum/type_table/parent = null) as null
	if(!ispath(T.owner_type))
		return
	var/datum/op_index/index = null
	for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_INPUT))
		var/datum/entry/E = C.item
		var/handler = E.args["handler"]
		if(!istext(handler) || type_has_proc(T.owner_type, handler))
			continue
		if(!index)
			index = op_index_of_table(T, parent)
		if(index.by_key[handler])
			continue
		table_error(T, C.origin, declare_rule(RULE_INPUT_HANDLER), "[E.args["input"]] names \"[handler]\", which is neither a proc of the type nor one of its op keys", "name the handler with PROC_REF(x), or give it the key of an op the type declares")

/// Table-level checks a capability definition makes of its own params (a construction graph's start and via).
/datum/capability/proc/validate_in(datum/type_table/T, origin as text) as null
	return

/// The items of one kind (a /datum/entry kind, or ENTRY_CAPABILITY for definitions) in effective order. A fresh list.
/proc/compiled_entries(datum/type_table/T, kind as text) /*returns: list(/datum/centry)*/
	// Read on every timer fire, wake and refresh of a holder (every(), modes, slots): the filtered list is kept on the table per kind. A table's items
	// only change while it is built (a new list, or appended to), so the cache is valid while `items` is the same list with the same length.
	var/list/items /*: list(/datum/centry) */ = T.items
	if(T.entries_items != items || T.entries_items_len != length(items))
		T.entries_items = items
		T.entries_items_len = length(items)
		T.entries_by_kind = list()
	var/list/cached /*: list(/datum/centry) */ = T.entries_by_kind[kind]
	if(cached)
		return cached.Copy()
	cached = list()
	for(var/datum/centry/C as anything in items)
		if(kind == ENTRY_CAPABILITY)
			if(istype(C.item, /datum/capability))
				cached += C
		else
			var/datum/table_item = C.item
			if(istype(table_item, /datum/entry))
				var/datum/entry/E = table_item
				if(E.kind == kind)
					cached += C
	T.entries_by_kind[kind] = cached
	return cached.Copy()

/// The table's dump: one line per item, "kind key (args) @ origin", children indented by their when() depth. explain_type() returns it.
/proc/table_dump(datum/type_table/T) as text
	var/list/lines /*: list(null|text) */ = list("[T.owner_type]")
	for(var/datum/centry/C as anything in T.items)
		lines += table_dump_line(T, C)
	return jointext(lines, "\n")

/proc/table_dump_line(datum/type_table/T, datum/centry/C) as text
	var/indent = "  "
	for(var/i in 1 to length(C.whens))
		indent += "  "
	var/body
	if(istype(C.item, /datum/capability))
		var/datum/capability/def = C.item
		body = "capability [capability_label(def)][def.selector ? " \"[def.selector]\"" : ""] ([cap_params_text(def)])"
	else
		var/datum/entry/E = C.item
		body = "[E.kind][C.eff_key ? " \"[C.eff_key]\"" : ""] ([entry_args_text(E)])"
	var/when_text = ""
	for(var/datum/entry/W as anything in C.whens)
		when_text += " when([W.args["cond"]])"
	var/owner_text = ""
	if(C.owner)
		var/datum/capability/owner_def = T.caps[C.owner]
		owner_text = " from [owner_def ? "[capability_label(owner_def)][owner_def.selector ? ":[owner_def.selector]" : ""]" : C.owner]"
	return "[indent][body][when_text][owner_text] @ [C.origin]"

/// What a capability is called in a dump: its constructor's name, or its key for a legacy one.
/proc/capability_label(datum/capability/def) as text
	var/datum/capability_info/info = def.cap_id ? capability_info(def.cap_id) : null
	return info?.name || (def.cap_id ? "CAP [def.cap_id]" : "[def.key]")

/proc/entry_args_text(datum/entry/E) as text
	var/list/parts /*: list(null|text) */ = list()
	for(var/name in E.args)
		var/value = E.args[name]
		if(isnull(value) || value == FALSE)
			continue
		parts += "[name]=[islist(value) ? "list" : ((name == "stat" && isnum(value) && stat_def_of(value)) ? stat_label(value) : "[value]")]"
	for(var/child in E.children)
		var/datum/entry/CE = child
		if(istype(CE, /datum/entry/part))
			var/datum/entry/part/part_child = CE
			parts += part_child.describe()
		else
			parts += istype(CE) ? CE.kind : "[child]"
	return jointext(parts, ", ")

/// RustyDream calls this between ticks after rebinding method IDs. Rebuild
/// only the changed declaration subtree, including unloaded descendants so
/// a later table_read cannot revive the pre-edit bake. Never rerun setup.
/proc/refresh_live_declarations(root /*: path|null */, refresh_calls as num, refresh_reads as num) as num
	if(refresh_calls)
		callable_procs(null, TRUE)
		callable_paths(null, TRUE)
	if(refresh_reads && !plan_reader_keys_build())
		return FALSE
	if(!root)
		return TRUE
	var/list/tables = type_table_cache()
	var/list/blocks = type_blocks_cache()
	var/list/affected = typesof(root)
	var/list/declarations /*: list(path = path) */ = declared_entries_procs(TRUE)
	var/list/old_tables = list()
	var/list/old_blocks = list()
	for(var/subtype in affected)
		old_tables[subtype] = tables[subtype]
		old_blocks[subtype] = blocks[subtype]
		tables[subtype] = null
		blocks[subtype] = null
	var/success = TRUE
	try
		for(var/subtype in affected)
			// Plain data types legitimately have no capability block. A null
			// table is an error only when the type inherits a declaration.
			var/declaring = subtype
			while(declaring && !declarations[declaring])
				declaring = type_parent_of(declaring)
			if(declaring && !table_of_type(subtype, TRUE))
				success = FALSE
				break
	catch(var/exception/E)
		log_world("Live declaration refresh failed on [root]: [E]")
		success = FALSE
	for(var/subtype in affected)
		if(!success)
			tables[subtype] = old_tables[subtype]
			blocks[subtype] = old_blocks[subtype]
		else if(lifeform_plans)
			lifeform_plans[subtype] = null
	return success
