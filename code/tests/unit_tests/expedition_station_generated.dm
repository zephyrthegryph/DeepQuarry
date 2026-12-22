// The station lifecycle (code/content/expedition/expedition_station.dm, the release and freight of
// code/content/expedition/api.dm) on real generated stations: the smallest ports the generator builds
// (one deck at EXP_DIFF_LOW, two at EXP_DIFF_MED), with fixed seeds. doc/rewrite/proposals/generated_station_regions.md,
// phases 0, 1 and 3. Each test ends with every station it made reclaimed, so the next one starts idle.
//
// Timing lines (STATION TIMING ...) go to the test log: the release call's cost, the worst real tick and
// the 95th percentile tick from the release to the reclamation, the costliest wipe step and the time spent
// in each lifecycle state. The world log has the same per-state lines from /datum/expedition_station/enter().

/// A port of `kind` built in one call (the same reservation, planning, materialization, commissioning
/// and publication as a flown expedition), with a fixed seed, or null.
/datum/unit_test/proc/build_test_port(kind /*: path /datum/expedition_mission */, difficulty as num, seed as num) as /datum/expedition_site
	var/datum/expedition_mission/mission = new kind(difficulty)
	return build_test_port_for(mission, seed)

/datum/unit_test/proc/build_test_port_for(datum/expedition_mission/mission, seed as num) as /datum/expedition_site
	var/list/result = list()
	var/started = REALTIMEOFDAY
	SSexpedition.generate_site_async(mission, mission.difficulty, null, null, null, list("seed" = seed), result)
	var/datum/expedition_site/site = result["site"]
	log_test("STATION BUILD [mission.type] seed=[seed] levels=[json_encode(site?.deck_levels)] wall=[(REALTIMEOFDAY - started) / 10]s")
	return site

/// The newest station of the expedition system, or null.
/proc/test_newest_station() as /datum/expedition_station
	var/list/stations = SSexpedition.stations
	return length(stations) ? stations[length(stations)] : null

/// Waits until `station` is reclaimed (real ticks, or test_time() steps when `driven`). TRUE when it was.
/datum/unit_test/proc/await_station_reclaimed(datum/expedition_station/station, driven = FALSE as num, limit_ds = 3000 as num) as num
	var/waited = 0
	while((station in SSexpedition.stations) && waited < limit_ds)
		if(driven)
			test_time(1)
		else
			sleep(1)
		waited++
	return !(station in SSexpedition.stations)

/// Writes the station's timing to the test log: what release_site() cost (`release_us`), the real ticks from
/// `tick_from` (a Kernel.perf_samples_total position) to now, its costliest wipe step and its time per state.
/datum/unit_test/proc/log_station_timing(label as text, datum/expedition_station/station, release_us as num, tick_from as num) as null
	var/list/window /*: list(text = num) */ = tick_from ? Kernel.performance_window(0, Kernel.perf_index_of(tick_from)) : list()
	log_test("STATION TIMING [label]: release_call_us=[release_us] ticks=[window["samples"]] worst_tick=[window["max"]]% p95_tick=[window["p95"]]% overruns=[window["overruns"]] wipe_peak=[round(station.wipe_peak, 0.1)]% at [station.wipe_peak_where || "none"] states_ds=[json_encode(station.state_ds)]")

/// Every level of `levels` is in the reuse pool, and none is still marked as being cleared.
/proc/test_levels_pooled(list/levels /*: list(num) */) as num
	for(var/level in levels)
		if(!(level in SSexpedition.free_z) || SSexpedition.teardown_z["[level]"])
			return FALSE
	return TRUE

