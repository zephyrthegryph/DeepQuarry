// Destroy postcondition (doc/rewrite/archive/object_model_core.md, lifecycle section).
//
// After a destroy transaction's links have run and Destroy() has returned,
// nothing on the object should still reach a deleted object. BYOND frees by
// reference count, so two deleted objects that still point at each other are
// never freed, and a reference search from live roots can't see the cycle
// (the /datum/reagents -> reagent_by_id -> reagent.holder -> reagents loop
// that hard-deleted every holder once `reagent_by_id = null` was dropped).
//
// lifecycle_leak_lines(D) lists every var of D (tmp vars included) that
// still holds a deleted datum -- directly, or in a list as a key or value --
// which still reaches D back through one of its own vars: a cycle among
// deleted objects. In strict mode it also lists any non-tmp var still holding
// any datum, deleted or live (noisy on legacy types; a debugging aid). Exempt: BYOND's built-in vars, the lifecycle bookkeeping vars below,
// vars equal to their initial value, and KEEP_AFTER_DESTROY vars. Text (handles), numbers
// and type paths never match.
//
// Test builds run it on every destroy and report each line as
// "LIFECYCLE LEAK: [type].[var] still holds [what] after Destroy" through
// lifecycle_report() (a runtime: the run fails). Servers run it only while
// GLOB.lifecycle_leak_check is set ("Toggle Lifecycle Leak Check" verb,
// verbs.dm). SSgarbage prints the same lines for an object it failed to
// collect.

/// 0 off, 1 deleted-object references (the default in test builds), 2 strict
/// (also live datums held by non-tmp vars).
#if defined(UNIT_TESTS) && !defined(BENCHMARK)
GLOBAL_VAR_INIT(lifecycle_leak_check, 1)
#else
GLOBAL_VAR_INIT(lifecycle_leak_check, 0) //: num|null
#endif

/// The postcondition's time since boot, in ms (destroy_transaction_phases(): it is outside the phase table). A teardown's stage line and
/// the turf change cost test read it to tell the check's share of a destroy from the destroy's own work.
GLOBAL_VAR_INIT(lifecycle_postcondition_ms, 0) //: num

/// Var names never checked: BYOND built-ins and the framework's own
/// bookkeeping (cleared or read by qdel/SSgarbage themselves).
GLOBAL_LIST_INIT(lifecycle_leak_ignored_names, list( //: list(text = num)
	"type" = TRUE, "parent_type" = TRUE, "vars" = TRUE, "tag" = TRUE,
	"gc_destroyed" = TRUE, "datum_flags" = TRUE, "weak_reference" = TRUE,
	// atom / movable / mob / client built-ins
	"loc" = TRUE, "locs" = TRUE, "contents" = TRUE, "overlays" = TRUE, "underlays" = TRUE,
	"verbs" = TRUE, "vis_contents" = TRUE, "vis_locs" = TRUE, "filters" = TRUE,
	"appearance" = TRUE, "icon" = TRUE, "screen_loc" = TRUE, "x" = TRUE, "y" = TRUE, "z" = TRUE,
	"client" = TRUE, "group" = TRUE, "areas" = TRUE, "particles" = TRUE, "render_source" = TRUE,
))

/// Per type: the names of D's vars worth looking at (not ignored, not
/// KEEP_AFTER_DESTROY), and which of them are tmp (issaved() is FALSE for tmp, const,
/// static and global vars). Cached once per type.
/proc/lifecycle_leak_candidates(datum/D) as /list /*returns: tuple(list(text), list(text))*/
	return CACHED_KEY(lifecycle_leak_candidates, D.type, D)

DECLARE_SHARED_CACHE(lifecycle_leak_candidates, GLOBAL_PROC_REF(build_lifecycle_leak_candidates), SC_NEVER) //: list(path = list(text))

/proc/build_lifecycle_leak_candidates(datum/D) as /list /*returns: tuple(list(text), list(text))*/
	var/list/ignored /*: list(text = num) */ = GLOB.lifecycle_leak_ignored_names
	// KEEP_AFTER_DESTROY vars are skipped. Shared vars are not skipped by name: a held value is
	// skipped only when it is proven a registered instance (lifecycle_leak_datum()).
	var/list/keep /*: list(text) */ = own_table_of(D).keep_vars
	var/list/names = list()
	var/list/tmp_names = list()
	for(var/name in D.vars)
		if(ignored[name] || (keep && (name in keep)))
			continue
		names += name
		if(!D.saved_var_by_name(name))
			tmp_names[name] = TRUE
	return list(names, tmp_names)

