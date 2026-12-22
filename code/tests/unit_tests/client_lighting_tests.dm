// Client lighting (code/content/lighting/client_glow.dm): a light is its reach in the corner layer.

/// A lit fixture has a reach in the corner layer, measured from its turf, with a strength; its floor is shown to BYOND (the lighting plane does the darkness); and a
/// deleted light leaves the corner layer and the chunk index.
/datum/unit_test/client_lighting_light_reaches

/datum/unit_test/client_lighting_light_reaches/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	var/start = REALTIMEOFDAY
	SSlighting.light_step(0, TRUE)
	var/step_ms = (REALTIMEOFDAY - start) * 100
	var/datum/light_source/S = L.light
	TEST_ASSERT_NOTNULL(S, "the fixture has a light source")
	TEST_ASSERT_NOTNULL(S.glow_reach_key, "the light has a reach")
	TEST_ASSERT_EQUAL(S.glow_reach_origin, get_turf(L), "measured from the light's turf")
	TEST_ASSERT(S.glow_alpha > 0, "the light has a strength (alpha [S.glow_alpha])")
	TEST_ASSERT(S.glow_reach["0,0"], "its own turf is in its reach")
	TEST_ASSERT(S in lighting_smooth_lights(), "it is indexed as a glowing light")
	TEST_ASSERT_EQUAL(T.luminosity, 1, "the dynamic floor is shown to BYOND")
	log_test("CLIENT LIGHTING: one light step with a new fixture took [step_ms] ms ([length(lighting_smooth_lights())] glowing lights)")
	var/normal = glow_of(L).color
	var/stock = L.stock_bulb
	var/wear = L.switchcount
	L.set_alert_fire()
	TEST_ASSERT_EQUAL(glow_of(L).color, "#FF3030", "alarm changes emitted light")
	L.reset_alert()
	TEST_ASSERT_EQUAL(glow_of(L).color, normal, "alarm reset restores the fixture color")
	TEST_ASSERT_EQUAL(L.overlay_color, normal, "overlay follows the restored glow")
	TEST_ASSERT_EQUAL(L.stock_bulb, stock, "alert reset does not construct a bulb")
	TEST_ASSERT_EQUAL(L.switchcount, wear, "an alert color change does not cycle power")
	qdel(L)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT_NULL(S.glow_reach_key, "a deleted light's reach is gone")
	TEST_ASSERT_EQUAL(S.glow_alpha, 0, "and its strength")
	TEST_ASSERT(!(S in lighting_smooth_lights()), "and it is in no chunk")

/// The alpha of a GetPixel() colour.
/proc/client_lighting_test_alpha(color as text) as num
	return length(color) >= 9 ? text2num(copytext(color, 8, 10), 16) : 255

/// A light's reach stops at a wall: an opaque blocker east of the light keeps the floor behind it dark, and the reach is
/// rebuilt when the blocker comes and goes (a door closing and opening), and when the light moves.
/datum/unit_test/client_lighting_shadows

/datum/unit_test/client_lighting_shadows/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/turf/east1 = locate(T.x + 1, T.y, T.z)
	var/turf/east2 = locate(T.x + 2, T.y, T.z)
	var/turf/north1 = locate(T.x, T.y + 1, T.z)
	TEST_ASSERT(east1 && east2 && north1 && !east1.directional_opacity && !east2.directional_opacity && !north1.directional_opacity, "the test floor has clear turfs east and north")
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = L.light
	TEST_ASSERT(S?.glow_reach_key, "the light has a reach")
	TEST_ASSERT(S.glow_reach["2,0"], "the open floor two tiles east is lit")
	var/builds = GLOB.client_glow_reach_builds
	var/obj/structure/sight_test_blocker/B = allocate(/obj/structure/sight_test_blocker, east1)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(GLOB.client_glow_reach_builds > builds, "closing the blocker rebuilt the reach")
	TEST_ASSERT(S.glow_reach["1,0"], "the blocker's face is lit")
	TEST_ASSERT(!S.glow_reach["2,0"], "the floor behind the blocker is in shadow")
	builds = GLOB.client_glow_reach_builds
	qdel(B)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(GLOB.client_glow_reach_builds > builds, "opening it rebuilt the reach")
	TEST_ASSERT(S.glow_reach["2,0"], "the floor behind is lit again")
	builds = GLOB.client_glow_reach_builds
	L.forceMove(north1)
	SSlighting.light_step(0, TRUE)
	S = L.light
	TEST_ASSERT_EQUAL(S?.glow_reach_origin, north1, "the reach followed the moved light")
	TEST_ASSERT(GLOB.client_glow_reach_builds > builds, "the moved light rebuilt its reach")
	log_test("CLIENT SHADOWS: [GLOB.client_glow_reach_builds] reach builds, [GLOB.client_glow_reconsiders] opacity-triggered redraws")

/// The lighting step drops a deleted light source left in its queue instead of spinning on it (a caller once re-queued
/// spent sources, and light_step() stepped back over the same entry forever).
/datum/unit_test/light_step_drops_deleted_sources

/datum/unit_test/light_step_drops_deleted_sources/Run()
	var/obj/machinery/light/L = allocate(/obj/machinery/light, run_loc_floor_bottom_left)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = L.light
	TEST_ASSERT_NOTNULL(S, "the fixture has a light source")
	qdel(S)
	TEST_ASSERT(QDELETED(S), "the source is deleted")
	SSlighting.queue_source(S)
	SSlighting.queue_source(S)
	SSlighting.light_step(0, TRUE) // must return
	TEST_ASSERT(!(S in SSlighting.sources_queue), "the deleted source left the queue")

/// A lum band watched on a floor under client lighting moves when a light comes on beside it and when it goes again (the
/// reach rebuild reports the watched turfs it covers).
/datum/unit_test/client_lighting_lum_watch

/datum/unit_test/client_lighting_lum_watch/Run()
	var/turf/T = run_loc_floor_bottom_left
	SSlighting.light_step(0, TRUE)
	var/list/levels = list(0.6)
	var/dark_band = watched(T, WATCH_LUM, levels)
	SSwatched.arm_pending(0)
	TEST_ASSERT(watched_armed(T, WATCH_LUM, levels), "the read armed a lum band under client lighting")
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	SSwatched.arm_pending(0)
	var/list/rows = SSwatched.lum_rows(T)
	var/list/row = rows[jointext(levels, ",")]
	TEST_ASSERT(T.get_lumcount() > 0.6, "the fixture lights its floor ([T.get_lumcount()])")
	TEST_ASSERT(row[2] != dark_band, "the band moved when the light came on (band [row[2]], dark [dark_band])")
	qdel(L)
	SSlighting.light_step(0, TRUE)
	SSwatched.arm_pending(0)
	row = SSwatched.lum_rows(T)[jointext(levels, ",")]
	TEST_ASSERT_EQUAL(row[2], watched_band(T.get_lumcount(), levels), "the band follows the level once the light is gone")
	SSlighting.light_step(0, TRUE)

/// Marks every client lighting counter a test may move, so teardown restores them.
/datum/unit_test/proc/client_glow_counters_restore() as null
	for(var/counter in list(nameof(GLOB.client_glow_trace_lines), nameof(GLOB.client_glow_flushes), nameof(GLOB.client_glow_flush_changes), nameof(GLOB.client_glow_reconsiders), nameof(GLOB.client_glow_reach_builds), nameof(GLOB.client_flat_light_refreshes), nameof(GLOB.client_flat_light_recolours), nameof(GLOB.client_flat_light_makes)))
		set_global(counter, GLOB.get_var_by_name(counter))

// ---- the screen (client_lighting_screen.dm) ----

/// The dark base: every client's screen holds a black base on the lighting plane, under the floor light (an unlit turf would otherwise
/// multiply by nothing and show fully bright), and a turf outside dynamic lighting carries a white tile over it.
/datum/unit_test/client_lighting_dark_base

