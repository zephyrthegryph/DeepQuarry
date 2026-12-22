// Lighting smoothing (code/content/lighting/lighting_smoothing.dm): the corner layer shades each turf from four corner values that are the average of the turf
// and the open turfs on its side of any wall.

/// The screen objects client_glow_screen_objects() makes on first use: restored so the state guard sees no leak.
/proc/smoothing_keep_screens(datum/unit_test/T) as null
	for(var/screen_var in list(nameof(GLOB.client_glow_base), nameof(GLOB.client_walls_plane_master), nameof(GLOB.client_spread_plane_master), nameof(GLOB.client_glow_spread_relay), nameof(GLOB.client_visible_plane_master), nameof(GLOB.client_floor_plane_master), nameof(GLOB.client_flat_plane_master)))
		T.defer_cleanup(null, GLOBAL_PROC_REF(rel_set), GLOB, screen_var, GLOB.get_var_by_name(screen_var))
	for(var/counter in list(nameof(GLOB.lighting_smooth_samples_taken), nameof(GLOB.lighting_smooth_samples_changed), nameof(GLOB.lighting_smooth_corner_updates), nameof(GLOB.lighting_smooth_redraws), nameof(GLOB.lighting_smooth_ms), nameof(GLOB.lighting_smooth_log_next), nameof(GLOB.lighting_smooth_logged_samples), nameof(GLOB.lighting_smooth_logged_corners), nameof(GLOB.lighting_smooth_logged_redraws), nameof(GLOB.lighting_smooth_logged_ms), nameof(GLOB.lighting_smooth_logged_at), nameof(GLOB.lighting_smooth_rust_ms), nameof(GLOB.lighting_smooth_apply_ms), nameof(GLOB.lighting_smooth_applied), nameof(GLOB.lighting_smooth_logged_rust_ms), nameof(GLOB.lighting_smooth_logged_apply_ms), nameof(GLOB.lighting_smooth_look_hits), nameof(GLOB.lighting_smooth_look_made), nameof(GLOB.lighting_smooth_dark_joined)))
		T.set_global(counter, 0)
	for(var/table in list(nameof(GLOB.lighting_smooth_dirty), nameof(GLOB.lighting_smooth_underlays), nameof(GLOB.lighting_smooth_looks), nameof(GLOB.lighting_smooth_wall_kept)))
		T.set_global(table, list())
	corner_layer_clear() // the Rust layer's samples and queue start empty too

/// Steps the lighting system until the corner layer has nothing left to sample or draw.
/proc/smoothing_drain() as null
	for(var/i in 1 to 400)
		SSlighting.light_step(0, TRUE)
		if(!length(GLOB.lighting_smooth_dirty) && !lighting_smooth_redraw_count())
			return

/// The sample the corner layer holds for `T`: list(red, green, blue), or null.
/proc/smoothing_sample(turf/T)
	var/list/state = lighting_smooth_state_of(T)
	return state[1]

/// The brightest channel of a corner underlay's colour matrix (0 when the turf carries none).
/proc/smoothing_underlay_level(turf/T)
	var/mutable_appearance/MA = GLOB.lighting_smooth_underlays[T]
	if(!MA)
		return 0
	var/list/m = MA.color
	return max(m[1], m[2], m[3], m[5], m[6], m[7], m[9], m[10], m[11], m[13], m[14], m[15])

/datum/unit_test/lighting_smoothing_corners

