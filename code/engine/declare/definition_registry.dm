// engine core: the registry (doc/rewrite/archive/object_model_core.md, "Boot").
//
// Built once, on first use (SSbehaviours.Initialize() forces it at boot).
// It instantiates every DEF, parses every table row, compiles run order,
// wake tables and derived order, and collects every
// declaration error in `errors` (each also a stack_trace unless `quiet`).
// Unit tests build private registries from a named set of decls.

GLOBAL_DATUM(definition_store, /datum/definition_registry)

/proc/definition_registry() as /datum/definition_registry
	if(!GLOB.definition_store)
		GLOB.definition_store = new /datum/definition_registry
		GLOB.definition_store.build()
	return GLOB.definition_store

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/definition_registry)
/datum/definition_registry
	parent_type = /datum/core_definition
	var/list/errors //: list(text)
	/// Collect errors without stack traces (tests of broken tables).
	var/quiet = FALSE as num
	/// Null: every non-skipped bundle/decl. Else only these (plus their includes).
	var/list/only_bundles //: list(path)
	/// Also build DEFs marked registry_skip (private test registries).
	var/include_skipped = FALSE as num
	var/built = FALSE as num

	var/list/behaviours //: list(/datum/scheduled_behaviour)
	var/list/behaviour_by_type //: list(path /datum/scheduled_behaviour = /datum/scheduled_behaviour)
	var/list/clocks //: list(/datum/clock_definition)
	var/list/clock_by_id //: list(text = /datum/clock_definition)
	var/list/relations //: list(/datum/relation_definition)
	var/list/relation_by_type //: list(path = /datum/relation_definition)
	/// Holder type (as slot_holder_key() returns it) -> ordered list of
	/// /datum/relation_definition/slot instances declared for it (build_slot_holders()).
	var/list/slot_groups_by_holder //: list(path = list(/datum/relation_definition/slot))
	/// Every declared holder type, longest-declared-path-first, so
	/// slot_group_for() finds the most-derived match first.
	var/list/slot_holder_types //: list(path)
	var/list/derived //: list(/datum/derived_definition)
	var/list/derived_by_name //: list(path|text = /datum/derived_definition)
	var/list/checks_cache //: list(text = /datum/requirement_definition)
	var/list/named_checks //: list(text = list(text|path|/datum|num))
	var/list/services //: list(/datum/service_definition)
	/// Every stage type -> its def (categories included), and the pipelines in id order.
	var/list/stage_by_type //: list(path = /datum/work_stage)
	var/list/pipelines //: list(/datum/work_pipeline)
	var/list/bundles //: list(/datum/definition_bundle)
	var/list/bundle_by_type //: list(path = /datum/definition_bundle)
	var/list/decls //: list(/datum/definition_decl)
	/// Every type some decl applies to (on_materialize checks this).
	var/list/decl_typecache //: list(path = num)
	/// bundle type -> flattened list of bundles (includes first, then itself).
	var/list/expansions //: list(path = list(/datum/definition_bundle))
	/// entity type -> /datum/scheduler_type_table (lazy).
	var/list/type_tables //: list(path = /datum/scheduler_type_table)
	/// Internal behaviours (timers).
	var/datum/scheduled_behaviour/timer_behaviour

/datum/definition_registry/proc/error(msg as text) as null
	LAZYADD(errors, msg)
	if(!quiet)
		stack_trace("om registry: [msg]")

/proc/definition_is_abstract(datum/core_definition/D) as num
	return D.abstract_type == D.type

/datum/definition_registry/proc/build() as null
	if(built)
		return
	type_metadata_registry()
	built = TRUE
	engine_prepare_interfaces()
	build_bundles()
	build_clocks()
	build_named_checks()
	build_relations()
	build_slot_holders()
	build_stages()
	build_behaviours()
	build_derived()
	build_services()
	check_field_reads()
	for(var/problem in scheduler_field_check_derived_inputs())
		error(problem)

// ---------------------------------------------------------------- bundles

/datum/definition_registry/proc/bundle_instance(path /*: path */) as /datum/definition_bundle
	var/datum/definition_bundle/B = bundle_by_type[path]
	if(B)
		return B
	if(!ispath(path, /datum/definition_bundle) && !ispath(path, /datum/definition_decl))
		error("[path] is not a bundle")
		return null
	B = new path
	bundle_by_type[path] = B
	LAZYADD(bundles, B)
	if(istype(B, /datum/definition_decl))
		var/datum/definition_decl/D = B
		if(!definition_is_abstract(D))
			var/list/of_list = islist(D.of) ? D.of : list(D.of)
			var/ok = length(of_list) > 0
			for(var/of_path in of_list)
				if(!ispath(of_path))
					ok = FALSE
			if(!ok)
				error("[D.type]: `of` must be a type path or a list of them")
			else
				LAZYADD(decls, D)
	return B

/datum/definition_registry/proc/build_bundles() as null
	var/list/roots
	if(!isnull(only_bundles))
		roots = only_bundles
	else
		roots = list()
		for(var/path in subtypesof(/datum/definition_bundle) | subtypesof(/datum/definition_decl))
			var/datum/definition_bundle/proto = path
			if(initial(proto.registry_skip) || initial(proto.abstract_type) == path)
				continue
			roots += path
	for(var/path in roots)
		bundle_instance(path)
	for(var/datum/definition_bundle/B as anything in bundles.Copy())
		expand(B.type, list())
	for(var/datum/definition_decl/D as anything in decls)
		for(var/of_path in (islist(D.of) ? D.of : list(D.of)))
			for(var/path in typesof(of_path))
				decl_typecache[path] = TRUE