/datum/unit_test/client_lighting_dark_base/Run()
	for(var/screen_var in list(nameof(GLOB.client_glow_base), nameof(GLOB.client_walls_plane_master), nameof(GLOB.client_spread_plane_master), nameof(GLOB.client_visible_plane_master), nameof(GLOB.client_glow_spread_relay), nameof(GLOB.client_floor_plane_master), nameof(GLOB.client_flat_plane_master)))
		defer_cleanup(null, GLOBAL_PROC_REF(rel_set), GLOB, screen_var, GLOB.get_var_by_name(screen_var)) // the shared screen objects are made on first use; teardown restores
	var/turf/fixed
	for(var/turf/T as anything in block(locate(1, 1, 1), locate(world.maxx, world.maxy, world.maxz)))
		if(!T.has_dynamic_lighting())
			fixed = T
			break
	TEST_ASSERT_EQUAL(client_glow_screen_state(null), CLIENT_GLOW_SCREEN_BASE, "with the lighting system up a client is shown the lighting screen")
	var/list/screen = client_glow_screen(client_glow_screen_state(null))
	TEST_ASSERT(GLOB.client_glow_base in screen, "client lighting: the screen holds the black base")
	TEST_ASSERT(GLOB.client_glow_spread_relay in screen, "client lighting: the screen holds the spread relay")
	TEST_ASSERT_EQUAL(GLOB.client_glow_spread_relay.screen_loc, "1,1", "the relay stands at 1,1: at CENTER it draws shifted")
	TEST_ASSERT_EQUAL(length(GLOB.client_spread_plane_master.filters), 5, "the spread plane is cut to what the client sees, loses opaque tiles, is bloomed, has its coverage raised and is limited to opaque tiles")
	TEST_ASSERT(GLOB.client_floor_plane_master in screen, "client lighting: the screen holds the floor plane's master")
	var/atom/movable/screen/plane_master/lighting/lit_master = new
	client_glow_master_compose(lit_master)
	TEST_ASSERT_EQUAL(length(lit_master.filters), 5, "the lighting master keeps its two emissive masks, adds the floor plane and the spread and lays the flat plane over them")
	TEST_ASSERT(GLOB.client_flat_plane_master in screen, "client lighting: the screen holds the flat plane's master")
	QDEL_NULL(lit_master)
	var/turf/wall_tile = run_loc_floor_bottom_left
	var/old_opacity_dirs = wall_tile.directional_opacity
	set_global(nameof(GLOB.lighting_smooth_wall_kept), GLOB.lighting_smooth_wall_kept.Copy()) // the turf that stops blocking is filed there; teardown restores
	wall_tile.directional_opacity = ALL_CARDINALS
	wall_tile.client_glow_wall_sync()
	TEST_ASSERT(client_walls_tile() in wall_tile.underlays, "an opaque turf is on the walls plane")
	wall_tile.directional_opacity = NONE
	wall_tile.client_glow_wall_sync()
	TEST_ASSERT(client_walls_tile() in wall_tile.underlays, "a turf that stops blocking keeps its walls tile until its floor gradient is drawn: it is never unlit between the two")
	for(var/counter in list(nameof(GLOB.lighting_smooth_redraws), nameof(GLOB.lighting_smooth_applied), nameof(GLOB.lighting_smooth_rust_ms), nameof(GLOB.lighting_smooth_apply_ms)))
		set_global(counter, GLOB.get_var_by_name(counter)) // the draw counts itself; teardown restores
	corner_layer_queue(list(wall_tile))
	lighting_smooth_draw_batch(LIGHTING_SMOOTH_RENDERS_MAX) // what lighting_smooth_step() does for a redraw it reaches
	client_glow_wall_release(wall_tile)
	TEST_ASSERT(!(client_walls_tile() in wall_tile.underlays), "a clear turf is not on the walls plane once its gradient is drawn")
	wall_tile.directional_opacity = old_opacity_dirs
	for(var/area/shown_area in world)
		TEST_ASSERT(shown_area.client_visible_shown, "client lighting: [shown_area.type] draws the visibility tile")
		break
	TEST_ASSERT((GLOB.client_visible_plane_master in screen) && (GLOB.client_walls_plane_master in screen) && (GLOB.client_spread_plane_master in screen), "client lighting: the screen holds the hidden planes")
	var/atom/movable/screen/client_glow_base/B = GLOB.client_glow_base
	TEST_ASSERT_EQUAL(B.plane, PLANE_LIGHTING, "the base is on the lighting plane")
	TEST_ASSERT_EQUAL(B.color, "#000000", "the base is black")
	TEST_ASSERT_EQUAL((CLIENT_GLOW_LAYER < BACKGROUND_LAYER && CLIENT_GLOW_LAYER > 0), TRUE, "the gradients are on an ordinary layer, drawn over the screen base")
	var/mutable_appearance/white = CACHED_FAST(client_glow_white_tiles, "[PLANE_LIGHTING]")
	TEST_ASSERT(white.layer < BACKGROUND_LAYER, "a white tile sits over the base")
	TEST_ASSERT(!(white in run_loc_floor_bottom_left.underlays), "a dynamic floor has no white tile")
	if(fixed)
		var/area/FA = fixed.loc
		TEST_ASSERT((white in fixed.underlays) || client_glow_area_white(FA) == white, "a turf outside dynamic lighting ([fixed.type] in [FA.type]) carries a white tile, its own or its area's")
	log_test("CLIENT DARK BASE: [client_glow_whites_set()] area(s) and turf(s) outside dynamic lighting carry a white tile")

/// Every hidden master the lighting composition reads must be drawn: the base plane master starts at alpha 0, which renders an empty target.
/datum/unit_test/client_lighting_masters_opaque

/datum/unit_test/client_lighting_masters_opaque/Run()
	for(var/path in list(/atom/movable/screen/plane_master/client_visible, /atom/movable/screen/plane_master/client_walls, /atom/movable/screen/plane_master/client_spread, /atom/movable/screen/plane_master/client_floor))
		var/atom/movable/screen/plane_master/M = new path
		TEST_ASSERT_EQUAL(M.alpha, 255, "[path]: a hidden render target at alpha 0 is empty")
		qdel(M)
	return TRUE

/// A big character is lit as the turf it stands on: it carries a flat light whose grey is that turf's level, so does a normal-sized one,
/// the grey follows a light coming and going and the character moving, and changing size keeps it (the rule is "a character", not a size).
/datum/unit_test/client_flat_light_big_mob

