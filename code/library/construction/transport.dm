/turf/replace_surface(type /*: path */)
	return ChangeTurf(type)

/atom/movable/move_for_construction(atom/holder)
	return forceMove(holder)