/// Flattened include list of `path`: every included bundle (depth first, each
/// once), then `path` itself.
/datum/definition_registry/proc/expand(path /*: path */, list/stack /*: list(path) */) as /list /*returns: list(/datum/definition_bundle)*/
	if(expansions[path])
		return expansions[path]
	if(path in stack)
		error("bundle include cycle: [jointext(stack + path, " -> ")]")
		return list()
	var/datum/definition_bundle/B = bundle_instance(path)
	if(!B)
		return list()
	var/list/out /*: list(/datum/definition_bundle) */ = list()
	stack += path
	for(var/inc in B.include)
		for(var/datum/definition_bundle/sub as anything in expand(inc, stack))
			out |= sub
	stack -= path
	out |= B
	expansions[path] = out
	return out

// ---------------------------------------------------------------- clocks

/datum/definition_registry/proc/build_clocks() as null
	var/list/rows /*: list(text = list(text = num)) */ = list(
		CLOCK_BIO = list("min" = 0, "max" = 10),
	)
	for(var/datum/definition_bundle/B as anything in bundles)
		for(var/clock_id in B.clocks)
			rows[clock_id] = B.clocks[clock_id]
	for(var/id in rows)
		var/list/row = rows[id]
		var/datum/clock_definition/C = new
		C.id = id
		if(islist(row))
			for(var/key in row)
				if(!(key in list("min", "max")))
					error("clock [id]: unknown key [key]")
			if(!isnull(row["min"]))
				C.min_rate = num_or_null(row["min"])
			if(!isnull(row["max"]))
				C.max_rate = num_or_null(row["max"])
		LAZYADD(clocks, C)
		C.idx = length(clocks)
		clock_by_id[id] = C

// ---------------------------------------------------------------- checks

/datum/definition_registry/proc/build_named_checks() as null
	for(var/datum/definition_bundle/B as anything in bundles)
		for(var/name in B.checks)
			if(named_checks[name])
				error("check [name] defined twice (second in [B.type])")
			named_checks[name] = B.checks[name]
	for(var/name in named_checks)
		if(!definition_check_get(named_checks[name], src))
			error("check [name]: malformed spec")

// ---------------------------------------------------------------- relations

/datum/definition_registry/proc/build_relations() as null
	for(var/path /*: path /datum/relation_definition */ in subtypesof(/datum/relation_definition))
		var/datum/relation_definition/R = new path
		if(definition_is_abstract(R) || (R.registry_skip && !include_skipped))
			continue
		LAZYADD(relations, R)
		R.id = length(relations)
		relation_by_type[compatibility_type(path)] = R
		switch(R.shape)
			if(REL_ONE_TO_ONE)
				R.source_single = TRUE
				R.target_single = TRUE
			if(REL_ONE_TO_MANY)
				R.source_single = FALSE
				R.target_single = TRUE
			if(REL_MANY_TO_MANY, REL_SYMMETRIC)
				R.source_single = FALSE
				R.target_single = FALSE
		if(R.source_view && !R.source_single)
			error("relation [path]: source_view needs a single-target shape")
		if(R.target_view && !R.target_single)
			error("relation [path]: target_view needs a single-source shape")
		if(R.active_if)
			R.compiled_active_if = definition_check_get(R.active_if, src)
			if(!R.compiled_active_if)
				error("relation [path]: malformed active_if")
		if(R.holds_while)
			R.compiled_holds_while = definition_check_get(R.holds_while, src)
			if(!R.compiled_holds_while)
				error("relation [path]: malformed holds_while")

// ---------------------------------------------------------------- slots (containment.md §3)

/// Groups every built /datum/relation_definition/slot decl by its declared `holder`
/// (a type, or list of types), in declaration order (ties on `order`, lowest
/// first). Replaces the old per-holder-type slot_def_types() override: a
/// holder's slot list is the group whose key is the most-derived ancestor of
/// slot_holder_key() among every declared key -- the same resolution a proc
/// override chain would give, without one.
/datum/definition_registry/proc/build_slot_holders() as null
	var/list/order_serial /*: list(/datum/relation_definition/slot = num) */ = list()
	for(var/datum/relation_definition/R as anything in relations)
		if(!istype(R, /datum/relation_definition/slot))
			continue
		var/datum/relation_definition/slot/S = R
		if(!S.holder)
			continue
		var/list/holders = islist(S.holder) ? S.holder : list(S.holder)
		for(var/h in holders)
			var/list/group = slot_groups_by_holder[h]
			if(!group)
				group = list()
				slot_groups_by_holder[h] = group
				LAZYADD(slot_holder_types, h)
			group += S
			order_serial[S] = length(order_serial) + 1
	// Most-derived holder type first, so slot_group_for()'s first match wins.
	sortTim(slot_holder_types, GLOBAL_PROC_REF(cmp_slot_holder_type_derived))
	for(var/h in slot_groups_by_holder)
		var/list/group = slot_groups_by_holder[h]
		sortTim(group, /proc/cmp_slot_decl_order)

/proc/cmp_slot_holder_type_derived(a /*: path */, b /*: path */) as num
	if(a == b)
		return 0
	if(ispath(a, b))
		return -1 // a is a subtype of b: a is more derived, sorts first
	if(ispath(b, a))
		return 1
	return 0

