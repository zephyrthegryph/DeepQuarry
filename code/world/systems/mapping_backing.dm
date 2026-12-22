// The backing allocator (doc/rewrite/proposals/continuous_space.md, "Relationships" item 5): the one place that hands out finite backing
// storage below a level. A backing level is leased from the map's existing empty level pool (using_map.get_empty_zlevel()), split into square
// slots (relation_slot_split()) and dedicated to one reservation purpose; a slot is one lease, with an incarnation (its slot generation), a
// holder handle and release checks. Nothing here grows the world outside that pool: a purpose has a level budget, and a lease past it is
// refused (logged) rather than taking another level. SSexpedition keeps its own pool and budget; this allocator never takes its levels.
//
//   SSmapping.lease_backing_slot(purpose, span, budget, holder)   a free slot of `span` tiles, or null (refused, logged)
//   SSmapping.release_backing_slot(lease, force)                  the slot back to its level, after the release checks
//   SSmapping.release_backing_levels(purpose)                     every level of a purpose back to the map's pool (its slots all free)
//   SSmapping.backing_lease_count(purpose)                        slots leased now
//   SSmapping.prebuild_backing_level(purpose, span, budget, low)  a level built ahead (a job) when the purpose's free slots fall below `low`
//
// Async leases (a `waiter`): a lease that needs a new level and finds none in the map's empty pool does not grow the world in the caller's
// step. A blank vacuum level is built as a map load job instead (/datum/backing_build: the world grows in slices under the runtime, the turfs
// initialise a row strip a step, the air registers in rows; map_load.dm), the lease is refused for now (null, counted in
// GLOB.backing_build_waits) and the waiter's proc is called once the level is split (after_unique()). A build counts toward the purpose's
// budget. Without a waiter (boot, tests that run synchronously) the level is taken at once as before.

/// One backing level: a level of the map's empty pool, split into slots for one purpose.
/datum/backing_level
	var/z = 0 as num
	var/span = 0 as num
	var/purpose = "" as text
	var/cols = 0 as num
	var/rows = 0 as num
	/// Per slot (1 first, row by row): the handle of the slot's holder, 0 while free.
	var/list/holders //: list(num)
	/// Per slot: the purpose detail its holder leased it under ("" while free).
	var/list/details //: list(text)

/datum/backing_level/New(level as num, slot_span as num, for_purpose as text)
	..()
	z = level
	span = slot_span
	purpose = for_purpose
	cols = round(world.maxx / slot_span)
	rows = round(world.maxy / slot_span)
	holders = list()
	holders.len = cols * rows
	details = list()
	details.len = cols * rows
	for(var/i in 1 to cols * rows)
		holders[i] = 0
		details[i] = ""

/// The first free slot, or 0. `prefer` (a slot index) is taken when it is free.
/datum/backing_level/proc/free_slot(prefer = 0 as num) as num
	if(prefer >= 1 && prefer <= length(holders) && !holders[prefer])
		return prefer
	for(var/i in 1 to length(holders))
		if(!holders[i])
			return i
	return 0

/datum/backing_level/proc/used_slots() as num
	. = 0
	for(var/h in holders)
		if(h)
			.++

/// The bottom left turf's x of slot `slot` (its ring; the slot's interior starts one tile in).
/datum/backing_level/proc/slot_x(slot as num) as num
	return ((slot - 1) % cols) * span + 1

/datum/backing_level/proc/slot_y(slot as num) as num
	return round((slot - 1) / cols) * span + 1

/// One leased slot: what lease_backing_slot() returns and release_backing_slot() takes back. A value the holder keeps; the level's table is
/// the authority (a lease whose incarnation no longer matches is stale and releases nothing).
/datum/backing_lease
	var/z = 0 as num
	var/slot = 0 as num
	var/span = 0 as num
	/// The slot's generation when it was leased: a turf handle taken on it resolves only while the slot keeps this incarnation.
	var/incarnation = 0 as num
	var/purpose = "" as text
	var/detail = "" as text
	/// The slot's bottom left turf (its ring corner).
	var/x = 0 as num
	var/y = 0 as num

