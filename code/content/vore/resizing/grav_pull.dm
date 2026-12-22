//
//	Gravity Pull effect which draws in movable objects to its center.
//	In this case, "number" refers to the range.  directions is ignored.
//
/datum/effect/effect/system/grav_pull
	var/pull_radius = 3 as num
	var/pull_anchored = 0 as num
	var/break_windows = 0 as num

/datum/effect/effect/system/grav_pull/set_up(range as num, num as num, loca /*: /turf */)
	pull_radius = range
	number = num
	if(istype(loca, /turf/))
		rel_set(src, nameof(location), loca)
	else
		rel_set(src, nameof(location), get_turf(loca))

/datum/effect/effect/system/grav_pull/start()
	if(holder)
		rel_set(src, nameof(location), get_turf(holder))
	for(var/i = 0, i < number, i++)
		after(src, i * 25, PROC_REF(do_pull))

/datum/effect/effect/system/grav_pull/proc/do_pull() as null
	// Let's just make this one loop.
	for(var/X in exterior_orange(pull_radius, get_location()))
		// Movable atoms only
		if(!ismovable(X) || istype(X, /obj/effect/overlay))
			continue

		if(ishuman(X))
			var/mob/living/carbon/human/H = X
			if(istype(H.get_equipped_item(SLOT_ID_SHOES), /obj/item/clothing/shoes/magboots))
				var/obj/item/clothing/shoes/magboots/M = H.get_equipped_item(SLOT_ID_SHOES)
				if(M.magpulse)
					step_towards(H, get_location()) //step just once with magboots
					continue
			step_towards(H, get_location()) //step twice
			step_towards(H, get_location())
		else
			if(break_windows && istype(X, /obj/structure/window)) //shatter windows
				var/obj/structure/window/W = X
				W.ex_act(2.0)

			if(isobj(X))
				var/obj/O = X
				if(O.anchored)
					if(!pull_anchored)
						continue // Don't pull anchored stuff unless configured
					step_towards(X, get_location())  // step just once if anchored
					continue

			step_towards(X, get_location()) // Step twice
			step_towards(X, get_location())
