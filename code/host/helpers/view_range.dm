/proc/view_or_range(distance = world.view as num , center /*: /atom/movable */ , type as text) as /list /*returns: list(/atom)*/
	// Through the continuous exterior's page seams (exterior_seen(), exterior_range() below: the builtins with no live route).
	switch(type)
		if("view")
			. = exterior_seen(distance,center)
		if("range")
			. = exterior_range(distance,center)
	return

GLOBAL_DATUM(dview_mob, /mob/dview)

//Version of view() which ignores darkness, because BYOND doesn't have it.
/proc/dview(range /*: text|num */ = world.view, center /*: /turf */, invis_flags = 0 as num) as /list /*returns: list(/atom)*/
	if(!center)
		return
	if(!GLOB.dview_mob) // Debugging
		GLOB.dview_mob = new

	GLOB.dview_mob.loc = center // ALLOW(containment): dview mob: hot view() helper, abstract placement without Enter/Crossed

	GLOB.dview_mob.see_invisible = invis_flags

	. = view(range, GLOB.dview_mob)
	GLOB.dview_mob.loc = null // ALLOW(containment): dview mob: hot view() helper, abstract nullspace park
	// Beside a page seam of the continuous exterior the cells past it are the canonical ones, not the backing level's (exterior_view(),
	// code/world/systems/mapping_exterior.dm); with no live route this is one length() check.
	if(length(GLOB.exterior_route_levels))
		. = exterior_view(., range, center, invis_flags)

// ---- BYOND's area queries through the continuous exterior's page seams (doc/rewrite/proposals/continuous_space.md, step 4) ----
// viewers(), hearers(), range(), orange() and view() list what stands on the raw cells of one level; beside a page seam those cells past the
// center's grid are a seam or another page's storage. These are the builtins themselves, followed by one length() check while no route is live
// (exactly the builtin's answer); with a route live, a center whose window crosses its grid gets the canonical cells past the seam instead
// (exterior_view() and the route's grid_box()/owner_turf(), code/world/systems/mapping_exterior.dm). Their arguments go in either order, as
// BYOND takes them (`viewers(src, null)`, `orange(T, 2)`). Darkness is ignored past a seam, as dview() ignores it.

/// The turf an area query around `center` stands on, for the seam part: the center itself or its loc when that is a turf (a query from inside a
/// container stays the builtin's).
/proc/exterior_query_turf(atom/center) as /turf
	if(isturf(center))
		return center
	return (center && isturf(center.loc)) ? center.loc : null

/// viewers() through the seams: the mobs that can see `center` (BYOND's), and beside a seam those on the canonical cells past it that a clear
/// canonical line joins to the center.
/proc/exterior_viewers(a /*: num|text|/atom|null */ = null, b /*: num|text|/atom|null */ = null) as /list /*returns: list(/mob)*/
	var/atom/center = isatom(a) ? a : b
	var/depth = isatom(a) ? b : a
	if(isnull(depth))
		depth = world.view
	. = center ? viewers(depth, center) : viewers(depth)
	if(length(GLOB.exterior_route_levels))
		. = exterior_seam_mobs(., depth, center)

/// hearers() through the seams, as exterior_viewers().
/proc/exterior_hearers(a /*: num|text|/atom|null */ = null, b /*: num|text|/atom|null */ = null) as /list /*returns: list(/mob)*/
	var/atom/center = isatom(a) ? a : b
	var/depth = isatom(a) ? b : a
	if(isnull(depth))
		depth = world.view
	. = center ? hearers(depth, center) : hearers(depth)
	if(length(GLOB.exterior_route_levels))
		. = exterior_seam_mobs(., depth, center)

/// The mobs of `found` (a viewers() or hearers() list around `center`) with the backing atoms past the center's grid dropped and the mobs on the
/// canonical cells past the seam added. `found` itself when the window is inside the center's grid.
/proc/exterior_seam_mobs(list/found /*: list(/mob) */, depth /*: num|text */, atom/center) as /list /*returns: list(/mob)*/
	var/turf/T = exterior_query_turf(center)
	if(!T)
		return found
	var/list/across /*: list(/atom) */ = exterior_view(found, depth, T, INVISIBILITY_MAXIMUM)
	if(across == found)
		return found
	. = list()
	for(var/mob/M in across)
		. += M

