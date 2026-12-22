// Mob chunks (roadmap S3: mob chunk keys).
//
// A 16x16 chunk that something waits on is a /datum/mob_chunk. A mob entering, leaving or moving in
// it raises its bits -- MOB_CHUNK_WATCH_ANY_MOB for any mob, MOB_CHUNK_WATCH_PLAYER for a mob with a
// client -- and whatever sleeps on it (a calm AI brain, a dormant looping sound, a proximity-gated
// object) is called back: watch_mob_chunks(watcher, chunks, mask, PROC_REF(x)) runs
// watcher.x(chunk, bits). Watchers are held by REF text, so a deleted watcher is dropped at the
// next wake. A chunk exists once something watched or read it (bounded by the map), and mob movement
// skips the raise entirely while nothing watches any chunk.

/// Chunk id -> /datum/mob_chunk, for chunks something watches.
GLOBAL_LIST_EMPTY(mob_chunks) //: list(text = /datum/mob_chunk)
/// Live any-mob and player chunk watches. Movement publishes only while these are non-zero; a
/// watch dropped with its watcher leaves them high, which only costs lookups.
GLOBAL_VAR_INIT(mob_chunk_watches, 0) //: num|null
GLOBAL_VAR_INIT(player_chunk_watches, 0) //: num|null

/datum/mob_chunk
	var/id as num|null
	/// handle_of(watcher) -> list(mask, handler).
	var/alist/watchers //: alist(num|text = tuple(num,text))
	/// handle_of(mob) -> TRUE for every living mob standing in this chunk, kept by publish_mob_move() and the mob's init and destroy. Held by REF text like the
	/// watchers, so a deleted mob never lingers; the AI packs read it to find who is near (living_in_chunk()). Filled by a scan when the chunk is made.
	var/alist/living_refs //: alist(num|text = num)

/// The chunk id for a location, or null off-map.
/proc/mob_chunk_id(atom/location) as num
	var/turf/T = get_turf(location)
	if(!T)
		return
	return MOB_CHUNK_NUMERIC_KEY(T.z, MOB_CHUNK_COORD(T.x), MOB_CHUNK_COORD(T.y))

/// The chunk entity for `id`, made on first use.
/proc/mob_chunk(id as num) as /datum/mob_chunk
	var/datum/mob_chunk/C = GLOB.mob_chunks["[id]"]
	if(!C)
		C = new
		C.id = id
		GLOB.mob_chunks["[id]"] = C
		mob_chunk_scan(C)
	return C

/// Fills a new chunk's living_refs from the turfs it covers (the ids are MOB_CHUNK_NUMERIC_KEY(z, chunk_x, chunk_y)).
/proc/mob_chunk_scan(datum/mob_chunk/C) as null
	var/chunk_x = C.id % 256
	var/rest = (C.id - chunk_x) / 256
	var/chunk_y = rest % 256
	var/z = (rest - chunk_y) / 256
	if(z < 1 || z > world.maxz)
		return
	for(var/x in (chunk_x * CHUNK_SIZE + 1) to min(chunk_x * CHUNK_SIZE + CHUNK_SIZE, world.maxx))
		for(var/y in (chunk_y * CHUNK_SIZE + 1) to min(chunk_y * CHUNK_SIZE + CHUNK_SIZE, world.maxy))
			var/turf/T = locate(x, y, z)
			if(!T)
				continue
			for(var/mob/living/L as anything in turf_contents_of_type(T, /mob/living))
				ALAZYSET(C.living_refs, handle_of(L), TRUE)

/// The living mobs standing in the chunk with id `id` (a fresh list; callers filter stat and deletion).
/proc/living_in_chunk(id as num) as /list /*returns: list(/mob/living)*/
	. = list()
	var/datum/mob_chunk/C = GLOB.mob_chunks["[id]"] || mob_chunk(id)
	for(var/key in C.living_refs)
		var/mob/living/L = handle_get(key)
		if(L)
			. += L

