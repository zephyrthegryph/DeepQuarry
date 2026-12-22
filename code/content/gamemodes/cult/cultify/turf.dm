/turf/proc/cultify() as null
	ChangeTurf(/turf/space)
	return

/turf/simulated/floor/cultify()
	//todo: flooring datum cultify check
	cultify_floor()

/turf/simulated/shuttle/floor/cultify()
	cultify_floor()

/turf/simulated/shuttle/floor4/cultify()
	cultify_floor()

/turf/simulated/shuttle/wall/cultify()
	cultify_wall()

/turf/simulated/wall/cultify()
	cultify_wall()

/turf/simulated/shuttle/wall/alien/cultify()
	return

/turf/simulated/flesh/cultify()
	return

/turf/simulated/gore/cultify() //The flesh is too strong for your occult magic.
	return

/turf/simulated/goreeyes/cultify()
	return

/turf/simulated/wall/cult/cultify()
	return

/turf/open/fixed/wall/cult/cultify()
	return

/turf/open/fixed/beach/cultify()
	return

/turf/open/fixed/floor/cultify()
	cultify_floor()

/turf/open/fixed/wall/cultify()
	cultify_wall()

/turf/proc/cultify_floor() as null
	if((icon_state != "cult")&&(icon_state != "cult-narsie"))
		name = "engraved floor"
		set_icon_state("cult")

/turf/proc/cultify_wall() as null
	ChangeTurf(/turf/open/fixed/wall/cult)
