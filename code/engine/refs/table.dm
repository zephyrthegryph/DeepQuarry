// Ownership tables (doc/rewrite/ownership.md): one per type, built from the owned() entries of its capabilities and the relation entries of its
// CAPABILITIES block (owns_one, owns_many, ref_one, ref_many, links, slot) the first time an instance asks, cached in the `own_table` shared cache.

// ---------------------------------------------------------------- declaring

/// The (successor var, successor's var) of an OWN_HAND_OVER entry, or null: only an entry that declares one carries the tenth slot.
/proc/own_entry_successor(list/entry /*: tuple(num, num|text|/proc, text|null, num|null, num, null, num, null, path|null)|tuple(num, num|text|/proc, text|null, num|null, num, null, num, null, path|null, tuple(text, text)) */) as /list /*returns: tuple(text, text)*/
	return length(entry) >= OWNE_TO ? entry[OWNE_TO] : null

/// One declaration entry, made by owns()/shares()/proto()/rel_one()/rel_many()/rel_key(). Shared
/// per type (never write one after it is returned).
/datum/own_entry
	/// The declared var (null for rel_key()).
	var/var_name as text|null
	/// The table entry list(kind, arg, partner, extra, is_list, watch, other_deleted, on_unlink), or
	/// null for an annotation-only entry.
	var/list/entry //: tuple(num, num|text|/proc|null, text|null, num|tuple(path, text)|null, num, list(text|/datum/native_read)|null, num|null, text|/proc|null, path|null)|tuple(num, num|text|/proc, text|null, num|null, num, null, num, null, path|null, tuple(text, text))|tuple(num, num, text|null, tuple(path, text)|null, num, list(text|/datum/native_read)|null, num, text|/proc|null, path|null, null, null, num)|null
	var/keep_after_destroy = FALSE as num
	var/pool_reset = FALSE as num
	var/forward = FALSE as num
	/// rel_key(): instances are keyed targets found through this var.
	var/keyed_key //: text|null
	/// The starting occupant (owns()/rel_one()/rel_many(starts =)): a type path, a list of paths (or
	/// list(path = count)) for a list var, or the name of a var holding either. Null: none.
	var/starts //: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null

/// Interned: an identical declaration made anywhere in the tree (an ancestor's declaration that every
/// subtype's per-type list repeats, such as /atom's light_sources and heat_subs) is ONE datum and one
/// entry list, not one per type. Entries are read-only after they are returned, so sharing them is safe.
/proc/_own_entry(var_name as text, list/entry /*: tuple(num, num|text|/proc|null, text|null, num|tuple(path, text)|null, num, list(text|/datum/native_read)|null, num|null, text|/proc|null, path|null)|tuple(num, num|text|/proc, text|null, num|null, num, null, num, null, path|null, tuple(text, text))|tuple(num, num, text|null, tuple(path, text)|null, num, list(text|/datum/native_read)|null, num, text|/proc|null, path|null, null, null, num)|null */, keep_after_destroy as num, pool_reset as num, forward as num, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */) as /datum/own_entry
	var/static/list/interned = list()
	var/list/parts /*: list(null|text) */ = list("[var_name]", "[!!keep_after_destroy][!!pool_reset][!!forward]", starts_signature(starts))
	for(var/value in entry) // flat: numbers, text, paths, null, and flat lists (extra, watch)
		parts += islist(value) ? "\[[jointext(value, ",")]\]" : "[value]"
	// A list of starting occupants (list(path = count)) is not keyed here: such an entry is never shared.
	var/key = islist(starts) ? null : jointext(parts, "|")
	var/datum/own_entry/E = key && interned[key]
	if(E)
		return E
	E = new
	E.var_name = var_name
	E.entry = entry
	E.keep_after_destroy = !!keep_after_destroy
	E.pool_reset = !!pool_reset
	E.forward = !!forward
	E.starts = starts
	if(key)
		interned[key] = E
	return E

/**
 * Owns: the holder owns var_name's value(s) (one, a list, or assoc values) and tears them down.
 *
 * - `policy`: OWN_DELETE (the default: destroyed with the holder), OWN_SPILL (a movable drops to
 *   the holder's drop location), OWN_CONTAINED (a movable in the holder's contents; its ledger slot
 *   decides) or OWN_KEEP (released, left alone: the value outlives the holder).
 *   `policy = OWN_NONE` with only annotations declares no kind (plain data a pool resets).
 * - `policy_proc`: PROC_REF(name) / TYPE_PROC_REF(type, name) of a holder proc returning the policy
 *   at teardown (instead of `policy`).
 * - `if_var` / `else_policy`: `policy` while the holder's var `if_var` (a nameof()) is true, else
 *   `else_policy`.
 * - `successor` / `successor_var`: where OWN_HAND_OVER sends the value: `successor` (a nameof()) is the holder's var that names the successor, `successor_var` (a nameof()) the
 *   successor's var that takes it. `owns(nameof(cell), policy = OWN_HAND_OVER, successor = nameof(wreck), successor_var = nameof(wreck.crowbar_salvage))`; with if_var the hand-over
 *   is conditional (`if_var = nameof(wrecked)`, `else_policy = OWN_DELETE`). A successor that was never made (the var is empty) means the value is deleted.
 * - Annotations: `keep_after_destroy` (the leak check skips the var), `pool_reset`
 *   (pool_release() resets it to its initial value), `forward` (replace_with() carries it to the
 *   successor: an owned value moves, a relation re-links, anything else is copied).
 * - `is_list`: the var is a list (owns_many); own_move()/own_transfer() then add to it even while it is null.
 * - `starts`: the starting occupant, made at init (own_init_starts()): a type path, a list of paths or
 *   list(path = count) for a list var, or nameof() a var holding either (`starts = nameof(cell_type)`,
 *   so a map or subtype override of that var picks the type). The var itself wins: a mapped path in it
 *   is made instead, an instance in it makes nothing. A PROC_REF decides everything: it is called with the var's current value and
 *   returns what the var starts with (a type, a list of types, instances it made, or key = instance for an associative owns_many).
 */
