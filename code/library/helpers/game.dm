//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:31

/proc/is_on_same_plane_or_station(z1 as num, z2 as num) as num
	if(z1 == z2)
		return 1
	if((z1 in using_map.station_levels) &&	(z2 in using_map.station_levels))
		return 1
	return 0

/proc/get_area(atom/A) as /area
	READS_FROM(A) // area lookup follows the supplied atom location
	READS_FROM() // where a thing stands is asked when a choice is made, never cached
	if(isarea(A))
		return A
	var/turf/T = get_turf(A)
	return T ? T.loc : null

/proc/get_area_name(atom/X, format_text = FALSE as num) as text
	var/area/A = isarea(X) ? X : get_area(X)
	if(!A)
		return null
	return format_text ? strip_improper(A.name) : A.name

/** Checks if any living humans are in a given area. */
/proc/area_is_occupied(area/myarea) as num
	// Testing suggests looping over REGISTRY_MEMBERS(REGISTRY_HUMANS) is quicker than looping over area contents
	for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_HUMANS))
		if(H.stat >= DEAD) //Conditions for exclusion here, like if disconnected people start blocking it.
			continue
		var/area/A = get_area(H)
		if(A == myarea) //The loc of a turf is the area it is in.
			return 1
	return 0

/proc/in_range(atom/source, atom/user) as num
	READS_FROM() // positions are asked when a choice is made, never cached
	// Through the continuous exterior's seams: a deck cell and a page cell canonically next to each other are in range (exterior_dist() is get_dist()
	// with no live route).
	if(exterior_dist(source, user) <= 1)
		return 1

	return 0 //not in range and not telekinetic

// Like view but bypasses luminosity check

/proc/hear(range as num, atom/source) as /list /*returns: list(/atom)*/

	var/lum = source.luminosity
	source.luminosity = 6

	var/list/heard /*: list(/atom) */ = view(range, source)
	source.luminosity = lum
	// Across a page seam of the continuous exterior: the canonical cells (exterior_view(), code/world/systems/mapping_exterior.dm).
	if(length(GLOB.exterior_route_levels))
		var/mob/viewer = ismob(source) ? source : null
		heard = exterior_view(heard, range, source, viewer ? viewer.see_invisible : 0)

	return heard


/// The map's z-level classes change only when a level is registered (a sector loads); a question about them is asked of the map as it is now
/// (read_once: the asker samples it, and a menu that asked is rebuilt on each read).
/proc/isStationLevel(level as num) as num
	return read_once(level in using_map.station_levels)

/proc/isContactLevel(level as num) as num
	return read_once(level in using_map.contact_levels)

/proc/isNotStationLevel(level as num) as num
	return !isStationLevel(level)

/proc/isPlayerLevel(level as num) as num
	READS_FROM() // the map's level list, no entity state
	return read_once(level in using_map.player_levels)

/proc/isAdminLevel(level as num) as num
	return read_once(level in using_map.admin_levels)

/proc/isNotAdminLevel(level as num) as num
	return !isAdminLevel(level)

/proc/circlerange(atom/center,radius=3 as num) as /list /*returns: list(/atom)*/

	var/turf/centerturf = get_turf(center)
	if(!centerturf)
		return list()
	var/list/turfs /*: list(/atom) */ = new/list()
	var/rsq = radius * (radius+0.5)

	// Through the continuous exterior's page seams: the canonical square and the canonical offsets (range() and raw offsets with no live route).
	var/seams = length(GLOB.exterior_route_levels)
	for(var/atom/T in (seams ? exterior_range(radius, centerturf) : range(radius, centerturf)))
		var/list/d /*: list(num) */ = seams ? exterior_frame_delta(centerturf, T) : null
		var/dx = d ? d[1] : T.x - centerturf.x
		var/dy = d ? d[2] : T.y - centerturf.y
		if(dx*dx + dy*dy <= rsq)
			turfs += T

	return turfs