/proc/cmp_slot_decl_order(datum/relation_definition/slot/a, datum/relation_definition/slot/b) as num
	if(a.order != b.order)
		return a.order - b.order
	return a.id - b.id

/// The slot decls declared for holder type (or key) `key`, or null: the group
/// of the most-derived declared holder type that `key` is a subtype of (or
/// equal to). Null when nothing was declared for it.
/datum/definition_registry/proc/slot_group_for(key /*: path|text */) as /list /*returns: list(/datum/relation_definition/slot)*/
	// The most-derived declared holder type `key` is (or is a subtype of). The list is sorted by a partial order only (unrelated types compare equal),
	// so the first match is not always the deepest: pick the one no other match is a subtype of.
	var/best = null
	for(var/h in slot_holder_types)
		if(key == h || ispath(key, h))
			if(isnull(best) || ispath(h, best))
				best = h
	return isnull(best) ? null : slot_groups_by_holder[best]

// ---------------------------------------------------------------- behaviours

/datum/definition_registry/proc/build_behaviours() as null
	var/list/pending /*: list(/datum/scheduled_behaviour|/datum/scheduled_behaviour/inline) */ = list()
	var/static/list/tick_keys /*: list(text) */
	if(!tick_keys)
		tick_keys = list("every", "clock", "lane", "max_interval", "max_dt", "relevance", "order_after", "requires", "step_interval", "max_catchup")
	for(var/path in subtypesof(/datum/scheduled_behaviour))
		if(ispath(path, /datum/scheduled_behaviour/inline))
			continue
		var/datum/scheduled_behaviour/B = new path
		if(definition_is_abstract(B) || (B.registry_skip && !include_skipped))
			continue
		if(!B.name)
			B.name = "[path]"
		// wake_on is derived from reads (fields.dm): a read field's channel always wakes it.
		B.wake_on |= field_reads_mask(B.reads_of, B.reads)
		pending += B
		behaviour_by_type[path] = B
	timer_behaviour = behaviour_by_type[/datum/scheduled_behaviour/internal/timers]
	// Inline behaviours from table rows.
	for(var/datum/definition_bundle/bundle as anything in bundles)
		bundle.compiled_behaviours = list()
		for(var/proc_path in bundle.reacts)
			var/mask = bundle.reacts[proc_path]
			if(!isnum(mask) || !mask)
				error("[bundle.type] reacts: [proc_path] needs a non-zero channel mask")
				continue
			var/datum/scheduled_behaviour/inline/B = make_inline_behaviour()
			B.mode = "react"
			B.system_key = km_bundle_key(bundle)
			B.call_path = proc_path
			B.wake_on = mask
			B.name = "[bundle.type]:[proc_path]"
			pending += B
			LAZYADD(bundle.compiled_behaviours, B)
		for(var/proc_path in bundle.ticks)
			var/list/row = bundle.ticks[proc_path]
			if(!islist(row))
				error("[bundle.type] ticks: [proc_path] row must be a list")
				continue
			var/bad = FALSE
			for(var/key in row)
				if(!(key in tick_keys))
					error("[bundle.type] ticks: [proc_path] unknown key [key]")
					bad = TRUE
			if(!isnum(row["every"]) || row["every"] <= 0)
				error("[bundle.type] ticks: [proc_path] needs every > 0")
				bad = TRUE
			if(bad)
				continue
			var/datum/scheduled_behaviour/inline/B = make_inline_behaviour()
			B.mode = "tick"
			B.system_key = km_bundle_key(bundle)
			B.call_path = proc_path
			B.every = num_or_null(row["every"])
			B.clock = row["clock"]
			B.lane = num_or_null(row["lane"]) || LANE_SIMULATION
			B.max_interval = num_or_null(row["max_interval"]) || 0
			B.max_dt = num_or_null(row["max_dt"]) || 0
			var/list/declared_relevance = row["relevance"]
			B.relevance = declared_relevance
			var/list/declared_order_after = row["order_after"]
			B.order_after = declared_order_after
			var/list/declared_requires = row["requires"]
			B.requires = declared_requires
			B.name = "[bundle.type]:[proc_path]"
			pending += B
			LAZYADD(bundle.compiled_behaviours, B)
		for(var/path in bundle.behaviours)
			if(!behaviour_by_type[path])
				error("[bundle.type] behaviours: unknown behaviour [path]")
	for(var/datum/scheduled_behaviour/B as anything in pending)
		var/datum/work_pipeline/P = B
		if(istype(P))
			compile_pipeline(P)
	for(var/datum/scheduled_behaviour/B as anything in pending)
		compile_behaviour(B)
	behaviours = definition_topo_order(pending, src)
	var/steps = 0
	for(var/i in 1 to length(behaviours))
		var/datum/scheduled_behaviour/B = behaviours[i]
		B.id = i
		if(B.step_interval)
			B.step_idx = ++steps
		if(istype(B, /datum/work_pipeline))
			var/datum/work_pipeline/P = B
			LAZYADD(pipelines, P)
			P.pipe_idx = length(pipelines)
	km_bind_behaviours(behaviours)

// ---------------------------------------------------------------- stages and pipelines

