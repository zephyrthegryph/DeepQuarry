
// Basic transit tubes. Straight pieces, curved sections,
//  and basic splits/joins (no routing logic).
// Mappers: you can use "Generate Instances from Icon-states"
//  to get the different pieces.
/obj/structure/transit_tube
	icon = 'icons/obj/pipes/transit_tube.dmi'
	icon_state = "E-W"
	density = TRUE
	layer = ABOVE_JUNK_LAYER
	anchored = TRUE
	var/list/tube_dirs = null //: list(num)
	var/exit_delay = 2 as num
	var/enter_delay = 1 as num

// A place where tube pods stop, and people can get in or out.
// Mappers: use "Generate Instances from Directions" for this
//  one.
/obj/structure/transit_tube/station
	icon = 'icons/obj/pipes/transit_tube_station.dmi'
	icon_state = "closed"
	exit_delay = 2
	enter_delay = 3
	var/pod_moving = 0 as num
	var/automatic_launch_time = 100 as num

	var/const/OPEN_DURATION = 6
	var/const/CLOSE_DURATION = 6

/obj/structure/transit_tube_pod
	icon = 'icons/obj/pipes/transit_tube_pod.dmi'
	icon_state = "pod"
	animate_movement = FORWARD_STEPS
	anchored = TRUE
	density = TRUE
	var/moving = 0 as num
	var/datum/gas_mixture/air_contents

// C11: one slot for whoever's riding. Riders are spilled onto the pod's drop
// location when it is destroyed (phase 3).
/datum/relation_definition/slot/transit_pod
	holder = /obj/structure/transit_tube_pod
	slot_id = CONTAINER_SLOT_TRANSIT_POD
	name = "riders"
	drop_policy = SLOT_DROP_SPILL
	exposure = SLOT_EXPOSURE_INTERNAL

// When destroyed by explosions, properly handle contents: the riders take the full blast.
CAPABILITIES(/obj/structure/transit_tube_pod)
	setup(PROC_REF(follow_tube))
	blast_contents()
	// The pod carries its own air: one cell of breathable mix, owned by the pod (gas_store()).
	owns_one(nameof(air_contents), /datum/gas_mixture)
	gas_store(nameof(air_contents), CELL_VOLUME, T20C, list(GAS_O2 = O2STANDARD * ONE_ATMOSPHERE * 2, GAS_N2 = N2STANDARD * ONE_ATMOSPHERE))

/obj/structure/transit_tube/proc/configure_initial_directions() as null
	if(tube_dirs == null)
		init_dirs()

CAPABILITIES(/obj/structure/transit_tube)
	setup(PROC_REF(configure_initial_directions))
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))