/// A living mob came into (`entered` TRUE) or left the chunk with id `id`: kept only for chunks that exist (a new chunk scans).
/proc/living_chunk_note(mob/living/L, id as num, entered as num) as null
	if(isnull(id))
		return
	var/datum/mob_chunk/C = GLOB.mob_chunks["[id]"]
	if(!C)
		return
	if(entered)
		ALAZYSET(C.living_refs, handle_of(L), TRUE)
	else
		C.living_refs?.Remove(entity_handle_of(L))
		UNSETEMPTY(C.living_refs)

/// Raises `bits` on chunk `id` if anything watches it.
/proc/mob_chunk_changed(id as num, bits as num) as null
	if(isnull(id))
		return
	var/datum/mob_chunk/C = GLOB.mob_chunks["[id]"]
	if(!C)
		return
	if(!length(C.watchers)) // kept: its living index is read by turrets and packs, and making it again scans 256 turfs
		return
	for(var/key in C.watchers.Copy())
		var/list/watch = C.watchers[key]
		if(!watch || !(watch[1] & bits))
			continue
		var/datum/watcher = handle_get(key)
		if(!watcher)
			if(C.watchers)
				C.watchers -= key
			continue
		MOVE_COST_BEGIN(watcher_started)
		call_named(watcher, watch[2], C, bits)
		move_cost_listener(watcher_started, "chunk watcher", "mob chunk [id]", watch[2], watcher)

/// Every chunk within `radius` tiles of `center`.
/proc/mob_chunks_around(turf/center, radius as num) as /list /*returns: list(/datum/mob_chunk|null)*/
	. = list()
	if(!center)
		return
	for(var/chunk_x in MOB_CHUNK_COORD(max(center.x - radius, 1)) to MOB_CHUNK_COORD(min(center.x + radius, world.maxx)))
		for(var/chunk_y in MOB_CHUNK_COORD(max(center.y - radius, 1)) to MOB_CHUNK_COORD(min(center.y + radius, world.maxy)))
			. += mob_chunk(MOB_CHUNK_NUMERIC_KEY(center.z, chunk_x, chunk_y))

/// mob_chunks_around() through the continuous exterior's page seams (doc/rewrite/proposals/continuous_space.md step 4): with a live route whose
/// canonical square around `center` crosses the center's grid, the chunks of the live cells past the seam join, each once. Exactly
/// mob_chunks_around() with no live route, off a route, and while the square lies in the center's grid.
/proc/mob_chunks_around_seams(turf/center, radius as num) as /list /*returns: list(/datum/mob_chunk|null)*/
	. = mob_chunks_around(center, radius)
	if(!center || !length(GLOB.exterior_route_levels))
		return
	var/datum/exterior_route/R = exterior_route_on(center.z)
	if(!R)
		return
	var/list/box /*: list(num) */ = R.grid_box(center)
	var/list/c /*: list(num) */ = R.canonical_of(center)
	if(!box || (c[1] - radius >= box[1] && c[1] + radius <= box[3] && c[2] - radius >= box[2] && c[2] + radius <= box[4]))
		return
	var/list/chunks /*: list(/datum/mob_chunk|null) */ = .
	var/alist/have = alist()
	for(var/datum/mob_chunk/C as anything in chunks)
		have[C.id] = TRUE
	for(var/list/row /*: list(num|/turf|null) */ as anything in R.view_cells(center, radius, radius))
		var/turf/real = row[3]
		if(!real)
			continue
		var/id = MOB_CHUNK_NUMERIC_KEY(real.z, MOB_CHUNK_COORD(real.x), MOB_CHUNK_COORD(real.y))
		if(have[id])
			continue
		have[id] = TRUE
		chunks += mob_chunk(id)

