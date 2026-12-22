// A map load as a job() (doc/rewrite/final_api.html, section 2 "Chunked work and paths"; section 19 "E6").
//
// Loading a template (or a whole z-level) is long work that must give the tick back, so it is one
// /datum/map_load: a job whose steps each do a bounded chunk of one phase and return JOB_MORE until the
// load is finished, and whose then() schedules the caller's then(). The phases, in order:
//
//   PREPARE  work out where it goes, annihilate what is in the way, allocate the z-level (new_z loads)
//   PARSE    parse the map text, a few regex matches per step (skipped when a parsed map is cached)
//   CACHE    build the model cache, a few models per step
//   BEGIN    SSatoms is told a map load is running; the world grows to fit
//   PLACE    build the cells, MAPLOAD_CHUNK_CELLS per step (parsed_map.load_chunk())
//   INIT     initialize the new atoms, one SSatoms chunk per step (the same frame InitializeAtoms() opens)
//   POST     atmos init, power, the shuttle queue, on_map_loaded()
//
// Loads run one at a time (they share SSatoms' load state and the world's size): a load submitted while
// another runs waits in the mapping system's load queue and starts when the running one finishes.
//
// The synchronous drive is the same machine run to completion inline with no budget: map_template.load()
// and load_new_z() use it for the boot map and templates (the kernel is not ticking jobs yet), for nested
// loads and for tests, and a sync parse still yields between matches as `new /datum/parsed_map` always did.

#define MAP_LOAD_AT 1
#define MAP_LOAD_NEW_Z 2

#define MAP_LOAD_PREPARE 1
#define MAP_LOAD_PARSE 2
#define MAP_LOAD_CACHE 3
#define MAP_LOAD_BEGIN 4
#define MAP_LOAD_PLACE 5
#define MAP_LOAD_INIT 6
#define MAP_LOAD_POST 7
#define MAP_LOAD_VACUUM 8

/// Regex matches the parser handles per job step.
#define MAP_LOAD_PARSE_MATCHES 24
/// Models the cache builder handles per job step.
#define MAP_LOAD_CACHE_MODELS 12

/// Queued async loads wait in the mapping system, oldest first (the running load is GLOB.map_load_active).
GLOBAL_DATUM(map_load_active, /datum/map_load)

/// Queues a load behind the running one.
/proc/map_load_enqueue(datum/map_load/M) as null
	map_load_queue_add(M)

/datum/map_load
	// The load's inputs. Plain references: the load is a short-lived job and the template outlives it
	// (a template is a long-lived singleton; a deleted one fails the load at its next step).
	var/datum/map_template/template
	var/mode = MAP_LOAD_AT as num
	var/centered = FALSE as num
	var/origin_x = 0 as num
	var/origin_y = 0 as num
	var/origin_z = 0 as num
	/// Run as after(then_owner, 0, then, with = then_with + result) once the load is over (the result is the new z, TRUE, or FALSE); null: nothing.
	/// A proc-ref slot field: New()'s slot `then` fills it.
	var/then //: text|/proc|null
	var/datum/then_owner
	var/list/then_with //: list(/datum|num|text|path|list(json))

	var/phase = MAP_LOAD_PREPARE as num
	var/result = FALSE as num
	/// Where the map goes (the template's corner for an `at` load; 1,1 or centered on the new z).
	var/place_x = 0 as num
	var/place_y = 0 as num
	var/place_z = 0 as num
	var/new_z = 0 as num
	var/growing_z = 0 as num
	var/unplaced_row = 1 as num
	var/air_row = 0 as num
	var/list/bounds //: list(num)
	var/started_at = 0 as num
	var/timing_inc_z = 0 as num
	var/timing_loaded = 0 as num
	var/steps = 0 as num
	/// The longest job step (ms) and the phase it ran in: what one tick paid at most for this load (read by the template's load_finished()).
	var/worst_step_ms = 0 as num
	var/worst_step_phase = 0 as num
	/// The ms of BYOND's world.increment_max_z() in a job step: one native call that allocates the whole level and cannot be split (RustyDream
	/// grows a level in slices instead, grow_level). Counted apart from worst_step_ms, which is what the load's own sliced steps cost.
	var/native_grow_ms = 0 as num
	/// Job steps of EXTERIOR_STALL_STEP_MS or more (the share of stalls among `steps`, read by the template's load_finished()).
	var/stall_steps = 0 as num

	// What is being parsed / placed.
	var/datum/parsed_map/parsed
	/// The parsed map new_z loads copy from (GLOB.cached_maps), while it is still being parsed and cached.
	var/datum/parsed_map/source
	/// A parse this load made for itself and no template or cache keeps (a working copy of the cached map): deleted when the load is over.
	var/datum/parsed_map/scratch
	var/cache_key //: /file|null
	var/datum/atom_init_job/init_job
	var/list/init_ctx //: record(unplaced = list(/turf)|null, targets = list(/atom), areas = list(/area), atmos = list(/obj/machinery/atmospherics), shuttle_queue = num)

