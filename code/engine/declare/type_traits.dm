// Type traits, the trait blocks of base types (doc/rewrite/final_api.html section 1, "Trait blocks"): per-type data a domain owns, declared in the type's CAPABILITIES
// block instead of as vars on a base type.
//
//	CAPABILITIES(/obj/machinery/firealarm)
//		configure(uses_power(channel = ENVIRON, idle = 2, active = 6))
//
// A trait kind is a static singleton entry (code/engine/declare/static_entries.dm): read without an instance, compiled the first time a type
// under it is asked for, parents first. The base type of a domain declares the trait with its defaults; a subtype changes what it inherits with
// configure(kind(...)), naming only what changes (an argument left null is inherited). Each type ends up with one shared, read-only
// /datum/type_trait of the kind, built the first time a type of its table reads it: type_trait_of(holder, kind) reads it with no instance cost.
//
// A value that changes at run time (a machine whose parts set its draw) is an override: type_trait_own(holder, kind) gives the holder its own copy
// (copy on write: a row of the per_type_copies table keyed by slot, code/engine/lifeforms/per_type.dm, never a var on the base type), and the domain's setter writes it and publishes the change under the key
// its readers declare. A holder that never writes keeps reading the shared one.
//
// A new trait: a /datum/type_trait subtype with one var per value (and copy_values()), a constructor proc returning entry_make(kind, null, list(args)), STATIC_ENTRY(kind)
// and an /datum/entry_engine/type_trait subtype naming the two. The domain's reader (power_of(M)) is type_trait_of() typed.

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/type_trait)
/// The values of one trait kind for one type (shared, read-only) or one holder (its override).
/datum/type_trait
	/// The entry kind this trait is declared by.
	var/kind //: text|null

/// Sets the values an entry names (null arguments are left as they are: inherited, or the datum's default).
/datum/type_trait/proc/apply_args(list/named) as null
	for(var/name in named)
		if(isnull(named[name]))
			continue // not named: inherited
		var/value = named[name] == TRAIT_NONE ? null : named[name] // TRAIT_NONE: a subtype that sets the value to nothing
		if(!(name in vars))
			stack_trace("[type]: the trait has no value [name]")
			continue
		if(!set_var_by_name(name, value))
			declare_report("type_traits.dm: [src.type].[name] refused the engine's value: it does not fit the var's declared type")

/// Writes this trait's values into `into` (a fresh one of the same type). A subtype copies its own vars.
/datum/type_trait/proc/copy_values(datum/type_trait/into) as null
	return

/// A copy the holder may write (type_trait_own()).
/datum/type_trait/proc/copy() as /datum/type_trait
	var/datum/type_trait/made = new type
	made.kind = kind
	copy_values(made)
	return made

/datum/entry_engine/type_trait
	static_kind = TRUE
	singleton = TRUE
	/// The /datum/type_trait subtype this kind builds.
	var/trait_type = /datum/type_trait //: path
	/// The key the kind's reader READS_AS: set_trait() publishes it.
	var/publish_key as text|null
	/// The base type the kind is declared on (a holder outside it has no such trait).
	var/base_type = /datum //: path
	/// Old var name -> field: the base-type vars the trait replaced, which a map edit or VV may still name ("active_power_usage" = "active").
	var/list/var_names //: list(text = text)

/// A subtype's configure(kind(...)) over the inherited declaration: what it does not name stays.
/datum/entry_engine/type_trait/merge(datum/entry/old, datum/entry/changes)
	var/list/merged = old.args ? old.args.Copy() : list()
	for(var/name in changes.args)
		if(!isnull(changes.args[name]))
			merged[name] = changes.args[name]
	return entry_make(kind, null, merged)

/// The shared trait of a table: one per distinct declaring entry (entries are interned, so a subtype table that inherits its declaration
/// unchanged holds the very entry its parent's does, and every table that holds one entry reads the same trait object).
/datum/entry_engine/type_trait/static_build(datum/type_table/T, datum/centry/C)
	var/datum/entry/E = C.item
	if(!E)
		return null
	return CACHED_KEY(type_traits_of_entry, E.sig, E, trait_type)

/// Interned declaring entry's signature (its kind included) => the type trait built from it: built the first time a table holding the entry is read,
/// never invalidated (entries are immutable).
DECLARE_SHARED_CACHE(type_traits_of_entry, GLOBAL_PROC_REF(type_trait_build), SC_NEVER) //: list(text = /datum/type_trait)

