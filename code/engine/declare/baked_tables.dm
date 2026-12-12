// Baked declaration tables: the per-type tables of code/engine/declare/table.dm, built once by the one builder and written as data, then
// read back as objects without running the builder again.
//
// The builder (table_build_chain(), table_compile() and everything they call) is the only thing that decides what a table holds. The bake
// runs it for every type and writes what it made; the reader makes the same objects from that data. Nothing here re-derives a table: a
// difference between a baked table and a built one is a fault of the format, and declare_bake_round_trip (code/tests/unit_tests/) proves
// there is none by writing the read-back tables again and comparing the two texts.
//
// Format (JSON): {"version": N, "types": {"<type>": record index}, "blocks": {"<block type>": record index}, "records": [record, ...],
// "caps": {sig: index}, "problems": [text, ...]}. A record is ["<datum type>", var name, value, var name, value, ...] with the vars that differ
// from the type's initial values (tmp vars and the table memos are left out: they refill). A value is a number, a text, null, or a tagged list:
// ["o", i] the object of record i (shared objects stay shared), ["p", "/type"] a type path, ["f", "/proc/x"] a proc path, ["n", "text"] a
// number kept at full precision ("inf" and "-inf" for the infinities, which text2num() does not read), ["x", i, v...] a table's items: the items of table record i followed by these, ["l", v...] a list, ["m", k, v, k, v...] a list with associated values, ["a", k, v, ...] an alist. Lists are
// values: two vars that held one list hold equal copies after a read.

/// The format's version: a reader refuses any other.
#define DECLARE_BAKE_VERSION 1
/// The world param naming the bake a world reads its tables from. The build passes it to every world it starts (tools/build/build.ts,
/// ensureDeclareBake()); a world without it cannot read a table and fails at its first one.
#define DECLARE_TABLES_PARAM "declare-tables"
/// The world param of the bake world: build every table, write the bake to this path, and shut down in world/New().
#define DECLARE_BAKE_PARAM "declare-bake"
// A writer is a list: the record index of each datum reached, the records, the datums reached but not yet written (a queue, so a deep graph
// never recurses), what could not be written, and the read bake the tables come from (or null).
#define BAKE_W_INDEX 1
#define BAKE_W_RECORDS 2
#define BAKE_W_PENDING 3
#define BAKE_W_PROBLEMS 4
/// The read bake the writer takes its tables from (the round trip), or null when they are built.
#define BAKE_W_FROM 5

/// The table vars that are memos filled on first use (a pure function of the table), or the builder's own working state: never baked, so a
/// read table fills the memos again. `keyed` is read only by table_add_item() while a subtype's table is compiled on this one, which only the
/// bake world does (it was 23 of the bake's 57 MB).
/proc/declare_bake_memo_var(name) as num
	switch(name)
		if("keyed") // table.dm: the builder's replacement index
			return TRUE
		if("entries_by_kind", "entries_items", "entries_items_len", "static_built") // table.dm
			return TRUE
		if("own_entries", "owns_scan", "hook_flags_cached") // relations.dm
			return TRUE
		if("op_index", "op_def_indexes") // parts/plan.dm
			return TRUE
		if("look_layers_known") // present/look.dm
			return TRUE
	return FALSE

/// The table every instance of `type` gets, built by the builder: the chain of its CAPABILITIES blocks without an instance (table_of_type()),
/// or, for a type with no block above it, the table table_build() gives an instance of it (an empty chain). A block that reads its instance
/// (an entry made by a proc of the type, called on src: the floors' floor_construction()) is built from a throwaway instance, as a world builds
/// it from its first one; only the bake world does that, and the instance goes with the world.
/proc/declare_bake_build_table(type) as /datum/type_table
	var/list/old_capture = GLOB.declare_report_capture
	var/list/reports = list()
	GLOB.declare_report_capture = reports
	var/datum/type_table/T = table_of_type(type)
	GLOB.declare_report_capture = old_capture
	if(T)
		for(var/message in reports)
			declare_report(message) // the build's own reports stand
		return T
	for(var/at = type; at; at = type_parent_of(at))
		if(declared_entries_procs()[at])
			if(!declare_tables_baking())
				return null
			var/datum/instance = declare_bake_instance(type)
			return instance ? table_of(instance) : null
	return table_build_chain(type, list(new /datum/entry/skip_built))

