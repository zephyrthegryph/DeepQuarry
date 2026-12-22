// Web-shuttle configuration sanity.

/datum/unit_test/arrivals_idle_automation_owned_by_shuttles

/datum/shuttle/autodock/ferry/arrivals/unit_test
	defer_initialisation = TRUE
	shuttle_area = list(/area)

/datum/unit_test/arrivals_idle_automation_owned_by_shuttles/Run()
	var/datum/shuttle/autodock/ferry/arrivals/shuttle = new /datum/shuttle/autodock/ferry/arrivals/unit_test("Unit Test Arrivals")
	TEST_ASSERT(shuttle.always_process, "arrivals shuttle does not request idle processing from SSshuttles")
	var/obj/machinery/computer/shuttle_control/arrivals/console = new(null)
	TEST_ASSERT(test_machine_idle(console), "arrivals console still polls an idle shuttle")
	qdel(console)
	qdel(shuttle, TRUE) // shuttles are kept for the round unless forced

/datum/unit_test/shuttle_active_set_is_event_driven

/datum/shuttle/unit_test_active_set
	shuttle_area = list(/area)
	defer_initialisation = TRUE

/datum/unit_test/shuttle_active_set_is_event_driven/Run()
	var/datum/shuttle/shuttle = new /datum/shuttle/unit_test_active_set
	// It has no landmark, so New() skipped registration and, with it, the step's gate (only a
	// registered shuttle runs it: an unregistered one is dropped by its creator). Register it by
	// hand, as the processing-set line below already does.
	shuttle.registered = TRUE
	shuttle.set_shuttle_flags(shuttle.shuttle_flags | SHUTTLE_FLAGS_PROCESS)
	rel_add(SSshuttles, nameof(SSshuttles.process_shuttles), shuttle)
	shuttle.set_process_state(IDLE_STATE)
	TEST_ASSERT(!shuttle.shuttle_working(), "idle shuttle declared as working")
	TEST_ASSERT(!shuttle.working, "idle shuttle held its step open")
	TEST_ASSERT(length(shuttle.rx?.every_parked), "idle shuttle's step is parked, holding no timer")
	shuttle.set_process_state(WAIT_LAUNCH)
	TEST_ASSERT(shuttle.working, "launching shuttle did not open its step")
	shuttle.set_process_state(IDLE_STATE)
	TEST_ASSERT(!shuttle.working, "settled shuttle did not close its step")
	qdel(shuttle, TRUE) // shuttles are kept for the round unless forced
//
// A web-shuttle destination whose map landmark doesn't exist (e.g. it lived on
// a z-level this map no longer loads) used to survive init with a null
// my_landmark; the autopilot would then long_jump(null, ...) and runtime every
// hop (shuttle.dm create_warning_effect/attempt_move null derefs). Destinations
// and autopaths are now pruned at build time — these tests pin that contract.
/datum/unit_test/web_shuttle_destinations_have_landmarks

/datum/unit_test/web_shuttle_destinations_have_landmarks/Run()
	var/webs = 0
	for(var/name in SSshuttles.shuttles)
		var/datum/shuttle/S = SSshuttles.shuttles[name]
		if(!istype(S, /datum/shuttle/autodock/web_shuttle))
			continue
		var/datum/shuttle/autodock/web_shuttle/WS = S
		if(!WS.web_master)
			continue
		webs++
		for(var/datum/shuttle_destination/D in WS.web_master.destinations)
			TEST_ASSERT_NOTNULL(D.my_landmark(), "web shuttle '[name]' kept destination '[D.name]' ([D.type]) with no landmark — should have been pruned")
			// Every surviving route must connect two surviving destinations.
			for(var/datum/shuttle_route/R in D.routes)
				TEST_ASSERT_NOTNULL(R.start(), "route on '[D.name]' has a null start")
				TEST_ASSERT_NOTNULL(R.end(), "route on '[D.name]' has a null end")
				TEST_ASSERT(R.start().my_landmark() && R.end().my_landmark(), "web shuttle '[name]' route [R.start().name] <-> [R.end().name] touches a landmark-less destination")
		// Autopaths must only reference destinations that survived the prune.
		for(var/datum/shuttle_autopath/P in WS.web_master.autopaths)
			TEST_ASSERT_NOTNULL(WS.web_master.get_destination_by_type(P.start), "web shuttle '[name]' autopath [P.type] starts at a pruned destination")
			for(var/node_type in P.path_nodes)
				TEST_ASSERT_NOTNULL(WS.web_master.get_destination_by_type(node_type), "web shuttle '[name]' autopath [P.type] routes through pruned destination [node_type]")
	log_test("Checked [webs] web shuttles for landmark-less destinations/autopaths.")