/datum/unit_test/lighting_smoothing_corners/Run()
	client_glow_counters_restore()
	smoothing_keep_screens(src)
	TEST_ASSERT(LIGHTING_SMOOTH_GRADIENT_STATE in icon_states(LIGHTING_ICON), "the lighting icon has the gradient state the tiles use (states: [json_encode(icon_states(LIGHTING_ICON))])")
	var/atom/movable/screen/plane_master/lighting/lit_master = new
	client_glow_master_compose(lit_master)
	TEST_ASSERT_NOTNULL(lit_master.filter_data?["client_spread_add"], "the lighting master still adds the wall spread, so a wall face is lit")
	TEST_ASSERT_NOTNULL(lit_master.filter_data?["client_floor_add"], "the lighting master adds the floor plane: the gradients are the light")
	QDEL_NULL(lit_master)
	client_glow_screen_objects() // the shared screen objects are made on first use
	TEST_ASSERT_NOTNULL(GLOB.client_spread_plane_master.filter_data?["client_spread_visible_cut"], "the wall spread is cut to what each client sees, so a viewer behind a wall gets none of the light on the other side")
	var/turf/T = run_loc_floor_bottom_left
	var/turf/far = run_loc_floor_top_right
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	for(var/i in 1 to 9) // the dirty turfs drain a bounded number per step
		SSlighting.light_step(0, TRUE)
	TEST_ASSERT_NOTNULL(L.light?.glow_reach_key, "the fixture glows")
	TEST_ASSERT(GLOB.lighting_smooth_samples_taken > 0, "a light change sampled the turfs of its reach")
	smoothing_drain()
	TEST_ASSERT(GLOB.lighting_smooth_corner_updates > 0, "redraws worked out corners")
	TEST_ASSERT(length(GLOB.lighting_smooth_underlays) > 0, "lit tiles carry a gradient underlay")
	// Every lit tile in the room has a gradient, and no wall does.
	var/lit_tiles = 0
	for(var/turf/R as anything in block(T, far))
		if(R.opacity)
			TEST_ASSERT(!GLOB.lighting_smooth_underlays[R], "the opaque turf at [R.x],[R.y] carries no gradient")
			continue
		var/list/rgb = client_flat_light_rgb(R)
		if(max(rgb[1], rgb[2], rgb[3]) < 0.05)
			continue
		lit_tiles++
		TEST_ASSERT_NOTNULL(GLOB.lighting_smooth_underlays[R], "the lit tile at [R.x],[R.y] (light [json_encode(rgb)]) has a gradient")
	TEST_ASSERT(lit_tiles > 4, "the room around the light has lit tiles ([lit_tiles])")
	// A corner is the average of its tile and the open turfs round it (no wall here): checked on the tiles beside the light.
	var/checked = 0
	for(var/turf/N as anything in RANGE_TURFS(1, T))
		if(N.opacity || !smoothing_sample(N))
			continue
		var/list/got = lighting_smooth_vertex(N, 1, 1)
		var/sum = 0
		var/n = 0
		for(var/turf/O as anything in list(N, locate(N.x + 1, N.y, N.z), locate(N.x, N.y + 1, N.z), locate(N.x + 1, N.y + 1, N.z)))
			if(O.opacity || !smoothing_sample(O))
				continue
			var/list/rgb = client_flat_light_rgb(O)
			sum += rgb[1]
			n++
		if(!n)
			continue
		checked++
		TEST_ASSERT(abs(got[1] - sum / n) < 0.02, "the corner of [N.x],[N.y] is the average of its tile and its open neighbours ([got[1]] against [sum / n])")
	TEST_ASSERT(checked > 0, "corners were checked")
	// A quiet world does no corner work: a step with nothing dirty changes no counter.
	var/updates = GLOB.lighting_smooth_corner_updates
	var/redraws = GLOB.lighting_smooth_redraws
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT_EQUAL(GLOB.lighting_smooth_corner_updates, updates, "an idle step reads no corner")
	TEST_ASSERT_EQUAL(GLOB.lighting_smooth_redraws, redraws, "an idle step redraws no tile")
	// A wall between the light and the far side: the column two tiles from the light turns opaque across the room. The tiles behind it stay dark, the wall itself
	// carries no gradient, and the tiles in front of it still do.
	var/wall_x = T.x + 2
	var/list/wall = list()
	for(var/wy in T.y to far.y)
		var/turf/W = locate(wall_x, wy, T.z)
		wall += W
		W.set_opacity(TRUE)
	smoothing_drain()
	for(var/turf/W as anything in wall)
		TEST_ASSERT(!GLOB.lighting_smooth_underlays[W], "the wall at [W.x],[W.y] carries no gradient")
	var/turf/behind = locate(wall_x + 1, T.y, T.z)
	var/turf/behind_far = locate(wall_x + 2, T.y, T.z)
	var/turf/front = locate(T.x + 1, T.y, T.z)
	TEST_ASSERT(smoothing_underlay_level(front) > 0.05, "the tile in front of the wall is lit ([smoothing_underlay_level(front)])")
	TEST_ASSERT(smoothing_underlay_level(behind) < 0.05, "the tile behind the wall stays dark ([smoothing_underlay_level(behind)], light [json_encode(client_flat_light_rgb(behind))])")
	TEST_ASSERT(smoothing_underlay_level(behind_far) < 0.05, "the tile two behind the wall stays dark ([smoothing_underlay_level(behind_far)])")
	// A corner shared between the lit floor and a wall takes nothing from the far side: the front tile's corner towards the wall averages only the open turfs on its side.
	var/list/toward_wall = lighting_smooth_vertex(front, 1, 1)
	var/list/own = smoothing_sample(front)
	var/list/along = smoothing_sample(locate(front.x, front.y + 1, front.z))
	TEST_ASSERT(abs(toward_wall[1] - (own[1] + along[1]) / 2) < 0.02, "the corner against the wall is the average of the two open turfs on this side alone ([toward_wall[1]] against [(own[1] + along[1]) / 2])")
	for(var/turf/W as anything in wall)
		W.set_opacity(FALSE)
	smoothing_drain()
	log_test("LIGHTING SMOOTHING CORNERS: [GLOB.lighting_smooth_samples_taken] samples ([GLOB.lighting_smooth_samples_changed] changed), [GLOB.lighting_smooth_corner_updates] corner reads, [GLOB.lighting_smooth_redraws] redraws, [round(GLOB.lighting_smooth_ms, 0.1)] ms in all, [length(GLOB.lighting_smooth_underlays)] lit tiles")