/// Leases a free slot of `span` tiles for `purpose` (a BACKING_PURPOSE_* text plus the holder's own detail), held by `holder` (kept as a
/// handle). Takes a free slot of a level the purpose already has first (`prefer`: a slot index wanted on level `prefer_z`, or on any level
/// when `prefer_z` is 0), then a new level from the map's empty level pool while the purpose has fewer than `budget` levels (a level being
/// built counts). `avoid_z`: a level taken only when nothing else has room and the budget is spent (an exterior page over its partner page's
/// level). With a `waiter` (the route whose page asks) the lease is async: a new level the pool cannot give is built as a job, and the route's
/// retry_refused() is called once it is ready (backing_build_wait()): the pages it was refused ask again. Returns the lease, or null when the budget is spent or a level is being built
/// (backing_builds_count() tells which).
/datum/system/mapping/proc/lease_backing_slot(purpose as text, span as num, budget as num, datum/holder, detail = "" as text, prefer_z = 0 as num, prefer = 0 as num, avoid_z = 0 as num, datum/exterior_route/waiter = null) as /datum/backing_lease
	var/datum/backing_level/chosen
	var/datum/backing_level/avoided
	var/slot = 0
	for(var/datum/backing_level/level as anything in backing_levels)
		if(level.purpose != purpose || level.span != span)
			continue
		if(level.z == avoid_z)
			avoided = level
			continue
		var/wanted = (level.z == prefer_z || !prefer_z) ? prefer : 0
		var/free = level.free_slot(wanted)
		if(free)
			chosen = level
			slot = free
			if(level.z == prefer_z || (wanted && free == wanted))
				break
	if(!chosen)
		var/have = backing_level_count(purpose)
		var/datum/backing_build/building = backing_build_of(purpose, span)
		var/builds = backing_builds_count(purpose)
		if(waiter && building)
			// A level of this purpose is being built: the lease waits for it (not for the budget).
			backing_build_wait(building, waiter, detail)
			return null
		if(have + builds >= budget && avoided?.free_slot())
			// Only the avoided level has room: take it (the holder's preference is lost, logged).
			chosen = avoided
			slot = avoided.free_slot()
			log_mapping("backing: [purpose] ([detail]) wanted a level other than z[avoid_z], but its budget of [budget] level(s) is spent: slot [slot] of z[avoid_z]")
		else if(have + builds >= budget)
			GLOB.backing_lease_refusals++
			log_mapping("backing: refused a slot for [purpose] ([detail]): its [have] level(s) are full[builds ? " and [builds] is being built" : ""], its budget is [budget]")
			return null
		else
			if(waiter && !length(using_map.empty_levels))
				var/datum/backing_build/started = backing_build_start(purpose, span, detail)
				if(started)
					backing_build_wait(started, waiter, detail)
					return null
				// It cannot be built as a job here (logged): the level is taken at once.
			var/maxz_before = world.maxz
			var/z = using_map.get_empty_zlevel()
			chosen = backing_level_add(z, span, purpose, "the empty level pool (world.maxz [maxz_before] -> [world.maxz])", detail)
			if(!chosen)
				return null
			slot = chosen.free_slot(prefer_z ? 0 : prefer)
	chosen.holders[slot] = handle_of(holder)
	chosen.details[slot] = detail
	var/datum/backing_lease/lease = new
	lease.z = chosen.z
	lease.slot = slot
	lease.span = span
	lease.incarnation = relation_slot_generation(chosen.z, slot)
	lease.purpose = purpose
	lease.detail = detail
	lease.x = chosen.slot_x(slot)
	lease.y = chosen.slot_y(slot)
	GLOB.backing_leases++
	log_mapping("backing: lease z[lease.z] slot [slot] ([lease.x],[lease.y]) incarnation [lease.incarnation] to [purpose] ([detail]); [backing_lease_count(purpose)] leased")
	return lease

/// The protected mobs (mob_is_protected()) anywhere in a lease's slot, ring included, and inside what stands there (a locker, a bag, a mech).
/datum/system/mapping/proc/backing_protected_in(datum/backing_lease/lease) as /list /*returns: list(/mob)*/
	. = list()
	var/list/open /*: list(/atom) */ = list()
	for(var/turf/T as anything in block(lease.x, lease.y, lease.z, lease.x + lease.span - 1, lease.y + lease.span - 1, lease.z))
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			open += AM
	while(length(open))
		var/atom/movable/AM = open[length(open)]
		open.len--
		if(ismob(AM) && mob_is_protected(AM))
			. += AM
		FOR_CONTENTS(var/atom/movable/inner as anything, AM)
			open += inner