CAPABILITIES(/datum/map_load)
	ref_one(nameof(then_owner))
	ref_one(nameof(template), /datum/map_template)
	ref_one(nameof(parsed), /datum/parsed_map)
	ref_one(nameof(source), /datum/parsed_map)
	owns_one(nameof(scratch), /datum/parsed_map)
	owns_one(nameof(init_job), /datum/atom_init_job)

/datum/map_load/New(datum/map_template/template, mode as num, centered as num, turf/at, then /*: /proc|text */, datum/then_owner, list/then_with /*: list(text = json|path|/datum|/client) */)
	PROC_SLOT(then)
	rel_set(src, nameof(template), template)
	src.mode = mode
	src.centered = centered
	src.then = then
	if(then_owner)
		rel_set(src, nameof(then_owner), then_owner)
	src.then_with = then_with
	if(at)
		origin_x = at.x
		origin_y = at.y
		origin_z = at.z

/// Runs the load as a job, or queues it behind the one running.
/datum/map_load/proc/submit() as /datum/map_load
	if(GLOB.map_load_active)
		map_load_enqueue(src)
		return src
	start_job()
	return src

/datum/map_load/proc/start_job() as null
	rel_set(GLOB, nameof(GLOB.map_load_active), src)
	job(src, TYPE_PROC_REF(/datum/map_load, run_step), 20, TYPE_PROC_REF(/datum/map_load, finished))

/// Runs the whole load inline, to completion, and returns its result.
/datum/map_load/proc/run_sync() as num
	while(advance(TRUE) == JOB_MORE)
		continue
	return result

/// One job step.
/datum/map_load/proc/run_step(datum/act/timer/A) as num
	var/started = TICK_USAGE
	var/at_phase = phase
	var/native_before = native_grow_ms
	. = advance(FALSE)
	var/ms = TICK_USAGE_TO_MS(started) - (native_grow_ms - native_before)
	if(ms > worst_step_ms)
		worst_step_ms = ms
		worst_step_phase = at_phase
	if(ms >= EXTERIOR_STALL_STEP_MS)
		stall_steps++

/// The job finished: hand over the result and start whatever was waiting.
/datum/map_load/proc/finished(datum/act/timer/A) as null
	if(GLOB.map_load_active == src)
		rel_clear(GLOB, nameof(GLOB.map_load_active))
	if(then)
		after(then_owner, 0, then, with = (then_with || list()) + list(result))
	then = null
	rel_clear(src, nameof(then_owner))
	then_with = null
	release()
	if(!GLOB.map_load_active && map_load_queue_length())
		var/datum/map_load/next = map_load_queue_next() // out of the queue, not disposed: start_job() makes it the active load
		next.start_job()
	var/datum/map_template/owner_template = template
	if(istype(owner_template) && !QDELETED(owner_template))
		owner_template.load_finished(src)
		rel_remove(owner_template, nameof(owner_template.loads), src) // last: the template owns the load, and this is its end

