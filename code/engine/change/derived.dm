// Declared dependencies (doc/rewrite/dx_conventions.md, "Declared dependencies"; defines in
// code/defines/engine/derived.dm).
//
// draw() (with hidden_verbs()), tgui_data() and push_to_rust() are derived from state.
// A type lists what each reads in derived(), a per-type block built once, like capabilities():
//
//	/obj/item/laser_pointer/derived()
//		. = ..()
//		. += drawn_from(nameof(pointing))   // draw() and hidden_verbs()
//		. += ui_from(nameof(energy))        // tgui_data()
//		. += derive(nameof(power_state), nameof(stat), rel(nameof(power_area), nameof(/area::equip_on)))
//		. += rust_push(nameof(target_pressure), nameof(on))   // push_to_rust()
//
// A read is a var name, a hop through a declared relation (rel(link, remote_var) for a REL / OWN view,
// rel_each(list_link, remote_var) for a REL_LIST / OWN list). derive(var, reads...)
// keeps a cached var, recomputed by derive_<var>() (pure) only when a read changed; it is tracked, so
// other entries can read it. A capability contributes the reads of its own draw / ui_data
// through derived_reads(holder); the holder declares only what its own code reads.
//
// A tracked write (a TRACKED setter, timed_set, an ownership accessor) names its var:
// state_changed(E, channel, var). A type that declares anything is EXACT: such a change re-derives only the
// outputs that read the var (and marks the dependents that hop to it), and one nobody reads does
// nothing. A type that declares nothing keeps the old rule, any change re-derives everything. A plain
// state_changed(E) (no var named) always re-derives everything. Bits per output are ORed into
// refresh_queued and flushed once per drain; the flush order is derive values, run, draw, ui, push.
//
// Hops are kept by the relation layer: views.dm calls derived_linked() / derived_unlinked() from the
// one place a REF view is indexed, ownership's stamps call derived_var_touched(), so membership needs
// no bookkeeping of its own. tools/ci/derived_reads_lint.py checks that each derived proc body reads
// only what its type declares, and the sampled REFRESH DRIFT audit (refresh.dm) checks the outputs
// against what is applied and names the likely undeclared read.

// ---- entries: what derived() returns (built once per type, shared, never written) ----

/datum/derived_entry
	/// DKIND_*.
	var/kind as num|null
	/// derive(): the cached var.
	var/name as text|null
	/// Var names (text) and /datum/derived_hop.
	var/list/reads //: list(text|num|/datum/derived_hop)
	/// Contributed by a capability (derived_reads()): adds reads, doesn't make the holder exact.
	var/implicit = FALSE as num

/// A read through a declared relation: the value of `remote` on what `link` names.
/datum/derived_hop
	var/link as text|null
	var/remote as text|null
	var/each = FALSE as num

/// Interned like own entries: a base type's derived() repeated in every subtype's per-type list is one datum.
/// Entries are read-only once returned (derived_entry_implicit() makes the implicit twin instead of writing).
/proc/derived_entry(kind as num, name as text, list/reads /*: list(text|num|/datum/derived_hop) */, implicit = FALSE as num) as /datum/derived_entry
	var/static/list/interned /*: list(text = /datum/derived_entry) */ = list()
	var/list/parts /*: list(text) */ = list("[kind]", "[name]", "[!!implicit]")
	for(var/read in reads)
		if(istype(read, /datum/derived_hop))
			var/datum/derived_hop/H = read
			parts += "hop:[H.link]>[H.remote]>[H.each]"
		else
			parts += "[read]"
	var/key = jointext(parts, "|")
	var/datum/derived_entry/E = interned[key]
	if(E)
		return E
	E = new
	E.kind = kind
	E.name = name
	E.reads = reads
	E.implicit = !!implicit
	interned[key] = E
	return E

/// The implicit (capability-contributed) form of `E`.
/proc/derived_entry_implicit(datum/derived_entry/E) as /datum/derived_entry
	return E.implicit ? E : derived_entry(E.kind, E.name, E.reads, TRUE)

