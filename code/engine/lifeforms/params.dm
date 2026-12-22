// param(var, schema, default =, required =, pos =) and make(type, at =, name = value...): named, typed constructor arguments, set before init
// (doc/rewrite/final_api.html section 6 "Lifecycle forms", form 2).
//
//	CAPABILITIES(/obj/item/paper)
//		param(nameof(info), schema_text(max_len = MAX_PAPER_MESSAGE_LEN))
//		param(nameof(stamped_by), schema_ref(/mob))
//	CAPABILITIES(/obj/effect/decal/cleanable/blood)
//		param(nameof(blood_dna), map_of(schema_text(), schema_text()), pos = 1)    // new /obj/effect/decal/cleanable/blood(loc, dna) still works
//	CAPABILITIES(/obj/machinery/autolathe)
//		built_from(nameof(component_parts))
//
//	var/obj/item/paper/P = make(/obj/item/paper, at = src, info = text, stamped_by = OWNER)
//	make(/obj/machinery/autolathe, at = frame.loc, parts = frame.take_parts())
//
// A param is a var the creator sets: its value is in place before the type's init code runs (before rolls(), which a given value suppresses).
// `schema` is a value schema (section 4: int(), num(), schema_text(), schema_ref(type), enum(), ...) or a type path (shorthand for schema_ref);
// a given value is checked against it, and a refused one is reported and replaced by the default. `default =` is a constant or PROC_REF(x)
// of the holder, used when nothing gave a value (the map, make(), a positional argument). `required = TRUE` reports an instance made without
// one. `pos = N` maps the N-th constructor argument after the location (new T(loc, a, b): a is pos 1) to the param, so a caller not yet moved
// to make() keeps working; the codemod moves the callers it can see. A subtype that maps a position an ancestor already maps says so with
// `overrides = TRUE` (`analyze` rejects a silent takeover, and an `overrides = TRUE` that takes over nothing). `analyze` also rejects a
// `new /T(loc, x, ...)` whose argument at a position no param(pos =) of /T takes and no New()/Initialize() of /T reads (a dead argument).
//
// make() is generated (analyze gen declare writes it into code/engine/_generated/declare.dm): its named parameters are every name a param()
// declares anywhere, so DM and DreamChecker check each call, and `analyze` checks that the made type declares each name it is given and every
// required one. OWNER as a value is the caller (`by =`, default: the instance whose code is running the make is unknown to DM, so pass it).
//
// built_from(nameof(var)) takes make(..., parts = list(...)): the parts move into the instance and the var holds them, before init.
//
// `apply = PROC_REF(x)` is for a param the type puts into effect through a setter (a material key, a colour, a lifespan): x(value) runs at
// init, after the capabilities and initial contents (where the old `Initialize(mapload, arg)` called it after `..()`), with the param's value,
// given or not. A subtype that only changed the value passed up (`..(mapload, MAT_IRON)`) sets the var's default instead.
//
//	CAPABILITIES(/obj/structure/simple_door)
//		param(nameof(material_name), pos = 1, apply = PROC_REF(set_material))
//	/obj/structure/simple_door/iron
//		material_name = MAT_IRON
//
// `early = TRUE` (with `apply =`) runs the setter in phase 0 instead: after the early children (owns_*(early = TRUE)) and before the Initialize()
// chain, so a parent's code and every form of the root see what it set. Only for a setter whose output the chain reads (a human's species builds its
// body, which everything of the human reads). The params are checked and defaulted first (as at the root) and the setter gets the same value.
//
//	CAPABILITIES(/mob/living/carbon/human)
//		param(nameof(species_at_make), apply = PROC_REF(set_species), early = TRUE)
//
// A positional argument that is null is not given: the var keeps its default (the `arg || default` the old overrides wrote).
//
// `keep = FALSE` is for a value init only builds from: a mob a statue copies, the assembly a door is built from. The setters (apply =) and
// an Initialize() that remains read it; when Initialize() has returned (an atom) or the init ran (a plain datum), the var goes back to its
// compiled default, so the instance holds no reference to it.

/proc/param(var_name as text, schema /*: /datum/schema|path */ = null, default = null as num|text, required = FALSE as num, pos = null as num, apply = null as text, keep = TRUE as num, overrides = FALSE as num, early = FALSE as num) as /datum/entry
	if(!istext(var_name))
		declare_report("param(): the var is nameof(var), got [var_name]")
		return null
	if(ispath(schema, /datum))
		schema = schema_ref(schema)
	if(!isnull(apply) && !istext(apply))
		declare_report("param([var_name]): apply = is PROC_REF(x), got [apply]")
		apply = null
	if(early && !apply)
		declare_report("param([var_name]): early = TRUE needs an apply = (phase 0 runs the setter)")
		early = FALSE
	return entry_make(ENTRY_PARAM, "param:[var_name]", list("var" = var_name, "schema" = schema, "default" = default, "required" = !!required, "pos" = pos, "apply" = apply, "keep" = !!keep, "overrides" = !!overrides, "early" = !!early))

