// Client lighting, piece 2: each light's reach. The turfs a light's glow lights are the world opacity layer's sight from the light's turf (code/domains/verdigris/sight/),
// walked in Rust, which files the light for the corner layer from the same walk (lighting_corner_view(), lighting_smoothing.dm). The reach (glow_reach) is what the
// gameplay light level (client_light_level()), the flat lights and the corner layer's samples read; its key ("margin|dx,dy,...|blocked", glow_reach_key) names it, so an
// opacity change that leaves a light's reach as it was stops at the key. A reach is recomputed only when its light is redrawn (it moved or changed) or when opacity changes
// inside its reach (a door, a wall built), found through a per-chunk index of glowing lights. The index holds a light in every chunk its reach box (CLIENT_GLOW_RADIUS about
// its turf) overlaps, so "the lights that reach this box" is the lights of the chunks the box covers, with no growing by a range.
//
// Across a page seam (continuous_space.md step 4) the Rust walk reads its square through the seam (verdigris propagate::window): the turfs seen past it are the real
// cells, on whatever level the page's slot is, and the key has a fourth section, each turf's offset in the light's window. Such a reach (glow_seam) is keyed by turf
// (turf -> list(dx, dy), the offset its falloff is measured by) instead of by "dx,dy", the light is indexed in the chunks of every level it reaches, and every reader
// takes the offset from it (client_flat_light_rgb(), client_light_level()), so a displaced backing cell is never lit by an offset that names a cell past the seam.
// The route refreshes the reaches beside a seam when a page arrives or leaves (exterior_route.pages_changed()). With no seam near a light nothing changes.


/// Cumulative reach rebuilds and opacity-triggered redraws (benchmarks, the door test).
GLOBAL_VAR_INIT(client_glow_reach_builds, 0) //: num|null
GLOBAL_VAR_INIT(client_glow_reconsiders, 0) //: num|null
/// "z,cx,cy" -> lights glowing whose reach box overlaps that chunk (client lighting only). A light is in each chunk its reach touches, up to nine.
GLOBAL_LIST_EMPTY(client_glow_chunks) //: list(text = list(/datum/light_source))
/// Opacity changes waiting for the next lighting step (client_glow_reconsider()): light key (glow_key) -> CLIENT_GLOW_DIRTY_FAR or CLIENT_GLOW_DIRTY_NEAR for the
/// glowing lights whose reach they touch.
GLOBAL_LIST_EMPTY(client_glow_dirty_lights) //: list(text = num)
/// Flushes run, and opacity changes folded into them (benchmarks, tests).
GLOBAL_VAR_INIT(client_glow_flushes, 0) //: num|null
GLOBAL_VAR_INIT(client_glow_flush_changes, 0) //: num|null

/datum/light_source
	/// The reach key it last computed ("margin|offsets|blocked"); null while it does not glow.
	var/glow_reach_key //: text|null
	/// The reach range and glow margin (the sprite's half width past half a tile, in pixels) the reach was last built for (client_glow_reach_refresh()).
	var/glow_reach_range = 0 as num
	var/glow_margin = 0 as num
	/// "dx,dy" -> TRUE for every turf the light reaches; across a seam (glow_seam) turf -> list(dx, dy), its offset in the light's window.
	var/list/glow_reach //: list(text|/turf = num|list(num))
	/// The reach crosses a seam: glow_reach is keyed by the real turfs (client_glow_reach_apply()).
	var/glow_seam = FALSE as num
	/// The turf glow_reach is measured from.
	var/turf/glow_reach_origin
	/// The chunks this light is indexed under while it glows: list(z, cx0, cy0, cx1, cy1), the chunks its reach box overlaps, and across a seam five more for each
	/// other level its reach holds turfs on (the chunks of their bounds). Null while it is not indexed.
	var/list/glow_chunk_box //: list(num)
	/// This light's key in the dirty list and its id in the corner layer, taken once while it is alive (a dying datum's handle cannot be looked up again).
	var/glow_key //: text


/datum/light_source/proc/glow_key() as text
	if(!glow_key)
		glow_key = handle_text(handle_of(src))
	return glow_key

