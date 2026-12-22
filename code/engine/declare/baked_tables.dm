// Baked declaration tables: the per-type tables of code/engine/declare/table.dm, built once by the one builder and written as data, then
// read back as objects without running the builder again.
//
// The builder (table_build_chain(), table_compile() and everything they call) is the only thing that decides what a table holds. The bake
// runs it for every type and writes what it made; the reader makes the same objects from that data. Nothing here re-derives a table: a
// difference between a baked table and a built one is a fault of the format, and declare_bake_round_trip (code/tests/unit_tests/) proves
// there is none by writing the read-back tables again and comparing the two texts.
//
// Format: a directory of three files, so a world decodes only what it reaches. index.json is {"version": N, "types": {"<type>": record
// index}, "blocks": {"<block type>": record index}, "records": count, "chunk": records per chunk, "problems": [text, ...]}; line k of
// records.jsonl is the JSON list of records k*chunk-chunk+1 .. k*chunk, decoded when one of them is first asked for; line b of sigs.jsonl is
// {"entries": {sig: index}, "parts": {...}, "caps": {...}} for the signatures in hash bucket b (declare_bake_sig_bucket()), decoded on the
// first lookup there (json_encode() writes no raw line break, so a line is one JSON text). A record is ["<datum type>", var name, value, var name, value, ...] with the vars that differ
// from the type's initial values (tmp vars and the table memos are left out: they refill). A value is a number, a text, null, or a tagged list:
// ["o", i] the object of record i (shared objects stay shared), ["p", "/type"] a type path, ["f", "/proc/x"] a proc path, ["n", "text"] a
// number kept at full precision ("inf" and "-inf" for the infinities, which text2num() does not read), ["x", i, v...] a table's items: the items of table record i followed by these, ["l", v...] a list, ["m", k, v, k, v...] a list with associated values, ["a", k, v, ...] an alist. Lists are
// values: two vars that held one list hold equal copies after a read.

/// The format's version: a reader refuses any other.
#define DECLARE_BAKE_VERSION 2
/// Records per line of records.jsonl: small, because what a boot reaches is spread over the records (a boot made 15k of 67k objects
/// but touched 122 of 132 chunks of 512).
#define DECLARE_BAKE_CHUNK 64
/// The number of lines of sigs.jsonl.
#define DECLARE_BAKE_SIG_BUCKETS 64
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
/// type -> (var name -> initial value) of the vars a record of that type may write, in vars order: worked out once per type.
#define BAKE_W_VARS 6

/// The table vars that are memos filled on first use (a pure function of the table), or the builder's own working state: never baked, so a
/// read table fills the memos again. `keyed` is read only by table_add_item() while a subtype's table is compiled on this one, which only the
/// bake world does (it was 23 of the bake's 57 MB). The op index is not baked either: baked (2026-12-11) it took the bake from 67k records and
/// 28 MB to 163k and 98 MB, its collection from 10 s to 36 s and a read of every table from 3 s to 16 s, while a world builds the index of
/// only the tables it uses, sharing the parent's plans (op_index_of_table()).
/proc/declare_bake_memo_var(datum/D, name as text) as num
	if(!istype(D, /datum/type_table))
		return FALSE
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
/// (for example, by calling an instance proc on src) is built from a throwaway instance, as a world builds
/// it from its first one; only the bake world does that, and the instance goes with the world.
/proc/declare_bake_build_table(type /*: path */, with_instance = TRUE as num) as /datum/type_table
	var/list/old_capture /*: list(text) */ = GLOB.declare_report_capture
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
			if(!with_instance || !declare_tables_baking())
				return null
			var/datum/instance = declare_bake_instance(type)
			return instance ? table_of(instance) : null
	return table_build_chain(type, list(new /datum/entry/skip_built))

/// A throwaway instance of `type`, for declare_bake_build_table() in the bake world only (the world is discarded after the bake), or null when
/// the type cannot be made.
/proc/declare_bake_instance(type /*: path /datum */) as /datum
	try
		if(ispath(type, /turf))
			return new type(locate(1, 1, 1))
		if(ispath(type, /atom))
			return new type(null)
		return new type()
	catch(var/exception/E)
		log_world("declaration bake: [type] could not be made for its table: [E] at [E.file]:[E.line]")
	return null