/proc/built_from(var_name as text) as /datum/entry
	return entry_make(ENTRY_BUILT_FROM, "built_from", list("var" = var_name))

/// What a make() call hands the instance it makes: read in /atom/New() (or /datum/New()) before anything of the type runs.
/datum/make_args
	/// Only the private join factory requests a deferred child publication boundary.
	var/private_root = FALSE as num
	/// param name -> value (OWNER already resolved).
	var/list/values //: list(text = json|path|/datum)
	/// The creator: OWNER's value, and the stream the instance rolls from.
	var/datum/by
	/// built_from() parts.
	var/list/parts //: list(/obj/item)
	/// The type make() was asked for: a plain datum's New() takes only a record of its own type.
	var/made_type //: path /datum

/// The placeholder OWNER names (a type path, so it travels in a list): replaced by the creator wherever a make() or starts_args value holds it.
/datum/lifeform_owner

/// The placeholder NO_LOC names: first in starts_args, the occupant is constructed without its holder as the first argument (starts_construct()).
/datum/lifeform_no_loc

/// `value` with OWNER replaced by `owner` (a list is copied, one level deep).
/proc/owner_resolve(value, datum/owner) /*returns: param(value)|/datum|nested(num|text|path|/datum|/client|/file|/icon|/proc|null)*/
	if(value == OWNER)
		return owner
	if(islist(value))
		var/list/L = value
		if(!(OWNER in L))
			return value
		var/list/out = L.Copy()
		for(var/i in 1 to length(out))
			if(out[i] == OWNER)
				out[i] = owner
		return out
	return value

/// make_args(name = value, ...) for a starts_args: the named params of what starts = makes, with OWNER the holder. The generated make_args()
/// has the same named parameters as make(); this is its body.
/proc/make_args_build(list/given) as /datum/make_args
	var/datum/make_args/M = new
	M.values = given
	return M

/// The body of the generated make(): checks the names against the type's declaration, builds the record and creates the instance with it.
/proc/make_build(type /*: path /datum */, at /*: /atom */, datum/by, list/parts /*: list(/obj/item) */, list/given) as /datum
	if(istext(type))
		// A VARIANT() reference: the parent type, with the row key as the `variant` param.
		given = given ? given.Copy() : list()
		var/slash = findlasttext(type, "/")
		given["variant"] = copytext(type, slash + 1)
		type = text2type(copytext(type, 1, slash))
	if(!ispath(type, /datum))
		CRASH("make([type]): not a type")
	var/datum/make_args/M = new
	M.by = by // ALLOW(ownership): a make() record names its creator for one construction and is dropped after
	M.parts = parts
	M.values = list()
	for(var/name in given)
		M.values[name] = owner_resolve(given[name], by)
	if(ispath(type, /atom))
		if(ispath(type, /turf))
			var/turf/T = get_turf(at)
			return T?.replace_surface(type)
		return new type(at, M)
	M.made_type = type
	LAZYADD(GLOB.make_pending, M)
	var/datum/D
	try
		D = new type
	catch(var/exception/fault)
		if(GLOB.make_pending)
			GLOB.make_pending -= M // a stale record would be taken by the New() of every datum made after it
		throw fault
	if(GLOB.make_pending)
		GLOB.make_pending -= M
	if(!QDELETED(D) && (table_of(D).hook_flags & ENGINE_HOOK_AFTER_INIT))
		after_init_arm(D, FALSE) // a plain datum's init is complete when its whole New() chain has returned: params first, then every New()
	return D

/// make() records of plain datums being made now (innermost last): /datum/New() takes the top one for an instance of its type.
GLOBAL_LIST_EMPTY(make_pending) //: list(/datum/make_args)
/// instance -> param names a creator gave (make() or a positional argument), until its preinit checks them.
/// A real global: atoms are made (and take positional params) while the globals are still being made.
GLOBAL_REAL_VAR(list/param_given) //: list(/datum = list(text))