/// Drops what the finished load held.
/datum/map_load/proc/release() as null
	if(growing_z)
		var/handle = RUNTIME_API("grow_level")
		RUSTG_CALL(handle)(src, growing_z, 0)
		growing_z = 0
	rel_clear(src, nameof(parsed))
	rel_clear(src, nameof(source))
	rel_clear(src, nameof(scratch))
	rel_clear(src, nameof(init_job))
	init_ctx = null

/// Does one chunk of the current phase. JOB_MORE until the load is over (JOB_DONE).
/datum/map_load/proc/advance(sync as num) as num
	steps++
	var/datum/map_template/T = template
	if(!istype(T) || QDELETED(T))
		log_mapping("map load: its template was deleted; dropping the load.")
		return abandon()
	var/more = JOB_MORE
	// A runtime in a step must not leave the load (and SSatoms' load state) half open, or every later load would wait on it.
	try
		switch(phase)
			if(MAP_LOAD_PREPARE)
				more = do_prepare(T, sync)
			if(MAP_LOAD_PARSE)
				more = do_parse(sync)
			if(MAP_LOAD_CACHE)
				more = do_cache(sync)
			if(MAP_LOAD_BEGIN)
				more = do_begin(T, sync)
			if(MAP_LOAD_PLACE)
				more = do_place(sync)
			if(MAP_LOAD_INIT)
				more = do_init(T, sync)
			if(MAP_LOAD_VACUUM)
				more = init_vacuum_strip(sync)
			if(MAP_LOAD_POST)
				more = do_post(T)
	catch(var/exception/e)
		report_caught_exception(e, "map load ([T.name], phase [phase])")
		return abandon()
	return more

/// Ends a load that cannot finish: SSatoms and the kernel stop treating a map as loading.
/datum/map_load/proc/abandon() as num
	var/datum/parsed_map/P = parsed
	if(P?.loading)
		P.load_finish()
		Kernel.StopLoadingMap()
	if(init_ctx)
		var/datum/map_template/T = template
		T?.init_bounds_end(init_ctx)
	result = FALSE
	if(mode == MAP_LOAD_NEW_Z && new_z && SSatoms.is_initialized() != INITIALIZATION_INSSATOMS)
		// A level that never got its template still has its uninitialized turfs: they initialize now, in one go.
		SSatoms.InitializeAtoms(uninitialized_z_turfs(null))
	release()
	return JOB_DONE

