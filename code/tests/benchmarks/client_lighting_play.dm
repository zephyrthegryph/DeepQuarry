// Client lighting in play against the DM corner lighting: the same door flips and light moves in both modes, timed through
// the light pass, plus the reach rebuilds they cause.
//   tools/build/build.sh bench --scenario=client_lighting_play [--arg rounds=20] [--arg doors=40]

/datum/benchmark/client_lighting_play
	id = "client_lighting_play"
	description = "Client lighting vs DM lighting: door flips and moving lights through the light pass"
	/// The light-move share of the last play() (the rest is door flips).
	var/last_move_ms = 0

/datum/benchmark/client_lighting_play/proc/doors(n)
	. = list()
	for(var/obj/machinery/door/airlock/A in world)
		if(A.opacity && isturf(A.loc))
			. += A
			if(length(.) >= n)
				return

/// One round: every door flips opacity twice (close/open as sight sees it) and every moved light steps east and back.
/datum/benchmark/client_lighting_play/proc/play(list/doors, list/lights, rounds)
	var/start = REALTIMEOFDAY
	var/move_ds = 0
	for(var/r in 1 to rounds)
		for(var/obj/machinery/door/airlock/A as anything in doors)
			A.set_opacity(FALSE)
		SSlighting.light_step(0, TRUE)
		for(var/obj/machinery/door/airlock/A as anything in doors)
			A.set_opacity(TRUE)
		SSlighting.light_step(0, TRUE)
		var/move_start = REALTIMEOFDAY
		for(var/obj/O as anything in lights)
			var/turf/T = get_turf(O)
			var/turf/E = locate(T.x + 1, T.y, T.z)
			if(E)
				O.abstract_move(E)
				SSlighting.light_step(0, TRUE)
				O.abstract_move(T)
				SSlighting.light_step(0, TRUE)
		move_ds += REALTIMEOFDAY - move_start
	last_move_ms = move_ds * 100
	return (REALTIMEOFDAY - start) * 100

/datum/benchmark/client_lighting_play/proc/contents_loop_ms()
	var/start = REALTIMEOFDAY
	var/n = 0
	for(var/turf/T as anything in block(locate(1, 1, 1), locate(world.maxx, world.maxy, world.maxz)))
		for(var/atom/movable/AM in T)
			n++
	return list((REALTIMEOFDAY - start) * 100, n)

/datum/benchmark/client_lighting_play/Run()
	var/rounds = param("rounds", 20)
	var/list/doors = doors(param("doors", 40))
	var/list/lights = list()
	for(var/obj/machinery/light/L in world)
		if(L.light && isturf(L.loc))
			lights += L
			if(length(lights) >= 10)
				break
	metric("client_play_doors", length(doors), "doors", "none")
	metric("client_play_lights_moved", length(lights), "lights", "none")

	client_lighting_set(FALSE)
	SSlighting.light_step(0, TRUE)
	var/dm_ms = play(doors, lights, rounds)
	var/dm_move_ms = last_move_ms
	var/list/dm_loop = contents_loop_ms()

	client_lighting_set(TRUE)
	SSlighting.light_step(0, TRUE)
	var/builds = GLOB.client_glow_reach_builds
	var/reconsiders = GLOB.client_glow_reconsiders
	begin_window() // a profiled run (--profile) dumps the proc profile of the client play
	var/client_ms = play(doors, lights, rounds)
	end_window("client_play")
	var/client_move_ms = last_move_ms
	builds = GLOB.client_glow_reach_builds - builds
	reconsiders = GLOB.client_glow_reconsiders - reconsiders
	var/list/client_loop = contents_loop_ms()
	client_lighting_set(FALSE)
	SSlighting.light_step(0, TRUE)

	metric("client_play_dm_ms", dm_ms, "ms")
	metric("client_play_dm_move_ms", dm_move_ms, "ms")
	metric("client_play_client_move_ms", client_move_ms, "ms")
	metric("client_play_client_ms", client_ms, "ms")
	metric("client_play_reach_builds", builds, "builds", "none")
	metric("client_play_reach_builds_per_door_flip", length(doors) ? builds / (rounds * length(doors) * 2) : 0, "builds", "none")
	metric("client_play_opacity_redraws", reconsiders, "redraws", "none")
	metric("contents_loop_dm_ms", dm_loop[1], "ms")
	metric("contents_loop_client_ms", client_loop[1], "ms")
	metric("contents_loop_dm_entries", dm_loop[2], "entries", "none")
	metric("contents_loop_client_entries", client_loop[2], "entries", "none")

// ---- client lighting on the event fixtures (major_events --arg=client_lighting=1) ----

/datum/benchmark
	/// The client-lit event fixture's counters at its start (client_lighting_fixture()); null without it.
	var/list/client_fixture

/// Lights and walls for a floor fixture, client lighting on: a light every 6 turfs, a wall line every 8 with gaps. The event then destroys walls, and the lights'
/// reaches and the opacity batching work for the explosion.
/datum/benchmark/proc/client_lighting_fixture(list/turfs)
	client_lighting_set(TRUE)
	SSlighting.light_step(0, TRUE)
	var/lights = 0
	var/walls = 0
	for(var/turf/T as anything in turfs)
		if(!(T.x % 8) && (T.y % 8) < 5)
			T.ChangeTurf(/turf/simulated/wall)
			walls++
		else if(T.x % 6 == 3 && T.y % 6 == 3)
			new /obj/machinery/light(T)
			lights++
		CHECK_TICK
	SSlighting.light_step(0, TRUE)
	client_fixture = list("lights" = lights, "walls" = walls, "builds" = GLOB.client_glow_reach_builds, "reconsiders" = GLOB.client_glow_reconsiders,
		"refreshes" = GLOB.client_flat_light_refreshes)

/// The counters the event moved, and the fixture torn down (client lighting off).
/datum/benchmark/proc/client_lighting_fixture_report()
	if(!client_fixture)
		return
	metric("client_event_lights", client_fixture["lights"], "lights", "none")
	metric("client_event_walls", client_fixture["walls"], "walls", "none")
	metric("client_event_reach_builds", GLOB.client_glow_reach_builds - client_fixture["builds"], "builds", "none")
	metric("client_event_light_redraws", GLOB.client_glow_reconsiders - client_fixture["reconsiders"], "redraws", "none")
	metric("client_event_flat_light_refreshes", GLOB.client_flat_light_refreshes - client_fixture["refreshes"], "refreshes", "none")
	client_fixture = null
	client_lighting_set(FALSE)
