/obj/structure/shuttle
	name = "shuttle"
	icon = 'icons/turf/shuttle_parts.dmi'

CAPABILITIES(/obj/structure/shuttle)
	configure(movable_motion(unacidable = TRUE))

/obj/structure/shuttle/window
	desc = "A shuttle's window."
	name = "shuttle window"
	icon = 'icons/obj/podwindows.dmi'
	icon_state = "0_0" //The states are a bitflag for connecting window directions, then connecting shuttle wall directions
	density = TRUE
	opacity = 0
	anchored = TRUE
	can_atmos_pass = ATMOS_PASS_NO

	var/window_flags = 0 as num // Bitflags to indicate connected windows
	var/wall_flags = 0 as num // Bitflags to indicate connected walls

CAPABILITIES(/obj/structure/shuttle/window)
	setup(PROC_REF(auto_join))
	passable(pass_flags = PASSGLASS) // movers with PASSGLASS go through (admission.md D7: the old CanPass override)

/obj/structure/shuttle/window/proc/auto_join() as text
	match_windows(NORTH, NORTH)
	match_windows(EAST, EAST)
	match_windows(SOUTH, SOUTH)
	match_windows(WEST, WEST)

	set_icon_state("[window_flags]_[wall_flags]")

	return icon_state

/obj/structure/shuttle/window/proc/match_windows(direction as num, flag as num, mask=0 as num) as null
	var/turf/adj = get_step(src, direction)

	if(istype(adj,/turf/simulated/shuttle/wall))
		wall_flags |= flag      // turn on the bit flag
	else
		var/obj/structure/shuttle/window/window = locate_within(adj, src.type)
		if(window)
			window_flags |= flag      // turn on the bit flag
		else
			window_flags &= ~flag     // turn off the bit flag
			wall_flags &= ~flag     // turn off the bit flag

/obj/structure/shuttle/engine
	desc = "Part of a shuttle's engine."
	name = "engine"
	density = TRUE
	anchored = TRUE
	// Shuttle engines form part of the pressure hull. The legacy atmos engine
	// implicitly treated dense structures as barriers; LINDA requires that
	// behavior to be declared explicitly.
	can_atmos_pass = ATMOS_PASS_DENSITY

/obj/structure/shuttle/engine/heater
	name = "heater"
	icon_state = "heater"

/obj/structure/shuttle/engine/platform
	name = "platform"
	icon_state = "platform"

/obj/structure/shuttle/engine/propulsion
	name = "propulsion"
	icon_state = "propulsion"
	opacity = 1

/obj/structure/shuttle/engine/propulsion/burst
	name = "burst"

/obj/structure/shuttle/engine/propulsion/burst/left
	name = "left"
	icon_state = "burst_l"

/obj/structure/shuttle/engine/propulsion/burst/right
	name = "right"
	icon_state = "burst_r"

/obj/structure/shuttle/engine/router
	name = "router"
	icon_state = "router"
