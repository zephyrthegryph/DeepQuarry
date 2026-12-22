// The exterior route under the live kernel (doc/rewrite/proposals/continuous_space.md step 5, "live-kernel measurement"): the kernel runs as on a
// server (real time, no test clock), the residency sweep and the save and restore jobs run as its work, and a mover registered as a player
// walks page to page through Move() one cell a tick, building a walled room with a crate on every fifth page on the way out, then walks back.
// Each phase is a window of the kernel's own tick record (Kernel.perf_tick_usage): ticks, p50 / p90 / p99 / max in ms. Then plateaus of
// resident pages (0, 16, 32, 48 vacuum pages, then the 48 with a room each) held long enough for the runner to sample the process's memory:
// DM cannot measure bytes, so each plateau logs an `S5C_LIVE plateau` line with its real time and the runner reads the host's memory around it.
//   python runtime/tools/bench_tick.py build; then the scenario with bench=exterior_stream (see the runner of the measurement)
// Pages go to files under data/test-runs/s5c_live_exterior/ (deleted before and after).

/// A route whose saved pages go to files (deleted by the scenario).
/datum/exterior_route/bench_live_disk
	disk_root = "data/test-runs/s5c_live_exterior/"

/datum/benchmark/exterior_stream
	id = "exterior_stream"
	description = "Exterior pages streamed under the live kernel: a mover walking page to page and building, and resident-page memory plateaus"

/// The kernel's tick record from absolute position `from` (Kernel.perf_samples_total) to now: list(ticks, p50, p90, p99, max) in ms.
/datum/benchmark/exterior_stream/proc/tick_stats(from as num) as /list /*returns: list(num)*/
	var/list/usage /*: list(num) */ = Kernel.perf_tick_usage
	var/start = Kernel.perf_index_of(from)
	var/list/ms /*: list(num) */ = list()
	for(var/i in start to length(usage))
		ms += usage[i] * world.tick_lag // percent of a tick of tick_lag ds: usage * tick_lag ms
	var/n = length(ms)
	if(!n)
		return list(0, 0, 0, 0, 0)
	ms = sortList(ms, GLOBAL_PROC_REF(cmp_numeric_asc))
	return list(n, ms[max(1, round(n * 0.5))], ms[max(1, round(n * 0.9))], ms[max(1, round(n * 0.99))], ms[n])

/datum/benchmark/exterior_stream/proc/report(phase as text, from as num, datum/exterior_route/R, extra = "" as text) as null
	var/list/s /*: list(num) */ = tick_stats(from)
	log_world("S5C_LIVE phase=[phase] ticks=[s[1]] p50_ms=[round(s[2], 0.01)] p90_ms=[round(s[3], 0.01)] p99_ms=[round(s[4], 0.01)] max_ms=[round(s[5], 0.01)] resident=[length(R.pages)] saves=[length(R.saves)] files=[length(R.disk_index)] saved=[GLOB.exterior_pages_saved] restored=[GLOB.exterior_pages_restored] refusals=[GLOB.exterior_refusals] slice_max_ms=[round(GLOB.exterior_slice_max_ms, 0.01)] maxz=[world.maxz] real=[REALTIMEOFDAY] [extra]")
	metric("[phase]_ticks", s[1], "ticks", "none", "count")
	metric("[phase]_p50_ms", s[2], "ms")
	metric("[phase]_p90_ms", s[3], "ms")
	metric("[phase]_p99_ms", s[4], "ms")
	metric("[phase]_max_ms", s[5], "ms")

/// Walls round a five by five room at canonical cx - 2.. cx + 2, cy .. cy + 4, floors inside, a crate in the middle (cells not resident skipped).
/datum/benchmark/exterior_stream/proc/build_room(datum/exterior_route/R, cx as num, cy as num) as num
	. = 0
	for(var/dx in -2 to 2)
		for(var/dy in 0 to 4)
			var/turf/T = R.owner_turf(cx + dx, cy + dy)
			if(!T)
				continue
			var/edge = abs(dx) == 2 || dy == 0 || dy == 4
			T.ChangeTurf(edge ? /turf/simulated/wall : /turf/simulated/floor)
			.++
	var/turf/middle = R.owner_turf(cx, cy + 2)
	if(middle)
		new /obj/structure/closet/crate(middle)

