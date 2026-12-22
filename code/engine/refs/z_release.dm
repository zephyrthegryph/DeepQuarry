// z-level release and the per-level generation turf handles carry.

/// z-level release: every REF view naming a turf on `z` is cleared, the level's generation moves on
/// and its turf handles stop resolving. Returns how many views were cleared. Every level pool that hands a
/// level out again calls this first (the expedition pool, the temporary deep-space pool in maps.dm).
/// Visits only what the level has: the turf index of its views (rel_drop_z()) and its cached turf handles
/// (handle_turf_release_level()), never the whole level. A z outside the world is refused (logged, counted).
/proc/relation_drop_z(z as num) as num
	if(!isnum(z) || z != round(z) || z < 1 || z > world.maxz)
		GLOB.z_release_refused++
		log_world("Z RELEASE: refused z[z]: not a z-level of this world (maxz [world.maxz]).")
		return 0
	var/started = TICK_USAGE
	relation_z_generation_bump(z)
	. = rel_drop_z(z)
	var/visited = handle_turf_release_level(z)
	var/ms = TICK_USAGE_TO_MS(started)
	GLOB.z_releases++
	GLOB.z_release_last_visited = visited
	GLOB.z_release_last_ms = ms
	GLOB.z_release_visited_total += visited
	GLOB.z_release_ms_total += ms
	var/list/metrics /*: list(text = num) */ = handle_metrics()
	log_world("Z RELEASE: z[z] now generation [relation_z_generation(z)]: [.] view(s) cleared, [visited] cached turf handle(s) dropped, [round(ms, 0.01)] ms. Turf keys [metrics["turf_texts_cached"]] cached (to x[metrics["turf_max_x"]] y[metrics["turf_max_y"]] z[metrics["turf_max_z"]], [metrics["turf_key_uncached"]] uncached lookups), [metrics["turf_pos_live"]] handle positions cached ([metrics["turf_pos_uncached"]] uncached); slots [metrics["slots_live"]] live, [metrics["slots_free"]] free, [metrics["slots_retired"]] retired; release [GLOB.z_releases] of the round.")

// Release counters, always on (handle_metrics()).
/// Levels released (relation_drop_z()).
GLOBAL_VAR_INIT(z_releases, 0) //: num
/// relation_drop_z() calls refused for a z outside the world.
GLOBAL_VAR_INIT(z_release_refused, 0) //: num
/// Cached turf handles the releases dropped (the entries a release visits besides its views' own index), in all and the last one.
GLOBAL_VAR_INIT(z_release_visited_total, 0) //: num
GLOBAL_VAR_INIT(z_release_last_visited, 0) //: num
/// The releases' time, ms, in all and the last one.
GLOBAL_VAR_INIT(z_release_ms_total, 0) //: num
GLOBAL_VAR_INIT(z_release_last_ms, 0) //: num

/// Per z-level: bumped each time the level is released (relation_drop_z()), carried in turf handles.
GLOBAL_LIST_EMPTY(z_generations) //: list(num)

/proc/relation_z_generation(z as num) as num
	var/list/gens /*: list(num) */ = GLOB.z_generations
	// A level never released reads 0, also where a bump of a higher level grew the list over it: a null entry compares unequal to the 0 a handle without a generation carries, and every turf handle of that level stopped resolving.
	return (z > 0 && z <= length(gens)) ? (gens[z] || 0) : 0

/proc/relation_z_generation_bump(z as num) as null
	if(z <= 0)
		return
	var/list/gens = GLOB.z_generations
	if(length(gens) < z)
		gens.len = z
	gens[z] = (gens[z] || 0) + 1

// ---- Backing slots: a level split into square slots of `span` tiles (the mapping system's backing allocator, code/world/systems/mapping_backing.dm).
// A slot is released and handed out again on its own, so a turf handle on a split level carries the slot's generation as well as the level's:
// relation_turf_generation(). Splitting releases the level first (its generation is then at least 1), so no plain (generation-less) turf handle
// names a turf of a split level and the packed position cache never holds one.

/// Per z-level: the slot span of a split level, null for an ordinary level.
GLOBAL_LIST_EMPTY(z_slot_spans) //: list(num|null)
/// Per split z-level: slot index -> generation, bumped by each slot release.
GLOBAL_LIST_EMPTY(z_slot_generations) //: list(alist(num = num)|null)
/// Slot releases (relation_drop_slot()) and the views they cleared, in all.
GLOBAL_VAR_INIT(z_slot_releases, 0) //: num
GLOBAL_VAR_INIT(z_slot_release_views, 0) //: num

