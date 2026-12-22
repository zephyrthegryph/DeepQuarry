/turf/proc/ReplaceWithLattice() as null
	src.ChangeTurf(get_base_turf_by_area(src))
	new /obj/structure/lattice( locate(src.x, src.y, src.z) )

// Removes all signs of lattice on the pos of the turf -Donkieyo
/turf/proc/RemoveLattice() as null
	var/obj/structure/lattice/L = locate(/obj/structure/lattice, src)
	if(L)
		spent(L)

// Called after turf replaces old one
/turf/proc/post_change() as null
	levelupdate()

	// The edges around this turf, and the 'ceiling-less' gap of the tile below, read the new turf.
	turf_edges_refresh(src)
	var/turf/simulated/below = GetBelow(src)
	if(istype(below))
		below.edges_refresh()

// Under LINDA, a turf is "simulated" if it's /turf/simulated. Stub returns simulated-ness.
/proc/has_valid_atmos_zone(turf/simulated/T) as num
	return istype(T)

/// From base of turf/ChangeTurf(): (path, list/new_baseturfs, flags, list/post_change_callbacks). `post_change_callbacks` is a list a handler appends its row to with turf_change_then(); each runs as after(owner, 0, PROC_REF, with = list(the new turf)) after the turf has changed.
ACTION(turf_change, path /*: path /turf */, new_baseturfs /*: path /turf|list(path /turf) */, flags as num, post_change_callbacks /*: list(/datum|/proc) */, FIXED, notice = /datum/notice/turf_change)

/// The handlers write into the notice and ChangeTurf() reads the callbacks they appended once PUBLISH returns (the read_back lint).
/datum/notice/turf_change
	read_back = TRUE

/// ChangeTurf() calls since boot (a deterministic cost counter for first loads: tests read the difference across a build).
GLOBAL_VAR_INIT(turf_change_calls, 0) //: num

/// While a shuttle move runs (translate_turfs()), the work that reads a changed turf's neighbourhood waits for the move's end and runs once per turf:
/// starlight of the space around a changed turf and the edge masks of its 3x3 are functions of the final layout, not of each ChangeTurf() call.
/// A shuttle move is running (translate_turfs()).
GLOBAL_VAR_INIT(turf_move_open, FALSE) //: num|null
/// The turfs ChangeTurf() made during the move: turf -> TRUE.
GLOBAL_LIST_EMPTY(turf_move_changed) //: list(/turf = num)
/// Simulated turfs whose edge masks were asked for again during the move: turf -> TRUE.
GLOBAL_LIST_EMPTY(turf_move_edges) //: list(/turf/simulated = num)
/// ChangeTurf() calls the move made, and the time `new N` took in them (diagnostics for SHUTTLE_MOVE_PROFILE).
GLOBAL_VAR_INIT(turf_move_calls, 0) //: num|null
GLOBAL_VAR_INIT(turf_move_new_ms, 0) //: num|null
/// ChangeTurf()'s own time by stage while the batch is open, in ms: stage name -> ms summed over the calls (the teardown's stage line and the
/// turf change cost test read it; `new` is turf_move_new_ms again, so the stages add up to the whole call).
GLOBAL_LIST_EMPTY(turf_move_stage_ms) //: list(text = num)
/// The batch's flush (turf_move_flush()) by part, ms: "starlight" (the ring of each changed turf), "edges" (the queued edge masks), and
/// "edge turfs", the count of edge masks recomputed.
GLOBAL_LIST_EMPTY(turf_move_flush_ms) //: list(text = num)

/// Charges the time since `since` (a TICK_USAGE_REAL reading) to ChangeTurf()'s stage `stage` and returns the reading it took.
/proc/turf_move_stage(stage as text, since as num) as num
	var/now = TICK_USAGE_REAL
	GLOB.turf_move_stage_ms[stage] += TICK_DELTA_TO_MS(now - since)
	return now

/// ChangeTurf()'s stages since `before` (a copy of GLOB.turf_move_stage_ms), costliest first: "stage ms, ...", with their sum.
/proc/turf_move_stage_text(list/before /*: list(text = num) */) as text
	var/list/grown /*: list(text = num) */ = list()
	var/total = 0
	for(var/stage in GLOB.turf_move_stage_ms)
		var/ms = GLOB.turf_move_stage_ms[stage] - (before?[stage] || 0)
		if(ms > 0)
			grown[stage] = ms
			total += ms
	var/list/parts /*: list(text) */ = list()
	while(length(grown))
		var/best
		for(var/stage in grown)
			if(isnull(best) || grown[stage] > grown[best])
				best = stage
		parts += "[best] [round(grown[best], 0.1)]"
		grown -= best
	return "[jointext(parts, ", ")] (sum [round(total, 0.1)])"