// The jump procs themselves must refuse null landmarks instead of runtiming —
// the last line of defence if config pruning ever regresses.
/datum/unit_test/shuttle_jump_refuses_null_landmark

/datum/unit_test/shuttle_jump_refuses_null_landmark/Run()
	var/datum/shuttle/S
	for(var/name in SSshuttles.shuttles)
		S = SSshuttles.shuttles[name]
		if(istype(S))
			break
	if(!istype(S))
		log_test("No shuttles on this map; skipping null-jump guard check.")
		return
	var/prior_status = S.moving_status
	var/prior_location = S.current_location()
	// All three must early-return without runtiming (runtime => test failure).
	S.long_jump(null, null, 10)
	S.short_jump(null)
	TEST_ASSERT(!S.attempt_move(null), "attempt_move(null) did not refuse the move")
	TEST_ASSERT_EQUAL(S.moving_status, prior_status, "null jump changed moving_status")
	TEST_ASSERT_EQUAL(S.current_location(), prior_location, "null jump moved the shuttle")
	S.create_warning_effect(null) // must be a no-op

/datum/unit_test/shuttle_repeated_moves_preserve_air

/datum/unit_test/shuttle_repeated_moves_preserve_air/proc/measure_oxygen(datum/shuttle/shuttle) as num
	. = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(!T.blocks_air && T.turf_air())
				. += T.turf_air().get_moles(/datum/gas/oxygen)

/datum/unit_test/shuttle_repeated_moves_preserve_air/proc/gas_diagnostics(datum/shuttle/shuttle) as text
	var/turf_count = 0
	var/total_moles = 0
	var/oxygen = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(T.blocks_air || !T.turf_air())
				continue
			turf_count++
			total_moles += T.turf_air().total_moles()
			oxygen += T.turf_air().get_moles(/datum/gas/oxygen)
	return "turfs=[turf_count], total=[total_moles], oxygen=[oxygen], location=[shuttle.current_location()?.landmark_tag] z=[shuttle.current_location()?.z]"

/datum/unit_test/shuttle_repeated_moves_preserve_air/proc/wait_for_atmos(cycles as num) as num
	// Deterministic gas frames (the test hook), no wall-clock wait.
	SSair.run_gas_frames(cycles)
	return TRUE

/datum/unit_test/shuttle_repeated_moves_preserve_air/proc/find_space_leak(datum/shuttle/shuttle) as text
	var/list/visited = list()
	var/list/queue = list()
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(!T.blocks_air && T.turf_air()?.return_pressure() > 80)
				visited[T] = TRUE
				queue += T
	var/head = 1
	while(head <= length(queue))
		var/turf/open/current = queue[head++]
		for(var/turf/open/neighbor as anything in vg_atmos_adjacent_turfs(current))
			if(visited[neighbor])
				continue
			if(!(neighbor.loc in shuttle.shuttle_area))
				var/list/current_contents = list()
				var/list/neighbor_contents = list()
				for(var/obj/current_object in turf_contents_of_type(current, /obj))
					current_contents += "[current_object.type](density=[current_object.density],atmos=[current_object.can_atmos_pass])"
				for(var/obj/neighbor_object in neighbor)
					neighbor_contents += "[neighbor_object.type](density=[neighbor_object.density],atmos=[neighbor_object.can_atmos_pass])"
				return "[current.x],[current.y],[current.z] [current.type] -> external turf [neighbor.x],[neighbor.y],[neighbor.z] ([neighbor.type], area [neighbor.loc?.type]); current=[current_contents.Join(", ")]; external=[neighbor_contents.Join(", ")]"
			if(istype(neighbor, /turf/space))
				var/list/blockers = list()
				for(var/obj/O in turf_contents_of_type(current, /obj))
					blockers += "[O.type](density=[O.density],atmos=[O.can_atmos_pass])"
				return "[current.x],[current.y],[current.z] -> space [neighbor.x],[neighbor.y],[neighbor.z]; contents=[blockers.Join(", ")]"
			visited[neighbor] = TRUE
			queue += neighbor