/// One light that keeps moving: each move samples only the turfs the light reached before and reaches now (not the whole box round it, opaque turfs and all), and
/// redraws that leave a tile's levels as they were add no underlay. The counters are what the round's log line reports (samples/s, ms): the live round with corners
/// on, before this, read 6785 samples/s and 7337 ms per 10 s.
/datum/unit_test/lighting_smoothing_moving_light

/datum/unit_test/lighting_smoothing_moving_light/Run()
	smoothing_keep_screens(src)
	var/turf/start = run_loc_floor_bottom_left
	var/turf/next = locate(start.x + 1, start.y, start.z)
	var/obj/machinery/light/L = allocate(/obj/machinery/light, start)
	smoothing_drain()
	TEST_ASSERT_NOTNULL(L.light?.glow_reach_key, "the fixture glows")
	var/taken = GLOB.lighting_smooth_samples_taken
	var/changed = GLOB.lighting_smooth_samples_changed
	var/redraws = GLOB.lighting_smooth_redraws
	var/started = REALTIMEOFDAY
	var/moves = 30
	for(var/i in 1 to moves)
		L.forceMove(i % 2 ? next : start)
		smoothing_drain()
	var/ms = (REALTIMEOFDAY - started) * 100
	var/per_move = (GLOB.lighting_smooth_samples_taken - taken) / moves
	log_test("LIGHTING SMOOTHING MOVING LIGHT: [moves] moves, [GLOB.lighting_smooth_samples_taken - taken] samples ([round(per_move, 0.1)] a move, [GLOB.lighting_smooth_samples_changed - changed] changed), [GLOB.lighting_smooth_redraws - redraws] redraws, [ms] ms of wall time in all ([round(ms / moves, 0.1)] a move)")
	// The room is 25 floor tiles; the old box dirtied (2r+1)^2 turfs twice a move, walls and all.
	TEST_ASSERT(per_move <= 60, "a move samples only the turfs the light reaches ([per_move] a move)")

/// A closed door blocks the corner layer like a wall, and a wall's face is lit by the wall spread. A column across the room is wall but for one
/// airlock on the light's row: shut, the floor behind it stays dark and the door tile carries no gradient; open (its opacity is what the door changes), the light goes through; shut
/// again, dark. The wall and the door tile are on the walls plane (the spread lights their face from the floor beside them, cut per client by what it sees), and from
/// behind the shut door the light's own tile is out of sight.
/datum/unit_test/lighting_smoothing_doors