/// Close only the outermost synchronous edit. Never carry the batch into another tick.
/proc/turf_move_finish() as null
	GLOB.turf_move_open = FALSE
	turf_move_flush()
	GLOB.turf_move_changed.Cut()

/// Runs the deferred neighbourhood work of a move once: starlight on each space turf next to a changed turf, then each queued edge mask.
/proc/turf_move_flush() as null
	var/flush_at = TICK_USAGE_REAL
	if(CONFIG_GET(number/starlight))
		var/list/seen /*: list(/turf = num) */ = list()
		for(var/turf/changed_turf as anything in GLOB.turf_move_changed)
			turf_move_starlight_ring(changed_turf, seen)
	var/edges_at = TICK_USAGE_REAL
	GLOB.turf_move_flush_ms["starlight"] += TICK_DELTA_TO_MS(edges_at - flush_at)
	var/list/queued /*: list(/turf/simulated = num) */ = GLOB.turf_move_edges.Copy()
	GLOB.turf_move_edges.Cut()
	for(var/turf/simulated/S as anything in queued)
		if(!QDELETED(S))
			adjacency_refresh(S)
	GLOB.turf_move_flush_ms["edges"] += TICK_DELTA_TO_MS(TICK_USAGE_REAL - edges_at)
	GLOB.turf_move_flush_ms["edge turfs"] += length(queued)

/// Starlight on the one-tile ring of `changed_turf` (a turf ChangeTurf() made inside the edit batch), through a page seam (mapping_exterior.dm):
/// a space turf takes its starlight again, any other its white base. A ring turf already in `seen` is skipped; the caller keeps `seen` for as
/// long as the layout it reads is final.
/proc/turf_move_starlight_ring(turf/changed_turf, list/seen /*: list(/turf = num) */) as null
	if(QDELETED(changed_turf)) // replaced again during the move: its replacement is in the list
		return
	for(var/turf/S as anything in exterior_turfs_around(changed_turf))
		if(seen[S])
			continue
		seen[S] = TRUE
		if(istype(S, /turf/space))
			var/turf/space/vacuum = S
			vacuum.update_starlight()
		else
			S.client_glow_white()

/// Closes the edit batch as turf_move_finish() does, but hands its deferred neighbourhood work to the caller instead of running it: the changed
/// turfs go into `changed` and the queued edge masks into `edges`. A teardown that replaces every turf of a level nobody is on carries them
/// across its slices and runs them once, after its last change (turf_move_flush_carried()): starlight and edge masks are functions of the final
/// layout, and a slice of one to three turfs would otherwise light (and make light sources for) space beside walls the next slice removes.
/proc/turf_move_finish_carry(list/changed /*: list(/turf = num) */, list/edges /*: list(/turf/simulated = num) */) as null
	GLOB.turf_move_open = FALSE
	for(var/turf/T as anything in GLOB.turf_move_changed)
		changed[T] = TRUE
	GLOB.turf_move_changed.Cut()
	for(var/turf/simulated/S as anything in GLOB.turf_move_edges)
		edges[S] = TRUE
	GLOB.turf_move_edges.Cut()

/// Runs carried neighbourhood work (turf_move_finish_carry()) until the kernel's budget is spent, at least one turf a call: starlight on each
/// changed turf's ring (each ring turf once over all the calls: `seen`), then each queued edge mask. Charged to GLOB.turf_move_flush_ms as the
/// batch's own flush is. TRUE when nothing is left. Call it only once the changes it carries are all made.
/proc/turf_move_flush_carried(list/changed /*: list(/turf = num) */, list/edges /*: list(/turf/simulated = num) */, list/seen /*: list(/turf = num) */) as num
	var/flush_at = TICK_USAGE_REAL
	var/starlight = CONFIG_GET(number/starlight)
	while(length(changed))
		var/turf/changed_turf = changed[length(changed)]
		changed.Cut(length(changed))
		if(starlight)
			turf_move_starlight_ring(changed_turf, seen)
		if(KERNEL_OVER_BUDGET)
			break
	var/edges_at = TICK_USAGE_REAL
	GLOB.turf_move_flush_ms["starlight"] += TICK_DELTA_TO_MS(edges_at - flush_at)
	if(length(changed))
		return FALSE
	var/refreshed = 0
	while(length(edges))
		var/turf/simulated/S = edges[length(edges)]
		edges.Cut(length(edges))
		refreshed++
		if(!QDELETED(S))
			adjacency_refresh(S)
		if(KERNEL_OVER_BUDGET)
			break
	GLOB.turf_move_flush_ms["edges"] += TICK_DELTA_TO_MS(TICK_USAGE_REAL - edges_at)
	GLOB.turf_move_flush_ms["edge turfs"] += refreshed
	return !length(edges)