/datum/unit_test/client_flat_light_big_mob/Run()
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/turf/east = locate(T.x + 12, T.y, T.z)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/small = allocate(/mob/living/carbon/human, T)
	SSlighting.light_step(0, TRUE)
	H.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	small.update_transform(TRUE)
	TEST_ASSERT_NOTNULL(H.flat_light, "a double-size character has a flat light")
	TEST_ASSERT_NOTNULL(small.flat_light, "so does a normal-size character: every character is flat-lit")
	TEST_ASSERT_EQUAL(H.flat_light.plane, PLANE_CLIENT_FLAT, "the flat light is on the flat plane, laid over the floor's light and the wall spread instead of being added to by them")
	TEST_ASSERT(H.plane < PLANE_LIGHTING, "a character is drawn under the lighting plane's multiplication ([H.plane])")
	TEST_ASSERT(!(H.appearance_flags & PLANE_MASTER), "a character is not a plane master")
	TEST_ASSERT(H.flat_light.layer > CLIENT_GLOW_LAYER, "it is drawn above the floor's gradients")
	TEST_ASSERT_EQUAL(H.flat_light.render_source, H.render_target, "it copies the atom's own sprite")
	TEST_ASSERT(registry_has(REGISTRY_CLIENT_FLAT_LIT, H) && registry_has(REGISTRY_CLIENT_FLAT_LIT, small), "both characters are registered")
	var/dark_key = H.flat_light.lit_key
	TEST_ASSERT_EQUAL(dark_key, client_flat_light_key(client_flat_light_rgb(T)), "its colour is the light its turf is drawn with")
	// A light on the turf lifts the colour without anything asking the atom.
	allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(H.flat_light.lit_key > dark_key, "a light on its turf raises its colour ([dark_key] -> [H.flat_light.lit_key])")
	TEST_ASSERT_EQUAL(H.flat_light.lit_key, client_flat_light_key(client_flat_light_rgb(T)), "and the colour is the turf's again")
	// Moving to an unlit turf follows the turf.
	if(east && !east.directional_opacity)
		H.forceMove(east)
		client_flat_light_update(H) // the moved notice does this in play; the test clock does not deliver it here
		TEST_ASSERT_EQUAL(H.flat_light.lit_key, client_flat_light_key(client_flat_light_rgb(east)), "after a move it takes the new turf's light")
	var/recolours = GLOB.client_flat_light_recolours
	client_flat_light_update(H)
	TEST_ASSERT_EQUAL(GLOB.client_flat_light_recolours, recolours, "an unchanged level rewrites nothing")
	log_test("CLIENT FLAT LIGHT: [GLOB.client_flat_light_makes] made, [GLOB.client_flat_light_recolours] recolours")
	// Shrinking it back keeps the flat light: size does not decide.
	H.resize(1, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT_NOTNULL(H.flat_light, "back to normal size: it keeps its flat light")
	TEST_ASSERT(registry_has(REGISTRY_CLIENT_FLAT_LIT, H), "and stays registered")
	H.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT_NOTNULL(H.flat_light, "big again: it still has one")

/// Every character is flat-lit, whatever its size: a 32 px character and a 32 px simple mob take the path a double-size one does, from the moment
/// they are made (no resize or transform call first), on the same plane, layer and flags, with the same colour on the same turf. What a character
/// holds is part of its sprite (no flat light of its own); an item on the floor keeps the floor's gradient. Inside a container a character has
/// no flat light; out on a turf again it has one back (the moved notice).
/datum/unit_test/client_flat_light_any_size

/datum/unit_test/client_flat_light_any_size/Run()
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/big = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/small = allocate(/mob/living/carbon/human, T)
	var/mob/living/simple_mob/animal/passive/mouse/mouse = allocate(/mob/living/simple_mob/animal/passive/mouse, T)
	var/obj/item/clothing/gloves/combat/loose = allocate(/obj/item/clothing/gloves/combat, T)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(client_flat_light_extent(small) <= WORLD_ICON_SIZE + 0.5, "the small character's sprite is one tile ([client_flat_light_extent(small)] px)")
	TEST_ASSERT(client_flat_light_extent(mouse) <= WORLD_ICON_SIZE + 0.5, "so is the mouse's ([client_flat_light_extent(mouse)] px)")
	TEST_ASSERT_NOTNULL(small.flat_light, "a 32 px character has a flat light as soon as it is made")
	TEST_ASSERT_NOTNULL(mouse.flat_light, "so does a 32 px simple mob")
	big.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT_NOTNULL(big.flat_light, "and the double-size character")
	for(var/mob/living/L as anything in list(small, mouse))
		var/atom/movable/client_flat_light/F = L.flat_light
		TEST_ASSERT_EQUAL(F.plane, PLANE_CLIENT_FLAT, "[L]: on the flat plane, not lit by the floor's gradient")
		TEST_ASSERT_EQUAL(F.plane, big.flat_light.plane, "[L]: the plane the big character's is on")
		TEST_ASSERT_EQUAL(F.layer, big.flat_light.layer, "[L]: at its layer")
		TEST_ASSERT_EQUAL(F.appearance_flags, big.flat_light.appearance_flags, "[L]: with its flags")
		TEST_ASSERT_EQUAL(F.render_source, L.render_target, "[L]: a copy of its own sprite")
		TEST_ASSERT_EQUAL(F.lit_key, big.flat_light.lit_key, "[L]: the same colour as the big character on the same turf")
		TEST_ASSERT(registry_has(REGISTRY_CLIENT_FLAT_LIT, L), "[L]: registered, so a light near it recolours it")
	// A light on the turf lifts all three the same way.
	allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/lit_key = client_flat_light_key(client_flat_light_rgb(T))
	TEST_ASSERT(lit_key > 0, "the turf is lit")
	TEST_ASSERT_EQUAL(small.flat_light.lit_key, lit_key, "the small character takes the turf's light")
	TEST_ASSERT_EQUAL(mouse.flat_light.lit_key, lit_key, "so does the mouse")
	TEST_ASSERT_EQUAL(big.flat_light.lit_key, lit_key, "and the big character")
	// Objects keep the floor's gradient.
	TEST_ASSERT_NULL(loose.flat_light, "an item on the floor has no flat light: it is lit by the floor's gradient")
	TEST_ASSERT(!client_flat_light_wanted(loose), "the rule is a character, not an object")
	// A held item is drawn as part of the character's sprite, which the silhouette copies: it has none of its own.
	if(small.put_in_hands(loose))
		client_flat_light_update(loose)
		TEST_ASSERT_NULL(loose.flat_light, "a held item has no flat light of its own: it is in its holder's silhouette")
	// Into a container and out again: none inside, back on the turf.
	var/obj/structure/closet/C = allocate(/obj/structure/closet, T)
	mouse.forceMove(C)
	client_flat_light_update(mouse) // the moved notice does this in play; the test clock does not deliver it here
	TEST_ASSERT_NULL(mouse.flat_light, "inside a closet: no flat light")
	TEST_ASSERT(!registry_has(REGISTRY_CLIENT_FLAT_LIT, mouse), "and not registered")
	mouse.forceMove(T)
	client_flat_light_update(mouse)
	TEST_ASSERT_NOTNULL(mouse.flat_light, "out on the turf again: the flat light is back")
	TEST_ASSERT_EQUAL(mouse.flat_light.lit_key, lit_key, "lit as the turf")
	log_test("FLAT LIGHT ANY SIZE: small [client_flat_light_extent(small)] px key [small.flat_light.lit_key], mouse [client_flat_light_extent(mouse)] px key [mouse.flat_light.lit_key], big [client_flat_light_extent(big)] px key [big.flat_light.lit_key]")
	SSlighting.light_step(0, TRUE)

/// A big character standing south of a wall: its sprite reaches over the wall tile, where the lighting master adds the wall spread. The silhouette was on the floor
/// plane, so the master added the spread on top of it there (and the spread, a relay of the floor plane, bloomed the silhouette into the walls): the part of the
/// sprite over the wall was lit twice, a hard line across the character at the tile edge. The silhouette is on a plane of its own that the master lays over the
/// floor and the spread, and the spread's relay does not carry it.
/datum/unit_test/client_flat_light_over_wall_spread

/datum/unit_test/client_flat_light_over_wall_spread/Run()
	for(var/screen_var in list(nameof(GLOB.client_glow_base), nameof(GLOB.client_walls_plane_master), nameof(GLOB.client_spread_plane_master), nameof(GLOB.client_visible_plane_master), nameof(GLOB.client_glow_spread_relay), nameof(GLOB.client_floor_plane_master), nameof(GLOB.client_flat_plane_master)))
		defer_cleanup(null, GLOBAL_PROC_REF(rel_set), GLOB, screen_var, GLOB.get_var_by_name(screen_var)) // the shared screen objects are made on first use; teardown restores
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	SSlighting.light_step(0, TRUE)
	H.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE) // twice a tile tall: its upper half is over the tile north of it
	var/atom/movable/client_flat_light/F = H.flat_light
	TEST_ASSERT_NOTNULL(F, "a double-size character has a flat light")
	// The spread is made from the floor plane: the silhouette must not be on it, or the spread blooms it into the walls and the master adds it twice.
	client_glow_screen_objects()
	TEST_ASSERT_EQUAL(GLOB.client_glow_spread_relay.render_source, CLIENT_FLOOR_RENDER_TARGET, "the wall spread is made from the floor plane")
	TEST_ASSERT_NOTEQUAL(F.plane, PLANE_CLIENT_FLOOR, "the silhouette is not on the floor plane the wall spread is made from")
	TEST_ASSERT_EQUAL(F.plane, PLANE_CLIENT_FLAT, "it is on the flat plane")
	TEST_ASSERT_NOTEQUAL(F.plane, PLANE_CLIENT_SPREAD, "nor on the spread plane")
	var/atom/movable/screen/plane_master/client_flat/flat_master = GLOB.client_flat_plane_master
	TEST_ASSERT(istype(flat_master), "the flat plane has a master")
	TEST_ASSERT_EQUAL(flat_master.plane, PLANE_CLIENT_FLAT, "on the flat plane")
	TEST_ASSERT(flat_master.appearance_flags & PLANE_MASTER, "as its plane master")
	TEST_ASSERT_EQUAL(flat_master.render_target, CLIENT_FLAT_RENDER_TARGET, "rendering to the flat target")
	TEST_ASSERT_EQUAL(findtext(flat_master.render_target, "*"), 1, "a hidden target: the silhouettes are drawn only through the lighting master")
	TEST_ASSERT_EQUAL(flat_master.alpha, 255, "a hidden render target at alpha 0 renders empty")
	TEST_ASSERT(flat_master in client_glow_screen(CLIENT_GLOW_SCREEN_BASE), "the client screen holds the flat master: without it the silhouettes would draw straight onto the world")
	// The master lays the flat plane over what it added (the floor, then the spread), with a normal blend: under the sprite the light is the silhouette's alone.
	var/atom/movable/screen/plane_master/lighting/lit_master = new
	client_glow_master_compose(lit_master)
	var/list/floor_add = lit_master.filter_data?["client_floor_add"]
	var/list/spread_add = lit_master.filter_data?["client_spread_add"]
	var/list/flat_over = lit_master.filter_data?["client_flat_over"]
	var/list/emissives = lit_master.filter_data?["emissives"]
	TEST_ASSERT_NOTNULL(floor_add, "the master adds the floor")
	TEST_ASSERT_NOTNULL(spread_add, "and the wall spread")
	TEST_ASSERT_NOTNULL(flat_over, "and lays the flat plane over them")
	TEST_ASSERT_EQUAL(flat_over["type"], "layer", "as a layer")
	TEST_ASSERT_EQUAL(flat_over["render_source"], CLIENT_FLAT_RENDER_TARGET, "from the flat plane's hidden target")
	TEST_ASSERT_EQUAL(flat_over["blend_mode"], BLEND_OVERLAY, "over, not added: the floor and the spread under a silhouette do not show through it")
	TEST_ASSERT(flat_over["priority"] > floor_add["priority"] && flat_over["priority"] > spread_add["priority"], "after the floor and the spread, so it covers both")
	if(emissives)
		TEST_ASSERT(flat_over["priority"] < emissives["priority"], "before the emissive masks, so those still punch through")
	QDEL_NULL(lit_master)
	log_test("FLAT OVER WALL SPREAD: flat plane [F.plane], filters floor [floor_add["priority"]] spread [spread_add["priority"]] flat [flat_over["priority"]]")

