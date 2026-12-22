// What a teardown's ChangeTurf() costs per turf, by stage (turf_changing.dm, GLOB.turf_move_stage_ms): a generated station's
// kinds of turf (walls, reinforced walls, tiled floors, airless floors) in a station area on a level made for the test are reset to
// space the way a retired level's teardown does it (expedition_controller.dm wipe_slice(): slices of WIPE_Z_CHUNK turfs inside the
// turf edit batch, ChangeTurf() then ChangeArea() per turf, the batch's flush at the slice's end). The stage table is the evidence of
// where the per-turf time goes; doc/rewrite/proposals/generated_station_regions.md phase 4.

/// Side of the square fixture, in turfs.
#define TURF_COST_SIDE 24
/// Turfs per slice, as the teardown's wipe_next() chunk.
#define TURF_COST_SLICE 64

/datum/unit_test/turf_change_to_space_cost

/datum/unit_test/turf_change_to_space_cost/Run()
	var/z = world.increment_max_z()
	var/area/generated_station/maintenance/station_area = generated_station_create_area(/area/generated_station/maintenance)
	var/area/space/space_area = generated_station_space_area()
	var/list/turfs /*: list(/turf) */ = list()
	var/list/kinds /*: list(path) */ = list()
	for(var/y in 20 to 20 + TURF_COST_SIDE - 1)
		for(var/x in 20 to 20 + TURF_COST_SIDE - 1)
			var/turf/T = locate(x, y, z)
			var/edge = x == 20 || y == 20 || x == 20 + TURF_COST_SIDE - 1 || y == 20 + TURF_COST_SIDE - 1
			var/kind /*: path /turf */
			if(edge)
				kind = /turf/simulated/wall/r_wall
			else if(!((x - 20) % 6) || !((y - 20) % 6))
				kind = /turf/simulated/wall
			else if(x >= 20 + TURF_COST_SIDE - 6)
				kind = /turf/simulated/floor/airless
			else
				kind = /turf/simulated/floor/tiled
			T = T.ChangeTurf(kind, tell_universe = FALSE)
			ChangeArea(T, station_area)
			turfs += T
			kinds += kind
	// The station stands for a while before its release: its first draws, air and lighting settle.
	sleep(2 SECONDS)

	var/list/stage_before = GLOB.turf_move_stage_ms.Copy()
	var/list/phases_before = turf_destroy_phases()
	var/list/destroys_before = destroy_census()
	var/list/flush_before = GLOB.turf_move_flush_ms.Copy()
	var/postcondition_before = GLOB.lifecycle_postcondition_ms
	var/list/unbind_before = GLOB.turf_unbind_ms.Copy()
	var/new_before = GLOB.turf_move_new_ms
	var/asks_before = GLOB.adjacency_held_asks
	var/runs_before = GLOB.adjacency_held_runs
	var/list/kind_ms /*: list(path = num) */ = list()
	var/list/kind_count /*: list(path = num) */ = list()
	var/change_ms = 0
	var/area_ms = 0
	var/flush_ms = 0
	var/hold_ms = 0
	var/peak_ms = 0
	var/peak_where
	var/i = 1
	while(i <= length(turfs))
		var/last = min(length(turfs), i + TURF_COST_SLICE - 1)
		GLOB.turf_move_open = TRUE
		adjacency_hold_begin()
		for(var/n in i to last)
			var/turf/T = turfs[n]
			var/kind = kinds[n]
			var/before = TICK_USAGE_REAL
			T = T.ChangeTurf(/turf/space, tell_universe = FALSE)
			var/ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - before)
			change_ms += ms
			kind_ms[kind] += ms
			kind_count[kind] += 1
			if(ms > peak_ms)
				peak_ms = ms
				peak_where = "[kind] at ([T.x],[T.y])"
			before = TICK_USAGE_REAL
			ChangeArea(T, space_area)
			area_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - before)
		var/hold_started = TICK_USAGE_REAL
		TEST_ASSERT(adjacency_hold_drain(FALSE, log_drain = FALSE), "the slice's hold drains in one call")
		hold_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - hold_started)
		var/flush_started = TICK_USAGE_REAL
		turf_move_finish()
		flush_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - flush_started)
		if(i == 1)
			check_joins_settled(turfs, last + 1)
		i = last + 1
		sleep(world.tick_lag)

	var/list/by_kind /*: list(text) */ = list()
	for(var/kind in kind_ms)
		by_kind += "[kind] [kind_count[kind]] turfs [round(kind_ms[kind], 0.1)] ms ([round(kind_ms[kind] / kind_count[kind], 0.01)] a turf)"
	report_cost("TURF_CHANGE_COST: [length(turfs)] turfs to space: ChangeTurf [round(change_ms, 0.1)] ms ([round(change_ms / length(turfs), 0.01)] a turf; new turf [round(GLOB.turf_move_new_ms - new_before, 0.1)]), ChangeArea [round(area_ms, 0.1)] ms, edit batch flush [round(flush_ms, 0.1)] ms; costliest [round(peak_ms, 0.01)] ms, [peak_where]")
	report_cost("TURF_CHANGE_COST: by kind: [jointext(by_kind, "; ")]")
	report_cost("TURF_CHANGE_COST: stages, ms: [turf_move_stage_text(stage_before)]")
	var/list/phases_now = turf_destroy_phases()
	var/list/phase_parts /*: list(text) */ = list()
	for(var/phase in 1 to LIFECYCLE_PHASE_COUNT)
		var/phase_ms = phases_now[phase] - phases_before[phase]
		if(phase_ms >= 0.5)
			phase_parts += "[LIFECYCLE_PHASE_NAME(phase)] [round(phase_ms, 0.1)]"
	report_cost("TURF_CHANGE_COST: the old turfs' destroys ([phases_now[LIFECYCLE_PHASE_COUNT + 1] - phases_before[LIFECYCLE_PHASE_COUNT + 1]]), ms by phase: [jointext(phase_parts, ", ")]; the postcondition (test builds' leak check, outside the phases) [round(GLOB.lifecycle_postcondition_ms - postcondition_before, 0.1)] ms")
	var/list/destroys_now = destroy_census()
	var/list/grown /*: list(path = num) */ = list()
	for(var/path in destroys_now)
		var/list/was = destroys_before[path]
		var/list/is = destroys_now[path]
		if(is[1] > (was ? was[1] : 0))
			grown[path] = is[2] - (was ? was[2] : 0)
	var/list/destroy_parts /*: list(text) */ = list()
	while(length(grown) && length(destroy_parts) < 10)
		var/best
		for(var/path in grown)
			if(isnull(best) || grown[path] > grown[best])
				best = path
		var/list/was_best = destroys_before[best]
		var/list/is_best = destroys_now[best]
		destroy_parts += "[best] x[is_best[1] - (was_best ? was_best[1] : 0)] [round(grown[best], 0.1)] ms"
		grown -= best
	report_cost("TURF_CHANGE_COST: what was destroyed during the reset, by type (count, ms in its destroy's phases): [jointext(destroy_parts, "; ")]")
	report_cost("TURF_CHANGE_COST: the edit batch flush by part: starlight [round(GLOB.turf_move_flush_ms["starlight"] - (flush_before["starlight"] || 0), 0.1)] ms, edge masks [round(GLOB.turf_move_flush_ms["edges"] - (flush_before["edges"] || 0), 0.1)] ms on [GLOB.turf_move_flush_ms["edge turfs"] - (flush_before["edge turfs"] || 0)] turfs")
	var/list/unbind_parts /*: list(text) */ = list()
	for(var/part in GLOB.turf_unbind_ms)
		unbind_parts += "[part] [round(GLOB.turf_unbind_ms[part] - (unbind_before[part] || 0), 0.1)]"
	report_cost("TURF_CHANGE_COST: the open turfs' unbind by part, ms: [jointext(unbind_parts, ", ")]")
	report_cost("TURF_CHANGE_COST: neighbour joins held per slice: [GLOB.adjacency_held_asks - asks_before] asked, [GLOB.adjacency_held_runs - runs_before] recomputed at the slices' ends in [round(hold_ms, 0.1)] ms")

	for(var/turf/T as anything in turfs)
		var/turf/now = locate(T.x, T.y, z)
		TEST_ASSERT(istype(now, /turf/space), "([now.x],[now.y]) is [now.type], not space, after the reset")
		TEST_ASSERT(now.loc == space_area, "([now.x],[now.y]) is still in [now.loc.type] after the reset")
	var/staged = 0
	for(var/stage in GLOB.turf_move_stage_ms)
		staged += GLOB.turf_move_stage_ms[stage] - (stage_before[stage] || 0)
	// Every stage of the call is charged (the wall override's plant sweep runs before it): their sum is the call's time, less the timing calls' own.
	TEST_ASSERT(staged > change_ms * 0.8 && staged < change_ms * 1.05, "the stages sum to [round(staged, 0.1)] ms of ChangeTurf's [round(change_ms, 0.1)] ms")
	spent(station_area)

