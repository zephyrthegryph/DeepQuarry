// Expedition terrain helpers: the walkability test and the carve region bounds.

// Shared test: a turf a crew can stand on and content can spawn on — non-dense
// and not open space. Used by floor scans across the system so any biome's
// ground (cave rock, grass, station plating) is recognised.
/proc/expedition_is_walkable(turf/T) as num
	return isturf(T) && !T.density && !istype(T, /turf/space)

/proc/expedition_region_min_x() as num
	return max(2, round((world.maxx - min(EXP_REGION_SIZE, world.maxx - 4)) / 2))

/proc/expedition_region_min_y() as num
	return max(2, round((world.maxy - min(EXP_REGION_SIZE, world.maxy - 4)) / 2))
