
/// One per planet, made by SSlighting and kept for the round (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/planet_sunlight_handler)
/datum/planet_sunlight_handler
	var/redint = 0
	var/greenint = 0
	var/blueint = 0
	var/red = 0.0
	var/green = 0.0
	var/blue = 0.0
	var/redshadeint = 0
	var/greenshadeint = 0
	var/blueshadeint = 0
	var/redshade = 0.0
	var/greenshade = 0.0
	var/blueshade = 0.0
	var/cache_r = 0.0
	var/cache_g = 0.0
	var/cache_b = 0.0
	var/cache_r_shade = 0.0
	var/cache_g_shade = 0.0
	var/cache_b_shade = 0.0
	var/maxlum = 0.0
	var/maxlumshade = 0.0
	var/datum/simple_sun/sun
	/// The planetary sun this handler made for itself (a fake sun hands in its own).
	var/datum/simple_sun/owned_sun
	var/atom/movable/sun_vis_simple/vis_overhead
	var/atom/movable/sun_vis_simple/vis_shade
	var/list/shandlers
	/// The sunlight handlers of this sun whose turf takes sunlight (overhead or in an opening's shade), awake or asleep: the turfs a sun change relights under
	/// client lighting (update_sun()).
	var/list/sunlit

CAPABILITIES(/datum/planet_sunlight_handler)
	ref_one(nameof(sun), /datum/simple_sun)
	ref_many(nameof(shandlers))
	ref_many(nameof(sunlit))
	owns_one(nameof(owned_sun), /datum/simple_sun)
	owns_one(nameof(vis_overhead), /atom/movable/sun_vis_simple)
	owns_one(nameof(vis_shade), /atom/movable/sun_vis_simple)

/datum/planet_sunlight_handler/New(planet)
	. = ..()
	var/datum/planet/P = planet
	var/datum/simple_sun/S = planet
	if(istype(P))
		rel_set(src, nameof(owned_sun), new /datum/simple_sun/planetary(P))
		rel_set(src, nameof(sun), owned_sun)

	if(istype(S))
		rel_set(src, nameof(sun), S)

	rel_set(src, nameof(vis_overhead), new /atom/movable/sun_vis_simple(null))
	rel_set(src, nameof(vis_shade), new /atom/movable/sun_vis_simple(null))

/datum/planet_sunlight_handler/proc/update_sun()
	var/was_red = red
	var/was_green = green
	var/was_blue = blue
	sun().update()
	var/brightness = sun().brightness * SSlighting.sunlight_scale()
	var/list/color = hex2rgb(sun().color)
	red = brightness * (color[1] / 255.0)
	green = brightness * (color[2] / 255.0)
	blue = brightness * (color[3] / 255.0)
	redshade = 0.6 * red
	greenshade = 0.6 * green
	blueshade = 0.6 * blue
	redint = round(red * 255)
	greenint = round(green * 255)
	blueint = round(blue * 255)
	redshadeint = round(redshade * 255)
	greenshadeint = round(greenshade * 255)
	blueshadeint = round(blueshade * 255)
	vis_overhead.color = rgb(redint,greenint,blueint)
	vis_shade.color = rgb(redshadeint,greenshadeint,blueshadeint)

	var/largest_color_luminosity = max(red, green, blue) // Scale it so one of them is the strongest lum, if it is above 1.
	maxlum = largest_color_luminosity
	. = 1 // factor
	if (largest_color_luminosity > 1)
		. = 1 / largest_color_luminosity

	#if LIGHTING_SOFT_THRESHOLD != 0
	else if (largest_color_luminosity < LIGHTING_SOFT_THRESHOLD)
		. = 0 // 0 means soft lighting.

	cache_r  = round(red * ., LIGHTING_ROUND_VALUE) || LIGHTING_SOFT_THRESHOLD
	cache_g  = round(green * ., LIGHTING_ROUND_VALUE) || LIGHTING_SOFT_THRESHOLD
	cache_b  = round(blue * ., LIGHTING_ROUND_VALUE) || LIGHTING_SOFT_THRESHOLD
	#else
	cache_r  = round(red * ., LIGHTING_ROUND_VALUE)
	cache_g  = round(green * ., LIGHTING_ROUND_VALUE)
	cache_b  = round(blue * ., LIGHTING_ROUND_VALUE)
	#endif

	largest_color_luminosity = max(redshade, greenshade, blueshade) // Scale it so one of them is the strongest lum, if it is above 1.
	maxlumshade = largest_color_luminosity
	. = 1 // factor
	if (largest_color_luminosity > 1)
		. = 1 / largest_color_luminosity

	#if LIGHTING_SOFT_THRESHOLD != 0
	else if (largest_color_luminosity < LIGHTING_SOFT_THRESHOLD)
		. = 0 // 0 means soft lighting.

	cache_r_shade  = round(redshade * ., LIGHTING_ROUND_VALUE) || LIGHTING_SOFT_THRESHOLD
	cache_g_shade  = round(greenshade * ., LIGHTING_ROUND_VALUE) || LIGHTING_SOFT_THRESHOLD
	cache_b_shade  = round(blueshade * ., LIGHTING_ROUND_VALUE) || LIGHTING_SOFT_THRESHOLD
	#else
	cache_r_shade  = round(redshade * ., LIGHTING_ROUND_VALUE)
	cache_g_shade  = round(greenshade * ., LIGHTING_ROUND_VALUE)
	cache_b_shade  = round(blueshade * ., LIGHTING_ROUND_VALUE)
	#endif

	// Client lighting: the sunlit turfs are sampled again, budgeted with the rest of the smoothing work, only when the sun's light changed.
	if(GLOB.client_lighting && (red != was_red || green != was_green || blue != was_blue))
		var/relit = 0
		for(var/datum/sunlight_handler/S as anything in sunlit)
			if(QDELETED(S))
				continue
			client_sun_changed(S.holder)
			relit++
		if(client_glow_trace_line())
			log_world("client sun: a sun changed to [round(red, 0.01)],[round(green, 0.01)],[round(blue, 0.01)]; [relit] sunlit turf(s) queued to sample again")


//Visuals we use to remove need to update overlays for tiles that have nothing but sunlight
/atom/movable/sun_vis_simple
	icon = 'icons/effects/effects.dmi'
	icon_state = "white"
	plane = PLANE_LIGHTING
	mouse_opacity = 0
	alpha = 255
	color = "#FFFFFF"

//A simplified datum for controlling the sun color/brightness
//This allows for the sunlight system to be used outside of only planets
/datum/simple_sun
	var/brightness = 1.0
	var/color = "#FFFFFF"

//Called from planet_sunlight_handler.update_sun()
//Should update brightness and color values
/datum/simple_sun/proc/update()
	return //Do nothing. This is meant to be overridden.

/datum/simple_sun/planetary
	var/tmp/datum/sun_holder/sun

CAPABILITIES(/datum/simple_sun/planetary)
	ref_one(nameof(sun), /datum/sun_holder)

/datum/simple_sun/planetary/New(datum/planet/planet)
	rel_set(src, nameof(sun), planet.sun_holder)

/datum/simple_sun/planetary/update()
	. = ..()
	set_brightness(CLAMP01(sun().our_brightness))
	color = sun().our_color


/// The sun (a relation view).
/datum/simple_sun/planetary/proc/sun() as /datum/sun_holder
	return sun

/// The sun (a relation view).
/datum/planet_sunlight_handler/proc/sun() as /datum/simple_sun
	return sun