/// PREPARE: where it goes and what gets in the way.
/datum/map_load/proc/do_prepare(datum/map_template/T, sync as num) as num
	// The world's size is fixed after boot (world_size.dm): a template that does not fit is refused before it allocates anything.
	if(!world_size_admits(T))
		return abandon()
	if(!growing_z)
		started_at = REALTIMEOFDAY
	if(mode == MAP_LOAD_AT)
		var/turf/origin = locate(origin_x, origin_y, origin_z)
		var/turf/place = origin
		if(centered)
			place = locate(origin_x - round((T.width)/2) , origin_y - round((T.height)/2) , origin_z) // %180 catches East/West (90,270) rotations on true, North/South (0,180) rotations on false
		if(!place)
			return abandon()
		if(place.x+T.width > world.maxx)
			return abandon()
		if(place.y+T.height > world.maxy)
			return abandon()
		if(T.annihilate)
			T.annihilate_bounds(origin, centered)
		place_x = place.x
		place_y = place.y
		place_z = place.z
		// Accept cached maps, but don't save them automatically - we don't want
		// ruins clogging up memory for the whole round.
		var/datum/parsed_map/P = T.parsed_map
		var/made = FALSE
		if(!P)
			P = new /datum/parsed_map/working()
			made = TRUE
		rel_set(src, nameof(parsed), P)
		rel_set(src, nameof(source), P)
		if(made && !T.keep_cached_map)
			rel_set(src, nameof(scratch), P) // nobody keeps it: it goes with the load
		else
			rel_set(T, nameof(T.parsed_map), T.keep_cached_map ? P : null)
		phase = P.bounds ? MAP_LOAD_CACHE : MAP_LOAD_PARSE
		if(phase == MAP_LOAD_PARSE)
			P.parse_begin(file(T.mappath), -INFINITY, INFINITY, -INFINITY, INFINITY, -INFINITY, INFINITY, FALSE)
		return JOB_MORE
	// A whole new z-level.
	var/x = 1
	var/y = 1
	if(centered)
		x = round((world.maxx - T.width)/2)
		y = round((world.maxy - T.height)/2)
	// This would normally be handled by SSmapping. Capture the allocated z
	// up front: the load yields, and re-reading world.maxz afterward
	// would pick up any z allocated meanwhile, building this map onto the
	// wrong (possibly occupied) z-level. Use new_z everywhere and return it.
	var/old_top_z = world.maxz
	// A freshly allocated template z is an independent level unless its own
	// map_data landmarks explicitly describe a multiz stack. While old_top_z
	// was the top of the world, HasAbove(old_top_z) masked any stale TRUE entry
	// in the level map. Growing world.maxz would otherwise activate that latent
	// edge and vertically join an unrelated shuttle/sector z to this template.
	if(!growing_z)
		SSmapping.link_level_up(old_top_z, FALSE)
		if(!sync && (world.params["rustydream-session"] == "1" || world.params["rustydream-map-levels"] == "1") && world.turf == /turf/space && world.area == /area/space && !GLOB.use_preloader)
			growing_z = old_top_z + 1
	// Only the current slice suppresses Initialize. Other jobs always see the
	// usual SSatoms state, and locate() sees the original dimensions until
	// the runtime atomically publishes the complete set of space turfs.
	var/grow_source = "new z [REF(src)]"
	SSatoms.map_loader_begin(grow_source)
	try
		if(growing_z)
			var/handle = RUNTIME_API("grow_level")
			var/step_result /*: num */ = RUSTG_CALL(handle)(src, growing_z, 2)
			if(step_result == -1)
				growing_z = 0 // unsupported default, use ordinary growth
			else if(step_result == growing_z)
				new_z = growing_z
				growing_z = 0
				if(T.blank_vacuum && SSair?.initialized && SSatoms.is_initialized() != INITIALIZATION_INSSATOMS)
					air_row = 1
				world.finish_level_growth(new_z, TRUE, !!air_row)
			else if(step_result != 0)
				SSatoms.map_loader_stop(grow_source)
				return abandon()
		if(!growing_z && !new_z)
			var/grow_started = TICK_USAGE
			new_z = world.increment_max_z()
			if(!sync)
				native_grow_ms += TICK_USAGE_TO_MS(grow_started)
	catch(var/exception/e)
		SSatoms.map_loader_stop(grow_source)
		throw e
	SSatoms.map_loader_stop(grow_source)
	if(growing_z)
		return JOB_MORE
	timing_inc_z = REALTIMEOFDAY
	place_x = x
	place_y = y
	place_z = new_z
	T.on_map_preload(new_z)
	if(T.blank_vacuum && world.turf == /turf/space && world.area == /area/space)
		timing_loaded = REALTIMEOFDAY
		phase = SSatoms.is_initialized() == INITIALIZATION_INSSATOMS ? MAP_LOAD_POST : MAP_LOAD_VACUUM
		return JOB_MORE
	cache_key = file(T.mappath)
	if(!(cache_key in GLOB.cached_maps))
		var/datum/parsed_map/P = new /datum/parsed_map()
		rel_set(src, nameof(source), P)
		rel_set(src, nameof(parsed), P)
		phase = MAP_LOAD_PARSE
		P.parse_begin(cache_key, -INFINITY, INFINITY, -INFINITY, INFINITY, -INFINITY, INFINITY, FALSE)
	else
		rel_set(src, nameof(source), GLOB.cached_maps[cache_key])
		phase = MAP_LOAD_CACHE
	return JOB_MORE

/// PARSE: a few regex matches per step.
/datum/map_load/proc/do_parse(sync as num) as num
	var/datum/parsed_map/P = source
	if(P.parse_step(sync ? INFINITY : MAP_LOAD_PARSE_MATCHES, sync))
		return JOB_MORE
	P.parse_finish()
	phase = MAP_LOAD_CACHE
	return JOB_MORE

