/proc/IsValidSrc(datum/D) as num
	if(istype(D))
		return !QDELETED(D)
	return FALSE

/// No op
/proc/pass(...) as null
	return
