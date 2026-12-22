// Declaration entries (doc/rewrite/final_api.html, section 1 "Entry catalogue"; section 19 "E1, declarations").
//
// An entry is what a type declares: a capability, a relation, a conditional block, a change to something inherited. Every
// entry is a flyweight /datum/entry interned by its signature, so `tool(TOOL_MULTITOOL)` or `ref_one(nameof(species), ...)` is
// one datum wherever it is written, and a type that adds nothing shares its parent's compiled table. The table builder
// (table.dm) flattens the entries of a CAPABILITIES list, applies extend/configure/without in list order, validates, and
// splits the result into the per-engine indexes.
//
// Other engines add their entry kinds the same way: a constructor proc that calls entry_make(kind, key, args, children). The
// builder does not interpret a kind it does not own; the engine that owns it reads its entries from the compiled table
// (compiled_entries(type, kind)) and registers an /datum/entry_engine to be told when an activation applies or removes one.


/// Immutable and interned: never write a var of an entry after entry_make() returned it.
/datum/entry
	/// What the entry is (ENTRY_*, or another engine's kind).
	var/kind as text|null
	/// The optional key = of the entry, which extend/configure/without address it by. null: none.
	var/key //: path|text|null
	/// The entry's named arguments (an assoc list of text -> value), or null.
	var/list/args //: record(amount = num|null, audit = text|null, category = text|null, chance = num|null, coating = num|path|null, consumes = text|null, delay = num|null, desc = text|null, direction = text|null, dirs = num|null, distance = num|null, edit = text|null, extra_text = text|null, fire_sfx = text|null, group = text|null, handler = /proc|text|null, holds = /datum/entry|text|/proc|null, id = num|text|null, joules = num|null, key = num|path|text|null, kind = text|null, language = text|null, speaks = num|null, material = text|null, material_template = path|null, medium = text|null, mend_amount = num|null, mob_type = path /mob|null, mood = text|null, name = text|null, namespace = text|null, part = num|text|null, pass_color = num|null, plays = text|null, pulses = num|null, range = num|null, reason = text|path|null, recycle = text|null, rel = text|null, resolver = /proc|text|null, says = text|null, scatter_chance = num|null, sfx = text|null, sfx_volume = num|null, sparks = num|null, spends = text|null, stat = num|null, strength = num|null, subcategory = text|null, subject = path|text|null, tell = text|num|null, tell_each = text|null, temperature = num|null, title = text|null, type = path|text|list(path|text)|/datum/entry/part/pick_from|null, with_data = json|null, hook = /proc|null, of = num|null, on = num|null, because = text|path|null, mutation = num|null, units = num|null, more = num|null, lasts = num|null, outcome = num|null, priority = num|null, stage = num|null, space = text|null, action = text|null, op = text|path|null, until = num|text|/datum/entry|list(/datum/entry)|null, always_available = num|null, build_time = num|null, cook_time = num|null, cooks_in = num|null, count = num|null, divisor = num|null, energy = num|null, energy_in = num|null, energy_out = num|null, floor = num|null, gamma_chance = num|null, instability = num|null, keeps = num|null, made = num|null, max_made = num|null, min_heat = num|null, min_level = num|null, mix = num|null, n = num|text|list(num)|null, on_destroy = num|null, on_floor = num|null, one_per_turf = num|null, order = num|null, radiation = num|null, rate = num|null, scatter = num|null, otherwise = num|null, only_if = text|null, successor = text|null, successor_var = text|null, unindexed = num|null, target_key = text|null, starts = path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null, starts_args = path|/datum/make_args|list(json|path|/datum|/file)|null, var = text|null, variant = path|num|null, wiki = num|null, yield = num|null, * = /datum|/file|/icon|/proc|json|list(/datum|path)|path)
	/// Nested entries (a when() block's, a capability body's), in order, or null.
	var/list/children //: list(/datum/entry)
	/// The interning signature.
	var/sig as text|null

/// signature -> the one entry made for it (entry_make()), and the entries the declaration bake made (declare_bake_object()). A real global, not a
/// GLOB list: entries are made while the globals are still being built.
GLOBAL_REAL_VAR(list/entries_interned) //: list(text = /datum/entry)

