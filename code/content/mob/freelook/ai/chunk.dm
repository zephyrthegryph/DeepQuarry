// CAMERA CHUNK
//
// A 16x16 grid of the map with a list of turfs that can be seen, are visible and are dimmed.
// Allows the Eye to stream these chunks and know what it can and cannot see.

/datum/chunk/camera
	/// Cameras in range (a REL_LIST view), revalidated (can_use(), range) on every acquireVisibleTurfs() pass.
	var/list/cameras //: list(/obj/machinery/camera)

/datum/chunk/camera/acquireVisibleTurfs(list/visible /*: list(/turf = /turf) */)
	for(var/obj/machinery/camera/c as anything in LAZYCOPY(cameras))

		if(!c.can_use())
			continue

		var/turf/point = locate(src.x + 8, src.y + 8, src.z)
		if(exterior_dist(point, c) > 24) // a camera across an exterior page seam is as far as its canonical cell (get_dist() with no live route)
			rel_remove(src, nameof(cameras), c)

		for(var/turf/t in c.can_see())
			visible[t] = t

	for(var/mob/living/silicon/ai/AI in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
		for(var/turf/t in AI.seen_camera_turfs())
			visible[t] = t

// Create a new camera chunk, since the chunks are made as they are needed.

/datum/chunk/camera/New(loc, x, y, z as num)
	for(var/obj/machinery/camera/c in exterior_range(16, locate(x + 8, y + 8, z)))
		if(c.can_use())
			rel_add(src, nameof(cameras), c)
	..()

/mob/living/silicon/proc/provides_camera_vision() as num
	return 0

/mob/living/silicon/ai/provides_camera_vision()
	return stat != DEAD

/mob/living/silicon/robot/provides_camera_vision()
	return src.camera && src.camera.network.len && (z in using_map.contact_levels)

/mob/living/silicon/ai/proc/seen_camera_turfs() as /list /*returns: list(/atom)*/
	return seen_turfs_in_range(src, world.view)

CAPABILITIES(/datum/chunk/camera)
	ref_many(nameof(cameras))