/// A throwaway instance of `type`, for declare_bake_build_table() in the bake world only (the world is discarded after the bake), or null when
/// the type cannot be made.
/proc/declare_bake_instance(type) as /datum
	try
		if(ispath(type, /turf))
			return new type(locate(1, 1, 1))
		if(ispath(type, /atom))
			return new type(null)
		return new type()
	catch(var/exception/E)
		log_world("declaration bake: [type] could not be made for its table: [E] at [E.file]:[E.line]")
	return null

/proc/declare_bake_record_index(list/W, datum/D) as num
	var/list/index = W[BAKE_W_INDEX]
	var/i = index[D]
	if(i)
		return i
	var/list/records = W[BAKE_W_RECORDS]
	records.len++
	i = length(records)
	index[D] = i
	var/list/pending = W[BAKE_W_PENDING]
	pending += D
	return i

/proc/declare_bake_drain(list/W)
	var/list/index = W[BAKE_W_INDEX]
	var/list/records = W[BAKE_W_RECORDS]
	var/list/pending = W[BAKE_W_PENDING]
	while(length(pending))
		var/datum/D = pending[length(pending)]
		pending.len--
		records[index[D]] = declare_bake_record(W, D)

/proc/declare_bake_record(list/W, datum/D) as /list
	var/list/R = list("[D.type]")
	var/is_table = istype(D, /datum/type_table)
	for(var/name in D.vars)
		if(name == "vars" || name == "tag" || name == "type" || name == "parent_type" || !D.saved_var_by_name(name))
			continue
		if(is_table && declare_bake_memo_var(name))
			continue
		var/v = D.get_var_by_name(name)
		if(!islist(v) && !istype(v, /alist) && v == D.initial_var_by_name(name))
			continue
		R += name
		if(is_table && name == "items")
			R += list(declare_bake_items(W, D, v))
		else
			R += list(declare_bake_encode(W, v, "[D.type].[name]"))
	return R

/// The table `T` was compiled on (table_build_chain(): the cached table of the block before T's, or of T's block for a stat table), or null.
/proc/declare_bake_parent_table(list/W, datum/type_table/T) as /datum/type_table
	if(!T.parent_owner_type)
		return null
	var/list/from = W[BAKE_W_FROM]
	if(from)
		var/list/blocks = from["blocks"]
		var/i = blocks["[T.parent_owner_type]"]
		return i ? declare_bake_object(from, i) : null
	return type_blocks_cache()[T.parent_owner_type]

/// A table's items. A table starts as a copy of its parent's items and most only append to it, so when the parent's items are a prefix of
/// T's they are written as ["x", parent table, appended items...] instead of every item again.
/proc/declare_bake_items(list/W, datum/type_table/T, list/items)
	var/datum/type_table/P = declare_bake_parent_table(W, T)
	var/list/base = P?.items
	if(!P || P == T || length(base) > length(items))
		return declare_bake_encode(W, items, "[T.type].items")
	for(var/i in 1 to length(base))
		if(items[i] != base[i])
			return declare_bake_encode(W, items, "[T.type].items")
	var/list/out = list("x", declare_bake_record_index(W, P))
	for(var/i in length(base) + 1 to length(items))
		out += list(declare_bake_encode(W, items[i], "[T.type].items"))
	return out