/// Turfs of level `z` that are not vacuum in the space area: what a wipe left behind.
/proc/test_level_leftovers(z as num) as num
	var/area/space/space_area = generated_station_space_area()
	var/count = 0
	for(var/turf/T as anything in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		if(!istype(T, /turf/space) || T.loc != space_area || length(contents_of(T)))
			count++
	return count

/// The first few leftovers of level `z` (turf type, area and what lies on it), for a failure message.
/proc/test_level_leftover_report(z as num) as text
	var/area/space/space_area = generated_station_space_area()
	var/list/lines /*: list(text) */ = list()
	for(var/turf/T as anything in block(locate(1, 1, z), locate(world.maxx, world.maxy, z)))
		if(istype(T, /turf/space) && T.loc == space_area && !length(contents_of(T)))
			continue
		var/list/things /*: list(text) */ = list()
		for(var/atom/movable/thing as anything in contents_of(T))
			var/datum/owner = owner_of(thing)
			var/datum/grand = owner ? owner_of(owner) : null
			things += "[thing.type][QDELETED(thing) ? " (deleted)" : ""] owned by [owner?.type || "nobody"].[owner_slot_of(thing) || "-"][owner ? " (owner [QDELETED(owner) ? "deleted" : "live"], held by [grand?.type || "nobody"])" : ""]"
		lines += "([T.x],[T.y]) [T.type] in [T.loc?.type] holding [json_encode(things)]"
		if(length(lines) >= 6)
			break
	return jointext(lines, "; ")

/// Puts the real reuse pool back with every level a test added to its stand-in pool.
/proc/test_merge_expedition_pool(list/real_pool /*: list(num) */) as null
	var/list/added = SSexpedition.free_z
	SSexpedition.free_z = real_pool
	for(var/level in added)
		SSexpedition.free_z |= level

/// Retires a surveyed, never-built descriptor the way abandoning its assignment does.
/proc/test_retire_descriptor(datum/expedition_site/descriptor, datum/flight_plan/plan) as null
	if(plan && !QDELETED(plan))
		spent(plan)
	if(!descriptor || QDELETED(descriptor))
		return
	if(descriptor.flight_destination_id)
		SSflight?.unregister_destination(descriptor.flight_destination_id)
	spent(descriptor)

/// A port whose mission cannot be laid down: its publication fails at the approach deck, after every
/// other deck of the station has already been registered.
/datum/expedition_mission/port/fuel/publication_fault
	name = "Test — publication fault"

/datum/expedition_mission/port/fuel/publication_fault/populate(datum/expedition_site/S)
	CRASH("test mission refuses to populate [S?.name]")

/// A contract that hears every payment and, once armed, takes the product a freight sale is about to
/// move off its shelf: the payment's reactions run before custody moves (source_freight()).
/datum/contract/freight_thief
	/// The seller and product key whose next unit is taken. The seller is its handle (handle_of()), a number or text.
	var/seller_handle
	var/sku as text|null
	var/taken = 0 as num

/datum/contract/freight_thief/receive_event(datum/contract_event/event)
	var/mob/living/simple_mob/humanoid/port_clerk/seller = handle_get(seller_handle)
	if(!seller || !sku)
		return FALSE
	var/obj/item/product = seller.find_stock(sku)
	if(!product)
		return FALSE
	product.forceMove(get_turf(product))
	taken++
	sku = null
	return FALSE

/proc/test_retire_thief(datum/contract/freight_thief/thief) as null
	SScontracts.unsubscribe(thief, CONTRACT_EVENT_MONEY_TRANSFERRED)
	spent(thief)

/// Cancelled while RESERVED (its first level still loading): the level that arrives after the cancel is
/// retired, the flight plan fails, nothing is published, and the reservation comes back whole.
/datum/unit_test/expedition_real_station_cancel_while_reserved
	timeout = 240

/datum/unit_test/expedition_real_station_cancel_while_reserved/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	// An empty pool: the station grows the level stack, so it stays reserved while its level loads.
	defer_cleanup(null, GLOBAL_PROC_REF(test_merge_expedition_pool), SSexpedition.free_z)
	SSexpedition.free_z = list()
	var/maxz_before = world.maxz
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/fuel(EXP_DIFF_MED)
	var/datum/expedition_site/descriptor = SSexpedition.create_site_descriptor(mission, EXP_DIFF_MED)
	var/datum/flight_plan/plan = new(null, null, SSflight.destination_by_id(descriptor.flight_destination_id))
	defer_cleanup(null, GLOBAL_PROC_REF(test_retire_descriptor), descriptor, plan)
	test_driver_begin()
	SSexpedition.materialize_site(descriptor, plan)
	var/datum/expedition_station/station = test_newest_station()
	TEST_ASSERT_NOTNULL(station, "Materializing a site reserved no station")
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_RESERVED, "A station whose first level is still loading is not RESERVED (state [station.state_name(station.state)])")
	TEST_ASSERT(station.growing, "A station on an empty pool does not grow the stack")
	TEST_ASSERT(SSexpedition.cancel_station(station, "unit test: cancel while reserved"), "A reserved station could not be cancelled")
	var/reclaimed = await_station_reclaimed(station, TRUE, 3000)
	// The failure is delivered by a timer on the same clock.
	test_time(5)
	test_driver_end()
	TEST_ASSERT(reclaimed, "A station cancelled while reserved was never reclaimed (state [station.state_name(station.state)], levels [json_encode(station.levels)])")
	TEST_ASSERT(!SSexpedition.stack_extending(), "A cancelled station still holds the level stack")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 0, "A cancelled station still holds capacity")
	TEST_ASSERT(!length(SSexpedition.sites), "A cancelled station published a deck")
	TEST_ASSERT(test_levels_pooled(station.levels), "The levels of a cancelled station did not all return to the pool: levels [json_encode(station.levels)], pool [json_encode(SSexpedition.free_z)]")
	TEST_ASSERT(world.maxz <= maxz_before + station.count, "A cancelled station grew the stack by more than its reservation")
	TEST_ASSERT_EQUAL(plan.generation_state, FLIGHT_GENERATION_FAILED, "The flight plan of a cancelled station did not fail")
	log_station_timing("cancel while reserved", station, 0, 0)

