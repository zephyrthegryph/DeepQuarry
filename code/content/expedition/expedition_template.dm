// Blank vacuum volume a fresh expedition station is built inside. Keeping the
// template as space prevents unused map bounds from appearing as an asteroid
// around the generated hull.
/datum/map_template/expedition_site
	name = "Expedition Site"
	blank_vacuum = TRUE
	mappath = "maps/expedition/expedition_blank.dmm"

// Hand-authored Southern Cross engine bay retained for the map reader fixture.
/datum/map_template/expedition_engine
	name = "Derelict Engine Bay"
	mappath = "maps/submaps/engine_submaps/southern_cross/engine_sme.dmm"
	annihilate = TRUE
