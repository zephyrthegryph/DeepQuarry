/mob/living/proc/update_pulling() as null
	if(src?.pulling_target())
		if(incapacitated())
			stop_pulling()

/mob/living/proc/update_sight() as null
	if(!seedarkness)
		see_invisible = SEE_INVISIBLE_NOLIGHTING
	else
		see_invisible = initial(see_invisible)

	sight = initial(sight)
	sight |= src.sight_flags|SEE_BLACKNESS

	return