/datum/unit_test/shuttle_repeated_moves_preserve_air/Run()
	var/datum/shuttle/autodock/ferry/shuttle = SSshuttles.shuttles["Ferry-Demo"]
	if(!shuttle)
		log_test("Ferry-Demo is not mapped; skipping generic repeated shuttle move test.")
		return
	// attempt_move() deliberately bypasses the autodock handshake used by launch(),
	// so seal the mapped external hatch before exercising turf translation itself.
	// Poll every tick (same 10 s budget) rather than once a second.
	for(var/attempt in 1 to 100)
		var/all_closed = TRUE
		for(var/area/A as anything in shuttle.shuttle_area)
			for(var/obj/machinery/door/airlock/D in contents_of(A))
				if(!D.density)
					all_closed = FALSE
					if(!D.operating)
						set_bolted(D, FALSE)
						D.close(TRUE, TRUE)
		if(all_closed)
			break
		sleep(1)
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/obj/machinery/door/airlock/D in contents_of(A))
			TEST_ASSERT(D.density, "Ferry-Demo test hatch did not close before repeated moves")
	unit_test_wait_air_until_quiescent(5, 1)
	var/baseline = measure_oxygen(shuttle)
	TEST_ASSERT(baseline > 0, "Ferry-Demo began without oxygen")
	for(var/hop in 1 to 8)
		var/obj/effect/shuttle_landmark/next_landmark = shuttle.current_location() == shuttle.landmark_offsite() ? shuttle.landmark_station() : shuttle.landmark_offsite()
		TEST_ASSERT(shuttle.attempt_move(next_landmark), "Ferry-Demo repeated move [hop] failed")
		for(var/area/topology_area as anything in shuttle.shuttle_area)
			for(var/turf/open/topology_turf in topology_area)
				if(!topology_turf.blocks_air && topology_turf.turf_air())
					TEST_ASSERT(vg_topology_matches(topology_turf), "Rust/DM atmos topology diverged after shuttle move [hop] at [topology_turf.x],[topology_turf.y],[topology_turf.z]")
		var/immediate_oxygen = measure_oxygen(shuttle)
		TEST_ASSERT(immediate_oxygen >= baseline * 0.99, "Ferry-Demo lost oxygen during turf translation on move [hop]: [baseline] -> [immediate_oxygen]")
		if(next_landmark == shuttle.landmark_offsite())
			var/leak = find_space_leak(shuttle)
			TEST_ASSERT(!leak, "Ferry-Demo pressure volume was connected to space after move [hop]: [leak]")
		// Five gas frames, run deterministically; a leak would drain the
		// shuttle within them.
		for(var/cycle in 1 to 5)
			SSair.run_gas_frames(1)
			for(var/area/cycle_area as anything in shuttle.shuttle_area)
				for(var/turf/open/cycle_turf in cycle_area)
					if(!cycle_turf.blocks_air && cycle_turf.turf_air())
						TEST_ASSERT(vg_topology_matches(cycle_turf), "Rust/DM atmos topology diverged after shuttle move [hop], atmos cycle [cycle], at [cycle_turf.x],[cycle_turf.y],[cycle_turf.z]")
		var/hop_oxygen = measure_oxygen(shuttle)
		if(next_landmark == shuttle.landmark_offsite())
			TEST_ASSERT(hop_oxygen >= baseline * 0.99, "Ferry-Demo lost oxygen after returning offsite on repeated move [hop]: [baseline] -> [hop_oxygen]; [gas_diagnostics(shuttle)]")

/datum/unit_test/arrivals_shuttle_preserves_air

/datum/unit_test/arrivals_shuttle_preserves_air/proc/measure_oxygen(datum/shuttle/shuttle) as num
	. = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(!T.blocks_air && T.turf_air())
				. += T.turf_air().get_moles(/datum/gas/oxygen)