/// /atom/New(loc, ...) with more than a location: a make() record, or positional arguments a param(pos =) takes. Writes the values before init.
/// Returns TRUE when it consumed a make() record (the caller drops it from the arguments Initialize() gets).
/proc/lifeform_new_args(atom/A, list/new_args) as num
	var/datum/make_args/M = new_args[2]
	if(istype(M))
		if(M.private_root && !A.loc)
			A.datum_flags |= DF_PRIVATE_ROOT
		make_apply(A, M)
		return TRUE
	var/datum/type_table/T = type_table_store?[A.type] || table_of(A)
	if(!(T.hook_flags & ENGINE_HOOK_LIFEFORMS))
		return FALSE
	var/datum/lifeform_plan/P = lifeform_plan_of(A)
	if(!P.param_pos)
		return FALSE
	var/list/given /*: list(text) */ = list()
	for(var/i in 2 to length(new_args))
		var/var_name = P.param_pos["[i - 1]"]
		if(var_name && !isnull(new_args[i]))
			param_write(A, var_name, new_args[i])
			given += var_name
	if(length(given))
		LAZYINITLIST(param_given)
		param_given[A] = given
	return FALSE

/// Writes a make() record's values onto the instance being made, before its init: params, then the built_from parts.
/proc/make_apply(datum/D, datum/make_args/M) as null
	var/list/given = list()
	for(var/name in M.values)
		if(!(name in D.vars))
			declare_report("make([D.type]): [name] is not a var of the type")
			continue
		param_write(D, name, M.values[name])
		given += name
	if(M.parts)
		var/datum/lifeform_plan/P = lifeform_plan_of(D)
		var/datum/centry/C = P.built_from?[1]
		if(!C)
			declare_report("make([D.type], parts = ...): the type declares no built_from()")
		else
			var/datum/entry/E = C.item
			var/list/held /*: list(/atom/movable) */ = list()
			for(var/atom/movable/part in M.parts)
				if(isatom(D))
					part.move_for_construction(D)
				held += part
			if(!D.set_var_by_name(E.args["var"], held))
				declare_report("params.dm: [D.type].[E.args["var"]] refused the engine's value: it does not fit the var's declared type")
			given += E.args["var"]
	if(M.by && !QDELETED(M.by))
		// The made instance rolls from its creator's stream: the creator's live roller while it initializes, else its seed text and a serial.
		var/datum/roller/creator = GLOB.roll_rollers[M.by]
		var/base = creator ? "[creator.base]/[++creator.children]" : "[roll_base_for(M.by)]/[++GLOB.roll_serial]"
		GLOB.roll_rollers[D] = new /datum/roller(base)
	if(length(given))
		LAZYINITLIST(param_given)
		param_given[D] = given

/// At preinit: each param checked against its schema, defaulted when nothing gave it, and a missing required one reported.
/proc/params_preinit(datum/holder, datum/lifeform_plan/P, mapload as num) as null
	var/list/given /*: list(text) */ = param_given?[holder]
	if(given)
		if(param_given)
			param_given -= holder
	for(var/datum/centry/C as anything in P.params)
		var/datum/entry/E = C.item
		var/var_name = E.args["var"]
		if(!(var_name in holder.vars))
			continue
		var/value = holder.get_var_by_name(var_name)
		var/was_given = (var_name in given) || value != holder.initial_var_by_name(var_name)
		if(!was_given)
			var/default = E.args["default"]
			if(istext(default) && hascall(holder, default))
				if(!holder.set_var_by_name(var_name, call_named(holder, default)))
					declare_report("params.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")
			else if(!isnull(default))
				if(!holder.set_var_by_name(var_name, default))
					declare_report("params.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")
			else if(E.args["required"])
				declare_report("[C.origin]: [holder.type] was made without its required param [var_name] (make(..., [var_name] = ...))")
			continue
		var/datum/schema/S = E.args["schema"]
		if(istype(S) && !isnull(value))
			var/list/checked = schema_check(S, value, FALSE, holder)
			if(checked[1] == SCHEMA_REJECT)
				declare_report("[C.origin]: [holder.type].[var_name] = [value] refused by its schema: [checked[2]]")
				if(!holder.set_var_by_name(E.args["var"], holder.initial_var_by_name(E.args["var"])))
					declare_report("params.dm: [holder.type].[E.args["var"]] refused the engine's value: it does not fit the var's declared type")
			else
				if(!holder.set_var_by_name(var_name, checked[1]))
					declare_report("params.dm: [holder.type].[var_name] refused the engine's value: it does not fit the var's declared type")

/// /datum/New() of a type declaring a form: the top make() record of its type, if one is pending.
/proc/make_pending_for(datum/D) as /datum/make_args
	for(var/i in length(GLOB.make_pending) to 1 step -1)
		var/datum/make_args/M = GLOB.make_pending[i]
		if(M.made_type != D.type)
			continue
		make_apply(D, M)
		GLOB.make_pending.Cut(i, i + 1)
		return M
	return null

