// Exterior pages on disk (doc/rewrite/proposals/continuous_space.md step 5, "persist"): a saved page of the exterior route (mapping_streaming.dm)
// is written to a file so it survives the route stopping and a world restart. Opt-in per route: disk_root (null: saves live only in memory, as
// they always did); the Southern Cross route writes under data/persistent/exterior/, beside the round persistence files of /datum/persistent,
// in the same form (a JSON document per record, json_encode() and rustg_file_write(), read back with rustg_file_read() and try_parse_json()).
// No file is written while the config's persistence_disabled is set.
//
// One file a page: [disk_root][space]/[page key with "_" for ","].json, the space being the first twelve hex digits of md5(space_id), the key
// the page's exact wide coordinates (mapping_wide.dm) and deck. The record (EXTERIOR_DISK_FORMAT): format, space, generator version, the
// page's seed, its key, coordinates (decimal text), deck, page size, when (whole minutes of world.realtime), its joined group, the recorded
// cells (cell, turf type, area type, air as flat gas and moles, temperature, fields; types as {"#path": text}), the turfs' carried timers, and
// the movables set aside: each its cell, its state_serialize(STATE_FULL) blob (the declared, versioned record of code/engine/state/: the
// type's state_version, its saved vars, its contents) and the timers of it and of everything it holds (time left, handler, plain arguments,
// key, clock, and the child id of the thing inside the blob: disk_subtree()), own-clock ones as they were paused and world-clock ones
// (unkeyed or keyed, kept on the global owner by handle) as they stood when the record was written. A simple creature goes as a respawn
// record instead of a blob (its type, look, name, faction, injury and AI home: "Creatures" below). A thing that does not serialise (any
// other mob, one holding a mob: the state serializer refuses mobs; a reference out of its subtree; a timer with an argument that is not plain
// data) is listed in the record's "kept" and logged: it stays in the save in memory, and the route will not drop that save (an unforced stop
// is refused, as without disk); the plan's rule is that player property is never silently forgotten. A failed write keeps the save in
// memory too, retried, and past unwritten_saves_budget such saves nothing new is made or read (back-pressure: disk_pressure_refusal()).
//
// Writes: the blobs are made as each thing is set aside (in the save's slices); the record is encoded and written once, when the save ends
// (one file, at most EXTERIOR_DISK_FILE_MAX bytes: a larger record is refused, logged, and the save stays in memory). Reads: on demand, when
// a page with a file and no save in memory is asked for; the record is checked (format, space, deck, coordinates, page size; another format
// is discarded, a corrupt or mismatched file is a failed load: both logged, counted, the file deleted and the page made from its seed), and its
// movables are made from their blobs in slices (EXTERIOR_WORK_LOAD), set aside and paused like any save's, then the restore runs as for a save
// in memory. A restored page's file is deleted (what it held is in the world again; no second copy). Caps: disk_budget_bytes and
// disk_max_age_minutes; disk_enforce() evicts the oldest files past either, after every write and when the route begins. The index (key ->
// bytes, minute written) is kept in memory and in [space]/index.json, written at most once a minute while it changes and when the route
// stops or the world shuts down; a file the index does not list is read once to learn its age.

/// Files written, bytes written, files read, bytes read, failed loads (corrupt or mismatched), files discarded for another format, files evicted
/// by the caps, set-aside things kept in memory only (they do not serialise), refused or failed writes, ms spent encoding and writing.
GLOBAL_VAR_INIT(exterior_disk_writes, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_bytes_written, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_reads, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_bytes_read, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_failed_loads, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_discarded, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_evictions, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_kept, 0) //: num
/// Creatures made again from their respawn records, and records that could not be (disk_respawn()).
GLOBAL_VAR_INIT(exterior_disk_respawns, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_respawn_failures, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_write_failures, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_ms, 0) //: num
/// Page requests refused because too many saves could not be written (back-pressure: disk_pressure_refusal()), and saves written on a retry
/// after their first write failed.
GLOBAL_VAR_INIT(exterior_disk_backpressure, 0) //: num
GLOBAL_VAR_INIT(exterior_disk_rewrites, 0) //: num

/// Why this save is in memory only although the route writes files: EXTERIOR_UNWRITTEN_FAILED (the write failed: retried) or
/// EXTERIOR_UNWRITTEN_CAPPED (its record passes EXTERIOR_DISK_FILE_MAX: kept until its page comes back); null once written.
/datum/exterior_page_save/var/unwritten = null as text|null

/datum/exterior_route
	/// Where the route's pages are written ("data/persistent/exterior/", with its slash), or null for none.
	var/disk_root = null as text|null
	/// The caps: total bytes of the route's files, and the age (minutes) past which a file is evicted.
	var/disk_budget_bytes = 67108864 as num
	var/disk_max_age_minutes = 43200 as num
	/// The files: page key -> list(bytes, minute written), oldest written first (a list, not an alist: an alist does not keep insertion order,
	/// and disk_enforce() evicts the first key); their total; the index changed since it was last written.
	var/list/disk_index //: list(text = list(num))
	var/disk_total = 0 as num
	var/disk_index_dirty = FALSE as num
	/// Saves kept in memory at most once their files hold them: past it the oldest written leave memory (their things are deleted; the page
	/// comes back from its file, its things made again from their records). Bounds the route's memory by distance travelled; null for no bound.
	var/memory_saves_budget = 64 as num|null
	/// Back-pressure ("if a write fails, keep dirty state and throttle further materialization"): with this many saves in memory that could
	/// not be written (failed or capped), a request for a page that has no save in memory (a page to be made or read) is refused, logged and
	/// counted until writes succeed (the failed ones are retried every EXTERIOR_WRITE_RETRY_DELAY) or saves leave (their pages come back). A
	/// page whose save is in memory is still restored: that frees memory. Null for no bound.
	var/unwritten_saves_budget = 16 as num|null

/// Disk persistence ends with the world: every page that may leave is saved to its file first.
/datum/system/mapping/on_shutdown()
	..()
	exterior_route?.disk_persist_all("the world shuts down")

/// The directory of the route's files (with its slash).
/datum/exterior_route/proc/disk_dir() as text
	return "[disk_root][copytext(md5(space_id), 1, 13)]/"

