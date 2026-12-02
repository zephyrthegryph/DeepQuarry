// The sight system's API (sight.dm): what other folders call.

/// `T`'s directional_opacity changed (or it was made opaque): the Rust opacity layer takes it at the next flush.
/proc/sight_opacity_changed(turf/T)
	SSsight.dirty_turfs[T] = TRUE

/// The turfs a viewer on `center` would see within `range` if `T` blocked sight as `dirs` (its directional_opacity) says instead of as it does now: a door's
/// other state, asked without changing the door. Pending opacity is flushed first; `T`'s real mask is put back before this returns.
/proc/sight_view_turfs_flipped(turf/center, range, turf/T, dirs)
	if(!isturf(center) || !isturf(T))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	vg_sight_set_cells(list(T.x, T.y, T.z, dirs))
	. = vg_sight_view(center, range)
	vg_sight_set_cells(list(T.x, T.y, T.z, T.directional_opacity))

/// The shape keys (the text sight_view_keyed() builds) of a light on `center` of reach `range` and glow `margin` with each cell of `cells` (a flat list of `x, y, z, dirs`, the tile and
/// the directional_opacity it would have in its other state) read as flipped, one at a time, nearest first: at most `limit` of them, none equal to `skip_key` or to one before it.
/// The flip, the shadowcast and the key are all done in Rust, and the layer is not written. Pending opacity is flushed first.
/proc/sight_twin_keys(turf/center, range, margin, list/cells, skip_key, limit)
	if(!isturf(center) || !length(cells))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_sight_twin_keys(center, range, margin, cells, skip_key, limit)

/// The turfs a light on `center` sees within `range` (as sight_view_turfs()) and its glow shape key ("margin|dx,dy,...|blocked dx,dy,...", client_shadow.dm), from one walk in Rust: a list whose
/// first entry is the key and whose other entries are the turfs, the centre first. Empty when `center` is off the grid. Flushes pending opacity first.
/proc/sight_view_keyed(turf/center, range, margin)
	if(!isturf(center))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_sight_view_keyed(center, range, margin)

/// sight_view_keyed() for light `id` of client lighting's corner layer (code/content/lighting/lighting_smoothing.dm): the same list, and the light filed in Rust from the
/// same walk with its glow's half width in pixels, drawn alpha and tint (0..255 a channel). Flushes pending opacity first.
/proc/sight_view_keyed_light(id, turf/center, range, margin, half_width, alpha, red, green, blue)
	if(!isturf(center))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_glow_corner_view(id, center, range, margin, half_width, alpha, red, green, blue)

/// Sends the opacity changes not yet flushed to the Rust layer now (a reader of the layer that is not one of the views above).
/proc/sight_sync()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()

/// The turfs a viewer standing on `center` sees within `range` through the world opacity layer: symmetric shadowcasting
/// in Rust (verdigris/core/src/propagate/view.rs), darkness playing no part. Flushes pending opacity first.
/proc/sight_view_turfs(turf/center, range)
	if(!isturf(center))
		return list()
	if(length(SSsight.dirty_turfs))
		SSsight.flush()
	SSsight.views++
	return vg_sight_view(center, range)

/// A number that changes whenever the opacity layer does: a footprint read at version V is still true while this returns V again. -1 while opacity changes are pending
/// (the layer is about to change), so a cached read never matches until the next flush.
/proc/sight_version()
	if(length(SSsight.dirty_turfs))
		return -1
	return SSsight.flushes

/// Hands a shape key to the Rust mask baker's thread (verdigris/ffi/src/glow_mask.rs): it cuts the glow sprite file `icon` to the shape and writes it under `dir`, into a DMI sheet with the
/// other keys waiting (a state each). The answer comes from glow_mask_poll().
/proc/glow_mask_bake(key, dir, icon)
	vg_glow_mask_bake(key, dir, icon)

/// Bakes a mask on the calling thread and returns the PNG's path (tests only: it blocks).
/proc/glow_mask_bake_now(key, dir, icon)
	return vg_glow_mask_bake_now(key, dir, icon)

/// Bakes the shape keys of `keys` (each cut from the sprite file at the same place in `icons`) into DMI sheets on the calling thread and returns the rows glow_mask_poll()
/// would (tests only: it blocks).
/proc/glow_mask_bake_sheet_now(list/keys, dir, list/icons)
	return vg_glow_mask_bake_sheet_now(keys, dir, icons)

/// The bakes finished since the last call: a flat list of key, sheet path, error, worker ms, 1 when already baked, the key's state in the sheet: six entries each.
/proc/glow_mask_poll()
	return vg_glow_mask_poll()

/// The mask baker's counts: "baked,hits,failed,evicted,bake_ms_total,bake_ms_max,files,bytes".
/proc/glow_mask_stats()
	return vg_glow_mask_stats()

// Client lighting's corner layer in Rust (verdigris/ffi/src/corners.rs; code/content/lighting/lighting_smoothing.dm is its user). Lights are filed by
// sight_view_keyed_light(); these are the rest of its calls.

/// Light `id` stopped glowing.
/proc/corner_layer_drop(id)
	vg_glow_corner_drop(id)

/// Forgets every sample, level and queued redraw (client lighting off).
/proc/corner_layer_clear()
	vg_glow_corner_clear()

/// Queues the turfs of `turfs` for a redraw.
/proc/corner_layer_queue(list/turfs)
	vg_glow_corner_queue(turfs)

/// Samples the turfs of `pairs` (turf, scale; -1 for no sample). Returns list(changed, dark joins).
/proc/corner_layer_sample(list/pairs)
	return vg_glow_corner_sample(pairs)

/// Redraws up to `max` queued tiles: list(taken, then fifteen a changed tile: turf, kind, levels, twelve corner channels). Reads the opacity layer, flushed first.
/proc/corner_layer_draw(max)
	sight_sync()
	return vg_glow_corner_draw(max)

/// What the layer holds for `T`: list(sample or null, levels or null, 1 while queued).
/proc/corner_layer_turf(turf/T)
	return vg_glow_corner_turf(T)

/// The corner of tile `T` towards (sx, sy), or null without a sample. Reads the opacity layer, flushed first.
/proc/corner_layer_vertex(turf/T, sx, sy)
	sight_sync()
	return vg_glow_corner_vertex(T, sx, sy)

/// list(lights, redraws queued, samples taken, samples changed, dark joins, corner reads, redraws).
/proc/corner_layer_stats()
	return vg_glow_corner_stats()
