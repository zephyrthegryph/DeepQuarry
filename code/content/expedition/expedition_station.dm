// One generated station across all of its decks: the single owner of its level reservation,
// its lifecycle state and its cancellation (doc/rewrite/proposals/generated_station_regions.md).
//
// A deck's own state stays on its /datum/expedition_site, and SSexpedition.sites stays the
// level lookup. This root answers what the decks cannot answer one at a time: which levels
// are reserved together, whether the group is published, and when all of them may be reused.
//
//   reserved -> building -> active -> closing -> detached -> reclaimed
//
// A build that fails or is cancelled goes from reserved or building straight to closing.
// Levels return to the pool only in reclaim_station(), after every deck's cleanup has ended.

/datum/expedition_station
	/// Round-unique id, for the trace: the station's handle (handle_of(), a number or text).
	var/serial //: num|text|null
	/// Decks it holds capacity for until it is reclaimed.
	var/count = 0 as num
	/// Decks first asked for: more than `count` when the pool was fragmented or nearly full.
	var/requested = 0 as num
	/// Levels acquired so far, in deck order (bottom deck first). Any levels: the vertical order is held by the deck links
	/// (link_station_decks()), never by the level numbers.
	var/list/levels //: list(num)
	/// Pooled levels reserved for it and not yet handed to a deck.
	var/list/pool //: list(num)
	/// It grows the world's level stack. No other station may grow the stack meanwhile.
	var/growing = FALSE as num
	/// Its decks are linked vertically (link_station_decks(): SSmapping.link_decks() deck by deck).
	var/linked = FALSE as num
	var/state = EXP_STATION_RESERVED as num
	/// Why it is closing.
	var/reason as text|null
	/// Set while unpublished: the build stops at its next step (cancel_station()).
	var/cancelled as text|null
	/// Why its levels cannot return to the pool yet.
	var/blocked as text|null
	/// REALTIMEOFDAY the current state began.
	var/state_since = 0 as num
	/// Deciseconds spent in each earlier state, by state name.
	var/list/state_ds //: list(text = num)
	/// The costliest wipe step of its teardown: share of a tick, and where.
	var/wipe_peak = 0 as num
	var/wipe_peak_where as text|null
	/// The region save asked for at its release (release_site(save_as =)), and the answer: "queued", then the runtime's
	/// ("saved: ...", "refused: ...", "failed: ..."), or "refused: <why>" when it could not be asked (save_station()).
	var/save_as as text|null
	var/save_result as text|null
	/// The region save it was restored from (restore_station()), and the runtime's answer.
	var/restored_from as text|null
	var/restore_result as text|null
	COOLDOWN_DECLARE(blocked_notice)

/datum/expedition_station/proc/state_name(value as num) as text
	switch(value)
		if(EXP_STATION_RESERVED)
			return "reserved"
		if(EXP_STATION_BUILDING)
			return "building"
		if(EXP_STATION_ACTIVE)
			return "active"
		if(EXP_STATION_CLOSING)
			return "closing"
		if(EXP_STATION_DETACHED)
			return "detached"
		if(EXP_STATION_RECLAIMED)
			return "reclaimed"
	return "unknown"

/// The one place the state changes. Each change is a trace line with the time the last state took.
/datum/expedition_station/proc/enter(new_state as num, why = null as text|null) as null
	var/now = REALTIMEOFDAY
	var/took = state_since ? max(0, now - state_since) : 0
	if(!state_ds)
		state_ds = list()
	state_ds[state_name(state)] = (state_ds[state_name(state)] || 0) + took
	log_world("Expedition: station #[serial] levels [json_encode(levels || list())] [state_name(state)] -> [state_name(new_state)] after [took / 10]s[why ? " ([why])" : ""].")
	state = new_state
	state_since = now
	if(why && new_state == EXP_STATION_CLOSING)
		reason = why
	// Worker tickets: refused for every level from closing on (nothing in flight publishes into a closing station, and nothing
	// new is accepted for it), accepted again once the levels are back in the pool for their next occupant.
	if(new_state == EXP_STATION_CLOSING || new_state == EXP_STATION_RECLAIMED)
		for(var/level in levels)
			SSexpedition?.set_level_workers(level, new_state == EXP_STATION_RECLAIMED)

/// A published or publishing station has left the provisional states.
/datum/expedition_station/proc/provisional() as num
	return state == EXP_STATION_RESERVED || state == EXP_STATION_BUILDING

// ---- The system's side -----------------------------------------------------------------------