/// draw() and hidden_verbs() read these: a change re-draws.
/proc/drawn_from(... /*: text|num|/datum/derived_hop */) as /datum/derived_entry
	return derived_entry(DKIND_DRAWN, null, args.Copy())

/// tgui_data() reads these: a change pushes the open windows.
/proc/ui_from(... /*: text|num|/datum/derived_hop */) as /datum/derived_entry
	return derived_entry(DKIND_UI, null, args.Copy())

/// ui_static_data() reads these: a change resends the open windows' static data (a full update).
/proc/ui_static_from(... /*: text|num|/datum/derived_hop */) as /datum/derived_entry
	return derived_entry(DKIND_UI_STATIC, null, args.Copy())

/// push_to_rust() reads these: a change runs it, once per frame however many of them changed.
/proc/rust_push(... /*: text|num|/datum/derived_hop */) as /datum/derived_entry
	return derived_entry(DKIND_PUSH, null, args.Copy())

/// More reads of the type's on_change() reaction whose handler is `handler` (a PROC_REF): a change of any of them runs
/// that reaction, coalesced with its declared reads. Written by tools/ci/derived_reads_lint.py into
/// code/_generated/reads.dm for the presentation reactions (the HUD, sight and canmove passes of /mob/living), from what
/// their handler procs and helpers read; rx_table_build() merges them into the reaction.
/proc/reaction_reads(handler as text, ... /*: text|num|/datum/derived_hop */) as /datum/derived_entry
	return derived_entry(DKIND_REACTION, handler, args.Copy(2))

/// A cached var `var_name` (nameof(var)), recomputed by derive_<var_name>() (pure) only when one of
/// `reads` changed. Only the framework writes it; other entries may read it.
/proc/derive(var_name as text, ... /*: text|num|/datum/derived_hop */) as /datum/derived_entry
	return derived_entry(DKIND_DERIVE, var_name, args.Copy(2))

/// A read of `remote` (nameof(/type::var)) on what the declared relation `link` names.
/proc/rel(link as text, remote as text) as /datum/derived_hop
	var/datum/derived_hop/H = new
	H.link = link
	H.remote = remote
	return H

/// A read of `remote` on every member of the declared list relation `link`.
/proc/rel_each(link as text, remote as text) as /datum/derived_hop
	var/datum/derived_hop/H = new
	H.link = link
	H.remote = remote
	H.each = TRUE
	return H

/// What this type's derived procs read (see the header). Built once per type like capabilities() and
/// shared: `. = ..()` then `. += drawn_from(...)` and so on. Pure: read no instance state.
/datum/proc/derived() as /list /*returns: list(/datum/derived_entry)*/
	SHOULD_CALL_PARENT(TRUE)
	return list()

/// Capabilities carry their own reads: what each contributes (its draw / ui_data
/// read on the holder) is merged in, so a holder declares only what its own code reads.
/atom/derived()
	. = ..()
	for(var/datum/capability/C as anything in caps_of(src))
		var/list/mine = C.derived_reads(src)
		for(var/datum/derived_entry/E as anything in mine)
			. += derived_entry_implicit(E)
	. += present_derived(src) // the reads of the layers and window data the engine's capabilities declare (code/engine/present/outputs.dm)

/// The entries a capability contributes to its holder's derived(): drawn_from / ui_from
/// of the holder vars its draw() and ui_data() read. Pure.
/datum/capability/proc/derived_reads(atom/holder) as /list /*returns: list(text)*/
	return null

/// The coalesced Rust sync of a type that declares rust_push(...): runs once per frame after any of
/// its reads state_changed (and after every plain state_changed()). Read state, push it, write nothing.
/datum/proc/push_to_rust() as null
	SHOULD_NOT_SLEEP(TRUE)
	return

// ---- the compiled table (one per exact type) ----

