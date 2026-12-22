// Content lifecycle adapters: the generic declaration table lives in engine/declare/lifecycle.dm.
/datum/lifecycle_decls/validate_registries()
	for(var/id in registries?.Copy())
		var/datum/registry/registry = get_registry(id)
		if(!registry?.conditional)
			if(registries)
				registries -= id // an ordinary registry is joined by join_registries() already
	if(!length(registries))
		registries = null

// ---- init ----

/// Runs the init declarations on A. Called at the end of /atom/Initialize() and from
/// table_initialize(); a non-atom datum with declarations calls it from its own New().
/proc/lifecycle_decls_init(datum/D, mapload = FALSE as num) as null
	// The atom InitAtom() is initializing reads its construction plan (code/engine/declare/ctor_plan.dm): no table is asked.
	var/plan = CTOR_PLAN_FOR(D)
	if(plan)
		if(plan & CTOR_PREINIT)
			engine_holder_preinit(D, mapload)
		if(plan & CTOR_STARTS)
			own_init_starts(D, null, mapload)
		if(plan & CTOR_DECLS_INIT)
			lifecycle_decls_of(D).create_gas(D)
		return
	// Starting occupants first (the old step 1, default children): gas, reagents and a subtype's
	// Initialize() after `. = ..()` may read them. Every atom passes here (~500k at boot): the table read is the
	// shared cache's fast path, inlined, and the proc runs only for a type that declares one.
	var/datum/own_table/start_table = _CACHED_KEY_FAST(own_table, D.type, D)
	if(start_table.engine_hooks & ENGINE_HOOK_PREINIT)
		engine_holder_preinit(D, mapload)
	if(start_table.start_vars)
		own_init_starts(D, start_table, mapload)
	var/datum/lifecycle_decls/decls = lifecycle_decls_of(D)
	if(!decls || !(decls.work & DECL_WORK_INIT))
		return
	if(decls.gas)
		decls.create_gas(D)

/datum/lifecycle_decls/proc/create_gas(datum/D) as null
	var/var_name = gas[1]
	if(isdatum(D.get_var_by_name(var_name)))
		return
	var/volume = lifecycle_decl_value(D, gas[2])
	var/temperature = lifecycle_decl_value(D, gas[3]) || T20C
	var/datum/gas_mixture/mix = new /datum/gas_mixture(volume)
	heat_set(mix, temperature)
	var/list/gases = gas[4]
	for(var/gas_id in gases)
		mix.adjust_gas(gas_id, gases[gas_id] * volume / (R_IDEAL_GAS_EQUATION * temperature))
	rel_set(D, var_name, mix) // the holder owns its mixture (its arena slot goes with it)

// ---- materialize / dematerialize ----

/// Runs the materialize declarations. /atom/on_materialize() calls it last, after the
/// core registries, rules and scheduler start.
/proc/lifecycle_decls_materialize(atom/A, datum/lifecycle_decls/decls) as null
	for(var/id in decls.registries)
		registry_join(id, A)
	for(var/list/service in decls.services)
		var/datum/target = GLOB.get_var_by_name(service[1])
		if(target && service[2])
			call_named(target, service[2], A)
	if(decls.binders)
		lifecycle_decls_bind(A, decls)

/// The inverse, from /atom/on_dematerialize(). Registries, behaviours and timers are left by
/// the core (leave_registries(), entity_teardown_rest()).
/proc/lifecycle_decls_dematerialize(atom/A, datum/lifecycle_decls/decls) as null
	for(var/list/service in decls.services)
		var/datum/target = GLOB.get_var_by_name(service[1])
		if(target && service[3])
			call_named(target, service[3], A)
	// A destroy already released them in phase 1.
	if(decls.binders && !QDELING(A))
		lifecycle_decls_unbind(A)

// ---- binds ----

/// A binding to something outside DM (a Rust entity, a power node, a heat body). One singleton
/// per type (decl_binder()). Batched: during an SSatoms batch every materializing atom is
/// queued and bind_list() gets the whole batch once it ends (doc/rewrite/init_and_turfs.md 3.3
/// step 4). Subtypes override bind_list() with a bulk FFI call where one exists.
/datum/decl_binder

/// Binds every atom in `atoms` (never empty; members may have been deleted since queuing).
/datum/decl_binder/proc/bind_list(list/atoms /*: list(/atom) */) as null
	for(var/atom/A as anything in atoms)
		if(!QDELETED(A))
			bind(A)

/// Binds one atom. Default: nothing.
/datum/decl_binder/proc/bind(atom/A) as null
	return

/// Releases one atom's binding (destroy phase 1, or dematerialize). Must be safe to call on
/// an atom that was never bound, or already released.
/datum/decl_binder/proc/unbind(atom/A) as null
	return

/// The singleton for binder type `path`.
/proc/decl_binder(path) as /datum/decl_binder
	return CACHED(decl_binders, path)

/proc/build_decl_binder(path /*: path /datum/decl_binder */) as /datum/decl_binder
	return new path

DECLARE_SHARED_CACHE(decl_binders, GLOBAL_PROC_REF(build_decl_binder), SC_NEVER) //: list(path = /datum/decl_binder)

/datum/system/atoms
	/// While a batch initializes: binder type -> atoms queued for it. Null outside a batch.
	var/list/deferred_decl_binds //: list(/datum)

/proc/lifecycle_decls_bind(atom/A, datum/lifecycle_decls/decls) as null
	var/list/deferred = SSatoms?.deferred_decl_binds
	for(var/path in decls.binders)
		if(deferred)
			var/list/queue = deferred[path]
			if(!queue)
				queue = deferred[path] = list()
			queue[A] = TRUE
		else
			decl_binder(path).bind_list(list(A))

/// Releases A's declared binds (and drops it from a pending batch).
/proc/lifecycle_decls_unbind(datum/D) as null
	var/datum/lifecycle_decls/decls = lifecycle_decls_of(D)
	if(!decls?.binders)
		return
	var/list/deferred /*: list(/datum) */ = SSatoms?.deferred_decl_binds
	for(var/path in decls.binders)
		if(deferred)
			var/list/queue = deferred[path]
			queue?.Remove(D)
		decl_binder(path).unbind(D)