/// Instantiates every stage type (flyweights) and finds each one's family root.
/datum/definition_registry/proc/build_stages() as null
	for(var/path in subtypesof(/datum/work_stage))
		if(compatibility_type(path) == /datum/work_stage)
			continue
		var/datum/work_stage/T = new path
		if(T.registry_skip && !include_skipped)
			continue
		stage_by_type[path] = T
		if(!T.name)
			T.name = "[path]"
	for(var/path in stage_by_type)
		var/datum/work_stage/T = stage_by_type[path]
		if(definition_stage_is_category(path, src))
			continue
		var/root /*: path */ = path
		while(TRUE)
			var/parent = type_parent_of(root)
			if(compatibility_type(parent) == /datum/work_stage || definition_stage_is_category(parent, src))
				break
			root = parent
		T.family = root
		T.depth = definition_type_depth(T.of)
		// wake_on is derived from reads (fields.dm): a read field's channel always wakes the stage.
		T.wake_on |= field_reads_mask(T.of, T.reads)
	for(var/datum/definition_bundle/B as anything in bundles)
		for(var/path in B.stages)
			var/datum/work_stage/T = stage_by_type[path]
			if(!T || !T.family)
				error("[B.type] stages: [path] is not a stage")
			else if(!T.pipeline)
				error("[B.type] stages: [path] names no pipeline")

/// A grouping type sets `category` to its own path. Subtypes inherit a path that isn't theirs
/// (the abstract_type idiom), so only the declaring type is a category.
/proc/definition_stage_is_category(path /*: path */, datum/definition_registry/reg) as num
	if(reg.compatibility_type(path) == /datum/work_stage)
		return TRUE
	var/datum/work_stage/T = reg.stage_by_type[path]
	return T?.category == path

/// Number of parent_type hops from `path` up to /datum.
/proc/definition_type_depth(path /*: path */) as num
	. = 0
	while(path && path != /datum)
		path = type_parent_of(path)
		.++

/// Orders a pipeline's stages, compiles run_if, facts and wake masks, and lists its variants.
/datum/definition_registry/proc/compile_pipeline(datum/work_pipeline/P) as null
	P.reactive = !P.every && !P.step_interval
	P.frame_hooks = compatibility_type(P.frame_type) != /datum/work_frame
	P.variants = list()
	P.roots = list()
	P.plans = list()
	if(P.reactive)
		P.park_after = 0
	// Facts, from a prototype frame.
	if(!ispath(P.frame_type, /datum/work_frame))
		error("[P.name]: frame_type [P.frame_type] is not a /datum/work_frame")
		P.frame_type = /datum/work_frame
	var/datum/work_frame/proto = new P.frame_type
	P.fact_index = list()
	P.fact_procs = list()
	P.fact_deps = list()
	for(var/fact_name in proto.facts)
		var/list/row = proto.facts[fact_name]
		if(!islist(row) || !length(row) || isnull(row[1]))
			error("[P.name]: fact [fact_name] needs list(compute proc, depends_on)")
			continue
		if(length(P.fact_procs) >= 24)
			error("[P.name]: more than 24 facts")
			break
		LAZYADD(P.fact_procs, row[1])
		var/fact_dependencies = (length(row) > 1 ? row[2] : 0)
		LAZYADD(P.fact_deps, fact_dependencies)
		P.fact_index[fact_name] = length(P.fact_procs)
	// Family roots: listed types, or every family under a listed category that belongs here.
	for(var/listed in P.stages)
		if(!stage_by_type[listed] && compatibility_type(listed) != /datum/work_stage)
			error("[P.name]: stages names unknown stage [listed]")
			continue
		if(definition_stage_is_category(listed, src))
			for(var/path in stage_by_type)
				var/datum/work_stage/T = stage_by_type[path]
				if(T.family == path && !T.extra && T.pipeline == P.type && ispath(path, listed))
					LAZYOR(P.roots, path)
		else
			var/datum/work_stage/T = stage_by_type[listed]
			LAZYOR(P.roots, T.family)
	// Every family this pipeline can run: its roots, plus extras and decl-listed stages naming it.
	var/list/listed_by_decls /*: list(path = num) */ = list()
	for(var/datum/definition_bundle/B as anything in bundles)
		for(var/path in B.stages)
			listed_by_decls[path] = TRUE
	var/list/families /*: list(path) */ = P.roots.Copy()
	for(var/path in stage_by_type)
		var/datum/work_stage/T = stage_by_type[path]
		if(T.family == path && T.pipeline == P.type && (T.extra || listed_by_decls[path]))
			families |= path
	var/list/nodes = list()
	for(var/path in stage_by_type)
		var/datum/work_stage/T = stage_by_type[path]
		if(!T.family || !(T.family in families))
			continue
		// A path segment that only inherits its parent's `of` is not a variant of its own.
		if(path != T.family)
			var/datum/work_stage/parent = stage_by_type[type_parent_of(path)]
			if(parent && parent.of == T.of)
				continue
		nodes += T
		if(!P.variants[T.family])
			P.variants[T.family] = list()
		P.variants[T.family] += T
	for(var/root in P.variants)
		P.variants[root] = sortTim(P.variants[root], GLOBAL_PROC_REF(cmp_stage_variant))
	// Order: after/before between families, then `order`, then path; deterministic.
	var/n = length(nodes)
	nodes = sortTim(nodes, GLOBAL_PROC_REF(cmp_stage_order))
	var/list/index_of = list()
	for(var/i in 1 to n)
		index_of[nodes[i]] = i
	var/list/succ = new /list(n)
	for(var/i in 1 to n)
		succ[i] = list()
	for(var/i in 1 to n)
		var/datum/work_stage/T = nodes[i]
		for(var/other in T.after)
			var/datum/work_stage/O = stage_by_type[other]
			if(!O)
				error("[T.type]: after names unknown stage [other]")
				continue
			for(var/datum/work_stage/V as anything in P.variants[O.family])
				if(index_of[V])
					succ[index_of[V]] |= i
		for(var/other in T.before)
			var/datum/work_stage/O = stage_by_type[other]
			if(!O)
				error("[T.type]: before names unknown stage [other]")
				continue
			for(var/datum/work_stage/V as anything in P.variants[O.family])
				if(index_of[V])
					succ[i] |= index_of[V]
	var/list/order = definition_kahn(succ, n)
	if(length(order) < n)
		var/list/stuck /*: list(text) */ = list()
		for(var/i in 1 to n)
			if(!(i in order))
				var/datum/work_stage/T = nodes[i]
				stuck += "[T.type]"
				order += i
		error("[P.name]: stage after/before cycle among: [jointext(stuck, ", ")]")
	P.stage_defs = list()
	for(var/i in order)
		var/datum/work_stage/T = nodes[i]
		LAZYADD(P.stage_defs, T)
		T.pos = length(P.stage_defs)
	var/wake = P.wake_all
	for(var/datum/work_stage/T as anything in P.stage_defs)
		T.wake_mask = T.wake_on | P.wake_all
		wake |= T.wake_mask
		T.fact_covered = 0
		for(var/i in 1 to length(P.fact_deps))
			var/deps = P.fact_deps[i]
			if(deps && !(deps & ~T.wake_mask))
				T.fact_covered |= 1 << (i - 1)
		compile_run_if(P, T)
		T.gated = !isnull(T.run_if) || T.min_interval > 0
	P.wake_on |= wake
	P.run_mode = (P.frame_hooks ? PIPE_MODE_HOOKS : 0) | (length(P.fact_procs) ? PIPE_MODE_FACTS : 0) \
		| (P.profile_stride ? PIPE_MODE_PROFILING : 0) | (P.reactive ? PIPE_MODE_REACTIVE : 0) \
		| (!P.reactive && P.park_after ? PIPE_MODE_PARKS : 0)