/// Cancelled while BUILDING, after its first deck was planned and built and before its second was:
/// both levels are cleared and pooled together, and nothing was ever published.
/datum/unit_test/expedition_real_station_cancel_while_building
	timeout = 400

/datum/unit_test/expedition_real_station_cancel_while_building/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/fuel(EXP_DIFF_MED)
	var/datum/expedition_site/descriptor = SSexpedition.create_site_descriptor(mission, EXP_DIFF_MED)
	var/datum/flight_plan/plan = new(null, null, SSflight.destination_by_id(descriptor.flight_destination_id))
	defer_cleanup(null, GLOBAL_PROC_REF(test_retire_descriptor), descriptor, plan)
	test_driver_begin()
	SSexpedition.materialize_site(descriptor, plan)
	var/datum/expedition_station/station = test_newest_station()
	TEST_ASSERT_NOTNULL(station, "Materializing a site reserved no station")
	TEST_ASSERT_EQUAL(station.count, 2, "A medium port did not reserve two decks")
	var/steps = 0
	// The second level is asked for once the first deck stands (generation_publish()).
	while(length(station.levels) < 2 && station.provisional() && steps < 6000)
		test_time(1)
		steps++
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_BUILDING, "The station was not building when its second deck began (state [station.state_name(station.state)] after [steps] steps)")
	TEST_ASSERT_EQUAL(length(station.levels), 2, "The second deck was never begun")
	var/list/levels = station.levels.Copy()
	TEST_ASSERT(test_level_leftovers(levels[1]) > 0, "The first deck had not been built when the second began")
	TEST_ASSERT(!SSexpedition.site_on_level(levels[1]) && !SSexpedition.site_on_level(levels[2]), "A deck was published before the whole station was commissioned")
	TEST_ASSERT(SSexpedition.cancel_station(station, "unit test: cancel while building"), "A building station could not be cancelled")
	var/reclaimed = await_station_reclaimed(station, TRUE, 6000)
	test_time(5)
	test_driver_end()
	TEST_ASSERT(reclaimed, "A station cancelled while building was never reclaimed (state [station.state_name(station.state)])")
	TEST_ASSERT(!length(SSexpedition.sites), "A cancelled station published a deck")
	TEST_ASSERT(test_levels_pooled(levels), "The levels of a cancelled station did not all return to the pool: levels [json_encode(levels)], pool [json_encode(SSexpedition.free_z)]")
	for(var/level in levels)
		TEST_ASSERT_EQUAL(test_level_leftovers(level), 0, "Level [level] of a cancelled station was not cleared back to vacuum: [test_level_leftover_report(level)]")
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 0, "A cancelled station still holds capacity")
	TEST_ASSERT_EQUAL(plan.generation_state, FLIGHT_GENERATION_FAILED, "The flight plan of a cancelled station did not fail")
	log_station_timing("cancel while building", station, 0, 0)