/proc/owns(var_name as text, policy = OWN_DELETE as num, policy_proc /*: /proc|text */ = null, if_var /*: text */ = null, else_policy = OWN_DELETE as num, keep_after_destroy = FALSE as num, pool_reset = FALSE as num, forward = FALSE as num, type /*: path */ = null, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null, is_list = FALSE as num, successor /*: text */ = null, successor_var /*: text */ = null) as /datum/own_entry
	if(policy == OWN_PRIVATE_COPY)
		if(!isnull(starts))
			CRASH("owns([var_name]): OWN_PRIVATE_COPY holds a prototype or a private copy of one; it has no starting occupant")
		return proto(var_name, keep_after_destroy, pool_reset, forward)
	var/list/entry = null
	if(policy_proc)
		entry = list(OWNK_OWN, policy_proc, null, null, FALSE, null, CLEAR, null, null)
	else if(if_var)
		entry = list(OWNK_OWN, isnull(policy) ? OWN_DELETE : policy, if_var, isnull(else_policy) ? OWN_DELETE : else_policy, FALSE, null, CLEAR, null, null)
	else if(policy == OWN_NONE && !isnull(starts))
		CRASH("owns([var_name]): a starting occupant needs a kind (owns_one / owns_many), not policy = OWN_NONE")
	else if(policy != OWN_NONE)
		entry = list(OWNK_OWN, policy, null, null, FALSE, null, CLEAR, null, null)
	if(entry && type)
		entry[OWNE_TYPE] = type
	if(entry && (successor || successor_var))
		if(!successor || !successor_var)
			CRASH("owns([var_name]): successor = and successor_var = go together (the holder's var naming the successor, and the successor's var that takes the value)")
		entry.len = OWNE_TO // the tenth slot is only there for an entry that hands over (own_entry_successor())
		entry[OWNE_TO] = list(successor, successor_var)
	if(entry && is_list) // owns_many: own_move()/own_transfer() add to a list that is still null instead of storing the value as a scalar
		entry[OWNE_LIST] = TRUE
	return _own_entry(var_name, entry, keep_after_destroy, pool_reset, forward, starts)

// There is no shares(): a var holding a registered singleton, a DEF or another flyweight is declared by its type
// (`var/datum/sys_periodic_def/while_def`). A registry type (REGISTRY_TYPE) or a flyweight type (flyweight_types(),
// ownership/flyweight.dm) needs no declaration: the ownership lint and the destroy leak check skip it.

/// The OWN_PRIVATE_COPY entry (rel_one/owns(policy = OWN_PRIVATE_COPY)): var_name holds a registered prototype or a
/// private copy the holder owns (proto_private / proto_set). Teardown deletes private copies only. Internal: write
/// `rel_one(nameof(v), kind = RELK_OWNED, policy = OWN_PRIVATE_COPY)`.
/proc/proto(var_name as text, keep_after_destroy = FALSE as num, pool_reset = FALSE as num, forward = FALSE as num) as /datum/own_entry
	return _own_entry(var_name, list(OWNK_PROTO, null, null, null, FALSE, null, CLEAR, null, null), keep_after_destroy, pool_reset, forward)

/**
 * A single relation view: var_name names at most one entity, cleared when it dies.
 *
 * - `back`: two-sided. `nameof(/other/type::var)`, the other end's var naming us back (single or
 *   a list; the other type declares its end too). One rel_link() writes both sides; a single end is
 *   exclusive (linking a new partner unlinks the old one on both sides). Never write the other side.
 * - `other_deleted`: CLEAR (the default: the view drops it) or DELETE_ME (the holder is deleted too).
 * - `on_unlink`: PROC_REF(x), a holder proc called as x(other) whenever a link on this var goes
 *   (unlinked, replaced, or the other end died). Not called on a holder being destroyed.
 * - `keyed` + `keyed_target`: auto-linked by id. When the holder or a `keyed_target` instance
 *   materializes, the view links to the targets whose key (their rel_key() var) equals the
 *   holder's var `keyed`.
 * - `watch`: list(nameof(/target/type::var), ...), the target vars the holder's reactive procs
 *   (draw, should_run, hidden_verbs, tgui_data, needs procs) read. While linked, a state_changed() of the
 *   target (every TRACKED setter raises one) marks the holder changed too.
 */
/proc/rel_one(var_name as text, type /*: path */ = null, kind = null as num, back = null as text, other_deleted = CLEAR as num, on_unlink /*: /proc|text */ = null, keyed /*: text */ = null, keyed_target /*: path */ = null, list/watch /*: list(text|/datum/native_read) */ = null, keep_after_destroy = FALSE as num, pool_reset = FALSE as num, forward = FALSE as num, policy = OWN_DELETE as num, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null) as /datum/own_entry
	return _rel_kind_decl(var_name, FALSE, type, kind, back, other_deleted, on_unlink, keyed, keyed_target, watch, keep_after_destroy, pool_reset, forward, policy, starts)

/// A list relation view: var_name lists any number of entities, each dropped when it dies. The
/// options are rel_one()'s; with `back` naming this same var the membership is symmetric (linking
/// A to B lists each in the other's var).
/proc/rel_many(var_name as text, type /*: path */ = null, kind = null as num, back = null as text, other_deleted = CLEAR as num, on_unlink /*: /proc|text */ = null, keyed /*: text */ = null, keyed_target /*: path */ = null, list/watch /*: list(text|/datum/native_read) */ = null, keep_after_destroy = FALSE as num, pool_reset = FALSE as num, forward = FALSE as num, policy = OWN_DELETE as num, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null) as /datum/own_entry
	return _rel_kind_decl(var_name, TRUE, type, kind, back, other_deleted, on_unlink, keyed, keyed_target, watch, keep_after_destroy, pool_reset, forward, policy, starts)