/// The first run of `count` consecutive levels in `free`, in pool order, or null.
/proc/expedition_level_run(list/free /*: list(num) */, count as num) as /list /*returns: list(num)*/
	if(count < 1)
		return null
	for(var/start in free)
		var/whole = TRUE
		for(var/i in 1 to count - 1)
			if(!((start + i) in free))
				whole = FALSE
				break
		if(!whole)
			continue
		var/list/run = list()
		for(var/i in 0 to count - 1)
			run += start + i
		return run
	return null

/// The pooled levels a station of `count` decks takes from `free`, deck 1 first: the first run of consecutive levels when the pool holds one
/// (what a contiguous pool always gave, so such a pool builds the same station as before), else the first `count` levels in pool order.
/// The decks need not be neighbouring levels: their vertical order is the order returned, held by the deck links (link_station_decks()).
/// Null when the pool holds fewer than `count`.
/proc/expedition_station_levels(list/free /*: list(num) */, count as num) as /list /*returns: list(num)*/
	if(count < 1 || length(free) < count)
		return null
	var/list/run /*: list(num) */ = expedition_level_run(free, count)
	if(run)
		return run
	return free.Copy(1, count + 1)

/// TRUE when `levels` are consecutive level numbers, bottom first (only for the trace: nothing depends on it).
/proc/expedition_levels_contiguous(list/levels /*: list(num) */) as num
	for(var/i = 1, i < length(levels), i++)
		if(levels[i + 1] != levels[i] + 1)
			return FALSE
	return TRUE

/// Joins a station's decks bottom to top in deck order: levels[i + 1] is the deck above levels[i], whatever their level numbers
/// (SSmapping.link_decks(), which keeps the plain next-level link for a contiguous pair, as link_level_up() made it). The atmos
/// traits of the levels follow the links. `linked` is set first, so a refusal part way leaves links the retirement parts.
/// FALSE, logged, when a link is refused.
/datum/system/expedition/proc/link_station_decks(datum/expedition_station/station) as num
	var/list/levels = station.levels
	station.linked = TRUE
	for(var/i = 1, i < length(levels), i++)
		if(!SSmapping.link_decks(levels[i], levels[i + 1]))
			log_world("Expedition: station #[station.serial] could not join deck [i] (z[levels[i]]) to deck [i + 1] (z[levels[i + 1]]) above it: the deck link was refused.")
			return FALSE
	station_decks_changed(levels)
	log_world("Expedition: station #[station.serial] decks joined bottom to top [json_encode(levels)][expedition_levels_contiguous(levels) ? "" : " (not contiguous levels: joined by deck links)"].")
	place_station_on_route(station)
	return TRUE

/// With the exterior route live, puts a station's decks in the station's exterior space (continuous_space.md step 6, decided 2026-12-21): the
/// next free place in the row east of the station (exterior_route.site_offset()), deck d on route deck d; a deck above the route's top deck
/// stays a level of its own (its edges stay the mission's). Each refusal is logged by the route and leaves the deck as it was.
/datum/system/expedition/proc/place_station_on_route(datum/expedition_station/station) as null
	var/list/levels = station.levels
	var/list/at /*: list(num) */ = SSmapping.exterior_site_offset()
	if(!at)
		return // no live route
	var/placed = 0
	for(var/i in 1 to min(length(levels), SSmapping.exterior_deck_count()))
		if(SSmapping.place_exterior_level(levels[i], i, at[1], at[2], "expedition station #[station.serial] deck [i]"))
			placed++
	log_world("Expedition: station #[station.serial] placed [placed] of [length(levels)] deck(s) in the exterior space at offset [at[1]],[at[2]].")

/// Parts the links between `levels` (either link form: SSmapping.part_deck_link()) and refreshes their atmos traits. Logged with `why`.
/datum/system/expedition/proc/unlink_station_decks(list/levels /*: list(num) */, why as text) as null
	for(var/level in levels)
		SSmapping.unplace_exterior_level(level, why) // out of the exterior space first (place_station_on_route())
	for(var/i = 1, i < length(levels), i++)
		SSmapping.part_deck_link(levels[i])
	station_decks_changed(levels)
	log_world("Expedition: decks [json_encode(levels)] parted: [why].")

/// The atmos up/down traits of `levels` (and their neighbours) re-read from the deck links, which the vertical gas links follow.
/datum/system/expedition/proc/station_decks_changed(list/levels /*: list(num) */) as null
	for(var/level in levels)
		if(isnum(level) && level >= 1 && level <= world.maxz)
			SSair?.update_dynamic_multiz_atmos_level(level)