/// range() through the seams: what stands within `dist` tiles of `center` (BYOND's), and beside a seam the canonical cells past it with their
/// contents in place of the raw cells there (no line of sight, as range() asks none).
/proc/exterior_range(a /*: num|text|/atom|null */ = null, b /*: num|text|/atom|null */ = null) as /list /*returns: list(/atom)*/
	var/atom/center = isatom(a) ? a : b
	var/dist = isatom(a) ? b : a
	if(isnull(dist))
		dist = world.view
	. = center ? range(dist, center) : range(dist)
	if(length(GLOB.exterior_route_levels))
		. = exterior_square(., dist, center)

/// orange() through the seams, as exterior_range() (the center itself left out, as orange() leaves it).
/proc/exterior_orange(a /*: num|text|/atom|null */ = null, b /*: num|text|/atom|null */ = null) as /list /*returns: list(/atom)*/
	var/atom/center = isatom(a) ? a : b
	var/dist = isatom(a) ? b : a
	if(isnull(dist))
		dist = world.view
	. = center ? orange(dist, center) : orange(dist)
	if(length(GLOB.exterior_route_levels))
		. = exterior_square(., dist, center)

/// view() through the seams from `center`: BYOND's view, and beside a seam the canonical cells past it that a clear canonical line reaches
/// (exterior_view(); a mob center keeps its see_invisible). Arguments in either order and either optional, as view() takes them.
/proc/exterior_seen(a /*: num|text|/atom|null */ = null, b /*: num|text|/atom|null */ = null) as /list /*returns: list(/atom)*/
	var/atom/center = isatom(a) ? a : b
	var/dist = isatom(a) ? b : a
	if(isnull(dist))
		dist = world.view
	. = center ? view(dist, center) : view(dist)
	if(length(GLOB.exterior_route_levels))
		. = exterior_seen_across(., dist, center)

/// oview() through the seams, as exterior_seen() (the center and what it holds left out, as oview() leaves them).
/proc/exterior_oview(a /*: num|text|/atom|null */ = null, b /*: num|text|/atom|null */ = null) as /list /*returns: list(/atom)*/
	var/atom/center = isatom(a) ? a : b
	var/dist = isatom(a) ? b : a
	if(isnull(dist))
		dist = world.view
	. = center ? oview(dist, center) : oview(dist)
	if(length(GLOB.exterior_route_levels))
		. = exterior_seen_across(., dist, center)

/// The seam part of exterior_seen() and exterior_oview(): `found` with the canonical cells past the center's grid in place of the raw ones there.
/proc/exterior_seen_across(list/found /*: list(/atom) */, dist /*: num|text */, atom/center) as /list /*returns: list(/atom)*/
	var/turf/T = exterior_query_turf(center)
	if(!T)
		return found
	var/mob/viewer = ismob(center) ? center : null
	return exterior_view(found, dist, T, viewer ? viewer.see_invisible : 0)

/// `thing in view(dist, viewer)` through the seams: the builtin first; with a route live, a thing on another level of the viewer's route deck is
/// in view when it is within `dist` canonical cells and can_see() (which steps through the route) finds a clear line to it.
/proc/exterior_in_view(atom/thing, atom/viewer, dist = world.view as num) as num
	if(thing in view(dist, viewer))
		return TRUE
	if(!length(GLOB.exterior_route_levels) || !thing || !viewer)
		return FALSE
	var/turf/here = get_turf(viewer)
	var/turf/there = get_turf(thing)
	if(!here || !there || here.z == there.z || !exterior_frame_pair(here, there))
		return FALSE
	return exterior_deck_within(here, there, dist) && !!can_see(here, there, dist)

