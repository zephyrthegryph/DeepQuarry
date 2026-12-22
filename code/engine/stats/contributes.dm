// contributes(), contributes_to(), immune_to() and what a type's compiled table says about its stats (doc/rewrite/final_api.html, section 5
// "Declaring" and "Conditional entries"; section 7 "What is consistent when"; section 19 "E3, stats").
//
//	contributes(STAT_X, cond | value | STAT_Y, priority =, reason =, key =, reads =)
//	contributes_to(nameof(rel), STAT_X, cond | value, priority =, key =, reads =)
//
//	factors(table, scale =, stacks =, rel =, part =, priority =, reads =, key =)
//
// factors() is the table form: the type's source (an affliction, a stasis hold, a body effect application) contributes a whole table (stat id -> value) to the
// stats of the entity its relation var `rel` names, at `scale` and `stacks`, exactly as hold_table() places one. `table` is a static alist or a PROC_REF
// x(datum/act/eval/A) returning one (a stage table, a species-merged table); `scale` and `stacks` are a constant, nameof(v) of a tracked var, or a PROC_REF. The
// entry re-holds at the exact new value whenever any of them (or the relation, or an enclosing when()) changes, with no banding, and releases its rows when the
// source or the relation goes. It is a contributes_to entry whose value is a table.
//
// A contribution's second argument is a CONDITION when the stat is boolean and a VALUE when it is not: nameof(v) (a var), a PROC_REF (a holder proc
// x(datum/act/A), which returns the boolean or the number), another stat's id, a capability key id, not()/all_of()/any_of() of those, or a
// constant. An enclosing when(cond, ...) gates the contribution: its condition is one of the stat's inputs, so the stat is right the moment the
// condition flips. `reads` is the var names a PROC_REF reads ("var", "rel.var" one hop, or SYSTEM_READ(system, "var")), written by hand until E5's
// generated reads replace it.

/// What a contribution's value is read from.
#define CV_CONST 1
#define CV_VAR 2
#define CV_STAT 3
#define CV_CAPKEY 4
#define CV_PROC 5
#define CV_TREE 6

/// What one when() block around a contribution asks (stat_contrib.gate_kinds): a var of the type, a holder proc, or a condition form that needs the full evaluator.
#define CG_OTHER 0
#define CG_VAR 1
#define CG_PROC 2

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/stat_contrib)
/// A contribution of the entity's type to one of its stats (the compiled form of a contributes() entry).
/datum/stat_contrib
	var/stat_id //: num|null
	var/value_kind as num|null
	/// The constant, var name, stat id, key id, proc name or condition tree.
	var/value_spec //: num|text|/datum/entry/part|list(/datum/entry)|list(num|text|list(text))|null
	var/priority = PRIORITY_DEFAULT as num
	var/reason //: text|path|null
	var/key //: num|text|path|null
	var/origin as text|null
	/// The enclosing when() conditions, outermost first, or null.
	var/list/whens //: list(/datum/entry)
	/// The raw reads list of the entry.
	var/list/reads //: list(text|list(text|path))
	/// The target entity's relation var, for a contributes_to entry.
	var/rel //: text|null
	/// A factors() entry: how its table, scale and stacks are read (CV_*), what each names, and the part its rows go under. table_kind is 0 for every other entry.
	var/table_kind = 0 as num
	var/table_spec //: text|list(num|text = num)|alist(num = num)|null
	var/scale_kind = CV_CONST as num
	var/scale_spec = 1 //: num|text
	var/stacks_kind = CV_CONST as num
	var/stacks_spec = 1 //: num|text
	var/part //: num|text|null
	var/serial = 0 as num
	/// One CG_* per entry of `whens`, read from the type when it is built: whether a when() condition is a var or a holder proc is a fact of the type, and
	/// asking the instance (`cond in vars`, a scan of every var, twice) on each gate evaluation was most of what a closed gate cost.
	var/list/gate_kinds //: list(num)
	/// The stat a contributes_to entry feeds on its target, resolved once when the type is built (null: undeclared, reported at the first evaluation).
	var/datum/stat_def/def
	/// TRUE when the entry's relation var is a var of the type (a fact of the type, read once at build: `rel in vars` is a linear scan on every evaluation).
	var/rel_declared = FALSE as num
	/// "[serial]" and "ct:[serial]", made once by set_serial(): the keys of this entry's record rows, read on every evaluation.
	var/serial_text as text|null
	var/row_key as text|null

/// Gives the entry its serial and the texts built from it.
/datum/stat_contrib/proc/set_serial(number as num) as null
	serial = number
	serial_text = "[number]"
	row_key = "ct:[number]"

/// One dependent of an input key: a stat to recompute, or a contributes_to entry to re-evaluate.
/datum/stat_dep
	var/stat_id as num|null
	/// The contributes_to entry's compiled contribution, or null for a stat of the same entity.
	var/datum/stat_contrib/ct

/// One hop reader: this type's stat reads `remote_var` of what `rel_var` names.
/datum/stat_hop
	var/rel_var //: text|null
	var/remote_var //: text|null
	var/stat_id as num|null
	var/datum/stat_contrib/ct
	/// SETTLE_INLINE for a single-valued edge, SETTLE_MARKED for a collection or a system edge.
	var/settle = SETTLE_MARKED as num
	/// For a system read: the system name and var.
	var/system as text|null
	/// The stat's text key, or null for a contributes_to reader.
	var/skey as text|null
	/// TRUE for a one-relation hop: the reverse index on the target (stat_record.hop_in) finds its readers.
	var/fast = FALSE as num
	/// The relation vars to walk from the written entity back to the reader, nearest the reader first: one for "rel.var", more for "a.b.var".
	var/list/path //: list(text)
	/// The contribution that reads this hop when it sits inside a when() block, else null: a reader whose gate is closed is not reached.
	var/datum/stat_contrib/gated

