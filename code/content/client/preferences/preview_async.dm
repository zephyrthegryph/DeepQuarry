// Asynchronous character preview rendering (doc/rewrite/fixes.md Q4).
//
// update_character_previews used to call getFlatIcon once per direction,
// which blocked the server for ~350 ms on every preference edit. Now the
// mannequin's appearance tree is translated into an iconforge sprite
// description (cheap: vars reads, rust-g metadata lookups, and one file copy
// per runtime-generated icon), and rust-g composites it on a worker thread.
// A poller applies the result once it lands.
//
// The translation mirrors getFlatIcon(no_anim = TRUE) step for step, NOT
// get_flat_uni_icon: that proc differs from getFlatIcon in parent-colour
// handling, crop conditions, pixel_w/pixel_z and TOPDOWN layering, so it
// would change what the preview looks like. Like getFlatIcon, this ignores
// filters and vis_contents. Anything the translation can't reproduce
// exactly (a /icon datum as an icon, a non-DMI icon file, a hex-string or
// odd-length colour matrix) makes that one direction fall back to the
// synchronous getFlatIcon path, so it never renders differently.
//
// Final size scaling still happens in DM, on the PNG rust-g wrote, so the
// size slider uses BYOND's Scale() exactly as before.

/// Embedded IconForge retains completed sheets for icon(file(...)) and fdel().
/// DreamDaemon uses the same PNG format and paths on disk.
#define PREVIEW_JOB_DIR (world.params["rustydream-session"] == "1" ? "iconforge://previews/" : "data/previews/")
/// Content-addressed copies of runtime-generated icons, so iconforge can read them.
// Concurrent test worlds clear tmp/ independently. Keep asynchronous inputs
// beside their rendered previews, keyed by content across runs.
#ifdef UNIT_TESTS
#define PREVIEW_RUNTIME_ICON_DIR "data/previews/inputs/"
#else
#define PREVIEW_RUNTIME_ICON_DIR "tmp/preview_icons/"
#endif
/// A job that hasn't finished by then is treated as failed (sync fallback).
#define PREVIEW_JOB_TIMEOUT (30 SECONDS)
/// The blank canvas getFlatIcon starts from.
#define PREVIEW_BLANK_ICON "icons/effects/effects.dmi"
#define PREVIEW_BLANK_STATE "nothing"

/datum/preferences
	/// Bumped for every preview render. Only the latest generation's result is applied.
	var/preview_generation = 0 as num
	/// Number of async preview renders whose poller hasn't finished yet.
	var/preview_jobs_in_flight = 0 as num
	/// Set after an async render failed: the next render uses getFlatIcon for every direction.
	var/preview_force_sync = FALSE as num
	/// Why the most recent direction fell back to getFlatIcon, for debugging.
	var/last_preview_fallback as text|null

/// rust-g won't create output directories, so make sure ours exist.
/proc/preview_ensure_dirs() as null
	var/static/done = FALSE
	if(done && rustg_file_exists("[PREVIEW_RUNTIME_ICON_DIR].keep"))
		return
	if(world.params["rustydream-session"] != "1")
		rustg_file_write("", "[PREVIEW_JOB_DIR].keep")
	rustg_file_write("", "[PREVIEW_RUNTIME_ICON_DIR].keep")
	done = TRUE

/// Runtime icon -> the path of its on-disk DMI copy, for every render (bounded: the oldest half is dropped past 1024).
GLOBAL_LIST_EMPTY(preview_runtime_icon_paths) //: list(/icon|/file = text)

/// Translates an appearance tree into an iconforge sprite, following getFlatIcon exactly.
/datum/preview_flattener
	/// Set to a reason string when the appearance can't be expressed exactly.
	var/unsupported as text|null
	/// runtime icon file -> on-disk DMI copy, shared by every direction of one render.
	var/list/runtime_paths //: list(/icon|/file = text)

