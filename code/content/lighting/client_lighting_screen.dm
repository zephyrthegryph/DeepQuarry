// Client lighting, piece 4: the screen side, run by every client in client lighting mode.
//
// The dark base. The lighting plane master multiplies its plane over the world. BYOND shows every turf (luminosity 1) and the floor light
// adds onto the plane, so without a base an unlit turf multiplies by nothing (fully bright). So every client is shown a black base on the
// lighting plane, under the floor light (client_glow_screen()), and a turf outside dynamic lighting (space, a fullbright area) carries a
// white tile on the plane over the base (client_glow_white()), so it stays bright.
//
// The floor plane. The floor's light is the corner layer's gradient underlays (lighting_smoothing.dm), drawn on PLANE_CLIENT_FLOOR, a hidden render target. The lighting plane master
// adds that plane over its black base with a layer filter (client_glow_master_compose()): the same picture as the underlays drawn on the lighting plane itself.
//
// The flat plane. Characters' flat silhouettes (client_flat_light.dm) draw on PLANE_CLIENT_FLAT, a hidden render target the lighting master lays over everything it added
// (a normal blend, after the floor and the spread), so under a character the light is exactly the silhouette's colour. They used to draw on the floor plane above the
// gradients, which replaced the gradients but not the wall spread: where a big sprite stood over a wall tile (a tall character south of a wall) the master added the wall's
// spread on top of the silhouette, so the part of the sprite over the wall was lit twice and a hard line ran across it at the tile edge; and the spread bloomed the
// silhouette itself into the walls beside it.
//
// The wall spread. A second hidden plane, PLANE_CLIENT_SPREAD, holds a relay of the floor plane, cuts it to what this client sees (PLANE_CLIENT_VISIBLE: one white tile as every area's
// overlay; BYOND draws an area's overlays only on the turfs it shows this client, so the client builds its own visibility map), takes the opaque tiles out, blooms it about a tile and
// keeps only the opaque tiles (PLANE_CLIENT_WALLS, a white underlay on each opaque turf set on opacity changes), and the master adds that too: a wall is lit only from floor this client
// can see, so light never shows on the far side of a wall. The bloom grows the floor's colour half a tile into the wall and blurs the back half, and a colour matrix raises its
// coverage (alpha only, clamped) so the face reads at about the floor's brightness: a bloom tail alone left faces at a small fraction of the floor beside them.
//
// The floor chain was seen working in an isolated client rig. A relay must stand at screen_loc "1,1": at "CENTER" it draws shifted by about half a view.
// No server work when a player moves.
//

/// The plane of "turfs this client sees": renders only as the wall spread's alpha source.
/atom/movable/screen/plane_master/client_visible
	plane = PLANE_CLIENT_VISIBLE
	render_target = CLIENT_VISIBLE_RENDER_TARGET
	blend_mode = BLEND_OVERLAY
	alpha = 255 // the base plane master is alpha 0, and a hidden render target at alpha 0 renders empty: the world goes black (client rig)
	appearance_flags = PLANE_MASTER | NO_CLIENT_COLOR

/// The plane of opaque tiles: renders only as the wall spread's alpha source.
/atom/movable/screen/plane_master/client_walls
	plane = PLANE_CLIENT_WALLS
	render_target = CLIENT_WALLS_RENDER_TARGET
	blend_mode = BLEND_OVERLAY
	alpha = 255 // the base plane master is alpha 0, and a hidden render target at alpha 0 renders empty: the world goes black (client rig)
	appearance_flags = PLANE_MASTER | NO_CLIENT_COLOR

/// The floor plane: the corner gradient underlays, added to the lighting plane by its master's filter and relayed into the wall spread.
/atom/movable/screen/plane_master/client_floor
	plane = PLANE_CLIENT_FLOOR
	render_target = CLIENT_FLOOR_RENDER_TARGET
	blend_mode = BLEND_OVERLAY
	alpha = 255 // the base plane master is alpha 0, and a hidden render target at alpha 0 renders empty: the world goes black (client rig)
	appearance_flags = PLANE_MASTER | NO_CLIENT_COLOR