/// One derive() value of a type.
/datum/derived_var
	var/name as text|null
	var/proc_name as text|null
	/// DEP_* bit of this value in refresh_queued.
	var/bit as num|null
	/// The plain var reads (text), for ordering values that read other values.
	var/list/local_reads //: list(text)

/// A hop over one relation var to one remote var, and the outputs and values it feeds.
/datum/derived_use
	var/link as text|null
	var/remote as text|null
	var/mask = 0 as num

/datum/derived_table
	var/owner_type //: path|null
	/// The type declares something of its own (a capability's contribution alone doesn't).
	var/exact = FALSE as num
	/// local var name -> outputs and value bits that read it.
	var/list/by_var //: list(text = num)
	/// derive() values in dependency order.
	var/list/derived_vars //: list(/datum/derived_var)
	/// name -> /datum/derived_var.
	var/list/derived_by_name //: list(text = /datum/derived_var)
	/// link var -> list of /datum/derived_use.
	var/list/uses_by_link //: list(text = list(/datum/derived_use))
	/// factor reads: parallel lists of stat ids and the outputs and values that read it.

/// Everything below: global registries, filled when a type's table is compiled.
/// type -> /datum/derived_table, or null for a type that declares nothing (built on first sight).
GLOBAL_LIST_EMPTY(derived_tables) //: list(path = /datum/derived_table|null)
/// var name -> TRUE: read locally by some table, or a relation var some table hops over.
GLOBAL_LIST_EMPTY(derived_read_vars) //: list(text = num)
/// relation var -> TRUE: some table hops over it (the relation layer calls derived_linked()).
GLOBAL_LIST_EMPTY(derived_link_vars) //: list(text = num)
/// var name -> TRUE: some table reads it through a hop (a change notifies the dependents).
GLOBAL_LIST_EMPTY(derived_remote_vars) //: list(text = num)
/// Reverse index of REL views a hop follows: target slot (slot_of()) -> source slot -> link var (or a list
/// of them). Weak slots, so nothing here keeps a datum alive; stale entries are pruned when read.
GLOBAL_ALIST_EMPTY(derived_watch) //: alist(num = alist(num = text|list(text)))
/// Compile errors (tests read them).
GLOBAL_LIST_EMPTY(derived_errors) //: list(text)
GLOBAL_VAR_INIT(derived_error_expected, FALSE) //: num|null
/// Depth of output evaluation (test builds: a tracked write while it is above 0 is reported).
GLOBAL_VAR_INIT(derived_evaluating, 0) //: num|null
/// Test builds: ref text -> var names whose change no output of an exact entity reads (the drift audit
/// names them as the likely undeclared reads).
GLOBAL_LIST_EMPTY(derived_ignored) //: list(text = list(text))
/// Test builds: ref text -> times the UI output was flushed for that exact entity.
GLOBAL_LIST_EMPTY(derived_ui_flushes) //: list(text = num)
/// Test builds: reports of a tracked write inside an output.
GLOBAL_LIST_EMPTY(derived_write_violations) //: list(text)
GLOBAL_VAR_INIT(derived_write_expected, FALSE) //: num|null

/proc/derived_error(datum/D, message as text) as null
	var/text = "DERIVED: [D.type]: [message]"
	LAZYADD(GLOB.derived_errors, text)
	if(!GLOB.derived_error_expected)
		stack_trace(text)

/// D's table, compiled on the type's first ask; null when the type declares nothing (only a
/// capability's contribution doesn't count).
/proc/derived_table_of(datum/D) as /datum/derived_table
	if(!islist(GLOB?.derived_tables))
		return null // the globals are still being built
	if(D.type in GLOB.derived_tables)
		return GLOB.derived_tables[D.type]
	var/list/entries = type_list(D, TYPE_PROC_REF(/datum, derived))
	var/datum/derived_table/T = length(entries) ? derived_compile(D, entries) : null
	GLOB.derived_tables[D.type] = T
	return T

