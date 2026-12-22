/atom/proc/contains(atom/location) as num
	if(!location)
		return 0
	if(location == src)
		return 1

	return contains(location.loc)