/// The name of a var of `X` that still reaches `D` (directly, or as a member
/// of a list var), or null.
/proc/lifecycle_leak_backref(datum/X, datum/D) as text
	var/list/names = lifecycle_leak_candidates(X)[1]
	for(var/name in names)
		var/value = X.get_var_by_name(name)
		if(value == D)
			return name
		if(islist(value))
			var/list/L = value
			if(D in L)
				return name
	return null

/// Describes the held `thing` if it is a leak from `D`, else null. A deleted
/// datum that still reaches D back is a cycle between deleted objects (never
/// freed, invisible to a reference search); strict also reports any held datum.
/proc/lifecycle_leak_datum(datum/D, datum/thing, strict as num) as text
	if(is_registered(thing) || is_flyweight(thing))
		return null
	if(QDELETED(thing))
		var/back = lifecycle_leak_backref(thing, D)
		if(back)
			return "deleted [thing.type], which holds it back through [thing.type].[back] (a cycle of deleted objects is never freed)"
		return strict ? "deleted [thing.type]" : null
	return strict ? "live [thing.type]" : null

/// Describes `value` (a var of `D`) if it is a leak, else null.
/proc/lifecycle_leak_describe(datum/D, value, strict as num) as text
	if(isdatum(value))
		return lifecycle_leak_datum(D, value, strict)
	if(!islist(value))
		return null
	var/list/L = value
	var/n = 0
	for(var/key in L)
		if(++n > 256) // a huge list is looked at in part
			break
		if(isdatum(key))
			var/what = lifecycle_leak_datum(D, key, strict)
			if(what)
				return "a list with [what] in it"
		// Assoc values: only a text or datum key can be looked up without
		// indexing a plain list by position.
		if(istext(key) || isdatum(key))
			var/list_value = L[key]
			if(isdatum(list_value))
				var/what = lifecycle_leak_datum(D, list_value, strict)
				if(what)
					var/datum/key_datum = isdatum(key) ? key : null
					return "a list with [what] in it (at key [key_datum ? "[key_datum.type]" : key])"
	return null

/// "LIFECYCLE LEAK: ..." lines for every var of `D` still reaching a deleted
/// object that reaches D back (strict: any object). Cheap enough to run on
/// every destroy in test builds: one cached name list per type, one vars[]
/// read per name, and a back-reference scan only for deleted objects held.
/proc/lifecycle_leak_lines(datum/D, strict = FALSE as num) as /list /*returns: list(text)*/
	var/list/candidates = lifecycle_leak_candidates(D)
	var/list/names = candidates[1]
	var/list/tmp_names = candidates[2]
	var/list/lines /*: list(text) */
	for(var/name in names)
		var/value = D.get_var_by_name(name)
		if(isnull(value) || istext(value) || isnum(value) || ispath(value))
			continue
		if(value == D.initial_var_by_name(name))
			continue
		var/what = lifecycle_leak_describe(D, value, strict && !tmp_names[name])
		if(what)
			LAZYADD(lines, "LIFECYCLE LEAK: [D.type].[name] still holds [what] after Destroy")
	return lines

/// Phase 9 (test builds, or while the check is switched on): the postcondition.
/proc/lifecycle_postcondition(datum/D) as null
	var/level = GLOB.lifecycle_leak_check
	if(!level)
		return
	for(var/line in lifecycle_leak_lines(D, level >= 2))
		lifecycle_report(line)

ADMIN_VERB(toggle_lifecycle_leak_check, R_DEBUG, "Toggle Lifecycle Leak Check", "Cycles the destroy postcondition (LIFECYCLE LEAK runtimes) off / deleted-cycles / strict for this round.", ADMIN_CATEGORY_DEBUG_MISC)
	GLOB.lifecycle_leak_check = (GLOB.lifecycle_leak_check + 1) % 3
	var/static/list/level_names /*: list(text) */ = list("off", "deleted-object cycles", "strict")
	var/level_name = level_names[GLOB.lifecycle_leak_check + 1]
	log_admin("[key_name(user)] set the lifecycle leak check to [level_name].")
	message_admins("[key_name_admin(user)] set the lifecycle leak check to [level_name].")