/**
 * rel_one() / rel_many() with the declared kind. `type` is the type of what the var holds (a path; null: untyped).
 * Every accessor write checks it (own_type_ok()): a value that is not null or an istype() of it is refused and reported. `kind`:
 *   RELK_REF     a plain reference, cleared when the other end dies (the default);
 *   RELK_PAIRED  both ends name each other: needs back =, and one rel_link() writes both sides;
 *   RELK_OWNED   the holder owns the value(s) and deletes them with itself (owns()); `policy` is owns()'s
 *                (OWN_DELETE, or OWN_SPILL for a part that drops out when the holder is destroyed, or
 *                OWN_PRIVATE_COPY for a var holding a registered prototype or a private copy of one), and
 *                `starts` its starting occupant (owns(starts =)):
 *                  rel_one(nameof(cell), /obj/item/cell, kind = RELK_OWNED, policy = OWN_SPILL, starts = nameof(cell_type))
 * Giving back = without a kind means RELK_PAIRED. Every write of a view publishes both ends.
 */
/proc/_rel_kind_decl(var_name as text, is_list as num, type /*: path */, kind as num, back as text, other_deleted as num, on_unlink /*: /proc|text */, keyed /*: text */, keyed_target /*: path */, list/watch /*: list(text|/datum/native_read) */, keep_after_destroy as num, pool_reset as num, forward as num, policy = OWN_DELETE as num, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null) as /datum/own_entry
	if(isnull(kind))
		kind = back ? RELK_PAIRED : RELK_REF
	if(!isnull(starts) && kind != RELK_OWNED)
		CRASH("rel_one/rel_many([var_name]): starts = is only for RELK_OWNED (a starting occupant is owned)")
	switch(kind)
		if(RELK_OWNED)
			return owns(var_name, policy = policy, keep_after_destroy = keep_after_destroy, pool_reset = pool_reset, forward = forward, type = type, starts = starts)
		if(RELK_PAIRED)
			if(!back)
				CRASH("rel_one/rel_many([var_name]): RELK_PAIRED needs back = nameof(/other/type::var)")
		if(RELK_REF)
			if(back)
				CRASH("rel_one/rel_many([var_name]): back = is only for RELK_PAIRED")
		else
			CRASH("rel_one/rel_many([var_name]): kind [kind] is not RELK_REF, RELK_PAIRED or RELK_OWNED")
	return _rel_decl(var_name, is_list, type, back, other_deleted, on_unlink, keyed, keyed_target, watch, keep_after_destroy, pool_reset, forward)

/// A keyed target: instances of this type are found by keyed relations (rel_one/rel_many with
/// `keyed_target =` this type) through their var `key_var`.
/proc/rel_key(key_var /*: text */) as /datum/own_entry
	var/datum/own_entry/E = new
	E.keyed_key = key_var
	return E

/proc/_rel_decl(var_name as text, is_list as num, type /*: path */, back as text, other_deleted as num, on_unlink /*: /proc|text */, keyed /*: text */, keyed_target /*: path */, list/watch /*: list(text|/datum/native_read) */, keep_after_destroy as num, pool_reset as num, forward as num, unindexed = FALSE as num) as /datum/own_entry
	var/shape = RELS_PLAIN
	if(back)
		shape = (is_list && back == var_name) ? RELS_SYMMETRIC : RELS_PAIR
	var/extra = null
	if(keyed_target)
		if(!keyed)
			CRASH("rel_one/rel_many([var_name]): keyed_target needs keyed = nameof(our key var)")
		extra = list(keyed_target, keyed)
	var/list/entry = list(OWNK_REL, shape, back, extra, !!is_list, length(watch) ? watch.Copy() : null, other_deleted || CLEAR, on_unlink, type)
	if(unindexed)
		entry.len = OWNE_UNINDEXED
		entry[OWNE_UNINDEXED] = TRUE
	return _own_entry(var_name, entry, keep_after_destroy, pool_reset, forward)

/// The declarations collected from one type's capabilities and its CAPABILITIES relation entries.
/datum/own_decls
	/// var name -> entry list(kind, arg, partner, extra, is_list, watch, other_deleted, on_unlink)
	var/list/entries = list() /* ALLOW(instance_list): one per declaring type, always filled by the collector and handed to the table */ //: list(text = tuple(num, num|text|/proc|null, text|null, num|tuple(path, text)|null, num, list(text|/datum/native_read)|null, num|null, text|/proc|null, path|null)|tuple(num, num|text|/proc, text|null, num|null, num, null, num, null, path|null, tuple(text, text))|tuple(num, num, text|null, tuple(path, text)|null, num, list(text|/datum/native_read)|null, num, text|/proc|null, path|null, null, null, num))
	/// "var: ..." lines for a var declared with two kinds across the hierarchy.
	var/list/conflicts //: list(text)
	/// Annotations: keep_after_destroy / pool_reset / forward var names.
	var/list/keep //: list(text)
	var/list/pool_reset //: list(text)
	var/list/forward //: list(text)
	/// rel_key(): instances are keyed targets found through `key`.
	var/keyed_key //: text|null
	/// var name -> starting occupant spec (owns(starts =)); a later declaration (a subtype's) replaces an earlier one.
	var/list/starts //: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null)

/// Records one declaration. One kind per var across the hierarchy: a subtype may change an own
/// policy or a relation's options, never the kind. A conflict is reported when the table is built.
/datum/own_decls/proc/add(datum/own_entry/E) as null
	if(!istype(E))
		LAZYADD(conflicts, "[E]: not an owns()/shares()/proto()/rel_one()/rel_many()/rel_key() entry")
		return
	if(E.keyed_key)
		keyed_key = E.keyed_key
		return
	var/var_name = E.var_name
	if(E.keep_after_destroy)
		LAZYOR(keep, var_name)
	if(E.pool_reset)
		LAZYOR(pool_reset, var_name)
	if(E.forward)
		LAZYOR(forward, var_name)
	if(!isnull(E.starts))
		LAZYSET(starts, var_name, E.starts)
	var/list/entry = E.entry
	if(!entry)
		return
	var/list/old = entries[var_name]
	if(old && old[OWNE_KIND] != entry[OWNE_KIND])
		var/log_line = "[var_name]: declared [own_kind_name(old[OWNE_KIND])] by an ancestor and [own_kind_name(entry[OWNE_KIND])] here"
		LAZYADD(conflicts, log_line)
	entries[var_name] = entry