/proc/declare_bake_record_index(list/W /*: tuple(list(/datum = num), list(json), list(/datum), list(text), list(text = json|list(/datum|path))|null, list(path = list(text = json|path|/file|/datum|/proc))) */, datum/D) as num
	var/list/index = W[BAKE_W_INDEX]
	var/i = index[D]
	if(i)
		return i
	var/list/records = W[BAKE_W_RECORDS]
	records.len++
	i = length(records)
	index[D] = i
	var/list/pending /*: list(/datum) */ = W[BAKE_W_PENDING]
	pending += D
	return i

/proc/declare_bake_drain(list/W /*: tuple(list(/datum = num), list(json), list(/datum), list(text), list(text = json|list(/datum|path))|null, list(path = list(text = json|path|/file|/datum|/proc))) */) as null
	var/list/index /*: list(/datum = num) */ = W[BAKE_W_INDEX]
	var/list/records = W[BAKE_W_RECORDS]
	var/list/pending /*: list(/datum) */ = W[BAKE_W_PENDING]
	while(length(pending))
		var/datum/D = pending[length(pending)]
		pending.len--
		records[index[D]] = declare_bake_record(W, D)

/proc/declare_bake_record(list/W /*: tuple(list(/datum = num), list(json), list(/datum), list(text), list(text = json|list(/datum|path))|null, list(path = list(text = json|path|/file|/datum|/proc))) */, datum/D) as /list /*returns: list(json)*/
	var/list/R = list("[D.type]")
	var/is_table = istype(D, /datum/type_table)
	var/list/by_type = W[BAKE_W_VARS]
	var/list/candidates = by_type[D.type]
	if(!candidates)
		candidates = list()
		for(var/name in D.vars)
			if(name == "vars" || name == "tag" || name == "type" || name == "parent_type" || !D.saved_var_by_name(name))
				continue
			if(declare_bake_memo_var(D, name))
				continue
			candidates[name] = D.initial_var_by_name(name)
		by_type[D.type] = candidates
	for(var/name in candidates)
		var/v = D.get_var_by_name(name)
		if(!islist(v) && !istype(v, /alist) && v == candidates[name])
			continue
		R += name
		if(is_table && name == "items")
			R += list(declare_bake_items(W, D, v))
		else
			R += list(declare_bake_encode(W, v, "[D.type].[name]"))
	return R

/// The table `T` was compiled on (table_build_chain(): the cached table of the block before T's, or of T's block for a stat table), or null.
/proc/declare_bake_parent_table(list/W /*: tuple(list(/datum = num), list(json), list(/datum), list(text), list(text = json|list(/datum|path))|null, list(path = list(text = json|path|/file|/datum|/proc))) */, datum/type_table/T) as /datum/type_table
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
/proc/declare_bake_items(list/W /*: tuple(list(/datum = num), list(json), list(/datum), list(text), list(text = json|list(/datum|path))|null, list(path = list(text = json|path|/file|/datum|/proc))) */, datum/type_table/T, list/items) /*returns: json*/
	var/datum/type_table/P = declare_bake_parent_table(W, T)
	var/list/base /*: list(/datum/centry) */ = P?.items
	if(!P || P == T || length(base) > length(items))
		return declare_bake_encode(W, items, "[T.type].items")
	for(var/i in 1 to length(base))
		if(items[i] != base[i])
			return declare_bake_encode(W, items, "[T.type].items")
	var/list/out = list("x", declare_bake_record_index(W, P))
	for(var/i in length(base) + 1 to length(items))
		out += list(declare_bake_encode(W, items[i], "[T.type].items"))
	return out

/proc/declare_bake_encode(list/W /*: tuple(list(/datum = num), list(json), list(/datum), list(text), list(text = json|list(/datum|path))|null, list(path = list(text = json|path|/file|/datum|/proc))) */, v /*: json|/datum|path|/proc|/file */, where as text) /*returns: json*/
	if(isnull(v) || istext(v))
		return v
	if(isnum(v))
		if(v == round(v) && abs(v) < 1000000)
			return v
		if(v != v)
			var/list/problems /*: list(text) */ = W[BAKE_W_PROBLEMS]
			problems += "[where]: NaN has no text that reads back"
			return null
		if(v == INFINITY || v == -INFINITY)
			return list("n", v > 0 ? "inf" : "-inf") // text2num() reads neither
		return list("n", num2text(v, 17))
	// A schema may itself name /list. Preserve the path before the host's
	// list checks can treat that primitive as an iterable instance.
	if(v == /list)
		return list("p", "/list")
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
	var/list/problems /*: list(text) */ = W[BAKE_W_PROBLEMS]
	if(isatom(v))
		problems += "[where]: an atom ([v]) is not declaration data"
		return null
	if(isdatum(v))
		return list("o", declare_bake_record_index(W, v))
	var/text = "[v]"
	if(findtext(text, "/proc/") || findtext(text, "/verb/"))
		if(isnull(callable_paths(v)))
			problems += "[where]: [text] is a proc the code never writes as a value (callable_paths()), so a reader could not resolve it"
			return null
		return list("f", text)
	if(ispath(v))
		return list("p", text)
	problems += "[where]: a value that is not data ([text])"
	return null