/// The flat silhouettes of characters, laid over the lighting plane by its master's filter after the floor and the spread (client_flat_light.dm).
/atom/movable/screen/plane_master/client_flat
	plane = PLANE_CLIENT_FLAT
	render_target = CLIENT_FLAT_RENDER_TARGET
	blend_mode = BLEND_OVERLAY
	alpha = 255 // the base plane master is alpha 0, and a hidden render target at alpha 0 renders empty: the world goes black (client rig)
	appearance_flags = PLANE_MASTER | NO_CLIENT_COLOR

/// The bloomed floor plane cut to what this client sees and to opaque tiles, added to the lighting plane by its master's filter.
/atom/movable/screen/plane_master/client_spread
	plane = PLANE_CLIENT_SPREAD
	render_target = CLIENT_SPREAD_RENDER_TARGET
	blend_mode = BLEND_OVERLAY
	alpha = 255 // the base plane master is alpha 0, and a hidden render target at alpha 0 renders empty: the world goes black (client rig)
	appearance_flags = PLANE_MASTER | NO_CLIENT_COLOR

/// The black base the floor light adds onto, on the lighting plane.
/atom/movable/screen/client_glow_base
	name = ""
	icon = 'icons/mob/screen_gen.dmi'
	icon_state = "flash"
	screen_loc = "WEST,SOUTH to EAST,NORTH"
	plane = PLANE_LIGHTING
	layer = BACKGROUND_LAYER + 21 // under the white tiles (CLIENT_GLOW_WHITE_LAYER)
	color = "#000"
	blend_mode = BLEND_OVERLAY
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT


/// The floor plane copied onto the spread plane. Its render_source is set when it is made (client_glow_screen_objects()): a render_source declared on the type stops
/// the native compiler (doc/rewrite/native_render_source_initializer_repro.md).
/atom/movable/screen/client_glow_spread_relay
	name = ""
	screen_loc = "1,1" // at "CENTER" a render_source relay draws shifted by about half a view (client rig)
	plane = PLANE_CLIENT_SPREAD
	layer = 1
	blend_mode = BLEND_OVERLAY
	appearance_flags = NONE
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT

/// The shared screen objects (a screen object may sit on many screens); made on first use.
GLOBAL_DATUM(client_glow_base, /atom/movable/screen/client_glow_base)
GLOBAL_DATUM(client_walls_plane_master, /atom/movable/screen/plane_master/client_walls)
GLOBAL_DATUM(client_spread_plane_master, /atom/movable/screen/plane_master/client_spread)
GLOBAL_DATUM(client_glow_spread_relay, /atom/movable/screen/client_glow_spread_relay)
GLOBAL_DATUM(client_visible_plane_master, /atom/movable/screen/plane_master/client_visible)
GLOBAL_DATUM(client_floor_plane_master, /atom/movable/screen/plane_master/client_floor)
GLOBAL_DATUM(client_flat_plane_master, /atom/movable/screen/plane_master/client_flat)

CAPABILITIES_PART(/datum/controller/global_vars, client_glow_screens)
	owns_one(nameof(client_glow_base), /atom/movable/screen/client_glow_base)
	owns_one(nameof(client_walls_plane_master), /atom/movable/screen/plane_master/client_walls)
	owns_one(nameof(client_spread_plane_master), /atom/movable/screen/plane_master/client_spread)
	owns_one(nameof(client_glow_spread_relay), /atom/movable/screen/client_glow_spread_relay)
	owns_one(nameof(client_visible_plane_master), /atom/movable/screen/plane_master/client_visible)
	owns_one(nameof(client_floor_plane_master), /atom/movable/screen/plane_master/client_floor)
	owns_one(nameof(client_flat_plane_master), /atom/movable/screen/plane_master/client_flat)

/client
	/// What this client's screen shows of client lighting now (CLIENT_GLOW_SCREEN_*).
	var/tmp/lighting_screen = CLIENT_GLOW_SCREEN_NONE as num