/// Every type's destroys so far (the garbage items): type -> list(destroys, ms summed over its destroy's phases).
/datum/unit_test/turf_change_to_space_cost/proc/destroy_census() as /list
	. = list()
	var/list/items = garbage_items()
	for(var/path in items)
		var/datum/qdel_item/item = items[path]
		var/ms = 0
		for(var/phase in 1 to length(item.phase_ms))
			ms += item.phase_ms[phase] || 0
		.[path] = list(item.qdels, ms)

/// A cost line: the test log, and a file of its own (data/turf_change_cost.log) that a later world reusing the run's log directory does not
/// overwrite.
/datum/unit_test/turf_change_to_space_cost/proc/report_cost(line as text) as null
	log_test(line)
	text2file("[time_stamp()] [line]", "data/turf_change_cost.log")

/// The turfs the slice left (from `from` on) joined their neighbours from the hold's drain alone: recomputing each from scratch changes no
/// junction mask (an adjacency() entry's `into` var) and no icon_state.
/datum/unit_test/turf_change_to_space_cost/proc/check_joins_settled(list/turfs /*: list(/turf) */, from as num) as null
	var/checked = 0
	for(var/n in from to length(turfs))
		var/turf/T = turfs[n]
		if(!T.adj_handle)
			continue
		var/list/before /*: list(text) */ = list()
		var/datum/lifeform_plan/P = lifeform_plan_of(T)
		for(var/datum/centry/C as anything in P.adjacencies)
			var/datum/entry/E = C.item
			var/into = E.args["into"]
			before += "[into ? T.get_var_by_name(into) : null]"
		var/state_before = T.icon_state
		adjacency_refresh(T)
		var/k = 0
		for(var/datum/centry/C as anything in P.adjacencies)
			var/datum/entry/E = C.item
			var/into = E.args["into"]
			k++
			TEST_ASSERT_EQUAL("[into ? T.get_var_by_name(into) : null]", before[k], "[T.type] at ([T.x],[T.y]) joined differently after the hold than recomputed fresh ([E.args["kind"]].[into])")
		TEST_ASSERT_EQUAL(T.icon_state, state_before, "[T.type] at ([T.x],[T.y]) reads another icon_state recomputed fresh than after the hold")
		checked++
	TEST_ASSERT(checked > 0, "no member of the adjacency index was left after the first slice to compare")

