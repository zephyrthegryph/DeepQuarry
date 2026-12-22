/obj/effect/bhole
	resistance_flags = BOMB_PROOF
	name = "black hole"
	icon = 'icons/obj/objects.dmi'
	desc = "FUCK FUCK FUCK AAAHHH"
	icon_state = "bhole3"
	opacity = 1
	density = FALSE
	anchored = TRUE

CAPABILITIES(/obj/effect/bhole)
	configure(movable_motion(unacidable = TRUE))
	after_init(0.4 SECONDS, then(PROC_REF(controller)))

/obj/effect/bhole/proc/controller(datum/act/A) as null
	if(!isturf(loc))
		consume(src)
		return

	if(prob(5))
		visible_message(span_warning("\The [src] fizzles out and collapses."))
		consume(src)
		return

	//DESTROYING STUFF AT THE EPICENTER
	for(var/mob/living/M in exterior_orange(1,src))
		spent(M)
	for(var/obj/O in exterior_orange(1,src))
		spent(O)
	var/base_turf = get_base_turf_by_area(src)
	for(var/turf/simulated/ST in exterior_orange(1,src))
		if(ST.type == base_turf)
			continue
		ST.ChangeTurf(base_turf)
	after(src, 0.6 SECONDS, PROC_REF(pull_1))

/obj/effect/bhole/proc/pull_1() as null
	grav(10, 4, 10, 0)
	after(src, 0.6 SECONDS, PROC_REF(pull_2))

/obj/effect/bhole/proc/pull_2() as null
	grav(8, 4, 10, 0)
	after(src, 0.6 SECONDS, PROC_REF(pull_3))

/obj/effect/bhole/proc/pull_3() as null
	grav(9, 4, 10, 0)
	after(src, 0.6 SECONDS, PROC_REF(pull_4))

/obj/effect/bhole/proc/pull_4() as null
	grav(7, 3, 40, 1)
	after(src, 0.6 SECONDS, PROC_REF(pull_5))

/obj/effect/bhole/proc/pull_5() as null
	grav(5, 3, 40, 1)
	after(src, 0.6 SECONDS, PROC_REF(pull_6))

/obj/effect/bhole/proc/pull_6() as null
	grav(6, 3, 40, 1)
	after(src, 0.6 SECONDS, PROC_REF(pull_7))

/obj/effect/bhole/proc/pull_7() as null
	grav(4, 2, 50, 6)
	after(src, 0.6 SECONDS, PROC_REF(pull_8))

/obj/effect/bhole/proc/pull_8() as null
	grav(3, 2, 50, 6)
	after(src, 0.6 SECONDS, PROC_REF(pull_9))

/obj/effect/bhole/proc/pull_9() as null
	grav(2, 2, 75,25)
	after(src, 0.6 SECONDS, PROC_REF(move))

/obj/effect/bhole/proc/move() as null
	//MOVEMENT
	if(prob(50))
		set_anchored(FALSE)
		step(src, pick(GLOB.alldirs))
		set_anchored(TRUE)
	controller()

/obj/effect/bhole/proc/grav(r as num, ex_act_force as num, pull_chance as num, turf_removal_chance as num) as null
	if(!isturf(loc))	//blackhole cannot be contained inside anything. Weird stuff might happen
		consume(src)
		return
	for(var/t = -r, t < r, t++)
		affect_coord(x+t, y-r, ex_act_force, pull_chance, turf_removal_chance)
		affect_coord(x-t, y+r, ex_act_force, pull_chance, turf_removal_chance)
		affect_coord(x+r, y+t, ex_act_force, pull_chance, turf_removal_chance)
		affect_coord(x-r, y-t, ex_act_force, pull_chance, turf_removal_chance)
	return

/obj/effect/bhole/proc/affect_coord(x as num, y as num, ex_act_force as num, pull_chance as num, turf_removal_chance as num) as null
	//Get turf at coordinate
	var/turf/T = locate(x, y, z)
	if(isnull(T))	return

	//Pulling and/or ex_act-ing movable atoms in that turf
	if( prob(pull_chance) )
		for(var/obj/O in turf_contents_of_type(T, /obj))
			if(O.anchored)
				O.ex_act(ex_act_force)
			else
				step_towards(O,src)
		for(var/mob/living/M in turf_contents_of_type(T, /mob/living))
			step_towards(M,src)

	//Destroying the turf
	if( T && istype(T,/turf/simulated) && prob(turf_removal_chance) )
		var/turf/simulated/ST = T
		var/base_turf = get_base_turf_by_area(src)
		if(ST.type != base_turf)
			ST.ChangeTurf(base_turf)