/// A sprite object in the rust-g iconforge format. Always frame 1, like getFlatIcon(no_anim = TRUE).
/datum/preview_flattener/proc/make_sprite(icon_key as text, icon_state as text, dir as num) as /list /*returns: record(icon_file = text|null, icon_state = text|null, transform = list(list(text = json))|null, * = json)*/
	return list("icon_file" = resolve_icon_dmi_path(icon_key), "icon_state" = icon_state, "dir" = dir, "frame" = 1, "transform" = list())

/datum/preview_flattener/proc/blank() as /list /*returns: tuple(record(icon_file = text|null, icon_state = text|null, transform = list(list(text = json))|null, * = json), num, num)*/
	var/list/dims = get_icon_dimensions(PREVIEW_BLANK_ICON)
	return list(make_sprite(PREVIEW_BLANK_ICON, PREVIEW_BLANK_STATE, SOUTH), dims["width"], dims["height"])

/// Returns a DMI path string rust-g can read for an appearance's icon, or null (setting unsupported).
/datum/preview_flattener/proc/icon_key_for(icon_ref /*: /file|/icon */) as text
	if(istype(icon_ref, /icon))
		unsupported = "/icon datum used as an appearance icon"
		return null
	var/icon_string = "[icon_ref]"
	if(isfile(icon_ref) && length(icon_string))
		if(!findtextEx(icon_string, ".dmi"))
			unsupported = "non-DMI icon file [icon_string]"
			return null
		return icon_string
	// Runtime-generated icon (a dyn.rsc cache reference). Copy it to disk under its hash, once for the world: a human's body icons are runtime
	// icons, and copying them again for every render cost about 100 ms of a portrait request (portrait_cache).
	if(LAZYACCESS(runtime_paths, icon_ref))
		return LAZYACCESS(runtime_paths, icon_ref)
	var/list/copied /*: list(/icon|/file = text) */ = GLOB.preview_runtime_icon_paths
	var/known = copied[icon_ref]
	if(known && rustg_file_exists(known))
		LAZYSET(runtime_paths, icon_ref, known)
		return known
	preview_ensure_dirs()
	var/staging = "[PREVIEW_RUNTIME_ICON_DIR]staging-[rand(1, 999999)].dmi"
	if(!fcopy(icon_ref, staging))
		unsupported = "couldn't copy a runtime icon to disk"
		return null
	var/file_hash = rustg_hash_file(RUSTG_HASH_MD5, staging)
	var/path = "[PREVIEW_RUNTIME_ICON_DIR][file_hash].dmi"
	if(!rustg_file_exists(path))
		fcopy(staging, path)
	fdel(staging)
	// A hosted world may have a different file root from the iconforge worker.
	// Keep the normal fallback available and never cache a missing input.
	if(!rustg_file_exists(path))
		unsupported = "runtime icon unavailable to iconforge"
		return null
	LAZYSET(runtime_paths, icon_ref, path)
	if(length(copied) >= 1024)
		copied.Cut(1, 513) // the oldest half: a copy dropped is only made again
	copied[icon_ref] = path
	return path

/// Number of dirs an icon state has, from rust-g metadata. Null (and unsupported) if unknown.
/datum/preview_flattener/proc/state_dir_count(icon_key as text, icon_state as text) as num
	var/list/dir_counts = CACHED_KEY(icon_state_dir_counts, icon_key, icon_key)
	var/dirs = dir_counts?[icon_state]
	if(!isnull(dirs))
		return dirs
	unsupported = "no metadata for [icon_key]:[icon_state]"
	return null

