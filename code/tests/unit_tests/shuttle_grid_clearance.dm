// Clearance of every mapped berth for the lanes the generic grid route flies (code/content/shuttles/shuttle.dm
// start_grid_flight(), the ferry and long-jump overrides in shuttle_ferry.dm). For each shuttle leg it sweeps the
// hull's footprint, placed on the berth, along the departure or arrival offset (runtime/docs/flight_contract.md,
// "Frames and units") and reports the first cell the native sweep would hit (grid_footprint_blocker()). A lane
// into a wall pins the free body and every dock is refused. Run on the real map: --full-map.

/// One lane of one leg: `shuttle` leaves (`arriving` FALSE) or reaches `berth` by (`dx`, `dy`) on the `route` command.
/// Returns the table row; a blocked lane is listed in `blocked`.
/proc/test_grid_lane_row(datum/shuttle/shuttle, obj/effect/shuttle_landmark/berth, dx as num, dy as num, arriving as num, route as text, list/hull /*: list(/turf) */, list/blocked /*: list(text) */) as text
	var/turf/at = get_turf(berth)
	// The lane as start_grid_flight() traces it (grid_lane_blocker()); the berth's own footprint is reported apart.
	var/turf/blocker = shuttle.grid_lane_blocker(berth, hull, dx, dy)
	var/turf/seat = at ? shuttle.grid_footprint_blocker(at, hull, 0, 0, 0) : null
	var/verdict = "clear"
	if(!at)
		// An overmap ship's open-space landmark is placed when the ship flies there: there is no lane to judge yet.
		verdict = "not placed (no turf until the ship flies there)"
	else if(blocker)
		verdict = "BLOCKED at [blocker.x],[blocker.y],[blocker.z] by [blocker.type]"
	else if(seat)
		verdict = "BLOCKED at [seat.x],[seat.y],[seat.z] by [seat.type] (the berth itself)"
	. = "[shuttle.name] | [berth.name] ([berth.x],[berth.y],[berth.z]) | [arriving ? "arrive" : "depart"] | ([dx], [dy]) | [route] | [verdict]"
	if(blocker)
		blocked += .

/// The lanes the grid route would fly between `start` and `dest` for `F`, as shuttle_ferry.dm's short_jump_transfer() picks them.
/proc/test_grid_ferry_short_rows(datum/shuttle/autodock/ferry/F, obj/effect/shuttle_landmark/start, obj/effect/shuttle_landmark/dest, list/hull /*: list(/turf) */, list/rows /*: list(text) */, list/blocked /*: list(text) */) as null
	var/lane = F.approach_x || F.approach_y
	var/outbound = lane && F.station_corridor && start == F.landmark_station()
	var/sign = (F.through_corridor || outbound || dest == F.landmark_station()) ? 1 : -1
	var/dx = lane ? sign * F.approach_x : 0
	var/dy = lane ? sign * F.approach_y : -1
	var/through = lane ? F.through_corridor : TRUE
	test_grid_leg_rows(F, start, dest, dx, dy, outbound, through, hull, rows, blocked)

/// The lanes of one start_grid_flight() leg: grid_route sweeps both berths, grid_leave the source, grid_depart the destination.
/// `transfer`: one end is a transfer (start_grid_flight()'s argument), so a leg on one level is not swept at both berths.
/proc/test_grid_leg_rows(datum/shuttle/S, obj/effect/shuttle_landmark/start, obj/effect/shuttle_landmark/dest, dx as num, dy as num, outbound as num, through as num, list/hull /*: list(/turf) */, list/rows /*: list(text) */, list/blocked /*: list(text) */, transfer = FALSE as num) as null
	if(!start || !dest)
		return
	if(through || (!transfer && start.z == dest.z))
		rows += test_grid_lane_row(S, start, dx, dy, FALSE, "grid_route", hull, blocked)
		rows += test_grid_lane_row(S, dest, dx, dy, TRUE, "grid_route", hull, blocked)
	else if(outbound)
		rows += test_grid_lane_row(S, start, dx, dy, FALSE, "grid_leave", hull, blocked)
	else
		rows += test_grid_lane_row(S, dest, dx, dy, TRUE, "grid_depart", hull, blocked)

/datum/unit_test/shuttle_grid_berth_clearance
	timeout = 120

