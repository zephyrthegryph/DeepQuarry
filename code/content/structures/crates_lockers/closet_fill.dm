// The fill queue of the closets the map load made: their spawn lists are made one item at a time inside a budget (a job()), not one whole list per timer call.
//
// A closet's after_init() made its spawn list in one call: an emergency closet is eleven items at about 4 ms each, so a round's first ticks held calls of 140-230 ms
// (PERF_PROFILE 2026-11-13: closet_after_init, 126 emergency closets, 5.2 s in all, longest call 167 ms; the whole kind 9.4 s). A closet loaded with the map while the kernel
// runs (closet_after_init(), A.mapload) joins this queue instead: its spawn list is flattened into one entry per item (starts_with itself, so a closet that is looked
// at meanwhile shows what is still to come), and the job makes one item per step, as many steps as the job's share of the tick lasts. When a closet's list is made it takes
// in the loose items on its turf (closet_collect_loose()), as it did right after its list. Before the kernel runs (world init, where everything is one batch anyway) and in play
// (a closet made by hand, a test) nothing changes: the list is made at once.
//
// Trace: a summary line (CLOSET_FILL) when the queue drains, and a line for any step that took CLOSET_FILL_SLOW_MS or more, with the item.

/// A step (one item made) at least this long is logged.
#define CLOSET_FILL_SLOW_MS 5
/// The share of a tick the fill job may use in one run, in percent.
#define CLOSET_FILL_BUDGET 10
#define CLOSET_PLACEMENTS_PER_STEP 4

GLOBAL_DATUM_INIT(closet_fill, /datum/closet_fill, new /datum/closet_fill/round)

CAPABILITIES_PART(/datum/controller/global_vars, closet_fill)
	owns_one(nameof(closet_fill), /datum/closet_fill)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/closet_fill/round)

/datum/closet_fill/on_destroy(force as num)
	discard_stock()
	..()

/datum/closet_fill
	/// The closets whose spawn lists are not all made, oldest first.
	var/list/waiting = list() //: list(/obj/structure/closet)
	/// TRUE while the job runs.
	var/running = FALSE as num
	/// Counters of the current run of the queue and of the round: closets finished, items made, steps run, ms spent, the longest step.
	var/closets_done = 0 as num
	var/items_made = 0 as num
	var/steps = 0 as num
	var/total_ms = 0 as num
	var/max_step_ms = 0 as num
	var/slow_steps = 0 as num
	var/queued = 0 as num
	/// A private tree in nullspace until its last container has settled.
	var/atom/destination
	var/obj/item/storage/root_kit
	var/obj/item/storage/filling
	/// Each frame tracks the spawn list index and repetitions already made.
	var/list/frames //: list(list(num))
	var/obj/structure/closet/sweeping
	var/turf/sweep_origin
	var/list/obj/item/floor_items

CAPABILITIES(/datum/closet_fill)
	ref_many(nameof(waiting)) // a closet deleted while it waited leaves the queue by itself
	ref_one(nameof(sweeping))
	ref_one(nameof(sweep_origin))
	ref_many(nameof(floor_items))
	ref_one(nameof(destination))
	ref_one(nameof(root_kit))
	ref_one(nameof(filling))

/// Only plain stock families whose setup doesn't inspect the finished contents.
/// A branded cigarette case, for instance, must see its children during setup.
/datum/closet_fill/proc/slice_stock(path) as num
	// These empty shells have no children to stage. Construct in place, avoiding
	// a second move through every turf and containment listener at publication.
	if(path == /obj/item/storage/box || path == /obj/item/storage/box/freezer)
		return FALSE
	return ispath(path, /obj/item/storage/excavation) || ispath(path, /obj/item/storage/mre) || ispath(path, /obj/item/storage/firstaid) || ispath(path, /obj/item/storage/pill_bottle) || ispath(path, /obj/item/storage/toolbox) || ispath(path, /obj/item/storage/box) || ispath(path, /obj/item/storage/belt)

/datum/closet_fill/proc/discard_stock() as null
	var/obj/item/storage/abandoned = root_kit
	rel_clear(src, nameof(destination))
	rel_clear(src, nameof(root_kit))
	rel_clear(src, nameof(filling))
	frames = null
	if(!QDELETED(abandoned) && !abandoned.loc)
		spent(abandoned, force = TRUE)