/// Deepest `of` first; between equal depths, the least derived stage type.
/proc/cmp_stage_variant(datum/work_stage/a, datum/work_stage/b) as num
	if(a.depth != b.depth)
		return b.depth - a.depth
	return definition_type_depth(a.type) - definition_type_depth(b.type)

/proc/cmp_stage_order(datum/work_stage/a, datum/work_stage/b) as num
	if(a.order != b.order)
		return a.order - b.order
	return sorttext(b.type, a.type)

/// run_if: a conjunction of facts compiles to two bit masks; anything else to a check whose
/// target is the frame.
/datum/definition_registry/proc/compile_run_if(datum/work_pipeline/P, datum/work_stage/T) as null
	T.fact_req = 0
	T.fact_forbid = 0
	T.run_if_general = FALSE
	T.run_if_deps = 0
	T.skip_idles = FALSE
	if(isnull(T.run_if))
		return
	var/list/names = list()
	definition_run_if_fact_names(T.run_if, names)
	var/every_fact_raises = TRUE
	var/fact_deps = 0
	for(var/fact_name in names)
		var/i = P.fact_index[fact_name]
		if(!i)
			error("[T.type]: run_if names unknown fact [fact_name] ([P.name])")
			return
		if(!P.fact_deps[i])
			every_fact_raises = FALSE
		fact_deps |= P.fact_deps[i]
	var/list/masks /*: list(num) */ = list(0, 0)
	if(definition_run_if_masks(T.run_if, P, masks, FALSE))
		T.fact_req = num_or_null(masks[1])
		T.fact_forbid = num_or_null(masks[2])
		T.run_if_deps = fact_deps
	else
		T.compiled_run_if = definition_check_get(T.run_if, src)
		if(!T.compiled_run_if)
			error("[T.type]: malformed run_if")
			return
		T.run_if_general = TRUE
		T.run_if_deps = T.compiled_run_if.depends_on | fact_deps
	// A skipped stage idles when everything that can unblock it raises a channel it wakes on.
	T.skip_idles = every_fact_raises && T.run_if_deps && !(T.run_if_deps & ~T.wake_mask)

/// Fills masks (req, forbid) from frame facts, a negated fact and an all-of of those. FALSE otherwise.
/proc/definition_run_if_masks(spec /*: nested(num|text|path|/datum/entry/part|/datum/requirement_definition|null) */, datum/work_pipeline/P, list/masks /*: list(num) */, negated as num) as num
	if(!islist(spec))
		return FALSE
	var/list/L = spec
	if(length(L) == 1 && definition_registry().compatibility_type(L[1]) == /datum/requirement_definition/fact)
		var/i = P.fact_index[L[L[1]]]
		if(!i)
			return FALSE
		masks[negated ? 2 : 1] |= 1 << (i - 1)
		return TRUE
	if(!length(L) || !istext(L[1]))
		return FALSE
	switch(L[1])
		if("not")
			return !negated && length(L) == 2 && definition_run_if_masks(L[2], P, masks, TRUE)
		if("all")
			if(negated)
				return FALSE
			for(var/i in 2 to length(L))
				if(!definition_run_if_masks(L[i], P, masks, FALSE))
					return FALSE
			return TRUE
	return FALSE

