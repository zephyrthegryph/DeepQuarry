// The level map (which levels join the one above) is the mapping system's z_links_up, read through mapping_z_links_up().

// If the height is more than 1, we mark all contained levels as connected.
CAPABILITIES(/obj/effect/landmark/map_data)
	configure(map_resolver(GLOBAL_PROC_REF(resolve_map_data), reads = list("height")))

/// The map resolver of map data: marks the levels below this one (height) as connected.
/proc/resolve_map_data(atom/loc, path /*: path */, list/varedits /*: record(height = num|null) */) as num
	var/obj/effect/landmark/map_data/P /*: path /obj/effect/landmark/map_data */ = path
	var/turf/T = get_turf(loc)
	if(!T)
		return TRUE
	var/height = MAP_VAR(P, varedits, height)
	for(var/i = (T.z - height + 1) to (T.z - 1))
		SSmapping.link_level_up(i)
	return TRUE

// The vertical helpers read the logical deck links (SSmapping.deck_above()/deck_below(), code/world/systems/mapping_api.dm): the one place that
// says which level is above which (continuous_space.md step 4). A deck above is found through the link, never as z + 1, and the turf over a
// cell is SSmapping.vertical_turf()'s: the linked deck's x, y plus the link's shift (a deck whose origin is not the one below it). A page of the
// exterior route is on a backing level, linked to nothing: up and down from it are edge_target()'s and exterior_vertical_step()'s.

/proc/HasAbove(z as num) as num
	return !isnull(SSmapping?.deck_above(z))

/proc/HasBelow(z as num) as num
	return !isnull(SSmapping?.deck_below(z))

/proc/GetAbove(atom/atom) as /turf
	var/turf/turf = get_turf(atom)
	if(!turf)
		return null
	return SSmapping?.vertical_turf(turf, UP)

/proc/GetBelow(atom/atom) as /turf
	var/turf/turf = get_turf(atom)
	if(!turf)
		return null
	return SSmapping?.vertical_turf(turf, DOWN)

/// z and every level linked to it, z first, then the decks below it (nearest first), then the decks above it (nearest first).
/proc/GetConnectedZlevels(z as num) as /list /*returns: list(num)*/
	. = list(z)
	var/down /*: num|null */ = SSmapping?.deck_below(z)
	while(!isnull(down) && !(down in .))
		. += down
		down = SSmapping.deck_below(down)
	var/up /*: num|null */ = SSmapping?.deck_above(z)
	while(!isnull(up) && !(up in .))
		. += up
		up = SSmapping.deck_above(up)

/proc/AreConnectedZLevels(zA as num, zB) as num
	return zA == zB || (zB in GetConnectedZlevels(zA))

/proc/get_zstep(ref /*: /obj/machinery/smartfridge/chemistry/chemvator/down|/obj/structure/cable|/obj/structure/ladder_assembly */, dir as num) as /turf
	if(dir == UP)
		. = GetAbove(ref)
	else if (dir == DOWN)
		. = GetBelow(ref)
	else
		. = get_step(ref, dir)