/// Every shared screen object: list(base, visibility master, walls master, spread master, spread relay, floor master, flat master).
/proc/client_glow_screen_objects() as /list /*returns: list(/atom/movable/screen)*/
	if(!GLOB.client_glow_base)
		rel_set(GLOB, nameof(GLOB.client_glow_base), new /atom/movable/screen/client_glow_base)
		rel_set(GLOB, nameof(GLOB.client_visible_plane_master), new /atom/movable/screen/plane_master/client_visible)
		rel_set(GLOB, nameof(GLOB.client_walls_plane_master), new /atom/movable/screen/plane_master/client_walls)
		rel_set(GLOB, nameof(GLOB.client_spread_plane_master), new /atom/movable/screen/plane_master/client_spread)
		rel_set(GLOB, nameof(GLOB.client_floor_plane_master), new /atom/movable/screen/plane_master/client_floor)
		rel_set(GLOB, nameof(GLOB.client_flat_plane_master), new /atom/movable/screen/plane_master/client_flat)
		var/atom/movable/screen/client_glow_spread_relay/S = new
		S.render_source = CLIENT_FLOOR_RENDER_TARGET // the wall spread's source: the floor this client sees (client_glow_wall_light_source())
		rel_set(GLOB, nameof(GLOB.client_glow_spread_relay), S)
		// The floor relayed into the spread is cut to what this client sees (so a wall is lit only from floor this viewer can see), then without the opaque tiles (a soft edge
		// of a few pixels on the far side of a wall is enough for the bloom to light the whole wall), then bloomed about a tile and kept only on the opaque tiles.
		GLOB.client_spread_plane_master.add_filter("client_spread_visible_cut", 1, list(type = "alpha", render_source = CLIENT_VISIBLE_RENDER_TARGET))
		GLOB.client_spread_plane_master.add_filter("client_spread_no_walls", 2, list(type = "alpha", render_source = CLIENT_WALLS_RENDER_TARGET, flags = MASK_INVERSE))
		GLOB.client_spread_plane_master.add_filter("client_wall_spread", 3, list(type = "bloom", threshold = "#000000", size = CLIENT_GLOW_SPREAD_SIZE, offset = CLIENT_GLOW_SPREAD_OFFSET, alpha = CLIENT_GLOW_SPREAD_ALPHA))
		// The bloom's coverage is raised so the face reads at the floor's own colour: a gain on alpha only, clamped at full, so a wall is never brighter than the floor it is lit from.
		GLOB.client_spread_plane_master.add_filter("client_wall_spread_gain", 4, color_matrix_filter(GLOB.client_glow_spread_gain_matrix))
		GLOB.client_spread_plane_master.add_filter("client_walls_only", 5, list(type = "alpha", render_source = CLIENT_WALLS_RENDER_TARGET))
	return list(GLOB.client_glow_base, GLOB.client_visible_plane_master, GLOB.client_walls_plane_master, GLOB.client_spread_plane_master, GLOB.client_glow_spread_relay, GLOB.client_floor_plane_master, GLOB.client_flat_plane_master)

/// The colour matrix after the wall bloom: colour unchanged, alpha times CLIENT_GLOW_SPREAD_GAIN (the renderer clamps it at full).
GLOBAL_LIST_INIT(client_glow_spread_gain_matrix, list(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, CLIENT_GLOW_SPREAD_GAIN, 0, 0, 0, 0)) //: list(num)

/// The wall spread's parameters as the startup line writes them.
/proc/client_glow_spread_describe() as text
	return "bloom size [CLIENT_GLOW_SPREAD_SIZE], offset [CLIENT_GLOW_SPREAD_OFFSET], alpha [CLIENT_GLOW_SPREAD_ALPHA], then alpha gain x[CLIENT_GLOW_SPREAD_GAIN] clamped at full"

/// What lights the wall faces (the wall spread's relay source), as the startup line names it.
/proc/client_glow_wall_light_source() as text
	return CLIENT_FLOOR_RENDER_TARGET

