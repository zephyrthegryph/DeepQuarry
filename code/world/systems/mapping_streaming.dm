// Streaming exterior pages (doc/rewrite/proposals/continuous_space.md step 5): a page of the exterior route (mapping_exterior.dm) is resident only
// while something needs it, within a budget, and leaves residency saved: what it held comes back exactly when it is needed again, and a page that
// was never touched is made again from its seed.
//
// Admission. A page becomes resident when a step, a throw, a shot or a kept move needs one of its cells (request_page()), or ahead of a player:
// the interest set (wanted_pages()) admits every page within nearby_margin cells of a player and keeps every page within keep_margin (the wider
// radius is the hysteresis: a player pacing across the admission line admits a page once and never evicts it). A page with a save is restored
// from it; one without is made from its seed (generated_cells(): vacuum on the base route, so a fresh page is resident at once). Past
// resident_budget pages, or when the backing allocator refuses a slot, the least recently needed page that nothing pins is evicted first; a
// request still refused is noted (refused) and asked again as soon as a page frees (retry_refused()), not only at the next sweep.
// Coordinates: page coordinates are wide integers (mapping_wide.dm), exact at any distance (to past +-2^61): keys and seeds are built from
// their exact decimal text, and a page far out is numbered in a far frame (mapping_exterior.dm: frame_of_page()), so its cells stay small exact
// numbers. Only a page past the wide range, or a coordinate that is not a whole number, is refused (logged, counted).
//
// Pins and eviction. What pins a page (EXTERIOR_REASON_*: a player, a disconnected body, a protected mob anywhere inside what stands on it, motion
// (a throw, a fired shot, a drift step), a kept move into it, an explicit lease, a player within keep_margin, a callback due within
// callback_horizon (not a mob's that is idle: an AI mob with nobody near is saved with its page and its timers pause with it), a mob that is
// doing something (EXTERIOR_REASON_ACTIVE: busy, mid-action, its AI fighting a player)) keeps it; what it holds (occupants, machinery,
// construction, property) does not: it is saved. A page with no pin for idle_grace is evicted by the residency sweep. Nothing protected is ever
// set aside: a page holding one is refused, and anything protected that reaches a page being saved is put on its deck's nearest cell instead.
// Pages joined across a seam (a room or a hull straddling it: a cell that is not vacuum beside a live cell that is not vacuum) leave and come
// back together, one unit (joined_group()): the group is evicted only when nothing pins any of them, and restored only all at once (they become
// resident in one step, so the room never sees vacuum on either side). A group joined to the deck itself is never evicted (the deck stays).
//
// The save (/datum/exterior_page_save, kept by the route under the page's key). The page leaves the frames and the seam connection at once
// (EXTERIOR_PAGE_SAVING: a step into it waits, a throw or a shot holds, as at any page that is not resident) and its air is read in that same
// step (a group's together), then a job walks its cells (slice_cells a slice, one slice per kernel pass): every movable is set aside (out of the
// world, held by the save, its own-clock timers and behaviours paused with STAT_SUSPENDED, its world-clock timers held by world_timers_hold()),
// every cell whose turf or area differs from the seed's baseline is recorded (turf type, the area instance, its air as read, the fields of
// saved_turf_fields plus a floor's flooring and a wall's materials) and made bare vacuum, and the slot is released through the allocator (its
// incarnation moves on). Once the whole group is saved, the physical links (buckles, pulls, grabs, orbits) between what was set aside and
// anything that was not are cut (logged); links inside the group come back with it. A page that held nothing and differs from its baseline
// nowhere leaves no save (it regenerates). A request for a page while it is being saved waits and gets the saved content back (wanted_back).
// The restore runs the other way on whatever slot the page is leased into next: the seed's cells, the recorded cells, the movables onto their
// cells (still paused), then, with the rest of its group, the air, the suspension and the world-clock holds released, and the page resident.
// One save or restore runs as a job at a time (work_queue; a restore goes before the saves waiting); with the route's sync_loads (boot and
// tests) at once. A fault in a slice is caught: a save rolls the page back in place (resident again, nothing lost), a restore scrubs the slot
// and releases it with the save untouched, retried after EXTERIOR_RETRY_DELAY (EXTERIOR_RESTORE_RETRIES times; then the next request).
//
// Each slice runs inside the turf edit batch (GLOB.turf_move_open, turf_changing.dm): the neighbourhood work of every ChangeTurf() (starlight
// of the space around a changed cell, edge masks) runs once per turf at the slice's end instead of once per changed neighbour.
//
// In round only: a save lives as long as the route. Nothing is written to disk (there is no save form for arbitrary objects; a parked thing
// keeps its identity, which a file cannot). Every admission, eviction, save, restore, regeneration, refusal, retry and fault is logged
// (log_mapping) with the page key, counts, bytes and ms, and counted (GLOB.exterior_pages_*, read by the spatial census).

// Counters, always on.
/// Pages that became resident (leased vacuum, regenerated or restored), and pages that left residency.
GLOBAL_VAR_INIT(exterior_pages_admitted, 0) //: num
GLOBAL_VAR_INIT(exterior_pages_evicted, 0) //: num
/// Evictions that left a save (the page was touched), restores from a save, and pages made from their seed alone.
GLOBAL_VAR_INIT(exterior_pages_saved, 0) //: num
GLOBAL_VAR_INIT(exterior_pages_restored, 0) //: num
GLOBAL_VAR_INIT(exterior_pages_regenerated, 0) //: num
/// Evictions refused (a pin), and page requests refused while the resident budget waited on a save.
GLOBAL_VAR_INIT(exterior_evict_refusals, 0) //: num
GLOBAL_VAR_INIT(exterior_budget_refusals, 0) //: num
/// Refused requests asked again when a page freed, pages refused past the coordinate limit, groups of joined pages evicted together, physical
/// links cut at a save's edge, and faults caught in a save or restore slice.
GLOBAL_VAR_INIT(exterior_budget_retries, 0) //: num
GLOBAL_VAR_INIT(exterior_coord_refusals, 0) //: num
GLOBAL_VAR_INIT(exterior_group_evictions, 0) //: num
GLOBAL_VAR_INIT(exterior_links_cut, 0) //: num
GLOBAL_VAR_INIT(exterior_work_faults, 0) //: num
/// Movables set aside by saves, cells recorded, bytes of the recorded cells (their JSON), and the ms the saves and restores took.
GLOBAL_VAR_INIT(exterior_parked, 0) //: num
GLOBAL_VAR_INIT(exterior_saved_cells, 0) //: num
GLOBAL_VAR_INIT(exterior_saved_bytes, 0) //: num
GLOBAL_VAR_INIT(exterior_save_ms, 0) //: num
GLOBAL_VAR_INIT(exterior_restore_ms, 0) //: num
/// The longest single slice of a save or restore (ms): what one tick paid at most.
GLOBAL_VAR_INIT(exterior_slice_max_ms, 0) //: num
/// World-clock timers that came due on set-aside movables and were delivered when they came back.
GLOBAL_VAR_INIT(exterior_world_timers_delivered, 0) //: num
/// Joins across a seam made while a page was being saved, found as its save ended (check_mid_save_joins()): the page was asked for again.
GLOBAL_VAR_INIT(exterior_mid_save_joins, 0) //: num
/// Page requests that waited for a backing level being built, residency sweeps run (and periodic ones that found the last still running), the
/// longest sweep slice and the longest streaming step of any kind (note_slice(): save, restore, sweep, request), in ms.
GLOBAL_VAR_INIT(exterior_build_waits, 0) //: num
GLOBAL_VAR_INIT(exterior_sweeps, 0) //: num
GLOBAL_VAR_INIT(exterior_sweeps_overlapped, 0) //: num
GLOBAL_VAR_INIT(exterior_sweep_slice_max_ms, 0) //: num
GLOBAL_VAR_INIT(exterior_step_max_ms, 0) //: num
/// Streaming slices that did one unit of work (one page's seam pairs, one cell's glow or starlight) and still took EXTERIOR_STALL_STEP_MS or
/// more: the machine held the tick, not the work (no slice does less). Counted and logged apart from exterior_step_max_ms; their longest.
GLOBAL_VAR_INIT(exterior_one_unit_stalls, 0) //: num
GLOBAL_VAR_INIT(exterior_one_unit_stall_max_ms, 0) //: num
/// Breadcrumbs of the streaming path written so far (trace_begin()): each is a line written before a step that calls into verdigris or walks a
/// page at once, so a world that freezes inside one names that step as its last line.
GLOBAL_VAR_INIT(exterior_trace_steps, 0) //: num
/// Changes of the resident pages (pages_changed()) that took EXTERIOR_SLOW_STEP_MS or more (each logged with its parts).
GLOBAL_VAR_INIT(exterior_slow_page_changes, 0) //: num
/// Set-aside creatures whose AI home was on a page that was not resident when they came back (their home became their own cell).
GLOBAL_VAR_INIT(exterior_homes_fallen_back, 0) //: num

/// What a page left behind when it left residency: its changed cells and the movables set aside from it, until it is restored.
/datum/exterior_page_save
	var/key = "" as text
	/// The page's coordinates (wide integers, mapping_wide.dm).
	var/px //: num|list(num)|null
	var/py //: num|list(num)|null
	var/deck = 1 as num
	/// The seed and generator version the cells were compared against (a restore onto another baseline is logged).
	var/seed = 0 as num
	var/generator = 0 as num
	/// The changed cells, EXTERIOR_SAVE_STRIDE entries each: cell index, turf type, area handle (0: the vacuum area), area type (the fallback
	/// when that area is gone; null for none), air (flat gas key, moles; null for none), temperature, fields (flat name, value; null for none).
	var/list/cells //: list(num|text|path|list(num|text|path)|null)
	var/changed = 0 as num
	/// The movables set aside (out of the world), and the cell each goes back to (its handle = cell index).
	var/list/parked //: list(/atom/movable)
	var/alist/parked_cells //: alist(num|text = num)
	/// The AI home of each set-aside creature whose brain has one on the route (its handle -> the home's cell on this page, or list(dx, dy,
	/// deck) from the creature's own cell): a home on a slot turf would point at another page once the slot is leased again, so it is kept as
	/// a place and put back on the brain when the creature is (restore_home()). A respawned creature's record carries it too.
	var/alist/parked_homes //: alist(num|text = num|list(num))
	/// The keys of the pages saved with it as one joined group (itself included), restored only together; null when it left alone.
	var/list/group //: list(text)
	/// The air of the page's open cells, read when it began to leave (cell = list(flat gas, temperature)), used while its cells are recorded
	/// and dropped when the save is done: a sliced save never records air that leaked into a cell made vacuum before it.
	var/alist/air //: alist(num = list(list(num|text|path)|num|null))
	/// Its cells are all saved (its slot released).
	var/complete = FALSE as num
	/// Restores of it that faulted (each rolled back; retried up to EXTERIOR_RESTORE_RETRIES).
	var/faults = 0 as num
	/// Own-clock timers paused with them (STAT_SUSPENDED on each set-aside movable and what it holds), the recorded cells' JSON size, and when
	/// it was saved.
	var/timers = 0 as num
	var/bytes = 0 as num
	var/saved_at = 0 as num
	/// The own-clock timers of its recorded cells' turfs (a turf is not set aside: its timers are carried and re-armed on the restored turf), cell
	/// -> rows of carried_timers().
	var/alist/turf_timers //: alist(num = list(list(num|text|path|list(json|path)|null)))
	/// Disk persistence (mapping_exterior_disk.dm). Each set-aside thing that serialises (state_serialize()): its handle -> list(cell, blob,
	/// timers), the file's movables; `kept`: the things that do not (each a log line), which stay in memory only; `on_disk`: the file holds all
	/// of the save (it may be dropped from memory); `load_rows`: the movables of a save read from its file, materialised in slices by its restore.
	var/alist/disk_movables //: alist(num|text = list(num|list(text = json)|list(json)))
	var/list/kept //: list(text)
	var/on_disk = FALSE as num
	var/list/load_rows //: list(list(json))

