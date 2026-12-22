// Map-time resolvers (doc/rewrite/systems.md §9). Macro and contract: code/defines/engine/map_resolvers.dm.
// A resolver is a proc-ref slot (map_resolver()'s `resolver`, map_resolve_later()'s `proc_path`), so the calls here are PLANNED_CALL_GLOBAL():
// no guard (runtime/docs/typed_contracts.md section 9, change 9).

/// The /datum/map_resolver_info of `type` (its map_resolver entry's, or an ancestor's), or null: built the first time a type of its static table is
/// asked for.
/proc/map_resolver_info_of(type /*: path */) as /datum/map_resolver_info
	return static_built_of(static_table_of(type), ENTRY_MAP_RESOLVER)

/// The vars (besides the common ones) the resolver of `type` reads, in the order they were written: its map_resolver entry's `vars` (or an ancestor's).
/proc/map_resolver_vars_of(type /*: path */) as /list /*returns: list(text)*/
	var/datum/map_resolver_info/info = map_resolver_info_of(type)
	return info ? info.reads : list()

/// The resolver proc of `type`, or null: its map_resolver entry (or an ancestor's).
/proc/map_resolver_proc(type /*: path */) /*returns: text|/proc*/
	var/datum/map_resolver_info/info = map_resolver_info_of(type)
	return info?.resolver

/// Per-load scratch state for resolvers (key -> value), cleared when the load's atoms finish.
GLOBAL_LIST_EMPTY(map_resolve_scratch) //: list(text = list(/turf = path)|list(/turf))

/// TRUE while a map load (or the boot map's initialization) is running.
/proc/map_loading() as num
	return atoms_initialize_depth() || atoms_atom_initialized() != INITIALIZATION_INNEW_REGULAR

/// Where a spawner's product goes: into what holds the spawner (a supply crate), else into the
/// closet on its tile, else onto the tile.
/proc/map_spawn_container(atom/loc) as /atom
	if(!isturf(loc))
		return loc
	var/obj/structure/closet/C = locate_on(loc, /obj/structure/closet)
	return C || loc

/// The map reader's hook: resolves `path` at `crds` from the model's var edits. TRUE when it was
/// resolved (the reader then creates nothing).
/proc/map_resolve_path(path /*: path */, turf/crds, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as num
	var/resolver = map_resolver_proc(path)
	if(!resolver)
		return FALSE
	if(!PLANNED_CALL_GLOBAL(resolver)(crds, path, varedits))
		return FALSE
	return TRUE

/// SSatoms.InitAtom()'s hook for an atom that already exists (the compiled station map, or `new`
/// at runtime): resolves it with its var edits, then detaches it so BYOND frees it, never
/// initialized nor qdel'd. TRUE when resolved.
/proc/map_resolve_instance(atom/A) as num
	var/list/varedits = map_varedits_of(A)
	var/datum/map_resolver_info/info = map_resolver_info_of(A.type)
	if(!PLANNED_CALL_GLOBAL(info.resolver)(A.loc, A.type, varedits))
		return FALSE
	A.tag = null
	if(ismovable(A))
		var/atom/movable/AM = A
		AM.loc = null // ALLOW(containment): a resolved map atom was never live; detached so BYOND frees it
	return TRUE

/// The var edits an instance carries over its type's defaults, over the vars its family's
/// resolver reads (MAP_RESOLVER_COMMON_VARS + the entry's vars; the name list is built once per
/// type). A named list var is included whenever set: a type's list default only exists on an
/// instance, and initial() cannot read it.
/proc/map_varedits_of(atom/A) as /list /*returns: list(text = json|path|/file|/icon)*/
	var/static/list/names_by_type = list()
	var/list/names = names_by_type[A.type]
	if(!names)
		names = splittext(MAP_RESOLVER_COMMON_VARS, ";")
		names |= map_resolver_vars_of(A.type)
		for(var/name in names.Copy())
			if(!(name in A.vars))
				names -= name
		names_by_type[A.type] = names
	var/list/out
	for(var/name in names)
		var/value = A.get_var_by_name(name)
		if(islist(value))
			LAZYSET(out, name, value)
		else if(value != A.initial_var_by_name(name))
			LAZYSET(out, name, value)
	return out

/// The map resolver of mapping-only markers (previews, editor aids) that leave nothing behind.
/proc/map_resolve_discard(atom/loc, path /*: path */, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as num
	return TRUE

/// For a resolver whose work needs the rest of the load in place (another atom on the tile, a
/// controller elsewhere in the area): runs `proc(loc, path, varedits)` after the load's atoms have
/// initialized, or now when no load is running.
/proc/map_resolve_later(proc_path /*: /proc */, atom/loc, path /*: path */, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as null
	PROC_SLOT(proc_path)
	if(atoms_atom_initialized() == INITIALIZATION_INNEW_REGULAR && !atoms_initialize_depth())
		PLANNED_CALL_GLOBAL(proc_path)(loc, path, varedits)
		return
	SSatoms.defer_resolver(list(proc_path, handle_of(loc), path, varedits))

/// Runs the deferred resolvers and clears the load's scratch (the outermost InitializeAtoms(), once
/// its atoms are created).
/proc/map_resolve_flush_deferred() as null
	while(SSatoms.has_deferred_resolvers())
		var/list/rows /*: list(list(/datum|path|text|num)) */ = SSatoms.take_deferred_resolvers()
		for(var/list/row as anything in rows)
			var/atom/where = handle_get(row[2]) // a turf: null only when its z-level was recycled since
			if(!where)
				continue
			PLANNED_CALL_GLOBAL(row[1])(where, row[3], row[4]) // row[1]: map_resolve_later()'s proc-ref slot
	GLOB.map_resolve_scratch.Cut()