/// The type_traits_of_entry builder: a trait of `trait_type` holding entry `E`'s arguments.
/proc/type_trait_build(datum/entry/E, trait_type /*: path */) as /datum/type_trait
	var/datum/type_trait/made = new trait_type
	made.kind = E.kind
	made.apply_args(E.args)
	return made

/// kind -> the trait a type with no declaration reads (the datum's defaults).
GLOBAL_LIST_EMPTY(type_trait_defaults) //: list(text = /datum/type_trait)

/// The trait of `kind` that `holder` reads: its own override, else its type's declaration, else the kind's defaults. Read only.
/proc/type_trait_of(datum/holder, kind as text) as /datum/type_trait
	READS_FROM() // the domain's reader names the key it reads as (READS_AS), and its setters publish it
	if(isnull(holder))
		return type_trait_default(kind) // a read through an empty slot (worn?.x): the kind's defaults
	if(GLOB.per_type_copies[kind]) // only a kind some holder copied on write has an instance's own trait to look for
		var/datum/type_trait/own = per_type_copy_peek(holder, kind)
		if(own)
			return own
	var/datum/type_table/T = CACHED(static_tables, holder.type) // static_table_of() and static_built_of(), inlined: this read runs on every trait read
	var/datum/type_trait/shared = T?.static_built?[kind]
	if(isnull(shared) && T)
		shared = static_built_of(T, kind)
	if(shared)
		return shared
	return type_trait_default(kind)

/// The trait of `kind` that `type` declares (no instance), or the kind's defaults.
/proc/type_trait_of_type(type /*: path */, kind as text) as /datum/type_trait
	READS_FROM() // declared per type: constant once built
	return type_trait_shared(type, kind) || type_trait_default(kind)

/// The shared trait of `kind` that `type`'s table declares, or null.
/proc/type_trait_shared(type /*: path */, kind as text) as /datum/type_trait
	return static_built_of(static_table_of(type), kind)

/// The kind's defaults (a type under no declaration).
/proc/type_trait_default(kind as text) as /datum/type_trait
	var/datum/type_trait/known = GLOB.type_trait_defaults[kind]
	if(known)
		return known
	var/trait_type = /datum/type_trait
	for(var/datum/entry_engine/type_trait/engine_type /*: path /datum/entry_engine/type_trait */ as anything in subtypesof(/datum/entry_engine/type_trait))
		if(engine_type::kind == kind)
			trait_type = engine_type::trait_type
			break
	var/datum/type_trait/made = new trait_type
	made.kind = kind
	GLOB.type_trait_defaults[kind] = made
	return made

/// `holder`'s own copy of its trait of `kind`, made on first use (copy on write): the one a domain's setter writes.
/proc/type_trait_own(datum/holder, kind as text) as /datum/type_trait
	var/datum/type_trait/own = per_type_copy_peek(holder, kind)
	if(own && !GLOB.type_trait_interned[own])
		return own
	var/datum/type_trait/shared = own || type_trait_of(holder, kind) // an interned variant is shared: a private write copies it
	own = shared.copy()
	own.kind = kind
	return per_type_copy_make(holder, kind, own)

/// Sets one field of `holder`'s trait of `kind` at run time: the holder's own copy (copy on write), then the kind's key is published so readers
/// follow. Returns TRUE when the value changed. The domain setters (set_active_power_usage(), set_hitsound()) are this with a fixed field.
/// trait -> field -> value text -> the interned variant trait that write makes of that trait (set_trait()); and variant -> TRUE. Round-long: a variant is a
/// flyweight like the type's own trait, and the table stays as small as the set of distinct writes.
GLOBAL_LIST_EMPTY(type_trait_variants) //: list(/datum/type_trait = list(text = list(text = /datum/type_trait)))
GLOBAL_LIST_EMPTY(type_trait_interned) //: list(/datum/type_trait = num)