/// Appends an appearance colour (string or matrix) to a sprite, as getFlatIcon's Blend/MapColors would.
/datum/preview_flattener/proc/apply_color(list/sprite /*: list(text = json) */, color /*: text|list(num) */) as null
	var/list/transforms = sprite["transform"]
	if(!islist(color))
		transforms += list(list("type" = RUSTG_ICONFORGE_BLEND_COLOR, "color" = color, "blend_mode" = ICON_MULTIPLY))
		return
	var/list/matrix = color
	for(var/value in matrix)
		if(!isnum(value))
			unsupported = "non-numeric colour matrix"
			return
	var/list/m
	switch(length(matrix))
		if(9)
			m = list(matrix[1], matrix[2], matrix[3], 0, matrix[4], matrix[5], matrix[6], 0, matrix[7], matrix[8], matrix[9], 0, 0, 0, 0, 1, 0, 0, 0, 0)
		if(12)
			m = list(matrix[1], matrix[2], matrix[3], 0, matrix[4], matrix[5], matrix[6], 0, matrix[7], matrix[8], matrix[9], 0, 0, 0, 0, 1, matrix[10], matrix[11], matrix[12], 0)
		if(16)
			m = matrix.Copy() + list(0, 0, 0, 0)
		if(20)
			m = matrix.Copy()
		else
			unsupported = "colour matrix of length [length(matrix)]"
			return
	transforms += list(list(
		"type" = RUSTG_ICONFORGE_MAP_COLORS,
		"rr" = m[1], "rg" = m[2], "rb" = m[3], "ra" = m[4],
		"gr" = m[5], "gg" = m[6], "gb" = m[7], "ga" = m[8],
		"br" = m[9], "bg" = m[10], "bb" = m[11], "ba" = m[12],
		"ar" = m[13], "ag" = m[14], "ab" = m[15], "aa" = m[16],
		"r0" = m[17], "g0" = m[18], "b0" = m[19], "a0" = m[20],
	))

/datum/preview_flattener/proc/apply_alpha(list/sprite /*: list(text = json) */, alpha as num) as null
	var/list/transforms = sprite["transform"]
	transforms += list(list("type" = RUSTG_ICONFORGE_BLEND_COLOR, "color" = rgb(255, 255, 255, alpha), "blend_mode" = ICON_MULTIPLY))

/// The state of one flatten() between its layers: flatten_open() sets it up, each flatten_step() draws one layer of the appearance into it, and
/// when `done` its `result` is what flatten() returns. The portrait cache steps it one layer per job step (portrait_cache.dm), so a dressed human
/// is translated over a few ticks instead of in one call.
/datum/flatten_frame
	var/done = FALSE as num
	var/list/result //: tuple(record(icon_file = text|null, icon_state = text|null, transform = list(list(text = json))|null, * = json), num, num)
	var/image/appearance
	/// The layers in draw order (the keys of getFlatIcon's `layers`), and the next one to draw.
	var/list/layers //: list(/image = num)
	var/next_layer = 1 as num
	var/image/copy
	var/curicon //: /file|/icon|null
	var/curstate //: text|null
	var/curdir as num|null
	var/curblend //: num|null
	var/icon_key //: text
	var/base_icon_dir as num|null
	var/list/flat //: record(icon_file = text|null, icon_state = text|null, transform = list(list(text = json))|null, * = json)
	var/list/flat_transforms //: list(list(text = json))
	var/flatX1 = 1 as num|null
	var/flatX2 //: num|null
	var/flatY1 = 1 as num|null
	var/flatY2 //: num|null

/datum/flatten_frame/proc/finish(list/with_result /*: tuple(record(icon_file = text|null, icon_state = text|null, transform = list(list(text = json))|null, * = json), num, num)|null */) as null
	result = with_result
	done = TRUE

/**
 * Mirror of getFlatIcon(appearance, defdir, ..., no_anim = TRUE).
 * Returns list(sprite, width, height), or null when getFlatIcon would return null.
 * Check `unsupported` afterwards: when set, the result must not be used.
 */
/datum/preview_flattener/proc/flatten(image/appearance /*: /atom|/image */, defdir as num, deficon /*: /file|/icon */, defstate as text, defblend as num, start = TRUE as num) as /list /*returns: tuple(record(icon_file = text|null, icon_state = text|null, transform = list(list(text = json))|null, * = json), num, num)*/
	var/datum/flatten_frame/F = flatten_open(appearance, defdir, deficon, defstate, defblend, start)
	while(!F.done)
		flatten_step(F)
	return F.result