/// One construction or one holder settlement per step. The outer closet's
/// starts_with head stays in place until publication. Nested children can be
/// made directly in their holder because the entire tree remains private.
/datum/closet_fill/proc/stock_step(atom/C, path /*: path */) as num
	if(!root_kit)
		var/obj/item/storage/kit = make(path, defer_stock = TRUE)
		if(QDELETED(kit))
			return TRUE
		rel_set(src, nameof(destination), C)
		rel_set(src, nameof(root_kit), kit)
		rel_set(src, nameof(filling), kit)
		frames = list(list(1, 0))
		return FALSE
	var/obj/item/storage/S = filling
	var/list/frame /*: list(num) */ = frames[length(frames)]
	if(frame[1] <= length(S.starts_with))
		var/child_path = S.starts_with[frame[1]]
		var/list/spec = resolve_spawn_value(S.starts_with[child_path])
		frame[2]++
		if(frame[2] >= max(1, round(spec["count"])))
			frame[1]++
			frame[2] = 0
		if(!spec["variant"] && slice_stock(child_path))
			var/obj/item/storage/child = make(child_path, at = S, defer_stock = TRUE)
			if(!QDELETED(child))
				rel_set(src, nameof(filling), child)
				frames.Add(list(list(1, 0)))
		else
			spawn_with_variant(child_path, S, spec["variant"])
			// Adopt each completed child while the tree is private. Deferring
			// all slot callbacks until calibration stalled on full boxes.
			if(!QDELETED(S) && cell_grid_of(S))
				ledger_probe(S)
		return FALSE
	if(length(frame) == 2)
		S.set_defer_stock(FALSE)
		if(length(S.starts_with))
			S.adopt_starting_stock()
			if(cell_grid_of(S) && isnull(S.calibrate_size(CLOSET_PLACEMENTS_PER_STEP)))
				frame += TRUE
				return FALSE
	else
		var/datum/capability/lib/cell_grid/grid = cell_grid_of(S)
		if(grid && isnull(grid.settle(S, max_placements = CLOSET_PLACEMENTS_PER_STEP)))
			return FALSE
	frames.len--
	if(S != root_kit)
		rel_set(src, nameof(filling), S.loc)
		if(filling && cell_grid_of(filling))
			ledger_probe(filling)
		return FALSE
	if(!QDELETED(C))
		var/publish_start = TICK_USAGE
		S.forceMove(C)
		KM_SLOW_INNER(publish_start, "publish staged [S.type]")
	discard_stock()
	return TRUE

/// Resume a workbench supply or merchant shipment using the same nested
/// stock frames as a locker. Caller keeps the position until the item is ready.
/datum/closet_fill/proc/product_step(atom/target, path /*: path */) as /obj/item
	if(!slice_stock(path))
		return new path(target)
	var/obj/item/storage/finished = root_kit
	if(!stock_step(target, path))
		return null
	if(!finished || finished.loc != target)
		CRASH("Could not publish staged [path] to [target]")
	return finished

/// `C`, loaded with the map, joins the fill queue. FALSE (it is filled at once) before the kernel runs.
/proc/closet_fill_enqueue(obj/structure/closet/C) as num
	var/datum/closet_fill/Q = GLOB.closet_fill
	if(!Kernel?.processing)
		return FALSE
	Q.queue_closet(C)
	if(!Q.running)
		Q.running = TRUE
		job(Q, TYPE_PROC_REF(/datum/closet_fill, fill_step), budget = CLOSET_FILL_BUDGET, then = TYPE_PROC_REF(/datum/closet_fill, fill_done))
	return TRUE

/datum/closet_fill/proc/queue_closet(obj/structure/closet/C) as null
	var/list/flat /*: list(path) */ = list()
	for(var/path in C.starts_with)
		var/list/spec = resolve_spawn_value(C.starts_with[path])
		for(var/i in 1 to max(1, spec["count"]))
			flat += path
	C.set_starts_with(flat)
	queued++
	rel_add(src, nameof(waiting), C)