/datum/unit_test/arrivals_shuttle_preserves_air/proc/wait_for_atmos(cycles as num) as num
	// Deterministic gas frames (the test hook), no wall-clock wait.
	SSair.run_gas_frames(cycles)
	return TRUE

/datum/unit_test/arrivals_shuttle_preserves_air/Run()
	var/datum/shuttle/autodock/ferry/arrivals/shuttle = SSshuttles.shuttles["Arrivals"]
	TEST_ASSERT_NOTNULL(shuttle, "Southern Cross arrivals shuttle was not registered")
	TEST_ASSERT(shuttle.always_process, "arrivals shuttle is not configured for subsystem-owned idle automation")
	TEST_ASSERT(shuttle in SSshuttles.process_shuttles, "arrivals shuttle is absent from the shuttle processing set")
	var/obj/machinery/computer/shuttle_control/arrivals/console = locate() in world
	TEST_ASSERT_NOTNULL(console, "Southern Cross arrivals control console was not mapped")
	TEST_ASSERT(test_machine_idle(console), "arrivals console still performs idle polling instead of hibernating")
	TEST_ASSERT_NOTNULL(shuttle.landmark_station(), "arrivals shuttle has no station landmark")
	var/total_o2_before = 0
	var/pressurized_turfs_before = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(T.blocks_air || !T.turf_air())
				continue
			total_o2_before += T.turf_air().get_moles(/datum/gas/oxygen)
			if(T.turf_air().return_pressure() > 80)
				pressurized_turfs_before++
	TEST_ASSERT(pressurized_turfs_before > 0, "arrivals shuttle is already airless off-station")
	var/list/visited = list()
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/component_seed in contents_of(A))
			if(component_seed.blocks_air || component_seed.initial_gas_mix != OPENTURF_DEFAULT_ATMOS || visited[component_seed])
				continue
			visited[component_seed] = TRUE
			var/list/queue = list(component_seed)
			var/head = 1
			while(head <= queue.len)
				var/turf/open/current = queue[head++]
				for(var/turf/open/neighbor as anything in vg_atmos_adjacent_turfs(current))
					if(visited[neighbor])
						continue
					TEST_ASSERT(!istype(neighbor, /turf/space), "arrivals shuttle atmosphere from [component_seed.x],[component_seed.y],[component_seed.z] reaches space at [current.x],[current.y],[current.z] -> [neighbor.x],[neighbor.y],[neighbor.z]")
					TEST_ASSERT(neighbor.initial_gas_mix != AIRLESS_ATMOS, "arrivals shuttle atmosphere from [component_seed.x],[component_seed.y],[component_seed.z] reaches an airless turf at [current.x],[current.y],[current.z] -> [neighbor.x],[neighbor.y],[neighbor.z]")
					visited[neighbor] = TRUE
					queue += neighbor
	var/baseline_fires = SSair.times_fired
	var/soak_deadline = world.time + 30 SECONDS
	while(SSair.times_fired < baseline_fires + 40)
		if(world.time >= soak_deadline)
			TEST_FAIL("SSair did not advance during the arrivals soak")
			break
		sleep(max(SSair.wait, 1))
	var/soaked_o2 = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(!T.blocks_air && T.turf_air())
				soaked_o2 += T.turf_air().get_moles(/datum/gas/oxygen)
				if(T.initial_gas_mix == OPENTURF_DEFAULT_ATMOS)
					TEST_ASSERT(T.turf_air().return_pressure() > 80, "habitable arrivals shuttle turf became airless while waiting at [T.x],[T.y],[T.z]: [T.turf_air().return_pressure()] kPa in [get_area(T)]")
	TEST_ASSERT(soaked_o2 >= total_o2_before * 0.99, "arrivals shuttle lost oxygen while waiting off-station: [total_o2_before] -> [soaked_o2]")
	TEST_ASSERT(shuttle.attempt_move(shuttle.landmark_station()), "arrivals shuttle could not move to its station landmark")
	var/total_o2_after = 0
	var/pressurized_turfs_after = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(T.blocks_air || !T.turf_air())
				continue
			total_o2_after += T.turf_air().get_moles(/datum/gas/oxygen)
			if(T.turf_air().return_pressure() > 80)
				pressurized_turfs_after++
			if(T.initial_gas_mix == OPENTURF_DEFAULT_ATMOS)
				TEST_ASSERT(T.turf_air().return_pressure() > 80, "habitable arrivals shuttle turf arrived airless at [T.x],[T.y],[T.z]: [T.turf_air().return_pressure()] kPa in [get_area(T)]")
	TEST_ASSERT(pressurized_turfs_after > 0, "arrivals shuttle became airless after moving")
	TEST_ASSERT(total_o2_after >= total_o2_before * 0.99, "arrivals shuttle lost oxygen while moving: [total_o2_before] -> [total_o2_after]")
	TEST_ASSERT(shuttle.attempt_move(shuttle.landmark_offsite()), "arrivals shuttle could not return to its off-station landmark")
	var/repeated_move_baseline = measure_oxygen(shuttle)
	for(var/hop in 1 to 6)
		wait_for_atmos(5)
		var/obj/effect/shuttle_landmark/next_landmark = shuttle.current_location() == shuttle.landmark_offsite() ? shuttle.landmark_station() : shuttle.landmark_offsite()
		TEST_ASSERT(shuttle.attempt_move(next_landmark), "arrivals shuttle repeated move [hop] failed")
		wait_for_atmos(5)
		var/hop_oxygen = measure_oxygen(shuttle)
		TEST_ASSERT(hop_oxygen >= repeated_move_baseline * 0.99, "arrivals shuttle lost oxygen over repeated move [hop]: [repeated_move_baseline] -> [hop_oxygen]")