/// The entry of `kind` with these arguments: the one shared instance for the signature. `args` is an assoc list; entries that
/// appear among its values or in `children` count by their own signature. A signature the declaration bake holds is that bake's entry.
/proc/entry_make(kind as text, key /*: path|text */, list/args /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */, list/children /*: list(/datum/entry) */) as /datum/entry
	if(!entries_interned)
		entries_interned = list()
	var/list/interned = entries_interned
	var/sig = entry_signature(kind, key, args, children)
	var/datum/entry/known = interned[sig] || declare_tables_interned(sig, "entries")
	if(known)
		return known
	var/datum/entry/E = new
	E.kind = kind
	E.key = key
	E.args = args && length(args) ? args : null
	E.children = children && length(children) ? children : null
	E.sig = sig
	interned[sig] = E
	return E

/// The text that tells two entries apart: kind, key, every argument and every child, by value.
/// The parts are joined once at the end: appending to the text made a new string per argument, and every one of those
/// intermediate strings (long, sharing most of their prefix) went into BYOND's string table for each of the ~65 k entries made at boot.
/proc/entry_signature(kind as text, key /*: path|text */, list/args /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */, list/children /*: list(/datum/entry) */) as text
	var/list/parts /*: list(text) */ = list("[kind]|[isnull(key) ? "~" : "k[key]"]")
	for(var/name in args)
		var/v = args[name]
		// Leaf values are signed inline (the same text datum_signature gives): this runs for every argument of every entry at boot.
		if(isnum(v))
			parts += "|[name]=n[v]"
		else if(isnull(v))
			parts += "|[name]=~"
		else if(istext(v))
			parts += "|[name]=t[length(v)]:[v]"
		else
			parts += "|[name]=[entry_value_signature(v)]"
	for(var/child in children)
		parts += "|([entry_value_signature(child)])"
	return jointext(parts, "")

/proc/entry_value_signature(value) as text
	if(isnull(value))
		return "~"
	if(isnum(value))
		return "n[value]"
	if(istext(value))
		return "t[length(value)]:[value]"
	if(istype(value, /datum/entry))
		var/datum/entry/E = value
		return "e:[E.sig]"
	if(istype(value, /alist))
		// By key and value: an alist indexes by key, so the positional walk below would read every one as the same empty list and intern them all together.
		var/alist/table = value
		var/list/pairs /*: list(text) */ = list()
		for(var/k in table)
			pairs += entry_value_signature(k) + "=" + entry_value_signature(table[k])
		return "a\[[jointext(pairs, ",")]]"
	if(islist(value))
		var/list/L = value
		var/list/parts /*: list(null|text) */ = list()
		for(var/i in 1 to length(L))
			var/k = L[i]
			var/part = entry_value_signature(k)
			if(!isnum(k) && !isnull(k) && !isdatum(k) && !islist(k) && !isnull(L[k]))
				part += "=" + entry_value_signature(L[k])
			parts += part
		return "\[[jointext(parts, ",")]]"
	if(istype(value, /datum/capability))
		var/datum/capability/def = value
		return "c:[def.type]:[def.key]:[def.ctor ? entry_value_signature(def.ctor) : ""]"
	return datum_signature(value)

/// A boundary in a declared_entries() chain: entries after it, up to the next block, were declared by CAPABILITIES(type) at file:line.
/datum/entry/block
	kind = ENTRY_BLOCK
	/// The type the block was declared for.
	var/block_type //: path|null
	var/file as text|null
	var/line as num|null

/proc/entry_block(file as text, line as num, type /*: path */) as /datum/entry/block
	var/datum/entry/block/B = new
	B.block_type = type
	B.file = file
	B.line = line
	B.sig = "block:[type]:[file]:[line]"
	return B

/// In a generated declared_entries() chain, the source line of the entry that follows: the generator writes one before each entry of a
/// CAPABILITIES list, so every compiled entry keeps its own file:line, and the name of the block's section(name) it sits in, if any.
/datum/entry/line
	kind = "line"
	var/line as num|null
	/// The section of the block the entry is written under, or null.
	var/section_name as text|null
	/// The file of the entry when it is not the block's own: an entry written in a CAPABILITIES_PART(T, feature) block of another file.
	var/file as text|null

/proc/entry_line(line as num, section_name = null as text, file = null as text) as /datum/entry/line
	var/datum/entry/line/L = new
	L.line = line
	L.section_name = section_name
	L.file = file
	return L