/// Everything drawn for a player's own character under client lighting, read as the planes and blend modes it really has: the character is
/// drawn once, under the lighting multiply, and the only thing of it on the flat plane is its flat light, which is a one-colour silhouette (the
/// colour matrix of the flat light itself, not the sprite's own colours). An overlay is a snapshot of the atom when it is added, so a flat light
/// recoloured after it was added left the character carrying an uncoloured copy of its own sprite, drawn on the plane that the lighting
/// master ADDS: a glow in the character's own colours over the character.
/datum/unit_test/client_self_drawn_once

/datum/unit_test/client_self_drawn_once/Run()
	for(var/screen_var in list(nameof(GLOB.client_glow_base), nameof(GLOB.client_walls_plane_master), nameof(GLOB.client_spread_plane_master), nameof(GLOB.client_visible_plane_master), nameof(GLOB.client_glow_spread_relay), nameof(GLOB.client_floor_plane_master), nameof(GLOB.client_flat_plane_master)))
		defer_cleanup(null, GLOBAL_PROC_REF(rel_set), GLOB, screen_var, GLOB.get_var_by_name(screen_var)) // the shared screen objects are made on first use; teardown restores
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	SSlighting.light_step(0, TRUE)
	H.resize(1.25, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE) // a size above 1: its sprite is a little bigger than a tile
	TEST_ASSERT_NOTNULL(H.flat_light, "a character a quarter taller than a tile carries a flat light")
	client_flat_light_self_check(H, "unlit floor")
	allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	client_flat_light_self_check(H, "lit floor")
	H.regenerate_icons()
	client_flat_light_self_check(H, "after a full redraw")
	// What the client's own screen adds: nothing of the character, and no relay of its plane.
	for(var/atom/movable/screen/S as anything in client_glow_screen(CLIENT_GLOW_SCREEN_BASE))
		TEST_ASSERT(S.render_source != H.render_target, "the client screen object [S.type] holds no copy of the character")

/// A colour as BYOND stores it (a matrix may come back as text), for comparing two.
/datum/unit_test/proc/client_flat_light_test_colour(color /*: text|list(num) */) as text
	var/image/probe = new
	probe.color = color
	return islist(probe.color) ? json_encode(probe.color) : "[probe.color]"

/datum/unit_test/proc/client_flat_light_self_check(mob/living/carbon/human/H, when as text) as null
	TEST_ASSERT(H.plane < PLANE_LIGHTING, "[when]: the character is drawn under the lighting plane (plane [H.plane])")
	TEST_ASSERT_NOTEQUAL(H.blend_mode, BLEND_ADD, "[when]: the character itself is not additive")
	var/want = client_flat_light_test_colour(H.flat_light.color)
	TEST_ASSERT(want != client_flat_light_test_colour(null), "[when]: the flat light has a colour of its own")
	var/silhouettes = 0
	var/list/lines = list()
	for(var/image/O as anything in H.overlays)
		lines += "plane [O.plane] blend [O.blend_mode] render_source [O.render_source] color [islist(O.color) ? json_encode(O.color) : O.color]"
		if(O.plane == PLANE_CLIENT_FLAT)
			silhouettes++
			TEST_ASSERT_EQUAL(O.render_source, H.render_target, "[when]: the only flat-plane overlay is the character's flat light")
			TEST_ASSERT_EQUAL(client_flat_light_test_colour(O.color), want, "[when]: the flat light the character carries has the flat light's colour: an uncoloured copy of the sprite is added over the light")
			continue
		TEST_ASSERT_NOTEQUAL(O.blend_mode, BLEND_ADD, "[when]: no additive overlay of the character (plane [O.plane])")
		TEST_ASSERT(O.plane == FLOAT_PLANE || O.plane < PLANE_LIGHTING || O.plane == PLANE_EMISSIVE, "[when]: an overlay on plane [O.plane] is neither under the lighting nor the emissive blocker")
		if(O.plane == PLANE_EMISSIVE)
			TEST_ASSERT_EQUAL(client_flat_light_test_colour(O.color), client_flat_light_test_colour(GLOB.em_block_color), "[when]: the emissive overlay is the blocker colour, not the sprite")
	TEST_ASSERT_EQUAL(silhouettes, 1, "[when]: exactly one flat light on the character, found [silhouettes]")
	log_test("SELF DRAWN ONCE ([when]): [lines.Join("; ")]")

// ---- the reach index, batched opacity, tracing