/// The first part of flatten(): everything up to drawing the layers. The frame is `done` when the appearance needed none.
/datum/preview_flattener/proc/flatten_open(image/appearance, defdir as num, deficon /*: /file|/icon */, defstate as text, defblend as num, start = TRUE as num) as /datum/flatten_frame
	var/datum/flatten_frame/F = new
	F.appearance = appearance
	// Same layer sort as getFlatIcon's PROCESS_OVERLAYS_OR_UNDERLAYS.
	#define SORT_LAYERS(process, base_layer) \
		for (var/i in 1 to process.len) { \
			var/image/current = process[i]; \
			if (!current) { \
				continue; \
			} \
			if (current.plane != FLOAT_PLANE && current.plane != appearance.plane) { \
				continue; \
			} \
			var/current_layer = current.layer; \
			if (current_layer < 0) { \
				if (current_layer <= -1000) { \
					F.finish(blank()); \
					return F; \
				} \
				current_layer = base_layer + appearance.layer + current_layer / 1000; \
			} \
			for (var/index_to_compare_to in 1 to layers.len) { \
				var/compare_to = layers[index_to_compare_to]; \
				if (current_layer < layers[compare_to]) { \
					layers.Insert(index_to_compare_to, current); \
					break; \
				} \
			} \
			layers[current] = current_layer; \
		}

	if(unsupported)
		F.finish(null)
		return F
	if(!appearance || appearance.alpha <= 0)
		F.finish(blank())
		return F
	if(start)
		if(!defdir)
			defdir = appearance.dir
		if(!deficon)
			deficon = appearance.icon
		if(!defstate)
			defstate = appearance.icon_state
		if(!defblend)
			defblend = appearance.blend_mode

	var/curicon = appearance.icon || deficon
	var/curstate = appearance.icon_state || defstate
	var/curdir = (!appearance.dir || appearance.dir == SOUTH) ? defdir : appearance.dir

	var/render_icon = !!curicon
	var/icon_key
	if(render_icon)
		icon_key = icon_key_for(curicon)
		if(unsupported)
			F.finish(null)
			return F
		if(!icon_exists(icon_key, curstate))
			if(icon_exists(icon_key, ""))
				curstate = ""
			else
				render_icon = FALSE

	var/base_icon_dir
	if(render_icon && curdir != SOUTH)
		var/dir_count = state_dir_count(icon_key, curstate)
		if(unsupported)
			F.finish(null)
			return F
		if(dir_count == 1)
			base_icon_dir = SOUTH
	if(!base_icon_dir)
		base_icon_dir = curdir

	var/curblend = appearance.blend_mode || defblend

	if(length(appearance.overlays) || length(appearance.underlays))
		var/list/blank_result = blank()
		var/list/flat = blank_result[1]
		var/list/layers = list()
		var/image/copy
		if(render_icon)
			copy = image(icon = curicon, icon_state = curstate, layer = appearance.layer, dir = base_icon_dir)
			copy.alpha = appearance.alpha
			copy.blend_mode = curblend
			layers[copy] = appearance.layer

		SORT_LAYERS(appearance.underlays, 0)
		SORT_LAYERS(appearance.overlays, 1)

		F.flat = flat
		var/list/transforms = flat["transform"]
		F.flat_transforms = transforms
		F.flatX2 = blank_result[2]
		F.flatY2 = blank_result[3]
		F.layers = layers
		F.copy = copy
		F.curicon = curicon
		F.curstate = curstate
		F.curdir = curdir
		F.curblend = curblend
		F.icon_key = icon_key
		F.base_icon_dir = base_icon_dir
		if(!length(layers))
			flatten_close(F)
		return F

	if(render_icon)
		var/list/dims = get_icon_dimensions(icon_key)
		var/list/final_sprite = make_sprite(icon_key, curstate, base_icon_dir)
		if(appearance.alpha < 255)
			apply_alpha(final_sprite, appearance.alpha)
		if(appearance.color)
			apply_color(final_sprite, appearance.color)
		if(unsupported)
			F.finish(null)
			return F
		F.finish(list(final_sprite, dims["width"], dims["height"]))
		return F

	F.finish(null)
	return F
	#undef SORT_LAYERS

