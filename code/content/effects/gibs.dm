/// Sprays the gibs of pattern `gibber_type` (an /obj/effect/gibspawner type) at `location`; `temperature` (K, optional) is what the gibbed body was
/// at, and every gib starts there.
/proc/gibs(atom/location, datum/dna/MobDNA, gibber_type /*: /obj/effect/gibspawner|path */ = /obj/effect/gibspawner/generic, fleshcolor as text, bloodcolor as text, temperature as num) as null
	var/obj/effect/gibspawner/P = gibber_type
	if(!fleshcolor)
		fleshcolor = initial(P.fleshcolor)
	if(!bloodcolor)
		bloodcolor = initial(P.bloodcolor)
	if(initial(P.sparks))
		fx_sparks(get_turf(location), 2)
	for(var/list/row as anything in gib_pattern(gibber_type))
		var/gib_type = row[1]
		var/amount = row[2]
		if(amount < 0) // 0 to 2
			amount = rand(0, 2)
		var/list/directions = row[3]
		for(var/j in 1 to amount)
			if(gibber_type == /obj/effect/gibspawner/generic && !MobDNA && !fleshcolor && !bloodcolor && isturf(location) && SSexplosions?.stage_fragment(location, gib_type, directions, temperature))
				continue
			spray_gib(location, gib_type, directions, MobDNA, fleshcolor, bloodcolor, temperature)

/proc/spray_gib(atom/location, gib_type, list/directions /*: list(num) */, datum/dna/MobDNA, fleshcolor as text, bloodcolor as text, temperature as num, elapsed = 0 as num) as null
	var/started = TICK_USAGE
	var/obj/effect/decal/cleanable/blood/gibs/gib = new gib_type(location)
	KM_SLOW_INNER(started, "construct [gib_type]")
	started = TICK_USAGE
	// Apply human species colouration to masks.
	if(fleshcolor)
		gib.set_fleshcolor(fleshcolor)
	if(bloodcolor)
		gib.set_basecolor(bloodcolor)
	gib.inherit_heat(temperature)
	gib.add_blooddna(MobDNA, null) // initializes forensic data on demand
	KM_SLOW_INNER(started, "colour, heat and forensics [gib_type]")
	if(isturf(location) && length(directions))
		if(elapsed)
			gib.streak_async(directions, elapsed)
		else
			gib.streak(directions)

/// Gib patterns: rows of list(gib type, amount (-1: 0 to 2), streak directions).
GLOBAL_LIST_INIT(gib_pattern_generic, list( //: list(tuple(path /obj/effect/decal/cleanable/blood/gibs, num, list(num)))
	list(/obj/effect/decal/cleanable/blood/gibs, 2, list(WEST, NORTHWEST, SOUTHWEST, NORTH)), \
	list(/obj/effect/decal/cleanable/blood/gibs, 2, list(EAST, NORTHEAST, SOUTHEAST, SOUTH)), \
	list(/obj/effect/decal/cleanable/blood/gibs/core, 1, list()) \
))
GLOBAL_LIST_INIT(gib_pattern_human, list( //: list(tuple(path /obj/effect/decal/cleanable/blood/gibs, num, list(num)))
	list(/obj/effect/decal/cleanable/blood/gibs, 1, list(NORTH, NORTHEAST, NORTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/down, 1, list(SOUTH, SOUTHEAST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs, 1, list(WEST, NORTHWEST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs, 1, list(EAST, NORTHEAST, SOUTHEAST)), \
	list(/obj/effect/decal/cleanable/blood/gibs, 1, list(NORTH, SOUTH, EAST, WEST, NORTHEAST, NORTHWEST, SOUTHEAST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs, -1, list(NORTH, SOUTH, EAST, WEST, NORTHEAST, NORTHWEST, SOUTHEAST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/core, 1, list()) \
))
GLOBAL_LIST_INIT(gib_pattern_robot, list( //: list(tuple(path /obj/effect/decal/cleanable/blood/gibs, num, list(num)))
	list(/obj/effect/decal/cleanable/blood/gibs/robot/up, 1, list(NORTH, NORTHEAST, NORTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/robot/down, 1, list(SOUTH, SOUTHEAST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/robot, 1, list(WEST, NORTHWEST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/robot, 1, list(EAST, NORTHEAST, SOUTHEAST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/robot, 1, list(NORTH, SOUTH, EAST, WEST, NORTHEAST, NORTHWEST, SOUTHEAST, SOUTHWEST)), \
	list(/obj/effect/decal/cleanable/blood/gibs/robot/limb, -1, list(NORTH, SOUTH, EAST, WEST, NORTHEAST, NORTHWEST, SOUTHEAST, SOUTHWEST)) \
))

/// The gib pattern of an /obj/effect/gibspawner type (a shared GLOB list; don't modify it).
/proc/gib_pattern(gibber_type /*: path */) as /list /*returns: list(tuple(path /obj/effect/decal/cleanable/blood/gibs, num, list(num)))*/
	if(ispath(gibber_type, /obj/effect/gibspawner/robot))
		return GLOB.gib_pattern_robot
	if(ispath(gibber_type, /obj/effect/gibspawner/human))
		return GLOB.gib_pattern_human
	return GLOB.gib_pattern_generic

/// A mapped gib spray: resolved at map time into its gibs.
/obj/effect/gibspawner
	var/sparks = 0 as num //whether sparks spread
	var/fleshcolor as text|null //Used for gibbed humans.
	var/bloodcolor as text|null //Used for gibbed humans.
	invisibility = INVISIBILITY_BADMIN // So a badmin can go view these by changing their see_invisible.
	icon = 'icons/effects/map_effects.dmi'
	icon_state = "gibspawn"

CAPABILITIES(/obj/effect/gibspawner)
	map_resolver(GLOBAL_PROC_REF(resolve_gibspawner), reads = list("bloodcolor", "fleshcolor"))

/proc/resolve_gibspawner(atom/loc, path /*: path */, list/varedits /*: record(fleshcolor = text|null, bloodcolor = text|null) */) as num
	var/obj/effect/gibspawner/P /*: path /obj/effect/gibspawner */ = path
	gibs(loc, null, path, MAP_VAR(P, varedits, fleshcolor), MAP_VAR(P, varedits, bloodcolor))
	return TRUE