/datum/unit_test/lighting_smoothing_doors/Run()
	smoothing_keep_screens(src)
	var/turf/T = run_loc_floor_bottom_left
	var/turf/far = run_loc_floor_top_right
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	var/wall_x = T.x + 2
	var/list/wall = list()
	for(var/wy in T.y + 1 to far.y)
		var/turf/W = locate(wall_x, wy, T.z)
		wall += W
		W.set_opacity(TRUE)
	var/turf/door_turf = locate(wall_x, T.y, T.z)
	var/obj/machinery/door/airlock/D = allocate(/obj/machinery/door/airlock, door_turf)
	TEST_ASSERT(D.opacity, "the airlock starts shut and opaque")
	TEST_ASSERT(IS_OPAQUE_TURF(door_turf) && !door_turf.opacity, "a shut door makes its open turf a blocker without the turf being opaque")
	SSlighting.light_step(0, TRUE)
	smoothing_drain()
	TEST_ASSERT_NOTNULL(L.light?.glow_reach_key, "the fixture glows")
	var/turf/front = locate(T.x + 1, T.y, T.z)
	var/turf/behind = locate(wall_x + 1, T.y, T.z)
	var/turf/behind_far = locate(wall_x + 2, T.y, T.z)
	TEST_ASSERT(smoothing_underlay_level(front) > 0.05, "the tile in front of the door is lit ([smoothing_underlay_level(front)])")
	TEST_ASSERT(!GLOB.lighting_smooth_underlays[door_turf], "the shut door's tile carries no gradient")
	TEST_ASSERT(smoothing_underlay_level(behind) < 0.05, "shut, the tile behind the door stays dark ([smoothing_underlay_level(behind)], light [json_encode(client_flat_light_rgb(behind))])")
	TEST_ASSERT(smoothing_underlay_level(behind_far) < 0.05, "shut, the tile two behind the door stays dark ([smoothing_underlay_level(behind_far)])")
	// The corner of the tile in front towards the door takes nothing from behind it: the door is not a neighbour to average.
	var/list/toward_door = lighting_smooth_vertex(front, 1, 1)
	var/list/own = smoothing_sample(front)
	var/list/along = smoothing_sample(locate(front.x, front.y + 1, front.z))
	TEST_ASSERT(abs(toward_door[1] - (own[1] + along[1]) / 2) < 0.02, "the corner against the wall beside the door averages the open turfs on this side alone ([toward_door[1]] against [(own[1] + along[1]) / 2])")
	// The faces: the wall and the shut door are on the walls plane, which the spread lights from the floor beside them, per client.
	TEST_ASSERT(client_walls_tile() in door_turf.underlays, "the shut door's tile is on the walls plane")
	for(var/turf/W as anything in wall)
		TEST_ASSERT(client_walls_tile() in W.underlays, "the wall at [W.x],[W.y] is on the walls plane")
		TEST_ASSERT(!GLOB.lighting_smooth_underlays[W], "the wall at [W.x],[W.y] carries no gradient")
	TEST_ASSERT(!(T in sight_view_turfs(behind, 8)), "from behind the shut door the light's tile is out of sight")
	// Open it.
	var/samples_before = GLOB.lighting_smooth_samples_taken
	D.set_opacity(0)
	TEST_ASSERT(!IS_OPAQUE_TURF(door_turf), "the open door no longer blocks")
	// Mid-swing, before its floor gradient exists, the tile is still lit as a wall face: it never goes unlit between the two (the door swung black).
	TEST_ASSERT(client_walls_tile() in door_turf.underlays, "an opening door keeps its walls tile until its floor gradient is drawn")
	TEST_ASSERT(!GLOB.lighting_smooth_underlays[door_turf], "an opening door has no gradient yet")
	// Simulate a stale redraw being drained before the new floor sample.
	lighting_smooth_draw_batch(LIGHTING_SMOOTH_RENDERS_MAX)
	lighting_smooth_release_walls()
	TEST_ASSERT(client_walls_tile() in door_turf.underlays, "a previous redraw cannot release an unsampled opening")
	SSlighting.light_step(0, TRUE)
	smoothing_drain()
	TEST_ASSERT(smoothing_underlay_level(behind) > 0.05, "open, the light goes through: the tile behind the door is lit ([smoothing_underlay_level(behind)])")
	TEST_ASSERT_NOTNULL(GLOB.lighting_smooth_underlays[door_turf], "the open door's tile is lit")
	TEST_ASSERT(!(client_walls_tile() in door_turf.underlays), "the open door's tile leaves the walls plane")
	TEST_ASSERT(GLOB.lighting_smooth_samples_taken - samples_before <= 120, "opening a door samples only the turfs it changes ([GLOB.lighting_smooth_samples_taken - samples_before])")
	// Shut again.
	D.set_opacity(1)
	SSlighting.light_step(0, TRUE)
	smoothing_drain()
	TEST_ASSERT(smoothing_underlay_level(behind) < 0.05, "shut again, the tile behind the door is dark again ([smoothing_underlay_level(behind)])")
	TEST_ASSERT(!GLOB.lighting_smooth_underlays[door_turf], "shut again, the door's tile carries no gradient")
	log_test("LIGHTING SMOOTHING DOORS: [GLOB.lighting_smooth_samples_taken] samples, [GLOB.lighting_smooth_corner_updates] corner reads, [GLOB.lighting_smooth_redraws] redraws, [round(GLOB.lighting_smooth_ms, 0.1)] ms in all, [GLOB.lighting_smooth_dark_joined] unlit joins (no redraw queued), [GLOB.lighting_smooth_look_made] gradients made, [GLOB.lighting_smooth_look_hits] shared")
	for(var/turf/W as anything in wall)
		W.set_opacity(FALSE)
	smoothing_drain()

/// Stairs for the stair lighting test: the test level has nothing above or below to keep a real stair for.
/obj/structure/stairs/bottom/fixture_test_up
/obj/structure/stairs/top/fixture_test_down

/obj/structure/stairs/bottom/fixture_test_up/has_level_above()
	return TRUE

/obj/structure/stairs/top/fixture_test_down/has_level_below()
	return TRUE

/// A stair tile takes the corner light of its own tile, scaled by the way it goes: lighter for the piece that goes up, darker for the one that goes down. In a
/// dark room it stays dark (a scale of nothing is nothing), and in a lit room it is the floor's light plus the offset, never a fixed level.
/datum/unit_test/lighting_smoothing_stairs