/proc/declare_bake_encode(list/W, v, where)
	if(isnull(v) || istext(v))
		return v
	if(isnum(v))
		if(v == round(v) && abs(v) < 1000000)
			return v
		if(v != v)
			var/list/problems = W[BAKE_W_PROBLEMS]
			problems += "[where]: NaN has no text that reads back"
			return null
		if(v == INFINITY || v == -INFINITY)
			return list("n", v > 0 ? "inf" : "-inf") // text2num() reads neither
		return list("n", num2text(v, 17))
	if(istype(v, /alist))
		var/alist/table = v
		var/list/out = list("a")
		for(var/k in table)
			out += list(declare_bake_encode(W, k, where))
			out += list(declare_bake_encode(W, table[k], where))
		return out
	if(islist(v))
		var/list/L = v
		var/assoc = FALSE
		for(var/k in L)
			if(!isnum(k) && !isnull(k) && !isnull(L[k]))
				assoc = TRUE
				break
		var/list/out = list(assoc ? "m" : "l")
		for(var/i in 1 to length(L))
			var/k = L[i]
			out += list(declare_bake_encode(W, k, where))
			if(assoc)
				out += list((isnum(k) || isnull(k)) ? null : declare_bake_encode(W, L[k], where))
		return out
	var/list/problems = W[BAKE_W_PROBLEMS]
	if(isatom(v))
		problems += "[where]: an atom ([v]) is not declaration data"
		return null
	if(isdatum(v))
		return list("o", declare_bake_record_index(W, v))
	var/text = "[v]"
	if(findtext(text, "/proc/") || findtext(text, "/verb/"))
		return list("f", text)
	if(ispath(v))
		return list("p", text)
	problems += "[where]: a value that is not data ([text])"
	return null

/// The bake of `types` as data (json_encode() makes the text): each type's table, every object it reaches, and the interning keys of the reached
/// entries, parts and capabilities. The tables are built here by the builder, or, given a read bake `from`, taken from it (the round trip test
/// writes a read bake again and compares).
/proc/declare_bake_data(list/types, list/from = null) as /list
	var/list/W = list(list(), list(), list(), list(), from)
	var/list/type_index = list()
	for(var/type in types)
		var/datum/type_table/T = from ? declare_bake_table(from, type) : declare_bake_build_table(type)
		if(!T)
			if(!from)
				var/list/problems = W[BAKE_W_PROBLEMS]
				problems += "[type]: no table without an instance"
			continue
		type_index["[type]"] = declare_bake_record_index(W, T)
		declare_bake_drain(W)
	var/list/index = W[BAKE_W_INDEX]
	var/list/cap_sigs = list()
	if(from)
		var/list/from_caps = from["caps"]
		var/list/from_made = from["made"]
		for(var/sig in from_caps)
			var/i = index[from_made[from_caps[sig]]]
			if(i)
				cap_sigs[sig] = i
	else
		for(var/sig in GLOB.caps_interned)
			var/i = index[GLOB.caps_interned[sig]]
			if(i)
				cap_sigs[sig] = i
	var/list/blocks = list()
	if(from)
		var/list/from_blocks = from["blocks"]
		var/list/from_made = from["made"]
		for(var/block_type in from_blocks)
			var/i = index[from_made[from_blocks[block_type]]]
			if(i)
				blocks[block_type] = i
	else
		for(var/block_type in type_blocks_cache())
			var/i = index[type_blocks_cache()[block_type]]
			if(i)
				blocks["[block_type]"] = i
	return list(
		"version" = DECLARE_BAKE_VERSION,
		"types" = type_index,
		"blocks" = blocks,
		"records" = W[BAKE_W_RECORDS],
		"caps" = cap_sigs,
		"problems" = W[BAKE_W_PROBLEMS],
	)

/// Every type an instance can be made of: the types table_of() is asked for.
/proc/declare_bake_types() as /list
	return typesof(/datum) | typesof(/atom)

/// A read bake: the decoded text plus "made" (record index -> the object made from it). Objects are made on first use: a table when its
/// type is first asked for, with the objects it reaches.
/proc/declare_bake_read(text) as /list
	var/list/data = json_decode(text)
	if(data?["version"] != DECLARE_BAKE_VERSION)
		CRASH("declaration bake: version [data?["version"]] is not [DECLARE_BAKE_VERSION]")
	var/list/records = data["records"]
	data["made"] = new /list(length(records))
	data["refused"] = list()
	return data

/// The baked table of `type`, or null for a type the bake does not have.
/proc/declare_bake_table(list/B, type) as /datum/type_table
	var/list/types = B["types"]
	var/i = types["[type]"]
	return i ? declare_bake_object(B, i) : null