/// TRUE when D's type declares its dependencies: a change to a var nobody reads re-derives nothing.
/proc/derived_is_exact(datum/D) as num
	return !!GLOB?.derived_tables?[D.type]

/// The relation table entry for `link` on D's type when it is a declared OWN or REL var, else null.
/proc/derived_relation_entry(datum/D, link as text) as /list /*returns: list(text = /datum|/proc|json|path)*/
	if(!(link in D.vars))
		return null
	var/list/entry = own_table_of(D).entries[link]
	if(entry && (entry[OWNE_KIND] == OWNK_OWN || entry[OWNE_KIND] == OWNK_REL))
		return entry
	return null

/proc/derived_use_of(datum/derived_table/T, datum/derived_hop/H) as /datum/derived_use
	var/list/uses /*: list(/datum/derived_use) */ = T.uses_by_link[H.link]
	if(!uses)
		uses = list()
		T.uses_by_link[H.link] = uses
	for(var/datum/derived_use/known as anything in uses)
		if(known.remote == H.remote)
			return known
	var/datum/derived_use/U = new
	U.link = H.link
	U.remote = H.remote
	uses += U
	return U

/proc/derived_entry_label(datum/derived_entry/E) as text
	switch(E.kind)
		if(DKIND_DRAWN)
			return "drawn_from"
		if(DKIND_UI)
			return "ui_from"
		if(DKIND_UI_STATIC)
			return "ui_static_from"
		if(DKIND_PUSH)
			return "rust_push"
	return "derive([E.name])"