/// Fact names anywhere in a spec.
/proc/definition_run_if_fact_names(spec /*: nested(num|text|path|/datum/entry/part|/datum/requirement_definition|null) */, list/out /*: list(text) */) as null
	if(!islist(spec))
		return
	var/list/L = spec
	if(length(L) == 1 && definition_registry().compatibility_type(L[1]) == /datum/requirement_definition/fact)
		out |= L[L[1]]
		return
	for(var/part in L)
		if(islist(part))
			definition_run_if_fact_names(part, out)

/datum/definition_registry/proc/compile_behaviour(datum/scheduled_behaviour/B) as null
	if(B.clock)
		var/datum/clock_definition/C = clock_by_id[B.clock]
		if(!C)
			error("[B.name]: unknown clock [B.clock]")
		else
			B.clock_idx = C.idx
	if(!(B.lane in 1 to LANE_COUNT))
		error("[B.name]: bad lane [B.lane]")
		B.lane = LANE_SIMULATION
	if(B.wake_if)
		B.compiled_wake_if = definition_check_get(B.wake_if, src)
		if(!B.compiled_wake_if)
			error("[B.name]: malformed wake_if")
	B.requires_mask = 0
	if(B.requires)
		B.compiled_requires = list()
		for(var/spec in definition_spec_list(B.requires))
			var/datum/requirement_definition/requirement = definition_check_get(spec, src)
			if(!requirement)
				error("[B.name]: malformed requires entry")
				continue
			LAZYADD(B.compiled_requires, requirement)
			B.requires_mask |= requirement.depends_on
	B.interest = B.wake_on | B.requires_mask
	var/list/intervals /*: list(num|text) */ = list(B.every, B.every, B.every, B.every)
	if(B.relevance)
		if(length(B.relevance) != 4)
			error("[B.name]: relevance needs 4 entries (NONE, NEAR, VISIBLE, WATCHED)")
		else
			for(var/i in 1 to 4)
				if(!isnull(B.relevance[i]))
					intervals[i] = B.relevance[i]
	B.compiled_intervals = intervals
	B.compiled_max_interval = B.max_interval || (4 * max(intervals))
	if(B.max_interval && B.every && B.max_interval < B.every)
		error("[B.name]: max_interval below every")
	for(var/path in B.order_after)
		if(!behaviour_by_type[path])
			error("[B.name]: order_after names unknown behaviour [path]")

/// A spec list may be a single spec (typepath, name, combinator) or a list of specs.
/proc/definition_spec_list(spec /*: path|text|list(text|path|/datum|list(text|path|/datum)) */) as /list /*returns: list(path|text|list(text|path|/datum))*/
	if(isnull(spec))
		return list() // no requires: nothing to check
	if(!islist(spec))
		return list(spec)
	var/list/L = spec
	if(length(L) && istext(L[1]) && (L[1] in list("all", "any", "not")))
		return list(spec)
	// A single parameterised spec list(path = arg).
	if(length(L) == 1 && ispath(L[1]) && !isnull(L[L[1]]))
		return list(spec)
	return L

/// Kahn's algorithm over order_after, deterministic by name. Cycles are boot
/// errors. Producer -> consumer edges (produces & wake_on) are added where
/// they don't create a cycle.
/proc/definition_topo_order(list/nodes /*: list(/datum/scheduled_behaviour) */, datum/definition_registry/reg) as /list /*returns: list(/datum/scheduled_behaviour)*/
	var/n = length(nodes)
	var/list/index_of = list()
	var/list/sorted_nodes = sortTim(nodes.Copy(), GLOBAL_PROC_REF(cmp_behaviour_name))
	for(var/i in 1 to n)
		var/datum/scheduled_behaviour/B = sorted_nodes[i]
		index_of[B] = i
	var/list/succ = new /list(n)
	for(var/i in 1 to n)
		succ[i] = list()
	for(var/i in 1 to n)
		var/datum/scheduled_behaviour/B = sorted_nodes[i]
		for(var/path in B.order_after)
			var/datum/scheduled_behaviour/A = reg.behaviour_by_type[path]
			if(A && index_of[A])
				succ[index_of[A]] |= i
	var/list/order = definition_kahn(succ, n)
	if(length(order) < n)
		var/list/stuck /*: list(text) */ = list()
		for(var/i in 1 to n)
			if(!(i in order))
				var/datum/scheduled_behaviour/B = sorted_nodes[i]
				stuck += B.name
				order += i
		reg.error("behaviour order_after cycle among: [jointext(stuck, ", ")]")
	else
		// Soft producer -> consumer edges.
		for(var/i in 1 to n)
			var/datum/scheduled_behaviour/P = sorted_nodes[i]
			if(!P.produces)
				continue
			for(var/j in 1 to n)
				if(i == j)
					continue
				var/datum/scheduled_behaviour/C = sorted_nodes[j]
				if(!(C.wake_on & P.produces) || (j in succ[i]))
					continue
				if(definition_reaches(succ, j, i))
					continue
				succ[i] |= j
		order = definition_kahn(succ, n)
	. = list()
	for(var/i in order)
		. += sorted_nodes[i]

