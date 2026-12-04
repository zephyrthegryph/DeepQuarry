/// The world scan's space turf fast path (code/world/systems/atoms_space_fast.dm): the boot scan used it, and a plain space turf initialized on
/// it ends exactly as InitAtom() leaves the same turf: appearance, flags, area, construction bits, lighting and path vars, refresh state.
/datum/unit_test/dq_space_fast_path_matches_init

/datum/unit_test/dq_space_fast_path_matches_init/Run()
	var/turf/space/T
	for(var/turf/space/candidate in world)
		if(candidate.type == /turf/space && !length(candidate.contents) && !candidate.color)
			T = candidate
			break
	if(!T)
		return // the test map has no plain open space
	TEST_ASSERT(GLOB.space_fast_inits > 0, "the boot world scan initialized plain space turfs on the fast path ([GLOB.space_fast_declined] declined)")
	var/plan = SSatoms.space_fast_plan(T)
	TEST_ASSERT(plan, "space_fast_plan() accepts /turf/space's construction plan")
	if(!plan)
		return

	var/list/mapload_arg = list(TRUE)
	T.flags &= ~(ATOM_INITIALIZED | ATOM_MATERIALIZED)
	SSatoms.InitAtom(T, FALSE, mapload_arg)
	var/list/normal = dq_space_fast_snapshot(T)

	T.flags &= ~(ATOM_INITIALIZED | ATOM_MATERIALIZED)
	var/fast_before = GLOB.space_fast_inits
	TEST_ASSERT(SSatoms.space_turf_fast_init(T, plan, mapload_arg), "the fast path took a plain, uncoloured space turf")
	TEST_ASSERT_EQUAL(GLOB.space_fast_inits, fast_before + 1, "the fast path counted the turf")
	var/list/fast = dq_space_fast_snapshot(T)

	var/list/diffs = list()
	for(var/key in normal | fast)
		if(fast[key] != normal[key])
			diffs += "[key]: fast [fast[key]] / InitAtom [normal[key]]"
	TEST_ASSERT(!length(diffs), "the fast path and InitAtom() leave [T.x],[T.y],[T.z] differently: [jointext(diffs, "; ")]")
	TEST_ASSERT(T.flags & ATOM_INITIALIZED, "a fast-pathed space turf is initialized")
	TEST_ASSERT(T.flags & ATOM_MATERIALIZED, "a fast-pathed space turf is materialized")

	// A mapper colour needs /atom/Initialize()'s colour handling: the fast path declines it without touching the turf.
	T.color = "#ff0000"
	T.flags &= ~(ATOM_INITIALIZED | ATOM_MATERIALIZED)
	var/declined_before = GLOB.space_fast_declined
	TEST_ASSERT(!SSatoms.space_turf_fast_init(T, plan, mapload_arg), "the fast path declined a coloured space turf")
	TEST_ASSERT_EQUAL(GLOB.space_fast_declined, declined_before + 1, "the decline was counted")
	TEST_ASSERT(!(T.flags & ATOM_INITIALIZED), "a declined turf was left for InitAtom()")
	T.color = null
	SSatoms.InitAtom(T, FALSE, mapload_arg)

/// The state of a space turf its init writes: every primitive var and list length (as dq_init_plan_parity's init_plan_snapshot() reads one),
/// its area, and the engine records its init leaves (refresh queue, setup rows, rx state, verbs).
/proc/dq_space_fast_snapshot(turf/space/T)
	. = list()
	var/static/list/skip = list("x", "y", "z", "loc", "vars", "type", "parent_type", "tag", "contents", "gc_destroyed", "serial", "weak_reference", "datum_id", "rx", "refresh_queued", "refresh_bits", "handle_slot", "own_holder_ref")
	for(var/V in T.vars)
		if(V in skip)
			continue
		var/value = T.vars[V]
		if(isnull(value) || isnum(value) || istext(value) || ispath(value))
			.[V] = "[value]"
		else if(islist(value))
			var/list/L = value
			.["[V].len"] = "[length(L)]"
	.["area"] = "[REF(T.loc)]"
	.["appearance"] = "[REF(T.appearance)]" // cached appearances: the same picture is the same interned appearance
	.["refresh_queued"] = "[!!T.refresh_queued]"
	.["setup_pending"] = "[!!setup_pending?[T]]"
	.["after_init_pending"] = "[!!SSatoms.after_init_pending?[T]]"
	var/datum/rx_state/rx = T.rx
	.["rx"] = "[!isnull(rx)]"
	.["change_last"] = "[rx ? LAZYLEN(rx.change_last) : 0]"
	.["every_parked"] = "[rx ? LAZYLEN(rx.every_parked) : 0]"
	.["activations"] = "[rx ? LAZYLEN(rx.activations) : 0]"
	.["verbs"] = "[length(T.verbs)]"