/// The bake of `types` as data (json_encode() makes the text): each type's table, every object it reaches, and the interning keys of the reached
/// entries, parts and capabilities. The tables are built here by the builder, or, given a read bake `from`, taken from it (the round trip test
/// writes a read bake again and compares).
/proc/declare_bake_data(list/types /*: list(path) */, list/from = null) as /list /*returns: list(text = json)*/
	var/list/W = list(list(), list(), list(), list(), from, list())
	var/list/type_index /*: list(text = null|num) */ = list()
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
	var/list/sigs = new /list(DECLARE_BAKE_SIG_BUCKETS)
	for(var/b in 1 to DECLARE_BAKE_SIG_BUCKETS)
		sigs[b] = list("entries" = list(), "parts" = list(), "caps" = list())
	// entry_make() and part_make() intern by sig: every reached entry and part, in record order (the last of a sig wins, as in the store).
	var/list/records = W[BAKE_W_RECORDS]
	var/list/by_record = new /list(length(records))
	for(var/datum/D as anything in index)
		by_record[index[D]] = D
	for(var/i in 1 to length(by_record))
		var/datum/entry/E = by_record[i]
		if(!istype(E) || !E.sig)
			continue
		var/store = istype(E, /datum/entry/part) ? "parts" : (E.type == /datum/entry ? "entries" : null)
		if(store)
			var/list/bucket = sigs[declare_bake_sig_bucket(E.sig)]
			var/list/by_sig = bucket[store]
			by_sig[E.sig] = i
	// cap_intern() interns by datum_signature(): the reached capabilities, in the order the store (or the read bake) holds them.
	var/list/cap_store = from ? declare_bake_all_sigs(from, "caps") : GLOB.caps_interned
	var/list/cap_made = from?["made"]
	for(var/sig in cap_store)
		var/datum/cap = from ? cap_made[cap_store[sig]] : cap_store[sig]
		var/i = index[cap]
		if(i)
			var/list/bucket = sigs[declare_bake_sig_bucket(sig)]
			var/list/by_sig = bucket["caps"]
			by_sig[sig] = i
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
		"sigs" = sigs,
		"problems" = W[BAKE_W_PROBLEMS],
	)

/// The files of a bake's data (declare_bake_data()): file name -> text. The bake world writes them; the round trip compares them.
/proc/declare_bake_files(list/data) as /list /*returns: list(text = text)*/
	var/list/records = data["records"]
	var/list/files /*: list(text = text) */ = list()
	files["index.json"] = json_encode(list(
		"version" = data["version"],
		"types" = data["types"],
		"blocks" = data["blocks"],
		"records" = length(records),
		"chunk" = DECLARE_BAKE_CHUNK,
		"problems" = data["problems"],
	))
	var/list/lines /*: list(text) */ = list()
	for(var/k in 1 to ceil(length(records) / DECLARE_BAKE_CHUNK))
		lines += json_encode(records.Copy((k - 1) * DECLARE_BAKE_CHUNK + 1, min(k * DECLARE_BAKE_CHUNK, length(records)) + 1))
	files["records.jsonl"] = jointext(lines, "\n")
	lines = list()
	var/list/sigs = data["sigs"]
	for(var/b in 1 to length(sigs))
		lines += json_encode(sigs[b])
	files["sigs.jsonl"] = jointext(lines, "\n")
	return files

/// The line of sigs.jsonl of a signature: a cheap hash of its length and end characters (signatures share their start).
/proc/declare_bake_sig_bucket(sig as text) as num
	var/n = length(sig)
	return (n * 31 + text2ascii(sig, n) * 7 + text2ascii(sig, max(1, n - 1)) + text2ascii(sig, max(1, n - 4))) % DECLARE_BAKE_SIG_BUCKETS + 1

/// Every type an instance can be made of: the types table_of() is asked for.
/proc/declare_bake_types() as /list /*returns: list(path)*/
	return typesof(/datum) | typesof(/atom)