/// The station that reserved or built on level `z`, or null.
/datum/system/expedition/proc/station_of_level(z as num) as /datum/expedition_station
	for(var/datum/expedition_station/station as anything in stations)
		if((z in station.levels) || (z in station.pool))
			return station
	return null

/// Levels spoken for: every station's reservation until it is reclaimed, and any site registered without one.
/datum/system/expedition/proc/levels_in_use() as num
	var/used = 0
	for(var/datum/expedition_station/station as anything in stations)
		used += station.count
	for(var/key in sites)
		var/datum/expedition_site/site = sites[key]
		if(!site || !station_of_level(site.z_level))
			used++
	return used

/// A station is growing the level stack: two growing stacks would interleave their decks.
/datum/system/expedition/proc/stack_extending() as num
	for(var/datum/expedition_station/station as anything in stations)
		if(station.growing)
			return TRUE
	return FALSE

/// Reserves capacity and levels for a station of up to `wanted` decks, as one reservation.
/// Pooled levels are taken when the pool holds enough (a contiguous run first, else any:
/// expedition_station_levels()); otherwise the station grows the stack. Fewer decks than
/// asked is the stated policy when the pool is short and the stack cannot grow, or the cap
/// is near (`fewer = FALSE` refuses instead). Null, logged, when nothing can be reserved.
/datum/system/expedition/proc/reserve_station(wanted as num, fewer = TRUE as num) as /datum/expedition_station
	var/in_use = levels_in_use()
	var/count = min(wanted, EXP_MAX_SITE_ZLEVELS - in_use)
	if(count < 1 || (!fewer && count < wanted))
		log_world("Expedition: station of [wanted] deck(s) refused: [in_use] of [EXP_MAX_SITE_ZLEVELS] site levels in use[count >= 1 ? " and it may not be reduced" : ""].")
		return null
	var/headroom = EXP_MAX_SITE_ZLEVELS - in_use - length(free_z)
	var/extending = stack_extending()
	var/list/run
	while(count > 0)
		run = expedition_station_levels(free_z, count)
		if(run || (!extending && count <= headroom))
			break
		if(!fewer)
			log_world("Expedition: station of [wanted] deck(s) refused: the pool holds [length(free_z)] level(s)[extending ? " and another station is growing the stack" : ", the stack may grow by [headroom]"], and it may not be reduced.")
			return null
		count--
	if(count < 1)
		log_world("Expedition: station of [wanted] deck(s) refused: the pool holds [length(free_z)] level(s)[extending ? " and another station is growing the stack" : " and the stack may not grow"].")
		return null
	var/datum/expedition_station/station = new
	station.serial = handle_of(station)
	station.count = count
	station.requested = wanted
	station.levels = list()
	station.state_since = REALTIMEOFDAY
	if(run)
		free_z -= run
		station.pool = run
	else
		station.growing = TRUE
	rel_add(src, nameof(stations), station)
	log_world("Expedition: station #[station.serial] reserved [count] deck(s)[count < wanted ? " of [wanted] asked (reduced: pool short or at capacity)" : ""], [run ? "reusing pooled levels [json_encode(run)][expedition_levels_contiguous(run) ? " (a contiguous run)" : " (not contiguous: the decks join through deck links)"]" : "growing the level stack"].")
	return station

/// The next level of a station's reservation, without yielding: a pooled level, or a new one.
/// 0 when none could be had.
/datum/system/expedition/proc/station_level_now(datum/expedition_station/station) as num
	if(length(station.pool))
		var/z = station.pool[1]
		station.pool.Cut(1, 2)
		if(!istype(locate(1, 1, z), /turf/space) && !wipe_z(z))
			return 0
		return z
	return acquire_z(reserved = TRUE) || 0

/// Stops an unpublished station at its next build step and retires what it has built.
/// FALSE when it is already published or closing (release_site() retires a published one).
/datum/system/expedition/proc/cancel_station(datum/expedition_station/station, why = "cancelled" as text) as num
	if(!station?.provisional())
		return FALSE
	station.cancelled = why
	log_world("Expedition: station #[station.serial] cancelled while [station.state_name(station.state)] ([why]).")
	return TRUE

