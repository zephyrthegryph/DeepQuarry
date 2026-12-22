/datum/holodeck_program
	var/target //: path|text|null
	var/list/ambience = null //: list(/file)

/datum/holodeck_program/New(target /*: path|text|null */, list/ambience /*: list(/file)|null */ = null)
	src.target = target
	src.ambience = ambience