/proc/circleview(atom/center,radius=3 as num) as /list /*returns: list(/atom)*/

	var/turf/centerturf = get_turf(center)
	if(!centerturf)
		return list()
	var/list/atoms /*: list(/atom) */ = new/list()
	var/rsq = radius * (radius+0.5)

	// Through the continuous exterior's page seams: the canonical view and the canonical offsets (view() and raw offsets with no live route).
	var/seams = length(GLOB.exterior_route_levels)
	for(var/atom/A in (seams ? exterior_seen(radius, centerturf) : view(radius, centerturf)))
		var/list/d /*: list(num) */ = seams ? exterior_frame_delta(centerturf, A) : null
		var/dx = d ? d[1] : A.x - centerturf.x
		var/dy = d ? d[2] : A.y - centerturf.y
		if(dx*dx + dy*dy <= rsq)
			atoms += A

	return atoms

/proc/trange(rad = 0 as num, atom/centre = null) as /list /*returns: list(/turf)*/ //alternative to range (ONLY processes turfs and thus less intensive)
	if(!centre)
		return

	var/turf/x1y1 = locate(((centre.x-rad)<1 ? 1 : centre.x-rad),((centre.y-rad)<1 ? 1 : centre.y-rad),centre.z)
	var/turf/x2y2 = locate(((centre.x+rad)>world.maxx ? world.maxx : centre.x+rad),((centre.y+rad)>world.maxy ? world.maxy : centre.y+rad),centre.z)
	return block(x1y1,x2y2)

/proc/get_dist_euclidian(atom/Loc1 as turf|mob|obj,atom/Loc2 as turf|mob|obj) as num
	var/dx = Loc1.x - Loc2.x
	var/dy = Loc1.y - Loc2.y

	var/dist = sqrt(dx**2 + dy**2)

	return dist

/proc/circlerangeturfs(atom/center,radius=3 as num) as /list /*returns: list(/turf)*/

	var/turf/centerturf = get_turf(center)
	if(!centerturf)
		return list()
	var/list/turfs /*: list(/turf) */ = new/list()
	var/rsq = radius * (radius+0.5)

	// Through the continuous exterior's page seams: the canonical square and the canonical offsets (range() and raw offsets with no live route).
	var/seams = length(GLOB.exterior_route_levels)
	for(var/turf/T in (seams ? exterior_range(radius, centerturf) : range(radius, centerturf)))
		var/list/d /*: list(num) */ = seams ? exterior_frame_delta(centerturf, T) : null
		var/dx = d ? d[1] : T.x - centerturf.x
		var/dy = d ? d[2] : T.y - centerturf.y
		if(dx*dx + dy*dy <= rsq)
			turfs += T
	return turfs

/proc/circleviewturfs(atom/center,radius=3 as num) as /list /*returns: list(/turf)*/		//Is there even a diffrence between this proc and circlerangeturfs()?

	var/turf/centerturf = get_turf(center)
	if(!centerturf)
		return list()
	var/list/turfs /*: list(/turf) */ = new/list()
	var/rsq = radius * (radius+0.5)

	// Through the continuous exterior's page seams: the canonical view and the canonical offsets (view() and raw offsets with no live route).
	var/seams = length(GLOB.exterior_route_levels)
	for(var/turf/T in (seams ? exterior_seen(radius, centerturf) : view(radius, centerturf)))
		var/list/d /*: list(num) */ = seams ? exterior_frame_delta(centerturf, T) : null
		var/dx = d ? d[1] : T.x - centerturf.x
		var/dy = d ? d[2] : T.y - centerturf.y
		if(dx*dx + dy*dy <= rsq)
			turfs += T
	return turfs



// Will recursively loop through an atom's contents and check for mobs, then it will loop through every atom in that atom's contents.
// It will keep doing this until it checks every content possible. This will fix any problems with mobs, that are inside objects,
// being unable to hear people due to being in a box within a bag.