CAPABILITIES(/datum/stat_hop)
	ref_one(nameof(gated), /datum/stat_contrib)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/stat_type_info)
/// Everything the stat layer knows about one entity type, built from its compiled table. Read-only after build.
/datum/stat_type_info
	var/owner_type //: path|null
	/// The stats declared for the type.
	var/list/defs //: list(/datum/stat_def)
	/// stat id -> list of /datum/stat_contrib (the type's own contributions to that stat)
	var/list/contribs //: list(text = list(/datum/stat_contrib))
	/// input key (a var name, "capkey:ID") -> list of /datum/stat_dep
	var/list/inputs //: list(text = list(/datum/stat_dep))
	/// stat id -> list of stat ids that read it on the same entity
	var/list/stat_readers //: list(text = list(num))
	/// contributes_to contributions of this type, in order.
	var/list/ct_entries //: list(/datum/stat_contrib)
	/// Hops this type's stats read through (relation var -> hop list).
	var/list/hops //: list(text = list(/datum/stat_hop))
	/// A stat id -> TRUE when the instance has a var of the stat's name.
	var/list/has_var //: list(text = num)
	/// A stat key -> the type's own default of that var (the type-level constant), for the stats that have a var.
	var/list/consts //: list(text = num|text|path)
	/// TRUE when instances need their stats computed at init (any static contribution or gating).
	var/init_needed = FALSE as num
	/// The stats an instance computes at init, in rank order (stat_type_init_todo()): built on the first init, never written after.
	var/list/init_todo //: list(num)
	/// The relation vars of this type's one-relation hops, whose targets the stat layer indexes (stat_hop_attach).
	var/list/hop_rels //: list(text)
	/// "[stat id]" -> its rank: one above the highest rank of any stat it reads on the entity (0 when it reads none).
	var/list/ranks //: list(text = num)
	/// "[stat id]" -> what the stat reads that nothing publishes (code/engine/_generated/deps.dm), or no entry when every input is tracked. A stat
	/// with an entry recomputes on every read; any other caches its value on first read (stat_value()). Built with the type, never written after.
	var/list/untracked //: list(text = list(json|path|/datum))

/proc/contributes(stat_id as num, value /*: num|text|/datum/entry/part|list(/datum/entry) */ = null, priority = PRIORITY_DEFAULT as num, reason /*: path */ = null, key = null as text, list/reads /*: list(text) */ = null) as /datum/entry
	return entry_make("contributes", key, list("stat" = stat_id, "value" = value, "priority" = priority, "reason" = reason, "reads" = reads))

/proc/contributes_to(rel_var as text, stat_id as num, value = null as num|text, priority = PRIORITY_DEFAULT as num, key = null as text, list/reads /*: list(text) */ = null) as /datum/entry
	return entry_make("contributes_to", key, list("rel" = rel_var, "stat" = stat_id, "value" = value, "priority" = priority, "reads" = reads))

/// factors(table, scale =, stacks =, rel =, part =): see the header. `rel` is nameof(rel), the var naming the entity that receives the table.
/proc/factors(table /*: text|alist(num = num) */, scale = 1 as num|text, stacks = 1 as num|text, rel = null as text, part = null as text, priority = PRIORITY_DEFAULT as num, list/reads /*: list(text) */ = null, key /*: num|text|path */ = null) as /datum/entry
	if(isnull(rel))
		declare_report("factors(): `rel` names the relation var of the entity that receives the table (rel = nameof(owner))")
	return entry_make("factors", key, list("table" = table, "scale" = scale, "stacks" = stacks, "rel" = rel, "part" = part, "priority" = priority, "reads" = reads))

