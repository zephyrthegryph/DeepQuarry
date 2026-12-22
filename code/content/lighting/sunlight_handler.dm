/turf/simulated
	var/datum/sunlight_handler/shandler
	var/shandler_noinit = FALSE as num

/// A turf the map loads runs its after-init pass once the whole load exists; one made later (ChangeTurf) runs it only when its type says so.
/turf/simulated/proc/turf_after_init(datum/act/timer/A) as null
	if(A.mapload || runtime_after_init())
		sim_after_init(A)

/// Whether a turf made during the round runs sim_after_init() too (a floor with flooring, open space, glass), not only one the map loads.
/turf/simulated/proc/runtime_after_init() as num
	return FALSE

/// The after-init pass of a simulated turf: planet sunlight. Subtypes add their own work after ..().
/turf/simulated/proc/sim_after_init(datum/act/timer/A) as null
	if(((SSplanets.is_initialized() && SSplanets.planet_at_z(z)) || SSlighting.get_pshandler_z(z)) && has_dynamic_lighting()) //Only for planet turfs or fakesuns that specify they want to use this system
		if(is_outdoors())
			var/turf/T = GetAbove(src)
			if(T && !isopenturf(T) && (SSplanets.planet_at_z(T.z)))
				make_indoors()
		if(!shandler_noinit)
			rel_set(src, nameof(shandler), new /datum/sunlight_handler(src))
			shandler.manualInit()

/// Whether, and how, the sun reaches one turf on a planet or a fake sun's level. Its sunlight state is the floor model's input (sun_light()); a change of it relights the turf
/// (sun_feed_changed()), and a change of its sun relights every sunlit turf of that sun (planet_sunlight_handler update_sun()).
/datum/sunlight_handler
	var/tmp/datum/simple_sun/sun
	var/turf/simulated/holder
	/// FALSE (no sun), TRUE (in an opening's shade) or SUNLIGHT_OVERHEAD (under the sky).
	var/sunlight = FALSE as num
	var/datum/planet_sunlight_handler/pshandler

CAPABILITIES(/datum/sunlight_handler)
	ref_one(nameof(sun), /datum/simple_sun)
	ref_one(nameof(pshandler), /datum/planet_sunlight_handler)
	ref_one(nameof(holder))

/datum/sunlight_handler/New(parent /*: /datum */)
	. = ..()
	rel_set(src, nameof(holder), parent)

//Moved initialization here to make sure that it doesn't happen too early when replacing turfs.
/datum/sunlight_handler/proc/manualInit() as null
	try_get_sun()
	sunlight_check()

/// The turf under this handler was replaced (ChangeTurf): the sun is looked for again here and on the turfs round it, which may have gained or lost an opening.
/datum/sunlight_handler/proc/holder_change() as null
	sunlight_check()
	for(var/dir in (GLOB.cardinal + GLOB.cornerdirs))
		var/turf/simulated/T = get_step(holder, dir)
		if(istype(T) && T.shandler)
			T.shandler.sunlight_check()

/datum/sunlight_handler/proc/turf_update(old_density as num, turf/new_turf, above as num) as null
	if(above)
		sunlight_check()
		return
	if(new_turf.density && !old_density && sunlight) //This has the potential to cut off our sunlight
		sunlight_check()
	else if (!new_turf.density && old_density && !sunlight) //This has the potential to introduce sunlight
		sunlight_check()

