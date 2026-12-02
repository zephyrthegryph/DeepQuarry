// Lighting smoothing: the client engine draws every glow as a smooth sprite, but its tile-shaped cuts (the baked reach masks, the walls, the
// visibility cut) leave each turf one flat brightness with stair-stepped edges. Two layers, both live:
//
//   blur     always on: the glow plane's filter is LIGHTING_SMOOTH_BLUR_SIZE px (about 0.4 of a tile). Client GPU only, no server cost. The blur runs
//            after the wall cut, so a wider radius bleeds light a few pixels past a wall: keep it tight.
//   corners  on top of it, always (whenever client lighting is on): each open turf is shaded from four
//            corner brightnesses, interpolated across the tile by the gradient icon (the corner engine's own gradient state: a colour matrix whose rows
//            are the corners), so edges are smooth and a wall still cuts crisply. The gradient underlays draw on the floor plane (PLANE_CLIENT_FLOOR, a hidden render
//            target) and the lighting master adds it over the black base (client_glow_master_compose()): they are the floor's light. The same plane feeds the wall
//            spread (client_lighting_screen.dm), cut to what each client sees, which lights the face of a wall from the floor beside it, per viewer, so a wall is lit
//            only on the side its light is on and a viewer behind it sees none of it. The per-client glow images and their baked masks are drawn only in compare mode
//            (client_glow_images_drawn()); the glow objects themselves stay, since the corner layer reads their place, strength and tint.
//
// Corner mode is incremental. A light change dirties only the turfs in its reach box (lighting_smooth_dirty(), from client_flat_lights_refresh()), and an
// opacity change dirties its own turf (reconsider_lights()). Each lighting step samples a bounded number of them: the sample of a turf is the light its floor is
// drawn with (client_flat_light_rgb(), the model the flat lights use; opaque turfs and turfs outside dynamic lighting have none). A sample that changed
// queues the nine tiles it can touch. A tile is drawn from its own sample and its neighbours': each of its four corners is the average of the tile and the
// open turfs around that corner on the tile's own side of any wall (lighting_smooth_vertex()): a blocker never counts, and the diagonal turf counts
// only when one of the two turfs between it and the tile is open, so a wall blocks light and a wall corner never lends the far side's light. A blocker is
// what the sight layer and the glow cut say blocks (IS_OPAQUE_TURF: the turf's own opacity or an opaque thing standing on it, a closed door, a shutter); an
// opacity change of either kind comes through reconsider_lights(). A blocker gets no gradient at all, and a tile whose corners are all dark loses its underlay. Redraws wait until the sampling backlog is drained (a tile drawn from half
// the samples is drawn again), except when the redraw backlog grows past four steps' worth. Sampling and drawing yield when the tick is over budget after a
// small minimum, so they never starve, and a step spends at most LIGHTING_SMOOTH_BUDGET_MS. Nothing runs when nothing changes. Counters and a log line every LIGHTING_SMOOTH_LOG_EVERY give samples, corner reads,
// redraws and the milliseconds spent.
//
// The arithmetic lives in Rust (verdigris/core/src/propagate/corners.rs, binds in verdigris/ffi/src/corners.rs): the lights as the floor sees them (filed
// from the same sight walk that cuts each glow, lighting_corner_view()), every turf's sample, the redraw queue and the levels each tile was drawn at. DM
// fills the dirty queue from events, hands Rust each dirty turf with what only DM knows of it (a blocker or outside dynamic lighting: no sample; a stair's
// scale), and applies the underlays the redraws answer with. A sample in DM was a walk of its chunk's lights with a text key per light; in Rust it reads
// the lights indexed under the turf, and a redraw's twelve corner reads are table reads. lighting_smooth_sample_of() is the DM model, kept as the
// reference the tests hold the Rust layer to. At boot the whole backlog is drained inside the lighting system's init, so the floors are lit when it is ready.

/// turf -> TRUE: turfs to sample again.
GLOBAL_LIST_EMPTY(lighting_smooth_dirty)
/// turf -> the gradient underlay it carries.
GLOBAL_LIST_EMPTY(lighting_smooth_underlays)
/// turf -> TRUE: turfs that stopped blocking while they carry the walls tile (client_glow_wall_sync()); each lets it go once the corner layer has no redraw of
/// it waiting (lighting_smooth_release_walls()), so a door is never unlit between its walls tile and its floor gradient.
GLOBAL_LIST_EMPTY(lighting_smooth_wall_kept)