/proc/definition_kahn(list/succ /*: list(list(num)) */, n as num) as /list /*returns: list(num)*/
	var/list/indeg = new /list(n)
	for(var/i in 1 to n)
		indeg[i] = 0
	for(var/i in 1 to n)
		for(var/j in succ[i])
			indeg[j]++
	var/list/ready = list()
	for(var/i in 1 to n)
		if(!indeg[i])
			ready += i
	. = list()
	while(length(ready))
		var/i = ready[1]
		ready.Cut(1, 2)
		. += i
		for(var/j in succ[i])
			indeg[j]--
			if(!indeg[j])
				// Keep deterministic: insert in index order.
				var/pos = 1
				while(pos <= length(ready) && ready[pos] < j)
					pos++
				ready.Insert(pos, j)

/proc/definition_reaches(list/succ /*: list(list(num)) */, start as num, goal as num) as num
	var/list/seen /*: list(text = num) */ = list()
	var/list/stack = list(start)
	while(length(stack))
		var/i = stack[length(stack)]
		stack.len--
		if(i == goal)
			return TRUE
		if(seen["[i]"])
			continue
		seen["[i]"] = TRUE
		for(var/j in succ[i])
			stack += j
	return FALSE

/proc/cmp_behaviour_name(datum/scheduled_behaviour/a, datum/scheduled_behaviour/b) as num
	return sorttext(b.name, a.name)

// ---------------------------------------------------------------- derived

/datum/definition_registry/proc/build_derived() as null
	for(var/path /*: path /datum/derived_definition */ in subtypesof(/datum/derived_definition))
		var/datum/derived_definition/D = new path
		if(definition_is_abstract(D) || (D.registry_skip && !include_skipped))
			continue
		if(!D.name)
			D.name = "[path]"
		add_derived(D, "[path]")
	for(var/datum/definition_bundle/B as anything in bundles)
		for(var/row in B.derived)
			var/datum/derived_definition/D = parse_derived_row(row, B)
			if(D)
				add_derived(D, "[B.type]")
	for(var/datum/derived_definition/D as anything in derived)
		compile_derived(D)
	order_derived()

/datum/definition_registry/proc/add_derived(datum/derived_definition/D, where as text) as null
	if(derived_by_name[D.name])
		error("derived [D.name] defined twice (second in [where])")
		return
	LAZYADD(derived, D)
	D.idx = length(derived)
	derived_by_name[D.name] = D
	if(D.type != /datum/derived_definition)
		derived_by_name[D.type] = D

/datum/definition_registry/proc/parse_derived_row(row /*: record(derive = text, name = text, expr = num|text|/datum/entry/part|null, channel = num|null, inputs = num|null, derived_inputs = list(text)|null, max_age = num|null) */, datum/definition_bundle/B) as /datum/derived_definition
	if(!islist(row))
		error("[B.type] derived: row must be a DERIVE*() list")
		return null
	var/list/L = row
	var/static/list/allowed /*: list(text) */
	if(!allowed)
		allowed = list("derive", "name", "expr", "channel", "inputs", "derived_inputs", "max_age")
	for(var/key in L)
		if(!istext(key) || !(key in allowed))
			error("[B.type] derived: unknown key [key]")
			return null
	var/kind = L["derive"]
	if(!istext(L["name"]))
		error("[B.type] derived: row needs a name")
		return null
	var/datum/derived_definition/D = new /datum/derived_definition
	D.name = L["name"]
	D.channel = num_or_null(L["channel"]) || 0
	D.inputs = num_or_null(L["inputs"]) || 0
	var/list/declared_derived_inputs = L["derived_inputs"]
	D.derived_inputs = declared_derived_inputs
	D.max_age = num_or_null(L["max_age"]) || 0
	switch(kind)
		if("check")
			D.expr = L["expr"]
			if(isnull(D.expr))
				error("[B.type] derived [D.name]: DERIVE needs a check expression")
				return null
		else
			error("[B.type] derived [D.name]: unknown kind [kind]")
			return null
	return D

/datum/definition_registry/proc/compile_derived(datum/derived_definition/D) as null
	if(D.expr)
		D.compiled_expr = definition_check_get(D.expr, src)
		if(!D.compiled_expr)
			error("derived [D.name]: malformed check expression")
		else
			D.inputs |= D.compiled_expr.depends_on
	for(var/name in D.derived_inputs)
		var/datum/derived_definition/src_d = derived_by_name[name]
		if(!src_d)
			error("derived [D.name]: input names unknown derived [name]")
		else if(!src_d.channel)
			error("derived [D.name]: input derived [name] has no channel")
		else
			D.inputs |= src_d.channel

/// Orders derived values so inputs come first; a cycle is a boot error.
/datum/definition_registry/proc/order_derived() as null
	var/n = length(derived)
	var/list/succ = new /list(n)
	for(var/i in 1 to n)
		succ[i] = list()
	for(var/datum/derived_definition/D as anything in derived)
		for(var/name in D.derived_inputs)
			var/datum/derived_definition/src_d = derived_by_name[name]
			if(src_d)
				succ[src_d.idx] |= D.idx
	var/list/order = definition_kahn(succ, n)
	if(length(order) < n)
		var/list/stuck /*: list(text) */ = list()
		for(var/i in 1 to n)
			if(!(i in order))
				var/datum/derived_definition/D = derived[i]
				stuck += D.name
				order += i
		error("derived input cycle among: [jointext(stuck, ", ")]")
	for(var/pos in 1 to length(order))
		var/datum/derived_definition/D = derived[order[pos]]
		D.order = pos