/// CACHE: a few models per step. The cache is built the way the sync loader builds it (no_changeturf FALSE).
/datum/map_load/proc/do_cache(sync as num) as num
	var/datum/parsed_map/P = source
	if(!isnull(P.bounds))
		P.build_cache(FALSE, null, sync ? INFINITY : MAP_LOAD_CACHE_MODELS)
		if(P.cache_building)
			return JOB_MORE
	if(mode == MAP_LOAD_NEW_Z)
		if(!(cache_key in GLOB.cached_maps))
			GLOB.cached_maps[cache_key] = P
		var/datum/parsed_map/cached = GLOB.cached_maps[cache_key]
		if(isnull(cached.bounds))
			rel_set(src, nameof(parsed), cached)
		else
			var/datum/parsed_map/mine = cached.copy()
			rel_set(src, nameof(scratch), mine) // this load's own copy: it goes with the load
			rel_set(src, nameof(parsed), mine)
	phase = MAP_LOAD_BEGIN
	return JOB_MORE

/// BEGIN: the load starts (the kernel and SSatoms are told), and the world grows to fit.
/datum/map_load/proc/do_begin(datum/map_template/T, sync as num) as num
	var/datum/parsed_map/P = parsed
	if(isnull(P.bounds))
		// Nothing parsed: nothing to place (load_map() skipped the load the same way).
		return finish_place(T, FALSE)
	Kernel.StartLoadingMap()
	if(mode == MAP_LOAD_AT)
		P.load_begin(sync, place_x, place_y, place_z, TRUE, FALSE, -INFINITY, INFINITY, -INFINITY, INFINITY, -INFINITY, INFINITY, FALSE, FALSE)
	else
		P.load_begin(sync, place_x, place_y, place_z, FALSE, TRUE, -INFINITY, INFINITY, -INFINITY, INFINITY, -INFINITY, INFINITY, FALSE, TRUE)
	phase = MAP_LOAD_PLACE
	return JOB_MORE

/// PLACE: a chunk of cells per step.
/datum/map_load/proc/do_place(sync as num) as num
	var/datum/parsed_map/P = parsed
	if(P.load_chunk(sync) == JOB_MORE)
		return JOB_MORE
	var/ok = P.load_finish()
	Kernel.StopLoadingMap()
	return finish_place(template, ok)

/// The map is placed: on to initializing it, or the end if it placed nothing.
/datum/map_load/proc/finish_place(datum/map_template/T, ok as num) as num
	var/datum/parsed_map/P = parsed
	timing_loaded = REALTIMEOFDAY
	if(!ok)
		return abandon()
	bounds = P.bounds
	if(!bounds)
		return abandon()
	// initialize things that are normally initialized after map load
	init_ctx = T.init_bounds_begin(bounds)
	if(!init_ctx)
		phase = MAP_LOAD_POST
		return JOB_MORE
	var/datum/atom_init_job/I = new
	var/list/targets /*: list(/atom) */ = init_ctx["targets"]
	if(mode == MAP_LOAD_NEW_Z)
		I.slice_budget = 10
		init_ctx["unplaced"] = list()
	I.atoms = targets
	rel_set(src, nameof(init_job), I)
	phase = MAP_LOAD_INIT
	return JOB_MORE

/// No mapped contents, power or atmosphere machines need a shared frame.
/// Closing one row at a time also bounds the deferred adjacency work.
/datum/map_load/proc/init_vacuum_strip(sync as num) as num
	// No template cells or vertical links exist yet. Finish gas and heat
	// registration before the first turf can skip its mapload registration.
	if(air_row)
		var/rows = min(world.maxy - air_row + 1, max(1, round(1024 / world.maxx)))
		SSair.register_vacuum_rows(new_z, air_row, rows)
		air_row += rows
		if(air_row > world.maxy)
			air_row = 0
		return JOB_MORE
	if(!init_job)
		var/datum/atom_init_job/strip = new
		strip.atoms = block(locate(1, unplaced_row, new_z), locate(world.maxx, unplaced_row, new_z))
		strip.slice_budget = 10
		rel_set(src, nameof(init_job), strip)
	if(init_job.run_step(null, sync) == JOB_MORE)
		return JOB_MORE
	rel_clear(src, nameof(init_job))
	if(++unplaced_row > world.maxy)
		phase = MAP_LOAD_POST
	return JOB_MORE