/datum/unit_test/escape_shuttle_preserves_air

/datum/unit_test/escape_shuttle_preserves_air/Run()
	var/datum/shuttle/autodock/ferry/emergency/shuttle = SSshuttles.shuttles["Escape"]
	TEST_ASSERT_NOTNULL(shuttle, "Southern Cross escape shuttle was not registered")
	TEST_ASSERT_NOTNULL(shuttle.landmark_station(), "escape shuttle has no station landmark")
	var/total_o2_before = 0
	var/turf/open/component_start
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(T.blocks_air || !T.turf_air())
				continue
			total_o2_before += T.turf_air().get_moles(/datum/gas/oxygen)
			if(T.turf_air().return_pressure() > 80)
				component_start ||= T
	TEST_ASSERT_NOTNULL(component_start, "escape shuttle is already airless off-station")
	var/list/visited = list()
	visited[component_start] = TRUE
	var/list/queue = list(component_start)
	var/head = 1
	while(head <= queue.len)
		var/turf/open/current = queue[head++]
		for(var/turf/open/neighbor as anything in vg_atmos_adjacent_turfs(current))
			if(visited[neighbor])
				continue
			TEST_ASSERT(!istype(neighbor, /turf/space), "escape shuttle atmosphere reaches space at [current.x],[current.y],[current.z] -> [neighbor.x],[neighbor.y],[neighbor.z]")
			visited[neighbor] = TRUE
			queue += neighbor
	var/baseline_fires = SSair.times_fired
	var/soak_deadline = world.time + 30 SECONDS
	while(SSair.times_fired < baseline_fires + 40)
		if(world.time >= soak_deadline)
			TEST_FAIL("SSair did not advance during the escape-shuttle soak")
			break
		sleep(max(SSair.wait, 1))
	var/soaked_o2 = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(!T.blocks_air && T.turf_air())
				soaked_o2 += T.turf_air().get_moles(/datum/gas/oxygen)
	TEST_ASSERT(soaked_o2 >= total_o2_before * 0.99, "escape shuttle lost oxygen while waiting off-station: [total_o2_before] -> [soaked_o2]")
	TEST_ASSERT(shuttle.attempt_move(shuttle.landmark_station()), "escape shuttle could not move to its station landmark")
	var/total_o2_after = 0
	for(var/area/A as anything in shuttle.shuttle_area)
		for(var/turf/open/T in contents_of(A))
			if(!T.blocks_air && T.turf_air())
				total_o2_after += T.turf_air().get_moles(/datum/gas/oxygen)
	TEST_ASSERT(total_o2_after >= soaked_o2 * 0.99, "escape shuttle lost oxygen while moving: [soaked_o2] -> [total_o2_after]")
	TEST_ASSERT(shuttle.attempt_move(shuttle.landmark_offsite()), "escape shuttle could not return to its off-station landmark")

