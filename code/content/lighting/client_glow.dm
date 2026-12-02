// Client-rendered lighting, piece 1: what each light is to the floor model. With the mode on, a light is the reach its sight walk finds (client_shadow.dm), filed in the
// Rust corner layer with its strength, size and tint (lighting_smoothing.dm); the corner layer draws the floor's gradient underlays on the floor plane and the walls are lit
// from that plane (client_lighting_screen.dm). The DM lighting corners and turf underlays are not touched in this mode: no lighting object is made, and a light skips its corner work.

/// TRUE while lights draw through the corner layer instead of the DM corner and underlay lighting. The lighting system sets it at boot
/// (a test sets it through client_lighting_set()); a unit-test world stays on the DM engine unless the test asks.
GLOBAL_VAR_INIT(client_lighting, FALSE)

/// Per-event lighting diagnostics (a flat light recolour, a flush, a reach change) are written only while the lighting_trace config flag is on (profiling and play-testing):
/// they run on every light change, and a log line each is a server cost. Warnings and anomalies are always written. Use as `if(client_glow_trace_line())` around the
/// log_world(); the lines written are counted.
GLOBAL_VAR_INIT(client_glow_trace_lines, 0)

/proc/client_glow_trace_line()
	if(!CONFIG_GET(flag/lighting_trace))
		return FALSE
	GLOB.client_glow_trace_lines++
	return TRUE

/datum/light_source
	/// The strength the floor model draws this light at, 0..255 (its power, a small light's scale); 0 while it does not glow.
	var/glow_alpha = 0

/// Sizes and weighs this light and walks its reach (client lighting): the work update_corners() does in this mode.
/datum/light_source/proc/client_glow_apply()
	var/turf/was_at = glow_reach_origin // where its light last reached from, for the flat lights it leaves
	var/was_range = glow_reach_range
	var/list/was_reach = glow_reach // the list the new reach replaces
	var/range = clamp(CEILING(light_range, 0.5), 1, 6)
	var/pixel_bounds = ((range - 1) * 64) + 32 // the glow's width in pixels: the corner layer's falloff is the light_*.dmi sprite's profile over half of it
	glow_alpha = clamp(round(255 * min(light_power, 1) * (range <= CLIENT_GLOW_SMALL_RANGE ? CLIENT_GLOW_SMALL_SCALE : 1)), 0, 255) // a device's small light reads far stronger than the corner lighting's at the same power
	client_glow_reach_apply(CEILING(range, 1), (pixel_bounds - WORLD_ICON_SIZE) * 0.5) // the reach (client_shadow.dm), and the light filed in the corner layer
	applied = TRUE
	client_flat_lights_refresh(src, was_at, was_range, was_reach) // big sprites near it, or near where it was, take the new light of their turf (client_flat_light.dm)

/// This light stops glowing (it went off, moved into nullspace or left client lighting).
/datum/light_source/proc/client_glow_clear()
	var/turf/was_at = glow_reach_origin
	var/was_range = glow_reach_range
	var/list/was_reach = glow_reach
	if(glow_key)
		GLOB.client_glow_dirty_lights -= glow_key
	client_glow_reach_clear()
	glow_alpha = 0
	client_flat_lights_refresh(src, was_at, was_range, was_reach)

/// Switches client lighting on or off live: every lighting object goes (on) or comes back (off), and every light redraws.
/// One pass with no yield (an admin switch): a yield would leave half the map in each mode, and the test clock never resumes it.
/proc/client_lighting_set(on)
	on = !!on
	if(GLOB.client_lighting == on)
		return
	GLOB.client_lighting = on
	client_flat_lights_switched(on)
	log_world("client lighting: [on ? "on" : "off"]")
	client_glow_screens_sync() // the black base on every client's lighting plane (client_lighting_screen.dm)
	lighting_smooth_apply() // the corner layer follows the engine on or off
	if(!SSlighting.is_initialized())
		return
	client_glow_whites_set(on) // turfs outside dynamic lighting stay bright over the base
	var/list/all_turfs = block(locate(1, 1, 1), locate(world.maxx, world.maxy, world.maxz))
	if(on)
		for(var/turf/T as anything in all_turfs)
			if(T.lighting_object)
				T.lighting_clear_overlay()
			if(T.has_dynamic_lighting())
				T.set_luminosity(1, TRUE) // BYOND shows every turf; the lighting plane does the darkness
	for(var/datum/light_source/L)
		// A spent source not yet destroyed must not be queued again: light_step() steps back over a deleted queue entry,
		// so a requeued one would spin it forever.
		if(QDELETED(L))
			continue
		if(on)
			L.remove_lum()
		else
			L.client_glow_clear()
		L.force_update()
	if(!on)
		for(var/turf/T as anything in all_turfs)
			T.lighting_build_overlay() // create_all_lighting_objects() without its yields

ADMIN_VERB(toggle_client_lighting, R_DEBUG|R_SERVER, "Toggle Client Lighting", "Switch every light between client lighting and the DM lighting, live.", ADMIN_CATEGORY_DEBUG_GAME)
	client_lighting_set(!GLOB.client_lighting)
	message_admins("[key_name_admin(user)] turned client lighting [GLOB.client_lighting ? "on" : "off"].")