/// Publication fails at the approach deck after the other deck was registered: the whole station is
/// retired, no deck stays registered or routable, and the levels return together.
/datum/unit_test/expedition_real_station_publication_half_fails
	timeout = 500

/datum/unit_test/expedition_real_station_publication_half_fails/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/destinations_before = length(SSflight.destinations)
	var/datum/expedition_mission/mission = new /datum/expedition_mission/port/fuel/publication_fault(EXP_DIFF_MED)
	var/datum/expedition_site/site = build_test_port_for(mission, 4242)
	release_site_at_teardown(site, "publication fault test")
	TEST_ASSERT_NULL(site, "A station whose publication failed was delivered")
	var/datum/expedition_station/station = test_newest_station()
	TEST_ASSERT_NOTNULL(station, "The failed station is not being retired")
	TEST_ASSERT_EQUAL(length(station.levels), 2, "The fixture expects two decks")
	TEST_ASSERT(station.state == EXP_STATION_DETACHED, "A station whose publication failed is not detached (state [station.state_name(station.state)])")
	var/list/levels = station.levels.Copy()
	for(var/level in levels)
		TEST_ASSERT_NULL(SSexpedition.site_on_level(level), "Deck z[level] stayed registered after its station's publication failed")
		TEST_ASSERT(!(level in SSexpedition.free_z), "Level [level] was pooled while its station was still being cleared")
	TEST_ASSERT_EQUAL(length(SSflight.destinations), destinations_before, "A failed publication left a flight destination")
	TEST_ASSERT(await_station_reclaimed(station), "A station whose publication failed was never reclaimed")
	TEST_ASSERT(test_levels_pooled(levels), "The levels of a failed station did not all return to the pool")
	for(var/level in levels)
		TEST_ASSERT_EQUAL(test_level_leftovers(level), 0, "Level [level] of a failed station was not cleared back to vacuum: [test_level_leftover_report(level)]")
	// The mission is the caller's until a published site adopts it (own_move() in publish_generated_site()):
	// a failed publication hands it back, naming no dead deck.
	TEST_ASSERT(!QDELETED(mission), "A failed publication deleted the caller's mission")
	TEST_ASSERT_NULL(mission.site, "The mission of a failed station still names a deck that was torn down")
	spent(mission)
	TEST_ASSERT_EQUAL(SSexpedition.levels_in_use(), 0, "A failed station still holds capacity")
	log_station_timing("publication fault", station, 0, 0)

/// A player's body with no connection (a mind, no client), carried in a backpack in a locker on the
/// station: a release with nowhere safe to put it is refused and deletes nothing; with a place, the body
/// leaves with its backpack before anything is cleared, and survives the wipe.
/datum/unit_test/expedition_real_station_release_keeps_protected_bodies
	timeout = 450