/datum/unit_test/lighting_smoothing_stairs/Run()
	smoothing_keep_screens(src)
	var/turf/T = run_loc_floor_bottom_left
	var/turf/far = run_loc_floor_top_right
	var/turf/up_turf = locate(T.x + 2, T.y, T.z)
	var/turf/down_turf = locate(T.x, T.y + 2, T.z)
	var/obj/structure/stairs/up = allocate(/obj/structure/stairs/bottom/fixture_test_up, up_turf)
	var/obj/structure/stairs/down = allocate(/obj/structure/stairs/top/fixture_test_down, down_turf)
	var/obj/structure/stairs/dark_up = allocate(/obj/structure/stairs/bottom/fixture_test_up, far)
	TEST_ASSERT(!QDELETED(up) && !QDELETED(down) && !QDELETED(dark_up), "the test stairs are kept")
	TEST_ASSERT(up.light_scale() > 1 && down.light_scale() < 1, "up is lighter than its floor, down darker ([up.light_scale()], [down.light_scale()])")
	// A dark room: nothing to scale.
	var/list/dark = lighting_smooth_sample_of(far)
	TEST_ASSERT(max(dark[1], dark[2], dark[3]) < 0.01, "a stair in a dark room stays dark ([json_encode(dark)])")
	// A lit room: the floor's light, plus the offset.
	allocate(/obj/machinery/light, T)
	for(var/i in 1 to 9)
		SSlighting.light_step(0, TRUE)
	for(var/list/pair in list(list(up_turf, up.light_scale()), list(down_turf, down.light_scale())))
		var/turf/S = pair[1]
		var/scale = pair[2]
		var/list/floor = client_flat_light_rgb(S)
		var/list/got = lighting_smooth_sample_of(S)
		TEST_ASSERT(max(floor[1], floor[2], floor[3]) > 0.05, "the floor at [S.x],[S.y] is lit ([json_encode(floor)])")
		for(var/c in 1 to 3)
			TEST_ASSERT(abs(got[c] - min(floor[c] * scale, 1)) < 0.001, "the stair on [S.x],[S.y] is its floor's light [json_encode(floor)] times [scale], not a fixed level ([json_encode(got)])")
	var/list/up_floor = client_flat_light_rgb(up_turf)
	var/list/down_floor = client_flat_light_rgb(down_turf)
	var/list/up_got = lighting_smooth_sample_of(up_turf)
	var/list/down_got = lighting_smooth_sample_of(down_turf)
	TEST_ASSERT(max(up_got[1], up_got[2], up_got[3]) >= max(up_floor[1], up_floor[2], up_floor[3]), "the way up is no darker than its floor")
	TEST_ASSERT(max(down_got[1], down_got[2], down_got[3]) <= max(down_floor[1], down_floor[2], down_floor[3]), "the way down is no lighter than its floor")
	smoothing_drain()

/// The boot's corner backlog: an unlit open turf that joins a neighbourhood with no light in it queues no redraw (every corner it touches is dark either way), one with
/// light near it does, and tiles whose corner levels are the same hold the one underlay.
/datum/unit_test/lighting_smoothing_boot_backlog

/datum/unit_test/lighting_smoothing_boot_backlog/Run()
	smoothing_keep_screens(src)
	var/turf/T = run_loc_floor_bottom_left
	var/list/dark = lighting_smooth_sample_of(T)
	TEST_ASSERT(dark && !dark[1] && !dark[2] && !dark[3], "the room's corner is an open turf with no light on it ([json_encode(dark)])")
	// An empty layer: the turf's first sample is dark and nothing is lit near it.
	var/joined = GLOB.lighting_smooth_dark_joined
	TEST_ASSERT(lighting_smooth_sample(T), "its first sample is a change")
	TEST_ASSERT_EQUAL(GLOB.lighting_smooth_dark_joined - joined, 1, "an unlit turf joining a dark neighbourhood")
	TEST_ASSERT_EQUAL(lighting_smooth_redraw_count(), 0, "queues no tile for a redraw")
	TEST_ASSERT(!lighting_smooth_sample(T), "the same dark sample again is no change")
	corner_layer_clear()
	// A light: lit tiles get gradients, and tiles at the same levels share one underlay.
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	smoothing_drain()
	TEST_ASSERT_NOTNULL(L.light?.glow_reach_key, "the fixture glows")
	TEST_ASSERT(length(GLOB.lighting_smooth_underlays) > 0, "the lit tiles carry gradients")
	var/list/by_levels = list()
	for(var/turf/R as anything in GLOB.lighting_smooth_underlays)
		var/list/state = lighting_smooth_state_of(R)
		var/levels = state[2]
		TEST_ASSERT_NOTNULL(levels, "the tile at [R.x],[R.y] carries an underlay and the corner layer holds the levels it was drawn at")
		if(isnull(by_levels[levels]))
			by_levels[levels] = GLOB.lighting_smooth_underlays[R]
		else
			TEST_ASSERT(by_levels[levels] == GLOB.lighting_smooth_underlays[R], "the tile at [R.x],[R.y] has the levels another tile has and the same underlay")
	for(var/levels in by_levels)
		TEST_ASSERT(GLOB.lighting_smooth_looks[levels] == by_levels[levels], "the underlay shown for the levels [levels] is the one held for them")
	log_test("LIGHTING SMOOTHING BOOT BACKLOG: [length(GLOB.lighting_smooth_underlays)] lit tiles, [GLOB.lighting_smooth_look_made] gradients made, [GLOB.lighting_smooth_look_hits] shared, [GLOB.lighting_smooth_dark_joined] unlit joins, [GLOB.lighting_smooth_redraws] redraws")

