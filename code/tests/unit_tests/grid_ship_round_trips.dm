// The ships the grid clearance sweep once blocked (doc/rewrite/proposals/local_grids.md, notes of 2026-12-21), and Supply, flown out and back
// under grid flight on Southern Cross: escape pods 1-8, Large Escape Pod 1, the five Exploration Carrier craft (Stargazer, Baby Mammoth,
// Ursula, Needle, Echidna: out of their enclosed hangars by transfer, start_base_grid_flight()) and Supply (its depot lane, the instant
// transfer into the floored station bay). Every ship flies at once, out, then back; an escape pod is one-way (escape_pods.dm can_launch()),
// so it flies out only. Grid flight is native: run on RustyDream headless with shuttle-grids=1 and the full map (the
// harness in runtime/docs/merchant_flight.md, "Verification"). On DreamDaemon, or a map without these ships, it logs that it has nothing to
// fly. Every leg and every finding is a GRIDTRIP line in the test log.

/// The ships flown, by their shuttle names.
#define GRIDTRIP_SHIPS list("Escape Pod 1", "Escape Pod 2", "Escape Pod 3", "Escape Pod 4", "Escape Pod 5", "Escape Pod 6", "Escape Pod 7", "Escape Pod 8", \
	"Large Escape Pod 1", "Stargazer", "Baby_mammoth", "Ursula", "Needle", "Echidna", "Supply")

/datum/unit_test/docking_end_to_end/grid_ship_round_trips
	timeout = 540
	/// The landmarks this test placed (the carrier craft's open-space destinations), deleted at the end.
	var/list/placed_marks //: list(/obj/effect/shuttle_landmark)

/// Where carrier craft `S` can fly to on its own level: an automatic landmark on open space whose whole footprint and the cell south of it
/// (the base route's lane, (0, -1)) are clear as the native sweep judges them, and all in one space area (check_collision()). Null if none.
/datum/unit_test/docking_end_to_end/grid_ship_round_trips/proc/open_space_mark(datum/shuttle/S) as /obj/effect/shuttle_landmark
	var/list/hull /*: list(/turf) */ = S.hull_turfs()
	var/turf/origin = S.interior_origin()
	var/turf/home = get_turf(S.current_location())
	if(!origin || !home || !length(hull))
		return null
	// Rings of candidate origins outward from the hangar, every fourth cell: the nearest clear one wins.
	for(var/radius in 20 to 120 step 10)
		for(var/offset_y in -radius to radius step 4)
			for(var/offset_x in -radius to radius step 4)
				if(max(abs(offset_x), abs(offset_y)) <= radius - 10)
					continue
				var/turf/space/T = locate(home.x + offset_x, home.y + offset_y, home.z)
				if(!istype(T))
					continue
				if(S.grid_footprint_blocker(T, hull, 0, -1, 1))
					continue
				var/area/space_area = get_area(T)
				var/same_area = TRUE
				for(var/turf/H as anything in hull)
					var/turf/cell = locate(T.x + H.x - origin.x, T.y + H.y - origin.y, T.z)
					if(!cell || get_area(cell) != space_area)
						same_area = FALSE
						break
				if(!same_area)
					continue
				for(var/obj/effect/shuttle_landmark/other in placed_marks)
					if(get_dist(other, T) < 40)
						same_area = FALSE
				if(!same_area)
					continue
				var/obj/effect/shuttle_landmark/automatic/mark = allocate(/obj/effect/shuttle_landmark/automatic, T)
				LAZYADD(placed_marks, mark)
				return mark
	return null

/// The cells under `S`'s footprint at `berth` that hold something dense (a dense turf or a dense movable that is no effect), as text; the hull's
/// own backing cells are skipped (a resident hull's interior stays in them).
/datum/unit_test/docking_end_to_end/grid_ship_round_trips/proc/dense_under(datum/shuttle/S, obj/effect/shuttle_landmark/berth) as text
	var/list/hull /*: list(/turf) */ = S.hull_turfs()
	var/turf/origin = S.interior_origin()
	var/turf/at = get_turf(berth)
	var/list/dense /*: list(text) */ = list()
	for(var/turf/T as anything in hull)
		var/turf/seat = locate(at.x + T.x - origin.x, at.y + T.y - origin.y, at.z)
		if(!seat)
			dense += "off the map"
			continue
		if(seat in hull)
			continue
		if(seat.density)
			dense += "[seat.x],[seat.y],[seat.z] [seat.type]"
			continue
		for(var/atom/movable/AM as anything in seat)
			if(AM.density && !istype(AM, /obj/effect))
				dense += "[seat.x],[seat.y],[seat.z] [AM.type]"
	return jointext(dense, "; ")

/// Sends `S` to `destination` now (warmup 0, transit 5 s), past the console gates a test has no pilot for: an escape pod's arming and its
/// one-way rule, a carrier's helm. The autodock state machine flies it (process_launch(): long_jump or short_jump).
/datum/unit_test/docking_end_to_end/grid_ship_round_trips/proc/send(datum/shuttle/autodock/S, obj/effect/shuttle_landmark/destination) as null
	hurry(S)
	if(istype(S, /datum/shuttle/autodock/overmap))
		var/datum/shuttle/autodock/overmap/O = S
		O.set_destination(destination)
	else
		rel_set(S, nameof(S.next_location), destination)
	S.set_process_state(FORCE_LAUNCH)
	log_test("GRIDTRIP [S.name]: sent from [S.current_location()?.name] ([COORD(get_turf(S.current_location()))]) to [destination.name] ([COORD(get_turf(destination))])")