/datum/unit_test/expedition_real_station_release_keeps_protected_bodies/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/clinic, EXP_DIFF_LOW, 5151)
	release_site_at_teardown(site, "protected body test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	var/datum/expedition_station/station = SSexpedition.station_of_level(site.z_level)
	TEST_ASSERT_EQUAL(station?.state, EXP_STATION_ACTIVE, "The built station is not active")
	var/list/levels = station.levels.Copy()

	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, site.landing())
	body.mind = own(new /datum/mind("expedition_real_release_test")) // the test deletes it
	var/obj/structure/closet/locker = allocate(/obj/structure/closet, site.landing())
	var/obj/item/storage/backpack/carrier = allocate(/obj/item/storage/backpack, site.landing())
	body.forceMove(carrier)
	carrier.forceMove(locker)
	TEST_ASSERT(body in SSexpedition.protected_mobs_on(levels), "The body in a backpack in a locker is not found aboard")

	// Nowhere safe: no payout turf, and every late-join point moved aboard for the moment.
	rel_clear(site, nameof(site.payout_turf))
	var/list/moved = list()
	for(var/obj/effect/landmark/L in REGISTRY_MEMBERS(REGISTRY_LATEJOIN))
		moved[L] = L.loc
		L.forceMove(site.landing())
	defer_cleanup(null, GLOBAL_PROC_REF(test_put_landmarks_back), moved)
	TEST_ASSERT_NULL(SSexpedition.evacuation_destination(levels), "The fixture still offers an evacuation destination")
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: nowhere safe"), "A release with a stranded protected body went ahead")
	TEST_ASSERT(!QDELETED(body) && body.mind && (get_z(body) in levels), "A refused release touched the protected body")
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_ACTIVE, "A refused release changed the station's state")
	TEST_ASSERT_EQUAL(SSexpedition.site_on_level(site.z_level), site, "A refused release unregistered the deck")
	test_put_landmarks_back(moved)
	moved.Cut()

	// Somewhere safe: the console's turf, as a flown expedition has.
	var/turf/home = get_step(run_loc_floor_bottom_left, NORTHEAST)
	rel_set(site, nameof(site.payout_turf), home)
	// The tick this test is in (a blocking build) ends first, so its sample stays out of the release window.
	sleep(1)
	var/tick_from = Kernel.perf_samples_total + 1
	rustg_time_reset("station-release")
	TEST_ASSERT(SSexpedition.release_site(site, "unit test: evacuate"), "A release with a safe destination was refused")
	var/release_us = rustg_time_microseconds("station-release")
	TEST_ASSERT(!QDELETED(body) && !(get_z(body) in levels), "The protected body was not moved off the station before its release")
	TEST_ASSERT_EQUAL(get_turf(body), home, "The protected body did not go to the payout turf")
	// A living mob put in storage is wrapped in a holder (/obj/item/storage/Entered()): carried means anywhere inside the backpack.
	var/atom/holding = body.loc
	while(holding && holding != carrier && !isturf(holding))
		holding = holding.loc
	TEST_ASSERT_EQUAL(holding, carrier, "The body was taken out of the backpack it was carried in (body in [body.loc] [body.loc?.type], backpack in [carrier.loc] [carrier.loc?.type] on z[get_z(carrier)], deleted [QDELETED(carrier)])")
	TEST_ASSERT(await_station_reclaimed(station), "The released station was never reclaimed")
	log_station_timing("protected body, 1 deck", station, release_us, tick_from)
	TEST_ASSERT(!QDELETED(body) && body.mind && body.stat != DEAD, "The protected body did not survive the wipe")
	TEST_ASSERT(test_levels_pooled(levels), "The released level did not return to the pool")
	body.mind = null

/// Puts landmarks a test moved back where they were.
/proc/test_put_landmarks_back(list/moved /*: list(/obj/effect/landmark = /atom) */) as null
	for(var/obj/effect/landmark/L as anything in moved)
		if(!QDELETED(L) && moved[L])
			L.forceMove(moved[L])

/// A flight still bound for the station: an unforced release is refused and changes nothing; a forced
/// one goes ahead, and the flight is left with no destination on the recycled level.
/datum/unit_test/expedition_real_station_release_waits_for_inbound_flight
	timeout = 450