/// Where an entry was declared: "file:line" of its CAPABILITIES list (with " section <name>" when it sits in a section), or "?" when unknown.
/proc/entry_origin_text(file as text, line as num, section_name = null as text) as text
	if(!file)
		return "?"
	return section_name ? "[file]:[line] section [section_name]" : "[file]:[line]"

// ---- constructors of the entries E1 owns ----

/// A reference to another entity: the holder does not own it. Declared by `ref_one(nameof(v), type, ...)`.
/// `by = nameof(id)` finds the targets by id: the instances of `type` whose id var (also `id`) equals the holder's. When the two ends keep the id in
/// differently named vars (a pad's map_pad_link_id names the map_pad_id of its partner), `by` is the holder's var and `target_key` the target's (nameof(map_pad_id), or nameof(/obj/machinery/doorbell_chime::id_tag) when the holder type has no var of that name).
/// Optional starts creates the initial target but does not turn this view into ownership.
/// Its spatial container (if any) owns it; an independent target outlives this reference.
/// `weak = TRUE` (relations proposal D5): the var stores a generation-checked handle, the build generates the accessor (`v()` reads the datum or
/// null; a many reads the live members), and nothing is indexed or published. Nothing runs when the target dies, so on_unlink, on_other_deleted and
/// by = are refused with it: a reader that must react to the death uses a normal ref_one.
/// `unindexed = TRUE`: the write skips the target's reverse index, so the target cannot find this holder: rel_sources() and hops do not see it, and nothing clears
/// the var when the target dies. Only for a link whose target clears it itself (rel_clear() in its on_destroy) and that no reactive read hops over; rel_names() still answers.
/// The constructor arguments and early/starts_after phases are the same as owns_one().
/proc/ref_one(var_name as text, type /*: path */ = null, on_other_deleted = OTHER_CLEAR as num, on_unlink = null as text, by = null as text, key /*: path|text */ = null, target_key = null as text, starts /*: path|text */ = null, starts_args /*: path|/datum/make_args|list(json|path|/datum|/file)|null */ = null, early = FALSE as num, starts_after = null as text, weak = FALSE as num, unindexed = FALSE as num) as /datum/entry
	ref_weak_check("ref_one", var_name, weak, on_other_deleted, on_unlink, by)
	if(unindexed && (weak || on_other_deleted != OTHER_CLEAR || on_unlink || by))
		declare_report("ref_one(\"[var_name]\", unindexed = TRUE): nothing finds the holder from the target, so weak, on_other_deleted, on_unlink and by cannot go with it")
	if(!isnull(starts) && by)
		declare_report("ref_one(): starts and keyed lookup by cannot both initialize the same reference")
		return null
	return entry_make(ENTRY_REF_ONE, key, list("var" = var_name, "type" = type, "on_other_deleted" = on_other_deleted, "on_unlink" = on_unlink, "by" = by, "target_key" = target_key, "starts" = starts, "starts_args" = starts_args, "early" = !!early, "starts_after" = starts_after, "weak" = !!weak, "unindexed" = !!unindexed))

/proc/ref_many(var_name as text, type /*: path */ = null, on_other_deleted = OTHER_CLEAR as num, on_unlink = null as text, by = null as text, key /*: path|text */ = null, target_key = null as text, weak = FALSE as num) as /datum/entry
	ref_weak_check("ref_many", var_name, weak, on_other_deleted, on_unlink, by)
	return entry_make(ENTRY_REF_MANY, key, list("var" = var_name, "type" = type, "on_other_deleted" = on_other_deleted, "on_unlink" = on_unlink, "by" = by, "target_key" = target_key, "weak" = !!weak))

/proc/ref_weak_check(form as text, var_name as text, weak as num, on_other_deleted as num, on_unlink as text, by as text) as null
	if(weak && (on_other_deleted != OTHER_CLEAR || on_unlink || by))
		declare_report("[form](\"[var_name]\", weak = TRUE): a weak reference runs nothing when its target dies and finds nothing by id; on_other_deleted, on_unlink and by are for a normal reference")