/// The index key of chunk (cx, cy) on level z.
/proc/client_glow_chunk_id(z as num, cx as num, cy as num) as text
	return "[z],[cx],[cy]"

/// The chunks box list(x0, y0, x1, y1) overlaps: list(cx0, cy0, cx1, cy1).
/proc/glow_chunk_range(list/box /*: list(num) */) as /list /*returns: list(num)*/
	return list(CLIENT_GLOW_CHUNK_OF(box[1]), CLIENT_GLOW_CHUNK_OF(box[2]), CLIENT_GLOW_CHUNK_OF(box[3]), CLIENT_GLOW_CHUNK_OF(box[4]))

/// The reach box of a light of radius `r` standing on `S`: list(x0, y0, x1, y1).
/proc/glow_reach_box(turf/S, r as num) as /list /*returns: list(num)*/
	return list(S.x - r, S.y - r, S.x + r, S.y + r)

/// Recomputes this light's reach after an opacity change; the flat lights and the corner layer follow only if it changed.
/datum/light_source/proc/client_glow_reach_refresh() as null
	if(!glow_reach_key || !source_turf)
		return
	var/list/was_reach /*: list(text|/turf = num|list(num)) */ = glow_reach // the list a new reach replaces
	if(client_glow_reach_apply(glow_reach_range, glow_margin))
		if(client_glow_trace_line())
			log_world("client glow: light at [source_turf.x],[source_turf.y],[source_turf.z] took a new reach after an opacity change")
		client_flat_lights_refresh(src, null, 0, was_reach) // a turf in the reach may have gone dark or lit

/// Recomputes this light's reach (client_glow_apply()). `margin` is the glow sprite's: its half width is half a tile plus it. TRUE when the reach changed.
/datum/light_source/proc/client_glow_reach_apply(range as num, margin as num) as num
	glow_reach_range = range
	glow_margin = margin
	// The reach first, as a key: an opacity change that leaves this light's reach as it was (most of them) stops here.
	var/list/seen = lighting_corner_view(src, source_turf, range, margin) // the key first, then the turfs seen (the Rust sight layer builds both from one walk, and files the light for the corner layer)
	var/key = length(seen) ? seen[1] : "[margin]||"
	if(length(seen))
		seen.Cut(1, 2)
	var/sx = source_turf.x
	var/sy = source_turf.y
	// Across a seam the key's fourth section is each seen turf's window offset (verdigris propagate::view): the same offsets can name other turfs after a page moved
	// to another slot, so a seam reach is the same only when its turfs are.
	var/list/sections /*: list(text) */ = splittext(key, "|")
	var/list/offsets /*: list(text) */ = length(sections) >= 4 ? splittext(sections[4], ",") : null
	if(offsets && length(offsets) != 2 * length(seen))
		CRASH("client glow: a seam reach of [length(seen)] turfs came with [length(offsets)] offset numbers at [sx],[sy],[source_turf.z]")
	if(key == glow_reach_key && glow_reach_origin == source_turf && (!offsets || client_glow_same_turfs(seen)))
		return
	// Lum watches (watched(T, WATCH_LUM)) on turfs this light lit or now lights hear about it.
	var/watching = SSwatched.client_lum_watching()
	var/list/watched_turfs /*: list(/turf) */ = watching ? client_glow_watched_reach() : list()
	var/list/reach /*: list(text|/turf = num|list(num)) */ = list()
	var/i = 0
	for(var/turf/T as anything in seen)
		if(offsets)
			reach[T] = list(text2num(offsets[i + 1]), text2num(offsets[i + 2]))
			i += 2
		else
			reach["[T.x - sx],[T.y - sy]"] = TRUE
		if(watching && SSwatched.client_lum_watched(T))
			watched_turfs |= T
	if(offsets && !glow_seam && client_glow_trace_line())
		log_world("client glow: light at [sx],[sy],[source_turf.z] reaches across a seam ([length(seen)] turfs)")
	glow_seam = !!offsets
	glow_reach = reach
	glow_reach_origin = source_turf // ALLOW(ownership): lighting engine turf cache, rewritten on every reach rebuild like source_turf; a turf relation index entry per rebuild would grow without bound
	for(var/turf/W as anything in watched_turfs)
		SSwatched.lum_changed(W)
	GLOB.client_glow_reach_builds++
	glow_reach_key = key
	client_glow_index(TRUE)
	return TRUE

