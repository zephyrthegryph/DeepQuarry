// VISUAL NET
//
// The datum containing all the chunks.

/datum/visualnet
	// The chunks of the map, mapping the areas that an object can see.
	var/list/chunks //: list(text = /datum/chunk)
	var/ready = 0 as num
	var/chunk_type = /datum/chunk //: path

CAPABILITIES(/datum/visualnet)
	owns_many(nameof(chunks))

/datum/visualnet/New()
	..()
	join_registries()

REGISTRY_MEMBERSHIP(/datum/visualnet, REGISTRY_VISUAL_NETS)

// Checks if a chunk has been Generated in x, y, z.
/datum/visualnet/proc/chunkGenerated(x as num, y as num, z as num) as /datum/chunk
	x &= ~0xf
	y &= ~0xf
	var/key = "[x],[y],[z]"
	return (LAZYACCESS(chunks, key))

// Returns the chunk in the x, y, z.
// If there is no chunk, it creates a new chunk and returns that.
/datum/visualnet/proc/getChunk(x as num, y as num, z as num) as /datum/chunk
	x &= ~0xf
	y &= ~0xf
	var/key = "[x],[y],[z]"
	if(!LAZYACCESS(chunks, key))
		rel_add(src, nameof(chunks), new chunk_type(null, x, y, z), key)

	return LAZYACCESS(chunks, key)

// Updates what the aiEye can see. It is recommended you use this when the aiEye moves or it's location is set.

/datum/visualnet/proc/visibility(list/moved_eyes /*: list(/mob/observer/eye) */, client/C, list/other_eyes /*: list(/mob/observer/eye) */) as null
	if(!islist(moved_eyes))
		moved_eyes = moved_eyes ? list(moved_eyes) : list()
	if(islist(other_eyes))
		other_eyes = (other_eyes - moved_eyes)
	else
		other_eyes = list()

	var/list/chunks_pre_seen /*: list(/datum/chunk) */ = list()
	var/list/chunks_post_seen /*: list(/datum/chunk) */ = list()

	for(var/mob/observer/eye/eye as anything in moved_eyes)
		if(C)
			chunks_pre_seen |= eye.visibleChunks
		// 0xf = 15
		var/static_range = eye.static_visibility_range
		var/x1 = max(0, eye.x - static_range) & ~(CHUNK_SIZE - 1)
		var/y1 = max(0, eye.y - static_range) & ~(CHUNK_SIZE - 1)
		var/x2 = min(world.maxx, eye.x + static_range) & ~(CHUNK_SIZE - 1)
		var/y2 = min(world.maxy, eye.y + static_range) & ~(CHUNK_SIZE - 1)

		var/list/visibleChunks /*: list(/datum/chunk|null) */ = list()

		for(var/x = x1; x <= x2; x += CHUNK_SIZE)
			for(var/y = y1; y <= y2; y += CHUNK_SIZE)
				visibleChunks |= getChunk(x, y, eye.z)

		var/list/remove /*: list(/datum/chunk) */ = eye.visibleChunks - visibleChunks
		var/list/add /*: list(/datum/chunk|null) */ = visibleChunks - eye.visibleChunks

		for(var/datum/chunk/c as anything in remove)
			c.remove(eye, FALSE)

		for(var/datum/chunk/c as anything in add)
			c.add(eye, FALSE)

		if(C)
			chunks_post_seen |= eye.visibleChunks

	if(C)
		for(var/mob/observer/eye/eye as anything in other_eyes)
			chunks_post_seen |= eye.visibleChunks

		var/list/remove /*: list(/datum/chunk) */ = chunks_pre_seen - chunks_post_seen
		var/list/add /*: list(/datum/chunk) */ = chunks_post_seen - chunks_pre_seen

		for(var/datum/chunk/c as anything in remove)
			C.images -= c.obscured

		for(var/datum/chunk/c as anything in add)
			if(length(c.obscured)) C.images += c.obscured

// Updates the chunks that the turf is located in. Use this when obstacles are destroyed or	when doors open.

/datum/visualnet/proc/updateVisibility(atom/A, opacity_check = 1 as num) as null

	if(!SSticker || (opacity_check && !A.opacity))
		return
	majorChunkChange(A, 2)

