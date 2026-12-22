// Footprints in a cell grid (code/library/containers/cell_grid.dm) of what is not an item. An item's is /obj/item/grid_footprint()
// (code/content/items/item_rules.dm), a closet's /obj/structure/closet/grid_footprint().

/// A creature's cells by mob_size band (miniscule, tiny, small, medium, large, bigger): a mouse one, a cat four, a person twenty (4x5: two fit a
/// locker's 8x5 side by side).
GLOBAL_LIST_INIT(mob_footprints, list(list(1, 1), list(2, 2), list(2, 4), list(4, 5), list(5, 6), list(8, 5))) //: list(list(num))

/// A creature's cells: its mob_size band's shape scaled by its size (size_multiplier: a micro at a quarter size takes a quarter of each side), rounded,
/// at least 1x1. A creature too big for a grid has no room in it.
/mob/living/grid_footprint()
	var/list/base /*: list(num) */
	if(mob_size <= MOB_MINISCULE)
		base = GLOB.mob_footprints[1]
	else if(mob_size <= MOB_TINY)
		base = GLOB.mob_footprints[2]
	else if(mob_size <= MOB_SMALL)
		base = GLOB.mob_footprints[3]
	else if(mob_size <= MOB_MEDIUM)
		base = GLOB.mob_footprints[4]
	else if(mob_size <= MOB_LARGE)
		base = GLOB.mob_footprints[5]
	else
		base = GLOB.mob_footprints[6]
	var/scale = size_multiplier || 1
	if(scale == 1)
		return base
	return list(max(1, round(base[1] * scale)), max(1, round(base[2] * scale)))

/// A creature carried as an item (a micro, a mouse picked up) takes its own scaled cells, in a bag or anywhere else.
/obj/item/holder/grid_footprint()
	return held_mob ? held_mob.grid_footprint() : ..()

CAPABILITIES_PART(/mob/living, living_grid_resize)
	on_change(nameof(size_multiplier), ANY, then(PROC_REF(grid_resized)))

/// Resized while stored in a cell grid (itself, or the holder item it is carried as): it is placed again for its new size, and when no rectangle is
/// free for it any more it is put out where the grid's holder is.
/mob/living/proc/grid_resized(datum/act/A) as null
	var/atom/movable/stored = istype(loc, /obj/item/holder) ? loc : src
	var/atom/grid_holder = stored.loc
	var/datum/capability/lib/cell_grid/G = cell_grid_of(grid_holder)
	if(!G || !(stored in G.things_in(grid_holder)))
		return
	var/list/occ = G.occupancy(grid_holder, stored)
	var/cell = cell_placement(stored, grid_holder)
	if(cell && G.fits_at(grid_holder, stored, cell, occ))
		return
	var/list/fp /*: list(num) */ = cell_footprint(stored)
	var/spot = G.first_free(grid_holder, stored, occ)
	if(spot)
		cell_place_set(stored, grid_holder, spot)
		cell_grid_changed(grid_holder)
		log_world("CELL_GRID: [key_name(src)] resized to [size_multiplier] ([fp[1]]x[fp[2]]) in [grid_holder] ([grid_holder.type]): moved to [CELL_X(spot)],[CELL_Y(spot)]")
		cell_grid_refresh(grid_holder)
		return
	var/turf/out = get_turf(grid_holder)
	log_world("CELL_GRID: [key_name(src)] resized to [size_multiplier] ([fp[1]]x[fp[2]]) no longer fits [grid_holder] ([grid_holder.type]): put out at [out?.x],[out?.y],[out?.z]")
	cell_place_set(stored, null, null)
	if(out)
		move_into(out, null, stored, null, null, TRUE)
	cell_grid_refresh(grid_holder)

/// A thing taken out of a holder's cell grid (cell_grid_take()) comes to a free hand, else drops at the user's feet.
/mob/living/grid_receive(atom/movable/thing, atom/from)
	if(isitem(thing) && put_in_hands(thing))
		return TRUE
	var/turf/T = get_turf(src)
	return T && move_into(T, null, thing, src)