/// Builds D's table from its derived() entries: every read's consumers (outputs and derive values), the
/// hop uses, the factor reads and the value order. Reports each mistake through derived_error() and
/// drops that read.
/proc/derived_compile(datum/D, list/entries /*: list(/datum/derived_entry|null) */) as /datum/derived_table
	var/datum/derived_table/T = new
	T.owner_type = D.type
	T.by_var = list()
	T.uses_by_link = list()
	// The derive() values first: their bits are what the other entries' reads point at.
	var/list/dvars /*: list(text = /datum/derived_var) */ = list()
	for(var/datum/derived_entry/E as anything in entries)
		if(E.kind != DKIND_DERIVE || dvars[E.name])
			continue
		if(length(dvars) >= DEP_VALUE_MAX)
			derived_error(D, "more than [DEP_VALUE_MAX] derive() values")
			continue
		if(!istext(E.name) || !(E.name in D.vars))
			derived_error(D, "derive([E.name]): not a var of the type")
			continue
		if(!hascall(D, "derive_[E.name]"))
			derived_error(D, "derive([E.name]): the type needs a derive_[E.name]() proc")
			continue
		var/datum/derived_var/V = new
		V.name = E.name
		V.bit = 1 << (DEP_VALUE_SHIFT + length(dvars))
		V.local_reads = list()
		dvars[E.name] = V
	for(var/datum/derived_entry/E as anything in entries)
		var/bit
		var/datum/derived_var/V
		switch(E.kind)
			if(DKIND_DRAWN)
				bit = DEP_DRAW
			if(DKIND_UI)
				bit = DEP_UI
			if(DKIND_UI_STATIC)
				bit = DEP_UI_STATIC
			if(DKIND_PUSH)
				bit = DEP_PUSH
			if(DKIND_DERIVE)
				V = dvars[E.name]
				if(!V)
					continue
				bit = V.bit
		if(!E.implicit)
			T.exact = TRUE
		var/label = derived_entry_label(E)
		for(var/read in E.reads)
			if(isnum(read) && read > CAPKEY_ID_BASE)
				var/capkey = "capkey:[read]"
				T.by_var[capkey] = (T.by_var[capkey] || 0) | bit
				continue
			if(istext(read))
				if(!(read in D.vars) && !lookup_read_declared(D, read))
					derived_error(D, "[label] reads [read], which is not a var of the type")
					continue
				T.by_var[read] = (T.by_var[read] || 0) | bit
				GLOB.derived_read_vars[read] = TRUE
				if(V)
					LAZYADD(V.local_reads, read)
			else if(istype(read, /datum/derived_hop))
				var/datum/derived_hop/H = read
				var/list/entry = derived_relation_entry(D, H.link)
				if(!entry)
					derived_error(D, "[label] hops through [H.link], which is not a declared relation (declare it REL, REL_LIST or OWN: the relation layer is what tells the framework who depends on whom, a plain var can't)")
					continue
				if(entry[OWNE_KIND] == OWNK_REL && H.each != !!entry[OWNE_LIST])
					derived_error(D, "[label] hops through [H.link] with [H.each ? "rel_each()" : "rel()"], but it is a [entry[OWNE_LIST] ? "list" : "single"] relation")
					continue
				var/datum/derived_use/U = derived_use_of(T, H)
				U.mask |= bit
				// The link var itself is read too: it changing (a member added, the view replaced) re-derives
				// what reads through it.
				T.by_var[H.link] = (T.by_var[H.link] || 0) | bit
				GLOB.derived_link_vars[H.link] = TRUE
				GLOB.derived_read_vars[H.link] = TRUE
				GLOB.derived_remote_vars[H.remote] = TRUE
			else
				derived_error(D, "[label] reads [read], which is not a var name, rel() or rel_each()")
	// The draw's generated reads (code/engine/_generated/deps.dm, from the draw() body and the parent draws it calls): a change of any of them
	// redraws, whatever derived() lists, so an exact type's look follows every var its draw reads with no hand-written drawn_from().
	if(T.exact)
		for(var/read in derived_generated_draw_reads(D))
			if(read in D.vars)
				T.by_var[read] = (T.by_var[read] || 0) | DEP_DRAW
				GLOB.derived_read_vars[read] = TRUE
	// Values that read other values run after them.
	var/list/todo /*: list(/datum/derived_var) */ = list()
	for(var/name in dvars)
		todo += dvars[name]
	var/list/ordered /*: list(/datum/derived_var) */ = list()
	var/progressed = TRUE
	while(length(todo) && progressed)
		progressed = FALSE
		for(var/datum/derived_var/V as anything in todo.Copy())
			var/ready = TRUE
			for(var/dep in V.local_reads)
				var/datum/derived_var/other = dvars[dep]
				if(other && !(other in ordered))
					ready = FALSE
					break
			if(ready)
				ordered += V
				todo -= V
				progressed = TRUE
	if(length(todo))
		derived_error(D, "derive() values read each other in a cycle: [jointext(todo, ", ")]")
		ordered += todo
	if(length(ordered))
		T.derived_vars = ordered
		T.derived_by_name = dvars
	return T.exact ? T : null

/// The holder vars the draw() D's type runs reads, from the change graph's plan (code/engine/change/plan.dm): the nearest type (D's own or an
/// ancestor) that defines a draw.
/proc/derived_generated_draw_reads(datum/D) as /list /*returns: list(text)*/
	return plan_keys(D.type, PLAN_DRAW)

GLOBAL_LIST_EMPTY(draw_key_names) /* key -> TRUE: some type's draw reads it (built from generated_draw_keys on the first publication) */ //: list(text = num)
GLOBAL_VAR_INIT(draw_key_names_built, FALSE) //: num|null

/// The published keys the draw() D's type runs reads through a READS_AS accessor (`nutrition_of(src)` stands for MOB_KEY_NUTRITION), as the build
/// generated them: the nearest type (D's own or an ancestor) that defines a draw. A PUBLISH_CHANGE of one redraws D (draw_reads_key()).
/proc/derived_generated_draw_keys(datum/D) as /list /*returns: list(text)*/
	var/list/table /*: list(text = list(text)) */ = GLOB.generated_draw_keys
	if(!length(table))
		return null
	var/path = D.type
	while(path)
		var/list/keys /*: list(text) */ = table["[path]"]
		if(keys)
			return keys
		var/datum/typed /*: path /datum */ = path
		path = initial(typed.parent_type)
	return null