/proc/own_kind_name(kind as num) as text
	switch(kind)
		if(OWNK_OWN)
			return "OWN"
		if(OWNK_SHARED)
			return "SHARED"
		if(OWNK_PROTO)
			return "PROTO"
		if(OWNK_REL)
			return "REL"
		if(OWNK_WEAK)
			return "WEAK"
	return "?[kind]"

/// One type's ownership table. Read-only after build.
/datum/own_table
	var/owner_type //: path|null
	/// Resolved after link refinement. Only singular fields with a shorter structural path.
	var/list/write_paths //: list(text = num)
	/// var name -> entry
	var/list/entries //: list(text = tuple(num, num|text|/proc|null, text|null, num|tuple(path, text)|null, num, list(text|/datum/native_read)|null, num|null, text|/proc|null, path|null)|tuple(num, num|text|/proc, text|null, num|null, num, null, num, null, path|null, tuple(text, text))|tuple(num, num, text, null, num, null, num, text|null, path|null, null, num)|tuple(num, num, text|null, tuple(path, text)|null, num, list(text|/datum/native_read)|null, num, text|/proc|null, path|null, null, null, num))
	/// Var names by kind, in declaration order.
	var/list/own_vars //: list(text)
	var/list/ref_vars //: list(text)
	var/list/proto_vars //: list(text)
	var/list/shared_vars //: list(text)
	/// Keyed relation var names.
	var/list/keyed_vars //: list(text)
	/// keep_after_destroy names.
	var/list/keep_vars //: list(text)
	/// TRUE when the type declares nothing to tear down (the fast path).
	var/empty = TRUE as num
	/// TRUE when materialize/dematerialize has keyed-link work (keyed views, or a keyed target).
	var/materialize_work = FALSE as num
	/// forward-annotated var names (rel_forward_state()), or null.
	var/list/forward_vars //: list(text)
	/// The key var when instances are keyed targets (rel_key()), or null.
	var/keyed_key //: text|null
	/// REL vars declared with watch =, or null.
	var/list/watch_vars //: list(text)
	/// var name -> starting occupant spec (owns(starts =)), made by own_init_starts() at init, or null.
	var/list/start_vars //: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null)
	/// var name -> list(var = value) applied to each starting occupant once built (owns_*(starts_set =)), or null.
	var/list/start_sets //: list(text = list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)))
	/// var name -> PROC_REF the holder runs with an occupant that left the var (owns_*(on_lost =)), or null.
	var/list/lost_handlers //: list(text = text|path)
	/// var name -> TRUE for the starting occupants built before the Initialize() chain runs (owns_*(early = TRUE)), or null.
	var/list/early_vars //: list(text = num)
	/// ENGINE_HOOK_*: the engine work the type's compiled declarations (code/engine/declare) ask for at init, or 0.
	var/engine_hooks = 0 as num

/// D's ownership table (never null).
/proc/own_table_of(datum/D) as /datum/own_table
	// The release fast path in every build: this runs several times per atom at boot (~850k calls
	// on Southern Cross), and the test-build guard only verifies list values (a table is a datum)
	// and keys that are not type paths (this one always is).
	return _CACHED_KEY_FAST(own_table, D.type, D)

DECLARE_SHARED_CACHE(own_table, GLOBAL_PROC_REF(build_own_table), SC_NEVER) //: list(path = /datum/own_table)

