// Footprints in a cell grid (code/library/containers/cell_grid.dm) of what is not an item. An item's is /obj/item/grid_footprint()
// (code/content/items/item_rules.dm), a closet's /obj/structure/closet/grid_footprint().

/// A creature's cells by mob_size band (miniscule, tiny, small, medium, large, bigger): a mouse one, a cat four, a person twenty (4x5: two fit a
/// locker's 8x5 side by side).
GLOBAL_LIST_INIT(mob_footprints, list(list(1, 1), list(2, 2), list(2, 4), list(4, 5), list(5, 6), list(8, 5)))

/mob/living/grid_footprint()
	if(mob_size <= MOB_MINISCULE)
		return GLOB.mob_footprints[1]
	if(mob_size <= MOB_TINY)
		return GLOB.mob_footprints[2]
	if(mob_size <= MOB_SMALL)
		return GLOB.mob_footprints[3]
	if(mob_size <= MOB_MEDIUM)
		return GLOB.mob_footprints[4]
	if(mob_size <= MOB_LARGE)
		return GLOB.mob_footprints[5]
	return GLOB.mob_footprints[6]
