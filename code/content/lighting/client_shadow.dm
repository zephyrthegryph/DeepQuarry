// Client lighting, piece 2: each light's reach. The turfs a light's glow lights are the world opacity layer's sight from the light's turf (code/domains/verdigris/sight/),
// walked in Rust, which files the light for the corner layer from the same walk (lighting_corner_view(), lighting_smoothing.dm). The reach (glow_reach) is what the
// gameplay light level (client_light_level()), the flat lights and the corner layer's samples read; its key ("margin|dx,dy,...|blocked", glow_reach_key) names it, so an
// opacity change that leaves a light's reach as it was stops at the key. A reach is recomputed only when its light is redrawn (it moved or changed) or when opacity changes
// inside its reach (a door, a wall built), found through a per-chunk index of glowing lights. The index holds a light in every chunk its reach box (CLIENT_GLOW_RADIUS about
// its turf) overlaps, so "the lights that reach this box" is the lights of the chunks the box covers, with no growing by a range.


/// Cumulative reach rebuilds and opacity-triggered redraws (benchmarks, the door test).
GLOBAL_VAR_INIT(client_glow_reach_builds, 0)
GLOBAL_VAR_INIT(client_glow_reconsiders, 0)
/// "z,cx,cy" -> lights glowing whose reach box overlaps that chunk (client lighting only). A light is in each chunk its reach touches, up to nine.
GLOBAL_LIST_EMPTY(client_glow_chunks)
/// Opacity changes waiting for the next lighting step (client_glow_reconsider()): light key (glow_key) -> CLIENT_GLOW_DIRTY_FAR or CLIENT_GLOW_DIRTY_NEAR for the
/// glowing lights whose reach they touch.
GLOBAL_LIST_EMPTY(client_glow_dirty_lights)
/// Flushes run, and opacity changes folded into them (benchmarks, tests).
GLOBAL_VAR_INIT(client_glow_flushes, 0)
GLOBAL_VAR_INIT(client_glow_flush_changes, 0)

/datum/light_source
	/// The reach key it last computed ("margin|offsets|blocked"); null while it does not glow.
	var/glow_reach_key
	/// The reach range and glow margin (the sprite's half width past half a tile, in pixels) the reach was last built for (client_glow_reach_refresh()).
	var/glow_reach_range = 0 as num
	var/glow_margin = 0 as num
	/// "dx,dy" -> TRUE for every turf the light reaches.
	var/list/glow_reach
	/// The turf glow_reach is measured from.
	var/turf/glow_reach_origin
	/// The chunks this light is indexed under while it glows: list(z, cx0, cy0, cx1, cy1), the chunks its reach box overlaps. Null while it is not indexed.
	var/list/glow_chunk_box
	/// This light's key in the dirty list and its id in the corner layer, taken once while it is alive (a dying datum's handle cannot be looked up again).
	var/glow_key

SCHEMA(/datum/light_source, glow_key, schema_text())

/datum/light_source/proc/glow_key()
	if(!glow_key)
		glow_key = handle_text(handle_of(src))
	return glow_key

/// The index key of chunk (cx, cy) on level z.
/proc/client_glow_chunk_id(z, cx, cy)
	return "[z],[cx],[cy]"

/// The chunks box list(x0, y0, x1, y1) overlaps: list(cx0, cy0, cx1, cy1).
/proc/glow_chunk_range(list/box)
	return list(CLIENT_GLOW_CHUNK_OF(box[1]), CLIENT_GLOW_CHUNK_OF(box[2]), CLIENT_GLOW_CHUNK_OF(box[3]), CLIENT_GLOW_CHUNK_OF(box[4]))

/// The reach box of a light of radius `r` standing on `S`: list(x0, y0, x1, y1).
/proc/glow_reach_box(turf/S, r)
	return list(S.x - r, S.y - r, S.x + r, S.y + r)

/// Recomputes this light's reach after an opacity change; the flat lights and the corner layer follow only if it changed.
/datum/light_source/proc/client_glow_reach_refresh()
	if(!glow_reach_key || !source_turf)
		return
	var/list/was_reach = glow_reach // the list a new reach replaces
	if(client_glow_reach_apply(glow_reach_range, glow_margin))
		if(client_glow_trace_line())
			log_world("client glow: light at [source_turf.x],[source_turf.y],[source_turf.z] took a new reach after an opacity change")
		client_flat_lights_refresh(src, null, 0, was_reach) // a turf in the reach may have gone dark or lit