/// The file of page `key`.
/datum/exterior_route/proc/disk_path(key as text) as text
	return "[disk_dir()][replacetext(key, ",", "_")].json" // "@" stays: a valid file name character

/// Now, in whole minutes of world.realtime (below 2^24 for centuries: exact).
/datum/exterior_route/proc/disk_now() as num
	return round(world.realtime / (1 MINUTES))

/// TRUE when page `key` has a file.
/datum/exterior_route/proc/disk_has(key as text) as num
	return !!disk_index?[key]

/// Opens the route's files when it begins: the index read back (index.json) and checked against the directory, then the caps applied. Off
/// while the config disables persistence (logged).
/datum/exterior_route/proc/disk_open() as null
	if(!disk_root)
		return
	if(CONFIG_GET(flag/persistence_disabled))
		log_mapping("exterior: the route of [space_id] writes no page files: persistence is disabled in the config")
		disk_root = null
		return
	disk_index = list()
	disk_total = 0
	var/dir = disk_dir()
	var/index_path = "[dir]index.json"
	var/list/listed = rustg_file_exists(index_path) ? try_parse_json(rustg_file_read(index_path)) : null
	var/list/rows /*: list(list(num|text)) */ = list()
	var/unlisted = 0
	for(var/name in flist(dir))
		if(name == "index.json" || copytext(name, -5) != ".json")
			continue
		var/key = replacetext(copytext(name, 1, -5), "_", ",")
		if(!exterior_page_key_coords(key))
			continue
		var/list/row = islist(listed) ? listed[key] : null
		if(!islist(row) || length(row) != 2 || !isnum(row[1]) || !isnum(row[2]))
			// Not in the index (a crash after the write, before the index): its size, and its age from its own record.
			var/text = rustg_file_read("[dir][name]")
			var/list/record = try_parse_json(text)
			row = list(length(text), islist(record) && isnum(record["saved_min"]) ? record["saved_min"] : disk_now())
			unlisted++
		rows += list(list(row[2], key, row[1]))
	rows = sortList(rows, GLOBAL_PROC_REF(cmp_exterior_disk_rows))
	for(var/list/row as anything in rows)
		var/list/entry /*: list(num) */ = list(row[3], row[1])
		disk_index[row[2]] = entry
		disk_total += entry[1]
	log_mapping("exterior: the route of [space_id] keeps its pages in [dir]: [length(rows)] file(s), [disk_total] bytes[unlisted ? ", [unlisted] not in the index (read for their age)" : ""]; caps [disk_budget_bytes] bytes, [disk_max_age_minutes] minute(s)")
	disk_index_dirty = unlisted > 0
	disk_enforce()

/// Orders index rows list(minute, key, bytes) oldest first, then by key.
/proc/cmp_exterior_disk_rows(list/a /*: list(num|text) */, list/b /*: list(num|text) */) as num
	if(a[1] != b[1])
		return a[1] - b[1]
	return sorttext(b[2], a[2])

/// Evicts the oldest files past the caps (older than disk_max_age_minutes, then oldest first while the total passes disk_budget_bytes).
/// Returns how many it evicted.
/datum/exterior_route/proc/disk_enforce() as num
	. = 0
	var/now = disk_now()
	for(var/key in disk_index?.Copy())
		var/list/row /*: list(num) */ = disk_index[key]
		if(now - row[2] > disk_max_age_minutes)
			disk_evict(key, "older than [disk_max_age_minutes] minute(s) ([now - row[2]])")
			.++
	while(disk_total > disk_budget_bytes && length(disk_index))
		var/oldest = null
		for(var/key in disk_index)
			oldest = key
			break
		disk_evict(oldest, "the files pass [disk_budget_bytes] bytes ([disk_total])")
		.++

/// Deletes the file of page `key` for the caps (logged, counted). A save of it still in memory is its only copy again.
/datum/exterior_route/proc/disk_evict(key as text, why as text) as null
	var/list/row /*: list(num) */ = disk_index[key]
	fdel(disk_path(key))
	disk_total -= row ? row[1] : 0
	disk_index.Remove(key)
	disk_index_dirty = TRUE
	GLOB.exterior_disk_evictions++
	var/datum/exterior_page_save/S = save_of(key)
	if(S)
		S.on_disk = FALSE
	log_mapping("exterior: evicted the file of page [key] ([row ? row[1] : 0] bytes): [why]; [length(disk_index)] file(s), [disk_total] bytes; disk eviction [GLOB.exterior_disk_evictions]")
	disk_index_later()

/// Deletes the file of page `key`, if it has one (`why` for the log): a restored page, or one that left untouched.
/datum/exterior_route/proc/disk_forget(key as text, why as text) as null
	var/list/row /*: list(num) */ = disk_index?[key]
	if(!row)
		return
	fdel(disk_path(key))
	disk_total -= row[1]
	disk_index.Remove(key)
	disk_index_dirty = TRUE
	log_mapping("exterior: deleted the file of page [key] ([row[1]] bytes): [why]; [length(disk_index)] file(s), [disk_total] bytes")
	disk_index_later()

/// Writes the index within a minute (once, however often it changes meanwhile).
/datum/exterior_route/proc/disk_index_later() as null
	if(disk_root)
		after_unique(src, 1 MINUTES, PROC_REF(disk_index_flush))

/// Writes the index (index.json) when it changed.
/datum/exterior_route/proc/disk_index_flush() as null
	if(!disk_root || !disk_index_dirty)
		return
	var/list/listed /*: list(text = list(num)) */ = list()
	for(var/key in disk_index)
		listed[key] = disk_index[key]
	var/text = json_encode(listed)
	var/error = rustg_file_write(text, "[disk_dir()]index.json")
	if(length(error))
		GLOB.exterior_disk_write_failures++
		log_mapping("exterior: WARNING the index of [disk_dir()] was not written: [error]; write failure [GLOB.exterior_disk_write_failures]")
		return
	disk_index_dirty = FALSE
	GLOB.exterior_disk_bytes_written += length(text)

// ---- Writing ----

