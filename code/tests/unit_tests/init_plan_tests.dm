// The compiled init plan (code/engine/declare/init_plan.dm) against the per-instance discovery it replaced.

/// Every compiled plan says what the discovery path finds for its type, step by step.
/datum/unit_test/init_plan_matches_discovery

/datum/unit_test/init_plan_matches_discovery/Run()
	var/list/cache = init_plan_cache()
	TEST_ASSERT(length(cache) > 50, "the map load compiled plans ([length(cache)])")
	var/checked = 0
	for(var/type in cache)
		var/datum/init_plan/P = cache[type]
		var/datum/type_table/T = type_table_cache()[type]
		TEST_ASSERT_NOTNULL(T, "[type] has a plan but no table")
		TEST_ASSERT_EQUAL(P.hook_flags, T.hook_flags, "[type] hook flags")
		var/list/pre = list()
		var/list/ini = list()
		for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_CAPABILITY))
			var/datum/capability/def = C.item
			if(def.holder_hooks & HOLDER_HOOK_PREINIT)
				pre += def
			if(def.holder_hooks & HOLDER_HOOK_INIT)
				ini += def
		TEST_ASSERT(init_plan_same_list(pre, P.preinit_caps), "[type] preinit hooks")
		TEST_ASSERT(init_plan_same_list(ini, P.init_caps), "[type] init hooks")
		var/list/grants = list()
		for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_REL_GRANTS))
			var/datum/entry/E = C.item
			grants += E.args["var"]
		TEST_ASSERT(init_plan_same_list(grants, P.rel_grant_vars), "[type] relation grants")
		TEST_ASSERT_EQUAL(P.change_baseline, !!GLOB.change_index_by_type[type], "[type] on_change baseline")
		var/every = FALSE
		for(var/datum/centry/C as anything in compiled_entries(T, ENTRY_EVERY))
			if(isnull(C.owner))
				every = TRUE
		TEST_ASSERT_EQUAL(P.every_arm, every, "[type] every() arming")
		if(ispath(type, /atom))
			TEST_ASSERT_EQUAL(P.verb_entries, !!GLOB.verb_entry_sets[type], "[type] verb entries")
		checked++
	log_world("init_plan_matches_discovery: [checked] plans checked")

/proc/init_plan_same_list(list/a, list/b /*: list(/datum/capability) */) as num
	if(LAZYLEN(a) != LAZYLEN(b))
		return FALSE
	for(var/i in 1 to LAZYLEN(a))
		if(a[i] != b[i])
			return FALSE
	return TRUE

/// An instance initialised through the plan ends in the state the discovery path left (recorded in init_plan_golden.dm before that path was
/// deleted): representative map types.
/datum/unit_test/init_plan_parity

/datum/unit_test/init_plan_parity/Run()
	var/list/types = init_plan_type_list()
	var/turf/at = run_loc_floor_bottom_left
	var/list/failures = list()
	for(var/type in types)
		if(!ispath(type))
			continue
		var/list/with_plan = init_plan_snapshot(type, at)
		var/list/recorded = init_plan_golden()[type]
		TEST_ASSERT_NOTNULL(recorded, "[type] has a recorded state (init_plan_golden.dm)")
		var/list/diffs = list()
		// The recording went through JSON: a path came back as its text and a name's text macros as their characters, so values compare as text, and
		// a name compares without its leading text-macro character (\proper, \improper).
		for(var/key in with_plan | recorded)
			if(golden_text(with_plan[key]) != golden_text(recorded[key]))
				diffs += "[key]: plan [with_plan[key]] / recorded [recorded[key]]"
		if(length(diffs))
			failures += "[type] differs from the state the discovery path left (recorded): [jointext(diffs, "; ")]"
	// Every type's differences in one report, so a re-recording sees them all at once.
	TEST_ASSERT(!length(failures), jointext(failures, "\n"))