/datum/unit_test/expedition_real_station_release_waits_for_inbound_flight/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/power, EXP_DIFF_LOW, 6262)
	release_site_at_teardown(site, "inbound flight test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	var/datum/expedition_station/station = SSexpedition.station_of_level(site.z_level)
	var/datum/flight_destination/destination = SSflight.destination_by_id(site.flight_destination_id)
	TEST_ASSERT_NOTNULL(destination, "The built station has no flight destination")
	var/datum/flight_plan/inbound = new(null, null, destination)
	defer_cleanup(null, GLOBAL_PROC_REF(test_retire_descriptor), null, inbound)
	TEST_ASSERT(site.has_travel_lease(), "A flight plan to the station does not lease it")
	TEST_ASSERT(!SSexpedition.release_site(site, "unit test: inbound"), "A release went ahead with a flight inbound")
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_ACTIVE, "A refused release changed the station's state")
	TEST_ASSERT_EQUAL(SSexpedition.site_on_level(site.z_level), site, "A refused release unregistered the deck")
	TEST_ASSERT(SSflight.destination_by_id(site.flight_destination_id), "A refused release unregistered the destination")
	var/list/levels = station.levels.Copy()
	// The tick this test is in (a blocking build) ends first, so its sample stays out of the release window.
	sleep(1)
	var/tick_from = Kernel.perf_samples_total + 1
	rustg_time_reset("station-release")
	TEST_ASSERT(SSexpedition.release_site(site, "unit test: forced", TRUE), "A forced release was refused")
	var/release_us = rustg_time_microseconds("station-release")
	TEST_ASSERT_NULL(SSexpedition.site_on_level(levels[1]), "A forced release left the deck registered")
	TEST_ASSERT(!inbound.destination() || QDELETED(inbound.destination()), "The inbound flight still names the released station's destination")
	TEST_ASSERT_EQUAL(inbound.state, FLIGHT_PLAN_FAILED, "The inbound flight was not failed when its destination was released")
	TEST_ASSERT(!site.has_travel_lease(), "The released station still holds a travel lease")
	TEST_ASSERT(await_station_reclaimed(station), "The released station was never reclaimed")
	log_station_timing("forced release, 1 deck", station, release_us, tick_from)
	TEST_ASSERT(test_levels_pooled(levels), "The released level did not return to the pool")

/// A two-deck station released through its upper deck: every deck leaves the lookup and its views at
/// one point, the levels are pooled together after the last wipe, nothing of the old station can be
/// reached afterwards, and a second station built on the same levels works.
/datum/unit_test/expedition_real_station_multideck_release_and_reuse
	timeout = 590

