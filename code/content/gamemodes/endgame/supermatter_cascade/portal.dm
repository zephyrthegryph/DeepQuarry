/*** EXIT PORTAL ***/

/obj/singularity/narsie/large/exit
	name = "Bluespace Rift"
	desc = "NO TIME TO EXPLAIN, JUMP IN"
	icon = 'icons/obj/rift.dmi'
	icon_state = "rift"

	move_self = 0
	announce=0
	cause_hell=0

	plane = PLANE_LIGHTING_ABOVE // ITS SO BRIGHT

	consume_range = 6

/// The rift's step (the singularity's every()): every player sees it, and it eats.
/obj/singularity/narsie/large/exit/singularity_frame(datum/act/timer/A)
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(M.client)
			M.see_rift(src)
	eat()

/obj/singularity/narsie/large/exit/acquire(mob/food)
	return

/obj/singularity/narsie/large/exit/consume(const/atom/A)
	if(!(A.singuloCanEat()))
		return 0

	if (istype(A, /mob/living/))
		var/mob/living/L = A
		var/atom/movable/buckle = L.buckled_to()
		if(istype(buckle, /obj/structure/bed))
			var/obj/structure/bed/O = buckle
			do_teleport(O, pick(GLOB.endgame_safespawns))
			L.forceMove(O.loc)
		else
			do_teleport(L, pick(GLOB.endgame_safespawns)) //dead-on precision

	else if (istype(A, /obj/mecha/))
		do_teleport(A, pick(GLOB.endgame_safespawns)) //dead-on precision

	else if (isturf(A))
		var/turf/T = A
		var/dist = exterior_dist(T, src)
		if (dist <= consume_range && T.density)
			T.set_density(FALSE)

		for (var/atom/movable/AM in turf_contents_of_type(T, /atom/movable))
			if (AM == src) // This is the snowflake.
				continue

			if (dist <= consume_range)
				consume(AM)
				continue

			if (dist > consume_range)
				if(!(AM.singuloCanEat()))
					continue

				if (INVISIBILITY_ABSTRACT == AM.invisibility)
					continue

				AM.singularity_pull(src, src.current_size)


/mob
	//thou shall always be able to see the rift

/mob/proc/see_rift(obj/singularity/narsie/large/exit/R) as null
	var/turf/T_mob = get_turf(src)
	var/image/riftimage = STATE_GET(src, mob_misc, riftimage)
	if((R.z == T_mob.z) && (get_dist(R,T_mob) <= (R.consume_range+10)) && !(R in exterior_seen(T_mob)))
		if(!riftimage)
			riftimage = image('icons/obj/rift.dmi',T_mob,"rift",1,1)
			STATE_SET(src, mob_misc, riftimage, riftimage)
			riftimage.plane = PLANE_LIGHTING_ABOVE
			riftimage.mouse_opacity = 0

		var/new_x = 32 * (R.x - T_mob.x) + R.pixel_x
		var/new_y = 32 * (R.y - T_mob.y) + R.pixel_y
		riftimage.pixel_x = new_x
		riftimage.pixel_y = new_y
		image_anchor(riftimage, T_mob)

		src << riftimage
	else
		if(riftimage)
			spent(riftimage)