/// Returns a station's levels to the pool once nothing of it can touch them: every deck's wipe
/// has ended and no protected mob is aboard. FALSE while it has to wait (poll_sites() retries).
/datum/system/expedition/proc/reclaim_station(datum/expedition_station/station) as num
	if(length(protected_mobs_on(station.levels)) && length(evacuate_levels(station.levels)))
		station.blocked = "a protected mob is aboard and has nowhere safe to go"
		if(COOLDOWN_FINISHED(station, blocked_notice))
			COOLDOWN_START(station, blocked_notice, 1 MINUTES)
			log_world("Expedition: station #[station.serial] levels [json_encode(station.levels)] stay out of the pool: [station.blocked].")
		demand()
		return FALSE
	station.blocked = null
	for(var/level in station.levels)
		teardown_z -= "[level]"
		free_z |= level
	if(length(station.pool))
		free_z |= station.pool
		station.pool = null
	if(station.wipe_peak)
		log_world("Expedition: station #[station.serial] costliest wipe step [round(station.wipe_peak, 0.1)]% of a tick at [station.wipe_peak_where].")
	station.enter(EXP_STATION_RECLAIMED)
	log_world("Expedition: station #[station.serial] timing [json_encode(station.state_ds)] (deciseconds per state).")
	own_take_member(src, nameof(stations), station)
	spent(station)
	return TRUE

/// A station still waits on a protected occupant before its levels can be pooled.
/datum/system/expedition/proc/stations_blocked() as num
	for(var/datum/expedition_station/station as anything in stations)
		if(station.blocked)
			return TRUE
	return FALSE

// ---- Occupants ---------------------------------------------------------------------------------

/// Every protected mob on `levels`, wherever it is held: in a locker, a vehicle, a carried item
/// or another mob. A held mob has no z of its own, so its turf's is used.
/datum/system/expedition/proc/protected_mobs_on(list/levels /*: list(num) */) as /list /*returns: list(/mob)*/
	var/list/found = list()
	if(!length(levels))
		return found
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(QDELETED(M) || !mob_is_protected(M))
			continue
		if(get_z(M) in levels)
			found += M
	return found

/// A safe turf off `levels`: `preferred` when it qualifies, else a late-join point.
/datum/system/expedition/proc/evacuation_destination(list/levels /*: list(num) */, turf/preferred = null) as /turf
	if(preferred && !(preferred.z in levels) && !site_on_level(preferred.z) && !teardown_z["[preferred.z]"] && !preferred.density)
		return preferred
	var/list/candidates /*: list(/turf) */ = list()
	for(var/obj/effect/landmark/L in REGISTRY_MEMBERS(REGISTRY_LATEJOIN))
		var/turf/T = get_turf(L)
		if(T && !(T.z in levels) && !site_on_level(T.z) && !teardown_z["[T.z]"] && !T.density)
			candidates += T
	return length(candidates) ? pick(candidates) : null

/// What to move to move `M`: the item carrying it (a brain's housing, a held creature), else the mob itself.
/datum/system/expedition/proc/evacuation_root(mob/M) as /atom/movable
	var/atom/movable/root = M
	while(isitem(root.loc))
		root = root.loc
	return root

/// Moves every protected mob off `levels`. Returns those it could not place: the caller must
/// not wipe or reuse the levels while that list has entries.
/datum/system/expedition/proc/evacuate_levels(list/levels /*: list(num) */, turf/preferred = null) as /list /*returns: list(/mob)*/
	var/list/stranded = list()
	var/list/aboard = protected_mobs_on(levels)
	if(!length(aboard))
		return stranded
	var/turf/destination = evacuation_destination(levels, preferred)
	var/relocated = 0
	for(var/mob/M as anything in aboard)
		if(destination)
			var/atom/movable/root = evacuation_root(M)
			root.forceMove(destination)
			// A housing that did not move (anchored in a machine, refused the move): the mob goes alone.
			if(get_z(M) in levels)
				log_world("Expedition: evacuating [M] ([M.ckey]): its housing [root] ([root.type]) stayed at [root.loc] ([root.loc?.type]) on z[get_z(root)]; the mob leaves it.")
				M.forceMove(destination)
		var/now_z = get_z(M)
		if(!destination || !now_z || (now_z in levels))
			stranded += M
			continue
		relocated++
		to_chat(M, span_danger("The expedition site is being abandoned; you have been pulled back to safety."), type = MESSAGE_TYPE_INFO)
	if(relocated)
		log_world("Expedition: evacuated levels [json_encode(levels)]: [relocated] protected mob(s) relocated.")
	for(var/mob/M as anything in stranded)
		log_world("Expedition: no evacuation destination for [M] ([M.ckey]) on z[get_z(M)]; the levels stay as they are.")
	return stranded
