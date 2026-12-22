// Client lighting, characters. The lighting plane multiplies the world per screen pixel, so a sprite is lit by the floor light of every
// tile its pixels cover: a big sprite's head takes the light of the tile above and looks wrong at a corner, and a normal one is shaded by
// the floor's corner gradient across its body. Every character (every /mob/living, whatever its size: client_flat_light_wanted()) therefore
// carries a flat light: a copy of its own sprite (render_source, as the emissive blocker does) drawn over the floor light, in one colour
// that is the light the floor of the turf it stands on is drawn with. Where the sprite is, the lighting plane then holds that single colour
// instead of the per-pixel light, so a character in the dark is a dark figure against the floor's gradient. Held and worn items are part of
// the character's sprite, so they are in the copy and lit with it; items on the floor and other objects keep the floor's gradient.
// It used to be only for sprites bigger than a tile; normal-size characters were moved onto it by request, for the look it gives in the dark.
//
// The plane chain, read from client_lighting_screen.dm: the floor's light (the corner gradient underlays, BLEND_ADD) draws on PLANE_CLIENT_FLOOR
// and the wall spread (that plane bloomed onto the opaque tiles) on PLANE_CLIENT_SPREAD, hidden render targets the lighting master ADDS over
// its black base (layer filters). The silhouette draws on its own hidden plane, PLANE_CLIENT_FLAT, which the master then lays OVER that sum
// (a normal blend, client_glow_master_compose()), so under the sprite the lighting plane holds exactly the silhouette's colour and the
// character is multiplied by what the floor of its tile is multiplied by. It used to draw on the floor plane above the gradients: that
// replaced the gradients but not the spread, so the part of a tall sprite standing over a wall tile was lit by the silhouette plus the
// wall's spread, a hard brightness line across the sprite at the tile edge, and the spread bloomed the silhouette into the walls beside it.
//
// The colour is the model of the drawn light (client_flat_light_rgb()), not the gameplay light level: get_lumcount() is a different
// curve from the glow sprite's gradient (a lit corridor read 0.6 where the floor drew 1.0), has no colour, and ignores a small
// light's reduced strength, so a character lit by it looked dimmer or glowier than the floor under it.
//
// A character gets its flat light when it is made (setup) or when lighting starts (client_flat_lights_boot()) and keeps it while it stands
// on a turf: inside a locker, a mech, a holder or a belly it has none, and its move out brings it back. A move is followed by the living
// movement path itself (/mob/living/Moved() calls client_flat_light_update()), not by a moved listener on every character: a plain mob
// hears nothing of its own steps (the step-cost test). It is
// registered in REGISTRY_CLIENT_FLAT_LIT, redrawn only when the character changes size, moves (its Moved()) or a light near it changes
// (client_flat_lights_refresh() from client_glow_apply()/client_glow_clear()/reach refresh) or the sun on its turf does (client_sun_changed()),
// and the colour is only rewritten when the quantised colour changes. Nothing polls. Every change is logged (log_world) while lighting
// tracing is on (client_glow_trace_line()).

/// Level steps per channel: the colour is quantised so a slow fade does not rewrite it every light update.
#define CLIENT_FLAT_LIGHT_STEPS 32
/// A light's strength at its distance from its centre as a fraction of its half width (0..1, 21 samples, 0.05 apart): the radial alpha of
/// the light_*.dmi sprites (a plateau to 0.3, then falling to the rim). client_flat_light_profile reads the real sprite against it.
#define CLIENT_FLAT_LIGHT_PROFILE list(1, 1, 1, 1, 1, 1, 1, 0.96, 0.91, 0.86, 0.8, 0.745, 0.69, 0.627, 0.565, 0.494, 0.424, 0.353, 0.267, 0.165, 0.043)

/// Cumulative counters (tests, benchmarks).
GLOBAL_VAR_INIT(client_flat_light_makes, 0) //: num|null
GLOBAL_VAR_INIT(client_flat_light_recolours, 0) //: num|null
/// Flat-lit atoms redone because a light near them changed (client_flat_lights_refresh()).
GLOBAL_VAR_INIT(client_flat_light_refreshes, 0) //: num|null

REGISTRY_MEMBERSHIP(/atom/movable, REGISTRY_CLIENT_FLAT_LIT)

/// The flat silhouette of a character: its own sprite, one colour, on the flat plane the lighting master lays over the floor's light and the wall spread.
/atom/movable/client_flat_light
	name = "flat light"
	plane = PLANE_CLIENT_FLAT
	layer = CLIENT_GLOW_FLAT_LAYER
	mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	vis_flags = VIS_HIDE
	anchored = TRUE
	// RESET_TRANSFORM: render_source copies the target's transform, and an overlay applies the parent's as well; RESET_COLOR: the
	// parent's colour must not tint the silhouette. The parent's alpha is kept, so a cloaked or fading atom fades its flat light too.
	appearance_flags = RESET_TRANSFORM | RESET_COLOR
	/// The quantised colour it shows, one channel per 6 bits (red, green, blue, each 0..CLIENT_FLAT_LIGHT_STEPS), see client_flat_light_key(); -1 before the first.
	var/lit_key = -1 as num