/proc/build_own_table(datum/D) as /datum/own_table
	var/datum/own_table/T = new
	T.owner_type = D.type
	var/datum/own_decls/decl = new
	// Capabilities contribute first (a slot owns its var); the type's own lists come after.
	BOOT_PHASE_BEGIN(bp_caps)
	if(isatom(D))
		for(var/datum/capability/C as anything in caps_of(D))
			for(var/datum/own_entry/E as anything in C.owned())
				decl.add(E)
	BOOT_PHASE_END(bp_caps, "own_table build: caps_of and owned()", D)
	// The engine's declarations: the relation entries of the type's CAPABILITIES lists (code/engine/declare/relations.dm).
	BOOT_PHASE_BEGIN(bp_tbl)
	var/datum/type_table/own_source = table_of(D)
	BOOT_PHASE_END(bp_tbl, "own_table build: table_of", D)
	for(var/datum/own_entry/E as anything in table_own_entries(own_source))
		decl.add(E)
	for(var/line in decl.conflicts)
		OWN_REPORT("[D.type]: one kind per var: [line]")
	T.entries = decl.entries
	for(var/var_name in T.entries)
		var/list/entry = T.entries[var_name]
		if(!(var_name in D.vars))
			OWN_REPORT("[D.type] declares [own_kind_name(entry[OWNE_KIND])] var '[var_name]', which it doesn't have")
			continue
		// rel_*() dispatches OWN, then LIST_STATE, then the relation view: a var declared in two of those tables has an undefined winner. Logged, never fatal.
		if(list_state_of(D, var_name))
			log_world("REL OVERLAP: [D.type].[var_name] is declared [own_kind_name(entry[OWNE_KIND])] and LIST_STATE; rel_*() will use the ownership declaration and ignore the LIST_STATE one")
		switch(entry[OWNE_KIND])
			if(OWNK_OWN)
				LAZYADD(T.own_vars, var_name)
			if(OWNK_REL)
				LAZYADD(T.ref_vars, var_name)
				if(entry[OWNE_EXTRA])
					LAZYADD(T.keyed_vars, var_name)
				if(entry[OWNE_WATCH])
					LAZYADD(T.watch_vars, var_name)
			if(OWNK_PROTO)
				LAZYADD(T.proto_vars, var_name)
			if(OWNK_SHARED)
				LAZYADD(T.shared_vars, var_name)
	BOOT_PHASE_BEGIN(bp_links)
	link_entries_for(decl, D, T)
	BOOT_PHASE_END(bp_links, "own_table build: link_entries_for", D)
	T.engine_hooks = table_hook_flags_cached(table_of(D))
	T.keep_vars = decl.keep
	T.forward_vars = decl.forward
	T.keyed_key = decl.keyed_key
	var/list/reference_starts
	for(var/datum/entry/E as anything in table_start_entries(table_of(D)))
		if(E.kind == ENTRY_REF_ONE && !isnull(E.args["starts"]))
			LAZYOR(reference_starts, E.args["var"])
	for(var/var_name in decl.starts)
		if(!(var_name in D.vars))
			OWN_REPORT("[D.type] declares a starting occupant for var '[var_name]', which it doesn't have")
			continue
		var/list/start_entry = T.entries[var_name]
		if(start_entry && start_entry[OWNE_KIND] != OWNK_OWN && !(start_entry[OWNE_KIND] == OWNK_REL && (var_name in reference_starts)))
			OWN_REPORT("[D.type].[var_name]: a starting occupant needs ownership or a reference, but the var is declared [own_kind_name(start_entry[OWNE_KIND])]")
			continue
		if(decl.starts[var_name] == STARTS_NONE)
			continue // a subtype cancelled the occupant an ancestor declared
		LAZYSET(T.start_vars, var_name, decl.starts[var_name])
	// owns_*(starts_set =, on_lost =, starts_after =) of the type's CAPABILITIES lists.
	var/list/start_after = null
	for(var/datum/entry/E as anything in table_start_entries(table_of(D)))
		if(E.args["early"])
			LAZYSET(T.early_vars, E.args["var"], TRUE)
		if(E.args["starts_set"])
			LAZYSET(T.start_sets, E.args["var"], E.args["starts_set"])
		if(E.args["on_lost"])
			LAZYSET(T.lost_handlers, E.args["var"], E.args["on_lost"])
		if(E.args["starts_after"])
			LAZYSET(start_after, E.args["var"], E.args["starts_after"])
	if(start_after && T.start_vars)
		T.start_vars = own_order_starts(D, T.start_vars, start_after)
	if(T.keyed_key && !(T.keyed_key in D.vars))
		OWN_REPORT("[D.type] is a keyed target through var '[T.keyed_key]', which it doesn't have")
	T.empty = !(T.own_vars || T.ref_vars || T.proto_vars)
	T.materialize_work = !!(T.keyed_vars || T.keyed_key)
	BOOT_PHASE_BEGIN(bp_validate)
	own_validate_table(D, T)
	BOOT_PHASE_END(bp_validate, "own_table build: own_validate_table", D)
	return T

/// The kind x value matrix, per built table (boot and first use): the checks that need an
/// instance. The static half (declared var types) is tools/ci/ownership_lint.py.
/proc/own_validate_table(datum/D, datum/own_table/T) as null
	for(var/var_name in T.entries)
		if(!(var_name in D.vars))
			continue
		var/list/entry = T.entries[var_name]
		var/value = D.get_var_by_name(var_name)
		// Compile against final inherited declarations, including capability parts and
		// inverse links. Keep publication live: even a callback within this write can
		// register a reader that must see its result.
		if(!entry[OWNE_LIST])
			if(entry[OWNE_KIND] == OWNK_OWN)
				LAZYSET(T.write_paths, var_name, OWNK_OWN)
			// on_unlink cannot run when inserting into an empty view. Clearing
			// and replacement still use rel_view_set and deliver that callback.
			else if(entry[OWNE_KIND] == OWNK_REL && entry[OWNE_ARG] == RELS_PLAIN && !entry[OWNE_PARTNER] && !entry[OWNE_EXTRA] && !entry[OWNE_WATCH] && GLOB?.list_states_built && !list_state_of(D, var_name))
				LAZYSET(T.write_paths, var_name, OWNK_REL)
		switch(entry[OWNE_KIND])
			if(OWNK_OWN)
				var/policy = entry[OWNE_ARG]
				var/by_proc = istext(policy) || ispath(policy)
				if(!by_proc && !(policy in list(OWN_DELETE, OWN_SPILL, OWN_CONTAINED, OWN_KEEP, OWN_HAND_OVER)))
					OWN_REPORT("[D.type].[var_name]: unknown teardown policy [policy]")
				var/list/hand_to = own_entry_successor(entry)
				if(hand_to && !(hand_to[1] in D.vars))
					OWN_REPORT("[D.type].[var_name]: owns() to [hand_to[1]] is not a var")
				if(!hand_to && (policy == OWN_HAND_OVER || entry[OWNE_EXTRA] == OWN_HAND_OVER))
					OWN_REPORT("[D.type].[var_name]: OWN_HAND_OVER needs successor = and successor_var =")
				if(by_proc && !hascall(D, own_proc_name(policy)))
					OWN_REPORT("[D.type].[var_name]: policy proc [policy] is not a proc of [D.type]")
				if(policy == OWN_CONTAINED && !ismovable(D) && !isturf(D))
					OWN_REPORT("[D.type].[var_name]: CONTAINED on a type with no contents")
				if(entry[OWNE_PARTNER] && !(entry[OWNE_PARTNER] in D.vars))
					OWN_REPORT("[D.type].[var_name]: own() if_var [entry[OWNE_PARTNER]] is not a var")
				var/datum/held = value
				if(isdatum(held) && is_registered(held))
					OWN_REPORT("[D.type].[var_name]: OWN of registry type [held.type] (a registered instance is SHARED; a per-holder copy is PROTO)")
			if(OWNK_REL)
				if(entry[OWNE_ARG] == RELS_SYMMETRIC && !REL_LISTLIKE(value) && !isnull(value))
					OWN_REPORT("[D.type].[var_name]: rel(symmetric = TRUE) needs a list var")