/// Whether `seen` (turfs) is exactly the turfs of this light's seam reach.
/datum/light_source/proc/client_glow_same_turfs(list/seen /*: list(/turf) */) as num
	if(!glow_seam || length(seen) != length(glow_reach))
		return FALSE
	for(var/turf/T as anything in seen)
		if(!glow_reach[T])
			return FALSE
	return TRUE

/// Whether `reach` (a glow_reach) is a seam reach, keyed by turf.
/proc/glow_reach_crosses(list/reach /*: list(text|/turf = num|list(num)) */) as num
	return length(reach) && isturf(reach[1])

/// The watched turfs (lum bands) in this light's last reach.
/datum/light_source/proc/client_glow_watched_reach() as /list /*returns: list(/turf)*/
	. = list()
	var/turf/O = glow_reach_origin
	if(!O || !glow_reach)
		return
	if(glow_seam)
		for(var/turf/T as anything in glow_reach)
			if(SSwatched.client_lum_watched(T))
				. += T
		return
	for(var/key in glow_reach)
		var/list/xy /*: list(text) */ = splittext(key, ",")
		var/turf/T = locate(O.x + text2num(xy[1]), O.y + text2num(xy[2]), O.z)
		if(T && SSwatched.client_lum_watched(T))
			. += T

/// Keeps this light in (or out of) the chunk index: under every chunk its reach box overlaps. Cheap when its chunks are as they were.
/datum/light_source/proc/client_glow_index(on as num) as null
	var/list/box /*: list(num) */
	if(on && source_turf)
		var/list/reach_box /*: list(num) */ = glow_reach_box(source_turf, CLIENT_GLOW_RADIUS(src))
		var/list/range /*: list(num) */ = glow_chunk_range(list(max(reach_box[1], 1), max(reach_box[2], 1), min(reach_box[3], world.maxx), min(reach_box[4], world.maxy)))
		box = list(source_turf.z, range[1], range[2], range[3], range[4])
		if(glow_seam)
			box += client_glow_seam_boxes()
	var/list/was /*: list(num) */ = glow_chunk_box
	if(!box && !was)
		return
	if(box && was && length(box) == length(was))
		var/same = TRUE
		for(var/i in 1 to length(box))
			if(box[i] != was[i])
				same = FALSE
				break
		if(same)
			return
	if(was)
		for(var/b in 1 to length(was) step 5)
			for(var/gx in was[b + 1] to was[b + 3])
				for(var/gy in was[b + 2] to was[b + 4])
					var/key = client_glow_chunk_id(was[b], gx, gy)
					var/list/old = GLOB.client_glow_chunks[key]
					if(!old)
						continue
					old -= src
					if(!length(old))
						if(GLOB.client_glow_chunks)
							GLOB.client_glow_chunks -= key
	glow_chunk_box = box
	if(box)
		for(var/b in 1 to length(box) step 5)
			for(var/gx in box[b + 1] to box[b + 3])
				for(var/gy in box[b + 2] to box[b + 4])
					var/key = client_glow_chunk_id(box[b], gx, gy)
					var/list/members = GLOB.client_glow_chunks[key]
					if(!members)
						members = GLOB.client_glow_chunks[key] = list()
					members |= src // a seam reach's boxes may share a chunk: the light is in it once