/// A light is indexed under every chunk its reach box overlaps, and under no other; it follows the light when it moves and leaves with it.
/datum/unit_test/client_glow_index_covers_reach_box

/datum/unit_test/client_glow_index_covers_reach_box/Run()
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/machinery/light/F = allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = F.light
	TEST_ASSERT_NOTNULL(S?.glow_chunk_box, "a glowing light is indexed")
	var/r = CLIENT_GLOW_RADIUS(S)
	var/list/box = glow_reach_box(T, r)
	var/expected = 0
	var/found = 0
	for(var/gx in -1 to world.maxx / CLIENT_GLOW_CHUNK + 1)
		for(var/gy in -1 to world.maxy / CLIENT_GLOW_CHUNK + 1)
			var/list/chunk_box = list(gx * CLIENT_GLOW_CHUNK + 1, gy * CLIENT_GLOW_CHUNK + 1, gx * CLIENT_GLOW_CHUNK + CLIENT_GLOW_CHUNK, gy * CLIENT_GLOW_CHUNK + CLIENT_GLOW_CHUNK)
			var/overlaps = !(chunk_box[3] < box[1] || chunk_box[1] > box[3] || chunk_box[4] < box[2] || chunk_box[2] > box[4]) && gx >= 0 && gy >= 0
			var/indexed = (S in GLOB.client_glow_chunks[client_glow_chunk_id(T.z, gx, gy)])
			if(overlaps)
				expected++
			if(indexed)
				found++
			TEST_ASSERT_EQUAL(!!indexed, !!overlaps, "the light is indexed under chunk [gx],[gy] exactly when its reach box [box[1]],[box[2]] to [box[3]],[box[4]] overlaps it")
	TEST_ASSERT_EQUAL(found, expected, "and under no other chunk")
	var/turf/far = locate(T.x + CLIENT_GLOW_CHUNK * 2, T.y, T.z)
	if(far)
		F.forceMove(far)
		SSlighting.light_step(0, TRUE)
		S = F.light
		var/list/moved_box = glow_reach_box(far, r)
		var/moved_found = 0
		for(var/key in GLOB.client_glow_chunks)
			if(S in GLOB.client_glow_chunks[key])
				moved_found++
		var/list/moved_chunks = glow_chunk_range(list(max(moved_box[1], 1), max(moved_box[2], 1), min(moved_box[3], world.maxx), min(moved_box[4], world.maxy))) // the index stays on the map
		TEST_ASSERT_EQUAL(moved_found, (moved_chunks[3] - moved_chunks[1] + 1) * (moved_chunks[4] - moved_chunks[2] + 1), "after a move the light is under the chunks of its new reach box only")
	var/datum/light_source/gone = S
	qdel(F)
	SSlighting.light_step(0, TRUE)
	for(var/key in GLOB.client_glow_chunks)
		TEST_ASSERT(!(gone in GLOB.client_glow_chunks[key]), "a light that stopped glowing is in no chunk ([key])")

/// Opacity changes are folded: any number of turfs changing near a light before the next lighting step recompute its reach once.
/datum/unit_test/client_glow_opacity_changes_batched

/datum/unit_test/client_glow_opacity_changes_batched/Run()
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/turf/east1 = locate(T.x + 1, T.y, T.z)
	var/turf/north1 = locate(T.x, T.y + 1, T.z)
	TEST_ASSERT(east1 && north1 && !east1.directional_opacity && !north1.directional_opacity, "the test floor has clear turfs east and north")
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = L.light
	TEST_ASSERT_NOTNULL(S?.glow_reach_key, "the light has a reach")
	var/reconsiders = GLOB.client_glow_reconsiders
	var/changes = GLOB.client_glow_flush_changes
	var/builds = GLOB.client_glow_reach_builds
	allocate(/obj/structure/sight_test_blocker, east1)
	allocate(/obj/structure/sight_test_blocker, north1)
	TEST_ASSERT(length(GLOB.client_glow_dirty_lights), "the light waits for the lighting step instead of redrawing at once")
	TEST_ASSERT_EQUAL(GLOB.client_glow_reconsiders, reconsiders, "nothing is redrawn before the step")
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(GLOB.client_glow_flush_changes >= changes + 2, "both turfs' changes were noted ([GLOB.client_glow_flush_changes - changes])")
	TEST_ASSERT_EQUAL(GLOB.client_glow_reconsiders, reconsiders + 1, "the light was redrawn once for the two changes")
	TEST_ASSERT_EQUAL(GLOB.client_glow_reach_builds, builds + 1, "and its reach was rebuilt once")
	TEST_ASSERT(S.glow_reach["1,0"] && S.glow_reach["0,1"], "each blocker's face is lit")
	TEST_ASSERT(!S.glow_reach["2,0"] && !S.glow_reach["0,2"], "the floor behind each blocker is in shadow")
	TEST_ASSERT(!length(GLOB.client_glow_dirty_lights), "the step left nothing waiting")
	SSlighting.light_step(0, TRUE)

/// Per-event diagnostics are written only while the lighting_trace flag is on: an opacity flush counts a trace line then, none otherwise.
/datum/unit_test/client_glow_trace_is_profiling_only

/datum/unit_test/client_glow_trace_is_profiling_only/Run()
	client_glow_counters_restore()
	var/was = CONFIG_GET(flag/lighting_trace)
	CONFIG_SET(flag/lighting_trace, FALSE)
	var/turf/T = run_loc_floor_bottom_left
	var/turf/east1 = locate(T.x + 1, T.y, T.z)
	var/turf/north1 = locate(T.x, T.y + 1, T.z)
	TEST_ASSERT(east1 && north1 && !east1.directional_opacity && !north1.directional_opacity, "the test floor has clear turfs east and north")
	allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/lines = GLOB.client_glow_trace_lines
	allocate(/obj/structure/sight_test_blocker, east1)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT_EQUAL(GLOB.client_glow_trace_lines, lines, "a flush writes no diagnostic line with tracing off")
	CONFIG_SET(flag/lighting_trace, TRUE)
	allocate(/obj/structure/sight_test_blocker, north1)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(GLOB.client_glow_trace_lines > lines, "a flush writes its diagnostic line with tracing on")
	CONFIG_SET(flag/lighting_trace, was)
	SSlighting.light_step(0, TRUE)

/// A flat-lit big atom is redone only for a light that reaches it: one beyond the light's reach box is left alone.
/datum/unit_test/client_flat_light_refresh_is_local

/datum/unit_test/client_flat_light_refresh_is_local/Run()
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/turf/far = locate(T.x + CLIENT_GLOW_MAX_RANGE * 2 + 6, T.y, T.z)
	TEST_ASSERT_NOTNULL(far, "a turf well clear of a light's reach exists")
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	SSlighting.light_step(0, TRUE)
	H.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT_NOTNULL(H.flat_light, "a double-size character has a flat light")
	var/refreshes = GLOB.client_flat_light_refreshes
	allocate(/obj/machinery/light, far)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT_EQUAL(GLOB.client_flat_light_refreshes, refreshes, "a light far from the big atom leaves it alone")
	allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	TEST_ASSERT(GLOB.client_flat_light_refreshes > refreshes, "a light on its turf redoes it")
	TEST_ASSERT_EQUAL(H.flat_light.lit_key, client_flat_light_key(client_flat_light_rgb(T)), "and its colour is its turf's drawn light")
	SSlighting.light_step(0, TRUE)

/// The light falloff the floor model uses (the flat lights and the corner layer) is the falloff of the light sprites: the profile table against the pixels of the shipped sprites.
/datum/unit_test/client_flat_light_profile