//Creates a new turf
/turf/proc/ChangeTurf(turf/N /*: path /turf */, tell_universe=1 as num, force_lighting_update = 0 as num, preserve_outdoors = FALSE as num) as /turf
	if (!N)
		return
	GLOB.turf_change_calls++
	// Inside the turf edit batch (a teardown slice, a shuttle move) each stage's time is charged to GLOB.turf_move_stage_ms.
	var/move_batch = GLOB.turf_move_open
	var/stage_at = move_batch ? TICK_USAGE_REAL : 0
	RAD_SHIELDING_CHANGED(src)

	if(N == /turf/space)
		var/turf/below = GetBelow(src)
		var/zones_present = has_valid_atmos_zone(below) || has_valid_atmos_zone(src)
		if(istype(below) && zones_present && !(src.z in using_map.below_blocked_levels) && (!istype(below, /turf/open/fixed/wall) && !istype(below, /turf/simulated/sky))) // Weird open space
			N = /turf/simulated/open

	// was `var/obj/fire/old_fire = fire`; ZAS /obj/fire is a stub now
	// and turf.fire isn't set under LINDA. Just drop the var since it's only
	// referenced again at line 92 (commented out).
	// var/obj/old_fire = null
	var/old_dynamic_lighting = dynamic_lighting
	var/old_directional_opacity = directional_opacity
	var/old_outdoors = outdoors
	var/old_dangerous_objects = dangerous_objects
	var/old_dynamic_lumcount = dynamic_lumcount
	var/oldtype = src.type
	var/old_density = src.density
	var/was_open = isopenturf(src)
	var/datum/gas_mixture/old_air
	var/turf/open/old_open_turf = src
	// A successor that holds no air, or shares an immutable mixture (which drops every write), takes nothing: the old turf's air is not read at
	// all, so a floor whose mixture was never made (nothing read its air, or a bulk retirement dropped it with the level) does not make one here
	// only for its unbind to destroy it (generated_station_regions.md phase 4: a retired deck's reset made and destroyed one per floor).
	var/turf/open/successor_path /*: path /turf/open */ = N
	if(istype(old_open_turf) && ispath(N, /turf/open) && !initial(successor_path.immutable_atmos) && old_open_turf.turf_air())
		// Space turfs share one immutable vacuum that outlives this turf, so read
		// it directly instead of allocating a throwaway copy.
		old_air = old_open_turf.immutable_atmos ? old_open_turf.turf_air() : old_open_turf.turf_air().copy()
	var/old_air_shared = istype(old_open_turf) && old_open_turf.immutable_atmos
	var/datum/sunlight_handler/old_shandler
	var/turf/simulated/simself = src
	if(istype(simself) && simself.shandler)
		old_shandler = rel_take(simself, nameof(simself.shandler)) // survives the turf's qdel below
	if(move_batch)
		stage_at = turf_move_stage("head", stage_at)

	var/turf/Ab = GetAbove(src)
	if(Ab)
		Ab.multiz_turf_del(src, DOWN)
	var/turf/Be = GetBelow(src)
	if(Be)
		Be.multiz_turf_del(src, UP)
	if(move_batch)
		stage_at = turf_move_stage("multiz", stage_at)

	// `connections` (turf-to-turf ZAS edge list) and `S.zone` (ZAS zone
	// reference) are both ZAS-only. Under LINDA, turf air adjacency is rebuilt
	// via SSair.add_to_active() on the changed turf, called below.

	// Listeners may append callbacks; each is invoked with the new turf.
	var/list/post_change_callbacks
	if(WANTS(src, /datum/notice/turf_change))
		post_change_callbacks = list()
		PUBLISH(src, turf_change, path = N, new_baseturfs = null, flags = NONE, post_change_callbacks = post_change_callbacks)
	if(move_batch)
		stage_at = turf_move_stage("notice", stage_at)

	unmake_z_transparent()
	changing_turf = TRUE
	// Its place in the adjacency index is handed to the successor: the neighbours recompute once, after it is placed.
	var/adjacency_replacing_before = GLOB.adjacency_replacing
	var/list/adjacency_pending_before = GLOB.adjacency_pending
	GLOB.adjacency_replacing = src.adj_handle
	GLOB.adjacency_pending = list()
	replaced_by(src)
	if(move_batch)
		stage_at = turf_move_stage("replaced_by", stage_at)

	var/new_start = move_batch ? TICK_USAGE_REAL : 0
	var/turf/W = new N( locate(src.x, src.y, src.z) )
	if(move_batch)
		GLOB.turf_move_new_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - new_start)
		stage_at = turf_move_stage("new", new_start)
	adjacency_replacement_done()
	GLOB.adjacency_replacing = adjacency_replacing_before
	GLOB.adjacency_pending = adjacency_pending_before
	if(move_batch)
		GLOB.turf_move_calls++
		GLOB.turf_move_changed[W] = TRUE
		stage_at = turf_move_stage("adjacency", stage_at)
	// Each row is a /datum/post_change_call (turf_change_then()): after(owner, 0, handler, with = list(the new turf)).
	for(var/datum/post_change_call/row as anything in post_change_callbacks)
		var/datum/row_owner = handle_get(row.owner_h)
		if(row_owner && !QDELETED(row_owner))
			after(row_owner, 0, row.handler, with = list(W))
	var/turf/open/new_open_turf = W
	if(old_air && istype(new_open_turf) && new_open_turf.turf_air())
		new_open_turf.turf_air().copy_from(old_air)
	if(old_air_shared)
		old_air = null
	else
		QDEL_NULL(old_air)
	if(ispath(N, /turf/simulated/floor))
		// W.fire was a ZAS hotspot pointer; LINDA hotspots are tracked
		// in SSair.active_hotspots, not as a turf var.
		W.RemoveLattice()
	var/turf/simulated/W_sim = W
	if(istype(W_sim) && old_shandler)
		rel_set(W_sim, nameof(W_sim.shandler), old_shandler)
		rel_set(old_shandler, nameof(old_shandler.holder), W)
	else
		if(old_shandler) // the new turf can't hold one
			ended_with(old_shandler, src)
		if(istype(W_sim) && (SSplanets.is_initialized() && SSplanets.planet_at_z(z)) && has_dynamic_lighting())
			rel_set(W_sim, nameof(W_sim.shandler), new /datum/sunlight_handler(src))
			W_sim.shandler.manualInit()
	// old_fire was ZAS-only; no-op under LINDA (no old fire to remove).
	if(move_batch)
		stage_at = turf_move_stage("carry", stage_at)

	if(tell_universe)
		GLOB.universe.OnTurfChange(W)

	// The ground changed under whoever stands here or on the turf above: their falling and gravity follow it.
	for(var/mob/living/L in W)
		PUBLISH_CHANGE(L, MOB_KEY_GROUND)
	var/turf/above = GetAbove(W)
	if(above)
		for(var/mob/living/L in above)
			PUBLISH_CHANGE(L, MOB_KEY_GROUND)
	if(move_batch)
		stage_at = turf_move_stage("ground", stage_at)

	if(SSair)
		SSair.mark_for_update(W)
	if(move_batch)
		stage_at = turf_move_stage("air_mark", stage_at)

	var/defer_explosion_appearance = SSexplosions.is_bulk_resolving()
	if(defer_explosion_appearance)
		SSexplosions.defer_turf_update(W)
	else
		W.levelupdate()
		if(move_batch)
			stage_at = turf_move_stage("levelupdate", stage_at)
		W.post_change()
	. =  W
	if(move_batch)
		stage_at = turf_move_stage("post_change", stage_at)

	dangerous_objects = old_dangerous_objects

	dynamic_lumcount = old_dynamic_lumcount

	if(SSlighting.is_initialized())
		directional_opacity = old_directional_opacity
		if(!defer_explosion_appearance)
			recalculate_directional_opacity()

		// A floor and vacuum can have identical opacity but different
		// corner samples. Reconcile the replacement's final appearance.
		lighting_smooth_replaced(W, force_lighting_update || W.dynamic_lighting != old_dynamic_lighting)
		if (!defer_explosion_appearance && dynamic_lighting != old_dynamic_lighting && !IS_DYNAMIC_LIGHTING(src))
			set_luminosity(1) // outside dynamic lighting BYOND shows the turf whole
	if(move_batch)
		stage_at = turf_move_stage("lighting", stage_at)

	// Read the settled neighbourhood once, including changes made by post_change.
	// Before lighting starts only the starlight sources need refreshing.
	if(CONFIG_GET(number/starlight) && !defer_explosion_appearance && !move_batch)
		for(var/turf/nearby as anything in exterior_turfs_around(W)) // the one-tile ring, through a page seam (mapping_exterior.dm)
			if(istype(nearby, /turf/space))
				var/turf/space/space_tile = nearby
				space_tile.update_starlight()
			else if(SSlighting.is_initialized())
				nearby.client_glow_white()

	// The Rust opacity layer still holds the old turf's mask (the new turf only marks itself when it starts opaque).
	if(directional_opacity != old_directional_opacity)
		sight_opacity_changed(src)
	if(move_batch)
		stage_at = turf_move_stage("sight", stage_at)

	var/is_open = isopenturf(W)

	if(istype(src, /turf/simulated))
		var/turf/simulated/cur_turf = src
		var/area/A = cur_turf.loc
		if(is_outdoors() && !A.isAlwaysIndoors())
			propogate_sunlight_changes(oldtype, old_density, W)
		if(is_open != was_open)
			do
				cur_turf = GetBelow(cur_turf)
				if(!turf_buildable(cur_turf))
					break
				A = cur_turf.loc
				if(is_open && !A.isAlwaysIndoors())
					cur_turf.make_outdoors()
					cur_turf.propogate_sunlight_changes(oldtype, old_density, W, above = TRUE)
				else
					cur_turf.make_indoors()
			while(isopenturf(cur_turf) && HasBelow(cur_turf.z))

	if(old_shandler) old_shandler.holder_change()
	if(preserve_outdoors)
		set_outdoors(old_outdoors)
	if(move_batch)
		turf_move_stage("sunlight", stage_at)