/// The twelve corner levels of a gradient (four numbers, one per corner: the quantised red, green and blue packed together, as text) -> the underlay that shows
/// them. A tile whose levels were seen before shares the underlay: no appearance is made, and the engine keeps one copy of each gradient.
GLOBAL_LIST_EMPTY(lighting_smooth_looks)
/// Gradients drawn from a held underlay, gradients made, open turfs that joined an unlit neighbourhood (no tile drawn differently, so none queued).
GLOBAL_VAR_INIT(lighting_smooth_look_hits, 0)
GLOBAL_VAR_INIT(lighting_smooth_look_made, 0)
GLOBAL_VAR_INIT(lighting_smooth_dark_joined, 0)
/// The most gradients held; a fuller table is emptied (the tiles keep theirs).
#define LIGHTING_SMOOTH_LOOKS_MAX 8192
/// Tiles one call to the Rust layer redraws: the underlays they answer with are applied before the next call, so the step's budget binds between calls.
#define LIGHTING_SMOOTH_DRAW_BATCH 64
/// Turfs one call to the Rust layer samples.
#define LIGHTING_SMOOTH_SAMPLE_BATCH 64

/// Cumulative counters (tests, the log line, benchmarks).
GLOBAL_VAR_INIT(lighting_smooth_samples_taken, 0)
GLOBAL_VAR_INIT(lighting_smooth_samples_changed, 0)
/// Corner values worked out by redraws (four a tile), as the Rust layer last reported them.
GLOBAL_VAR_INIT(lighting_smooth_corner_updates, 0)
GLOBAL_VAR_INIT(lighting_smooth_redraws, 0)
GLOBAL_VAR_INIT(lighting_smooth_ms, 0)
/// Of lighting_smooth_ms: the part in the Rust calls (sampling and corners), and the part applying underlays (the DM work a redraw leaves).
GLOBAL_VAR_INIT(lighting_smooth_rust_ms, 0)
GLOBAL_VAR_INIT(lighting_smooth_apply_ms, 0)
/// Underlays put on or taken off.
GLOBAL_VAR_INIT(lighting_smooth_applied, 0)
/// What the counters read at the last log line, and when it was written (REALTIMEOFDAY); the next line is due at lighting_smooth_log_next.
GLOBAL_VAR_INIT(lighting_smooth_log_next, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_at, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_samples, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_corners, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_redraws, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_ms, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_rust_ms, 0)
GLOBAL_VAR_INIT(lighting_smooth_logged_apply_ms, 0)
/// A light's id in the Rust corner layer: its handle (handle_of()), as the holders key it (glow_holder_key, kept while it is alive, so a dying light can still be
/// dropped by it).
/proc/lighting_corner_id(datum/light_source/L)
	return text2num(L.glow_holder_key || L.glow_holder_key())

/// The glow's sight walk for light `L` (what sight_view_keyed() returns: the shape key, then the turfs seen), filing the light in the Rust corner layer from the
/// same walk with what the floor model reads of its glow: the sprite's half width, its drawn alpha and its tint.
/proc/lighting_corner_view(datum/light_source/L, turf/center, range, margin)
	var/obj/effect/overlay/client_glow/G = L.glow
	var/list/tint = istext(G?.color) ? rgb2num(G.color) : null
	if(length(tint) < 3)
		tint = list(255, 255, 255)
	return sight_view_keyed_light(lighting_corner_id(L), center, range, margin, WORLD_ICON_SIZE / 2 - (G ? G.pixel_x : 0), G ? G.alpha : 0, tint[1], tint[2], tint[3])

/// Light `L` stopped glowing: the corner layer forgets it.
/proc/lighting_corner_drop(datum/light_source/L)
	if(L.glow_holder_key)
		corner_layer_drop(text2num(L.glow_holder_key))

/// The glow plane's blur size: the wide blur, always.
/proc/lighting_smooth_blur_size()
	return LIGHTING_SMOOTH_BLUR_SIZE