CAPABILITIES(/atom/movable/client_flat_light)
	param(nameof(render_source), pos = 1)

/atom/movable/client_flat_light/singularity_act()
	return

/atom/movable/client_flat_light/singularity_pull()
	return

/atom/movable/client_flat_light/onTransitZ()
	return

/atom/movable/client_flat_light/forceMove(atom/destination, direction as num, movetime as num, no_tp=FALSE as num, harderforce = FALSE as num)
	if(harderforce)
		return ..(destination, direction, movetime)

/// A character takes its flat light when it is made; it follows its turf's light as it moves (into a container and out again included)
/// through /mob/living/Moved().
CAPABILITIES_PART(/mob/living, client_flat_light)
	setup(PROC_REF(client_flat_light_made))

/mob/living/proc/client_flat_light_made() as null
	client_flat_light_update(src)

/// Lighting has just started: every character made before it (the map's, at boot) takes its flat light now.
/proc/client_flat_lights_boot() as null
	var/made = GLOB.client_flat_light_makes
	var/count = 0
	for(var/mob/living/L as anything in REGISTRY_COPY(REGISTRY_MOBS))
		if(!istype(L))
			continue
		count++
		client_flat_light_update(L)
	log_world("client flat light: lighting started, [count] characters checked, [GLOB.client_flat_light_makes - made] flat lights made")

/// The pixel size of `A`'s sprite along its larger side: the declared icon width and height times the scale it is drawn at.
/proc/client_flat_light_extent(atom/movable/A) as num
	var/scale_x = A.get_icon_scale_x()
	var/scale_y = A.get_icon_scale_y()
	var/height = motion_of(A).icon_height
	if(ismob(A))
		var/mob/M = A
		scale_x *= M.size_multiplier
		scale_y *= M.size_multiplier
	if(ishuman(A))
		var/mob/living/carbon/human/H = A
		scale_x *= H.species.icon_scale_x
		scale_y *= H.species.icon_scale_y
		height = max(height, H.species.icon_height)
	return max(A.icon_expected_width * abs(scale_x), height * abs(scale_y))

/// TRUE when `A` is lit by a flat light: every character (a living mob), whatever the size of its sprite. One rule: a 32 px character
/// takes exactly the path a 64 px one does. Objects, and items on the floor, keep the floor's per-pixel gradient; what a character holds
/// or wears is drawn as part of its sprite, so it is in the silhouette and lit with the character.
/proc/client_flat_light_wanted(atom/movable/A) as num
	return isliving(A)

/// How strongly a glow draws at `f` of its half width from its centre: CLIENT_FLAT_LIGHT_PROFILE, interpolated; 0 at and past the rim.
/proc/client_flat_light_profile(f as num) as num
	if(f >= 1)
		return 0
	var/static/list/profile /*: list(num) */ = CLIENT_FLAT_LIGHT_PROFILE
	var/at = max(f, 0) * 20
	var/low = round(at)
	return profile[low + 1] + (profile[low + 2] - profile[low + 1]) * (at - low)