/// Draws the next layer of `F` (one overlay, with everything under it) into its flat sprite.
/datum/preview_flattener/proc/flatten_step(datum/flatten_frame/F) as null
	if(F.done)
		return
	if(F.next_layer > length(F.layers))
		flatten_close(F)
		return
	var/image/layer_image = F.layers[F.next_layer++]
	if(layer_image.alpha != 0)
		var/list/add
		if(layer_image == F.copy)
			F.curblend = BLEND_OVERLAY
			var/list/dims = get_icon_dimensions(F.icon_key)
			add = list(make_sprite(F.icon_key, F.curstate, F.base_icon_dir), dims["width"], dims["height"])
		else
			add = flatten(layer_image, F.curdir, F.curicon, F.curstate, F.curblend, FALSE)
		if(unsupported)
			F.finish(null)
			return
		if(add)
			var/addX1 = min(F.flatX1, num_or_null(layer_image.pixel_x) + 1)
			var/addX2 = max(F.flatX2, layer_image.pixel_x + add[2])
			var/addY1 = min(F.flatY1, num_or_null(layer_image.pixel_y) + 1)
			var/addY2 = max(F.flatY2, layer_image.pixel_y + add[3])
			if(addX1 != F.flatX1 || addX2 != F.flatX2 || addY1 != F.flatY1 || addY2 != F.flatY2)
				var/list/crop_step = list(
					"type" = RUSTG_ICONFORGE_CROP,
					"x1" = addX1 - F.flatX1 + 1,
					"y1" = addY1 - F.flatY1 + 1,
					"x2" = addX2 - F.flatX1 + 1,
					"y2" = addY2 - F.flatY1 + 1,
				)
				LAZYADD(F.flat_transforms, list(crop_step))
				F.flatX1 = addX1
				F.flatX2 = addX2
				F.flatY1 = addY1
				F.flatY2 = addY2

			var/list/blend_step = list(
				"type" = RUSTG_ICONFORGE_BLEND_ICON,
				"icon" = add[1],
				"blend_mode" = blendMode2iconMode(F.curblend),
				"x" = layer_image.pixel_x + 2 - F.flatX1,
				"y" = layer_image.pixel_y + 2 - F.flatY1,
			)
			LAZYADD(F.flat_transforms, list(blend_step))
	if(F.next_layer > length(F.layers))
		flatten_close(F)

/// Every layer is drawn: the appearance's own colour and alpha go on, and the frame is done.
/datum/preview_flattener/proc/flatten_close(datum/flatten_frame/F) as null
	if(F.appearance.color)
		apply_color(F.flat, F.appearance.color)
	if(F.appearance.alpha < 255)
		apply_alpha(F.flat, F.appearance.alpha)
	if(unsupported)
		F.finish(null)
		return
	F.finish(list(F.flat, F.flatX2 - F.flatX1 + 1, F.flatY2 - F.flatY1 + 1))

/// Scales a flattened preview by the size slider (exactly as before Q4) and base-64 encodes it.
/proc/preview_icon_to_b64(icon/flat, scale_x as num, scale_y as num) as num|text
	if(scale_x != 1 || scale_y != 1)
		flat.Scale(max(1, round(flat.Width() * scale_x)), max(1, round(flat.Height() * scale_y)))
	return icon2base64(flat)

/// Preview sheet numbers: each rendered direction gets its own sheet name.
SERIAL_DEF(preview_sheet, 1, FALSE)

/**
 * Starts a preview render. `sprites` (dir key -> iconforge sprite) is composited
 * by rust-g off-thread; `ready` (key -> base-64) holds parts already done
 * synchronously. Everything is applied together, and only if no newer render
 * started meanwhile. Never sleeps. Returns this render's generation.
 */
/datum/preferences/proc/queue_preview_render(list/sprites /*: list(text = list(text = json)) */, list/ready /*: list(text = null|num|text) */, scale_x = 1 as num, scale_y = 1 as num) as num
	SHOULD_NOT_SLEEP(TRUE)
	var/generation = ++preview_generation
	if(!length(sprites))
		apply_preview_result(generation, ready)
		return generation
	preview_ensure_dirs()
	var/list/jobs = list()
	for(var/dir_key in sprites)
		var/sheet_name = "ui_preview_[next_serial(preview_sheet)]_[dir_key]"
		var/job_id = rustg_iconforge_generate_async(PREVIEW_JOB_DIR, sheet_name, json_encode(list("preview" = sprites[dir_key])), FALSE, FALSE, TRUE)
		jobs[dir_key] = list(job_id, sheet_name)
	preview_jobs_in_flight++
	// This registers the poll only. Iconforge is already running off-thread.
	poll_preview_jobs(generation, jobs, ready, scale_x, scale_y, !!client())
	return generation