/// Something walked into it (the bump action's notice).
/obj/structure/transit_tube/proc/bumped_into(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	var/mob/AM = N.bumper
	var/obj/structure/transit_tube/T = locate_on(AM.loc, /obj/structure/transit_tube)
	if(T)
		to_chat(AM, span_warning("The tube's support pylons block your way."))
		return
	else
		AM.forceMove(get_turf(src))
		to_chat(AM, span_info("You slip under the tube."))

/obj/structure/transit_tube/station/bumped_into(datum/act/A)
	var/datum/notice/bumped/N = A
	var/mob/AM = N.bumper
	if(!pod_moving && icon_state == "open" && istype(AM, /mob))
		for(var/obj/structure/transit_tube_pod/pod in turf_contents_of_type(loc, /obj/structure/transit_tube_pod))
			if(length(pod.slot_contents(CONTAINER_SLOT_TRANSIT_POD)))
				to_chat(AM, span_notice("The pod is already occupied."))
				return
			else if(!pod.moving && (pod.dir in directions()))
				AM.forceMove(pod)
				return

CAPABILITIES(/obj/structure/transit_tube/station)
	op("toggle", hand(), label("Toggle"), then(PROC_REF(interaction_toggle)))

/obj/structure/transit_tube/station/proc/interaction_toggle(datum/act/op/A) as num
	if(!pod_moving)
		for(var/obj/structure/transit_tube_pod/pod in turf_contents_of_type(loc, /obj/structure/transit_tube_pod))
			if(!pod.moving && (pod.dir in directions()))
				if(icon_state == "closed")
					open_animation()

				else if(icon_state == "open")
					close_animation()
	return TRUE

/obj/structure/transit_tube/station/proc/open_animation() as null
	if(icon_state == "closed")
		set_icon_state("opening")
		after(src, OPEN_DURATION, PROC_REF(finish_animation), with = list("opening", "open"))

/obj/structure/transit_tube/station/proc/close_animation() as null
	if(icon_state == "open")
		set_icon_state("closing")
		after(src, CLOSE_DURATION, PROC_REF(finish_animation), with = list("closing", "closed"))

/obj/structure/transit_tube/station/proc/finish_animation(from_state, to_state as text) as null
	if(icon_state == from_state)
		set_icon_state(to_state)

/obj/structure/transit_tube/station/proc/launch_pod() as null
	for(var/obj/structure/transit_tube_pod/pod in turf_contents_of_type(loc, /obj/structure/transit_tube_pod))
		if(!pod.moving && (pod.dir in directions()))
			after(src, 0.5 SECONDS, PROC_REF(launch_close), with = list(pod))
			return

/// Launching, step 1: close the station around the pod.
/obj/structure/transit_tube/station/proc/launch_close(obj/structure/transit_tube_pod/pod) as null
	pod_moving = 1
	close_animation()
	after(src, CLOSE_DURATION + 0.2 SECONDS, PROC_REF(launch_go), with = list(pod), keeps_dead = TRUE)

/// Launching, step 2: send the pod on its way.
/obj/structure/transit_tube/station/proc/launch_go(obj/structure/transit_tube_pod/pod) as null
	if(QDELETED(pod))
		pod_moving = 0
		return
	//reverse directions for automated cycling
	var/turf/next_loc = get_step(loc, pod.dir)
	var/obj/structure/transit_tube/nexttube
	for(var/obj/structure/transit_tube/tube in next_loc)
		if(tube.has_entrance(pod.dir))
			nexttube = tube
			break
	if(!nexttube)
		pod.set_dir(turn(pod.dir, 180))

	if(icon_state == "closed" && pod)
		pod.follow_tube()

	pod_moving = 0

// Called to check if a pod should stop upon entering this tube.
/obj/structure/transit_tube/proc/should_stop_pod(pod /*: /obj/structure/transit_tube_pod */, from_dir as num) as num
	return 0

/obj/structure/transit_tube/station/should_stop_pod(pod /*: /obj/structure/transit_tube_pod */, from_dir as num)
	return 1

// Called when a pod stops in this tube section.
/obj/structure/transit_tube/proc/pod_stopped(pod /*: /obj/structure/transit_tube_pod */, from_dir as num) as null
	return

/obj/structure/transit_tube/station/pod_stopped(obj/structure/transit_tube_pod/pod, from_dir as num)
	pod_moving = 1
	after(src, 0.5 SECONDS, PROC_REF(arrival_open), with = list(pod), keeps_dead = TRUE)

/// A pod arrived: open the station.
/obj/structure/transit_tube/station/proc/arrival_open(obj/structure/transit_tube_pod/pod) as null
	open_animation()
	after(src, OPEN_DURATION + 0.2 SECONDS, PROC_REF(arrival_opened), with = list(pod), keeps_dead = TRUE)

/obj/structure/transit_tube/station/proc/arrival_opened(obj/structure/transit_tube_pod/pod) as null
	pod_moving = 0
	if(!QDELETED(pod))
		pod.mix_air()
	if(automatic_launch_time)
		after(src, automatic_launch_time, PROC_REF(automatic_launch))

/// Relaunches the waiting pod, unless something moved it or closed the station meanwhile.
/obj/structure/transit_tube/station/proc/automatic_launch() as null
	if(pod_moving || icon_state != "open")
		return
	launch_pod()

// Returns a /list of directions this tube section can connect to.
//  Tubes that have some sort of logic or changing direction might
//  override it with additional logic.
/obj/structure/transit_tube/proc/directions() as /list /*returns: list(num)*/
	return tube_dirs

/obj/structure/transit_tube/proc/has_entrance(from_dir as num) as num
	from_dir = turn(from_dir, 180)

	for(var/direction in directions())
		if(direction == from_dir)
			return 1

	return 0

/obj/structure/transit_tube/proc/has_exit(in_dir as num) as num
	for(var/direction in directions())
		if(direction == in_dir)
			return 1

	return 0

// Searches for an exit direction within 45 degrees of the
//  specified dir. Returns that direction, or 0 if none match.
/obj/structure/transit_tube/proc/get_exit(in_dir as num) as num
	var/near_dir = 0
	var/in_dir_cw = turn(in_dir, -45)
	var/in_dir_ccw = turn(in_dir, 45)

	for(var/direction in directions())
		if(direction == in_dir)
			return direction

		else if(direction == in_dir_cw)
			near_dir = direction

		else if(direction == in_dir_ccw)
			near_dir = direction

	return near_dir

// Return how many BYOND ticks to wait before entering/exiting
//  the tube section. Default action is to return the value of
//  a var, which wouldn't need a proc, but it makes it possible
//  for later tube types to interact in more interesting ways
//  such as being very fast in one direction, but slow in others
/obj/structure/transit_tube/proc/exit_delay(pod /*: /obj/structure/transit_tube_pod */, to_dir as num) as num
	return exit_delay

/obj/structure/transit_tube/proc/enter_delay(pod /*: /obj/structure/transit_tube_pod */, to_dir as num) as num
	return enter_delay

/obj/structure/transit_tube_pod/proc/follow_tube() as null
	if(moving)
		return

	moving = 1

	var/obj/structure/transit_tube/current_tube = null
	for(var/obj/structure/transit_tube/tube in contents_of(loc))
		if(tube.has_exit(dir))
			current_tube = tube
			break
	travel_next("exit", handle_of(current_tube), 0, null, 1 TICKS)

/// A pod travelling the tubes: wait each tube's exit delay, look for the next tube, wait its enter delay, hop in; out of the tubes,
/// coast in a line until slowed to a halt. Each stage is a timer on the pod carrying the journey's state (the tube the pod is in as a
/// handle, since the pod leaves it and a deleted tube is not a failure), and the next stage is armed by the one that ran.
/obj/structure/transit_tube_pod/proc/travel_next(phase as text, tube_h as num|text, last_delay as num, next_dir as num, delay as num) as null
	after(src, max(delay, 1 TICKS), PROC_REF(travel_step), with = list(phase, tube_h, last_delay, next_dir))

/obj/structure/transit_tube_pod/proc/travel_ended() as null
	set_density(TRUE)
	moving = 0

/obj/structure/transit_tube_pod/proc/travel_step(phase as text, tube_h as num|text, last_delay as num, next_dir as num) as null
	switch(phase)
		if("exit")
			var/obj/structure/transit_tube/tube = handle_get(tube_h)
			if(!tube)
				return travel_coast(last_delay)
			var/next_exit = tube.get_exit(dir)
			if(!next_exit)
				return travel_ended()
			var/exit_delay = tube.exit_delay(src, dir)
			return travel_next("leave", tube_h, last_delay + exit_delay, next_exit, exit_delay)
		if("leave")
			var/turf/next_loc = get_step(loc, next_dir)
			var/obj/structure/transit_tube/next_tube = null
			for(var/obj/structure/transit_tube/tube in next_loc)
				if(tube.has_entrance(next_dir))
					next_tube = tube
					break
			if(!next_tube)
				set_dir(next_dir)
				Move(get_step(loc, dir)) // Allow collisions when leaving the tubes.
				return travel_coast(last_delay)
			var/enter_delay = next_tube.enter_delay(src, next_dir)
			return travel_next("enter", handle_of(next_tube), enter_delay, next_dir, enter_delay)
		if("enter")
			var/obj/structure/transit_tube/tube = handle_get(tube_h)
			if(!tube)
				return travel_coast(last_delay)
			set_dir(next_dir)
			forceMove(tube.loc) // When moving from one tube to another, skip collision and such.
			set_density(tube.density)
			if(tube.should_stop_pod(src, next_dir))
				tube.pod_stopped(src, dir)
				return travel_ended()
			return travel_step("exit", tube_h, last_delay, next_dir)
		if("coast")
			if(!istype(loc, /turf/space))
				last_delay++
			if(last_delay > 10)
				return travel_ended()
			if(isturf(loc) && Move(get_step(loc, dir)))
				return travel_next("coast", tube_h, last_delay, next_dir, last_delay)
			return travel_ended()
	return travel_ended()

// If the pod is no longer in a tube, move in a line until stopped or slowed to a halt.
//  /turf/inertial_drift appears to only work on mobs, and re-implementing some of the
//  logic allows a gradual slowdown and eventual stop when passing over non-space turfs.
/obj/structure/transit_tube_pod/proc/travel_coast(last_delay as num) as null
	set_density(TRUE)
	if(last_delay > 10)
		return travel_ended()
	return travel_next("coast", null, last_delay, null, last_delay)

/obj/structure/transit_tube_pod/return_air()
	return air_contents

/obj/structure/transit_tube_pod/assume_air(datum/gas_mixture/giver)
	return air_contents.merge(giver)

/obj/structure/transit_tube_pod/remove_air(amount as num)
	return air_contents.remove(amount)

// Called when a pod arrives at, and before a pod departs from a station,
//  giving it a chance to mix its internal air supply with the turf it is
//  currently on.
/obj/structure/transit_tube_pod/proc/mix_air() as null
	var/datum/gas_mixture/environment = loc.return_air()

	//note that share_ratio assumes both gas mixes have the same volume,
	//so if the volume is changed this may need to be changed as well.
	air_contents.share_ratio(environment, 1)

// When the player moves, check if the pos is currently stopped at a station.
//  if it is, check the direction. If the direction matches the direction of
//  the station, try to exit. If the direction matches one of the station's
//  tube directions, launch the pod in that direction.
/obj/structure/transit_tube_pod/relaymove(mob/mob, direction as num)
	if(istype(mob, /mob) && mob.client)
		// If the pod is not in a tube at all, you can get out at any time.
		if(!(locate_on(loc, /obj/structure/transit_tube)))
			mob.forceMove(get_turf(src))
			mob.client.Move(get_step(loc, direction), direction)

			//if(moving && istype(loc, /turf/space))
				// Todo: If you get out of a moving pod in space, you should move as well.
				//  Same direction as pod? Direcion you moved? Halfway between?

		if(!moving)
			for(var/obj/structure/transit_tube/station/station in turf_contents_of_type(loc, /obj/structure/transit_tube/station))
				if(dir in station.directions())
					if(!station.pod_moving)
						if(direction == station.dir)
							if(station.icon_state == "open")
								mob.forceMove(get_turf(src))
								mob.client.Move(get_step(loc, direction), direction)

							else
								station.open_animation()

						else if(direction in station.directions())
							set_dir(direction)
							station.launch_pod()
					return

			for(var/obj/structure/transit_tube/tube in turf_contents_of_type(loc, /obj/structure/transit_tube))
				if(dir in tube.directions())
					if(tube.has_exit(direction))
						set_dir(direction)
						return

// Parse the icon_state into a list of directions.
// This means that mappers can use Dream Maker's built in
//  "Generate Instances from Icon-states" option to get all
//  variations. Additionally, as a separate proc, sub-types
//  can handle it more intelligently.
/obj/structure/transit_tube/proc/init_dirs() as null
	if(icon_state == "auto")
		// Additional delay, for map loading.
		after(src, 0.1 SECONDS, PROC_REF(init_dirs_automatic))

	else
		tube_dirs = parse_dirs(icon_state)

		if(copytext(icon_state, 1, 3) == "D-" || findtextEx(icon_state, "Pass"))
			set_density(FALSE)

// Tube station directions are simply 90 to either side of
//  the exit.
/obj/structure/transit_tube/station/init_dirs()
	tube_dirs = list(turn(dir, 90), turn(dir, -90))

// Initialize dirs by searching for tubes that do/might connect
//  on nearby turfs. Create corner pieces if nessecary.
// Pick two directions, preferring tubes that already connect
//  to loc, or other auto tubes if there aren't enough connections.
/obj/structure/transit_tube/proc/init_dirs_automatic() as null
	var/list/connected /*: list(num) */ = list()
	var/list/connected_auto /*: list(num) */ = list()

	for(var/direction in GLOB.tube_dir_list)
		var/location = get_step(loc, direction)
		for(var/obj/structure/transit_tube/tube in location)
			if(tube.directions() == null && tube.icon_state == "auto")
				connected_auto += direction
				break

			else if(turn(direction, 180) in tube.directions())
				connected += direction
				break

	connected += connected_auto

	tube_dirs = select_automatic_dirs(connected)

	if(length(tube_dirs) == 2 && GLOB.tube_dir_list.Find(tube_dirs[1]) > GLOB.tube_dir_list.Find(tube_dirs[2]))
		tube_dirs.Swap(1, 2)

	generate_automatic_corners(tube_dirs)
	select_automatic_icon_state(tube_dirs)

// Given a list of directions, look a pair that forms a 180 or
//  135 degree angle, and return a list containing the pair.
//  If none exist, return list(connected[1], turn(connected[1], 180)
/obj/structure/transit_tube/proc/select_automatic_dirs(connected /*: list(num) */) as /list /*returns: list(num)*/
	if(length(connected) < 1)
		return list()

	for(var/i = 1, i <= length(connected), i++)
		for(var/j = i + 1, j <= length(connected), j++)
			var/d1 = connected[i]
			var/d2 = connected[j]

			if(d1 == turn(d2, 135) || d1 == turn(d2, 180) || d1 == turn(d2, 225))
				return list(d1, d2)

	return list(connected[1], turn(connected[1], 180))

/obj/structure/transit_tube/proc/select_automatic_icon_state(directions /*: list(num) */) as null
	if(length(directions) == 2)
		set_icon_state("[dir2text_short(directions[1])]-[dir2text_short(directions[2])]")

// Look for diagonal directions, generate the decorative corners in each.
/obj/structure/transit_tube/proc/generate_automatic_corners(directions /*: list(num) */) as null
	for(var/direction in directions)
		if(direction == 5 || direction == 6 || direction == 9 || direction == 10)
			if(direction & NORTH)
				create_automatic_decorative_corner(get_step(loc, NORTH), direction ^ 3)

			else
				create_automatic_decorative_corner(get_step(loc, SOUTH), direction ^ 3)

			if(direction & EAST)
				create_automatic_decorative_corner(get_step(loc, EAST), direction ^ 12)

			else
				create_automatic_decorative_corner(get_step(loc, WEST), direction ^ 12)

// Generate a corner, if one doesn't exist for the direction on the turf.
/obj/structure/transit_tube/proc/create_automatic_decorative_corner(location /*: /turf */, direction as num) as null
	var/state = "D-[dir2text_short(direction)]"

	for(var/obj/structure/transit_tube/tube in location)
		if(tube.icon_state == state)
			return

	var/obj/structure/transit_tube/tube = new(location)
	tube.set_icon_state(state)
	tube.init_dirs()

// Uses a list() to cache return values. Since they should
//  never be edited directly, all tubes with a certain
//  icon_state can just reference the same list. In theory,
//  reduces memory usage, and improves CPU cache usage.
//  In reality, I don't know if that is quite how BYOND works,
//  but it is probably safer to assume the existence of, and
//  rely on, a sufficiently smart compiler/optimizer.
/obj/structure/transit_tube/proc/parse_dirs(text as text) as /list /*returns: list(null|num)*/

	if(text in GLOB.direction_table)
		return GLOB.direction_table[text]

	var/list/split_text /*: list(text) */ = splittext(text, "-")

	// If the first token is D, the icon_state represents
	//  a purely decorative tube, and doesn't actually
	//  connect to anything.
	if(split_text[1] == "D")
		GLOB.direction_table[text] = list()
		return null

	var/list/directions /*: list(null|num) */ = list()

	for(var/text_part in split_text)
		var/direction = text2dir_extended(text_part)

		if(direction > 0)
			directions += direction

	GLOB.direction_table[text] = directions
	return directions

// A copy of text2dir, extended to accept one and two letter
//  directions, and to clearly return 0 otherwise.
/obj/structure/transit_tube/proc/text2dir_extended(direction as text) as num
	switch(uppertext(direction))
		if("NORTH", "N")
			return 1
		if("SOUTH", "S")
			return 2
		if("EAST", "E")
			return 4
		if("WEST", "W")
			return 8
		if("NORTHEAST", "NE")
			return 5
		if("NORTHWEST", "NW")
			return 9
		if("SOUTHEAST", "SE")
			return 6
		if("SOUTHWEST", "SW")
			return 10
	return 0

// A copy of dir2text, which returns the short one or two letter
//  directions used in tube icon states.
/obj/structure/transit_tube/proc/dir2text_short(direction as num) as text
	switch(direction)
		if(1)
			return "N"
		if(2)
			return "S"
		if(4)
			return "E"
		if(8)
			return "W"
		if(5)
			return "NE"
		if(6)
			return "SE"
		if(9)
			return "NW"
		if(10)
			return "SW"
	return