/// Side of each fixture of the carried-flush comparison, in turfs, and the turfs per slice (the teardown's slices on RustyDream change one to three).
#define TURF_CARRY_SIDE 14
#define TURF_CARRY_SLICE 2

// The teardown of a level nobody is on carries each slice's neighbourhood work (starlight of the ring of each changed turf, queued edge masks) to
// the end and runs it once (expedition_controller.dm wipe_slice(), turf_move_finish_carry(), turf_move_flush_carried()). Two identical stations on
// one level are reset to space in slices of two turfs, one flushed per slice as before, the other carried: every turf around and in them ends
// identical (type, icon_state, underlays, glow range, light source), the carried one reads its final layout (a fresh starlight pass changes
// nothing), and the costs of both are reported.
/datum/unit_test/turf_change_carried_flush_matches

/datum/unit_test/turf_change_carried_flush_matches/Run()
	var/z = world.increment_max_z()
	var/area/generated_station/maintenance/station_area = generated_station_create_area(/area/generated_station/maintenance)
	var/area/space/space_area = generated_station_space_area()
	var/list/per_slice = build_station(z, 20, station_area)
	var/list/carried = build_station(z, 60, station_area)
	sleep(2 SECONDS)

	var/list/flush_before = GLOB.turf_move_flush_ms.Copy()
	var/per_slice_ms = reset(per_slice, space_area, null, null)
	var/per_slice_starlight = GLOB.turf_move_flush_ms["starlight"] - (flush_before["starlight"] || 0)
	var/per_slice_edges = GLOB.turf_move_flush_ms["edge turfs"] - (flush_before["edge turfs"] || 0)
	flush_before = GLOB.turf_move_flush_ms.Copy()
	var/list/changed /*: list(/turf = num) */ = list()
	var/list/edges /*: list(/turf/simulated = num) */ = list()
	var/carried_ms = reset(carried, space_area, changed, edges)
	var/list/seen /*: list(/turf = num) */ = list()
	var/flush_started = TICK_USAGE_REAL
	var/flush_calls = 0
	while(!turf_move_flush_carried(changed, edges, seen))
		flush_calls++
		TEST_ASSERT(flush_calls < 100000, "the carried flush ends")
	carried_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - flush_started)
	var/carried_starlight = GLOB.turf_move_flush_ms["starlight"] - (flush_before["starlight"] || 0)
	var/carried_edges = GLOB.turf_move_flush_ms["edge turfs"] - (flush_before["edge turfs"] || 0)
	var/line = "TURF_CARRIED_FLUSH: [length(per_slice)] turfs each, slices of [TURF_CARRY_SLICE]: flushed per slice [round(per_slice_ms, 0.1)] ms (starlight [round(per_slice_starlight, 0.1)] ms, [per_slice_edges] edge masks), carried [round(carried_ms, 0.1)] ms (starlight [round(carried_starlight, 0.1)] ms, [carried_edges] edge masks, [flush_calls + 1] flush calls)"
	log_test(line)
	text2file("[time_stamp()] [line]", "data/turf_change_cost.log") // as the cost test's lines: a later world reusing the log directory keeps it

	var/compared = 0
	for(var/dy in -1 to TURF_CARRY_SIDE)
		for(var/dx in -1 to TURF_CARRY_SIDE)
			var/turf/A = locate(20 + dx, 20 + dy, z)
			var/turf/B = locate(60 + dx, 20 + dy, z)
			TEST_ASSERT_EQUAL(turf_state(B), turf_state(A), "([B.x],[B.y]) after the carried flush against ([A.x],[A.y]) flushed per slice")
			compared++
	// The carried station reads its final layout: starlight and the white base taken again change nothing.
	for(var/dy in -1 to TURF_CARRY_SIDE)
		for(var/dx in -1 to TURF_CARRY_SIDE)
			var/turf/B = locate(60 + dx, 20 + dy, z)
			var/state = turf_state(B)
			if(istype(B, /turf/space))
				var/turf/space/vacuum = B
				vacuum.update_starlight()
			else
				B.client_glow_white()
			TEST_ASSERT_EQUAL(turf_state(B), state, "([B.x],[B.y]) changed when its starlight was taken again after the carried flush")
	TEST_ASSERT(compared == (TURF_CARRY_SIDE + 2) ** 2, "compared [compared] turfs")
	spent(station_area)