/// Waits until every ship in `legs` (ship -> destination) has arrived and finished docking, or the limit passes. Returns ship -> failure text
/// (empty when all arrived).
/datum/unit_test/docking_end_to_end/grid_ship_round_trips/proc/await_all(list/legs) as /list
	var/list/waiting = legs.Copy()
	var/waited = 0
	while(length(waiting) && waited < 150 SECONDS) // docking_end_to_end.dm's flight limit (its define ends with that file)
		wait_real(1 SECOND)
		waited += 1 SECOND
		for(var/datum/shuttle/autodock/S as anything in waiting.Copy())
			var/obj/effect/shuttle_landmark/destination = waiting[S]
			if(S.current_location() != destination || S.moving_status != SHUTTLE_IDLE || S.process_state != IDLE_STATE)
				continue
			log_test("GRIDTRIP [S.name]: arrived at [destination.name] after [waited / (1 SECOND)] s (origin [COORD(flight_grid_origin(ship = S))])")
			waiting -= S
	. = list()
	for(var/datum/shuttle/autodock/S as anything in waiting)
		var/obj/effect/shuttle_landmark/destination = waiting[S]
		.[S] = "at [S.current_location()?.name] (wanted [destination.name]), moving [S.moving_status], state [S.process_state], flight [json_encode(flight_state(ship = S))] after [waited / (1 SECOND)] s"

/// One leg for every ship at once, then the checks: each at its destination, docked where the berth has a port, nothing dense under it.
/datum/unit_test/docking_end_to_end/grid_ship_round_trips/proc/fly_leg(list/legs, label as text) as null
	for(var/datum/shuttle/autodock/S as anything in legs)
		send(S, legs[S])
	var/list/failures = await_all(legs)
	// The docking handshakes of every ship at once (an airlock cycle each), up to 30 s in all: a serial wait would outrun the test.
	for(var/second in 1 to 30)
		var/pending = FALSE
		for(var/datum/shuttle/autodock/S as anything in legs)
			if(!failures[S] && S.shuttle_docking_controller && S.active_docking_controller() && !(S.shuttle_docking_controller.docked() && S.active_docking_controller().docked()))
				pending = TRUE
		if(!pending)
			break
		wait_real(1 SECOND)
	for(var/datum/shuttle/autodock/S as anything in legs)
		var/obj/effect/shuttle_landmark/destination = legs[S]
		if(failures[S])
			log_test("GRIDTRIP [S.name] [label]: FAILED [failures[S]]")
			TEST_FAIL("[S.name] [label]: [failures[S]]")
			continue
		var/dense = dense_under(S, destination)
		log_test("GRIDTRIP [S.name] [label]: at [destination.name]; under the hull: [length(dense) ? dense : "nothing dense"]; docking [S.shuttle_docking_controller ? S.shuttle_docking_controller.get_docking_status() : "no port"] / [S.active_docking_controller() ? S.active_docking_controller().get_docking_status() : "no berth port"]")
		if(length(dense))
			TEST_FAIL("[S.name] [label]: something dense under the hull at [destination.name] ([dense])")
		if(S.shuttle_docking_controller && S.active_docking_controller())
			var/docked = S.shuttle_docking_controller.docked() && S.active_docking_controller().docked()
			log_test("GRIDTRIP [S.name] [label]: [docked ? "docked" : "NOT docked"] ({[dock_e2e_describe(S.shuttle_docking_controller)]} / {[dock_e2e_describe(S.active_docking_controller())]})")
			if(!docked)
				TEST_FAIL("[S.name] [label]: not docked at [destination.name]")

/datum/unit_test/docking_end_to_end/grid_ship_round_trips/run_flow()
	if(!SHUTTLE_GRIDS_ENABLED)
		log_test("GRIDTRIP skipped: no native grid (shuttle-grids=[world.params[SHUTTLE_GRID_PARAMETER]]); run on RustyDream with shuttle-grids=1")
		return
	defer_cleanup(src, PROC_REF(remove_marks))
	var/list/out = list() // ship -> destination
	var/list/back = list() // ship -> home
	for(var/name in GRIDTRIP_SHIPS)
		var/datum/shuttle/autodock/S = shuttles_shuttles()[name]
		if(!istype(S) || !S.current_location())
			log_test("GRIDTRIP [name]: not on this map")
			continue
		var/obj/effect/shuttle_landmark/home = S.current_location()
		var/obj/effect/shuttle_landmark/away
		if(istype(S, /datum/shuttle/autodock/ferry))
			var/datum/shuttle/autodock/ferry/F = S
			away = F.get_location_waypoint(!F.location)
		else
			away = open_space_mark(S)
		if(!away)
			TEST_FAIL("[name]: no destination to fly to")
			continue
		declare_flight_air(S, away)
		out[S] = away
		if(istype(S, /datum/shuttle/autodock/ferry/escape_pod))
			// escape_pods.dm can_launch(): a pod away from the station never launches, so it flies no return leg (as the clearance sweep).
			log_test("GRIDTRIP [name]: return not flown (one-way pod)")
		else
			back[S] = home
		log_test("GRIDTRIP [name]: home [home.name] ([COORD(get_turf(home))]), away [away.name] ([COORD(get_turf(away))]), [length(S.hull_turfs())] hull turfs[S.transfer_berth() ? ", enclosed hangar [S.transfer_berth().name]" : ""]")
	TEST_ASSERT(length(out), "some ship to fly")
	fly_leg(out, "out")
	fly_leg(back, "back")
	log_test("GRIDTRIP done: [length(out)] ship(s) flown out and back")

/datum/unit_test/docking_end_to_end/grid_ship_round_trips/proc/remove_marks() as null
	for(var/obj/effect/shuttle_landmark/mark as anything in placed_marks)
		qdel(mark)
	placed_marks = null

#undef GRIDTRIP_SHIPS