/// A read bake: its decoded index plus "dir", "texts" ("records"/"sigs" -> each line's text, until decoded), "records" (record index -> the decoded record,
/// filled a chunk at a time), "chunks" (the chunks decoded), "sigs" (the buckets decoded) and "made" (record index -> the object made from it).
/// Every file's text is read here, so the bake can go from the disk once the world has started (the disk budget evicts file by file); a
/// chunk or bucket is decoded when one of its rows is first asked for, and an object made when first reached.
/proc/declare_bake_read(dir as text) as /list /*returns: list(text = json|list(/datum))*/
	var/list/data /*: list(text = json|list(/datum)) */ = decode_json_record(file2text("[dir]/index.json"))
	if(data?["version"] != DECLARE_BAKE_VERSION)
		CRASH("declaration bake: [dir]: version [data?["version"]] is not [DECLARE_BAKE_VERSION]")
	var/count = data["records"]
	var/chunks = ceil(count / data["chunk"])
	var/list/record_texts /*: list(text) */ = splittext(file2text("[dir]/records.jsonl"), "\n")
	var/list/sig_texts /*: list(text) */ = splittext(file2text("[dir]/sigs.jsonl"), "\n")
	if(length(record_texts) != chunks || length(sig_texts) != DECLARE_BAKE_SIG_BUCKETS)
		CRASH("declaration bake: [dir] holds [length(record_texts)] record lines and [length(sig_texts)] signature lines, not [chunks] and [DECLARE_BAKE_SIG_BUCKETS]")
	data["dir"] = dir
	data["texts"] = list("records" = record_texts, "sigs" = sig_texts)
	data["records"] = new /list(count)
	data["chunks"] = new /list(chunks)
	data["sigs"] = new /list(DECLARE_BAKE_SIG_BUCKETS)
	data["made"] = new /list(count)
	data["refused"] = list()
	return data

/// Line `n` of a read bake's records.jsonl or sigs.jsonl (`file`: "records", "sigs"), decoded; its text is dropped once decoded.
/proc/declare_bake_decode(list/B /*: list(text = json|list(/datum|path)) */, file as text, n as num) /*returns: json*/
	var/list/texts = B["texts"]
	var/list/lines = texts[file]
	var/text = lines[n]
	if(!text)
		CRASH("declaration bake: line [n] of [B["dir"]]/[file].jsonl was decoded already")
	lines[n] = null
	return json_decode(text)

/// Record `i` of a read bake, decoding its chunk file on first use.
/proc/declare_bake_record_of(list/B /*: list(text = json|list(/datum|path)) */, i /*: num */) as /list /*returns: list(json)*/
	var/list/records = B["records"]
	var/list/R = records[i]
	if(R)
		return R
	var/chunk = B["chunk"]
	var/k = round((i - 1) / chunk) + 1
	var/list/chunks = B["chunks"]
	if(chunks[k])
		CRASH("declaration bake: record [i] is missing from its chunk [k]")
	chunks[k] = TRUE
	var/list/rows = declare_bake_decode(B, "records", k)
	if(!islist(rows))
		CRASH("declaration bake: line [k] of [B["dir"]]/records.jsonl is not a list")
	for(var/j in 1 to length(rows))
		records[(k - 1) * chunk + j] = rows[j]
	return records[i]

/// sig -> record index for `store` ("entries", "parts", "caps") in the bucket of `sig`, decoding the bucket file on first use.
/proc/declare_bake_sigs_of(list/B /*: list(text = json|list(/datum|path)) */, sig as text, store as text) as /list /*returns: list(text = num)*/
	var/b = declare_bake_sig_bucket(sig)
	var/list/buckets = B["sigs"]
	var/list/bucket = buckets[b]
	if(!bucket)
		bucket = declare_bake_decode(B, "sigs", b)
		if(!islist(bucket))
			CRASH("declaration bake: line [b] of [B["dir"]]/sigs.jsonl is not an object")
		buckets[b] = bucket
	return bucket[store]

/// Every sig -> record index of `store`, bucket by bucket in file order (the round trip writes a read bake again).
/proc/declare_bake_all_sigs(list/B /*: list(text = json|list(/datum|path)) */, store as text) as /list /*returns: list(text = num)*/
	var/list/all = list()
	var/list/buckets = B["sigs"]
	for(var/b in 1 to DECLARE_BAKE_SIG_BUCKETS)
		if(!buckets[b])
			buckets[b] = declare_bake_decode(B, "sigs", b)
		var/list/bucket = buckets[b]
		var/list/by_sig = bucket[store]
		for(var/sig in by_sig)
			all[sig] = by_sig[sig]
	return all