/datum/unit_test/shuttle_grid_berth_clearance/Run()
	var/list/rows /*: list(text) */ = list()
	var/list/blocked /*: list(text) */ = list()
	for(var/name in shuttles_shuttles())
		var/datum/shuttle/S = shuttles_shuttles()[name]
		if(istype(S, /datum/shuttle/constructed))
			continue
		var/list/hull = S.hull_turfs()
		if(!length(hull) || !S.current_location())
			continue
		if(istype(S, /datum/shuttle/autodock/ferry))
			var/datum/shuttle/autodock/ferry/F = S
			var/obj/effect/shuttle_landmark/station = F.landmark_station()
			var/obj/effect/shuttle_landmark/offsite = F.landmark_offsite()
			var/obj/effect/shuttle_landmark/transit = F.landmark_transition()
			if(istype(F, /datum/shuttle/autodock/ferry/supply) && (F.approach_x || F.approach_y))
				// shuttle_supply.dm supply_depart(): the same lane both ways, always at the away berth (outbound when leaving it).
				var/datum/shuttle/autodock/ferry/supply/cargo = F
				for(var/obj/effect/shuttle_landmark/from_mark in list(station, offsite))
					var/obj/effect/shuttle_landmark/dest_mark = from_mark == station ? offsite : station
					test_grid_leg_rows(F, from_mark, dest_mark, F.approach_x, F.approach_y, from_mark == cargo.get_location_waypoint(cargo.away_location), FALSE, hull, rows, blocked)
			else if(!transit || !F.get_travel_time())
				// shuttle_autodock.dm launch(): a ferry with no transit berth or travel time short-jumps.
				test_grid_ferry_short_rows(F, offsite, station, hull, rows, blocked)
				test_grid_ferry_short_rows(F, station, offsite, hull, rows, blocked)
			else
				// Long jumps through the transit berth: shuttle_ferry.dm begin_long_transit() and reserve_long_arrival().
				var/lane = F.approach_x || F.approach_y
				for(var/obj/effect/shuttle_landmark/from_mark in list(station, offsite))
					var/obj/effect/shuttle_landmark/dest_mark = from_mark == station ? offsite : station
					if(istype(F, /datum/shuttle/autodock/ferry/escape_pod) && from_mark != station)
						// escape_pods.dm can_launch(): a pod away from the station never launches, so it flies no return legs.
						rows += "[F.name] | [from_mark.name] ([from_mark.x],[from_mark.y],[from_mark.z]) | return | - | - | not flown (one-way pod)"
						continue
					if(F.transit_x || F.transit_y)
						test_grid_leg_rows(F, from_mark, transit, lane ? F.approach_x : -F.transit_x, lane ? F.approach_y : -F.transit_y, lane, FALSE, hull, rows, blocked)
						var/leaving = dest_mark != station
						test_grid_leg_rows(F, transit, dest_mark, leaving ? F.transit_x : F.approach_x, leaving ? F.transit_y : F.approach_y, leaving, FALSE, hull, rows, blocked)
					else
						test_grid_leg_rows(F, from_mark, transit, 0, -1, FALSE, TRUE, hull, rows, blocked)
						test_grid_leg_rows(F, transit, dest_mark, 0, -1, FALSE, TRUE, hull, rows, blocked)
			continue
		// Any other shuttle flies the base route, (0, -1) at both ends, to every berth it may use (start_base_grid_flight()).
		// A ship whose home is an enclosed hangar (transfer_berth_tag) leaves it by transfer and flies the lane at the
		// other berth alone (grid_depart), and comes home by the other berth's lane and a transfer (grid_leave).
		var/obj/effect/shuttle_landmark/hangar = S.transfer_berth()
		if(S.transfer_berth_tag)
			TEST_ASSERT(hangar, "[S.name] names the transfer berth [S.transfer_berth_tag], which is no registered landmark")
		for(var/landmark_tag in SSshuttles.registered_shuttle_landmarks)
			var/obj/effect/shuttle_landmark/L = handle_get(SSshuttles.registered_shuttle_landmarks[landmark_tag])
			if(!L || L == S.current_location() || L.shuttle_restricted != S.name)
				continue
			if(hangar && S.current_location() == hangar)
				rows += "[S.name] | [hangar.name] ([hangar.x],[hangar.y],[hangar.z]) | depart and return | - | transfer | enclosed hangar: no lane flown there"
				test_grid_leg_rows(S, hangar, L, 0, -1, FALSE, FALSE, hull, rows, blocked, TRUE)
				test_grid_leg_rows(S, L, hangar, 0, -1, TRUE, FALSE, hull, rows, blocked, TRUE)
			else
				test_grid_leg_rows(S, S.current_location(), L, 0, -1, FALSE, TRUE, hull, rows, blocked)
	log_test("GRID CLEARANCE shuttle | berth | lane | offset | route | verdict")
	for(var/row in rows)
		log_test("GRID CLEARANCE [row]")
	log_test("GRID CLEARANCE [length(rows)] lanes, [length(blocked)] blocked")
	TEST_ASSERT(length(rows), "No shuttle lane was checked")
	TEST_ASSERT(!length(blocked), "[length(blocked)] grid lanes lead into the map: [jointext(blocked, "; ")]")