/datum/unit_test/client_flat_light_profile/Run()
	var/list/sprites = list("96" = 'icons/effects/light_overlays/light_96.dmi', "224" = 'icons/effects/light_overlays/light_224.dmi', "352" = 'icons/effects/light_overlays/light_352.dmi')
	for(var/size in list(96, 224, 352))
		var/icon/I = icon(sprites["[size]"], "light")
		var/centre = (size - 1) / 2
		for(var/step in 0 to 19) // the last sample is the rim pixel itself, which the model rounds to nothing
			var/f = step / 20
			var/px = clamp(round(centre + f * (size / 2 - 1)) + 1, 1, size)
			var/real = client_lighting_test_alpha(I.GetPixel(px, round(centre) + 1)) / 255
			var/model = client_flat_light_profile(f)
			TEST_ASSERT(abs(real - model) <= 0.07, "the [size] px glow at [f] of its half width draws [real], the model says [model]")
	TEST_ASSERT_EQUAL(client_flat_light_profile(1), 0, "nothing at the rim")
	TEST_ASSERT_EQUAL(client_flat_light_profile(0), 1, "full at the centre")

/// The plane and blend chain that lights a character, as the screen is built: the flat light replaces the gradients (same plane, above them), the floor plane is a hidden
/// target the lighting master ADDS over its black base, and what the silhouette holds is what the floor of its tile is drawn with, in colour, for every
/// character, normal size included (client_flat_light_any_size). A character in the dark is dark, in a light is lit, never brighter than the floor.
/datum/unit_test/client_flat_light_chain

/datum/unit_test/client_flat_light_chain/Run()
	for(var/screen_var in list(nameof(GLOB.client_glow_base), nameof(GLOB.client_walls_plane_master), nameof(GLOB.client_spread_plane_master), nameof(GLOB.client_visible_plane_master), nameof(GLOB.client_glow_spread_relay), nameof(GLOB.client_floor_plane_master), nameof(GLOB.client_flat_plane_master)))
		defer_cleanup(null, GLOBAL_PROC_REF(rel_set), GLOB, screen_var, GLOB.get_var_by_name(screen_var))
	client_glow_counters_restore()
	// The chain: floor plane master -> hidden target -> added by the lighting master over the base -> multiplied over the world.
	var/list/screen = client_glow_screen_objects()
	var/atom/movable/screen/plane_master/client_floor/floor_master = screen[6]
	TEST_ASSERT_EQUAL(floor_master.plane, PLANE_CLIENT_FLOOR, "the floor plane master is the floor plane")
	TEST_ASSERT(floor_master.appearance_flags & PLANE_MASTER, "it is a plane master")
	TEST_ASSERT_EQUAL(floor_master.render_target, CLIENT_FLOOR_RENDER_TARGET, "it renders only to a hidden target")
	var/atom/movable/screen/plane_master/lighting/lit_master = new
	client_glow_master_compose(lit_master)
	var/list/floor_add = lit_master.filter_data?["client_floor_add"]
	TEST_ASSERT_NOTNULL(floor_add, "the lighting master adds the floor plane, where the flat light draws")
	TEST_ASSERT_EQUAL(floor_add["render_source"], CLIENT_FLOOR_RENDER_TARGET, "from the floor plane's hidden target")
	TEST_ASSERT_EQUAL(floor_add["blend_mode"], BLEND_ADD, "added over the black base")
	var/list/spread = lit_master.filter_data?["client_spread_add"]
	TEST_ASSERT_NOTNULL(spread, "the lighting master adds the wall spread")
	TEST_ASSERT_EQUAL(spread["blend_mode"], BLEND_ADD, "the spread is added over the black base, not overlaid or multiplied")
	QDEL_NULL(lit_master)
	var/atom/movable/screen/client_glow_base/base = GLOB.client_glow_base
	TEST_ASSERT_EQUAL(base.color, "#000000", "the base the floor plane is added to is black")
	// The characters.
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/big = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/small = allocate(/mob/living/carbon/human, T)
	SSlighting.light_step(0, TRUE)
	big.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	small.update_transform(TRUE)
	TEST_ASSERT_NOTNULL(small.flat_light, "a normal-size character has a flat light too: it is lit as its turf, like the big one")
	TEST_ASSERT_EQUAL(small.flat_light.plane, big.flat_light.plane, "on the same plane as the big one's")
	var/atom/movable/client_flat_light/F = big.flat_light
	TEST_ASSERT_NOTNULL(F, "a big character has a flat light")
	TEST_ASSERT_EQUAL(F.plane, PLANE_CLIENT_FLAT, "the silhouette is on the flat plane, which the lighting master lays over the gradients and the wall spread it replaces")
	TEST_ASSERT(F.appearance_flags & RESET_COLOR, "the character's own colour does not tint it")
	TEST_ASSERT(F.appearance_flags & RESET_TRANSFORM, "nor its transform")
	TEST_ASSERT_EQUAL(F.mouse_opacity, MOUSE_OPACITY_TRANSPARENT, "it takes no clicks")
	// Dark: the dark floor is black and so is the character.
	var/list/dark = client_flat_light_rgb(T)
	TEST_ASSERT_EQUAL(dark[1] + dark[2] + dark[3], 0, "an unlit floor draws black")
	TEST_ASSERT_EQUAL(F.lit_key, 0, "so the big character in the dark is black: it does not glow")
	var/list/dark_matrix = client_flat_light_color(F.lit_key)
	TEST_ASSERT_EQUAL(dark_matrix[10] + dark_matrix[11] + dark_matrix[12], 0, "its colour matrix adds nothing")
	// A light: the floor under the character is drawn as the light's falloff times its strength, and the silhouette is that colour.
	var/obj/machinery/light/L = allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = L.light
	TEST_ASSERT_NOTNULL(S?.glow_reach_key, "the light glows")
	var/list/lit = client_flat_light_rgb(T)
	var/expect = min(1, client_flat_light_profile(0) * S.glow_alpha / 255)
	var/list/tint = istext(S.light_color) ? rgb2num(S.light_color) : list(255, 255, 255)
	TEST_ASSERT(abs(lit[1] - min(1, expect * tint[1] / 255)) < 0.001 && abs(lit[3] - min(1, expect * tint[3] / 255)) < 0.001, "on the light's own tile the floor is drawn at the light's strength, in its colour ([lit[1]],[lit[2]],[lit[3]])")
	TEST_ASSERT(lit[1] > 0, "a lit floor is lit")
	TEST_ASSERT_EQUAL(F.lit_key, client_flat_light_key(lit), "the silhouette is the floor's light")
	TEST_ASSERT(lit[1] <= 1 && lit[2] <= 1 && lit[3] <= 1, "never brighter than white")
	// Further from the light the floor, and the character with it, is dimmer; past the reach it is dark.
	var/turf/two = locate(T.x + 2, T.y, T.z)
	if(two && S.glow_reach["2,0"])
		var/list/farther = client_flat_light_rgb(two)
		TEST_ASSERT(farther[1] <= lit[1], "two tiles from the light is no brighter than under it")
	// A coloured light is a coloured floor, so a coloured silhouette.
	L.set_light_color("#FF0000")
	SSlighting.light_step(0, TRUE)
	var/list/red = client_flat_light_rgb(T)
	TEST_ASSERT(red[1] > 0 && red[2] == 0 && red[3] == 0, "a red light draws a red floor ([red[1]],[red[2]],[red[3]])")
	TEST_ASSERT_EQUAL(big.flat_light.lit_key, client_flat_light_key(red), "and the character takes the red")
	// Outside dynamic lighting the floor is a white tile: full light.
	for(var/turf/F2 as anything in block(locate(1, 1, T.z), locate(world.maxx, world.maxy, T.z)))
		if(!F2.has_dynamic_lighting())
			var/list/white = client_flat_light_rgb(F2)
			TEST_ASSERT_EQUAL(white[1] + white[2] + white[3], 3, "a floor outside dynamic lighting is fully lit")
			break
	SSlighting.light_step(0, TRUE)


/// A door beside a light: when the door opens with a viewer near, the light is marked near and its reach takes the floor behind the door in the very next
/// lighting step; shut again, the floor behind goes dark in the step after.
/datum/unit_test/client_glow_door_opens_in_one_step