/// The record of a thing set aside into save S from cell `cell` (set_aside()), for the page's file: its blob and the own-clock timers of it
/// and of everything it holds, each with the child id of its holder in the blob (disk_subtree()). Its world-clock timers are read when the
/// record is written (disk_record(): they keep running while it is in memory). A creature that may go to a file goes as a respawn record
/// (disk_respawn_record()). One that does not serialise is listed in S.kept (logged, counted): it stays in memory.
/datum/exterior_route/proc/disk_note_movable(datum/exterior_page_save/S, atom/movable/AM, cell as num) as null
	if(ismob(AM))
		var/mob_refusal = disk_respawn_refusal(AM)
		if(mob_refusal)
			disk_keep(S, AM, mob_refusal)
			return
		var/list/record /*: list(text = json) */ = disk_respawn_record(S, AM)
		if(!S.disk_movables)
			S.disk_movables = alist()
		S.disk_movables[handle_of(AM)] = list(cell, record, null)
		log_mapping("exterior: [global.log_info_line(AM)] set aside from page [S.key] cell [cell] goes to the file as a respawn record: [json_encode(record)]")
		return
	var/refusal = disk_movable_refusal(AM)
	var/list/errors /*: list(text) */ = list()
	var/list/blob /*: list(text = json) */ = refusal ? null : state_serialize(AM, STATE_FULL, errors)
	if(!refusal && !blob)
		refusal = "it does not serialise ([jointext(errors, "; ")])"
	var/list/timers /*: list(list(json)) */ = null
	if(!refusal)
		for(var/list/node as anything in disk_subtree(AM))
			var/datum/holder = node[1]
			for(var/list/row as anything in carried_timers(holder, FALSE))
				var/list/encoded /*: list(json) */ = disk_encode_timer(row, node[2])
				if(!encoded)
					refusal = "the timer [row[2]] of [holder == AM ? "it" : global.log_info_line(holder)] has an argument that is not plain data"
					break
				LAZYADD(timers, list(encoded))
			if(refusal)
				break
	if(refusal)
		disk_keep(S, AM, refusal)
		return
	if(!S.disk_movables)
		S.disk_movables = alist()
	S.disk_movables[handle_of(AM)] = list(cell, blob, timers)

/// AM, set aside into save S, stays in memory only (`why`): listed in S.kept, logged, counted. The save is then not all on disk, so the route
/// keeps it (an unforced stop is refused, as without disk).
/datum/exterior_route/proc/disk_keep(datum/exterior_page_save/S, atom/movable/AM, why as text) as null
	var/list/kept /*: list(text) */ = S.kept || list()
	kept += "[global.log_info_line(AM)]: [why]"
	S.kept = kept
	GLOB.exterior_disk_kept++
	log_mapping("exterior: [global.log_info_line(AM)] set aside from page [S.key] stays in memory only: [why]; kept [GLOB.exterior_disk_kept]")

/// Why thing AM (not a mob) cannot go to a file, or null: a mob inside it (the state serializer refuses every mob: "mobs stay real",
/// code/engine/state/serializer.dm; a creature on its own goes as a respawn record, one inside something stays in memory with it).
/datum/exterior_route/proc/disk_movable_refusal(atom/movable/AM) as text|null
	if(ismob(AM))
		return "a mob is not written as a thing (the state serializer refuses mobs)"
	var/list/open /*: list(/atom/movable) */ = list()
	FOR_CONTENTS(var/atom/movable/inner as anything, AM)
		open += inner
	while(length(open))
		var/atom/movable/X = open[length(open)]
		open.len--
		if(ismob(X))
			return "it holds a mob ([global.log_info_line(X)])"
		FOR_CONTENTS(var/atom/movable/inner as anything, X)
			open += inner
	return null

// ---- Creatures: respawn records ----
//
// The state serializer refuses every mob ("mobs stay real", code/engine/state/serializer.dm), and a creature's state does not round-trip
// through it: its body is afflictions owned by the body with back-references to it and to body parts, its AI brain holds tmp relations to
// turfs and targets and live timers, its faction is a per-instance type trait, and what it was born with (a mouse's diseases) is owned datums
// rolled from the creature's stream. So a creature does not go to a file as itself but as a declared respawn record: what makes a fresh
// instance of its type the same creature to a player. Type, cell, name and real name, the values its rolls() gave it (its look and
// description), its facing, its faction when it differs from its type's, the injury its body carries (each whole-body affliction: type,
// severity, and load for a load affliction) and its AI home (S.parked_homes). Not carried, logged with each record: its AI's targets, memory
// and timers (a fresh brain), and owned datums of its own (a mouse's diseases are rolled anew). Only a simple creature that is alive, not
// protected (mob_is_protected(): a player's body never reaches a save at all, set_aside()), carries nothing but the parts its type makes
// (bellies and a soulgem, empty) and has no injury at a body part. Any other mob stays in memory with its save, as before (disk_keep()).

/// The parts a simple creature's type makes for itself (empty, they are made again with it): anything else inside it keeps it in memory.
GLOBAL_LIST_INIT(exterior_respawn_own_parts, list(/obj/belly, /obj/soulgem)) //: list(path)

/// Why creature M cannot go to a file as a respawn record, or null.
/datum/exterior_route/proc/disk_respawn_refusal(mob/M) as text|null
	if(!istype(M, /mob/living/simple_mob))
		return "a mob that is not a simple creature is not written to a file ([M.type]): only a simple creature has a respawn record"
	if(mob_is_protected(M))
		return "it is protected (a player's body is never written)"
	var/mob/living/simple_mob/L = M
	if(L.stat == DEAD)
		return "it is dead (a respawn record makes a living creature)"
	FOR_CONTENTS(var/atom/movable/inner as anything, L)
		if(!is_type_in_list(inner, GLOB.exterior_respawn_own_parts))
			return "it holds [global.log_info_line(inner)]"
		FOR_CONTENTS(var/atom/movable/held as anything, inner)
			return "its [inner.name] holds [global.log_info_line(held)]"
	for(var/datum/affliction/A as anything in L.body?.afflictions)
		if(A.location)
			return "its [A.type] is at a body part (a respawn record carries whole-body injury only)"
	return null