/// Releases a lease's slot after its release checks: a slot with a protected mob in it is never released (refused, logged), with or without
/// `force`. Without `force` a slot that still holds anything but vacuum is refused too (its holder decides what is kept); with `force` its
/// unprotected movables are deleted and its turfs made vacuum. Then the slot's relation views are cleared and its generation moves on
/// (relation_drop_slot()), so no handle names the next lessee's turfs. Returns TRUE when released.
/datum/system/mapping/proc/release_backing_slot(datum/backing_lease/lease, force = FALSE as num) as num
	var/datum/backing_level/level = backing_level_of(lease?.z)
	if(!level || !lease.slot || lease.slot > length(level.holders) || !level.holders[lease.slot])
		log_mapping("backing: release of z[lease?.z] slot [lease?.slot] ignored: not leased")
		return FALSE
	if(relation_slot_generation(lease.z, lease.slot) != lease.incarnation)
		log_mapping("backing: release of z[lease.z] slot [lease.slot] ignored: stale incarnation [lease.incarnation]")
		return FALSE
	var/list/protected /*: list(/mob) */ = backing_protected_in(lease)
	if(length(protected))
		GLOB.backing_release_refusals++
		log_mapping("backing: refused to release z[lease.z] slot [lease.slot] ([lease.purpose] [lease.detail]): [length(protected)] protected mob(s) on it, first [log_info_line(protected[1])]")
		return FALSE
	var/scrubbed = 0
	for(var/turf/T as anything in block(lease.x, lease.y, lease.z, lease.x + lease.span - 1, lease.y + lease.span - 1, lease.z))
		var/held = FALSE
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			if(!atom_rules_of(AM).simulated)
				continue
			held = TRUE
			if(force)
				scrubbed++
				destroyed(AM, cause = "its backing slot was released")
		if(!istype(T, /turf/space))
			held = TRUE
			if(force)
				T.ChangeTurf(/turf/space)
		var/area/space_area = GLOB.areas_by_type[/area/space]
		if(!istype(T.loc, /area/space))
			held = TRUE
			if(force && space_area)
				ChangeArea(T, space_area)
		if(held && !force)
			GLOB.backing_release_refusals++
			log_mapping("backing: refused to release z[lease.z] slot [lease.slot] ([lease.purpose] [lease.detail]): [log_info_line(T)] is not bare vacuum")
			return FALSE
	var/views = relation_drop_slot(lease.z, lease.slot)
	level.holders[lease.slot] = 0
	level.details[lease.slot] = ""
	GLOB.backing_releases++
	log_mapping("backing: released z[lease.z] slot [lease.slot] ([lease.purpose] [lease.detail])[force ? ", forced: [scrubbed] movable(s) deleted" : ""], [views] view(s) cleared; [backing_lease_count(lease.purpose)] leased")
	return TRUE

/// Every level of `purpose` back to the map's empty level pool. A level with a slot still leased is kept (logged). Returns how many went back.
/datum/system/mapping/proc/release_backing_levels(purpose as text) as num
	. = 0
	for(var/datum/backing_level/level as anything in backing_levels?.Copy())
		if(level.purpose != purpose)
			continue
		if(level.used_slots())
			log_mapping("backing: kept z[level.z] of [purpose]: [level.used_slots()] slot(s) still leased")
			continue
		rel_remove(src, nameof(backing_levels), level)
		relation_slot_unsplit(level.z)
		using_map.cache_empty_zlevel(level.z)
		.++
		log_mapping("backing: returned z[level.z] of [purpose] to the empty level pool")
	// A level still being built for it goes to the empty pool once it is done (backing_level_built()).
	for(var/datum/backing_build/B as anything in backing_builds)
		if(B.purpose == purpose && !B.released)
			B.released = TRUE
			log_mapping("backing: the level being built for [purpose] ([B.detail]) goes to the empty level pool once it is done: its purpose released its levels")

