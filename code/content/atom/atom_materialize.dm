// Lifecycle split (state.md section 6, roadmap L2).
//
// Initialize() sets up the object's own state and declares its slots and
// generators. It must not register with the world.
//
// on_materialize() registers with the world when the object becomes a real,
// live atom: global lists, radio and network joins, processing and reactor
// subscriptions, global signal registrations, lighting and radiation updates.
// SSatoms.InitAtom() runs it right after Initialize() (and after an immediate
// after_init()), so creation in the world and map load go through it.
//
// on_dematerialize() is its exact inverse. /atom/Destroy() runs it.
//
// Both must be safe to call on any initialized atom, and the pair must leave
// the world exactly as it found it. Call materialize()/dematerialize(), never the hooks
// directly: the wrappers keep ATOM_MATERIALIZED honest.

/// While positive, SSatoms.InitAtom() initializes atoms without materializing
/// them. Only the sandbox helpers below change it.
/datum/system/atoms
	var/materialize_suppressed = 0 as num

/// Enter the live world. Does nothing if already materialized.
/// A movable brings along initialized contents that are not yet live (parts a
/// sandboxed Initialize() created, like a casing's bullet). Turfs don't: map
/// load materializes their contents one by one as each finishes Initialize().
/atom/proc/materialize() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	if(flags & ATOM_MATERIALIZED)
		return FALSE
	flags |= ATOM_MATERIALIZED
	BOOT_PHASE_BEGIN(bp_on)
	on_materialize()
	BOOT_PHASE_END(bp_on, "materialize: on_materialize (all hooks)" + BOOT_KIND(src), src)
	BOOT_PHASE_BEGIN(bp_contents)
	if(ismovable(src))
		for(var/atom/movable/content as anything in contents)
			if((content.flags & (ATOM_INITIALIZED|ATOM_MATERIALIZED)) == ATOM_INITIALIZED && !QDELING(content))
				content.materialize()
	BOOT_PHASE_END(bp_contents, "materialize: contents (nested)" + BOOT_KIND(src), src)
	return TRUE

/// Leave the live world. Does nothing if not materialized. A movable takes
/// its live contents with it, children first.
/atom/proc/dematerialize() as num
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!(flags & ATOM_MATERIALIZED))
		return FALSE
	if(ismovable(src))
		for(var/atom/movable/content as anything in contents)
			if(content.flags & ATOM_MATERIALIZED)
				content.dematerialize()
	flags &= ~ATOM_MATERIALIZED
	on_dematerialize()
	return TRUE

/// World registration. See the top of this file.
/atom/proc/on_materialize() as null
	SHOULD_CALL_PARENT(TRUE)
	SHOULD_NOT_SLEEP(TRUE)
	// One type-table lookup (atom_type_table.dm) says which of the three this type needs.
	var/table = atom_type_table(src)
	BOOT_PHASE_BEGIN(bp_reg)
	if(table & TYPE_TABLE_JOINS_REGISTRIES)
		join_registries() // L3: code/__defines/registries.dm
	BOOT_PHASE_END(bp_reg, "materialize: join_registries" + BOOT_KIND(src), src)
	// Rules (code/datums/rules/): subscribe the type's rules, if it has any.
	BOOT_PHASE_BEGIN(bp_rules)
	if(table & TYPE_TABLE_HAS_RULES)
		rules_on_materialize(src)
	BOOT_PHASE_END(bp_rules, "materialize: rule bindings" + BOOT_KIND(src), src)
	// engine: attach the type's declared behaviours (code/engine/entity.dm).
	BOOT_PHASE_BEGIN(bp_ent)
	if(table & TYPE_TABLE_HAS_SCHED)
		entity_start(src)
	BOOT_PHASE_END(bp_ent, "materialize: entity_start" + BOOT_KIND(src), src)
	// Declared registries, service members, binds, behaviours, periodic work, timers
	// (code/datums/lifecycle/declarations.dm), after the core joins above.
	BOOT_PHASE_BEGIN(bp_decl)
	if(table & TYPE_TABLE_HAS_DECLS)
		lifecycle_decls_materialize(src, lifecycle_decls_of(src))
	BOOT_PHASE_END(bp_decl, "materialize: lifecycle_decls_materialize" + BOOT_KIND(src), src)
	// Keyed relation views (REL_KEYED / KEYED_TARGET, doc/rewrite/ownership.md §4.1).
	BOOT_PHASE_BEGIN(bp_keyed)
	if(own_table_of(src).materialize_work)
		rel_keyed_materialize(src)
	BOOT_PHASE_END(bp_keyed, "materialize: rel_keyed_materialize" + BOOT_KIND(src), src)
	// A draw that reads its area's vars (hops.dm, area_hop_readers): an area's var change marks it without walking the area.
	if(ismovable(src))
		hop_area_reader_join(src)

/// The exact inverse of on_materialize(). See the top of this file.
/atom/proc/on_dematerialize() as null
	SHOULD_CALL_PARENT(TRUE)
	SHOULD_NOT_SLEEP(TRUE)
	var/table = atom_type_table(src)
	if(own_table_of(src).materialize_work)
		rel_keyed_dematerialize(src)
	if(ismovable(src))
		hop_area_reader_leave(src)
	if(table & TYPE_TABLE_HAS_DECLS)
		lifecycle_decls_dematerialize(src, lifecycle_decls_of(src))
	if(table & TYPE_TABLE_HAS_REGISTRIES)
		leave_registries() // L3: code/__defines/registries.dm
	if(rule_binding)
		rules_on_dematerialize(src)
	if(sched_rec)
		entity_teardown_rest(src)

/// Creates `path` at `loc` and runs its Initialize() without materializing it.
/// Extra arguments go to Initialize(). The result is a sandboxed object: it has
/// its own state but no world registrations. Call materialize() to make it live.
/proc/new_unmaterialized(path /*: path /atom/movable */, loc /*: /turf */, ...) as /atom/movable /*returns: instance(path)*/
	SSatoms.suppress_materialize()
	var/list/arguments = args.Copy(2)
	try
		. = new path(arglist(arguments))
	catch(var/exception/error)
		SSatoms.resume_materialize()
		throw error
	SSatoms.resume_materialize()