/// One step: one item of the oldest waiting closet, or that closet's loose-item pass when its list is made.
/datum/closet_fill/proc/fill_step(datum/act/timer/A) as num
	var/started = TICK_USAGE_REAL
	var/what = "nothing"
	var/before_create = 0
	var/after_create = 0
	if(frames && (QDELETED(destination) || QDELETED(root_kit) || QDELETED(filling) || !length(waiting) || destination != waiting[1]))
		discard_stock()
	// A destroyed closet leaves waiting automatically. Never transfer its
	// outstanding items to the next closet, or take an item a player moved.
	if(!sweeping || LAZYACCESS(waiting, 1) != sweeping || sweeping.opened || !sweep_origin || sweeping.loc != sweep_origin)
		if(length(floor_items))
			rel_clear(src, nameof(floor_items))
	while(length(waiting))
		var/obj/structure/closet/C = waiting[1]
		if(QDELETED(C))
			rel_remove(src, nameof(waiting), C)
			continue
		var/list/left /*: list(path) */ = C.starts_with
		if(length(left))
			var/path = left[1]
			// Resolve a single plain kit roll once, using the closet's map seed.
			// Composite tables and rolls with side effects stay with loot_spawn.
			if(!frames && (path == /obj/random/mre || path == /obj/random/medical/pillbottle))
				var/datum/loot_decl/D = loot_decl_for(path)
				if(D?.main_table && D.count == 1 && D.chance == 100 && !D.per_round && !D.hook && !D.self_roll && !length(D.all))
					path = D.main_table.pick_entry(loot_rng_at(C, path))
			what = "[path] in [C.type]"
			before_create = TICK_USAGE_REAL
			if(frames || slice_stock(path))
				if(filling)
					var/list/current_frame /*: list(num) */ = frames[length(frames)]
					var/index = current_frame[1]
					var/part = index <= length(filling.starts_with) ? filling.starts_with[index] : "settle"
					what = "[part] in [filling.type] inside [what]"
				try
					if(!stock_step(C, path))
						after_create = TICK_USAGE_REAL
						break
				catch(var/exception/error)
					discard_stock()
					report_caught_exception(error, "closet stock [what]")
			else
				variant_new(path, C)
			after_create = TICK_USAGE_REAL
			// Construction skips movement notifications. A draw can run between
			// budgeted steps, before the final loose-item pass syncs the slots.
			if(!QDELETED(C))
				C.set_starts_with(left.Copy(2))
				if(C.containment_ledger())
					ledger_probe(C) // adopt into the existing ledger with its adoption guard
			items_made++
		else
			what = "loose items of [C.type]"
			if(sweeping != C)
				C.set_starts_with(null)
				rel_set(src, nameof(sweeping), C)
				rel_set(src, nameof(sweep_origin), get_turf(C))
				C.closet_collect_loose(TRUE, src)
			else if(length(floor_items))
				var/obj/item/I = floor_items[1]
				rel_remove(src, nameof(floor_items), I)
				if(!QDELETED(I) && I.loc == sweep_origin && !I.density && !I.anchored)
					what = "[I.type] loose in [C.type]"
					move_into(C, null, I)
			if(length(floor_items))
				break
			rel_clear(src, nameof(sweeping))
			rel_clear(src, nameof(sweep_origin))
			if(!QDELETED(C))
				rel_remove(src, nameof(waiting), C)
			closets_done++
		break
	var/step_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	steps++
	total_ms += step_ms
	max_step_ms = max(max_step_ms, step_ms)
	if(step_ms >= CLOSET_FILL_SLOW_MS)
		slow_steps++
		var/detail = ""
		if(after_create)
			var/create_ms = TICK_DELTA_TO_MS(after_create - before_create)
			var/prepare_ms = TICK_DELTA_TO_MS(before_create - started)
			detail = " prepare_ms=[round(prepare_ms, 0.01)] create_ms=[round(create_ms, 0.01)] sync_ms=[round(step_ms - prepare_ms - create_ms, 0.01)]"
		log_world("CLOSET_FILL: one step took [round(step_ms, 0.01)] ms ([what]); [slow_steps] such step(s), longest [round(max_step_ms, 0.01)] ms, [length(waiting)] closet(s) still waiting[detail]")
	return length(waiting) ? JOB_MORE : JOB_DONE

/// The queue drained.
/datum/closet_fill/proc/fill_done(datum/act/timer/A) as null
	running = FALSE
	log_world("CLOSET_FILL: [closets_done] of [queued] queued closet(s) filled, [items_made] item(s) in [steps] step(s), [round(total_ms, 0.1)] ms in all, longest step [round(max_step_ms, 0.01)] ms")
