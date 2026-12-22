///Owned datum that updates the icon_state of an object when something approaches (was a component).
///NOTE: This uses the initial icon of the object, meaning it will not work properly with items that change their icon_state for other reasons.
/datum/reactive_icon_update
	///What we want to append to our icon_state when our conditions are filled
	var/icon_prefix //: text|null
	///List of which directions we want to be valid. Can be NORTH/SOUTH/EAST/WEST along with NORTHEAST/SOUTHEAST/SOUTHWEST/NORTHWEST
	var/list/directions //: list(num)
	///Range that we want it to look out for.
	var/range //: num|null
	///What type of mobs trigger the icon change.
	var/list/triggering_mobs //: list(/mob)
	///Turfs we are hooked on (atom_entered), and the containers we are nested in (moved).
	/// Turfs hooked for atom_entered: a plain cache of hook targets rebuilt on every move (the
	/// hooks themselves are scheduler-managed and die with either end; not a relation, since a turf
	/// index entry per watched turf per move would grow without bound).
	var/list/watched_turfs //: list(/turf)
	/// The owner and the containers it is nested in, hooked for moved: a relation list view.
	var/list/atom/movable/watched_containers

/// The object's reactive icon (LK_REACTIVE_ICON), or null. Not saved: rebuilt by Initialize() (or the toggle that adds it) on the materialised object.
/obj/proc/reactive_icon() as /datum/reactive_icon_update
	return link_get(src, LK_REACTIVE_ICON)

/// The object whose icon we update (the other end of its LK_REACTIVE_ICON link), null once it is gone.
/datum/reactive_icon_update/proc/owner() as /obj
	return link_get(src, LK_REACTIVE_ICON_OF)

/// Gives this object a reactive icon (was AddComponent(/datum/reactive_icon_update...)).
/// Replaces any existing one. Returns null when the arguments are invalid.
/obj/proc/add_reactive_icon(type /*: path /datum/reactive_icon_update */ = /datum/reactive_icon_update, icon_prefix as text, list/directions /*: list(num) */, range as num, triggering_mobs) as /datum/reactive_icon_update
	if(!isnum(range) || (!directions || !LAZYLEN(directions)) || (triggering_mobs && !LAZYLEN(triggering_mobs)))
		log_game("REACTIVE_ICON: invalid arguments for [src] ([type]); not added.")
		return null
	var/datum/reactive_icon_update/old = reactive_icon()
	if(old)
		spent(old)
	return new type(src, icon_prefix, directions, range, triggering_mobs) // links itself to the object

/datum/reactive_icon_update/New(obj/owner, icon_prefix as text, list/directions /*: list(num) */, range as num, list/triggering_mobs /*: list(/mob) */)
	..()
	link_make(owner, LK_REACTIVE_ICON, src)
	src.icon_prefix = icon_prefix
	src.directions = directions
	src.range = range
	if(triggering_mobs)
		src.triggering_mobs = triggering_mobs
	update_watch()

/// Re-hooks atom_entered on every turf in range of the owner, and Moved on the owner and every
/// container it is nested in (what connect_range did for us).
/datum/reactive_icon_update/proc/update_watch() as null
	var/obj/host = owner()
	var/list/new_containers /*: list(/atom|/obj|/turf) */ = list(host)
	if(ismovable(host.loc))
		new_containers += get_nested_locs(host)
	for(var/atom/movable/C as anything in watched_containers)
		if(!(C in new_containers))
			unobserve(C, /datum/notice/moved, src)
	for(var/atom/movable/C as anything in new_containers)
		observe(C, /datum/notice/moved, src, then(PROC_REF(on_moved)))
	rel_clear(src, nameof(watched_containers))
	for(var/atom/movable/C as anything in new_containers)
		rel_add(src, nameof(watched_containers), C)
	var/turf/T = get_turf(host)
	var/list/new_turfs /*: list(/turf) */ = T ? RANGE_TURFS(range, T) : list()
	for(var/turf/old as anything in watched_turfs)
		if(!(old in new_turfs))
			unobserve(old, /datum/notice/atom_entered, src)
	for(var/turf/nt as anything in new_turfs)
		observe(nt, /datum/notice/atom_entered, src, then(PROC_REF(on_turf_entered)))
	watched_turfs = new_turfs