/// Puts the glow plane's filter and the corner layer in step with client lighting being on or off.
/proc/lighting_smooth_apply()
	var/atom/movable/screen/plane_master/client_glow/master = GLOB.client_glow_plane_master // made on first use, with this filter
	if(master)
		master.modify_filter("client_glow_soften", list(size = lighting_smooth_blur_size()))
	if(!GLOB.client_lighting)
		lighting_smooth_clear()
		return
	// Every glowing light dirties the turfs in its reach: the corner layer is built from what the screen draws now.
	for(var/datum/light_source/L as anything in lighting_smooth_lights())
		lighting_smooth_dirty(L)
	log_world("lighting smoothing: corner layer starting, [length(GLOB.lighting_smooth_dirty)] turfs to sample")
	log_world("client lighting: wall faces are lit from [client_glow_wall_light_source()] (the corner gradient floor, cut to each viewer's sight, bloomed onto opaque tiles); per-client glow images and baked masks are [client_glow_images_drawn() ? "drawn (compare mode)" : "not drawn"]")
	log_world("client lighting: wall spread is [client_glow_spread_describe()] (expected face brightness as a fraction of the floor beside it: about 1 at the near edge and the middle, falling to about 0.1 at the far edge; reasoned, not measured)")

/// Every glowing light (one entry each), read off the chunk index.
/proc/lighting_smooth_lights()
	var/list/found = list()
	for(var/chunk in GLOB.client_glow_chunks)
		for(var/datum/light_source/L as anything in GLOB.client_glow_chunks[chunk])
			if(!QDELETED(L))
				found[L] = TRUE
	return found

/// Takes every gradient underlay off and forgets every sample.
/proc/lighting_smooth_clear()
	for(var/turf/T as anything in GLOB.lighting_smooth_underlays)
		T.underlays -= GLOB.lighting_smooth_underlays[T]
	GLOB.lighting_smooth_underlays.Cut()
	GLOB.lighting_smooth_looks.Cut()
	GLOB.lighting_smooth_dirty.Cut()
	GLOB.lighting_smooth_wall_kept.Cut()
	corner_layer_clear()

/// A light changed (it glows, moved, resized, went dark or its mask changed): the turfs it lights now (its reach) and the turfs it lit before (`was_reach` about
/// `was_at`, or its own place when it did not move; a box when the old reach is not known) are sampled again. Only those: a turf the light never reached is
/// the same dark before and after, and so is an opaque one (its opacity changing is lighting_smooth_dirty_turf()'s).
/proc/lighting_smooth_dirty(datum/light_source/L, turf/was_at = null, was_range = 0, list/was_reach = null)
	if(!GLOB.client_lighting)
		return
	var/r = CLIENT_GLOW_RADIUS(L)
	var/turf/at = L.source_turf || L.glow_reach_origin
	var/list/reach = L.glow_reach
	if(at && L.glow)
		lighting_smooth_dirty_area(L.glow_reach_origin || at, r, reach)
	var/turf/was_origin = was_at || at
	if(!was_origin || (was_origin == at && was_reach == reach))
		return
	lighting_smooth_dirty_area(was_origin, max(r, was_range), was_reach)

/// The non-opaque turfs of the box of radius `r` about `centre` that are in `reach` (a list of "dx,dy" keys about `centre`; every turf of the box when null).
/proc/lighting_smooth_dirty_area(turf/centre, r, list/reach)
	var/cx = centre.x
	var/cy = centre.y
	for(var/turf/T as anything in RANGE_TURFS(r, centre))
		if(IS_OPAQUE_TURF(T))
			continue
		if(reach && !reach["[T.x - cx],[T.y - cy]"])
			continue
		GLOB.lighting_smooth_dirty[T] = TRUE

/// `T` changed what it blocks (a wall built, a door opened or closed): it is sampled again, and the nine tiles around it are drawn again when that changes its sample.
/proc/lighting_smooth_dirty_turf(turf/T)
	if(!GLOB.client_lighting)
		return
	GLOB.lighting_smooth_dirty[T] = TRUE
	corner_layer_queue(list(T)) // its own tile is drawn again even when its sample is unchanged: that is what releases a walls tile it kept