/datum/unit_test/expedition_real_station_multideck_release_and_reuse/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/site = build_test_port(/datum/expedition_mission/port/fuel, EXP_DIFF_MED, 7373)
	release_site_at_teardown(site, "multideck test")
	TEST_ASSERT_NOTNULL(site, "The station was not built")
	var/datum/expedition_station/station = SSexpedition.station_of_level(site.z_level)
	var/list/levels = station.levels.Copy()
	TEST_ASSERT_EQUAL(length(levels), 2, "A medium port is not two decks")
	var/datum/expedition_site/upper = SSexpedition.site_on_level(levels[2])
	TEST_ASSERT(upper && upper != site && upper.deck_number == 2, "The upper deck is not published")
	var/list/old_handles = list(handle_of(site), handle_of(upper), handle_of(station), handle_of(site.station_materialization), handle_of(upper.station_materialization))
	// A view from outside the station onto its upper deck, the way a payout or landing turf is held.
	var/datum/expedition_site/watcher = allocate(/datum/expedition_site, 0, EXP_DIFF_LOW)
	rel_set(watcher, nameof(watcher.payout_turf), upper.landing())
	TEST_ASSERT_NOTNULL(watcher.payout_turf(), "The fixture view was not made")

	// The tick this test is in (a blocking build) ends first, so its sample stays out of the release window.
	sleep(1)
	var/tick_from = Kernel.perf_samples_total + 1
	rustg_time_reset("station-release")
	TEST_ASSERT(SSexpedition.release_site(upper, "unit test: whole station"), "The station was not released through its upper deck")
	var/release_us = rustg_time_microseconds("station-release")
	// One point: both decks are out of the lookup and every view is gone before any wipe step runs.
	TEST_ASSERT_EQUAL(station.state, EXP_STATION_DETACHED, "The released station is not detached")
	for(var/level in levels)
		TEST_ASSERT_NULL(SSexpedition.site_on_level(level), "Deck z[level] stayed in the lookup after the release")
		TEST_ASSERT(!(level in SSexpedition.free_z), "Level [level] was pooled before every deck was cleared")
	TEST_ASSERT_NULL(watcher.payout_turf(), "A view onto a released deck survived the detachment")
	TEST_ASSERT(!HasAbove(levels[1]), "The decks are still linked vertically after the detachment")
	var/pooled_apart = FALSE
	var/waited = 0
	while((station in SSexpedition.stations) && waited < 3000)
		var/in_pool = 0
		for(var/level in levels)
			if(level in SSexpedition.free_z)
				in_pool++
		if(in_pool && in_pool < length(levels))
			pooled_apart = TRUE
		sleep(1)
		waited++
	TEST_ASSERT(!(station in SSexpedition.stations), "The released station was never reclaimed")
	log_station_timing("whole station, 2 decks", station, release_us, tick_from)
	TEST_ASSERT(!pooled_apart, "One deck's level was pooled before its sibling's")
	TEST_ASSERT(test_levels_pooled(levels), "The released levels did not return to the pool together")
	for(var/h in old_handles)
		TEST_ASSERT_NULL(handle_get(h), "A handle of the released station still resolves ([h])")
	for(var/level in levels)
		TEST_ASSERT_NULL(SSexpedition.station_of_level(level), "Level [level] still leads to the released station")
		TEST_ASSERT_EQUAL(test_level_leftovers(level), 0, "Level [level] was not cleared back to vacuum: [test_level_leftover_report(level)]")

	// A second station on the same levels: they are first in the pool.
	var/list/rest = SSexpedition.free_z - levels
	SSexpedition.free_z = levels.Copy() + rest
	var/datum/expedition_site/again = build_test_port(/datum/expedition_mission/port/clinic, EXP_DIFF_MED, 8484)
	release_site_at_teardown(again, "multideck reuse test")
	TEST_ASSERT_NOTNULL(again, "No station could be built on the reclaimed levels")
	TEST_ASSERT_EQUAL(json_encode(again.deck_levels), json_encode(levels), "The second station did not take the reclaimed levels")
	var/datum/expedition_site/again_upper = SSexpedition.site_on_level(levels[2])
	TEST_ASSERT(again_upper && again_upper.deck_number == 2 && again.landing() && again_upper.landing(), "The second station's decks are not published")
	TEST_ASSERT(HasAbove(levels[1]), "The second station's decks are not linked")
	var/datum/expedition_station/second = SSexpedition.station_of_level(levels[1])
	TEST_ASSERT(second && second != station && second.state == EXP_STATION_ACTIVE, "The reclaimed levels do not lead to the second station")
	var/list/pad = again.station_spec.workplace_anchors["ladder"]
	var/obj/structure/ladder/expedition/lower = locate_in_list(again.station_materialization.world_turf(pad[1], pad[2]), /obj/structure/ladder/expedition)
	TEST_ASSERT(lower?.target_up && lower.target_up.z == levels[2], "The second station's ladder does not reach its upper deck")
	// The tick this test is in (a blocking build) ends first, so its sample stays out of the release window.
	sleep(1)
	tick_from = Kernel.perf_samples_total + 1
	rustg_time_reset("station-release")
	TEST_ASSERT(SSexpedition.release_site(again, "unit test: reuse released"), "The second station was not released")
	release_us = rustg_time_microseconds("station-release")
	TEST_ASSERT(await_station_reclaimed(second), "The second station was never reclaimed")
	log_station_timing("reuse, 2 decks", second, release_us, tick_from)
	TEST_ASSERT(test_levels_pooled(levels), "The second station's levels did not return to the pool")

/// Freight between two real ports: a sale moves the funds and the product together; a sale whose
/// product leaves its shelf while the payment's reactions run is reversed, with no cargo delivered.
/datum/unit_test/expedition_real_freight_is_one_sale
	timeout = 400