/// The backing level on `z`, or null.
/datum/system/mapping/proc/backing_level_of(z as num) as /datum/backing_level
	for(var/datum/backing_level/level as anything in backing_levels)
		if(level.z == z)
			return level
	return null

/// Slots leased now for `purpose` (all purposes when null).
/datum/system/mapping/proc/backing_lease_count(purpose = null as text|null) as num
	. = 0
	for(var/datum/backing_level/level as anything in backing_levels)
		if(!purpose || level.purpose == purpose)
			. += level.used_slots()

/// Levels the allocator holds now for `purpose` (all purposes when null).
/datum/system/mapping/proc/backing_level_count(purpose = null as text|null) as num
	. = 0
	for(var/datum/backing_level/level as anything in backing_levels)
		if(!purpose || level.purpose == purpose)
			.++

/// Level `z` (from the map's empty pool, or just built) split into slots of `span` and dedicated to `purpose`; `from` says where it came from
/// (logged). Returns the backing level, or null (refused, counted) when there is no level or it cannot be split.
/datum/system/mapping/proc/backing_level_add(z as num, span as num, purpose as text, from as text, detail = "" as text) as /datum/backing_level
	var/started = TICK_USAGE
	if(!z || !relation_slot_split(z, span))
		GLOB.backing_lease_refusals++
		log_mapping("backing: refused a slot for [purpose] ([detail]): no empty level to split (got z[z])")
		return null
	var/datum/backing_level/level = new /datum/backing_level(z, span, purpose)
	rel_add(src, nameof(backing_levels), level)
	GLOB.backing_levels_leased++
	log_mapping("backing: leased z[z] from [from] for [purpose], [level.cols]x[level.rows] slots of [span]; split in [round(TICK_USAGE_TO_MS(started), 0.01)] ms")
	return level

// ---- Levels built as a job ----

/// The blank level a backing build loads: no map file (the world's default turf and area are vacuum, so the map load's blank vacuum path places
/// nothing), sized by the world. Not a template anyone names: it registers no template identity and walks no turf when it is done.
/datum/map_template/backing_level
	name = "Backing level"
	blank_vacuum = TRUE
	/// The load's step count and its longest step (ms, and the phase it ran in), copied as the load finishes (load_finished()).
	var/load_steps = 0 as num
	var/load_worst_ms = 0 as num
	var/load_worst_phase = 0 as num
	/// BYOND's one native step that grew the world by the level (map_load.native_grow_ms; 0 when RustyDream grew it in slices).
	var/load_native_ms = 0 as num
	/// The load's steps of EXTERIOR_STALL_STEP_MS or more (map_load.stall_steps).
	var/load_stall_steps = 0 as num

/datum/map_template/backing_level/on_map_preload(z as num)
	log_mapping("backing: z[z] grows as a backing level")

/datum/map_template/backing_level/on_map_loaded(z as num)
	return // bare vacuum: no simulated turf to refresh

/datum/map_template/backing_level/load_finished(datum/map_load/M)
	load_steps = M.steps
	load_worst_ms = M.worst_step_ms
	load_worst_phase = M.worst_step_phase
	load_native_ms = M.native_grow_ms
	load_stall_steps = M.stall_steps

/// A backing level being built (lease_backing_slot() with a waiter, prebuild_backing_level()): the map load job, and who waits for it.
/datum/backing_build
	var/purpose = "" as text
	var/span = 0 as num
	var/detail = "" as text
	/// When it started (REALTIMEOFDAY, for the log) and how many leases waited for it.
	var/started_at = 0 as num
	var/waits = 0 as num
	/// Its purpose released its levels while it was built (a route stopped): the level goes to the map's empty pool, nobody is told.
	var/released = FALSE as num
	/// Who waits: the handles of routes whose retry_refused() is called once (after_unique()) when the level is ready or the build failed.
	var/list/waiters //: list(num)
	var/datum/map_template/backing_level/template

CAPABILITIES(/datum/backing_build)
	owns_one(nameof(template), /datum/map_template/backing_level)

/datum/system/mapping
	/// Levels being built for the allocator (mapping_backing.dm).
	var/list/backing_builds //: list(/datum/backing_build)

