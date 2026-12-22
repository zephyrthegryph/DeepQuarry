/turf/simulated/floor/outdoors/snow
	name = "snow"
	icon_state = "snow"
	edge_blending_priority = 6
	movement_cost = 2
	initial_flooring = /datum/decl/flooring/snow
	var/list/crossed_dirs //: list(num)


/// What a mob stepping onto snow leaves: the footprint directions with its facing added, or null when it leaves nothing new (a flier or hoverer leaves no prints).
/proc/snow_footprints_after(atom/A, list/crossed_dirs) as /list /*returns: list(num)*/
	if(!isliving(A))
		return null
	var/mob/living/L = A
	if(get_hovering(L) || L.flying) // Flying things shouldn't make footprints.
		if(L.flying)
			L.adjust_nutrition(-0.5)
		return null
	var/mdir = "[A.dir]"
	if(LAZYACCESS(crossed_dirs, mdir) == 1)
		return null
	var/list/footprints = crossed_dirs ? crossed_dirs.Copy() : list()
	footprints[mdir] = 1
	return footprints

/proc/snow_footprints_draw(datum/look/look, list/crossed_dirs) as null
	for(var/d in crossed_dirs)
		look.overlay(look_overlay_image('icons/turf/outdoors.dmi', "snow_footprints", dir = text2num(d)))

/turf/simulated/floor/outdoors/snow/Entered(atom/A)
	var/list/footprints = snow_footprints_after(A, crossed_dirs)
	if(footprints)
		set_crossed_dirs(footprints)
	. = ..()

/turf/simulated/floor/outdoors/snow/draw(datum/look/look)
	..()
	snow_footprints_draw(look, crossed_dirs)

CAPABILITIES(/turf/simulated/floor/outdoors/snow)
	op("snow_shovel", item(/obj/item/shovel), label("Dig up"), begins(PROC_REF(shovel_begins)), wait(4 SECONDS), then(PROC_REF(attackby_tool_done)), on_interrupt(PROC_REF(attackby_tool_failed)))
	op("snow_scoop", hand(), ungated(), label("Scoop"), needs(req_adjacent()), begins(MSG(snow/scooping)), wait(1 SECOND), then(PROC_REF(scoop_done)))

/// A shovel clears the snow away.
/turf/simulated/floor/outdoors/snow/proc/shovel_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You begin to remove \the [src] with your [A.held].")

/turf/simulated/floor/outdoors/snow/proc/attackby_tool_done(datum/act/op/A) as null
	to_chat(A.actor, span_notice("\The [src] has been dug up, and now lies in a pile nearby."))
	new /obj/item/stack/material/snow(src, 10)
	demote()

/turf/simulated/floor/outdoors/snow/proc/attackby_tool_failed(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You decide to not finish removing \the [src]."))

MSG_DEF(snow/scooping, null, "%U% starts scooping up some snow.")

/turf/simulated/floor/outdoors/snow/proc/scoop_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/S = new /obj/item/stack/material/snow(user.loc)
	user.put_in_hands(S)
	act_message(user, null, others = "%U% scoops up a pile of snow.", blind = "You scoop up a pile of snow.")

/turf/simulated/floor/outdoors/ice
	name = "ice"
	icon_state = "ice"
	desc = "Looks slippery."
	edge_blending_priority = 0
	can_be_plated = FALSE
	wet = TURFSLIP_ICE


// Extra cold variants