/// The new level's turfs that no map cell placed and nothing has initialized yet (those inside `bounds` are the template's own).
/datum/map_load/proc/uninitialized_z_turfs(list/within /*: list(num) */) as /list /*returns: list(/turf)*/
	var/list/rest /*: list(/turf) */ = list()
	for(var/turf/T as anything in block(locate(1, 1, new_z), locate(world.maxx, world.maxy, new_z)))
		if(T.flags & ATOM_INITIALIZED)
			continue
		if(within && T.x >= within[MAP_MINX] && T.x <= within[MAP_MAXX] && T.y >= within[MAP_MINY] && T.y <= within[MAP_MAXY])
			continue
		rest += T
	return rest

/// SSatoms initializes the new atoms, one chunk per step, through the same frame InitializeAtoms() opens.
/datum/map_load/proc/do_init(datum/map_template/T, sync as num) as num
	var/datum/atom_init_job/I = init_job
	// Scan the remainder in strips. Preserve area -> turf -> movable order
	// without allocating a full z block or prepending each strip separately.
	if(mode == MAP_LOAD_NEW_Z && unplaced_row <= world.maxy)
		var/list/rest /*: list(/turf) */ = init_ctx["unplaced"]
		var/limit = TICK_USAGE + I.slice_budget
		while(unplaced_row <= world.maxy)
			var/y = unplaced_row++
			if(y >= bounds[MAP_MINY] && y <= bounds[MAP_MAXY] && bounds[MAP_MINX] <= 1 && bounds[MAP_MAXX] >= world.maxx)
				continue
			for(var/turf/tile as anything in block(locate(1, y, new_z), locate(world.maxx, y, new_z)))
				if(tile.flags & ATOM_INITIALIZED)
					continue
				if(y >= bounds[MAP_MINY] && y <= bounds[MAP_MAXY] && tile.x >= bounds[MAP_MINX] && tile.x <= bounds[MAP_MAXX])
					continue
				rest += tile
			if(!sync && unplaced_row <= world.maxy && TICK_USAGE >= limit)
				return JOB_MORE
		I.atoms.Insert(length(init_ctx["areas"]) + 1, rest)
		init_ctx.Remove("unplaced")
		if(!sync)
			return JOB_MORE
	if(I.run_step(null, sync) == JOB_MORE)
		return JOB_MORE
	phase = MAP_LOAD_POST
	return JOB_MORE

/// POST: atmos, power and shuttle init for what loaded, then the load's own bookkeeping.
/datum/map_load/proc/do_post(datum/map_template/T) as num
	if(init_ctx)
		T.init_bounds_end(init_ctx)
		init_ctx = null
	if(mode == MAP_LOAD_AT)
		log_game("[T.name] loaded at at [place_x],[place_y],[place_z]")
		T.loaded++
		result = TRUE
	else
		// Phase timing (real seconds) -- runtime z-loads are rare and were once
		// pathologically slow; keep the breakdown in the log.
		log_game("load_new_z timing: maxz++=[(timing_inc_z - started_at) / 10]s load_map=[(timing_loaded - timing_inc_z) / 10]s initTemplateBounds=[(REALTIMEOFDAY - timing_loaded) / 10]s")
		log_world("load_new_z timing: maxz++=[(timing_inc_z - started_at) / 10]s load_map=[(timing_loaded - timing_inc_z) / 10]s initTemplateBounds=[(REALTIMEOFDAY - timing_loaded) / 10]s")
		log_game("Z-level [T.name] loaded at at [place_x],[place_y],[new_z]")
		T.on_map_loaded(new_z)
		result = new_z
	release()
	return JOB_DONE