/// immune_to(STATUS_X, when = cond): a contribution that zeroes the status (TRUE on its companion immunity stat).
/proc/immune_to(status_id as num, when = null as num|text, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	when = cond_with_proc(when, when_proc)
	if(isnull(when))
		return entry_make("contributes", null, list("stat" = STAT_IMMUNE(status_id), "value" = TRUE, "priority" = PRIORITY_DEFAULT))
	return entry_make("contributes", null, list("stat" = STAT_IMMUNE(status_id), "value" = when, "priority" = PRIORITY_DEFAULT))

// ---- the compiled view of a type ----

/// The stat layer's view of E's type, built on first use: a /datum/stat_type_info, or FALSE for a type that has no stats, no contributions and no inputs.
/proc/stat_type_of(datum/E) /*returns: num|/datum/stat_type_info*/
	var/list/index /*: list(path = /datum/stat_type_info|num) */ = GLOB?.stat_type_index
	if(!islist(index))
		return FALSE
	var/info = index[E.type]
	if(!isnull(info))
		return info
	return stat_type_build(E)

/// Does a write of `key` on E reach the stat layer? stat_input_keys says some type's stat reads the key; this narrows it to E's type: a stat of
/// E's type reads it (inputs), a contribution of E's type is carried by it (ct_entries) or hops over it (hop_rels), or a reader elsewhere reaches
/// E through it (stat_hop_index) or a system reads it (stat_sys_vars). Those are everything stat_relation_changed() and stat_inputs_changed()
/// act on, so FALSE means both would do nothing. Before the type tables exist the answer is TRUE (asked again later, never cached).
/proc/stat_type_reads_key(datum/E, key as text) as num
	if(!GLOB?.stat_input_keys?[key])
		return FALSE
	if(GLOB.stat_hop_index?[key] || GLOB.stat_sys_vars?[key])
		return TRUE
	var/datum/stat_type_info/I /*: /datum/stat_type_info|num */ = stat_type_of(E)
	if(!I)
		return !islist(GLOB?.stat_type_index) || table_of(E) == table_empty()
	if(I.inputs[key] || (I.hop_rels && (key in I.hop_rels)))
		return TRUE
	for(var/datum/stat_contrib/ct as anything in I.ct_entries)
		if(ct.rel == key)
			return TRUE
	return FALSE

PROC_SUMMARY(/proc/stat_type_build) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_type_build(datum/E) /*returns: num|/datum/stat_type_info*/
	var/datum/type_table/T = table_of(E)
	if(T == table_empty())
		return FALSE // the globals are still being built: nothing is cached
	if(!GLOB.stat_defs_built)
		stat_defs_build()
	var/datum/stat_type_info/I = new
	I.owner_type = E.type
	I.defs = list()
	I.contribs = list()
	I.inputs = list()
	I.stat_readers = list()
	I.ct_entries = list()
	I.hops = list()
	I.has_var = list()
	I.consts = list()
	// Only the stats declared on E's type or an ancestor (most types declare none): asking every stat of the registry was ~600 k
	// stat_declared_on() calls at boot. The registry order is kept.
	var/list/declared_here = stat_defs_declared_under(E.type)
	for(var/id in (length(declared_here) ? GLOB.stat_defs : null))
		var/datum/stat_def/def = GLOB.stat_defs[id]
		if(!declared_here[def])
			continue
		LAZYADD(I.defs, def) // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
		I.has_var[def.skey] = (def.name in E.vars) ? TRUE : FALSE
		if(I.has_var[def.skey])
			I.consts[def.skey] = E.initial_var_by_name(def.name)
	var/serial = 0
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/entry = table_item
		if(entry.kind != "contributes" && entry.kind != "contributes_to" && entry.kind != "factors")
			continue
		if(entry.kind == "factors")
			var/datum/stat_contrib/table_contrib = stat_factors_from(E, entry, C)
			table_contrib.set_serial(--serial)
			LAZYADD(I.ct_entries, table_contrib) // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
			stat_index_table_inputs(E, I, table_contrib)
			continue
		var/datum/stat_contrib/contrib = stat_contrib_from(E, entry, C, I, T)
		if(!contrib)
			continue
		contrib.set_serial(--serial)
		if(entry.kind == "contributes_to")
			LAZYADD(I.ct_entries, contrib) // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
			stat_index_inputs(E, I, contrib, null)
			continue
		var/list/for_stat /*: list(/datum/stat_contrib) */ = I.contribs["[contrib.stat_id]"]
		if(!for_stat)
			for_stat = list()
			I.contribs["[contrib.stat_id]"] = for_stat
		for_stat += contrib
		stat_index_inputs(E, I, contrib, contrib.stat_id)
	for(var/datum/stat_def/def as anything in I.defs)
		if(def.immune_of)
			// A status reads its companion immunity stat: the immunity flipping recomputes it.
			var/datum/stat_def/status = def.immune_of
			var/list/immune_readers = I.stat_readers["[def.id]"]
			if(!immune_readers)
				immune_readers = list()
				I.stat_readers["[def.id]"] = immune_readers
			immune_readers |= list(status.id)
	// FORMULA stats read what they declare.
	for(var/datum/stat_def/def as anything in I.defs)
		if(def.rule == STAT_RULE_FORMULA)
			var/datum/stat_contrib/pseudo = new
			pseudo.stat_id = def.id
			pseudo.reads = def.formula_reads
			if(istext(def.formula))
				pseudo.value_kind = CV_PROC
				pseudo.value_spec = def.formula
				pseudo.reads = stat_reads_union(pseudo.reads, stat_generated_reads(E, def.formula))
			stat_index_inputs(E, I, pseudo, def.id)
	for(var/datum/stat_contrib/ct as anything in I.ct_entries)
		if(ct.table_kind)
			ct.rel_declared = (ct.rel in E.vars) ? TRUE : FALSE
			continue
		ct.def = stat_def_of(ct.stat_id) // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates; the stat is a registry flyweight
		ct.rel_declared = (ct.rel in E.vars) ? TRUE : FALSE
	I.init_needed = length(I.contribs) > 0 || length(I.ct_entries) > 0
	for(var/datum/stat_def/def as anything in I.defs)
		if(def.rule == STAT_RULE_FORMULA)
			I.init_needed = TRUE
	if(!length(I.defs) && !length(I.inputs) && !length(I.ct_entries))
		GLOB.stat_type_index[E.type] = FALSE
		return FALSE
	stat_check_contribs(E, I, T)
	stat_untracked_propagate(I)
	stat_build_ranks(I)
	GLOB.stat_type_index[E.type] = I
	return I

/// Reads what each when() block of `contrib` asks, once, from E's type (E is an instance of the type being built).
/proc/stat_contrib_gates_read(datum/E, datum/stat_contrib/contrib) as null
	if(!length(contrib.whens))
		return
	var/list/kinds /*: list(num) */ = list()
	for(var/datum/entry/W as anything in contrib.whens)
		var/cond = W.args["cond"]
		if(islist(cond) && length(cond) == 2 && cond[1] == COND_PROC && istext(cond[2]) && copytext(cond[2], 1, 5) != "cap:")
			kinds += CG_PROC // proc_value() / when_proc =: the holder's proc (the evaluator calls cond[2])
		else if(istext(cond) && (cond in E.vars))
			kinds += CG_VAR
		else
			kinds += CG_OTHER // a tree, an id, a capability's proc (the evaluator resolves the capability)
	contrib.gate_kinds = kinds

/// The compiled contribution of one contributes() / contributes_to() entry. null (reported) when it is malformed.
PROC_SUMMARY(/proc/stat_contrib_from) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_contrib_from(datum/E, datum/entry/entry, datum/centry/C, datum/stat_type_info/I, datum/type_table/T) as /datum/stat_contrib
	var/datum/stat_contrib/contrib = new
	var/list/stat_args = entry.args
	contrib.stat_id = stat_args["stat"]
	contrib.priority = num_or_null(entry.args["priority"])
	contrib.reason = stat_args["reason"]
	contrib.key = entry.key
	contrib.origin = C.origin
	var/list/declared_reads = entry.args["reads"]
	contrib.reads = declared_reads
	contrib.rel = stat_args["rel"]
	var/list/whens /*: list(/datum/entry) */ = null
	for(var/datum/entry/W as anything in C.whens)
		LAZYADD(whens, list(W))
	contrib.whens = whens
	stat_contrib_gates_read(E, contrib)
	var/spec = stat_args["value"]
	if(islist(spec))
		contrib.value_kind = CV_TREE
	else if(isnum(spec) && stat_def_of(spec))
		contrib.value_kind = CV_STAT
	else if(isnum(spec) && spec >= CAPKEY_ID_BASE)
		contrib.value_kind = CV_CAPKEY
	else if(istext(spec))
		contrib.value_kind = (spec in E.vars) ? CV_VAR : CV_PROC
	else
		contrib.value_kind = CV_CONST
	contrib.value_spec = spec
	if(contrib.value_kind == CV_PROC)
		// The generated reads are the inputs; a hand-written reads = list(...) only adds to them (it can no longer hide one).
		contrib.reads = stat_reads_union(contrib.reads, stat_generated_reads(E, spec))
	return contrib

/// How an argument of factors() (the table, scale or stacks) is read: a constant (a list or a number), a var of the holder, or a holder proc.
/proc/stat_factors_kind(datum/E, spec /*: num|text|list(num|text = num)|alist(num = num) */) as num
	if(istext(spec))
		return (spec in E.vars) ? CV_VAR : CV_PROC
	return CV_CONST

/// The compiled form of one factors() entry.
PROC_SUMMARY(/proc/stat_factors_from) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_factors_from(datum/E, datum/entry/entry, datum/centry/C) as /datum/stat_contrib
	var/datum/stat_contrib/contrib = new
	contrib.priority = num_or_null(entry.args["priority"])
	contrib.key = entry.key
	contrib.origin = C.origin
	var/list/declared_reads = entry.args["reads"]
	contrib.reads = declared_reads
	var/list/factor_args = entry.args
	contrib.rel = factor_args["rel"]
	contrib.part = factor_args["part"]
	var/list/whens /*: list(/datum/entry) */ = null
	for(var/datum/entry/W as anything in C.whens)
		LAZYADD(whens, list(W))
	contrib.whens = whens
	stat_contrib_gates_read(E, contrib)
	contrib.table_spec = factor_args["table"]
	contrib.table_kind = stat_factors_kind(E, contrib.table_spec)
	var/scale = factor_args["scale"]
	contrib.scale_kind = stat_factors_kind(E, scale)
	contrib.scale_spec = (contrib.scale_kind == CV_CONST) ? num_or_null(scale) : text_or_null(scale)
	var/stacks = factor_args["stacks"]
	contrib.stacks_kind = stat_factors_kind(E, stacks)
	contrib.stacks_spec = (contrib.stacks_kind == CV_CONST) ? num_or_null(stacks) : text_or_null(stacks)
	// The generated reads of each holder proc are inputs of the entry; a hand-written reads = list(...) only adds to them.
	for(var/kind_spec in list(list(contrib.table_kind, contrib.table_spec), list(contrib.scale_kind, contrib.scale_spec), list(contrib.stacks_kind, contrib.stacks_spec)))
		if(kind_spec[1] == CV_PROC)
			contrib.reads = stat_reads_union(contrib.reads, stat_generated_reads(E, kind_spec[2]))
	return contrib

/// var name -> TRUE: some stat may read it (state_changed() asks before it calls the stat layer). Generated, over-inclusive (code/engine/change/plan.dm,
/// stat_input_names_build()); the stat builder no longer registers into it.
GLOBAL_LIST_INIT(stat_input_keys, stat_input_names_build()) //: list(text = num)

/// The reads E5's generator recorded for holder proc `proc_name` of E's type (or an ancestor), as input keys: "var", "rel.var", "a.b.var",
/// "sys:system.var". A read through an actor, held item or target is not an input of the holder and is left out.
/proc/stat_generated_reads(datum/E, proc_name as text, datum/act/A = null, datum/lookup_read_scope/scope = null) as /list /*returns: list(text)*/
	return lookup_reads_for(E, proc_name, A, scope) + stat_generated_table_reads(E.type, proc_name)

/// The keys the build's read table (code/_generated/reads.dm) lists for proc `proc_name` of type `path` or the nearest parent that has it:
/// what the type alone decides, without the lookup reads of an instance.
/proc/stat_generated_table_reads(path /*: path */, proc_name as text) as /list /*returns: list(text)*/
	var/list/keys /*: list(text) */ = list()
	var/list/table /*: list(text = list(num|list(num))) */ = GLOB.generated_reads_table
	if(!length(table))
		return keys
	var/row
	while(path)
		row = table["[path]::[proc_name]"]
		if(row)
			break
		var/datum/typed /*: path /datum */ = path
		path = initial(typed.parent_type)
	if(!row)
		return keys
	var/list/names /*: list(text) */ = GLOB.generated_read_names
	var/list/roots /*: list(text) */ = GLOB.generated_read_roots
	var/list/rows = row
	for(var/i in 2 to length(rows))
		var/list/read = rows[i]
		var/root = roots[read[1]]
		var/name = names[read[3]]
		if(read[2] == SREAD_KIND_SYSTEM)
			if(findtext(root, "system:") == 1)
				keys += list("sys:[copytext(root, 8)].[name]")
			continue
		if(!(read[2] in list(SREAD_KIND_VAR, SREAD_KIND_ACCESSOR)) || read[1] != SREAD_ROOT_HOLDER)
			continue
		var/key = ""
		if(length(read) > 3)
			for(var/h in 4 to length(read))
				key += "[names[read[h]]]."
		keys += list("[key][name]")
	return keys

/// Registers the inputs of a contribution (its value spec, its when() conditions, its reads) in the type's index: each input key points at the stat
/// (or contributes_to entry) to recompute when it changes.
PROC_SUMMARY(/proc/stat_index_inputs) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_index_inputs(datum/E, datum/stat_type_info/I, datum/stat_contrib/contrib, stat_id as num) as null
	var/list/keys = list()
	var/list/untracked = list()
	if(contrib.value_kind)
		stat_collect_condition_inputs(E, contrib.value_kind, contrib.value_spec, keys, untracked)
	for(var/datum/entry/W as anything in contrib.whens)
		stat_collect_tree_inputs(E, W.args["cond"], keys, untracked)
		for(var/read in W.args["reads"])
			keys += list(read)
	for(var/read in contrib.reads)
		keys += list(read)
	if(stat_id && length(untracked))
		stat_note_untracked(I, stat_id, untracked)
	stat_register_keys(E, I, keys, stat_id, contrib)

/// The inputs of a factors() entry: what its table, scale and stacks read, its when() conditions and its reads.
PROC_SUMMARY(/proc/stat_index_table_inputs) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_index_table_inputs(datum/E, datum/stat_type_info/I, datum/stat_contrib/contrib) as null
	var/list/keys = list()
	var/list/untracked = list()
	stat_collect_condition_inputs(E, contrib.table_kind, contrib.table_spec, keys, untracked)
	stat_collect_condition_inputs(E, contrib.scale_kind, contrib.scale_spec, keys, untracked)
	stat_collect_condition_inputs(E, contrib.stacks_kind, contrib.stacks_spec, keys, untracked)
	for(var/datum/entry/W as anything in contrib.whens)
		stat_collect_tree_inputs(E, W.args["cond"], keys, untracked)
		for(var/read in W.args["reads"])
			keys += list(read)
	for(var/read in contrib.reads)
		keys += list(read)
	if(length(untracked))
		declare_report("[contrib.origin]: [declare_rule(RULE_STAT)] [E.type]: factors() reads what nothing publishes ([jointext(untracked, ", ")]): make it a TRACKED var, or the table would not follow it")
	stat_register_keys(E, I, keys, null, contrib)

/// Registers each input key of a contribution in the type's index (the shared tail of stat_index_inputs and stat_index_table_inputs).
PROC_SUMMARY(/proc/stat_register_keys) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_register_keys(datum/E, datum/stat_type_info/I, list/keys /*: list(text) */, stat_id as num, datum/stat_contrib/contrib) as null
	for(var/key in keys)
		// A read through a list relation ("parts[].x") has no one target to follow: the stat cannot see it change.
		if(istext(key) && findtext(key, "\[]"))
			if(stat_id)
				stat_note_untracked(I, stat_id, list(key))
			continue
		// A hop starts at a var of the holder; one that does not (a generated read through a local the walk typed) cannot be indexed.
		if(istext(key) && findtext(key, ".") && findtext(key, "sys:") != 1 && !hop_segment_known(E, copytext(key, 1, findtext(key, "."))))
			if(stat_id)
				stat_note_untracked(I, stat_id, list(key))
			continue
		// A var that is itself a declared stat of this type is read as that stat (so ranks and settling follow it).
		if(istext(key) && !findtext(key, ".") && !findtext(key, ":"))
			var/datum/stat_def/named = stat_def_named(key)
			if(named && stat_declared_on(E.type, named) && !(named.id == stat_id))
				key = stat_ref_key(named.id)
		stat_register_input(E, I, key, stat_id, contrib)

/// Adds the inputs of one value spec to `keys`, and what of it nothing publishes to `untracked`.
/proc/stat_collect_condition_inputs(datum/E, kind as num, spec as num|text, list/keys /*: list(text) */, list/untracked) as null
	switch(kind)
		if(CV_VAR)
			keys += list(spec)
			stat_leaf_untracked(E, spec, untracked)
		if(CV_STAT)
			keys += list(stat_ref_key(spec))
		if(CV_CAPKEY)
			keys += list("capkey:[spec]")
		if(CV_PROC)
			stat_proc_untracked(E, spec, untracked)
		if(CV_TREE)
			stat_collect_tree_inputs(E, spec, keys, untracked)

/// The inputs of a condition tree or a leaf (a var name, a stat or key id, not/all_of/any_of of those, a PROC_REF: its generated reads).
PROC_SUMMARY(/proc/stat_collect_tree_inputs) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_collect_tree_inputs(datum/E, cond as num|text, list/keys /*: list(text) */, list/untracked) as null
	if(islist(cond))
		var/list/tree = cond
		if(tree[1] == "config")
			return // a config switch is fixed for the round
		for(var/i in 2 to length(tree))
			stat_collect_tree_inputs(E, tree[i], keys, untracked)
		return
	if(isnum(cond))
		if(stat_def_of(cond))
			keys += list(stat_ref_key(cond))
		else if(cond >= CAPKEY_ID_BASE)
			keys += list("capkey:[cond]")
		return
	if(!istext(cond))
		return
	if(cond in E.vars)
		keys += list(cond)
		stat_leaf_untracked(E, cond, untracked)
		return
	// A holder proc: what the build generated for it is what it reads.
	for(var/read in stat_generated_reads(E, cond))
		keys += list(read)
	stat_proc_untracked(E, cond, untracked)

/// `a` with every read of `b` it lacks (`a` itself when `b` is empty).
/proc/stat_reads_union(list/a, list/b /*: list(text) */) as /list /*returns: list(text)*/
	if(!length(b))
		return a
	. = a ? a.Copy() : list()
	for(var/read in b)
		if(!(read in .))
			. += list(read)

/// The row "<type>::<key>" of a generated table for E's type or the nearest ancestor that has one, or null.
/proc/stat_generated_row(list/table /*: list(text = list(text)) */, datum/E, key as num|text) as /list /*returns: list(num|text|list(num))*/
	if(!length(table))
		return null
	var/path = E.type
	while(path)
		var/row = table["[path]::[key]"]
		if(row)
			return row
		var/datum/typed /*: path /datum */ = path
		path = initial(typed.parent_type)
	return null

/// Adds to `untracked` what holder proc `proc_name` of E reads that nothing publishes (code/engine/_generated/deps.dm). A proc the build has no
/// reads for at all (no declaration it analyzes names it) counts as unknown.
/proc/stat_proc_untracked(datum/E, proc_name as num|text, list/untracked) as null
	if(!islist(untracked))
		return
	var/list/row = stat_generated_row(GLOB.generated_untracked_reads, E, proc_name)
	if(row)
		untracked += row
		return
	if(!stat_generated_row(GLOB.generated_reads_table, E, proc_name))
		untracked += "?no generated reads: [proc_name]"

/// Adds var `var_name` to `untracked` when a declaration of E's type (or an ancestor) names it as a stat input and nothing publishes it.
/proc/stat_leaf_untracked(datum/E, var_name as text, list/untracked) as null
	if(!islist(untracked) || !length(GLOB.generated_untracked_leaves))
		return
	var/path = E.type
	while(path)
		var/list/names /*: list(text) */ = GLOB.generated_untracked_leaves["[path]"]
		if(names && (var_name in names))
			untracked += var_name
			return
		var/datum/typed /*: path /datum */ = path
		path = initial(typed.parent_type)

/// Records that stat `stat_id` of the type reads `what`, which nothing publishes.
/proc/stat_note_untracked(datum/stat_type_info/I, stat_id as num, list/what /*: list(text) */) as null
	if(!I.untracked)
		I.untracked = list()
	var/list/known = I.untracked["[stat_id]"]
	if(!known)
		known = list()
		I.untracked["[stat_id]"] = known
	known |= what

/// A stat that reads an untracked stat on the same entity is untracked too: its cached value would follow a value nobody publishes.
/proc/stat_untracked_propagate(datum/stat_type_info/I) as null
	if(!length(I.untracked))
		return
	for(var/pass in 1 to length(I.defs) + 1)
		var/grew = FALSE
		for(var/read_key in I.stat_readers)
			if(!I.untracked[read_key])
				continue
			for(var/reader in I.stat_readers[read_key])
				if(!I.untracked["[reader]"])
					stat_note_untracked(I, reader, list("stat:[read_key]"))
					grew = TRUE
		if(!grew)
			break

/// TRUE when every input of stat `def` on E's type publishes, so a value computed from them stays right until one does.
/proc/stat_inputs_tracked(datum/stat_type_info/I, datum/stat_def/def) as num
	return !I || !I.untracked?[def.skey]

/// The input key of another stat read on the same entity.
/proc/stat_ref_key(stat_id as num|text) as text
	return "stat:[stat_id]"

/// One input key -> the dependent: a stat of this entity, a hop reader, or a system read.
/proc/stat_register_input(datum/E, datum/stat_type_info/I, key as text, stat_id as num, datum/stat_contrib/contrib) as null
	if(istext(key) && findtext(key, "sys:") == 1)
		var/datum/stat_hop/sys = new
		sys.system = copytext(key, 5)
		sys.stat_id = stat_id
		sys.skey = stat_id ? "[stat_id]" : null
		sys.ct = stat_id ? null : contrib // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
		sys.settle = SETTLE_MARKED
		var/list/sys_list /*: list(/datum/stat_hop) */ = I.hops["sys"]
		if(!sys_list)
			sys_list = list()
			I.hops["sys"] = sys_list
		sys_list += sys
		return
	if(istext(key) && findtext(key, "stat:") == 1)
		var/read_id = text2num(copytext(key, 6))
		var/list/readers = I.stat_readers["[read_id]"]
		if(!readers)
			readers = list()
			I.stat_readers["[read_id]"] = readers
		if(stat_id)
			readers |= list(stat_id)
		else
			var/datum/stat_dep/ct_dep = new
			ct_dep.ct = contrib // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
			var/list/ct_readers /*: list(/datum/stat_dep) */ = I.inputs[key]
			if(!ct_readers)
				ct_readers = list()
				I.inputs[key] = ct_readers
			ct_readers += ct_dep
		return
	if(istext(key) && findtext(key, "."))
		var/list/segments /*: list(text) */ = splittext(key, ".")
		var/datum/stat_hop/hop = new
		hop.remote_var = segments[length(segments)]
		segments.len--
		hop.path = segments
		hop.fast = (length(segments) == 1)
		hop.rel_var = segments[1]
		if(hop.fast)
			LAZYOR(I.hop_rels, hop.rel_var)
		hop.stat_id = stat_id
		hop.skey = stat_id ? "[stat_id]" : null
		hop.ct = stat_id ? null : contrib // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
		if(contrib && length(contrib.whens))
			rel_set(hop, nameof(/datum/stat_hop::gated), contrib)
		hop.settle = length(segments) == 1 ? stat_hop_settle(E, hop.rel_var, hop.remote_var) : SETTLE_MARKED
		// A factors() entry reading its receiver reads the entity that owns it: that entity's sources are few, so the table follows the write at once.
		if(contrib?.table_kind && length(segments) == 1)
			hop.settle = SETTLE_INLINE
		var/list/hop_list /*: list(/datum/stat_hop) */ = I.hops[hop.remote_var]
		if(!hop_list)
			hop_list = list()
			I.hops[hop.remote_var] = hop_list
		hop_list += hop
		var/list/index = GLOB.stat_hop_index[hop.remote_var]
		if(!index)
			index = list()
			GLOB.stat_hop_index[hop.remote_var] = index
		index += list(list(E.type, hop))
		if(GLOB.stat_hop_applicable)
			GLOB.stat_hop_applicable -= "[hop.remote_var]|[hop.rel_var]" // only this key's lists for this relation were built from the index as it was (a flush of all of them made every area's channel flip rebuild the lists of ~70 reader types)
		// The relation itself changing (the reader now names another entity) recomputes the reader too.
		stat_register_input(E, I, hop.rel_var, stat_id, contrib)
		return
	// A plain var of this entity (or a capkey): the stat (or ct entry) recomputes when it changes.
	var/datum/stat_dep/dep = new
	dep.stat_id = stat_id
	dep.ct = stat_id ? null : contrib // ALLOW(ownership): a flyweight the declaration engine builds once per type and never mutates
	var/list/deps /*: list(/datum/stat_dep) */ = I.inputs[key]
	if(!deps)
		deps = list()
		I.inputs[key] = deps
	deps += dep

/// Ranks: a stat reads the stats before it, so its rank is one above the highest rank among them (relaxation over the readers graph, which the
/// cycle check proves finite).
/proc/stat_build_ranks(datum/stat_type_info/I) as null
	I.ranks = list()
	for(var/datum/stat_def/def as anything in I.defs)
		I.ranks["[def.id]"] = 0
	for(var/pass in 1 to length(I.defs) + 1)
		var/changed_rank = FALSE
		for(var/read_key in I.stat_readers)
			var/read_rank = I.ranks[read_key] || 0
			for(var/reader in I.stat_readers[read_key])
				if((I.ranks["[reader]"] || 0) < read_rank + 1)
					I.ranks["[reader]"] = read_rank + 1
					changed_rank = TRUE
		if(!changed_rank)
			break

/// How a write reaches a reader through relation var `rel_var` of the reader's type (section 7: "the build derives which is which from the
/// relation declarations, and no author declares it"). A write travels from the target to the reader: it is single-valued when at most one
/// reader can name the target through that relation (a one-to-one link, or an owned value read by its one owner); a plain reference may be named
/// by many, so it is a collection edge, and marked. Two or more hops are always marked.
/proc/stat_hop_settle(datum/E, rel_var as text, remote_var as text) as num
	if(findtext(remote_var, "."))
		return SETTLE_MARKED
	var/datum/type_table/T = table_of(E)
	for(var/datum/centry/C as anything in T.items)
		var/datum/table_item = C.item
		if(!istype(table_item, /datum/entry))
			continue
		var/datum/entry/entry = table_item
		switch(entry.kind)
			if(ENTRY_OWNS_ONE)
				if(entry.args["var"] == rel_var)
					return SETTLE_INLINE
			if(ENTRY_REF_ONE)
				if(entry.args["var"] == rel_var)
					return SETTLE_MARKED
			if(ENTRY_REF_MANY, ENTRY_OWNS_MANY)
				if(entry.args["var"] == rel_var)
					return SETTLE_MARKED
			if(ENTRY_LINK)
				for(var/end in list("a", "b"))
					if(entry.args["[end]_var"] == rel_var && ispath(E.type, entry.args["[end]_type"]))
						var/other = end == "a" ? "b" : "a"
						return (entry.args["[end]_many"] || entry.args["[other]_many"]) ? SETTLE_MARKED : SETTLE_INLINE
	return SETTLE_MARKED

/// The build-time checks of a type's stat declarations: a contribution to a stat the type does not declare, a value outside the stat's schema, a
/// cycle among the stats it reads.
/proc/stat_check_contribs(datum/E, datum/stat_type_info/I, datum/type_table/T) as null
	for(var/stat_key in I.contribs)
		var/datum/stat_def/def = stat_def_of(text2num(stat_key))
		for(var/datum/stat_contrib/contrib as anything in I.contribs[stat_key])
			if(!def || !stat_declared_on(E.type, def))
				declare_report("[contrib.origin]: [declare_rule(RULE_STAT)] [E.type]: contributes() names stat [def ? def.name : contrib.stat_id], which the type does not declare -- add STAT([E.type], name, RULE, id = ...) or contribute to a stat it has")
				continue
			if(stat_rule_is_boolean(def.rule) && contrib.value_kind == CV_CONST && isnull(contrib.value_spec))
				declare_report("[contrib.origin]: [declare_rule(RULE_STAT)] [E.type]: a contribution to the boolean stat [def.name] needs a condition or a value")
			if(def.schema && contrib.value_kind == CV_CONST && !stat_rule_is_boolean(def.rule))
				var/list/checked = schema_check(def.schema, contrib.value_spec)
				if(checked[1] == SCHEMA_REJECT || checked[2])
					declare_report("[contrib.origin]: [declare_rule(RULE_STAT)] [E.type]: a contribution of [contrib.value_spec] to [def.name] does not satisfy its schema ([checked[2]])")
	var/list/parts_seen /*: list(text = num) */ = list()
	for(var/datum/stat_contrib/ct as anything in I.ct_entries)
		if(ct.table_kind)
			var/part_key = "[ct.rel]/[ct.part]"
			if(part_key in parts_seen)
				declare_report("[ct.origin]: [declare_rule(RULE_STAT)] [E.type]: two factors() entries to [ct.rel] share the part [ct.part ? ct.part : "(none)"]: give each its own part =")
			parts_seen[part_key] = TRUE
			continue
		var/datum/stat_def/ct_def = stat_def_of(ct.stat_id)
		if(!ct_def)
			declare_report("[ct.origin]: [declare_rule(RULE_STAT)] [E.type]: contributes_to() names stat [ct.stat_id], which is not declared")
	stat_check_cycles(E, I)

/// A cycle among the stats one entity's type reads is a build error naming the loop.
/proc/stat_check_cycles(datum/E, datum/stat_type_info/I) as null
	var/list/state = list() // "[id]" -> 1 visiting, 2 done
	for(var/stat_key in I.stat_readers)
		stat_cycle_visit(E, I, stat_key, state, list())

/proc/stat_cycle_visit(datum/E, datum/stat_type_info/I, stat_key as text, list/state, list/chain) as null
	if(state[stat_key] == 2)
		return
	if(state[stat_key] == 1)
		var/list/names /*: list(null|text) */ = list()
		for(var/k in chain)
			names += stat_label(text2num(k))
		names += stat_label(text2num(stat_key))
		declare_report("[RULE_STAT_CYCLE] [E.type]: a cycle among stats: [jointext(names, " -> ")]")
		return
	state[stat_key] = 1
	var/list/next_chain = chain + list(stat_key)
	for(var/reader in I.stat_readers[stat_key])
		stat_cycle_visit(E, I, "[reader]", state, next_chain)
	state[stat_key] = 2


/// The types that declare a FORMULA stat (STAT(type, x, FORMULA)), read from the generated /datum/stat_decl rows so it works while the
/// globals initialize too (type tables are statics and may be built then).
PROC_SUMMARY(/proc/stat_formula_types) // vars[] / call() dispatcher: the walk cannot enter it; what it reaches is declared by the handlers it dispatches
/proc/stat_formula_types() as /list /*returns: list(path)*/
	var/static/list/types // ALLOW(sys_static_getter): read while the globals initialize (type tables build then), so it cannot be a GLOBAL_LIST_INIT
	if(!types)
		types = list()
		for(var/decl_type /*: path /datum/stat_decl */ in subtypesof(/datum/stat_decl))
			var/datum/stat_decl/D = new decl_type
			var/list/row = D.spec()
			if(length(row) < 2)
				continue
			var/list/made = row[2]
			if(length(made) >= 2 && made[2] == STAT_RULE_FORMULA)
				types |= row[1]
	return types

/// TRUE when `type` inherits a FORMULA stat that `table_type` (the type whose table it would share) does not: it needs a table of its own,
/// or the shared table's hooks never compute that formula at init.
/proc/stat_type_needs_own_table(type /*: path */, table_type /*: path */) as num
	for(var/declared in stat_formula_types())
		if(ispath(type, declared) && !ispath(table_type, declared))
			return TRUE
	return FALSE

/// TRUE when instances of the table's type compute stats at init: it has a contributes()/contributes_to() entry or declares a FORMULA stat.
/proc/stat_table_needs_init(datum/type_table/T) as num
	if(T.owner_type)
		for(var/declared in stat_formula_types())
			if(ispath(T.owner_type, declared))
				return TRUE
	if(!islist(GLOB?.stat_defs))
		return FALSE
	for(var/datum/centry/C as anything in T.items)
		var/datum/entry/entry = C.item
		if(istype(entry) && (entry.kind == "contributes" || entry.kind == "contributes_to" || entry.kind == "factors"))
			return TRUE
	if(!GLOB.stat_defs_built)
		stat_defs_build()
	for(var/id in GLOB.stat_defs)
		var/datum/stat_def/def = GLOB.stat_defs[id]
		if(def.rule == STAT_RULE_FORMULA && T.owner_type && stat_declared_on(T.owner_type, def))
			return TRUE
	return FALSE