CAPABILITIES(/datum/exterior_page_save)
	ref_many(nameof(parked), /atom/movable)

/datum/exterior_page
	/// When something last needed the page (a pin, a crossing into it, its lease or restore): the least recently needed is evicted first.
	var/needed_at = 0 as num
	/// The page's seed-made baseline: alist(cell index = turf type) of the cells that are not vacuum; null for none.
	var/alist/generated //: alist(num = path)
	/// A save or restore in progress: its phase (EXTERIOR_WORK_*; 0 none), the next index, why, and its cost so far (ms, slices, the longest).
	var/work_phase = 0 as num
	var/work_index = 0 as num
	var/work_why = "" as text
	var/work_ms = 0 as num
	var/work_slices = 0 as num
	var/work_slice_max = 0 as num
	/// Holders a restore released from STAT_SUSPENDED, and world-clock calls it delivered (logged).
	var/work_resumed = 0 as num
	var/work_delivered = 0 as num
	/// Why the page was asked for while it was being saved ("" for not): it is restored from that save as soon as the save ends.
	var/wanted_back = "" as text

/datum/exterior_route
	/// Pages resident at once (all states). Past it the least recently needed unpinned page is evicted before another is admitted.
	var/resident_budget = 24 as num
	/// A player this close (cells) to a page keeps it resident (hysteresis: nearby_margin admits, keep_margin keeps).
	var/keep_margin = 16 as num
	/// A callback due within this pins its page: it runs on the page first. A later one, and a periodic every(), is paused with its holder.
	var/callback_horizon = 30 SECONDS as num
	/// The route's seed: with the space, deck and page coordinates it makes each page's baseline (page_seed(), generated_cells()).
	var/seed = 0 as num
	/// Cells one slice of a save or restore handles at most (a slice also ends at EXTERIOR_SLICE_MS).
	var/slice_cells = EXTERIOR_SLICE_CELLS as num
	/// The saves of pages that left residency, and page key -> its save's handle.
	var/list/saves //: list(/datum/exterior_page_save)
	var/alist/save_handles //: alist(text = num)
	/// The page whose save or restore runs as a job now (its handle), and the pages waiting for theirs (handles, restores first).
	var/working //: num|text|null
	var/list/work_queue //: list(num|text)
	/// Pages refused (budget, allocator) since the last retry: key -> list(page x, page y, deck, why). Asked again when a page frees.
	var/alist/refused //: alist(text = list(num|text))
	/// The last EXTERIOR_SLICE_SAMPLES streaming steps, three numbers each: the route's clock, ms, the kind (note_slice()).
	var/list/slice_samples //: list(num)
	/// The turf fields a save records (read and written by name where the turf has them) when they differ from the type's initial value.
	var/static/list/saved_turf_fields = list("dir", "broken", "burnt", "plating_exposed", "scorch_state", "flooring_override", "plating_damage_state", "dirt") //: list(text)
	/// The reasons that pin a page resident (the rest are content, saved on eviction).
	var/static/list/pin_reasons = list(EXTERIOR_REASON_PLAYER, EXTERIOR_REASON_BODY, EXTERIOR_REASON_MOTION, EXTERIOR_REASON_PENDING, EXTERIOR_REASON_LEASE, EXTERIOR_REASON_NEARBY, EXTERIOR_REASON_CALLBACK, EXTERIOR_REASON_ACTIVE, EXTERIOR_REASON_SHIP, EXTERIOR_REASON_OBJECTIVE) //: list(text)
	/// The physical links a save keeps inside it and cuts at its edge (both ends of each pair).
	var/static/list/physical_links = list(LK_BUCKLED_TO, LK_BUCKLED_MOBS, LK_PULLING, LK_PULLED_BY, LK_GRABBING, LK_GRABBED_BY, LK_ORBITING, LK_ORBITERS) //: list(text)

CAPABILITIES_PART(/datum/exterior_route, exterior_streaming)
	owns_many(nameof(saves), /datum/exterior_page_save)

// ---- Seeds and cells ----

/// The seed of page px, py of deck `deck`: a whole number below 2^24 (exact), from the route's space, seed and generator version and every digit
/// of the page's coordinates (wide_text(): two pages differ in seed text whenever they differ at all).
/datum/exterior_route/proc/page_seed(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck as num) as num
	return text2num(copytext(md5("[space_id]|[seed]|[EXTERIOR_GENERATOR_VERSION]|[deck]|[wide_text(page_x)]|[wide_text(page_y)]"), 1, 7), 16)

/// The page's seed-made baseline: alist(cell index = turf type) of its cells that are not vacuum, or null. A pure function of its arguments (no
/// world state, no rand()): the same page is made the same every time. The base route makes vacuum; a route with terrain overrides it.
/datum/exterior_route/proc/generated_cells(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck as num, page_seed as num) as /alist /*returns: alist(num = path)*/
	return null

/// The cell index (1 first, row by row from the bottom left) of turf T in page P's slot, or 0 for its ring.
/datum/exterior_route/proc/cell_index(datum/exterior_page/P, turf/T) as num
	var/dx = T.x - P.lease.x - 1
	var/dy = T.y - P.lease.y - 1
	if(T.z != P.lease.z || dx < 0 || dy < 0 || dx >= page_size || dy >= page_size)
		return 0
	return dy * page_size + dx + 1

/// The turf of cell `cell` of page P's slot.
/datum/exterior_route/proc/cell_turf(datum/exterior_page/P, cell as num) as /turf
	return locate(P.lease.x + 1 + (cell - 1) % page_size, P.lease.y + 1 + round((cell - 1) / page_size), P.lease.z)

/// The save of page `key`, or null.
/datum/exterior_route/proc/save_of(key as text) as /datum/exterior_page_save
	var/h = save_handles?[key]
	if(!h)
		return null
	var/datum/exterior_page_save/S = handle_get(h)
	return istype(S) ? S : null

/// The page of key `key` (any state), or null.
/datum/exterior_route/proc/page_by_key(key as text) as /datum/exterior_page
	var/h = page_handles?[key]
	if(!h)
		return null
	var/datum/exterior_page/P = handle_get(h)
	return istype(P) ? P : null

/// TRUE when a reason set (a page's reasons) holds a reason that pins the page resident.
/datum/exterior_route/proc/reasons_pin(alist/reasons) as num
	for(var/reason in reasons)
		if(reason in pin_reasons)
			return TRUE
	return FALSE

/// Why page px, py may not exist (a coordinate that is no whole number DM holds exactly, or past the wide range, mapping_wide.dm), or null.
/datum/exterior_route/proc/coord_refusal(page_x /*: num|list(num)|null */, page_y /*: num|list(num)|null */) as text|null
	if(isnull(wide_norm(page_x)) || isnull(wide_norm(page_y)))
		return "its page coordinates are not whole numbers within the wide range (+-4 * 10^18 pages)"
	return null

/// What makes mob M (no client, not protected) keep its page: busy, mid-action, its AI fighting a player; null when it is idle (saved with its
/// page, its AI timers paused).
/datum/exterior_route/proc/mob_activity(mob/M) as text|null
	if(work_busy(M))
		return "[global.log_info_line(M)] is busy"
	if(!isliving(M))
		return null
	var/mob/living/L = M
	var/datum/ai_brain/B = L.ai_brain
	if(!B)
		return null
	if(B.is_busy())
		return "[global.log_info_line(M)] is mid-action"
	for(var/mob/target in list(B.primary_target(), B.active_target()))
		if(target.client || mob_is_protected(target) || (target in REGISTRY_MEMBERS(REGISTRY_PLAYERS)))
			return "[global.log_info_line(M)] is fighting the player [global.log_info_line(target)]"
	return null

// ---- Interest ----