/proc/declare_bake_object(list/B, i) as /datum
	var/list/made = B["made"]
	var/datum/D = made[i]
	if(D)
		return D
	var/list/records = B["records"]
	var/list/R = records[i]
	var/object_type = text2type(R[1])
	if(!object_type)
		CRASH("declaration bake: record [i] names [R[1]], which is not a type of this build")
	D = new object_type
	made[i] = D // before its vars: a record may reach itself
	for(var/j = 2; j < length(R); j += 2)
		var/name = R[j]
		if(!D.set_var_by_name(name, declare_bake_value(B, R[j + 1])))
			// The builder wrote a value the var's declared kind does not admit: the declaration is wrong. Every refusal is kept, so
			// one read names them all (declare_bake_round_trip fails on any; table_read() on the first table that had one).
			var/list/refused = B["refused"]
			refused += "[object_type].[name]"
	if(B["world"] && istype(D, /datum/type_table))
		// What compiling the table did beyond the table: a paired relation registers its ends (table_apply(), link_register(), which
		// keeps the first registration of a signature).
		var/datum/type_table/T = D
		for(var/datum/centry/C as anything in T.items)
			var/datum/entry/E = C.item
			if(istype(E) && E.kind == ENTRY_LINK)
				link_register(E)
	return D

/proc/declare_bake_value(list/B, v)
	if(!islist(v))
		return v
	var/list/V = v
	switch(V[1])
		if("o")
			return declare_bake_object(B, V[2])
		if("p")
			// /list and /alist are built-in types outside the type tree, so text2type() does not name them.
			var/path = V[2] == "/list" ? /list : (V[2] == "/alist" ? /alist : text2type(V[2]))
			if(!path)
				CRASH("declaration bake: [V[2]] is not a type of this build")
			return path
		if("f")
			var/proc_path = declared_proc_path(V[2])
			if(!proc_path)
				CRASH("declaration bake: [V[2]] is not a proc a declaration may name")
			return proc_path
		if("x")
			var/datum/type_table/P = declare_bake_object(B, V[2])
			var/list/L = P.items.Copy()
			for(var/j in 3 to length(V))
				L += list(declare_bake_value(B, V[j]))
			return L
		if("n")
			switch(V[2])
				if("inf")
					return INFINITY
				if("-inf")
					return -INFINITY
			return text2num(V[2])
		if("l")
			var/list/L = new /list(length(V) - 1)
			for(var/j in 2 to length(V))
				L[j - 1] = declare_bake_value(B, V[j])
			return L
		if("m")
			var/list/L = list()
			for(var/j = 2; j < length(V); j += 2)
				var/k = declare_bake_value(B, V[j])
				L.len++
				L[length(L)] = k
				var/assoc = V[j + 1]
				if(!isnull(assoc))
					L[k] = declare_bake_value(B, assoc)
			return L
		if("a")
			var/alist/A = alist()
			for(var/j = 2; j < length(V); j += 2)
				A[declare_bake_value(B, V[j])] = declare_bake_value(B, V[j + 1])
			return A
	CRASH("declaration bake: unknown value tag [V[1]]")

/// The bake this world reads its tables from (DECLARE_TABLES_PARAM), read on first use. Null in the bake world.
GLOBAL_REAL_VAR(list/declare_tables_read)
/// 1 in the bake world (DECLARE_BAKE_PARAM), 2 in every other world, 0 before the first ask.
GLOBAL_REAL_VAR(declare_tables_mode)

/// TRUE in the bake world, the one world that builds tables.
/proc/declare_tables_baking() as num
	if(!declare_tables_mode)
		declare_tables_mode = isnull(world.params?[DECLARE_BAKE_PARAM]) ? 2 : 1
	return declare_tables_mode == 1