/datum/visualnet/proc/updateChunk(x as num, y as num, z as num) as null
	// 0xf = 15
	if(!chunkGenerated(x, y, z))
		return
	var/datum/chunk/chunk = getChunk(x, y, z)
	chunk.hasChanged()

// Never access this proc directly!!!!
// This will update the chunk and all the surrounding chunks.
// It will also add the atom to the cameras list if you set the choice to 1.
// Setting the choice to 0 will remove the camera from the chunks.
// If you want to update the chunks around an object, without adding/removing a camera, use choice 2.

/datum/visualnet/proc/majorChunkChange(atom/c, choice as num) as null
	// 0xf = 15
	if(!c)
		return

	var/turf/T = get_turf(c)
	if(T)
		var/x1 = max(0, T.x - 8) & ~0xf
		var/y1 = max(0, T.y - 8) & ~0xf
		var/x2 = min(world.maxx, T.x + 8) & ~0xf
		var/y2 = min(world.maxy, T.y + 8) & ~0xf


		for(var/x = x1; x <= x2; x += 16)
			for(var/y = y1; y <= y2; y += 16)
				if(chunkGenerated(x, y, T.z))
					var/datum/chunk/chunk = getChunk(x, y, T.z)
					onMajorChunkChange(c, choice, chunk)
					chunk.hasChanged()
		if(length(GLOB.exterior_route_levels) && exterior_route_on(T.z))
			seam_chunk_change(c, choice, T)

/// majorChunkChange() past an exterior page seam (doc/rewrite/proposals/continuous_space.md step 4): what stands near a seam sees the canonical
/// cells past it, which live on another level, so each canonical cell within 8 of T resolves to its real chunk (its own level's, by its raw
/// coordinates) and that chunk takes the change. Chunks stay per level; only the lookup crosses the seam.
/datum/visualnet/proc/seam_chunk_change(atom/c, choice as num, turf/T) as null
	var/alist/done = alist()
	var/changed = 0
	for(var/turf/real as anything in exterior_turfs_around(T, 8))
		if(real.z == T.z)
			continue
		var/cx = real.x & ~0xf
		var/cy = real.y & ~0xf
		var/key = (real.z * 1024 + cx) * 1024 + cy
		if(done[key])
			continue
		done[key] = TRUE
		if(!chunkGenerated(cx, cy, real.z))
			continue
		var/datum/chunk/chunk = getChunk(cx, cy, real.z)
		onMajorChunkChange(c, choice, chunk)
		chunk.hasChanged()
		changed++
	if(changed)
		log_mapping("visualnet: [c] ([choice]) at z[T.z] [T.x],[T.y] changed [changed] chunk(s) past an exterior seam")

/datum/visualnet/proc/onMajorChunkChange(atom/c, choice as num, datum/chunk/chunk) as null

// Will check if a mob is on a viewable turf. Returns 1 if it is, otherwise returns 0.

/datum/visualnet/proc/checkVis(mob/living/target as mob) as num
	// 0xf = 15
	var/turf/position = get_turf(target)
	return checkTurfVis(position)

/datum/visualnet/proc/checkTurfVis(turf/position) as num
	var/datum/chunk/chunk = getChunk(position.x, position.y, position.z)
	if(chunk)
		if(chunk.changed)
			chunk.hasChanged(1) // Update now, no matter if it's visible or not.
		if(chunk.visibleTurfs[position])
			return 1
	return 0

// Debug verb for VVing the chunk that the turf is in.

/datum/visualnet/proc/clear_references(list/moved_eyes /*: list(/mob/observer/eye) */, client/C) as null
	if(!islist(moved_eyes))
		moved_eyes = moved_eyes ? list(moved_eyes) : list()

	var/list/chunks_pre_seen /*: list(/datum/chunk) */ = list()

	for(var/mob/observer/eye/eye as anything in moved_eyes)
		if(C)
			chunks_pre_seen |= eye.visibleChunks

	if(C)
		for(var/datum/chunk/c as anything in chunks_pre_seen)
			for(var/mob/observer/eye/eye as anything in moved_eyes)
				c.remove(eye)