/// The engine-visible state of a fresh `type` made with the plan on or off: primitive vars, and the engine records it was given.
/proc/init_plan_snapshot(type /*: path */, turf/at) as /list
	var/list/had = at.contents.Copy()
	rand_seed(4242) // the same rolls as the recording (a light fixture's broken_chance)
	var/atom/A = new type(at)
	. = list()
	var/static/list/skip = list("x", "y", "z", "loc", "vars", "type", "parent_type", "tag", "contents", "gc_destroyed", "serial", "weak_reference", "datum_id", "rx", "refresh_queued", "refresh_bits", "handle_slot", "own_holder_ref")
	for(var/V in A.vars)
		if(V in skip)
			continue
		var/value = A.get_var_by_name(V)
		if(istext(value) && findtext(value, "\[0x"))
			.[V] = "(instance ref)" // another instance's identity, not state
		else if(isnull(value) || isnum(value) || istext(value) || ispath(value))
			.[V] = value
		else if(islist(value))
			var/list/L = value
			.["[V].len"] = length(L)
	.["refresh_queued"] = !!A.refresh_queued
	.["setup_pending"] = !!setup_pending?[A]
	var/datum/rx_state/rx = A.rx
	.["change_last"] = rx ? LAZYLEN(rx.change_last) : 0
	// The on_change baselines themselves, not only how many. A baseline is keyed by its hook's serial, which moves whenever a hook is declared
	// anywhere, so the snapshot names each by the key it watches and its place among that key's hooks.
	var/list/baselines
	var/list/index = change_index_of(A)
	if(rx?.change_last && islist(index))
		for(var/key in index)
			var/key_id = isnum(key) ? key : text2num("[key]")
			var/key_name = (key_id && change_key_name(key_id)) || "[key]"
			// A stat's key carries its generated id, which moves whenever a stat is declared: the snapshot names it by the stat's name.
			if(findtext(key_name, "stat:") == 1)
				var/datum/stat_def/def = stat_def_of(text2num(copytext(key_name, 6)))
				if(def)
					key_name = "stat:[def.name]"
			var/n = 0
			for(var/datum/hook/H as anything in index[key])
				n++
				var/serial = "[H.serial]"
				if(serial in rx.change_last)
					LAZYSET(baselines, "[key_name]#[n]", rx.change_last[serial])
	.["change_values"] = baselines ? json_encode(baselines) : ""
	.["every_parked"] = rx ? LAZYLEN(rx.every_parked) : 0
	.["activations"] = rx ? LAZYLEN(rx.activations) : 0
	.["verbs"] = length(A.verbs)
	qdel(A)
	// What its teardown dropped on the tile (a fixture's bulb) goes too: the next instance starts on the tile this one found.
	for(var/atom/movable/left in at.contents - had)
		log_world("init_plan_parity: [type] left [left.type] on its tile; removed")
		qdel(left)

/// The representative map types the init parity covers.
/proc/init_plan_type_list() as /list
	return list(
		/obj/machinery/door/firedoor,
		/obj/machinery/light,
		/obj/machinery/atmospherics/pipe/simple/hidden,
		/obj/structure/grille,
		/obj/structure/table/standard,
		/obj/item/tool/wrench,
		/obj/machinery/vending/coffee,
		/obj/structure/extinguisher_cabinet,
	)

/// A snapshot value as comparable text: what JSON keeps of it (a path's text; a text without the text-macro characters BYOND writes in names).
/proc/golden_text(value) as text
	if(isnull(value))
		return ""
	var/text = "[value]"
	var/list/kept = list()
	for(var/i in 1 to length(text))
		var/code = text2ascii(text, i)
		if(code >= 32 && code < 127)
			kept += ascii2text(code)
	return jointext(kept, "")

/// The inert path (InitAtomInert(), CTOR_INERT) leaves an atom in the state InitAtom() leaves it in: for every inert type the map load initialized, one
/// instance made through the map-load path with the plan as built and one with its CTOR_INERT bit masked (InitAtom()), compared var by var, with the
/// engine records, the pending init lists and the location's state.
/datum/unit_test/init_inert_parity