/// Recomputes this light's reach (client_glow_apply()). `margin` is the glow sprite's: its half width is half a tile plus it. TRUE when the reach changed.
/datum/light_source/proc/client_glow_reach_apply(range, margin)
	glow_reach_range = range
	glow_margin = margin
	// The reach first, as a key: an opacity change that leaves this light's reach as it was (most of them) stops here.
	var/list/seen = lighting_corner_view(src, source_turf, range, margin) // the key first, then the turfs seen (the Rust sight layer builds both from one walk, and files the light for the corner layer)
	var/key = length(seen) ? seen[1] : "[margin]||"
	if(length(seen))
		seen.Cut(1, 2)
	var/sx = source_turf.x
	var/sy = source_turf.y
	if(key == glow_reach_key && glow_reach_origin == source_turf)
		return
	// Lum watches (watched(T, WATCH_LUM)) on turfs this light lit or now lights hear about it.
	var/watching = SSwatched.client_lum_watching()
	var/list/watched_turfs = watching ? client_glow_watched_reach() : list()
	var/list/reach = list()
	for(var/turf/T as anything in seen)
		reach["[T.x - sx],[T.y - sy]"] = TRUE
		if(watching && SSwatched.client_lum_watched(T))
			watched_turfs |= T
	glow_reach = reach
	glow_reach_origin = source_turf // ALLOW(ownership): lighting engine turf cache, rewritten on every reach rebuild like source_turf; a turf relation index entry per rebuild would grow without bound
	for(var/turf/W as anything in watched_turfs)
		SSwatched.lum_changed(W)
	GLOB.client_glow_reach_builds++
	glow_reach_key = key
	client_glow_index(TRUE)
	return TRUE

/// The watched turfs (lum bands) in this light's last reach.
/datum/light_source/proc/client_glow_watched_reach()
	. = list()
	var/turf/O = glow_reach_origin
	if(!O || !glow_reach)
		return
	for(var/key in glow_reach)
		var/list/xy = splittext(key, ",")
		var/turf/T = locate(O.x + text2num(xy[1]), O.y + text2num(xy[2]), O.z)
		if(T && SSwatched.client_lum_watched(T))
			. += T

/// Keeps this light in (or out of) the chunk index: under every chunk its reach box overlaps. Cheap when its chunks are as they were.
/datum/light_source/proc/client_glow_index(on)
	var/list/box
	if(on && source_turf)
		var/list/reach_box = glow_reach_box(source_turf, CLIENT_GLOW_RADIUS(src))
		var/list/range = glow_chunk_range(list(max(reach_box[1], 1), max(reach_box[2], 1), min(reach_box[3], world.maxx), min(reach_box[4], world.maxy)))
		box = list(source_turf.z, range[1], range[2], range[3], range[4])
	var/list/was = glow_chunk_box
	if(!box && !was)
		return
	if(box && was && box[1] == was[1] && box[2] == was[2] && box[3] == was[3] && box[4] == was[4] && box[5] == was[5])
		return
	if(was)
		for(var/gx in was[2] to was[4])
			for(var/gy in was[3] to was[5])
				var/key = client_glow_chunk_id(was[1], gx, gy)
				var/list/old = GLOB.client_glow_chunks[key]
				if(!old)
					continue
				old -= src
				if(!length(old))
					GLOB.client_glow_chunks -= key
	glow_chunk_box = box
	if(box)
		for(var/gx in box[2] to box[4])
			for(var/gy in box[3] to box[5])
				var/key = client_glow_chunk_id(box[1], gx, gy)
				var/list/members = GLOB.client_glow_chunks[key]
				if(!members)
					members = GLOB.client_glow_chunks[key] = list()
				members += src

/// The reach goes with the glow.
/datum/light_source/proc/client_glow_reach_clear()
	client_glow_index(FALSE)
	lighting_corner_drop(src)
	for(var/turf/W as anything in client_glow_watched_reach())
		SSwatched.lum_changed(W)
	glow_reach_key = null
	glow_reach = null
	glow_reach_origin = null // ALLOW(ownership): lighting engine turf cache cleared with the reach, like source_turf