/// The baked table of `type`, or null for a type the bake does not have.
/proc/declare_bake_table(list/B /*: list(text = json|list(/datum|path)) */, type /*: path */) as /datum/type_table
	var/list/types = B["types"]
	var/i = types["[type]"]
	return i ? declare_bake_object(B, i) : null

/proc/declare_bake_object(list/B /*: list(text = json|list(/datum|path)) */, i /*: num */) as /datum
	var/list/made = B["made"]
	var/datum/D = made[i]
	if(D)
		return D
	var/list/R = declare_bake_record_of(B, i)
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

/proc/declare_bake_value(list/B /*: list(text = json|list(/datum|path)) */, v /*: json */) /*returns: json|path|/proc|/datum|/file|/icon*/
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
GLOBAL_REAL_VAR(list/declare_tables_read) //: list(text = num)
/// 1 in the bake world (DECLARE_BAKE_PARAM), 2 in every other world, 0 before the first ask.
GLOBAL_REAL_VAR(declare_tables_mode) //: num|null

/// TRUE in the bake world, the one world that builds tables.
/proc/declare_tables_baking() as num
	if(!declare_tables_mode)
		declare_tables_mode = isnull(world.params?[DECLARE_BAKE_PARAM]) ? 2 : 1
	return declare_tables_mode == 1

/// The world's read bake. A world started without one (DECLARE_TABLES_PARAM) has no tables: that is a build fault, reported here.
/proc/declare_tables() as /list /*returns: list(text = num)*/
	if(declare_tables_read)
		return declare_tables_read
	var/path = world.params?[DECLARE_TABLES_PARAM]
	if(!path || !fexists("[path]/index.json"))
		CRASH("declaration bake: this world was started without its bake (world param [DECLARE_TABLES_PARAM] = [path || "none"]); the build writes one per image (tools/build/build.ts, ensureDeclareBake())")
	declare_tables_read = declare_bake_read(path)
	declare_tables_read["world"] = TRUE
	log_world("declaration bake: [path], [length(declare_tables_read["types"])] types, [length(declare_tables_read["records"])] records")
	return declare_tables_read

/// The table of `type` from the world's bake, kept in the type caches as a built one was.
/proc/table_read(type /*: path */) as /datum/type_table
	var/list/B /*: list(text = num) */ = declare_tables()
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
/proc/declare_tables_interned(sig as text, store as text) as /datum
	if(declare_tables_baking())
		return null
	var/list/B /*: list(text = num) */ = declare_tables()
	if(!B)
		return null
	var/list/by_sig = declare_bake_sigs_of(B, sig, store)
	var/i = by_sig[sig]
	return i ? declare_bake_object(B, i) : null

/// Reads the baked tables of `types[from]` up to `count` of them (the bake's index texts, B["types"]): the table warm-up job's read slice
/// (SSatoms table_warm_step(), started after boot). Each is the very object a first use would read: declare_bake_object() makes record i
/// once, from its record alone, whoever reaches it first (declare_prebuild_equals_lazy writes a sample from this world's read and from a
/// fresh one and compares the texts), so a type read here or by its first init holds the same table. Once warmed, a later first init (a
/// generated station's) reads its tables and builds none, and its run writes nothing shared for them
/// (doc/rewrite/proposals/generated_station_regions.md). Returns the index after the last one read.
/proc/declare_tables_read_some(list/types /*: list(text) */, from as num, count as num) as num
	var/last = min(from + count - 1, length(types))
	for(var/i in from to last)
		var/type = text2type(types[i])
		if(type && !type_table_store?[type])
			table_read(type)
	return last + 1

/// Every distinct read table (declarations and blocks) one of whose memos is not made yet, each once.
/proc/declare_table_memos_pending() as /list /*returns: list(/datum/type_table)*/
	var/list/pending /*: list(/datum/type_table = num) */ = list()
	for(var/list/cache in list(type_table_cache(), type_blocks_cache()))
		for(var/type in cache)
			var/datum/type_table/T = cache[type]
			if(T && !pending[T] && (isnull(T.own_entries) || isnull(T.owns_scan) || isnull(T.hook_flags_cached)))
				pending[T] = TRUE
	. = list()
	for(var/datum/type_table/P as anything in pending)
		. += P

/// Makes table `T`'s memos: table_own_entries(), table_owns_entries(), table_hook_flags_cached(), each a pure function of the (immutable)
/// table that its first use would otherwise make. A memo already made is kept.
/proc/declare_table_memos_make(datum/type_table/T) as null
	table_own_entries(T)
	table_owns_entries(T)
	table_hook_flags_cached(T)