/// Works out whether the sun reaches this handler's turf: overhead (outdoors), in the shade of an opening (an outdoor turf within SUNLIGHT_RADIUS along a clear cardinal
/// or diagonal line), or not at all.
/datum/sunlight_handler/proc/sunlight_check() as null
	var/cur_sunlight = sunlight
	if(holder.is_outdoors())
		sunlight = SUNLIGHT_OVERHEAD
	if(holder.density)
		sunlight = FALSE
	if(try_get_sun() && !holder.is_outdoors() && !holder.density)
		var/outside_near = FALSE
		outer_loop:
			for(var/dir in GLOB.cardinal)
				var/steps = 1
				var/turf/cur_turf = get_step(holder,dir)
				while(cur_turf && !cur_turf.density && steps < (SUNLIGHT_RADIUS + 1))
					if(cur_turf.is_outdoors())
						outside_near = TRUE
						break outer_loop
					steps += 1
					cur_turf = get_step(cur_turf,dir)
		if(!outside_near) //If GLOB.cardinal directions fail, then check diagonals.
			var/radius = ONE_OVER_SQRT_2 * SUNLIGHT_RADIUS + 1
			outer_loop:
				for(var/dir in GLOB.cornerdirs)
					var/steps = 1
					var/turf/cur_turf = get_step(holder,dir)
					var/opp_dir = turn(dir,180)
					var/north_south = opp_dir & (NORTH|SOUTH)
					var/east_west = opp_dir & (EAST|WEST)

					while(cur_turf && !cur_turf.density && steps < radius)
						var/turf/vert_behind = get_step(cur_turf,north_south)
						var/turf/hori_behind = get_step(cur_turf,east_west)
						if(vert_behind.density && hori_behind.density) //Prevent light from passing infinitesimally small gaps
							break outer_loop
						if(cur_turf.is_outdoors())
							outside_near = TRUE
							break outer_loop
						steps += 1
						cur_turf = get_step(cur_turf,dir)
		if(outside_near)
			sunlight = TRUE
		else if(sunlight)
			sunlight = FALSE

	if(cur_sunlight != sunlight)
		sun_feed_changed(cur_sunlight)

/// The sunlight on this handler's turf as the floor model reads it (client lighting): list(red, green, blue), 0..1 a channel, or null when no sun reaches it. Overhead
/// (outdoors) it is the planet's sun, in the shade of an opening (sunlight TRUE, within SUNLIGHT_RADIUS of one) 0.6 of it.
/datum/sunlight_handler/proc/sun_light() as /list /*returns: list(num)*/
	var/datum/planet_sunlight_handler/P = pshandler
	if(!sunlight || !P)
		return null
	if(sunlight == SUNLIGHT_OVERHEAD)
		return list(P.red, P.green, P.blue)
	return list(P.redshade, P.greenshade, P.blueshade)

/// This handler's sunlight state changed from `was`: it joins or leaves its planet's sunlit handlers (the turfs a sun change relights), and its turf is sampled again by
/// the corner layer and its flat lights and lum watches follow (client_sun_changed()).
/datum/sunlight_handler/proc/sun_feed_changed(was as num) as null
	var/datum/planet_sunlight_handler/P = pshandler
	if(P)
		if(sunlight)
			rel_add(P, nameof(P.sunlit), src)
		else
			rel_remove(P, nameof(P.sunlit), src)
	if(client_glow_trace_line())
		log_world("client sun: [holder.x],[holder.y],[holder.z] sunlight [was] -> [sunlight] ([P ? "[length(P.sunlit)] sunlit turf(s) on its sun" : "no sun handler"])")
	client_sun_changed(holder)

/datum/sunlight_handler/proc/try_get_sun() as num
	if(sun())
		return TRUE
	var/datum/planet_sunlight_handler/P = SSlighting.get_pshandler_z(holder.z)
	if(!P)
		return FALSE
	rel_set(src, nameof(pshandler), P)
	rel_set(src, nameof(sun), P.sun())
	return TRUE

/// The sun (a relation view).
/datum/sunlight_handler/proc/sun() as /datum/simple_sun
	return sun

/// The sunlight on `T` as the floor model reads it: list(red, green, blue) 0..1 a channel, or null (sunlight_handler sun_light()).
/turf/proc/sun_light() as /list /*returns: list(num)*/
	return null

/turf/simulated/sun_light()
	return shandler?.sun_light()

/// The sun on `T` changed (its handler's state, or its planet's sun): the corner layer samples it again (budgeted with the rest of the smoothing work), the flat lights
/// standing on it take the new light, and a lum band watched on it is read again.
/proc/client_sun_changed(turf/T) as null
	if(!T)
		return
	GLOB.lighting_smooth_dirty[T] = TRUE
	if(SSwatched.client_lum_watched(T))
		SSwatched.lum_changed(T)
	if(!REGISTRY_COUNT(REGISTRY_CLIENT_FLAT_LIT))
		return
	// The turf's own contents, not the registry: every character is flat-lit, and a sunrise changes thousands of turfs.
	FOR_CONTENTS(var/atom/movable/A as anything, T)
		if(A.flat_light)
			client_flat_light_update(A)

/// The pshandler (a relation view).
/datum/sunlight_handler/proc/pshandler() as /datum/planet_sunlight_handler
	return pshandler

CAPABILITIES_PART(/turf/simulated, sunlight)
	owns_one(nameof(shandler), /datum/sunlight_handler)