/datum/unit_test/client_glow_door_opens_in_one_step/Run()
	draw_isolate()
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	var/turf/east1 = locate(T.x + 1, T.y, T.z)
	var/turf/east2 = locate(T.x + 2, T.y, T.z)
	TEST_ASSERT(east1 && east2 && !east1.directional_opacity && !east2.directional_opacity, "the test floor has clear turfs east")
	var/obj/machinery/door/airlock/D = allocate(/obj/machinery/door/airlock, east1)
	TEST_ASSERT(D.opacity, "the airlock starts shut and opaque")
	var/obj/machinery/light/F = allocate(/obj/machinery/light, T)
	gaze_view_set("test-viewer", T, null, world.view)
	SSlighting.light_step(0, TRUE)
	var/datum/light_source/S = F.light
	var/h = S.glow_key()
	TEST_ASSERT(!S.glow_reach["2,0"], "shut, the door keeps the floor behind it in shadow")
	var/shut_key = S.glow_reach_key
	var/reconsiders = GLOB.client_glow_reconsiders
	D.set_opacity(0)
	TEST_ASSERT(!D.opacity, "the door is open and clear")
	TEST_ASSERT_EQUAL(GLOB.client_glow_dirty_lights[h], CLIENT_GLOW_DIRTY_NEAR, "a light in a chunk a viewer holds is marked near")
	client_glow_reconsider_flush()
	TEST_ASSERT_EQUAL(GLOB.client_glow_reconsiders, reconsiders + 1, "the very next step redrew the light")
	TEST_ASSERT(S.glow_reach["2,0"], "the floor behind the open door is lit")
	TEST_ASSERT(S.glow_reach_key != shut_key, "the open reach has a key of its own")
	D.set_opacity(1)
	client_glow_reconsider_flush()
	TEST_ASSERT(!S.glow_reach["2,0"], "shut again, the floor behind is in shadow")
	TEST_ASSERT_EQUAL(S.glow_reach_key, shut_key, "and the reach is the shut one again")
	SSlighting.light_step(0, TRUE)

/// A light far from every viewer is marked far: it redraws after the ones near a viewer.
/datum/unit_test/client_glow_opacity_marks_near_first

/datum/unit_test/client_glow_opacity_marks_near_first/Run()
	draw_isolate()
	client_glow_counters_restore()
	var/turf/home = test_floor()
	var/turf/far = draw_chunks_from(home, 4)
	TEST_ASSERT(home && far, "the map has room")
	var/turf/home_east = locate(home.x + 1, home.y, home.z)
	var/turf/far_east = locate(far.x + 1, far.y, far.z)
	TEST_ASSERT(home_east && far_east && !home_east.directional_opacity && !far_east.directional_opacity, "clear turfs beside both lights")
	var/obj/machinery/light/near_light = allocate(/obj/machinery/light, home)
	var/obj/machinery/light/far_light = allocate(/obj/machinery/light, far)
	SSlighting.light_step(0, TRUE)
	gaze_view_set("test-viewer", home, null, world.view)
	allocate(/obj/structure/sight_test_blocker, far_east)
	allocate(/obj/structure/sight_test_blocker, home_east)
	TEST_ASSERT_EQUAL(GLOB.client_glow_dirty_lights[near_light.light.glow_key()], CLIENT_GLOW_DIRTY_NEAR, "the light beside the viewer is marked near")
	TEST_ASSERT_EQUAL(GLOB.client_glow_dirty_lights[far_light.light.glow_key()], CLIENT_GLOW_DIRTY_FAR, "the one nobody holds is marked far")
	var/reconsiders = GLOB.client_glow_reconsiders
	client_glow_reconsider_flush(TRUE)
	TEST_ASSERT_EQUAL(GLOB.client_glow_reconsiders, reconsiders + 2, "both were redrawn")
	SSlighting.light_step(0, TRUE)

/// The darksight overlay (a radial additive glow centred on the player) eases in by how dark the player's turf is: the light the floor is drawn with, not the gameplay
/// light level (which read a lit corridor dark and gave the player's own character a halo).
/datum/unit_test/client_darksight_follows_drawn_light

/datum/unit_test/client_darksight_follows_drawn_light/Run()
	set_global(nameof(GLOB.client_light_level_reads), GLOB.client_light_level_reads) // the drawn-light read counts itself; teardown restores the counter
	client_glow_counters_restore()
	var/turf/T = run_loc_floor_bottom_left
	SSlighting.light_step(0, TRUE)
	allocate(/obj/machinery/light, T)
	SSlighting.light_step(0, TRUE)
	var/list/rgb = client_flat_light_rgb(T)
	var/drawn = max(rgb[1], rgb[2], rgb[3])
	TEST_ASSERT(drawn > 0, "a light on the turf draws light on its floor")
	TEST_ASSERT_EQUAL(client_darksight_brightness(T), drawn, "the drawn light decides, not the gameplay level ([T.get_lumcount()])")
	log_test("CLIENT DARKSIGHT: drawn [drawn] against gameplay level [T.get_lumcount()]")

/// Night vision is none for a mob with no darksight, grows with see_in_dark, reaches no further than the view, adds at most DARKSIGHT_MAX_ALPHA and
/// fades out as the floor gets lighter.
/datum/unit_test/darksight_night_vision_curve

/datum/unit_test/darksight_night_vision_curve/Run()
	TEST_ASSERT_EQUAL(darksight_alpha(0, 1), 0, "no darksight, no night vision")
	var/human_alpha = darksight_alpha(DARKSIGHT_MIN_SIGHT, 1)
	TEST_ASSERT(human_alpha > 0 && human_alpha < darksight_alpha(4, 1), "the human default of 2 gets a dim hint, less than any stronger darksight ([human_alpha])")
	TEST_ASSERT_EQUAL(darksight_alpha(DARKSIGHT_MIN_SIGHT, 0), 0, "the human hint is none in a lit area")
	TEST_ASSERT_EQUAL(darksight_radius(DARKSIGHT_MIN_SIGHT, 7.5), DARKSIGHT_MIN_SIGHT + DARKSIGHT_SIGHT_EDGE, "the human hint reaches the outer edge of its 2nd tile")
	var/weak = darksight_alpha(4, 1)
	var/strong = darksight_alpha(7, 1)
	TEST_ASSERT(weak > 0 && strong > weak, "more see_in_dark is stronger ([weak] < [strong])")
	TEST_ASSERT(darksight_alpha(DARKSIGHT_FULL_SIGHT, 1) <= DARKSIGHT_MAX_ALPHA, "never over the cap")
	TEST_ASSERT_EQUAL(darksight_alpha(25, 1), DARKSIGHT_MAX_ALPHA, "a hyena's 25 is capped at full")
	TEST_ASSERT(DARKSIGHT_MAX_ALPHA <= 0.4, "dim: at most about 40%")
	TEST_ASSERT_EQUAL(darksight_alpha(8, 0), 0, "none in a lit area")
	TEST_ASSERT(darksight_alpha(8, 0.5) < darksight_alpha(8, 1), "it eases in with the dark")
	TEST_ASSERT_EQUAL(darksight_view_radius("15x15"), 7.5, "a text view is read as its half width")
	TEST_ASSERT_EQUAL(darksight_view_radius(7), 7.5, "a number view is a radius around the player")
	TEST_ASSERT(darksight_scale(4, 7.5) < darksight_scale(8, 7.5), "more sight, a wider disc")
	TEST_ASSERT_EQUAL(darksight_scale(25, 7.5), 1, "the disc stops at the view")
	TEST_ASSERT_EQUAL(darksight_radius(25, 7.5), 7.5, "never past the view")
	TEST_ASSERT(darksight_scale(5, 15) > darksight_scale(5, 7.5) || darksight_scale(5, 15) == darksight_scale(5, 7.5), "a bigger view never narrows it")