/// A framework write changed holder.var_name. When the var is also a declared (tracked)
/// field, its channel is raised exactly as the field's setter would, so stages, watches and
/// while-declarations gated on it see the change (a relation view cleared because its target died,
/// an owned child disposed of, a proto swapped). Before the registry exists nothing listens.
/// This is the one path a relation write marks what reads it: a list view written in place (a member added or removed) and a single ref come here alike, so a reader
/// is marked once per write and a var nothing reads marks nothing (a bookkeeping list stays free to be written from anywhere).
/proc/own_field_changed(datum/holder, var_name as text) as null
	if(!GLOB)
		return // No observers or relation indexes exist before global setup.
	if(!holder)
		if(GLOB?.derived_read_vars?[var_name])
			derived_var_touched(holder, var_name)
		return
	// What the holder's type has for this var is one memo (own_field_static_work(): which of the parts below has work, OFW_* bits, per (type, var));
	// what grows at run time (derived reads, hop keys, the stat hops and systems that read the var, the holder's own observers, worn watch and
	// activation hooks on holder.rx) is asked every time. A part with neither is not entered; a write with neither for every part costs the memo.
	var/bits = GLOB.own_field_memo_off ? OFW_ALL : own_field_static_work(holder, var_name)
	var/derived = GLOB?.derived_read_vars?[var_name]
	var/hop_key = GLOB?.change_hop_keys?[var_name]
	var/datum/rx_state/S = holder.rx
	// Match rx_readers: a subscriber to a different key cannot consume this
	// write. Worn looks still follow every field and hooks can follow hops.
	var/dynamic = S && (S.observed?[var_name] || S.worn_watched || S.hooks)
	var/stat_key = GLOB?.stat_input_keys?[var_name]
	var/stat_global = stat_key && (GLOB.stat_hop_index?[var_name] || GLOB.stat_sys_vars?[var_name])
	if(!bits && !derived && !hop_key && !dynamic && !stat_global)
		GLOB.own_field_memo_spared++
		return
	// A batch of relation writes is open (rel_write_batch_begin()): the write is noted once per (holder, var) and published when the batch commits.
	if(GLOB.rel_write_batch_depth)
		var/handle = handle_of(holder) // by handle: the batch names its holders, it does not hold them
		var/list/vars_of = GLOB.rel_write_batch[handle]
		if(!vars_of)
			vars_of = list()
			GLOB.rel_write_batch[handle] = vars_of
		vars_of[var_name] = TRUE
		GLOB.rel_writes_batched++
		return
	// The atom whose Initialize() chain is running has not had its stats initialized yet: stat_holder_init() computes every contribution and hop of
	// its type from the final relation values, so the stat layer's per-write work for it would be thrown away (E3, silent construction).
	if(holder == GLOB.atom_initializing && (bits & (OFW_STAT_REL | OFW_STAT_IN)) && !holder.rx?.stats?.inited)
		bits &= ~(OFW_STAT_REL | OFW_STAT_IN)
		stat_global = FALSE
		GLOB.rel_writes_construction_spared++
	GLOB.own_field_full_paths++
	BOOT_PHASE_COUNT("ofc full path: [var_name]")
	BOOT_PHASE_BEGIN(bp_all)
	// A type that declares reading this var (or hopping over it) re-derives what reads it (derived.dm).
	if(derived)
		BOOT_PHASE_BEGIN(bp_derived)
		derived_var_touched(holder, var_name)
		BOOT_PHASE_END(bp_derived, "ofc derived_var_touched: [var_name]", holder)
	// A relation var some stat reads through, or contributes to a stat across: the stat layer follows it. stat_relation_changed() acts only on a
	// contribution or hop of the holder's type that the var carries (OFW_STAT_REL); stat_inputs_changed() on a stat of the type that takes it as an
	// input (OFW_STAT_IN) or a reader elsewhere reaching the holder through it (the hop index, a system).
	if(stat_key)
		if(bits & OFW_STAT_REL)
			BOOT_PHASE_BEGIN(bp_rel)
			stat_relation_changed(holder, var_name)
			BOOT_PHASE_END(bp_rel, "ofc stat_relation_changed: [var_name]", holder)
		if((bits & OFW_STAT_IN) || stat_global)
			BOOT_PHASE_BEGIN(bp_inputs)
			stat_inputs_changed(holder, var_name)
			BOOT_PHASE_END(bp_inputs, "ofc stat_inputs_changed: [var_name]", holder)
	// A relation write publishes each end it touches (both ends of a paired view call this). READERS() finds a static reader of the type (OFW_READ),
	// a dynamic one on holder.rx or a hop key; with none of them it answers FALSE, so it is not asked.
	if((bits & OFW_READ) || dynamic || hop_key)
		BOOT_PHASE_BEGIN(bp_readers)
		var/has_readers = READERS(holder, var_name)
		BOOT_PHASE_END(bp_readers, "ofc READERS: [var_name]", holder)
		if(has_readers)
			BOOT_PHASE_BEGIN(bp_publish)
			publish_change(holder, var_name)
			BOOT_PHASE_END(bp_publish, "ofc publish_change: [var_name]", holder)
			// A type with no derived() table has nothing to route a read to (derived_var_touched found none): the old rule holds, a change
			// that something reads re-derives everything. Its draw()'s reads are generated (generated_reads()), so READERS knows them.
			if(!QDELING(holder) && !derived_is_exact(holder))
				BOOT_PHASE_BEGIN(bp_state)
				state_changed(holder)
				BOOT_PHASE_END(bp_state, "ofc state_changed(all): [var_name]", holder)
	// A draw one container, turf or area hop away reads it: it redraws (refs/hops.dm).
	if((bits & OFW_HOP) && draw_hop_reads_var(var_name))
		BOOT_PHASE_BEGIN(bp_hop)
		draw_hop_published(holder, var_name)
		BOOT_PHASE_END(bp_hop, "ofc draw_hop_published: [var_name]", holder)
	if(bits & OFW_CHANNEL)
		var/datum/definition_registry/R = GLOB?.definition_store
		if(R)
			var/list/fields = R.fields_by_type[holder.type] || R.fields_of(holder.type)
			var/channel = fields[var_name]
			if(channel)
				BOOT_PHASE_BEGIN(bp_chan)
				state_changed(holder, channel)
				BOOT_PHASE_END(bp_chan, "ofc state_changed(channel): [var_name]", holder)
	BOOT_PHASE_END(bp_all, "ofc full path total: [var_name]", holder)