/// The lighting master adds the floor plane (the corner gradient underlays) and then the wall spread over its black base, before its emissive masks so those still punch through.
/// A filter whose source is not on this screen adds nothing.
/proc/client_glow_master_compose(atom/movable/screen/plane_master/lighting/M) as null
	M.remove_filter("client_floor_add")
	M.remove_filter("client_spread_add")
	M.remove_filter("client_flat_over")
	M.add_filter("client_floor_add", -2, list(type = "layer", render_source = CLIENT_FLOOR_RENDER_TARGET, blend_mode = BLEND_ADD))
	M.add_filter("client_spread_add", -1, list(type = "layer", render_source = CLIENT_SPREAD_RENDER_TARGET, blend_mode = BLEND_ADD))
	// Over both, not added: under a character the light is the silhouette's colour alone, never the floor's or a wall's spread on top of it.
	M.add_filter("client_flat_over", 0, list(type = "layer", render_source = CLIENT_FLAT_RENDER_TARGET, blend_mode = BLEND_OVERLAY))

/// The screen state a client wants now: the lighting screen objects once the lighting system is up.
/proc/client_glow_screen_state(client/C) as num
	return SSlighting.is_initialized() ? CLIENT_GLOW_SCREEN_BASE : CLIENT_GLOW_SCREEN_NONE

/// The screen objects a client in `state` is shown (tests read it). The floor and flat masters are among them: a plane with no master on the screen would draw the gradient
/// underlays and the silhouettes straight onto the world.
/proc/client_glow_screen(state as num) as /list /*returns: list(/atom/movable/screen)*/
	if(state == CLIENT_GLOW_SCREEN_BASE)
		return client_glow_screen_objects()
	return list()

/// A mob Login just emptied client.screen: the lighting screen objects are gone from the client whatever its record says, and an equal state would otherwise
/// leave them gone. Forget it, so the eye update that follows the login puts them back.
/proc/client_glow_client_emptied(client/C) as null
	if(!C)
		return
	log_world("client lighting: [C.ckey] login emptied the screen; screen state [C.lighting_screen] forgotten")
	C.lighting_screen = CLIENT_GLOW_SCREEN_NONE

/client/gaze_moved(turf/at_eye)
	..()
	client_glow_screen_sync(src) // the lighting screen objects; one comparison when in step

/// Puts this client's screen in step with the lighting mode. Cheap when it already is (one comparison).
/proc/client_glow_screen_sync(client/C) as null
	if(!C)
		return
	var/want = client_glow_screen_state(C)
	if(want == C.lighting_screen)
		return
	log_world("client lighting screen: [C.ckey] [C.lighting_screen] -> [want]") // a change here while walking would blink the darkness
	client_screen_remove(C, client_glow_screen_objects())
	client_screen_add(C, client_glow_screen(want))
	C.lighting_screen = want

/// The white tile on `plane`: one shared appearance per plane, so a turf's underlay costs no appearance of its own.
/proc/client_glow_white_build(plane_text) as /mutable_appearance
	var/mutable_appearance/white = mutable_appearance(LIGHTING_ICON, "transparent", CLIENT_GLOW_WHITE_LAYER, text2num(plane_text), 255, RESET_COLOR | RESET_ALPHA | RESET_TRANSFORM)
	return white

DECLARE_SHARED_CACHE(client_glow_white_tiles, GLOBAL_PROC_REF(client_glow_white_build), SC_NEVER) //: list(text = /mutable_appearance)

/// Only a fullbright turf gets a white base. Sky is a source on the spread
/// plane, so the ordinary per-viewer visibility cut runs before wall bloom.
/turf/proc/client_glow_white() as num
	var/area/A = loc
	var/bright = !IS_DYNAMIC_LIGHTING(src)
	if(istype(src, /turf/space) && IS_DYNAMIC_LIGHTING(A))
		var/mutable_appearance/sky = CACHED_FAST(client_glow_white_tiles, "[PLANE_CLIENT_SPREAD]")
		if(SSskybox.starlight_value() > 0)
			if(!(sky in underlays))
				underlays += sky
		else if(sky in underlays)
			underlays -= sky
	var/mutable_appearance/white = CACHED_FAST(client_glow_white_tiles, "[PLANE_LIGHTING]")
	if(bright && IS_DYNAMIC_LIGHTING(A))
		if(!(white in underlays))
			underlays += white
		return TRUE
	if(white in underlays)
		underlays -= white
	return FALSE