CAPABILITIES_PART(/datum/system/mapping, mapping_backing_builds)
	owns_many(nameof(backing_builds), /datum/backing_build)

/// The build of a level of `purpose` and `span` running now, or null.
/datum/system/mapping/proc/backing_build_of(purpose as text, span as num) as /datum/backing_build
	for(var/datum/backing_build/B as anything in backing_builds)
		if(B.purpose == purpose && B.span == span)
			return B
	return null

/// Levels being built for `purpose` (all purposes when null).
/datum/system/mapping/proc/backing_builds_count(purpose = null as text|null) as num
	. = 0
	for(var/datum/backing_build/B as anything in backing_builds)
		if(!purpose || B.purpose == purpose)
			.++

/// Starts building a level of `span` for `purpose` as a map load job. Returns the build, or null (logged) when a level cannot be built so here
/// (the world's default turf or area is not vacuum: a blank level would need a map file).
/datum/system/mapping/proc/backing_build_start(purpose as text, span as num, detail = "" as text) as /datum/backing_build
	if(world.turf != /turf/space || world.area != /area/space)
		log_mapping("backing: a level for [purpose] ([detail]) cannot be built as a job: the world's default turf [world.turf] and area [world.area] are not vacuum")
		return null
	var/datum/backing_build/B = new
	B.purpose = purpose
	B.span = span
	B.detail = detail
	B.started_at = REALTIMEOFDAY
	rel_add(src, nameof(backing_builds), B)
	var/datum/map_template/backing_level/T = new
	rel_set(B, nameof(B.template), T)
	GLOB.backing_builds_started++
	log_mapping("backing: building a level for [purpose] ([detail]) as a job; world.maxz [world.maxz]; [backing_level_count(purpose)] level(s) held, [backing_lease_count(purpose)] slot(s) leased")
	T.load_new_z_async(FALSE, PROC_REF(backing_level_built), src, list(B))
	return B

/// Route `waiter` waits for build B: its retry_refused() is called once the level is ready or the build failed.
/datum/system/mapping/proc/backing_build_wait(datum/backing_build/B, datum/exterior_route/waiter, detail = "" as text) as null
	B.waits++
	GLOB.backing_build_waits++
	var/h = handle_of(waiter)
	if(h in B.waiters)
		return
	LAZYADD(B.waiters, h)
	log_mapping("backing: [detail] waits for the level being built for [B.purpose] ([round((REALTIMEOFDAY - B.started_at) / 10, 0.01)] s in)")