/datum/unit_test/init_inert_parity/Run()
	var/list/failures = list()
	var/checked = 0
	var/list/inert_types = list()
	for(var/type in ctor_plans)
		if((ctor_plans[type] & CTOR_INERT) && ctor_plan_scanned?[type])
			inert_types += type
	TEST_ASSERT(length(inert_types), "the map load initialized atoms of inert types")
	var/turf/tile = run_loc_floor_bottom_left
	var/tx = tile.x
	var/ty = tile.y
	var/tz = tile.z
	var/original = tile.type
	for(var/type in inert_types)
		if(ispath(type, /area))
			continue
		// Each instance is made on the tile as the test found it: a turf is put back after each.
		var/list/inert = init_inert_snapshot(type, locate(tx, ty, tz), TRUE)
		init_inert_restore(tx, ty, tz, original)
		var/list/full = init_inert_snapshot(type, locate(tx, ty, tz), FALSE)
		init_inert_restore(tx, ty, tz, original)
		var/list/diffs = list()
		for(var/key in inert | full)
			if("[inert[key]]" != "[full[key]]")
				diffs += "[key]: inert [inert[key]] / InitAtom [full[key]]"
		if(length(diffs))
			failures += "[type]: [jointext(diffs, "; ")]"
		checked++
	log_world("init_inert_parity: [checked] inert types compared ([jointext(inert_types, ", ")])")
	TEST_ASSERT(!length(failures), jointext(failures, "\n"))

/// The state of a fresh `type` made at `at` through the map-load path (CreateAtoms()), with its plan's CTOR_INERT bit as built (`inert`) or masked.
/// A movable is deleted after; a turf stays (the caller puts the tile back).
/proc/init_inert_snapshot(type, turf/at, inert as num) as /list
	var/bits = ctor_plans[type]
	if(!inert)
		ctor_plans[type] = bits & ~CTOR_INERT
	var/list/had = at.contents.Copy()
	var/at_queued = at.refresh_queued
	rand_seed(4242)
	SSatoms.set_tracked_initalized(INITIALIZATION_INSSATOMS, "init_inert_parity")
	var/atom/A = new type(at)
	SSatoms.clear_tracked_initalize("init_inert_parity")
	var/list/run = SSatoms.initialize_atoms_begin(null)
	SSatoms.CreateAtoms(run[ATOM_RUN_BATCH], list(A))
	SSatoms.initialize_atoms_finish(run, null)
	ctor_plans[type] = bits
	. = list()
	var/static/list/skip = list("x", "y", "z", "loc", "vars", "type", "parent_type", "tag", "contents", "gc_destroyed", "serial", "weak_reference", "datum_id", "rx", "handle_slot", "own_holder_ref", "_air")
	for(var/V in A.vars)
		if(V in skip)
			continue
		var/value = A.get_var_by_name(V)
		if(istext(value) && findtext(value, "\[0x"))
			.[V] = "(instance ref)"
		else if(isnull(value) || isnum(value) || istext(value) || ispath(value))
			.[V] = value
		else if(islist(value))
			var/list/L = value
			.["[V].len"] = length(L)
		else if(isdatum(value))
			var/datum/held = value
			.[V] = "(a [held.type])"
	.["appearance"] = "[A.icon]|[A.icon_state]|[A.color]|[A.alpha]|[A.plane]|[A.layer]|[A.luminosity]|[length(A.overlays)]|[length(A.underlays)]"
	.["refresh_queued"] = A.refresh_queued
	.["setup_pending"] = !!setup_pending?[A]
	.["after_init_pending"] = !!SSatoms.after_init_pending?[A]
	var/datum/rx_state/rx = A.rx
	.["change_last"] = rx ? LAZYLEN(rx.change_last) : 0
	.["every_parked"] = rx ? LAZYLEN(rx.every_parked) : 0
	.["activations"] = rx ? LAZYLEN(rx.activations) : 0
	.["hooks"] = rx ? LAZYLEN(rx.hooks) : 0
	.["verbs"] = length(A.verbs)
	var/atom/location = A.loc
	.["location"] = location ? "[location.type] queued [location.refresh_queued] contents [length(location.contents)]" : "none"
	if(!isturf(A))
		.["tile queued"] = "[at_queued] -> [at.refresh_queued]"
		qdel(A)
		for(var/atom/movable/left in at.contents - had)
			qdel(left)

/proc/init_inert_restore(x as num, y as num, z as num, original /*: path */) as null
	var/turf/now = locate(x, y, z)
	if(now.type != original)
		now.ChangeTurf(original)