/// An owned value: the holder owns it and disposes of it by `on_destroy`. starts = is the starting occupant (a type, nameof(type_var),
/// list(types), PROC_REF, pick_one(), when(cond, T)); starts_args are the constructor arguments of what it creates.
/// `only_if` (nameof(flag)) makes on_destroy conditional: it applies while the holder's flag var is true, else `otherwise` does (a robot's MMI is spilled
/// only once the borg had a mind to give it). `successor` / `successor_var` are where ON_DESTROY_HAND_OVER sends the value: the holder's var naming the successor and the
/// successor's var that takes it.
/// starts_set = list(var = value) configures each starting occupant once it is built (a value through the occupant's set_<var>() when it has one,
/// else written; the camera's assembly starts_set = list(nameof(/obj/item/camera_assembly::state) = 4)). on_lost = PROC_REF(x) runs x(thing) on the
/// holder whenever an occupant leaves the var, however it was filled (it was deleted, or moved out of a contained slot). starts_after = nameof(other)
/// builds this occupant after the one in `other` (declaration order otherwise, ancestors first), so its init or starts_set can read it.
/// lazy = TRUE (the storage contract, code/engine/declare/lazy_state.dm): rarely used state lives in a small owned state datum that does not exist until the
/// first write. The var stays null, a read is `A.burn?.fuel`, and a write goes through the generated accessor `burn_of(A)`, which makes the datum on its first
/// call: `burn_of(A).set_fuel(5)`. It is owned, so it dies with its holder. Needs the type (`owns_one(nameof(burn), /datum/burn_state, lazy = TRUE)`) and no starts.
/// early = TRUE builds the occupant before the holder's Initialize() chain runs (phase 0 of the init contract, final_api.html section 6): a body
/// part the type's own code before `..()` reads (an AI's radio). It cannot read rolls(), which run at the root of the chain.
/proc/owns_one(var_name as text, type /*: path */ = null, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null, starts_args /*: path|/datum/make_args|list(json|path|/datum|/file)|null */ = null, on_destroy = ON_DESTROY_DELETE as num, copy_on_write = FALSE as num, key /*: path|text */ = null, only_if = null as text, otherwise = ON_DESTROY_DELETE as num, successor = null as text, successor_var = null as text, starts_set /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */ = null, on_lost = null as text, starts_after = null as text, early = FALSE as num, lazy = FALSE as num) as /datum/entry
	if(lazy && (isnull(type) || !isnull(starts) || copy_on_write))
		declare_report("owns_one(\"[var_name]\", lazy = TRUE): needs the state type and takes no starts and no copy_on_write")
	return entry_make(ENTRY_OWNS_ONE, key, list("var" = var_name, "type" = type, "starts" = starts, "starts_args" = starts_args, "on_destroy" = on_destroy, "copy_on_write" = copy_on_write, "only_if" = only_if, "otherwise" = otherwise, "successor" = successor, "successor_var" = successor_var, "starts_set" = starts_set, "on_lost" = on_lost, "starts_after" = starts_after, "early" = !!early, "lazy" = !!lazy))

/// A screen element of the client HUD (/datum/hud): the hud owns it, so it goes when the hud does (the mob drops its hud on logout and builds a
/// new one on login). `when_proc = PROC_REF(x)` builds the element with the hud whenever x() on the hud is true; without it, the mob's
/// create_mob_hud() builds it. `owned = FALSE` for an element that a hud screen list (adding, other, extra_screens) already owns: the var
/// only points at it. Read an element through hud_of(M)?.x; a mob with no client has no hud.
/proc/hud_element(var_name as text, type /*: path */, when /*: num|text|/datum/entry|list(/datum/entry) */ = null, owned = TRUE as num, when_proc = null as text) as /datum/entry
	PROC_SLOT(when_proc)
	if(!owned)
		return ref_one(var_name, type)
	when = cond_with_proc(when, when_proc)
	if(isnull(when))
		return owns_one(var_name, type)
	return owns_one(var_name, type, starts = call(/proc/when)(when, type), starts_args = NO_LOC)