/// Waits for a render's iconforge jobs, then applies them unless the render went stale.
/// Polls four times a second on its declared every() (S10b: was a stoplag() loop). The character setup
/// service owns each poll and the poll names the preferences through a relation view, so the
/// job PNGs are still cleaned up when the preferences are deleted mid-render.
/datum/preferences/proc/poll_preview_jobs(generation as num, list/jobs /*: list(text = tuple(text|null, text)) */, list/ready /*: list(text = num|text|null)|null */, scale_x as num, scale_y as num, had_client as num) as null
	var/datum/preview_poll/poll = new
	poll.state = list(generation, jobs, ready, scale_x, scale_y, had_client, list())
	COOLDOWN_START(poll, timeout_at, PREVIEW_JOB_TIMEOUT)
	rel_set(poll, nameof(poll.prefs), src)
	rel_add(SScharacter_setup, nameof(/datum/system/character_setup::preview_polls), poll)
	// The declared repeat polls once a tick while this holds, starting next tick: never in the
	// caller's frame, so a job that happens to finish at once still lands asynchronously (the
	// caller keeps the old preview until then) instead of racing the first check.
	poll.set_polling(TRUE)

/// One in-flight character preview render: owned by the character setup service.
/datum/preview_poll
	/// The preferences the render is for (a relation view: null once they are deleted)
	var/datum/preferences/prefs
	/// generation, jobs, ready, scale_x, scale_y, had_client, outputs.
	var/list/state //: tuple(num, list(text = tuple(text|null, text)), list(text = num|text|null)|null, num, num, num, list(text = text|num))
	/// When the render gives up waiting for its jobs.
	COOLDOWN_DECLARE(timeout_at)

/// Jobs still outstanding: poll_step() runs once a tick while set.
/datum/preview_poll/var/polling = FALSE as num

CAPABILITIES(/datum/preview_poll)
	every(0.25 SECONDS, then(PROC_REF(poll_step)), when = nameof(polling)) // a render takes tens of ms: a poll each tick (40 a second) cost 12-97 ms a tick while one ran
	ref_one(nameof(prefs))

/datum/preview_poll/New()
	..()
	lifecycle_decls_init(src) // a non-atom has no materialize

/// One poll of a render's iconforge jobs.
/datum/preview_poll/proc/poll_step(datum/act/timer/tick) as null
	var/list/jobs /*: list(text = tuple(text|null, text)) */ = state[2]
	var/list/outputs = state[7]
	for(var/dir_key in jobs)
		if(!isnull(outputs[dir_key]))
			continue
		var/output = rustg_iconforge_check(jobs[dir_key][1])
		if(output != RUSTG_JOB_NO_RESULTS_YET)
			outputs[dir_key] = output
	if(length(outputs) < length(jobs) && ELAPSED(src, timeout_at, CLOCK_WORLD) <= 0)
		return // the declared repeat polls again next tick
	set_polling(FALSE)
	if(prefs)
		prefs.finish_preview_jobs(state)
		own_remove(SScharacter_setup, nameof(/datum/system/character_setup::preview_polls), src)
		return
	// The preferences are gone: only clean up the job output.
	for(var/dir_key in outputs)
		var/png_path = preview_job_png(jobs[dir_key][2], outputs[dir_key])
		if(png_path)
			fdel(png_path)
	own_remove(SScharacter_setup, nameof(/datum/system/character_setup::preview_polls), src)