/// The pages players want (the interest set): every page whose box is within keep_margin cells of a player on the route, on the player's deck,
/// alist(page key = list(x, y, deck, admit)) (x, y wide); `admit` when it is within nearby_margin (leased ahead), else only kept. Pages are
/// walked in the player's own frame (its cells small numbers) and keyed by their wide coordinates.
/datum/exterior_route/proc/wanted_pages() as /list /*returns: alist(text = list(num|list(num)))*/
	. = alist()
	var/alist/wanted = .
	for(var/mob/M as anything in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(isobserver(M))
			continue // a ghost's view leases nothing
		var/turf/T = get_turf(M)
		if(!T || !places(T))
			continue
		var/list/c /*: list(num) */ = canonical_of(T)
		for(var/page_x in page_coord(c[1] - keep_margin) to page_coord(c[1] + keep_margin))
			for(var/page_y in page_coord(c[2] - keep_margin) to page_coord(c[2] + keep_margin))
				var/d = page_distance(page_x, page_y, c[1], c[2])
				if(d > keep_margin)
					continue
				var/x0 = origin + page_x * page_size
				var/y0 = origin + page_y * page_size
				if(page_wholly_owned(x0, y0, c[3], c[4]))
					continue // wholly a fixed level's own cells (the deck's, a placed level's): no page there
				var/wide_x = frame_page(c[4], page_x, 1)
				var/wide_y = frame_page(c[4], page_y, 2)
				if(isnull(wide_x) || isnull(wide_y))
					continue // past the wide range: nothing there
				var/key = exterior_page_key(wide_x, wide_y, c[3])
				var/list/row /*: list(num|list(num)) */ = wanted[key]
				if(!row)
					wanted[key] = list(wide_x, wide_y, c[3], d <= nearby_margin)
				else if(d <= nearby_margin)
					row[4] = TRUE

/// How many cells canonical cx, cy is from the box of page px, py (0 inside it).
/datum/exterior_route/proc/page_distance(page_x as num, page_y as num, cx as num, cy as num) as num
	var/x0 = origin + page_x * page_size
	var/y0 = origin + page_y * page_size
	return max(max(x0 - cx, 0, cx - (x0 + page_size - 1)), max(y0 - cy, 0, cy - (y0 + page_size - 1)))

/// The player keeping page P resident (within keep_margin), as a log line, or null.
/datum/exterior_route/proc/page_interest(datum/exterior_page/P) as text|null
	for(var/mob/M as anything in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(isobserver(M))
			continue
		var/turf/T = get_turf(M)
		if(!T || !places(T))
			continue
		var/list/c /*: list(num) */ = canonical_of(T)
		if(c[3] != P.deck)
			continue
		var/list/corner /*: list(num) */ = page_corner(P)
		var/list/d /*: list(num) */ = cell_delta(c, list(corner[1], corner[2], P.deck, P.frame)) // the page's first cell from the player
		if(max(max(d[1], 0, -(d[1] + page_size - 1)), max(d[2], 0, -(d[2] + page_size - 1))) <= keep_margin)
			return "[global.log_info_line(M)] within [keep_margin] cells"
	return null

// ---- Admission ----

/// Page P was just leased (not the platform's): restored from its save, made from its seed, or (vacuum, no save) resident at once. A save that
/// left with a joined group asks for the group's other pages too: they become resident together.
/datum/exterior_route/proc/admit_page(datum/exterior_page/P, why as text) as null
	STAMP(P, needed_at, FALSE)
	var/page_seed = page_seed(P.px, P.py, P.deck)
	P.generated = generated_cells(P.px, P.py, P.deck, page_seed)
	var/datum/exterior_page_save/S = save_of(P.key)
	if(!S && disk_root && disk_has(P.key))
		S = disk_load(P) // read from its file (mapping_exterior_disk.dm); null when the file failed (logged, counted): made from its seed
	if(S && (S.seed != page_seed || S.generator != EXTERIOR_GENERATOR_VERSION))
		log_mapping("exterior: page [P.key]'s save was made against seed [S.seed] generator [S.generator], the page is now seed [page_seed] generator [EXTERIOR_GENERATOR_VERSION]: its recorded cells are applied over the new baseline")
	if(!S && !length(P.generated))
		P.state = EXTERIOR_PAGE_RESIDENT
		GLOB.exterior_pages_admitted++
		GLOB.exterior_pages_regenerated++
		pages_changed(P)
		return
	P.state = EXTERIOR_PAGE_RESTORING
	P.work_phase = length(S?.load_rows) ? EXTERIOR_WORK_LOAD : EXTERIOR_WORK_SEED
	P.work_index = 1
	P.work_why = why
	P.work_ms = 0
	P.work_slices = 0
	P.work_slice_max = 0
	P.work_resumed = 0
	P.work_delivered = 0
	log_mapping("exterior: page [P.key] [S ? "restores its save ([S.changed] cell(s), [length(S.parked)] movable(s), [S.timers] timer(s)[length(S.group) > 1 ? ", joined to [english_list(S.group - P.key)]" : ""])" : "is made from seed [page_seed] ([length(P.generated)] cell(s))"] for [why] at z[P.lease.z] slot [P.lease.slot] incarnation [P.lease.incarnation][sync_loads ? "" : " as a job"]")
	for(var/member in S?.group)
		if(member == P.key || page_handles?[member])
			continue
		var/datum/exterior_page_save/M = save_of(member)
		if(M)
			request_page(M.px, M.py, "joined to page [P.key] across a seam", M.deck)
		else if(disk_root && disk_has(member))
			var/list/at /*: list(num|list(num)|null) */ = exterior_page_key_coords(member)
			if(at)
				request_page(at[1], at[2], "joined to page [P.key] across a seam (its file)", at[3])
		// else it left nothing to save (its side of the join was the seed's): it is made from its seed when asked for
	run_work(P, sync_loads)

/// Makes room for one more page: evicts the least recently needed page nothing pins. TRUE when a page left (a save that runs as a job leaves
/// later: FALSE, and the caller's move waits).
/datum/exterior_route/proc/make_room(why as text) as num
	var/before = length(pages)
	var/datum/exterior_page/victim = evict_lru(why)
	return !!victim && length(pages) < before

/// Evicts the least recently needed resident page that nothing pins (ties: lease order). Returns the page it began to evict, or null.
/datum/exterior_route/proc/evict_lru(why as text) as /datum/exterior_page
	var/list/order /*: list(/datum/exterior_page) */ = list()
	for(var/datum/exterior_page/P as anything in pages)
		if(P.state != EXTERIOR_PAGE_RESIDENT || length(P.leases) || reasons_pin(P.reasons))
			continue
		var/at = length(order) + 1
		for(var/i in 1 to length(order))
			var/datum/exterior_page/O = order[i]
			if(P.needed_at < O.needed_at)
				at = i
				break
		order.Insert(at, P)
	for(var/datum/exterior_page/P as anything in order)
		if(P.state == EXTERIOR_PAGE_RESIDENT && evict_page(P, "least recently needed (at [P.needed_at]), for [why]"))
			return P
	log_mapping("exterior: no page could be evicted for [why]: [length(pages)] page(s), every one pinned or busy")
	return null

/// Evicts every resident page that has had no pin for idle_grace. Returns how many began to leave.
/datum/exterior_route/proc/evict_idle() as num
	. = 0
	for(var/datum/exterior_page/P as anything in pages?.Copy())
		if(evict_if_idle(P))
			.++

/// Evicts page P when it is resident and has had no pin for idle_grace (the residency sweep, one page a unit). TRUE when it began to leave.
/datum/exterior_route/proc/evict_if_idle(datum/exterior_page/P) as num
	if(P.state != EXTERIOR_PAGE_RESIDENT || !P.idle_since || length(P.leases) || reasons_pin(P.reasons))
		return FALSE
	var/idle = ELAPSED(P, idle_since, FALSE)
	if(idle < idle_grace)
		return FALSE
	if(evict_page(P, "idle [round(idle / 10)] s"))
		return TRUE
	P.idle_since = 0 // refused (logged): asked again after another idle_grace, not every sweep
	return FALSE

/// Asks again for every page refused (budget, allocator) since the last retry: a page freed. Then resumes the kept moves whose pages came.
/// Returns how many it asked for.
/datum/exterior_route/proc/retry_refused() as num
	. = 0
	if(!live || !refused)
		return
	var/list/rows /*: list(list(num|text)) */ = list()
	for(var/key in refused)
		rows += list(refused[key])
	refused = null
	for(var/list/row as anything in rows)
		var/key = exterior_page_key(row[1], row[2], row[3])
		if(page_handles?[key])
			continue
		GLOB.exterior_budget_retries++
		.++
		log_mapping("exterior: a page freed: page [key] (refused for [row[4]]) is asked for again; retry [GLOB.exterior_budget_retries]")
		request_page(row[1], row[2], "retry: [row[4]]", row[3])
	if(length(pending))
		resume_pending()

/// Notes a refused request for page px, py of deck `deck` (retry_refused() asks again when a page frees).
/datum/exterior_route/proc/note_refused(page_x /*: num|list(num) */, page_y /*: num|list(num) */, deck as num, why as text) as null
	if(!refused)
		refused = alist()
	refused[exterior_page_key(page_x, page_y, deck)] = list(page_x, page_y, deck, why)

// ---- Eviction ----

/// Why page P may not leave residency now, or null. Fresh, not the sweep's: its reasons, a player within keep_margin, a protected mob anywhere
/// in what stands on it. (A structure joined across a seam is the group's question: joined_group().)
/datum/exterior_route/proc/eviction_refusal(datum/exterior_page/P) as text|null
	if(P.state != EXTERIOR_PAGE_RESIDENT)
		return "it is [P.state]"
	if(length(P.leases))
		return "leased for [english_list(P.leases)]"
	var/alist/now = page_reasons(P)
	var/interest = page_interest(P)
	if(interest)
		now[EXTERIOR_REASON_NEARBY] = interest
	for(var/reason in now)
		if(reason in pin_reasons)
			return "[reason]: [now[reason]]"
	var/list/protected /*: list(/mob) */ = SSmapping.backing_protected_in(P.lease)
	if(length(protected))
		return "a protected mob is on it: [global.log_info_line(protected[1])]"
	return null

/// A cell of page P's rim that is not vacuum and whose canonical neighbour across a seam is a live turf that is not vacuum either (a room, a hull
/// straddling the seam): evicting P alone would open that neighbour to the backing vacuum. The first such pair as a log line, or null.
/datum/exterior_route/proc/seam_coupling(datum/exterior_page/P) as text|null
	var/list/found /*: list(text) */ = coupled_pages(P, TRUE)
	return length(found) ? found[1] : null

/// What page P is joined to across its seams (coupled cells, as seam_coupling() reads them): the keys of the resident pages, and "deck" for the
/// deck. With `first_line`, only the first coupling, as a log line.
/datum/exterior_route/proc/coupled_pages(datum/exterior_page/P, first_line = FALSE as num) as /list /*returns: list(text)*/
	. = list()
	var/list/found /*: list(text) */ = .
	var/list/corner /*: list(num) */ = page_corner(P)
	var/x0 = corner[1]
	var/y0 = corner[2]
	var/x1 = x0 + page_size - 1
	var/y1 = y0 + page_size - 1
	for(var/i in 0 to page_size - 1)
		for(var/list/at /*: list(num) */ as anything in list(list(x0 + i, y0, 0, -1), list(x0 + i, y1, 0, 1), list(x0, y0 + i, -1, 0), list(x1, y0 + i, 1, 0)))
			var/turf/near = owner_turf(at[1], at[2], P.deck, P.frame)
			if(!near || istype(near, /turf/space))
				continue
			var/fx = at[1] + at[3]
			var/fy = at[2] + at[4]
			var/turf/far = owner_turf(fx, fy, P.deck, P.frame)
			if(!far || istype(far, /turf/space))
				continue
			if(first_line)
				found += "its cell [cell_text(list(at[1], at[2], P.deck, P.frame))] ([near.type]) is joined across a seam to [cell_text(list(fx, fy, P.deck, P.frame))] ([far.type]): evicting it would open that to vacuum"
				return
			if(cell_owned(fx, fy, P.deck, P.frame))
				found |= "deck" // the deck or a placed level: it never leaves, so neither does the page joined to it
				continue
			var/list/page /*: list(num|list(num)|null) */ = cell_page(fx, fy, P.frame)
			found |= exterior_page_key(page[1], page[2], P.deck)

/// The pages that must leave with page P (P first): every resident page joined to it across a seam, transitively. A log line instead when the
/// group is joined to the deck (the deck never leaves, so neither can they).
/datum/exterior_route/proc/joined_group(datum/exterior_page/P) /*returns: list(/datum/exterior_page)|text*/
	var/list/group /*: list(/datum/exterior_page) */ = list(P)
	var/list/open /*: list(/datum/exterior_page) */ = list(P)
	while(length(open))
		var/datum/exterior_page/G = open[length(open)]
		open.len--
		for(var/key in coupled_pages(G))
			if(key == "deck")
				return "[G == P ? "it" : "its joined page [G.key]"] is joined to the deck: [seam_coupling(G)]"
			var/datum/exterior_page/N = page_by_key(key)
			if(!N || (N in group))
				continue
			group += N
			open += N
	return group

/// Begins to take page P out of residency (`why` for the log), with every page joined to it across a seam (joined_group(): they leave and come
/// back together): refused (FALSE, logged, counted) while something pins any of them or the group is joined to the deck. The pages leave the
/// frames and the seam connection at once (SAVING) and their air is read together, then their cells are saved and their slots released: at once
/// with `now` (default the route's sync_loads), else as jobs. `start` FALSE leaves the save to the caller (drive_work(); a test holds a page
/// mid-save that way).
/datum/exterior_route/proc/evict_page(datum/exterior_page/P, why as text, now = null as num|null, start = TRUE as num) as num
	var/group_or_refusal /*: list(/datum/exterior_page)|text */ = joined_group(P)
	if(istext(group_or_refusal))
		GLOB.exterior_evict_refusals++
		log_mapping("exterior: kept page [P.key] resident ([why]): [group_or_refusal]; eviction refusal [GLOB.exterior_evict_refusals]")
		return FALSE
	var/list/group /*: list(/datum/exterior_page) */ = group_or_refusal
	for(var/datum/exterior_page/G as anything in group)
		var/refusal = eviction_refusal(G)
		if(refusal)
			GLOB.exterior_evict_refusals++
			log_mapping("exterior: kept page [P.key] resident ([why]): [G == P ? "" : "its joined page [G.key]: "][refusal]; eviction refusal [GLOB.exterior_evict_refusals]")
			return FALSE
	var/list/keys /*: list(text) */ = list()
	var/list/beside /*: list(/turf) */ = list()
	for(var/datum/exterior_page/G as anything in group)
		keys += G.key
		beside |= seam_neighbours(G)
	if(length(group) > 1)
		GLOB.exterior_group_evictions++
		log_mapping("exterior: pages [english_list(keys)] are joined across seams: they leave residency together ([why]); group eviction [GLOB.exterior_group_evictions]")
	for(var/datum/exterior_page/G as anything in group)
		var/what = "begin the save of page [G.key] and read its air (z[G.lease?.z] slot [G.lease?.slot])"
		var/traced = trace_begin(what)
		begin_save(G, why, keys)
		trace_end(what, traced)
	for(var/turf/T as anything in beside.Copy())
		if(page_on(T) in group)
			beside -= T // a cell of the group itself: not live any more
	var/what_changed = "the resident pages change as [english_list(keys)] leave ([length(beside)] cell(s) beside)"
	var/traced_changed = trace_begin(what_changed)
	pages_changed(null, beside) // out of the frames and the seam connection: nothing crosses into them while they are saved
	trace_end(what_changed, traced_changed)
	if(isnull(now))
		now = sync_loads
	for(var/datum/exterior_page/G as anything in group)
		log_mapping("exterior: page [G.key] leaves residency ([why]): saving [page_size * page_size] cell(s) of z[G.lease.z] slot [G.lease.slot] incarnation [G.lease.incarnation][now ? "" : " as a job"]")
		if(start)
			run_work(G, now)
	return TRUE

/// Page P begins to leave: its save record (of the group `keys`), the SAVING state, and its air read now.
/datum/exterior_route/proc/begin_save(datum/exterior_page/P, why as text, list/keys /*: list(text) */) as null
	if(save_of(P.key))
		log_mapping("exterior: WARNING page [P.key] already has a save while resident: it is discarded before the new one (its movables are deleted)")
		discard_save(save_of(P.key), "a second save of [P.key]")
	var/datum/exterior_page_save/S = new
	S.key = P.key
	S.px = P.px
	S.py = P.py
	S.deck = P.deck
	S.seed = page_seed(P.px, P.py, P.deck)
	S.generator = EXTERIOR_GENERATOR_VERSION
	if(length(keys) > 1)
		S.group = keys.Copy()
	rel_add(src, nameof(saves), S)
	if(!save_handles)
		save_handles = alist()
	save_handles[P.key] = handle_of(S)
	P.state = EXTERIOR_PAGE_SAVING
	P.work_phase = EXTERIOR_WORK_SAVE
	P.work_index = 1
	P.work_why = why
	P.work_ms = 0
	P.work_slices = 0
	P.work_slice_max = 0
	P.wanted_back = ""
	read_air(P, S)

/// Reads the air of every open cell of page P into its save S (S.air), in one step: what the save records, whatever leaks after.
/datum/exterior_route/proc/read_air(datum/exterior_page/P, datum/exterior_page_save/S) as null
	for(var/cell in 1 to page_size * page_size)
		var/turf/open/O = cell_turf(P, cell)
		if(!istype(O) || istype(O, /turf/space))
			continue
		var/datum/gas_mixture/air = O.turf_air()
		if(!air)
			continue
		var/list/held /*: list(text|path = num) */ = air.get_gases()
		var/list/gas /*: list(num|text|path) */ = null
		for(var/gas_key in held)
			LAZYADD(gas, list(gas_key, held[gas_key]))
		if(!S.air)
			S.air = alist()
		S.air[cell] = list(gas, air.return_temperature())

/// Runs page P's save or restore: at once, or as a job of the kernel (one at a time: another waits in work_queue, a restore before the saves).
/datum/exterior_route/proc/run_work(datum/exterior_page/P, now as num) as null
	if(now)
		drive_work(P)
		return
	var/h = handle_of(P)
	var/datum/exterior_page/W = working ? handle_get(working) : null
	if(istype(W) && W != P && W.work_phase && W.work_phase != EXTERIOR_WORK_GROUP_WAIT)
		if(!work_queue)
			work_queue = list()
		var/at = length(work_queue) + 1
		if(P.state == EXTERIOR_PAGE_RESTORING)
			for(var/i in 1 to length(work_queue))
				var/datum/exterior_page/Q = handle_get(work_queue[i])
				if(istype(Q) && Q.state == EXTERIOR_PAGE_SAVING)
					at = i
					break
		work_queue.Insert(at, h)
		log_mapping("exterior: page [P.key]'s [P.state == EXTERIOR_PAGE_SAVING ? "save" : "restore"] waits behind page [W.key]'s ([length(work_queue)] waiting)")
		return
	start_work_job(P)

/// Starts page P's save or restore as a job: a save one slice a kernel pass (nobody waits on it: the tick pays one slice), a restore as many as
/// the job's budget allows (a move waits on it).
/datum/exterior_route/proc/start_work_job(datum/exterior_page/P) as null
	var/h = handle_of(P)
	working = h
	job_cursor(src, PROC_REF(work_slice), h, PROC_REF(work_done), FALSE, list(h), 10, FALSE, P.state == EXTERIOR_PAGE_SAVING)

/// A save or restore job ended (or its work was driven to the end elsewhere): unless the page that ran is at work again (a page wanted back is
/// restored at once, on the job's own end), the next waiting save or restore starts.
/datum/exterior_route/proc/next_work() as null
	var/datum/exterior_page/W = working ? handle_get(working) : null
	if(istype(W) && W.work_phase && W.work_phase != EXTERIOR_WORK_GROUP_WAIT)
		return
	working = null
	while(length(work_queue))
		var/next_h = work_queue[1]
		work_queue.Cut(1, 2)
		UNSETEMPTY(work_queue)
		var/datum/exterior_page/N = handle_get(next_h)
		if(!istype(N) || !N.work_phase || N.work_phase == EXTERIOR_WORK_GROUP_WAIT)
			continue
		start_work_job(N)
		return

/// Runs page P's save or restore to its end now.
/datum/exterior_route/proc/drive_work(datum/exterior_page/P) as null
	var/h = handle_of(P)
	LAZYREMOVE(work_queue, h)
	var/slices = 0
	while(!isnull(work_slice(h)))
		slices++
		if(slices == EXTERIOR_RIM_SPIN_SLICES)
			// Tracing: a page's save or restore is a few dozen slices; this many says a step makes no progress.
			log_mapping("exterior: page [P.key]'s [P.state == EXTERIOR_PAGE_SAVING ? "save" : "restore"] run at once has spun [slices] slices (phase [P.work_phase], index [P.work_index])")
	work_done(h)

/// Drives every save and restore in progress to its end now (the route stops: nothing is left half saved). Returns how many.
/datum/exterior_route/proc/settle_all_work(why as text) as num
	. = 0
	var/again = TRUE
	while(again) // a save that ends may start a restore (a page wanted back): that runs to its end too
		again = FALSE
		for(var/datum/exterior_page/P as anything in pages?.Copy())
			if(!P.work_phase || P.work_phase == EXTERIOR_WORK_GROUP_WAIT || (P.state != EXTERIOR_PAGE_SAVING && P.state != EXTERIOR_PAGE_RESTORING))
				continue
			log_mapping("exterior: page [P.key]'s [P.state == EXTERIOR_PAGE_SAVING ? "save" : "restore"] runs to its end now ([why])")
			drive_work(P)
			.++
			again = TRUE
	work_queue = null
	working = null

/// One slice of the save or restore of the page with handle `h`: the handle while there is more, null when it is done (or the page is gone, or
/// the slice faulted: work_fault()). Inside the turf edit batch: each changed turf's neighbourhood work runs once, at the slice's end.
/datum/exterior_route/proc/work_slice(h /*: num|text */) /*returns: num|text|null*/
	var/datum/exterior_page/P = handle_get(h)
	if(!istype(P) || !P.work_phase || P.work_phase == EXTERIOR_WORK_GROUP_WAIT || (P.state != EXTERIOR_PAGE_SAVING && P.state != EXTERIOR_PAGE_RESTORING))
		return null
	var/started = TICK_USAGE
	var/kind = P.state == EXTERIOR_PAGE_SAVING ? 1 : 2
	var/outer_batch = GLOB.turf_move_open
	GLOB.turf_move_open = TRUE
	var/more = FALSE
	var/exception/fault = null
	var/what = "[kind == 1 ? "save" : "restore"] slice [P.work_slices + 1] of page [P.key] (phase [P.work_phase], index [P.work_index], z[P.lease?.z] slot [P.lease?.slot])"
	var/traced = trace_begin(what)
	try
		more = kind == 1 ? save_step(P) : restore_step(P)
	catch(var/exception/e)
		report_caught_exception(e, "exterior page [P.key] [kind == 1 ? "save" : "restore"]")
		fault = e
	if(!outer_batch)
		turf_move_finish()
	trace_end(what, traced)
	var/ms = TICK_USAGE_TO_MS(started)
	P.work_ms += ms
	P.work_slices++
	P.work_slice_max = max(P.work_slice_max, ms)
	GLOB.exterior_slice_max_ms = max(GLOB.exterior_slice_max_ms, ms)
	note_slice(ms, kind)
	if(fault)
		work_fault(P, fault)
		return null
	return more ? h : null

/// The save or restore of the page with handle `h` ran its last slice. Idempotent (a second driver finds work_phase 0); then the next waiting
/// save or restore starts.
/datum/exterior_route/proc/work_done(h /*: num|text */) as null
	var/datum/exterior_page/P = handle_get(h)
	if(istype(P) && P.work_phase && P.work_phase != EXTERIOR_WORK_GROUP_WAIT)
		if(P.state == EXTERIOR_PAGE_SAVING)
			save_done(P)
		else if(P.state == EXTERIOR_PAGE_RESTORING)
			restore_done(P)
	next_work()

/// A slice of page P's save or restore threw `e` (caught: logged, counted). A save is rolled back in place (the page resident again from what it
/// saved so far; the sweep may evict it later); a restore is undone (what it placed back out of the world, the slot scrubbed and released, the
/// save untouched) and retried after EXTERIOR_RETRY_DELAY, up to EXTERIOR_RESTORE_RETRIES times.
/datum/exterior_route/proc/work_fault(datum/exterior_page/P, exception/e) as null
	GLOB.exterior_work_faults++
	var/datum/exterior_page_save/S = save_of(P.key)
	log_mapping("exterior: FAULT in the [P.state == EXTERIOR_PAGE_SAVING ? "save" : "restore"] of page [P.key] (phase [P.work_phase], index [P.work_index]): [e] ([e?.file]:[e?.line]); fault [GLOB.exterior_work_faults]")
	if(P.state == EXTERIOR_PAGE_SAVING)
		rollback_save(P, S)
	else
		rollback_restore(P, S)

/// Page P's save faulted: the cells it saved get their seed's turfs back, then its record and movables, in place (alone: a joined page that
/// finishes its own save is not brought back with it, logged). The page is resident again and its save consumed.
/datum/exterior_route/proc/rollback_save(datum/exterior_page/P, datum/exterior_page_save/S) as null
	var/visited = P.work_index - 1
	for(var/cell in 1 to visited)
		var/made = P.generated?[cell]
		var/turf/T = cell_turf(P, cell)
		if(made && T.type != made)
			T.ChangeTurf(made)
	if(length(S?.group) > 1)
		log_mapping("exterior: WARNING page [P.key] is rolled back alone: its joined page(s) [english_list(S.group - P.key)] go on leaving")
	if(S)
		S.group = null
		S.air = null
	log_mapping("exterior: page [P.key]'s save is rolled back in place: [visited] cell(s) had been saved, [length(S?.parked)] movable(s) set aside")
	P.state = EXTERIOR_PAGE_RESTORING
	P.work_phase = EXTERIOR_WORK_CELLS
	P.work_index = 1
	P.work_why = "rolled back after a fault while saving"
	drive_work(P)

/// Page P's restore faulted: what it placed goes back out of the world (still paused), anything else on the slot is set aside into the save,
/// the slot is scrubbed to bare vacuum and released, and the page leaves; its save stays as it was (counted in S.faults) and the restore is
/// retried after EXTERIOR_RETRY_DELAY while S.faults is below EXTERIOR_RESTORE_RETRIES (then only the next request retries).
/datum/exterior_route/proc/rollback_restore(datum/exterior_page/P, datum/exterior_page_save/S) as null
	var/datum/backing_lease/lease = P.lease
	var/key = P.key
	var/unplaced = 0
	for(var/atom/movable/AM as anything in S?.parked)
		if(AM.loc)
			AM.moveToNullspace()
			unplaced++
	var/area/space_area = GLOB.areas_by_type[/area/space]
	for(var/turf/T as anything in block(lease.x, lease.y, lease.z, lease.x + lease.span - 1, lease.y + lease.span - 1, lease.z))
		var/cell = cell_index(P, T) || 1
		FOR_CONTENTS(var/atom/movable/AM as anything, T)
			if(page_content(AM) && AM.loc == T && S)
				set_aside(P, S, AM, cell)
		if(!istype(T.loc, /area/space) && space_area)
			ChangeArea(T, space_area)
		if(!istype(T, /turf/space))
			T.ChangeTurf(/turf/space)
	P.work_phase = 0
	if(S)
		S.faults++
	var/released = release_page(P, FALSE, "rolled back after a fault while restoring")
	log_mapping("exterior: page [key]'s restore is undone: [unplaced] movable(s) back out of the world, the slot [released ? "released" : "NOT released (logged above)"]; its save stays ([S ? "[S.changed] cell(s), [length(S.parked)] movable(s), fault [S.faults]" : "none"])")
	if(S && S.faults < EXTERIOR_RESTORE_RETRIES)
		after(src, EXTERIOR_RETRY_DELAY, PROC_REF(retry_restore), with = list(key))
	else if(S)
		log_mapping("exterior: page [key]'s restore faulted [S.faults] time(s): it is not retried on its own; its save is kept for the next request")
	after_unique(src, 0, PROC_REF(retry_refused))

/// Retries the restore of page `key` after a fault (rollback_restore()).
/datum/exterior_route/proc/retry_restore(key as text) as null
	var/datum/exterior_page_save/S = save_of(key)
	if(!live || !S || page_by_key(key))
		return
	log_mapping("exterior: retries the restore of page [key] (fault [S.faults])")
	request_page(S.px, S.py, "a retry after a fault", S.deck)
	if(length(pending))
		resume_pending()

/// One slice of page P's save: slice_cells cells, or fewer when they take EXTERIOR_SLICE_MS. TRUE while cells are left.
/datum/exterior_route/proc/save_step(datum/exterior_page/P) as num
	var/datum/exterior_page_save/S = save_of(P.key)
	var/total = page_size * page_size
	if(!S)
		log_mapping("exterior: WARNING page [P.key] is saving with no save record: its cells are left as they are")
		P.work_index = total + 1
		return FALSE
	var/last = min(total, P.work_index + slice_cells - 1)
	var/started = TICK_USAGE
	for(var/cell in P.work_index to last)
		var/cell_started = TICK_USAGE
		var/was = cell_turf(P, cell).type
		save_cell(P, S, cell)
		P.work_index = cell + 1
		var/cell_ms = TICK_USAGE_TO_MS(cell_started)
		if(cell_ms >= EXTERIOR_SLOW_CELL_MS)
			log_mapping("exterior: SLOW cell [cell] of page [P.key] took [round(cell_ms, 0.01)] ms to save (it was [was]; [length(S.parked)] movable(s) set aside so far)")
		if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
			break // a turf change costs milliseconds: the slice ends at its time, not only its count
	return P.work_index <= total

/// Saves one cell of page P into S: sets aside what stands on it, records the cell if it differs from the seed's baseline, and makes it vacuum.
/datum/exterior_route/proc/save_cell(datum/exterior_page/P, datum/exterior_page_save/S, cell as num) as null
	var/turf/T = cell_turf(P, cell)
	var/list/here /*: list(/atom/movable) */ = null
	FOR_CONTENTS(var/atom/movable/AM as anything, T)
		if(page_content(AM))
			LAZYADD(here, AM)
	// Mobs first: a seat set aside before its occupant would take the occupant out of the world unrecorded.
	for(var/atom/movable/AM as anything in here)
		if(ismob(AM) && AM.loc == T)
			set_aside(P, S, AM, cell)
	for(var/atom/movable/AM as anything in here)
		if(!ismob(AM) && AM.loc == T)
			set_aside(P, S, AM, cell)
	// The turf's own timers go with the save (the turf itself is changed to vacuum, which takes its record with it): re-armed on the restored turf.
	var/list/turf_rows /*: list(list(num|text|path|list(json|path)|null)) */ = carried_timers(T)
	if(length(turf_rows))
		if(!S.turf_timers)
			S.turf_timers = alist()
		S.turf_timers[cell] = turf_rows
		S.timers += length(turf_rows)
		log_mapping("exterior: [length(turf_rows)] timer(s) of [T.type] on cell [cell] of page [P.key] are carried with its save")
	var/base = P.generated?[cell] || /turf/space
	var/area/A = T.loc
	var/area_moved = !istype(A, /area/space)
	var/retyped = T.type != base
	if(!retyped && !area_moved)
		if(T.type != /turf/space)
			T.ChangeTurf(/turf/space) // the seed's cell: the slot goes back to the allocator as bare vacuum, and the seed makes it again
		return
	var/list/gas /*: list(num|text|path) */ = null
	var/temperature = 0
	var/list/fields /*: list(num|text|path) */ = null
	if(retyped)
		fields = turf_fields(T)
		var/list/read /*: list(list(num|text|path)|num|null) */ = S.air?[cell]
		if(read)
			gas = read[1]
			temperature = read[2]
	// The area by instance (two areas of one type are two places), its type the fallback should that instance be gone at the restore.
	var/list/row /*: list(num|text|path|list(num|text|path)|null) */ = list(cell, T.type, area_moved ? handle_of(A) : 0, area_moved ? A.type : null, gas, temperature, fields)
	LAZYADD(S.cells, row) // flat: the row's entries, EXTERIOR_SAVE_STRIDE a cell
	S.changed++
	if(area_moved)
		ChangeArea(T, GLOB.areas_by_type[/area/space])
	if(T.type != /turf/space)
		T.ChangeTurf(/turf/space) // bare vacuum for the allocator; the restore makes the seed's cell, then this record

/// The fields of turf T a save records (flat name, value), or null: saved_turf_fields that differ from the type's initial value, a floor's laid
/// flooring when it is not the type's own, and a wall's material keys (its constructor params).
/datum/exterior_route/proc/turf_fields(turf/T) as /list /*returns: list(num|text|path)*/
	var/list/fields /*: list(num|text|path) */ = null
	for(var/name in saved_turf_fields)
		if(!(name in T.vars))
			continue
		var/value = T.get_var_by_name(name)
		if(value == T.initial_var_by_name(name) || !(isnum(value) || istext(value) || ispath(value)))
			continue
		LAZYADD(fields, list(name, value))
	if(istype(T, /turf/simulated/floor))
		var/turf/simulated/floor/F = T
		if(F.flooring?.type != F.initial_flooring)
			LAZYADD(fields, list("flooring", F.flooring ? F.flooring.type : "")) // "": torn up to plating
	if(istype(T, /turf/simulated/wall))
		var/turf/simulated/wall/W = T
		if(!isnull(W.wall_material_key))
			LAZYADD(fields, list("wall_material_key", "[W.wall_material_key]"))
		if(!isnull(W.reinf_material_key))
			LAZYADD(fields, list("reinf_material_key", "[W.reinf_material_key]"))
		if(!isnull(W.girder_material_key))
			LAZYADD(fields, list("girder_material_key", "[W.girder_material_key]"))
	return fields

/// Writes a save's recorded fields back onto turf T (turf_fields()'s inverse): the materials and flooring first, then the plain fields.
/datum/exterior_route/proc/apply_turf_fields(turf/T, list/fields /*: list(num|text|path) */) as null
	if(!length(fields))
		return
	var/rematerial = FALSE
	for(var/i in 1 to length(fields) step 2)
		var/name = fields[i]
		var/value = fields[i + 1]
		if(name == "flooring" && istype(T, /turf/simulated/floor))
			var/turf/simulated/floor/F = T
			if(ispath(value))
				F.install_flooring(get_flooring_data(value))
			else if(F.flooring)
				F.make_plating(FALSE)
		else if(name == "wall_material_key" && istype(T, /turf/simulated/wall))
			var/turf/simulated/wall/W = T
			W.set_wall_material_key("[value]")
			rematerial = TRUE
		else if(name == "reinf_material_key" && istype(T, /turf/simulated/wall))
			var/turf/simulated/wall/W = T
			W.set_reinf_material_key("[value]")
			rematerial = TRUE
		else if(name == "girder_material_key" && istype(T, /turf/simulated/wall))
			var/turf/simulated/wall/W = T
			W.set_girder_material_key("[value]")
			rematerial = TRUE
	if(rematerial)
		var/turf/simulated/wall/W = T
		W.wall_take_materials()
	for(var/i in 1 to length(fields) step 2)
		var/name = fields[i]
		if(name == "flooring" || name == "wall_material_key" || name == "reinf_material_key" || name == "girder_material_key")
			continue
		if(!T.set_var_by_name(name, fields[i + 1]))
			log_mapping("exterior: a restored [T.type] refused its saved field [name] = [fields[i + 1]]")

/// Sets AM aside into save S from cell `cell` of page P: out of the world, held by the save, paused. A ghost is no save's: it goes to the deck's
/// nearest cell; so does anything protected (or holding someone protected) that reached a page being saved (never set aside).
/datum/exterior_route/proc/set_aside(datum/exterior_page/P, datum/exterior_page_save/S, atom/movable/AM, cell as num) as null
	if(isobserver(AM) || holds_protected(AM))
		var/list/corner /*: list(num) */ = page_corner(P)
		var/list/c /*: list(num) */ = canonical_of(get_turf(AM)) || list(corner[1], corner[2], P.deck, P.frame)
		var/turf/dest = locate(clamp(c[1], 2, world.maxx - 1), clamp(c[2], 2, world.maxy - 1), decks[P.deck])
		log_mapping("exterior: [isobserver(AM) ? "" : "WARNING protected "][global.log_info_line(AM)] was on page [P.key] as it was saved: moved to its deck's nearest cell [dest.x],[dest.y] (z[dest.z]), not set aside")
		AM.forceMove(dest)
		return
	rel_add(S, nameof(/datum/exterior_page_save::parked), AM)
	if(!S.parked_cells)
		S.parked_cells = alist()
	var/parked_h = handle_of(AM)
	S.parked_cells[parked_h] = cell
	var/home = ai_home_of(P, AM, cell)
	if(!isnull(home))
		if(!S.parked_homes)
			S.parked_homes = alist()
		S.parked_homes[parked_h] = home
	S.timers += suspend_tree(AM)
	AM.moveToNullspace()
	if(disk_root)
		disk_note_movable(S, AM, cell) // its record for the page's file, made in this slice (mapping_exterior_disk.dm)
	GLOB.exterior_parked++

/// The AI home of creature AM set aside from cell `cell` of page P, as a place that outlives the slot: the home's cell when it is on P, else
/// list(dx, dy, deck) from AM's cell to it (exact canonical cells). Null when AM has no brain or no home, or the home is not the route's (a
/// home off the route is a permanent turf the brain keeps as it is) or too far for an exact delta.
/datum/exterior_route/proc/ai_home_of(datum/exterior_page/P, atom/movable/AM, cell as num) /*returns: num|list(num)|null*/
	if(!isliving(AM))
		return null
	var/mob/living/L = AM
	var/turf/home = L.ai_brain?.home_turf()
	if(!home)
		return null
	if(page_on(home) == P)
		return cell_index(P, home) || null
	var/list/hc /*: list(num) */ = canonical_of(home)
	var/list/mc /*: list(num) */ = canonical_of(cell_turf(P, cell))
	if(!hc || !mc)
		return null
	var/list/d /*: list(num) */ = cell_delta(mc, hc)
	if(d[3])
		log_mapping("exterior: [global.log_info_line(AM)]'s AI home is too far from page [P.key] for an exact place: it is not kept")
		return null
	return list(d[1], d[2], hc[3])

/// Puts creature AM's AI home back after it was placed on cell `cell` of page P: `home` as ai_home_of() made it. A home on a page that is not
/// resident falls back to AM's own cell (logged): a brain never keeps a turf of a slot another page may hold.
/datum/exterior_route/proc/restore_home(datum/exterior_page/P, atom/movable/AM, home, cell as num) as null
	if(!isliving(AM))
		return
	var/mob/living/L = AM
	var/datum/ai_brain/brain = L.ai_brain
	if(!brain)
		return
	var/turf/T = null
	if(isnum(home))
		T = cell_turf(P, home)
	else if(islist(home))
		var/list/d = home
		var/list/c /*: list(num) */ = canonical_of(cell_turf(P, cell))
		if(c && length(d) == 3)
			T = owner_turf(c[1] + d[1], c[2] + d[2], d[3], c[4])
	if(!T)
		T = cell_turf(P, cell)
		GLOB.exterior_homes_fallen_back++
		log_mapping("exterior: [global.log_info_line(AM)]'s AI home ([json_encode(home)]) is on a page that is not resident: its home is its own cell on page [P.key]; fallback [GLOB.exterior_homes_fallen_back]")
	rel_set(brain, nameof(brain.home_turf), T)

/// TRUE when AM leaves with its page and comes back with it: everything simulated, and the markers the page's generator did not make (a ship's
/// landmark: abstract, not simulated, but a ship names it as a place; the generator makes only turfs, generated_cells(), so every landmark on a
/// page was put there by play and is the page's). Other abstract effects (sparks, overlays of a moment) stay out of saves as before.
/datum/exterior_route/proc/page_content(atom/movable/AM) as num
	return atom_rules_of(AM).simulated || istype(AM, /obj/effect/shuttle_landmark)

/// TRUE when AM is, or holds at any depth, a protected mob (mob_is_protected()) or the nuclear authentication disk (an objective: never set aside
/// with a page; a page holding one is pinned, EXTERIOR_REASON_OBJECTIVE, so only one that reached a page mid-save is met here).
/datum/exterior_route/proc/holds_protected(atom/movable/AM) as num
	var/list/open /*: list(/atom/movable) */ = list(AM)
	while(length(open))
		var/atom/movable/X = open[length(open)]
		open.len--
		if(ismob(X) && mob_is_protected(X))
			return TRUE
		if(istype(X, /obj/item/disk/nuclear))
			return TRUE
		FOR_CONTENTS(var/atom/movable/inner as anything, X)
			open += inner
	return FALSE

/// Pauses AM and everything it holds while they are set aside: STAT_SUSPENDED (source: the route) on each with a scheduler record, so their
/// own-clock timers and behaviours stop, and a hold on each one's world-clock timers (world_timers_hold(): one that comes due meanwhile waits for
/// it to come back). resume_tree() undoes both. Returns how many own-clock timers were pending on them.
/datum/exterior_route/proc/suspend_tree(atom/movable/AM) as num
	. = 0
	var/datum/time_scheduler/sched = time_scheduler()
	var/list/open /*: list(/atom/movable) */ = list(AM)
	while(length(open))
		var/atom/movable/X = open[length(open)]
		open.len--
		if(X.sched_rec)
			hold(X, STAT_SUSPENDED, TRUE, src)
			. += sched.timer_count(X)
		world_timers_hold(X)
		FOR_CONTENTS(var/atom/movable/inner as anything, X)
			open += inner

/// Releases the route's STAT_SUSPENDED hold and the world-clock hold on AM and everything it holds (suspend_tree()'s inverse; a release with no
/// hold is nothing). Returns how many it released from suspension; the world-clock calls it delivered are added to P.work_delivered.
/datum/exterior_route/proc/resume_tree(atom/movable/AM, datum/exterior_page/P = null) as num
	. = 0
	var/list/open /*: list(/atom/movable) */ = list(AM)
	while(length(open))
		var/atom/movable/X = open[length(open)]
		open.len--
		if(release(X, STAT_SUSPENDED, src))
			.++
		var/delivered = world_timers_release(X)
		if(delivered)
			GLOB.exterior_world_timers_delivered += delivered
			if(P)
				P.work_delivered += delivered
			log_mapping("exterior: [delivered] world-clock timer(s) of [global.log_info_line(X)] came due while it was set aside: they go off now it is back")
		FOR_CONTENTS(var/atom/movable/inner as anything, X)
			open += inner

/// The own-clock timers pending on E that a save carries, each list(time left on E's clock, handler, arguments, key, clock, keeps_dead):
/// `handler` a PROC_REF name on E or a GLOBAL_PROC_REF path, `arguments` resolved (datums as they are). Not a type's every() (the restored
/// thing's type arms its own), nor a call whose datum argument is gone or a keyed timer already replaced (neither would go off). With `take`
/// they are cancelled on E (a turf changed to vacuum must not run them). Null when there are none.
/datum/exterior_route/proc/carried_timers(datum/E, take = TRUE as num) as /list /*returns: list(list(num|text|path|list(json|path|/datum)|null))*/
	var/datum/scheduler_record/rec = E?.sched_rec
	if(!rec || rec.torn_down || !length(rec.timers) || rec.owner() != E)
		return null
	var/local = timer_local(rec)
	var/list/T = rec.timers
	var/list/ids /*: list(num) */ = list()
	var/list/keys /*: list(text|num) */ = list()
	var/list/carried /*: list(list(num|text|path|list(json|path|/datum)|null)) */ = null
	for(var/i in 1 to length(T) step SCHED_TIMER_STRIDE)
		var/proc_ref = T[i + 2]
		if(proc_ref == GLOBAL_PROC_REF(type_every_fire))
			continue
		var/list/row_captured = T[i + 3]
		var/list/captured = row_captured ? row_captured.Copy() : list()
		var/flags = T[i + 5]
		var/keeps_dead = !!(flags & SCHED_TIMER_NULLS_FOR_GONE)
		if(!resolve_captured(captured, T[i + 4], keeps_dead))
			continue // an argument is gone: it would be dropped when it went off
		var/handler = proc_ref
		var/list/arguments = captured
		var/key = null
		var/clock = CLOCK_OWN
		if(proc_ref == GLOBAL_PROC_REF(rx_timer_fire))
			handler = captured[1]
			if(handler == GLOBAL_PROC_REF(type_every_fire))
				continue
			key = captured[2]
			if(!isnull(key))
				var/list/pending = timer_key_get(E, key)
				if(!pending || pending[2] != captured[3])
					continue // replaced or cancelled: it would not go off
				clock = pending[3]
				keys += key
			arguments = captured[4]
		else if(flags & SCHED_TIMER_OWNER_FIRST)
			arguments = list(E) + captured
		LAZYADD(carried, list(list(max(T[i + 1] - local, 0), handler, arguments, key, clock, keeps_dead)))
		ids += T[i]
	if(take)
		for(var/id in ids)
			timer_cancel(E, id)
		for(var/key in keys)
			timer_key_clear(E, key)
	return carried

/// Re-arms on E the timers carried_timers() took (from a turf, or read from a page's file): each with the time it had left on its holder's
/// clock, its key, clock and arguments, calling its handler through the named-call guard (exterior_carried_timer_fire()). Returns how many.
/datum/exterior_route/proc/rearm_timers(datum/E, list/rows /*: list(list(num|text|path|list(json|path|/datum)|null)) */) as num
	. = 0
	for(var/list/row as anything in rows)
		var/list/arguments = row[3]
		var/left = row[1] // deciseconds left, as carried_timers() read them
		if(after(E, left, GLOBAL_PROC_REF(exterior_carried_timer_fire), row[4], row[5], list(E, row[2], arguments ? arguments.Copy() : null), row[6]))
			.++

/// A carried timer went off (rearm_timers()): its handler, a proc of its owner or a global proc, called through the named-call guard (a name
/// read back from a file is a name the code takes as a value, or refused).
/proc/exterior_carried_timer_fire(datum/owner, handler /*: /proc|text */, list/arguments /*: list(json|path|/datum|/client) */) as null
	if(!istext(handler)) // a proc path (ispath() is false for one)
		call_global_named(handler, arguments)
	else if(owner && !QDELETED(owner))
		call_named_list(owner, handler, arguments || list())

/// A join across a seam made while the pages of `keys` were being saved (continuous_space.md step 5): once the last of them is saved, a cell of
/// their rim that is not vacuum (recorded, or the seed's) beside a live cell that is not vacuum on a resident page outside the group means
/// something was built against the page as it left. The page is asked for again (restored at once: the structure comes back whole and the two
/// pages are one group from then on). Logged, counted. Returns how many pages it asked for.
/datum/exterior_route/proc/check_mid_save_joins(list/keys /*: list(text) */) as num
	. = 0
	for(var/member in keys)
		var/datum/exterior_page_save/G = save_of(member)
		if(G && !G.complete)
			return // a page of the group is still saving: the last one checks
	for(var/member in keys)
		var/datum/exterior_page_save/G = save_of(member)
		if(!G || page_by_key(member))
			continue
		var/list/framed /*: list(num) */ = frame_of_page(G.px, G.py)
		var/x0 = origin + framed[2] * page_size
		var/y0 = origin + framed[3] * page_size
		var/alist/solid = alist()
		for(var/cell, made in generated_cells(G.px, G.py, G.deck, G.seed))
			if(made && made != /turf/space)
				solid[cell] = made
		var/list/rows /*: list(num|text|path|list(num|text|path)|null) */ = G.cells
		for(var/i in 1 to length(rows) step EXTERIOR_SAVE_STRIDE)
			solid[rows[i]] = rows[i + 1] == /turf/space ? null : rows[i + 1]
		var/found = null
		for(var/cell in solid)
			if(!solid[cell])
				continue
			var/dx = (cell - 1) % page_size
			var/dy = round((cell - 1) / page_size)
			if(dx && dy && dx < page_size - 1 && dy < page_size - 1)
				continue
			for(var/list/offset /*: list(num) */ as anything in list(list(-1, 0), list(1, 0), list(0, -1), list(0, 1)))
				var/nx = dx + offset[1]
				var/ny = dy + offset[2]
				if(nx >= 0 && ny >= 0 && nx < page_size && ny < page_size)
					continue // inside the page
				var/turf/far = owner_turf(x0 + nx, y0 + ny, G.deck, framed[1])
				if(!far || istype(far, /turf/space))
					continue
				var/datum/exterior_page/F = page_on(far)
				if(F && (F.key in keys))
					continue
				found = "its cell [cell] ([solid[cell]]) and [far.type] at canonical [cell_text(list(x0 + nx, y0 + ny, G.deck, framed[1]))] ([F ? "page [F.key]" : "the deck"])"
				break
			if(found)
				break
		if(!found)
			continue
		GLOB.exterior_mid_save_joins++
		.++
		log_mapping("exterior: page [member] was joined across a seam while it was saved: [found]; it is restored at once (mid-save join [GLOB.exterior_mid_save_joins])")
		request_page(G.px, G.py, "joined across a seam while it was saved", G.deck)

/// Page P's cells are saved: its slot goes back to the allocator (anything that reached it after its cell was saved is set aside first), the page
/// leaves the route, and a save that holds nothing is dropped (the page regenerates). Once its whole group is saved, the physical links at the
/// group's edge are cut. A move kept for the page, or a request that came while it was saved, takes it back at once; a refused page is asked
/// for again.
/datum/exterior_route/proc/save_done(datum/exterior_page/P) as null
	var/datum/exterior_page_save/S = save_of(P.key)
	P.work_phase = 0
	var/key = P.key
	var/page_x = P.px
	var/page_y = P.py
	var/deck = P.deck
	var/why = P.work_why
	var/wanted = P.wanted_back
	var/work_ms = P.work_ms
	var/work_slices = P.work_slices
	var/work_slice_max = P.work_slice_max
	var/list/group_keys /*: list(text) */ = S?.group || list(key)
	var/datum/backing_lease/lease = P.lease
	var/where = "z[lease.z] slot [lease.slot] incarnation [lease.incarnation]"
	var/late = 0
	if(!release_page(P, FALSE, "saved: [why]"))
		// Something reached the slot after its cell was saved (put there without a step, or onto the ring): it is set aside too.
		for(var/turf/T as anything in block(lease.x, lease.y, lease.z, lease.x + lease.span - 1, lease.y + lease.span - 1, lease.z))
			var/cell = cell_index(P, T)
			FOR_CONTENTS(var/atom/movable/AM as anything, T)
				if(!page_content(AM) || AM.loc != T)
					continue
				if(!cell)
					var/list/c /*: list(num) */ = canonical_of(T)
					var/turf/owner = c ? owner_turf(c[1], c[2], c[3], c[4]) : null
					if(owner)
						AM.forceMove(owner) // on the ring: its cell is someone else's now
						continue
					cell = 1
				if(S)
					set_aside(P, S, AM, cell)
					late++
		if(!release_page(P, FALSE, "saved: [why], [late] late movable(s) set aside"))
			if(length(SSmapping.backing_protected_in(lease)))
				// Never: a protected mob is not set aside. The page comes back in place from what was saved (alone).
				log_mapping("exterior: WARNING page [key] could not be released after its save (a protected mob reached it): it is restored in place")
				if(S)
					S.group = null
					S.air = null
				P.state = EXTERIOR_PAGE_RESTORING
				P.work_phase = EXTERIOR_WORK_SEED
				P.work_index = 1
				drive_work(P)
				return
			log_mapping("exterior: WARNING page [key]'s slot still held something after its save: released forced (deleting it)")
			release_page(P, TRUE, "saved: [why], forced")
	GLOB.exterior_pages_evicted++
	GLOB.exterior_save_ms += work_ms
	if(S)
		S.air = null
		S.complete = TRUE
	if(S && !S.changed && !length(S.parked) && !length(S.turf_timers))
		rel_remove(src, nameof(saves), S)
		LAZYREMOVE(save_handles, key)
		log_mapping("exterior: page [key] left residency untouched ([why]): nothing saved, it regenerates from its seed; [where] released; [round(work_ms, 0.01)] ms in [work_slices] slice(s) (longest [round(work_slice_max, 0.01)] ms); [GLOB.exterior_pages_evicted] eviction(s)")
		S = null
		if(disk_root)
			disk_forget(key, "the page left untouched") // a file of an earlier save of it is stale
	else if(S)
		STAMP(S, saved_at, FALSE)
		S.bytes = length(json_encode(S.cells || list()))
		GLOB.exterior_pages_saved++
		GLOB.exterior_saved_cells += S.changed
		GLOB.exterior_saved_bytes += S.bytes
		log_mapping("exterior: page [key] saved ([why]): [S.changed] changed cell(s) ([S.bytes] bytes), [length(S.parked)] movable(s) set aside[late ? " ([late] late)" : ""], [S.timers] timer(s) paused; [where] released; [round(work_ms, 0.01)] ms in [work_slices] slice(s) (longest [round(work_slice_max, 0.01)] ms); [length(saves)] saved page(s), [GLOB.exterior_pages_saved] save(s), [GLOB.exterior_pages_evicted] eviction(s)")
		if(disk_root)
			disk_write(S)
	cut_group_links(group_keys, key)
	check_mid_save_joins(group_keys)
	var/back = wanted
	if(!back)
		for(var/list/row as anything in pending)
			if(row[5] == key)
				back = "a kept move"
				break
	if(back)
		log_mapping("exterior: page [key] is wanted back ([back]) as its save ends: it is restored at once")
		request_page(page_x, page_y, back, deck)
	after_unique(src, 0, PROC_REF(retry_refused))

/// Cuts the physical links (physical_links: buckles, pulls, grabs, orbits) between what the group of page `key` set aside and anything outside
/// it (on another page, the deck, elsewhere), once every save of the group is done: what was saved together comes back linked, what was not is
/// let go cleanly (logged, counted). Returns how many it cut.
/datum/exterior_route/proc/cut_group_links(list/keys /*: list(text) */, key as text) as num
	. = 0
	var/list/inside /*: list(/atom/movable = num) */ = list()
	for(var/member in keys)
		var/datum/exterior_page_save/G = save_of(member)
		if(!G)
			continue // it saved nothing
		if(!G.complete)
			return // a page of the group is still saving: the last one cuts
		for(var/atom/movable/AM as anything in G.parked)
			var/list/open /*: list(/atom/movable) */ = list(AM)
			while(length(open))
				var/atom/movable/X = open[length(open)]
				open.len--
				inside[X] = TRUE
				FOR_CONTENTS(var/atom/movable/inner as anything, X)
					open += inner
	for(var/atom/movable/X as anything in inside)
		if(!X.rx?.link_ends)
			continue
		for(var/link_key in physical_links)
			for(var/datum/other as anything in link_list(X, link_key))
				if(inside[other])
					continue
				if(link_break(X, link_key, other))
					.++
					GLOB.exterior_links_cut++
					log_mapping("exterior: cut the [link_key] link of [global.log_info_line(X)] to [isatom(other) ? global.log_info_line(other) : "[other.type]"]: it was saved with page [key][length(keys) > 1 ? "'s group" : ""], the other end was not; link cut [GLOB.exterior_links_cut]")

/// One slice of page P's restore: its seed's cells (EXTERIOR_WORK_SEED), its recorded cells (EXTERIOR_WORK_CELLS), its movables onto their
/// cells, still paused (EXTERIOR_WORK_MOVABLES); slice_cells a slice and never past EXTERIOR_SLICE_MS. TRUE while work is left. The air, the
/// pause and residency come at the end, with the rest of its group (restore_done()).
/datum/exterior_route/proc/restore_step(datum/exterior_page/P) as num
	var/datum/exterior_page_save/S = save_of(P.key)
	var/started = TICK_USAGE
	switch(P.work_phase)
		if(EXTERIOR_WORK_LOAD)
			// A save read from its file: its movables are made from their records first (mapping_exterior_disk.dm), each set aside and paused at once.
			var/list/rows /*: list(list(json)) */ = S?.load_rows
			var/last = min(length(rows), P.work_index + slice_cells - 1)
			for(var/i in P.work_index to last)
				P.work_index = i + 1
				disk_materialize(P, S, rows[i])
				if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
					break
			if(P.work_index <= length(rows))
				return TRUE
			if(S)
				S.load_rows = null
			P.work_phase = EXTERIOR_WORK_SEED
			P.work_index = 1
			return TRUE
		if(EXTERIOR_WORK_SEED)
			var/total = page_size * page_size
			if(length(P.generated))
				var/last = min(total, P.work_index + slice_cells * 4 - 1)
				for(var/cell in P.work_index to last)
					P.work_index = cell + 1
					var/made = P.generated[cell]
					if(!made)
						continue
					var/turf/T = cell_turf(P, cell)
					if(T.type != made)
						T.ChangeTurf(made)
					if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
						break
				if(P.work_index <= total)
					return TRUE
			P.work_phase = EXTERIOR_WORK_CELLS
			P.work_index = 1
			return TRUE
		if(EXTERIOR_WORK_CELLS)
			var/list/rows /*: list(num|text|path|list(num|text|path)|null) */ = S?.cells
			var/last = min(length(rows), P.work_index + slice_cells * EXTERIOR_SAVE_STRIDE - 1)
			for(var/i in P.work_index to last step EXTERIOR_SAVE_STRIDE)
				var/cell_started = TICK_USAGE
				restore_cell(P, rows, i)
				P.work_index = i + EXTERIOR_SAVE_STRIDE
				var/cell_ms = TICK_USAGE_TO_MS(cell_started)
				if(cell_ms >= EXTERIOR_SLOW_CELL_MS)
					log_mapping("exterior: SLOW cell [rows[i]] of page [P.key] took [round(cell_ms, 0.01)] ms to restore (it is [rows[i + 1]])")
				if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
					break
			if(P.work_index <= length(rows))
				return TRUE
			P.work_phase = EXTERIOR_WORK_MOVABLES
			P.work_index = 1
			return TRUE
		if(EXTERIOR_WORK_MOVABLES)
			// Three passes over what was set aside: things, then mobs that pull nothing, then pullers. A mob put back beside a thing still out of the
			// world lets go of it (its Moved() drops a pull whose other end is nowhere), so what it holds or pulls is placed first.
			var/list/parked /*: list(/atom/movable) */ = S?.parked
			var/count = length(parked)
			var/total = count * 3
			var/last = min(total, P.work_index + slice_cells - 1)
			for(var/i in P.work_index to last)
				P.work_index = i + 1
				var/atom/movable/AM = parked[(i - 1) % count + 1]
				if(QDELETED(AM) || restore_pass(AM) != round((i - 1) / count) + 1)
					continue
				var/parked_h = handle_of(AM)
				var/cell = S.parked_cells?[parked_h]
				if(!cell)
					log_mapping("exterior: WARNING [global.log_info_line(AM)] was set aside from page [P.key] with no cell: put on its first cell")
					cell = 1
				AM.forceMove(cell_turf(P, cell)) // still paused: everything of the page is in place before anything of it runs
				var/home = S.parked_homes?[parked_h]
				if(!isnull(home))
					restore_home(P, AM, home, cell)
				if(istype(AM, /obj/effect/shuttle_landmark))
					var/obj/effect/shuttle_landmark/mark = AM
					mark.landed_again() // its landing area is read again where it stands
				if(TICK_USAGE_TO_MS(started) >= EXTERIOR_SLICE_MS)
					break
			return P.work_index <= total
	return FALSE

/// Which pass of a restore puts AM back (restore_step()): 1 a thing, 2 a mob that pulls nothing, 3 a mob that pulls something.
/datum/exterior_route/proc/restore_pass(atom/movable/AM) as num
	if(!ismob(AM))
		return 1
	return link_get(AM, LK_PULLING) ? 3 : 2

/// Restores the recorded cell at position `i` of `rows` onto page P's slot: its turf, area (the same instance, else its type's) and fields. Its
/// air comes with the rest of the page's at the end (apply_air()).
/datum/exterior_route/proc/restore_cell(datum/exterior_page/P, list/rows /*: list(num|text|path|list(num|text|path)|null) */, i as num) as null
	var/cell = rows[i]
	var/turf/T = cell_turf(P, cell)
	var/made = rows[i + 1]
	if(T.type != made)
		T = T.ChangeTurf(made)
	var/area_h = rows[i + 2]
	var/area_type = rows[i + 3]
	if(area_h || area_type)
		var/area/A = area_h ? handle_get(area_h) : null
		if(!istype(A))
			A = GLOB.areas_by_type[area_type]
			if(area_h)
				log_mapping("exterior: page [P.key] cell [cell]'s saved area (a [area_type]) is gone: [istype(A) ? "put in the area of that type" : "left in vacuum's area"]")
		if(istype(A))
			ChangeArea(T, A)
	apply_turf_fields(T, rows[i + 6])

/// Writes the air page P's save recorded onto its cells, all in one step (a room comes back whole, never half filled beside vacuum).
/datum/exterior_route/proc/apply_air(datum/exterior_page/P, datum/exterior_page_save/S) as num
	. = 0
	var/list/rows /*: list(num|text|path|list(num|text|path)|null) */ = S?.cells
	for(var/i in 1 to length(rows) step EXTERIOR_SAVE_STRIDE)
		var/list/gas /*: list(num|text|path) */ = rows[i + 4]
		if(!length(gas))
			continue
		var/turf/open/O = cell_turf(P, rows[i])
		if(!istype(O))
			continue
		var/datum/gas_mixture/air = O.turf_air()
		if(!air)
			continue
		air.clear()
		for(var/g in 1 to length(gas) step 2)
			air.set_moles(gas[g], gas[g + 1])
		heat_set(air, rows[i + 5], HEAT_SOURCE_OTHER)
		O.air_update_turf(TRUE, FALSE)
		.++

/// Page P's restore (or regeneration) placed everything: it waits for the rest of its joined group, and every group whose pages are all placed
/// becomes resident (settle_groups()).
/datum/exterior_route/proc/restore_done(datum/exterior_page/P) as null
	P.work_phase = EXTERIOR_WORK_GROUP_WAIT
	var/datum/exterior_page_save/S = save_of(P.key)
	if(length(S?.group) > 1 && !restore_group(P))
		log_mapping("exterior: page [P.key] is placed and waits for its joined page(s) [english_list(S.group - P.key)] to become resident with them")
	settle_groups()

/// The pages of page P's joined group (P included) when every one of them is placed and waiting (EXTERIOR_WORK_GROUP_WAIT), else null. A member
/// that left no save and is not here (it saved nothing), or is already resident, is no part of the wait.
/datum/exterior_route/proc/restore_group(datum/exterior_page/P) as /list /*returns: list(/datum/exterior_page)*/
	var/datum/exterior_page_save/S = save_of(P.key)
	var/list/keys /*: list(text) */ = S?.group || list(P.key)
	. = list()
	var/list/members /*: list(/datum/exterior_page) */ = .
	for(var/key in keys)
		var/datum/exterior_page/M = page_by_key(key)
		if(!M)
			if(save_of(key) || (disk_root && disk_has(key)))
				return null
			continue
		if(M.state == EXTERIOR_PAGE_RESIDENT)
			continue
		if(M.state != EXTERIOR_PAGE_RESTORING || M.work_phase != EXTERIOR_WORK_GROUP_WAIT)
			return null
		members += M

/// Every group whose pages are all placed becomes resident, each group in one step: the air of all of them, their movables let go, the pages
/// resident, then the frames, seams and starlight published. Returns how many pages became resident.
/datum/exterior_route/proc/settle_groups() as num
	. = 0
	for(var/datum/exterior_page/W as anything in pages?.Copy())
		if(W.state != EXTERIOR_PAGE_RESTORING || W.work_phase != EXTERIOR_WORK_GROUP_WAIT)
			continue
		var/list/members /*: list(/datum/exterior_page) */ = restore_group(W)
		if(!length(members))
			continue
		for(var/datum/exterior_page/M as anything in members)
			finish_restore(M)
			.++
		for(var/datum/exterior_page/M as anything in members)
			pages_changed(M)
	if(. && length(pending))
		after(src, 0, PROC_REF(resume_pending))

/// Page M becomes resident: its air, its movables' pause and world-clock holds released, its save consumed, the counters and the log line.
/datum/exterior_route/proc/finish_restore(datum/exterior_page/M) as null
	var/datum/exterior_page_save/S = save_of(M.key)
	M.work_phase = 0
	M.state = EXTERIOR_PAGE_RESIDENT
	M.idle_since = 0
	STAMP(M, needed_at, FALSE)
	GLOB.exterior_pages_admitted++
	GLOB.exterior_restore_ms += M.work_ms
	if(!S)
		GLOB.exterior_pages_regenerated++
		log_mapping("exterior: page [M.key] made from its seed ([M.work_why]): [length(M.generated)] cell(s); [round(M.work_ms, 0.01)] ms in [M.work_slices] slice(s); [GLOB.exterior_pages_regenerated] regeneration(s)")
		return
	var/aired = apply_air(M, S)
	for(var/cell in S.turf_timers)
		var/turf/T = cell_turf(M, cell)
		var/list/rows /*: list(list(num|text|path|list(json|path)|null)) */ = S.turf_timers[cell]
		var/armed = rearm_timers(T, rows)
		log_mapping("exterior: [armed] of [length(rows)] carried timer(s) re-armed on [T.type] of cell [cell] of page [M.key]")
	for(var/atom/movable/AM as anything in S.parked)
		M.work_resumed += resume_tree(AM, M)
	if(disk_root)
		disk_forget(M.key, "restored: what it held is in the world again") // no second copy of anything (a crash loses it with the rest of the world)
	GLOB.exterior_pages_restored++
	log_mapping("exterior: page [M.key] restored ([M.work_why]): [S.changed] cell(s) ([aired] with air), [length(S.parked)] movable(s), [M.work_resumed] paused holder(s) resumed, [M.work_delivered] world-clock call(s) delivered, saved [round(ELAPSED(S, saved_at, FALSE) / 10, 0.1)] s ago, at z[M.lease.z] slot [M.lease.slot] incarnation [M.lease.incarnation]; [round(M.work_ms, 0.01)] ms in [M.work_slices] slice(s) (longest [round(M.work_slice_max, 0.01)] ms); [GLOB.exterior_pages_restored] restore(s)")
	rel_remove(src, nameof(saves), S) // owned: it ends here, its movables back in the world
	LAZYREMOVE(save_handles, M.key)

/// Deletes save S and what it set aside (a stopped route; a page saved twice). Protected mobs are never set aside, so none is here.
/datum/exterior_route/proc/discard_save(datum/exterior_page_save/S, why as text) as null
	var/deleted = 0
	for(var/atom/movable/AM as anything in S.parked?.Copy())
		deleted++
		resume_tree(AM) // the holds go with it (a held world-clock call finds its owner gone and is dropped)
		destroyed(AM, cause = "its saved exterior page was discarded")
	log_mapping("exterior: discarded the save of page [S.key] ([why]): [S.changed] cell(s), [deleted] movable(s) deleted")
	LAZYREMOVE(save_handles, S.key)
	rel_remove(src, nameof(saves), S)

/// Records one step of streaming work that cost `ms` of tick time (slice_samples): `kind` 1 a save slice, 2 a restore slice, 3 a residency
/// sweep slice, 4 a rim slice, 5 a page request (what it cost its caller's step). The last EXTERIOR_SLICE_SAMPLES are kept. `units`: the units
/// of work the slice did, when it counts them (0: not counted); a one-unit slice of EXTERIOR_STALL_STEP_MS or more is a machine stall (logged,
/// counted in exterior_one_unit_stalls) and stays out of exterior_step_max_ms, the longest step the streaming work itself made.
/datum/exterior_route/proc/note_slice(ms as num, kind as num, units = 0 as num) as null
	if(!slice_samples)
		slice_samples = list()
	slice_samples.Add(TIME_NOW(TRUE, src), ms, kind)
	if(length(slice_samples) > EXTERIOR_SLICE_SAMPLES * 3)
		slice_samples.Cut(1, 4)
	if(units == 1 && ms >= EXTERIOR_STALL_STEP_MS)
		GLOB.exterior_one_unit_stalls++
		GLOB.exterior_one_unit_stall_max_ms = max(GLOB.exterior_one_unit_stall_max_ms, ms)
		log_mapping("exterior: a streaming slice (kind [kind]) did one unit of work in [round(ms, 0.01)] ms: the machine held the tick; one-unit stall [GLOB.exterior_one_unit_stalls] of the round")
		return
	GLOB.exterior_step_max_ms = max(GLOB.exterior_step_max_ms, ms)

/// Tracing of the streaming path (continuous_space.md step 5 (g): two test worlds stopped logging for minutes right after a page began to leave
/// residency, cause not found). A breadcrumb line is written before each step that calls into verdigris (the seam publish, the air links, a
/// cell's air read) or walks a page in one step (a save or restore slice, a lease, an admission, a rim or sweep slice), so a world that freezes
/// inside one names it as its last line; trace_end() writes the step again only when it took EXTERIOR_SLOW_STEP_MS or more. Returns the start.
/datum/exterior_route/proc/trace_begin(what as text) as num
	GLOB.exterior_trace_steps++
	// The breadcrumb's number leads the line (byond_string_stall.md: many lines of one constant prefix and a number, kept, can hold a tick).
	log_mapping("[num2text(GLOB.exterior_trace_steps, 16)] exterior trace >> [what] (world.time [world.time], tick [round(world.tick_usage, 0.1)]%)")
	return TICK_USAGE

/// The step trace_begin() named ended: logged again when it was slow.
/datum/exterior_route/proc/trace_end(what as text, started as num) as null
	var/ms = TICK_USAGE_TO_MS(started)
	if(ms >= EXTERIOR_SLOW_STEP_MS)
		log_mapping("exterior: trace << [what]: [round(ms, 0.01)] ms")

/// The slice costs recorded (slice_samples) of `kind` (note_slice(): 1 saves, 2 restores, 3 sweeps, 5 requests), as list(count, p50, p90, p99,
/// max, the most one tick paid) in ms: the tick-impact distribution.
/datum/exterior_route/proc/slice_distribution(kind as num) as /list /*returns: list(num)*/
	var/list/ms /*: list(num) */ = list()
	var/alist/by_tick = alist()
	for(var/i in 1 to length(slice_samples) step 3)
		if(slice_samples[i + 2] != kind)
			continue
		ms += slice_samples[i + 1]
		by_tick[slice_samples[i]] = (by_tick[slice_samples[i]] || 0) + slice_samples[i + 1]
	var/worst_tick = 0
	for(var/at in by_tick)
		worst_tick = max(worst_tick, by_tick[at])
	var/n = length(ms)
	if(!n)
		return list(0, 0, 0, 0, 0, 0)
	ms = sortList(ms, GLOBAL_PROC_REF(cmp_numeric_asc))
	return list(n, ms[max(1, round(n * 0.5))], ms[max(1, round(n * 0.9))], ms[max(1, round(n * 0.99))], ms[n], worst_tick)

/// The streaming counters, one line (the spatial census and the route's stop line read it).
/proc/exterior_streaming_summary() as text
	var/datum/exterior_route/R = SSmapping?.exterior_route
	return "[R ? length(R.pages) : 0] resident page(s), [R ? length(R.saves) : 0] saved; admitted [GLOB.exterior_pages_admitted], evicted [GLOB.exterior_pages_evicted] ([GLOB.exterior_group_evictions] joined group(s)), saved [GLOB.exterior_pages_saved], restored [GLOB.exterior_pages_restored], regenerated [GLOB.exterior_pages_regenerated], eviction refusals [GLOB.exterior_evict_refusals], budget refusals [GLOB.exterior_budget_refusals] (retried [GLOB.exterior_budget_retries]), coordinate refusals [GLOB.exterior_coord_refusals], back-pressure refusals [GLOB.exterior_disk_backpressure], faults [GLOB.exterior_work_faults]; [GLOB.exterior_parked] movable(s) set aside, [GLOB.exterior_links_cut] link(s) cut, [GLOB.exterior_world_timers_delivered] world-clock call(s) held and delivered, [GLOB.exterior_saved_cells] cell(s) and [GLOB.exterior_saved_bytes] bytes saved; [round(GLOB.exterior_save_ms, 0.01)] ms saving, [round(GLOB.exterior_restore_ms, 0.01)] ms restoring, longest slice [round(GLOB.exterior_slice_max_ms, 0.01)] ms"