/// `count =` makes that many of `starts` (or of `type` when starts is left out): owns_many(nameof(cells), /obj/item/cell, count = 2).
/proc/owns_many(var_name as text, type /*: path */ = null, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null, starts_args /*: path|/datum/make_args|list(json|path|/datum|/file)|null */ = null, on_destroy = ON_DESTROY_DELETE as num, copy_on_write = FALSE as num, key /*: path|text */ = null, count = null as num, only_if = null as text, otherwise = ON_DESTROY_DELETE as num, successor = null as text, successor_var = null as text, starts_set /*: list(text = json|path|/datum|/file|/icon|/proc|list(/datum|path)) */ = null, on_lost = null as text, starts_after = null as text, early = FALSE as num) as /datum/entry
	if(!isnull(count))
		var/made = isnull(starts) ? type : starts
		if(ispath(made))
			starts = list()
			starts[made] = count
		else
			declare_report("owns_many(\"[var_name]\", count = [count]): count needs one type in starts = or type =")
	return entry_make(ENTRY_OWNS_MANY, key, list("var" = var_name, "type" = type, "starts" = starts, "starts_args" = starts_args, "on_destroy" = on_destroy, "copy_on_write" = copy_on_write, "only_if" = only_if, "otherwise" = otherwise, "successor" = successor, "successor_var" = successor_var, "starts_set" = starts_set, "on_lost" = on_lost, "starts_after" = starts_after, "early" = !!early))

/// link_pair(/type::var, /type::var): the macro of code/defines/engine/declare/declare.dm passes each end as the text it was written as.
/// `a_many` / `b_many` say an end is a list var (DM has no way to read a var's declared type; the generator will derive it).
/proc/entry_link(a_text as text, b_text as text, hot = FALSE as num, a_many = FALSE as num, b_many = FALSE as num, key /*: path|text */ = null, a_on_other_deleted = OTHER_CLEAR as num, b_on_other_deleted = OTHER_CLEAR as num, a_on_unlink = null as text, b_on_unlink = null as text, sparse = FALSE as num, holds_while = null as text, a_contributes /*: list(/datum/entry) */ = null, b_contributes /*: list(/datum/entry) */ = null, conflict = REPLACE as num) as /datum/entry
	var/list/a /*: list(null|path|text) */ = link_end(a_text)
	var/list/b /*: list(null|path|text) */ = link_end(b_text)
	if(!sparse && (holds_while || a_contributes || b_contributes))
		declare_report("links([a_text], [b_text]): holds_while and contributes are for a sparse pair (sparse = TRUE)")
	if(conflict != REPLACE && conflict != REFUSE)
		declare_report("links([a_text], [b_text]): conflict is REPLACE or REFUSE")
	return entry_make(ENTRY_LINK, key, list("a_type" = a[1], "a_var" = a[2], "b_type" = b[1], "b_var" = b[2], "hot" = hot, "a_many" = a_many, "b_many" = b_many, "a_on_other_deleted" = a_on_other_deleted, "b_on_other_deleted" = b_on_other_deleted, "a_on_unlink" = a_on_unlink, "b_on_unlink" = b_on_unlink, "sparse" = sparse, "holds_while" = holds_while, "a_contributes" = a_contributes, "b_contributes" = b_contributes, "conflict" = conflict))

/// The base of the CAPABILITIES(T) block header (code/defines/engine/declare/markers.dm): each block is an override of this on T, so a subtype's block
/// does not clash with its parent's. Nothing calls it; the statements of a block are read by `analyze` and compiled for their names and arguments.
/datum/proc/__capabilities() as null
	return

/// links(/type::var, /type::var, hot = FALSE, a_many = FALSE, b_many = FALSE, key = null, a_on_other_deleted =, b_on_other_deleted =, a_on_unlink =, b_on_unlink =,
/// sparse = FALSE, holds_while =, a_contributes =, b_contributes =, conflict = REPLACE | REFUSE):
/// the block-form spelling of a paired relation (`link` is a
/// BYOND reserved word). Only a declaration: `analyze gen declare` rewrites it to entry_link() with each end as text, so this proc is never
/// called; it exists so the compiler and DreamChecker check the entry's name and named arguments inside a CAPABILITIES block.
/// A sparse pair (code/engine/declare/link_state.dm) writes its ends as LINK_END(/type, KEY): the ends live in the holders' engine records, not in vars.
/proc/links(a_end /*: text|/datum|list(/datum) */, b_end /*: text|/datum|list(/datum) */, hot = FALSE as num, a_many = FALSE as num, b_many = FALSE as num, key /*: path|text */ = null, a_on_other_deleted = OTHER_CLEAR as num, b_on_other_deleted = OTHER_CLEAR as num, a_on_unlink = null as text, b_on_unlink = null as text, sparse = FALSE as num, holds_while = null as text, a_contributes /*: list(/datum/entry) */ = null, b_contributes /*: list(/datum/entry) */ = null, conflict = REPLACE as num) as null
	CRASH("links() is a declaration entry read by analyze gen declare; it is never called")