/// TRUE when the draw of A reads the published key `key`. Asked on every PUBLISH_CHANGE of an atom, so the set of keys any draw reads is
/// built once and a key nobody's draw reads costs one list lookup.
/proc/draw_reads_key(atom/A, key as text) as num
	if(!GLOB.draw_key_names_built)
		GLOB.draw_key_names_built = TRUE
		for(var/type in GLOB.generated_draw_keys)
			for(var/read in GLOB.generated_draw_keys[type])
				GLOB.draw_key_names[read] = TRUE
	if(!GLOB.draw_key_names[key])
		return FALSE
	var/list/keys /*: list(text) */ = derived_generated_draw_keys(A)
	return !isnull(keys) && (key in keys)

// ---- attach: the first instance's catch-up ----

/**
 * An entity whose type declares dependencies joins the relation index: what its hop links name right
 * now is indexed (links made before the table existed), and later links are seen by the relation layer.
 * Atoms are attached by caps_init(src) when their type derives deps; a non-atom datum calls this once from
 * New() (and state_changed(src) for its first refresh).
 */
/proc/derived_attach(datum/D) as null
	lookup_reads_prepare(D)
	var/datum/derived_table/T = derived_table_of(D)
	if(!T)
		return
#if defined(UNIT_TESTS) && !defined(BENCHMARK)
	// The second instance of a type rebuilds derived() and compares: it must not read instance state.
	type_list(D, TYPE_PROC_REF(/datum, derived))
#endif
	for(var/link in T.uses_by_link)
		var/value = D.get_var_by_name(link)
		if(islist(value))
			for(var/datum/target in value)
				derived_index_add(target, D, link)
		else if(isdatum(value))
			derived_index_add(value, D, link)

// ---- the reverse index (REL views), kept by views.dm ----

/proc/derived_index_add(datum/target, datum/source, link as text) as null
	var/target_key = SLOT(target)
	var/alist/index = GLOB.derived_watch[target_key]
	if(!index)
		index = alist()
		GLOB.derived_watch[target_key] = index
	var/source_key = SLOT(source)
	var/current = index[source_key]
	if(isnull(current))
		index[source_key] = link
	else if(islist(current))
		var/list/names = current
		names |= link
	else if(current != link)
		index[source_key] = list(current, link)

/proc/derived_index_remove(datum/target, datum/source, link as text) as null
	var/target_key = SLOT(target)
	var/alist/index = GLOB.derived_watch[target_key]
	if(!index)
		return
	var/source_key = SLOT(source)
	var/current = index[source_key]
	if(isnull(current))
		return
	if(islist(current))
		var/list/names = current
		names -= link
		if(length(names) == 1)
			index[source_key] = names[1]
		else if(!length(names))
			index -= source_key
	else if(current == link)
		index -= source_key
	// An emptied row stays until the target's teardown removes it (rel_teardown): emptiness of an alist is a walk of its keys.

/// The relation layer indexed source.link -> target (_rel_index(), only reached for a relation var some
/// table hops over): index it, and re-derive what reads through that hop.
/proc/derived_linked(datum/source, link as text, datum/target) as null
	var/datum/derived_table/T = GLOB.derived_tables[source.type]
	if(!T)
		return
	var/list/uses /*: list(/datum/derived_use) */ = T.uses_by_link[link]
	if(!uses)
		return
	derived_index_add(target, source, link)
	derived_touch_link(source, T, link)

/// The relation layer un-indexed source.link -> target.
/proc/derived_unlinked(datum/source, link as text, datum/target) as null
	var/datum/derived_table/T = GLOB.derived_tables[source.type]
	if(!T)
		return
	var/list/uses /*: list(/datum/derived_use) */ = T.uses_by_link[link]
	if(!uses)
		return
	derived_index_remove(target, source, link)
	derived_touch_link(source, T, link)

