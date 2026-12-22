// The cost of the arrivals shuttle moving to and from the station dock: the move itself, and the work it leaves for the following ticks (the new
// turfs' after-init passes, lighting, atmos). Each leg is reported apart, the first from the others.
//   tools/build/build.sh bench --scenario=shuttle_landing [--profile] [--arg=legs=4]

/datum/benchmark/shuttle_landing
	id = "shuttle_landing"
	description = "Arrivals shuttle docking legs: the move and the ticks of follow-up work it causes"

/datum/benchmark/shuttle_landing/Run()
	wait_for_assets()
	var/datum/shuttle/autodock/ferry/arrivals/shuttle = shuttles_shuttles()["Arrivals"]
	if(!shuttle)
		fail("no Arrivals shuttle is registered")
	var/legs = param("legs", 4)
	// The bench build is a test build: lifecycle leak checking (on in test builds, off on a server) walks every destroyed object's variables and
	// would inflate the cost of the turf changes this measures. The window runs with it off, as a server does.
	var/saved_leak_check = GLOB.lifecycle_leak_check
	GLOB.lifecycle_leak_check = 0
	var/resident = SHUTTLE_GRIDS_ENABLED
	metric("resident_grid", resident, "", "none", "count")
	begin_window()
	for(var/leg in 1 to legs)
		var/obj/effect/shuttle_landmark/target = (leg % 2) ? shuttle.landmark_station() : shuttle.landmark_offsite()
		GLOB.churn_census.take()
		var/list/leg_work = work_counts()
		var/stamp = TICK_USAGE_REAL
		var/moved = FALSE
		var/start = REALTIMEOFDAY
		if(resident)
			// Wake the parked ferry and let autodock advance both landmarks.
			shuttle.passenger_entered()
			shuttle.launch(src)
		else
			moved = shuttle.attempt_move(target)
		var/move_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - stamp)
		if(resident)
			var/deadline = world.time + 2 MINUTES
			while((shuttle.process_state != IDLE_STATE || shuttle.moving_status != SHUTTLE_IDLE) && world.time < deadline)
				stoplag()
			moved = shuttle.process_state == IDLE_STATE && shuttle.current_location() == target && shuttle.moving_status == SHUTTLE_IDLE
			metric("leg[leg]_route_wall_ms", (REALTIMEOFDAY - start) * 100, "ms")
			if(!moved)
				GLOB.lifecycle_leak_check = saved_leak_check
				fail("scheduled grid leg [leg] did not arrive")
				return
		var/follow_start = REALTIMEOFDAY
		for(var/tick in 1 to 40)
			stoplag()
		work_metrics("leg[leg]", leg_work)
		metric("leg[leg]_moved", moved ? 1 : 0, "", "none", "count")
		metric(resident ? "leg[leg]_request_ms" : "leg[leg]_move_ms", move_ms, "ms")
		metric("leg[leg]_follow_up_wall_ms", (REALTIMEOFDAY - follow_start) * 100, "ms")
	end_window("legs")
	GLOB.lifecycle_leak_check = saved_leak_check