/// The map load of build B is over: `new_z` is the level (0 or FALSE when it failed). The level is split and joins the allocator, and every
/// waiter is called.
/datum/system/mapping/proc/backing_level_built(datum/backing_build/B, new_z as num) as null
	if(!istype(B) || QDELETED(B))
		log_mapping("backing: a level build ended (z[new_z]) after its record was gone; the level goes to the empty pool")
		if(new_z)
			using_map.cache_empty_zlevel(new_z)
		return
	var/seconds = round((REALTIMEOFDAY - B.started_at) / 10, 0.01)
	var/datum/map_template/backing_level/T = B.template
	if(B.released)
		log_mapping("backing: the level built for [B.purpose] ([B.detail]) is done (z[new_z], [seconds] s) after its purpose released its levels: it goes to the empty level pool")
		if(new_z)
			using_map.cache_empty_zlevel(new_z)
		GLOB.backing_builds_done++
		rel_remove(src, nameof(backing_builds), B)
		return
	var/split_started = TICK_USAGE
	var/datum/backing_level/level = new_z ? backing_level_add(new_z, B.span, B.purpose, "a level built as a job ([T?.load_steps] step(s), the longest [round(T?.load_worst_ms, 0.01)] ms in phase [T?.load_worst_phase][T?.load_native_ms ? ", BYOND's native growth step [round(T.load_native_ms, 0.01)] ms" : ""], [seconds] s)", B.detail) : null
	var/split_ms = TICK_USAGE_TO_MS(split_started)
	GLOB.backing_build_step_max_ms = max(GLOB.backing_build_step_max_ms, T?.load_worst_ms, split_ms)
	GLOB.backing_build_steps += T?.load_steps
	GLOB.backing_build_stall_steps += T?.load_stall_steps
	if(T?.load_stall_steps)
		log_mapping("backing: the build of z[new_z] had [T.load_stall_steps] of [T.load_steps] step(s) of [EXTERIOR_STALL_STEP_MS] ms or more (the longest [round(T.load_worst_ms, 0.01)] ms in phase [T.load_worst_phase]); [GLOB.backing_build_stall_steps] of [GLOB.backing_build_steps] build step(s) this round")
	if(T?.load_native_ms)
		GLOB.backing_build_native_ms = max(GLOB.backing_build_native_ms, T.load_native_ms)
		GLOB.backing_build_native_total_ms += T.load_native_ms
	if(level)
		GLOB.backing_builds_done++
	else
		GLOB.backing_build_failures++
		log_mapping("backing: the level built for [B.purpose] ([B.detail]) failed (load result [new_z]) after [seconds] s; [length(B.waiters)] waiter(s) are told")
	for(var/h in B.waiters)
		var/datum/exterior_route/waiter = handle_get(h)
		if(istype(waiter) && !QDELETED(waiter))
			after_unique(waiter, 0, TYPE_PROC_REF(/datum/exterior_route, retry_refused))
	rel_remove(src, nameof(backing_builds), B)

/// Builds the next level of `purpose` ahead of need: when its levels of `span` have fewer than `low_water` free slots, nothing is being built and
/// the budget allows one more, a level is taken from the map's empty pool at once or built as a job. Returns TRUE when it began one.
/datum/system/mapping/proc/prebuild_backing_level(purpose as text, span as num, budget as num, low_water as num, detail = "" as text) as num
	if(backing_builds_count(purpose))
		return FALSE
	var/have = 0
	var/free = 0
	for(var/datum/backing_level/level as anything in backing_levels)
		if(level.purpose != purpose)
			continue
		have++
		if(level.span == span)
			free += length(level.holders) - level.used_slots()
	if(free >= low_water || have >= budget)
		return FALSE
	GLOB.backing_prebuilds++
	if(length(using_map.empty_levels))
		return !!backing_level_add(using_map.get_empty_zlevel(), span, purpose, "the empty level pool, ahead of need ([free] free slot(s), low water [low_water])", detail)
	log_mapping("backing: [purpose] has [free] free slot(s) (low water [low_water]): the next level is built ahead of need")
	return !!backing_build_start(purpose, span, detail)

// Counters, always on (logged with each lease and release).
/// Slots leased and released, levels taken from the pool, and refusals (budget spent, protected or occupied slot).
GLOBAL_VAR_INIT(backing_leases, 0) //: num
GLOBAL_VAR_INIT(backing_releases, 0) //: num
GLOBAL_VAR_INIT(backing_levels_leased, 0) //: num
GLOBAL_VAR_INIT(backing_lease_refusals, 0) //: num
GLOBAL_VAR_INIT(backing_release_refusals, 0) //: num
/// Levels built as a job: started, done, failed, leases that waited for one, builds begun ahead of need, and the longest step one cost (ms:
/// the map load's longest step, or the split).
GLOBAL_VAR_INIT(backing_builds_started, 0) //: num
GLOBAL_VAR_INIT(backing_builds_done, 0) //: num
GLOBAL_VAR_INIT(backing_build_failures, 0) //: num
GLOBAL_VAR_INIT(backing_build_waits, 0) //: num
GLOBAL_VAR_INIT(backing_prebuilds, 0) //: num
GLOBAL_VAR_INIT(backing_build_step_max_ms, 0) //: num
/// Every built level's job steps, and those of EXTERIOR_STALL_STEP_MS or more (map_load.stall_steps): the share of stalls in builds.
GLOBAL_VAR_INIT(backing_build_steps, 0) //: num
GLOBAL_VAR_INIT(backing_build_stall_steps, 0) //: num
/// BYOND only: the longest and the summed ms of world.increment_max_z() inside a build's job (one native call that allocates the whole level;
/// it cannot be split, so it is counted apart from the sliced steps above). Under RustyDream a level grows in slices (grow_level) and these stay 0.
GLOBAL_VAR_INIT(backing_build_native_ms, 0) //: num
GLOBAL_VAR_INIT(backing_build_native_total_ms, 0) //: num