/// Writes a param before init: a declared relation var through rel_set() (its back-reference and teardown are the relation layer's), any
/// other var directly, as a map edit would.
/// The relation write publishes, but nothing the forms joined exists yet (the plan's init has not run): param_writing tells
/// lifeform_published() to stay out, and lifeform_init() computes and joins from the written value (a derives() recomputed here crashed).
/proc/param_write(datum/D, var_name as text, value) as null
	if(own_table_of(D).entries?[var_name])
		param_writing++
		try
			rel_set(D, var_name, value)
		catch(var/exception/e)
			param_writing--
			throw e
		param_writing--
		return
	if(!D.set_var_by_name(var_name, value))
		declare_report("params.dm: [D.type].[var_name] refused the engine's value: it does not fit the var's declared type")

/// Above 0 while param_write() writes a relation before init (lifeform_published() ignores the write). A real global: atoms take
/// positional params while the globals are still being made.
GLOBAL_REAL_VAR(param_writing) = 0 as num

/// At init: each param declared with apply = is put into effect through its setter, with its value (given, defaulted or the compiled one).
/// The keep = FALSE params are marked to drop when Initialize() returns (params_drop()).
/proc/params_apply(datum/holder, datum/lifeform_plan/P) as null
	for(var/datum/centry/C as anything in P.param_applies)
		var/datum/entry/E = C.item
		var/var_name = E.args["var"]
		try
			call_named(holder, E.args["apply"], holder.get_var_by_name(var_name))
		catch(var/exception/e)
			report_caught_exception(e, "param([var_name], apply = [E.args["apply"]]) on [holder.type]")
		if(QDELETED(holder))
			return
	if(P.param_drops)
		if(!param_drop_pending)
			param_drop_pending = list()
		param_drop_pending[holder] = TRUE

/// instance -> TRUE once phase 0 checked and defaulted its params (params_early()); lifeform_preinit() then does not repeat it. A real global:
/// atoms initialize while the globals are still being made.
GLOBAL_REAL_VAR(list/param_early_done) //: list(/atom = num)

/// Phase 0 (InitAtom(), after the early children, before the Initialize() chain): the params are checked and defaulted, then each param declared
/// with early = TRUE is put into effect through its setter. Returns TRUE when it ran.
/proc/params_early(atom/A, mapload as num) as num
	var/datum/lifeform_plan/P = lifeform_plan_of(A)
	if(!P.param_early)
		return FALSE
	params_preinit(A, P, mapload)
	if(!param_early_done)
		param_early_done = list()
	param_early_done[A] = TRUE
	for(var/datum/centry/C as anything in P.param_early)
		var/datum/entry/E = C.item
		var/var_name = E.args["var"]
		try
			call_named(A, E.args["apply"], A.get_var_by_name(var_name))
		catch(var/exception/e)
			report_caught_exception(e, "param([var_name], apply = [E.args["apply"]], early = TRUE) on [A.type]")
		if(QDELETED(A))
			return TRUE
	if(P.param_drops)
		if(!param_drop_pending)
			param_drop_pending = list()
		param_drop_pending[A] = TRUE
	return TRUE

/// instance -> TRUE while it holds keep = FALSE params to drop (InitAtom() drops them when Initialize() returns). A real global: atoms
/// initialize while the globals are still being made.
GLOBAL_REAL_VAR(list/param_drop_pending) //: list(/datum = num)

/// Drops `holder`'s keep = FALSE params: each var goes back to its compiled default.
/proc/params_drop(datum/holder) as null
	if(param_drop_pending)
		param_drop_pending -= holder
	if(QDELETED(holder))
		return
	var/datum/lifeform_plan/P = lifeform_plan_of(holder)
	for(var/datum/centry/C as anything in P.param_drops)
		var/datum/entry/E = C.item
		var/var_name = E.args["var"]
		// A var a relation declares goes through the relation, or the target keeps a back-edge to a holder that no longer names it.
		var/kind = rel_kind(holder, var_name)
		if(kind == OWNK_OWN)
			rel_take(holder, var_name) // detached, not disposed: a param was handed to the holder, never created by it
		else if(kind)
			rel_set(holder, var_name, null)
		else
			if(!holder.set_var_by_name(E.args["var"], holder.initial_var_by_name(E.args["var"])))
				declare_report("params.dm: [holder.type].[E.args["var"]] refused the engine's value: it does not fit the var's declared type")

/// Construction transport policies are provided by the world library.
/turf/proc/replace_surface(type) as /turf
	return

/atom/movable/proc/move_for_construction(atom/holder) as num
	return