/// The light the floor of `T` is drawn with: list(red, green, blue), 0..1 each, worked out the way the floor model draws it. A turf outside dynamic
/// lighting carries a white tile (full light). Otherwise the lights whose reach covers the turf add, each as the colour of its light times its
/// strength (glow_alpha: power, small-light scale) times the light sprite's falloff at the turf's centre, plus the sunlight on the turf (turf.sun_light()), and the
/// sum is clamped. The turf's own gameplay light level (get_lumcount()) is another curve and is not used. A wall blocks every light, carried or not (its reach is its sight).
/proc/client_flat_light_rgb(turf/T) as /list /*returns: list(num)*/
	if(!T.has_dynamic_lighting())
		return list(1, 1, 1)
	var/red = 0
	var/green = 0
	var/blue = 0
	for(var/datum/light_source/L as anything in GLOB.client_glow_chunks[client_glow_chunk_id(T.z, CLIENT_GLOW_CHUNK_OF(T.x), CLIENT_GLOW_CHUNK_OF(T.y))])
		if(QDELETED(L))
			continue
		var/turf/S = L.source_turf
		if(!L.glow_reach_key || !S)
			continue
		var/dx
		var/dy
		if(L.glow_seam)
			// Across a seam: T's offset in the light's window, wherever its level is; a turf the reach does not hold (a backing cell the seam displaced) is not lit.
			var/list/offset /*: list(num) */ = L.glow_reach[T]
			if(!offset)
				continue
			dx = offset[1]
			dy = offset[2]
		else
			if(S.z != T.z)
				continue
			dx = T.x - S.x
			dy = T.y - S.y
		// A turf past the sprite's rim (the profile is 0 from f = 1) costs two multiplies: most of the lights in a chunk are out of reach, and the reach lookup below builds a key text.
		var/half_width = WORLD_ICON_SIZE / 2 + L.glow_margin
		if((dx * dx + dy * dy) * (WORLD_ICON_SIZE * WORLD_ICON_SIZE) >= half_width * half_width)
			continue
		if(!L.glow_seam && !L.glow_reach?["[dx],[dy]"])
			continue
		var/strength = client_flat_light_profile(sqrt(dx * dx + dy * dy) * WORLD_ICON_SIZE / half_width) * L.glow_alpha / 255
		if(strength <= 0)
			continue
		var/list/tint /*: list(num) */ = istext(L.light_color) ? rgb2num(L.light_color) : null
		if(length(tint) < 3)
			tint = list(255, 255, 255)
		red += strength * tint[1] / 255
		green += strength * tint[2] / 255
		blue += strength * tint[3] / 255
	var/list/sun /*: list(num) */ = T.sun_light()
	if(sun)
		red += sun[1]
		green += sun[2]
		blue += sun[3]
	return list(min(red, 1), min(green, 1), min(blue, 1))

/// How bright `T` looks to a player now, 0..1: under client lighting the strongest channel of the light its floor is drawn with (client_flat_light_rgb()),
/// else the gameplay light level. The darksight overlay (a radial BLEND_ADD glow centred on the player, hud_used.dsoverlay) eases in by how dark this says the
/// turf is; fed the gameplay level, which reads a lit corridor at 0.6 where the floor draws 1.0, it added a halo that peaked on the player's own character.
/proc/client_darksight_brightness(turf/T) as num
	if(!SSlighting.is_initialized())
		return T.get_lumcount()
	var/list/rgb /*: list(num) */ = client_flat_light_rgb(T)
	return max(rgb[1], rgb[2], rgb[3])

/// The quantised colour of `rgb` (client_flat_light_rgb()) as one number: red, green and blue steps, 6 bits each.
/proc/client_flat_light_key(list/rgb /*: list(num) */) as num
	return round(rgb[1] * CLIENT_FLAT_LIGHT_STEPS) | (round(rgb[2] * CLIENT_FLAT_LIGHT_STEPS) << 6) | (round(rgb[3] * CLIENT_FLAT_LIGHT_STEPS) << 12)

/// The colour matrix that turns every pixel of the silhouette into the colour of `key`, alpha kept.
/proc/client_flat_light_color(key as num) as /list /*returns: list(num)*/
	var/red = (key & 63) / CLIENT_FLAT_LIGHT_STEPS
	var/green = ((key >> 6) & 63) / CLIENT_FLAT_LIGHT_STEPS
	var/blue = ((key >> 12) & 63) / CLIENT_FLAT_LIGHT_STEPS
	// Explicit RGBA rows keep the silhouette's alpha on clients consuming a full 5x4 matrix.
	return list(0,0,0,0, 0,0,0,0, 0,0,0,0, 0,0,0,1, red,green,blue,0)

