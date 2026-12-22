
/// One per planet, made by SSlighting and kept for the round (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/planet_sunlight_handler)
/datum/planet_sunlight_handler
	/// The sun's light overhead and in an opening's shade (0.6 of it), 0..1 a channel: what a sunlit turf's floor takes (sunlight_handler sun_light()).
	var/red = 0.0 as num
	var/green = 0.0 as num
	var/blue = 0.0 as num
	var/redshade = 0.0 as num
	var/greenshade = 0.0 as num
	var/blueshade = 0.0 as num
	var/datum/simple_sun/sun
	/// The planetary sun this handler made for itself (a fake sun hands in its own).
	var/datum/simple_sun/owned_sun
	/// The sunlight handlers of this sun whose turf takes sunlight (overhead or in an opening's shade): the turfs a sun change relights (update_sun()).
	var/list/sunlit //: list(/datum/sunlight_handler)

CAPABILITIES(/datum/planet_sunlight_handler)
	ref_one(nameof(sun), /datum/simple_sun)
	ref_many(nameof(sunlit))
	owns_one(nameof(owned_sun), /datum/simple_sun)

/datum/planet_sunlight_handler/New(planet /*: /datum/planet|/datum/simple_sun */)
	. = ..()
	var/datum/planet/P = planet
	var/datum/simple_sun/S = planet
	if(istype(P))
		rel_set(src, nameof(owned_sun), new /datum/simple_sun/planetary(P))
		rel_set(src, nameof(sun), owned_sun)

	if(istype(S))
		rel_set(src, nameof(sun), S)

/// Reads the sun again (brightness and colour, times the lighting system's sunlight scale); when its light changed, every sunlit turf is sampled again, budgeted with the
/// rest of the smoothing work.
/datum/planet_sunlight_handler/proc/update_sun() as null
	var/was_red = red
	var/was_green = green
	var/was_blue = blue
	sun().update()
	var/brightness = sun().brightness * SSlighting.sunlight_scale()
	var/list/color /*: list(num) */ = hex2rgb(sun().color)
	red = brightness * (color[1] / 255.0)
	green = brightness * (color[2] / 255.0)
	blue = brightness * (color[3] / 255.0)
	redshade = 0.6 * red
	greenshade = 0.6 * green
	blueshade = 0.6 * blue
	if(red == was_red && green == was_green && blue == was_blue)
		return
	var/relit = 0
	for(var/datum/sunlight_handler/S as anything in sunlit)
		if(QDELETED(S))
			continue
		client_sun_changed(S.holder)
		relit++
	if(client_glow_trace_line())
		log_world("client sun: a sun changed to [round(red, 0.01)],[round(green, 0.01)],[round(blue, 0.01)]; [relit] sunlit turf(s) queued to sample again")

//A simplified datum for controlling the sun color/brightness
//This allows for the sunlight system to be used outside of only planets
/datum/simple_sun
	var/brightness = 1.0 as num
	var/color = "#FFFFFF" as text

//Called from planet_sunlight_handler.update_sun()
//Should update brightness and color values
/datum/simple_sun/proc/update() as null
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