/proc/recursive_content_check(atom/O,  list/L /*: list(/obj|/mob) */ = list(), recursion_limit = 3 as num, client_check = 1 as num, sight_check = 1 as num, include_mobs = 1 as num, include_objects = 1 as num, ignore_show_messages = 0 as num) as /list /*returns: list(/obj|/mob)*/

	if(!recursion_limit)
		return L

	for(var/I in contents_of(O))

		if(ismob(I))
			if(!sight_check || isInSight(I, O))
				L |= recursive_content_check(I, L, recursion_limit - 1, client_check, sight_check, include_mobs, include_objects, ignore_show_messages)
				if(include_mobs)
					if(client_check)
						var/mob/M = I
						if(M.client)
							L |= M
					else
						L |= I

		else if(istype(I,/obj/))
			var/obj/check_obj = I
			if(ignore_show_messages || rules_of(check_obj).show_messages)
				if(!sight_check || isInSight(I, O))
					L |= recursive_content_check(I, L, recursion_limit - 1, client_check, sight_check, include_mobs, include_objects, ignore_show_messages)
					if(include_objects)
						L |= I

	return L

// Returns a list of mobs and/or objects in range of R from source. Used in radio and say code.

/proc/get_mobs_or_objects_in_view(R as num, atom/source, include_mobs = 1 as num, include_objects = 1 as num) as /list /*returns: list(/obj|/mob)*/

	var/turf/T = get_turf(source)
	var/list/hear = list()

	if(!T)
		return hear

	var/list/range /*: list(/atom) */ = hear(R, T)

	for(var/I in range)
		if(ismob(I))
			hear |= recursive_content_check(I, hear, 3, 1, 0, include_mobs, include_objects)
			if(include_mobs)
				var/mob/M = I
				if(M.client)
					hear += M
		else if(istype(I,/obj/))
			hear |= recursive_content_check(I, hear, 3, 1, 0, include_mobs, include_objects)
			var/obj/O = I
			if(rules_of(O).show_messages && include_objects)
				hear += I

	return hear