/// Gives `A` its flat light when lighting is up, it is a character (client_flat_light_wanted()) and it stands on a turf; takes it away
/// when any of that stops being true; and sets its colour to the light its turf is drawn with now.
/proc/client_flat_light_update(atom/movable/A) as null
	if(QDELETED(A))
		return
	var/turf/T = A.loc
	if(!SSlighting.is_initialized() || !isturf(T) || !client_flat_light_wanted(A))
		client_flat_light_drop(A)
		return
	var/list/rgb /*: list(num) */ = client_flat_light_rgb(T)
	var/key = client_flat_light_key(rgb)
	var/made = FALSE
	if(!A.flat_light)
		if(isnull(A.render_target))
			A.render_target = ref(A) // the name the emissive blocker uses too
		rel_set(A, nameof(/atom/movable::flat_light), new /atom/movable/client_flat_light(null, A.render_target))
		registry_join(REGISTRY_CLIENT_FLAT_LIT, A)
		GLOB.client_flat_light_makes++
		made = TRUE
		if(client_glow_trace_line())
			var/matrix/M = A.transform
			log_world("client flat light: [A] ([A.type]) is [round(client_flat_light_extent(A))] px ([A.icon_expected_width]x[motion_of(A).icon_height] icon, scale [M ? "[round(M.a, 0.01)]x[round(M.e, 0.01)]" : "1x1"], transform offset [M ? "[round(M.c, 0.1)],[round(M.f, 0.1)]" : "0,0"]), pixel offset [A.pixel_x],[A.pixel_y] w/z [A.pixel_w],[A.pixel_z], render_target [A.render_target], flat light plane [A.flat_light.plane] layer [A.flat_light.layer] flags [A.flat_light.appearance_flags], lit as the floor of its turf [T.x],[T.y],[T.z]")
	var/atom/movable/client_flat_light/F = A.flat_light
	if(F.lit_key == key && !made)
		return
	// An overlay is a snapshot of the atom taken when it is added: a colour set on the flat light afterwards never reaches the copy the
	// atom carries, which then draws the atom's own sprite, uncoloured and added over the light (a glow of the character's own colours on
	// top of it). So the old snapshot comes off (cut_overlay matches by the appearance it was added with, the old colour), the colour is
	// set, and the new snapshot goes on.
	if(!made)
		A.flat_light_overlay_cut()
	F.set_lit_key(key)
	F.set_color(client_flat_light_color(key))
	A.flat_light_overlay_add()
	GLOB.client_flat_light_recolours++
	if(client_glow_trace_line())
		log_world("client flat light: [A] now rgb [round(rgb[1] * CLIENT_FLAT_LIGHT_STEPS)],[round(rgb[2] * CLIENT_FLAT_LIGHT_STEPS)],[round(rgb[3] * CLIENT_FLAT_LIGHT_STEPS)] of [CLIENT_FLAT_LIGHT_STEPS] at [T.x],[T.y],[T.z] (the floor's drawn light; the gameplay light level there is [round(T.get_lumcount(), 0.01)]); overlay re-snapshotted with colour [json_encode(F.color)], [length(A.overlays)] overlays on the atom")

/// Takes `A`'s flat light away (a no-op without one).
/proc/client_flat_light_drop(atom/movable/A) as null
	if(!A.flat_light)
		return
	A.flat_light_overlay_cut()
	rel_clear(A, nameof(/atom/movable::flat_light))
	registry_leave(REGISTRY_CLIENT_FLAT_LIT, A)
	if(client_glow_trace_line())
		log_world("client flat light: [A] ([A.type]) lost its flat light (at [A.loc] [A.loc?.type], lighting [SSlighting.is_initialized() ? "up" : "not started"])")

/// A light near the flat-lit atoms changed (it glows, moved, resized, went dark or its reach changed): each flat-lit atom within its reach takes the new light of its turf.
/// The registry holds only the characters standing on a turf, not the world's atoms; of those only the ones standing within the light's reach box (CLIENT_GLOW_RADIUS about
/// its turf, on its level) can have a different level. `was_at` and `was_range` are where and how far it reached before this change (a move or a resize leaves the
/// atoms of the old reach to be redone too); null for a change that left them as they were. `was_reach` is the reach it had (corner lighting resamples just those turfs).
/proc/client_flat_lights_refresh(datum/light_source/L, turf/was_at = null, was_range = 0 as num, list/was_reach /*: list(text|/turf = num|list(num)) */ = null) as null
	lighting_smooth_dirty(L, was_at, was_range, was_reach) // corner mode: the turfs this change reaches are sampled again (lighting_smoothing.dm)
	if(!REGISTRY_COUNT(REGISTRY_CLIENT_FLAT_LIT))
		return
	var/r = CLIENT_GLOW_RADIUS(L)
	var/turf/at = L.source_turf || L.glow_reach_origin
	var/list/near /*: list(num) */ = at ? glow_reach_box(at, max(r, was_range)) : null
	var/list/before /*: list(num) */ = was_at && was_at != at ? glow_reach_box(was_at, max(r, was_range)) : null
	// Across a seam the turfs reached past it, now and before, are on other levels than the boxes: they are named by the reaches themselves.
	var/list/seam_now /*: list(/turf = list(num)) */ = L.glow_seam ? L.glow_reach : null
	var/list/seam_was /*: list(/turf = list(num)) */ = glow_reach_crosses(was_reach) ? was_reach : null
	if(!near && !before && !seam_now && !seam_was)
		return
	for(var/atom/movable/A as anything in REGISTRY_COPY(REGISTRY_CLIENT_FLAT_LIT))
		var/turf/T = A.loc
		if(!isturf(T))
			continue
		if((near && at.z == T.z && !CLIENT_GLOW_CLEAR_OF(T.x, T.y, 0, near)) || (before && was_at.z == T.z && !CLIENT_GLOW_CLEAR_OF(T.x, T.y, 0, before)) || seam_now?[T] || seam_was?[T])
			GLOB.client_flat_light_refreshes++
			client_flat_light_update(A)

#undef CLIENT_FLAT_LIGHT_STEPS
