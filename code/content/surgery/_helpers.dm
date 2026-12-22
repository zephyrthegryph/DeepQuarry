/mob/living/proc/get_missing_limbs() as /list /*returns: list(text)*/
	return list()

/mob/living/carbon/human/get_missing_limbs()
	RETURN_TYPE(/list)
	var/list/full /*: list(text) */ = BP_ALL

	for(var/zone in full)
		if(get_bodypart_name(zone))
			full -= zone
	return full