/// The Rust corner layer samples what the DM model works out (client_flat_light_rgb(T), a stair's scale): a white light, a coloured one beside it and a wall
/// across the room, every open turf of the room compared. Then the draw: every tile the layer drew carries the underlay of the levels it holds, and a quiet step
/// changes nothing.
/datum/unit_test/lighting_smoothing_rust_parity

/datum/unit_test/lighting_smoothing_rust_parity/Run()
	smoothing_keep_screens(src)
	var/turf/T = run_loc_floor_bottom_left
	var/turf/far = run_loc_floor_top_right
	allocate(/obj/machinery/light, T)
	var/obj/machinery/light/coloured = allocate(/obj/machinery/light, locate(T.x + 3, T.y + 2, T.z))
	coloured.set_light_color("#ff8040")
	var/turf/W = locate(T.x + 2, T.y + 3, T.z)
	W.set_opacity(TRUE)
	SSlighting.light_step(0, TRUE)
	smoothing_drain()
	var/compared = 0
	var/lit = 0
	for(var/turf/R as anything in block(T, far))
		var/list/want = lighting_smooth_sample_of(R)
		var/list/got = smoothing_sample(R)
		if(!want)
			TEST_ASSERT_NULL(got, "the blocker at [R.x],[R.y] has no sample ([json_encode(got)])")
			continue
		if(!got)
			TEST_ASSERT(!max(want[1], want[2], want[3]), "the unsampled turf at [R.x],[R.y] is dark in the DM model too ([json_encode(want)])")
			continue
		compared++
		if(max(want[1], want[2], want[3]) > 0.05)
			lit++
		for(var/c in 1 to 3)
			TEST_ASSERT(abs(got[c] - want[c]) < 0.0005, "the Rust sample of [R.x],[R.y] is the DM model's ([json_encode(got)] against [json_encode(want)])")
	TEST_ASSERT(compared > 10 && lit > 5, "the room was compared ([compared] turfs, [lit] lit)")
	var/drawn = 0
	for(var/turf/R as anything in block(T, far))
		var/list/state = lighting_smooth_state_of(R)
		var/mutable_appearance/MA = GLOB.lighting_smooth_underlays[R]
		if(state[2])
			drawn++
			TEST_ASSERT(MA && GLOB.lighting_smooth_looks[state[2]] == MA, "the tile at [R.x],[R.y] carries the underlay of the levels it was drawn at")
		else
			TEST_ASSERT_NULL(MA, "the tile at [R.x],[R.y] has no levels and no underlay")
	TEST_ASSERT(drawn > 5, "lit tiles were drawn ([drawn])")
	var/applied = GLOB.lighting_smooth_applied
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT_EQUAL(GLOB.lighting_smooth_applied, applied, "a quiet step applies no underlay")
	log_test("LIGHTING SMOOTHING RUST PARITY: [compared] turfs compared ([lit] lit), [drawn] drawn; [GLOB.lighting_smooth_samples_taken] samples in [round(GLOB.lighting_smooth_rust_ms, 0.01)] ms in Rust calls, [GLOB.lighting_smooth_applied] underlays applied in [round(GLOB.lighting_smooth_apply_ms, 0.01)] ms")
	W.set_opacity(FALSE)
	smoothing_drain()

/// Sunlight under client lighting: a turf under the sky takes the sun's colour and strength in its floor sample (the corner layer, the flat-light model and the gameplay level
/// all see it), an indoor turf with no opening near takes none, a turf beside an opening takes the shade (0.6 of it), and a sun change relights the sunlit turfs through the
/// budgeted smoothing queue. A fake sun handler is registered for the test level, as an advanced fake sun does.
/datum/unit_test/client_sun_lights_outdoor_floor