/// Applies a render's finished iconforge jobs unless the render went stale.
/datum/preferences/proc/finish_preview_jobs(list/state /*: tuple(num, list(text = tuple(text|null, text)), list(text = num|text|null)|null, num, num, num, list(text = text|num)) */) as null
	var/generation = state[1]
	var/list/jobs = state[2]
	var/list/ready = state[3]
	var/scale_x = state[4]
	var/scale_y = state[5]
	var/had_client = state[6]
	var/list/outputs = state[7]
	preview_jobs_in_flight--

	var/current = !QDELETED(src) && generation == preview_generation && (!had_client || client())
	var/list/result = current ? (ready ? ready.Copy() : list()) : null
	var/failed = length(outputs) < length(jobs)
	for(var/dir_key in outputs)
		var/output = outputs[dir_key]
		if(findtextEx(output, "layers:", 1, 8))
			if(result && !failed)
				result[dir_key] = "[scale_x],[scale_y],[output]"
			continue
		var/png_path = preview_job_png(jobs[dir_key][2], output)
		if(!png_path)
			failed = TRUE
			continue
		if(result && !failed)
			result[dir_key] = preview_icon_to_b64(icon(file(png_path)), scale_x, scale_y)
		fdel(png_path)
	if(!current)
		return
	if(failed)
		// Don't show a half-rendered or wrong preview: redo it the old synchronous way.
		last_preview_fallback = "iconforge job failed"
		preview_force_sync = TRUE
		// A UI retry can collect a failed poll during a client action.
		// Coalesce its fallback with any draft already awaiting a render.
		if(length(open_tguis))
			queue_creator_build("preview:render")
		else
			update_preview_icon()
		return
	apply_preview_result(generation, result)

/// Starts one off-thread iconforge composite of `sprite`; returns list(job id, sheet name). Read it back with preview_job_png().
/proc/preview_start_job(list/sprite /*: list(text = json) */, label as text) as /list /*returns: list(null|text)*/
	preview_ensure_dirs()
	var/sheet_name = "[label]_[next_serial(preview_sheet)]"
	return list(rustg_iconforge_generate_async(PREVIEW_JOB_DIR, sheet_name, json_encode(list("preview" = sprite)), FALSE, FALSE, TRUE), sheet_name)

/// Path of the PNG a finished iconforge job wrote, or null if the job failed.
/proc/preview_job_png(sheet_name as text, output as text) as text
	if(findtextEx(output, "layers:", 1, 8))
		return null // Client composites the layers, no server file to release.
	if(output == RUSTG_JOB_ERROR || output == RUSTG_JOB_NO_SUCH_JOB || !findtext(output, "{", 1, 2))
		stack_trace("Character preview iconforge job failed: [output]")
		return null
	var/list/data /*: json */ = json_decode(output)
	if(length(data["error"]))
		stack_trace("Character preview iconforge job reported: [data["error"]]")
	var/list/sprite_data = data["sprites"]?["preview"]
	if(!sprite_data)
		return null
	var/png_path = "[PREVIEW_JOB_DIR][sheet_name]_[sprite_data["size_id"]].png"
	if(!rustg_file_exists(png_path))
		return null
	return png_path

/// Applies a finished render if it's still the latest one. Returns TRUE if applied.
/datum/preferences/proc/apply_preview_result(generation as num, list/result /*: list(text = num|text|null) */) as num
	if(generation != preview_generation)
		log_world("preferences preview ([client_ckey]): a finished render (generation [generation]) was dropped, the latest is [preview_generation]")
		return FALSE
	var/list/frame_keys /*: list(text) */ = list()
	for(var/frame_key in result)
		frame_keys += "[frame_key]"
	log_world("preferences preview ([client_ckey]): render applied (generation [generation], frames [jointext(frame_keys, ",")], windows open [length(open_tguis)])")
	// Never mix a new subject with directions left over from a previous one.
	set_character_preview_b64(result)
	set_preview_version(preview_version + 1)
	set_preview_unsent(TRUE)
	schedule_data_push()
	return TRUE

#undef PREVIEW_JOB_DIR
#undef PREVIEW_RUNTIME_ICON_DIR
#undef PREVIEW_JOB_TIMEOUT
#undef PREVIEW_BLANK_ICON
#undef PREVIEW_BLANK_STATE
