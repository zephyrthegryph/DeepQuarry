//Will return the contents of an atom recursivly to a depth of 'searchDepth'
/atom/proc/GetAllContents(searchDepth = 5 as num) as /list /*returns: list(/atom)*/
	var/list/toReturn = list()
	for(var/atom/part in contents)
		toReturn += part
		if(contents_count(part) && searchDepth)
			toReturn += part.GetAllContents(searchDepth - 1)

	return toReturn

//Step-towards method of determining whether one atom can see another. Similar to viewers()
/proc/can_see(atom/source, atom/target, length=5 as num) as num // I couldn't be arsed to do actual raycasting :I This is horribly inaccurate.
	var/turf/current = get_turf(source)
	var/turf/target_turf = get_turf(target)
	var/steps = 0

	if(!current || !target_turf)
		return 0

	while(current != target_turf)
		if(steps > length) return 0
		if(current.opacity) return 0
		for(var/atom/A in turf_contents_of_type(current, /atom))
			if(A.opacity) return 0
		// get_step_towards() through the continuous exterior's seams (the same step inside one grid and with no live route): a step onto a
		// page that is not resident is unknown, so nothing is seen past it.
		current = exterior_get_step(current, exterior_get_dir(current, target_turf))
		if(!current) return 0
		steps++

	return 1

/proc/is_blocked_turf(turf/T) as num
	var/cant_pass = 0
	if(T.density) cant_pass = 1
	for(var/atom/A in turf_contents_of_type(T, /atom))
		if(A.density)//&&A.anchored
			cant_pass = 1
	return cant_pass

/* //If you uncomment and use this I will assimilate you. -C.L.
//Takes: Anything that could possibly have variables and a varname to check.
//Returns: 1 if found, 0 if not.
*/

/datum/coords //Simple datum for storing coordinates.
	var/x_pos = null as num|null
	var/y_pos = null as num|null
	var/z_pos = null //: num|null

/proc/get(atom/current, type /*: path */) as /atom
	while(current)
		if(istype(current, type))
			return current
		current = current.loc
	return null

/proc/get_turf_or_move(turf/location) as /turf
	return get_turf(location)

/proc/istool(O /*: /atom */) as num
	if(O && is_type_in_list(O, GLOB.common_tools))
		return 1
	return 0

/proc/gotwallitem(loc /*: /atom */, dir as num) as num
	for(var/obj/O in contents_of(loc))
		if(O.flags & WALL_ITEM)
			//Direction works sometimes
			if(O.dir == dir)
				return 1

			//Some stuff doesn't use dir properly, so we need to check pixel instead
			switch(dir)
				if(SOUTH)
					if(O.pixel_y > 10)
						return 1
				if(NORTH)
					if(O.pixel_y < -10)
						return 1
				if(WEST)
					if(O.pixel_x > 10)
						return 1
				if(EAST)
					if(O.pixel_x < -10)
						return 1

	//Some stuff is placed directly on the wallturf (signs)
	for(var/obj/O in get_step(loc, dir))
		if(O.flags & WALL_ITEM)
			if(O.pixel_x == 0 && O.pixel_y == 0)
				return 1
	return 0

/proc/screen_loc2turf(scr_loc as text, turf/origin) as /turf
	var/tX = splittext(scr_loc, ",")
	var/tY = splittext(tX[2], ":")
	var/tZ = origin.z
	tY = tY[1]
	tX = splittext(tX[1], ":")
	tX = tX[1]
	tX = max(1, min(world.maxx, origin.x + (text2num(tX) - (world.view + 1))))
	tY = max(1, min(world.maxy, origin.y + (text2num(tY) - (world.view + 1))))
	return locate(tX, tY, tZ)

/proc/get_holder_at_turf_level(const/atom/movable/O) as /atom
	if(!istype(O)) //atom/movable does not include areas
		return
	var/atom/A
	for(A=O, A && !isturf(A.loc), A=A.loc);  // semicolon is for the empty statement
	return A

/// A key for the light this atom casts (range, power, colour), compared before and after a first draw to see whether the draw moved it (look_stamp.dm,
/// lazy first draw). The host has no lighting; code/content/lighting/lighting_atom.dm answers.
/atom/proc/look_light_key() as text
	return null

/// The turf whose contents a client sees through this turf (open space shows the level below), or null. The host has no levels;
/// code/content/behaviours/turf_transparency.dm answers. gaze_view_keys() follows it so a client holds the chunks below open space.
/turf/proc/seen_through() as /turf
	return null