/// The world's read bake. A world started without one (DECLARE_TABLES_PARAM) has no tables: that is a build fault, reported here.
/proc/declare_tables() as /list
	if(declare_tables_read)
		return declare_tables_read
	var/path = world.params?[DECLARE_TABLES_PARAM]
	if(!path || !fexists(path))
		CRASH("declaration bake: this world was started without its bake (world param [DECLARE_TABLES_PARAM] = [path || "none"]); the build writes one per image (tools/build/build.ts, ensureDeclareBake())")
	declare_tables_read = declare_bake_read(file2text(path))
	declare_tables_read["world"] = TRUE
	log_world("declaration bake: [path], [length(declare_tables_read["types"])] types, [length(declare_tables_read["records"])] records")
	return declare_tables_read

/// The table of `type` from the world's bake, kept in the type caches as a built one was.
/proc/table_read(type) as /datum/type_table
	var/list/B = declare_tables()
	var/datum/type_table/T = declare_bake_table(B, type)
	if(!T)
		CRASH("declaration bake: no table for [type]")
	var/list/refused = B["refused"]
	if(length(refused))
		CRASH("declaration bake: [type]'s table holds values their vars refuse: [jointext(refused, ", ")]")
	type_table_cache()[type] = T
	var/list/blocks = B["blocks"]
	var/block = blocks["[type]"]
	if(block)
		type_blocks_cache()[type] = declare_bake_object(B, block)
	return T

/// The baked object interned under `sig` in `store` ("entries", "parts", "caps"), or null; always null in the bake world. entry_make(),
/// part_make() and cap_intern() ask it before they make a new one, so an entry made at run time is the very object a baked table holds.
/proc/declare_tables_interned(sig, store)
	if(declare_tables_baking())
		return null
	var/list/B = declare_tables()
	if(!B)
		return null
	var/list/by_sig = B[store] || declare_bake_sig_index(B, store)
	var/i = by_sig[sig]
	return i ? declare_bake_object(B, i) : null

/// sig -> record index of the bake's entries (records of /datum/entry itself, made by entry_make()) or parts (/datum/entry/part/..., made by
/// part_make()), read from the records' own sig vars on first use rather than written twice.
/proc/declare_bake_sig_index(list/B, store) as /list
	var/list/by_sig = list()
	var/list/records = B["records"]
	for(var/i in 1 to length(records))
		var/list/R = records[i]
		var/kind = R[1]
		if(store == "entries" ? kind != "/datum/entry" : findtext(kind, "/datum/entry/part/") != 1)
			continue
		for(var/j = 2; j < length(R); j += 2)
			if(R[j] == "sig")
				by_sig[R[j + 1]] = i
				break
	B[store] = by_sig
	return by_sig

/// The bake world's whole run (world/New() with DECLARE_BAKE_PARAM): build every type's table, write them with every declaration error made
/// in this world as the bake's problems (the build refuses a bake with any), and shut down.
/proc/declare_bake_world()
	var/path = world.params[DECLARE_BAKE_PARAM]
	// The block types' tables first, timed alone: what building costs, beside declare_bake_round_trip's read of the same tables.
	rustg_time_reset("declare_bake")
	var/built = 0
	for(var/type in declared_block_types())
		if(declare_bake_build_table(type))
			built++
	log_world("declaration bake: built the [built] block types' tables in [rustg_time_milliseconds("declare_bake")] ms")
	rustg_time_reset("declare_bake")
	var/list/data = declare_bake_data(declare_bake_types())
	log_world("declaration bake: built the rest and collected [length(data["records"])] records in [rustg_time_milliseconds("declare_bake")] ms")
	rustg_time_reset("declare_bake")
	var/list/problems = data["problems"]
	for(var/message in declare_reports_made)
		problems += "declaration error: [message]"
	var/text = json_encode(data)
	rustg_file_write(text, path)
	log_world("declaration bake: wrote [length(data["types"])] tables, [length(data["records"])] records, [length(text)] characters, [length(problems)] problems to [path] in [rustg_time_milliseconds("declare_bake")] ms")
	spent(world)

#undef BAKE_W_INDEX
#undef BAKE_W_RECORDS
#undef BAKE_W_PENDING
#undef BAKE_W_PROBLEMS
#undef BAKE_W_FROM
#undef DECLARE_BAKE_VERSION
#undef DECLARE_TABLES_PARAM
#undef DECLARE_BAKE_PARAM