/// The white tile an opaque turf carries on the walls plane.
/proc/client_walls_tile() as /mutable_appearance
	var/static/mutable_appearance/tile
	if(!tile)
		tile = mutable_appearance(LIGHTING_ICON, "transparent", CLIENT_GLOW_WHITE_LAYER, PLANE_CLIENT_WALLS, 255, RESET_COLOR | RESET_ALPHA | RESET_TRANSFORM)
	return tile

/// This turf's opacity changed or it was just made: it is on the walls plane exactly while it is opaque. Events only. A turf that stops being opaque
/// (a door opening) keeps its tile until its floor gradient is drawn (lighting_smooth_release_walls() releases it, client_glow_wall_release()), so the tile is never
/// unlit between the two: the gradient takes the sampling and redraw steps to arrive, and the door swung black for that long.
/turf/proc/client_glow_wall_sync() as null
	var/opaque = directional_opacity == ALL_CARDINALS
	if(!opaque && has_dynamic_lighting())
		if(client_walls_tile() in underlays)
			GLOB.lighting_smooth_wall_kept[src] = TRUE // released once its redraw (lighting_smooth_dirty_turf() queued it) is done: lighting_smooth_release_walls()
		return
	if(GLOB.lighting_smooth_wall_kept[src])
		GLOB.lighting_smooth_wall_kept.Remove(src)
	underlays -= client_walls_tile()
	if(opaque)
		underlays += client_walls_tile()

/// `T` was just redrawn (corner mode): when it no longer blocks, its floor is lit now and the walls tile it kept leaves.
/proc/client_glow_wall_release(turf/T) as null
	if(IS_OPAQUE_TURF(T))
		return
	var/mutable_appearance/tile = client_walls_tile()
	if(tile in T.underlays)
		T.underlays -= tile

/// The white tile every area draws on the visibility plane: BYOND shows it only on turfs this client sees.
/proc/client_visible_tile() as /mutable_appearance
	var/static/mutable_appearance/tile
	if(!tile)
		tile = mutable_appearance(LIGHTING_ICON, "transparent", CLIENT_GLOW_WHITE_LAYER, PLANE_CLIENT_VISIBLE, 255, RESET_COLOR | RESET_ALPHA | RESET_TRANSFORM)
	return tile

/// The white tile an area outside dynamic lighting draws (its draw()), or null: BYOND draws an area's overlays on
/// every turf of the area, so the whole area stays bright for one appearance (space is most of the map's turfs).
/proc/client_glow_area_white(area/A) as /mutable_appearance
	if(!A.client_glow_white_plane)
		return null
	return CACHED_FAST(client_glow_white_tiles, "[A.client_glow_white_plane]")

/area
	/// Client lighting: the plane this area's white tile is on (client_glow_whites_set()), 0 for none. Its draw() reads it.
	var/client_glow_white_plane = 0 as num
	/// Client lighting: this area draws the visibility tile (client_glow_whites_set(), set_ambient_luminosity() for a later area). Its draw() reads it,
	/// so the setter redraws the area: an area whose nothing else changes is never redrawn otherwise.
	var/client_visible_shown = FALSE as num

/// The lighting system's boot pass: everything outside dynamic lighting gets its white tile, an area outside dynamic lighting as its overlay and, inside a dynamic
/// area, a turf outside dynamic lighting as its underlay; every area draws the visibility tile and every opaque turf joins the walls plane. Returns how many carry a
/// white tile.
/proc/client_glow_whites_set() as num
	var/n = 0
	var/start = REALTIMEOFDAY
	for(var/area/A in world)
		A.set_client_visible_shown(TRUE)
		if(!A.dynamic_lighting)
			A.set_client_glow_white_plane(PLANE_LIGHTING) // its draw() adds the white tile
			n++
			continue
		for(var/turf/T as anything in contents_of(A, /turf))
			if(T.directional_opacity == ALL_CARDINALS)
				T.client_glow_wall_sync()
			if(T.client_glow_white())
				n++
	log_world("client lighting: [n] area(s) and turf(s) outside dynamic lighting carry a white tile ([(REALTIMEOFDAY - start) * 100] ms)")
	return n