/turf/proc/finalize_explosion_deferred_change(update_appearance = TRUE as num) as null
	levelupdate()
	post_change()
	if(SSlighting.is_initialized())
		recalculate_directional_opacity()
	if(update_appearance)
		finalize_explosion_deferred_appearance()

/turf/proc/finalize_explosion_deferred_appearance() as null
	// The subsystem already deduplicated the complete one-tile neighborhood, so
	// do not recursively update the same nine turfs for every changed floor.
	if(CONFIG_GET(number/starlight))
		if(istype(src, /turf/space))
			var/turf/space/S = src
			S.update_starlight()
		else
			client_glow_white()


/turf/proc/propogate_sunlight_changes(oldtype /*: path */, old_density as num, new_turf /*: /turf */, above = FALSE as num) as null
	//Sends signals in a cross pattern to all tiles that may have their sunlight var affected including this tile.
	for(var/i = - SUNLIGHT_RADIUS, i <= SUNLIGHT_RADIUS, i++)
		var/turf/simulated/T = locate(src.x + i, src.y, src.z)
		if(istype(T) && T.shandler)
			T.shandler.turf_update(old_density, new_turf, above)

	for(var/i = - SUNLIGHT_RADIUS, i <= SUNLIGHT_RADIUS, i++)
		if(i == 0) //Don't send the signal to ourselves twice.
			continue
		var/turf/simulated/T = locate(src.x, src.y + i, src.z)
		if(istype(T) && T.shandler)
			T.shandler.turf_update(old_density, new_turf, above)

	//Also need to send signals diagonally too now.
	var/radius = ONE_OVER_SQRT_2 * SUNLIGHT_RADIUS + 1
	for(var/dir in GLOB.cornerdirs)
		var/steps = 1
		var/turf/cur_turf = get_step(src,dir)

		while(steps < radius)
			if(cur_turf)
				if(istype(cur_turf, /turf/simulated))
					var/turf/simulated/T = cur_turf
					if(T.shandler)
						T.shandler.turf_update(old_density, new_turf, above)
			steps += 1
			cur_turf = get_step(cur_turf,dir)

/// A turf_change handler's follow-up: `owner`'s `handler` (a proc-ref slot) runs with the new turf once the turf has changed (ChangeTurf()).
/proc/turf_change_then(list/post_change_callbacks /*: list(/datum|/proc) */, datum/owner, handler as text) as null
	PROC_SLOT(handler)
	post_change_callbacks += new /datum/post_change_call(handle_of(owner), handler)

/// One turf_change_then() row: the owner's handle (handle_of()) and its proc (`handler`, a proc-ref slot field).
/datum/post_change_call
	var/owner_h //: num|text|null
	var/handler //: text|/proc|null

/datum/post_change_call/New(owner_h as num|text, handler /*: /proc|text */)
	PROC_SLOT(handler)
	src.owner_h = owner_h
	src.handler = handler
