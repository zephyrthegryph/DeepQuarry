// The world scan's fast path for space turfs. Of the 393,216 turfs on Southern Cross, 315,034 are plain /turf/space; each one's own work is its
// setup(early = TRUE) row (space_appearance(): a cached appearance picked from its position) and table_initialize() (the flag, caps_init()'s
// look stamp and boot hold, turf_instance_setup()). InitAtom() asks every one of them the per-type questions a space turf answers the same way:
// the resolver check, the air under it (its loc is an area), phase 0 starts and params, the setup and keeps_if and param-drop lists, the boot
// phase clocks, the materialize table. space_fast_plan() asks them once per scan, from the type's construction plan; a turf it accepts runs only
// the steps its plan says have work, in InitAtom()'s order. Anything the plan does not rule out (a mapper colour, a nested init, an engine init,
// a materialize step) takes InitAtom(). Map var edits: the compiled map's instances carry them in their own vars, which the same rows read
// (keep_sprite, edge, forced_dirs); a colour edit needs /atom/Initialize() and falls back. dq_space_fast_path_matches_init proves a fast-pathed
// turf ends as InitAtom() leaves one.

/// Space turfs the boot world scan initialized on the fast path (logged after the scan; read by dq_space_fast_path_matches_init).
GLOBAL_VAR_INIT(space_fast_inits, 0)
/// Space turfs the boot world scan sent through InitAtom() instead (a colour edit, a nested init, or a plan the fast path does not cover).
GLOBAL_VAR_INIT(space_fast_declined, 0)

/// The plan bits a /turf/space must have for the fast path (all of them), and the bits it must not have (any of them).
#define SPACE_FAST_NEEDS (CTOR_PLANNED | CTOR_FROM_TABLE | CTOR_MATERIALIZE_KNOWN)
#define SPACE_FAST_EXCLUDES (CTOR_EARLY_STARTS | CTOR_PARAM_EARLY | CTOR_RESOLVER | CTOR_PREINIT | CTOR_STARTS | CTOR_DECLS_INIT | CTOR_ENGINE_INIT | CTOR_SETUP_ONLY | CTOR_MATERIALIZE_WORK)

/// The construction plan the fast path runs plain space turfs under, or 0 (every one takes InitAtom(), and the reason is logged once).
/// `sample`: a plain /turf/space that InitAtom() just initialized, so its plan is built and its materialize answer worked out.
/datum/system/atoms/proc/space_fast_plan(turf/space/sample)
	var/plan = ctor_plans?[/turf/space]
	if(plan && !(plan & CTOR_MATERIALIZE_KNOWN))
		ctor_materialize_work(sample, plan) // InitAtom() works it out on a turf's first materialize; a sample under a ledger skipped that
		plan = ctor_plans[/turf/space]
	if(!plan)
		log_world("Space turf fast path: off for this scan: /turf/space has no construction plan after its first init")
		return 0
	if((plan & SPACE_FAST_NEEDS) != SPACE_FAST_NEEDS || (plan & SPACE_FAST_EXCLUDES))
		log_world("Space turf fast path: off for this scan: /turf/space's plan bits [plan] need [SPACE_FAST_NEEDS] and none of [SPACE_FAST_EXCLUDES]")
		return 0
	if(plan & CTOR_SETUP_EARLY)
		var/datum/lifeform_plan/early_plan = lifeform_plans?[/turf/space]
		if(!early_plan)
			log_world("Space turf fast path: off for this scan: /turf/space declares setup(early = TRUE) rows but has no lifeform plan")
			return 0
	log_world("Space turf fast path: on, plan bits [plan] (sampled at [sample.x],[sample.y],[sample.z])")
	return plan

/// TRUE when the scan's plain space turf `T` can take the fast path (the type is checked by the caller). Per instance: a mapper colour needs
/// /atom/Initialize()'s colour handling, a turf something already initialized on or under construction is InitAtom()'s.
#define SPACE_FAST_INSTANCE_OK(T) (!T.color && !GLOB.atom_initializing && !(T.datum_flags & (DF_CONSTRUCTING | DF_CONSTRUCT_NOTED)) && !QDELING(T))

/// InitAtom(T, FALSE, list(TRUE)) for a plain /turf/space whose type plan space_fast_plan() accepted, with only the steps the plan has work for.
/// Same order: the setup(early = TRUE) rows, table_initialize() under the plan, the setup rows a hook queued, birth, after_init(), materialize,
/// the location's notice. Returns FALSE, having done nothing, when this instance needs InitAtom() (SPACE_FAST_INSTANCE_OK()).
/datum/system/atoms/proc/space_turf_fast_init(turf/space/T, plan, list/mapload_arg)
	if(!SPACE_FAST_INSTANCE_OK(T))
		GLOB.space_fast_declined++
		return FALSE
	T.datum_flags |= DF_CONSTRUCTING // as InitAtom(): under construction until its birth below
	if(plan & CTOR_SETUP_EARLY)
		var/datum/lifeform_plan/early_plan = lifeform_plans[/turf/space]
		for(var/handler in early_plan.setup_rows_early)
			try
				call(T, handler)()
			catch(var/exception/early_error)
				dq_report_caught(early_error, "setup([handler], early = TRUE) on [T.type] (space fast path)")
			if(QDELETED(T))
				return TRUE
	GLOB.atom_initializing = T
	ctor_plan_current = plan
	T.table_initialize()
	GLOB.atom_initializing = null
	ctor_plan_current = 0
	// Nothing in the plan queues setup rows, but a hook in the chain could: they run as InitAtom() runs them.
	if(length(setup_pending) && setup_pending[T] && setup_run(T, FALSE, TRUE) == INITIALIZE_HINT_QDEL)
		spent(T)
		return TRUE
	if(!(T.datum_flags & DF_CONSTRUCT_NOTED))
		T.datum_flags &= ~DF_CONSTRUCTING
	else
		construction_birth(T)
	if(after_init_pending?[T])
		after_init_initialized(T, TRUE)
	if(!(T.flags & ATOM_INITIALIZED))
		BadInitializeCalls[T.type] |= BAD_INIT_DIDNT_INIT
		return TRUE
	// The plan says /turf/space has no materialize work (SPACE_FAST_EXCLUDES): InitAtom()'s turf branch, a turf with a ledger materializes.
	if(!materialize_suppressed)
		if(T.rx?.containment_ledger)
			T.materialize()
		else
			T.flags |= ATOM_MATERIALIZED
	announce_initialized(T, mapload_arg[1])
	GLOB.space_fast_inits++
	return TRUE

#undef SPACE_FAST_NEEDS
#undef SPACE_FAST_EXCLUDES
#undef SPACE_FAST_INSTANCE_OK