/// TRUE enters every part of own_field_changed() for every write (OFW_ALL: the parity test, debugging).
GLOBAL_VAR_INIT(own_field_memo_off, FALSE) //: num|null
/// Writes own_field_changed() answered from the memo without entering any part (the boot bench reads it).
GLOBAL_VAR_INIT(own_field_memo_spared, 0) //: num|null
/// Writes that entered at least one part of own_field_changed() (the boot bench reads it: with own_field_memo_spared, the full-path share).
GLOBAL_VAR_INIT(own_field_full_paths, 0) //: num|null

/// type -> var name -> OFW_* bits: which parts of own_field_changed() a static reader of the type gives work. A static, not a GLOB list: relation
/// writes run while the globals are still being made.
/proc/own_field_memo() as /list /*returns: list(path = list(text = num))*/
	var/static/list/memo = list() // ALLOW(sys_static_getter): relation writes run while the globals are being made; the memo is a per-type fact table
	return memo

/// The OFW_* bits of what never changes for holder's type and var_name: a stat of the type that takes it as an input, a contribution or hop of the
/// type it carries, a draw one hop away, a field channel, a reaction of the type, a lifecycle form or a type-level on_change. Memoized per
/// (type, var) once every table it folds is built; before that every part is entered (OFW_ALL), as before the memo.
/proc/own_field_static_work(datum/holder, var_name as text) as num
	var/list/memo /*: list(path = list(text = num)) */ = own_field_memo()
	var/list/by_var /*: list(text = num) */ = memo[holder.type]
	if(by_var)
		var/known = by_var[var_name]
		if(!isnull(known))
			return known
	if(!GLOB?.draw_hop_vars_built || !islist(GLOB.rx_tables) || !islist(GLOB.change_index_by_type) || !GLOB.definition_store || !islist(GLOB.stat_type_index) || table_of(holder) == table_empty())
		return OFW_ALL
	. = own_field_static_readers(holder, var_name)
	if(!by_var)
		by_var = list()
		memo[holder.type] = by_var
	by_var[var_name] = .

/// own_field_static_work()'s answer, unmemoized: the OFW_* bits of the static half of every part own_field_changed() enters. The dynamic half (the
/// stat layer's hop index and system reads, derived reads, hop keys, holder.rx) is asked by own_field_changed() itself.
/proc/own_field_static_readers(datum/holder, var_name as text) as num
	. = 0
	if(GLOB?.stat_input_keys?[var_name])
		var/datum/stat_type_info/I /*: /datum/stat_type_info|num */ = stat_type_of(holder)
		if(!I)
			if(!islist(GLOB?.stat_type_index) || table_of(holder) == table_empty())
				. |= OFW_STAT_REL | OFW_STAT_IN // the stat tables are not built yet: the stat layer is asked, as before the memo
		else
			if(I.inputs[var_name])
				. |= OFW_STAT_IN
			if(I.hop_rels && (var_name in I.hop_rels))
				. |= OFW_STAT_REL
			else
				for(var/datum/stat_contrib/ct as anything in I.ct_entries)
					if(ct.rel == var_name)
						. |= OFW_STAT_REL
						break
	if(draw_hop_reads_var(var_name))
		. |= OFW_HOP
	var/datum/definition_registry/R = GLOB?.definition_store
	if(R && (R.fields_by_type[holder.type] || R.fields_of(holder.type))[var_name])
		. |= OFW_CHANNEL
	var/bits = plan_reader_bits(var_name, holder.type)
	if(bits & PLAN_READ_REACT)
		var/datum/rx_table/T /*: /datum/rx_table|num */ = GLOB.rx_tables?[holder.type]
		if(isnull(T))
			T = rx_table_build(holder)
		if(T && T.read_keys[var_name])
			return . | OFW_READ
	if((bits & PLAN_READ_LIFEFORM) && lifeform_watching(holder, var_name))
		return . | OFW_READ
	if((bits & PLAN_READ_HOOK) && islist(GLOB?.change_index_by_type))
		var/index = GLOB.change_index_by_type[holder.type]
		if(isnull(index))
			index = change_index_of(holder)
		if(index && index[var_name])
			return . | OFW_READ

// The bare name of a proc path (/obj/foo/proc/bar -> "bar").
/proc/own_proc_name(proc_path /*: /proc|text */) as text
	var/text = "[proc_path]"
	var/slash = findlasttext(text, "/")
	return slash ? copytext(text, slash + 1) : text

/// The declaration entry for `var_name` on `holder`, or null.
/proc/own_entry(datum/holder, var_name as text) as /list /*returns: list(text = /datum|/proc|json|path)*/
	return own_table_of(holder).entries[var_name]

