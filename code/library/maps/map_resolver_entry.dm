// Map-time resolvers as a CAPABILITIES entry (doc/rewrite/proposals/loot_and_map_resolvers.md).
//
// A map atom whose only job is to change something at load (a floor decal painted onto its turf, an /obj/random rolled into loot, a window spawner, a
// landmark that records a coordinate) declares a resolver instead of an Initialize() that ends in INITIALIZE_HINT_QDEL:
//
//   CAPABILITIES(/obj/effect/floor_decal)
//       map_resolver(GLOBAL_PROC_REF(resolve_floor_decal))
//
//   CAPABILITIES(/obj/effect/gibspawner)
//       map_resolver(GLOBAL_PROC_REF(resolve_gibspawner), reads = list("bloodcolor", "fleshcolor"))
//
// The resolver is `proc(atom/loc, path, list/varedits)`: loc is where the atom would be (the turf for map placement), path its type, varedits the map's
// var edits for this instance (null when none). It does the work and returns TRUE, or returns FALSE to have the atom made normally (a landmark that has to
// stay). `reads` names the vars (besides MAP_RESOLVER_COMMON_VARS) it reads with MAP_VAR: only these are captured as var edits from an existing instance
// (the compiled map, runtime `new`); the map reader passes the model's edits as they are. The type and everything under it resolves; a subtype changes what
// it inherits with configure(map_resolver(GLOBAL_PROC_REF(x), reads = list(...))), naming only what changes. Consulted by:
//   - the map reader (templates, expedition sites, anything load_map() places): before instancing, so a resolved atom is never created;
//   - SSatoms.InitAtom() (the compiled station map, which BYOND instances itself, and `new` at runtime): before Initialize, so the atom is never
//     initialized nor qdel'd; it is detached and BYOND frees it.
// Resolvers run inside map loading: they must not sleep. A type's resolver is built the first time the type is asked for (map_resolver_info_of()).

STATIC_ENTRY(map_resolver)

/proc/map_resolver(resolver /*: /proc */ = null, reads /*: list(text) */ = null) as /datum/entry
	PROC_SLOT(resolver)
	return entry_make(ENTRY_MAP_RESOLVER, null, list("resolver" = resolver, "reads" = reads))

/// What the cache holds for a resolvable type: the resolver proc and the vars its family reads.
/datum/map_resolver_info
	var/resolver //: text|/proc|null
	/// The vars the entry names (besides MAP_RESOLVER_COMMON_VARS), in the order they were written.
	var/list/reads //: list(text)

/datum/entry_engine/map_resolver
	kind = ENTRY_MAP_RESOLVER
	static_kind = TRUE
	singleton = TRUE

/// A subtype's resolver or reads over the inherited ones: what it does not name stays.
/datum/entry_engine/map_resolver/merge(datum/entry/old, datum/entry/changes)
	return entry_make(ENTRY_MAP_RESOLVER, null, entry_merge_args(old, changes))

/// The resolver of a table that holds a map_resolver() entry with a resolver, shared by the types that read the table (inheritance resolved by the
/// static table). Built the first time a type of the table is asked for (map_resolver_info_of()).
/datum/entry_engine/map_resolver/static_build(datum/type_table/T, datum/centry/C)
	var/datum/entry/E = C.item
	if(!E?.args["resolver"])
		return null
	var/datum/map_resolver_info/info = new
	var/list/resolver_args = E.args
	info.resolver = resolver_args["resolver"]
	var/list/named /*: list(text) */ = resolver_args["reads"]
	info.reads = named ? named.Copy() : list()
	return info