/// The value of a light's entry in client_glow_dirty_lights: far from every viewer, or in a chunk one holds.
#define CLIENT_GLOW_DIRTY_FAR 1
#define CLIENT_GLOW_DIRTY_NEAR 2

/// Opacity changed on `T` (reconsider_lights()): every glowing light whose reach covers it is marked, and recomputes its reach once at the next lighting step however many
/// turfs changed (client_glow_reconsider_flush()): an explosion that opens fifty walls redraws each light once.
/proc/client_glow_reconsider(turf/T)
	var/list/at = list(T.x, T.y, T.x, T.y)
	for(var/datum/light_source/L as anything in GLOB.client_glow_chunks[client_glow_chunk_id(T.z, CLIENT_GLOW_CHUNK_OF(T.x), CLIENT_GLOW_CHUNK_OF(T.y))])
		if(QDELETED(L))
			continue
		var/h = L.glow_key || L.glow_key()
		var/turf/S = L.source_turf
		if(!S || CLIENT_GLOW_CLEAR_OF(S.x, S.y, CLIENT_GLOW_RADIUS(L), at))
			continue
		var/near = gaze_covers(S) ? CLIENT_GLOW_DIRTY_NEAR : CLIENT_GLOW_DIRTY_FAR // a light in a chunk some viewer holds redraws before the others, as the near source queue does
		if(GLOB.client_glow_dirty_lights[h] >= near)
			continue
		GLOB.client_glow_dirty_lights[h] = near
	GLOB.client_glow_flush_changes++

/// What the last glow flush did (light_step()'s slow line says it): lights redrawn.
GLOBAL_VAR_INIT(client_glow_last_flush_redrawn, 0)

/// The lighting step's turn for the opacity changes since the last one (light_step()): each marked light recomputes its reach once. At most until the tick is out of time
/// (unless `all`): the rest waits for the next step.
/proc/client_glow_reconsider_flush(all = FALSE)
	if(!length(GLOB.client_glow_dirty_lights))
		return
	GLOB.client_glow_flushes++
	var/started = TICK_USAGE_REAL
	var/redrawn = 0
	var/list/todo = list()
	for(var/h in GLOB.client_glow_dirty_lights) // the lights a viewer holds the chunk of first
		if(GLOB.client_glow_dirty_lights[h] >= CLIENT_GLOW_DIRTY_NEAR)
			todo[h] = CLIENT_GLOW_DIRTY_NEAR
	var/near_count = length(todo)
	for(var/h in GLOB.client_glow_dirty_lights)
		if(!todo[h])
			todo[h] = CLIENT_GLOW_DIRTY_FAR
	GLOB.client_glow_dirty_lights = list()
	var/done = 0
	var/list/queued = todo.Copy()
	for(var/h in todo)
		done++
		// A near light (a door beside a viewer) is redrawn whatever the tick has left, up to CLIENT_GLOW_NEAR_REDRAW_MAX lights and CLIENT_GLOW_NEAR_REDRAW_MS of them:
		// the light round a player never waits behind the budget, but sixteen redraws at a few ms each were a whole tick (light_step at 50 ms with every queue empty).
		if(!all && KERNEL_OVER_BUDGET && !(done <= near_count && done <= CLIENT_GLOW_NEAR_REDRAW_MAX && TICK_DELTA_TO_MS(TICK_USAGE_REAL - started) < CLIENT_GLOW_NEAR_REDRAW_MS))
			for(var/i in done to length(queued))
				var/key = queued[i]
				GLOB.client_glow_dirty_lights[key] = queued[key] // the rest waits for the next step
			break
		var/datum/light_source/L = handle_get(h)
		if(!istype(L) || QDELETED(L))
			continue
		GLOB.client_glow_reconsiders++
		redrawn++
		L.client_glow_reach_refresh() // only the reach: the light's place, size and tint did not change
	GLOB.client_glow_last_flush_redrawn = redrawn
	if(client_glow_trace_line())
		log_world("client glow flush: [redrawn] light(s) redrawn, [length(GLOB.client_glow_dirty_lights)] left for the next step, [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started), 0.01)] ms")
