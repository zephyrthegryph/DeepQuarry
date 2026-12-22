/obj/effect/landmark/poi_loader
	name = "PoI Loader"
	var/size_x //: num|null
	var/size_y //: num|null
	var/poi_type = null //: path|null
	var/remove_from_pool = TRUE as num

INITIALIZE_IMMEDIATE(/obj/effect/landmark/poi_loader)

CAPABILITIES(/obj/effect/landmark/poi_loader)
	setup(PROC_REF(queue_poi))

/obj/effect/landmark/poi_loader/proc/queue_poi() as null
	SSpois.enqueue(src)