//Uses dview to quickly return mobs and objects in view,
// then adds additional mobs or objects if they are in range 'smartly',
// based on their presence in lists of players or registered objects
// Type: 1-audio, 2-visual, 0-neither
/proc/get_mobs_and_objs_in_view_fast(turf/T, range /*: num|text */, type = 1 as num, remote_ghosts = TRUE as num) as /list /*returns: record(mobs = list(/mob), objs = list(/obj))*/
	var/list/hear /*: list(/atom) */ = dview(range,T,INVISIBILITY_MAXIMUM)
	var/list/hearturfs = list()

	// Openspace visibility handling
	// Below turfs we can see
	for(var/turf/simulated/open/O in hear)
		var/turf/U = GetBelow(O)
		while(istype(U))
			hearturfs |= U
			if(isopenspace(U))
				U = GetBelow(U)
			else
				U = null

	// Above us
	var/above_range = range
	var/turf/Ab = GetAbove(T)
	while(isopenspace(Ab) && --above_range > 0)
		hear |= dview(above_range,Ab,INVISIBILITY_MAXIMUM)
		Ab = GetAbove(Ab)

	var/list/groups /*: list(list(/datum|/obj)|list(/mob)|list(/turf)) */ = view_recipients(hear, hearturfs, REGISTRY_MEMBERS(REGISTRY_LISTENING_OBJECTS))
	var/list/mobs = groups[1]
	var/list/objs = groups[2]
	hearturfs = groups[3]

	//A list of every mob with a client
	for(var/mob in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		// Trying to fix some vorestation bug.
		if(get_turf(mob) in hearturfs)
			mobs |= mob
			continue

		var/mob/M = mob
		if(M && M.stat == DEAD && remote_ghosts && !STATE_GET(M, mob_misc, forbid_seeing_deadchat))
			switch(type)
				if(1, 2) // audio and visual messages: a ghost with a player hears and sees everything
					if(M.client)
						mobs |= M

	return list("mobs" = mobs, "objs" = objs)

/// Partition a single view. Preserve its order and include nested listeners
/// once. Ghost policy and message dispatch stay with the caller.
/proc/view_recipients(list/hear /*: list(/atom) */, list/below /*: list(/turf) */, list/listeners /*: list(/datum) */) as /list /*returns: list(list(/datum|/obj)|list(/mob)|list(/turf))*/
	var/list/mobs /*: list(/mob) */ = list()
	var/list/objs /*: list(/datum|/obj) */ = list()
	var/list/hearturfs /*: list(/turf) */ = below.Copy()
	for(var/thing in hear)
		if(istype(thing, /obj)) //Can't use isobj() because /atom/movable returns true in that
			objs += thing
			hearturfs |= get_turf(thing)
		if(ismob(thing))
			mobs += thing
			hearturfs |= get_turf(thing)

	//For objects below the top level who still want to hear
	for(var/obj in listeners)
		if(get_turf(obj) in hearturfs)
			objs |= obj

	return list(mobs, objs, hearturfs)


/proc/inLineOfSight(X1 as num,Y1 as num,X2 as num,Y2 as num,Z=1 as num,PX1=16.5 as num,PY1=16.5 as num,PX2=16.5 as num,PY2=16.5 as num) as num
	var/turf/T
	if(X1==X2)
		if(Y1==Y2)
			return 1 //Light cannot be blocked on same tile
		else
			var/s = SIGN(Y2-Y1)
			Y1+=s
			while(Y1!=Y2)
				T=locate(X1,Y1,Z)
				if(T.opacity)
					return 0
				Y1+=s
	else
		var/m=(32*(Y2-Y1)+(PY2-PY1))/(32*(X2-X1)+(PX2-PX1))
		var/b=(Y1+PY1/32-0.015625)-m*(X1+PX1/32-0.015625) //In tiles
		var/signX = SIGN(X2-X1)
		var/signY = SIGN(Y2-Y1)
		if(X1<X2)
			b+=m
		while(X1!=X2 || Y1!=Y2)
			if(round(m*X1+b-Y1))
				Y1+=signY //Line exits tile vertically
			else
				X1+=signX //Line exits tile horizontally
			T=locate(X1,Y1,Z)
			if(T.opacity)
				return 0
	return 1

/proc/flick_overlay(image/I, list/show_to /*: list(/client) */, duration as num, gc_after as num) as null
	for(var/client/C in show_to)
		C.images += I
	after(null, duration, GLOBAL_PROC_REF(flick_overlay_end), with = list(I, show_to, gc_after)) // the global owner: clients own no entity

/proc/flick_overlay_view(image/I, atom/target, duration as num, gc_after as num) as null //wrapper for the above, flicks to everyone who can see the target atom
	var/list/viewing /*: list(/client) */ = list()
	for(var/mob/M as anything in exterior_viewers(target))
		if(M.client)
			viewing += M.client
	flick_overlay(I, viewing, duration, gc_after)
/**
 * Helper atom that copies an appearance and exists for a period
*/
/atom/movable/flick_visual

/// Takes the passed in MA/icon_state, mirrors it onto ourselves, and displays that in world for duration seconds
/// Returns the displayed object, you can animate it and all, but you don't own it, we'll delete it after the duration
/atom/proc/flick_overlay_view_atom(mutable_appearance/display, duration as num) as /atom/movable/flick_visual
	if(!display)
		return null

	var/mutable_appearance/passed_appearance = \
		istext(display) \
			? mutable_appearance(icon, display, layer) \
			: display

	// If you don't give it a layer, we assume you want it to layer on top of this atom
	// Because this is vis_contents, we need to set the layer manually (you can just set it as you want on return if this is a problem)
	if(passed_appearance.layer == FLOAT_LAYER)
		passed_appearance.layer = layer + 0.1
	// This is faster then pooling. I promise
	var/atom/movable/flick_visual/visual = new()
	visual.appearance = passed_appearance
	visual.mouse_opacity = MOUSE_OPACITY_TRANSPARENT
	// I hate /area
	var/atom/movable/lies_to_children = src
	vis_add(lies_to_children, visual)
	after(null, duration, GLOBAL_PROC_REF(qdel), clock = CLOCK_WORLD, with = list(visual))
	return visual

/area/flick_overlay_view_atom(mutable_appearance/display, duration as num)
	return

/proc/isInSight(atom/A, atom/B) as num
	var/turf/Aturf = get_turf(A)
	var/turf/Bturf = get_turf(B)

	if(!Aturf || !Bturf)
		return 0

	if(inLineOfSight(Aturf.x,Aturf.y, Bturf.x,Bturf.y,Aturf.z))
		return 1

	else
		return 0

/proc/get_cardinal_step_away(atom/start, atom/finish) as /turf //returns the position of a step from start away from finish, in one of the GLOB.cardinal directions
	//returns only NORTH, SOUTH, EAST, or WEST
	var/dx = finish.x - start.x
	var/dy = finish.y - start.y
	if(abs(dy) > abs (dx)) //slope is above 1:1 (move horizontally in a tie)
		if(dy > 0)
			return get_step(start, SOUTH)
		else
			return get_step(start, NORTH)
	else
		if(dx > 0)
			return get_step(start, WEST)
		else
			return get_step(start, EAST)

/proc/get_mob_by_key(key as text) as /mob
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(M.ckey == lowertext(key))
			return M
	return null


// Will return a list of active candidates. It increases the buffer 5 times until it finds a candidate which is active within the buffer.
/proc/get_active_candidates(buffer = 1 as num) as /list /*returns: list(text)*/

	var/list/candidates /*: list(text) */ = list() //List of candidate KEYS to assume control of the new larva ~Carn
	var/i = 0
	while(candidates.len <= 0 && i < 5)
		for(var/mob/observer/dead/G in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			if(((G.client.inactivity/10)/60) <= buffer + i) // the most active players are more likely to become an alien
				if(!(G.mind && G.mind.current && G.mind.current.stat != DEAD))
					candidates += G.key
		i++
	return candidates

// Same as above but for alien candidates.

/proc/get_alien_candidates() as /list /*returns: list(text)*/

	var/list/candidates /*: list(text) */ = list() //List of candidate KEYS to assume control of the new larva ~Carn
	var/i = 0
	while(candidates.len <= 0 && i < 5)
		for(var/mob/observer/dead/G in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			if(G.client.prefs.read_preference(/datum/preference/numeric/human/be_special) & BE_ALIEN) // migrated
				if(((G.client.inactivity/10)/60) <= ALIEN_SELECT_AFK_BUFFER + i) // the most active players are more likely to become an alien
					if(!(G.mind && G.mind.current && G.mind.current.stat != DEAD))
						candidates += G.key
		i++
	return candidates

/proc/ScreenText(obj/O, maptext="" as text, screen_loc="CENTER-7,CENTER-7" as text, maptext_height=480 as num, maptext_width=480 as num) as /obj
	if(!isobj(O))	O = new /atom/movable/screen/text()
	O.maptext = maptext
	O.maptext_height = maptext_height
	O.maptext_width = maptext_width
	O.screen_loc = screen_loc
	return O

/proc/Show2Group4Delay(obj/O, list/group /*: list(/client) */, delay=0 as num) as null
	if(!isobj(O))	return
	if(!group)	group = GLOB.clients
	for(var/client/C in group)
		C.screen += O
	if(delay)
		after(null, delay, GLOBAL_PROC_REF(remove_screen_from_group), with = list(O, group)) // the global owner: clients own no entity

/datum/projectile_data
	var/src_x //: num|null
	var/src_y //: num|null
	var/time //: num|null
	var/distance //: num|null
	var/power_x //: num|null
	var/power_y //: num|null
	var/dest_x //: num|null
	var/dest_y //: num|null

/datum/projectile_data/New(src_x /*: num */, src_y /*: num */, time /*: num */, distance /*: num */, \
						   power_x /*: num */, power_y /*: num */, dest_x /*: num */, dest_y /*: num */)
	src.src_x = src_x
	src.src_y = src_y
	src.time = time
	src.distance = distance
	src.power_x = power_x
	src.power_y = power_y
	src.dest_x = dest_x
	src.dest_y = dest_y

/proc/GetRedPart(const/hexa /*: text */) as num
	return hex2num(copytext(hexa,2,4))

/proc/GetGreenPart(const/hexa /*: text */) as num
	return hex2num(copytext(hexa,4,6))

/proc/GetBluePart(const/hexa /*: text */) as num
	return hex2num(copytext(hexa,6,8))

/proc/GetHexColors(const/hexa /*: text */) as /list /*returns: list(null|num)*/
	return list(
			GetRedPart(hexa),
			GetGreenPart(hexa),
			GetBluePart(hexa)
		)

/proc/MixColors(const/list/colors /*: list(text) */) as text
	var/list/reds /*: list(null|num) */ = list()
	var/list/blues /*: list(null|num) */ = list()
	var/list/greens /*: list(null|num) */ = list()
	var/list/weights /*: list(num) */ = list()

	for (var/i = 0, ++i <= colors.len)
		reds.Add(GetRedPart(colors[i]))
		blues.Add(GetBluePart(colors[i]))
		greens.Add(GetGreenPart(colors[i]))
		weights.Add(1)

	var/r = mixOneColor(weights, reds)
	var/g = mixOneColor(weights, greens)
	var/b = mixOneColor(weights, blues)
	return rgb(r,g,b)

/proc/mixOneColor(list/weight /*: list(num) */, list/color /*: list(null|num) */) as num
	if (!weight || !color || length(weight)!=length(color))
		return 0

	var/contents = length(weight)
	var/i

	//normalize weights
	var/listsum = 0
	for(i=1; i<=contents; i++)
		listsum += weight[i]
	for(i=1; i<=contents; i++)
		weight[i] /= listsum

	//mix them
	var/mixedcolor = 0
	for(i=1; i<=contents; i++)
		mixedcolor += weight[i]*color[i]
	mixedcolor = round(mixedcolor)

	//until someone writes a formal proof for this algorithm, let's keep this in
//	if(mixedcolor<0x00 || mixedcolor>0xFF)
//		return 0
	//that's not the kind of operation we are running here, nerd
	mixedcolor=min(max(mixedcolor,0),255)

	return mixedcolor

/**
* Gets the highest and lowest pressures from the tiles in GLOB.cardinal directions
* around us, then checks the difference.
*/
// was gated on T.zone (ZAS). Under LINDA, return_air() returning a
// non-null mixture is the equivalent "this turf has air to sample" signal.
// Walls (blocks_air=1) have air=null and we treat them as "no pressure" so the
// open/closed boundary still shows as a non-zero differential.
/proc/getOPressureDifferential(turf/loc) as num
	var/list/turfs /*: list(/turf) */ = new /list(4)
	var/list/mixtures /*: list(/datum/gas_mixture|null) */ = new /list(4)
	var/index = 0
	for(var/dir in GLOB.cardinal)
		index++
		var/turf/T = get_turf(get_step(loc, dir))
		var/turf/open/open_turf = istype(T, /turf/open) ? T : null
		// /turf/open/return_air() deliberately returns the immutable vacuum
		// fallback for walls and other airless turfs. Sensors must inspect the
		// actual turf-owned mixture or walls become fake 0 K / 0 kPa samples.
		turfs[index] = T
		mixtures[index] = open_turf?.turf_air()
	// One batched arena read for all four neighbours.
	var/list/readings = read_gas_mixtures(mixtures)
	var/minp = 16777216
	var/maxp = 0
	for(var/i in 1 to length(turfs))
		var/cp = 0
		if(mixtures[i])
			cp = readings[(i - 1) * GAS_READ_STRIDE + GAS_READ_PRESSURE]
		else if(istype(turfs[i], /turf/simulated))
			continue
		if(cp < minp)
			minp = cp
		if(cp > maxp)
			maxp = cp
	return abs(minp - maxp)

/proc/convert_k2c(temp as num) as num
	return ((temp - T0C))

/proc/convert_c2k(temp as num) as num
	return ((temp + T0C))

/proc/getCardinalAirInfo(turf/loc, list/stats /*: list(text) */=list("temperature")) as /list /*returns: list(list(num|null))*/
	var/static/list/stat_offsets /*: list(text = num) */ = list(
		"pressure" = GAS_READ_PRESSURE,
		"temperature" = GAS_READ_TEMPERATURE,
		"volume" = GAS_READ_VOLUME,
		"total_moles" = GAS_READ_TOTAL_MOLES,
	)
	// Order matches the returned list: NORTH, SOUTH, EAST, WEST.
	var/static/list/directions /*: list(num) */ = list(NORTH, SOUTH, EAST, WEST)
	var/list/turfs /*: list(/turf) */ = new /list(4)
	var/list/mixtures /*: list(/datum/gas_mixture|null) */ = new /list(4)
	for(var/index in 1 to 4)
		// zone-check replaced with a real air mixture check; walls
		// (blocks_air=1) have air=null and are excluded as "no readings".
		var/turf/T = get_turf(get_step(loc, directions[index]))
		var/turf/open/open_turf = istype(T, /turf/open) ? T : null
		turfs[index] = T
		mixtures[index] = open_turf?.turf_air()
	// One batched arena read for all four neighbours.
	var/list/readings = read_gas_mixtures(mixtures)
	var/list/temps = new/list(4)
	for(var/direction in 1 to 4)
		if(!mixtures[direction])
			if(!istype(turfs[direction], /turf/simulated))
				temps[direction] = new /list(stats.len)
			continue
		var/base = (direction - 1) * GAS_READ_STRIDE
		var/list/rstats = new /list(stats.len)
		for(var/i in 1 to stats.len)
			var/offset = stat_offsets[stats[i]]
			if(offset)
				rstats[i] = readings[base + offset]
		temps[direction] = rstats
	return temps

///Flash the window of a player
/proc/window_flash(client/flashed_client, ignorepref = FALSE as num) as null
	if(ismob(flashed_client))
		var/mob/player_mob = flashed_client
		if(player_mob.client)
			flashed_client = player_mob.client
	if(!flashed_client || (!flashed_client.prefs.read_preference(/datum/preference/toggle/window_flashing) && !ignorepref))
		return
	winset(flashed_client, SKIN_MAINWINDOW, "flash=5")

/**
 * Get a bounding box of a list of atoms.
 *
 * Arguments:
 * - atoms - List of atoms. Can accept output of view() and exterior_range() procs.
 *
 * Returns: list(x1, y1, x2, y2)
 */
/proc/get_bbox_of_atoms(list/atoms /*: list(/atom) */) as /list /*returns: list(num)*/
	var/list/list_x /*: list(num) */ = list()
	var/list/list_y /*: list(num) */ = list()
	for(var/_a in atoms)
		var/atom/a = _a
		list_x += a.x
		list_y += a.y
	return list(
		min(list_x),
		min(list_y),
		max(list_x),
		max(list_y))

// Will recursively loop through an atom's contents and check for mobs, then it will loop through every atom in that atom's contents.
// It will keep doing this until it checks every content possible. This will fix any problems with mobs, that are inside objects,
// being unable to hear people due to being in a box within a bag.

/proc/recursive_mob_check(atom/O,  list/L /*: list(/mob) */ = list(), recursion_limit = 3 as num, client_check = 1 as num, sight_check = 1 as num, include_radio = 1 as num) as /list /*returns: list(/mob)*/

	if(!recursion_limit)
		return L
	for(var/atom/A in contents_of(O))

		if(ismob(A))
			var/mob/M = A
			if(client_check && !M.client)
				L |= recursive_mob_check(A, L, recursion_limit - 1, client_check, sight_check, include_radio)
				continue
			if(sight_check && !isInSight(A, O))
				continue
			L |= M

		else if(include_radio && istype(A, /obj/item/radio))
			if(sight_check && !isInSight(A, O))
				continue
			L |= A

		if(isobj(A) || ismob(A))
			L |= recursive_mob_check(A, L, recursion_limit - 1, client_check, sight_check, include_radio)
	return L

// The old system would loop through lists for a total of 5000 per function call, in an empty server.
// This new system will loop at around 1000 in an empty server.

/proc/get_mobs_in_view(R as num, atom/source, include_clientless = FALSE as num) as /list /*returns: list(/mob)*/
	// Returns a list of mobs in range of R from source. Used in radio and say code.

	var/turf/T = get_turf(source)
	var/list/hear = list()

	if(!T)
		return hear

	var/list/range /*: list(/atom) */ = hear(R, T)

	for(var/atom/A in range)
		if(ismob(A))
			var/mob/M = A
			if(M.client || include_clientless)
				hear += M
		else if(istype(A, /obj/item/radio))
			hear += A

		if(isobj(A) || ismob(A))
			hear |= recursive_mob_check(A, hear, 3, 1, 0, 1)

	return hear

/proc/get_belly(atom/A) as /obj/belly				// return a belly we're in, one way or another; and if we aren't (or are too deep to comprehend being in belly), returns null
	var/atom/loc_check = A.loc
	var/recursion_level = 0
	while(loc_check && !isbelly(loc_check) && !isturf(loc_check))
		if(recursion_level > 7)		// abstractly picked number, but basically means we tried going 8 levels up. Something is wrong if youre THAT deep anyway
			break
		loc_check = loc_check.loc
		recursion_level++
	if(isbelly(loc_check))
		return loc_check
	return null

/proc/get_all_prey_recursive(mob/living/L, client_check = 1 as num) as /list /*returns: list(/mob/living)*/			// returns all prey inside the target as well all prey of target's prey, as well as all prey inside target's prey, etc.
	var/list/result = list()

	if(!istype(L) || !(L.vore_organs) || !(length(L.vore_organs)))
		return result

	for(var/obj/belly/B in L.vore_organs)
		for(var/mob/living/P in contents_of(B))
			if(istype(P))
				if(client_check && P.client)
					result |= P
				result |= get_all_prey_recursive(P, client_check)

	return result

/proc/random_color(saturated as num) as text	//Returns a random color. If saturated is true, it will avoid pure white or pure black
	var/r = rand(1,255)
	var/g = rand(1,255)
	var/b = rand(1,255)

	if(saturated)	//Let's make sure we don't get too close to pure black or pure white, as they won't look good with grayscale sprites
		if(r + g + b < 50)
			r = r + rand(5,20)
			g = g + rand(5,20)
			b = b + rand(5,20)
		else if (r + g + b > 700)
			r = r - rand(5,50)
			g = g - rand(5,50)
			b = b - rand(5,50)

	var/color = rgb(r, g, b)
	return color

/proc/remove_image_from_client(image/image, client/remove_from) as null
	remove_from?.images -= image

/proc/flick_overlay_end(image/I, list/show_to /*: list(/client) */, gc_after as num) as null
	if(gc_after)
		lapsed(I)
	for(var/client/C in show_to)
		C.images -= I

/proc/remove_screen_from_group(atom/movable/O, list/group /*: list(/client) */) as null
	for(var/client/C in group)
		C.screen -= O
