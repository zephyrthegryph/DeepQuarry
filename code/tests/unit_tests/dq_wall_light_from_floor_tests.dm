// Walls lit from the floor (client_lighting_screen.dm): the corner gradients draw on the floor plane, the lighting master adds that plane, and the wall spread relays it
// (cut to what the viewer sees, bloomed, kept on opaque tiles).

/// The plane chain is wired: the gradients draw on the floor plane, the lighting master adds it, and the wall spread's relay sources it, cut to the viewer's sight first.
/datum/unit_test/dq_wall_spread_sources_the_floor_plane

/datum/unit_test/dq_wall_spread_sources_the_floor_plane/Run()
	set_global(nameof(GLOB.client_lighting), FALSE) // a failed run leaves the mode off for the next test
	dq_smoothing_keep_screens(src)
	client_glow_counters_restore()
	var/list/all = client_glow_screen_objects()
	var/atom/movable/screen/plane_master/client_floor/floor_master = all[6]
	TEST_ASSERT(istype(floor_master), "the screen objects carry the floor plane's master")
	TEST_ASSERT_EQUAL(floor_master.plane, PLANE_CLIENT_FLOOR, "on the floor plane")
	TEST_ASSERT(floor_master.appearance_flags & PLANE_MASTER, "as its plane master")
	TEST_ASSERT_EQUAL(floor_master.render_target, CLIENT_FLOOR_RENDER_TARGET, "rendering to the floor target")
	TEST_ASSERT_EQUAL(findtext(floor_master.render_target, "*"), 1, "a hidden target: the plane is drawn only through the lighting master and the spread")
	TEST_ASSERT_EQUAL(floor_master.alpha, 255, "a hidden render target at alpha 0 renders empty")
	TEST_ASSERT_EQUAL(GLOB.client_glow_spread_relay.render_source, CLIENT_FLOOR_RENDER_TARGET, "the wall spread relays the floor plane")
	TEST_ASSERT_EQUAL(client_glow_wall_light_source(), CLIENT_FLOOR_RENDER_TARGET, "the startup line names the floor plane")
	TEST_ASSERT_EQUAL(GLOB.client_glow_spread_relay.plane, PLANE_CLIENT_SPREAD, "the relay draws on the spread plane")
	// The spread plane: cut to what this client sees, opaque tiles out, bloomed, its coverage raised, then only the opaque tiles kept, in that order.
	var/list/order = list("client_spread_visible_cut", "client_spread_no_walls", "client_wall_spread", "client_wall_spread_gain", "client_walls_only")
	var/list/data = GLOB.client_spread_plane_master.filter_data
	var/last = -INFINITY
	for(var/name in order)
		var/list/filter = data?[name]
		TEST_ASSERT_NOTNULL(filter, "the spread plane has its [name] filter")
		TEST_ASSERT(filter["priority"] > last, "[name] runs after the filters before it")
		last = filter["priority"]
	TEST_ASSERT_EQUAL(data["client_spread_visible_cut"]["render_source"], CLIENT_VISIBLE_RENDER_TARGET, "the floor is cut to the turfs this viewer sees before it spreads")
	TEST_ASSERT_EQUAL(data["client_spread_no_walls"]["render_source"], CLIENT_WALLS_RENDER_TARGET, "the opaque tiles leave before the bloom")
	TEST_ASSERT_EQUAL(data["client_spread_no_walls"]["flags"], MASK_INVERSE, "as an inverse mask")
	TEST_ASSERT_EQUAL(data["client_walls_only"]["render_source"], CLIENT_WALLS_RENDER_TARGET, "and only the opaque tiles keep the bloom")
	// The bloom carries the floor's own colour half a tile into the wall (growth before the blur) at full strength, and the gain raises its coverage on alpha only: a face beside
	// fully lit floor reads at about the floor's brightness, never above it. A bloom tail alone (size 20, growth 4, alpha 160) left the face at a small fraction of the floor.
	var/list/bloom = data["client_wall_spread"]
	TEST_ASSERT_EQUAL(bloom["type"], "bloom", "the spread is a bloom")
	TEST_ASSERT_EQUAL(bloom["threshold"], "#000000", "every lit pixel spreads, however dim")
	TEST_ASSERT_EQUAL(bloom["offset"], CLIENT_GLOW_SPREAD_OFFSET, "the bloom grows by the spread offset")
	TEST_ASSERT(bloom["offset"] >= WORLD_ICON_SIZE / 2, "the floor's colour grows at least half a tile into the wall before the blur")
	TEST_ASSERT_EQUAL(bloom["size"], CLIENT_GLOW_SPREAD_SIZE, "and blurs by the spread size")
	TEST_ASSERT(bloom["offset"] + bloom["size"] <= WORLD_ICON_SIZE * 1.5, "the spread reaches about one wall tile, not through to the next")
	TEST_ASSERT_EQUAL(bloom["alpha"], 255, "the bloom adds at full strength")
	var/list/gain = data["client_wall_spread_gain"]
	TEST_ASSERT_EQUAL(gain["type"], "color", "the coverage gain is a colour matrix")
	var/list/m = gain["color"]
	TEST_ASSERT_EQUAL(length(m), 20, "a full RGBA matrix with its constant row")
	TEST_ASSERT_EQUAL(m[16], CLIENT_GLOW_SPREAD_GAIN, "alpha is raised by the gain")
	TEST_ASSERT(CLIENT_GLOW_SPREAD_GAIN > 1, "a gain above 1")
	for(var/i in 1 to 20)
		if(i == 16)
			continue
		var/identity = (i == 1 || i == 6 || i == 11) ? 1 : 0
		TEST_ASSERT_EQUAL(m[i], identity, "matrix entry [i] leaves colour alone: the face is never brighter than the floor it is lit from")
	TEST_ASSERT(findtext(client_glow_spread_describe(), "gain x[CLIENT_GLOW_SPREAD_GAIN]"), "the startup line names the spread parameters")
	// The lighting master adds the floor, then the spread.
	client_lighting_set(TRUE)
	var/atom/movable/screen/plane_master/lighting/lit_master = new
	client_glow_master_compose(lit_master)
	var/list/floor_add = lit_master.filter_data?["client_floor_add"]
	var/list/spread_add = lit_master.filter_data?["client_spread_add"]
	TEST_ASSERT_NOTNULL(floor_add, "the lighting master adds the floor plane")
	TEST_ASSERT_EQUAL(floor_add["render_source"], CLIENT_FLOOR_RENDER_TARGET, "from its hidden target")
	TEST_ASSERT_EQUAL(floor_add["blend_mode"], BLEND_ADD, "added over the black base")
	TEST_ASSERT_NOTNULL(spread_add, "and the wall spread")
	TEST_ASSERT(floor_add["priority"] < spread_add["priority"], "the floor first")
	TEST_ASSERT(spread_add["priority"] < 1, "both before the emissive masks, so those still punch through")
	QDEL_NULL(lit_master)
	TEST_ASSERT(floor_master in client_glow_screen(CLIENT_GLOW_SCREEN_BASE), "the client screen holds the floor master: without it the gradients would draw straight onto the world")
	TEST_ASSERT(GLOB.client_glow_spread_relay in client_glow_screen(CLIENT_GLOW_SCREEN_BASE), "the client screen holds the spread relay")
	// The gradients draw on the floor plane, never on the lighting plane.
	var/turf/T = run_loc_floor_bottom_left
	allocate(/obj/machinery/light, T)
	dq_smoothing_drain()
	TEST_ASSERT(length(GLOB.lighting_smooth_underlays) > 0, "the light drew gradients")
	for(var/turf/R as anything in GLOB.lighting_smooth_underlays)
		var/mutable_appearance/MA = GLOB.lighting_smooth_underlays[R]
		TEST_ASSERT_EQUAL(MA.plane, PLANE_CLIENT_FLOOR, "the gradient at [R.x],[R.y] draws on the floor plane")
	log_test("WALL LIGHT FROM FLOOR: [length(GLOB.lighting_smooth_underlays)] gradient(s) on the floor plane; spread filters [json_encode(order)]; [client_glow_spread_describe()]")
	client_lighting_set(FALSE)
	SSlighting.light_step(0, TRUE)