/// "/obj/machinery/power/apc::hacker" -> list(path, "hacker"). The one place a type path is parsed from text: the macro cannot
/// hand over a path and a var name separately.
/proc/link_end(end_text as text) as /list /*returns: list(null|path|text)*/
	var/at = findtext(end_text, "::")
	if(!at)
		stack_trace("link(): [end_text] is not /type::var")
		return list(null, null)
	return list(text2type(copytext(end_text, 1, at)), copytext(end_text, at + 2))

/// A slot: an object that lives inside the holder (section 6). Backed by the containment ledger; the entry is the declaration the
/// ledger, the reach gate and the state-graph's SLOT_CONSTRUCTION read.
/proc/slot(slot_id as text, accepts /*: path|list(path) */ = null, capacity = null as num|text, exposure = null as num, at = null as text, on_destroy = null as num, starts /*: path|text|/datum/entry|list(path|/datum/entry)|list(path = num)|null */ = null, starts_args /*: path|/datum/make_args|list(json|path|/datum|/file)|null */ = null, key /*: path|text */ = null, unit = null as num, quantity = FALSE as num, fits /*: /datum/entry/part|list(/datum/entry/part) */ = null, replace = null as num, replace_by = null as text) as /datum/entry
	return entry_make(ENTRY_SLOT, key, list("id" = slot_id, "accepts" = accepts, "capacity" = capacity, "exposure" = exposure, "at" = at, "on_destroy" = on_destroy, "starts" = starts, "starts_args" = starts_args, "unit" = unit, "quantity" = quantity, "fits" = fits, "replace" = replace, "replace_by" = replace_by))

// DM gives a proc named arguments only when it declares them, so a constructor that takes entries and then options (`when(cond, a, b, reads =
// ...)`) declares ENTRY_SLOTS positional slots for the entries and the options by name. More than that many entries go in one list (a
// bundle): when(cond, list(a, b, c, ...)). A bundle is flattened.
#define ENTRY_SLOTS p1, p2, p3, p4, p5, p6
#define ENTRY_SLOT_LIST list(p1, p2, p3, p4, p5, p6)

/// Entries that exist while a condition holds (an activation whose scope is the condition and whose source is the holder's type).
/// `cond` is a condition as section 5 lists them: nameof(v), a stat or cap key id, not()/all_of()/any_of() of those, or a proc leaf proc_value(PROC_REF(x)) (a lone proc is when_proc() below).
/// `reads` is the var names a proc condition reads, written by hand until E5's generated reads replace it.
/proc/when(cond /*: text|/proc|/datum/entry|num|list(json|/datum/entry|/proc) */, ENTRY_SLOTS /*: /datum/entry|list(/datum/entry)|path */, list/reads /*: list(text|/datum/native_read) */ = null) as /datum/entry
	return entry_make(ENTRY_WHEN, null, list("cond" = cond, "reads" = reads), entry_flatten(ENTRY_SLOT_LIST))

/// when() whose condition is a proc of the holder: when_proc(PROC_REF(x), ...) (x(datum/act/A) returns TRUE or FALSE; CAP_PROC(x) runs on the
/// capability). The condition is kept as proc_value(x), so a text condition of when() is always a var.
/proc/when_proc(handler as text, ENTRY_SLOTS /*: /datum/entry|list(/datum/entry) */, list/reads /*: list(text|/datum/native_read) */ = null) as /datum/entry
	PROC_SLOT(handler)
	return entry_make(ENTRY_WHEN, null, list("cond" = proc_value(handler), "reads" = reads), entry_flatten(ENTRY_SLOT_LIST))