/// A level generation and a slot generation in one number: the level's is the low part (a level is released far fewer than 4096 times a round).
#define Z_SLOT_GENERATION_SPAN 4096

/// Splits level `z` into slots of `span` tiles. Releases the level first (relation_drop_z()), so its turf handles all carry a generation.
/proc/relation_slot_split(z as num, span as num) as num
	if(!isnum(z) || z != round(z) || z < 1 || z > world.maxz || !isnum(span) || span < 3)
		log_world("Z SLOTS: refused to split z[z] into slots of [span].")
		return FALSE
	relation_drop_z(z)
	var/list/spans /*: list(num|null) */ = GLOB.z_slot_spans
	var/list/gens /*: list(alist(num = num)|null) */ = GLOB.z_slot_generations
	if(length(spans) < z)
		spans.len = z
	if(length(gens) < z)
		gens.len = z
	spans[z] = span
	gens[z] = alist()
	log_world("Z SLOTS: z[z] split into slots of [span] tiles at level generation [relation_z_generation(z)].")
	return TRUE

/// Joins split level `z` again (its slots are all released), then releases it as a whole level.
/proc/relation_slot_unsplit(z as num) as null
	var/list/spans /*: list(num|null) */ = GLOB.z_slot_spans
	if(z < 1 || z > length(spans) || !spans[z])
		return
	spans[z] = null
	var/list/gens /*: list(alist(num = num)|null) */ = GLOB.z_slot_generations
	if(z <= length(gens))
		gens[z] = null
	log_world("Z SLOTS: z[z] is an ordinary level again.")
	relation_drop_z(z)

/// The slot index of x, y on split level z (1 first, row by row), or 0 for an ordinary level or a position outside every whole slot.
/proc/relation_slot_index(x as num, y as num, z as num) as num
	var/list/spans /*: list(num|null) */ = GLOB.z_slot_spans
	if(z < 1 || z > length(spans))
		return 0
	var/span = spans[z]
	if(!span)
		return 0
	var/cols = round(world.maxx / span)
	var/col = round((x - 1) / span)
	var/row = round((y - 1) / span)
	if(col >= cols || row >= round(world.maxy / span))
		return 0
	return row * cols + col + 1

/// The generation of slot `slot` of split level z (0 before its first release).
/proc/relation_slot_generation(z as num, slot as num) as num
	var/list/gens /*: list(alist(num = num)|null) */ = GLOB.z_slot_generations
	if(z < 1 || z > length(gens))
		return 0
	var/alist/by_slot = gens[z]
	return by_slot ? (by_slot[slot] || 0) : 0

/// The generation a turf handle of T carries: its level's, and on a split level its slot's as well.
/proc/relation_turf_generation(turf/T) as num
	var/z = T.z
	. = relation_z_generation(z)
	var/list/spans /*: list(num|null) */ = GLOB.z_slot_spans
	if(z > length(spans) || !spans[z])
		return
	var/slot = relation_slot_index(T.x, T.y, z)
	if(slot)
		. += Z_SLOT_GENERATION_SPAN * relation_slot_generation(z, slot)

/// A backing slot's release: every relation view naming a turf of the slot is cleared and the slot's generation moves on, so a turf handle
/// taken before stops resolving instead of naming a turf of the next page on the slot. The same discipline as relation_drop_z() for one slot.
/// Returns how many views were cleared; a slot of a level that is not split is refused (logged).
/proc/relation_drop_slot(z as num, slot as num) as num
	var/list/spans /*: list(num|null) */ = GLOB.z_slot_spans
	if(z < 1 || z > length(spans) || !spans[z] || slot < 1)
		log_world("Z SLOTS: refused to release slot [slot] of z[z]: not a split level.")
		return 0
	var/span = spans[z]
	var/cols = round(world.maxx / span)
	var/x1 = ((slot - 1) % cols) * span + 1
	var/y1 = round((slot - 1) / cols) * span + 1
	. = rel_drop_turfs_in(z, x1, y1, x1 + span - 1, y1 + span - 1)
	var/alist/by_slot = GLOB.z_slot_generations[z]
	by_slot[slot] = (by_slot[slot] || 0) + 1
	GLOB.z_slot_releases++
	GLOB.z_slot_release_views += .
	log_world("Z SLOTS: z[z] slot [slot] ([x1],[y1] span [span]) now generation [by_slot[slot]]: [.] view(s) cleared; slot release [GLOB.z_slot_releases] of the round.")

#undef Z_SLOT_GENERATION_SPAN