/// `watcher`.handler(chunk, bits) runs when `mask` is raised on any of `chunks`. Returns the chunks, for unwatch_mob_chunks().
/proc/watch_mob_chunks(datum/watcher, list/chunks /*: list(/datum/mob_chunk|null) */, mask as num, handler as text) as /list /*returns: list(/datum/mob_chunk|null)*/
	var/key = handle_of(watcher)
	for(var/datum/mob_chunk/C as anything in chunks)
		if(key) // a deleted watcher would be dropped on the first raise anyway
			ALAZYSET(C.watchers, key, list(mask, handler))
	if(mask & MOB_CHUNK_WATCH_ANY_MOB)
		GLOB.mob_chunk_watches += length(chunks)
	if(mask & MOB_CHUNK_WATCH_PLAYER)
		GLOB.player_chunk_watches += length(chunks)
	return chunks

/// Drops watches made by watch_mob_chunks(). Returns null, for `chunks = unwatch_mob_chunks(...)`.
/proc/unwatch_mob_chunks(datum/watcher, list/chunks /*: list(/datum/mob_chunk) */, mask as num) as /list /*returns: list(/datum/mob_chunk)*/
	var/key = entity_handle_of(watcher)
	for(var/datum/mob_chunk/C as anything in chunks)
		LAZYREMOVE(C.watchers, key)
	if(mask & MOB_CHUNK_WATCH_ANY_MOB)
		GLOB.mob_chunk_watches = max(GLOB.mob_chunk_watches - length(chunks), 0)
	if(mask & MOB_CHUNK_WATCH_PLAYER)
		GLOB.player_chunk_watches = max(GLOB.player_chunk_watches - length(chunks), 0)
	return null

/// A mob appeared in or vanished from `location`'s chunk (Initialize, Destroy).
/proc/publish_mob_chunk(atom/location, entered = null as num) as null
	if(isliving(location) && !isnull(entered))
		living_chunk_note(location, mob_chunk_id(location), entered)
	if(GLOB.mob_chunk_watches)
		mob_chunk_changed(mob_chunk_id(location), MOB_CHUNK_WATCH_ANY_MOB)

/// A player is in `T`'s chunk.
/proc/publish_player_chunk(turf/T) as null
	if(T)
		mob_chunk_changed(mob_chunk_id(T), MOB_CHUNK_WATCH_PLAYER)

/**
 * /mob/Moved()'s one publish. The new chunk hears MOB_CHUNK_WATCH_ANY_MOB (while anything watches
 * chunks) plus MOB_CHUNK_WATCH_PLAYER for a player (while anything watches players). The old chunk
 * hears MOB_CHUNK_WATCH_ANY_MOB only when the step crossed a chunk edge. Callers gate on the two
 * counters first.
 */
/proc/publish_mob_move(atom/old_loc, atom/movable/mover, player as num) as null
	if(isliving(mover) && length(GLOB.mob_chunks)) // the living-mob index of every chunk that exists follows the mob, watched or not
		var/living_new_id = mob_chunk_id(mover)
		var/living_old_id = mob_chunk_id(old_loc)
		if(living_old_id != living_new_id)
			living_chunk_note(mover, living_old_id, FALSE)
			living_chunk_note(mover, living_new_id, TRUE)
	var/bits = GLOB.mob_chunk_watches ? MOB_CHUNK_WATCH_ANY_MOB : 0
	if(player && GLOB.player_chunk_watches)
		bits |= MOB_CHUNK_WATCH_PLAYER
	if(!bits)
		return
	var/new_id = mob_chunk_id(mover)
	mob_chunk_changed(new_id, bits)
	if(bits & MOB_CHUNK_WATCH_ANY_MOB)
		var/old_id = mob_chunk_id(old_loc)
		if(old_id != new_id)
			mob_chunk_changed(old_id, MOB_CHUNK_WATCH_ANY_MOB)

// ---------------------------------------------------------------- proximity gate

/// TRUE when a living mob (a player, with `players_only`) is within `radius` tiles.
/atom/movable/proc/mob_near(radius as num, players_only = FALSE as num) as num
	var/turf/T = get_turf(src)
	if(!T)
		return FALSE
	for(var/mob/living/L in exterior_range(radius, T))
		if(!players_only || L.client)
			return TRUE
	return FALSE