/// Creature L's respawn record (see above). Its AI home is the save's (set_aside() recorded it in S.parked_homes before this).
/datum/exterior_route/proc/disk_respawn_record(datum/exterior_page_save/S, mob/living/simple_mob/L) as /list /*returns: list(text = json)*/
	var/list/rolled /*: list(text = json) */ = list()
	for(var/datum/centry/C as anything in lifeform_plan_of(L).rolls)
		var/datum/entry/E = C.item
		var/target = E.args["target"]
		if(!istext(target) || !(target in L.vars))
			continue
		var/value = L.get_var_by_name(target)
		if(isnull(value) || isnum(value) || istext(value) || ispath(value))
			rolled[target] = disk_encode(value)
	var/list/injury /*: list(list(text|num|null)) */ = list()
	for(var/datum/affliction/A as anything in L.body?.afflictions)
		if(istype(A, /datum/affliction/contagion))
			continue // owned by what the creature was born with: rolled anew (logged with the respawn)
		var/datum/affliction/load/load_kind = A
		injury += list(list("[A.type]", A.severity, istype(load_kind) ? load_kind.load : null))
	var/faction = mob_rules_of(L).faction
	var/h = handle_of(L)
	var/list/record /*: list(text = json) */ = list(
		"#respawn" = EXTERIOR_RESPAWN_VERSION,
		"type" = "[L.type]",
		"name" = L.name,
		"real_name" = L.real_name,
		"rolled" = rolled,
		"dir" = L.dir,
		"faction" = faction != mob_rules_of_type(L.type).faction ? faction : null,
		"injury" = injury,
		"home" = S.parked_homes?[h])
	return record