/// What the corner layer is told of `T` when it samples it: -1 for a turf with no sample (a blocker, or outside dynamic lighting), else the scale its light is
/// drawn at (a stair's way up or down, 1 for a plain floor).
/proc/lighting_smooth_scale_of(turf/T)
	if(IS_OPAQUE_TURF(T) || !T.has_dynamic_lighting())
		return -1
	var/obj/structure/stairs/S = locate_on(T, /obj/structure/stairs)
	return S ? S.light_scale() : 1

/// The sample of `T` as the DM model works it out: the light its floor is drawn with (a carried light cut by its reach too: a wall blocks it), or null for an opaque
/// turf or one outside dynamic lighting. The Rust layer samples; this is the reference its tests compare against.
/proc/lighting_smooth_sample_of(turf/T)
	var/scale = lighting_smooth_scale_of(T)
	if(scale < 0)
		return null
	var/list/rgb = client_flat_light_rgb(T, TRUE)
	if(scale == 1)
		return rgb
	// A stair takes the light of its floor, scaled by the way it goes (lighter up, darker down): a dark room's stairs stay dark, a lit room's are lit plus the offset.
	return list(min(rgb[1] * scale, 1), min(rgb[2] * scale, 1), min(rgb[3] * scale, 1))

/// Takes a fresh sample of `T` in the corner layer and, when it changed, queues the nine tiles it can touch. TRUE when it changed.
/proc/lighting_smooth_sample(turf/T)
	return lighting_smooth_sample_batch(list(T, lighting_smooth_scale_of(T))) > 0

/// Samples the turfs of `pairs` (a flat list of turf, lighting_smooth_scale_of()) in one call to the corner layer. Returns how many changed.
/proc/lighting_smooth_sample_batch(list/pairs)
	if(!length(pairs))
		return 0
	var/started = TICK_USAGE_REAL
	var/list/got = corner_layer_sample(pairs)
	GLOB.lighting_smooth_rust_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	GLOB.lighting_smooth_samples_taken += length(pairs) / 2
	GLOB.lighting_smooth_samples_changed += got[1]
	GLOB.lighting_smooth_dark_joined += got[2]
	return got[1]

/// What the corner layer holds for `T` (tests, debugging): list(sample, levels, queued): its sample list(red, green, blue) or null, the levels text its underlay was
/// drawn at or null, 1 while it waits for a redraw.
/proc/lighting_smooth_state_of(turf/T)
	return corner_layer_turf(T)

/// The corner of tile `T` towards (sx, sy) (each -1 or 1) as the corner layer works it out: list(red, green, blue), the average of the sample of `T` and of the open
/// turfs around that corner on its side of any wall, or null when `T` has no sample. An orthogonal neighbour counts when it is not a blocker (IS_OPAQUE_TURF); the
/// diagonal one only when it is not a blocker and one of the two turfs between it and `T` is open: light never crosses a wall, and a corner that touches a wall never
/// lends the far side's light.
/proc/lighting_smooth_vertex(turf/T, sx, sy)
	sight_sync()
	return corner_layer_vertex(T, sx, sy)

/// Tiles waiting for a redraw in the corner layer.
/proc/lighting_smooth_redraw_count()
	var/list/stats = corner_layer_stats()
	return stats[2]

/// Applies a redraw the corner layer answered with: `T` loses its underlay (`kind` 1) or takes the one of `levels` (`kind` 2), whose corners are `m` (twelve channels:
/// south-west, south-east, north-west, north-east, red green blue each). A tile whose levels another tile shows takes that tile's underlay (lighting_smooth_looks).
/proc/lighting_smooth_put(turf/T, kind, levels, list/m)
	lighting_smooth_undraw(T)
	GLOB.lighting_smooth_applied++
	if(kind != 2)
		return
	var/mutable_appearance/MA = GLOB.lighting_smooth_looks[levels]
	if(MA)
		GLOB.lighting_smooth_look_hits++
	else
		if(length(GLOB.lighting_smooth_looks) >= LIGHTING_SMOOTH_LOOKS_MAX)
			GLOB.lighting_smooth_looks.Cut()
		GLOB.lighting_smooth_look_made++
		MA = mutable_appearance(LIGHTING_ICON, LIGHTING_SMOOTH_GRADIENT_STATE, CLIENT_GLOW_LAYER, PLANE_CLIENT_FLOOR, 255, RESET_COLOR | RESET_ALPHA | RESET_TRANSFORM) // the floor plane: the lighting master adds it, the wall spread relays it
		MA.blend_mode = BLEND_ADD
		MA.color = list(
			m[1], m[2], m[3], 0,
			m[4], m[5], m[6], 0,
			m[7], m[8], m[9], 0,
			m[10], m[11], m[12], 0,
			0, 0, 0, 1
		)
		GLOB.lighting_smooth_looks[levels] = MA
	T.underlays += MA
	GLOB.lighting_smooth_underlays[T] = MA