/// A move leaves at most one corner gradient on every dynamic turf it touches and none on a turf outside dynamic lighting, and keeps lighting tiles out of the
/// appearance a landed holder remembers (a stale gradient would come back when the shuttle leaves).
/datum/unit_test/shuttle_move_keeps_lighting

/// The corner gradients among `underlay_list` (the floor plane's lighting tiles).
/datum/unit_test/shuttle_move_keeps_lighting/proc/gradients(list/underlay_list) as num
	. = 0
	for(var/mutable_appearance/U as anything in underlay_list)
		if(U.icon == LIGHTING_ICON && U.plane == PLANE_CLIENT_FLOOR)
			.++

/// Every lighting tile among `underlay_list` (gradients, walls and white tiles).
/datum/unit_test/shuttle_move_keeps_lighting/proc/lighting_tiles(list/underlay_list) as num
	. = 0
	for(var/mutable_appearance/U as anything in underlay_list)
		if(U.icon == LIGHTING_ICON)
			.++

/datum/unit_test/shuttle_move_keeps_lighting/proc/check_turf(turf/T, label as text) as null
	if(!T.has_dynamic_lighting())
		TEST_ASSERT_EQUAL(gradients(T.underlays), 0, "[label]: non-dynamic [T.type] at [T.x],[T.y],[T.z] kept a corner gradient")
		return
	TEST_ASSERT(gradients(T.underlays) <= 1, "[label]: [T.type] at [T.x],[T.y],[T.z] stacked corner gradients")

/datum/unit_test/shuttle_move_keeps_lighting/Run()
	var/datum/shuttle/autodock/ferry/shuttle = SSshuttles.shuttles["Ferry-Demo"]
	if(!shuttle)
		log_test("Ferry-Demo is not mapped; skipping the shuttle lighting test.")
		return
	var/list/source_turfs = list()
	for(var/hop in 1 to 4)
		source_turfs.Cut()
		for(var/area/A as anything in shuttle.shuttle_area)
			for(var/turf/T in contents_of(A))
				source_turfs += T
		var/obj/effect/shuttle_landmark/next_landmark = shuttle.current_location() == shuttle.landmark_offsite() ? shuttle.landmark_station() : shuttle.landmark_offsite()
		TEST_ASSERT(shuttle.attempt_move(next_landmark), "Ferry-Demo move [hop] failed")
		SSlighting.light_step(0, TRUE) // the corner layer redraws what the move changed
		for(var/turf/left as anything in source_turfs)
			check_turf(left, "left behind on move [hop]")
		for(var/area/A as anything in shuttle.shuttle_area)
			for(var/turf/T in contents_of(A))
				check_turf(T, "landed on move [hop]")
				var/turf/simulated/shuttle/landed = T
				if(istype(landed) && landed.landed_holder())
					TEST_ASSERT_EQUAL(lighting_tiles(landed.landed_holder().saved_underlays), 0, "move [hop]: the landed holder at [T.x],[T.y],[T.z] remembered a lighting tile")
	// The counter above sees a real gradient: a drawn tile shows exactly the one the corner layer put on it.
	for(var/turf/T as anything in GLOB.lighting_smooth_underlays)
		TEST_ASSERT_EQUAL(gradients(T.underlays), 1, "[T.type] at [T.x],[T.y],[T.z] does not show its one corner gradient")
		break

// A ferry names its two stops, not a start tag: the init precheck for a missing home landmark read the
// empty current_location_tag, so no ferry (arrivals, supply, escape pods) was ever made and the
// arrivals shuttle never moved.
/datum/unit_test/ferry_shuttle_start_tag_follows_location