/datum/unit_test/expedition_real_freight_is_one_sale/Run()
	TEST_ASSERT(!length(SSexpedition.stations) && !length(SSexpedition.sites), "The test needs an idle expedition system")
	var/datum/expedition_site/depot = build_test_port(/datum/expedition_mission/port/fuel, EXP_DIFF_LOW, 9191)
	release_site_at_teardown(depot, "freight test")
	var/datum/expedition_site/exchange = build_test_port(/datum/expedition_mission/port/power, EXP_DIFF_LOW, 9292)
	release_site_at_teardown(exchange, "freight test")
	TEST_ASSERT(depot && exchange, "The two ports were not built")
	var/mob/living/simple_mob/humanoid/port_clerk/seller = depot.station_defense?.merchant
	var/mob/living/simple_mob/humanoid/port_clerk/buyer = exchange.station_defense?.merchant
	TEST_ASSERT(seller && buyer && seller.till && buyer.till, "A port has no merchant with a till")
	var/obj/structure/port_display/shelf = buyer.stockroom() || buyer.cases[1]
	TEST_ASSERT_NOTNULL(shelf, "The buying port has no shelf")
	// A product both counters price, cheap enough at the seller for the buyer to want it.
	var/sku
	for(var/key in seller.prices)
		if(buyer.prices[key] && buyer.prices[key] > max(1, round(seller.prices[key] * SSexpedition.freight_factor(key) * 0.65)))
			sku = key
			break
	TEST_ASSERT_NOTNULL(sku, "The two ports price no product in common: [json_encode(seller.prices)] / [json_encode(buyer.prices)]")
	var/product_type = workplace_supply_type(sku)
	var/obj/structure/port_display/source_rack = seller.cases[1]
	for(var/i in 1 to 4)
		var/obj/item/unit = new product_type(source_rack)
		rel_add(source_rack, nameof(source_rack.goods), unit)
	buyer.till.set_money(buyer.till.money + 5000)

	var/cost = max(1, round(seller.prices[sku] * SSexpedition.freight_factor(sku) * 0.65))
	var/obj/item/product = seller.find_stock(sku)
	var/obj/structure/port_display/source = product.loc
	var/buyer_money = buyer.till.money
	var/seller_money = seller.till.money
	TEST_ASSERT(SSexpedition.source_freight(buyer, sku, shelf), "A sale both ports can make was refused")
	TEST_ASSERT(product.loc == shelf && (product in shelf.goods) && !(product in source.goods), "The sold product did not change custody")
	TEST_ASSERT_EQUAL(buyer.till.money, buyer_money - cost, "The buyer was not charged the price")
	TEST_ASSERT_EQUAL(seller.till.money, seller_money + cost, "The seller was not paid the price")

	// The product is taken off its shelf while the payment's reactions run.
	var/datum/contract/freight_thief/thief = new
	thief.state = CONTRACT_ACTIVE
	thief.seller_handle = handle_of(seller)
	thief.sku = sku
	SScontracts.subscribe(thief, CONTRACT_EVENT_MONEY_TRANSFERRED)
	defer_cleanup(null, GLOBAL_PROC_REF(test_retire_thief), thief)
	var/obj/item/stolen = seller.find_stock(sku)
	buyer_money = buyer.till.money
	seller_money = seller.till.money
	var/shelf_goods = length(shelf.goods)
	TEST_ASSERT(!SSexpedition.source_freight(buyer, sku, shelf), "A sale whose product left its shelf mid-payment was completed")
	TEST_ASSERT_EQUAL(thief.taken, 1, "The fixture did not take the product during the payment")
	TEST_ASSERT_EQUAL(buyer.till.money, buyer_money, "The buyer was not refunded for an undelivered product")
	TEST_ASSERT_EQUAL(seller.till.money, seller_money, "The seller kept the payment for an undelivered product")
	TEST_ASSERT_EQUAL(length(shelf.goods), shelf_goods, "Cargo was half-delivered: the buyer's shelf changed")
	TEST_ASSERT(!QDELETED(stolen) && stolen.loc != shelf && !(stolen in shelf.goods), "The taken product reached the buyer")
	test_retire_thief(thief)

	var/datum/expedition_station/one = SSexpedition.station_of_level(depot.z_level)
	var/datum/expedition_station/two = SSexpedition.station_of_level(exchange.z_level)
	TEST_ASSERT(SSexpedition.release_site(depot, "unit test: freight"), "The depot was not released")
	TEST_ASSERT(!SSexpedition.source_freight(buyer, sku, shelf), "A released port still sold freight")
	TEST_ASSERT(SSexpedition.release_site(exchange, "unit test: freight"), "The exchange was not released")
	TEST_ASSERT(await_station_reclaimed(one) && await_station_reclaimed(two), "A freight port was never reclaimed")
