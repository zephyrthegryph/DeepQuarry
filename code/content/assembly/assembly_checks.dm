/proc/isassembly(O /*: /obj/item */) as num
	if(istype(O, /obj/item/assembly))
		return 1
	return 0

/proc/isigniter(O /*: /obj/item */) as num
	if(istype(O, /obj/item/assembly/igniter))
		return 1
	return 0

/proc/isprox(O /*: /obj/item */) as num
	if(istype(O, /obj/item/assembly/prox_sensor))
		return 1
	return 0

/proc/issignaler(O /*: /obj/item */) as num
	if(istype(O, /obj/item/assembly/signaler))
		return 1
	return 0

/proc/istimer(O /*: /obj/item/assembly */) as num
	if(istype(O, /obj/item/assembly/timer))
		return 1
	return 0