/proc/set_trait(datum/holder, kind as text, field as text, value) as num
	var/datum/type_trait/now = type_trait_of(holder, kind)
	if(!(field in now.vars))
		stack_trace("set_trait: [kind] has no field [field]")
		return FALSE
	if(now.get_var_by_name(field) == value)
		return FALSE
	// Copy on write, shared: instances that make the same write to the same trait (every item of one blueprint sets the same fields) hold one interned
	// variant, not a copy each. A variant is read-only; a holder writing it again moves to the next variant (or a private copy, for a value that is not
	// plain data), so no holder ever writes a trait another holder reads.
	var/datum/type_trait/own = per_type_copy_peek(holder, kind)
	var/datum/type_trait/target
	if((!own || GLOB.type_trait_interned[own]) && (isnull(value) || isnum(value) || istext(value) || ispath(value)))
		var/list/by_field = GLOB.type_trait_variants[now]
		if(!by_field)
			by_field = list()
			GLOB.type_trait_variants[now] = by_field
		var/list/by_value = by_field[field]
		if(!by_value)
			by_value = list()
			by_field[field] = by_value
		var/value_key = isnull(value) ? "~null" : "[isnum(value) ? "#" : ""][value]" // text keys: a number would index the list
		var/datum/type_trait/variant = by_value[value_key]
		if(!variant)
			variant = now.copy()
			variant.kind = kind
			by_value[value_key] = variant
			GLOB.type_trait_interned[variant] = TRUE
			target = variant // written once, below, as the variant is made
		per_type_copy_make(holder, kind, variant)
	else
		target = type_trait_own(holder, kind)
	if(target)
		if(!target.set_var_by_name(field, value))
			declare_report("type_traits.dm: [target.type].[field] refused the engine's value: it does not fit the var's declared type")
	var/key = type_trait_engine(kind)?.publish_key
	if(key)
		tracked_changed(holder, key)
	return TRUE

/// The engine of a trait kind (its trait type, published key, base type and old var names).
/proc/type_trait_engine(kind as text) as /datum/entry_engine/type_trait
	return entry_engine_for(kind)

/// Every trait kind's engine.
/proc/type_trait_engines() as /list /*returns: list(/datum/entry_engine/type_trait)*/
	var/list/engines = GLOB.type_trait_engine_list
	if(!engines.len)
		for(var/datum/entry_engine/type_trait/engine_type /*: path /datum/entry_engine/type_trait */ as anything in subtypesof(/datum/entry_engine/type_trait))
			var/datum/entry_engine/type_trait/E = entry_engine_for(engine_type::kind)
			if(E)
				engines += E
	return engines

/// Every trait kind's engine (type_trait_engines(), filled on first use).
GLOBAL_LIST_EMPTY(type_trait_engine_list) //: list(/datum/entry_engine/type_trait)

/// The trait field an old base-type var name now lives in, for `holder`: list(kind, field), or null. What the map loader and VV use to route a
/// write of a var that left the base type (a map's `active_power_usage = 7500` on a mixer) through set_trait().
/proc/type_trait_field_for_var(datum/holder, var_name as text) as /list /*returns: list(text)*/
	for(var/datum/entry_engine/type_trait/E as anything in type_trait_engines())
		if(!istype(holder, E.base_type))
			continue
		var/field = E.var_names?[var_name]
		if(field)
			return list(E.kind, field)
	return null

/// Resolves a by-name write to a trait field: `@kind.field` (what VV lists) or an old base-type var name. list(kind, field), or null.
/proc/type_trait_field_named(datum/holder, name as text) as /list /*returns: list(text)*/
	if(!istext(name))
		return null
	if(copytext(name, 1, 2) == "@")
		var/dot = findtext(name, ".")
		if(!dot)
			return null
		var/kind = copytext(name, 2, dot)
		var/field = copytext(name, dot + 1)
		var/datum/entry_engine/type_trait/E = type_trait_engine(kind)
		if(!istype(E) || !istype(holder, E.base_type) || type_trait_plain_vars()[field] || !(field in type_trait_of(holder, kind).vars))
			return null
		return list(kind, field)
	return type_trait_field_for_var(holder, name)

/// Every trait field `holder` has, for VV: list("@kind.field" = value, ...).
/proc/type_trait_fields_of(datum/holder) as /list /*returns: list(text = json|path|/datum|/file|/icon|/proc)*/
	var/list/out = list()
	for(var/datum/entry_engine/type_trait/E as anything in type_trait_engines())
		if(!istype(holder, E.base_type))
			continue
		var/kind = E.kind
		var/datum/type_trait/T = type_trait_of(holder, kind)
		for(var/field in T.vars)
			if(type_trait_plain_vars()[field])
				continue
			out["@[kind].[field]"] = T.get_var_by_name(field)
	return out

/// The vars every trait datum has (type, kind, ...): not trait fields.
/proc/type_trait_plain_vars() as /list /*returns: list(text)*/
	var/list/out = GLOB.type_trait_plain_var_names
	if(!out.len)
		var/datum/type_trait/plain = new
		for(var/name in plain.vars)
			out[name] = TRUE
	return out

/// The vars of a bare /datum/type_trait (type_trait_plain_vars(), filled on first use).
GLOBAL_LIST_EMPTY(type_trait_plain_var_names) //: list(text)