/datum/unit_test/client_sun_lights_outdoor_floor/Run()
	client_glow_counters_restore()
	smoothing_keep_screens(src)
	var/turf/simulated/T = run_loc_floor_bottom_left
	var/turf/simulated/N = locate(T.x + 1, T.y, T.z)
	TEST_ASSERT(istype(T) && istype(N) && !IS_OPAQUE_TURF(N), "the room's corner and the turf east of it are open simulated floor")
	TEST_ASSERT(!T.shandler && !N.shandler, "the test level has no sunlight handlers of its own")
	set_var(SSlighting, nameof(SSlighting.z_to_pshandler), SSlighting.z_to_pshandler.Copy()) // teardown restores the level's sun
	var/old_outdoors_t = T.outdoors
	var/old_outdoors_n = N.outdoors
	T.set_outdoors(OUTDOORS_NO)
	N.set_outdoors(OUTDOORS_NO)
	smoothing_drain()
	var/list/dark = client_flat_light_rgb(T)
	var/dark_level = T.get_lumcount()
	var/datum/simple_sun/sun = new
	sun.set_brightness(1)
	sun.color = "#FF8000"
	var/datum/planet_sunlight_handler/P = new(sun)
	P.update_sun()
	SSlighting.register_sunlight_z(T.z, P)
	for(var/turf/simulated/S as anything in list(T, N))
		rel_set(S, nameof(S.shandler), new /datum/sunlight_handler(S))
		S.shandler.manualInit()
	// Indoors with no opening near: no sun.
	TEST_ASSERT_NULL(T.sun_light(), "an indoor turf with no opening near takes no sun")
	smoothing_drain()
	TEST_ASSERT_EQUAL(json_encode(client_flat_light_rgb(T)), json_encode(dark), "and its floor is as dark as before")
	// Under the sky: the sun overhead, and the turf beside it in the opening's shade.
	T.set_outdoors(OUTDOORS_YES)
	T.shandler.sunlight_check()
	N.shandler.sunlight_check()
	TEST_ASSERT_EQUAL(T.shandler.sunlight, SUNLIGHT_OVERHEAD, "the turf under the sky has the sun overhead")
	TEST_ASSERT_EQUAL(N.shandler.sunlight, TRUE, "the indoor turf beside it is in the opening's shade")
	TEST_ASSERT(GLOB.lighting_smooth_dirty[T] && GLOB.lighting_smooth_dirty[N], "both wait to be sampled again")
	smoothing_drain()
	var/list/lit = client_flat_light_rgb(T)
	TEST_ASSERT(abs(lit[1] - min(1, dark[1] + P.red)) < 0.001 && abs(lit[2] - min(1, dark[2] + P.green)) < 0.001 && abs(lit[3] - min(1, dark[3] + P.blue)) < 0.001, "the outdoor floor takes the sun's colour and strength ([json_encode(lit)], sun [P.red],[P.green],[P.blue])")
	TEST_ASSERT(lit[1] > lit[3], "in the sun's own colour: orange, more red than blue")
	var/list/sample = smoothing_sample(T)
	for(var/c in 1 to 3)
		TEST_ASSERT(abs(sample[c] - lit[c]) < 0.001, "the corner layer samples the sun as the DM model works it out (channel [c]: [sample[c]] against [lit[c]])")
	var/list/shade_sun = N.sun_light()
	TEST_ASSERT(shade_sun && abs(shade_sun[1] - 0.6 * P.red) < 0.001, "the shaded turf takes 0.6 of the sun ([json_encode(shade_sun)])")
	var/list/shade = client_flat_light_rgb(N)
	TEST_ASSERT(shade[1] >= shade_sun[1] - 0.001, "and its floor is lit by it ([json_encode(shade)])")
	TEST_ASSERT(T.get_lumcount() > dark_level, "the gameplay light level sees the sun ([dark_level] -> [T.get_lumcount()])")
	TEST_ASSERT(smoothing_underlay_level(T) > 0, "the outdoor tile carries a gradient")
	// The sun dims: only its sunlit turfs are sampled again, and they take the new light.
	var/samples = GLOB.lighting_smooth_samples_taken
	sun.set_brightness(0.25)
	P.update_sun()
	TEST_ASSERT_EQUAL(length(GLOB.lighting_smooth_dirty), 2, "a sun change dirties its two sunlit turfs, nothing else")
	smoothing_drain()
	TEST_ASSERT_EQUAL(GLOB.lighting_smooth_samples_taken - samples, 2, "and samples just those")
	var/list/dim = client_flat_light_rgb(T)
	TEST_ASSERT(dim[1] < lit[1], "the dimmer sun relights the floor ([lit[1]] -> [dim[1]])")
	sample = smoothing_sample(T)
	TEST_ASSERT(abs(sample[1] - dim[1]) < 0.001, "and the corner layer follows it")
	// Back indoors: the sun leaves.
	T.set_outdoors(OUTDOORS_NO)
	T.shandler.sunlight_check()
	N.shandler.sunlight_check()
	smoothing_drain()
	TEST_ASSERT_NULL(T.sun_light(), "indoors again, no sun")
	TEST_ASSERT_EQUAL(length(P.sunlit), 0, "and its sun holds no sunlit turf")
	for(var/turf/simulated/S as anything in list(T, N))
		var/datum/sunlight_handler/H = S.shandler
		rel_clear(S, nameof(S.shandler))
		qdel(H)
	T.set_outdoors(old_outdoors_t)
	N.set_outdoors(old_outdoors_n)