/datum/unit_test/ferry_shuttle_start_tag_follows_location/Run()
	TEST_ASSERT_EQUAL(shuttle_start_tag(/datum/shuttle/autodock/ferry/arrivals/southern_cross), "arrivals_offsite", "an offsite-start ferry must start at its offsite landmark")
	TEST_ASSERT_EQUAL(shuttle_start_tag(/datum/shuttle/autodock/overmap/stargazer), "stargazer_dock", "a plain shuttle starts at its current_location_tag")

/// Reproduce the Dock 1-E hit with enough energy to reach the third ring.
/datum/unit_test/shuttle_impact_spread/Run()
	var/datum/shuttle/autodock/ferry/F = allocate(/datum/shuttle/autodock/ferry/arrivals/unit_test)
	var/turf/base = test_floor()
	// Use untouched vacuum on the isolated test level, outside the 5x5 room.
	var/turf/center = locate(run_loc_floor_top_right.x + 6, base.y + 3, base.z)
	var/turf/opposing = locate(run_loc_floor_top_right.x + 15, base.y + 3, base.z)
	TEST_ASSERT(center && opposing && opposing.x + 3 <= world.maxx && center.y + 3 <= world.maxy, "Impact fixture needs two disjoint seven tile squares")
	var/list/original = list()
	for(var/turf/contact as anything in list(center, opposing))
		for(var/turf/T in range(3, contact))
			if(abs(T.x - contact.x) + abs(T.y - contact.y) <= 3)
				original[T] = T.type
				T.ChangeTurf(/turf/simulated/shuttle/wall/dark)
	var/start = TICK_USAGE_REAL
	F.flight_impact(center, opposing, 16.0715, 46905.4)
	log_world("SHUTTLE_GRID: spread fixture [TICK_DELTA_TO_MS(TICK_USAGE_REAL - start)] ms")
	TEST_ASSERT(istype(center, /turf/simulated/floor/plating), "Contact must break synchronously")
	TEST_ASSERT(!GLOB.turf_move_open, "The edit batch must close before control returns")
	TEST_ASSERT(istype(opposing, /turf/simulated/floor/plating), "Opposing contact must break synchronously")
	test_time(64)
	var/breaches = 0
	for(var/turf/T as anything in original)
		if(istype(T, /turf/simulated/floor/plating))
			breaches++
		T.ChangeTurf(original[T])
	TEST_ASSERT_EQUAL(breaches, 50, "All three rings should breach on each side")

/// Use the same hull types as the Merchant on Southern Cross.
/datum/unit_test/shuttle_impact_integrity

/datum/unit_test/shuttle_impact_integrity/Run()
	var/datum/shuttle/autodock/ferry/F = allocate(/datum/shuttle/autodock/ferry/arrivals/unit_test)
	var/turf/start = test_floor()
	var/turf/other = get_step(start, NORTH)
	TEST_ASSERT(other, "Impact fixture needs two tiles")
	var/start_type = start.type
	var/other_type = other.type
	var/turf/hull = start.ChangeTurf(/turf/simulated/shuttle/wall/dark)
	var/turf/station = other.ChangeTurf(/turf/simulated/wall)
	var/hull_hp = hull.get_integrity()
	var/station_hp = station.get_integrity()
	hull.deal_damage(DAMAGE_BLUNT, 20, MELEE)
	F.flight_impact(hull, station, 2)
	TEST_ASSERT_EQUAL(hull.get_integrity(), hull_hp, "Protected hull ignores ordinary hits and gentle berthing")
	TEST_ASSERT_EQUAL(station.get_integrity(), station_hp, "Gentle berthing leaves steel intact")
	F.flight_impact(hull, station, 6)
	TEST_ASSERT(hull.get_integrity() < hull_hp, "Merchant hull takes the collision")
	TEST_ASSERT(station.get_integrity() < station_hp, "The steel wall also takes the collision")
	F.flight_impact(hull, null, 16)
	TEST_ASSERT(!hull.density && istype(hull, /turf/simulated/floor/plating), "A hard hit opens a walkable gap")
	var/turf/deck = hull.ChangeTurf(/turf/simulated/shuttle/floor/black)
	F.flight_impact(deck, null, 6)
	TEST_ASSERT(deck.get_integrity() < deck.max_integrity, "Exposed Merchant deck takes a hit")
	deck.ChangeTurf(start_type)
	station.ChangeTurf(other_type)