/// A station of TURF_CARRY_SIDE turfs a side at (x0, 20): reinforced walls around, walls every sixth row and column, tiled floor between.
/datum/unit_test/turf_change_carried_flush_matches/proc/build_station(z as num, x0 as num, area/station_area) as /list /*returns: list(/turf)*/
	. = list()
	for(var/y in 20 to 20 + TURF_CARRY_SIDE - 1)
		for(var/x in x0 to x0 + TURF_CARRY_SIDE - 1)
			var/turf/T = locate(x, y, z)
			var/kind /*: path /turf */ = /turf/simulated/floor/tiled
			if(x == x0 || y == 20 || x == x0 + TURF_CARRY_SIDE - 1 || y == 20 + TURF_CARRY_SIDE - 1)
				kind = /turf/simulated/wall/r_wall
			else if(!((x - x0) % 6) || !((y - 20) % 6))
				kind = /turf/simulated/wall
			T = T.ChangeTurf(kind, tell_universe = FALSE)
			ChangeArea(T, station_area)
			. += T

/// Resets `turfs` to space in slices of TURF_CARRY_SLICE inside the edit batch, the teardown's way: flushed per slice, or carried into `changed`
/// and `edges` when they are given. Returns the ms it took.
/datum/unit_test/turf_change_carried_flush_matches/proc/reset(list/turfs /*: list(/turf) */, area/space/space_area, list/changed /*: list(/turf = num)|null */, list/edges /*: list(/turf/simulated = num)|null */) as num
	var/started = TICK_USAGE_REAL
	var/i = 1
	while(i <= length(turfs))
		GLOB.turf_move_open = TRUE
		adjacency_hold_begin()
		for(var/n in i to min(length(turfs), i + TURF_CARRY_SLICE - 1))
			var/turf/T = turfs[n]
			T = T.ChangeTurf(/turf/space, tell_universe = FALSE)
			ChangeArea(T, space_area)
		adjacency_hold_drain(FALSE, log_drain = FALSE)
		if(changed)
			turf_move_finish_carry(changed, edges)
		else
			turf_move_finish()
		i += TURF_CARRY_SLICE
	return TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)

/// What the comparison reads of a turf: its type, icon_state, underlays, glow range and whether it holds a light source.
/datum/unit_test/turf_change_carried_flush_matches/proc/turf_state(turf/T) as text
	var/list/under /*: list(text) */ = list()
	for(var/mutable_appearance/U as anything in T.underlays)
		under += "[U.icon_state]@[U.plane]"
	return "[T.type] [T.icon_state] [jointext(under, ",")] glow [glow_of(T).range] light [T.light ? 1 : 0] [T.loc.type]"

#undef TURF_CARRY_SIDE
#undef TURF_CARRY_SLICE
#undef TURF_COST_SIDE
#undef TURF_COST_SLICE