/// Takes `T`'s gradient underlay off.
/proc/lighting_smooth_undraw(turf/T)
	var/mutable_appearance/old = GLOB.lighting_smooth_underlays[T]
	if(old)
		T.underlays -= old
		GLOB.lighting_smooth_underlays -= T

/// Redraws up to `max` queued tiles in the corner layer and applies what changed. Returns the tiles taken off the queue.
/proc/lighting_smooth_draw_batch(max)
	var/started = TICK_USAGE_REAL
	var/list/rows = corner_layer_draw(max)
	var/applying = TICK_USAGE_REAL
	GLOB.lighting_smooth_rust_ms += TICK_DELTA_TO_MS(applying - started)
	var/taken = rows[1]
	GLOB.lighting_smooth_redraws += taken
	for(var/i = 2, i < length(rows), i += 15)
		var/turf/T = rows[i]
		if(!isturf(T))
			continue
		lighting_smooth_put(T, rows[i + 1], rows[i + 2], rows.Copy(i + 3, i + 15))
	GLOB.lighting_smooth_apply_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - applying)
	return taken

/// The turfs that kept their walls tile while they waited for a floor gradient let it go once the corner layer has no redraw of theirs waiting.
/proc/lighting_smooth_release_walls()
	for(var/turf/T as anything in GLOB.lighting_smooth_wall_kept)
		var/list/state = corner_layer_turf(T)
		if(state[3])
			continue
		GLOB.lighting_smooth_wall_kept -= T
		client_glow_wall_release(T)

/// One lighting step of corner mode: samples the dirty turfs (at most LIGHTING_SMOOTH_SAMPLES_MAX), then (once the sampling backlog is drained) redraws at most
/// LIGHTING_SMOOTH_RENDERS_MAX tiles. Both stop after LIGHTING_SMOOTH_BUDGET_MS of the step, or when the tick is over budget (KERNEL_OVER_BUDGET), once a small
/// minimum is done, so a busy tick still moves them on and the corner layer never takes more than its share of a tick. At boot (`init_tick_checks`) the whole
/// backlog is drained: the world is not running yet, and the floors are lit when the lighting system says it is ready.
/proc/lighting_smooth_step(init_tick_checks)
	if(!GLOB.client_lighting)
		return
	var/list/queue = GLOB.lighting_smooth_dirty
	var/waiting = lighting_smooth_redraw_count()
	if(!length(queue) && !waiting && !length(GLOB.lighting_smooth_wall_kept))
		return
	var/started = TICK_USAGE
	sight_sync() // the corners read the opacity layer: what changed since its last flush goes in first
	var/done = 0
	while(length(queue) && (init_tick_checks || done < LIGHTING_SMOOTH_SAMPLES_MAX))
		var/list/pairs = list()
		while(length(queue) && length(pairs) < 2 * LIGHTING_SMOOTH_SAMPLE_BATCH)
			var/turf/T = queue[length(queue)]
			queue.len--
			if(isturf(T))
				pairs += T
				pairs += lighting_smooth_scale_of(T)
		lighting_smooth_sample_batch(pairs)
		done += length(pairs) / 2
		if(!init_tick_checks && done >= LIGHTING_SMOOTH_MIN_SAMPLES && (KERNEL_OVER_BUDGET || TICK_USAGE_TO_MS(started) >= LIGHTING_SMOOTH_BUDGET_MS))
			break
	// A tile drawn while its neighbours still wait to be sampled is drawn again: wait for the sampling, unless the redraws pile up.
	waiting = lighting_smooth_redraw_count()
	if(waiting && (!length(queue) || waiting > 4 * LIGHTING_SMOOTH_RENDERS_MAX))
		done = 0
		while(init_tick_checks || done < LIGHTING_SMOOTH_RENDERS_MAX)
			var/batch = init_tick_checks ? LIGHTING_SMOOTH_RENDERS_MAX : min(LIGHTING_SMOOTH_DRAW_BATCH, LIGHTING_SMOOTH_RENDERS_MAX - done)
			var/taken = lighting_smooth_draw_batch(batch)
			done += taken
			if(taken < batch)
				break
			if(!init_tick_checks && done >= LIGHTING_SMOOTH_MIN_RENDERS && (KERNEL_OVER_BUDGET || TICK_USAGE_TO_MS(started) >= LIGHTING_SMOOTH_BUDGET_MS))
				break
	if(length(GLOB.lighting_smooth_wall_kept))
		lighting_smooth_release_walls()
	GLOB.lighting_smooth_ms += TICK_USAGE_TO_MS(started)
	if(COOLDOWN_FINISHED(GLOB, lighting_smooth_log_next))
		lighting_smooth_log()