/// What reads `link` on `holder`, itself or through a hop (a hop's link var is a read of the type), changed:
/// mark it.
/proc/derived_touch_link(datum/holder, datum/derived_table/T, link as text) as null
	if(QDELING(holder))
		return
	var/mask = T.by_var[link] || 0
	if(mask)
		refresh_mark(holder, mask)

/// A framework write changed holder.var_name (an ownership accessor, a relation view, a stamp): the
/// outputs that read it, and that hop over it, re-derive. Callers check GLOB.derived_read_vars first.
/proc/derived_var_touched(datum/holder, var_name as text) as null
	var/datum/derived_table/T = GLOB.derived_tables[holder.type]
	if(T)
		derived_touch_link(holder, T, var_name)
	if(GLOB.derived_remote_vars[var_name])
		derived_notify_remote(holder, var_name)

/**
 * `target`'s var_name changed: mark every entity that reads it through a hop. The dependents of an
 * OWN child are its owner; those of a REL view are the sources indexed on it (derived_watch).
 */
/proc/derived_notify_remote(datum/target, var_name as text) as null
	if(target.own_holder_ref)
		var/datum/holder = owner_of(target)
		if(holder)
			derived_mark_hop(holder, target.own_slot, var_name)
	var/alist/index = GLOB.derived_watch[SLOT(target)]
	if(!index)
		return
	for(var/source_key in index.Copy())
		var/datum/source = slot_datum(source_key)
		var/names = index[source_key]
		if(!isdatum(source) || !_rel_source_names(source, names, target))
			index -= source_key // freed without qdel, or no longer names the target
			continue
		for(var/link in (islist(names) ? names : list(names)))
			derived_mark_hop(source, link, var_name)

/// `dependent` reads `remote` through its relation var `link`: mark what that feeds.
/proc/derived_mark_hop(datum/dependent, link as text, remote as text) as null
	if(QDELING(dependent))
		return
	var/datum/derived_table/T = GLOB.derived_tables[dependent.type]
	if(!T)
		return
	var/mask = 0
	for(var/datum/derived_use/U as anything in T.uses_by_link[link])
		if(U.remote == remote)
			mask |= U.mask
	if(mask)
		refresh_mark(dependent, mask)

/**
 * A tracked var of E state_changed (state_changed(E, channel, var_name)): the outputs to re-derive. Dependents that
 * hop to the var are marked first. An exact type answers with the outputs that read var_name (0 when
 * none), any other type with DEP_ALL.
 */
/proc/derived_mask(datum/E, var_name as text) as num
	. = derived_mask_of(E, var_name)
	// A window opening or closing changes who is shown the host's data, not the data: it never pushes the host's windows.
	if(var_name == nameof(/datum::open_tguis))
		. &= ~(DEP_UI | DEP_UI_STATIC)

/// derived_mask() before the rule that a change of the window list pushes no window.
/proc/derived_mask_of(datum/E, var_name as text) as num
	if(!islist(GLOB?.derived_tables))
		return DEP_ALL // the globals are still being built: nothing declares anything yet
	if(GLOB.derived_remote_vars[var_name])
		derived_notify_remote(E, var_name)
	var/datum/derived_table/T = GLOB.derived_tables[E.type]
	if(isnull(T))
		T = derived_table_of(E)
	if(!T)
		return DEP_ALL
	. = T.by_var[var_name] || 0
#if defined(UNIT_TESTS) && !defined(BENCHMARK)
	if(!.)
		var/ref_text = REF(E)
		var/list/seen = GLOB.derived_ignored[ref_text]
		if(!seen)
			seen = list()
			GLOB.derived_ignored[ref_text] = seen
		seen |= var_name
#endif