/datum/reactive_icon_update/proc/on_moved(datum/act/notice/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	update_watch()

/datum/reactive_icon_update/proc/on_turf_entered(datum/notice/atom_entered/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/turf/source = A.target
	update_proximity_icon(source, A.arrived, A.old_loc)

/datum/reactive_icon_update/proc/update_proximity_icon(atom/current_loc, atom/movable/AM, atom/old_loc) as null
	var/obj/our_item = owner()
	if(!ismob(AM) || !mob_check(AM))
		return
	var/mob/M = AM
	if(M == our_item.loc) //Ignore the mob wearing us
		return

	///What direction the mob is relative to us.
	var/mob_direction_x
	var/mob_direction_y
	var/actual_direction

	///First, we get the X and Y coordinates
	var/x
	var/y
	if(our_item.x && our_item.y)
		x = our_item.x
		y = our_item.y
	if(our_item.x == 0 || our_item.y == 0) //We're inside of something! Clothing is a great example of this.
		if(our_item.loc)
			x = our_item.loc.x
			y = our_item.loc.y
			if(x == 0 || y == 0) //We're two layers deep, just give up.
				return
	if(M.x > x)
		mob_direction_x = EAST
	else if(M.x < x)
		mob_direction_x = WEST
	else
		mob_direction_x = null //Same X as us

	if(M.y > y)
		mob_direction_y = NORTH
	else if(M.y < y)
		mob_direction_y = SOUTH
	else
		mob_direction_y = null //Same Y as us

	///Then we combine them to get our actual direction, not just cardinals.
	if(mob_direction_x == EAST && mob_direction_y == SOUTH) //Diagonals first
		actual_direction = SOUTHEAST
	else if(mob_direction_x == EAST && mob_direction_y == NORTH)
		actual_direction = NORTHEAST
	else if(mob_direction_x == WEST && mob_direction_y == SOUTH)
		actual_direction = SOUTHWEST
	else if(mob_direction_x == WEST && mob_direction_y == NORTH)
		actual_direction = NORTHWEST
	else if(mob_direction_x) //Only horizontal
		actual_direction = mob_direction_x
	else if(mob_direction_y) //Only vertical
		actual_direction = mob_direction_y
	else //Exactly ontop of us, so we don't care about direction.
		return

	///We then make sure the actual_direction is in our directions list.
	if(actual_direction && !(actual_direction in directions)) //Not a valid direction. Convert to N/E/S/W
		//East and west take priority because those are generally the most visually striking.
		if((WEST in directions) && (actual_direction == NORTHWEST || actual_direction == SOUTHWEST))
			actual_direction = WEST
		else if((EAST in directions) && (actual_direction == NORTHEAST || actual_direction == SOUTHEAST))
			actual_direction = EAST
		else if((SOUTH in directions) && (actual_direction == SOUTHWEST || actual_direction == SOUTHEAST))
			actual_direction = SOUTH
		else if((NORTH in directions) && (actual_direction == NORTHWEST || actual_direction == NORTHEAST))
			actual_direction = NORTH
		else
			return
	var/directional_name
	switch(actual_direction)
		if(NORTH)
			directional_name = "north"
		if(EAST)
			directional_name = "east"
		if(SOUTH)
			directional_name = "south"
		if(WEST)
			directional_name = "west"
		if(NORTHEAST)
			directional_name = "northeast"
		if(SOUTHEAST)
			directional_name = "southeast"
		if(SOUTHWEST)
			directional_name = "southwest"
		if(NORTHWEST)
			directional_name = "northwest"
	//We then update our icon state. For example:
	//We have an item that has the icon_state of "cloak" and the prefix of "_direction" and we're facing NORTH
	//The icon_state will be changed to cloak_direction_north
	our_item.set_icon_state(initial(our_item.icon_state) + icon_prefix + "_" + directional_name)

///Variant of reactive_icon_update that allows for setting what slot is should be in to update it!
/datum/reactive_icon_update/clothing

/datum/reactive_icon_update/clothing/update_proximity_icon(atom/current_loc, atom/movable/AM, atom/old_loc)
	. = ..()
	//Code to actually update the mob wearing us
	var/obj/our_object = owner()
	if(ishuman(our_object.loc)) //If we're being worn
		var/mob/living/carbon/human/wearing_mob = our_object.loc

		//Code to actually update the mob wearing us
		//Only suit and uniform for now...Feel free to expand if you need.
		if(wearing_mob.get_equipped_item(SLOT_ID_SUIT) == our_object)
			return
		if(wearing_mob.get_equipped_item(SLOT_ID_UNIFORM) == our_object)
			return


//Example item for testing directions.
/obj/item/tool/screwdriver/test_driver
	icon = 'icons/obj/directional_test.dmi'

/obj/item/tool/screwdriver/test_driver/proc/prepare_reactive_icon() as null
	add_reactive_icon(directions = list(NORTH, EAST, SOUTH, WEST, SOUTHWEST, SOUTHEAST, NORTHEAST, NORTHWEST), range = 3)

/datum/reactive_icon_update/proc/mob_check(mob/triggering_mob) as num
	SHOULD_NOT_OVERRIDE(TRUE)
	if(is_type_in_list(triggering_mob, triggering_mobs))
		return TRUE
	return FALSE


CAPABILITIES(/datum/reactive_icon_update)
	per_type(nameof(triggering_mobs), PROC_REF(build_triggering_mobs), copy_on_write = TRUE)
	ref_many(nameof(watched_containers))

/obj/item/tool/screwdriver/test_driver/draw(datum/look/look)
	..()
	look.state("screwdriver")

CAPABILITIES(/obj/item/tool/screwdriver/test_driver)
	setup(PROC_REF(prepare_reactive_icon))

/datum/reactive_icon_update/proc/build_triggering_mobs() as /list /*returns: list(path /mob/living)*/
	return list(/mob/living)