/// Writes what corner mode did since the last line: samples, changed samples, corner reads, redraws and milliseconds (and how they split between the Rust layer and
/// applying underlays), with what waits. Rates are over the real time since the last line.
/proc/lighting_smooth_log()
	var/now = REALTIMEOFDAY
	var/seconds = GLOB.lighting_smooth_logged_at ? max((now - GLOB.lighting_smooth_logged_at) / 10, 0.1) : LIGHTING_SMOOTH_LOG_EVERY / (1 SECONDS)
	var/list/stats = corner_layer_stats()
	GLOB.lighting_smooth_corner_updates = stats[6]
	log_world("lighting smoothing corners: [round((GLOB.lighting_smooth_samples_taken - GLOB.lighting_smooth_logged_samples) / seconds, 0.1)] samples/s ([GLOB.lighting_smooth_samples_changed] changed in all), [round((GLOB.lighting_smooth_corner_updates - GLOB.lighting_smooth_logged_corners) / seconds, 0.1)] corner reads/s, [round((GLOB.lighting_smooth_redraws - GLOB.lighting_smooth_logged_redraws) / seconds, 0.1)] redraws/s, [round(GLOB.lighting_smooth_ms - GLOB.lighting_smooth_logged_ms, 0.1)] ms in the last [round(seconds, 0.1)] s (Rust sampling and corners [round(GLOB.lighting_smooth_rust_ms - GLOB.lighting_smooth_logged_rust_ms, 0.1)], DM underlays [round(GLOB.lighting_smooth_apply_ms - GLOB.lighting_smooth_logged_apply_ms, 0.1)]); waiting: [length(GLOB.lighting_smooth_dirty)] to sample, [stats[2]] to redraw; [length(GLOB.lighting_smooth_underlays)] lit tiles; [GLOB.lighting_smooth_look_made] gradients made, [GLOB.lighting_smooth_look_hits] shared ([length(GLOB.lighting_smooth_looks)] held); [GLOB.lighting_smooth_dark_joined] unlit turfs joined a dark neighbourhood with no redraw; [stats[1]] light(s) in the corner layer")
	COOLDOWN_START(GLOB, lighting_smooth_log_next, LIGHTING_SMOOTH_LOG_EVERY)
	GLOB.lighting_smooth_logged_at = now
	GLOB.lighting_smooth_logged_samples = GLOB.lighting_smooth_samples_taken
	GLOB.lighting_smooth_logged_corners = GLOB.lighting_smooth_corner_updates
	GLOB.lighting_smooth_logged_redraws = GLOB.lighting_smooth_redraws
	GLOB.lighting_smooth_logged_ms = GLOB.lighting_smooth_ms
	GLOB.lighting_smooth_logged_rust_ms = GLOB.lighting_smooth_rust_ms
	GLOB.lighting_smooth_logged_apply_ms = GLOB.lighting_smooth_apply_ms