/// Recomputes the derive() values of `mask`, in dependency order; a value that changed is stored (the
/// framework is its only writer), and what reads it, here and through hops, is added to the result.
/proc/derived_recompute(datum/D, datum/derived_table/T, mask as num) as num
	. = mask
	for(var/datum/derived_var/V as anything in T.derived_vars)
		if(!(. & V.bit))
			continue
		var/eval_depth_derive = GLOB.derived_evaluating
		DERIVED_EVAL_BEGIN
		var/value
		try
			value = call(D, "derive_[V.name]")()
		catch(var/exception/fault_derive)
			output_failed(D, "derive", fault_derive, eval_depth_derive)
			throw fault_derive
		DERIVED_EVAL_END
		if(D.get_var_by_name(V.name) == value)
			continue
		if(!D.set_var_by_name(V.name, value))
			declare_report("derived.dm: [D.type].[V.name] refused the engine's value: it does not fit the var's declared type")
		. |= (T.by_var[V.name] || 0)
		if(GLOB.derived_remote_vars[V.name])
			derived_notify_remote(D, V.name)
		// A derive() value is tracked: a reaction that reads it (on_change) hears the change like a setter's.
		if(READERS(D, V.name))
			publish_change(D, V.name)

/// Drops what the test builds keep per entity (ignored-change names) when E is destroyed: a list per entity ever made otherwise outlives it.
/proc/derived_forget(datum/E) as null
#if defined(UNIT_TESTS) && !defined(BENCHMARK)
	if(length(GLOB.derived_ignored))
		GLOB.derived_ignored -= REF(E)
	if(length(GLOB.derived_ui_flushes))
		GLOB.derived_ui_flushes -= REF(E)
#endif

/// The likely undeclared reads behind a drift on A, as text for the audit message.
/proc/derived_drift_hint(atom/A) as text
	var/list/hint
#if defined(UNIT_TESTS)
	hint = GLOB.derived_ignored[REF(A)]
#endif
	if(length(hint))
		return " (likely an undeclared read of: [jointext(hint, ", ")]; add it to derived())"
	if(derived_is_exact(A))
		return " (its type declares its dependencies: a read missing from derived(), or a var written without its setter)"
	return ""

/// An output (draw, hidden_verbs, a derive_<var>, push_to_rust, a window's data) threw: the evaluation context goes back to the depth it
/// had before the output ran (the caller then rethrows), so the engine is not left "inside an output" (every later write, message and publication would be reported as a purity
/// violation), and the runtime is logged with the type and the output before it goes on to whoever catches it.
/proc/output_failed(datum/D, output_name as text, exception/fault, depth as num) as null
	GLOB.derived_evaluating = depth
	log_world("OUTPUT RUNTIME: [D?.type].[output_name]: [fault] ([fault.file]:[fault.line])")

/// The var's `derive_<var>()` of D, called by that literal-led name (call_output()'s derived output; kept out of it, which calls only its
/// proc-ref slot: runtime/crates/type-infer models a plan dispatcher's by-name calls as the slot's).
/proc/output_derive(datum/D, derived) /*returns: json|path|/datum|list(/proc|text|/datum)*/
	return call(D, "derive_[derived]")()

/// Runs the output `proc_name` of D (with `arg` when given; with `derived`, the var's `derive_<var>()`, called by that literal-led name) inside an evaluation context: a tracked write while it runs is reported, and a runtime in it
/// puts the context back (output_failed()) and goes on to whoever catches it. The one place an output is called, so none of them is missing the guard.
/proc/call_output(datum/D, output_name as text, proc_name as text, arg /*: /datum/look */ = null, derived = null) /*returns: json|path|/datum|list(/proc|text|/datum)*/
	PROC_SLOT(proc_name)
	var/eval_depth = GLOB.derived_evaluating
	DERIVED_EVAL_BEGIN
	try
		if(derived)
			. = output_derive(D, derived)
		else if(isnull(arg)) // proc_name is a proc-ref slot: a TYPE_PROC_REF() at every call (the proc_slots lint), so no guard
			. = PLANNED_CALL(D, proc_name)()
		else
			. = PLANNED_CALL(D, proc_name)(arg)
	catch(var/exception/fault)
		output_failed(D, output_name, fault, eval_depth)
		throw fault
	DERIVED_EVAL_END