/// A range() or orange() list `raw` of `dist` around `center` through the route: unchanged off a route, for a text range, and while the square lies
/// in the center's grid; else the raw cells past the grid leave and the canonical cells there join, each with its contents.
/proc/exterior_square(list/raw /*: list(/atom) */, dist /*: num|text */, atom/center) as /list /*returns: list(/atom)*/
	var/turf/T = exterior_query_turf(center)
	if(!T || !isnum(dist))
		return raw
	var/datum/exterior_route/R = exterior_route_on(T.z)
	if(!R)
		return raw
	var/list/box /*: list(num) */ = R.grid_box(T)
	var/list/c /*: list(num) */ = R.canonical_of(T)
	if(!box || (c[1] - dist >= box[1] && c[1] + dist <= box[3] && c[2] - dist >= box[2] && c[2] + dist <= box[4]))
		return raw
	var/ox = T.x - c[1]
	var/oy = T.y - c[2]
	. = list()
	var/list/out /*: list(/atom) */ = .
	for(var/atom/A as anything in raw)
		var/turf/AT = isarea(A) ? null : get_turf(A)
		if(!AT || AT.z != T.z)
			out += A
			continue
		var/cx = AT.x - ox
		var/cy = AT.y - oy
		if(cx >= box[1] && cx <= box[3] && cy >= box[2] && cy <= box[4])
			out += A
	for(var/dy in -dist to dist)
		for(var/dx in -dist to dist)
			var/cx = c[1] + dx
			var/cy = c[2] + dy
			if(cx >= box[1] && cx <= box[3] && cy >= box[2] && cy <= box[4])
				continue
			var/turf/real = R.owner_turf(cx, cy, c[3], c[4])
			if(!real)
				continue
			out += real
			out += real.contents

/mob/dview
	invisibility = INVISIBILITY_ABSTRACT
	density = FALSE

	anchored = TRUE

	see_in_dark = 1e6

/// We don't want to be in any mob registry; we're a dummy not a mob.
/mob/dview/skips_registry(registry_id as text)
	return TRUE

// The shared dview mob refuses deletion unless forced, then is replaced.
/mob/dview/lifecycle_keep(force as num)
	stack_trace("Attempt to delete the dview_mob: [log_info_line(src)]")
	return !force

/mob/dview/on_destroy(force as num)
	GLOB.dview_mob = new
	..()

// Displays something as commonly used (non-submultiples) SI units.
//ultra range (no limitations on distance, faster than range for distances > 8); including areas drastically decreases performance
/proc/urange(dist=0 as num, atom/center=null, orange=0 as num, areas=0 as num) as /list /*returns: list(/area|/atom|/turf)*/
	if(!dist)
		if(!orange)
			return list(center)
		else
			return list()

	if(!get_turf(center))
		return list()

	var/list/turfs /*: list(/turf) */ = RANGE_TURFS(dist, center)
	if(orange)
		turfs -= get_turf(center)
	. = list()
	for(var/turf/T as anything in turfs)
		. += T
		. += T.contents
		if(areas)
			. |= T.loc

/proc/spiral_range(dist = 0 as num, atom/center = null, orange = FALSE as num) as /list /*returns: list(/atom|/turf)*/
	var/list/atom_list /*: list(/atom|/turf) */ = list()
	var/turf/t_center = get_turf(center)
	if(!t_center)
		return list()

	if(!orange)
		atom_list += t_center
		atom_list += t_center.contents

	if(!dist)
		return atom_list

	var/turf/checked_turf
	var/y
	var/x
	var/c_dist = 1

	while( c_dist <= dist )
		y = t_center.y + c_dist
		x = t_center.x - c_dist + 1
		for(x in x to t_center.x + c_dist)
			checked_turf = locate(x, y, t_center.z)
			if(checked_turf)
				atom_list += checked_turf
				atom_list += checked_turf.contents

		y = t_center.y + c_dist - 1
		x = t_center.x + c_dist
		for(y in t_center.y - c_dist to y)
			checked_turf = locate(x, y, t_center.z)
			if(checked_turf)
				atom_list += checked_turf
				atom_list += checked_turf.contents

		y = t_center.y - c_dist
		x = t_center.x + c_dist - 1
		for(x in t_center.x - c_dist to x)
			checked_turf = locate(x, y, t_center.z)
			if(checked_turf)
				atom_list += checked_turf
				atom_list += checked_turf.contents

		y = t_center.y - c_dist + 1
		x = t_center.x - c_dist
		for(y in y to t_center.y + c_dist)
			checked_turf = locate(x, y, t_center.z)
			if(checked_turf)
				atom_list += checked_turf
				atom_list += checked_turf.contents
		c_dist++

	return atom_list

/*
	get_holder_at_turf_level(): Similar to get_turf(), will return the "highest up" holder of this atom, excluding the turf.
	Example: A fork inside a box inside a locker will return the locker. Essentially, get_just_before_turf().
*/ //Credit to /vg/