/// The chunk boxes of a seam reach past the light's own box: list(z, cx0, cy0, cx1, cy1, ...), one for each level, the chunks of the bounds of the
/// reach's turfs there that the own box (glow_reach_box()) does not hold: the cells on other levels, and those of a page on the light's own
/// backing level in a slot further away (two pages of one level need not be neighbouring slots).
/datum/light_source/proc/client_glow_seam_boxes() as /list /*returns: list(num)*/
	. = list()
	var/alist/bounds = alist()
	var/list/own /*: list(num) */ = glow_reach_box(source_turf, CLIENT_GLOW_RADIUS(src))
	for(var/turf/T as anything in glow_reach)
		if(T.z == source_turf.z && T.x >= own[1] && T.x <= own[3] && T.y >= own[2] && T.y <= own[4])
			continue
		var/list/b /*: list(num) */ = bounds[T.z]
		if(!b)
			bounds[T.z] = list(T.x, T.y, T.x, T.y)
			continue
		b[1] = min(b[1], T.x)
		b[2] = min(b[2], T.y)
		b[3] = max(b[3], T.x)
		b[4] = max(b[4], T.y)
	for(var/z in bounds)
		var/list/range /*: list(num) */ = glow_chunk_range(bounds[z])
		. += list(z, range[1], range[2], range[3], range[4])

/// The reach goes with the glow.
/datum/light_source/proc/client_glow_reach_clear() as null
	client_glow_index(FALSE)
	lighting_corner_drop(src)
	for(var/turf/W as anything in client_glow_watched_reach())
		SSwatched.lum_changed(W)
	glow_reach_key = null
	glow_reach = null
	glow_seam = FALSE
	glow_reach_origin = null // ALLOW(ownership): lighting engine turf cache cleared with the reach, like source_turf

/// The value of a light's entry in client_glow_dirty_lights: far from every viewer, or in a chunk one holds.
#define CLIENT_GLOW_DIRTY_FAR 1
#define CLIENT_GLOW_DIRTY_NEAR 2

/// Opacity changed on `T` (reconsider_lights()): every glowing light whose reach covers it is marked, and recomputes its reach once at the next lighting step however many
/// turfs changed (client_glow_reconsider_flush()): an explosion that opens fifty walls redraws each light once.
/proc/client_glow_reconsider(turf/T) as null
	var/list/at /*: list(num) */ = list(T.x, T.y, T.x, T.y)
	for(var/datum/light_source/L as anything in GLOB.client_glow_chunks[client_glow_chunk_id(T.z, CLIENT_GLOW_CHUNK_OF(T.x), CLIENT_GLOW_CHUNK_OF(T.y))])
		if(QDELETED(L))
			continue
		var/h = L.glow_key || L.glow_key()
		var/turf/S = L.source_turf
		if(!S)
			continue
		// A seam reach that holds T: past the seam the source's own box says nothing (another level, or a page in another slot of its level).
		var/seam_holds = L.glow_seam && L.glow_reach[T]
		if(!seam_holds && (S.z != T.z || CLIENT_GLOW_CLEAR_OF(S.x, S.y, CLIENT_GLOW_RADIUS(L), at)))
			continue // indexed here for its seam reach, which does not hold T, or T is outside its box
		var/near = gaze_covers(S) ? CLIENT_GLOW_DIRTY_NEAR : CLIENT_GLOW_DIRTY_FAR // a light in a chunk some viewer holds redraws before the others, as the near source queue does
		if(GLOB.client_glow_dirty_lights[h] >= near)
			continue
		GLOB.client_glow_dirty_lights[h] = near
	GLOB.client_glow_flush_changes++

/// What the last glow flush did (light_step()'s slow line says it): lights redrawn.
GLOBAL_VAR_INIT(client_glow_last_flush_redrawn, 0) //: num|null

/// The lighting step's turn for the opacity changes since the last one (light_step()): each marked light recomputes its reach once. At most until the tick is out of time
/// (unless `all`): the rest waits for the next step.
/proc/client_glow_reconsider_flush(all = FALSE as num) as null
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
		var/datum/referent = handle_get(h)
		if(!istype(referent, /datum/light_source))
			continue
		var/datum/light_source/L = referent
		if(QDELETED(L))
			continue
		GLOB.client_glow_reconsiders++
		redrawn++
		L.client_glow_reach_refresh() // only the reach: the light's place, size and tint did not change
	GLOB.client_glow_last_flush_redrawn = redrawn
	if(client_glow_trace_line())
		log_world("client glow flush: [redrawn] light(s) redrawn, [length(GLOB.client_glow_dirty_lights)] left for the next step, [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started), 0.01)] ms")