/// A gradient underlay with an empty icon_state takes its holder's: on a turf whose own icon_state is a state of the lighting icon (every dark floor is "dark") the tile drew that
/// state, a flat tile of its north-east corner's colour with a hard edge against its neighbours, instead of the corner gradient. The gradient state is a name, so no turf can swap it.
/datum/unit_test/lighting_smoothing_gradient_state_is_named

/datum/unit_test/lighting_smoothing_gradient_state_is_named/Run()
	smoothing_keep_screens(src)
	TEST_ASSERT(length(LIGHTING_SMOOTH_GRADIENT_STATE), "the gradient state has a name (an empty one is the holder's icon_state)")
	TEST_ASSERT(LIGHTING_SMOOTH_GRADIENT_STATE in icon_states(LIGHTING_ICON), "the lighting icon has the gradient state")
	// No turf type is drawn from a state the gradient underlay could be swapped for by naming it.
	for(var/turf_type in subtypesof(/turf))
		var/turf/proto = turf_type
		TEST_ASSERT(initial(proto.icon_state) != LIGHTING_SMOOTH_GRADIENT_STATE, "[turf_type] has the icon_state of the gradient state")
	// A lit floor whose icon_state is each state of the lighting icon still carries the gradient underlay, by name.
	var/turf/T = run_loc_floor_bottom_left
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	TEST_ASSERT_NOTNULL(L, "a light to light the floor")
	var/turf/N = locate(T.x + 1, T.y, T.z)
	var/states_checked = 0
	for(var/state in icon_states(LIGHTING_ICON))
		set_var(N, nameof(N.icon_state), state)
		lighting_smooth_dirty_turf(N)
		smoothing_drain()
		var/mutable_appearance/MA = GLOB.lighting_smooth_underlays[N]
		if(!MA)
			continue
		states_checked++
		TEST_ASSERT_EQUAL(MA.icon_state, LIGHTING_SMOOTH_GRADIENT_STATE, "the gradient underlay on a floor of icon_state \"[state]\" is the gradient state by name")
		var/found = FALSE
		for(var/mutable_appearance/U as anything in N.lighting_underlays())
			if(U.icon_state == LIGHTING_SMOOTH_GRADIENT_STATE)
				found = TRUE
		TEST_ASSERT(found, "the floor of icon_state \"[state]\" shows the gradient state among its underlays")
	TEST_ASSERT(states_checked > 3, "the lit floor was checked against the lighting icon's own state names ([states_checked])")

/// A cell keeps its identity when a staff delete or breach replaces it.
/// Its lighting must agree with the current turf, including unchanged RGB.
/datum/unit_test/lighting_smoothing_replacement

/datum/unit_test/lighting_smoothing_replacement/Run()
	client_glow_counters_restore()
	smoothing_keep_screens(src)
	var/turf/T = run_loc_floor_bottom_left
	var/original = T.type
	atmos_test_snapshot_air_around(T)
	defer_cleanup(T, TYPE_PROC_REF(/turf, ChangeTurf), original)
	allocate(/obj/machinery/light, get_step(T, EAST))
	smoothing_drain()
	var/mutable_appearance/current = GLOB.lighting_smooth_underlays[T]
	TEST_ASSERT(current && (current in T.underlays), "the floor starts lit")
	T = T.ChangeTurf(original)
	TEST_ASSERT(current in T.underlays, "an equally lit successor keeps its gradient")
	var/turf/space/S = T.ChangeTurf(world.turf)
	TEST_ASSERT(istype(S), "staff delete leaves space on the test deck")
	var/mutable_appearance/white = CACHED_FAST(client_glow_white_tiles, "[PLANE_LIGHTING]")
	TEST_ASSERT(white in S.underlays, "a breach inside the dynamic room has a white mask")
	TEST_ASSERT(!(current in S.underlays), "space drops the old gradient")
	T = S.ChangeTurf(original)
	TEST_ASSERT(current in T.underlays, "same-tick repair retains the previous sample")
	S = T.ChangeTurf(world.turf)
	S.toggle_transit(NORTH)
	TEST_ASSERT(white in S.underlays, "transit keeps its white mask")
	S.toggle_transit(0)
	TEST_ASSERT(white in S.underlays, "returning to dust keeps its white mask")
	smoothing_drain()
	TEST_ASSERT(!smoothing_sample(S), "space has no dynamic corner sample")
	TEST_ASSERT(!GLOB.lighting_smooth_underlays[S], "sampling retires the old gradient")
	T = S.ChangeTurf(original)
	smoothing_drain()
	TEST_ASSERT(!(white in T.underlays), "the repaired floor is dynamic")
	TEST_ASSERT(GLOB.lighting_smooth_underlays[T] in T.underlays, "the repaired floor receives its light again")