/// How many records of read bake `B` have been made into objects.
/proc/declare_bake_made_count(list/B /*: list(text = json|list(/datum|path)) */) as num
	. = 0
	var/list/made = B["made"]
	for(var/datum/D as anything in made)
		if(D)
			.++



/// The bake world's whole run (world/New() with DECLARE_BAKE_PARAM): build every type's table, write them with every declaration error made
/// in this world as the bake's problems (the build refuses a bake with any), and shut down. Each phase is timed on its own line, with the
/// world's start before it (launch_tod, set by the build: the .dmb load, the global variables and the compiled map).
/proc/declare_bake_world() as null
	var/path = world.params[DECLARE_BAKE_PARAM]
	var/launch_tod = text2num(world.params["launch_tod"] || "0")
	if(launch_tod)
		log_world("declaration bake: world start [(world.timeofday - launch_tod) * 100] ms (global variables [(boot_globals_done_tod - boot_globals_started_tod) * 100] ms)")
	var/guards_before = declare_bake_guard_lookups()
	// The block types first: the instance-free chain of each, then the few whose block reads its instance (a throwaway instance).
	var/list/blocks = declared_block_types()
	var/list/need_instance = list()
	var/compiled_before = length(type_blocks_cache())
	rustg_time_reset("declare_bake")
	for(var/type in blocks)
		if(!declare_bake_build_table(type, FALSE))
			need_instance += type
	log_world("declaration bake: block tables without an instance: [length(blocks) - length(need_instance)] types, [length(type_blocks_cache()) - compiled_before] blocks compiled, in [rustg_time_milliseconds("declare_bake")] ms")
	rustg_time_reset("declare_bake")
	for(var/type in need_instance)
		declare_bake_build_table(type)
	log_world("declaration bake: block tables from a throwaway instance: [length(need_instance)] types in [rustg_time_milliseconds("declare_bake")] ms")
	// Every other type: its nearest block's table, or its own when it declares a stat or has no block above it.
	var/list/types /*: list(path) */ = declare_bake_types()
	var/own = length(type_table_cache())
	rustg_time_reset("declare_bake")
	var/list/block_procs = declared_entries_procs()
	for(var/type in types)
		if(!block_procs[type])
			declare_bake_build_table(type)
	log_world("declaration bake: the other [length(types) - length(blocks)] types' tables ([length(type_table_cache()) - own] cached) in [rustg_time_milliseconds("declare_bake")] ms")
	log_world("declaration bake: test-build shared cache checks while building: [declare_bake_guard_lookups() - guards_before] guarded lookups")
	rustg_time_reset("declare_bake")
	var/list/data = declare_bake_data(types)
	log_world("declaration bake: collected [length(data["records"])] records in [rustg_time_milliseconds("declare_bake")] ms")
	var/list/problems = data["problems"]
	for(var/message in declare_reports_made)
		problems += "declaration error: [message]"
	rustg_time_reset("declare_bake")
	var/list/files /*: list(text = text) */ = declare_bake_files(data)
	var/characters = 0
	for(var/name in files)
		var/text = files[name]
		characters += length(text)
	log_world("declaration bake: encoded [length(files)] files, [characters] characters, in [rustg_time_milliseconds("declare_bake")] ms")
	rustg_time_reset("declare_bake")
	for(var/name in files)
		rustg_file_write(files[name], "[path]/[name]")
	log_world("declaration bake: wrote [length(data["types"])] tables, [length(data["records"])] records, [length(problems)] problems to [path] in [rustg_time_milliseconds("declare_bake")] ms")
	spent(world)

/// The test build's guarded shared-cache lookups so far (CACHED() verifies every hit there), for the bake world's split.
/proc/declare_bake_guard_lookups() as num
	. = 0
	for(var/datum/shared_cache/C as anything in shared_cache_registry)
		. += C.guard_lookups

#undef BAKE_W_INDEX
#undef BAKE_W_RECORDS
#undef BAKE_W_PENDING
#undef BAKE_W_PROBLEMS
#undef BAKE_W_FROM
#undef BAKE_W_VARS
#undef DECLARE_BAKE_VERSION
#undef DECLARE_BAKE_CHUNK
#undef DECLARE_BAKE_SIG_BUCKETS
#undef DECLARE_TABLES_PARAM
#undef DECLARE_BAKE_PARAM