/// Makes the creature of respawn record row[2] (disk_materialize()): a fresh instance of its type with its rolled values, name and facing
/// written before its init (as a map edit is: its rolls keep them), then its faction and injury, set aside into S on its cell with its AI home.
/// One that fails is logged and counted.
/datum/exterior_route/proc/disk_respawn(datum/exterior_page/P, datum/exterior_page_save/S, list/row /*: list(json) */) as null
	var/list/record = row[2]
	var/made_type = istext(record["type"]) ? text2type(record["type"]) : null
	if(!ispath(made_type, /mob/living/simple_mob) || record["#respawn"] != EXTERIOR_RESPAWN_VERSION)
		GLOB.exterior_disk_respawn_failures++
		log_mapping("exterior: FAILED to respawn a creature of page [P.key]: type [record["type"]], record version [record["#respawn"]] (this build writes [EXTERIOR_RESPAWN_VERSION]); respawn failure [GLOB.exterior_disk_respawn_failures]")
		return
	var/list/given /*: list(text = json|path) */ = list()
	var/list/rolled = record["rolled"]
	for(var/name in rolled)
		given[name] = disk_decode(rolled[name])
	for(var/name in list("name", "real_name"))
		if(istext(record[name]))
			given[name] = record[name]
	if(isnum(record["dir"]))
		given["dir"] = record["dir"]
	// make_build(): the body of make() with plain values written before init, as a map edit writes them (make()'s checked names are params).
	var/mob/living/simple_mob/L = make_build(made_type, null, null, null, given)
	if(!istype(L) || QDELETED(L))
		GLOB.exterior_disk_respawn_failures++
		log_mapping("exterior: FAILED to respawn a [made_type] of page [P.key]: it was not made; respawn failure [GLOB.exterior_disk_respawn_failures]")
		return
	if(L.loc)
		L.moveToNullspace()
	if(istext(record["faction"]) && record["faction"] != mob_rules_of(L).faction)
		L.set_faction(record["faction"])
	var/restored = 0
	for(var/list/hurt in record["injury"])
		var/hurt_type = length(hurt) == 3 && istext(hurt[1]) ? text2type(hurt[1]) : null
		if(!ispath(hurt_type, /datum/affliction))
			log_mapping("exterior: a respawned [global.log_info_line(L)] of page [P.key] dropped an injury it cannot read ([json_encode(hurt)])")
			continue
		var/datum/affliction/A = L.body?.afflict(hurt_type)
		if(!A)
			log_mapping("exterior: a respawned [global.log_info_line(L)] of page [P.key] cannot carry [hurt_type] again: dropped")
			continue
		var/datum/affliction/load/load_kind = A
		var/load = num_or_null(hurt[3])
		if(istype(load_kind) && !isnull(load))
			load_kind.set_load(load)
			load_kind.sync_severity()
		else if(isnum(hurt[2]))
			A.set_severity(hurt[2])
		restored++
	rel_add(S, nameof(/datum/exterior_page_save::parked), L)
	if(!S.parked_cells)
		S.parked_cells = alist()
	var/h = handle_of(L)
	S.parked_cells[h] = row[1]
	var/home = disk_decode(record["home"])
	if(isnum(home) || islist(home))
		if(!S.parked_homes)
			S.parked_homes = alist()
		S.parked_homes[h] = home
	S.timers += suspend_tree(L)
	GLOB.exterior_disk_respawns++
	log_mapping("exterior: respawned [global.log_info_line(L)] for page [P.key] cell [row[1]] from its record: [length(given)] value(s) before init, faction [mob_rules_of(L).faction], [restored] injury(ies), home [json_encode(home)]; not carried: its AI's targets, memory and timers, and owned datums of its own (rolled anew); respawn [GLOB.exterior_disk_respawns]")

/// AM and everything it holds, each list(atom, child id): the id the state serializer gives it in AM's blob ("" for AM, "2" for its second
/// content, "2.1" for that one's first: state_children() order, code/engine/state/serializer.dm), so a timer read back from a file is re-armed
/// on the same thing inside the remade AM (disk_child()).
/datum/exterior_route/proc/disk_subtree(atom/movable/AM) as /list /*returns: list(list(/atom/movable|text))*/
	. = list()
	var/list/nodes /*: list(list(/atom/movable|text)) */ = .
	var/list/open /*: list(list(/atom/movable|text)) */ = list(list(AM, ""))
	while(length(open))
		var/list/node /*: list(/atom/movable|text) */ = open[length(open)]
		open.len--
		nodes += list(node)
		var/atom/movable/X = node[1]
		var/prefix = node[2]
		var/index = 0
		for(var/atom/movable/child as anything in state_children(X))
			index++
			open += list(list(child, prefix == "" ? "[index]" : "[prefix].[index]"))

/// The thing of child id `id` inside AM (disk_subtree()'s ids, walked through state_children()), or null when the remade AM has no such child.
/datum/exterior_route/proc/disk_child(atom/movable/AM, id as text) as /atom/movable
	if(!length(id))
		return AM
	var/atom/movable/at = AM
	for(var/part in splittext(id, "."))
		var/index = text2num(part)
		var/list/children /*: list(/atom|num) */ = state_children(at)
		if(!isnum(index) || index < 1 || index > length(children))
			return null
		at = children[index]
		if(!istype(at))
			return null
	return at

/// The world-clock timers (after(clock = CLOCK_WORLD), kept on the global owner by their owner's handle: code/engine/time/after.dm) pending
/// for the things of `wanted` (handle -> child id), and those that came due while held (world_timers_hold(): no time left), as carried_timers()
/// rows: handle -> list(list(time left, handler, arguments, key, CLOCK_WORLD, FALSE)). Read, not taken: the global owner keeps them for a
/// restore from memory. One scan of the global owner's timers for a whole save. A keyed one replaced or cancelled since is left out.
/datum/exterior_route/proc/disk_world_timers(alist/wanted) as /alist /*returns: alist(num|text = list(list(num|text|path|list(json|path|/datum)|null)))*/
	. = alist()
	var/alist/found = .
	var/datum/scheduler_record/rec = timer_global_owner().sched_rec
	var/list/T = rec?.timers
	var/local = rec ? timer_local(rec) : 0
	for(var/i in 1 to length(T) step SCHED_TIMER_STRIDE)
		if(T[i + 2] != GLOBAL_PROC_REF(rx_timer_fire_ref))
			continue
		var/list/raw = T[i + 3]
		if(!length(raw) || isnull(wanted[raw[1]]))
			continue
		var/list/captured = raw.Copy()
		if(!resolve_captured(captured, T[i + 4], TRUE))
			continue
		var/list/row = disk_world_row(captured[1], captured[2], captured[3], captured[4], captured[5], max(T[i + 1] - local, 0))
		if(row)
			LAZYADD(found[captured[1]], list(row))
	for(var/h in wanted)
		var/list/held = GLOB.world_timer_holds[h]
		for(var/list/call_row as anything in held)
			var/list/row = disk_world_row(h, call_row[1], call_row[2], call_row[3], call_row[4], 0)
			if(row)
				LAZYADD(found[h], list(row))

/// One world-clock call of the thing of handle `h` as a carried_timers() row, or null when it would not go off (its owner is gone, or its key
/// was replaced or cancelled since).
/datum/exterior_route/proc/disk_world_row(h /*: num|text */, handler /*: /proc|text */, key /*: text|num|null */, token /*: num|null */, list/arguments /*: list(json|path|/datum)|null */, left as num) as /list /*returns: list(num|text|path|list(json|path|/datum)|null)*/
	var/datum/owner = handle_get(h)
	if(!owner)
		return null
	if(!isnull(key))
		var/list/pending = timer_key_get(owner, key)
		if(!pending || pending[2] != token)
			return null
	return list(left, handler, arguments ? arguments.Copy() : null, key, CLOCK_WORLD, FALSE)

/// A carried timer row (carried_timers()) as plain data for a file, or null when an argument is not plain data (a datum, a client). `child`:
/// the child id of the thing it is on inside a movable's blob (disk_subtree(); "" for the movable itself), a seventh entry; null for a turf's.
/datum/exterior_route/proc/disk_encode_timer(list/row /*: list(num|text|path|list(json|path|/datum)|null) */, child = null as text|null) as /list /*returns: list(json)*/
	var/list/arguments = row[3]
	var/list/encoded_arguments = null
	if(length(arguments))
		encoded_arguments = disk_encode(arguments)
		if(!encoded_arguments)
			return null
	var/handler = row[2]
	. = list(row[1], istext(handler) ? handler : list("#proc" = "[handler]"), encoded_arguments, row[4], row[5], row[6]) // a proc path is not text
	if(!isnull(child))
		. += child

/// A value as plain data (numbers, text, null, lists of them; a type path as {"#path": text}), or null with `ok` cleared for a datum, client
/// or anything else that is not.
/datum/exterior_route/proc/disk_encode(value) /*returns: json*/
	if(isnull(value) || isnum(value) || istext(value))
		return value
	if(ispath(value))
		return list(STATE_WRAP_PATH = "[value]")
	if(!islist(value))
		return null
	var/list/L = value
	var/list/out /*: list(json) */ = list()
	for(var/i in 1 to length(L))
		var/item = L[i]
		var/assoc = istext(item) ? L[item] : null
		var/encoded = disk_encode(item)
		if(isnull(encoded) && !isnull(item))
			return null
		if(!isnull(assoc))
			var/encoded_assoc = disk_encode(assoc)
			if(isnull(encoded_assoc))
				return null
			out[item] = encoded_assoc
		else
			out += list(encoded)
	return out

/// A value written by disk_encode() read back, or null for a path that no longer exists (and `missing` noted).
/datum/exterior_route/proc/disk_decode(value /*: json */) /*returns: json|path*/
	if(!islist(value))
		return value
	var/list/L = value
	if(length(L) == 1 && istext(L[1]) && L[1] == STATE_WRAP_PATH)
		return text2type(L[STATE_WRAP_PATH])
	var/list/out /*: list(json|path) */ = list()
	for(var/i in 1 to length(L))
		var/item = L[i]
		var/assoc = istext(item) ? L[item] : null
		if(!isnull(assoc))
			out[item] = disk_decode(assoc)
		else
			out += list(disk_decode(item))
	return out

/// Save S as its file's record.
/datum/exterior_route/proc/disk_record(datum/exterior_page_save/S) as /list /*returns: list(text = json)*/
	var/list/cells /*: list(list(json)) */ = list()
	var/list/rows /*: list(num|text|path|list(num|text|path)|null) */ = S.cells
	for(var/i in 1 to length(rows) step EXTERIOR_SAVE_STRIDE)
		var/area_type = rows[i + 3]
		cells += list(list(rows[i], "[rows[i + 1]]", area_type ? "[area_type]" : null, disk_encode(rows[i + 4]), rows[i + 5], disk_encode(rows[i + 6])))
	var/list/turf_timers /*: list(list(json)) */ = list()
	for(var/cell in S.turf_timers)
		for(var/list/row as anything in S.turf_timers[cell])
			var/list/encoded /*: list(json) */ = disk_encode_timer(row)
			if(!encoded)
				var/list/kept /*: list(text) */ = S.kept || list()
				kept += "a timer ([row[2]]) of cell [cell]'s turf: an argument that is not plain data"
				S.kept = kept
				GLOB.exterior_disk_kept++
				log_mapping("exterior: a timer ([row[2]]) of cell [cell]'s turf on page [S.key] stays in memory only: an argument is not plain data")
				continue
			turf_timers += list(list(cell, encoded))
	// The world-clock timers of every written thing and what it holds: read now, in one scan (they kept world time while it was in memory).
	var/alist/wanted = alist()
	var/alist/root_of = alist()
	for(var/atom/movable/AM as anything in S.parked)
		var/h = handle_of(AM)
		if(!S.disk_movables?[h] || ismob(AM))
			continue // a creature's record carries no timers: it comes back with a fresh brain
		for(var/list/node as anything in disk_subtree(AM))
			var/node_h = handle_of(node[1])
			wanted[node_h] = node[2]
			root_of[node_h] = h
	var/alist/world_rows = length(wanted) ? disk_world_timers(wanted) : null
	var/alist/extra = alist()
	for(var/node_h in world_rows)
		for(var/list/row as anything in world_rows[node_h])
			var/list/encoded /*: list(json) */ = disk_encode_timer(row, wanted[node_h])
			if(!encoded)
				var/datum/holder = handle_get(node_h)
				var/list/kept /*: list(text) */ = S.kept || list()
				var/line = "a world-clock timer ([row[2]]) of [global.log_info_line(holder)]: an argument that is not plain data"
				if(!(line in kept))
					kept += line
					GLOB.exterior_disk_kept++
					log_mapping("exterior: [line] (page [S.key]) stays in memory only")
				S.kept = kept
				continue
			LAZYADD(extra[root_of[node_h]], list(encoded))
	var/list/movables /*: list(list(json)) */ = list()
	for(var/atom/movable/AM as anything in S.parked)
		var/h = handle_of(AM)
		var/list/row /*: list(num|list(text = json)|list(json)) */ = S.disk_movables?[h]
		if(!row)
			continue
		var/list/timers /*: list(list(json)) */ = row[3]
		if(extra[h])
			timers = (timers ? timers.Copy() : list()) + extra[h]
		movables += list(list(row[1], row[2], timers))
	var/list/coords /*: list(num|list(num)|null) */ = exterior_page_key_coords(S.key)
	return list(
		"format" = EXTERIOR_DISK_FORMAT,
		"space" = space_id,
		"generator" = S.generator,
		"seed" = S.seed,
		"key" = S.key,
		"px" = wide_text(coords[1]),
		"py" = wide_text(coords[2]),
		"deck" = S.deck,
		"page_size" = page_size,
		"saved_min" = disk_now(),
		"group" = S.group,
		"cells" = cells,
		"turf_timers" = turf_timers,
		"movables" = movables,
		"kept" = S.kept,
	)

/// Writes save S to its page's file (save_done()). With anything kept in memory only, the file still holds the rest, and S stays the copy
/// of record. A record past EXTERIOR_DISK_FILE_MAX, or a failed write, leaves S in memory only (S.unwritten; logged, counted; a failed one is
/// retried by disk_retry_writes(), and both count toward the back-pressure of disk_pressure_refusal()). TRUE when written.
/datum/exterior_route/proc/disk_write(datum/exterior_page_save/S) as num
	var/started = TICK_USAGE
	var/list/record /*: list(text = json) */ = disk_record(S)
	var/text = json_encode(record)
	var/bytes = length(text)
	if(bytes > EXTERIOR_DISK_FILE_MAX)
		GLOB.exterior_disk_write_failures++
		S.unwritten = EXTERIOR_UNWRITTEN_CAPPED
		log_mapping("exterior: WARNING page [S.key]'s record is [bytes] bytes, past [EXTERIOR_DISK_FILE_MAX]: not written, its save stays in memory only; write failure [GLOB.exterior_disk_write_failures]; [disk_unwritten()] save(s) unwritten")
		S.on_disk = FALSE
		return FALSE
	var/path = disk_path(S.key)
	var/error = rustg_file_write(text, path)
	var/ms = TICK_USAGE_TO_MS(started)
	GLOB.exterior_disk_ms += ms
	if(length(error))
		GLOB.exterior_disk_write_failures++
		S.unwritten = EXTERIOR_UNWRITTEN_FAILED
		log_mapping("exterior: WARNING page [S.key] was not written to [path]: [error]; its save stays in memory only and the write is retried in [EXTERIOR_WRITE_RETRY_DELAY / (1 SECONDS)] s; write failure [GLOB.exterior_disk_write_failures]; [disk_unwritten()] save(s) unwritten")
		S.on_disk = FALSE
		after_unique(src, EXTERIOR_WRITE_RETRY_DELAY, PROC_REF(disk_retry_writes))
		return FALSE
	if(S.unwritten)
		GLOB.exterior_disk_rewrites++
		log_mapping("exterior: page [S.key] written on a retry after its write failed; rewrite [GLOB.exterior_disk_rewrites]")
	S.unwritten = null
	var/list/old /*: list(num) */ = disk_index[S.key]
	if(old)
		disk_total -= old[1]
		disk_index.Remove(S.key) // written again: the newest
	disk_index[S.key] = list(bytes, record["saved_min"])
	disk_total += bytes
	disk_index_dirty = TRUE
	S.on_disk = !length(S.kept)
	GLOB.exterior_disk_writes++
	GLOB.exterior_disk_bytes_written += bytes
	log_mapping("exterior: page [S.key] written to [path]: [bytes] bytes, [length(record["cells"])] cell(s), [length(record["movables"])] movable(s), [length(record["turf_timers"])] turf timer(s)[length(S.kept) ? ", [length(S.kept)] thing(s) kept in memory only" : ""]; [round(ms, 0.01)] ms; [length(disk_index)] file(s), [disk_total] bytes; write [GLOB.exterior_disk_writes]")
	disk_index_later()
	disk_enforce()
	disk_trim_memory()
	return TRUE

/// Drops from memory the oldest saves their files hold while more than memory_saves_budget saves are in memory (never one a page or a joined
/// group is waiting on). Returns how many it dropped.
/datum/exterior_route/proc/disk_trim_memory() as num
	. = 0
	if(isnull(memory_saves_budget))
		return
	for(var/datum/exterior_page_save/S as anything in saves?.Copy())
		if(length(saves) <= memory_saves_budget)
			return
		if(!S.on_disk || !S.complete || page_by_key(S.key))
			continue
		var/waited_on = FALSE
		for(var/member in S.group)
			if(member != S.key && page_by_key(member))
				waited_on = TRUE
				break
		if(waited_on)
			continue
		discard_save(S, "more than [memory_saves_budget] saves in memory: its file holds it")
		.++

/// How many saves in memory could not be written (failed or capped).
/datum/exterior_route/proc/disk_unwritten() as num
	. = 0
	for(var/datum/exterior_page_save/S as anything in saves)
		if(S.unwritten)
			.++

/// Why a request for page `key` must wait for the disk, or null (request_page(), before anything is leased): the route writes files, the page
/// has no save in memory (restoring one frees memory, so it is always allowed), and unwritten_saves_budget saves could not be written.
/datum/exterior_route/proc/disk_pressure_refusal(key as text) as text|null
	if(!disk_root || isnull(unwritten_saves_budget) || save_of(key))
		return null
	var/unwritten = disk_unwritten()
	if(unwritten < unwritten_saves_budget)
		return null
	return "[unwritten] save(s) in memory could not be written to disk (budget [unwritten_saves_budget]): no page is made or read until writes succeed or saves leave"

/// Writes again every save whose write failed (a timer, every EXTERIOR_WRITE_RETRY_DELAY while any is left). When the unwritten saves fall
/// below unwritten_saves_budget the requests refused meanwhile are asked again (retry_refused()). Returns how many it wrote.
/datum/exterior_route/proc/disk_retry_writes() as num
	. = 0
	if(!live || !disk_root)
		return
	var/failed = 0
	for(var/datum/exterior_page_save/S as anything in saves?.Copy())
		if(S.unwritten != EXTERIOR_UNWRITTEN_FAILED || QDELETED(S))
			continue
		// disk_write() re-arms this retry on a failure.
		if(disk_write(S))
			.++
		else
			failed++
	var/unwritten = disk_unwritten()
	log_mapping("exterior: retried the failed page writes of [space_id]: [.] written, [failed] failed again; [unwritten] save(s) unwritten (budget [isnull(unwritten_saves_budget) ? "none" : unwritten_saves_budget])")
	if(. && (isnull(unwritten_saves_budget) || unwritten < unwritten_saves_budget))
		retry_refused()

// ---- Reading ----

/// Why `record` is no save of page P, or null. Another format is "format" (discarded, not a failure).
/datum/exterior_route/proc/disk_record_refusal(list/record /*: list(text = json) */, datum/exterior_page/P) as text|null
	if(!islist(record))
		return "it is not a JSON record (corrupt)"
	if(record["format"] != EXTERIOR_DISK_FORMAT)
		return "format"
	if(record["space"] != space_id)
		return "it is of space [record["space"]], not [space_id]"
	if(record["key"] != P.key || record["px"] != wide_text(P.px) || record["py"] != wide_text(P.py) || record["deck"] != P.deck)
		return "it names page [record["key"]], not [P.key]"
	if(record["page_size"] != page_size)
		return "its pages are of [record["page_size"]] cells, the route's of [page_size]"
	if(!islist(record["cells"]) || !islist(record["movables"]) || !islist(record["turf_timers"]))
		return "its cells, movables or timers are missing (corrupt)"
	return null

/// Reads page P's file into a new save (registered as the page's): its cells, its turfs' timers, and its movables' records to make
/// (S.load_rows, made by the restore's first phase). Null when the file failed: logged, counted, deleted, and the page is made from its seed.
/datum/exterior_route/proc/disk_load(datum/exterior_page/P) as /datum/exterior_page_save
	var/started = TICK_USAGE
	var/path = disk_path(P.key)
	if(!rustg_file_exists(path))
		log_mapping("exterior: page [P.key]'s file [path] is gone: it is made from its seed")
		disk_forget(P.key, "its file is gone")
		return null
	var/text = rustg_file_read(path)
	GLOB.exterior_disk_reads++
	GLOB.exterior_disk_bytes_read += length(text)
	var/list/record = length(text) <= EXTERIOR_DISK_FILE_MAX ? try_parse_json(text) : null
	var/refusal = disk_record_refusal(record, P)
	if(refusal == "format")
		GLOB.exterior_disk_discarded++
		log_mapping("exterior: page [P.key]'s file is of format [record["format"]], not [EXTERIOR_DISK_FORMAT]: discarded, the page is made from its seed; discarded [GLOB.exterior_disk_discarded]")
		disk_forget(P.key, "another format")
		return null
	if(refusal)
		GLOB.exterior_disk_failed_loads++
		log_mapping("exterior: FAILED to load page [P.key] from [path] ([length(text)] bytes): [refusal]; the file is deleted and the page made from its seed; failed load [GLOB.exterior_disk_failed_loads]")
		disk_forget(P.key, "a failed load")
		return null
	var/datum/exterior_page_save/S = new
	S.key = P.key
	S.px = P.px
	S.py = P.py
	S.deck = P.deck
	S.seed = num_or_null(record["seed"]) || 0
	S.generator = num_or_null(record["generator"]) || 0
	var/list/group = record["group"]
	if(islist(group) && length(group) > 1)
		S.group = group.Copy()
	var/dropped = 0
	var/list/cells /*: list(num|text|path|list(num|text|path)|null) */ = list()
	for(var/list/row in record["cells"])
		var/made = length(row) == 6 && isnum(row[1]) ? text2type(row[2]) : null
		if(!ispath(made, /turf) || row[1] < 1 || row[1] > page_size * page_size)
			dropped++
			continue
		var/area_type = istext(row[3]) ? text2type(row[3]) : null
		cells += list(row[1], made, 0, area_type, disk_decode(row[4]), isnum(row[5]) ? row[5] : 0, disk_decode(row[6]))
		S.changed++
	if(length(cells))
		S.cells = cells
	for(var/list/row in record["turf_timers"])
		var/list/timer /*: list(num|text|path|list(json|path)|null) */ = length(row) == 2 ? disk_decode_timer(row[2]) : null
		if(!timer || !isnum(row[1]))
			dropped++
			continue
		if(!S.turf_timers)
			S.turf_timers = alist()
		var/list/at_cell = S.turf_timers[row[1]]
		if(!at_cell)
			at_cell = list()
			S.turf_timers[row[1]] = at_cell
		at_cell += list(timer)
		S.timers++
	for(var/list/row in record["movables"])
		if(length(row) != 3 || !isnum(row[1]) || !islist(row[2]))
			dropped++
			continue
		LAZYADD(S.load_rows, list(row))
	S.bytes = length(text)
	S.complete = TRUE
	S.on_disk = TRUE
	rel_add(src, nameof(saves), S)
	if(!save_handles)
		save_handles = alist()
	save_handles[P.key] = handle_of(S)
	STAMP(S, saved_at, FALSE)
	var/ms = TICK_USAGE_TO_MS(started)
	GLOB.exterior_disk_ms += ms
	log_mapping("exterior: page [P.key] read from [path]: [length(text)] bytes, [S.changed] cell(s), [length(S.load_rows)] movable(s) to make, [S.timers] turf timer(s)[dropped ? ", [dropped] unreadable row(s) dropped (logged)" : ""], written [disk_now() - (isnum(record["saved_min"]) ? record["saved_min"] : disk_now())] minute(s) ago; [round(ms, 0.01)] ms; read [GLOB.exterior_disk_reads]")
	return S

/// A timer row of a file read back as carried_timers() wrote it, or null when it is not one (or its handler no longer exists).
/datum/exterior_route/proc/disk_decode_timer(list/row /*: list(json) */) as /list /*returns: list(num|text|path|list(json|path)|null)*/
	if(!islist(row) || (length(row) != 6 && length(row) != 7) || !isnum(row[1]))
		return null
	var/handler = row[2]
	if(islist(handler))
		var/list/wrapped = handler
		handler = declared_proc_path(wrapped["#proc"])
		if(!handler)
			return null
	else if(!istext(handler))
		return null
	var/list/arguments = islist(row[3]) ? disk_decode(row[3]) : null
	return list(row[1], handler, arguments, row[4], isnum(row[5]) ? row[5] : CLOCK_OWN, !!row[6])

/// Makes one movable of a save read from its file (restore_step()'s EXTERIOR_WORK_LOAD): from its blob, set aside into S on its cell, its timers
/// and those of what it holds re-armed on the same things (each row's child id: disk_child()) with the time they had left, then paused with it
/// (own-clock timers stop, world-clock calls are held until it is back). One that fails is logged and counted.
/datum/exterior_route/proc/disk_materialize(datum/exterior_page/P, datum/exterior_page_save/S, list/row /*: list(json) */) as null
	var/list/blob = row[2]
	if(!isnull(blob["#respawn"]))
		disk_respawn(P, S, row)
		return
	var/list/errors /*: list(text) */ = list()
	var/atom/movable/AM = state_materialize(row[2], null, STATE_FULL, errors)
	if(!istype(AM))
		GLOB.exterior_disk_failed_loads++
		log_mapping("exterior: FAILED to make a movable of page [P.key] from its file: [jointext(errors, "; ")]; failed load [GLOB.exterior_disk_failed_loads]")
		return
	if(AM.loc)
		AM.moveToNullspace()
	rel_add(S, nameof(/datum/exterior_page_save::parked), AM)
	if(!S.parked_cells)
		S.parked_cells = alist()
	S.parked_cells[handle_of(AM)] = row[1]
	var/armed = 0
	for(var/list/encoded in row[3])
		var/list/timer /*: list(num|text|path|list(json|path)|null) */ = disk_decode_timer(encoded)
		if(!timer)
			continue
		var/child = length(encoded) >= 7 && istext(encoded[7]) ? encoded[7] : ""
		var/atom/movable/target = disk_child(AM, child)
		if(!target)
			log_mapping("exterior: a timer ([timer[2]]) of child [child] of [global.log_info_line(AM)] on page [P.key] has no thing to go on in the remade object: dropped")
			continue
		armed += rearm_timers(target, list(timer))
	// Paused after the timers are armed, so a thing that had no scheduler record before its timer is suspended too.
	S.timers += suspend_tree(AM)
	if(length(errors) || armed != length(row[3]))
		log_mapping("exterior: [global.log_info_line(AM)] of page [P.key] made from its file with [length(errors)] error(s) ([jointext(errors, "; ")]), [armed] of [length(row[3])] timer(s) re-armed")

// ---- Stopping ----

/// Saves every page that may leave to its file, at once (the route stops, the world shuts down), and drops from memory the saves whose files
/// hold all of them (their things were written; they are deleted here). Then the index is written. Returns how many saves it dropped.
/datum/exterior_route/proc/disk_persist_all(why as text) as num
	. = 0
	if(!disk_root || !live)
		return
	settle_all_work(why)
	var/stayed = 0
	for(var/datum/exterior_page/P as anything in pages?.Copy())
		if(P.state != EXTERIOR_PAGE_RESIDENT || P.platform)
			continue
		if(!evict_page(P, why, TRUE))
			stayed++
	settle_all_work(why)
	for(var/datum/exterior_page_save/S as anything in saves?.Copy())
		if(!S.on_disk)
			continue
		discard_save(S, "[why]: its file holds it")
		.++
	disk_index_dirty = TRUE
	disk_index_flush()
	log_mapping("exterior: the route of [space_id] persisted ([why]): [.] save(s) in their files and dropped from memory, [length(saves)] kept in memory (not all written), [stayed] page(s) that could not leave; [length(disk_index)] file(s), [disk_total] bytes")