/datum/definition_registry/proc/derived_def(name_or_type /*: text|path */) as /datum/derived_definition
	var/datum/derived_definition/D = derived_by_name[name_or_type]
	if(!D)
		CRASH("om: unknown derived [name_or_type]")
	return D

// ---------------------------------------------------------------- services

/datum/definition_registry/proc/build_services() as null
	for(var/path /*: path /datum/service_definition */ in subtypesof(/datum/service_definition))
		var/datum/service_definition/S = new path
		if(definition_is_abstract(S) || (S.registry_skip && !include_skipped))
			continue
		LAZYADD(services, S)
		S.id = length(services)

// ---------------------------------------------------------------- per entity type

/// The compiled table for `path`: every decl whose `of` is an ancestor,
/// general first, with includes expanded. Built once per concrete type.
/datum/definition_registry/proc/type_table(path /*: path */) as /datum/scheduler_type_table
	var/datum/scheduler_type_table/T = type_tables[path]
	if(T)
		return T
	T = new
	type_tables[path] = T
	// General first: by the inheritance depth of the `of` entry that matched.
	var/list/applicable = list()
	for(var/datum/definition_decl/D as anything in decls)
		var/best = -1
		for(var/of_path in (islist(D.of) ? D.of : list(D.of)))
			if(ispath(path, of_path))
				best = max(best, definition_type_depth(of_path))
		if(best >= 0)
			applicable[D] = best
	applicable = sortTim(applicable, GLOBAL_PROC_REF(cmp_numeric_asc), TRUE)
	var/list/seen /*: list(/datum/definition_bundle = num) */ = list()
	var/list/behaviour_set /*: list(/datum/scheduled_behaviour) */ = list()
	for(var/datum/definition_decl/D as anything in applicable)
		for(var/datum/definition_bundle/B as anything in expand(D.type, list()))
			if(seen[B])
				continue
			seen[B] = TRUE
			for(var/datum/scheduled_behaviour/inline_b as anything in B.compiled_behaviours)
				behaviour_set |= inline_b
			for(var/bpath in B.behaviours)
				var/datum/scheduled_behaviour/full = behaviour_by_type[bpath]
				if(full)
					behaviour_set |= full
			for(var/stage_path in B.stages)
				LAZYOR(T.stages, stage_path)
			for(var/row in B.ui)
				LAZYADD(T.ui, list(row))
	T.behaviours = sortTim(behaviour_set, GLOBAL_PROC_REF(cmp_behaviour_id))
	for(var/datum/service_definition/S as anything in services)
		var/mine = 0
		for(var/observed in S.wake_on_any)
			if(ispath(path, observed))
				mine |= S.wake_on_any[observed]
		if(mine)
			T.service_mask |= mine
			LAZYADD(T.services, S)
			LAZYADD(T.service_masks, mine)
	T.derived_relays = scheduler_field_derived_relays_of(path)
	for(var/i in 1 to length(T.derived_relays) step 2)
		T.relay_mask |= num_or_null(scheduler_field_field_table(path)[T.derived_relays[i]])
	return T

/proc/cmp_behaviour_id(datum/scheduled_behaviour/a, datum/scheduled_behaviour/b) as num
	return a.id - b.id

/datum/definition_registry/proc/behaviour(path_or_def /*: path */) as /datum/scheduled_behaviour
	if(istype(path_or_def, /datum/scheduled_behaviour))
		return path_or_def
	var/datum/scheduled_behaviour/B = behaviour_by_type[compatibility_type(path_or_def)]
	if(!B)
		CRASH("om: unknown behaviour [path_or_def]")
	return B

/datum/definition_registry/proc/relation(path /*: path */) as /datum/relation_definition
	var/datum/relation_definition/R = relation_by_type[compatibility_type(path)]
	if(!R)
		CRASH("om: unknown relation [path]")
	return R




/// A compatibility carrier may redirect an old abstract alias to its real singleton type.
/datum/definition_registry/proc/compatibility_type(path /*: path */) /*returns: path*/
	return path

/// A synthesized callback carrier, overridable by compatibility presentation/profiling.
/datum/definition_registry/proc/make_inline_behaviour() as /datum/scheduled_behaviour/inline
	return new /datum/scheduled_behaviour/inline


/datum/definition_registry/New()
	if(!errors)
		errors = list()
	if(!behaviours)
		behaviours = list()
	if(!behaviour_by_type)
		behaviour_by_type = list()
	if(!clocks)
		clocks = list()
	if(!clock_by_id)
		clock_by_id = list()
	if(!relations)
		relations = list()
	if(!relation_by_type)
		relation_by_type = list()
	if(!slot_groups_by_holder)
		slot_groups_by_holder = list()
	if(!slot_holder_types)
		slot_holder_types = list()
	if(!derived)
		derived = list()
	if(!derived_by_name)
		derived_by_name = list()
	if(!checks_cache)
		checks_cache = list()
	if(!named_checks)
		named_checks = list()
	if(!services)
		services = list()
	if(!stage_by_type)
		stage_by_type = list()
	if(!pipelines)
		pipelines = list()
	if(!bundles)
		bundles = list()
	if(!bundle_by_type)
		bundle_by_type = list()
	if(!decls)
		decls = list()
	if(!decl_typecache)
		decl_typecache = list()
	if(!expansions)
		expansions = list()
	if(!type_tables)
		type_tables = list()
	..()