/// One leg: `cells` steps in `dir`, one a tick; a refused step (its page not resident) is tried again the next tick.
/datum/benchmark/exterior_stream/proc/travel_leg(datum/exterior_route/R, mob/living/M, dir as num, cells as num, build as num) as /list /*returns: list(num)*/
	var/moved = 0
	var/held = 0
	var/rooms = 0
	var/last_page = null
	var/deadline = REALTIMEOFDAY + 240 SECONDS
	while(moved < cells && REALTIMEOFDAY < deadline)
		stoplag()
		var/turf/before = get_turf(M)
		if(!step(M, dir) || get_turf(M) == before)
			held++
			continue
		moved++
		if(!build)
			continue
		var/list/c /*: list(num) */ = R.canonical_of(get_turf(M))
		if(!c || c[4] || R.anchor_owns(c[1], c[2]))
			continue
		var/page = R.page_coord(c[1])
		if(page != last_page && page % 5 == 0)
			last_page = page
			if(build_room(R, c[1], c[2] + 3))
				rooms++
	return list(moved, held, rooms)

/datum/benchmark/exterior_stream/Run()
	wait_for_assets()
	fdel("data/test-runs/s5c_live_exterior/")
	var/saved_leak_check = GLOB.lifecycle_leak_check
	GLOB.lifecycle_leak_check = 0 // as a server runs (shuttle_landing.dm)
	var/anchor = using_map.get_empty_zlevel()
	var/datum/exterior_route/R = SSmapping.start_exterior_route(/datum/exterior_route/bench_live_disk, FALSE, anchor, 23)
	if(!R)
		fail("the route did not start on z[anchor]")
		return
	var/pages = param("pages", 30)
	R.idle_grace = 5 SECONDS // pages behind the mover leave while it travels: the saves run as kernel work
	var/mob/living/carbon/human/M = new /mob/living/carbon/human(locate(10, 30, anchor))
	registry_join(REGISTRY_PLAYERS, M)
	log_world("S5C_LIVE start anchor=z[anchor] page_size=[R.page_size] origin=[R.origin] pages=[pages] tick_lag=[world.tick_lag] fps=[world.fps] real=[REALTIMEOFDAY]")

	// Baseline: the route live, the mover still on its deck.
	begin_window()
	var/from = Kernel.perf_samples_total + 1
	wait_seconds(param("baseline", 15))
	report("baseline", from, R)
	end_window("baseline")

	// Out: one cell a tick west, a room every fifth page.
	begin_window()
	from = Kernel.perf_samples_total + 1
	var/list/out /*: list(num) */ = travel_leg(R, M, WEST, pages * R.page_size, TRUE)
	report("travel_out", from, R, "moved=[out[1]] held=[out[2]] rooms=[out[3]]")
	end_window("travel_out")

	// Back: the built pages come back from their saves and files.
	begin_window()
	from = Kernel.perf_samples_total + 1
	var/list/back /*: list(num) */ = travel_leg(R, M, EAST, out[1], FALSE)
	report("travel_back", from, R, "moved=[back[1]] held=[back[2]]")
	end_window("travel_back")

	// Settle: the mover leaves (parked on its deck, out of the player registry, gone: a body drifting in vacuum would keep leasing pages
	// ahead of it), and every page leaves as it goes idle; the saves and the index run as kernel work.
	M.forceMove(locate(10, 30, anchor))
	registry_leave(REGISTRY_PLAYERS, M)
	qdel(M)
	from = Kernel.perf_samples_total + 1
	var/settle_until = REALTIMEOFDAY + param("settle", 40) SECONDS
	while(length(R.pages) && REALTIMEOFDAY < settle_until)
		stoplag()
	report("settle", from, R)

	// Plateaus of resident pages for the memory reading: nothing leaves (idle_grace long), one page leased a tick.
	R.idle_grace = 30 MINUTES
	R.resident_budget = 80
	var/plateau = param("plateau", 12)
	from = Kernel.perf_samples_total + 1
	wait_seconds(plateau)
	report("plateau_0", from, R, "plateau=[length(R.pages)]")
	var/leased = 0
	for(var/target in list(16, 32, 48))
		from = Kernel.perf_samples_total + 1
		while(leased < target)
			leased++
			R.request_page(leased, 20, "live measurement plateau")
			stoplag()
		wait_seconds(plateau)
		report("plateau_[target]", from, R, "plateau=[length(R.pages)]")
	var/built = 0
	from = Kernel.perf_samples_total + 1
	for(var/i in 1 to leased)
		var/datum/exterior_page/P = R.page_at(i, 20)
		if(!P)
			continue
		var/list/corner /*: list(num) */ = R.page_corner(P)
		if(build_room(R, corner[1] + 11, corner[2] + 9))
			built++
		stoplag()
	wait_seconds(plateau)
	report("plateau_48_built", from, R, "plateau=[length(R.pages)] built=[built]")

	SSmapping.stop_exterior_route(TRUE)
	fdel("data/test-runs/s5c_live_exterior/")
	GLOB.lifecycle_leak_check = saved_leak_check
	log_world("S5C_LIVE done real=[REALTIMEOFDAY]")