/// The entry for holder.var_name, which must be of `kind`. An undeclared var is reported and null returned: every written var is declared
/// (owns_one / owns_many with `starts =` for a starting occupant, ref_one / ref_many, a links() end) in the type's CAPABILITIES block, and
/// the `rel_write_undeclared` lint holds the line statically (doc/rewrite/proposals/relations.md D1). Nothing is learned from a write.
/// A var of another kind is reported and null is returned.
/proc/own_entry_of_kind(datum/holder, var_name as text, kind as num, is_list = FALSE as num) as /list /*returns: list(text = /datum|/proc|json|path)*/
	var/datum/own_table/T = own_table_of(holder)
	var/list/entry = T.entries[var_name]
	if(!entry)
		if(!(var_name in holder.vars))
			OWN_REPORT("[holder.type] has no var '[var_name]'")
			return null
		switch(kind)
			if(OWNK_REL)
				OWN_REPORT("[holder.type].[var_name] is written as a relation but not declared: add ref_one / ref_many (or links) to the type's CAPABILITIES list")
				return null
			if(OWNK_OWN)
				OWN_REPORT("[holder.type].[var_name] is written as an owned var but not declared: add owns_one / owns_many to the type's CAPABILITIES list")
				return null
			else
				OWN_REPORT("[holder.type].[var_name] is not declared [own_kind_name(kind)]")
				return null
	if(entry[OWNE_KIND] != kind)
		OWN_REPORT("[holder.type].[var_name] is [own_kind_name(entry[OWNE_KIND])], not [own_kind_name(kind)]")
		return null
	return entry

/// Review 2 M8: an accessor write marks the holder state_changed (refresh.dm). Writes made while the
/// globals are still being built (a global datum's New()) come before the refresh queue exists and
/// before anything is drawn, so they mark nothing.
/proc/own_mark_changed(datum/holder, var_name as text) as null
	if(!islist(GLOB?.refresh_queue))
		return
	state_changed(holder, CHANGE_EXPLICIT, var_name)

/// TRUE when `value` may be written to holder.var_name under `entry`: null, an untyped declaration, or an istype() of
/// the declared `type` (rel_one/rel_many(type =)). A mismatch is reported (a stack_trace, which fails a test run)
/// and the caller refuses the write. `entry` may be null (an undeclared view is untyped).
/proc/own_type_ok(datum/holder, var_name as text, list/entry /*: list(num|text|path|/proc|list(text|path)|null) */, value) as num
	if(isnull(value) || !entry)
		return TRUE
	var/type = entry[OWNE_TYPE]
#if defined(UNIT_TESTS) && !defined(BENCHMARK)
	if(!type)
		rel_var_type_note(holder, var_name, value)
#endif
	if(!type || istype(value, type))
		return TRUE
	var/datum/D = value
	OWN_REPORT("[holder.type].[var_name] is declared [type], refused [isdatum(value) ? "a [D.type]" : "[value]"]")
	return FALSE

/// The starting occupants in build order: each var after the one its starts_after = names (a cycle, or a name that builds nothing, is reported
/// and falls back to declaration order).
/proc/own_order_starts(datum/D, list/starts /*: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null) */, list/after /*: list(text = text) */) as /list /*returns: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null)*/
	var/list/ordered /*: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null) */ = list()
	var/list/visiting /*: list(text = num) */ = list()
	for(var/var_name in starts)
		own_order_visit(D, var_name, starts, after, ordered, visiting)
	return ordered

/proc/own_order_visit(datum/D, var_name as text, list/starts /*: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null) */, list/after /*: list(text = text) */, list/ordered /*: list(text = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null) */, list/visiting /*: list(text = num) */) as null
	if(var_name in ordered)
		return
	if(visiting[var_name])
		OWN_REPORT("[D.type]: starts_after makes a cycle through '[var_name]'")
		return
	visiting[var_name] = TRUE
	var/first = after[var_name]
	if(first)
		if(first in starts)
			own_order_visit(D, first, starts, after, ordered, visiting)
		else
			OWN_REPORT("[D.type].[var_name]: starts_after = '[first]', which has no starting occupant")
	ordered[var_name] = starts[var_name]

/// The open batch of relation writes: holder handle -> var name -> TRUE, or null when none is open (rel_write_batch_begin()).
GLOBAL_LIST(rel_write_batch) //: list(num|text = list(text = num))
/// The open batch's nesting depth.
GLOBAL_VAR_INIT(rel_write_batch_depth, 0) //: num|null
/// Writes a batch coalesced, and writes to an atom under construction whose stat work was spared (the boot bench reads both).
GLOBAL_VAR_INIT(rel_writes_batched, 0) //: num|null
GLOBAL_VAR_INIT(rel_writes_construction_spared, 0) //: num|null

/// Opens a batch of relation writes: until the matching rel_write_batch_commit(), what each write would publish (own_field_changed()) is noted once per
/// (holder, var) instead, and published once at the commit. For a map-load step that links many things to the same holders (pipe nodes to a pipeline,
/// ports to a machine): the views and the reverse index are written at once as always, only their publishing waits. Nests; the outermost commit publishes.
/proc/rel_write_batch_begin() as null
	if(!GLOB.rel_write_batch_depth++)
		GLOB.rel_write_batch = alist() // an alist: a handle is a number, which would index a plain list

/// Closes the batch rel_write_batch_begin() opened: the outermost one publishes every noted (holder, var) once, in the order first written.
/proc/rel_write_batch_commit() as null
	if(GLOB.rel_write_batch_depth <= 0)
		stack_trace("rel_write_batch_commit() without rel_write_batch_begin()")
		return
	if(--GLOB.rel_write_batch_depth)
		return
	var/list/batch = GLOB.rel_write_batch
	GLOB.rel_write_batch = null
	// A publication can delete its receiver or throw. Leave the next
	// relation readable and report the original fault after the whole batch.
	var/exception/first_fault
	for(var/handle in batch)
		for(var/var_name in batch[handle])
			var/datum/holder = handle_get(handle)
			if(!holder || QDELING(holder))
				break
			var/prior_pure_depth = GLOB.op_pure_depth
			var/prior_output_depth = GLOB.derived_evaluating
			try
				own_field_changed(holder, var_name)
			catch(var/exception/fault)
				GLOB.op_pure_depth = prior_pure_depth
				GLOB.derived_evaluating = prior_output_depth
				if(first_fault)
					report_caught_exception(fault, "Additional relation batch publication fault")
				else
					first_fault = fault
	if(first_fault)
		throw first_fault