/// The overlay icon is a flat disc: no hot spot at the centre, and its tint is a grey rather than white.
/datum/unit_test/darksight_overlay_is_flat_and_grey

/datum/unit_test/darksight_overlay_is_flat_and_grey/Run()
	var/list/tint = rgb2num(DARKSIGHT_TINT)
	TEST_ASSERT(max(tint[1], tint[2], tint[3]) - min(tint[1], tint[2], tint[3]) <= 40, "the tint is desaturated")
	TEST_ASSERT(min(tint[1], tint[2], tint[3]) >= 100, "and not dark")
	var/icon/I = icon('icons/mob/darksight.dmi')
	TEST_ASSERT_EQUAL(I.Width(), 480, "the icon is 15 tiles wide")
	var/centre = I.GetPixel(240, 240)
	var/near = I.GetPixel(240, 240 + round(240 * DARKSIGHT_ICON_FLAT) - 4)
	TEST_ASSERT_EQUAL(centre, near, "a flat centre: no peak at the player's own tile")
	TEST_ASSERT(isnull(I.GetPixel(2, 2)) || I.GetPixel(2, 2) != centre, "the corner fades out")

/// The night-vision disc has no rim: along a radius of the icon its brightness never rises, never jumps between neighbouring pixels, eases out (the last stretch
/// before the rim is near black, as a smoothstep is, not the steep end of a linear ramp) and is nothing at the rim; and the disc is scaled so that rim is where
/// sight ends (half a tile past see_in_dark), for any see_in_dark, never past the view.
/datum/unit_test/darksight_fades_to_nothing_where_sight_ends

/datum/unit_test/darksight_fades_to_nothing_where_sight_ends/Run()
	var/icon/I = icon('icons/mob/darksight.dmi')
	var/list/levels = list()
	for(var/x in 241 to 480)
		var/pixel = I.GetPixel(x, 240)
		levels += isnull(pixel) ? 0 : rgb2num(pixel)[1]
	var/biggest_step = 0
	var/rises = 0
	for(var/i in 1 to length(levels) - 1)
		biggest_step = max(biggest_step, abs(levels[i] - levels[i + 1]))
		if(levels[i + 1] > levels[i])
			rises++
	log_test("DARKSIGHT PROFILE: centre [levels[1]], half way [levels[120]], 90% [levels[216]], 97% [levels[233]], rim [levels[240]], biggest step [biggest_step]")
	TEST_ASSERT(levels[1] >= 250, "full at the centre ([levels[1]])")
	TEST_ASSERT_EQUAL(rises, 0, "the brightness never rises towards the rim")
	TEST_ASSERT(biggest_step <= 4, "no edge: neighbouring pixels differ by at most 4 levels ([biggest_step])")
	TEST_ASSERT(levels[240] <= 1, "nothing at the rim ([levels[240]])")
	TEST_ASSERT(levels[216] <= 20, "eased out: at 90% of the radius it is under a twelfth of full ([levels[216]]); a linear fade from the flat centre would still be at 36")
	TEST_ASSERT(levels[120] >= 140, "and eased in: half way out it is still over half ([levels[120]])")

	for(var/sight in list(1, DARKSIGHT_MIN_SIGHT, 3, 4, 5, 6))
		var/radius = darksight_radius(sight, 7.5)
		TEST_ASSERT_EQUAL(radius, sight + DARKSIGHT_SIGHT_EDGE, "see_in_dark [sight]: the disc ends at the outer edge of the last tile seen")
		TEST_ASSERT_EQUAL(darksight_scale(sight, 7.5), radius / DARKSIGHT_ICON_RADIUS, "see_in_dark [sight]: the 480 px icon is scaled to that radius")
		TEST_ASSERT(darksight_radius(sight, 7.5) < darksight_radius(sight + 1, 7.5) || sight + 1 + DARKSIGHT_SIGHT_EDGE > 7.5, "see_in_dark [sight]: more sight, a wider disc")
	TEST_ASSERT_EQUAL(darksight_radius(0, 7.5), 0, "no see_in_dark, no disc")
	TEST_ASSERT_EQUAL(darksight_scale(7, 7.5), 1, "see_in_dark 7 fills a 15x15 view")
	TEST_ASSERT_EQUAL(darksight_radius(10, 12.5), 10 + DARKSIGHT_SIGHT_EDGE, "a wider view (a zoomed mech) lets more sight reach further")
	TEST_ASSERT_EQUAL(darksight_scale(25, 7.5), 1, "never past the view")

/// The reach key of a light on `S` whose sight is `seen`, built in DM from each turf's directional_opacity ("margin|dx,dy,...|blocked dx,dy,..."): the oracle the Rust sight
/// layer's keys (sight_view_keyed()) are held to.
/proc/test_glow_shape_key(turf/S, margin as num, list/seen) as text
	var/list/offsets = list()
	var/list/blocked = list()
	for(var/turf/T as anything in seen)
		if(T.directional_opacity == ALL_CARDINALS)
			blocked += T.x - S.x
			blocked += T.y - S.y
			continue
		offsets += T.x - S.x
		offsets += T.y - S.y
	return "[margin]|[jointext(offsets, ",")]|[jointext(blocked, ",")]"

/// The key the Rust sight layer builds with the turfs a light sees (sight_view_keyed()) is the key built in DM from the same turfs, with a blocker in the way.
/datum/unit_test/glow_shape_key_from_rust_matches_dm

/datum/unit_test/glow_shape_key_from_rust_matches_dm/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/structure/sight_test_blocker/B = allocate(/obj/structure/sight_test_blocker, locate(T.x + 2, T.y, T.z))
	SSsight.flush()
	for(var/range in list(1, 3, 6))
		var/margin = (range - 1) * 64
		var/list/keyed = sight_view_keyed(T, range, margin)
		var/list/plain = sight_view_turfs(T, range)
		TEST_ASSERT_EQUAL(length(keyed), length(plain) + 1, "the keyed view is the key and the turfs of the plain one (range [range])")
		var/key = keyed[1]
		keyed.Cut(1, 2)
		for(var/i in 1 to length(plain))
			TEST_ASSERT(keyed[i] == plain[i], "turf [i] is the same (range [range])")
		TEST_ASSERT_EQUAL(key, test_glow_shape_key(T, margin, plain), "the key is the one DM builds (range [range])")
	qdel(B)

/datum/unit_test/client_starlight_exposed_face

/datum/unit_test/client_starlight_exposed_face/Run()
	var/turf/edge_tile = get_step(get_step(run_loc_floor_bottom_left, NORTHEAST), NORTHEAST)
	var/turf/corner_tile = get_step(edge_tile, NORTH)
	var/turf/outside = get_step(edge_tile, EAST)
	var/old_path = outside.type
	var/mutable_appearance/white = CACHED_FAST(client_glow_white_tiles, "[PLANE_LIGHTING]")
	if(SSskybox.starlight_value() <= 0)
		return
	outside = outside.ChangeTurf(/turf/space)
	var/mutable_appearance/sky = CACHED_FAST(client_glow_white_tiles, "[PLANE_CLIENT_SPREAD]")
	var/area/region = outside.loc
	var/spreads = (sky in outside.underlays) || (sky in region.overlays)
	var/exposed = (white in edge_tile.underlays)
	var/leaked = (white in corner_tile.underlays)
	outside.ChangeTurf(old_path)
	TEST_ASSERT(spreads, "Visible vacuum feeds the same spread plane as a lamp")
	TEST_ASSERT(!exposed, "An adjacent wall must not bypass the visibility cut with a fullbright mask")
	TEST_ASSERT(!leaked, "Diagonal exposure cannot light an interior tile")
	TEST_ASSERT(!(white in edge_tile.underlays), "Sealing a breach removes its ambient lighting mask")