/// extend(key | CAP_X | TAG_X | /datum/act/x, parts...): changes what the type inherits. `parts` are opaque to E1: the engine that owns
/// the addressed thing reads them (E2 for an op key, E4 for an act). drop = "id" relaxes a named requirement.
/proc/extend(key_or_id /*: num|path|text */, ENTRY_SLOTS /*: /datum/entry|list(/datum/entry) */, drop = null) as /datum/entry
	var/list/parts = entry_flatten(ENTRY_SLOT_LIST)
	if(!length(parts) && isnull(drop))
		declare_report("extend([islist(key_or_id) ? "list" : key_or_id]): no parts and no drop: it changes nothing")
		return null
	return entry_make(ENTRY_EXTEND, null, list("target" = key_or_id, "drop" = drop), parts)

/// configure(e1_widget("a", power = 9), variant = /datum/capability/x/other): rebuilds the capability of that id and selector with the params
/// the call names (the ones left out keep their value). configure(loot(chance = 20)) changes the static entry (static_entries.dm) a supertype declared. DM cannot take a capability's params as named arguments of one generic proc, so the
/// constructor call itself carries them.
/proc/configure(changes /*: /datum/entry|/datum/capability */, variant /*: path */ = null, list/reset /*: list(text) */ = null) as /datum/entry
	return entry_make(ENTRY_CONFIGURE, null, list("def" = changes, "variant" = variant, "reset" = reset))

/// without(key): drops an inherited entry by key, or every capability of a CAP id (with a selector, only that one).
/proc/without(target /*: num|text|path|list(text|path) */, selector /*: path|text */ = null) /*returns: list(/datum/capability)|/datum/entry*/
	if(islist(target)) // the legacy `. = without(., /datum/capability/x)` of a capabilities() override
		return capability_list_without(target, selector)
	return entry_make(ENTRY_WITHOUT, null, list("target" = target, "selector" = selector))

/// while_slotted(SLOT_X, entries..., on = ON_CONTENTS | ON_HOLDER): entries applied while an item is in that slot (an activation scoped
/// to the item's time in the slot). A slot-sourced activation is always bound to its source.
/proc/while_slotted(slot_id as text, ENTRY_SLOTS /*: /datum/entry|list(/datum/entry) */, on = ON_HOLDER as num) as /datum/entry
	return entry_make(ENTRY_WHILE_SLOTTED, null, list("slot" = slot_id, "on" = on), entry_flatten(ENTRY_SLOT_LIST))

/// Grants the entries of the value a relation names, from that value's own CAPABILITIES list, while the relation names it
/// (the design's species_capabilities(): a species change is a relation write and an edge of the graph).
/proc/rel_grants(var_name as text, key /*: path|text */ = null) as /datum/entry
	return entry_make(ENTRY_REL_GRANTS, key, list("var" = var_name))

/// A named list of entries or parts, kept in its own file and named by a constructor that returns it. Bundles flatten in list order.
/proc/entry_flatten(list/entries /*: list(/datum/entry) */) as /list /*returns: list(/datum/entry)*/
	. = list()
	for(var/entry in entries)
		if(islist(entry))
			. += entry_flatten(entry)
		else if(!isnull(entry))
			. += entry

/// A generic entry of a kind the engine that owns it has no constructor for yet (a fixture's stand-in for op() or contributes()):
/// entry_of("op", "toggle", e1, ...). The kind, an optional key, up to four children (entries, parts) and a closed set of named arguments
/// the fixtures use: stat, value, text, needs, from, into.
/proc/entry_of(kind as text, key = null as text, e1 /*: /datum/entry|list(/datum/entry) */ = null, e2 /*: /datum/entry|list(/datum/entry) */ = null, e3 /*: /datum/entry|list(/datum/entry) */ = null, e4 /*: /datum/entry|list(/datum/entry) */ = null, stat = null as num, value = null as num, text = null as text, needs /*: /datum/entry/part|list(/datum/entry/part) */ = null, from = null as text, into = null as text) as /datum/entry
	var/list/named /*: list(text = /datum/entry/part|list(/datum/entry/part)|num|text) */ = list()
	if(!isnull(stat))
		named["stat"] = stat
	if(!isnull(value))
		named["value"] = value
	if(!isnull(text))
		named["text"] = text
	if(!isnull(needs))
		named["needs"] = needs
	if(!isnull(from))
		named["from"] = from
	if(!isnull(into))
		named["into"] = into
	return entry_make(kind, key, named, entry_flatten(list(e1, e2, e3, e4)))
