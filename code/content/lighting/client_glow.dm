// Client-rendered lighting, piece 1: what each light is to the floor model. A light is the reach its sight walk finds (client_shadow.dm), filed in the Rust corner
// layer with its strength, size and tint (lighting_smoothing.dm); the corner layer draws the floor's gradient underlays on the floor plane and the walls are lit from
// that plane (client_lighting_screen.dm). BYOND shows every turf (luminosity 1); the lighting plane does the darkness.

/// Per-event lighting diagnostics (a flat light recolour, a flush, a reach change) are written only while the lighting_trace config flag is on (profiling and play-testing):
/// they run on every light change, and a log line each is a server cost. Warnings and anomalies are always written. Use as `if(client_glow_trace_line())` around the
/// log_world(); the lines written are counted.
GLOBAL_VAR_INIT(client_glow_trace_lines, 0) //: num|null

/proc/client_glow_trace_line() as num
	if(!CONFIG_GET(flag/lighting_trace))
		return FALSE
	GLOB.client_glow_trace_lines++
	return TRUE

/datum/light_source
	/// The strength the floor model draws this light at, 0..255 (its power, a small light's scale); 0 while it does not glow.
	var/glow_alpha = 0 as num

/// Sizes and weighs this light and walks its reach (client lighting): the work update_corners() does in this mode.
/datum/light_source/proc/client_glow_apply() as null
	var/turf/was_at = glow_reach_origin // where its light last reached from, for the flat lights it leaves
	var/was_range = glow_reach_range
	var/list/was_reach /*: list(text|/turf = num|list(num)) */ = glow_reach // the list the new reach replaces
	var/range = clamp(CEILING(light_range, 0.5), 1, 6)
	var/pixel_bounds = ((range - 1) * 64) + 32 // the glow's width in pixels: the corner layer's falloff is the light_*.dmi sprite's profile over half of it
	glow_alpha = clamp(round(255 * min(light_power, 1) * (range <= CLIENT_GLOW_SMALL_RANGE ? CLIENT_GLOW_SMALL_SCALE : 1)), 0, 255) // a device's small light reads far stronger than the corner lighting's at the same power
	client_glow_reach_apply(CEILING(range, 1), (pixel_bounds - WORLD_ICON_SIZE) * 0.5) // the reach (client_shadow.dm), and the light filed in the corner layer
	applied = TRUE
	client_flat_lights_refresh(src, was_at, was_range, was_reach) // characters near it, or near where it was, take the new light of their turf (client_flat_light.dm)

/// This light stops glowing (it went off or was deleted).
/datum/light_source/proc/client_glow_clear() as null
	var/turf/was_at = glow_reach_origin
	var/was_range = glow_reach_range
	var/list/was_reach /*: list(text|/turf = num|list(num)) */ = glow_reach
	if(glow_key)
		if(GLOB.client_glow_dirty_lights)
			GLOB.client_glow_dirty_lights -= glow_key
	client_glow_reach_clear()
	glow_alpha = 0
	client_flat_lights_refresh(src, was_at, was_range, was_reach)
