// The sight system's API (sight.dm): what other folders call.

/// `T`'s directional_opacity changed (or it was made opaque): the Rust opacity layer takes it at the next flush.
/proc/sight_opacity_changed(turf/T) as null
	SSsight.dirty_turfs[T] = TRUE

/// The turfs a light on `center` sees within `range` (as sight_view_turfs()) and its reach key ("margin|dx,dy,...|blocked dx,dy,...", client_shadow.dm), from one walk in Rust: a list whose
/// first entry is the key and whose other entries are the turfs, the centre first. Empty when `center` is off the grid. Flushes pending opacity first.
/proc/sight_view_keyed(turf/center, range as num, margin as num) as /list /*returns: list(text|/turf)*/
	if(!isturf(center))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_sight_view_keyed(center, range, margin)

/// sight_view_keyed() for light `id` of client lighting's corner layer (code/content/lighting/lighting_smoothing.dm): the same list, and the light filed in Rust from the
/// same walk with its glow's half width in pixels, drawn alpha and tint (0..255 a channel). Flushes pending opacity first.
/proc/sight_view_keyed_light(id as num, turf/center, range as num, margin as num, half_width as num, alpha as num, red as num, green as num, blue as num) as /list /*returns: list(text|/turf)*/
	if(!isturf(center))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_glow_corner_view(id, center, range, margin, half_width, alpha, red, green, blue)

/// Sends the opacity changes not yet flushed to the Rust layer now (a reader of the layer that is not one of the views above).
/proc/sight_sync() as null
	if(length(SSsight.dirty_turfs))
		SSsight.flush()

/// The turfs a viewer standing on `center` sees within `range` through the world opacity layer: symmetric shadowcasting
/// in Rust (verdigris/core/src/propagate/view.rs), darkness playing no part. Flushes pending opacity first.
/proc/sight_view_turfs(turf/center, range as num) as /list /*returns: list(/turf)*/
	if(!isturf(center))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_sight_view(center, range)

/// A number that changes whenever the opacity layer does: a footprint read at version V is still true while this returns V again. -1 while opacity changes are pending
/// (the layer is about to change), so a cached read never matches until the next flush.
/proc/sight_version() as num
	if(length(SSsight.dirty_turfs))
		return -1
	return SSsight.flushes

// Client lighting's corner layer in Rust (verdigris/ffi/src/corners.rs; code/content/lighting/lighting_smoothing.dm is its user). Lights are filed by
// sight_view_keyed_light(); these are the rest of its calls.

/// Light `id` stopped glowing.
/proc/corner_layer_drop(id as num) as null
	vg_glow_corner_drop(id)

/// Forgets every sample, level and queued redraw (client lighting off).
/proc/corner_layer_clear() as null
	vg_glow_corner_clear()

/// Queues the turfs of `turfs` for a redraw.
/proc/corner_layer_queue(list/turfs /*: list(/turf) */) as null
	vg_glow_corner_queue(turfs)

/// Samples the turfs of `rows` (turf, scale (-1 for no sample), sun red, sun green, sun blue). Returns list(changed, dark joins).
/proc/corner_layer_sample(list/rows) as /list /*returns: tuple(num, num)*/
	return vg_glow_corner_sample(rows)

/// Redraws up to `max` queued tiles: list(taken, then fifteen a changed tile: turf, kind, levels, twelve corner channels). Reads the opacity layer, flushed first.
/proc/corner_layer_draw(max as num) as /list /*returns: list(text|num|/turf)*/
	sight_sync()
	return vg_glow_corner_draw(max)

/// What the layer holds for `T`: list(sample or null, levels or null, 1 while queued).
/proc/corner_layer_turf(turf/T) as /list /*returns: tuple(list(num)|null, text|null, num)*/
	return vg_glow_corner_turf(T)

/// The corner of tile `T` towards (sx, sy), or null without a sample. Reads the opacity layer, flushed first.
/proc/corner_layer_vertex(turf/T, sx as num, sy as num) as /list /*returns: tuple(num, num, num)*/
	sight_sync()
	return vg_glow_corner_vertex(T, sx, sy)

/// list(lights, redraws queued, samples taken, samples changed, dark joins, corner reads, redraws).
/proc/corner_layer_stats() as /list /*returns: list(num)*/
	return vg_glow_corner_stats()
